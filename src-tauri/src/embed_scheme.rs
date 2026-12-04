//! Embed-scheme vocabulary for wisdom embeddings (issue #265 follow-up).
//!
//! Spec: docs/superpowers/specs/2026-10-07-issue265-wisdom-instruction-prefix-design.md.
//!
//! Two schemes exist:
//!
//! - `raw`   — entries and queries embedded verbatim (all pre-#265 rows).
//! - `instr1`— the E5/MTEB instruction is prepended to **BOTH sides**:
//!   queries (read path) and document passages (write path, via
//!   `doc_text_for_entry`) — the both-sides "cell E" the spec adopts.
//!
//! Scheme is stamped per row (`llm_wiki_entries.embed_scheme`, V27) and the
//! active read scheme in `llm_wiki_meta.wisdom_active_scheme`. Reads are
//! fail-closed: a row written under one scheme is never scored against a
//! query embedded under another (Task 2/3 wire the filters; this module owns
//! the vocabulary and the byte-exact instruction).

use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension};

/// The E5/MTEB query instruction, byte-exact as the spec pins it. `\n` is a
/// real newline, there is NO space after `Query:`, and application is direct
/// concatenation (`format!("{prefix}{query}")`) — a Qwen3 mis-instruction is
/// a silent recall regression, so this value must never be "fixed" cosmetically.
pub const QUERY_INSTRUCTION_PREFIX: &str =
    "Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:";

/// Scheme value for verbatim (no instruction) embeddings. The V27 default on
/// `llm_wiki_entries.embed_scheme` and the seeded `wisdom_active_scheme`.
pub const SCHEME_RAW: &str = "raw";

/// The instruction scheme, written by new wisdom-deposit embedding runs.
pub const WRITE_SCHEME: &str = "instr1";

/// Floor-key suffix for `instr1` (`<key>:instr1`); raw keys are unchanged.
pub const SCHEME_SUFFIX_INSTR1: &str = ":instr1";

/// The WRITE-scheme document text for an entry. The WRITE scheme is always
/// `instr1`, so this is unconditionally the canonical instruction prepended
/// (byte-exact, direct concatenation) to the `title\n\nbody` prose —
/// exactly `doc_text_for_scheme(title, body, Scheme::Instr1)`. There is no
/// raw write path; a raw document text exists only for calibration and
/// rollback tooling, via [`doc_text_for_scheme`] with `Scheme::Raw`.
///
/// This is the parity text function: the sweep, both write-time paths, and the
/// phase-2 pre-embed all derive the embedded text through it, so a stored
/// vector always describes exactly the text the WRITE scheme feeds the
/// provider. One function, not per-site `format!`s — a scheme drift here would
/// silently desync parity from what was actually embedded.
pub fn doc_text_for_entry(title: &str, body: &str) -> String {
    doc_text_for_scheme(title, body, Scheme::Instr1)
}

/// Document text for an entry under an explicit scheme: `raw` is the verbatim
/// `title\n\nbody` prose, `instr1` prepends the byte-exact instruction. Only
/// [`doc_text_for_entry`] (the WRITE scheme) feeds production writers; this
/// scheme-parameterised form exists so calibration can build either cell
/// without re-deriving the text by hand.
pub fn doc_text_for_scheme(title: &str, body: &str, scheme: Scheme) -> String {
    match scheme {
        Scheme::Raw => format!("{title}\n\n{body}"),
        Scheme::Instr1 => format!("{QUERY_INSTRUCTION_PREFIX}{title}\n\n{body}"),
    }
}

/// `llm_wiki_meta` key holding the active read scheme.
pub const ACTIVE_SCHEME_META_KEY: &str = "wisdom_active_scheme";

/// Active read scheme, resolved from `llm_wiki_meta.wisdom_active_scheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    /// Verbatim (no instruction) — the pre-#265 scheme.
    Raw,
    /// E5/MTEB instruction on BOTH sides: queries (read path, via
    /// `query_text_for_scheme`) and document passages (write path, via
    /// `doc_text_for_entry`).
    Instr1,
}

impl Scheme {
    /// Validate a scheme value read from the database. Unknown values are a
    /// hard error (fail-closed): guessing would silently score across schemes.
    pub fn parse(value: &str) -> Result<Scheme> {
        match value {
            SCHEME_RAW => Ok(Scheme::Raw),
            WRITE_SCHEME => Ok(Scheme::Instr1),
            other => Err(anyhow!(
                "embed_scheme: unknown scheme {other:?} in llm_wiki_meta.{}; \
                 refusing to guess (fail-closed)",
                ACTIVE_SCHEME_META_KEY
            )),
        }
    }

    /// Floor-key suffix: `instr1` keys are `<model_key>:instr1`; raw keys are
    /// unchanged.
    pub fn floor_key_suffix(self) -> &'static str {
        match self {
            Scheme::Raw => "",
            Scheme::Instr1 => SCHEME_SUFFIX_INSTR1,
        }
    }

    /// The scheme's stored representation (`llm_wiki_entries.embed_scheme`
    /// values). Readers bind this — never an inline literal — so the filter
    /// and the stamps cannot drift apart.
    pub fn as_str(self) -> &'static str {
        match self {
            Scheme::Raw => SCHEME_RAW,
            Scheme::Instr1 => WRITE_SCHEME,
        }
    }
}

/// Resolve the active read scheme from `llm_wiki_meta`. A missing key is the
/// pre-V27 state and defaults to `raw`; a present-but-unknown value is a hard
/// error, never a guess.
pub fn read_scheme(conn: &Connection) -> Result<Scheme> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM llm_wiki_meta WHERE key = ?1",
            [ACTIVE_SCHEME_META_KEY],
            |row| row.get(0),
        )
        .optional()?;
    match value.as_deref() {
        None => Ok(Scheme::Raw),
        Some(v) => Scheme::parse(v),
    }
}

/// Floor key for an embed model under a scheme: `instr1` appends the scheme
/// suffix so each (model, scheme) pair calibrates independently; `raw` keys
/// are exactly the pre-#265 keys. `model_key` is a `gate_model_key` result.
pub fn floor_key_for(model_key: &str, scheme: Scheme) -> String {
    format!("{model_key}{}", scheme.floor_key_suffix())
}

/// Query text under a read scheme: under `instr1` the byte-exact instruction
/// is prepended (direct concatenation, IFF the read scheme is `instr1`);
/// under `raw` the text is verbatim. Any truncation is the caller's contract
/// and runs first: `ct wisdom match` cuts to its 2000-char budget before
/// calling (so the prefix never consumes it), while `wiki_search` /
/// `wiki_context` pass the query whole. This is the read-side parity of
/// `doc_text_for_entry`: both query-prefix call sites derive their text
/// through this one function, so a scheme drift cannot desync the gate from
/// `wiki_search`/`wiki_context`.
pub fn query_text_for_scheme(query: &str, scheme: Scheme) -> String {
    match scheme {
        Scheme::Raw => query.to_string(),
        Scheme::Instr1 => format!("{QUERY_INSTRUCTION_PREFIX}{query}"),
    }
}

/// Read-scheme resolution for generic readers (MCP `wiki_search` /
/// `wiki_context`), keeping the table shape: `None` on a pre-V27 table (no
/// `embed_scheme` column on `llm_wiki_entries`) — there is no scheme
/// dimension at all, so readers omit the row filter and embed the query raw,
/// without probing `llm_wiki_meta` (which may not exist either). On the V27+
/// shape this is `Some(read_scheme)` (fail-closed on unknown values).
///
/// Resolve this ONCE per request and hand the value to every scheme-derived
/// step (query prefix, row filter): two independent resolutions could
/// straddle a cutover and pair one scheme's query with another's rows.
pub fn reader_scheme(conn: &Connection) -> Result<Option<Scheme>> {
    resolve_reader_scheme(conn, None)
}

/// [`reader_scheme`] for a caller that may already have resolved the scheme
/// it embedded its query under (`declared`). The single owner of the
/// table-shape degradation rule — every scoring reader resolves through here:
///
/// - V27+ shape: `declared` wins when given (so a cutover between the
///   caller's resolution and its SELECT cannot pair schemes); otherwise the
///   active [`read_scheme`] (fail-closed on unknown values).
/// - Pre-V27 shape: `None` (rows are de-facto raw, readers omit the filter).
///   Declaring `instr1` against that shape is a hard error — it would score
///   an instr1 query across raw rows.
pub fn resolve_reader_scheme(
    conn: &Connection,
    declared: Option<Scheme>,
) -> Result<Option<Scheme>> {
    let cols = crate::db::ddl_compat::existing_columns(conn, "llm_wiki_entries")?;
    if cols.iter().any(|c| c == "embed_scheme") {
        return Ok(Some(match declared {
            Some(s) => s,
            None => read_scheme(conn)?,
        }));
    }
    if let Some(s @ Scheme::Instr1) = declared {
        anyhow::bail!(
            "embed_scheme: scheme {:?} declared but llm_wiki_entries has no \
             embed_scheme column (pre-V27 rows are raw; fail-closed)",
            s.as_str()
        );
    }
    Ok(None)
}

/// [`reader_scheme`] collapsed to a concrete scheme: the pre-V27 shape is
/// de-facto `raw`.
pub fn read_scheme_for_reader(conn: &Connection) -> Result<Scheme> {
    Ok(reader_scheme(conn)?.unwrap_or(Scheme::Raw))
}

/// The READ-scheme row filter for a gate / `wiki_search` candidate SELECT:
/// `AND embed_scheme = '<scheme>'`, or empty on the pre-V27 shape (`None`).
/// Every candidate reader interpolates this as `{scheme_filter}` inside its
/// SQL literal — the reader inventory test keys on that token — and binds
/// `Scheme::as_str()` (a closed vocabulary, never user input), so the filter
/// and the stamps cannot drift apart.
pub fn scheme_filter_sql(scheme: Option<Scheme>) -> String {
    match scheme {
        Some(s) => format!(" AND embed_scheme = '{}'", s.as_str()),
        None => String::new(),
    }
}

/// Outcome of [`activate_instr1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivateOutcome {
    /// Precondition held and the meta flip executed (one UPDATE).
    Activated,
    /// The read scheme was already `instr1` — idempotent no-op success.
    AlreadyActive,
    /// Refused: `outstanding` live non-null rows are not stamped `instr1`.
    Refused { outstanding: usize },
}

/// Cutover (spec §Migration window semantics, mechanism 3): flip the active
/// read scheme to `instr1`. ONLY `instr1` is an accepted target — any other
/// value (including `raw`) is a hard error, fail-closed. Precondition: zero
/// live non-null rows unstamped `instr1` (counted via the scheme sweep's
/// workset query); the refusal carries the outstanding count for the operator.
/// The precondition count and the flip run inside ONE `BEGIN IMMEDIATE`
/// transaction: the write lock is held from the count through the upsert, so
/// no writer (e.g. an older binary still stamping `raw`) can land a row
/// between "zero outstanding" and the flip. Idempotent: an already-`instr1`
/// DB is a no-op success.
pub fn activate_instr1(conn: &Connection, target: &str) -> Result<ActivateOutcome> {
    // Fail closed on anything but the WRITE scheme — including `raw`: there
    // is no sanctioned rollback via this command (spec mechanism 4: rollback
    // is a deliberate owner procedure, not an instant revert).
    match Scheme::parse(target) {
        Ok(Scheme::Instr1) => {}
        _ => anyhow::bail!(
            "activate: only {WRITE_SCHEME:?} is a valid target, got {target:?} \
             (fail-closed; rollback is a manual owner procedure)"
        ),
    }
    // `&Connection` (callers hold shared handles), so the transaction is
    // driven by hand rather than `transaction_with_behavior(&mut self)`.
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = activate_instr1_locked(conn)
        .and_then(|outcome| Ok(conn.execute_batch("COMMIT").map(|()| outcome)?));
    if result.is_err() {
        // Covers a failed COMMIT too, not only a failed body: the caller's
        // shared handle must never be left inside the IMMEDIATE transaction.
        // The original error is the one worth reporting; a failed rollback
        // leaves the transaction to die with the connection.
        let _ = conn.execute_batch("ROLLBACK");
    }
    result
}

/// Outcome of [`activate_instr1_on_open`] (#414, spec §1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenActivation {
    /// Flip executed; carries the step-4 gate key.
    Activated { gate_key: String },
    /// Read-only connection: nothing is written (constraint 2).
    SkippedReadOnly,
    /// No `embed_scheme` column on `llm_wiki_entries`.
    SkippedPreV27,
    /// Stored scheme value is unknown (parse failure only).
    SkippedSchemeUnreadable,
    /// Steady state: the read scheme is already `instr1`.
    SkippedAlreadyInstr1,
    /// The embed profile could not be loaded.
    SkippedProfileUnavailable,
    /// The `instr1` gate key has no calibrated floor (constraint 3).
    SkippedProfileUncalibrated { gate_key: String },
    /// The unlocked probe found a live blob row not stamped `instr1`.
    SkippedUnstampedRows,
    /// Race: another host flipped between the probe and the lock.
    AlreadyActive,
    /// Race: a row landed between the probe and the lock.
    Refused { outstanding: usize },
}

/// Fail-closed open-time activation check (#414, spec §1). Steps 1-5 take no
/// write lock; only step 6 ([`activate_instr1`]) takes `BEGIN IMMEDIATE`. The
/// caller must be in autocommit mode.
pub fn activate_instr1_on_open(
    conn: &Connection,
    load_profile: impl FnOnce() -> Result<crate::embedder::EmbedProfile>,
    stub: Option<&str>,
) -> Result<OpenActivation> {
    // 1. Read-only openers stay pure.
    if conn.is_readonly(rusqlite::DatabaseName::Main)? {
        return Ok(OpenActivation::SkippedReadOnly);
    }
    // 2a. Table shape. I/O errors propagate.
    let cols = crate::db::ddl_compat::existing_columns(conn, "llm_wiki_entries")?;
    if !cols.iter().any(|c| c == "embed_scheme") {
        return Ok(OpenActivation::SkippedPreV27);
    }
    // 2b. Raw stored value; a missing key means `raw`. I/O errors propagate.
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM llm_wiki_meta WHERE key = ?1",
            [ACTIVE_SCHEME_META_KEY],
            |row| row.get(0),
        )
        .optional()?;
    // 2c. Parse failure alone is `SkippedSchemeUnreadable`.
    let scheme = match stored.as_deref() {
        None => Scheme::Raw,
        Some(v) => match Scheme::parse(v) {
            Ok(s) => s,
            Err(_) => return Ok(OpenActivation::SkippedSchemeUnreadable),
        },
    };
    if scheme == Scheme::Instr1 {
        return Ok(OpenActivation::SkippedAlreadyInstr1);
    }
    // 3. Profile.
    let profile = match load_profile() {
        Ok(p) => p,
        Err(_) => return Ok(OpenActivation::SkippedProfileUnavailable),
    };
    // 4. Calibrated floor for the instr1 key.
    let gate_key = crate::wisdom_match::gate_model_key_for_scheme(&profile, stub, Scheme::Instr1);
    if crate::wisdom_match::gate_floor(&gate_key).is_none() {
        return Ok(OpenActivation::SkippedProfileUncalibrated { gate_key });
    }
    // 5. Unlocked probe (fast path, not the authority).
    if crate::embed_sweep::has_unstamped_entries(conn)? {
        return Ok(OpenActivation::SkippedUnstampedRows);
    }
    // 6. The locked check-and-flip.
    Ok(match activate_instr1(conn, WRITE_SCHEME)? {
        ActivateOutcome::Activated => OpenActivation::Activated { gate_key },
        ActivateOutcome::AlreadyActive => OpenActivation::AlreadyActive,
        ActivateOutcome::Refused { outstanding } => OpenActivation::Refused { outstanding },
    })
}

/// Body of [`activate_instr1`]; runs under the caller's write lock.
fn activate_instr1_locked(conn: &Connection) -> Result<ActivateOutcome> {
    let outstanding = crate::embed_sweep::count_unstamped_entries(conn)?;
    if outstanding > 0 {
        return Ok(ActivateOutcome::Refused { outstanding });
    }
    if read_scheme(conn)? == Scheme::Instr1 {
        return Ok(ActivateOutcome::AlreadyActive);
    }
    conn.execute(
        "INSERT INTO llm_wiki_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![ACTIVE_SCHEME_META_KEY, WRITE_SCHEME],
    )?;
    Ok(ActivateOutcome::Activated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;
    use std::path::Path;

    #[test]
    fn write_path_text_carries_the_instruction_prefix() {
        // Test (c), spec §4: the WRITE-scheme document text is
        // `<prefix><title>\n\n<body>` — the prefix glued directly onto the
        // title (no space), raw prose untouched.
        let text = doc_text_for_entry("A title", "A body.");
        assert_eq!(
            text,
            format!("{QUERY_INSTRUCTION_PREFIX}A title\n\nA body.")
        );
        assert!(
            text.starts_with(&format!("{QUERY_INSTRUCTION_PREFIX}A title")),
            "the prefix must be directly concatenated onto the title"
        );
        // The doc side differs from the raw text exactly by the prefix.
        assert_eq!(
            text.strip_prefix(QUERY_INSTRUCTION_PREFIX),
            Some("A title\n\nA body.")
        );
    }

    /// Recursively collect `*.rs` files under `dir` (std-only; the inventory
    /// tests must not depend on extra crates).
    fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// One Rust string literal: the 1-based line it opens on and its text,
    /// whitespace-collapsed (so layout and rustfmt never change what a check
    /// sees).
    #[derive(Clone)]
    struct Literal {
        line: usize,
        text: String,
    }

    /// Every string literal (`"…"`, `b"…"`, `r#"…"#`) in `src`, as whole
    /// statements regardless of how many lines they span. A small lexer, not a
    /// line-window heuristic: comments are skipped, char literals (`'"'`) and
    /// lifetimes are told apart, escapes are honoured, and raw strings end only
    /// at their own `"` + hash run. Every SQL statement in this crate is a
    /// single literal (dynamic pieces are `{…}` interpolations inside it), so a
    /// literal IS the statement the inventories reason about.
    fn string_literals(src: &str) -> Vec<Literal> {
        let c: Vec<char> = src.chars().collect();
        let is_ident = |ch: char| ch.is_alphanumeric() || ch == '_';
        let mut out = Vec::new();
        let (mut i, mut line) = (0usize, 1usize);
        while i < c.len() {
            match c[i] {
                '\n' => {
                    line += 1;
                    i += 1;
                }
                '/' if c.get(i + 1) == Some(&'/') => {
                    while i < c.len() && c[i] != '\n' {
                        i += 1;
                    }
                }
                '/' if c.get(i + 1) == Some(&'*') => {
                    let mut depth = 0usize;
                    while i < c.len() {
                        if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                            depth += 1;
                            i += 2;
                        } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                            depth -= 1;
                            i += 2;
                            if depth == 0 {
                                break;
                            }
                        } else {
                            line += usize::from(c[i] == '\n');
                            i += 1;
                        }
                    }
                }
                '\'' => {
                    // Char literal (`'"'`, `'\''`, `'x'`) vs lifetime (`'a`).
                    if c.get(i + 1) == Some(&'\\') {
                        i += 2;
                        while i < c.len() && c[i] != '\'' {
                            i += 1;
                        }
                        i += 1;
                    } else if c.get(i + 2) == Some(&'\'') {
                        i += 3;
                    } else {
                        i += 1;
                    }
                }
                '"' => {
                    // Raw string? Walk back over `#`s to an `r` that starts
                    // a token (optionally `br`).
                    let mut k = i;
                    while k > 0 && c[k - 1] == '#' {
                        k -= 1;
                    }
                    let hashes = i - k;
                    let raw = k > 0 && c[k - 1] == 'r' && {
                        let before = k.checked_sub(2).map(|j| c[j]);
                        match before {
                            Some('b') => k < 3 || !is_ident(c[k - 3]),
                            Some(ch) => !is_ident(ch),
                            None => true,
                        }
                    };
                    let open_line = line;
                    let mut text = String::new();
                    i += 1;
                    while i < c.len() {
                        let ch = c[i];
                        if raw {
                            if ch == '"' && (1..=hashes).all(|h| c.get(i + h) == Some(&'#')) {
                                i += 1 + hashes;
                                break;
                            }
                        } else if ch == '\\' {
                            if let Some(&next) = c.get(i + 1) {
                                line += usize::from(next == '\n');
                                text.push(if next == '\n' { ' ' } else { next });
                            }
                            i += 2;
                            continue;
                        } else if ch == '"' {
                            i += 1;
                            break;
                        }
                        line += usize::from(ch == '\n');
                        text.push(ch);
                        i += 1;
                    }
                    out.push(Literal {
                        line: open_line,
                        text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                    });
                }
                _ => i += 1,
            }
        }
        out
    }

    /// 1-based line where the file's test module starts (`#[cfg(test)]`
    /// directly followed by a `mod` item), or `usize::MAX` when there is none.
    /// Literals at/after it are fixtures, not production SQL; a `#[cfg(test)]`
    /// on a lone helper fn does NOT end the production region.
    fn test_module_line(src: &str) -> usize {
        let lines: Vec<&str> = src.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.trim() != "#[cfg(test)]" {
                continue;
            }
            let next = lines[i + 1..]
                .iter()
                .map(|l| l.trim())
                .find(|l| !l.is_empty());
            if next.is_some_and(|n| n.starts_with("mod ") || n.starts_with("pub mod ")) {
                return i + 1;
            }
        }
        usize::MAX
    }

    /// `(crate-relative path, production literals)` for every source file.
    fn production_literals() -> Vec<(String, Vec<Literal>)> {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs_files(&src, &mut files);
        files.sort();
        files
            .iter()
            .filter_map(|file| {
                let content = std::fs::read_to_string(file).ok()?;
                let rel = file
                    .strip_prefix(&src)
                    .unwrap_or(file)
                    .to_string_lossy()
                    .to_string();
                let test_line = test_module_line(&content);
                let lits = string_literals(&content)
                    .into_iter()
                    .filter(|l| l.line < test_line)
                    .collect();
                Some((rel, lits))
            })
            .collect()
    }

    #[test]
    fn string_literal_lexer_sees_whole_statements() {
        // The lexer the inventories stand on: multi-line literals come back
        // whole and whitespace-collapsed; comments, char literals, lifetimes
        // and raw strings never desync it.
        let src = concat!(
            "fn f<'a>(x: &'a str) -> char {\n",
            "    // \"not a literal\"\n",
            "    /* \"nor this\" */\n",
            "    let q = '\"';\n",
            "    let a = \"INSERT INTO t\n",
            "               (x, y)  VALUES (?1, \\\"q\\\")\";\n",
            "    let b = r#\"raw \"inner\" sql\"#;\n",
            "    q\n",
            "}\n",
        );
        let lits = string_literals(src);
        let got: Vec<(usize, &str)> = lits.iter().map(|l| (l.line, l.text.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (5, "INSERT INTO t (x, y) VALUES (?1, \"q\")"),
                (7, "raw \"inner\" sql"),
            ]
        );
        assert_eq!(
            test_module_line("fn a() {}\n#[cfg(test)]\nfn h() {}\n"),
            usize::MAX
        );
        assert_eq!(
            test_module_line("fn a() {}\n#[cfg(test)]\n\nmod tests {}\n"),
            2
        );
    }

    /// Removals are not landings: true when EVERY occurrence of EITHER
    /// vector column (`embedding_blob`, `embedding`) in `stmt` is a bare
    /// `<column> = NULL` assignment (assignment ends at the boundary).
    /// Scope: this exemption applies to ANY production statement that only
    /// NULLs vector columns — today that is the confirmed-removal purge
    /// statement in the resurrect-trigger format string inside
    /// `apply_llm_wiki_resurrect_trigger` (`okf_ddl.rs`, hand-written,
    /// deliberately outside the verbatim `LLM_WIKI_PACKAGE_DDL`) — NOT a
    /// statement inside the const itself; the const contains no such
    /// literal. Any value write of either column (`embedding = ?`,
    /// `NULLIF(...)`, `NULL_integer`, `NULL IS NULL`) makes this false and
    /// the statement a landing.
    fn removals_only_statement(stmt: &str) -> bool {
        for column in ["embedding_blob", "embedding"] {
            let mut scan = stmt;
            loop {
                match scan.find(column) {
                    None => break,
                    Some(i) => {
                        let rest = &scan[i..];
                        // Longer-identifier guard: `embedding` also matches
                        // inside `embedding_blob` — an occurrence that
                        // continues into a longer identifier is neither a
                        // write of THIS column nor a failure; skip it.
                        let col_after = rest[column.len()..].chars().next();
                        if matches!(col_after, Some(c) if c.is_ascii_alphanumeric() || c == '_') {
                            scan = &rest[column.len()..];
                            continue;
                        }
                        let stamped = format!("{column} = NULL");
                        if !rest.starts_with(&stamped) {
                            return false;
                        }
                        // Token boundary: the assignment must END at the NULL.
                        // `NULL IS NULL` evaluates to 1 — a non-NULL VALUE
                        // write — so operator/keyword continuations are
                        // rejected. Allowed continuations: end of string,
                        // `,`, the `{` placeholder, `;`, or `WHERE` (the
                        // resurrect trigger's format string uses
                        // `NULL{} WHERE`). ASSUMPTION: a `{…}` after `= NULL`
                        // expands to removal text, never a vector value —
                        // true for the one caller today; revisit if another
                        // interpolated NULL assignment appears.
                        let after = rest[stamped.len()..].trim_start();
                        match after.chars().next() {
                            None => {}
                            Some(',') | Some('{') | Some(';') => {}
                            Some('W') | Some('w')
                                if after.starts_with("WHERE") || after.starts_with("where") => {}
                            _ => return false,
                        }
                        scan = &rest[stamped.len()..];
                    }
                }
            }
        }
        // Every occurrence of every vector column was a token-boundary
        // `= NULL` — nothing lands.
        true
    }

    #[test]
    fn removals_only_statement_pins_the_mixed_and_boundary_cases() {
        // Package-owned confirmed-removal trigger body: both columns NULLed
        // with a format placeholder after — a removal, stays exempt.
        assert!(removals_only_statement(
            "UPDATE llm_wiki_entries SET embedding_blob = NULL, embedding = NULL{} WHERE id = NEW.id AND EXISTS (SELECT 1 FROM llm_wiki_vector_removals WHERE fact_id = NEW.id AND confirmed_at IS NOT NULL);"
        ));
        // The haiku-r3 scenario: blob NULLed but `embedding` VALUE-written —
        // lands a vector, must NOT be exempt.
        assert!(!removals_only_statement(
            "UPDATE llm_wiki_entries SET embedding_blob = NULL, embedding = ? WHERE id = ?"
        ));
        // NULL-prefixed tokens are VALUE writes.
        assert!(!removals_only_statement(
            "UPDATE llm_wiki_entries SET embedding = NULLIF(?, '')"
        ));
        // `NULL IS NULL` evaluates to 1 — a non-NULL VALUE write despite the
        // literal `NULL` (CodeRabbit round on d75ca75b): must NOT be exempt.
        assert!(!removals_only_statement(
            "UPDATE llm_wiki_entries SET embedding_blob = NULL IS NULL WHERE id = ?1"
        ));
        assert!(!removals_only_statement(
            "UPDATE llm_wiki_entries SET embedding = NULL_integer"
        ));
        // `embedding` occurrences inside `embedding_blob` are skipped, not
        // misclassified; a lone `embedding_failed_at` mention is neither.
        assert!(removals_only_statement(
            "UPDATE llm_wiki_entries SET embedding = NULL, embedding_failed_at = 1"
        ));
        // A plain landing is a writer.
        assert!(!removals_only_statement(
            "INSERT INTO llm_wiki_entries (id, embedding_blob, embed_scheme) VALUES (?1, ?2, ?3)"
        ));
    }

    #[test]
    fn writer_inventory_every_embedding_blob_write_stamps_embed_scheme() {
        // Plan-review F4 (docs/superpowers/plans/2026-10-07-issue265-wisdom-
        // instruction-prefix.md): an inventory over the crate's PRODUCTION
        // SQL. Every statement that writes `embedding_blob` into
        // `llm_wiki_entries` must reference `embed_scheme` in the same
        // statement — a vector may never land without its scheme stamp.
        // Statements are whole string literals (see `string_literals`), so
        // reformatting cannot move a stamp "out of the window". Test-module
        // fixtures are out of scope structurally; the stamping writers have
        // dedicated behavioural tests.
        let mut offenders: Vec<String> = Vec::new();
        let mut writers = 0usize;
        for (rel, lits) in production_literals() {
            for lit in lits {
                let t = &lit.text;
                let removals_only = removals_only_statement(t);
                let targets_entries = t.contains("INSERT INTO llm_wiki_entries")
                    || t.contains("UPDATE llm_wiki_entries");
                if !(targets_entries && t.contains("embedding_blob")) || removals_only {
                    continue;
                }
                writers += 1;
                if !t.contains("embed_scheme") {
                    offenders.push(format!("{rel}:{}: {t}", lit.line));
                }
            }
        }
        assert!(
            writers >= 3,
            "inventory ran cold — expected the production blob writers \
             (embed_sweep, db/commit, db/wisdom), got {writers}"
        );
        assert!(
            offenders.is_empty(),
            "embedding_blob written without an embed_scheme stamp at:\n  {}\n\
             Stamp the statement with embed_scheme (from \
             crate::embed_scheme::WRITE_SCHEME).",
            offenders.join("\n  ")
        );
    }

    #[test]
    fn reader_inventory_every_gate_or_wiki_search_select_filters_embed_scheme() {
        // Plan Task 6 test (e) — mirror of the writer inventory over the READ
        // side: every production SELECT that reads candidate VECTORS out of
        // `llm_wiki_entries` must, in the same statement, either reference
        // `embed_scheme` or interpolate the shared `{scheme_filter}` (from
        // `scheme_filter_sql`) — a vector may never surface through a reader
        // that ignores its scheme stamp.
        //
        // A statement naming `embedding_blob` only as `embedding_blob IS
        // NULL` (the NULL sweep's batch and remaining-count) selects rows that
        // have NO vector and no stamp yet, so it is structurally not a
        // candidate reader — no hand-kept exemption list.
        let mut offenders: Vec<String> = Vec::new();
        let mut readers = 0usize;
        for (rel, lits) in production_literals() {
            for lit in lits {
                let t = &lit.text;
                let reads_candidates = t.contains("SELECT")
                    && t.contains("FROM llm_wiki_entries")
                    && t.replace("embedding_blob IS NULL", "")
                        .contains("embedding_blob")
                    && t.contains("WHERE");
                if !reads_candidates {
                    continue;
                }
                readers += 1;
                if t.contains("embed_scheme") || t.contains("{scheme_filter}") {
                    continue;
                }
                offenders.push(format!("{rel}:{}: {t}", lit.line));
            }
        }
        assert!(
            readers >= 2,
            "inventory ran cold — expected the wisdom_match gate SELECT and \
             the wiki_graph::wiki_search SELECT, got {readers}"
        );
        assert!(
            offenders.is_empty(),
            "gate/wiki_search SELECT reads embedding_blob without an \
             embed_scheme filter at:\n  {}\n\
             Interpolate `{{scheme_filter}}` (from \
             crate::embed_scheme::scheme_filter_sql) into the statement.",
            offenders.join("\n  ")
        );
    }

    #[test]
    fn the_sql_blob_writers_reference_the_write_constant() {
        // The three files owning direct SQL blob writes must drive the stamp
        // from the WRITE_SCHEME constant (not a string literal), so a scheme
        // rename is a compile error. (entities_api.rs writes through
        // db/wisdom.rs; schema_guard.rs only pins the column; both
        // graph_reanchor paths funnel through embed_sweep.rs.)
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for rel in ["embed_sweep.rs", "db/commit.rs", "db/wisdom.rs"] {
            let content =
                std::fs::read_to_string(src.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
            assert!(
                content.contains("crate::embed_scheme::WRITE_SCHEME"),
                "{rel} must stamp embed_scheme from the WRITE_SCHEME constant"
            );
        }
    }

    #[test]
    fn instruction_prefix_is_byte_exact() {
        assert_eq!(
            QUERY_INSTRUCTION_PREFIX,
            "Instruct: Given a web search query, retrieve relevant passages \
             that answer the query\nQuery:"
        );
        // No trailing space; ends exactly at the colon.
        assert!(QUERY_INSTRUCTION_PREFIX.ends_with("Query:"));
        assert_eq!(QUERY_INSTRUCTION_PREFIX.matches('\n').count(), 1);
        assert!(!QUERY_INSTRUCTION_PREFIX.contains("\n "));
    }

    #[test]
    fn instr1_snapshot_prefixes_match_the_constant() {
        // Test (a), snapshot leg (spec-tier §5): the committed instr1
        // calibration snapshot must record exactly the production prefix on
        // both sides. Together with the byte-exact literal above this stops a
        // re-stamped snapshot from laundering a constant change — the slow
        // bench replay never reads these keys, so this is the only guard.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/wisdom_gate_instr1/expected.json");
        let expected: serde_json::Value = serde_json::from_slice(
            &std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        )
        .unwrap();
        for key in ["query_prefix", "doc_prefix"] {
            assert_eq!(
                expected[key].as_str(),
                Some(QUERY_INSTRUCTION_PREFIX),
                "expected.json `{key}` must equal QUERY_INSTRUCTION_PREFIX byte-for-byte"
            );
        }
    }

    #[test]
    fn read_scheme_defaults_to_raw_when_meta_key_missing() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "DELETE FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
            [],
        )
        .unwrap();
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Raw);
    }

    #[test]
    fn migration_seeds_wisdom_active_scheme_raw() {
        let conn = open_in_memory().unwrap();
        let value: String = conn
            .query_row(
                "SELECT value FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "raw");
        // V27's column and meta seed are ungated (they apply on every open,
        // rooted or not). The STAMP is gated on V22, which defers on a
        // rootless test open — so a fresh in-memory brain caps at 21.
        let version: i64 = conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 21);
        let column: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('llm_wiki_entries') \
                 WHERE name = 'embed_scheme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(column, 1);
    }

    #[test]
    fn unknown_scheme_is_hard_error() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "UPDATE llm_wiki_meta SET value = 'some_future_scheme' \
             WHERE key = 'wisdom_active_scheme'",
            [],
        )
        .unwrap();
        let err = read_scheme(&conn).unwrap_err();
        assert!(err.to_string().contains("fail-closed"), "{err}");
    }

    #[test]
    fn floor_key_for_both_schemes() {
        let model = "external:qwen/qwen3-embedding-4b";
        assert_eq!(floor_key_for(model, Scheme::Raw), model);
        assert_eq!(
            floor_key_for(model, Scheme::Instr1),
            "external:qwen/qwen3-embedding-4b:instr1"
        );
    }

    #[test]
    fn reader_scheme_degrades_to_raw_on_pre_v27_shape() {
        // A bare connection with a pre-V27 `llm_wiki_entries` (no
        // `embed_scheme` column) and no meta table: a generic reader must
        // degrade to raw, not fail on the missing migration artifacts.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE llm_wiki_entries (id TEXT PRIMARY KEY, embedding_blob BLOB);",
        )
        .unwrap();
        assert_eq!(read_scheme_for_reader(&conn).unwrap(), Scheme::Raw);
    }

    #[test]
    fn reader_scheme_keeps_the_table_shape() {
        // Pre-V27: `None` (no column → readers omit the filter, embed raw).
        let bare = Connection::open_in_memory().unwrap();
        bare.execute_batch(
            "CREATE TABLE llm_wiki_entries (id TEXT PRIMARY KEY, embedding_blob BLOB);",
        )
        .unwrap();
        assert_eq!(reader_scheme(&bare).unwrap(), None);
        assert_eq!(scheme_filter_sql(None), "");
        // V27+: the active scheme, and the filter binds its stored form.
        let conn = open_in_memory().unwrap();
        assert_eq!(reader_scheme(&conn).unwrap(), Some(Scheme::Raw));
        assert_eq!(
            scheme_filter_sql(Some(Scheme::Instr1)),
            " AND embed_scheme = 'instr1'"
        );
    }

    #[test]
    fn doc_text_for_scheme_raw_is_verbatim_and_instr1_is_the_write_text() {
        assert_eq!(doc_text_for_scheme("T", "B", Scheme::Raw), "T\n\nB");
        assert_eq!(
            doc_text_for_scheme("T", "B", Scheme::Instr1),
            doc_text_for_entry("T", "B"),
            "the WRITE text is exactly the instr1 doc text"
        );
    }

    #[test]
    fn reader_scheme_fail_closed_on_v27_shape_with_unknown_value() {
        // V27+ shape: `read_scheme_for_reader` is exactly `read_scheme` —
        // an unknown meta value is a hard error, never a raw fallback.
        let conn = open_in_memory().unwrap();
        conn.execute(
            "UPDATE llm_wiki_meta SET value = 'some_future_scheme' \
             WHERE key = 'wisdom_active_scheme'",
            [],
        )
        .unwrap();
        let err = read_scheme_for_reader(&conn).unwrap_err();
        assert!(err.to_string().contains("fail-closed"), "{err}");
    }

    #[test]
    fn reader_scheme_resolves_active_scheme_on_v27_shape() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "UPDATE llm_wiki_meta SET value = 'instr1' \
             WHERE key = 'wisdom_active_scheme'",
            [],
        )
        .unwrap();
        assert_eq!(read_scheme_for_reader(&conn).unwrap(), Scheme::Instr1);
    }

    #[test]
    fn both_floor_keys_are_calibrated() {
        assert_eq!(
            crate::wisdom_match::gate_floor("external:qwen/qwen3-embedding-4b"),
            Some(0.70)
        );
        assert_eq!(
            crate::wisdom_match::gate_floor("external:qwen/qwen3-embedding-4b:instr1"),
            Some(0.64)
        );
    }

    // -------------------------------------------------------------------------
    // activate_instr1 (issue #265, plan Task 4): refusal / atomic flip /
    // idempotence / fail-closed target validation.
    // -------------------------------------------------------------------------

    fn seed_with_blob(conn: &Connection, id: &str, scheme: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embed_scheme, embedding
             ) VALUES (?1, 'ent-1', 'T', 'B', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0,
                       NULL, x'00000000', ?2, NULL)",
            params![id, scheme],
        )
        .unwrap();
    }

    fn active_scheme_value(conn: &Connection) -> String {
        conn.query_row(
            "SELECT value FROM llm_wiki_meta WHERE key = ?1",
            [ACTIVE_SCHEME_META_KEY],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn activate_refuses_while_unstamped_rows_remain() {
        let conn = open_in_memory().unwrap();
        seed_with_blob(&conn, "fact_raw", SCHEME_RAW);
        assert_eq!(
            activate_instr1(&conn, WRITE_SCHEME).unwrap(),
            ActivateOutcome::Refused { outstanding: 1 }
        );
        // The IMMEDIATE transaction is closed on the refusal path too.
        assert!(
            conn.is_autocommit(),
            "refusal must not leave a transaction open"
        );
        // Refusal must not touch the meta value.
        assert_eq!(active_scheme_value(&conn), SCHEME_RAW);
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Raw);
    }

    #[test]
    fn activate_succeeds_atomically_when_raw_count_is_zero() {
        let conn = open_in_memory().unwrap();
        // Only instr1-stamped rows and scheme-agnostic NULL blobs: cutover OK.
        seed_with_blob(&conn, "fact_done", WRITE_SCHEME);
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embed_scheme, embedding
             ) VALUES ('fact_null', 'ent-1', 'T', 'B', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0,
                       NULL, NULL, 'raw', NULL)",
            [],
        )
        .unwrap();

        assert_eq!(
            activate_instr1(&conn, WRITE_SCHEME).unwrap(),
            ActivateOutcome::Activated
        );
        assert_eq!(active_scheme_value(&conn), WRITE_SCHEME);
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Instr1);
    }

    #[test]
    fn activate_is_idempotent() {
        let conn = open_in_memory().unwrap();
        assert_eq!(
            activate_instr1(&conn, WRITE_SCHEME).unwrap(),
            ActivateOutcome::Activated
        );
        assert_eq!(
            activate_instr1(&conn, WRITE_SCHEME).unwrap(),
            ActivateOutcome::AlreadyActive
        );
        assert!(conn.is_autocommit());
        assert_eq!(active_scheme_value(&conn), WRITE_SCHEME);
    }

    #[test]
    fn activate_holds_the_write_lock_from_count_through_flip() {
        // The precondition and the flip are one IMMEDIATE transaction: while
        // another connection holds the write lock (a writer mid-insert),
        // activate cannot even start — it never sees a stale "zero
        // outstanding" and then flips over a freshly landed raw row.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brain.db");
        let conn = crate::db::connection::open_app_db(&path, None).unwrap();
        let writer = Connection::open(&path).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        seed_with_blob(&writer, "fact_raw_inflight", SCHEME_RAW);
        conn.busy_timeout(std::time::Duration::from_millis(0))
            .unwrap();
        assert!(
            activate_instr1(&conn, WRITE_SCHEME).is_err(),
            "activate must block on the writer's lock, not race it"
        );
        assert!(conn.is_autocommit());
        writer.execute_batch("COMMIT").unwrap();
        // Once the writer commits, its raw row is counted and refuses.
        assert_eq!(
            activate_instr1(&conn, WRITE_SCHEME).unwrap(),
            ActivateOutcome::Refused { outstanding: 1 }
        );
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Raw);
    }

    // ---- #414 open_activation: activate_instr1_on_open (U1-U14, U16) ----

    use crate::embedder::{CloudProvider, EmbedProfile, ExternalEmbedProfile};

    fn oa_ext4b() -> EmbedProfile {
        EmbedProfile::External {
            profile: ExternalEmbedProfile {
                base_url: "http://localhost".into(),
                model: "qwen/qwen3-embedding-4b".into(),
                api_key: None,
            },
        }
    }
    fn oa_nomic() -> EmbedProfile {
        EmbedProfile::Local {
            model: "nomic-embed-code".into(),
        }
    }
    fn oa_voyage() -> EmbedProfile {
        EmbedProfile::Cloud {
            provider: CloudProvider::Voyage,
            model: "voyage-code-3".into(),
            api_key: String::new(),
        }
    }
    fn oa_meta(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT key, value FROM llm_wiki_meta ORDER BY key")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        rows
    }
    fn oa_set_scheme(conn: &Connection, v: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![ACTIVE_SCHEME_META_KEY, v],
        )
        .unwrap();
    }
    fn oa_seed_null_blob(conn: &Connection, id: &str, deleted_at: Option<i64>, blob: bool) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embed_scheme, embedding
             ) VALUES (?1, 'ent-1', 'T', 'B', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0,
                       ?2, CASE WHEN ?3 THEN x'00000000' ELSE NULL END, 'raw', NULL)",
            params![id, deleted_at, blob],
        )
        .unwrap();
    }
    fn oa_on_open(
        conn: &Connection,
        p: EmbedProfile,
        stub: Option<&str>,
    ) -> Result<OpenActivation> {
        activate_instr1_on_open(conn, || Ok(p), stub)
    }

    #[test]
    fn open_activation_u1_empty_raw_calibrated_activates() {
        let conn = open_in_memory().unwrap();
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::Activated {
                gate_key: "external:qwen/qwen3-embedding-4b:instr1".into()
            }
        );
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Instr1);
        assert!(conn.is_autocommit());
    }

    #[test]
    fn open_activation_u2_instr1_rows_plus_null_blob_raw_activates() {
        let conn = open_in_memory().unwrap();
        seed_with_blob(&conn, "done", WRITE_SCHEME);
        oa_seed_null_blob(&conn, "nullblob", None, false);
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::Activated {
                gate_key: "external:qwen/qwen3-embedding-4b:instr1".into()
            }
        );
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Instr1);
    }

    #[test]
    fn open_activation_u3_live_raw_row_skips_unstamped() {
        let conn = open_in_memory().unwrap();
        seed_with_blob(&conn, "live_raw", SCHEME_RAW);
        let before = oa_meta(&conn);
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedUnstampedRows
        );
        assert_eq!(oa_meta(&conn), before);
    }

    #[test]
    fn open_activation_u4_soft_deleted_raw_only_activates() {
        let conn = open_in_memory().unwrap();
        oa_seed_null_blob(&conn, "gone", Some(5), true);
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::Activated {
                gate_key: "external:qwen/qwen3-embedding-4b:instr1".into()
            }
        );
    }

    #[test]
    fn open_activation_u5_uncalibrated_skips() {
        let conn = open_in_memory().unwrap();
        let before = oa_meta(&conn);
        assert_eq!(
            oa_on_open(&conn, oa_nomic(), None).unwrap(),
            OpenActivation::SkippedProfileUncalibrated {
                gate_key: "local:nomic-embed-code:instr1".into()
            }
        );
        assert_eq!(oa_meta(&conn), before);
        assert_eq!(
            oa_on_open(&conn, oa_voyage(), None).unwrap(),
            OpenActivation::SkippedProfileUncalibrated {
                gate_key: "cloud:voyage:voyage-code-3:instr1".into()
            }
        );
        assert_eq!(oa_meta(&conn), before);
    }

    #[test]
    fn open_activation_u6_profile_load_error_skips() {
        let conn = open_in_memory().unwrap();
        let before = oa_meta(&conn);
        let out = activate_instr1_on_open(&conn, || Err(anyhow!("no config")), None).unwrap();
        assert_eq!(out, OpenActivation::SkippedProfileUnavailable);
        assert_eq!(oa_meta(&conn), before);
    }

    #[test]
    fn open_activation_u7_already_instr1_never_loads_profile() {
        let conn = open_in_memory().unwrap();
        oa_set_scheme(&conn, WRITE_SCHEME);
        let mut called = false;
        let out = activate_instr1_on_open(
            &conn,
            || {
                called = true;
                Ok(oa_ext4b())
            },
            None,
        )
        .unwrap();
        assert_eq!(out, OpenActivation::SkippedAlreadyInstr1);
        assert!(!called, "load_profile must not be called");
    }

    #[test]
    fn open_activation_u8_unknown_stored_scheme_skips_unreadable() {
        let conn = open_in_memory().unwrap();
        oa_set_scheme(&conn, "some_future_scheme");
        let before = oa_meta(&conn);
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedSchemeUnreadable
        );
        assert_eq!(oa_meta(&conn), before);
    }

    #[test]
    fn open_activation_u9_pre_v27_table_skips() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE llm_wiki_entries (id TEXT PRIMARY KEY);")
            .unwrap();
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedPreV27
        );
    }

    #[test]
    #[cfg(unix)] // read-only-dir premise comes from POSIX mode bits (0444)
    fn open_activation_u10_read_only_openers_skip() {
        use rusqlite::OpenFlags;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brain.db");
        let before = {
            let c = crate::db::connection::open_app_db(&path, None).unwrap();
            oa_meta(&c)
        };
        // Case 1: SQLITE_OPEN_READ_ONLY.
        let ro = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(
            oa_on_open(&ro, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedReadOnly
        );
        drop(ro);
        // Case 2: 0444 file, READ_WRITE only (production path).
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
        // Root (CAP_DAC_OVERRIDE) can write a 0444 file; the read-only-open
        // premise only holds for unprivileged users (same skip rule as I9).
        if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
            eprintln!("skipping U10 case 2: running as root, 0444 not enforceable");
            return;
        }
        let rw = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        assert!(rw.is_readonly(rusqlite::DatabaseName::Main).unwrap());
        assert_eq!(
            oa_on_open(&rw, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedReadOnly
        );
        drop(rw);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let again = Connection::open(&path).unwrap();
        assert_eq!(oa_meta(&again), before);
    }

    #[test]
    fn open_activation_u11_steady_state_takes_no_write_lock() {
        let dir = tempfile::tempdir().unwrap();
        let mk = |name: &str| {
            let path = dir.path().join(name);
            let conn = crate::db::connection::open_app_db(&path, None).unwrap();
            (path, conn)
        };
        let lock = |path: &std::path::Path| {
            let w = Connection::open(path).unwrap();
            w.execute_batch("BEGIN IMMEDIATE").unwrap();
            w
        };
        // instr1 brain.
        let (p, c) = mk("a.db");
        oa_set_scheme(&c, WRITE_SCHEME);
        c.busy_timeout(std::time::Duration::from_millis(0)).unwrap();
        let w = lock(&p);
        assert_eq!(
            oa_on_open(&c, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedAlreadyInstr1
        );
        drop(w);
        // uncalibrated brain.
        let (p, c) = mk("b.db");
        c.busy_timeout(std::time::Duration::from_millis(0)).unwrap();
        let w = lock(&p);
        assert!(matches!(
            oa_on_open(&c, oa_nomic(), None).unwrap(),
            OpenActivation::SkippedProfileUncalibrated { .. }
        ));
        drop(w);
        // live raw row.
        let (p, c) = mk("c.db");
        seed_with_blob(&c, "live_raw", SCHEME_RAW);
        c.busy_timeout(std::time::Duration::from_millis(0)).unwrap();
        let w = lock(&p);
        assert_eq!(
            oa_on_open(&c, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedUnstampedRows
        );
        drop(w);
        // flip-eligible: needs the lock -> Err, meta unchanged, autocommit.
        let (p, c) = mk("d.db");
        c.busy_timeout(std::time::Duration::from_millis(0)).unwrap();
        let before = oa_meta(&c);
        let w = lock(&p);
        assert!(oa_on_open(&c, oa_ext4b(), None).is_err());
        assert!(c.is_autocommit());
        assert_eq!(oa_meta(&c), before);
        drop(w);
    }

    #[test]
    fn open_activation_u13_downgrade_refires_or_holds() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::Activated { .. }
        ));
        oa_set_scheme(&conn, SCHEME_RAW);
        assert!(matches!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::Activated { .. }
        ));
        oa_set_scheme(&conn, SCHEME_RAW);
        seed_with_blob(&conn, "live_raw", SCHEME_RAW);
        let before = oa_meta(&conn);
        assert_eq!(
            oa_on_open(&conn, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedUnstampedRows
        );
        assert_eq!(oa_meta(&conn), before);
        assert_eq!(read_scheme(&conn).unwrap(), Scheme::Raw);
    }

    #[test]
    fn open_activation_u14_identity_with_manual_activate() {
        let a = open_in_memory().unwrap();
        let b = open_in_memory().unwrap();
        assert!(matches!(
            oa_on_open(&a, oa_ext4b(), None).unwrap(),
            OpenActivation::Activated { .. }
        ));
        assert_eq!(
            activate_instr1(&b, WRITE_SCHEME).unwrap(),
            ActivateOutcome::Activated
        );
        assert_eq!(oa_meta(&a), oa_meta(&b));
        // Twin refusal: both leave meta unchanged on an unstamped brain.
        let c = open_in_memory().unwrap();
        let d = open_in_memory().unwrap();
        seed_with_blob(&c, "r", SCHEME_RAW);
        seed_with_blob(&d, "r", SCHEME_RAW);
        let before = oa_meta(&c);
        assert_eq!(
            oa_on_open(&c, oa_ext4b(), None).unwrap(),
            OpenActivation::SkippedUnstampedRows
        );
        assert_eq!(
            activate_instr1(&d, WRITE_SCHEME).unwrap(),
            ActivateOutcome::Refused { outstanding: 1 }
        );
        assert_eq!(oa_meta(&c), before);
        assert_eq!(oa_meta(&c), oa_meta(&d));
    }

    #[test]
    fn open_activation_u16_stub_rule() {
        let stub_key = "stub:constant8:instr1";
        for p in [oa_ext4b(), oa_nomic()] {
            let conn = open_in_memory().unwrap();
            assert_eq!(
                oa_on_open(&conn, p, Some("constant8")).unwrap(),
                OpenActivation::Activated {
                    gate_key: stub_key.into()
                }
            );
        }
        let conn = open_in_memory().unwrap();
        assert_eq!(
            oa_on_open(&conn, oa_nomic(), None).unwrap(),
            OpenActivation::SkippedProfileUncalibrated {
                gate_key: "local:nomic-embed-code:instr1".into()
            }
        );
    }

    #[test]
    fn activate_rejects_everything_but_instr1() {
        let conn = open_in_memory().unwrap();
        for target in [SCHEME_RAW, "some_future_scheme", "INSTR1", ""] {
            let err = activate_instr1(&conn, target)
                .expect_err("only instr1 is a valid target (fail-closed)");
            assert!(
                err.to_string().contains("fail-closed"),
                "target {target:?}: {err}"
            );
        }
        // Nothing was flipped.
        assert_eq!(active_scheme_value(&conn), SCHEME_RAW);
    }

    // ---- Q-G1 inverted allowlist guard (spec §6.3 ruling, task 11) ----
    //
    // The 19 known arm-armed read-surface statements (file + locating
    // needle). The guard FAILS when a pin's needle disappears from the
    // production source, or when the pin's whole function window (the
    // statement's `push_str` join semantics) no longer carries an arm
    // token under the segment naming rule: a `{placeholder}` is an arm
    // token when any `_`-segment of its name EXACTLY equals `arm` or
    // `arms` (covers `arm`, `arm_s`, `arm_t`, `forgotten_arm`, `arms_sql`,
    // `temporal_arms`, `outer_arm`; tightened from prefix/suffix matching
    // at tier-4 loop 1 so `{alarm}`/`{farm}`-style names can never match).
    struct Pin {
        file: &'static str,
        needle: &'static str,
        fn_hint: &'static str,
    }

    const READ_SURFACE_PINS: &[Pin] = &[
        Pin {
            file: "db/connections.rs",
            needle: "SELECT e.id, e.name, e.entity_type FROM live_entities e",
            fn_hint: "get_entity_connections",
        },
        Pin {
            file: "db/entities.rs",
            needle: "SELECT e.entity_id, COUNT(*) FROM llm_wiki_entries e WHERE e.deleted_at IS NULL",
            fn_hint: "batched_cluster_counts",
        },
        Pin {
            file: "db/entities.rs",
            needle: "SELECT id, title, body, tags, confidence, source_type",
            fn_hint: "load_facts",
        },
        Pin {
            file: "librarian/synthesis.rs",
            needle: "SELECT e.id, e.body FROM llm_wiki_entries e WHERE e.entity_id IN",
            fn_hint: "load_candidate_entities",
        },
        Pin {
            file: "tool_dispatch.rs",
            needle: "SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence, e.source_type, e.okf_verified",
            fn_hint: "rank_wiki_entries_at",
        },
        Pin {
            file: "tool_dispatch.rs",
            needle: "e.entity_id = ?1 OR e.id = ?1",
            fn_hint: "dispatch_curated_get_wiki_entry_at",
        },
        Pin {
            file: "tool_dispatch.rs",
            needle: "e.tags LIKE '%' || ?1 || '%'",
            fn_hint: "dispatch_curated_get_wiki_entry_at",
        },
        Pin {
            file: "wiki_graph.rs",
            needle: "SELECT e.id, e.entity_id, e.title, e.embedding_blob",
            fn_hint: "wiki_search_in_scheme_at",
        },
        Pin {
            file: "wiki_graph.rs",
            needle: "SELECT e.id, e.title, e.entity_id FROM llm_wiki_entries e WHERE e.id = ?1",
            fn_hint: "load_live_entry",
        },
        Pin {
            file: "wiki_graph.rs",
            needle: "e.edge_type, t.id, t.title",
            fn_hint: "fetch_outbound_neighbors",
        },
        Pin {
            file: "wiki_graph.rs",
            needle: "e.edge_type, s.id, s.title",
            fn_hint: "fetch_inbound_neighbors",
        },
        Pin {
            file: "wiki_graph.rs",
            needle: "SELECT 1 FROM llm_wiki_entries e WHERE e.id = ?1",
            fn_hint: "live_entry_exists",
        },
        Pin {
            file: "wisdom_brief.rs",
            needle: "SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence, {st}",
            fn_hint: "build_brief_in",
        },
        Pin {
            file: "wisdom_brief.rs",
            needle: "SELECT e.id, e.title, e.body, e.area FROM llm_wiki_entries",
            fn_hint: "build_brief_in",
        },
        Pin {
            file: "wisdom_match.rs",
            needle: "SELECT e.title, e.body, e.source_type, {kind_col}",
            fn_hint: "load_item",
        },
        Pin {
            file: "tools/queries.rs",
            needle: "SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence, e.updated_at, {source_type}",
            fn_hint: "rank_wiki_entries_at",
        },
        Pin {
            file: "tools/queries.rs",
            needle: "e.deleted_at IS NULL AND e.entity_id = ?1",
            fn_hint: "wiki_entry_sql_at",
        },
        Pin {
            file: "tools/queries.rs",
            needle: "e.tags LIKE '%' || ?1 || '%'",
            fn_hint: "wiki_entry_sql_at",
        },
        Pin {
            file: "tools/queries.rs",
            needle: "SELECT e.id, e.entity_id, e.title, e.body, e.confidence, e.updated_at, {extra_cols}",
            fn_hint: "wiki_rows",
        },
    ];

    /// An arm token under the segment naming rule: some `_`-segment of the
    /// `{placeholder}` name EXACTLY equals `arm` or `arms` (tier-4 fold
    /// NIT-2 — prefix/suffix matching also caught `{alarm}`, `{farm}`;
    /// exact segment equality cannot).
    fn arm_token_in(text: &str) -> Option<String> {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                let Some(end) = text[i + 1..].find('}') else {
                    i += 1;
                    continue;
                };
                let name = &text[i + 1..i + 1 + end];
                if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    for seg in name.split('_') {
                        if seg == "arm" || seg == "arms" {
                            return Some(name.to_string());
                        }
                    }
                }
                i += 1 + end;
                continue;
            }
            i += 1;
        }
        None
    }

    /// `(fn name, start line, end line inclusive)` for every `fn` item, a
    /// statement's whole window (push_str-built statements join here).
    /// NOTE: a `const`, `static` or `impl` header sitting between two `fn`
    /// items is absorbed into the PREVIOUS fn's window (the end is the next
    /// `fn` with equal or lower indent). Harmless today — those items carry
    /// no pinned statements — but worth knowing before trusting window ends.
    fn fn_windows(src: &str) -> Vec<(String, usize, usize)> {
        let lines: Vec<&str> = src.lines().collect();
        let mut starts: Vec<(String, usize, usize)> = Vec::new(); // name, line, indent
        for (i, l) in lines.iter().enumerate() {
            let trimmed = l.trim_start();
            let indent = l.len() - trimmed.len();
            let body = trimmed
                .strip_prefix("pub(crate) ")
                .or_else(|| trimmed.strip_prefix("pub "))
                .unwrap_or(trimmed);
            let body = body.strip_prefix("async ").unwrap_or(body);
            if body.starts_with("fn ") && body.contains('(') {
                let rest = &body[3..];
                if let Some(name) = rest
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                {
                    if !name.is_empty() {
                        starts.push((name.to_string(), i + 1, indent));
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (idx, (name, start, indent)) in starts.iter().enumerate() {
            let end = starts[idx + 1..]
                .iter()
                .find(|(_, _, ind)| ind <= indent)
                .map(|(_, s, _)| s - 1)
                .unwrap_or(lines.len());
            out.push((name.clone(), *start, end));
        }
        out
    }

    /// `(crate-relative path, source)` for both crates' production source:
    /// `src-tauri/src` AND `tools/src`.
    fn both_crates_sources() -> Vec<(String, String)> {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut out = Vec::new();
        for (root, prefix) in [
            (manifest.join("src"), ""),
            (manifest.join("../tools/src"), "tools/"),
        ] {
            let mut files = Vec::new();
            collect_rs_files(&root, &mut files);
            files.sort();
            for file in files {
                if let Ok(content) = std::fs::read_to_string(&file) {
                    // Windows-safe pin keys (CodeRabbit round-1 fold
                    // 4731900071): the pin table keys paths with `/`
                    // separators, and `to_string_lossy` yields `\` on
                    // Windows — rebuild the relative path from COMPONENTS
                    // joined with `/` so the keys match on every host.
                    let rel = file
                        .strip_prefix(&root)
                        .unwrap_or(&file)
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().to_string())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.push((format!("{prefix}{rel}"), content));
                }
            }
        }
        out
    }

    /// The receiver ident of a `push_str(` call on this line, if any:
    /// `sql.push_str(...)` → `Some("sql")`.
    fn push_str_ident(line: &str) -> Option<String> {
        let idx = line.find(".push_str(")?;
        let name: String = line[..idx]
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }

    /// The builder ident of the statement whose anchor literal starts on
    /// `anchor_line`: the receiver of an `<ident>.push_str(` call on or up to
    /// 3 lines above the anchor, else the `let <ident>` binding the anchor
    /// is an argument of (also up to 3 lines above).
    fn statement_ident(src_lines: &[&str], anchor_line: usize) -> Option<String> {
        let start = anchor_line.saturating_sub(3).max(1);
        let window = &src_lines[start - 1..anchor_line.min(src_lines.len())];
        window
            .iter()
            .rev()
            .find_map(|l| push_str_ident(l))
            .or_else(|| {
                window.iter().rev().find_map(|l| {
                    let t = l.trim_start();
                    let rest = t.strip_prefix("let ")?;
                    let rest = rest.strip_prefix("mut ").unwrap_or(rest);
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    if name.is_empty() {
                        None
                    } else {
                        Some(name)
                    }
                })
            })
    }

    /// Fold n1 companion check: a pin's needle must match EXACTLY ONE
    /// literal in its file (the guard anchors on the FIRST match, so a
    /// second literal sharing the needle would go unguarded silently).
    fn needle_uniqueness_failures(files: &[(String, String)]) -> Vec<String> {
        let mut failures = Vec::new();
        for pin in READ_SURFACE_PINS {
            let Some((_, content)) = files.iter().find(|(rel, _)| rel == pin.file) else {
                continue; // FILE MISSING is already reported by the main guard
            };
            let test_line = test_module_line(content);
            let hits = string_literals(content)
                .into_iter()
                .filter(|l| l.line < test_line && l.text.contains(pin.needle))
                .count();
            if hits > 1 {
                failures.push(format!(
                    "{} ({}): needle matches {} literals — AMBIGUOUS ANCHOR (the guard checks only the first); rename one literal or re-needle the pin",
                    pin.file, pin.fn_hint, hits
                ));
            }
        }
        failures
    }

    /// Run the allowlist guard over `(rel path, source)` pairs. Returns one
    /// failure line per pin that disappeared or lost its arm token.
    /// NOTE: this read-surface guard lives in `embed_scheme.rs` only to
    /// reuse the helpers already here (`string_literals`, `test_module_line`,
    /// `collect_rs_files`); nothing about embed-scheming is implied.
    fn allowlist_guard_failures(files: &[(String, String)]) -> Vec<String> {
        let mut failures = Vec::new();
        for pin in READ_SURFACE_PINS {
            let Some((_, content)) = files.iter().find(|(rel, _)| rel == pin.file) else {
                failures.push(format!(
                    "{} ({}): FILE MISSING from production source",
                    pin.file, pin.fn_hint
                ));
                continue;
            };
            let test_line = test_module_line(content);
            let lits = string_literals(content)
                .into_iter()
                .filter(|l| l.line < test_line)
                .collect::<Vec<_>>();
            let Some(anchor) = lits.iter().find(|l| l.text.contains(pin.needle)) else {
                failures.push(format!(
                    "{} ({}): pinned read-surface statement DISAPPEARED — needle not found: {:?}",
                    pin.file, pin.fn_hint, pin.needle
                ));
                continue;
            };
            let Some((fname, _, e)) = fn_windows(content)
                .into_iter()
                .find(|(_, ws, we)| anchor.line >= *ws && anchor.line <= *we)
            else {
                failures.push(format!(
                    "{} ({}): pinned statement's function window not found",
                    pin.file, pin.fn_hint
                ));
                continue;
            };
            // Scope to the pinned STATEMENT (review M1/m1–m3): the anchor
            // literal plus only its own `push_str(...)` continuation
            // literals (the statement-join semantics of the first-attempt
            // scanner, task-11-report.md). Sibling statements and unrelated
            // literals in the same fn — log strings, decoy `{…arm…}`
            // placeholders, another SELECT — must NOT satisfy the checks
            // below; every SQL statement in this crate is otherwise a
            // single literal (see `string_literals`).
            let src_lines: Vec<&str> = content.lines().collect();
            // The statement's builder ident: `<ident>` if the anchor sits in
            // (or just under) a `let <ident> =` binding or an `<ident>.push_str(`
            // call. Continuations are credited only when they are arguments of
            // a `push_str` on THAT ident (fold n1 — the old text-based check
            // credited any literal near any `push_str(`, even one writing a
            // different buffer).
            let stmt_ident = statement_ident(&src_lines, anchor.line);
            let mut window_lits = vec![anchor.clone()];
            for lit in lits
                .iter()
                .skip_while(|l| l.line != anchor.line)
                .skip(1)
                .take_while(|l| l.line <= e)
            {
                // A continuation literal is an argument of the NEAREST
                // `<ident>.push_str(` call at or above its own line (within
                // 3 lines). The anchor's own line is EXCLUDED from the
                // look-back so a decoy literal that merely follows the
                // anchor's call (an `eprintln!`, another buffer's
                // `push_str`) is not credited with the anchor's ident.
                let start = lit.line.saturating_sub(3).max(1);
                let nearest = src_lines[start - 1..lit.line.min(src_lines.len())]
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(i, _)| start + i != anchor.line)
                    .find_map(|(_, l)| push_str_ident(l));
                let is_push_str_cont = matches!(
                    (&stmt_ident, &nearest),
                    (Some(stmt), Some(recv)) if stmt == recv
                );
                if !is_push_str_cont {
                    break;
                }
                window_lits.push(lit.clone());
            }
            let window: String = window_lits
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let reads_surface = window.contains("SELECT")
                && window.contains("llm_wiki_entries")
                && window.contains("deleted_at IS NULL")
                && window.contains("WHERE");
            if !reads_surface {
                failures.push(format!(
                    "{} ({}): pinned statement at line {} no longer reads llm_wiki_entries with deleted_at IS NULL",
                    pin.file, pin.fn_hint, anchor.line
                ));
                continue;
            }
            if arm_token_in(&window).is_some() {
                if fname != pin.fn_hint {
                    failures.push(format!(
                        "{} ({}): needle now lives in fn `{fname}` — pin drifted, re-locate",
                        pin.file, pin.fn_hint
                    ));
                }
            } else {
                failures.push(format!(
                    "{} ({}): pinned read-surface statement at line {} LOST ITS ARM TOKEN — no {{placeholder}} with an `arm` `_`-segment in the statement",
                    pin.file, pin.fn_hint, anchor.line
                ));
            }
        }
        failures
    }

    #[test]
    fn qg1_allowlist_every_pinned_read_surface_statement_is_found_and_armed() {
        let files = both_crates_sources();
        let mut failures = allowlist_guard_failures(&files);
        // Fold n1: an ambiguous needle silently leaves the second matching
        // statement unguarded (the anchor is the first literal with the
        // needle). Every pin must match exactly one literal per file.
        failures.extend(needle_uniqueness_failures(&files));
        assert!(
            failures.is_empty(),
            "Q-G1 allowlist guard tripped at:\n  {}\n\
             A pinned read-surface statement disappeared or lost its arm \
             token (temporal_arms_sql / temporal_arms_sql_for_alias / \
             entry_not_forgotten_arm(_for) / forgotten_entry_arm). Restore \
             the arm or re-rule with the owner.",
            failures.join("\n  ")
        );
    }

    #[test]
    fn qg1_segment_rule_exact_arm_arms_segments_only() {
        // Tier-4 fold NIT-2 fixture: a placeholder is an arm token only
        // when a `_`-segment EXACTLY equals `arm`/`arms`. `{alarm}` /
        // `{farm}` (which end with "arm" as a whole or via prefix/suffix
        // matching) are NOT tokens; the validated exact-segment shapes
        // still are.
        let not_tokens = ["{alarm}", "{farm}", "{arming}", "{disarm}", "{armada_x}"];
        for name in not_tokens {
            assert!(
                arm_token_in(&format!("SELECT 1 -- {name}")).is_none(),
                "{name} must NOT be an arm token under the exact-segment rule"
            );
        }
        for name in [
            "{arm}",
            "{arms}",
            "{arm_s}",
            "{forgotten_arm}",
            "{outer_arm}",
            "{temporal_arms}",
        ] {
            assert!(
                arm_token_in(&format!("SELECT 1 -- {name}")).is_some(),
                "{name} must remain an arm token under the exact-segment rule"
            );
        }
    }

    #[test]
    fn qg1_guard_catches_a_pinned_statement_losing_its_arm_token() {
        // RED-honesty fixture (test-local only): the needle exists but the
        // statement's window carries no arm token → the guard must fail it.
        let fixture = r#"
            fn get_entity_connections() -> String {
                format!(
                    "SELECT e.id, e.name, e.entity_type FROM live_entities e \
                     JOIN llm_wiki_entries t WHERE t.deleted_at IS NULL AND e.id != ?1"
                )
            }
        "#;
        let files = vec![("db/connections.rs".to_string(), fixture.to_string())];
        let failures = allowlist_guard_failures(&files);
        assert!(
            failures
                .iter()
                .any(|f| f.contains("LOST ITS ARM TOKEN") && f.contains("get_entity_connections")),
            "guard did not catch the arm-loss fixture: {failures:?}"
        );
    }

    #[test]
    fn qg1_guard_catches_one_statement_losing_its_arm_among_two_in_a_fn() {
        // RED-honesty fixture (review M1/m1/m2, test-local only): a fn with
        // TWO pinned statements — the first keeps `{arm}`, the second loses
        // it, and an unrelated log string in between carries a decoy
        // `{forgotten_arm}` placeholder. The guard must fail the SECOND
        // statement (by needle + line), and must NOT be satisfied by the
        // sibling's arm or the decoy placeholder.
        let fixture = r#"
            fn dispatch_curated_get_wiki_entry_at() -> String {
                let a = format!(
                    "SELECT e.body, 0 AS position FROM llm_wiki_entries e
                     WHERE e.deleted_at IS NULL AND (e.entity_id = ?1 OR e.id = ?1){arm}"
                );
                eprintln!("arm sweep done: {forgotten_arm}");
                let b = format!(
                    "SELECT e.body, 0 AS position FROM llm_wiki_entries e
                     WHERE e.deleted_at IS NULL
                       AND (e.title LIKE '%' || ?1 || '%'
                            OR e.tags LIKE '%' || ?1 || '%')
                     ORDER BY e.updated_at"
                );
                format!("{a}{b}")
            }
        "#;
        let files = vec![("tool_dispatch.rs".to_string(), fixture.to_string())];
        let failures = allowlist_guard_failures(&files);
        // Statement B is the one that lost its arm: its literal starts on the
        // line right after `let b = format!(`.
        let b_line = fixture
            .lines()
            .position(|l| l.contains("let b = format!("))
            .unwrap()
            + 2;
        let arm_loss = failures.iter().find(|f| f.contains("LOST ITS ARM TOKEN"));
        assert!(
            arm_loss.is_some_and(|f| {
                f.contains("dispatch_curated_get_wiki_entry_at")
                    && f.contains(&format!("at line {b_line}"))
            }),
            "guard did not catch the ONE statement that lost its arm (sibling arm and decoy placeholder must not satisfy it): {failures:?}"
        );
    }

    #[test]
    fn qg1_guard_catches_a_statement_losing_deleted_at_null_while_sibling_keeps_it() {
        // RED-honesty fixture (review m3, test-local only): a fn with TWO
        // pinned statements — the sibling keeps `deleted_at IS NULL`, but the
        // pinned statement drops it (arm kept). The guard must fail THAT
        // statement, not be satisfied by the sibling's predicate.
        let fixture = r#"
            fn wiki_entry_sql_at() -> String {
                let a = format!(
                    "SELECT e.body, 0 AS position FROM llm_wiki_entries e
                     WHERE e.deleted_at IS NULL AND e.entity_id = ?1{arms_sql}"
                );
                let b = format!(
                    "SELECT e.body, 0 AS position FROM llm_wiki_entries e
                     WHERE e.entity_id = ?1 AND (e.tags LIKE '%' || ?1 || '%'){arms_sql}"
                );
                format!("{a}{b}")
            }
        "#;
        let files = vec![("tools/queries.rs".to_string(), fixture.to_string())];
        let failures = allowlist_guard_failures(&files);
        // Statement B is the one that lost `deleted_at IS NULL`: its literal
        // starts on the line right after `let b = format!(`.
        let b_line = fixture
            .lines()
            .position(|l| l.contains("let b = format!("))
            .unwrap()
            + 2;
        let surface = failures
            .iter()
            .find(|f| f.contains("no longer reads llm_wiki_entries"));
        assert!(
            surface.is_some_and(|f| {
                f.contains("wiki_entry_sql_at") && f.contains(&format!("at line {b_line}"))
            }),
            "guard did not catch the statement that lost deleted_at IS NULL (sibling predicate must not satisfy it): {failures:?}"
        );
    }

    #[test]
    fn qg1_guard_ignores_decoy_placeholders_after_a_push_str_anchor() {
        // RED-honesty fixture (fold n1, test-local only): the anchor is
        // built with `sql.push_str(...)` and carries NO arm token. Right
        // after it sit TWO decoys carrying `{forgotten_arm}` — an
        // `eprintln!` and a push_str on a DIFFERENT buffer (`log`). The old
        // text-based continuation check credited either; the guard must
        // report the statement as having LOST ITS ARM TOKEN.
        let fixture = r#"
            fn rank_wiki_entries_at() -> String {
                let mut sql = String::new();
                sql.push_str("SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence, e.source_type, e.okf_verified FROM llm_wiki_entries e WHERE e.deleted_at IS NULL");
                let mut log = String::new();
                log.push_str("arm sweep: {forgotten_arm}");
                eprintln!("{log}");
                sql
            }
        "#;
        let files = vec![("tool_dispatch.rs".to_string(), fixture.to_string())];
        let failures = allowlist_guard_failures(&files);
        assert!(
            failures
                .iter()
                .any(|f| f.contains("LOST ITS ARM TOKEN") && f.contains("rank_wiki_entries_at")),
            "guard was satisfied by a decoy {{forgotten_arm}} on a different buffer/format call: {failures:?}"
        );
    }

    #[test]
    fn qg1_guard_credits_a_genuine_same_ident_push_str_continuation() {
        // RED-honesty teeth (fold n1, test-local only): the anchor literal
        // has no arm, but its OWN continuation on the SAME `sql` buffer
        // genuinely carries `{forgotten_arm}` — while a decoy push_str on a
        // different buffer (`log`) sits in between. The guard must credit
        // the same-ident continuation (no arm-loss failure for this fn).
        let fixture = r#"
            fn rank_wiki_entries_at() -> String {
                let mut sql = String::new();
                sql.push_str("SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence, e.source_type, e.okf_verified FROM llm_wiki_entries e WHERE e.deleted_at IS NULL");
                sql.push_str(" AND e.entity_id{forgotten_arm}");
                let mut log = String::new();
                log.push_str("arm sweep: {decoy_not_an_arm_token}");
                eprintln!("{log}");
                sql
            }
        "#;
        // CodeRabbit round-1 fold (finding 4731900088): run the guard over
        // the REAL production sources with ONLY `tool_dispatch.rs` swapped
        // for the fixture, and require NO diagnostic AT ALL for the target
        // pin (`rank_wiki_entries_at`) — filtering only on "LOST ITS ARM
        // TOKEN" would mask a DISAPPEARED result (a drifted pin reports
        // under a different message). Any failure naming the pin fails.
        let mut files = both_crates_sources();
        files.retain(|(rel, _)| rel != "tool_dispatch.rs");
        files.push(("tool_dispatch.rs".to_string(), fixture.to_string()));
        let failures = allowlist_guard_failures(&files);
        assert!(
            !failures
                .iter()
                .any(|f| f.contains("rank_wiki_entries_at")),
            "guard must credit the anchor's own same-ident push_str continuation with NO diagnostic for the pinned fn: {failures:?}"
        );
    }

    #[test]
    fn qg1_guard_reports_an_ambiguous_needle_matching_two_literals() {
        // RED-honesty fixture (fold n1 needle-uniqueness, test-local only):
        // the same needle appears in TWO literals of one file. The guard
        // anchors on the first, so the second statement would go unguarded
        // — the uniqueness check must report the ambiguity.
        let stmt = "SELECT e.id, e.name, e.entity_type FROM live_entities e";
        let fixture = format!(
            r#"
            fn get_entity_connections() -> String {{
                format!("{stmt} JOIN llm_wiki_entries t WHERE t.deleted_at IS NULL{{arm}}")
            }}

            fn get_entity_connections_copy() -> String {{
                format!("{stmt} JOIN llm_wiki_entries t WHERE x = ?1")
            }}
        "#
        );
        let files = vec![("db/connections.rs".to_string(), fixture)];
        let failures = needle_uniqueness_failures(&files);
        assert!(
            failures
                .iter()
                .any(|f| f.contains("AMBIGUOUS ANCHOR") && f.contains("matches 2 literals")),
            "guard did not report the duplicated needle: {failures:?}"
        );
    }

    #[test]
    fn qg1_no_pin_needle_matches_more_than_one_literal_in_its_file() {
        let failures = needle_uniqueness_failures(&both_crates_sources());
        assert!(
            failures.is_empty(),
            "ambiguous pin needles (the guard checks only the FIRST matching literal):\n  {}",
            failures.join("\n  ")
        );
    }

    #[test]
    fn qg1_guard_catches_a_pinned_statement_disappearing() {
        // RED-honesty fixture (test-local only): the needle is gone from the
        // production source → the guard must report the disappearance.
        let fixture = r#"
            fn get_entity_connections() -> String {
                "SELECT 1 FROM other_table WHERE x = ?1".to_string()
            }
        "#;
        let files = vec![("db/connections.rs".to_string(), fixture.to_string())];
        let failures = allowlist_guard_failures(&files);
        assert!(
            failures
                .iter()
                .any(|f| f.contains("DISAPPEARED") && f.contains("get_entity_connections")),
            "guard did not catch the disappearance fixture: {failures:?}"
        );
    }
}

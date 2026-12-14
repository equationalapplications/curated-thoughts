//! Active librarian: after each successful ingest, optionally synthesizes OKF proposals from **current**
//! chunks in SQLite. If chunking strategy (`ast_*`, prose, …) or embeddings change, rebuild chunks with
//! **`bulk_reindex`** (CLI) or the **`queue_full_reindex`** Tauri command (`force_rechunk: true`) before
//! relying on refreshed summaries.

pub mod precedence;
pub mod supersession;
mod synthesis;

use crate::db::queries::get_document_by_path;
use crate::librarian::synthesis::{run_synthesis, AreasVocab, SynthesisMode};
use anyhow::{Context, Result};
use rusqlite::Connection;

pub use synthesis::active_generation_model;
pub(crate) use synthesis::llm_generation_configured;
pub(crate) use synthesis::LlmCompleter;
pub(crate) use synthesis::LlmGenerationReadiness;
pub use synthesis::SynthesisFailure;

pub struct ChunkRow {
    pub id: i64,
    pub entity_id: String,
    pub text: String,
    pub symbol_name: Option<String>,
    pub start_line: i64,
    pub end_line: i64,
    pub tier: String,
    pub path: String,
}

pub fn assemble_librarian_context(chunks: &[ChunkRow]) -> String {
    let mut body = String::new();

    for chunk in chunks {
        let label_key = if chunk.entity_id.is_empty() {
            match chunk.tier.as_str() {
                "user_doc" => "tier_fact",
                _ => "",
            }
        } else {
            chunk.entity_id.as_str()
        };

        let tier_label = match label_key {
            "tier_fact" => "ANCHOR TRUTH — do not propose modifications to these facts:\n",
            "tier_wisdom" => "CURATED WISDOM — may be updated via Wisdom proposals:\n",
            _ => "WORKING CONTEXT — summarize patterns and flag contradictions only:\n",
        };

        let header = match &chunk.symbol_name {
            Some(sym) => format!(
                "[source: {} | symbol: {} | lines {}-{}]\n",
                chunk.path, sym, chunk.start_line, chunk.end_line
            ),
            None => format!(
                "[source: {} | lines {}-{}]\n",
                chunk.path, chunk.start_line, chunk.end_line
            ),
        };

        body.push_str(tier_label);
        body.push_str(&header);
        body.push_str(&chunk.text);
        body.push_str("\n\n");
    }

    body
}

struct StructuralNeighbor {
    chunk_text: String,
    symbol_name: Option<String>,
    path: String,
    rel_type: String,
    depth: i64,
}

pub(crate) fn build_structural_context(conn: &Connection, source_chunks: &[ChunkRow]) -> String {
    let source_ids: Vec<i64> = source_chunks.iter().map(|c| c.id).collect();
    if source_ids.is_empty() {
        return String::new();
    }

    let entity_id = source_chunks
        .first()
        .map(|c| c.entity_id.as_str())
        .unwrap_or("");
    if entity_id.is_empty() {
        return String::new();
    }

    let mut neighbor_map: std::collections::HashMap<i64, (String, i64)> =
        std::collections::HashMap::new();
    for chunk_id in &source_ids {
        if let Ok(neighbors) = crate::graph::get_both(conn, *chunk_id, entity_id, 1) {
            for n in neighbors {
                let entry = neighbor_map
                    .entry(n.chunk_id)
                    .or_insert((n.rel_type.clone(), n.depth));
                if n.depth < entry.1 {
                    *entry = (n.rel_type, n.depth);
                }
            }
        }
    }

    let source_id_set: std::collections::HashSet<i64> = source_ids.into_iter().collect();
    neighbor_map.retain(|id, _| !source_id_set.contains(id));

    if neighbor_map.is_empty() {
        return String::new();
    }

    let mut sorted_ids: Vec<(i64, String, i64)> = neighbor_map
        .into_iter()
        .map(|(id, (rel, depth))| (id, rel, depth))
        .collect();
    sorted_ids.sort_by_key(|(_, _, depth)| *depth);
    sorted_ids.truncate(5);

    let mut neighbors: Vec<StructuralNeighbor> = Vec::new();
    for (chunk_id, rel_type, depth) in sorted_ids {
        let result = conn.query_row(
            "SELECT c.chunk_text, c.symbol_name, d.path
             FROM chunks c
             JOIN documents d ON d.id = c.doc_id
             WHERE c.id = ?1",
            rusqlite::params![chunk_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        );
        if let Ok((text, sym, path)) = result {
            neighbors.push(StructuralNeighbor {
                chunk_text: text,
                symbol_name: sym,
                path,
                rel_type,
                depth,
            });
        }
    }

    if neighbors.is_empty() {
        return String::new();
    }

    let mut section = String::from(
        "STRUCTURAL CONTEXT — linked via call graph (do not modify; use for impact analysis only):\n"
    );
    for n in &neighbors {
        let header = match &n.symbol_name {
            Some(sym) => format!(
                "[source: {} | symbol: {} | rel: {} | depth: {}]\n",
                n.path, sym, n.rel_type, n.depth
            ),
            None => format!(
                "[source: {} | rel: {} | depth: {}]\n",
                n.path, n.rel_type, n.depth
            ),
        };
        section.push_str(&header);
        section.push_str(&n.chunk_text);
        section.push_str("\n\n");
    }

    section
}

/// The spellings `source_path` can be matched under: itself and, for an
/// absolute key inside the configured vault, its vault-relative form.
fn source_path_candidates(conn: &Connection, source_path: &str) -> Vec<String> {
    // B1 round 2: `documents.path` is the CANONICAL ABSOLUTE key in every
    // regime now, while V25's `folder_rules` rows are vault-relative — so an
    // absolute source path is FIRST relativized against the configured vault
    // root (canonicalized, same derivation family as the key sites) and both
    // forms walk the literal ancestor prefixes. Relative inputs behave
    // exactly as before; a root that is unconfigured/unresolvable degrades to
    // the absolute-only walk (default summarize), never an error.
    let mut candidates: Vec<String> = vec![source_path.to_string()];
    if std::path::Path::new(source_path).is_absolute() {
        // The root comes from the config.json BESIDE this connection's own
        // brain.db — the same brain the kick/librarian leg is running
        // against — canonicalized (same derivation family as the key sites).
        // Never the live user-config resolver (issue #178 test guard), and
        // pathless/in-memory connections (tests, ephemeral conns) skip
        // relativization and behave exactly as before.
        let root = conn
            .path()
            .filter(|p| !p.is_empty())
            .and_then(|p| {
                std::path::Path::new(p)
                    .parent()
                    .map(|dir| dir.to_path_buf())
            })
            .map(|dir| crate::retrieval::brain_paths_for(&dir).config_path)
            .and_then(|cfg| {
                crate::vault::config::VaultConfig::new(cfg)
                    .vault_root()
                    .ok()
                    .flatten()
            })
            .and_then(|root| root.canonicalize().ok());
        if let Some(root) = root {
            if let Ok(rel) = std::path::Path::new(source_path).strip_prefix(&root) {
                candidates.push(rel.to_string_lossy().into_owned());
            }
            // WI-B follow-up (rust-macos CI 2026-12-14): also try the input's
            // CANONICAL spelling against the canonicalized root. The raw
            // spelling above loses when the two sides disagree on symlinked
            // prefixes — macOS TempDir paths (`/var/...` under the
            // `/private/var` symlink), symlinked vault roots, CLI-supplied
            // paths — and the miss silently degrades the V25 synthesize lane
            // to the default `summarize` (3 rust-macos `--test pipeline`
            // failures at e703ebec once WI-B's mode gate made the all-dropped
            // classification mode-dependent). The canonical pair is the same
            // derivation family `documents.path` keys come from. A source
            // path that does not (yet) exist canonicalizes to nothing and
            // keeps today's raw-only behavior.
            let mut spellings = vec![std::path::Path::new(source_path).to_path_buf()];
            if let Ok(canon) = std::path::Path::new(source_path).canonicalize() {
                spellings.push(canon);
            }
            for spelling in &spellings {
                if let Ok(rel) = spelling.strip_prefix(&root) {
                    let rel = rel.to_string_lossy().into_owned();
                    if !candidates.contains(&rel) {
                        candidates.push(rel);
                    }
                }
            }
        }
    }
    candidates
}

/// True when `source_path` sits in the supersession lane (#346 W3).
pub(crate) fn is_supersession_deposit(conn: &Connection, source_path: &str) -> bool {
    source_path_candidates(conn, source_path).iter().any(|c| {
        c.replace('\\', "/")
            .starts_with(crate::wisdom_deposit::SUPERSESSIONS_PREFIX)
    })
}

pub(crate) fn get_folder_mode(conn: &Connection, source_path: &str) -> (String, bool) {
    let candidates = source_path_candidates(conn, source_path);
    for candidate in &candidates {
        let mut p = std::path::Path::new(candidate);
        loop {
            let dir = p.parent().unwrap_or(p).to_string_lossy().to_string();
            let result = conn.query_row(
                "SELECT librarian_mode, auto_approve FROM folder_rules WHERE folder_path = ?1",
                [&dir],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)),
            );
            if let Ok((mode, auto)) = result {
                return (mode, auto);
            }
            match p.parent() {
                Some(parent) if parent != p => p = parent,
                _ => break,
            }
        }
    }
    ("summarize".to_string(), false)
}

/// Watermark gate: a document is "clean" when its last successful synthesis
/// ran over the current content hash with the current active model. Such a
/// doc is skipped by synthesis (unless `--force`). Deliberately ignores
/// `ingest_runs` — the Task 1 backfill marks pre-watermark indexed docs as
/// clean via `synth_model = 'pre-watermark'`, which never matches an active
/// model name, so those stay dirty until re-synthesized.
pub fn is_doc_clean(
    synth_hash: Option<&str>,
    synth_model: Option<&str>,
    doc_hash: &str,
    active_model: &str,
) -> bool {
    synth_hash == Some(doc_hash) && synth_model == Some(active_model)
}

/// Per-note fact-extraction override (F4): true when the document's
/// frontmatter carries a literal unquoted `wisdom: false`. Stored OKF
/// frontmatter parses `false` to a [`OkfFrontmatterValue::Bool`]; any other
/// value (string `"false"`, `true`, absent) does NOT suppress — the
/// override must be deliberate.
fn note_declares_no_wisdom(content: &str) -> bool {
    // Same opener rule as the chunker's fence strip: an optional UTF-8 BOM
    // may precede `---` (parse_frontmatter requires `---` as line one).
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let (fm, _) = crate::okf::frontmatter::parse_frontmatter(content);
    matches!(
        fm.fields.get("wisdom"),
        Some(crate::okf::types::OkfFrontmatterValue::Bool(false))
    )
}

/// Resolve the ingest tier for a document path from the config of the brain
/// that owns `conn` (cached; see [`crate::config::ingest_policy_for_db`]).
/// Any load problem degrades to [`IngestTier::Full`] — a config read failure
/// must never silently broaden or narrow the extraction policy beyond its
/// shipped behavior.
fn tier_for_doc(conn: &Connection, source_path: &str) -> crate::config::IngestTier {
    crate::config::ingest_policy_for_db(conn.path()).tier_for(source_path, None)
}

pub fn generate_summary(
    conn: &mut Connection,
    source_path: &str,
    model: &str,
    force: bool,
) -> Result<()> {
    generate_summary_inner(conn, source_path, model, force, None)
}

/// Deterministic-host form of [`generate_summary`]: the extraction leg runs
/// against the PROVIDED completer instead of the configured generation
/// provider. Task 9's stated/ capture test seam — the REAL pipeline
/// (gates → chunks → propose → auto-approve → resolve) executes unchanged;
/// only the LLM call site is substituted. Not an agent surface: nothing
/// outside `#[cfg(test)]` passes a completer.
pub(crate) fn generate_summary_with(
    conn: &mut Connection,
    source_path: &str,
    model: &str,
    force: bool,
    completer: &dyn LlmCompleter,
) -> Result<()> {
    generate_summary_inner(conn, source_path, model, force, Some(completer))
}

fn generate_summary_inner(
    conn: &mut Connection,
    source_path: &str,
    model: &str,
    force: bool,
    completer: Option<&dyn LlmCompleter>,
) -> Result<()> {
    let (mode, auto_approve) = get_folder_mode(conn, source_path);

    if mode == "index" {
        return Ok(());
    }

    // F4 tier gate (spec 2026-09-27-vault-ingest-policy): `chunks-only`
    // folders get chunks + embeddings but no fact extraction, so the
    // librarian returns before any LLM work. (`none` folders never reach
    // here with chunks — the pipeline skips them before indexing — but the
    // gate covers them too, e.g. `ct synth` over a stale row.) Fires at
    // proposal creation (the cheapest cut, per the spec's open-question lean).
    if tier_for_doc(conn, source_path).skips_fact_extraction() {
        return Ok(());
    }

    // F4 per-note override: `wisdom: false` in the note's frontmatter
    // suppresses extraction for THIS document regardless of folder tier.
    // Read failures degrade to "extractable" (fail toward current behavior).
    // m5-lite: the content is read ONCE and reused by the hub read below —
    // no second disk read of the same file per synthesis leg.
    let note_content = std::fs::read_to_string(source_path).ok();
    if let Some(content) = &note_content {
        if note_declares_no_wisdom(content) {
            return Ok(());
        }
    }

    // #346 W3: a supersession deposit goes to the fixed rules, never to
    // synthesis, and needs no model. It preempts the `summarize` folder rule
    // only: the extraction opt-outs above still win.
    if is_supersession_deposit(conn, source_path) {
        supersession::apply_supersession_deposit(conn, source_path)?;
        return Ok(());
    }

    let synthesis_mode = match mode.as_str() {
        "synthesize" => SynthesisMode::Synthesize,
        _ => SynthesisMode::Summarize,
    };

    // Task 6 (spec 2026-11-14-areas §6.8.4): read the deposit's hand-written
    // `hub:` frontmatter and resolve it through the Task 3 survivor rule.
    // ANY problem — unreadable file, no wisdom block, unresolved hub —
    // degrades to `absent` (the `note_declares_no_wisdom` reader precedent):
    // UNSCOPED synthesis, never an ingest refusal.
    let deposit_hub = read_deposit_hub_content(conn, source_path, note_content.as_deref());
    // Spec §A.4/§A.5: the deposit's hand-written `kind:` — parsed from the
    // SAME single content read the hub path uses (m5-lite). Out-of-vocab /
    // non-deposit paths degrade to None inside the parser.
    let deposit_kind = note_content
        .as_deref()
        .and_then(|c| deposit_kind_from_content(source_path, c));
    let areas = load_areas_vocab(conn);
    // §6.6: the §6.7 NULL-stamp exemption is keyed on CONFIGURATION, not on
    // the loaded vocabulary — a configured hub whose areas file failed to
    // load must drop (and report) area-bearing facts, never stamp them NULL.
    let areas_configured = wisdom_config_for_conn(conn)
        .map(|c| !c.areas_paths.is_empty())
        .unwrap_or(false);

    let chunks: Vec<ChunkRow> = {
        let mut stmt = conn.prepare("PRAGMA table_info(chunks)")?;
        let mut rows = stmt.query([])?;
        let mut column_names = Vec::new();
        while let Some(row) = rows.next()? {
            column_names.push(row.get::<_, String>(1)?);
        }
        let has_extended_columns = column_names.iter().any(|name| name == "symbol_name")
            && column_names.iter().any(|name| name == "start_line")
            && column_names.iter().any(|name| name == "end_line");

        let mut v = Vec::new();
        if has_extended_columns {
            let mut stmt = conn.prepare(
                "SELECT c.id, c.entity_id, c.chunk_text, c.symbol_name, c.start_line, c.end_line, d.tier, d.path
                 FROM chunks c
                 JOIN documents d ON d.id = c.doc_id
                 WHERE d.path = ?1
                 ORDER BY c.position",
            )?;
            let mut rows = stmt.query([source_path])?;
            while let Some(row) = rows.next()? {
                v.push(ChunkRow {
                    id: row.get(0)?,
                    entity_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    text: row.get(2)?,
                    symbol_name: row.get(3)?,
                    start_line: row.get(4)?,
                    end_line: row.get(5)?,
                    tier: row.get(6)?,
                    path: row.get(7)?,
                });
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT c.id, c.entity_id, c.chunk_text, d.tier, d.path
                 FROM chunks c
                 JOIN documents d ON d.id = c.doc_id
                 WHERE d.path = ?1
                 ORDER BY c.position",
            )?;
            let mut rows = stmt.query([source_path])?;
            while let Some(row) = rows.next()? {
                v.push(ChunkRow {
                    id: row.get(0)?,
                    entity_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    text: row.get(2)?,
                    symbol_name: None,
                    start_line: 1,
                    end_line: 1,
                    tier: row.get(3)?,
                    path: row.get(4)?,
                });
            }
        }
        v
    };

    if chunks.is_empty() {
        return Ok(());
    }

    let trigger_doc_id = get_document_by_path(conn, source_path)?
        .map(|d| d.id)
        .context("source document not found after ingest")?;

    let vault_root = std::path::Path::new(source_path)
        .parent()
        .and_then(|p| p.parent());

    match completer {
        Some(c) => {
            let watermark_model = active_generation_model(model);
            crate::librarian::synthesis::run_synthesis_areas_with_completer(
                conn,
                source_path,
                &chunks,
                trigger_doc_id,
                synthesis_mode,
                auto_approve,
                vault_root,
                c,
                watermark_model.as_str(),
                force,
                deposit_hub.as_deref(),
                deposit_kind.as_deref(),
                &areas,
                areas_configured,
            )
        }
        None => run_synthesis(
            conn,
            source_path,
            &chunks,
            trigger_doc_id,
            model,
            synthesis_mode,
            auto_approve,
            vault_root,
            force,
            deposit_hub.as_deref(),
            deposit_kind.as_deref(),
            &areas,
        ),
    }
}

/// The §11.2 no-owner-signal bucket (Task 6): a deposit whose `hub:` key
/// cannot resolve to a configured repo hub counts here. Read by tests and —
/// in Task 10 — by the measurement fixture.
pub(crate) static DEPOSIT_HUB_UNRESOLVED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// §6.8.5's DISTINCT no-owner bucket: the deposit could not be scoped because
/// the machine has NO wisdom block (or it was dropped fail-closed) — never
/// conflated with `DEPOSIT_HUB_UNRESOLVED` (review m1).
pub(crate) static DEPOSIT_HUB_WISDOM_UNCONFIGURED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// §11.2 buckets are counted ONCE PER DEPOSIT even though both synthesis legs
/// (ingest + librarian kick) re-run `generate_summary_inner` and each re-reads
/// the hub (review m1). Keyed by (bucket, deposit path) for the process's
/// lifetime; a different deposit is a fresh tick.
fn note_deposit_hub_bucket(
    bucket: &'static std::sync::atomic::AtomicUsize,
    deposit_path: &str,
) -> bool {
    static COUNTED: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
        std::sync::Mutex::new(None);
    let key = format!("{bucket:p}|{deposit_path}");
    let inserted = {
        let mut guard = COUNTED.lock().expect("counted-deposits lock poisoned");
        guard
            .get_or_insert_with(std::collections::HashSet::new)
            .insert(key)
    };
    if inserted {
        bucket.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    inserted
}

// Task 10 reads these buckets from the measurement fixture.
#[allow(dead_code)]
pub fn deposit_hub_unresolved_count() -> usize {
    DEPOSIT_HUB_UNRESOLVED.load(std::sync::atomic::Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn wisdom_hub_unconfigured_count() -> usize {
    DEPOSIT_HUB_WISDOM_UNCONFIGURED.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn note_deposit_hub_unresolved(deposit_path: &str) {
    note_deposit_hub_bucket(&DEPOSIT_HUB_UNRESOLVED, deposit_path);
}

pub(crate) fn note_deposit_hub_wisdom_unconfigured(deposit_path: &str) {
    note_deposit_hub_bucket(&DEPOSIT_HUB_WISDOM_UNCONFIGURED, deposit_path);
}

/// The raw `hub:` frontmatter key of a deposit note (§6.8.4 — HAND-WRITTEN
/// by the deposit carrier). Absent or non-string → None; the resolver, not
/// this parser, decides whether the value binds.
pub(crate) fn deposit_hub_from_content(content: &str) -> Option<String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let (fm, _) = crate::okf::frontmatter::parse_frontmatter(content);
    match fm.fields.get("hub") {
        Some(crate::okf::types::OkfFrontmatterValue::String(s)) if !s.trim().is_empty() => {
            Some(s.trim().to_string())
        }
        _ => None,
    }
}

/// The raw `kind:` frontmatter key of a deposit note (spec §A.4 — HAND-WRITTEN
/// by the deposit carrier). Gated FIRST on the deposit path: a `kind:` in a
/// note OUTSIDE the deposit directory never types a fact (INTENT rule 1 — the
/// Active Librarian is the sole writer of brain facts). Absent → None
/// silently. Present but unusable — non-string shape (number, bool, null,
/// list) or empty — or out-of-vocab (matched exactly against
/// [`crate::wisdom_match::KIND_VOCAB`], no case folding or trimming beyond
/// the shared parse convention) → None, with ONE log line naming the
/// offending shape/value (spec §A.4: "ignored AND logged").
pub(crate) fn deposit_kind_from_content(path: &str, content: &str) -> Option<String> {
    if !crate::vault::safe_path::is_deposit_path(path) {
        return None;
    }
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let (fm, _) = crate::okf::frontmatter::parse_frontmatter(content);
    match fm.fields.get("kind") {
        Some(crate::okf::types::OkfFrontmatterValue::String(s)) if !s.trim().is_empty() => {
            let kind = s.trim().to_string();
            if crate::wisdom_match::KIND_VOCAB.contains(&kind.as_str()) {
                Some(kind)
            } else {
                // One-log-line convention: loud stderr like the module's
                // other load-side diagnostics; the fact stays untyped.
                eprintln!("[librarian] deposit kind '{kind}' not in KIND_VOCAB; leaving fact untyped ({path})");
                None
            }
        }
        // dm3 (Fable delta c2): the `_ => None` arm was SILENT, but spec §A.4
        // says a `kind:` that cannot type a fact is "ignored AND logged".
        // Same one-log-line convention as the out-of-vocab arm above; name
        // the offending shape; the fact stays untyped. (Absent — the key
        // simply not being there — stays silent: nothing is being ignored.)
        Some(other) => {
            let shape = match other {
                crate::okf::types::OkfFrontmatterValue::String(_) => "an empty string",
                crate::okf::types::OkfFrontmatterValue::Number(_) => "a number",
                crate::okf::types::OkfFrontmatterValue::Bool(_) => "a boolean",
                crate::okf::types::OkfFrontmatterValue::Null => "null",
                crate::okf::types::OkfFrontmatterValue::StringList(_) => "a list",
            };
            eprintln!(
                "[librarian] deposit kind is {shape}, not a non-empty string; ignored and logged (spec §A.4); leaving fact untyped ({path})"
            );
            None
        }
        None => None,
    }
}

/// The brain config's `wisdom` block for THIS connection, plus every
/// diagnostics line the lenient load produced (M4 ruling: the load report is
/// NEVER discarded — Task 5 ruling 0dc079b7). The config.json beside the
/// brain.db on the connection's own path; pathless connections (tests) fall
/// back to the process brain dir (`CURATED_BRAIN_DIR`-aware, same family as
/// [`crate::config::ingest_policy_for_db`]). Any load failure degrades to
/// (None, reason) — UNSCOPED, never an error.
fn wisdom_config_for_conn_reporting(
    conn: &Connection,
) -> (Option<crate::config::WisdomConfig>, Vec<String>) {
    let brain_dir = conn
        .path()
        .filter(|p| !p.is_empty())
        .and_then(|p| std::path::Path::new(p).parent())
        .map(|dir| dir.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from(crate::get_brain_dir_inner()));
    let paths = crate::retrieval::brain_paths_for(&brain_dir);
    match crate::config::BrainConfig::load_lenient(&paths) {
        Ok(report) => {
            // M4: diagnostics (duplicate-directory drop, relative paths, an
            // unparseable wisdom block) are surfaced as data for the caller
            // to print loudly — never swallowed.
            (report.config.wisdom, report.diagnostics)
        }
        Err(e) => (
            None,
            vec![format!(
                "config.json unreadable; degrading to UNSCOPED (no wisdom block): {e:#}"
            )],
        ),
    }
}

pub(crate) fn wisdom_config_for_conn(conn: &Connection) -> Option<crate::config::WisdomConfig> {
    let (cfg, diagnostics) = wisdom_config_for_conn_reporting(conn);
    for line in &diagnostics {
        // The lib-internal caller convention: load-side diagnostics print
        // LOUDLY to stderr — a silent UNSCOPED degradation is forbidden.
        eprintln!("[librarian] config diagnostic: {line}");
    }
    cfg
}

/// Read + resolve the deposit's `hub:` key (§6.8.4). Returns the RESOLVED
/// surviving hub entity id on success; None (absent) on unreadable file,
/// missing key, no wisdom block, or an unresolved hub (§11.2 bucket tick —
/// `wisdom_unconfigured` for the no-wisdom-block case, m1). m5-lite: callers
/// that already hold the file content pass it via
/// [`read_deposit_hub_content`] instead of forcing a second disk read.
pub(crate) fn read_deposit_hub_content(
    conn: &Connection,
    source_path: &str,
    content: Option<&str>,
) -> Option<String> {
    let content = match content {
        Some(c) => c,
        None => &std::fs::read_to_string(source_path).ok()?,
    };
    let hub_id = deposit_hub_from_content(content)?;
    let Some(cfg) = wisdom_config_for_conn(conn) else {
        note_deposit_hub_wisdom_unconfigured(source_path);
        return None;
    };
    match crate::config::hub_resolver::resolve_hub_id(conn, &cfg, &hub_id) {
        crate::config::hub_resolver::DepositHub::Hub(survivor) => Some(survivor),
        crate::config::hub_resolver::DepositHub::Unconfigured => {
            note_deposit_hub_wisdom_unconfigured(source_path);
            None
        }
        _ => {
            note_deposit_hub_unresolved(source_path);
            None
        }
    }
}

/// NON-COUNTING, non-printing read variant of [`read_deposit_hub_content`]
/// for the STATUS surface (§6.8.5 re-read; task-8 review M3): the same
/// content-parse + resolution, but NO §11.2 bucket tick and NO diagnostic
/// stderr — a status poll must not distort the §11.2 measurement buckets or
/// print per poll. The §11.2 tick belongs to the synthesis/ingest leg only.
pub(crate) fn read_deposit_hub_content_quiet(
    conn: &Connection,
    source_path: &str,
    content: Option<&str>,
) -> Option<String> {
    let content = match content {
        Some(c) => c,
        None => &std::fs::read_to_string(source_path).ok()?,
    };
    let hub_id = deposit_hub_from_content(content)?;
    // Quiet: the lenient load's diagnostics are data for the SYNTHESIS legs
    // to print; the status poll discards them without printing.
    let (cfg, _diagnostics) = wisdom_config_for_conn_reporting(conn);
    match crate::config::hub_resolver::resolve_hub_id(conn, cfg.as_ref()?, &hub_id) {
        crate::config::hub_resolver::DepositHub::Hub(survivor) => Some(survivor),
        _ => None,
    }
}

/// Load the configured hubs' area names (§6.3): one entry per configured
/// `wisdom.areas_paths` key that resolves to a LIVE hub and whose areas file
/// loads — keyed by the RESOLVED survivor id, names read through the Task 3
/// areas-file CACHED LOADER. Never a one-shot serde_yaml read here. Load
/// problems degrade: the hub simply contributes no vocabulary.
pub(crate) fn load_areas_vocab(conn: &Connection) -> AreasVocab {
    let Some(cfg) = wisdom_config_for_conn(conn) else {
        return AreasVocab::new();
    };
    let mut out = AreasVocab::new();
    // m5-lite: §3.3 survivors computed ONCE per synthesis (not per key).
    let survivors = match crate::config::hub_resolver::configured_survivors_checked(conn, &cfg) {
        Ok(s) => s,
        // Fail-closed collision: the block contributes no vocabulary at all.
        Err(_) => return out,
    };
    for (id, path) in &cfg.areas_paths {
        let survivor = match crate::config::hub_resolver::resolve_key_survivor(conn, &survivors, id)
        {
            crate::config::hub_resolver::DepositHub::Hub(s) => s,
            _ => continue,
        };
        if out.contains_key(&survivor) {
            continue;
        }
        if let Ok(file) = crate::config::hub_resolver::load_areas_file(path) {
            out.insert(
                survivor,
                file.areas.into_iter().map(|(name, _)| name).collect(),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    // Process-global env vars (`CURATED_BRAIN_DIR` et al.) race across test
    // threads: a sibling's `temp_env::with_vars` window can clear the var
    // while this module's resolve runs, routing it to the LIVE brain and
    // tripping the issue-#178 guard (CI: rust-ubuntu/rust-macos failed at
    // rev-12 head on `test_generate_summary_skips_when_no_chunks`). Every
    // env-sensitive test here takes this lock around its `with_vars` window.
    // Gauntlet fix 6: `pub(crate)` so the sibling counter tests —
    // `wisdom_config_duplicate_directory_degrades_with_diagnostic` (this
    // module, env-sensitive `with_brain_dir`) and
    // `synthesis::areas_write_path_unresolved_hub_degrades_absent` (ticks the
    // same process-global §11.2 counters other tests snapshot) — take the
    // SAME lock instead of racing the lock-holders.
    pub(crate) static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    use super::*;
    use crate::db::connection::open_in_memory;

    /// Seed a real document + one chunk row, so a test can prove a skip
    /// came from the F4 gates rather than from an empty chunks list.
    fn test_seed_doc_chunk(conn: &Connection, path: &str) {
        use crate::chunker::{Chunk, ChunkStrategyTag};
        use crate::db::queries::{insert_chunk, upsert_document};
        let doc_id = upsert_document(conn, path, "hash").unwrap();
        let chunk = Chunk {
            text: "Alpha project details here".into(),
            start_line: 1,
            end_line: 1,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        insert_chunk(conn, doc_id, &chunk, 0, "tier_fact", "").unwrap();
    }

    #[test]
    fn test_generate_summary_skips_when_no_chunks() {
        // Hermetic: pin a redirected brain dir for the whole call — without
        // this, the internal resolve could land on the LIVE brain (issue
        // #178 guard panic) whenever no sibling held a with_vars window.
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        let _env_lock = ENV_LOCK.lock().unwrap();
        temp_env::with_vars([("CURATED_BRAIN_DIR", Some(brain_str.as_str()))], || {
            let mut conn = open_in_memory().unwrap();
            let result = generate_summary(
                &mut conn,
                "/vault/documents/nonexistent.md",
                "llama3.2:1b",
                false,
            );
            assert!(result.is_ok());
        });
    }

    /// Run `f` against a file-backed brain db in a redirected brain dir whose
    /// config.json is `config` (issue #178 guard). The config carries no
    /// `generation` block, so any path that gets PAST the F4 gates reaches
    /// `run_synthesis` and fails with "LLM provider not configured (or
    /// blocked by strict privacy mode)" — which makes
    /// `generate_summary(..).is_ok()` a real witness that a gate fired
    /// (a seeded chunk rules out the empty-chunks early return).
    fn with_brain(config: &str, f: impl FnOnce(&mut Connection)) {
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        let _env_lock = ENV_LOCK.lock().unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let mut conn =
                    crate::db::connection::open_app_db(&brain.path().join("brain.db"), None)
                        .unwrap();
                f(&mut conn);
            },
        );
    }

    #[test]
    fn test_index_mode_skips_librarian() {
        let mut conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve) VALUES ('/vault/documents', 'index', 0)",
            [],
        ).unwrap();
        let result = generate_summary(&mut conn, "/vault/documents/note.md", "llama3.2:1b", false);
        assert!(result.is_ok());
    }

    #[test]
    fn tier_chunks_only_short_circuits_generate_summary() {
        // F4: `chunks-only` on the folder — the librarian returns before
        // touching the LLM (see `with_brain` for why is_ok is the witness).
        with_brain(
            r#"{"vault_path":"/vault","ingest":{"folder_tiers":{"documents":"chunks-only"}}}"#,
            |conn| {
                test_seed_doc_chunk(conn, "/vault/documents/note.md");
                let result = generate_summary(conn, "/vault/documents/note.md", "m", false);
                assert!(result.is_ok(), "tier gate did not fire: {result:?}");
            },
        );
    }

    /// Positive control for `with_brain`: with no tier and no override the
    /// same seeded doc DOES reach synthesis and fails on the unconfigured
    /// provider — proving the gate tests above are not vacuous.
    #[test]
    fn full_tier_reaches_synthesis() {
        with_brain(r#"{"vault_path":"/vault"}"#, |conn| {
            test_seed_doc_chunk(conn, "/vault/documents/note.md");
            let result = generate_summary(conn, "/vault/documents/note.md", "m", false);
            assert!(result.is_err(), "expected to reach run_synthesis");
        });
    }

    /// End-to-end per-note override: a `wisdom: false` note in a `full`
    /// folder is skipped by `generate_summary` itself, not just by the
    /// helper. BOM-prefixed, to pin the chunker-matching opener rule.
    #[test]
    fn wisdom_false_note_skips_generate_summary() {
        with_brain(r#"{"vault_path":"/vault"}"#, |conn| {
            let vault = tempfile::TempDir::new().unwrap();
            let note = vault.path().join("note.md");
            std::fs::write(
                &note,
                "\u{feff}---\ntitle: T\nwisdom: false\n---\n\nBody.\n",
            )
            .unwrap();
            let note = note.to_string_lossy().into_owned();
            test_seed_doc_chunk(conn, &note);
            let result = generate_summary(conn, &note, "m", false);
            assert!(
                result.is_ok(),
                "wisdom:false override did not fire: {result:?}"
            );
        });
    }

    #[test]
    fn test_get_folder_mode_defaults_to_summarize() {
        let conn = open_in_memory().unwrap();
        let (mode, auto) = get_folder_mode(&conn, "/vault/documents/note.md");
        assert_eq!(mode, "summarize");
        assert!(!auto);
    }

    #[test]
    fn test_is_doc_clean() {
        // Clean: watermark matches both content hash and active model.
        assert!(is_doc_clean(Some("h1"), Some("m1"), "h1", "m1"));
        // Content changed since last synthesis.
        assert!(!is_doc_clean(Some("old"), Some("m1"), "h1", "m1"));
        // Model changed since last synthesis.
        assert!(!is_doc_clean(Some("h1"), Some("old-model"), "h1", "m1"));
        // Never synthesized.
        assert!(!is_doc_clean(None, None, "h1", "m1"));
        // Task 1 backfill marks pre-watermark docs clean via
        // synth_model='pre-watermark', which never equals an active model.
        assert!(!is_doc_clean(
            Some("h1"),
            Some("pre-watermark"),
            "h1",
            "llama3.2:3b"
        ));
    }

    #[test]
    fn assemble_context_labels_user_doc_as_anchor_truth() {
        let chunks = vec![ChunkRow {
            id: 0,
            entity_id: String::new(),
            text: "fn init_db() {}".to_string(),
            symbol_name: Some("init_db".to_string()),
            start_line: 1,
            end_line: 3,
            tier: "user_doc".to_string(),
            path: "documents/sqlite_docs.md".to_string(),
        }];
        let context = assemble_librarian_context(&chunks);
        assert!(
            context.contains("ANCHOR TRUTH"),
            "expected ANCHOR TRUTH label, got:\n{context}"
        );
    }

    #[test]
    fn assemble_context_labels_legacy_wiki_tier_as_working_context() {
        let chunks = vec![ChunkRow {
            id: 0,
            entity_id: String::new(),
            text: "Auth patterns overview".to_string(),
            symbol_name: None,
            start_line: 1,
            end_line: 10,
            tier: "wiki".to_string(),
            path: "wiki/auth-patterns.md".to_string(),
        }];
        let context = assemble_librarian_context(&chunks);
        assert!(
            context.contains("WORKING CONTEXT"),
            "post-V7 wiki tier is not curated wisdom, got:\n{context}"
        );
        assert!(
            !context.contains("CURATED WISDOM"),
            "wiki tier must not map to CURATED WISDOM, got:\n{context}"
        );
    }

    #[test]
    fn assemble_context_includes_source_header_with_line_range() {
        let chunks = vec![ChunkRow {
            id: 0,
            entity_id: String::new(),
            text: "body text".to_string(),
            symbol_name: None,
            start_line: 12,
            end_line: 34,
            tier: "user_doc".to_string(),
            path: "documents/api-ref.md".to_string(),
        }];
        let context = assemble_librarian_context(&chunks);
        assert!(
            context.contains("[source: documents/api-ref.md | lines 12-34]"),
            "expected source header, got:\n{context}"
        );
    }

    #[test]
    fn assemble_context_includes_symbol_name_when_present() {
        let chunks = vec![ChunkRow {
            id: 0,
            entity_id: String::new(),
            text: "fn foo() {}".to_string(),
            symbol_name: Some("foo".to_string()),
            start_line: 22,
            end_line: 45,
            tier: "wiki".to_string(),
            path: "src/db/init.rs".to_string(),
        }];
        let context = assemble_librarian_context(&chunks);
        assert!(
            context.contains("[source: src/db/init.rs | symbol: foo | lines 22-45]"),
            "expected symbol in header, got:\n{context}"
        );
    }

    // ---- F4 ingest tiers + wisdom:false override (spec 2026-09-27-vault-ingest-policy) ----

    use crate::config::{BrainConfig, IngestConfig, IngestTier};

    fn tier_cfg(tiers: &[(&str, IngestTier)]) -> BrainConfig {
        BrainConfig {
            ingest: IngestConfig {
                folder_tiers: tiers.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn chunks_only_and_none_tiers_skip_fact_extraction() {
        let cfg = tier_cfg(&[
            ("operations", IngestTier::ChunksOnly),
            ("people/tessera/sessions", IngestTier::None),
        ]);
        assert!(cfg
            .ingest_tier_for("operations/brief.md")
            .skips_fact_extraction());
        assert!(cfg
            .ingest_tier_for("people/tessera/sessions/2026-09-27.md")
            .skips_fact_extraction());
        // Full (default) never skips.
        assert!(!cfg.ingest_tier_for("wiki/note.md").skips_fact_extraction());
    }

    /// The per-note override: `wisdom: false` in the note's frontmatter
    /// suppresses fact extraction for THAT document regardless of folder
    /// tier — including the default `full`.
    #[test]
    fn wisdom_false_frontmatter_overrides_full_tier() {
        let tmp = tempfile::TempDir::new().unwrap();
        let note = tmp.path().join("note.md");
        std::fs::write(
            &note,
            "---\ntitle: T\nwisdom: false\n---\n\nBody without extraction.\n",
        )
        .unwrap();

        assert!(super::note_declares_no_wisdom(
            &std::fs::read_to_string(&note).unwrap()
        ));

        // And the positive control: without the key the note is extractable.
        std::fs::write(&note, "---\ntitle: T\n---\n\nBody.\n").unwrap();
        assert!(!super::note_declares_no_wisdom(
            &std::fs::read_to_string(&note).unwrap()
        ));
        // No frontmatter at all → extractable.
        assert!(!super::note_declares_no_wisdom("plain body\n"));
    }

    /// `wisdom: true` (or any other value) must NOT suppress extraction —
    /// the override fires only on the literal unquoted false. A quoted
    /// `"false"` is a YAML string, so it does not suppress either.
    #[test]
    fn wisdom_true_does_not_suppress() {
        assert!(!super::note_declares_no_wisdom(
            "---\nwisdom: true\n---\nbody\n"
        ));
        assert!(!super::note_declares_no_wisdom(
            "---\nwisdom: \"false\"\n---\nbody\n"
        ));
    }

    /// A `chunks-only` folder combined with `wisdom: false` still skips —
    /// the matrix converges (tier OR override).
    #[test]
    fn tier_and_override_matrix_converges() {
        let cfg = tier_cfg(&[("ops", IngestTier::ChunksOnly)]);
        // Tier says skip.
        assert!(cfg.ingest_tier_for("ops/a.md").skips_fact_extraction());
        // Override says skip even on full.
        assert!(super::note_declares_no_wisdom(
            "---\nwisdom: false\n---\nb\n"
        ));
        // Default full + no override → extract.
        assert!(!cfg.ingest_tier_for("wiki/a.md").skips_fact_extraction());
    }

    // ---- Task 6 fix round 1 (review rulings; spec §6.7/§6.8.5/§11.2) ----

    /// Like `with_brain` but hands the closure the brain temp dir, so a test
    /// can write deposit files beside the config it just installed.
    fn with_brain_dir(config: &str, f: impl FnOnce(&std::path::Path, &mut Connection)) {
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let mut conn =
                    crate::db::connection::open_app_db(&brain.path().join("brain.db"), None)
                        .unwrap();
                f(brain.path(), &mut conn);
            },
        );
    }

    /// M4 ruling (task6-review-fable MAJOR-4; Task 5 ruling 0dc079b7): the
    /// librarian's config read routes through `BrainConfig::load_lenient` and
    /// surfaces EVERY diagnostic line as data — a duplicate-directory wisdom
    /// block degrades to UNCONFIGURED with the diagnostic carried, never
    /// silently discarded.
    #[test]
    fn wisdom_config_duplicate_directory_degrades_with_diagnostic() {
        // Gauntlet fix 6: same ENV_LOCK as the with_brain_dir users — the
        // snapshot→mutate→assert window must not race a sibling's env window.
        let _env_lock = ENV_LOCK.lock().unwrap();
        let config = r#"{"vault_path":"/vault","wisdom":{"areas_paths":{
            "hub-a":"/repo/a/.ct-areas.yaml","hub-b":"/repo/a/./.ct-areas.yaml"}}}"#;
        with_brain_dir(config, |_brain, conn| {
            let (cfg, diagnostics) = super::wisdom_config_for_conn_reporting(conn);
            assert!(
                cfg.is_none(),
                "duplicate-directory wisdom block must degrade to unconfigured: {cfg:?}"
            );
            let dup: Vec<&String> = diagnostics
                .iter()
                .filter(|d| d.contains("hub-a") && d.contains("hub-b"))
                .collect();
            assert_eq!(
                dup.len(),
                1,
                "the drop diagnostic must be surfaced, naming both ids: {diagnostics:?}"
            );
        });
    }

    /// m1 ruling (task6-review-fable MINOR-1, §6.8.5): a deposit on a machine
    /// with NO wisdom block ticks the DISTINCT `wisdom_unconfigured` bucket —
    /// never the unresolved bucket — and ONE deposit ticks ONCE even when the
    /// two synthesis legs both read the hub (per-deposit dedupe).
    #[test]
    fn deposit_hub_unconfigured_bucket_is_distinct_and_deduped_per_deposit() {
        with_brain_dir(r#"{"vault_path":"/vault"}"#, |brain, conn| {
            let note = brain.join("documents");
            std::fs::create_dir_all(&note).unwrap();
            let a = note.join("a.md");
            let b = note.join("b.md");
            let frontmatter = "---\nhub: ent-x\ntitle: t\n---\n";
            std::fs::write(&a, format!("{frontmatter}body\n")).unwrap();
            std::fs::write(&b, format!("{frontmatter}body\n")).unwrap();
            let a_str = a.to_string_lossy().into_owned();
            let b_str = b.to_string_lossy().into_owned();
            let unres_before = super::deposit_hub_unresolved_count();
            let unconf_before = super::wisdom_hub_unconfigured_count();
            assert!(super::read_deposit_hub_content(conn, &a_str, None).is_none());
            assert_eq!(
                super::wisdom_hub_unconfigured_count(),
                unconf_before + 1,
                "no wisdom block → wisdom_unconfigured, NOT unresolved"
            );
            assert_eq!(
                super::deposit_hub_unresolved_count(),
                unres_before,
                "the unresolved bucket must stay untouched"
            );
            // Second synthesis leg on the SAME deposit: still ONE tick.
            assert!(super::read_deposit_hub_content(conn, &a_str, None).is_none());
            assert_eq!(
                super::wisdom_hub_unconfigured_count(),
                unconf_before + 1,
                "one deposit ticks the bucket once, not per synthesis leg"
            );
            // A different deposit is a fresh tick.
            assert!(super::read_deposit_hub_content(conn, &b_str, None).is_none());
            assert_eq!(super::wisdom_hub_unconfigured_count(), unconf_before + 2);
        });
    }

    /// m1: a genuinely UNRESOLVED hub (live non-configured entity) ticks the
    /// unresolved bucket — the two buckets never cross-contaminate.
    #[test]
    fn deposit_hub_unresolved_bucket_stays_distinct_from_unconfigured() {
        let config = r#"{"vault_path":"/vault","wisdom":{"areas_paths":{
            "ent-hub":"/tmp/nowhere/.ct-areas.yaml"}}}"#;
        with_brain_dir(config, |brain, conn| {
            conn.execute(
                "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                 VALUES ('ent-stray', 'Stray', 'concept', 's', 100, 100)",
                [],
            )
            .unwrap();
            let note = brain.join("documents");
            std::fs::create_dir_all(&note).unwrap();
            let a = note.join("stray.md");
            std::fs::write(&a, "---\nhub: ent-stray\ntitle: t\n---\nbody\n").unwrap();
            let a_str = a.to_string_lossy().into_owned();
            let unres_before = super::deposit_hub_unresolved_count();
            let unconf_before = super::wisdom_hub_unconfigured_count();
            assert!(super::read_deposit_hub_content(conn, &a_str, None).is_none());
            assert_eq!(super::deposit_hub_unresolved_count(), unres_before + 1);
            assert_eq!(
                super::wisdom_hub_unconfigured_count(),
                unconf_before,
                "an unresolved hub must NOT tick wisdom_unconfigured"
            );
        });
    }

    // Task 2 (lane2-deposit-kind-guidance): `deposit_kind_from_content` —
    // hand-written deposit files carry `kind:` (spec §A.4).

    /// (a) A vocab `kind:` on a DEPOSIT path parses to Some(value).
    #[test]
    fn deposit_kind_parses_vocab_value_on_deposit_path() {
        assert_eq!(
            super::deposit_kind_from_content(
                "immutable-source-files/agents/agent-a/rule.md",
                "---\nkind: rule\n---\nbody\n",
            ),
            Some("rule".to_string())
        );
    }

    /// (b) A `kind:` OUTSIDE the vocab is ignored: None, fact stays untyped,
    /// and exactly ONE `[librarian]` log line is emitted to stderr.
    #[test]
    fn deposit_kind_ignores_out_of_vocab_value_on_deposit_path() {
        assert_eq!(
            super::deposit_kind_from_content(
                "immutable-source-files/agents/agent-a/note.md",
                "---\nkind: book\n---\nbody\n",
            ),
            None,
            "an out-of-vocab kind must not type the fact"
        );
        // Log line verified by inspection: the function prints one
        // `[librarian] deposit kind ...` eprintln for this case.
    }

    /// (c) A `kind:` on a NON-deposit path never types the fact — the path
    /// gate fires before any frontmatter read (INTENT rule 1).
    #[test]
    fn deposit_kind_gates_on_deposit_path() {
        assert_eq!(
            super::deposit_kind_from_content("notes/foo.md", "---\nkind: rule\n---\nbody\n"),
            None,
            "kind: outside the deposit tree must not type a fact"
        );
    }

    /// (d) A BOM-prefixed, whitespace-padded kind value on a DEPOSIT path
    /// still yields the trimmed value — pins the shared trim convention.
    #[test]
    fn deposit_kind_trims_bom_and_whitespace_on_deposit_path() {
        assert_eq!(
            super::deposit_kind_from_content(
                "immutable-source-files/agents/agent-a/rule.md",
                "\u{feff}---\nkind:  trap \n---\nbody"
            ),
            Some("trap".to_string()),
            "BOM and surrounding whitespace must be trimmed from the kind value"
        );
    }

    /// (e) dm3 (Fable delta c2): a NON-STRING `kind:` value (here a YAML
    /// list) is ignored AND logged (spec §A.4) — None (fact stays untyped)
    /// plus exactly ONE `[librarian]` log line naming the offending shape.
    /// Log-line count is verified by inspection like sibling test (b): this
    /// test mod has no child-re-exec stderr harness; the same eprintln
    /// convention as the out-of-vocab arm is used verbatim.
    #[test]
    fn deposit_kind_ignores_non_string_value_with_one_log_line() {
        assert_eq!(
            super::deposit_kind_from_content(
                "immutable-source-files/agents/agent-a/note.md",
                "---\nkind:\n  - rule\n  - trap\n---\nbody\n",
            ),
            None,
            "a non-string kind must not type the fact"
        );
        // The single eprintln is `[librarian] deposit kind is a list, not a
        // non-empty string; ignored and logged (spec §A.4); leaving fact
        // untyped (<path>)`.
    }
}

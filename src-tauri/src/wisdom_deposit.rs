//! `wisdom_*` tool dispatchers — the rule-1 sanctioned agent write path.
//!
//! Spec: `docs/superpowers/specs/2026-10-01-wisdom-deposit-tool-surface-design.md`.
//! Agents never write brain rows (INTENT rule 1): these dispatchers write
//! vault FILES under `immutable-source-files/agents/`, kick the per-document
//! pipeline (ingest + librarian) under the vault lock, and report honest
//! `pending` state from `deposit_kick_state` / the `librarian_evidence` probe.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::tool_dispatch::ToolDispatchContext;

const AGENTS_DIR: &str = crate::vault::safe_path::AGENTS_DEPOSIT_DIR;
const SUPERSESSIONS_DIR: &str = "immutable-source-files/agents/supersessions";
/// `SUPERSESSIONS_DIR` with its trailing separator, so a prefix test cannot
/// match a sibling directory — the same property
/// [`crate::vault::safe_path::AGENTS_DEPOSIT_PREFIX`] already guarantees for
/// the deposit lane; prefix checks here reuse that constant directly instead
/// of re-deriving `format!("{AGENTS_DIR}/")` at every call site.
pub(crate) const SUPERSESSIONS_PREFIX: &str = "immutable-source-files/agents/supersessions/";

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Params
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WisdomDepositParams {
    /// Vault-relative deposit path under `immutable-source-files/agents/`.
    /// Must not already exist (append-only, INTENT rule 9).
    pub path: String,
    /// Fact-style title (becomes the document's H1).
    pub title: String,
    /// Fact body text.
    pub body: String,
    /// Optional tags.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    /// Optional attribution carrier (Task 1, spec rev 4.1 §1): rendered as an
    /// OKF frontmatter block and indexed at deposit time. `None` renders
    /// byte-identically to the pre-attribution format.
    #[serde(default)]
    pub attribution: Option<DepositAttribution>,
    /// Optional ABSOLUTE path of the checkout the deposit concerns (§6.8.2).
    /// Resolved at deposit time against the configured `wisdom.areas_paths`
    /// roots; a relative path is refused at the door; a missing param maps
    /// to `hub_reason: "absent"` BEFORE the resolver runs (tier-3 r1 n1).
    #[serde(default)]
    pub repo_path: Option<String>,
    /// Optional statement kind (deposit-kind-guidance spec §A.1). Must be
    /// one of `rule`, `decision`, `lesson`, `trap`
    /// ([`crate::wisdom_match::KIND_VOCAB`]) or the deposit fails at the
    /// door; absent means untyped. dm2 (Fable delta c2): an empty or
    /// whitespace-only value degrades to absent at the door (the reader and
    /// commit path already treat empty as absent; MCP callers send `""`).
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WisdomDepositStatusParams {
    /// Vault-relative deposit path (as returned by `wisdom_deposit`).
    pub path: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WisdomProposeSupersessionParams {
    /// The target fact's `librarian-…` source_ref token.
    #[serde(default)]
    pub target_source_ref: Option<String>,
    /// The target fact's brain id (`fact_…`). Supply exactly one of the two
    /// targets.
    #[serde(default)]
    pub target_fact_id: Option<String>,
    /// Replacement title.
    pub replacement_title: String,
    /// Replacement body.
    pub replacement_body: String,
    /// Why the supersession is proposed.
    pub reason: String,
    /// Who gave the correction (#346 W6.1, the "correction note"): rendered as
    /// the same frontmatter keys as a deposit and indexed the same way. `None`
    /// renders the file byte-identically to the unattributed format.
    #[serde(default)]
    pub attribution: Option<DepositAttribution>,
}

// ---------------------------------------------------------------------------
// Attribution carrier (user-confirmation-queue Task 1, spec rev 4.1 §1/D4)
// ---------------------------------------------------------------------------

/// Who said what a deposit records, supplied by the calling agent at deposit
/// time and rendered into the note's OKF frontmatter — the FILE is the
/// authoritative carrier; the brain-side `deposit_attribution` row is a
/// derived cache keyed by document path. The agent may attribute only what
/// Kurt said (`Verbatim`) or faithfully restated at his direction
/// (`RestatedAtDirection`) — never its own paraphrase or librarian output
/// (S2). The validation here checks SHAPE only (speaker non-empty, source
/// handle form); S2 itself is NOT machine-enforced — attribution is
/// agent-asserted and its mitigation is the human confirm step
/// (comment corrected, Tier-1.5 xhigh MINOR-8).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct DepositAttribution {
    /// Speaker handle (e.g. `kurt`).
    pub speaker: String,
    /// Vocabulary kind — see [`AttributionKind`].
    pub kind: AttributionKind,
    /// Source handle for the attribution, e.g. `discord:1562137256498569278`.
    /// Validated against [`validate_handle`] — these values are rendered into
    /// YAML frontmatter and parsed back, so free text is rejected at the door.
    pub source: String,
}

/// Attribution vocabulary: `verbatim` and `restated_at_direction` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AttributionKind {
    /// Kurt said exactly this.
    Verbatim,
    /// The agent restated this at Kurt's direction.
    RestatedAtDirection,
}

impl AttributionKind {
    /// Frontmatter token (the pinned kebab-lowercase vocabulary).
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Verbatim => "verbatim",
            Self::RestatedAtDirection => "restated_at_direction",
        }
    }
}

impl TryFrom<&str> for AttributionKind {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "verbatim" => Ok(Self::Verbatim),
            "restated_at_direction" => Ok(Self::RestatedAtDirection),
            other => Err(format!(
                "unknown attribution kind {other:?} (expected \"verbatim\" or \
                 \"restated_at_direction\")"
            )),
        }
    }
}

/// Handle values (`attribution_source`, and later `approval_instruction_source`)
/// are rendered into YAML frontmatter and parsed back, so they must match
/// `^[a-z]+:[A-Za-z0-9_.-]+$` — free text is rejected at the door (rev 4 m8).
pub fn validate_handle(handle: &str) -> Result<(), String> {
    let ok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-');
    match handle.split_once(':') {
        Some((scheme, rest))
            if !scheme.is_empty()
                && scheme.bytes().all(|b| b.is_ascii_lowercase())
                && !rest.is_empty()
                && rest.bytes().all(ok) =>
        {
            Ok(())
        }
        _ => Err(format!(
            "invalid handle {handle:?} (must match ^[a-z]+:[A-Za-z0-9_.-]+$)"
        )),
    }
}

// ---------------------------------------------------------------------------
// Deposit file rendering
// ---------------------------------------------------------------------------

/// Titles, tags, and reasons are single-line slots in the rendered file
/// (H1, inline-code list item, bullet). A newline inside one would inject
/// structure — a second `# ` heading, or a line the supersession readers
/// parse as file framing rather than content — so any line break is
/// collapsed to a space before interpolation. Only `body` is multi-line.
fn flatten_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ")
}

/// The attribution frontmatter lines (deposits and correction notes).
fn attribution_lines(a: &DepositAttribution) -> String {
    format!(
        "attributed_speaker: {}\nattribution_kind: {}\nattribution_source: {}\n",
        flatten_line(&a.speaker),
        a.kind.as_str(),
        a.source
    )
}

/// Argument validation (spec rev 4.1 §1, rev 4 m8): attribution handles are
/// rendered into YAML frontmatter and parsed back, so free text is rejected at
/// the door — before any file is created.
fn validate_attribution(a: Option<&DepositAttribution>) -> Result<()> {
    if let Some(a) = a {
        if a.speaker.trim().is_empty() {
            bail!("attribution speaker is required");
        }
        validate_handle(&a.source).map_err(|e| anyhow!("invalid attribution_source: {e}"))?;
    }
    Ok(())
}

fn render_deposit_file(
    title: &str,
    body: &str,
    tags: &[String],
    attribution: Option<&DepositAttribution>,
    hub: Option<&str>,
    kind: Option<&str>,
) -> String {
    let title = flatten_line(title);
    let mut out = String::new();
    // Frontmatter rides FIRST (D4): the deposit file itself is the
    // authoritative carrier, downstream copies inherit it. NO attribution,
    // NO hub and NO kind → no frontmatter at all, byte-identical to the
    // pre-attribution render (pinned by test). When present, the kind line
    // comes FIRST, attribution lines next and `hub:` is LAST in the ONE
    // leading block (§6.8.4: both Librarian legs
    // read the hub through the file). The speaker is line-flattened so a
    // newline cannot forge frontmatter lines; `source` is regex-validated at
    // argument validation; the hub id is the resolver's survivor output.
    if attribution.is_some() || hub.is_some() || kind.is_some() {
        out.push_str("---\n");
        if let Some(k) = kind {
            out.push_str(&format!("kind: {k}\n"));
        }
        if let Some(a) = attribution {
            out.push_str(&attribution_lines(a));
        }
        if let Some(h) = hub {
            out.push_str(&format!("hub: {h}\n"));
        }
        out.push_str("---\n");
    }
    out.push_str(&format!("# {title}\n\n"));
    if !tags.is_empty() {
        let list = tags
            .iter()
            .map(|t| format!("`{}`", flatten_line(t)))
            .collect::<Vec<_>>()
            .join(" ");
        out.push_str(&format!("{list}\n\n"));
    }
    out.push_str(body.trim_end());
    out.push('\n');
    out
}

fn render_supersession_file(
    target: &str,
    replacement_title: &str,
    replacement_body: &str,
    reason: &str,
    attribution: Option<&DepositAttribution>,
) -> String {
    // The same frontmatter keys as a deposit; nothing at all without one.
    let frontmatter = attribution.map_or_else(String::new, |a| {
        format!("---\n{}---\n", attribution_lines(a))
    });
    let replacement_title = flatten_line(replacement_title);
    let reason = flatten_line(reason);
    // now_ms() is milliseconds, so the _millis variant is required: the
    // plain seconds-based `from_timestamp` fed this value would render a
    // year-~56000 stamp.
    let stamp = chrono::DateTime::from_timestamp_millis(now_ms())
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default();
    format!(
        "{frontmatter}# Supersession: {replacement_title}\n\n\
         - supersedes: `{target}`\n\
         - deposited_at: {stamp}\n\
         - reason: {reason}\n\n\
         # {replacement_title}\n\n{}\n",
        replacement_body.trim_end()
    )
}

// ---------------------------------------------------------------------------
// Kick-state ledger helpers
// ---------------------------------------------------------------------------

pub(crate) fn set_kick_state(
    conn: &rusqlite::Connection,
    path: &str,
    state: &str,
    error: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO deposit_kick_state (path, state, error, updated_ms)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(path) DO UPDATE SET state = ?2, error = ?3, updated_ms = ?4",
        rusqlite::params![path, state, error, now_ms()],
    )
    .map_err(|e| anyhow!("kick-state write failed: {e}"))?;
    Ok(())
}

/// D5.2 terminal-state set (spec 2026-12-08-synthesis-ledger-honesty): the
/// kick never replaces a terminal watcher outcome — only a kick-owned
/// outcome write may replace a terminal state (D3).
fn is_terminal_kick_state(state: &str) -> bool {
    matches!(state, "ingested" | "skipped" | "failed")
}

/// D5.2 normative read-back: the state ACTUALLY on the row. Callers return
/// this rather than the state they intended to write, so a lost race is
/// reported honestly (spec §7.4.1–4).
fn read_kick_state(conn: &rusqlite::Connection, path: &str) -> Result<String> {
    conn.query_row(
        "SELECT state FROM deposit_kick_state WHERE path = ?1",
        [path],
        |r| r.get(0),
    )
    .map_err(|e| anyhow!("kick-state read-back failed: {e}"))
}

/// WI-C (#482, owner ruling a): the outer Err arm's persist is best-effort;
/// the kick reports the state it READS BACK after the persist attempt, not a
/// hard-coded "failed". Persist → read back → return the read state. A
/// read-back failure (double failure: the failure write AND the read both
/// errored) returns "failed" — the last known intended state (D5.2 string
/// contract, no Result churn across callers).
fn persist_failure_and_read_back(
    conn: &rusqlite::Connection,
    rel_path: &str,
    err: &anyhow::Error,
) -> String {
    if let Err(persist_err) = set_kick_state(conn, rel_path, "failed", Some(&format!("{err:#}"))) {
        eprintln!("[wisdom_deposit] kick failure persist failed for {rel_path}: {persist_err:#}");
    }
    match read_kick_state(conn, rel_path) {
        Ok(state) => state,
        Err(read_err) => {
            eprintln!(
                "[wisdom_deposit] kick failure read-back failed for {rel_path}: {read_err:#} — reporting the intended state"
            );
            "failed".to_string()
        }
    }
}

/// D5.3 guarded kick write: an INSERT-or-conditional-UPDATE that never
/// replaces a terminal state (`ingested`, `skipped`, `failed`). Covers every
/// kick-owned `chunked` write (the intermediate write after the ingest leg)
/// and the OQ-4 part 2 ruling A `no_ingest_host` rewrite. A terminal row
/// keeps its state; `pending`/`queued_watcher`/`chunked`/`no_ingest_host`
/// rows are rewritten.
fn set_kick_state_if_non_terminal(
    conn: &rusqlite::Connection,
    path: &str,
    state: &str,
    error: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO deposit_kick_state (path, state, error, updated_ms)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(path) DO UPDATE
            SET state = ?2, error = excluded.error, updated_ms = excluded.updated_ms
          WHERE deposit_kick_state.state NOT IN ('ingested','skipped','failed')",
        rusqlite::params![path, state, error, now_ms()],
    )
    .map_err(|e| anyhow!("kick-state write failed: {e}"))?;
    Ok(())
}

/// D5.2 degraded fallback: the ONE conditional statement the spec shapes
/// (2× `BEGIN IMMEDIATE` failure) plus the normative read-back. A read-back
/// failure keeps the pre-existing Err behavior of the plain write (#396
/// spec §9).
fn fallback_queued_watcher_write(conn: &rusqlite::Connection, path: &str) -> Result<String> {
    conn.execute(
        "INSERT INTO deposit_kick_state (path, state, error, updated_ms)
         VALUES (?1, 'queued_watcher', NULL, ?2)
         ON CONFLICT(path) DO UPDATE
            SET state = 'queued_watcher', error = NULL, updated_ms = excluded.updated_ms
          WHERE deposit_kick_state.state NOT IN ('ingested','skipped','failed')",
        rusqlite::params![path, now_ms()],
    )
    .map_err(|e| anyhow!("kick-state write failed: {e}"))?;
    read_kick_state(conn, path)
}

/// OQ-4 part 2 host-unavailable exit (ruling A vs ruling B). Ruling A: the
/// parked row is rewritten to `no_ingest_host` (NULL error) through the D5.3
/// guard, so a late lock win never parks a processed deposit at `chunked`.
/// Ruling B (#474, owner design pin 2026-12-10): a typed ingest refusal
/// lands the honest terminal state `failed` carrying the true refusal text
/// — never a `chunked` row whose NULL error discards the reason. No new
/// ledger state and no migration: `failed` is terminal under the D5.3
/// guard, and the cadence is bounded because nothing re-kicks
/// automatically — deposits are append-only (an existing path is refused
/// as `deposit_exists`), and the ONLY reset to `pending` is the
/// capture-time `register_app_kick` plain write on a NEWLY captured file;
/// no caller re-kicks an existing deposit path. Returns the state on the
/// row (read-back rule).
fn host_unavailable_exit(
    conn: &rusqlite::Connection,
    rel_path: &str,
    ingest_refusal: Option<&str>,
) -> Result<String> {
    match ingest_refusal {
        None => {
            set_kick_state_if_non_terminal(conn, rel_path, "no_ingest_host", None)?;
        }
        Some(reason) => {
            set_kick_state_if_non_terminal(conn, rel_path, "failed", Some(reason))?;
        }
    }
    read_kick_state(conn, rel_path)
}

/// Resolve a configured vault root into the two absolute spellings
/// [`deposit_doc_key_forms`] probes: the CANONICAL form (symlinks resolved;
/// `None` when the root is not on disk) and the VIRTUAL form
/// (`std::path::absolute` — a pure string operation, no syscall). Resolve
/// ONCE per caller and reuse across rows: the canonical leg is a
/// `canonicalize` syscall, never one per ledger row (#325 review).
fn deposit_root_forms(
    vault_root: Option<&std::path::Path>,
) -> (Option<std::path::PathBuf>, Option<std::path::PathBuf>) {
    (
        vault_root.and_then(|r| r.canonicalize().ok()),
        vault_root.and_then(|r| std::path::absolute(r).ok()),
    )
}

/// #325: every `documents.path` key form one deposit's document row can
/// carry, deduped, for the vault-relative ledger handle `rel`:
///
/// - the vault-relative handle itself (pre-B1 legacy rows; V22 rewrites
///   only canonical-root-prefixed rows and leaves rows outside both roots
///   alone, D2b);
/// - the CANONICAL-root form the kick stages (`virtual_path_key_at_root`,
///   B1 round 2) — pass the canonicalized root from
///   [`deposit_root_forms`];
/// - the VIRTUAL absolute form the watcher/walker stage
///   (`virtual_path_key(&abs)`, issue #204). It equals the canonical form
///   unless the CONFIGURED root itself contains a symlink (macOS
///   `/var` → `/private/var` — the shape `enqueue_vault_event`
///   canonicalizes its containment root for), in which case the watcher's
///   row is keyed under the configured spelling and a canonical-only
///   probe misses it.
///
/// Extra forms are harmless: `IN`/set membership dedupes, and each form is
/// THIS deposit's path under a different root spelling, so it cannot
/// collide with another document's key.
fn deposit_doc_key_forms(
    canonical_root: Option<&std::path::Path>,
    virtual_root: Option<&std::path::Path>,
    rel: &str,
) -> Vec<String> {
    let mut keys = vec![rel.to_string()];
    let rel_path = std::path::Path::new(rel);
    for root in [canonical_root, virtual_root].into_iter().flatten() {
        // `virtual_path_key` = `std::path::absolute` — string-only for the
        // absolute roots passed here, so this is not a per-row syscall.
        if let Ok(k) = crate::db::queue::virtual_path_key(&root.join(rel_path)) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    keys
}

/// Status probe: librarian evidence linked to THIS document via
/// proposal sources → documents (the V18 doc link; `librarian_evidence`
/// carries no path of its own).
pub(crate) fn deposit_status_row(
    conn: &rusqlite::Connection,
    vault_relative_path: &str,
    vault_root: Option<&std::path::Path>,
) -> Result<Value> {
    // #325: the kick stages documents under the CANONICAL absolute key
    // (`virtual_path_key_at_root`, B1 round 2) while this handle stays
    // vault-relative for the ledger; the watcher/walker stage the VIRTUAL
    // absolute form of the configured root (`virtual_path_key(&abs)`,
    // issue #204); pre-B1 brains hold rows keyed by the relative handle
    // itself (V22 only rewrites canonical-root-prefixed rows and leaves
    // rows outside both roots alone, D2b). Probe documents/chunks/evidence
    // with EVERY form the row can carry — a single-form probe reads
    // `pending` forever in exactly the regime it misses. Duplicate forms
    // are harmless (`IN` dedupes), and each form is THIS deposit's path
    // under a different root spelling, so it cannot collide with another
    // document.
    let (canonical_root, virtual_root) = deposit_root_forms(vault_root);
    let probe_keys = deposit_doc_key_forms(
        canonical_root.as_deref(),
        virtual_root.as_deref(),
        vault_relative_path,
    );
    let in_list = (1..=probe_keys.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let kick: Option<(String, Option<String>, i64)> = conn
        .query_row(
            "SELECT state, error, updated_ms FROM deposit_kick_state WHERE path = ?1",
            [vault_relative_path],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;

    // Fact rows linked to this document (joined through the proposal that
    // consumed its chunks). RR-4 honesty: tier/supersession enrichment only
    // when the columns are readable; ids are always returned.
    //
    // `e.deleted_at IS NULL`: `archive_wisdom` soft-deletes but keeps the
    // evidence row (evidence is only hard-deleted alongside its entry), so an
    // unfiltered join would keep reporting `ingested` for a deposit whose
    // facts have all been archived. No proposal-status filter is needed:
    // `librarian_evidence` rows are written only inside proposal resolution
    // (`commit_fact_add`, and the replacement row of `commit_fact_update`,
    // same transaction), so evidence implies the proposal was approved.
    let enrich = column_exists(conn, "llm_wiki_entries", "superseded_by")?;
    let sql_prefix = if enrich {
        "SELECT e.id, e.tier, e.superseded_by FROM librarian_evidence le
           JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id
           JOIN documents d ON d.id = ps.doc_id
           JOIN llm_wiki_entries e ON e.id = le.entry_id AND e.deleted_at IS NULL"
    } else {
        "SELECT e.id, e.tier, NULL FROM librarian_evidence le
           JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id
           JOIN documents d ON d.id = ps.doc_id
           JOIN llm_wiki_entries e ON e.id = le.entry_id AND e.deleted_at IS NULL"
    };
    let mut stmt = conn
        .prepare(&format!("{sql_prefix} WHERE d.path IN ({in_list})"))
        .map_err(|e| anyhow!("status probe failed: {e}"))?;
    let facts: Vec<(String, Option<String>, Option<String>)> = stmt
        .query_map(rusqlite::params_from_iter(probe_keys.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|e| anyhow!("status probe failed: {e}"))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("status probe failed: {e}"))?;

    // Pending check for the D6 query shape: chunks exist for this doc?
    let chunked: i64 = conn
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM chunks c
                   JOIN documents d ON d.id = c.doc_id
                  WHERE d.path IN ({in_list})"
            ),
            rusqlite::params_from_iter(probe_keys.iter()),
            |r| r.get(0),
        )
        .map_err(|e| anyhow!("chunks probe failed: {e}"))?;

    // A path with no kick row, no document row, and no chunks was never
    // deposited (typo, wrong vault): reporting `pending` here would send the
    // caller into an endless poll for an ingest that will never happen. Error
    // instead — a hand-placed file the watcher already ingested still has a
    // documents/chunks row and flows through the state machine below.
    if kick.is_none() && chunked == 0 {
        let known_doc: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM documents WHERE path IN ({in_list})"),
                rusqlite::params_from_iter(probe_keys.iter()),
                |r| r.get(0),
            )
            .map_err(|e| anyhow!("documents probe failed: {e}"))?;
        if known_doc == 0 {
            bail!("no deposit record for path: {vault_relative_path}");
        }
    }

    // Live librarian evidence outranks the kick ledger: a recorded 'failed'
    // from a transient kick error must not permanently misreport a deposit
    // the Librarian actually ingested (Opus impl-review nit 2). The inverse
    // holds too: an 'ingested' ledger row must NOT read as recall presence
    // once every fact backed by this deposit has been archived. The one
    // exception is the supersession lane (#346 W3, DD12). The Librarian's
    // applier records what it did as a precedence proposal: a pending one
    // (routed to a person) reads `pending`, a resolved one `ingested`, and
    // `outcome` names the verdict. A verdict that writes no proposal
    // (`no_target`, `already_replaced`) is read from its contradiction-log
    // row and reads `ingested` too. With no record — not applied yet — an
    // `ingested` kick still reads `pending`. The raw ledger state stays
    // visible in the `kick` field.
    let supersession_lane = vault_relative_path.starts_with(SUPERSESSIONS_PREFIX);
    let state = match (&kick, facts.is_empty(), chunked > 0) {
        (_, false, _) => "ingested".to_string(),
        (Some((s, _, _)), _, _) if s == "ingested" && supersession_lane => "pending".to_string(),
        (Some((s, _, _)), _, _)
            if s != "pending"
                && s != "queued_watcher"
                && s != "no_ingest_host"
                && s != "failed"
                && s != "ingested" =>
        {
            s.clone()
        }
        // #325: `failed` outranks `chunked` — the chunks the ingest leg
        // staged before the librarian leg died must not bury the failure
        // #323 made the ledger record (the `(_, true, true)` arm used to
        // swallow it once the probes began finding the canonical row).
        (Some((s, _, _)), _, _) if s == "failed" => "failed".to_string(),
        (_, true, true) => "chunked".to_string(),
        (Some((s, _, _)), _, _)
            if matches!(s.as_str(), "pending" | "queued_watcher" | "no_ingest_host") =>
        {
            s.clone()
        }
        (_, _, _) => "pending".to_string(),
    };
    let applied = if supersession_lane {
        crate::librarian::supersession::recorded_outcome(conn, &probe_keys)
            .map_err(|e| anyhow!("supersession outcome probe failed: {e}"))?
    } else {
        None
    };
    let state = match &applied {
        Some(a) if a.pending => "pending".to_string(),
        Some(_) => "ingested".to_string(),
        None => state,
    };

    let mut fact_ids: Vec<Value> = Vec::new();
    for (id, tier, superseded_by) in facts {
        let mut f = json!({ "id": id });
        if let Some(t) = tier {
            f["tier"] = json!(t);
        }
        if let Some(s) = superseded_by {
            f["superseded_by"] = json!(s);
        }
        fact_ids.push(f);
    }

    let mut out = json!({ "path": vault_relative_path, "state": state, "facts": fact_ids });
    if let Some(a) = applied {
        out["outcome"] = json!({ "verdict": a.verdict, "reason": a.reason });
    }
    // §6.8.5: status RE-READS `hub` from the deposit FILE via the
    // NON-COUNTING, non-printing variant (M3: a status poll must not tick
    // the §11.2 buckets — that measurement belongs to the synthesis/ingest
    // leg — nor print config diagnostics). `hub_reason` is REPLY-ONLY
    // (spec rev-9 m1) and is never echoed here.
    let hub = vault_root.and_then(|root| {
        let abs = root.join(vault_relative_path);
        crate::librarian::read_deposit_hub_content_quiet(conn, &abs.to_string_lossy(), None)
    });
    out["hub"] = json!(hub);
    if let Some((s, err, updated)) = kick {
        out["kick"] = json!(s);
        // #325: the error text is only agent-visible while the RESOLVED
        // state is `failed` — a stale ledger failure must not shadow the
        // live evidence that outranks it (the raw ledger state stays
        // visible in `kick`).
        if state == "failed" {
            if let Some(e) = err {
                out["error"] = json!(e);
            }
        }
        out["kick_updated_ms"] = json!(updated);
    }
    Ok(out)
}

fn column_exists(conn: &rusqlite::Connection, table: &str, column: &str) -> Result<bool> {
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
            rusqlite::params![table, column],
            |r| r.get(0),
        )
        .map_err(|e| anyhow!("pragma probe failed: {e}"))?;
    Ok(n > 0)
}

// ---------------------------------------------------------------------------
// The kick (D3): full per-document pipeline under the vault lock
// ---------------------------------------------------------------------------

fn brain_dir_of(db_path: &std::path::Path) -> PathBuf {
    db_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Run ingest + librarian for one deposit. Called from `spawn_blocking`;
/// the vault lock serializes against any running `ct watch` / worker.
/// Bound on lock-contention retries. `VaultLock::acquire` is a try-lock;
/// depositing while `ct watch` is mid-pass is transient contention (the pass
/// releases the lock when it finishes), so we wait-and-retry before deciding
/// the kick failed. Deliberately short: a deposit must resolve quickly.
const KICK_LOCK_RETRIES: usize = 5;
const KICK_LOCK_RETRY_MS: u64 = 500;

/// §7.4.3 test synchronization gate (cfg(test) only — zero code in
/// production builds): a kick whose contended vault-lock acquisition was
/// REJECTED parks here while the gate is armed, so the owning test can
/// observe/flip the ledger row strictly inside the kick's retry window.
/// Replaces the old fixed mid-window sleep, which could overshoot the
/// ~2.5 s window under CI load (CodeRabbit ready-state fold). The
/// production retry policy (KICK_LOCK_RETRIES × KICK_LOCK_RETRY_MS) is
/// unchanged.
#[cfg(test)]
static KICK_RETRY_GATE: (std::sync::Mutex<(bool, u32)>, std::sync::Condvar) =
    (std::sync::Mutex::new((false, 0)), std::sync::Condvar::new());

/// Kick side: report one rejected contended acquisition, then park while
/// the gate is armed. Kicks hold `KICK_SERIAL` while parked, so concurrent
/// kicks queue behind the parked one instead of racing the test window.
#[cfg(test)]
fn kick_retry_gate_arrive() {
    let (lock, cv) = &KICK_RETRY_GATE;
    let mut gate = lock.lock().unwrap_or_else(|e| e.into_inner());
    gate.1 += 1;
    cv.notify_all();
    while gate.0 {
        gate = cv.wait(gate).unwrap_or_else(|e| e.into_inner());
    }
}

/// Test side: arm the gate and reset the arrival counter.
#[cfg(test)]
fn kick_retry_gate_arm() {
    let (lock, _) = &KICK_RETRY_GATE;
    let mut gate = lock.lock().unwrap_or_else(|e| e.into_inner());
    *gate = (true, 0);
}

/// Test side (bounded): wait for `n` kick arrivals.
#[cfg(test)]
fn kick_retry_gate_wait_arrivals(n: u32) {
    let (lock, cv) = &KICK_RETRY_GATE;
    let mut gate = lock.lock().unwrap_or_else(|e| e.into_inner());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while gate.1 < n {
        let now = std::time::Instant::now();
        assert!(
            now < deadline,
            "kick_retry_gate: expected {n} arrivals, saw {} within 30s",
            gate.1
        );
        let (g, _) = cv
            .wait_timeout(gate, deadline - now)
            .unwrap_or_else(|e| e.into_inner());
        gate = g;
    }
}

/// Test side: release all parked kicks. Idempotent and unwind-safe (call
/// it from a drop guard so an assertion panic cannot leave kicks parked).
#[cfg(test)]
fn kick_retry_gate_release() {
    let (lock, cv) = &KICK_RETRY_GATE;
    let mut gate = lock.lock().unwrap_or_else(|e| e.into_inner());
    gate.0 = false;
    cv.notify_all();
}

/// Serializes kicks within this process. Without it, two back-to-back
/// deposits from one sidecar contend on the (per-open-file) vault lock with
/// each other, and the loser would misreport itself as `queued_watcher` when
/// no watcher is running. Cross-process contention still reaches the
/// VaultLock retry loop below.
static KICK_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// App-side kick registration (spec §3.7.3): the APP — never an agent kick —
/// writes the initial kick-ledger row when it creates a `stated/` file. The
/// initial state is `pending`: unlike the MCP deposit path there is no
/// spawn/await split to reflect (the capture call runs the kick itself).
pub(crate) fn register_app_kick(conn: &rusqlite::Connection, rel_path: &str) -> Result<()> {
    set_kick_state(conn, rel_path, "pending", None)
}

/// Watcher-lane outcome honesty (#325, #396; D5.1/OQ-4 part 1 A): when a
/// watcher holds the vault lock the kick records `queued_watcher` and the
/// pipeline worker owns the deposit's outcome, through a pair of flips:
/// this one (`failed`, with the reason, on EVERY watcher synthesis error —
/// typed or untyped, OQ-2 ruling A) and
/// [`mark_watcher_lane_synthesis_succeeded`] (`ingested` on a current
/// watermark, `skipped` on a skip class, D4). Both write ONLY into rows
/// still in `pending`, `queued_watcher` or `no_ingest_host` (D5.1), so a
/// newer kick's state or a terminal row (`chunked`, `ingested`, `skipped`,
/// `failed`) is never clobbered.
/// `doc_path` is the worker's document path (the VIRTUAL absolute form the
/// watcher/walker stage, issue #204); the ledger row is matched by deriving
/// each row's key in EVERY form the deposit's document row can carry
/// ([`deposit_doc_key_forms`]) — under a symlinked CONFIGURED root the
/// worker's virtual spelling differs from the canonical form
/// `virtual_path_key_at_root` produces, and a canonical-only match would
/// silently never fire. The ledger itself keeps the relative handle.
/// Returns how many rows were updated (0 or 1).
pub(crate) fn mark_watcher_lane_synthesis_failed(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
    reason: &str,
) -> Result<usize> {
    flip_queued_watcher_row(conn, vault_root, doc_path, Some(reason), |_| Ok("failed"))
}

/// WI-D (#483, owner ruling a): the no-host route for the WATCHER worker —
/// the same non-outcome the kick's `host_unavailable_exit` produces. Through
/// the SAME D5.1 guard (admits `pending`/`queued_watcher`/`no_ingest_host`),
/// so a terminal or `chunked` row is never touched. The error column carries
/// `kick_error_marker(readiness)` — NULL for `Unconfigured` (matching the
/// kick's unconfigured-provider cause, #362), `blocked_by_privacy_mode` for
/// `PrivacyBlocked` (T4 r1 M1: a non-outcome must never ERASE the cause the
/// seed recorded, including via the WI-A staging path, whose `error` rides
/// the same parameter). Returns rows updated (0 or 1).
pub(crate) fn mark_watcher_lane_no_ingest_host(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
    readiness: crate::librarian::LlmGenerationReadiness,
) -> Result<usize> {
    flip_queued_watcher_row(
        conn,
        vault_root,
        doc_path,
        kick_error_marker(readiness),
        |_| Ok("no_ingest_host"),
    )
}

/// Watcher-lane success twin of [`mark_watcher_lane_synthesis_failed`]
/// (#396; D4 resolves the state from the probe): the probe reads the
/// deposit file and checks its watermark under `active_model` (the exact
/// string the worker handed the librarian). A CURRENT watermark writes
/// `ingested`; a NOT-CURRENT watermark — every skip class: NULL or stale
/// watermark — writes `skipped` (spec D4; before D4 these wrote nothing
/// and stranded the row). A probe-side FILE-READ error logs ONE stderr
/// line naming the path and the error (D2 stderr rule, §7.3.6) and counts
/// as not-current → `skipped`; a watermark-read (DB) error returns `Err`
/// (the worker prints `kick ledger write failed`; the row keeps its
/// state, D4). Returns how many rows were updated (0 or 1).
pub(crate) fn mark_watcher_lane_synthesis_succeeded(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
    active_model: &str,
) -> Result<usize> {
    flip_queued_watcher_row(conn, vault_root, doc_path, None, |doc_keys| {
        let bytes = match std::fs::read(doc_path) {
            Ok(bytes) => bytes,
            Err(e) => {
                // D2 stderr rule (§7.3.6): ONE stderr line naming the path
                // and the read error; an unreadable file is not-current →
                // the row lands `skipped`, never a silent write-nothing.
                eprintln!("[watcher] watermark probe could not read {doc_path}: {e}");
                return Ok("skipped");
            }
        };
        let disk_hash = crate::hasher::hash_bytes(&bytes);
        match any_document_clean(conn, doc_keys, &disk_hash, active_model)
            .map_err(|e| anyhow!("watermark read failed: {e}"))?
        {
            true => Ok("ingested"),
            false => Ok("skipped"),
        }
    })
}

/// True when ANY documents row under `doc_keys` carries a watermark for
/// `disk_hash` under `model`.
fn any_document_clean(
    conn: &rusqlite::Connection,
    doc_keys: &[String],
    disk_hash: &str,
    model: &str,
) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare("SELECT synth_hash, synth_model FROM documents WHERE path = ?1")?;
    for key in doc_keys {
        let mut rows = stmt.query([key])?;
        while let Some(row) = rows.next()? {
            let synth_hash: Option<String> = row.get(0)?;
            let synth_model: Option<String> = row.get(1)?;
            if crate::librarian::is_doc_clean(
                synth_hash.as_deref(),
                synth_model.as_deref(),
                disk_hash,
                model,
            ) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Resolve the kick `Ok`-arm outcome from the watermark probe (D3, spec
/// 2026-12-08-synthesis-ledger-honesty). `disk_hash` `None` is the D2
/// file-read degradation (§7.3.6): the path was unreadable, ONE stderr
/// line was already logged by the caller, and the outcome is the
/// not-current `skipped`. A probe DB error is NOT a skip (§7.5.6 census
/// rule: a transient condition must never reach `Ok` without a current
/// watermark; D4 treats a watermark-read error as `Err`): it returns
/// `Err` and the caller's outer failure write records `failed` with the
/// reason.
fn resolve_kick_outcome_probe(
    conn: &rusqlite::Connection,
    doc_keys: &[String],
    disk_hash: Option<String>,
    model: &str,
) -> Result<&'static str> {
    let clean = match disk_hash {
        Some(h) => match any_document_clean(conn, doc_keys, &h, model) {
            Ok(clean) => clean,
            // §7.5.6 census rule: a transient probe condition must never
            // reach `Ok` without a current watermark (D4 treats a
            // watermark-read error as `Err`, never a skip). The closure
            // `Err` rides the outer failure write, which records `failed`
            // with the reason instead of the silent terminal `skipped`
            // this arm recorded before ladder rung 1 (2026-12-09).
            Err(e) => return Err(anyhow!("watermark probe read failed: {e:#}")),
        },
        None => false,
    };
    Ok(if clean { "ingested" } else { "skipped" })
}

// CodeRabbit T10 test seam (WI-E cfg(test)-seam precedent): a hook run
// between the flip's row lookup and its staging-eligibility probe, letting a
// test interleave a deposit-seed commit deterministically. Never compiled
// outside tests.
#[cfg(test)]
type FlipMidProbeHook = Box<dyn FnOnce(&rusqlite::Connection)>;
#[cfg(test)]
thread_local! {
    static FLIP_MID_PROBE_HOOK: std::cell::RefCell<Option<FlipMidProbeHook>> =
        std::cell::RefCell::new(None);
}

/// The shared watcher-lane row match + guarded flip (D4/D5.1, spec
/// 2026-12-08-synthesis-ledger-honesty). The gate sees the matched row's
/// document key forms and CHOSES the outcome state (`ingested`, `skipped`
/// or `failed` — D4 lets the probe resolve `skipped`). The select and the
/// update guard cover `pending`, `queued_watcher` and `no_ingest_host`
/// rows (D5.1 + OQ-4 part 1 ruling A: a deposit made before a generation
/// host was configured resolves honestly once synthesis runs); no other
/// state is touched — `chunked` and terminal rows are fenced (§7.4.5).
/// A gate error (the watermark-read DB fault) propagates before the write,
/// so the row keeps its state (D4).
fn flip_queued_watcher_row(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
    error: Option<&str>,
    gate: impl FnOnce(&[String]) -> Result<&'static str>,
) -> Result<usize> {
    let want = crate::db::queue::virtual_path_key(std::path::Path::new(doc_path))
        .map_err(|e| anyhow!("watcher-lane doc key: {e:#}"))?;
    let mut stmt = conn
        .prepare(
            "SELECT path FROM deposit_kick_state
              WHERE state IN ('pending','queued_watcher','no_ingest_host')",
        )
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    if rows.is_empty() {
        // WI-A (#479): guards BEFORE the gate (design note r1 m8): ordinary
        // notes must not pay the gate's file/DB read or its stderr line.
        #[cfg(test)]
        if let Some(hook) = FLIP_MID_PROBE_HOOK.with(|h| h.borrow_mut().take()) {
            hook(conn);
        }
        if staging_eligible(conn, vault_root, doc_path, &want)? {
            let observed_ms = observed_file_ms(doc_path);
            let state = gate(std::slice::from_ref(&want))?;
            stage_pending_watcher_outcome(conn, vault_root, &want, state, error, observed_ms)?;
        } else if in_deposit_lane(vault_root, doc_path) {
            // CodeRabbit T10 (second race arm): the row lookup came up empty,
            // but a tracked row committed between it and the probe. Re-scan
            // and apply through the guarded UPDATE (see the matched-arm note).
            let observed_ms = observed_file_ms(doc_path);
            let state = gate(std::slice::from_ref(&want))?;
            apply_watcher_outcome_to_tracked_row(
                conn,
                vault_root,
                &want,
                state,
                error,
                observed_ms,
            )?;
        }
        return Ok(0);
    }
    // Roots resolved ONCE: the old loop canonicalized the root per ledger
    // row — a syscall per row.
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
    let matched = rows.into_iter().find_map(|rel| {
        let keys = deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), &rel);
        keys.contains(&want).then_some((rel, keys))
    });
    let Some((rel, keys)) = matched else {
        #[cfg(test)]
        if let Some(hook) = FLIP_MID_PROBE_HOOK.with(|h| h.borrow_mut().take()) {
            hook(conn);
        }
        if staging_eligible(conn, vault_root, doc_path, &want)? {
            let observed_ms = observed_file_ms(doc_path);
            let state = gate(std::slice::from_ref(&want))?;
            stage_pending_watcher_outcome(conn, vault_root, &want, state, error, observed_ms)?;
        } else if in_deposit_lane(vault_root, doc_path) {
            // CodeRabbit T10: the eligibility probe rejected because a tracked
            // row exists — it did not match at the lookup above, so it committed
            // between the lookup and the probe. Re-scan and apply through the
            // same guarded UPDATE the seed-time apply uses; the gate runs here
            // too (the outcome must be computed either way — dropping it here
            // would strand the seeded row with no record of the outcome).
            let observed_ms = observed_file_ms(doc_path);
            let state = gate(std::slice::from_ref(&want))?;
            apply_watcher_outcome_to_tracked_row(
                conn,
                vault_root,
                &want,
                state,
                error,
                observed_ms,
            )?;
        }
        return Ok(0);
    };
    let state = gate(&keys)?;
    conn.execute(
        "UPDATE deposit_kick_state
            SET state = ?2, error = ?3, updated_ms = ?4
          WHERE path = ?1 AND state IN ('pending','queued_watcher','no_ingest_host')",
        rusqlite::params![rel, state, error, now_ms()],
    )
    .map_err(|e| anyhow!("kick-state write failed: {e}"))
}

/// CodeRabbit T11: the file-revision token the probe OBSERVED — the mtime
/// captured BEFORE the gate reads the file. Falls back to the staging instant
/// when the metadata read fails (an unreadable file has no revision token).
fn observed_file_ms(doc_path: &str) -> i64 {
    std::fs::metadata(doc_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or_else(now_ms)
}

/// CodeRabbit T1: a failed deposit's compensating cleanup removes the file;
/// the staged watcher outcome for the same path must go with it — a retried
/// deposit whose replacement file lands with the same-millisecond mtime would
/// otherwise have the previous lifecycle's outcome applied at seed time.
/// Best-effort: the primary failure is already reported to the caller.
fn clear_staged_watcher_outcome_best_effort(
    db_path: &std::path::Path,
    vault_root: &std::path::Path,
    validated: &std::path::Path,
) {
    let outcome = (|| -> Result<()> {
        let conn = rusqlite::Connection::open_with_flags(
            db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .map_err(|e| anyhow!("cleanup open failed: {e}"))?;
        // `validated` is canonicalized (macOS resolves /var → /private/var),
        // so strip against the vault root in BOTH spellings: the configured
        // form first, then the canonical form (`deposit_root_forms`'s two
        // spellings — the same duality `deposit_doc_key_forms` documents).
        let rel = validated
            .strip_prefix(vault_root)
            .map_or_else(
                |_| {
                    vault_root
                        .canonicalize()
                        .ok()
                        .and_then(|c| validated.strip_prefix(&c).ok())
                },
                Some,
            )
            .ok_or_else(|| anyhow!("cleanup rel failed"))?
            .to_string_lossy()
            .replace('\\', "/");
        let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
        let keys = deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), &rel);
        let keys_json =
            serde_json::to_string(&keys).map_err(|e| anyhow!("cleanup keys failed: {e}"))?;
        conn.execute(
            "DELETE FROM deposit_pending_watcher_outcome
              WHERE path IN (SELECT value FROM json_each(?1))",
            [&keys_json],
        )
        .map_err(|e| anyhow!("cleanup delete failed: {e}"))?;
        Ok(())
    })();
    if let Err(e) = outcome {
        eprintln!(
            "[wisdom_deposit] failed-deposit cleanup could not clear staged watcher outcomes for {}: {e:#}",
            validated.display()
        );
    }
}

/// CodeRabbit T10: re-scan for a tracked row and apply the outcome through
/// the same guarded UPDATE the seed-time apply uses. A row that committed
/// between the flip's lookup and its eligibility probe would otherwise
/// strand the outcome (`staging_eligible` rejects, nothing applies, the
/// seeded row never learns the watcher's verdict). A fenced row (terminal or
/// `chunked` between the re-scan and the write) falls back to staging — the
/// next seed-time apply fenced-discards it.
fn apply_watcher_outcome_to_tracked_row(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    want: &str,
    state: &'static str,
    error: Option<&str>,
    observed_ms: i64,
) -> Result<()> {
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
    let mut stmt = conn
        .prepare("SELECT path FROM deposit_kick_state")
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    let tracked: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    let Some(rel) = tracked.into_iter().find(|rel| {
        deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), rel)
            .iter()
            .any(|k| k == want)
    }) else {
        // The tracked row vanished (its lifecycle ended): the outcome is
        // genuinely obsolete — nothing to apply, nothing to stage.
        return Ok(());
    };
    let updated = conn
        .execute(
            "UPDATE deposit_kick_state
                SET state = ?2, error = ?3, updated_ms = ?4
              WHERE path = ?1 AND state IN ('pending','queued_watcher','no_ingest_host')",
            rusqlite::params![rel, state, error, now_ms()],
        )
        .map_err(|e| anyhow!("kick-state write failed: {e}"))?;
    if updated == 0 {
        stage_pending_watcher_outcome(conn, vault_root, want, state, error, observed_ms)?;
    }
    Ok(())
}

/// The DEPOSIT-LANE check (half of [`staging_eligible`]): the path sits under
/// `immutable-source-files/agents/` relative to the configured root,
/// root-stripped both ways like `librarian::is_supersession_deposit`
/// (`librarian/mod.rs:219-222`). No DB read — ordinary notes pay nothing.
fn in_deposit_lane(vault_root: &std::path::Path, doc_path: &str) -> bool {
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
    let in_lane = [canonical_root.as_deref(), virtual_root.as_deref()]
        .into_iter()
        .flatten()
        .any(|root| {
            std::path::Path::new(doc_path)
                .strip_prefix(root)
                .map(|rel| {
                    rel.to_string_lossy()
                        .replace('\\', "/")
                        .starts_with(crate::vault::safe_path::AGENTS_DEPOSIT_PREFIX)
                })
                .unwrap_or(false)
        });
    in_lane
}

/// WI-A (#479) r1 B2 guards, shared by the flip's pre-gate check and
/// [`stage_pending_watcher_outcome`]: stage ONLY when (ii) the path sits in a
/// DEPOSIT LANE — under `immutable-source-files/agents/` relative to the
/// configured root, root-stripped both ways like
/// `librarian::is_supersession_deposit` (`librarian/mod.rs:219-222`) — AND
/// (i) NO `deposit_kick_state` row exists for ANY key form of the document,
/// in ANY state (a tracked row's lifecycle owns the outcome; a staged record
/// would never be consumed — rewrites are refused as `deposit_exists`).
/// The lane check returns before any DB read, so ordinary notes pay nothing.
fn staging_eligible(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
    doc_key: &str,
) -> Result<bool> {
    if !in_deposit_lane(vault_root, doc_path) {
        return Ok(false);
    }
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
    let mut stmt = conn
        .prepare("SELECT path FROM deposit_kick_state")
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    let tracked = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?
        .into_iter()
        .any(|rel| {
            deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), &rel)
                .iter()
                .any(|k| k == doc_key)
        });
    Ok(!tracked)
}

/// WI-A (#479): a watcher outcome landing in the PRE-SEED window (the deposit
/// file exists but `audit_and_seed_kick` has not yet seeded the ledger row)
/// used to vanish — `flip_queued_watcher_row` silently no-oped. The outcome
/// is staged here instead, keyed by the watcher's virtual-absolute document
/// key, and consumed by `apply_staged_watcher_outcome` at seed time. The
/// table is durable in brain.db, so a restart between stage and seed loses
/// nothing. `outcome_ms` is the comparison token: a NEWER deposit's seed
/// (newer file mtime) drops a stale staged outcome instead of poisoning the
/// fresh row (spec §3.1 design 4). Guards: [`staging_eligible`] (r1 B2). The
/// V37 on-open reaper (connection.rs) deletes staged rows older than 7 days.
fn stage_pending_watcher_outcome(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_key: &str,
    state: &'static str,
    error: Option<&str>,
    outcome_ms: i64,
) -> Result<()> {
    // Eligibility ([`staging_eligible`]) is the CALLER's contract: both flip
    // arms check it before the gate (whole-branch review r1 nit 4). The
    // outcome_ms token is the CALLER's observed file revision (CodeRabbit
    // T11) — the pre-read mtime, not the staging instant.
    conn.execute(
        "INSERT INTO deposit_pending_watcher_outcome (path, state, error, outcome_ms)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(path) DO UPDATE SET state = ?2, error = ?3, outcome_ms = ?4",
        rusqlite::params![doc_key, state, error, outcome_ms],
    )
    .map_err(|e| anyhow!("pending-watcher-outcome write failed: {e}"))?;
    // Whole-branch review r1 finding 1: the seed's tx may have committed
    // between the caller's no-row probe and the INSERT above, in which case no
    // seed will ever consume the staged row. RE-PROBE; if a row now exists,
    // apply through the same guarded flip (apply_staged_watcher_outcome:
    // same-guard UPDATE, mtime token, consumes the staged row).
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
    let mut stmt = conn
        .prepare("SELECT path FROM deposit_kick_state")
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    let tracked: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
    if let Some(rel) = tracked.into_iter().find(|rel| {
        deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), rel)
            .iter()
            .any(|k| k == doc_key)
    }) {
        apply_staged_watcher_outcome(conn, vault_root, &rel)?;
    }
    Ok(())
}

/// WI-A (#479) seed-time arm of the D5.1 flip: apply the staged outcome to
/// the JUST-SEEDED row through the SAME guarded UPDATE the post-seed flip
/// uses (terminal and `chunked` rows are never clobbered). The staged row is
/// consumed (deleted) whether or not it applied — a newer deposit's seed
/// always clears the stale record. Token rule: apply only when `outcome_ms`
/// is not older than the deposit FILE's mtime (the seed's own token); an
/// unreadable file counts as no token → apply.
///
/// r1 M2: the staged row was keyed by the WORKER's key spelling; the seed's
/// spelling can differ under a symlinked configured root, so ALL key forms
/// from `deposit_doc_key_forms` are matched via `WHERE path IN (...)`.
///
/// r1 M1: returns Ok(true) when the seeded row ended TERMINAL
/// ('failed'/'ingested'/'skipped') after the apply — the dispatcher skips
/// `spawn_kick_if` then (the kick's success write is unguarded).
pub(crate) fn apply_staged_watcher_outcome(
    conn: &rusqlite::Connection,
    vault: &std::path::Path,
    kick_rel: &str,
) -> Result<bool> {
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault));
    let keys = deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), kick_rel);
    let keys_json =
        serde_json::to_string(&keys).map_err(|e| anyhow!("pending-watcher-outcome keys: {e}"))?;
    let mut staged: Option<(i64, String, Option<String>)> = None;
    {
        let mut stmt = conn
            .prepare(
                "SELECT outcome_ms, state, error FROM deposit_pending_watcher_outcome
                  WHERE path IN (SELECT value FROM json_each(?1))",
            )
            .map_err(|e| anyhow!("pending-watcher-outcome read failed: {e}"))?;
        let mut rows = stmt
            .query_map([&keys_json], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| anyhow!("pending-watcher-outcome read failed: {e}"))?;
        if let Some(row) = rows.next() {
            staged = Some(row.map_err(|e| anyhow!("pending-watcher-outcome read failed: {e}"))?);
        }
    }
    let Some((outcome_ms, state, error)) = staged else {
        return Ok(false);
    };
    let mtime_ms = std::fs::metadata(vault.join(kick_rel))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    if let Some(mtime) = mtime_ms {
        if outcome_ms < mtime {
            eprintln!(
                "[wisdom_deposit] dropped stale staged watcher outcome for {kick_rel} (outcome predates a newer deposit)"
            );
            // Deliberate discard: the outcome predates the current deposit.
            conn.execute(
                "DELETE FROM deposit_pending_watcher_outcome
                  WHERE path IN (SELECT value FROM json_each(?1))",
                [&keys_json],
            )
            .map_err(|e| anyhow!("pending-watcher-outcome clear failed: {e}"))?;
            return Ok(false);
        }
    }
    // CodeRabbit T12: consume ONLY after the ledger update is known-good — a
    // failed UPDATE must leave the staged row in place for recovery (the
    // seed's best-effort catch must not commit the loss of the only copy of
    // the outcome). A fenced row (0 rows updated: terminal or `chunked`) is
    // still a known-good outcome — the discard below is deliberate.
    let updated = conn
        .execute(
            "UPDATE deposit_kick_state
                SET state = ?2, error = ?3, updated_ms = ?4
              WHERE path = ?1 AND state IN ('pending','queued_watcher','no_ingest_host')",
            rusqlite::params![kick_rel, state, error, now_ms()],
        )
        .map_err(|e| anyhow!("kick-state write failed: {e}"))?;
    conn.execute(
        "DELETE FROM deposit_pending_watcher_outcome
          WHERE path IN (SELECT value FROM json_each(?1))",
        [&keys_json],
    )
    .map_err(|e| anyhow!("pending-watcher-outcome clear failed: {e}"))?;
    Ok(updated > 0 && matches!(state.as_str(), "failed" | "ingested" | "skipped"))
}

/// D5 (#396): record the outcome of a kick that lost the vault lock. A fast
/// watcher can finish synthesis inside the retry window, before any
/// `queued_watcher` row exists for its success flip to find — so the row is
/// `ingested` when the watermark already certifies the bytes on disk, else
/// `queued_watcher`. A pure watermark read: no generation-config gate, no
/// supersession exemption. Probe and write share one `BEGIN IMMEDIATE`
/// transaction, tried twice, then degrade to the D5.2 conditional
/// `queued_watcher` write. Probe misses of any kind never error.
///
/// D5.2 (spec 2026-12-08-synthesis-ledger-honesty): the row state is read
/// inside the SAME `BEGIN IMMEDIATE` transaction as the probe. A TERMINAL
/// state (`ingested`/`skipped`/`failed` — a watcher outcome that landed
/// during the lock window) writes nothing and is returned as-is; the kick
/// never replaces a terminal outcome. Otherwise the winner (`ingested` vs
/// `queued_watcher`) is written and returned. The degraded fallback is the
/// single D5.2 conditional statement plus the normative read-back; a
/// read-back failure keeps the pre-existing Err behavior (#396 spec §9).
/// The return value is always the state ACTUALLY on the row.
fn record_contended_kick(
    conn: &rusqlite::Connection,
    canonical_root: Option<&std::path::Path>,
    virtual_root: Option<&std::path::Path>,
    rel_path: &str,
    model: &str,
) -> Result<String> {
    // An underivable canonical root or unreadable file reads as not current.
    let disk_hash = canonical_root
        .and_then(|root| std::fs::read(root.join(rel_path)).ok())
        .map(|bytes| crate::hasher::hash_bytes(&bytes));
    if disk_hash.is_none() {
        // Spec D5/§9 promise one stderr note when the derivation fails —
        // the write stays queued_watcher (safe), but never silently.
        eprintln!(
            "[wisdom_deposit] watermark probe skipped for {rel_path}: no canonical root or unreadable file"
        );
    }
    let doc_keys = deposit_doc_key_forms(canonical_root, virtual_root, rel_path);
    let attempt = || -> Result<String> {
        let tx =
            rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        // D5.2: the row state rides the SAME `BEGIN IMMEDIATE` transaction
        // as the probe — a terminal state wins outright and the kick writes
        // nothing (the tx is dropped uncommitted; nothing was written).
        let row_state: Option<String> = tx
            .query_row(
                "SELECT state FROM deposit_kick_state WHERE path = ?1",
                [rel_path],
                |r| r.get(0),
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })
            .map_err(|e| anyhow!("kick-state read failed: {e}"))?;
        if row_state.as_deref().is_some_and(is_terminal_kick_state) {
            return Ok(row_state.expect("terminal state checked above"));
        }
        let clean = disk_hash.as_deref().is_some_and(|h| {
            match any_document_clean(&tx, &doc_keys, h, model) {
                Ok(clean) => clean,
                // Round-3 review: a probe error degrades to "not current"
                // (safe), but never silently — one stderr line so a broken
                // documents read shows up.
                Err(probe_err) => {
                    eprintln!(
                        "[wisdom_deposit] watermark probe error for {rel_path}: {probe_err:#}"
                    );
                    false
                }
            }
        });
        let state = if clean { "ingested" } else { "queued_watcher" };
        set_kick_state(&tx, rel_path, state, None)?;
        tx.commit()?;
        Ok(state.to_string())
    };
    match attempt().or_else(|_| attempt()) {
        Ok(state) => Ok(state),
        Err(e) => {
            eprintln!(
                "[wisdom_deposit] watermark probe attempts failed for {rel_path}, degrading to conditional queued_watcher write: {e:#}"
            );
            // D5.2 degraded fallback: ONE conditional statement (the
            // terminal guard) + the normative read-back.
            fallback_queued_watcher_write(conn, rel_path)
        }
    }
}

fn run_kick(
    db_path: PathBuf,
    vault_dir: PathBuf,
    rel_path: String,
    profile: crate::embedder::EmbedProfile,
) -> String {
    run_kick_with(db_path, vault_dir, rel_path, profile, None)
}

/// [`run_kick`] with an injected LLM completer for the librarian leg —
/// Task 9's stated/ capture test seam (spec §3.7.4: the extraction pipeline
/// itself is unchanged; only the completion call site is substituted).
/// `Some(_)` skips the `llm_generation_configured` gate, since the caller is
/// the host. Not an agent surface: nothing outside `#[cfg(test)]` passes a
/// completer.
///
/// Returns the D5.2 state string: the state ACTUALLY on the ledger row when
/// this kick ends — the lock-lost `record_contended_kick` return, the
/// host-unavailable exit's read-back, the kick's own outcome write
/// (`ingested`/`skipped`), or `failed` after a persisted failure. On any
/// `Err` outcome the kick persists `failed` and returns the state it reads
/// back after the persist (WI-C, owner ruling a); when the read-back also
/// fails it returns `failed`.
pub(crate) fn run_kick_with(
    db_path: PathBuf,
    vault_dir: PathBuf,
    rel_path: String,
    profile: crate::embedder::EmbedProfile,
    completer: Option<&dyn crate::librarian::LlmCompleter>,
) -> String {
    let _serial = KICK_SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let outcome = (|| -> Result<String> {
        // Retry only on genuine contention ("already locked"), not on
        // real acquisition errors (permissions etc.) — those fail fast.
        let mut lock = Err(anyhow!("vault lock: not attempted"));
        for attempt in 0..=KICK_LOCK_RETRIES {
            lock = crate::watcher::VaultLock::acquire(&brain_dir_of(&db_path));
            match &lock {
                Ok(_) => break,
                Err(e) => {
                    let contended = format!("{e:#}").contains("already locked");
                    if !contended {
                        return Err(anyhow!("vault lock: {e:#}"));
                    }
                    // §7.4.3 test sync: park after the rejected contended
                    // acquisition while the test gate is armed (cfg(test)
                    // only — production builds never compile this call).
                    #[cfg(test)]
                    kick_retry_gate_arrive();
                    if attempt == KICK_LOCK_RETRIES {
                        // Still held by another process (`ct watch` / the app
                        // worker): its file event owns this deposit (spec D3).
                        // Not a failure.
                        let conn = rusqlite::Connection::open_with_flags(
                            &db_path,
                            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
                        )
                        .with_context(|| format!("open brain {}", db_path.display()))?;
                        conn.busy_timeout(std::time::Duration::from_secs(5)).ok();
                        let model = crate::librarian::active_generation_model(
                            crate::setup::recommended_model(),
                        );
                        let (canonical_root, virtual_root) = deposit_root_forms(Some(&vault_dir));
                        return record_contended_kick(
                            &conn,
                            canonical_root.as_deref(),
                            virtual_root.as_deref(),
                            &rel_path,
                            &model,
                        );
                    }
                    std::thread::sleep(std::time::Duration::from_millis(KICK_LOCK_RETRY_MS));
                }
            }
        }
        let _lock = lock?;
        let mut conn = rusqlite::Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .with_context(|| format!("open brain {}", db_path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5)).ok();

        // B1 round 2 (mechanism v2): the ingest TABLE KEY is the SAME
        // canonical-root derivation every other regime uses — the
        // vault-relative `rel_path` would stage `documents.path = rel`,
        // missing the virtual-absolute attestation/attribution joins
        // (commit.rs, queue.rs). `rel_path` remains the kick-ledger/status
        // handle and the read handle below.
        let doc_key =
            crate::db::queue::virtual_path_key_at_root(&vault_dir, std::path::Path::new(&rel_path))
                .map_err(|e| anyhow!("canonical vault root: {e:#}"))?;
        // The bytes are read from the vault, not the process CWD.
        let read_path = vault_dir.join(&rel_path).to_string_lossy().into_owned();
        // §8(c) caller contract (Task 9, belt-and-suspenders): force is false
        // here, so the funnel never refuses today — but if a future reason
        // ever produces a typed refusal, the true refusal text is captured
        // verbatim and threaded to the host gate, which lands the honest
        // terminal `failed` row (#474, owner design pin 2026-12-10). The
        // refusal is still NOT a kick failure — the error is consumed here,
        // never re-raised. Downcast BEFORE the map_err.
        //
        // NOTE (known gap F1, lane LEDGER): on the usable-host path the
        // typed refusal is NOT consulted today — `ingest_refusal` is
        // silently dropped there, so a refused document can still end
        // `ingested`. Documented here so a future change that makes
        // refusals reachable on that path (e.g. force=true) cannot miss it.
        let ingest_refusal: Option<String> = crate::pipeline::ingest_document_virtual(
            &conn,
            &profile,
            &doc_key,
            &read_path,
            false,
            Some(vault_dir.to_string_lossy().as_ref()),
        )
        .map(|()| None)
        .or_else(|e| {
            if e.downcast_ref::<crate::pipeline::IngestRefused>().is_some() {
                Ok(Some(format!("{e:#}")))
            } else {
                Err(e)
            }
        })
        .map_err(|e| anyhow!("ingest: {e:#}"))?;
        // D5.3 (spec 2026-12-08-synthesis-ledger-honesty): the kick-owned
        // `chunked` write is conditional — a terminal state (a watcher
        // outcome that landed during the lock window) is never replaced by
        // an intermediate write.
        set_kick_state_if_non_terminal(&conn, &rel_path, "chunked", None)?;

        // Librarian leg. `generate_summary` consults folder rules itself
        // (agents = synthesize + auto_approve after V25; stated = Task 9's
        // `synthesize` + auto-approve row); with no configured generation
        // provider it errors — that's `chunked` (no librarian host), not
        // `failed`. Config is re-checked HERE rather than passed in from the
        // spawn site so the ledger decision always matches the config this
        // kick actually runs under. An injected completer (test seam) skips
        // the config gate — the caller IS the host.
        // #346 W3: the supersession applier needs no generation host.
        if completer.is_none()
            && !rel_path.starts_with(SUPERSESSIONS_PREFIX)
            && !matches!(
                crate::librarian::llm_generation_configured(),
                crate::librarian::LlmGenerationReadiness::Usable
            )
        {
            // OQ-4 part 2 ruling A: the parked row is rewritten to
            // `no_ingest_host` (D5.3-guarded — a terminal state survives),
            // so a late lock win never parks a processed deposit at
            // `chunked`. Ruling B (#474, owner design pin 2026-12-10): a
            // typed ingest refusal lands `failed` carrying the true refusal
            // text, also D5.3-guarded. Returns the state on the row
            // (read-back rule).
            return host_unavailable_exit(&conn, &rel_path, ingest_refusal.as_deref());
        }
        let model = crate::librarian::active_generation_model(crate::setup::recommended_model());
        let gen_result = match completer {
            Some(c) => {
                crate::librarian::generate_summary_with(&mut conn, &doc_key, &model, false, c)
            }
            // B1 round 2: the librarian leg resolves the document under the
            // SAME canonical `documents.path` key the ingest staged above;
            // `get_folder_mode` relativizes it against the configured root
            // for V25's vault-relative folder rules.
            None => crate::librarian::generate_summary(&mut conn, &doc_key, &model, false),
        };
        match gen_result {
            Ok(()) => {
                // D3: run the watermark probe BEFORE the outcome write — the
                // same `model` binding the librarian leg used and the same
                // `doc_key` the ingest staged. A current watermark writes
                // `ingested`; ANY other result — every skip class (NULL or
                // stale watermark) and a probe miss — writes `skipped`
                // (before D3 this arm wrote `ingested` for every `Ok`,
                // sealing skip classes as a lane disagreement with the
                // watcher lane). A probe-side FILE-READ error logs ONE
                // stderr line naming the path and the error (D2 stderr
                // rule, §7.3.6) and degrades to not-current. A probe-side
                // DB error is NOT a skip: the probe helper returns `Err`
                // (§7.5.6 census rule, D4's watermark-read error rule) and
                // the outer failure write records `failed` with the reason.
                let disk_hash = match std::fs::read(&read_path) {
                    Ok(bytes) => Some(crate::hasher::hash_bytes(&bytes)),
                    Err(e) => {
                        eprintln!(
                            "[wisdom_deposit] watermark probe could not read {}: {e}",
                            read_path
                        );
                        None
                    }
                };
                let state = resolve_kick_outcome_probe(
                    &conn,
                    std::slice::from_ref(&doc_key),
                    disk_hash,
                    model.as_str(),
                )?;
                set_kick_state(&conn, &rel_path, state, None)?;
                Ok(state.to_string())
            }
            Err(e) => {
                set_kick_state(&conn, &rel_path, "failed", Some(&format!("{e:#}")))?;
                Ok("failed".to_string())
            }
        }
    })();

    // Persist the outcome outside the closure (needs its own connection when
    // the closure failed before opening one).
    if let Err(err) = outcome {
        // No-create open (with_rw contract): a vanished brain must not be
        // resurrected as an empty database just to record a kick outcome.
        if let Ok(conn) = rusqlite::Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        ) {
            // WI-C: return the state READ BACK after the persist attempt —
            // the row may keep a prior state when the persist lost its race
            // (D5.2 read-back rule, spec §7.4.1–4; owner ruling a).
            return persist_failure_and_read_back(&conn, &rel_path, &err);
        }
        // No connection at all: the intended state is all we have.
        return "failed".to_string();
    }
    outcome.expect("Err outcome returned above")
}

// ---------------------------------------------------------------------------
// Dispatchers
// ---------------------------------------------------------------------------

type KickHandle = tokio::task::JoinHandle<()>;

/// Fail-closed audit row + initial kick-ledger row in ONE transaction.
///
/// The ledger write goes through with_rw (ctx.conn is READ-ONLY in the MCP
/// sidecar). Committing both rows atomically matters in both directions: two
/// separate writes could leave an audit row whose ledger write failed right
/// after it — an audit trail asserting a durable write that was compensated
/// away — or, had the order been reversed, a ledger row with no audit. If
/// this fails, the caller removes the file, so file, audit, and ledger land
/// or vanish together.
async fn audit_and_seed_kick(
    ctx: &ToolDispatchContext,
    tool: &'static str,
    path: String,
    initial_state: &'static str,
    kick_error: Option<&'static str>,
    attribution: Option<DepositAttribution>,
    vault: &std::path::Path,
) -> Result<bool> {
    let client = ctx.client.clone();
    let vault_owned = vault.to_path_buf();
    let audit_path = path.clone();
    let kick_rel = path;
    // Deposit-attribution TABLE KEY: the watcher's virtual-absolute
    // `documents.path` form (`virtual_path_key`, defect B1) — the queue's
    // attribution join (`da.document_path = d.path`, queue.rs:307) matches
    // against the watcher-staged row. `kick_rel` stays the ledger/status
    // handle (vault-relative).
    // B1 round 2 (mechanism v2): the attribution TABLE KEY is derived
    // through the CANONICAL root — `vault` may be a symlinked/relative
    // configured path, and the queue's attribution join
    // (`da.document_path = d.path`, queue.rs:307) matches against rows
    // staged/ingested under the canonical form in EVERY regime (watcher and
    // kick alike). `kick_rel` stays the ledger/status handle
    // (vault-relative).
    let attribution_key = if attribution.is_some() {
        Some(crate::db::queue::virtual_path_key_at_root(
            vault,
            std::path::Path::new(&kick_rel),
        )?)
    } else {
        None
    };
    ctx.with_rw(move |conn| {
        let tx = conn
            .transaction()
            .map_err(|e| anyhow!("kick ledger tx open failed: {e}"))?;
        crate::tool_dispatch::log_agent_access_checked(
            &tx,
            &client,
            tool,
            Some(audit_path.as_str()),
            "write",
        )?;
        // `no_ingest_host` carries its CAUSE in the error column (#362):
        // `blocked_by_privacy_mode` when strict privacy mode is what blocks
        // the configured External provider, NULL for other causes.
        set_kick_state(&tx, &kick_rel, initial_state, kick_error)?;
        // WI-A (#479): a watcher outcome that landed before this seed is
        // staged in deposit_pending_watcher_outcome; apply it to the fresh
        // row now (same D5.1 guard the post-seed flip uses) and clear it.
        // BEST-EFFORT (r1 M3 adjudication): an apply error is logged and the
        // seed proceeds — NEVER abort the deposit here; worst case degrades
        // to today's fresh-kick behavior.
        let applied_terminal = match apply_staged_watcher_outcome(&tx, &vault_owned, &kick_rel) {
            Ok(applied) => applied,
            Err(apply_err) => {
                eprintln!(
                    "[wisdom_deposit] staged watcher-outcome apply failed for {kick_rel} (best-effort, seed continues): {apply_err:#}"
                );
                false
            }
        };
        // Deposit-time attribution index (Task 1, spec rev 4.1 §1): the
        // frontmatter is parsed HERE — inside the same transaction as the
        // audit + kick-ledger writes — so file, audit, ledger, and index all
        // land or vanish together. The table is a derived cache keyed by
        // document path; the FILE remains authoritative (a re-ingest
        // repopulates the index from it).
        if let Some(a) = attribution {
            tx.execute(
                "INSERT OR REPLACE INTO deposit_attribution
                     (document_path, speaker, kind, source, deposited_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    attribution_key.expect("key derived whenever attribution is present"),
                    a.speaker,
                    a.kind.as_str(),
                    a.source,
                    chrono::Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| anyhow!("deposit_attribution insert failed: {e}"))?;
        }
        tx.commit()
            .map_err(|e| anyhow!("kick ledger tx commit failed: {e}"))?;
        Ok(applied_terminal)
    })
    .await
    .map_err(|e| anyhow!("kick-state write failed: {e:#}"))
}

/// (r3-1c) Owner-ruled reply label for "the seed applied a staged TERMINAL
/// outcome; no kick spawned". Ruling: Kurt VanDusen, Discord msg
/// `1581867429640806502` (2026-12-13): `"skipped"` — the reply's `kick`
/// field reports kick-SPAWN action (`started | no_ingest_host | skipped`);
/// ledger row state stays in `wisdom_deposit_status`.
pub(crate) const KICK_LABEL_APPLIED_TERMINAL: &str = "skipped";

/// (r3-1, r4 fix 2) PURE decision — no runtime, no context, unit-testable in
/// a plain `#[test]`. Returns (spawn: bool, reply `kick` label). The label
/// mapping mirrors the former inline ternary; the `applied_final` arm
/// replaces it with the ruled value. `spawn_kick_if` itself returns `None`
/// when `!generation_configured`, so `usable=false` yields
/// `(true, "no_ingest_host")` -> `None` handle, as before.
pub(crate) fn kick_decision(applied_final: bool, usable: bool) -> (bool, &'static str) {
    if applied_final {
        // r1 M1: the staged outcome already left the row terminal — spawning
        // would overwrite it (the success write is unguarded).
        (false, KICK_LABEL_APPLIED_TERMINAL)
    } else if usable {
        (true, "started")
    } else {
        (true, "no_ingest_host")
    }
}

/// Kick-ledger error marker for the initial row. `Some` ONLY for
/// `PrivacyBlocked` — `Unconfigured` leaves `error` NULL (other causes
/// stay `no_ingest_host`-state rows with a NULL error; see
/// `initial_kick_state`). The readiness variant already carries the cause
/// from its single config load — no second config read here.
fn kick_error_marker(readiness: crate::librarian::LlmGenerationReadiness) -> Option<&'static str> {
    match readiness {
        crate::librarian::LlmGenerationReadiness::PrivacyBlocked => Some("blocked_by_privacy_mode"),
        _ => None,
    }
}

/// The initial ledger state recorded before the kick spawns (D3): a crash
/// between the ledger commit and the spawn leaves an honest trace.
///
/// `no_ingest_host` means "no USABLE generation host under the current
/// config AND privacy mode" — a Strict-mode External provider lands here
/// too (see `LlmGenerationReadiness`), not only a truly unconfigured
/// one. There is no automatic re-drive when privacy mode changes; the
/// deposit re-kicks on the next deposit/supersession of that path. When
/// privacy mode is the blocking cause, the seeded row records the marker
/// `blocked_by_privacy_mode` in the ledger's existing `error` column
/// (`kick_error_marker` / `LlmGenerationReadiness::PrivacyBlocked`);
/// other causes leave `error` NULL.
fn initial_kick_state(generation_configured: bool) -> &'static str {
    if generation_configured {
        "pending"
    } else {
        "no_ingest_host"
    }
}

/// Spawn the pipeline kick when a generation host is configured. The caller
/// already committed the initial ledger row (see [`audit_and_seed_kick`]);
/// spawning cannot fail, so file, audit row, and ledger row cannot diverge.
fn spawn_kick_if(
    generation_configured: bool,
    ctx: &ToolDispatchContext,
    vault: &std::path::Path,
    rel: &str,
) -> Option<KickHandle> {
    if !generation_configured {
        return None;
    }
    let (db_path, vault, rel, profile) = (
        ctx.db_path.clone(),
        vault.to_path_buf(),
        rel.to_string(),
        ctx.profile.clone(),
    );
    Some(tokio::task::spawn_blocking(move || {
        // The state string is D5.2's honest read-back; the dispatch path
        // already recorded it on the ledger, so the handle stays JoinHandle<()>.
        let _state = run_kick(db_path, vault, rel, profile);
    }))
}

/// Await a kick; an aborted/panicked kick must not strand the ledger at
/// 'pending' with no trace (Opus impl-review nit 4).
async fn observe_kick(handle: KickHandle, db_path: PathBuf, rel: String) {
    if let Err(join_err) = handle.await {
        if let Ok(conn) = rusqlite::Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        ) {
            let _ = set_kick_state(
                &conn,
                &rel,
                "failed",
                Some(&format!("kick task aborted: {join_err}")),
            );
        }
    }
}

fn reply_path(v: &Value) -> String {
    v["path"].as_str().unwrap_or_default().to_string()
}

fn detach_kick(ctx: &ToolDispatchContext, v: &Value, handle: Option<KickHandle>) {
    if let Some(h) = handle {
        tokio::spawn(observe_kick(h, ctx.db_path.clone(), reply_path(v)));
    }
}

async fn await_kick(ctx: &ToolDispatchContext, v: &Value, handle: Option<KickHandle>) {
    if let Some(h) = handle {
        observe_kick(h, ctx.db_path.clone(), reply_path(v)).await;
    }
}

/// Deposit-time hub resolution at the DOOR (§6.8.2). Returns
/// `(hub_id, hub_reason)`: `hub_reason` is `Some` ONLY when `hub_id` is
/// `None`, and is one of `"absent"` (MISSING param ONLY — task-8 review M2:
/// an empty/whitespace value is PRESENT but invalid and is refused below,
/// never translated to `absent`), `"wisdom_unconfigured"`, `"no_prefix"`,
/// or `"unresolved"`. A RELATIVE `repo_path` is refused at the door, and a
/// resolved hub whose id `parse_scalar_value` would misread when rendered
/// unquoted (number-like, `null`/bool, `: `-bearing — quoting nit) is
/// refused before any file is written.
fn resolve_repo_hub(
    conn: &rusqlite::Connection,
    repo_path: Option<&str>,
) -> Result<(Option<String>, Option<&'static str>)> {
    // M2: ONLY a missing param translates to `absent`; an empty/whitespace
    // value is present-but-invalid and falls through to the door refusals.
    let Some(rp) = repo_path else {
        return Ok((None, Some("absent")));
    };
    let rp = rp.trim();
    if rp.is_empty() {
        bail!("repo_path must be a non-empty ABSOLUTE path (empty/whitespace refused at the door)");
    }
    if !std::path::Path::new(rp).is_absolute() {
        bail!("repo_path must be an ABSOLUTE path (relative refused at the door): {rp}");
    }
    let cfg = crate::librarian::wisdom_config_for_conn(conn);
    use crate::config::hub_resolver::DepositHub;
    let (hub_id, reason) =
        match crate::config::hub_resolver::resolve_deposit_hub(conn, cfg.as_ref(), rp) {
            DepositHub::Hub(id) => (Some(id), None),
            DepositHub::Unconfigured => (None, Some("wisdom_unconfigured")),
            DepositHub::NoPrefix => (None, Some("no_prefix")),
            DepositHub::Unresolved(_) => (None, Some("unresolved")),
        };
    // Quoting-nit guard: the hub id renders UNQUOTED as the `hub:` frontmatter
    // scalar (§6.8.4, both legs re-parse it through the file) — a value the
    // scalar parser would misread must never be rendered; refuse at the door.
    if let Some(id) = &hub_id {
        if !crate::okf::frontmatter::renders_as_string_scalar(id) {
            bail!(
                "hub id {id:?} cannot be rendered as an unquoted frontmatter scalar \
                 (number-like, null/bool, ': '-bearing, quote-bearing, or \
                 whitespace-bearing incl. line breaks) — refused at the door"
            );
        }
    }
    Ok((hub_id, reason))
}

fn vault_dir(ctx: &ToolDispatchContext) -> Result<PathBuf> {
    ctx.vault_dir
        .clone()
        .ok_or_else(|| anyhow!("no vault configured (vault_dir unset)"))
}

/// Deposit (MCP surface): the kick runs in the background, observed so an
/// aborted task still lands in the ledger.
pub async fn dispatch_wisdom_deposit(
    ctx: &ToolDispatchContext,
    p: WisdomDepositParams,
) -> Result<Value> {
    let (v, handle) = deposit_inner(ctx, p).await?;
    detach_kick(ctx, &v, handle);
    Ok(v)
}

/// Deposit, then wait for the kick to finish. For short-lived callers (`ct`)
/// whose runtime is dropped on return: a queued `spawn_blocking` kick may
/// never start during runtime shutdown, stranding the ledger at `pending`.
pub async fn dispatch_wisdom_deposit_awaiting_kick(
    ctx: &ToolDispatchContext,
    p: WisdomDepositParams,
) -> Result<Value> {
    let (v, handle) = deposit_inner(ctx, p).await?;
    await_kick(ctx, &v, handle).await;
    Ok(v)
}

async fn deposit_inner(
    ctx: &ToolDispatchContext,
    mut p: WisdomDepositParams,
) -> Result<(Value, Option<KickHandle>)> {
    let vault = vault_dir(ctx)?;
    let rel = p.path.replace('\\', "/");
    // Delimiter-anchored prefixes (`safe_path::AGENTS_DEPOSIT_PREFIX` /
    // `SUPERSESSIONS_PREFIX` carry the trailing separator, so the checks
    // cannot match sibling directories like `agents-archive/`; canonical
    // containment in safe_vault_path remains the decisive guard — this
    // routes misuse to the clearest message).
    let in_agents = rel.starts_with(crate::vault::safe_path::AGENTS_DEPOSIT_PREFIX);
    let in_supersessions = rel.starts_with(SUPERSESSIONS_PREFIX);
    if !in_agents || in_supersessions {
        bail!(
            "deposit path must be under {AGENTS_DIR}/ (not {SUPERSESSIONS_DIR}/): {}",
            p.path
        );
    }
    if p.title.trim().is_empty() || p.body.trim().is_empty() {
        bail!("title and body are required");
    }
    // Door validation (deposit-kind-guidance spec §A.2): a kind outside
    // KIND_VOCAB fails the deposit BEFORE any file exists. Absent = untyped.
    // dm2 (Fable delta c2): empty/whitespace-only `kind` degrades to ABSENT
    // before the vocabulary check — the reader (`deposit_kind_from_content`)
    // and the commit path already treat empty as absent, and MCP callers
    // send `""`; the door's three-way split (refuse "" / treat-absent /
    // refuse-vocab) is narrowed to two-way. A real out-of-vocab value still
    // fails the deposit (mirrors the `repo_path` empty-degrades convention).
    if let Some(k) = &p.kind {
        if k.trim().is_empty() {
            p.kind = None;
        } else if !crate::wisdom_match::KIND_VOCAB.contains(&k.as_str()) {
            bail!(
                "invalid kind {:?} (must be one of: {})",
                k,
                crate::wisdom_match::KIND_VOCAB.join(", ")
            );
        }
    }
    validate_attribution(p.attribution.as_ref())?;
    // Tier-3 p2 F4: the lexical traversal vet of the user-controlled
    // sub-parent must run BEFORE the existence probe below — otherwise a
    // `..`-bearing path gets a distinguishing reply (`deposit_exists` vs
    // `unsafe deposit path`) that turns wisdom_deposit into a host file
    // existence oracle. Pure lexical check; nothing else may probe the
    // filesystem on the raw join before it passes.
    let sub_parent = std::path::Path::new(&rel)
        .strip_prefix(AGENTS_DIR)
        .ok()
        .and_then(|p| p.parent())
        .unwrap_or_else(|| std::path::Path::new(""));
    if !sub_parent
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        bail!("unsafe deposit path: traversal component in {}", p.path);
    }
    let target = vault.join(&rel);
    if target.symlink_metadata().is_ok() {
        bail!("deposit_exists: {} (append-only; supersede instead)", rel);
    }

    // Door-side hub resolution (§6.8.2) BEFORE any file is created: a relative
    // repo_path is refused here, a missing param is translated to `absent`
    // before the resolver runs (tier-3 r1 n1), and a resolved hub renders as
    // the `hub:` frontmatter key (LAST in the block).
    let (hub_id, hub_reason) = {
        let conn = ctx
            .conn
            .lock()
            .map_err(|_| anyhow!("conn mutex poisoned"))?;
        resolve_repo_hub(&conn, p.repo_path.as_deref())?
    };

    let content = render_deposit_file(
        &p.title,
        &p.body,
        p.tags.as_deref().unwrap_or(&[]),
        p.attribution.as_ref(),
        hub_id.as_deref(),
        p.kind.as_deref(),
    );
    // The whole lane chain down to the deposit's parent must exist before
    // validation: safe_vault_path's MayCreate canonicalizes the parent and
    // reports "parent directory not found" for a fresh vault (CI caught this
    // — immutable-source-files/agents/ does not exist yet there). It is
    // created one component at a time FROM THE VAULT ROOT refusing symlinked
    // components: `create_dir_all` would follow a symlink planted at
    // `immutable-source-files` (or `agents`) and materialize the lane tree
    // outside the vault before safe_vault_path rejects the write. The
    // user-controlled sub-parent (a deposit may live deeper, e.g.
    // `agents/topic/note.md) is vetted above (Tier-3 p2 F4 moved the check
    // ahead of the existence probe) — plain names only, so nothing is
    // created outside the lane before validation runs.
    let lane_rel = std::path::Path::new(AGENTS_DIR).join(sub_parent);
    crate::okf::write::create_parents_no_symlink(&vault, &lane_rel)
        .map_err(|e| anyhow!("unsafe deposit path: {e}"))?;
    // Validate, then write to the *validated* path (not the raw join):
    // safe_vault_path canonicalizes every parent and rejects symlinked or
    // traversal parents (fail-closed), so its return value is the only path
    // bytes may land on.
    let validated = crate::vault::safe_path::safe_vault_path(
        &vault,
        &rel,
        &[AGENTS_DIR],
        crate::vault::safe_path::PathMode::MayCreate,
    )
    .map_err(|e| anyhow!("unsafe deposit path: {e}"))?;
    // Exclusive create closes the pre-check/rename TOCTOU: two concurrent
    // same-path deposits can no longer both pass and silently overwrite each
    // other (append-only, INTENT rule 9). temp+rename replace would.
    let write_result = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&validated)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(content.as_bytes())?;
            f.sync_all()
        });
    match write_result {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            bail!("deposit_exists: {} (append-only; supersede instead)", rel)
        }
        Err(e) => return Err(anyhow!("deposit write failed: {e}")),
    }

    // Audit + initial kick-ledger row (fail-closed, ONE RW transaction, same
    // contract as the removed curated write tools) — `wisdom_` joins the
    // curated audit class.
    //
    // The file write above cannot share the audit's transaction, so a failure
    // here compensates by removing the just-created file: the caller must be
    // able to retry the same path instead of wedging on `deposit_exists`
    // forever. Seeding the ledger in the same transaction closes the inverse
    // hole: an audit row can no longer outlive a deposit whose kick-ledger
    // write failed right after the audit commit.
    let readiness = crate::librarian::llm_generation_configured();
    let kick_error = kick_error_marker(readiness);
    // Bound once (impl review r2 minor 4): the ledger state, the spawn
    // decision and the reply label read the SAME readiness verdict.
    let usable = matches!(readiness, crate::librarian::LlmGenerationReadiness::Usable);
    let applied_final = match audit_and_seed_kick(
        ctx,
        "wisdom_deposit",
        rel.clone(),
        initial_kick_state(usable),
        kick_error,
        p.attribution.clone(),
        &vault,
    )
    .await
    {
        Ok(applied) => applied,
        Err(e) => {
            let _ = std::fs::remove_file(&validated);
            clear_staged_watcher_outcome_best_effort(&ctx.db_path, &vault, &validated);
            return Err(e);
        }
    };

    // Kick (D3): full pipeline, lock-serialized. The ledger row is committed
    // above, before the spawn, so a crash in between leaves an honest trace.
    // Reply label: `started` when a kick spawned; `skipped` when a staged
    // terminal outcome applied at seed time (WI-A, owner-ruled) and no kick
    // spawns — `kick_decision` owns the mapping.
    let (do_spawn, kick_label) = kick_decision(applied_final, usable);
    let handle = if do_spawn {
        spawn_kick_if(usable, ctx, &vault, &rel)
    } else {
        None
    };

    // Reply contract (§6.8.5): `hub` is always present; `hub_reason` carries
    // the four null-reasons ONLY when `hub` is null (success has no reason in
    // the contract's value set) and is REPLY-ONLY — status never echoes it
    // (spec rev-9 m1).
    let mut reply = json!({
        "path": rel,
        "pending": true,
        "kick": kick_label,
        "hub": hub_id,
    });
    if let Some(reason) = hub_reason {
        reply["hub_reason"] = json!(reason);
    }
    Ok((reply, handle))
}

/// Agent-facing ingest state for one deposited file (`wisdom_deposit_status`
/// tool + `ct wisdom status`): live-evidence facts for the document, the
/// kick-ledger state, and the state machine that reconciles them (INTENT
/// rule 3). The vault-relative path is the caller's handle; document probes
/// use the canonical key form the kick stages (see [`deposit_status_row`]).
/// Rung-3 (tier-1.5) MAJOR-1: the deposit-status path guard. The
/// `immutable-source-files/agents/` prefix alone does NOT contain the path —
/// a `..` segment would escape the vault, and `deposit_status_row`'s hub
/// re-read does a plain `fs::read_to_string` on `vault_root.join(rel)`.
/// Reject any `..` segment up front (absolute paths already fail the prefix).
fn deposit_status_path(raw: &str) -> Result<String> {
    let rel = raw.replace('\\', "/");
    if !rel.starts_with(crate::vault::safe_path::AGENTS_DEPOSIT_PREFIX)
        || rel.split('/').any(|seg| seg == "..")
    {
        bail!("not a deposit path: {raw}");
    }
    Ok(rel)
}

pub async fn dispatch_wisdom_deposit_status(
    ctx: &ToolDispatchContext,
    p: WisdomDepositStatusParams,
) -> Result<Value> {
    let rel = deposit_status_path(&p.path)?;
    let audit_path = rel.clone();
    let client = ctx.client.clone();
    ctx.with_rw(move |conn| {
        crate::tool_dispatch::log_agent_access_checked(
            conn,
            &client,
            "wisdom_deposit_status",
            Some(audit_path.as_str()),
            "read",
        )
    })
    .await?;
    let conn = ctx
        .conn
        .lock()
        .map_err(|_| anyhow!("conn mutex poisoned"))?;
    deposit_status_row(&conn, &rel, ctx.vault_dir.as_deref())
}

/// Read-only list of deposits without LIVE librarian evidence (D6):
/// everything on the kick ledger whose document has no un-archived fact —
/// structurally isolated from recall (INTENT rule 3: an ingested fact is
/// never listed).
pub async fn dispatch_wisdom_pending(ctx: &ToolDispatchContext) -> Result<Value> {
    let client = ctx.client.clone();
    ctx.with_rw(move |conn| {
        crate::tool_dispatch::log_agent_access_checked(
            conn,
            &client,
            "wisdom_pending",
            None,
            "read",
        )
    })
    .await?;
    let conn = ctx
        .conn
        .lock()
        .map_err(|_| anyhow!("conn mutex poisoned"))?;
    // D6: deposits without LIVE librarian evidence — including `chunked`,
    // deferred supersession deposits, and deposits whose facts were later
    // archived (the same `deleted_at IS NULL` filter as the status probe, so
    // the two views of "in recall" cannot disagree). Structural isolation
    // from recall: separate tool, separate code path.
    //
    // #325: `deposit_kick_state.path` is the vault-RELATIVE handle while
    // the evidence join yields absolute `documents.path` keys (canonical
    // kick form, B1 round 2; virtual watcher form, issue #204), so a
    // single-query `NOT IN` never matched and an ingested deposit stayed
    // listed forever — INTENT rule 3: "`wisdom_pending` never lists it."
    // Derive each ledger row's key in EVERY form its document row can
    // carry and exclude against the evidence key set. A row whose root
    // cannot be resolved stays listed: ingest cannot be proven, so pending
    // is the honest answer.
    let mut evidence_stmt = conn
        .prepare(
            "SELECT DISTINCT d.path FROM librarian_evidence le
              JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id
              JOIN documents d ON d.id = ps.doc_id
              JOIN llm_wiki_entries e ON e.id = le.entry_id AND e.deleted_at IS NULL",
        )
        .map_err(|e| anyhow!("pending query failed: {e}"))?;
    let ingested_keys: std::collections::HashSet<String> = evidence_stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| anyhow!("pending query failed: {e}"))?
        .collect::<std::result::Result<std::collections::HashSet<_>, _>>()
        .map_err(|e| anyhow!("pending query failed: {e}"))?;
    let mut stmt = conn
        .prepare("SELECT path FROM deposit_kick_state ORDER BY path")
        .map_err(|e| anyhow!("pending query failed: {e}"))?;
    let paths: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| anyhow!("pending query failed: {e}"))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("pending query failed: {e}"))?;
    let mut items = Vec::new();
    // #325: roots resolved ONCE (the canonical leg is a `canonicalize`
    // syscall — never per ledger row); each row is then excluded against
    // EVERY key form its document row can carry (canonical kick form,
    // virtual watcher form, legacy relative handle — see
    // [`deposit_doc_key_forms`]).
    let (canonical_root, virtual_root) = deposit_root_forms(ctx.vault_dir.as_deref());
    for p in paths {
        let forms = deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), &p);
        if forms.iter().any(|k| ingested_keys.contains(k)) {
            continue;
        }
        // #346: a supersession that ended without a fact is processed too —
        // any recorded outcome that no longer waits (a rejected proposal, a
        // duplicate). A routed one still waiting for a person stays listed.
        if p.starts_with(SUPERSESSIONS_PREFIX)
            && crate::librarian::supersession::recorded_outcome(&conn, &forms)
                .map_err(|e| anyhow!("pending query failed: {e}"))?
                .is_some_and(|o| !o.pending)
        {
            continue;
        }
        // mtime comes from the vault root only: with no configured
        // vault_dir the fallback must NOT stat vault-relative paths against
        // the process CWD (a sibling file there would answer with a real
        // mtime from the wrong tree).
        let mtime = ctx.vault_dir.as_deref().and_then(|root| {
            std::fs::symlink_metadata(root.join(&p))
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
        });
        items.push(json!({ "path": p, "deposited_at": mtime }));
    }
    Ok(json!({ "pending": items }))
}

/// Supersession (MCP surface): background kick, see [`dispatch_wisdom_deposit`].
pub async fn dispatch_wisdom_propose_supersession(
    ctx: &ToolDispatchContext,
    p: WisdomProposeSupersessionParams,
) -> Result<Value> {
    let (v, handle) = supersession_inner(ctx, p).await?;
    detach_kick(ctx, &v, handle);
    Ok(v)
}

/// Supersession, then wait for the kick (see
/// [`dispatch_wisdom_deposit_awaiting_kick`]).
pub async fn dispatch_wisdom_propose_supersession_awaiting_kick(
    ctx: &ToolDispatchContext,
    p: WisdomProposeSupersessionParams,
) -> Result<Value> {
    let (v, handle) = supersession_inner(ctx, p).await?;
    await_kick(ctx, &v, handle).await;
    Ok(v)
}

async fn supersession_inner(
    ctx: &ToolDispatchContext,
    p: WisdomProposeSupersessionParams,
) -> Result<(Value, Option<KickHandle>)> {
    let target = match (p.target_source_ref.as_deref(), p.target_fact_id.as_deref()) {
        (Some(_), Some(_)) => bail!("supply exactly one of target_source_ref / target_fact_id"),
        (None, None) => bail!("supply exactly one of target_source_ref / target_fact_id"),
        // Shape-check only (plan: `^librarian-[0-9a-f]{32}$`): application is
        // deferred to the Active Librarian, so a valid-shaped token with no
        // live row today is NOT rejected here — the file must still land.
        (Some(r), None) => {
            if !crate::db::commit::is_librarian_source_ref_token(r) {
                bail!("target_source_ref must match ^librarian-[0-9a-f]{{32}}$");
            }
            r.to_string()
        }
        (None, Some(id)) => {
            // Resolve the brain id to its librarian token (supersession files
            // carry the stable token; the Librarian's application spec keys
            // on it). Archived (soft-deleted) facts are excluded: their
            // tokens no longer resolve to live entries downstream, so a
            // supersession file naming one would dead-end the reconcile.
            let conn = ctx
                .conn
                .lock()
                .map_err(|_| anyhow!("conn mutex poisoned"))?;
            let token: Option<String> = conn
                .query_row(
                    "SELECT source_ref FROM llm_wiki_entries
                      WHERE id = ?1 AND deleted_at IS NULL",
                    [id],
                    |r| r.get(0),
                )
                .map(Some)
                .or_else(|e| match e {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })
                .map_err(|e| anyhow!("target lookup failed: {e}"))?;
            let token =
                token.ok_or_else(|| anyhow!("target_fact_id not found or archived: {id}"))?;
            // Same shape gate as the target_source_ref path: a legacy or
            // path-shaped source_ref would render a `supersedes:` line the
            // Active Librarian's application pass (which keys on the exact
            // token shape, D5) can never match — the supersession dead-ends
            // while status honestly reads pending. Refuse instead.
            if !crate::db::commit::is_librarian_source_ref_token(&token) {
                bail!(
                    "target_fact_id {id} resolves to a source_ref that is not a \
                     librarian token: {token}"
                );
            }
            token
        }
    };

    validate_attribution(p.attribution.as_ref())?;
    let vault = vault_dir(ctx)?;
    let content = render_supersession_file(
        &target,
        &p.replacement_title,
        &p.replacement_body,
        &p.reason,
        p.attribution.as_ref(),
    );
    // Lane chain first (fixed constant, not user input), created one
    // component at a time from the vault root refusing symlinked components
    // (a symlinked `immutable-source-files`/`agents` must not be followed
    // outside the vault), then validate, then exclusive-create on the
    // validated path — same contract as deposits.
    crate::okf::write::create_parents_no_symlink(&vault, std::path::Path::new(SUPERSESSIONS_DIR))
        .map_err(|e| anyhow!("unsafe supersession path: {e}"))?;

    // The filename is server-generated (`supersession-{now_ms}.md`): two
    // proposals inside one millisecond would collide on the exclusive
    // create, and the second caller would get a bogus `deposit_exists` for a
    // path it never chose. Retry with a fresh stamp plus a sequence suffix
    // instead — the real collision guard stays the exclusive create.
    let mut landed: Option<(String, PathBuf)> = None;
    for attempt in 0..8u32 {
        let stamp = now_ms();
        let candidate = if attempt == 0 {
            format!("{SUPERSESSIONS_DIR}/supersession-{stamp}.md")
        } else {
            format!("{SUPERSESSIONS_DIR}/supersession-{stamp}-{attempt}.md")
        };
        let validated = crate::vault::safe_path::safe_vault_path(
            &vault,
            &candidate,
            &[SUPERSESSIONS_DIR],
            crate::vault::safe_path::PathMode::MayCreate,
        )
        .map_err(|e| anyhow!("unsafe supersession path: {e}"))?;
        let write_result = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&validated)
            .and_then(|mut f| {
                use std::io::Write;
                f.write_all(content.as_bytes())?;
                f.sync_all()
            });
        match write_result {
            Ok(()) => {
                landed = Some((candidate, validated));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(anyhow!("supersession write failed: {e}")),
        }
    }
    let (rel, validated) = landed
        .ok_or_else(|| anyhow!("supersession filename collision: 8 attempts in one millisecond"))?;

    // Audit + initial kick-ledger row in one transaction, with the same
    // compensating file removal as the deposit lane: a failure must leave
    // the caller able to retry rather than wedged on a path it never chose.
    // #346 W3 (INTENT rule 6): applying a supersession needs no generation
    // host, so the ledger, the spawn and the reply label never consult one.
    let applied_final = match audit_and_seed_kick(
        ctx,
        "wisdom_propose_supersession",
        rel.clone(),
        initial_kick_state(true),
        None,
        p.attribution.clone(),
        &vault,
    )
    .await
    {
        Ok(applied) => applied,
        Err(e) => {
            let _ = std::fs::remove_file(&validated);
            return Err(e);
        }
    };

    // Kick: the file ingests, then the Librarian applies the supersession by
    // the fixed precedence rules instead of running synthesis
    // (`librarian::supersession`). The reply is `pending` because the apply
    // has not happened yet; `wisdom_deposit_status` reports the outcome.
    // (`kick: "skipped"` — T4 r1 nit: when a staged terminal outcome already
    // left the row final, the spawn is suppressed and the pending apply will
    // NOT ride a kick; consumers must read the row state, not infer it from
    // this field.)
    let (do_spawn, kick_label) = kick_decision(applied_final, true);
    let handle = if do_spawn {
        spawn_kick_if(true, ctx, &vault, &rel)
    } else {
        None
    };

    Ok((
        json!({
            "path": rel,
            "supersedes": target,
            "pending": true,
            "kick": kick_label,
        }),
        handle,
    ))
}

// ---------------------------------------------------------------------------
// Tests (TDD — spec §2 subset that is unit-level; integration lives in
// mcp_integration.rs)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Open a REAL migrated scratch brain (folder_rules, librarian_evidence,
    /// curated_proposals, deposit_kick_state all present via open_app_db) with
    /// the brain env redirected at `dir`. Must be called INSIDE
    /// [`with_brain`]'s env scope (same discipline as tool_dispatch::with_brain).
    fn wisdom_ctx(dir: &std::path::Path) -> ToolDispatchContext {
        std::fs::create_dir_all(dir.join("immutable-source-files/agents/supersessions")).unwrap();
        let config = json!({ "vault_path": dir.to_str().unwrap() });
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        // Rooted open (like production): VaultRoots from config.json so V22
        // stamps — and V25, which is gated on V22, runs with it.
        let db = crate::db::connection::AppDb::open_with_config(
            &dir.join("brain.db"),
            dir.join("config.json"),
        )
        .unwrap();
        let conn = db.0;
        ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: crate::embedder::EmbedProfile::default(),
            vault_dir: Some(dir.to_path_buf()),
            client: "test".into(),
            db_path: dir.join("brain.db"),
            rw_conn: Arc::new(Mutex::new(None)),
        }
    }

    /// Run an async test body with brain paths redirected into `dir`
    /// (issue #178 discipline: never resolve the LIVE ~/.brain). `temp_env`
    /// is synchronous and globally serialized, so the runtime is built inside
    /// the redirected scope.
    fn with_brain<F: std::future::Future<Output = ()>>(
        dir: &std::path::Path,
        body: impl FnOnce() -> F,
    ) {
        let brain = dir.to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
                ("CURATED_EMBED_STUB", Some("constant8")),
            ],
            || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("test runtime")
                    .block_on(body());
            },
        );
    }

    /// D3 outcome probe (ladder rung 1, 2026-12-09): a probe DB error is an
    /// `Err`, never the terminal `skipped` (§7.5.6 census rule: a transient
    /// condition must never reach `Ok` without a current watermark; D4
    /// treats a watermark-read error as `Err`). The D2 file-read
    /// degradation (None hash) stays the not-current skip.
    #[test]
    fn kick_probe_db_error_is_err_not_terminal_skip() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let db = crate::db::connection::AppDb::open_with_config(
                &dir.join("brain.db"),
                dir.join("config.json"),
            )
            .unwrap();
            let conn = db.0;
            let doc_keys = ["doc".to_string()];

            // The injected DB error: the probe SELECT runs against a
            // missing `documents` table.
            conn.execute("DROP TABLE documents", []).unwrap();
            let err =
                resolve_kick_outcome_probe(&conn, &doc_keys, Some("hash".to_string()), "model")
                    .unwrap_err();
            assert!(
                format!("{err:#}").contains("watermark probe read failed"),
                "probe DB error must surface as Err with a reason, got: {err:#}"
            );

            // The D2 degradation is untouched: an unreadable path (None
            // hash) is the not-current skip — it must never hit the DB.
            let state = resolve_kick_outcome_probe(&conn, &doc_keys, None, "model").unwrap();
            assert_eq!(state, "skipped");
        });
    }

    #[test]
    fn deposit_writes_file_and_reports_honest_state() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);

            let v = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/note-1.md".into(),
                    title: "Alpha ships v2".into(),
                    body: "Alpha v2 ships 2026-11-01 behind a flag.".into(),
                    tags: Some(vec!["alpha".into()]),
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            assert_eq!(v["pending"], serde_json::json!(true));
            let file = std::fs::read_to_string(dir.join("immutable-source-files/agents/note-1.md"))
                .unwrap();
            assert!(file.starts_with("# Alpha ships v2"));
            assert!(file.contains("Alpha v2 ships 2026-11-01"));

            // Append-only: same path again errors.
            let err = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/note-1.md".into(),
                    title: "x".into(),
                    body: "y".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("deposit_exists"), "{err}");
        });
    }

    #[test]
    fn deposit_rejects_agents_sibling_dirs_with_lane_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let err = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents-archive/note.md".into(),
                    title: "x".into(),
                    body: "y".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string().contains("deposit path must be under"),
                "lane error, got: {err}"
            );
        });
    }

    #[test]
    fn status_failed_kick_does_not_latch_over_live_evidence() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            // Deposit (kick will fail or stall without generation, fine).
            let rel = "immutable-source-files/agents/evidence-note.md";
            dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Evidence note".into(),
                    body: "body".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            // Simulate a transient kick failure stamped in the ledger...
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, rel, "failed", Some("synthetic failure")).unwrap();
            }
            // ...then the Librarian actually landing evidence for the doc
            // (#325: seeded under the CANONICAL documents key a real kick
            // stages — B1 round 2 — not the vault-relative handle).
            let doc_key =
                crate::db::queue::virtual_path_key(&dir.canonicalize().unwrap().join(rel)).unwrap();
            {
                let conn = ctx.conn.lock().unwrap();
                conn.execute_batch(
                    "INSERT INTO llm_wiki_entries (
                         id, entity_id, title, body, tags, confidence, source_type,
                         source_hash, source_ref, created_at, updated_at,
                         last_accessed_at, access_count, deleted_at,
                         embedding_blob, embedding
                     ) VALUES ('e1', 'ent1', 't', 'b', '[]', 'inferred',
                               'librarian_inferred', NULL,
                               'librarian-abc123def456abc123def456abc12345',
                               100, 100, NULL, 0, NULL, NULL, NULL);
                     INSERT INTO librarian_evidence
                         (entry_id, proposal_id, evidence_json, created_at)
                         VALUES ('e1', 'p1',
                                 '{\"quote\":\"q\",\"source_kind\":\"document\"}', 0);
                     INSERT INTO curated_proposals (id, kind, model, status, created_at)
                         VALUES ('p1', 'new_entity', 'test', 'pending', 0);",
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES (?1, 'h1', 'user_doc', 'indexed')",
                    [&doc_key],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                     VALUES ('p1', (SELECT id FROM documents LIMIT 1), 'evidence')",
                    [],
                )
                .unwrap();
            }
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(
                v["state"],
                serde_json::json!("ingested"),
                "live evidence outranks the failed ledger row: {v}"
            );
        });
    }

    /// Propose a supersession against a seeded fact of `source_type`, run
    /// the ingest side of the Librarian over it, and return the status.
    async fn applied_supersession_status(
        ctx: &ToolDispatchContext,
        vault: &std::path::Path,
        source_type: &str,
        before_apply: &str,
    ) -> Value {
        let token = crate::db::commit::librarian_source_ref_token("fact_s");
        {
            let conn = ctx.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO curated_entities
                     (id, name, entity_type, summary, created_at, updated_at)
                 VALUES ('ent_s', 'S', 'concept', '', 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO llm_wiki_entries
                     (id, entity_id, title, body, tags, confidence, source_type,
                      source_ref, created_at, updated_at)
                 VALUES ('fact_s', 'ent_s', 'old', 'old body', '[]', 'inferred', ?1, ?2, 1, 1)",
                rusqlite::params![source_type, token],
            )
            .unwrap();
            conn.execute_batch(before_apply).unwrap();
        }
        let v = dispatch_wisdom_propose_supersession_awaiting_kick(
            ctx,
            WisdomProposeSupersessionParams {
                target_source_ref: Some(token),
                target_fact_id: None,
                replacement_title: "new".into(),
                replacement_body: "new body".into(),
                reason: "r".into(),
                attribution: None,
            },
        )
        .await
        .unwrap();
        let rel = v["path"].as_str().unwrap().to_string();
        let key =
            crate::db::queue::virtual_path_key_at_root(vault, std::path::Path::new(&rel)).unwrap();
        {
            let mut conn = rusqlite::Connection::open(&ctx.db_path).unwrap();
            // Seed the ingest leg's rows unless the kick already staged them.
            if crate::db::queries::get_document_by_path(&conn, &key)
                .unwrap()
                .is_none()
            {
                let doc = crate::db::queries::upsert_document(&conn, &key, "h").unwrap();
                conn.execute(
                    "INSERT INTO chunks (doc_id, chunk_text, position, content_hash)
                     VALUES (?1, 'new body', 0, 'hash-s')",
                    [doc],
                )
                .unwrap();
            }
            crate::librarian::generate_summary(&mut conn, &key, "no-model", false).unwrap();
        }
        dispatch_wisdom_deposit_status(ctx, WisdomDepositStatusParams { path: rel })
            .await
            .unwrap()
    }

    #[test]
    fn status_supersession_lane_reads_ingested_after_application() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let s = applied_supersession_status(&ctx, &dir, "librarian_inferred", "").await;
            assert_eq!(s["state"], serde_json::json!("ingested"), "{s}");
            assert_eq!(
                s["outcome"],
                serde_json::json!({ "verdict": "retire", "reason": "newer_replaces_older" }),
                "{s}"
            );
        });
    }

    #[test]
    fn status_supersession_lane_routed_reads_pending_with_outcome() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let s = applied_supersession_status(&ctx, &dir, "user_confirmed", "").await;
            assert_eq!(s["state"], serde_json::json!("pending"), "{s}");
            assert_eq!(
                s["outcome"],
                serde_json::json!({ "verdict": "route", "reason": "human_target" }),
                "{s}"
            );
        });
    }

    #[test]
    fn wisdom_pending_drops_a_rejected_routed_supersession() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            applied_supersession_status(&ctx, &dir, "user_confirmed", "").await;
            // Still waiting for a person: listed.
            let waiting = dispatch_wisdom_pending(&ctx).await.unwrap();
            assert_eq!(waiting["pending"].as_array().unwrap().len(), 1, "{waiting}");
            let rejected = rusqlite::Connection::open(&ctx.db_path)
                .unwrap()
                .execute("UPDATE curated_proposals SET status = 'rejected'", [])
                .unwrap();
            assert_eq!(rejected, 1);
            let pending = dispatch_wisdom_pending(&ctx).await.unwrap();
            assert_eq!(pending["pending"], serde_json::json!([]), "{pending}");
        });
    }

    /// A refused retry leaves its proposal pending; the terminal
    /// `already_replaced` log row outranks it.
    #[test]
    fn refused_retry_row_outranks_the_pending_proposal() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            applied_supersession_status(&ctx, &dir, "user_confirmed", "").await;
            let conn = rusqlite::Connection::open(&ctx.db_path).unwrap();
            conn.execute(
                "INSERT INTO contradiction_log
                    (id, created_at, verdict, reason, detector, target_id, source_path)
                 SELECT 'refused', created_at, 'already_replaced', 'target_replaced',
                        detector, target_id, source_path
                   FROM contradiction_log",
                [],
            )
            .unwrap();
            let path: String = conn
                .query_row(
                    "SELECT source_path FROM contradiction_log WHERE id = 'refused'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            let outcome = crate::librarian::supersession::recorded_outcome(&conn, &[path])
                .unwrap()
                .unwrap();
            assert_eq!(
                (outcome.pending, &*outcome.verdict, &*outcome.reason),
                (false, "already_replaced", "target_replaced")
            );
            let pending = dispatch_wisdom_pending(&ctx).await.unwrap();
            assert_eq!(pending["pending"], serde_json::json!([]), "{pending}");
        });
    }

    /// A verdict that writes no proposal is read back from its log row.
    fn assert_writes_nothing_status(before_apply: &str, verdict: &str, reason: &str) {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let s =
                applied_supersession_status(&ctx, &dir, "librarian_inferred", before_apply).await;
            assert_eq!(s["state"], serde_json::json!("ingested"), "{s}");
            assert_eq!(
                s["outcome"],
                serde_json::json!({ "verdict": verdict, "reason": reason }),
                "{s}"
            );
            // A terminal outcome is processed: never listed as pending.
            let pending = dispatch_wisdom_pending(&ctx).await.unwrap();
            assert_eq!(pending["pending"], serde_json::json!([]), "{pending}");
        });
    }

    #[test]
    fn status_supersession_lane_no_target_reads_ingested_with_outcome() {
        assert_writes_nothing_status(
            "UPDATE llm_wiki_entries SET deleted_at = 1 WHERE id = 'fact_s'",
            "no_target",
            "target_gone",
        );
    }

    #[test]
    fn status_supersession_lane_already_replaced_reads_ingested_with_outcome() {
        assert_writes_nothing_status(
            "UPDATE llm_wiki_entries SET superseded_by = 'fact_n', superseded_at = 1
              WHERE id = 'fact_s'",
            "already_replaced",
            "target_replaced",
        );
    }

    /// Not yet applied: a supersession file's status reads `pending` even
    /// after its kick reached `ingested` — the raw ledger state stays visible
    /// in the `kick` field.
    #[test]
    fn status_supersession_lane_stays_pending_after_ingested_kick() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            // File and ledger seeded directly: no live kick competes.
            let rel = format!("{SUPERSESSIONS_PREFIX}not-yet-applied.md");
            std::fs::create_dir_all(dir.join(SUPERSESSIONS_PREFIX)).unwrap();
            std::fs::write(dir.join(&rel), "b\n").unwrap();
            // Simulate a fully-drained kick (V25 folder rule: zero facts, so
            // only the ledger can carry this state).
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, &rel, "ingested", None).unwrap();
            }
            let s = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.clone() },
            )
            .await
            .unwrap();
            assert_eq!(s["state"], serde_json::json!("pending"), "{s}");
            assert_eq!(s["kick"], serde_json::json!("ingested"), "{s}");
        });
    }

    #[test]
    fn deposit_refuses_wrong_lanes_and_empty_fields() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);

            for bad in [
                "wiki/escape.md",
                "immutable-source-files/human.md",
                "immutable-source-files/agents/supersessions/smuggled.md",
            ] {
                let err = dispatch_wisdom_deposit(
                    &ctx,
                    WisdomDepositParams {
                        repo_path: None,
                        path: bad.into(),
                        title: "t".into(),
                        body: "b".into(),
                        tags: None,
                        attribution: None,
                        kind: None,
                    },
                )
                .await
                .unwrap_err();
                assert!(err.to_string().contains("must be under"), "{bad}: {err}");
            }
            let err = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/ok.md".into(),
                    title: " ".into(),
                    body: "b".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("required"));
        });
    }

    #[test]
    fn status_reports_pending_then_chunked_without_librarian_rows() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);

            let v = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/note-2.md".into(),
                    title: "Beta facts".into(),
                    body: "Beta is written in Rust.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            let path = v["path"].as_str().unwrap();

            let s = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: path.into() },
            )
            .await
            .unwrap();
            // No LLM configured in the test env → honest `chunked`/`pending`
            // family, never `ingested`, zero facts.
            let state = s["state"].as_str().unwrap();
            assert!(
                matches!(state, "chunked" | "pending" | "failed" | "no_ingest_host"),
                "honest non-ingested state expected, got {state}"
            );
            assert!(s["facts"].as_array().unwrap().is_empty());
        });
    }

    #[test]
    fn supersession_writes_lane_file_with_token_and_exactly_one_target() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);

            let err = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: Some("librarian-abc123def456abc123def456abc12345".into()),
                    target_fact_id: Some("fact_x".into()),
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("exactly one"), "{err}");
            // Malformed tokens are refused before any file lands (plan:
            // `^librarian-[0-9a-f]{32}$`; readers classify librarian refs by
            // this exact shape).
            for bad in [
                "librarian-abc",
                "librarian-notes.md",
                "librarian-ABC123DEF456ABC123DEF456ABC12345",
                "",
            ] {
                let err = dispatch_wisdom_propose_supersession(
                    &ctx,
                    WisdomProposeSupersessionParams {
                        target_source_ref: Some(bad.into()),
                        target_fact_id: None,
                        replacement_title: "t".into(),
                        replacement_body: "b".into(),
                        reason: "r".into(),
                        attribution: None,
                    },
                )
                .await
                .unwrap_err();
                assert!(
                    err.to_string().contains("target_source_ref must match"),
                    "bad token {bad:?} refused: {err}"
                );
            }
            let err = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: None,
                    target_fact_id: None,
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("exactly one"), "{err}");

            let v = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: Some("librarian-abc123def456abc123def456abc12345".into()),
                    target_fact_id: None,
                    replacement_title: "Gamma v3".into(),
                    replacement_body: "Gamma v3 replaced v2.".into(),
                    reason: "stale version".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap();
            let path = v["path"].as_str().unwrap();
            assert!(path.starts_with("immutable-source-files/agents/supersessions/"));
            assert_eq!(
                v["supersedes"],
                serde_json::json!("librarian-abc123def456abc123def456abc12345")
            );
            let file = std::fs::read_to_string(dir.join(path)).unwrap();
            assert!(file.contains("supersedes: `librarian-abc123def456abc123def456abc12345`"));
            assert!(file.contains("# Gamma v3"));
        });
    }

    #[test]
    fn supersession_by_fact_id_resolves_token() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            ctx.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, body, source_ref, created_at, updated_at)
                 VALUES ('fact_z', 'ent', 'T', 'B', 'librarian-abc123def456abc123def456abc12345', 0, 0)",
                [],
            )
            .unwrap();
            let v = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: None,
                    target_fact_id: Some("fact_z".into()),
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap();
            assert_eq!(
                v["supersedes"],
                serde_json::json!("librarian-abc123def456abc123def456abc12345")
            );
        });
    }

    /// The fact-id path must apply the SAME token-shape gate as the
    /// target_source_ref path: a legacy/short source_ref would render a
    /// `supersedes:` line the Active Librarian application pass (D5) can
    /// never match, dead-ending the supersession while status reads pending.
    #[test]
    fn supersession_by_fact_id_rejects_legacy_source_ref_shapes() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO llm_wiki_entries (id, entity_id, title, body, source_ref, created_at, updated_at)
                     VALUES ('fact_legacy', 'ent', 'T', 'B', 'librarian-deadbeef', 0, 0)",
                    [],
                )
                .unwrap();
            let err = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: None,
                    target_fact_id: Some("fact_legacy".into()),
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string().contains("not a librarian token"),
                "legacy-shaped source_ref must be refused, got: {err}"
            );
        });
    }

    /// A path that was never deposited (typo, wrong vault) must ERROR, not
    /// report `pending` — an agent would otherwise poll forever for an
    /// ingest that will never happen.
    #[test]
    fn status_errors_for_never_deposited_paths() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let err = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams {
                    path: "immutable-source-files/agents/note-l.md".into(),
                },
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string().contains("no deposit record"),
                "unknown path must surface a not-found error, got: {err}"
            );
        });
    }

    /// A symlink planted on a lane path component must not be followed: no
    /// directory may be created outside the vault as a side effect of a
    /// deposit/supersession that safe_vault_path then rejects.
    #[test]
    #[cfg(unix)]
    fn deposit_and_supersession_refuse_symlinked_lane_components() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let outside = tempfile::TempDir::new().unwrap();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            // Re-point the `agents` lane at an outside directory AFTER the
            // ctx helper built the real tree.
            std::fs::remove_dir_all(dir.join(AGENTS_DIR)).unwrap();
            symlink(outside.path(), dir.join(AGENTS_DIR)).unwrap();

            let err = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/sneaky.md".into(),
                    title: "t".into(),
                    body: "b".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("unsafe deposit path"), "{err}");
            let err = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: Some("librarian-abc123def456abc123def456abc12345".into()),
                    target_fact_id: None,
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string().contains("unsafe supersession path"),
                "{err}"
            );
            assert!(
                std::fs::read_dir(outside.path()).unwrap().next().is_none(),
                "nothing may be created outside the vault"
            );
        });
    }

    /// Titles/reasons are single-line slots: embedded newlines are collapsed
    /// so a title can never inject a second H1 into the rendered file.
    #[test]
    fn render_flattens_newlines_in_single_line_slots() {
        let deposit = render_deposit_file(
            "Alpha ships v2\n\n# Unrelated heading",
            "body",
            &["tag\nwith newline".to_string()],
            None,
            None,
            None,
        );
        assert_eq!(
            deposit.lines().next().unwrap(),
            "# Alpha ships v2  # Unrelated heading",
            "title newline must be collapsed, got:\n{deposit}"
        );
        assert_eq!(
            deposit.lines().filter(|l| l.starts_with("# ")).count(),
            1,
            "exactly one H1, got:\n{deposit}"
        );
        assert!(
            deposit.lines().any(|l| l == "`tag with newline`"),
            "tag newline must be collapsed, got:\n{deposit}"
        );

        let supersession = render_supersession_file(
            "librarian-abc123def456abc123def456abc12345",
            "T\n# Evil",
            "B",
            "line one\n- forged bullet",
            None,
        );
        let h1s = supersession.lines().filter(|l| l.starts_with("# ")).count();
        assert_eq!(h1s, 2, "exactly the two legit H1s, got:\n{supersession}");
        assert!(
            supersession
                .lines()
                .any(|l| l.starts_with("- reason: line one - forged bullet")),
            "reason must stay one bullet line:\n{supersession}"
        );
    }

    /// Seeded WITHOUT a dispatch call on purpose: a detached kick runs on the
    /// blocking pool concurrently with the test body, so the ledger state
    /// must be hand-set here to stay deterministic.
    #[test]
    fn archived_facts_evidence_does_not_read_as_ingested() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let rel = "immutable-source-files/agents/arch-note.md";
            // Librarian lands a live fact for the doc (approved proposal —
            // the only production evidence writer runs inside resolution),
            // the doc is chunked, and the ledger records the completed pass.
            {
                let conn = ctx.conn.lock().unwrap();
                // #325: seed under the CANONICAL documents key a real kick
                // stages (B1 round 2), not the vault-relative handle.
                let doc_key =
                    crate::db::queue::virtual_path_key(&dir.canonicalize().unwrap().join(rel))
                        .unwrap();
                conn.execute_batch(
                    "INSERT INTO llm_wiki_entries (
                         id, entity_id, title, body, tags, confidence, source_type,
                         source_hash, source_ref, created_at, updated_at,
                         last_accessed_at, access_count, deleted_at,
                         embedding_blob, embedding
                     ) VALUES ('e1', 'ent1', 't', 'b', '[]', 'inferred',
                               'librarian_inferred', NULL,
                               'librarian-abc123def456abc123def456abc12345',
                               100, 100, NULL, 0, NULL, NULL, NULL);
                     INSERT INTO librarian_evidence
                         (entry_id, proposal_id, evidence_json, created_at)
                         VALUES ('e1', 'p1',
                                 '{\"quote\":\"q\",\"source_kind\":\"document\"}', 0);
                     INSERT INTO curated_proposals (id, kind, model, status, created_at)
                         VALUES ('p1', 'new_entity', 'test', 'approved', 0);",
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES (?1, 'h1', 'user_doc', 'indexed')",
                    [&doc_key],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO chunks (doc_id, chunk_text, position)
                     SELECT id, 'body text', 0 FROM documents WHERE path = ?1",
                    [&doc_key],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                     VALUES ('p1', (SELECT id FROM documents LIMIT 1), 'evidence')",
                    [],
                )
                .unwrap();
                set_kick_state(&conn, rel, "ingested", None).unwrap();
            }
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(v["state"], serde_json::json!("ingested"), "{v}");

            // ...then the human archives the fact. archive_wisdom soft-deletes
            // (deleted_at set) but the evidence row survives — live-evidence
            // truth must win over both the join and the terminal ledger row.
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "UPDATE llm_wiki_entries SET deleted_at = 1 WHERE id = 'e1'",
                    [],
                )
                .unwrap();
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(
                v["state"],
                serde_json::json!("chunked"),
                "archived facts must not read as recall presence: {v}"
            );
            assert!(v["facts"].as_array().unwrap().is_empty(), "{v}");
            // And the pending listing agrees with the probe.
            let p = dispatch_wisdom_pending(&ctx).await.unwrap();
            let paths: Vec<&str> = p["pending"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["path"].as_str().unwrap())
                .collect();
            assert!(
                paths.contains(&rel),
                "pending must re-list the archived deposit: {paths:?}"
            );
        });
    }

    #[test]
    fn supersession_by_fact_id_rejects_archived_facts() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO llm_wiki_entries (id, entity_id, title, body, source_ref,
                         created_at, updated_at, deleted_at)
                     VALUES ('fact_arch', 'ent', 'T', 'B', 'librarian-archived', 0, 0, 1)",
                    [],
                )
                .unwrap();
            let err = dispatch_wisdom_propose_supersession(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: None,
                    target_fact_id: Some("fact_arch".into()),
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("not found or archived"), "{err}");
        });
    }

    #[test]
    fn supersession_same_millisecond_collisions_retry_to_distinct_paths() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let mut paths = Vec::new();
            for _ in 0..5 {
                let v = dispatch_wisdom_propose_supersession(
                    &ctx,
                    WisdomProposeSupersessionParams {
                        target_source_ref: Some(
                            "librarian-abc123def456abc123def456abc12345".into(),
                        ),
                        target_fact_id: None,
                        replacement_title: "t".into(),
                        replacement_body: "b".into(),
                        reason: "r".into(),
                        attribution: None,
                    },
                )
                .await
                .unwrap();
                paths.push(v["path"].as_str().unwrap().to_string());
            }
            let unique: std::collections::HashSet<&String> = paths.iter().collect();
            assert_eq!(
                unique.len(),
                paths.len(),
                "back-to-back proposals must never collide into deposit_exists: {paths:?}"
            );
        });
    }

    #[test]
    fn pending_lists_deposits_without_librarian_rows_only() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            // Seed: one document WITH librarian evidence, one without.
            // #325: seeded under the CANONICAL documents key a real kick
            // stages (B1 round 2), not the vault-relative handle.
            let done_key = crate::db::queue::virtual_path_key(
                &dir.canonicalize()
                    .unwrap()
                    .join("immutable-source-files/agents/done.md"),
            )
            .unwrap();
            let waiting_key = crate::db::queue::virtual_path_key(
                &dir.canonicalize()
                    .unwrap()
                    .join("immutable-source-files/agents/waiting.md"),
            )
            .unwrap();
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO documents (path, hash, tier, status)
             VALUES (?1, 'h1', 'user_doc', 'indexed')",
                    [&done_key],
                )
                .unwrap();
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO documents (path, hash, tier, status)
             VALUES (?1, 'h2', 'user_doc', 'indexed')",
                    [&waiting_key],
                )
                .unwrap();
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO curated_proposals (id, kind, model, status, created_at)
             VALUES ('p1', 'new_entity', 'm', 'approved', 0)",
                    [],
                )
                .unwrap();
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('p1', 1, 'evidence')",
                    [],
                )
                .unwrap();
            ctx.conn.lock().unwrap().execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, source_ref, created_at, updated_at)
             VALUES ('fact_1', 'ent', 'T', 'B', 'librarian-aabb', 0, 0)",
            [],
        )
        .unwrap();
            ctx.conn.lock().unwrap().execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, unanchored, created_at)
             VALUES ('fact_1', 'p1', '[]', 0, 0)",
            [],
        )
        .unwrap();
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO deposit_kick_state (path, state, updated_ms) VALUES
             ('immutable-source-files/agents/done.md', 'ingested', 0),
             ('immutable-source-files/agents/waiting.md', 'pending', 0)",
                    [],
                )
                .unwrap();

            let v = dispatch_wisdom_pending(&ctx).await.unwrap();
            let paths: Vec<&str> = v["pending"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["path"].as_str().unwrap())
                .collect();
            assert_eq!(
                paths,
                vec!["immutable-source-files/agents/waiting.md"],
                "evidence-backed deposits must NOT be listed (got {paths:?})"
            );
        });
    }

    #[test]
    fn deposit_creates_nested_topic_dirs_under_the_lane() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let v = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/topic/sub/note.md".into(),
                    title: "Nested".into(),
                    body: "Nested deposits land in fresh topic dirs.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            assert_eq!(v["pending"], serde_json::json!(true));
            assert!(dir
                .join("immutable-source-files/agents/topic/sub/note.md")
                .is_file());
        });
    }

    #[test]
    fn deposit_traversal_creates_nothing_outside_the_lane() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let err = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/../../escaped/note.md".into(),
                    title: "t".into(),
                    body: "b".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap_err();
            assert!(err.to_string().contains("unsafe deposit path"), "{err}");
            assert!(
                !dir.join("escaped").exists(),
                "no dir may be created outside the lane"
            );
        });
    }

    #[test]
    fn supersession_with_attribution_renders_frontmatter() {
        let a = DepositAttribution {
            speaker: "kurt".into(),
            kind: AttributionKind::Verbatim,
            source: "discord:123".into(),
        };
        let text = render_supersession_file("librarian-x", "T", "B", "r", Some(&a));
        assert!(
            text.starts_with(
                "---\nattributed_speaker: kurt\nattribution_kind: verbatim\n\
                 attribution_source: discord:123\n---\n# Supersession: T\n\n\
                 - supersedes: `librarian-x`\n"
            ),
            "got:\n{text}"
        );
    }

    #[test]
    fn supersession_without_attribution_is_byte_identical() {
        let text = render_supersession_file("librarian-x", "T", "B\n", "r", None);
        let stamp = text
            .lines()
            .find_map(|l| l.strip_prefix("- deposited_at: "))
            .unwrap();
        assert_eq!(
            text,
            format!(
                "# Supersession: T\n\n- supersedes: `librarian-x`\n\
                 - deposited_at: {stamp}\n- reason: r\n\n# T\n\nB\n"
            )
        );
    }

    #[test]
    fn supersession_attribution_row_is_written_like_a_deposit() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let params = |source: &str| WisdomProposeSupersessionParams {
                target_source_ref: Some(crate::db::commit::librarian_source_ref_token("fact_a")),
                target_fact_id: None,
                replacement_title: "new".into(),
                replacement_body: "new body".into(),
                reason: "why".into(),
                attribution: Some(DepositAttribution {
                    speaker: "kurt".into(),
                    kind: AttributionKind::Verbatim,
                    source: source.into(),
                }),
            };
            // Same door check as a deposit: free text is refused before any file.
            let refused =
                dispatch_wisdom_propose_supersession_awaiting_kick(&ctx, params("free text")).await;
            assert!(refused
                .unwrap_err()
                .to_string()
                .contains("attribution_source"));
            dispatch_wisdom_propose_supersession_awaiting_kick(&ctx, params("discord:1"))
                .await
                .unwrap();
            let conn = rusqlite::Connection::open(&ctx.db_path).unwrap();
            let (speaker, kind, source): (String, String, String) = conn
                .query_row(
                    "SELECT speaker, kind, source FROM deposit_attribution",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(
                (speaker.as_str(), kind.as_str(), source.as_str()),
                ("kurt", "verbatim", "discord:1")
            );
        });
    }

    /// Millisecond precision, so a deposit compares cleanly against a fact
    /// dated in the same second.
    #[test]
    fn supersession_stamp_carries_milliseconds() {
        let text = render_supersession_file("librarian-x", "T", "B", "r", None);
        let stamp = text
            .lines()
            .find_map(|l| l.strip_prefix("- deposited_at: "))
            .unwrap();
        assert_eq!(stamp.len(), "2026-01-01T00:00:00.000Z".len(), "{stamp}");
        assert_eq!(&stamp[19..20], ".", "{stamp}");
        assert!(
            chrono::DateTime::parse_from_rfc3339(stamp).is_ok(),
            "{stamp}"
        );
    }

    #[test]
    fn supersession_stamp_is_a_current_utc_date() {
        let text = render_supersession_file("librarian-x", "T", "B", "r", None);
        let year = chrono::Utc::now().format("%Y").to_string();
        assert!(
            text.contains(&format!("- deposited_at: {year}-")),
            "stamp must be this year's ISO date, got:\n{text}"
        );
    }

    #[test]
    fn supersession_ledger_matches_reply_label() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let v = dispatch_wisdom_propose_supersession_awaiting_kick(
                &ctx,
                WisdomProposeSupersessionParams {
                    target_source_ref: Some("librarian-abc123def456abc123def456abc12345".into()),
                    target_fact_id: None,
                    replacement_title: "t".into(),
                    replacement_body: "b".into(),
                    reason: "r".into(),
                    attribution: None,
                },
            )
            .await
            .unwrap();
            if v["kick"] == serde_json::json!("no_ingest_host") {
                let conn = ctx.conn.lock().unwrap();
                let state: String = conn
                    .query_row(
                        "SELECT state FROM deposit_kick_state WHERE path = ?1",
                        [v["path"].as_str().unwrap()],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(state, "no_ingest_host");
            }
        });
    }

    /// #362: strict privacy mode + a configured External provider is ONE of
    /// the two causes folded into `no_ingest_host`; the ledger row must
    /// record WHICH one in the existing `error` column. Config shape follows
    /// synthesis.rs `completer_privacy_tests::with_external_provider`.
    #[test]
    fn strict_privacy_blocked_deposit_seeds_privacy_marker_in_kick_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            // Overwrite the seed config with External generation + Strict
            // privacy (chosen), keeping the vault path intact.
            let config = json!({
                "vault_path": dir.to_str().unwrap(),
                "generation": {
                    "provider": "external",
                    "external_url": "http://unit.test/v1",
                    "api_key": "k",
                    "model_name": "m"
                },
                "privacy": { "mode": "strict", "chosen": true }
            });
            std::fs::write(dir.join("config.json"), config.to_string()).unwrap();

            let v = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/privacy-blocked.md".into(),
                    title: "t".into(),
                    body: "b".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            assert_eq!(v["kick"], serde_json::json!("no_ingest_host"));
            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [v["path"].as_str().unwrap()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(state, "no_ingest_host");
            assert_eq!(
                error.as_deref(),
                Some("blocked_by_privacy_mode"),
                "strict-blocked External must mark the cause in the error column"
            );
        });
    }

    /// #362: a truly UNCONFIGURED provider is the other cause folded into
    /// `no_ingest_host` — it must NOT be blamed on privacy mode, so the
    /// seeded row keeps `error = NULL`.
    #[test]
    fn unconfigured_provider_seeds_null_kick_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            // wisdom_ctx's config.json has no `generation` key: provider is
            // Unconfigured even though the effective privacy mode defaults
            // to Strict.
            let v = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/unconfigured.md".into(),
                    title: "t".into(),
                    body: "b".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            assert_eq!(v["kick"], serde_json::json!("no_ingest_host"));
            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [v["path"].as_str().unwrap()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(state, "no_ingest_host");
            assert_eq!(
                error, None,
                "unconfigured provider must keep the error column NULL"
            );
        });
    }

    /// The kick reads the deposit from the vault, not the process CWD (cargo
    /// runs tests from the crate dir, never the tempdir vault).
    #[test]
    fn kick_ingests_from_vault_not_cwd() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let rel = "immutable-source-files/agents/kick-cwd.md";
            assert_ne!(std::env::current_dir().unwrap(), dir);
            std::fs::write(dir.join(rel), "# Kick\n\nRead from the vault root.\n").unwrap();
            run_kick(
                ctx.db_path.clone(),
                dir.clone(),
                rel.to_string(),
                ctx.profile.clone(),
            );
            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            // No generation host in this env: OQ-4 part 2 ruling A rewrites
            // the parked row to `no_ingest_host` at the host-unavailable
            // exit (D5.3-guarded, NULL error) instead of parking a processed
            // deposit at `chunked` (see ledger442_race_host_unavailable_…).
            assert_eq!(state, "no_ingest_host", "kick error: {error:?}");
        });
    }

    // ------------------------------------------------------------------------
    // Attribution carrier (user-confirmation-queue Task 1): deposit-file
    // frontmatter (D4) + deposit-time index written inside the
    // audit_and_seed_kick transaction. The FILE is authoritative; the brain
    // table is a derived cache keyed by document path (spec rev 4.1 §1).
    // ------------------------------------------------------------------------

    /// Exact pre-change `render_deposit_file` output, captured verbatim from
    /// the code at HEAD c149b3cf (H1, blank line, inline-code tag list, blank
    /// line, `body.trim_end()`, trailing newline). The unattributed-render
    /// test proves byte-identity against it.
    const BASELINE_NOTE: &str = "# Test title\n\n`alpha`\n\nBeta is written in Rust.\n";

    /// Harness helper: renders a minimal deposit note with an optional
    /// attribution carrier.
    fn render_test_deposit(attribution: Option<&DepositAttribution>) -> String {
        render_deposit_file(
            "Test title",
            "Beta is written in Rust.",
            &["alpha".to_string()],
            attribution,
            None,
            None,
        )
    }

    #[test]
    fn hub_line_renders_last_in_the_frontmatter_block() {
        // hub-only: the block is exactly the hub line.
        assert!(render_deposit_file(
            "Test title",
            "Beta is written in Rust.",
            &[],
            None,
            Some("hub-a"),
            None,
        )
        .starts_with("---\nhub: hub-a\n---\n"));
        // attribution + hub: attribution lines FIRST, hub LAST, ONE block.
        let a = DepositAttribution {
            speaker: "kurt".into(),
            kind: AttributionKind::RestatedAtDirection,
            source: "discord:123".into(),
        };
        let md = render_deposit_file(
            "Test title",
            "Beta is written in Rust.",
            &[],
            Some(&a),
            Some("hub-a"),
            None,
        );
        assert_eq!(
            md,
            "---\nattributed_speaker: kurt\nattribution_kind: restated_at_direction\nattribution_source: discord:123\nhub: hub-a\n---\n# Test title\n\nBeta is written in Rust.\n",
            "attribution first, hub LAST in one leading block"
        );
    }

    /// kind + attribution + hub together: kind FIRST, attribution next,
    /// hub LAST, ONE leading block (§6.8.4).
    #[test]
    fn kind_attribution_hub_golden_ordering() {
        let a = DepositAttribution {
            speaker: "kurt".into(),
            kind: AttributionKind::RestatedAtDirection,
            source: "discord:123".into(),
        };
        let md = render_deposit_file(
            "Test title",
            "Beta is written in Rust.",
            &[],
            Some(&a),
            Some("hub-a"),
            Some("rule"),
        );
        assert_eq!(
            md,
            "---\nkind: rule\nattributed_speaker: kurt\nattribution_kind: restated_at_direction\nattribution_source: discord:123\nhub: hub-a\n---\n# Test title\n\nBeta is written in Rust.\n",
            "kind first, attribution next, hub LAST in one leading block"
        );
    }

    // ------------------------------------------------------------------
    // Task 1 (deposit-kind-guidance spec §A): deposit carries `kind`.
    // ------------------------------------------------------------------

    /// Each valid kind renders `kind: <value>` in the leading frontmatter
    /// block; the vocabulary is [`crate::wisdom_match::KIND_VOCAB`].
    #[test]
    fn kind_renders_in_frontmatter_for_each_valid_kind() {
        for kind in crate::wisdom_match::KIND_VOCAB {
            let md = render_deposit_file(
                "Test title",
                "Beta is written in Rust.",
                &[],
                None,
                None,
                Some(kind),
            );
            assert!(
                md.starts_with(&format!("---\nkind: {kind}\n---\n")),
                "kind: {kind} must open the frontmatter block, got:\n{md}"
            );
        }
    }

    /// A kind outside [`crate::wisdom_match::KIND_VOCAB`] fails the deposit
    /// at the door — before any file exists.
    #[test]
    fn invalid_kind_is_refused_before_any_file_exists() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let err = dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/bad-kind.md".into(),
                    title: "x".into(),
                    body: "y".into(),
                    tags: None,
                    attribution: None,
                    kind: Some("book".into()),
                },
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string().contains("invalid kind") && err.to_string().contains("book"),
                "got: {err}"
            );
            let refused_path = dir.join("immutable-source-files/agents/bad-kind.md");
            assert!(
                !refused_path.exists(),
                "no file may exist after a refused deposit"
            );
        });
    }

    /// dm2 (Fable delta c2): an empty/whitespace-only `kind` degrades to
    /// ABSENT at the door — the deposit ingests untyped (no refusal), the
    /// rendered file has NO kind line (byte-identical to the untyped
    /// renderer), and a real out-of-vocab value still fails (pinned by
    /// `invalid_kind_is_refused_before_any_file_exists` above).
    #[test]
    fn empty_kind_degrades_to_absent_at_the_door() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            for empty in ["", "   "] {
                let out = dispatch_wisdom_deposit(
                    &ctx,
                    WisdomDepositParams {
                        repo_path: None,
                        path: format!("immutable-source-files/agents/empty-kind-{empty}.md"),
                        title: "x".into(),
                        body: "y".into(),
                        tags: None,
                        attribution: None,
                        kind: Some(empty.into()),
                    },
                )
                .await
                .expect("an empty/whitespace kind must NOT refuse the deposit");
                let _ = out;
                let written = dir.join(format!(
                    "immutable-source-files/agents/empty-kind-{empty}.md"
                ));
                let text = std::fs::read_to_string(&written).unwrap();
                assert!(
                    !text.contains("kind:"),
                    "a degraded-empty kind must render untyped (no kind line), got:\n{text}"
                );
            }
        });
    }

    /// Legacy byte-identity: no attribution, no hub AND no kind renders
    /// byte-identically to the pre-kind renderer.
    #[test]
    fn unkinded_unattributed_unhubbed_deposit_renders_byte_identical() {
        let md = render_deposit_file(
            "Test title",
            "Beta is written in Rust.",
            &["alpha".to_string()],
            None,
            None,
            None,
        );
        assert_eq!(
            md, "# Test title\n\n`alpha`\n\nBeta is written in Rust.\n",
            "no kind, no attribution, no hub: byte-identical legacy render"
        );
    }

    #[test]
    fn attribution_frontmatter_renders_and_parses_back() {
        let a = DepositAttribution {
            speaker: "kurt".into(),
            kind: AttributionKind::RestatedAtDirection,
            source: "discord:1562137256498569278".into(),
        };
        let md = render_test_deposit(Some(&a));
        assert!(md.starts_with(
            "---\nattributed_speaker: kurt\nattribution_kind: restated_at_direction\nattribution_source: discord:1562137256498569278\n---\n"
        ));
        assert_eq!(
            AttributionKind::try_from("verbatim").unwrap(),
            AttributionKind::Verbatim
        );
        assert!(AttributionKind::try_from("paraphrase").is_err());
        assert!(validate_handle("discord:123").is_ok());
        assert!(validate_handle("has space:123").is_err());
        assert!(validate_handle("discord:").is_err());
    }

    #[test]
    fn unattributed_deposit_renders_byte_identical() {
        assert_eq!(render_test_deposit(None), BASELINE_NOTE);
    }

    #[test]
    fn attribution_index_lands_in_audit_and_seed_kick_transaction() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let rel = "immutable-source-files/agents/attributed.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Kurt's direction".into(),
                    body: "Deploy the staging stack nightly.".into(),
                    tags: None,
                    attribution: Some(DepositAttribution {
                        speaker: "kurt".into(),
                        kind: AttributionKind::RestatedAtDirection,
                        source: "discord:1562137256498569278".into(),
                    }),
                    kind: None,
                },
            )
            .await
            .unwrap();
            // The attribution index row and the initial kick-ledger row are
            // committed by the SAME audit_and_seed_kick transaction, so both
            // are visible here, after the dispatch returned.
            let conn = ctx.conn.lock().unwrap();
            // B1: the attribution TABLE KEY is the watcher's virtual-absolute
            // documents.path form; `rel` stays the ledger/status handle.
            // Derive the expected key through the SAME canonical-root family
            // production uses — never the raw tempdir spelling (macOS:
            // /var/... is a symlink to /private/var/...).
            let attribution_key = crate::db::queue::virtual_path_key_at_root(
                ctx.vault_dir.as_deref().unwrap(),
                std::path::Path::new(rel),
            )
            .unwrap();
            let (speaker, kind, source): (String, String, String) = conn
                .query_row(
                    "SELECT speaker, kind, source FROM deposit_attribution
                      WHERE document_path = ?1",
                    [&attribution_key],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(speaker, "kurt");
            assert_eq!(kind, "restated_at_direction");
            assert_eq!(source, "discord:1562137256498569278");
            let state: String = conn
                .query_row(
                    "SELECT state FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                matches!(state.as_str(), "pending" | "no_ingest_host"),
                "kick ledger row must exist beside the attribution row, got {state}"
            );
        });
    }

    /// Deterministic librarian stand-in for the watcher-side deposit flow
    /// (same canned-synthesis shape the task9 capture tests use).
    struct WatcherLegCompleter {
        response: String,
    }

    impl crate::librarian::LlmCompleter for WatcherLegCompleter {
        fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
            Ok(self.response.clone())
        }
    }

    /// RED (F2, B1 round 2): the NO-watcher regime (ct CLI deposit,
    /// headless brain). The kick ingests with the vault-relative key, so
    /// `documents.path` = `rel` while the round-1 B1 fix keyed
    /// `deposit_attribution` in the watcher's canonical absolute form — the
    /// queue's attribution join (`da.document_path = d.path`, queue.rs:307)
    /// misses. The single-key-form ruling applies to the kick-ingest site
    /// TOO: the ingest must stage `documents.path` through the SAME
    /// canonical key derivation; `rel` remains the ledger/kick-status
    /// handle. Here the configured vault root goes through a SYMLINK so the
    /// canonical form differs from the configured one. The kick runs via
    /// `run_kick_with`'s `#[cfg(test)]` completer seam (the dispatch
    /// dispatcher spawns no kick without a generation host — test env has
    /// none), which is the exact pinned F2 site.
    #[test]
    fn kick_ingest_stages_documents_path_in_canonical_form() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let link = dir.path().join("vault-link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            // ctx.vault_dir goes through the SYMLINK; the canonical key the
            // watcher/rebuild lanes derive for the same file is the real
            // path.
            let mut ctx = wisdom_ctx(&real);
            ctx.vault_dir = Some(link.clone());
            let rel = "immutable-source-files/agents/attributed.md";
            let canonical_root = std::fs::canonicalize(&real).unwrap();
            let expected_key =
                crate::db::queue::virtual_path_key(&canonical_root.join(rel)).unwrap();

            // Deposit: the attribution row lands keyed (post-fix) in the
            // canonical form; no kick spawns (no generation host) and the
            // vault lock is NOT held — the no-watcher regime.
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Kurt's direction".into(),
                    body: "Deploy the staging stack nightly.".into(),
                    tags: None,
                    attribution: Some(DepositAttribution {
                        speaker: "kurt".into(),
                        kind: AttributionKind::Verbatim,
                        source: "discord:123".into(),
                    }),
                    kind: None,
                },
            )
            .await
            .unwrap();

            // The kick ingest itself — the pinned F2 site — with the
            // deterministic completer seam.
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(
                    kick_ctx.db_path.clone(),
                    kick_ctx.vault_dir.clone().unwrap(),
                    kick_rel,
                    kick_ctx.profile.clone(),
                    None,
                );
            });
            handle.await.unwrap();

            let conn = ctx.conn.lock().unwrap();
            let doc_path: String = conn
                .query_row(
                    "SELECT path FROM documents WHERE path = ?1",
                    [&expected_key],
                    |r| r.get(0),
                )
                .expect(
                    "RED (F2): the kick ingested documents.path under the vault-RELATIVE key, \
                     not the canonical absolute form — the attribution join misses",
                );
            let attribution_key: String = conn
                .query_row("SELECT document_path FROM deposit_attribution", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(
                attribution_key, doc_path,
                "RED (F2): attribution and documents.path must share ONE canonical key form"
            );
            // The rel handle stays the kick-ledger/status key.
            conn.query_row(
                "SELECT state FROM deposit_kick_state WHERE path = ?1",
                [rel],
                |r| r.get::<_, String>(0),
            )
            .expect("the kick ledger keeps the rel handle");
        });
    }

    /// RED (#298): a deposit whose librarian leg FAILS must land `failed` in
    /// the kick ledger, not `ingested`. `run_synthesis_with_completer`'s
    /// fail-safe arms (LLM call failure, output validation failure) used to
    /// return `Ok(())` after journaling to errors.log, which the kick mapped
    /// to `ingested` — the silent lane that stranded live deposits with
    /// `documents.status='indexed'`, `deposit_kick_state='ingested'`, and
    /// zero facts/proposals/evidence (issue #298, observed on 3.10.0). This
    /// test drives the JSON arm (non-JSON garbage); spec §8 records why no
    /// stimulus can reach the validation arm.
    #[test]
    fn kick_records_failed_when_synthesis_output_is_not_json() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/garbled.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Runtime facts".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            // Non-JSON garbage: parse_json_only (which validates the full
            // schema) rejects it after the retry, landing the JSON-failure
            // arm. Before D6 (spec 2026-12-08-synthesis-ledger-honesty),
            // validate_llm_output had no hard-fail paths and this arm was
            // the only reachable synthesis failure stimulus (spec §8); D6
            // adds the all-dropped arm (pinned by synth331_case_a_* below).
            let completer = WatcherLegCompleter {
                response: "I could not produce valid JSON for this document.".to_string(),
            };
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
            });
            handle.await.unwrap();

            // The ingest leg must have staged before the librarian leg is
            // judged — a failure here means the harness, not the fix.
            let canonical_root = std::fs::canonicalize(&real).unwrap();
            let doc_key = crate::db::queue::virtual_path_key(&canonical_root.join(rel)).unwrap();
            {
                let conn = ctx.conn.lock().unwrap();
                let status: String = conn
                    .query_row(
                        "SELECT status FROM documents WHERE path = ?1",
                        [&doc_key],
                        |r| r.get(0),
                    )
                    .expect("ingest leg must stage the canonical document row");
                assert_eq!(
                    status, "indexed",
                    "ingest leg must succeed before the librarian leg is judged"
                );
                let chunks: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM chunks c JOIN documents d ON d.id = c.doc_id \
                         WHERE d.path = ?1",
                        [&doc_key],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(chunks, 1, "exactly the deposit prose chunk");
            }

            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .expect("kick ledger row keyed by the rel handle");
            assert_eq!(
                state, "failed",
                "RED (#298): unparseable synthesis output must not read `ingested`"
            );
            let error = error.as_deref().unwrap_or_default();
            assert!(
                error.starts_with("synthesis JSON failure"),
                "error must name the JSON-failure arm, got: {error}"
            );
            // The agent-facing surface #298 is about: what
            // `wisdom_deposit_status` answers, not just the raw ledger row.
            let agent_view = deposit_status_row(&conn, rel, None).unwrap();
            assert_eq!(agent_view["state"], "failed", "got: {agent_view}");
            assert_eq!(agent_view["error"], error, "got: {agent_view}");
        });
    }

    /// §7.2 ledger end-to-end pair, kick-owned lane (D6, #331): case a — an
    /// all-dropped synthesis output (the only proposal targets an unknown
    /// non-hub `existing_id`) — ends `failed` in the kick ledger with the
    /// D7 reason in `error`, through the same `run_kick_with` seam the #298
    /// test drives. Before D6 this run stamped the watermark and landed
    /// `ingested`, sealing the drop as a permanent silent loss.
    #[test]
    fn synth331_case_a_kick_lane_ledger_failed() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/s331-case-a.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Case a ledger".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            // Valid JSON, but every item drops: the target is an unknown
            // non-hub id (the D7 silent-drop class).
            let llm = serde_json::json!({
                "proposals": [{
                    "target": { "existing_id": "ent-nowhere" },
                    "reasoning": "Because",
                    "facts": [{
                        "op": "add",
                        "body": "Never lands.",
                        "tags": [],
                        "evidence": ["C1"]
                    }],
                    "edges": [],
                    "tasks": []
                }]
            })
            .to_string();
            let completer = WatcherLegCompleter { response: llm };
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
            });
            handle.await.unwrap();

            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .expect("kick ledger row keyed by the rel handle");
            assert_eq!(
                state, "failed",
                "RED (#331): an all-dropped output must not land `ingested`"
            );
            let error = error.as_deref().unwrap_or_default();
            assert!(
                error.contains("unknown existing_id ent-nowhere: not a candidate entity"),
                "the D7 reason rides the ledger error, got: {error}"
            );
            // The agent-facing surface carries the same cleaned text.
            let agent_view = deposit_status_row(&conn, rel, None).unwrap();
            assert_eq!(agent_view["state"], "failed", "got: {agent_view}");
            assert_eq!(agent_view["error"], error, "got: {agent_view}");
        });
    }

    /// WI-B (#481) end-to-end: Summarize mode + a single unknown-target
    /// area-carrying fact-only proposal completes AS a designed empty — the kick
    /// stamps the watermark and ends `ingested`/`skipped` per the D3 probe, NOT
    /// `failed` — while the unknown-target drop is still reported. RED
    /// (pre-WI-B): the leg fails with "synthesis dropped every item".
    #[test]
    fn wi_b_kick_lane_designed_empty_with_unknown_target_does_not_fail() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/wi-b-summarize.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "WI-B designed empty".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            // Summarize mode: fact-only proposals are designed empties there.
            {
                let conn = ctx.conn.lock().unwrap();
                let agents = std::fs::canonicalize(real.join("immutable-source-files/agents"))
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                conn.execute(
                    "INSERT OR REPLACE INTO folder_rules (folder_path, librarian_mode, auto_approve)
                     VALUES (?1, 'summarize', 0)",
                    rusqlite::params![agents],
                )
                .unwrap();
            }
            let llm = serde_json::json!({
                "proposals": [{
                    "target": { "existing_id": "ent-nowhere" },
                    "reasoning": "Because",
                    "facts": [{
                        "op": "add",
                        "body": "Never lands.",
                        "tags": [],
                        "area": "deploy",
                        "evidence": ["C1"]
                    }],
                    "edges": [],
                    "tasks": []
                }]
            })
            .to_string();
            let completer = WatcherLegCompleter { response: llm };
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
            });
            handle.await.unwrap();

            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .expect("kick ledger row keyed by the rel handle");
            assert_eq!(
                state, "ingested",
                "RED (WI-B): a designed empty must complete INGESTED — `skipped` here would \
                 mean synthesis never ran (no watermark → D3 not-current), so the \
                 unknown-target drop was never exercised through the real completer \
                 (got {state} ({error:?})) [CodeRabbit 4916473317]"
            );
            // The designed-empty path STAMPS the watermark: prove synthesis
            // actually completed rather than an early return before it — a bare
            // accepted-`skipped` assertion cannot tell the two apart.
            let doc_path = std::fs::canonicalize(real.join(rel))
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let (synth_hash, synth_model): (Option<String>, Option<String>) = conn
                .query_row(
                    "SELECT synth_hash, synth_model FROM documents WHERE path = ?1",
                    [&doc_path],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert!(
                synth_hash.is_some() && synth_model.is_some(),
                "a designed empty must stamp the watermark (synth_hash/synth_model present on \
                 the documents row), got {synth_hash:?}/{synth_model:?}"
            );
        });
    }

    // ── #442 §7.3.1 kick-owned lane tests (T5: D3 probe) ─────────────────

    /// §7.3.1: every skip class through the REAL kick (`run_kick_with`) ends
    /// `skipped` — D3 runs the watermark probe before the Ok-arm outcome
    /// write, and a skip class never stamps. RED (pre-D3): the kick-owned
    /// lane writes `ingested` for every `Ok`, so all five classes read
    /// `ingested` today. The completer returns a valid zero-proposal
    /// synthesis, so a class that FAILED to suppress would stamp the
    /// watermark and land `ingested` — the discriminator is exact.
    #[test]
    fn ledger442_kick_skip_classes_end_skipped() {
        struct ZeroProposalCompleter;
        impl crate::librarian::LlmCompleter for ZeroProposalCompleter {
            fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                Ok(r#"{"proposals": []}"#.to_string())
            }
        }
        // One scratch brain per class; `mutate` applies the class setup
        // AFTER the dispatch staged the file + ledger row.
        let run_class =
            |label: &str, rel: &str, mutate: &dyn Fn(&ToolDispatchContext, &std::path::Path)| {
                let dir = tempfile::TempDir::new().unwrap();
                let real = dir.path().join("vault");
                std::fs::create_dir_all(&real).unwrap();
                let real_for_env = real.clone();
                with_brain(&real_for_env, || async move {
                    let ctx = wisdom_ctx(&real);
                    dispatch_wisdom_deposit_awaiting_kick(
                        &ctx,
                        WisdomDepositParams {
                            repo_path: None,
                            path: rel.into(),
                            title: format!("{label} deposit"),
                            body: "The exporter ships with retry budgets disabled.".into(),
                            tags: None,
                            attribution: None,
                            kind: None,
                        },
                    )
                    .await
                    .unwrap();
                    mutate(&ctx, &real);

                    let kick_ctx = ctx.clone();
                    let kick_rel = rel.to_string();
                    let profile = kick_ctx.profile.clone();
                    let db_path = kick_ctx.db_path.clone();
                    let vault_dir = kick_ctx.vault_dir.clone().unwrap();
                    let handle = tokio::task::spawn_blocking(move || {
                        run_kick_with(
                            db_path,
                            vault_dir,
                            kick_rel,
                            profile,
                            Some(&ZeroProposalCompleter),
                        );
                    });
                    handle.await.unwrap();

                    let conn = ctx.conn.lock().unwrap();
                    assert_eq!(
                        ledger_row(&conn, rel),
                        ("skipped".to_string(), None),
                        "RED (D3): skip class {label} must end `skipped`, got {:?}",
                        ledger_row(&conn, rel)
                    );
                });
            };

        // (a) `index`-mode folder: the agents folder rule demoted to index.
        run_class(
            "index-mode",
            "immutable-source-files/agents/index-mode.md",
            &|ctx, real| {
                let conn = ctx.conn.lock().unwrap();
                let agents = std::fs::canonicalize(real.join("immutable-source-files/agents"))
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                conn.execute(
                    "INSERT OR REPLACE INTO folder_rules (folder_path, librarian_mode, auto_approve)
                     VALUES (?1, 'index', 0)",
                    rusqlite::params![agents],
                )
                .unwrap();
            },
        );

        // (b) chunks-only tier: config folder_tiers suppress extraction.
        run_class(
            "chunks-only-tier",
            "immutable-source-files/agents/chunks-only.md",
            &|ctx, _real| {
                // The brain's config.json sits beside brain.db (CURATED_BRAIN_DIR).
                let cfg_path = ctx.db_path.parent().unwrap().join("config.json");
                let mut cfg: serde_json::Value =
                    serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
                cfg["ingest"] = serde_json::json!({
                    "folder_tiers": { "immutable-source-files": "chunks-only" }
                });
                std::fs::write(&cfg_path, serde_json::to_string(&cfg).unwrap()).unwrap();
            },
        );

        // (c) `wisdom: false` note: the file is overwritten after dispatch
        // with the literal per-note override.
        run_class(
            "wisdom-false-note",
            "immutable-source-files/agents/no-wisdom.md",
            &|_ctx, real| {
                let rel = real.join("immutable-source-files/agents/no-wisdom.md");
                std::fs::write(&rel, "---\nwisdom: false\n---\nThe exporter ships.\n").unwrap();
            },
        );

        // (d) supersession deposit: fixed rules, never synthesis. The
        // dispatch lane REFUSES supersessions paths (the deposit lane and
        // the supersession lane are distinct entries), so this class seeds
        // the scratch brain directly: file + `pending` ledger row, then the
        // real kick.
        {
            let dir = tempfile::TempDir::new().unwrap();
            let real = dir.path().join("vault");
            std::fs::create_dir_all(&real).unwrap();
            let real_for_env = real.clone();
            with_brain(&real_for_env, || async move {
                let ctx = wisdom_ctx(&real);
                let rel = "immutable-source-files/agents/supersessions/super-deposit.md";
                std::fs::create_dir_all(real.join("immutable-source-files/agents/supersessions"))
                    .unwrap();
                std::fs::write(
                    real.join(rel),
                    "---\ntitle: Super deposit\n---\nThe exporter ships.\n",
                )
                .unwrap();
                {
                    let conn = ctx.conn.lock().unwrap();
                    set_kick_state(&conn, rel, "pending", None).unwrap();
                }
                let kick_ctx = ctx.clone();
                let kick_rel = rel.to_string();
                let profile = kick_ctx.profile.clone();
                let db_path = kick_ctx.db_path.clone();
                let vault_dir = kick_ctx.vault_dir.clone().unwrap();
                struct ZeroProposal;
                impl crate::librarian::LlmCompleter for ZeroProposal {
                    fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                        Ok(r#"{"proposals": []}"#.to_string())
                    }
                }
                let handle = tokio::task::spawn_blocking(move || {
                    run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&ZeroProposal));
                });
                handle.await.unwrap();

                let conn = ctx.conn.lock().unwrap();
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("skipped".to_string(), None),
                    "RED (D3): the supersession class must end `skipped`, got {:?}",
                    ledger_row(&conn, rel)
                );
            });
        }

        // (e) empty chunk set: the file is emptied after dispatch, so the
        // kick's own ingest leg stages a documents row with ZERO chunks and
        // the librarian's chunk query returns the empty set (the Ok-without-
        // watermark path). Deleting pre-staged chunks alone does not work:
        // the kick re-ingests and re-chunks.
        run_class(
            "empty-chunk-set",
            "immutable-source-files/agents/empty-chunks.md",
            &|_ctx, real| {
                let rel = real.join("immutable-source-files/agents/empty-chunks.md");
                std::fs::write(&rel, "").unwrap();
            },
        );
    }

    /// §7.3.1 keep-green pair (kick side): a real zero-proposal synthesis —
    /// the completer runs, stamps the watermark, and the D3 probe finds it
    /// current — ends `ingested`, not `skipped`.
    #[test]
    fn ledger442_kick_zero_proposal_synthesis_ends_ingested() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/zero-prop-kick.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Zero proposal kick".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            struct ZeroProposalCompleter;
            impl crate::librarian::LlmCompleter for ZeroProposalCompleter {
                fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                    Ok(r#"{"proposals": []}"#.to_string())
                }
            }
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(
                    db_path,
                    vault_dir,
                    kick_rel,
                    profile,
                    Some(&ZeroProposalCompleter),
                );
            });
            handle.await.unwrap();

            let conn = ctx.conn.lock().unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("ingested".to_string(), None),
                "a real zero-proposal synthesis ends `ingested` (unchanged)"
            );
        });
    }

    /// §7.3.6 (D2 stderr rule, kick side): the deposit file becomes
    /// unreadable DURING the librarian leg — the side-effecting completer
    /// deletes it after the ingest leg staged chunks — so the synthesis
    /// completes Ok and stamps, and the D3 probe then cannot read the file.
    /// The row still lands `skipped` and stderr carries EXACTLY ONE line
    /// naming the path and the read error (child-re-exec harness; libtest
    /// intercepts `eprintln!` in-process).
    #[test]
    fn ledger442_kick_unreadable_file_lands_skipped_with_one_stderr_line() {
        const CHILD_ENV: &str = "T5_KICK_STDERR_CHILD";
        let mod_path = module_path!();
        let crate_prefix = concat!(env!("CARGO_CRATE_NAME"), "::");
        let mod_no_crate = mod_path.strip_prefix(crate_prefix).unwrap_or(mod_path);
        let filter = format!(
            "{mod_no_crate}::ledger442_kick_unreadable_file_lands_skipped_with_one_stderr_line"
        );
        if std::env::var(CHILD_ENV).as_deref() == Ok("1") {
            // ── child arm: real fd 2 ──
            struct VanishingCompleter {
                path: std::path::PathBuf,
            }
            impl crate::librarian::LlmCompleter for VanishingCompleter {
                fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                    std::fs::remove_file(&self.path).ok();
                    Ok(r#"{"proposals": []}"#.to_string())
                }
            }
            let dir = tempfile::TempDir::new().unwrap();
            let real = dir.path().join("vault");
            std::fs::create_dir_all(&real).unwrap();
            let real_for_env = real.clone();
            with_brain(&real_for_env, || async move {
                let ctx = wisdom_ctx(&real);
                let rel = "immutable-source-files/agents/vanishing.md";
                dispatch_wisdom_deposit_awaiting_kick(
                    &ctx,
                    WisdomDepositParams {
                        repo_path: None,
                        path: rel.into(),
                        title: "Vanishing deposit".into(),
                        body: "The exporter ships with retry budgets disabled.".into(),
                        tags: None,
                        attribution: None,
                        kind: None,
                    },
                )
                .await
                .unwrap();
                let vanishing = real.canonicalize().unwrap().join(rel);
                let completer = VanishingCompleter { path: vanishing };
                let kick_ctx = ctx.clone();
                let kick_rel = rel.to_string();
                let profile = kick_ctx.profile.clone();
                let db_path = kick_ctx.db_path.clone();
                let vault_dir = kick_ctx.vault_dir.clone().unwrap();
                let handle = tokio::task::spawn_blocking(move || {
                    run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
                });
                handle.await.unwrap();

                let conn = ctx.conn.lock().unwrap();
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("skipped".to_string(), None),
                    "RED (§7.3.6 kick side): an unreadable file ends `skipped`"
                );
            });
            return;
        }

        // ── parent arm: re-exec self, capture the child's stderr ──
        let exe = std::env::current_exe().expect("current_exe");
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                filter.as_str(),
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD_ENV, "1")
            .env_remove("RUST_TEST_WORKERS")
            .output()
            .expect("re-exec test binary");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "child arm must pass, stderr: {stderr} stdout: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        let lines: Vec<&str> = stderr
            .lines()
            .filter(|l| l.contains("watermark probe could not read"))
            .collect();
        assert_eq!(
            lines.len(),
            1,
            "exactly one stderr line names the path and the read error: {lines:?}"
        );
        assert!(
            lines[0].contains("vanishing.md"),
            "the line names the deposit path: {}",
            lines[0]
        );
    }

    /// #298 twin: the completer itself erroring (transport class — network,
    /// timeout, malformed response body) must record `failed` with the
    /// transport message, not `ingested`.
    #[test]
    fn kick_records_failed_when_synthesis_transport_fails() {
        struct FailingCompleter;
        impl crate::librarian::LlmCompleter for FailingCompleter {
            fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                Err(anyhow::anyhow!("connection refused"))
            }
        }
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/unreachable.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Runtime facts".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(
                    db_path,
                    vault_dir,
                    kick_rel,
                    profile,
                    Some(&FailingCompleter),
                );
            });
            handle.await.unwrap();

            let canonical_root = std::fs::canonicalize(&real).unwrap();
            let doc_key = crate::db::queue::virtual_path_key(&canonical_root.join(rel)).unwrap();
            let conn = ctx.conn.lock().unwrap();
            let status: String = conn
                .query_row(
                    "SELECT status FROM documents WHERE path = ?1",
                    [&doc_key],
                    |r| r.get(0),
                )
                .expect("ingest leg must stage the canonical document row");
            assert_eq!(status, "indexed");
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                state, "failed",
                "transport failure must not read `ingested`"
            );
            let error = error.as_deref().unwrap_or_default();
            assert!(
                error.starts_with("synthesis JSON failure") && error.contains("connection refused"),
                "error must carry the transport message, got: {error}"
            );
            let agent_view = deposit_status_row(&conn, rel, None).unwrap();
            assert_eq!(agent_view["state"], "failed", "got: {agent_view}");
            assert_eq!(agent_view["error"], error, "got: {agent_view}");
        });
    }

    /// RED (#325): a successful kicked deposit mints a fact, but
    /// `deposit_status_row` probed `documents.path` (staged under the
    /// CANONICAL absolute key, B1 round 2) with the vault-RELATIVE handle,
    /// so both probes missed and the agent read `state: pending,
    /// facts: []` forever — INTENT rule 3's "pending until processed"
    /// inverted into "pending forever after processing". Driven through the
    /// real handler, which owns the vault root the canonical probe needs.
    #[test]
    fn status_reports_ingested_and_facts_after_successful_kick() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/probe.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Runtime facts".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            // Seed the entity the canned one-fact proposal targets (the
            // agents lane's V25 folder rule auto-approves it). The entity
            // NAME must appear in the deposit body: validation drops
            // proposals whose target is not a loaded candidate, and
            // candidates come from embedding/name hits against the text.
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO curated_entities
                         (id, name, entity_type, summary, created_at, updated_at)
                     VALUES ('ent-alpha', 'Exporter', 'concept', 'Exporter summary', 100, 100)",
                    [],
                )
                .unwrap();

            let completer = WatcherLegCompleter {
                response: serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-alpha" },
                        "reasoning": "Deposit capture.",
                        "summary_update": null,
                        "facts": [{
                            "op": "add",
                            "body": "The exporter ships with retry budgets disabled.",
                            "tags": [],
                            "confidence": "inferred",
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string(),
            };
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
            });
            handle.await.unwrap();

            // The ledger honestly recorded the success...
            {
                let conn = ctx.conn.lock().unwrap();
                let (state, error): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "ingested", "harness: the kick must succeed");
                assert_eq!(error, None, "harness: success carries no error");
            }
            // ...and the agent-facing surface must agree.
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(v["state"], serde_json::json!("ingested"), "got: {v}");
            assert_eq!(v["kick"], serde_json::json!("ingested"), "got: {v}");
            let facts = v["facts"].as_array().unwrap();
            assert_eq!(facts.len(), 1, "the minted fact must be visible: {v}");
            assert!(v.get("error").is_none(), "got: {v}");
        });
    }

    /// RED (#325): once the status probes see the canonical document row,
    /// a FAILED kick whose ingest leg succeeded (chunks exist) would fall
    /// into the `(_, true, true)` chunked arm and read `chunked` — burying
    /// the failure #323 made the ledger record. `failed` must outrank
    /// `chunked` in the state machine.
    #[test]
    fn status_failed_kick_with_chunks_still_reads_failed() {
        struct FailingCompleter;
        impl crate::librarian::LlmCompleter for FailingCompleter {
            fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                Err(anyhow::anyhow!("connection refused"))
            }
        }
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/unreachable-order.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Runtime facts".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(
                    db_path,
                    vault_dir,
                    kick_rel,
                    profile,
                    Some(&FailingCompleter),
                );
            });
            handle.await.unwrap();

            // Harness: the ingest leg really chunked the document under the
            // canonical key (so the chunked arm is live), and the ledger
            // really recorded the failure.
            let canonical_root = std::fs::canonicalize(&real).unwrap();
            let doc_key = crate::db::queue::virtual_path_key(&canonical_root.join(rel)).unwrap();
            {
                let conn = ctx.conn.lock().unwrap();
                let chunks: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM chunks c JOIN documents d ON d.id = c.doc_id
                         WHERE d.path = ?1",
                        [&doc_key],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert!(chunks > 0, "harness: the chunked arm must be live");
                let (state, _): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "failed", "harness: the kick must fail");
            }
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(v["state"], serde_json::json!("failed"), "got: {v}");
            let error = v["error"].as_str().unwrap_or_default();
            assert!(
                error.contains("connection refused"),
                "the failure reason must ride along: {v}"
            );
        });
    }

    /// RED (#325): a kick's librarian leg fails transiently (ledger records
    /// `failed` + reason), then a later `ct librarian run` — NOT a second
    /// kick, which would rewrite the ledger — lands the facts directly over
    /// the canonical key. Live evidence must outrank the stale failure, and
    /// the stale `error` text must NOT ride along beside `state: ingested`
    /// (it used to be emitted unconditionally).
    #[test]
    fn status_suppresses_stale_failed_error_after_later_success() {
        struct FailingCompleter;
        impl crate::librarian::LlmCompleter for FailingCompleter {
            fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
                Err(anyhow::anyhow!("connection refused"))
            }
        }
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/transient.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Runtime facts".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            // The transient failure: a real kick whose ingest leg chunks the
            // document and whose librarian leg fails.
            {
                let kick_ctx = ctx.clone();
                let kick_rel = rel.to_string();
                let profile = kick_ctx.profile.clone();
                let db_path = kick_ctx.db_path.clone();
                let vault_dir = kick_ctx.vault_dir.clone().unwrap();
                let handle = tokio::task::spawn_blocking(move || {
                    run_kick_with(
                        db_path,
                        vault_dir,
                        kick_rel,
                        profile,
                        Some(&FailingCompleter),
                    );
                });
                handle.await.unwrap();
            }
            let canonical_root = std::fs::canonicalize(&real).unwrap();
            let doc_key = crate::db::queue::virtual_path_key(&canonical_root.join(rel)).unwrap();
            {
                let conn = ctx.conn.lock().unwrap();
                let (state, error): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "failed", "harness: the transient failure");
                assert!(error.is_some(), "harness: the failure carries a reason");
            }
            // The later `ct librarian run` succeeds directly over the
            // canonical key, minting a fact WITHOUT touching the ledger.
            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO curated_entities
                         (id, name, entity_type, summary, created_at, updated_at)
                     VALUES ('ent-alpha', 'Exporter', 'concept', 'Exporter summary', 100, 100)",
                    [],
                )
                .unwrap();
            let completer = WatcherLegCompleter {
                response: serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-alpha" },
                        "reasoning": "Deposit capture.",
                        "summary_update": null,
                        "facts": [{
                            "op": "add",
                            "body": "The exporter ships with retry budgets disabled.",
                            "tags": [],
                            "confidence": "inferred",
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string(),
            };
            {
                let mut guard = ctx.conn.lock().unwrap();
                let model =
                    crate::librarian::active_generation_model(crate::setup::recommended_model());
                crate::librarian::generate_summary_with(
                    &mut guard, &doc_key, &model, false, &completer,
                )
                .unwrap();
            }

            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(v["state"], serde_json::json!("ingested"), "got: {v}");
            assert_eq!(v["kick"], serde_json::json!("failed"), "got: {v}");
            assert!(
                v.get("error").is_none(),
                "a stale failure must not shadow the success: {v}"
            );
            assert_eq!(v["facts"].as_array().unwrap().len(), 1, "got: {v}");
        });
    }

    /// RED (#325): `dispatch_wisdom_pending`'s exclusion subquery compared
    /// the RELATIVE ledger handles against CANONICAL `documents.path` keys,
    /// so the NOT IN never matched and an ingested deposit stayed listed
    /// forever — INTENT rule 3: "A fact that has been ingested but not yet
    /// confirmed by a person is not pending... `wisdom_pending` never lists
    /// it."
    #[test]
    fn wisdom_pending_does_not_list_ingested_deposits() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/probe.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Runtime facts".into(),
                    body: "The exporter ships with retry budgets disabled.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();
            // Control: a second deposit left untouched stays listed.
            dispatch_wisdom_deposit(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: "immutable-source-files/agents/still-waiting.md".into(),
                    title: "Untouched".into(),
                    body: "No kick ran for this one.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            ctx.conn
                .lock()
                .unwrap()
                .execute(
                    "INSERT INTO curated_entities
                         (id, name, entity_type, summary, created_at, updated_at)
                     VALUES ('ent-alpha', 'Exporter', 'concept', 'Exporter summary', 100, 100)",
                    [],
                )
                .unwrap();
            let completer = WatcherLegCompleter {
                response: serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-alpha" },
                        "reasoning": "Deposit capture.",
                        "summary_update": null,
                        "facts": [{
                            "op": "add",
                            "body": "The exporter ships with retry budgets disabled.",
                            "tags": [],
                            "confidence": "inferred",
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string(),
            };
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
            });
            handle.await.unwrap();

            // Harness: the kicked deposit really minted live evidence.
            {
                let conn = ctx.conn.lock().unwrap();
                let evidence: i64 = conn
                    .query_row("SELECT COUNT(*) FROM librarian_evidence", [], |r| r.get(0))
                    .unwrap();
                assert!(evidence > 0, "harness: the kick must mint evidence");
            }
            let v = dispatch_wisdom_pending(&ctx).await.unwrap();
            let paths: Vec<&str> = v["pending"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["path"].as_str().unwrap())
                .collect();
            assert!(
                !paths.contains(&rel),
                "an ingested deposit must not be listed as pending: {paths:?}"
            );
            assert!(
                paths.contains(&"immutable-source-files/agents/still-waiting.md"),
                "the untouched deposit stays listed: {paths:?}"
            );
        });
    }

    const LEDGER_MODEL: &str = "ledger-test-model";
    const LEDGER_BODY: &str = "The exporter ships with retry budgets disabled.\n";

    /// Write `body` at `root/rel`, creating the lane directories.
    fn write_deposit(root: &std::path::Path, rel: &str, body: &str) {
        let abs = root.join(rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(abs, body).unwrap();
    }

    /// (Re)seed the documents row at `key`. Watermark hashes are always the
    /// indexer's own `hash_bytes` over the exact bytes (or explicitly NULL).
    fn seed_watermark(
        conn: &rusqlite::Connection,
        key: &str,
        synthesized: Option<&str>,
        model: Option<&str>,
    ) {
        let hash = synthesized.map(|b| crate::hasher::hash_bytes(b.as_bytes()));
        conn.execute("DELETE FROM documents WHERE path = ?1", [key])
            .unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status, synth_hash, synth_model)
             VALUES (?1, COALESCE(?2, 'unsynthesized'), 'user_doc', 'indexed', ?2, ?3)",
            rusqlite::params![key, hash, model],
        )
        .unwrap();
    }

    fn ledger_row(conn: &rusqlite::Connection, rel: &str) -> (String, Option<String>) {
        conn.query_row(
            "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
            [rel],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    /// #396 pin, D4-UPDATED (spec 2026-12-08-synthesis-ledger-honesty): the
    /// success flip resolves by the watermark over the bytes on disk — a
    /// current watermark ends `ingested`, a skip class or stale watermark
    /// ends `skipped` (pre-D4 these wrote nothing and stranded the row);
    /// non-deposits still match no ledger row; D5.1 admits `pending` and
    /// `no_ingest_host` rows.
    #[test]
    fn watcher_lane_success_resolves_ingested_or_skipped_by_watermark() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/succeeded.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            let conn = ctx.conn.lock().unwrap();
            let flip = |doc: &str| {
                mark_watcher_lane_synthesis_succeeded(&conn, &root, doc, LEDGER_MODEL).unwrap()
            };
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();

            // Skip classes and stale watermarks land `skipped` (spec D4 —
            // pre-D4 these wrote nothing and stranded the row).
            for (body, model) in [
                (None, None),
                (Some("predecessor bytes"), Some(LEDGER_MODEL)),
                (Some(LEDGER_BODY), Some("another-model")),
            ] {
                seed_watermark(&conn, &key, body, model);
                // Each flip lands the row in a terminal state, so the next
                // iteration re-seeds a fresh `queued_watcher` row.
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                assert_eq!(flip(&key), 1, "not current: {body:?} {model:?}");
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("skipped".to_string(), None),
                    "not current: {body:?} {model:?}"
                );
            }

            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));
            // A non-deposit document matches no ledger row.
            let other = crate::db::queue::virtual_path_key(&root.join("notes.md")).unwrap();
            write_deposit(&root, "notes.md", LEDGER_BODY);
            seed_watermark(&conn, &other, Some(LEDGER_BODY), Some(LEDGER_MODEL));
            assert_eq!(flip(&other), 0);
            // D5.1 + OQ-4 part 1 ruling A: a newer kick's `pending` row now
            // RECEIVES the outcome (it is in the guarded state set) — the
            // pre-D5.1 "never clobbered" pin is superseded; terminal rows
            // and `chunked` stay fenced (§7.4.5 fence test).
            set_kick_state(&conn, rel, "pending", None).unwrap();
            assert_eq!(flip(&key), 1);
            assert_eq!(ledger_row(&conn, rel), ("ingested".to_string(), None));
            // Current + queued flips, with a NULL error.
            set_kick_state(&conn, rel, "queued_watcher", Some("old")).unwrap();
            assert_eq!(flip(&key), 1);
            assert_eq!(ledger_row(&conn, rel), ("ingested".to_string(), None));
        });
    }

    /// #396 D2 pin (spec §7.4): a real, successful, zero-proposal synthesis
    /// stamps the watermark, so the success flip counts it.
    #[test]
    fn watcher_lane_success_counts_zero_proposal_synthesis() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/zero-proposals.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            let disk_hash = crate::hasher::hash_bytes(LEDGER_BODY.as_bytes());
            let mut conn = ctx.conn.lock().unwrap();
            crate::pipeline::ingest_document_virtual(
                &conn,
                &ctx.profile,
                &doc_key,
                &root.join(rel).to_string_lossy(),
                false,
                Some(root.to_string_lossy().as_ref()),
            )
            .unwrap();
            // The ingest itself stores the hash of the exact written bytes;
            // the watermark is left for the synthesis to stamp.
            let stored: String = conn
                .query_row(
                    "SELECT hash FROM documents WHERE path = ?1",
                    [&doc_key],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(stored, disk_hash, "ingest must store the disk hash");
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();

            let completer = WatcherLegCompleter {
                response: r#"{"proposals": []}"#.to_string(),
            };
            let model =
                crate::librarian::active_generation_model(crate::setup::recommended_model());
            crate::librarian::generate_summary_with(&mut conn, &doc_key, &model, false, &completer)
                .unwrap();

            let n = mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_key, &model).unwrap();
            assert_eq!(n, 1, "a zero-proposal synthesis is a success");
            assert_eq!(ledger_row(&conn, rel), ("ingested".to_string(), None));
            // Status precedence: the advance shows in `kick`, while `state`
            // still depends on fact evidence (none here, chunks present).
            let status = deposit_status_row(&conn, rel, Some(&root)).unwrap();
            assert_eq!(status["kick"], "ingested");
            assert_eq!(status["state"], "chunked");
            assert_eq!(status["facts"], serde_json::json!([]));
        });
    }

    // ── #442 §7.3 watcher-lane tests (T4: D4, D5.1, OQ-2 A) ──────────────

    /// §7.3.2 (helper level) + §7.3.5 (one model string for stamp and
    /// probe): through the Ok-arm success helper on a `queued_watcher` row,
    /// a skip class — NULL watermark or a stale model — ends `skipped`, and
    /// a real watermark match ends `ingested`. RED (pre-D4): the skip
    /// classes write nothing and the row stays `queued_watcher`.
    #[test]
    fn ledger442_watcher_ok_arm_resolves_skipped_and_ingested() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/matrix.md";
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            let conn = ctx.conn.lock().unwrap();

            // Skip class: the watermark is NULL (synthesis skipped before
            // stamping). The probe resolves `skipped`.
            seed_watermark(&conn, &key, None, None);
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            let n = mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL)
                .unwrap();
            assert_eq!(n, 1, "NULL watermark: the outcome write lands");
            assert_eq!(
                ledger_row(&conn, rel),
                ("skipped".to_string(), None),
                "RED (D4): a skip class must end `skipped`, not stranded"
            );

            // Skip class: the watermark is stale (another model string).
            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some("another-model"));
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL).unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("skipped".to_string(), None),
                "stale watermark must end `skipped`"
            );

            // Real synthesis: the same model string stamps and probes.
            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL).unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("ingested".to_string(), None),
                "a current watermark ends `ingested`"
            );
        });
    }

    /// D5.1 + OQ-4 part 1 ruling A: outcome writes reach `pending`,
    /// `queued_watcher` AND `no_ingest_host` rows — a deposit made before a
    /// generation host was configured resolves honestly once synthesis
    /// runs. RED (pre-D5.1): the guard matches only `queued_watcher`, so a
    /// `pending` or `no_ingest_host` row is left untouched.
    #[test]
    fn ledger442_watcher_outcome_writes_reach_pending_queued_and_no_ingest_host() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/d51.md";
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            let conn = ctx.conn.lock().unwrap();
            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));

            for state in ["pending", "queued_watcher", "no_ingest_host"] {
                set_kick_state(&conn, rel, state, None).unwrap();
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL)
                        .unwrap();
                assert_eq!(n, 1, "{state}: the success outcome write lands");
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("ingested".to_string(), None),
                    "{state}: D5.1 guard must admit the outcome"
                );

                set_kick_state(&conn, rel, state, None).unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &doc_path,
                    "typed failure reason",
                )
                .unwrap();
                assert_eq!(n, 1, "{state}: the failure outcome write lands");
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("failed".to_string(), Some("typed failure reason".into())),
                    "{state}: D5.1 guard must admit the failure outcome"
                );
            }
        });
    }

    /// §7.4.5 state fence: outcome writes do NOT touch rows in `chunked` or
    /// any terminal state; against `no_ingest_host` an outcome write lands
    /// its outcome (OQ-4 part 1 ruling A). This pin replaces #396 §7.2.
    #[test]
    fn ledger442_watcher_state_fence_leaves_chunked_and_terminal_rows() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/fence.md";
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            let conn = ctx.conn.lock().unwrap();
            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));

            for state in ["chunked", "ingested", "skipped", "failed"] {
                set_kick_state(&conn, rel, state, None).unwrap();
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL)
                        .unwrap();
                assert_eq!(n, 0, "{state}: the success helper must write nothing");
                let n = mark_watcher_lane_synthesis_failed(&conn, &root, &doc_path, "late failure")
                    .unwrap();
                assert_eq!(n, 0, "{state}: the failure helper must write nothing");
                assert_eq!(
                    ledger_row(&conn, rel),
                    (state.to_string(), None),
                    "{state}: terminal and `chunked` rows are fenced"
                );
            }
        });
    }

    /// §7.3.3: the #396 key-form matrix gains the `skipped` outcome — a
    /// NULL-watermark skip resolves through every document key form
    /// (canonical, virtual, symlinked root, legacy relative key).
    #[cfg(unix)]
    #[test]
    fn ledger442_watcher_key_forms_carry_the_skipped_outcome() {
        let tmp = tempfile::TempDir::new().unwrap();
        let real = tmp.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let link = tmp.path().join("vault-link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let link_for_env = link.clone();
        with_brain(&link_for_env, || async move {
            let ctx = wisdom_ctx(&link);
            let canonical = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/skipped-forms.md";
            write_deposit(&canonical, rel, LEDGER_BODY);
            let canonical_key = crate::db::queue::virtual_path_key(&canonical.join(rel)).unwrap();
            let virtual_key = crate::db::queue::virtual_path_key(&link.join(rel)).unwrap();
            assert_ne!(canonical_key, virtual_key, "harness: forms must diverge");
            let conn = ctx.conn.lock().unwrap();
            for (root, doc_path, stored) in [
                (&canonical, &canonical_key, canonical_key.as_str()),
                (&link, &virtual_key, virtual_key.as_str()),
                (&link, &canonical_key, canonical_key.as_str()),
                (&canonical, &canonical_key, rel),
            ] {
                conn.execute("DELETE FROM documents", []).unwrap();
                seed_watermark(&conn, stored, None, None);
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                let n = mark_watcher_lane_synthesis_succeeded(&conn, root, doc_path, LEDGER_MODEL)
                    .unwrap();
                assert_eq!(
                    n, 1,
                    "stored key {stored}, worker path {doc_path}: the skip outcome lands"
                );
                assert_eq!(
                    ledger_row(&conn, rel).0,
                    "skipped",
                    "stored key {stored}: the skip outcome lands under every key form"
                );
            }
        });
    }

    /// §7.3.7 (watcher side): the probe is mode-agnostic — a completed
    /// `summarize`-mode attempt (watermark current under the lane's one
    /// model string) ends `ingested`; a `summarize`-mode skip path (NULL
    /// watermark) ends `skipped`.
    #[test]
    fn ledger442_watcher_summarize_watermarks_ingest_and_skip() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/summarize-mode.md";
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            let conn = ctx.conn.lock().unwrap();

            // Completed summarize-mode attempt: current watermark.
            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL).unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("ingested".to_string(), None),
                "a completed summarize-mode attempt ends `ingested`"
            );

            // Summarize-mode skip path: the watermark never stamps.
            seed_watermark(&conn, &key, None, None);
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL).unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("skipped".to_string(), None),
                "a summarize-mode skip path ends `skipped`"
            );
        });
    }

    const T4_STDERR_CHILD_ENV: &str = "T4_STDERR_CHILD";

    /// §7.3.6 (D2 stderr rule, watcher side): when the probe cannot read the
    /// deposit file after an `Ok` attempt, the row still lands `skipped`
    /// and stderr carries EXACTLY ONE line naming the path and the read
    /// error. The stderr surface is observed through the child-re-exec
    /// harness (Task 9 / m6 precedent): libtest intercepts `eprintln!`
    /// in-process, so the parent re-execs this binary with a real pipe.
    #[test]
    fn ledger442_watcher_unreadable_file_lands_skipped_with_one_stderr_line() {
        let mod_path = module_path!();
        let crate_prefix = concat!(env!("CARGO_CRATE_NAME"), "::");
        let mod_no_crate = mod_path.strip_prefix(crate_prefix).unwrap_or(mod_path);
        let filter = format!(
            "{mod_no_crate}::ledger442_watcher_unreadable_file_lands_skipped_with_one_stderr_line"
        );
        if std::env::var(T4_STDERR_CHILD_ENV).as_deref() == Ok("1") {
            // ── child arm: real fd 2 ──
            let dir = tempfile::TempDir::new().unwrap();
            let real = dir.path().join("vault");
            std::fs::create_dir_all(&real).unwrap();
            let real_for_env = real.clone();
            with_brain(&real_for_env, || async move {
                let ctx = wisdom_ctx(&real);
                let root = real.canonicalize().unwrap();
                let rel = "immutable-source-files/agents/vanished.md";
                let doc_path = root.join(rel).to_string_lossy().into_owned();
                let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
                write_deposit(&root, rel, LEDGER_BODY);
                let conn = ctx.conn.lock().unwrap();
                seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                // The probe can no longer read the file after the Ok attempt.
                std::fs::remove_file(root.join(rel)).unwrap();
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_path, LEDGER_MODEL)
                        .expect("the read error must NOT take the helper's Err path (D2)");
                assert_eq!(n, 1, "the skip outcome lands despite the read error");
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("skipped".to_string(), None),
                    "RED (§7.3.6): an unreadable file ends `skipped`, not stranded"
                );
            });
            return;
        }

        // ── parent arm: re-exec self, capture the child's stderr ──
        let exe = std::env::current_exe().expect("current_exe");
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                filter.as_str(),
                "--nocapture",
                "--test-threads=1",
            ])
            .env(T4_STDERR_CHILD_ENV, "1")
            .env_remove("RUST_TEST_WORKERS")
            .output()
            .expect("re-exec test binary");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "child arm must pass, stderr: {stderr} stdout: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        let lines: Vec<&str> = stderr
            .lines()
            .filter(|l| l.contains("watermark probe could not read"))
            .collect();
        assert_eq!(
            lines.len(),
            1,
            "exactly one stderr line names the path and the read error: {lines:?}"
        );
        assert!(
            lines[0].contains("vanished.md"),
            "the line names the deposit path: {}",
            lines[0]
        );
    }

    // ── WI-A (#479): pre-seed watcher outcomes are retained ────────────────

    /// Seed-time helper: run the staging-table apply the way
    /// `audit_and_seed_kick` does, against a seeded `queued_watcher` row.
    fn seed_queued_row_and_apply_staged(
        ctx: &ToolDispatchContext,
        real: &std::path::Path,
        rel: &str,
    ) {
        let conn = ctx.conn.lock().unwrap();
        set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
        apply_staged_watcher_outcome(&conn, real, rel).unwrap();
    }

    /// (a) An outcome landing in the pre-seed window is staged, then applied to
    /// the freshly seeded row — the row reaches the outcome state and no second
    /// kick drives (the seeded row is terminal/consumed, so nothing re-flips it).
    #[test]
    fn wi_a_staged_outcome_applies_at_seed_time() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-window.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let want = crate::db::queue::virtual_path_key(std::path::Path::new(&doc_path)).unwrap();

            // No ledger row exists yet: the flip no-ops in the pre-seed window
            // and stages the outcome instead (RED: today it silently no-ops).
            let n = mark_watcher_lane_synthesis_failed(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                "early boom",
            )
            .unwrap();
            assert_eq!(n, 0, "no row to flip in the pre-seed window");
            {
                let conn = ctx.conn.lock().unwrap();
                let staged: (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_pending_watcher_outcome WHERE path = ?1",
                        [&want],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .expect("RED (WI-A): the early outcome must be staged, not lost");
                assert_eq!(
                    (staged.0.as_str(), staged.1.as_deref()),
                    ("failed", Some("early boom"))
                );

                // Seed the row the way audit_and_seed_kick does, then apply.
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                apply_staged_watcher_outcome(&conn, &root, rel).unwrap();
                assert_eq!(
                    ledger_row(&conn, rel),
                    ("failed".to_string(), Some("early boom".into())),
                    "the staged outcome must reach the freshly seeded row"
                );
                let left: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM deposit_pending_watcher_outcome",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(left, 0, "the staging row is consumed at seed time");
            }
        });
    }

    /// (T4 r2 m1) The STAGING half of the privacy-marker carry (T4 r1 M1's
    /// second arm): a `PrivacyBlocked` non-outcome landing in the PRE-SEED
    /// window stages the cause, and the seed-time apply writes it onto the
    /// freshly seeded row — the marker must survive the whole staging round
    /// trip, not just the direct flip (which
    /// `wi_d_watcher_privacy_blocked_keeps_the_privacy_marker` pins
    /// pipeline-side). The T4 r2 reviewer's alternative ("do not stage
    /// non-outcomes") is REJECTED: dropping the stage would lose the
    /// non-outcome entirely — carrying the marker through it is what
    /// preserves the cause.
    #[test]
    fn wi_a_staged_privacy_blocked_outcome_keeps_the_marker() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-privacy-window.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let want = crate::db::queue::virtual_path_key(std::path::Path::new(&doc_path)).unwrap();

            // No ledger row exists yet: the strict-privacy non-outcome stages
            // WITH its cause.
            let n = mark_watcher_lane_no_ingest_host(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                crate::librarian::LlmGenerationReadiness::PrivacyBlocked,
            )
            .unwrap();
            assert_eq!(n, 0, "no row to flip in the pre-seed window");
            {
                let conn = ctx.conn.lock().unwrap();
                let staged: (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_pending_watcher_outcome WHERE path = ?1",
                        [&want],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .expect("the pre-seed non-outcome must be staged");
                assert_eq!(
                    (staged.0.as_str(), staged.1.as_deref()),
                    ("no_ingest_host", Some("blocked_by_privacy_mode"),),
                    "T4 r2 m1: the staged non-outcome must carry the privacy cause"
                );

                // Seed a row the way the apply is exercised at seed time (the
                // real seed under PrivacyBlocked would write
                // (no_ingest_host, blocked_by_privacy_mode) itself via
                // kick_error_marker; a queued_watcher/None row models the
                // readiness-CHANGED case — see Errata (24) for the staged
                // non-outcome staleness semantics, owner ack owed). The pin:
                // the marker must reach the freshly seeded row.
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                apply_staged_watcher_outcome(&conn, &root, rel).unwrap();
                assert_eq!(
                    ledger_row(&conn, rel),
                    (
                        "no_ingest_host".to_string(),
                        Some("blocked_by_privacy_mode".into())
                    ),
                    "the staged privacy cause must reach the freshly seeded row"
                );
            }
        });
    }

    /// (b) No outcome in the window → unchanged lifecycle: seed, no staging row,
    /// the row stays `queued_watcher` for the post-seed flip.
    #[test]
    fn wi_a_no_staged_outcome_leaves_seed_lifecycle_unchanged() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-quiet.md";
            write_deposit(&root, rel, LEDGER_BODY);
            seed_queued_row_and_apply_staged(&ctx, &root, rel);
            let conn = ctx.conn.lock().unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("queued_watcher".to_string(), None),
                "no staged outcome: the seeded row keeps its state"
            );
        });
    }

    /// (c) A staged outcome older than a newer deposit's seed (the file was
    /// rewritten after the outcome) is dropped: the new row's lifecycle proceeds.
    #[test]
    fn wi_a_stale_staged_outcome_is_dropped_by_a_newer_deposit() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-stale.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            {
                let conn = ctx.conn.lock().unwrap();
                mark_watcher_lane_synthesis_failed(&conn, &root, &doc_path, "old boom").unwrap();
            }
            // Newer deposit: rewrite the file AFTER the outcome, so its mtime
            // postdates outcome_ms.
            std::thread::sleep(std::time::Duration::from_millis(20));
            write_deposit(&root, rel, LEDGER_BODY);
            seed_queued_row_and_apply_staged(&ctx, &root, rel);
            let conn = ctx.conn.lock().unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("queued_watcher".to_string(), None),
                "stale staged outcome must be dropped, not applied"
            );
            let left: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, 0, "the stale staging row is cleared either way");
        });
    }

    /// (d) Restart between stage and seed (unit-level: a fresh connection reads
    /// the staging table) — the staged outcome still applies.
    #[test]
    fn wi_a_staged_outcome_survives_a_restart() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-restart.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            {
                let conn = ctx.conn.lock().unwrap();
                mark_watcher_lane_synthesis_failed(&conn, &root, &doc_path, "crash boom").unwrap();
            }
            // Fresh connection = the restarted process's first open.
            let fresh = rusqlite::Connection::open(&ctx.db_path).unwrap();
            set_kick_state(&fresh, rel, "queued_watcher", None).unwrap();
            apply_staged_watcher_outcome(&fresh, &root, rel).unwrap();
            assert_eq!(
                ledger_row(&fresh, rel),
                ("failed".to_string(), Some("crash boom".into())),
                "the staging table is durable: a fresh connection still applies it"
            );
        });
    }

    /// (e, r1 B2) An ordinary vault note (NOT in a deposit lane) produces NO
    /// staging row — the flip still no-ops, and nothing is staged.
    #[test]
    fn wi_a_ordinary_vault_note_stages_no_row() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "notes/ordinary-research-note.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let n = mark_watcher_lane_synthesis_failed(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                "boom",
            )
            .unwrap();
            assert_eq!(n, 0, "no row to flip");
            let conn = ctx.conn.lock().unwrap();
            let left: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, 0, "RED (r1 B2): an ordinary note must stage NOTHING");
        });
    }

    /// (f, r1 B2) A deposit whose kick row is ALREADY TRACKED (any state, here
    /// terminal `failed`) never gains a staging row — its lifecycle owns the
    /// outcome; staging would be a record nobody consumes.
    #[test]
    fn wi_a_tracked_deposit_stages_no_row() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-tracked.md";
            write_deposit(&root, rel, LEDGER_BODY);
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, rel, "failed", Some("already resolved")).unwrap();
            }
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let n = mark_watcher_lane_synthesis_failed(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                "late boom",
            )
            .unwrap();
            assert_eq!(n, 0, "terminal rows are fenced from the flip");
            let conn = ctx.conn.lock().unwrap();
            let left: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, 0, "RED (r1 B2): a tracked deposit must stage NOTHING");
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                (state.as_str(), error.as_deref()),
                ("failed", Some("already resolved"))
            );
        });
    }

    // ------------------------------------------------------------------
    // CodeRabbit #496 folds (2026-12-14): T10 / T11 / T12 / T1 — RED-first
    // ------------------------------------------------------------------

    /// (CodeRabbit T10) A deposit seed that commits BETWEEN the flip's row
    /// lookup and its staging-eligibility probe must not silently drop the
    /// watcher outcome: `staging_eligible` rejects because a tracked row now
    /// exists, and pre-fix nothing else ran — the row stayed `pending` with
    /// the outcome lost. The fix re-scans and applies through the same
    /// guarded UPDATE the seed-time apply uses. RED shape: the row stayed
    /// `pending` (outcome lost, nothing staged).
    #[test]
    fn wi_a_flip_applies_outcome_to_a_row_seeded_mid_probe() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-mid-probe.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();

            // The race, made deterministic with the cfg(test) seam (WI-E
            // precedent): the seed commits a `pending` row while the flip is
            // between its row lookup and the eligibility probe.
            FLIP_MID_PROBE_HOOK.with(|h| {
                let rel = rel.to_string();
                *h.borrow_mut() = Some(Box::new(move |conn: &rusqlite::Connection| {
                    set_kick_state(conn, &rel, "pending", None).unwrap();
                }));
            });
            let n = mark_watcher_lane_no_ingest_host(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                crate::librarian::LlmGenerationReadiness::Unconfigured,
            )
            .unwrap();
            assert_eq!(n, 0, "the flip matched nothing at lookup time");
            let conn = ctx.conn.lock().unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("no_ingest_host".to_string(), None),
                "the outcome must reach the row the seed committed mid-probe"
            );
            let left: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                left, 0,
                "nothing must be staged when the outcome applied directly"
            );
        });
    }

    /// (CodeRabbit T11) The staged outcome's token must be the file revision
    /// the probe OBSERVED (its pre-read mtime), not the staging instant: a
    /// deposit writer finishing between the probe read and the staging INSERT
    /// leaves the final mtime EARLIER than a now_ms() token, so a stale
    /// `skipped` (read from a not-yet-written file) passes the freshness
    /// check and suppresses the kick for a complete deposit. RED shape: the
    /// staged token postdated the file's mtime.
    #[test]
    fn wi_a_staged_outcome_token_is_the_observed_file_revision() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-token.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let want = crate::db::queue::virtual_path_key(std::path::Path::new(&doc_path)).unwrap();

            // Fix the file's revision BEFORE the probe: mtime t0.
            let t0 = std::time::SystemTime::now()
                .checked_sub(std::time::Duration::from_secs(120))
                .unwrap();
            {
                let f = std::fs::OpenOptions::new()
                    .write(true)
                    .open(root.join(rel))
                    .unwrap();
                f.set_times(std::fs::FileTimes::new().set_modified(t0))
                    .unwrap();
            }
            let n = mark_watcher_lane_no_ingest_host(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                crate::librarian::LlmGenerationReadiness::Unconfigured,
            )
            .unwrap();
            assert_eq!(n, 0, "pre-seed window: the outcome is staged");
            let conn = ctx.conn.lock().unwrap();
            let staged_ms: i64 = conn
                .query_row(
                    "SELECT outcome_ms FROM deposit_pending_watcher_outcome WHERE path = ?1",
                    [&want],
                    |r| r.get(0),
                )
                .expect("the outcome must be staged");
            let file_ms = t0
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;
            assert!(
                staged_ms <= file_ms,
                "the staged token must not postdate the observed revision \
                 (staged {staged_ms}, file {file_ms})"
            );

            // Regression guard: an unchanged file still applies at seed time.
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            apply_staged_watcher_outcome(&conn, &root, rel).unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("no_ingest_host".to_string(), None),
                "an unchanged file must still take the staged outcome"
            );
        });
    }

    /// (CodeRabbit T12) A failed apply must NOT consume the staged outcome:
    /// deleting the staging row before the ledger UPDATE is known-good
    /// discards the only copy of the outcome when the UPDATE fails, and the
    /// seed's best-effort catch then commits the loss. RED shape: the staged
    /// row was already gone when the UPDATE failed.
    #[test]
    fn wi_a_failed_apply_keeps_the_staged_row_for_recovery() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-recovery.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let want = crate::db::queue::virtual_path_key(std::path::Path::new(&doc_path)).unwrap();

            let n = mark_watcher_lane_no_ingest_host(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                crate::librarian::LlmGenerationReadiness::Unconfigured,
            )
            .unwrap();
            assert_eq!(n, 0, "pre-seed window: the outcome is staged");
            let conn = ctx.conn.lock().unwrap();
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            // Block the apply's ledger UPDATE deterministically.
            conn.execute_batch(
                "CREATE TRIGGER block_outcome_update BEFORE UPDATE ON deposit_kick_state
                 BEGIN SELECT RAISE(ABORT, 'blocked for test'); END;",
            )
            .unwrap();
            let res = apply_staged_watcher_outcome(&conn, &root, rel);
            assert!(res.is_err(), "the blocked UPDATE must surface as Err");
            let left: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome WHERE path = ?1",
                    [&want],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                left, 1,
                "a failed apply must keep the staged outcome for recovery"
            );
        });
    }

    /// (CodeRabbit T1) A failed deposit's compensating cleanup removes the
    /// file; the staged outcome for that path must go with it — a retried
    /// deposit whose replacement file lands with the same-millisecond mtime
    /// would otherwise have the PREVIOUS lifecycle's outcome applied at seed
    /// time. RED shape: the staged row survived the cleanup.
    #[test]
    fn wi_a_failed_deposit_cleanup_clears_the_staged_outcome() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-cleanup.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            let want = crate::db::queue::virtual_path_key(std::path::Path::new(&doc_path)).unwrap();

            // A watcher outcome lands in the pre-seed window and stages.
            let n = mark_watcher_lane_no_ingest_host(
                &ctx.conn.lock().unwrap(),
                &root,
                &doc_path,
                crate::librarian::LlmGenerationReadiness::Unconfigured,
            )
            .unwrap();
            assert_eq!(n, 0, "pre-seed window: the outcome is staged");
            // The staging window is over: drop the file so the retrying
            // deposit passes the append-only door (it recreates the path).
            std::fs::remove_file(root.join(rel)).unwrap();
            let staged_before: i64 = {
                let conn = ctx.conn.lock().unwrap();
                conn.query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome WHERE path = ?1",
                    [&want],
                    |r| r.get(0),
                )
                .unwrap()
            };
            assert_eq!(staged_before, 1, "the outcome is staged for the path");
            // Break the seed leg deterministically: the FIRST statement of
            // the seed transaction is `set_kick_state` (the kick row upsert)
            // — a RAISE(ABORT) trigger on deposit_kick_state fails the seed
            // BEFORE the staged-apply or attribution run, so neither the T11
            // staleness discard nor any later statement can interfere; the
            // compensating cleanup then runs (file removed + staged outcome
            // cleared) while the brain connection stays usable.
            {
                let conn = ctx.conn.lock().unwrap();
                conn.execute_batch(
                    "CREATE TRIGGER block_seed BEFORE INSERT ON deposit_kick_state
                     BEGIN SELECT RAISE(ABORT, 'blocked for test'); END;",
                )
                .unwrap();
            }
            let res = dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    path: rel.to_string(),
                    title: "Cleanup test".to_string(),
                    body: LEDGER_BODY.to_string(),
                    tags: None,
                    attribution: Some(DepositAttribution {
                        speaker: "kurt".to_string(),
                        kind: crate::wisdom_deposit::AttributionKind::Verbatim,
                        source: "discord:1582132295140245505".to_string(),
                    }),
                    repo_path: None,
                    kind: None,
                },
            )
            .await;
            assert!(res.is_err(), "the broken seed must fail the deposit");
            assert!(
                !root.join(rel).exists(),
                "the compensating cleanup must remove the file"
            );
            let conn = ctx.conn.lock().unwrap();
            let left: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM deposit_pending_watcher_outcome WHERE path = ?1",
                    [&want],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                left, 0,
                "the cleanup must clear the staged outcome for every key form"
            );
        });
    }

    /// (g, r1 M2) The vault reached through a SYMLINKED configured root must
    /// still apply: staging keys the row under the worker's canonical-absolute
    /// form; apply builds ALL key forms via `deposit_doc_key_forms` and matches
    /// `WHERE path IN (...)`. RED (r1 M2): a canonical-only match silently
    /// never fires (the key-forms doc at `wisdom_deposit.rs:780-784` warns
    /// exactly this).
    #[test]
    #[cfg(unix)]
    fn wi_a_symlinked_vault_key_forms_still_apply() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault-real");
        let link = dir.path().join("vault-link");
        std::fs::create_dir_all(&real).unwrap();
        symlink(&real, &link).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-symlink.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            {
                let conn = ctx.conn.lock().unwrap();
                mark_watcher_lane_synthesis_failed(&conn, &root, &doc_path, "symlink boom")
                    .unwrap();
            }
            // Apply through the SYMLINKED vault spelling: the derived key
            // differs from the staged key unless every key form is matched.
            let conn = ctx.conn.lock().unwrap();
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            let applied = apply_staged_watcher_outcome(&conn, &link, rel).unwrap();
            assert!(
                applied,
                "RED (r1 M2): the staged outcome must be found under the symlinked root spelling"
            );
            assert_eq!(
                ledger_row(&conn, rel),
                ("failed".to_string(), Some("symlink boom".into())),
                "the staged outcome must reach the seeded row through any key form"
            );
        });
    }

    /// (h, r1 M1; reshaped per r2 disposition 1) SEED-LEVEL end-to-end: a staged
    /// TERMINAL outcome (`failed`) is applied at seed time AND the dispatcher's
    /// skip decision fires. Dispatch-level e2e is impossible here: dispatch
    /// refuses an existing target (`wisdom_deposit.rs:1579-1580`,
    /// `deposit_exists` bail) and would otherwise write the file AFTER staging,
    /// making its mtime newer than `outcome_ms` (the token rule would then
    /// rightly drop the staged row as stale — the real pre-seed window is
    /// file-write → outcome → seed, so the file must exist before the outcome
    /// stages, which is exactly the order below). RED (r1 M1): pre-fix,
    /// `audit_and_seed_kick` returns no applied flag and the call sites run
    /// `spawn_kick_if` unconditionally, so the kick's unguarded success write
    /// (`set_kick_state :1231`) clobbers `failed` back to a fresh state.
    #[test]
    fn wi_a_seed_applies_staged_outcome_and_dispatcher_skips_second_kick() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/wi-a-no-second-kick.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let doc_path = root.join(rel).to_string_lossy().into_owned();
            // Pre-seed window: the watcher outcome lands AFTER the file write,
            // BEFORE the seed. Stage a terminal `failed` outcome here.
            {
                let conn = ctx.conn.lock().unwrap();
                mark_watcher_lane_synthesis_failed(&conn, &root, &doc_path, "early boom").unwrap();
            }
            // Mirror the dispatcher's seed leg directly (same call shape as the
            // `:1664`/`:1979` call sites): readiness first, then the seed.
            let readiness = crate::librarian::llm_generation_configured();
            let usable = matches!(readiness, crate::librarian::LlmGenerationReadiness::Usable);
            let kick_error = kick_error_marker(readiness);
            let applied = audit_and_seed_kick(
                &ctx,
                "wisdom_deposit",
                rel.to_string(),
                initial_kick_state(usable),
                kick_error,
                None,
                &root,
            )
            .await
            .unwrap();
            assert!(
                applied,
                "RED (r1 M1): the staged terminal outcome must apply at seed time"
            );
            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .expect("seeded row");
            assert_eq!(
                (state.as_str(), error.as_deref()),
                ("failed", Some("early boom")),
                "the applied `failed` outcome must survive the seed (got {state}, {error:?})"
            );
            // This test pins the seed-time apply and the terminal row only; the
            // dispatcher's skip decision is pinned by the source-text test
            // `wi_a_dispatcher_sites_route_through_kick_decision`.
        });
    }

    /// Whole-branch review r1 finding 2: both dispatcher sites must route the
    /// spawn/label decision through `kick_decision` (spec §3.1 Tests (e),
    /// "both call sites"), and no production site may hard-code the label.
    /// Production slice only, fail-closed on a missing marker.
    #[test]
    fn wi_a_dispatcher_sites_route_through_kick_decision() {
        let src = include_str!("wisdom_deposit.rs")
            .split_once("#[cfg(test)]\nmod tests")
            .expect("production slice before the tests module must exist")
            .0;
        let (_, from_deposit) = src
            .split_once("async fn deposit_inner(")
            .expect("deposit_inner must exist");
        let (deposit_body, supersession_body) = from_deposit
            .split_once("async fn supersession_inner(")
            .expect("supersession_inner must follow deposit_inner");
        assert!(
            deposit_body.contains("kick_decision(applied_final"),
            "deposit_inner must route through kick_decision"
        );
        assert!(
            supersession_body.contains("kick_decision(applied_final"),
            "supersession_inner must route through kick_decision"
        );
        assert!(
            !src.contains("\"kick\": \"started\""),
            "no production site may hard-code the kick label"
        );
    }

    /// (i, r3-1 + r4 fixes 1-2) The PURE spawn/label decision: an applied
    /// terminal outcome skips the spawn and reports the owner-ruled `skipped`;
    /// otherwise the spawn flag stays true (`spawn_kick_if` itself returns
    /// `None` when unconfigured) and the label mirrors the old inline ternary.
    #[test]
    fn wi_a_kick_decision_maps_spawn_and_label() {
        assert_eq!(kick_decision(true, true), (false, "skipped"));
        assert_eq!(kick_decision(false, true), (true, "started"));
        assert_eq!(kick_decision(false, false), (true, "no_ingest_host"));
    }

    /// #396 key-form mirrors: canonical, virtual, symlinked-root and legacy
    /// relative document keys all certify the success flip.
    #[cfg(unix)]
    #[test]
    fn watcher_lane_success_matches_every_document_key_form() {
        let tmp = tempfile::TempDir::new().unwrap();
        let real = tmp.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let link = tmp.path().join("vault-link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let link_for_env = link.clone();
        with_brain(&link_for_env, || async move {
            let ctx = wisdom_ctx(&link);
            let canonical = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/forms.md";
            write_deposit(&canonical, rel, LEDGER_BODY);
            let canonical_key = crate::db::queue::virtual_path_key(&canonical.join(rel)).unwrap();
            let virtual_key = crate::db::queue::virtual_path_key(&link.join(rel)).unwrap();
            assert_ne!(canonical_key, virtual_key, "harness: forms must diverge");
            let conn = ctx.conn.lock().unwrap();
            // (configured root, worker doc path, documents.path)
            for (root, doc_path, stored) in [
                (&canonical, &canonical_key, canonical_key.as_str()),
                (&link, &virtual_key, virtual_key.as_str()),
                (&link, &canonical_key, canonical_key.as_str()),
                (&canonical, &canonical_key, rel),
            ] {
                conn.execute("DELETE FROM documents", []).unwrap();
                seed_watermark(&conn, stored, Some(LEDGER_BODY), Some(LEDGER_MODEL));
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                let n = mark_watcher_lane_synthesis_succeeded(&conn, root, doc_path, LEDGER_MODEL)
                    .unwrap();
                assert_eq!(n, 1, "stored key {stored}, worker path {doc_path}");
                assert_eq!(ledger_row(&conn, rel).0, "ingested");
            }
        });
    }

    /// D5 (#396): the kick-side probe+write, driven directly (no lock, no
    /// retry wait).
    #[test]
    fn contended_kick_reads_ingested_only_for_a_current_watermark() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/contended.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            let conn = ctx.conn.lock().unwrap();
            let record = |canonical: Option<&std::path::Path>| {
                let state = record_contended_kick(&conn, canonical, Some(&root), rel, LEDGER_MODEL)
                    .unwrap();
                assert_eq!(ledger_row(&conn, rel), (state.clone(), None));
                state
            };

            assert_eq!(record(Some(&root)), "queued_watcher", "no document row");
            // The middle case is the overwritten deposit: the row reads clean
            // against its own stored hash, but the disk holds new bytes. The
            // last case is the model mismatch.
            for (body, model) in [
                (None, None),
                (Some("predecessor bytes"), Some(LEDGER_MODEL)),
                (Some(LEDGER_BODY), Some("another-model")),
            ] {
                seed_watermark(&conn, &key, body, model);
                assert_eq!(record(Some(&root)), "queued_watcher", "{body:?} {model:?}");
            }
            seed_watermark(&conn, &key, Some(LEDGER_BODY), Some(LEDGER_MODEL));
            assert_eq!(record(None), "queued_watcher", "underivable root");
            assert_eq!(record(Some(&root)), "ingested");
        });
    }

    /// D5 contention, portable pin (no threads, no timing): while another
    /// connection holds the writer lock, both `BEGIN IMMEDIATE` attempts
    /// fail busy (zero busy timeout) and the plain degrade write fails with
    /// them, so the call reports `Err` — it never fakes success, and the
    /// row stays `queued_watcher`.
    #[test]
    fn contended_kick_fails_honestly_while_the_writer_lock_is_held() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/degraded.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            seed_watermark(
                &ctx.conn.lock().unwrap(),
                &key,
                Some(LEDGER_BODY),
                Some(LEDGER_MODEL),
            );
            let scratch = rusqlite::Connection::open(&ctx.db_path).unwrap();
            scratch.busy_timeout(std::time::Duration::ZERO).unwrap();
            let record = || {
                record_contended_kick(&scratch, Some(&root), Some(&root), rel, LEDGER_MODEL)
                    .unwrap()
            };
            // Control: uncontended, this fixture certifies as clean.
            assert_eq!(record(), "ingested");
            set_kick_state(&scratch, rel, "queued_watcher", None).unwrap();

            // Hold the writer lock on the same thread: the attempts and the
            // degrade write all fail busy instantly, so no scheduling margin
            // is involved.
            let blocker = rusqlite::Connection::open(&ctx.db_path).unwrap();
            blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
            let held = record_contended_kick(&scratch, Some(&root), Some(&root), rel, LEDGER_MODEL);
            assert!(
                held.is_err(),
                "held writer lock must fail the attempts and the degrade write, got {held:?}"
            );
            assert_eq!(
                ledger_row(&scratch, rel),
                ("queued_watcher".to_string(), None),
                "the failed call must leave the row honest"
            );
            blocker.execute_batch("ROLLBACK").unwrap();
            drop(blocker);

            // Lock released: the uncontended call ingests the clean watermark.
            assert_eq!(record(), "ingested");
        });
    }

    /// Test-only state for the deterministic D5 degrade test below: the
    /// busy handler is a bare fn pointer (rusqlite API), so its state lives
    /// here. Only that test registers the handler, so only its threads
    /// touch these.
    static DEGRADE_LOCK_EVENTS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    static DEGRADE_RELEASE_SENDER: std::sync::OnceLock<
        std::sync::Mutex<Option<std::sync::mpsc::Sender<()>>>,
    > = std::sync::OnceLock::new();

    fn degrade_test_busy_handler(_count: i32) -> bool {
        let n = DEGRADE_LOCK_EVENTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n >= 2 {
            // Third lock event: the plain degrade write. Tell the holder to
            // commit, then keep waiting — SQLite retries and acquires the
            // freed lock.
            if let Some(tx) = DEGRADE_RELEASE_SENDER
                .get_or_init(|| std::sync::Mutex::new(None))
                .lock()
                .unwrap()
                .as_ref()
            {
                let _ = tx.send(());
            }
            return true;
        }
        // Events 1-2: the two attempts' BEGIN IMMEDIATE — give up at once.
        false
    }

    /// D5 two-tier write: when both `BEGIN IMMEDIATE` attempts fail busy,
    /// the plain degrade write records `queued_watcher` even though the
    /// watermark is clean. Deterministic — no wall clock: a custom busy
    /// handler gives up instantly on the two attempts' lock events and, on
    /// the plain write's first contention, signals the holder thread to
    /// commit and keeps waiting, so SQLite acquires the freed lock and the
    /// write succeeds. (Two wall-clock versions broke CI on 2026-12-05: a
    /// hosted macOS runner stalled past the first hold, and the "widened"
    /// margins still left only an H−2B window — 500 ms, then 100 ms after
    /// the second scaling error. Both caught by review; this version has
    /// no timing margins at all.)
    #[test]
    fn contended_kick_degrades_to_plain_queued_write_when_immediate_stays_busy() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/degraded.md";
            write_deposit(&root, rel, LEDGER_BODY);
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            seed_watermark(
                &ctx.conn.lock().unwrap(),
                &key,
                Some(LEDGER_BODY),
                Some(LEDGER_MODEL),
            );
            let scratch = rusqlite::Connection::open(&ctx.db_path).unwrap();
            let record = || {
                record_contended_kick(&scratch, Some(&root), Some(&root), rel, LEDGER_MODEL)
                    .unwrap()
            };
            // Control: uncontended, this fixture certifies as clean.
            assert_eq!(record(), "ingested");
            set_kick_state(&scratch, rel, "queued_watcher", None).unwrap();

            // Deterministic contention: arm the handler state, register it,
            // and hold the writer lock from another thread until the
            // handler signals release (which happens only in the plain
            // degrade write).
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            *DEGRADE_RELEASE_SENDER
                .get_or_init(|| std::sync::Mutex::new(None))
                .lock()
                .unwrap() = Some(release_tx);
            DEGRADE_LOCK_EVENTS.store(0, std::sync::atomic::Ordering::SeqCst);
            scratch
                .busy_handler(Some(degrade_test_busy_handler))
                .unwrap();
            let db_path = ctx.db_path.clone();
            let (held_tx, held_rx) = std::sync::mpsc::channel();
            let holder = std::thread::spawn(move || {
                let blocker = rusqlite::Connection::open(db_path).unwrap();
                blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
                held_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                blocker.execute_batch("COMMIT").unwrap();
            });
            held_rx.recv().unwrap();
            let state = record();
            holder.join().unwrap();
            assert_eq!(state, "queued_watcher");
            assert_eq!(ledger_row(&scratch, rel), (state, None));
            scratch.busy_handler(None).unwrap();
        });
    }

    /// D5 under a symlinked configured root: the watcher's virtual-form
    /// document key is found.
    #[cfg(unix)]
    #[test]
    fn contended_kick_sees_virtual_keys_under_symlinked_root() {
        let tmp = tempfile::TempDir::new().unwrap();
        let real = tmp.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let link = tmp.path().join("vault-link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let link_for_env = link.clone();
        with_brain(&link_for_env, || async move {
            let ctx = wisdom_ctx(&link);
            let rel = "immutable-source-files/agents/contended-link.md";
            write_deposit(&real, rel, LEDGER_BODY);
            let virtual_key = crate::db::queue::virtual_path_key(&link.join(rel)).unwrap();
            let conn = ctx.conn.lock().unwrap();
            seed_watermark(&conn, &virtual_key, Some(LEDGER_BODY), Some(LEDGER_MODEL));
            let (canonical, virtual_root) = deposit_root_forms(Some(&link));
            let state = record_contended_kick(
                &conn,
                canonical.as_deref(),
                virtual_root.as_deref(),
                rel,
                LEDGER_MODEL,
            )
            .unwrap();
            assert_eq!(state, "ingested");
        });
    }

    /// D5 wiring: a real kick that exhausts the lock retries after the
    /// watcher already synthesized the file records `ingested`. The one
    /// lock-held case: it costs KICK_LOCK_RETRIES x KICK_LOCK_RETRY_MS, and
    /// KICK_SERIAL serializes kicks across the whole test binary.
    #[test]
    fn lock_contended_kick_records_ingested_when_watcher_already_finished() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let rel = "immutable-source-files/agents/raced.md";
            let root = dir.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            let key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            let model =
                crate::librarian::active_generation_model(crate::setup::recommended_model());
            seed_watermark(
                &ctx.conn.lock().unwrap(),
                &key,
                Some(LEDGER_BODY),
                Some(&model),
            );

            let _lock = crate::watcher::VaultLock::acquire(&brain_dir_of(&ctx.db_path)).unwrap();
            let (db_path, vault, profile) = (
                ctx.db_path.clone(),
                ctx.vault_dir.clone().unwrap(),
                ctx.profile.clone(),
            );
            tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault, rel.to_string(), profile, None);
            })
            .await
            .unwrap();
            assert_eq!(ledger_row(&ctx.conn.lock().unwrap(), rel).0, "ingested");
        });
    }

    /// #325 watcher lane, D5.1-UPDATED (spec 2026-12-08-synthesis-ledger-
    /// honesty): when a watcher holds the vault lock the kick records
    /// `queued_watcher` and the pipeline WORKER owns the deposit's outcome.
    /// On a synthesis failure the worker flips the ledger row to `failed`
    /// with the reason; the D5.1 guard admits `pending`, `queued_watcher`
    /// AND `no_ingest_host` rows (OQ-4 part 1 A), while terminal rows and
    /// `chunked` stay fenced.
    #[test]
    fn watcher_lane_synthesis_failure_marks_ledger_failed_only_when_queued() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            // Real staging, the way the watcher leg does it: canonical
            // documents row keyed off the canonical root.
            let root = real.canonicalize().unwrap();
            let rel = "immutable-source-files/agents/watcher-held.md";
            std::fs::create_dir_all(root.join("immutable-source-files/agents")).unwrap();
            std::fs::write(
                root.join(rel),
                "The exporter ships with retry budgets disabled.\n",
            )
            .unwrap();
            let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            {
                let guard = ctx.conn.lock().unwrap();
                crate::pipeline::ingest_document_virtual(
                    &guard,
                    &ctx.profile,
                    &doc_key,
                    &root.join(rel).to_string_lossy(),
                    false,
                    Some(root.to_string_lossy().as_ref()),
                )
                .unwrap();
            }

            // queued_watcher row: the flip fires and carries the reason.
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &doc_key,
                    "synthesis JSON failure: connection refused",
                )
                .unwrap();
                assert_eq!(n, 1, "the queued_watcher row must flip");
                let (state, error): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "failed", "got: {error:?}");
                let error = error.unwrap_or_default();
                assert!(
                    error.contains("connection refused"),
                    "the reason must ride along: {error}"
                );
            }
            // A newer kick re-registered the deposit as pending: untouched.
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, rel, "pending", None).unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &doc_key,
                    "synthesis JSON failure: connection refused",
                )
                .unwrap();
                // D5.1 + OQ-4 part 1 A: a newer kick's `pending` row now
                // RECEIVES the failure outcome (it is in the guarded state
                // set) — the pre-D5.1 "must not flip" pin is superseded;
                // terminal rows and `chunked` stay fenced (§7.4.5).
                assert_eq!(n, 1, "a pending row receives the failure outcome");
                let (state, error): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "failed");
                assert_eq!(
                    error.as_deref(),
                    Some("synthesis JSON failure: connection refused")
                );
            }
            // Already failed with its own older reason: not overwritten.
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, rel, "failed", Some("older reason")).unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &doc_key,
                    "synthesis JSON failure: connection refused",
                )
                .unwrap();
                assert_eq!(n, 0, "a non-queued_watcher row must not flip");
                let (state, error): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "failed");
                assert_eq!(error.as_deref(), Some("older reason"));
            }
            // A document with no ledger row (ordinary watcher file): no-op.
            {
                let conn = ctx.conn.lock().unwrap();
                let other = crate::db::queue::virtual_path_key(
                    &root.join("immutable-source-files/agents/not-a-deposit.md"),
                )
                .unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &other,
                    "synthesis JSON failure: connection refused",
                )
                .unwrap();
                assert_eq!(n, 0, "no ledger row, no write");
            }
        });
    }

    /// RED (#325 review): pre-B1 brains can hold document rows keyed by the
    /// vault-RELATIVE handle — V22 only rewrites canonical-root-prefixed
    /// rows and deliberately leaves rows outside both roots alone (D2b), so
    /// a legacy deposit's evidence stays joined to the relative key. The
    /// canonical probe must not regress those deposits back to
    /// `pending`/unlisted: both key forms are probed.
    #[test]
    fn status_and_pending_still_see_legacy_relative_keyed_deposits() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let rel = "immutable-source-files/agents/legacy-note.md";
            // Legacy-era staging: everything keyed by the relative handle.
            {
                let conn = ctx.conn.lock().unwrap();
                conn.execute_batch(
                    "INSERT INTO llm_wiki_entries (
                         id, entity_id, title, body, tags, confidence, source_type,
                         source_hash, source_ref, created_at, updated_at,
                         last_accessed_at, access_count, deleted_at,
                         embedding_blob, embedding
                     ) VALUES ('e1', 'ent1', 't', 'b', '[]', 'inferred',
                               'librarian_inferred', NULL,
                               'librarian-abc123def456abc123def456abc12345',
                               100, 100, NULL, 0, NULL, NULL, NULL);
                     INSERT INTO librarian_evidence
                         (entry_id, proposal_id, evidence_json, created_at)
                         VALUES ('e1', 'p1',
                                 '{\"quote\":\"q\",\"source_kind\":\"document\"}', 0);
                     INSERT INTO curated_proposals (id, kind, model, status, created_at)
                         VALUES ('p1', 'new_entity', 'test', 'approved', 0);",
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES (?1, 'h1', 'user_doc', 'indexed')",
                    [rel],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO chunks (doc_id, chunk_text, position)
                     SELECT id, 'body text', 0 FROM documents WHERE path = ?1",
                    [rel],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                     VALUES ('p1', (SELECT id FROM documents LIMIT 1), 'evidence')",
                    [],
                )
                .unwrap();
                set_kick_state(&conn, rel, "ingested", None).unwrap();
            }
            // The root IS resolvable here (ctx.vault_dir is configured), so
            // the relative fallback alone must not be what finds the row.
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(
                v["state"],
                serde_json::json!("ingested"),
                "legacy relative-keyed evidence must stay visible: {v}"
            );
            assert_eq!(v["facts"].as_array().unwrap().len(), 1, "got: {v}");

            let p = dispatch_wisdom_pending(&ctx).await.unwrap();
            let paths: Vec<&str> = p["pending"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["path"].as_str().unwrap())
                .collect();
            assert!(
                !paths.contains(&rel),
                "a legacy ingested deposit must not be listed: {paths:?}"
            );
        });
    }

    /// RED (#325 review): the watcher/walker stage `documents.path` in the
    /// VIRTUAL absolute form of the CONFIGURED root (`virtual_path_key(&abs)`,
    /// issue #204) — and `enqueue_vault_event` canonicalizes its containment
    /// root precisely because CONFIGURED roots can be symlinked (macOS
    /// `/var` → `/private/var`). Under a symlinked configured root the
    /// virtual spelling differs from the canonical form
    /// `virtual_path_key_at_root` derives, so a canonical-only probe misses
    /// the watcher-staged row: status read `pending`/`facts: []` and the
    /// watcher-lane failure flip never matched its ledger row. Every
    /// surface must key-match ALL forms the row can carry.
    #[cfg(unix)]
    #[test]
    fn status_and_flip_see_watcher_staged_rows_under_symlinked_root() {
        let tmp = tempfile::TempDir::new().unwrap();
        let real = tmp.path().join("vault");
        std::fs::create_dir_all(real.join("immutable-source-files/agents")).unwrap();
        // The CONFIGURED root is a symlink; its canonical form differs.
        let link = tmp.path().join("vault-link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let link_for_env = link.clone();
        with_brain(&link_for_env, || async move {
            let ctx = wisdom_ctx(&link);
            let rel = "immutable-source-files/agents/watcher-virtual.md";
            // Watcher-lane staging: the documents row keyed by the VIRTUAL
            // absolute form of the configured (symlinked) root.
            let virtual_key = crate::db::queue::virtual_path_key(&link.join(rel)).unwrap();
            assert_ne!(
                virtual_key,
                crate::db::queue::virtual_path_key_at_root(&link, std::path::Path::new(rel))
                    .unwrap(),
                "harness: the symlinked configured root must make the key forms diverge"
            );
            {
                let conn = ctx.conn.lock().unwrap();
                conn.execute_batch(
                    "INSERT INTO llm_wiki_entries (
                         id, entity_id, title, body, tags, confidence, source_type,
                         source_hash, source_ref, created_at, updated_at,
                         last_accessed_at, access_count, deleted_at,
                         embedding_blob, embedding
                     ) VALUES ('e1', 'ent1', 't', 'b', '[]', 'inferred',
                               'librarian_inferred', NULL,
                               'librarian-abc123def456abc123def456abc12345',
                               100, 100, NULL, 0, NULL, NULL, NULL);
                     INSERT INTO librarian_evidence
                         (entry_id, proposal_id, evidence_json, created_at)
                         VALUES ('e1', 'p1',
                                 '{\"quote\":\"q\",\"source_kind\":\"document\"}', 0);
                     INSERT INTO curated_proposals (id, kind, model, status, created_at)
                         VALUES ('p1', 'new_entity', 'test', 'approved', 0);",
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES (?1, 'h1', 'user_doc', 'indexed')",
                    [&virtual_key],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO chunks (doc_id, chunk_text, position)
                     SELECT id, 'body text', 0 FROM documents WHERE path = ?1",
                    [&virtual_key],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                     VALUES ('p1', (SELECT id FROM documents LIMIT 1), 'evidence')",
                    [],
                )
                .unwrap();
                set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            // Status must see the watcher-staged evidence under the
            // symlinked configured root.
            let v = dispatch_wisdom_deposit_status(
                &ctx,
                WisdomDepositStatusParams { path: rel.into() },
            )
            .await
            .unwrap();
            assert_eq!(
                v["state"],
                serde_json::json!("ingested"),
                "watcher-staged evidence must stay visible: {v}"
            );
            assert_eq!(v["facts"].as_array().unwrap().len(), 1, "got: {v}");
            // The watcher-lane failure flip must match the row by the
            // worker's virtual-form doc path.
            {
                let conn = ctx.conn.lock().unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &link,
                    &virtual_key,
                    "synthesis JSON failure: connection refused",
                )
                .unwrap();
                assert_eq!(n, 1, "the queued_watcher row must flip: {virtual_key}");
                let (state, error): (String, Option<String>) = conn
                    .query_row(
                        "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                        [rel],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(state, "failed", "got: {error:?}");
                assert!(
                    error.unwrap_or_default().contains("connection refused"),
                    "the reason must ride along"
                );
            }
            // And the ingested deposit must not be listed as pending.
            let p = dispatch_wisdom_pending(&ctx).await.unwrap();
            let paths: Vec<&str> = p["pending"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["path"].as_str().unwrap())
                .collect();
            assert!(
                !paths.contains(&rel),
                "an ingested (watcher-staged) deposit must not be listed: {paths:?}"
            );
        });
    }

    /// #298 spec D4 pin: valid, schema-valid output with ZERO proposals is a
    /// real "nothing to extract" — the kick stays `ingested` with no error
    /// and the document is watermarked so later librarian passes skip it.
    /// A future "make every silent path loud" change must not reverse this.
    #[test]
    fn kick_zero_proposals_stays_ingested_and_watermarks() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/nothing-to-extract.md";
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Grocery list".into(),
                    body: "Milk, eggs, coffee filters.".into(),
                    tags: None,
                    attribution: None,
                    kind: None,
                },
            )
            .await
            .unwrap();

            let completer = WatcherLegCompleter {
                response: r#"{"proposals": []}"#.to_string(),
            };
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, Some(&completer));
            });
            handle.await.unwrap();

            let conn = ctx.conn.lock().unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(state, "ingested", "legitimate zero facts reads ingested");
            assert_eq!(error, None, "zero-facts is not an error");
            let synth_hash: Option<String> = conn
                .query_row(
                    "SELECT synth_hash FROM documents WHERE path LIKE '%nothing-to-extract.md'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                synth_hash.is_some(),
                "zero-proposals run must watermark the document"
            );
            let agent_view = deposit_status_row(&conn, rel, None).unwrap();
            assert_eq!(agent_view["kick"], "ingested", "got: {agent_view}");
            assert!(agent_view.get("error").is_none(), "got: {agent_view}");
            assert_eq!(
                agent_view["facts"],
                serde_json::json!([]),
                "got: {agent_view}"
            );
        });
    }

    /// RED (B1 regression, deposit-attribution twin): the APP's deposit
    /// regime. The watcher holds the vault lock for its lifetime, so the
    /// deposit kick falls back to `queued_watcher` and the WATCHER stages and
    /// ingests the file, keying `documents.path` VIRTUAL-ABSOLUTE (issue
    /// #204). The `deposit_attribution` row must carry the SAME key form or
    /// the queue's attribution join (`da.document_path = d.path`,
    /// queue.rs:307) never matches and the row's `attributed_speaker` is
    /// lost.
    #[test]
    fn deposit_attribution_surfaces_through_watcher_ingest() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = dir.path().to_owned();
        let dir_for_env = dir.clone();
        with_brain(&dir_for_env, || async move {
            let ctx = wisdom_ctx(&dir);
            let rel = "immutable-source-files/agents/attributed.md";

            // App regime: hold the vault lock so the synchronous kick cannot
            // ingest (`run_kick_with`'s queued_watcher fallback).
            let lock = crate::watcher::VaultLock::acquire(&dir).unwrap();
            dispatch_wisdom_deposit_awaiting_kick(
                &ctx,
                WisdomDepositParams {
                    repo_path: None,
                    path: rel.into(),
                    title: "Kurt's direction".into(),
                    body: "Deploy the staging stack nightly.".into(),
                    tags: None,
                    attribution: Some(DepositAttribution {
                        speaker: "kurt".into(),
                        kind: AttributionKind::Verbatim,
                        source: "discord:123".into(),
                    }),
                    kind: None,
                },
            )
            .await
            .unwrap();
            drop(lock);

            // Watcher leg: stage + ingest keyed by the watcher's absolute
            // `documents.path` form. The running watcher resolves the vault
            // root CANONICALLY (`canonical_vault_from_config`), so drive the
            // lane through the same canonical-root family — never the raw
            // tempdir spelling (macOS: /var/... is a symlink to
            // /private/var/...).
            let root = dir.canonicalize().unwrap();
            let abs = root.join(rel);
            let abs_key = crate::db::queue::virtual_path_key(&abs).unwrap();
            {
                let mut guard = ctx.conn.lock().unwrap();
                crate::db::queue::enqueue_vault_event(
                    &mut guard,
                    notify::EventKind::Create(notify::event::CreateKind::Any),
                    &abs,
                    Some(&root),
                )
                .unwrap();
                crate::pipeline::ingest_document_virtual(
                    &guard,
                    &ctx.profile,
                    &abs_key,
                    &abs.to_string_lossy(),
                    false,
                    Some(root.to_string_lossy().as_ref()),
                )
                .unwrap();
            }

            // Librarian + commit (the folder's auto-approve lane, matching
            // V25's intent for immutable-source-files/agents): the deposit
            // fact lands `librarian_inferred` (deposits carry no attestation,
            // agent-class commit) and shows on the human confirmation queue
            // with its attribution speaker joined on the document path.
            // Folder rules match by literal ancestor prefix, so the
            // watcher-keyed lane gets its own absolute rule.
            let completer = WatcherLegCompleter {
                response: serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-alpha" },
                        "reasoning": "Deposit capture.",
                        "summary_update": null,
                        "facts": [{
                            "op": "add",
                            "body": "Deploy the staging stack nightly.",
                            "tags": [],
                            "confidence": "inferred",
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string(),
            };
            {
                let guard = ctx.conn.lock().unwrap();
                // Seed the entity the canned proposal targets.
                guard
                    .execute(
                        "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                         VALUES ('ent-alpha', 'Staging', 'concept', 'Stack notes', 100, 100)",
                        [],
                    )
                    .unwrap();
                guard
                    .execute(
                        "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve)
                         VALUES (?1, 'synthesize', 1)",
                        [root
                            .join("immutable-source-files/agents")
                            .to_string_lossy()
                            .as_ref()],
                    )
                    .unwrap();
            }
            let mut guard = ctx.conn.lock().unwrap();
            let model =
                crate::librarian::active_generation_model(crate::setup::recommended_model());
            crate::librarian::generate_summary_with(
                &mut guard, &abs_key, &model, false, &completer,
            )
            .unwrap();
            let rows = crate::db::queue::queue_rows(&guard);
            drop(guard);
            let row = rows
                .iter()
                .find(|r| r.body == "Deploy the staging stack nightly.")
                .expect("the deposit fact is on the human confirmation queue");
            assert_eq!(
                row.attributed_speaker.as_deref(),
                Some("kurt"),
                "RED (B1): deposit_attribution is keyed kick_rel (vault-relative) while \
                 documents.path is watcher-absolute — the queue's attribution join never matches"
            );
        });
    }

    #[test]
    fn deposit_status_path_rejects_traversal() {
        assert!(
            deposit_status_path("immutable-source-files/agents/../../../etc/passwd").is_err(),
            "`..` segments must be refused"
        );
        assert!(
            deposit_status_path("/etc/passwd").is_err(),
            "absolute paths must be refused"
        );
        assert!(
            deposit_status_path("wiki/notes.md").is_err(),
            "non-deposit prefixes must be refused"
        );
        assert!(
            deposit_status_path("immutable-source-files/agents/dep.md").is_ok(),
            "a normal deposit path passes"
        );
    }

    #[test]
    fn kick_error_marker_outputs() {
        use crate::librarian::LlmGenerationReadiness;
        // spec §6.5: PrivacyBlocked → the marker; Unconfigured/Usable → None.
        assert_eq!(
            kick_error_marker(LlmGenerationReadiness::PrivacyBlocked),
            Some("blocked_by_privacy_mode")
        );
        assert_eq!(
            kick_error_marker(LlmGenerationReadiness::Unconfigured),
            None
        );
        assert_eq!(kick_error_marker(LlmGenerationReadiness::Usable), None);
    }

    // -----------------------------------------------------------------------
    // T8 — consumer sweep (spec §6.3/§7.6; D9). Prefix `ledger442_sweep_`.
    // -----------------------------------------------------------------------

    /// §7.6.2: `wisdom_deposit_status` on a `skipped` row returns the
    /// processed, not-pending status — the state passes through as stored.
    #[test]
    fn ledger442_sweep_status_skipped_row_is_processed_not_pending() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/sweep-skipped.md";
            let root = real.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, rel, "skipped", None).unwrap();
            }
            let value = deposit_status_row(&ctx.conn.lock().unwrap(), rel, Some(&real)).unwrap();
            assert_eq!(
                value["state"], "skipped",
                "the skipped row must read processed, not pending: {value}"
            );
        });
    }

    /// §7.6.3: the `wisdom_deposit_status` tool description carries the D9
    /// supersession text, the OQ-4 ruling text, the no-untyped-exception
    /// statement, and the #396 skip-gap wording is GONE. Source-level pin:
    /// the description literal lives in the `#[tool]` attribute of
    /// `mcp_server.rs` (the rmcp macro has no runtime description surface).
    #[test]
    fn ledger442_sweep_status_description_carries_d9_text() {
        let src = include_str!("mcp_server.rs");
        assert!(
            src.contains("A supersession deposit ends skipped, which means handled by the fixed rules, not ignored"),
            "the D9 supersession text must be in the wisdom_deposit_status description"
        );
        assert!(
            src.contains("must not re-deposit the supersession"),
            "the agent guidance (never re-deposit a supersession) must be in the description"
        );
        assert!(
            src.contains("every synthesis error ends failed"),
            "OQ-2 ruling A: no untyped watcher-lane exception text; every error ends failed"
        );
        assert!(
            src.contains(
                "when no generation host is available, a typed ingest refusal lands failed carrying the true refusal reason",
            ),
            "#474 (owner design pin 2026-12-10): the qualified refusal contract text must be in the description"
        );
        assert!(
            !src.contains("does not advance (documented known gap"),
            "the pre-#474-fix known-gap wording must be GONE"
        );
        assert!(
            src.contains("rewritten to no_ingest_host at the host-unavailable exit"),
            "OQ-4 part 2 ruling A text must be in the description"
        );
        assert!(
            !src.contains("may remain when synthesis is skipped"),
            "the #396 skip-gap wording must be GONE (D9)"
        );
        assert!(
            !src.contains("errors without a typed synthesis verdict"),
            "the no-exception carve-out must be GONE (OQ-2 ruling A)"
        );
    }

    // -----------------------------------------------------------------------
    // T6 — the fast-failure race (spec 2026-12-08-synthesis-ledger-honesty
    // D5.2, D5.3, OQ-4 part 2; §7.4). Prefix `ledger442_race_`.
    // -----------------------------------------------------------------------

    /// Real seed path shared by the race tests (spec §3.7.3 app-side
    /// registration): the APP registers the initial `pending` ledger row
    /// (`register_app_kick`) before the kick it runs itself — never a direct
    /// `pending` insert. The deposit file is written by the caller first.
    fn race_seed_pending(ctx: &ToolDispatchContext, rel: &str) {
        register_app_kick(&ctx.conn.lock().unwrap(), rel).unwrap();
        assert_eq!(
            ledger_row(&ctx.conn.lock().unwrap(), rel).0,
            "pending",
            "the app-side registration must seed the pending row the race starts from"
        );
    }

    fn race_model() -> String {
        crate::librarian::active_generation_model(crate::setup::recommended_model())
    }

    /// §7.4.1: failure on `pending` — the watcher failure helper lands
    /// `failed`, and the D5 lock-lost write then finds a TERMINAL row: it
    /// writes nothing (D5.2) and returns the state on the row.
    #[test]
    fn ledger442_race_failure_on_pending_survives_lock_lost_write() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/race-failure.md";
            let root = real.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            race_seed_pending(&ctx, rel);
            let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            {
                let conn = ctx.conn.lock().unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &doc_key,
                    "synthesis JSON failure: race",
                )
                .unwrap();
                assert_eq!(n, 1, "the pending row must take the watcher failure");
                assert_eq!(
                    ledger_row(&conn, rel),
                    (
                        "failed".to_string(),
                        Some("synthesis JSON failure: race".to_string())
                    ),
                );
            }
            let model = race_model();
            let (canonical, virtual_root) = deposit_root_forms(Some(&root));
            let state = record_contended_kick(
                &ctx.conn.lock().unwrap(),
                canonical.as_deref(),
                virtual_root.as_deref(),
                rel,
                &model,
            )
            .unwrap();
            assert_eq!(
                state, "failed",
                "RED (D5.2): the lock-lost write must return the terminal state"
            );
            assert_eq!(
                ledger_row(&ctx.conn.lock().unwrap(), rel),
                (
                    "failed".to_string(),
                    Some("synthesis JSON failure: race".to_string())
                ),
                "RED (D5.2): the terminal state must survive the lock-lost write",
            );
        });
    }

    /// §7.4.2: skip on `pending` — the same sequence ends `skipped` and the
    /// write returns `skipped`.
    #[test]
    fn ledger442_race_skip_on_pending_survives_lock_lost_write() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/race-skip.md";
            let root = real.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            race_seed_pending(&ctx, rel);
            let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            {
                let conn = ctx.conn.lock().unwrap();
                // No watermark: the skip class. The watcher success helper
                // resolves not-current to `skipped` (D4).
                seed_watermark(&conn, &doc_key, None, None);
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_key, &race_model())
                        .unwrap();
                assert_eq!(n, 1, "the pending row must take the watcher skip");
                assert_eq!(ledger_row(&conn, rel), ("skipped".to_string(), None));
            }
            let model = race_model();
            let (canonical, virtual_root) = deposit_root_forms(Some(&root));
            let state = record_contended_kick(
                &ctx.conn.lock().unwrap(),
                canonical.as_deref(),
                virtual_root.as_deref(),
                rel,
                &model,
            )
            .unwrap();
            assert_eq!(state, "skipped", "RED (D5.2): terminal skip returned");
            assert_eq!(
                ledger_row(&ctx.conn.lock().unwrap(), rel),
                ("skipped".to_string(), None),
                "RED (D5.2): the terminal skip must survive the lock-lost write",
            );
        });
    }

    /// §7.4.3: success on `pending` — the same sequence ends `ingested` and
    /// the write returns `ingested`.
    #[test]
    fn ledger442_race_success_on_pending_survives_lock_lost_write() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/race-success.md";
            let root = real.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            race_seed_pending(&ctx, rel);
            let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            let model = race_model();
            {
                let conn = ctx.conn.lock().unwrap();
                // CURRENT watermark over the exact file bytes → `ingested`.
                let file_text =
                    std::fs::read_to_string(root.join(rel)).expect("dispatch wrote the file");
                seed_watermark(&conn, &doc_key, Some(&file_text), Some(&model));
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, &root, &doc_key, &model).unwrap();
                assert_eq!(n, 1, "the pending row must take the watcher success");
                assert_eq!(ledger_row(&conn, rel), ("ingested".to_string(), None));
            }
            let (canonical, virtual_root) = deposit_root_forms(Some(&root));
            let state = record_contended_kick(
                &ctx.conn.lock().unwrap(),
                canonical.as_deref(),
                virtual_root.as_deref(),
                rel,
                &model,
            )
            .unwrap();
            assert_eq!(state, "ingested", "D5.2: terminal ingested returned");
            assert_eq!(
                ledger_row(&ctx.conn.lock().unwrap(), rel),
                ("ingested".to_string(), None),
                "the terminal ingested must survive the lock-lost write",
            );
        });
    }

    /// §7.4.6 — the ONE lock-held end-to-end case (KICK_SERIAL budget rule
    /// kept). While the kick is inside its lock-retry window the OBSERVED
    /// row state is `pending`, never `chunked` (D5.0); a watcher failure
    /// lands on the row mid-window (D5.1 admits `pending`); when the kick
    /// gives up, the D5.2 read finds the terminal state and writes nothing.
    #[test]
    fn ledger442_race_lock_held_kick_writes_no_chunked_inside_lock_window() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/race-lock-held.md";
            let root = real.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            race_seed_pending(&ctx, rel);
            let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
            // Hold the vault lock across the whole window; the kick burns
            // its KICK_LOCK_RETRIES and gives up (the #396 budget rule).
            let _lock = crate::watcher::VaultLock::acquire(&brain_dir_of(&ctx.db_path)).unwrap();
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                let _ = run_kick_with(db_path, vault_dir, kick_rel, profile, None);
            });
            // §7.4.3 sync (CodeRabbit ready-state fold): arm the retry gate
            // — the kick parks at its FIRST rejected contended acquisition,
            // so the mid-window observation below is deterministic instead
            // of a fixed sleep that could overshoot the ~2.5 s window under
            // CI load. Release rides a drop guard so an assertion panic
            // cannot leave the kick (and the serialized queue) parked.
            struct GateReleaseOnDrop;
            impl Drop for GateReleaseOnDrop {
                fn drop(&mut self) {
                    kick_retry_gate_release();
                }
            }
            kick_retry_gate_arm();
            let _gate_guard = GateReleaseOnDrop;
            kick_retry_gate_wait_arrivals(1);
            {
                let conn = ctx.conn.lock().unwrap();
                assert_eq!(
                    ledger_row(&conn, rel).0,
                    "pending",
                    "D5.0: the kick must not write `chunked` inside the lock window"
                );
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    &root,
                    &doc_key,
                    "synthesis JSON failure: mid-window",
                )
                .unwrap();
                assert_eq!(n, 1, "the watcher failure must land on the pending row");
                assert_eq!(ledger_row(&conn, rel).0, "failed");
            }
            // Let the kick give up: the lock-lost write finds the terminal row.
            kick_retry_gate_release();
            handle.await.unwrap();
            assert_eq!(
                ledger_row(&ctx.conn.lock().unwrap(), rel),
                (
                    "failed".to_string(),
                    Some("synthesis JSON failure: mid-window".to_string())
                ),
                "RED (D5.2): the terminal state must survive the lock-lost write",
            );
        });
    }

    /// §7.4.7 (MAJOR-1): a terminal state survives a late lock win and the
    /// host-unavailable exit — one run for each of `ingested`, `skipped`
    /// and `failed`. No lock is held, so the case adds no retry wait.
    #[test]
    fn ledger442_race_terminal_state_survives_late_lock_win_and_host_exit() {
        let run_case =
            |label: &str,
             rel: &str,
             terminal: (&str, Option<String>),
             land: &dyn Fn(&ToolDispatchContext, &std::path::Path, &str)| {
                let dir = tempfile::TempDir::new().unwrap();
                let real = dir.path().join("vault");
                std::fs::create_dir_all(&real).unwrap();
                let real_for_env = real.clone();
                with_brain(&real_for_env, || async move {
                    let ctx = wisdom_ctx(&real);
                    let root = real.canonicalize().unwrap();
                    write_deposit(&root, rel, LEDGER_BODY);
                    race_seed_pending(&ctx, rel);
                    let model = race_model();
                    land(&ctx, &root, &model);
                    let (state, error) = ledger_row(&ctx.conn.lock().unwrap(), rel);
                    assert_eq!(
                        state, terminal.0,
                        "{label}: the watcher outcome must land first, got {state}"
                    );
                    assert_eq!(
                        error, terminal.1,
                        "{label}: the watcher outcome's error must land first"
                    );
                    // Late lock win: the lock is FREE, so the kick wins it at
                    // once, runs the ingest leg and exits at the host gate (no
                    // completer, no configured host).
                    let kick_ctx = ctx.clone();
                    let kick_rel = rel.to_string();
                    let profile = kick_ctx.profile.clone();
                    let db_path = kick_ctx.db_path.clone();
                    let vault_dir = kick_ctx.vault_dir.clone().unwrap();
                    let handle = tokio::task::spawn_blocking(move || {
                        run_kick_with(db_path, vault_dir, kick_rel, profile, None)
                    });
                    let kick_state = handle.await.unwrap();
                    let row = {
                        let guard = ctx.conn.lock().unwrap();
                        ledger_row(&guard, rel)
                    };
                    assert_eq!(
                    row.0, terminal.0,
                    "RED (MAJOR-1/D5.3): {label} terminal state must survive the late lock win, got {}",
                    row.0
                );
                    assert_eq!(
                        row.1, terminal.1,
                        "{label}: the error value must be unchanged"
                    );
                    // D5.2 read-back rule: the kick returns the state actually
                    // on the row (spec §7.4.7).
                    assert_eq!(
                        kick_state, terminal.0,
                        "{label}: the kick must return the terminal state on the row"
                    );
                });
            };

        // (a) ingested: a current watermark, then the watcher success helper.
        run_case(
            "ingested",
            "immutable-source-files/agents/race-late-ingested.md",
            ("ingested", None),
            &|ctx, root, model| {
                let rel = "immutable-source-files/agents/race-late-ingested.md";
                let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
                let conn = ctx.conn.lock().unwrap();
                let file_text =
                    std::fs::read_to_string(root.join(rel)).expect("dispatch wrote the file");
                seed_watermark(&conn, &doc_key, Some(&file_text), Some(model));
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, root, &doc_key, model).unwrap();
                assert_eq!(n, 1);
            },
        );

        // (b) skipped: no watermark, the success helper resolves not-current.
        run_case(
            "skipped",
            "immutable-source-files/agents/race-late-skipped.md",
            ("skipped", None),
            &|ctx, root, model| {
                let rel = "immutable-source-files/agents/race-late-skipped.md";
                let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
                let conn = ctx.conn.lock().unwrap();
                seed_watermark(&conn, &doc_key, None, None);
                let n =
                    mark_watcher_lane_synthesis_succeeded(&conn, root, &doc_key, model).unwrap();
                assert_eq!(n, 1);
            },
        );

        // (c) failed: the watcher failure helper with its reason.
        run_case(
            "failed",
            "immutable-source-files/agents/race-late-failed.md",
            (
                "failed",
                Some("synthesis JSON failure: late-win".to_string()),
            ),
            &|ctx, root, _model| {
                let rel = "immutable-source-files/agents/race-late-failed.md";
                let doc_key = crate::db::queue::virtual_path_key(&root.join(rel)).unwrap();
                let conn = ctx.conn.lock().unwrap();
                let n = mark_watcher_lane_synthesis_failed(
                    &conn,
                    root,
                    &doc_key,
                    "synthesis JSON failure: late-win",
                )
                .unwrap();
                assert_eq!(n, 1);
            },
        );
    }

    /// §7.4.9 (OQ-4 part 2 ruling A): the host-unavailable exit rewrites a
    /// non-terminal parked row to `no_ingest_host` with a NULL `error`, so a
    /// late lock win never parks a processed deposit at `chunked`.
    #[test]
    fn ledger442_race_host_unavailable_exit_rewrites_parked_row_to_no_ingest_host() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let rel = "immutable-source-files/agents/race-no-host.md";
            let root = real.canonicalize().unwrap();
            write_deposit(&root, rel, LEDGER_BODY);
            race_seed_pending(&ctx, rel);
            let kick_ctx = ctx.clone();
            let kick_rel = rel.to_string();
            let profile = kick_ctx.profile.clone();
            let db_path = kick_ctx.db_path.clone();
            let vault_dir = kick_ctx.vault_dir.clone().unwrap();
            let handle = tokio::task::spawn_blocking(move || {
                run_kick_with(db_path, vault_dir, kick_rel, profile, None)
            });
            let kick_state = handle.await.unwrap();
            let row = {
                let guard = ctx.conn.lock().unwrap();
                ledger_row(&guard, rel)
            };
            assert_eq!(
                row,
                ("no_ingest_host".to_string(), None),
                "RED (OQ-4 part 2 A): the parked row must be rewritten to no_ingest_host"
            );
            // D5.2 read-back rule: the kick returns the state on the row.
            assert_eq!(kick_state, "no_ingest_host");
        });
    }

    /// §7.4.4 (Fallback guard): the D5.2 degraded fallback path respects
    /// terminal states and returns the state from its read-back. COMPILE-GATED
    /// (direct `fallback_queued_watcher_write` symbol refs — lands with the
    /// implementation, recorded in the LEDGER). Five scenarios, one scratch
    /// brain: each terminal row keeps its state and the path returns it;
    /// a `pending` row is written and returns `queued_watcher`; an absent
    /// row is inserted and returns `queued_watcher`.
    #[test]
    fn ledger442_race_degraded_fallback_respects_terminal_states() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let cases: &[(&str, &str, Option<&str>)] = &[
                (
                    "immutable-source-files/agents/fb-ingested.md",
                    "ingested",
                    None,
                ),
                (
                    "immutable-source-files/agents/fb-skipped.md",
                    "skipped",
                    None,
                ),
                (
                    "immutable-source-files/agents/fb-failed.md",
                    "failed",
                    Some("synthesis JSON failure: fallback"),
                ),
                (
                    "immutable-source-files/agents/fb-pending.md",
                    "pending",
                    None,
                ),
            ];
            {
                let conn = ctx.conn.lock().unwrap();
                for (rel, state, error) in cases {
                    set_kick_state(&conn, rel, state, *error).unwrap();
                }
                // Each terminal row keeps its state (and its error); the
                // path returns the row's state from the read-back.
                for (rel, state, error) in cases {
                    if !matches!(*state, "ingested" | "skipped" | "failed") {
                        continue;
                    }
                    let returned = fallback_queued_watcher_write(&conn, rel).unwrap();
                    assert_eq!(returned, *state, "read-back must return the terminal state");
                    assert_eq!(
                        ledger_row(&conn, rel),
                        (state.to_string(), error.map(str::to_string)),
                        "the terminal state must survive the degraded fallback"
                    );
                }
                // `pending` is rewritten: the path writes and returns
                // `queued_watcher`.
                let (rel, _, _) = cases[3];
                let returned = fallback_queued_watcher_write(&conn, rel).unwrap();
                assert_eq!(returned, "queued_watcher");
                assert_eq!(ledger_row(&conn, rel), ("queued_watcher".to_string(), None),);
                // An absent row is inserted and returns `queued_watcher`.
                let absent = "immutable-source-files/agents/fb-absent.md";
                let returned = fallback_queued_watcher_write(&conn, absent).unwrap();
                assert_eq!(returned, "queued_watcher");
                assert_eq!(
                    ledger_row(&conn, absent),
                    ("queued_watcher".to_string(), None),
                );
            }
        });
    }

    /// §7.4.8 (Intermediate write fence, D5.3): the guarded `chunked`
    /// statement never replaces a terminal state. COMPILE-GATED (direct
    /// `set_kick_state_if_non_terminal` symbol refs — lands with the
    /// implementation, recorded in the LEDGER). Each terminal row keeps its
    /// state; against `pending` the statement writes `chunked`.
    #[test]
    fn ledger442_race_intermediate_chunked_write_respects_terminal_states() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let cases: &[(&str, &str, Option<&str>)] = &[
                (
                    "immutable-source-files/agents/iw-ingested.md",
                    "ingested",
                    None,
                ),
                (
                    "immutable-source-files/agents/iw-skipped.md",
                    "skipped",
                    None,
                ),
                (
                    "immutable-source-files/agents/iw-failed.md",
                    "failed",
                    Some("synthesis JSON failure: intermediate"),
                ),
            ];
            let pending = "immutable-source-files/agents/iw-pending.md";
            {
                let conn = ctx.conn.lock().unwrap();
                for (rel, state, error) in cases {
                    set_kick_state(&conn, rel, state, *error).unwrap();
                }
                set_kick_state(&conn, pending, "pending", None).unwrap();
                // The guarded statement runs against every row…
                for (rel, _, _) in cases {
                    set_kick_state_if_non_terminal(&conn, rel, "chunked", None).unwrap();
                }
                set_kick_state_if_non_terminal(&conn, pending, "chunked", None).unwrap();
                // …and every terminal row keeps its state and error.
                for (rel, state, error) in cases {
                    assert_eq!(
                        ledger_row(&conn, rel),
                        (state.to_string(), error.map(str::to_string)),
                        "D5.3: the terminal state must survive the guarded chunked write"
                    );
                }
                // Against `pending` the statement writes `chunked`.
                assert_eq!(ledger_row(&conn, pending), ("chunked".to_string(), None),);
            }
        });
    }

    /// §7.4.10 (OQ-4 part 2 ruling B, as amended by the owner design pin
    /// 2026-12-10 / #474): a typed ingest refusal lands the honest terminal
    /// state `failed` carrying the true refusal text — never a `chunked` row
    /// with a NULL error. COMPILE-GATED (direct `host_unavailable_exit`
    /// symbol refs). DEVIATION from the letter of §7.4.10, recorded in the
    /// LEDGER: the real kick path cannot trigger a typed refusal today — the
    /// sole `IngestRefused` raise site is force-gated (`pipeline/mod.rs:1041`,
    /// inside `if force_rechunk`) and the kick passes `force=false` (T0
    /// evidence) — so the ruling-B branch is pinned through the extracted
    /// exit helper instead.
    #[test]
    fn ledger474_typed_refusal_lands_failed_with_true_refusal_text() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let refused = "immutable-source-files/agents/refusal-pinned.md";
            {
                let conn = ctx.conn.lock().unwrap();
                // The pre-fix shape: the ingest leg parked `chunked` with a
                // NULL error.
                set_kick_state(&conn, refused, "chunked", None).unwrap();
                // Ruling B (amended): the refusal rewrites the non-terminal
                // row to `failed` carrying the true refusal text.
                let state = host_unavailable_exit(
                    &conn,
                    refused,
                    Some("ingest refused: forced pure rechunk would orphan evidence hashes"),
                )
                .unwrap();
                assert_eq!(state, "failed", "the read-back returns the row state");
                assert_eq!(
                    ledger_row(&conn, refused),
                    (
                        "failed".to_string(),
                        Some(
                            "ingest refused: forced pure rechunk would orphan evidence hashes"
                                .to_string()
                        ),
                    ),
                    "the refused row must land failed + true refusal text (#474)"
                );
            }
        });
    }

    /// #474 spec §3 test 4 (helper-level, same sanctioned seam as the
    /// pinning test): the reset to `pending` happens through the
    /// capture-time `register_app_kick` plain write on a NEWLY captured
    /// file — nothing re-kicks an existing deposit automatically (deposits
    /// are append-only) — and a refusal over a `pending` row re-lands
    /// `failed` + text: bounded cadence, no state loop. The test drives
    /// both the reset and the refusal directly (via `set_kick_state` /
    /// `host_unavailable_exit`) at the same sanctioned seam; it does not
    /// exercise a full second kick through `chunked`, so it pins the
    /// state-machine outcome, not a supported retry of an existing file.
    #[test]
    fn ledger474_bounded_retry_refusal_relands_failed_with_text() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let refused = "immutable-source-files/agents/refusal-rekick.md";
            let reason = "ingest refused: forced pure rechunk would orphan evidence hashes";
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, refused, "chunked", None).unwrap();
                let state = host_unavailable_exit(&conn, refused, Some(reason)).unwrap();
                assert_eq!(state, "failed", "first kick lands failed");
                // Capture-time reset: `register_app_kick` is the ONLY path
                // back to `pending` (T4 consumer sweep: outcome writes never
                // clobber terminal states), and the refusal re-lands
                // `failed` + text. The reset drives the named seam directly:
                // `register_app_kick` IS the `pending` write (Fable T4 r1
                // NIT — exercise the function the doc names). Path fix
                // (E0425, caught by the cycle-2 fold gate): the function
                // lives in THIS module, not crate::db::wisdom.
                register_app_kick(&conn, refused).unwrap();
                // Cycle-3 MINOR 2: pin the reset's effect — if this call were
                // ever routed through the terminal-state guard, the reset
                // would silently do nothing and the row would stay `failed`.
                assert_eq!(
                    ledger_row(&conn, refused),
                    ("pending".to_string(), None),
                    "the register_app_kick reset must land the row at pending with no error"
                );
                let state = host_unavailable_exit(&conn, refused, Some(reason)).unwrap();
                assert_eq!(state, "failed", "re-kick re-lands failed with the text");
                assert_eq!(
                    ledger_row(&conn, refused),
                    ("failed".to_string(), Some(reason.to_string())),
                    "the refusal text must ride the error column again"
                );
            }
        });
    }

    /// #474 T3-opus item 3: pin the downcast → format!("{e:#}") →
    /// ingest_refusal.as_deref() threading. If this regressed to None, the
    /// refusal would silently come back as `no_ingest_host` + NULL error and
    /// every behavioral test would stay green (source-level pin over the
    /// PRODUCTION slice only — `src` is truncated before the tests module so
    /// the assertions cannot match their own string literals; a production
    /// exit call that passes `None` fails this check, same pattern as the
    /// MCP-description pin).
    #[test]
    fn ledger474_refusal_downcast_threads_to_exit() {
        let src = include_str!("wisdom_deposit.rs");
        // Fail-closed on a missing marker (Fable T4 r1 M1): `split(..).next()`
        // is always Some, so a CRLF checkout or a tests-module rename would
        // silently review the WHOLE file and the assertions would match
        // their own literals again. `split_once(..)` errors instead.
        let src = src
            .split_once("#[cfg(test)]\nmod tests")
            .expect("production slice before the tests module must exist")
            .0;
        assert!(
            src.contains("downcast_ref::<crate::pipeline::IngestRefused>()"),
            "the IngestRefused downcast must exist at the kick ingest site"
        );
        assert!(
            src.contains("Ok(Some(format!(\"{e:#}\")))"),
            "the refusal reason must be captured with the full error chain text"
        );
        assert!(
            src.contains("host_unavailable_exit(&conn, &rel_path, ingest_refusal.as_deref())"),
            "the captured refusal must thread into the host-unavailable exit"
        );
    }

    /// #474 interaction guard: a typed refusal must never clobber a terminal
    /// row (the D5.3 guard holds on the ruling-B arm too).
    #[test]
    fn ledger474_typed_refusal_never_clobbers_terminal_row() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("vault");
        std::fs::create_dir_all(&real).unwrap();
        let real_for_env = real.clone();
        with_brain(&real_for_env, || async move {
            let ctx = wisdom_ctx(&real);
            let ingested = "immutable-source-files/agents/refusal-terminal.md";
            {
                let conn = ctx.conn.lock().unwrap();
                set_kick_state(&conn, ingested, "ingested", None).unwrap();
                let state = host_unavailable_exit(
                    &conn,
                    ingested,
                    Some("ingest refused: forced pure rechunk would orphan evidence hashes"),
                )
                .unwrap();
                assert_eq!(state, "ingested", "the terminal row survives");
                assert_eq!(
                    ledger_row(&conn, ingested),
                    ("ingested".to_string(), None),
                    "D5.3: the terminal state must survive the refused exit"
                );
            }
        });
    }

    // ── WI-C (#482): kick failure persist reads back before reporting ──────

    /// Test seam: a trigger that aborts every INSERT/UPDATE on the kick ledger,
    /// so the persist fails while reads keep working.
    fn arm_ledger_write_abort_trigger(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "CREATE TRIGGER wi_c_abort_kick_write
             BEFORE INSERT ON deposit_kick_state
             FOR EACH ROW BEGIN SELECT RAISE(ABORT, 'wi-c injected persist failure'); END;
             CREATE TRIGGER wi_c_abort_kick_update
             BEFORE UPDATE ON deposit_kick_state
             FOR EACH ROW BEGIN SELECT RAISE(ABORT, 'wi-c injected persist failure'); END;",
        )
        .unwrap();
    }

    /// (a) Persist succeeds → the read-back returns "failed" (unchanged
    /// observable behavior).
    #[test]
    fn wi_c_persist_success_reads_back_failed() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        // Simulate a rooted brain that settled V22 (the in-memory env is
        // rootless, so V22 defers and the V25 `deposit_kick_state` table is
        // never created — the v29_stamp_lands_after_the_ladder_settles
        // precedent; a real kick lane always runs on a rooted brain).
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (22)",
            [],
        )
        .unwrap();
        crate::db::connection::migrate_open_db(&conn, None).unwrap();
        let err = anyhow::anyhow!("synthesis exploded");
        let reported =
            persist_failure_and_read_back(&conn, "immutable-source-files/agents/wi-c.md", &err);
        assert_eq!(reported, "failed");
        let (state, error): (String, Option<String>) = conn
            .query_row(
                "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                ["immutable-source-files/agents/wi-c.md"],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(state, "failed");
        assert!(error
            .as_deref()
            .unwrap_or_default()
            .contains("synthesis exploded"));
    }

    /// (b) Persist fails, read-back shows the prior state → returns the PRIOR
    /// state, not a hard-coded "failed" (owner ruling a: return the state that
    /// was read).
    #[test]
    fn wi_c_persist_failure_returns_the_read_state() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        // Rooted-brain simulation (see the (a) fixture note): V22 must be
        // settled for the V25 table to exist.
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (22)",
            [],
        )
        .unwrap();
        crate::db::connection::migrate_open_db(&conn, None).unwrap();
        set_kick_state(
            &conn,
            "immutable-source-files/agents/wi-c-prior.md",
            "queued_watcher",
            None,
        )
        .unwrap();
        arm_ledger_write_abort_trigger(&conn);
        let err = anyhow::anyhow!("synthesis exploded");
        let reported = persist_failure_and_read_back(
            &conn,
            "immutable-source-files/agents/wi-c-prior.md",
            &err,
        );
        assert_eq!(
            reported, "queued_watcher",
            "RED (WI-C): the kick must report the state it READ BACK, not hard-coded failed"
        );
    }

    /// (c) The read-back itself errors → returns "failed" (the last known
    /// intended state). The dropped table makes both the persist and the
    /// read-back fail.
    #[test]
    fn wi_c_read_back_failure_returns_failed() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        // Rooted-brain simulation (see the (a) fixture note), so the DROP
        // below operates on a table that actually exists on a real brain.
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (22)",
            [],
        )
        .unwrap();
        crate::db::connection::migrate_open_db(&conn, None).unwrap();
        conn.execute("DROP TABLE deposit_kick_state", []).unwrap();
        let err = anyhow::anyhow!("synthesis exploded");
        let reported = persist_failure_and_read_back(
            &conn,
            "immutable-source-files/agents/wi-c-gone.md",
            &err,
        );
        assert_eq!(
            reported, "failed",
            "double failure degrades to the intended state"
        );
    }
}

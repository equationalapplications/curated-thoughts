//! Vault event queue: stage file events into the documents table.
//!
//! Spec: docs/superpowers/specs/2026-08-25-ct-headless-cli-phase2-watch.md §6
//!
//! 4-stage path hardening:
//!   1. std::path::absolute (resolve symlinks + .. components)
//!   2. std::fs::canonicalize (resolve filesystem-level symlinks; fallback to absolute)
//!   3. Vault-root guard (explicit `vault_root` argument, falling back to
//!      `CURATED_VAULT_ROOT`; reject paths outside it)
//!      3b. Extension gate (`should_ingest_extension`, issue #203); Deletes bypass it
//!   4. sha256 the bytes; upsert documents row with status='pending'
//!
//! For Delete events: skip step 4 (file is gone); delete the documents row via
//! `queries::delete_document`, which first records pending-proposal provenance.
//! chunks cascade-delete via FK ON DELETE CASCADE.
//!
//! Path stored in `documents.path` is the VIRTUAL form (`abs`, pre-
//! canonicalize) — issue #204 unifies the column on the virtual form so the
//! watcher's row matches the walker's (reconcile.rs:74-77 documents the
//! column as virtual). The canonical form is still computed for the
//! containment check (symlink targets can canonicalize outside the vault)
//! and for `std::fs::read` (the bytes live at the canonical location).
//! Pre-#204, the watcher stored canonical, which diverged from the walker
//! under approved `documents/` trusted links and created phantom rows.

use super::contradiction_read::{require_contradiction_log, ReadError};
use std::path::{Path, PathBuf};

use anyhow::Result;
use notify::EventKind;
use rusqlite::{params, Connection, OptionalExtension};

/// The virtual-absolute path string that keys `documents.path` (issue #204
/// contract, `enqueue_vault_event` below): `std::path::absolute` of the path —
/// NO canonicalization, NO symlink resolution — lossy-converted. Single source
/// of truth for every derived table joined against `documents.path`
/// (`stated_attestations`, `deposit_attribution`): keying those tables with
/// anything else (e.g. the vault-relative ledger handle) makes the joins
/// silently miss (defect B1). Never hand-roll a divergent string form.
pub(crate) fn virtual_path_key(p: &Path) -> Result<String> {
    Ok(std::path::absolute(p)?.to_string_lossy().into_owned())
}

/// Canonical-root key derivation (B1 round 2, mechanism v2): resolve `root`
/// to its CANONICAL absolute form, then key `root.join(rel)` in the
/// [`virtual_path_key`] form — the same string the watcher stores and the
/// rebuild derives, so capture-era, watcher-era, and rebuild-era keys agree
/// for the same underlying file even when the configured root is a symlink,
/// relative, or `..`-bearing path. The ROOT is canonicalized, never the
/// joined path: `virtual_path_key` deliberately keeps its issue-#204
/// non-canonicalizing contract for trusted links INSIDE the vault (a
/// symlinked document must stage under its virtual in-vault path, not its
/// external canonical target). The root itself must exist — every production
/// caller derives keys right after writing/re-reading the file under it —
/// and a missing root fails closed (`Err`), exactly as B1 round 1 pinned.
pub(crate) fn virtual_path_key_at_root(root: &Path, rel: &Path) -> Result<String> {
    let canonical_root = root.canonicalize()?;
    virtual_path_key(&canonical_root.join(rel))
}

/// Stage a vault file event into the documents table.
///
/// `conn` is a mutable SQLite connection (caller manages lifecycle — ephemeral
/// per call from the desktop watcher callback to avoid holding DbState mutex
/// during the sha256 hashing; long-lived from `ct watch`). WAL mode allows
/// concurrent writer + readers; see src-tauri/src/db/connection.rs:130.
pub fn enqueue_vault_event(
    conn: &mut Connection,
    event_kind: notify::EventKind,
    raw_path: &Path,
    vault_root: Option<&Path>,
) -> Result<()> {
    // Spec D3 — resolution order: explicit argument -> CURATED_VAULT_ROOT
    // -> None. The desktop app never sets the env var, which is precisely
    // the configuration where the immortal-pending bug was reported, so a
    // gate that relied on the env var alone would not fix it.
    let configured_root: Option<PathBuf> = match vault_root {
        Some(p) => Some(p.to_path_buf()),
        None => std::env::var_os("CURATED_VAULT_ROOT").map(PathBuf::from),
    };

    // Canonicalize the vault root the same way as the event path so that
    // symlinked / non-canonical vault roots (e.g. macOS /var → /private/var)
    // can't bypass the containment check. Without this, an event for
    // `/var/vault/note.md` would fail `starts_with("/var/vault")` against a
    // canonicalized `/private/var/vault/note.md` and be silently dropped.
    let containment_root: Option<PathBuf> = configured_root
        .as_ref()
        .map(|p| std::path::absolute(p).map(|abs| std::fs::canonicalize(&abs).unwrap_or(abs)))
        .transpose()?;

    let abs = std::path::absolute(raw_path)?;
    let canonical = std::fs::canonicalize(&abs).unwrap_or(abs.clone());

    if let Some(vr) = &containment_root {
        // Trusted-link carve-out: a symlink in the vault can resolve (via
        // canonicalize) to a path outside the canonical vault root, so the
        // canonical-only containment check would drop the event before the
        // gate ever runs. Accepting the VIRTUAL path when it lies under the
        // as-configured root lets trusted-link files stage. Truly external
        // paths still fail both checks.
        let abs_in_vault = configured_root
            .as_deref()
            .is_some_and(|vroot| abs.starts_with(vroot));
        if !canonical.starts_with(vr) && !abs_in_vault {
            eprintln!(
                "[watch] skipping out-of-vault path: {}",
                canonical.display()
            );
            return Ok(());
        }
    }

    // Issue #204: store the VIRTUAL path (`abs`), matching what the walker
    // writes (tools/src/cmds.rs:217) and what reconcile.rs:74-77 documents
    // as the column's contract. Pre-fix, this wrote `canonical`, which
    // diverged from the walker under approved `documents/` trusted links
    // (e.g. a Modify under `documents/specs` → `<external>/target/` staged
    // a row keyed by the external canonical path and every reconcile pass
    // then saw that row as vanished). `canonical` is still computed above
    // for the containment check (above) and for `std::fs::read` below.
    let path_str = virtual_path_key(&abs)?;

    // Deletes must run BEFORE the exclusion check: a `documents` row staged
    // by pre-filter code (or another tool) must still be deletable when the
    // scratch file's Remove event arrives. Exclusion only gates STAGING new
    // rows, not reconciling old ones.
    if matches!(event_kind, EventKind::Remove(_)) {
        // Checked transaction: `conn` is `&mut` (issue #211 spec D5).
        let tx = conn.transaction()?;
        crate::db::queries::delete_document(&tx, &path_str)?;
        tx.commit()?;
        return Ok(());
    }

    // Issue #203: gate STAGING by extension, mirroring the walker
    // (`collect_files`) and the pipeline's own early-return. A row for a
    // non-ingestable file could never leave `pending`, so the supervisor
    // sweep would re-enqueue it forever. Remove events above deliberately
    // bypass this gate: a row staged before the gate existed must still be
    // deletable when its file goes away. Read from `abs` (virtual path),
    // the same path the walker and pipeline take the extension from.
    let ext = abs.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !crate::chunker::should_ingest_extension(ext) {
        return Ok(());
    }

    // The walker has always filtered these; the watcher never did. An editor
    // scratch file that exists for milliseconds would get a `documents` row
    // that outlives it, and the supervisor sweep then re-enqueues that row on
    // every pass, forever (spec §3).
    if crate::walk_vault::is_excluded_file(&canonical) {
        return Ok(());
    }

    // Excluded working directories (`.brain`, `node_modules`, `target`, …).
    //
    // Matched on `abs` — the VIRTUAL, pre-canonicalize path — never on
    // `canonical` (spec D2). Canonicalizing rewrites the path in both
    // wrong directions: it STRIPS `.brain` when the directory is symlinked
    // out (the bug would recur for that subtree) and INJECTS `.brain` for
    // an approved trusted link whose target lives under one (events for a
    // directory the walker happily ingests would be rejected).
    //
    // Relativized first (spec D1): EXCLUDED_DIRS names occur in ordinary
    // ancestors, so an absolute match would kill live-sync for any vault
    // under e.g. /var/build/wiki. Unrelativizable paths fail open (D2b).
    match configured_root.as_deref() {
        Some(root) => {
            if crate::walk_vault::abs_path_is_excluded_in_vault(&abs, root) {
                return Ok(());
            }
        }
        None => warn_no_vault_root_once(),
    }

    // Add / Modify: hash, upsert.
    //
    // A file that vanished between the event firing and this read is not an
    // error -- it is a delete that arrived out of order. Propagating an error
    // here left the staged row in place with nothing behind it. Every other
    // IO error still propagates (spec §3).
    let bytes = match std::fs::read(&canonical) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let tx = conn.transaction()?;
            crate::db::queries::delete_document(&tx, &path_str)?;
            tx.commit()?;
            return Ok(());
        }
        Err(e) => {
            return Err(anyhow::Error::new(e).context(format!("read {}", canonical.display())));
        }
    };
    let hash = sha256_hex(&bytes);

    conn.execute(
        "INSERT INTO documents (path, hash, tier, status) \
         VALUES (?1, ?2, 'user_doc', 'pending') \
         ON CONFLICT(path) DO UPDATE SET \
            hash = excluded.hash, \
            status = 'pending' \
         WHERE documents.hash != excluded.hash \
            OR documents.status IN ('pending','error','orphaned')",
        rusqlite::params![&path_str, &hash],
    )?;
    Ok(())
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// One-time notice that the exclusion gate is inert because no vault root
/// could be resolved (spec D3). Skipping matches today's behavior for the
/// containment check on the same path; logging once makes the condition
/// diagnosable rather than invisible, without spamming a per-event log.
fn warn_no_vault_root_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        eprintln!(
            "[watch] no vault root (argument or CURATED_VAULT_ROOT); \
             excluded-directory gate is inactive for this process"
        );
    });
}

// ---------------------------------------------------------------------------
// Confirmation queue (user-confirmation-queue plan Task 4; spec rev 4.1 §3.2)
//
// The queue is a QUERY, not a table. Membership: (a) live — deleted_at IS NULL
// AND lifecycle_status='stable' AND not superseded/expired per the EXISTING
// temporal filters (same probe + fragment semantics as
// wisdom_match::entry_eligibility_where); (b) provenance NOT human-tier —
// `source_type IS NULL OR source_type NOT IN ('user_stated','user_confirmed')`
// (NULL/out-of-vocab counts as unverified; delivery, by contrast, admits only
// exact vocabulary values); (c) not deny-suppressed by a queue_denials row
// keyed (document path, chunk hash, fact-text hash) — sibling-safe, because a
// sibling extracted from the same chunk has a DIFFERENT fact-text hash.
// ---------------------------------------------------------------------------

/// One row of the human confirmation queue (`curated_queue_list`, read-only —
/// NO mutate tool: Task 5 owns confirm/deny and exposes them frontend-only).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct QueueRow {
    pub fact_id: String,
    pub title: String,
    pub body: String,
    /// `provenance_for(source_type)` — verbatim vocabulary value, `None`
    /// outside the vocab (wisdom_match.rs).
    pub provenance: Option<String>,
    pub entity_id: String,
    /// First stored evidence quote, via the `deposit_status_row` join chain
    /// (librarian_evidence → curated_proposal_sources → documents).
    pub evidence_quote: Option<String>,
    pub source_document: Option<String>,
    /// Deposit attribution speaker (Task 1's `deposit_attribution` table),
    /// joined on the source document path. Display only.
    pub attributed_speaker: Option<String>,
    /// `approval_instruction_source` was DROPPED (spec rev 4.1 §6 — no
    /// carrier exists); the field stays in the row shape for the frontend
    /// contract and is always `None` until a carrier lands.
    pub instruction_source: Option<String>,
    /// Whole days since `created_at` (aging indicator; floor).
    pub age_days: i64,
}

/// Normalized fact-text hash — the third `queue_denials` key component. The
/// chunk hash is stable across re-extraction, so the fact-text hash pins the
/// SPECIFIC fact: a verbatim re-extraction stays suppressed, while a sibling
/// extracted from the same chunk (different text) keeps its vouch opportunity
/// (spec rev 4.1 §3.3, rev-4 M3). Normalization: whitespace-collapsed +
/// lowercased title, one newline, same-normalized body, SHA-256 hex.
///
/// Task 5's `deny_fact` MUST write denials with THIS function so the queue
/// anti-match and the ledger agree.
pub fn fact_text_hash(title: &str, body: &str) -> String {
    fn normalize(s: &str) -> String {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }
    let mut bytes = normalize(title).into_bytes();
    bytes.push(b'\n');
    bytes.extend_from_slice(normalize(body).as_bytes());
    sha256_hex(&bytes)
}

/// The confirmation queue: live, non-human-tier, non-denied facts, oldest
/// first (`ORDER BY age DESC`). Infallible by contract (the plan pins
/// `-> Vec<QueueRow>`): a query failure degrades to an empty queue with a
/// logged error — a broken queue read must never take down a caller.
pub fn queue_rows(conn: &Connection) -> Vec<QueueRow> {
    match queue_rows_inner(conn) {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("[queue] confirmation queue query failed: {e:#}");
            Vec::new()
        }
    }
}

fn queue_rows_inner(conn: &Connection) -> anyhow::Result<Vec<QueueRow>> {
    // Supersede/expiry/forgotten: reuse the EXISTING temporal filters via
    // `temporal_arms_sql` (superseded / valid_to / forgotten), wisdom_match's
    // ONE column probe — the emitted fragments are the exact eligibility
    // predicate `entry_eligibility_where` applies (future-stamped supersessions
    // stay eligible). Membership is live + non-human-tier + not denied +
    // not forgotten, nothing else. The embedding/scheme legs of that fragment
    // are DELIVERY gates, not membership gates — the queue must surface a fact
    // whose embedding failed, so they are deliberately not carried over (spec
    // §3.2).
    let t = crate::wisdom_match::temporal_columns(conn, None)?;
    let now = crate::wisdom_deposit::now_ms();
    let mut where_sql = String::from(
        "e.deleted_at IS NULL \
         AND e.lifecycle_status = 'stable' \
         AND (e.source_type IS NULL OR e.source_type NOT IN ('user_stated','user_confirmed'))",
    );
    // The forgotten arm (via `temporal_arms_sql`) has its own scope fact:
    // the arm's live-event subquery binds `le`, and this queue's SELECT
    // aliases `librarian_evidence` as `le` too. SQLite resolves the inner
    // subquery scope first, so the arm still sees the events table and the
    // result is correct.
    where_sql.push_str(&crate::wisdom_match::temporal_arms_sql(&t));

    // Evidence quote via the `deposit_status_row` join chain (the trace entry →
    // librarian_evidence → proposal → curated_proposal_sources → documents
    // path), attribution joined on the source document path.
    // D4 (PR #294 round 2): the evidence fan-out (a fact's proposal with
    // several source documents) must resolve to a DETERMINISTIC first row —
    // `ps.role, d.id` as the created_at tie-break — shared verbatim with
    // `deny_fact_at` below, so the denial key is built from the SAME evidence
    // row the queue displays. The tie-break is total for the emitted row set:
    // `librarian_evidence.entry_id` is a PRIMARY KEY (one evidence blob per
    // fact), `curated_proposal_sources` is keyed (proposal_id, doc_id) with
    // proposal_id pinned by that single blob, and `documents.id` is the
    // documents PRIMARY KEY — so (ps.role, d.id) is unique per joined row;
    // `deposit_attribution` joins 1:1 on `document_path`. Both components are
    // stored values, stable across runs and planner/index changes
    // ('evidence' < 'trigger').
    let sql = format!(
        "SELECT e.id, e.title, e.body, e.source_type, e.entity_id, e.created_at, \
                le.evidence_json, d.path, da.speaker \
           FROM llm_wiki_entries e \
           LEFT JOIN librarian_evidence le ON le.entry_id = e.id \
           LEFT JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id \
           LEFT JOIN documents d ON d.id = ps.doc_id \
           LEFT JOIN deposit_attribution da ON da.document_path = d.path \
          WHERE {where_sql} \
          ORDER BY e.created_at ASC, ps.role, d.id"
    );

    // Denial anti-match: the plan's "LEFT JOIN anti-match" against
    // queue_denials. The key's third component is a SHA-256 computed in Rust
    // (SQLite ships no hash function), so the triple match cannot execute
    // inside the statement; the (document_path, chunk_hash, fact_text_hash)
    // triple is enforced per row below — same semantics, sibling-safe.
    let mut denied: std::collections::HashSet<(String, String, String)> =
        std::collections::HashSet::new();
    {
        let mut stmt =
            conn.prepare("SELECT document_path, chunk_hash, fact_text_hash FROM queue_denials")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (p, c, f) = row?;
            denied.insert((p, c, f));
        }
    }

    let mut stmt = conn.prepare(&sql)?;
    // Binding principle (same as the lane's recall copies): only the arms'
    // `needs_now` flag decides the bind — `:now` appears in the SQL only when
    // the superseded or valid_to arm was emitted (`temporal_arms_sql`), and
    // rusqlite rejects an unused named parameter (which the infallible
    // wrapper would swallow into an empty queue on shapes with neither
    // column). The forgotten arm has no `:now`.
    let needs_now = t.needs_now();
    type QueueFields = (
        String,
        String,
        String,
        Option<String>,
        String,
        i64,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<QueueFields> {
        let fact_id: String = r.get(0)?;
        let title: String = r.get(1)?;
        let body: String = r.get(2)?;
        let source_type: Option<String> = r.get(3)?;
        let entity_id: String = r.get(4)?;
        let created_at: i64 = r.get(5)?;
        let evidence_json: Option<String> = r.get(6)?;
        let doc_path: Option<String> = r.get(7)?;
        let speaker: Option<String> = r.get(8)?;

        // evidence_json shape is pinned by `evidence_json_with_hashes`
        // (commit.rs): {"proposal_id", "evidence":[{chunk_id, content_hash,
        // quote, ...}]}. First entry wins; a malformed blob degrades to None.
        let (quote, chunk_hash) = evidence_json
            .as_deref()
            .and_then(|ej| serde_json::from_str::<serde_json::Value>(ej).ok())
            .map(|v| {
                (
                    v["evidence"][0]["quote"].as_str().map(str::to_string),
                    v["evidence"][0]["content_hash"]
                        .as_str()
                        .map(str::to_string),
                )
            })
            .unwrap_or((None, None));

        Ok((
            fact_id,
            title,
            body,
            source_type,
            entity_id,
            created_at,
            quote,
            doc_path,
            chunk_hash,
            speaker,
        ))
    };
    let rows = if needs_now {
        stmt.query_map(rusqlite::named_params! {":now": now}, map_row)?
    } else {
        stmt.query_map([], map_row)?
    };

    let mut out: Vec<QueueRow> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for row in rows {
        let (
            fact_id,
            title,
            body,
            source_type,
            entity_id,
            created_at,
            quote,
            doc_path,
            chunk_hash,
            speaker,
        ) = row?;
        // Join fan-out guard: a fact with several evidence rows / source docs
        // must appear once (first row wins — the quote is illustrative, not
        // exhaustive).
        if !seen.insert(fact_id.clone()) {
            continue;
        }
        // Sibling-safe denial check: only an exact triple suppresses.
        if let (Some(doc), Some(chunk)) = (&doc_path, &chunk_hash) {
            let key = (doc.clone(), chunk.clone(), fact_text_hash(&title, &body));
            if denied.contains(&key) {
                continue;
            }
        }
        out.push(QueueRow {
            age_days: (now - created_at).div_euclid(86_400_000),
            provenance: crate::wisdom_match::provenance_for(source_type.as_deref()),
            fact_id,
            title,
            body,
            entity_id,
            evidence_quote: quote,
            source_document: doc_path,
            attributed_speaker: speaker,
            instruction_source: None,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The signature list (#346 W6.2)
// ---------------------------------------------------------------------------

/// One correction waiting for a person's signature: either a live fact
/// (`fact_id`) or a routed proposal (`proposal_id` + `item_ids`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SignatureRow {
    pub fact_id: Option<String>,
    pub proposal_id: Option<String>,
    pub item_ids: Vec<String>,
    /// The fact's title; for a proposal, the title of the fact it replaces.
    pub title: String,
    /// The fact's body; for a proposal, the proposed replacement body.
    pub body: String,
    pub attributed_speaker: Option<String>,
    pub source_document: Option<String>,
}

/// The ONE DD9-gate + contradiction-config resolver (spec §4.3 item 6: the
/// gate and mode reads stay in ONE place). `None` when the gate is off (the
/// surface renders nothing), else the resolved config. Both the app wrapper
/// ([`signature_list`]) and the agent front door ([`run_signatures_read`])
/// call this — a change to the gate read can no longer silently diverge the
/// app list from the agent list (T4 r1 m1). (One CALL SITE; the gate and
/// config stores each get their own read under it — the divergence risk the
/// spec targets is per-crate duplication, not intra-call file reads, T4
/// delta r2 m4.)
fn signature_inputs(conn: &Connection) -> Option<crate::config::ContradictionConfig> {
    if !crate::config::confirmation_enabled_for_db(conn.path()) {
        return None;
    }
    Some(crate::config::contradiction_config_for_db(conn.path()))
}

/// A person's own corrections that wait for a signature. Signing is app-only
/// (INTENT rule 2, DD11); listing is exposed read-only to agents per issue
/// #440.
///
/// Empty when `confirmations.enabled` is false (DD9).
pub fn signature_list(conn: &Connection) -> anyhow::Result<Vec<SignatureRow>> {
    match signature_inputs(conn) {
        Some(config) => signature_list_with_config(conn, &config),
        None => Ok(Vec::new()),
    }
}

/// [`signature_list`] under a contradiction config the CALLER resolved. The
/// agent front door ([`run_signatures_read`]) resolves the confirmation gate
/// and the contradiction config at ONE call site ([`signature_inputs`]),
/// probes in flag mode, then hands this the SAME snapshot — so a config
/// rewrite between the probe decision and the list query can never pair a
/// skipped probe with a flag-mode `contradiction_log` query on an old brain
/// (the missing-table race the PR #443 bot review flagged). No config reads
/// happen here.
pub(crate) fn signature_list_with_config(
    conn: &Connection,
    config: &crate::config::ContradictionConfig,
) -> anyhow::Result<Vec<SignatureRow>> {
    // A supersession deposit is what the fixed rules wrote a proposal for.
    let precedence = crate::librarian::supersession::PRECEDENCE_MODEL;
    // Owner guardrail 2a, as amended by the owner ruling on PR #441
    // (2026-12-04, Q3 = No): the signing list clears ONLY in the app. A CLI
    // `ct proposals review` approval resolves at AGENT tier (spec §3.7-A)
    // and never counts as the person's confirmation — a PTY-driven agent
    // can no longer silence "Your corrections" (DD11's app-only signing
    // boundary). Automatic approvals leave `reviewed_by` NULL and also
    // stay listed.
    let desktop = crate::proposals_api::DESKTOP_REVIEWER;

    // Fact id -> the attributed correction behind it.
    let mut waiting: std::collections::HashMap<String, (Option<String>, Option<String>)> = conn
        .prepare(
            "SELECT le.entry_id, da.speaker, d.path
               FROM librarian_evidence le
               JOIN curated_proposals p ON p.id = le.proposal_id
               JOIN curated_proposal_sources s ON s.proposal_id = p.id
               JOIN documents d ON d.id = s.doc_id
               JOIN deposit_attribution da ON da.document_path = d.path
              WHERE p.model = ?1
                AND (p.reviewed_by IS NULL OR p.reviewed_by != ?2)",
        )?
        .query_map(params![precedence, desktop], |r| {
            Ok((r.get(0)?, (r.get(1)?, r.get(2)?)))
        })?
        .collect::<rusqlite::Result<_>>()?;

    // Signature-flag mode (W6.2 item 2): automatic retirers of a listed kind.
    // `config` is the caller's resolved snapshot (doc comment above) — this
    // function performs NO config reads of its own.
    if config.mode == crate::config::ContradictionMode::FlagUnsigned {
        let mut stmt = conn.prepare(
            "SELECT e.id, e.okf_type
               FROM contradiction_log c
               JOIN llm_wiki_entries e ON e.id = c.incoming_id
              WHERE c.verdict = 'retire' AND c.reason NOT LIKE 'person%'
                AND NOT EXISTS (
                    SELECT 1 FROM librarian_evidence le
                      JOIN curated_proposals p ON p.id = le.proposal_id
                     WHERE le.entry_id = e.id AND p.reviewed_by = ?1)",
        )?;
        let retirers = stmt.query_map(params![desktop], |r| {
            // A kind that does not read as text is no listed kind.
            let kind = r.get_ref(1)?.as_str().ok().map(str::to_string);
            Ok((r.get::<_, String>(0)?, kind))
        })?;
        for retirer in retirers {
            let (id, kind) = retirer?;
            if kind.is_some_and(|k| config.signature_kinds.contains(&k)) {
                waiting.entry(id).or_default();
            }
        }
    }

    // `queue_rows` is the "live and agent tier (and not denied)" predicate.
    // Its failing form: a broken query must not read as nothing to sign.
    let mut out: Vec<SignatureRow> = queue_rows_inner(conn)?
        .into_iter()
        .filter_map(|row| {
            let (speaker, source) = waiting.remove(&row.fact_id)?;
            Some(SignatureRow {
                fact_id: Some(row.fact_id),
                proposal_id: None,
                item_ids: Vec::new(),
                title: row.title,
                body: row.body,
                attributed_speaker: speaker.or(row.attributed_speaker),
                source_document: source.or(row.source_document),
            })
        })
        .collect();

    // Routed corrections still waiting for a person.
    // (T3 review item 5): the routed predicate here is SQL
    // `LIKE 'route/%'`; the Rust guard sites share
    // `proposals_review::is_routed_correction` (`starts_with("route/")`).
    // LIKE is ASCII case-insensitive where starts_with is exact, but
    // routed verdict strings are lowercase
    // (`librarian/precedence.rs:67`, `Self::Route => "route"`), so the
    // two cannot diverge.
    // Not-live targets (soft-deleted or absent) are unsignable, so their rows
    // are left out (issue #440); the proposal itself stays pending. Forgotten
    // targets are signable and stay listed. Targets with an in-effect
    // supersession are unsignable too ("fact_update target already replaced",
    // commit.rs:2328-2334), so they are excluded as well (owner ruling ②
    // extension, PR #443 code review); a supersession SCHEDULED for later
    // (`superseded_at > :now`) keeps the row listed. The underlying proposal
    // stays pending either way. The supersession arm is shape-conditional
    // (dropped on degraded brains without the columns, matching the fact
    // branch's doctrine) and PARENTHESIZED: SUPERSEDED_ARM_CLAUSE is a bare
    // disjunction, and an unparenthesized splice after this WHERE's AND chain
    // would OR the future-supersession disjunct against every other filter.
    // The shape-only probe (no scheme lookup) is enough here: the arm only
    // needs to know whether the supersession columns exist (same doctrine as
    // the fact branch, wisdom_match.rs:928).
    let temporal = crate::wisdom_match::temporal_columns_shape_only(conn)?;
    let superseded_arm = if temporal.has_superseded_by {
        format!(
            " AND ({})",
            crate::wisdom_match::arms_with_now_literal(
                crate::wisdom_match::SUPERSEDED_ARM_CLAUSE,
                crate::db::commit::ms_now(),
            ),
        )
    } else {
        String::new()
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT p.id, i.id, e.title, i.payload, da.speaker, d.path
           FROM curated_proposals p
           JOIN curated_proposal_items i ON i.proposal_id = p.id
           JOIN curated_proposal_sources s ON s.proposal_id = p.id AND s.role = 'trigger'
           JOIN documents d ON d.id = s.doc_id
           JOIN deposit_attribution da ON da.document_path = d.path
           LEFT JOIN llm_wiki_entries e ON e.id = i.target_id AND e.deleted_at IS NULL
          WHERE p.status = 'pending' AND p.model = ?1 AND p.reasoning LIKE 'route/%'
            AND e.id IS NOT NULL{superseded_arm}
          ORDER BY p.created_at, p.id",
    ))?;
    // `e.title` read as a plain String is safe BECAUSE the not-live exclusion
    // (`e.id IS NOT NULL AND e.deleted_at IS NULL`) guarantees a live target
    // row for every listed routed row; `title` is NOT NULL (okf_ddl.rs:17).
    // If that exclusion is ever loosened, this read needs a fallback.
    let routed = stmt.query_map([precedence], |r| {
        let payload: String = r.get(3)?;
        let body = serde_json::from_str::<serde_json::Value>(&payload)
            .ok()
            .and_then(|v| v["body"].as_str().map(str::to_string))
            .unwrap_or_default();
        Ok(SignatureRow {
            fact_id: None,
            proposal_id: Some(r.get(0)?),
            // A routed proposal carries exactly one item (W4).
            item_ids: vec![r.get(1)?],
            title: r.get(2)?,
            body,
            attributed_speaker: r.get(4)?,
            source_document: r.get(5)?,
        })
    })?;
    for row in routed {
        out.push(row?);
    }
    Ok(out)
}

/// The read-only front door of [`signature_list`] for the agent surfaces
/// (issue #440): the DD9 gate, then the mode, then (in `flag_unsigned` mode
/// only, the one that reads `contradiction_log`) the table probe, then the
/// list. The gate and the config resolve at ONE call site and the SAME
/// snapshot drives both the probe decision and the list (spec §4.3 item 6),
/// so a config rewrite between the two cannot turn a skipped probe into a
/// flag-mode query on an old brain. Writes and migrates nothing.
pub fn run_signatures_read(conn: &Connection) -> std::result::Result<Vec<SignatureRow>, ReadError> {
    let Some(config) = signature_inputs(conn) else {
        return Ok(Vec::new());
    };
    if config.mode == crate::config::ContradictionMode::FlagUnsigned {
        require_contradiction_log(conn)?;
    }
    Ok(signature_list_with_config(conn, &config)?)
}

// ---------------------------------------------------------------------------
// Confirm / deny / undeny actions (user-confirmation-queue plan Task 5; spec
// rev 4.1 §3.3 + §8). FRONTEND-ONLY exposure: the Tauri command layer (Task 9)
// is the only caller. NO MCP tool, NO CLI wrapper, NO dispatch registration —
// D2 closes the trust hole by leaving every non-app surface at agent tier.
// ---------------------------------------------------------------------------

/// The actor every app confirm/deny stamps (spec §3 pins `human:kurt`).
pub const HUMAN_CONFIRMER: &str = "human:kurt";

/// The denial key: (source document path, evidence chunk hash, normalized
/// fact-text hash). The `queue_denials` primary key and the
/// `stated/.denials.jsonl` match key — the chunk hash is stable across
/// re-extraction while the fact-text hash pins the SPECIFIC fact, so denying
/// one fact never hides a sibling from the same chunk (rev-4 M3, pinned by
/// `deny_suppresses_and_undeny_restores`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DenialKey {
    pub document_path: String,
    pub chunk_hash: String,
    pub fact_text_hash: String,
}

/// Confirm a queue fact (spec §3.3). One UPDATE in the `drafts.rs:62-74`
/// json_insert shape — MINUS the `lifecycle_status` line, which confirm must
/// not touch — plus an outbox Update row (Rule 5 sync), an event, and the
/// `stated/.confirmations.jsonl` append via Task 2's `record_confirmation`
/// primitive (REUSED, not forked: it owns the ledger append and — since the
/// D1 v2 ruling — the hash-keyed FULL stamp through the shared
/// `stamp_user_confirmed` helper, so same-text twins present at confirm time
/// get the complete stamp immediately; spec §3.3). Idempotent on re-confirm:
/// no duplicate event, no duplicate ledger line (spec §4 double-confirm).
pub fn confirm_fact(conn: &Connection, fact_id: &str) -> Result<()> {
    let vault_root = crate::db::stated_ledger::resolve_vault_root()?;
    confirm_fact_at(conn, &vault_root, fact_id)
}

/// Explicit-root form of [`confirm_fact`] (tests and callers that already
/// hold the vault root).
///
/// Orphan `user_confirmed` reset ruling (Task-5 verdict E2): a fact that
/// carries a `user_confirmed` stamp whose backing `.confirmations.jsonl`
/// line is gone (an "orphan" stamp) is REBUILT-ONLY by spec §8:511 — the
/// rebuild re-derives the stamp from the ledger by content hash, so a
/// mismatched/gone line simply does not re-stamp. The confirm path here
/// does NOT reset it: spec §4:628-630 makes an existing stamp terminal
/// (idempotent re-confirm), so this path treats `user_confirmed` as
/// terminal and never demotes it. No reset logic lives here.
pub fn confirm_fact_at(conn: &Connection, vault_root: &Path, fact_id: &str) -> Result<()> {
    let (entity_id, title, body, source_type, confidence): (
        String,
        String,
        String,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT entity_id, title, body, source_type, confidence
               FROM llm_wiki_entries WHERE id = ?1 AND deleted_at IS NULL",
            params![fact_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?
        .ok_or_else(|| anyhow::anyhow!("fact not found or already archived: {fact_id}"))?;

    // Idempotent re-confirm (spec §4): an already fully-stamped fact is a
    // no-op BEFORE the ledger append, so neither the event nor the jsonl line
    // can duplicate.
    if source_type.as_deref() == Some("user_confirmed")
        && confidence.as_deref() == Some("confirmed")
    {
        return Ok(());
    }

    let now_ms = crate::wisdom_deposit::now_ms();
    let at_iso = confirm_iso_utc(now_ms)?;

    // 1. Ledger first (spec §8 durable carrier): Task 2's primitive, verbatim
    //    — append the content-hash-keyed line AND its own `source_type`
    //    upsert. If the stamp below fails after this, the rebuild still
    //    re-derives the confirmation from the ledger.
    let content_hash = crate::db::stated_ledger::confirmation_content_hash(&title, &body);
    // Tier-1.5 medium MINOR-1 closeout: mirror of the deny-side ledger-
    // duplicate guard (Task-5 Low-2 / Task-11 A2). A retry whose earlier
    // brain transaction failed must not append a duplicate
    // `.confirmations.jsonl` line. The rebuild is hash-idempotent, so the
    // duplicate was harmless — this is ledger hygiene, not lost-state repair;
    // the full stamp below (tx) re-applies everything on the retry.
    let already_in_ledger =
        crate::db::stated_ledger::confirmation_ledger_has_key(vault_root, &content_hash)?;
    if !already_in_ledger {
        crate::db::stated_ledger::record_confirmation_at(
            conn,
            vault_root,
            fact_id,
            &content_hash,
            HUMAN_CONFIRMER,
            &at_iso,
        )?;
    }

    // 2. The full stamp, one transaction: UPDATE + outbox Update + event
    //    (D1 v2: the shared helper, also used by the by-hash rebuild leg).
    //    `updated_at` untouched (drafts.rs discipline), `lifecycle_status`
    //    untouched (already `stable`; spec §3.3).
    let tx = conn.unchecked_transaction()?;
    stamp_user_confirmed(&tx, fact_id, &entity_id, HUMAN_CONFIRMER, now_ms, &at_iso)?;
    tx.commit()?;
    Ok(())
}

/// The full user-confirmation stamp, shared by BOTH stamping routes (D1 v2
/// ruling, 2026-10-22): the clicked path ([`confirm_fact_at`]) and the
/// by-hash rebuild path (`stated_ledger::apply_confirmations_by_hash`).
/// One stamp body: guarded UPDATE (`source_type` + `confidence` +
/// `okf_verified` append + `last_verified_by/at` mirror), an outbox Update
/// row (Rule 5 sync), and a `fact_confirmed` event. `updated_at` and
/// `lifecycle_status` untouched (drafts.rs discipline, spec §3.3).
///
/// Idempotence via the `NOT (fully stamped)` guard: an already fully-stamped
/// row yields `changed == 0` and emits NEITHER the outbox row NOR the event
/// (event-once, spec §4) — a rebuild re-run over the same ledger is a no-op.
///
/// Takes `&Connection` so callers pass either a plain conn or an open
/// transaction (`&tx` derefs): the CALLER owns the transaction (confirm: its
/// own tx; rebuild: the single rebuild tx, so outbox rows and events land
/// atomically with the rebuild or not at all). Returns the number of rows
/// stamped (0 = already fully stamped).
pub(crate) fn stamp_user_confirmed(
    conn: &Connection,
    fact_id: &str,
    entity_id: &str,
    confirmer: &str,
    now_ms: i64,
    at_iso: &str,
) -> Result<usize> {
    let changed = conn.execute(
        "UPDATE llm_wiki_entries
            SET source_type = 'user_confirmed',
                confidence = 'confirmed',
                okf_verified = json_insert(
                    COALESCE(NULLIF(okf_verified, ''), '[]'),
                    '$[#]',
                    json_object('by', ?3, 'at', ?4)
                ),
                last_verified_by = ?3,
                last_verified_at = ?5
          WHERE id = ?1 AND entity_id = ?2
            AND NOT (source_type = 'user_confirmed' AND confidence = 'confirmed')",
        params![fact_id, entity_id, confirmer, at_iso, now_ms],
    )?;
    if changed == 0 {
        // Event-once guard (spec §4: the same rows_affected pattern proposal
        // resolution uses) — a concurrent confirm converged elsewhere.
        return Ok(0);
    }
    crate::db::commit::push_entries_outbox(
        conn,
        entity_id,
        fact_id,
        crate::db::outbox_format::OutboxOperation::Update,
        crate::db::drafts::fact_row_outbox_payload(conn, fact_id, entity_id)?,
        now_ms,
    )?;
    conn.execute(
        "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at)
         VALUES (?1, ?2, 'fact_confirmed', ?3, ?4, ?5)",
        params![
            crate::db::commit::generate_llm_id("evt_"),
            entity_id,
            "Confirmed by Kurt in the desktop app — human tier (spec §3.3)",
            fact_id,
            now_ms
        ],
    )?;
    Ok(changed)
}

/// Deny a queue fact (spec §3.3: deny = archive + suppress). Archive reuses
/// the existing `archive_wisdom_in_tx` primitive (soft-delete + edge purge +
/// outbox Delete); the suppression row keys the (document path, chunk hash,
/// fact-text hash) triple from `fact_text_hash` (Task 4, sibling-safe), and
/// the durable denial rides `stated/.denials.jsonl` through Task 2's append
/// primitive. Idempotent: an already-denied key is a no-op.
pub fn deny_fact(conn: &Connection, fact_id: &str) -> Result<()> {
    let vault_root = crate::db::stated_ledger::resolve_vault_root()?;
    deny_fact_at(conn, &vault_root, fact_id)
}

/// The `deny_fact_at` source row: the fact plus the first evidence row's
/// document path / evidence JSON (factored out for clippy::type_complexity).
struct DenySourceRow {
    entity_id: String,
    title: String,
    body: String,
    document_path: Option<String>,
    evidence_json: Option<String>,
}

/// Explicit-root form of [`deny_fact`].
pub fn deny_fact_at(conn: &Connection, vault_root: &Path, fact_id: &str) -> Result<()> {
    // Row + denial key via the same join chain the queue reads (first
    // evidence row wins — the same fan-out rule queue_rows applies). A fact
    // with no evidence source document/chunk cannot form the key (spec §3.3)
    // and is REFUSED rather than suppressed keyless.
    //
    // D4 (PR #294 round 2): the pick MUST carry the queue's deterministic
    // tie-break (`ORDER BY ps.role, d.id`, see queue_rows_inner) so the
    // denial key is keyed to the SAME evidence row the queue displays —
    // without it, an unordered multi-source fan-out could key the denial
    // against a different (document, chunk) and the denied fact would
    // survive the queue's anti-match.
    let row: Option<DenySourceRow> = conn
        .query_row(
            "SELECT e.entity_id, e.title, e.body, d.path, le.evidence_json
               FROM llm_wiki_entries e
               LEFT JOIN librarian_evidence le ON le.entry_id = e.id
               LEFT JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id
               LEFT JOIN documents d ON d.id = ps.doc_id
              WHERE e.id = ?1 AND e.deleted_at IS NULL
              ORDER BY ps.role, d.id",
            params![fact_id],
            |r| {
                Ok(DenySourceRow {
                    entity_id: r.get(0)?,
                    title: r.get(1)?,
                    body: r.get(2)?,
                    document_path: r.get(3)?,
                    evidence_json: r.get(4)?,
                })
            },
        )
        .optional()?;
    let Some(DenySourceRow {
        entity_id,
        title,
        body,
        document_path: doc_path,
        evidence_json,
    }) = row
    else {
        anyhow::bail!("fact not found or already archived: {fact_id}");
    };
    // Evidence JSON shape pinned by commit.rs: {"proposal_id",
    // "evidence":[{chunk_id, content_hash, quote, ...}]} — first entry wins.
    let chunk_hash = evidence_json
        .as_deref()
        .and_then(|ej| serde_json::from_str::<serde_json::Value>(ej).ok())
        .and_then(|v| {
            v["evidence"][0]["content_hash"]
                .as_str()
                .map(str::to_string)
        });
    let (Some(document_path), Some(chunk_hash)) = (doc_path, chunk_hash) else {
        anyhow::bail!(
            "cannot deny {fact_id}: no evidence source document/chunk to key \
             the denial (spec §3.3)"
        );
    };
    let fact_hash = fact_text_hash(&title, &body);

    // Task-5 Low-2 closeout: the LEDGER is the durable carrier, so the
    // retry guard checks IT first — a retry whose earlier brain transaction
    // failed (queue_denials row absent) would otherwise append a duplicate
    // `.denials.jsonl` line. The brain-table check below stays (it also
    // no-ops a re-deny whose ledger line was already removed by un-deny).
    let ledger_has_key = crate::db::stated_ledger::read_denial_lines(vault_root)?
        .iter()
        .any(|l| {
            l.document_path == document_path
                && l.chunk_hash == chunk_hash
                && l.fact_text_hash == fact_hash
        });
    let already: i64 = conn.query_row(
        "SELECT COUNT(*) FROM queue_denials
          WHERE document_path = ?1 AND chunk_hash = ?2 AND fact_text_hash = ?3",
        params![document_path, chunk_hash, fact_hash],
        |r| r.get(0),
    )?;
    if already > 0 {
        // Idempotent re-deny: fully applied (ledger + suppression + archive).
        return Ok(());
    }

    let now_ms = crate::wisdom_deposit::now_ms();
    let at_iso = confirm_iso_utc(now_ms)?;

    // 1. Ledger first (durable suppression — the rebuild repopulates from it,
    //    so a failure in the brain write below still converges). SKIPPED when
    //    the line already landed: Tier-1.5 high BLOCKER-1 (2026-10-22) —
    //    three independent reviewers (CodeRabbit, Haiku medium, Haiku high)
    //    converged on the crash-retry shape where the old early-return
    //    reported success while the fact stayed live, un-archived and
    //    unsuppressed. Task-11 Info-1 had ruled that acceptable under
    //    "converges at the next rebuild"; the §8 rederive is now ONCE PER
    //    BRAIN (connection.rs), so that convergence premise no longer holds
    //    and the disposition is superseded. The append guard preserves the
    //    Low-2 no-duplicate discipline; the brain transaction below is
    //    idempotent (INSERT OR REPLACE + archive no-ops on an archived row)
    //    and completes the deny on the retry — the same reconcile the confirm
    //    side already had.
    if !ledger_has_key {
        crate::db::stated_ledger::append_denial(
            vault_root,
            &crate::db::stated_ledger::DenialLine {
                document_path: document_path.clone(),
                chunk_hash: chunk_hash.clone(),
                fact_text_hash: fact_hash.clone(),
                denied_by: HUMAN_CONFIRMER.to_string(),
                denied_at: at_iso.clone(),
            },
        )?;
    }

    // 2. Archive (reused primitive: cluster-rekeyed soft-delete + edge purge
    //    + outbox Delete) + the suppression row, one transaction.
    let tx = conn.unchecked_transaction()?;
    crate::db::wisdom::archive_wisdom_in_tx(&tx, &entity_id, fact_id)?;
    tx.execute(
        "INSERT OR REPLACE INTO queue_denials
            (document_path, chunk_hash, fact_text_hash, denied_by, denied_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            document_path,
            chunk_hash,
            fact_hash,
            HUMAN_CONFIRMER,
            at_iso
        ],
    )?;
    tx.commit()?;
    Ok(())
}

/// Un-deny: drop the suppression everywhere and un-archive the denied fact
/// (spec §3.3 "un-denying un-archives the fact").
pub fn undeny_fact(conn: &Connection, key: &DenialKey) -> Result<()> {
    let vault_root = crate::db::stated_ledger::resolve_vault_root()?;
    undeny_fact_at(conn, &vault_root, key)
}

/// Explicit-root form of [`undeny_fact`].
pub fn undeny_fact_at(conn: &Connection, vault_root: &Path, key: &DenialKey) -> Result<()> {
    let now_ms = crate::wisdom_deposit::now_ms();
    // 1. Durable side first: drop the ledger line. `DenialLine` has no
    //    tombstone shape and the rebuild repopulates verbatim, so un-denying
    //    rewrites the ledger without the line (Task-2 `remove_denial`). A
    //    missing line is fine — the key may already be gone; the remaining
    //    drops are then no-ops.
    crate::db::stated_ledger::remove_denial(
        vault_root,
        &key.document_path,
        &key.chunk_hash,
        &key.fact_text_hash,
    )?;

    // 2. Brain side, one transaction: drop the suppression row, then
    //    un-archive every archived fact whose normalized text matches the
    //    key's fact-text hash, pushing an outbox Update per restored row so
    //    replicas resurrect it (same payload builder as promote_draft).
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM queue_denials
          WHERE document_path = ?1 AND chunk_hash = ?2 AND fact_text_hash = ?3",
        params![key.document_path, key.chunk_hash, key.fact_text_hash],
    )?;
    let archived: Vec<(String, String, String, String)> = {
        let mut stmt = tx.prepare(
            "SELECT id, entity_id, title, body
               FROM llm_wiki_entries WHERE deleted_at IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (id, entity_id, title, body) in archived {
        if fact_text_hash(&title, &body) != key.fact_text_hash {
            continue;
        }
        tx.execute(
            "UPDATE llm_wiki_entries SET deleted_at = NULL WHERE id = ?1",
            params![id],
        )?;
        crate::db::commit::push_entries_outbox(
            &tx,
            &entity_id,
            &id,
            crate::db::outbox_format::OutboxOperation::Update,
            crate::db::drafts::fact_row_outbox_payload(&tx, &id, &entity_id)?,
            now_ms,
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// ISO-8601 UTC millis, `Z` suffix — the same stamp format `promote_draft`
/// writes (drafts.rs:56-58).
fn confirm_iso_utc(now_ms: i64) -> Result<String> {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(now_ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .ok_or_else(|| anyhow::anyhow!("timestamp out of range: {now_ms}"))
}

#[cfg(test)]
mod tests {
    use super::enqueue_vault_event;
    use crate::db::connection::open_in_memory;
    use crate::db::queries::upsert_document;
    use rusqlite::Connection;
    use std::path::PathBuf;

    // ---- enqueue_vault_event fixtures ----------------------------------

    /// Serializes every test that touches `CURATED_VAULT_ROOT`.
    /// `temp_env::with_var` mutates the process-global environment; without
    /// this lock a test that pins the var can race a concurrent test that
    /// needs it unset — the intermittent class the per-test comments
    /// describe but never fixed.
    static VAULT_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    // ---- enqueue_vault_event fixtures ----------------------------------

    /// Open a fresh, fully migrated in-memory brain db. Deletes now record
    /// pending-proposal provenance (issue #211), so a hand-rolled subset of
    /// `documents` is no longer enough, and a partial copy of the curated
    /// DDL would drift from the real one.
    fn open_seeded_conn() -> Connection {
        open_in_memory().expect("open migrated in-memory brain db")
    }

    /// Create a temp vault dir and pre-populate it with a file so notify
    /// events have a real path to canonicalize.
    fn setup_vault_with_file(body: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("note.md");
        std::fs::write(&path, body).unwrap();
        (tmp, path)
    }

    // ---- enqueue_vault_event tests -------------------------------------

    #[test]
    fn enqueue_add_creates_pending_row() {
        let (vault, file_path) = setup_vault_with_file(b"hello world");
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Create(notify::event::CreateKind::Any),
                &file_path,
                None,
            )
            .unwrap();
        });

        let mut stmt = conn
            .prepare("SELECT status, hash, tier FROM documents WHERE path = ?1")
            .unwrap();
        // Issue #204: the watcher stores the VIRTUAL path (`abs`), matching
        // what the walker writes. Pre-fix this looked up by the CANONICAL
        // path and silently missed the row.
        let abs = std::path::absolute(&file_path).unwrap();
        let mut rows = stmt
            .query(rusqlite::params![abs.to_string_lossy()])
            .unwrap();
        let row = rows.next().unwrap().unwrap();
        let status: String = row.get(0).unwrap();
        let hash: String = row.get(1).unwrap();
        let tier: String = row.get(2).unwrap();
        assert_eq!(status, "pending");
        assert_eq!(hash, super::sha256_hex(b"hello world"));
        assert_eq!(tier, "user_doc");
        let _ = vault.path();
    }

    /// Issue #204: the watcher's row for a Modify event under a trusted
    /// link in `documents/` MUST be keyed by the VIRTUAL path (the path
    /// notify saw), not the canonical path the symlink resolves to. Pre-fix
    /// the watcher wrote the external canonical path; every subsequent
    /// `reconcile_vault` pass then saw the row as vanished and deleted it
    /// (or, when the walker had already written a virtual-path row, the
    /// two paths never collapsed via the UNIQUE(path) constraint and the
    /// watcher created a divergent phantom row alongside the walker's
    /// authoritative one).
    #[cfg(unix)]
    #[test]
    fn enqueue_modify_under_trusted_link_stages_virtual_path_not_canonical() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(root.join("documents")).unwrap();
        let target = tmp.path().join("ext");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("x.md"), b"content").unwrap();
        // Trusted link: <vault>/documents/specs → <target>
        std::os::unix::fs::symlink(&target, root.join("documents").join("specs")).unwrap();

        let mut conn = open_seeded_conn();
        // raw_path is what notify delivers — the VIRTUAL form notify saw,
        // which is also the path the walker would store under.
        let virtual_path = root.join("documents").join("specs").join("x.md");
        enqueue_vault_event(&mut conn, modify(), &virtual_path, Some(&root)).unwrap();

        let staged = staged_paths(&conn);
        assert_eq!(staged.len(), 1, "exactly one row must be staged");
        // The stored path MUST be the virtual form, not the canonical
        // (external) target. Pre-fix this asserted canonical and broke
        // reconcile for any vault with an approved `documents/` trusted
        // link.
        assert_eq!(
            staged[0],
            virtual_path.to_string_lossy(),
            "watcher must stage the virtual path, not the canonical symlink \
             target — pre-fix divergence from the walker (issue #204)"
        );
        // The canonical form (external target) must NOT appear in the
        // documents table — that was the phantom row D2a called out.
        let canonical_external = std::fs::canonicalize(target.join("x.md")).unwrap();
        assert_ne!(
            staged[0],
            canonical_external.to_string_lossy(),
            "the external canonical path must not be the staged form"
        );
    }

    #[test]
    fn enqueue_modify_indexed_with_diff_hash_flips_to_pending() {
        let (vault, file_path) = setup_vault_with_file(b"v1");
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        // Pre-seed: indexed doc with stale hash + synth watermark.
        // Issue #204: pre-seed under the VIRTUAL path (abs), matching what
        // the watcher stores post-fix. The bytes-on-disk write still uses
        // the canonical path below — write goes to the filesystem, the row
        // stores the path, and the two are independent.
        let abs = std::path::absolute(&file_path).unwrap();
        let canonical = std::fs::canonicalize(&file_path).unwrap();
        let path_str = abs.to_string_lossy().into_owned();
        upsert_document(&conn, &path_str, "stale-hash").unwrap();
        conn.execute(
            "UPDATE documents SET status = 'indexed', synth_hash = 'stale-hash', synth_model = 'm' WHERE path = ?1",
            rusqlite::params![&path_str],
        )
        .unwrap();

        // Now mutate the file on disk; Modify event arrives with the new hash.
        std::fs::write(&canonical, b"v2").unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Modify(notify::event::ModifyKind::Any),
                &file_path,
                None,
            )
            .unwrap();
        });

        let mut stmt = conn
            .prepare("SELECT status, hash FROM documents WHERE path = ?1")
            .unwrap();
        let mut rows = stmt.query(rusqlite::params![&path_str]).unwrap();
        let row = rows.next().unwrap().unwrap();
        let status: String = row.get(0).unwrap();
        let hash: String = row.get(1).unwrap();
        assert_eq!(status, "pending");
        assert_eq!(hash, super::sha256_hex(b"v2"));
        let _ = vault.path();
    }

    #[test]
    fn enqueue_modify_indexed_with_same_hash_is_noop() {
        let (vault, file_path) = setup_vault_with_file(b"stable");
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        let abs = std::path::absolute(&file_path).unwrap();
        let path_str = abs.to_string_lossy().into_owned();
        let stable_hash = super::sha256_hex(b"stable");
        upsert_document(&conn, &path_str, &stable_hash).unwrap();
        conn.execute(
            "UPDATE documents SET status = 'indexed', synth_hash = ?2, synth_model = 'm' WHERE path = ?1",
            rusqlite::params![&path_str, &stable_hash],
        )
        .unwrap();

        // No filesystem mutation; Modify event fires but bytes are unchanged.
        temp_env::with_var("CURATED_VAULT_ROOT", Some(vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Modify(notify::event::ModifyKind::Any),
                &file_path,
                None,
            )
            .unwrap();
        });

        let mut stmt = conn
            .prepare("SELECT status FROM documents WHERE path = ?1")
            .unwrap();
        let mut rows = stmt.query(rusqlite::params![&path_str]).unwrap();
        let row = rows.next().unwrap().unwrap();
        let status: String = row.get(0).unwrap();
        assert_eq!(
            status, "indexed",
            "Modify with unchanged bytes must not flip status back to pending"
        );
        let _ = vault.path();
    }

    #[test]
    fn enqueue_delete_removes_row() {
        let (vault, file_path) = setup_vault_with_file(b"to-be-deleted");
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        let abs = std::path::absolute(&file_path).unwrap();
        let path_str = abs.to_string_lossy().into_owned();
        upsert_document(&conn, &path_str, "h").unwrap();
        let count_before: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE path = ?1",
                rusqlite::params![&path_str],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_before, 1);

        temp_env::with_var("CURATED_VAULT_ROOT", Some(vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Remove(notify::event::RemoveKind::Any),
                &file_path,
                None,
            )
            .unwrap();
        });

        let count_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE path = ?1",
                rusqlite::params![&path_str],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_after, 0, "Remove event must delete the documents row");
        let _ = vault.path();
    }

    #[test]
    fn enqueue_delete_missing_row_is_noop() {
        let (vault, file_path) = setup_vault_with_file(b"never-indexed");
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        let abs = std::path::absolute(&file_path).unwrap();
        let _path_str = abs.to_string_lossy().into_owned();
        let before: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(before, 0);

        // Remove event for a path we never ingested must not error.
        temp_env::with_var("CURATED_VAULT_ROOT", Some(vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Remove(notify::event::RemoveKind::Any),
                &file_path,
                None,
            )
            .unwrap();
        });

        let after: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(after, 0);
        let _ = vault.path();
    }

    #[test]
    fn enqueue_out_of_vault_path_is_rejected() {
        // Use temp_env to set CURATED_VAULT_ROOT to a directory that does
        // NOT contain the file we touch — the event must be rejected.
        let inner_vault = tempfile::TempDir::new().unwrap();
        let outer_vault = tempfile::TempDir::new().unwrap();
        let outer_file = outer_vault.path().join("escapee.md");
        std::fs::write(&outer_file, b"outside").unwrap();
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(inner_vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Create(notify::event::CreateKind::Any),
                &outer_file,
                None,
            )
            .unwrap();
        });

        let abs = std::path::absolute(&outer_file).unwrap();
        let path_str = abs.to_string_lossy().into_owned();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE path = ?1",
                rusqlite::params![&path_str],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "out-of-vault event must not insert a row");
    }

    /// Positive counterpart to `enqueue_out_of_vault_path_is_rejected`: a
    /// path inside the vault must be ingested when `CURATED_VAULT_ROOT` is
    /// set. Without this, a regression that simply skips every event would
    /// pass the negative test alone.
    #[test]
    fn enqueue_in_vault_path_is_accepted() {
        let vault = tempfile::TempDir::new().unwrap();
        let note = vault.path().join("note.md");
        std::fs::write(&note, b"inside").unwrap();
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(vault.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Create(notify::event::CreateKind::Any),
                &note,
                None,
            )
            .unwrap();
        });

        let abs = std::path::absolute(&note).unwrap();
        let path_str = abs.to_string_lossy().into_owned();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE path = ?1",
                rusqlite::params![&path_str],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "in-vault event must insert a row");
        let _ = vault.path();
    }

    #[test]
    fn excluded_temp_paths_are_not_staged() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut conn = open_seeded_conn();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(dir.path()), || {
            for name in ["note.md~", "note.md.tmp", ".#note.md", "4913"] {
                let p = dir.path().join(name);
                std::fs::write(&p, b"scratch").unwrap();
                enqueue_vault_event(
                    &mut conn,
                    notify::EventKind::Create(notify::event::CreateKind::File),
                    &p,
                    None,
                )
                .unwrap();
            }
        });

        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "editor temp files must never be staged");
        let _ = dir.path();
    }

    #[test]
    fn remove_event_deletes_even_excluded_named_rows() {
        // A row staged for a temp-named file by pre-filter code (or another
        // tool) must still be reconcilable: when the scratch file's Remove event
        // arrives, the exclusion check must not swallow the delete. Deleting
        // is always safe regardless of naming; exclusion only gates staging.
        let dir = tempfile::TempDir::new().unwrap();
        // Seed with the CANONICAL path: enqueue_vault_event canonicalizes the
        // event path (macOS /var -> /private/var), and the seeded row must use
        // the same spelling for the DELETE to match.
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let mut conn = open_seeded_conn();
        let p = base.join("note.md~");
        std::fs::write(&p, b"scratch").unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) \
             VALUES (?1, 'h', 'user_doc', 'pending')",
            rusqlite::params![p.to_string_lossy().as_ref()],
        )
        .unwrap();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(dir.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Remove(notify::event::RemoveKind::File),
                &p,
                None,
            )
            .expect("Remove for an excluded-named path must still delete");
        });

        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "legacy ghost rows must be deletable via Remove");
        let _ = dir.path();
    }

    #[test]
    fn ordinary_markdown_is_still_staged() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut conn = open_seeded_conn();
        let p = dir.path().join("real-note.md");
        std::fs::write(&p, b"# real").unwrap();
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        temp_env::with_var("CURATED_VAULT_ROOT", Some(dir.path()), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Create(notify::event::CreateKind::File),
                &p,
                None,
            )
            .unwrap();
        });

        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "the filter must not swallow real content");
        let _ = dir.path();
    }

    #[test]
    fn vanished_file_is_treated_as_a_delete() {
        let dir = tempfile::TempDir::new().unwrap();
        // TempDir paths come back through /var, a symlink to /private/var.
        // Canonicalize the root so the containment check matches the
        // canonical path of a LIVE file; for the vanished file canonicalize
        // falls back to the non-canonical absolute path, and a /var root
        // would then reject it as out-of-vault before the read is attempted.
        let vault_root = dir.path().canonicalize().unwrap();
        let mut conn = open_seeded_conn();
        // Build the path under the canonicalized root: once the file is gone
        // canonicalize() falls back to the raw absolute path, and that must
        // still pass the containment check for the read (and thus the
        // NotFound branch) to be reached at all.
        let p = vault_root.join("racy.md");
        let _env = VAULT_ENV_LOCK.lock().unwrap();

        // Stage it while it exists.
        std::fs::write(&p, b"# here").unwrap();
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&vault_root), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Create(notify::event::CreateKind::File),
                &p,
                None,
            )
            .unwrap();
        });
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);

        // Now it disappears, and a Modify event arrives for the dead path.
        std::fs::remove_file(&p).unwrap();
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&vault_root), || {
            enqueue_vault_event(
                &mut conn,
                notify::EventKind::Modify(notify::event::ModifyKind::Data(
                    notify::event::DataChange::Content,
                )),
                &p,
                None,
            )
            .expect("a vanished file is a delete, not an error");
        });

        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "the row must not outlive the file");
        let _ = dir.path();
    }

    // ---- .brain exclusion gate (spec D1-D4) ----------------------------

    /// Write `body` at `root/rel`, creating parents. Returns the abs path.
    fn write_at(root: &std::path::Path, rel: &str, body: &[u8]) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    }

    fn staged_paths(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT path FROM documents ORDER BY path")
            .unwrap();
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    fn modify() -> notify::EventKind {
        notify::EventKind::Modify(notify::event::ModifyKind::Any)
    }

    #[test]
    fn gate_rejects_brain_paths_and_stages_lookalikes() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();

        let excluded = vec![
            write_at(&root, ".brain/errors.md", b"x"),
            write_at(&root, "nested/.brain/x.md", b"x"),
        ];
        let controls = [
            write_at(&root, "notes.md", b"a"),
            write_at(&root, "brain/x.md", b"b"),
            write_at(&root, "my.brain.notes/x.md", b"c"),
            write_at(&root, ".brainish/x.md", b"d"),
        ];

        let mut conn = open_seeded_conn();
        for p in excluded.iter().chain(controls.iter()) {
            enqueue_vault_event(&mut conn, modify(), p, Some(&root)).unwrap();
        }

        let staged = staged_paths(&conn);
        assert_eq!(
            staged.len(),
            controls.len(),
            "expected only control paths staged, got {staged:?}"
        );
        for p in &excluded {
            let name = p.to_string_lossy();
            assert!(
                !staged.iter().any(|s| s.contains(".brain/")),
                "{name} was staged: {staged:?}"
            );
        }
        assert!(staged.iter().any(|s| s.ends_with("brain/x.md")));
        assert!(staged.iter().any(|s| s.ends_with("my.brain.notes/x.md")));
        assert!(staged.iter().any(|s| s.ends_with(".brainish/x.md")));
    }

    /// Spec D1 / test "excluded-name vault root": a vault under an
    /// EXCLUDED_DIRS-named ancestor must still live-sync. Without
    /// relativization this test fails, which is the point.
    #[test]
    fn gate_does_not_reject_vault_under_excluded_ancestor() {
        for ancestor in ["build", "target"] {
            let tmp = tempfile::TempDir::new().unwrap();
            let root = tmp.path().join(ancestor).join("wiki");
            std::fs::create_dir_all(&root).unwrap();
            let note = write_at(&root, "notes.md", b"a");

            let mut conn = open_seeded_conn();
            enqueue_vault_event(&mut conn, modify(), &note, Some(&root)).unwrap();

            assert_eq!(
                staged_paths(&conn).len(),
                1,
                "vault under /{ancestor}/ lost live-sync"
            );
        }
    }

    /// Spec D2: canonicalize STRIPS `.brain` when the dir is symlinked out.
    /// Matching the canonical path would let the bug recur for that subtree.
    #[cfg(unix)]
    #[test]
    fn gate_rejects_symlinked_out_brain_dir() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(root.join("nested")).unwrap();
        let real = tmp.path().join("elsewhere-no-brain-in-name");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("x.md"), b"x").unwrap();
        std::os::unix::fs::symlink(&real, root.join("nested").join(".brain")).unwrap();

        let mut conn = open_seeded_conn();
        let virtual_path = root.join("nested").join(".brain").join("x.md");
        enqueue_vault_event(&mut conn, modify(), &virtual_path, Some(&root)).unwrap();

        assert!(
            staged_paths(&conn).is_empty(),
            "symlinked-out .brain leaked through the gate"
        );
    }

    /// Spec D2: canonicalize INJECTS `.brain` for a trusted link whose
    /// target lives under one. The gate must not reject it.
    ///
    /// Per spec D2a the stored path is the EXTERNAL CANONICAL path, not
    /// `documents/specs/x.md`. This asserts the gate's verdict AND pins
    /// that pre-existing divergence so it stays visible.
    #[cfg(unix)]
    #[test]
    fn gate_allows_trusted_link_into_brain_target() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(root.join("documents")).unwrap();
        let target = tmp.path().join("ext").join(".brain").join("specs-target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("x.md"), b"content").unwrap();
        std::os::unix::fs::symlink(&target, root.join("documents").join("specs")).unwrap();

        let mut conn = open_seeded_conn();
        let virtual_path = root.join("documents").join("specs").join("x.md");
        enqueue_vault_event(&mut conn, modify(), &virtual_path, Some(&root)).unwrap();

        let staged = staged_paths(&conn);
        assert_eq!(
            staged.len(),
            1,
            "trusted link into .brain was gated: {staged:?}"
        );
        // Issue #204: the watcher now stores the VIRTUAL path, matching
        // the walker's space (reconcile.rs:74-77 documents the column as
        // virtual). Pre-fix this asserted the CANONICAL path, which kept
        // the divergence visible per the old D2a "out of scope" framing.
        // The canonical form MUST NOT appear here — that would re-create
        // the phantom row whose reconcile-pass delete D2a warned about.
        let canonical_target = std::fs::canonicalize(target.join("x.md")).unwrap();
        assert_eq!(
            staged[0],
            virtual_path.to_string_lossy(),
            "watcher must stage the virtual path the walker and reconcile use"
        );
        assert_ne!(
            staged[0],
            canonical_target.to_string_lossy(),
            "the external canonical target must not be the staged form (issue #204)"
        );
    }

    /// Spec D3: no resolvable root -> gate skipped, behavior unchanged.
    #[test]
    fn gate_skipped_when_vault_root_unresolvable() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let p = write_at(&root, ".brain/errors.md", b"x");

        // NOTE: CURATED_VAULT_ROOT must be unset for this test, but tests
        // run in threads sharing one process env — `enqueue_out_of_vault_*`
        // SETS it via `temp_env`, so leaving it unset here races (the exact
        // intermittent-failure class documented at queue.rs:187-194). Pin
        // it to None: that both takes the `temp_env` lock and forces the
        // env var unset for the duration, deterministically.
        let _env = VAULT_ENV_LOCK.lock().unwrap();
        temp_env::with_var("CURATED_VAULT_ROOT", None::<&str>, || {
            let mut conn = open_seeded_conn();
            enqueue_vault_event(&mut conn, modify(), &p, None).unwrap();

            assert_eq!(
                staged_paths(&conn).len(),
                1,
                "gate must be skipped, not fail-closed, without a vault root"
            );
        });
    }

    /// Spec D2b: a path under no form of the root stages (fail-open).
    #[test]
    fn gate_fails_open_for_unrelativizable_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let outside = tmp.path().join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        let p = write_at(&outside, ".brain/x.md", b"x");

        let mut conn = open_seeded_conn();
        // Root passed explicitly, but the path is outside it. The existing
        // containment guard is what rejects out-of-vault paths; the GATE
        // itself must fail open rather than fail closed.
        enqueue_vault_event(&mut conn, modify(), &p, Some(&outside)).unwrap();
        assert_eq!(
            staged_paths(&conn).len(),
            0,
            "control: .brain under its own root is gated"
        );

        let mut conn2 = open_seeded_conn();
        enqueue_vault_event(&mut conn2, modify(), &p, Some(&root)).unwrap();
        // Containment guard rejects it (path is outside `root`), so nothing
        // stages -- but it must be the CONTAINMENT guard doing so, not a
        // fail-closed gate. Assert no panic / no error, which is the
        // contract D2b protects.
        assert!(staged_paths(&conn2).is_empty());
    }

    /// Deletes stay ungated: a pre-staged .brain row must still reconcile.
    #[test]
    fn remove_event_still_deletes_pre_staged_brain_row() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let p = write_at(&root, ".brain/errors.log", b"x");
        // Issue #204: the seed row must use the VIRTUAL path (`abs(p)`),
        // matching the form the watcher now stores. Pre-fix the watcher
        // stored `canonical`, which on macOS (/var → /private/var) diverges
        // from `p` and the DELETE no-ops.
        let abs = std::path::absolute(&p).unwrap();

        let mut conn = open_seeded_conn();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) \
             VALUES (?1, 'deadbeef', 'user_doc', 'pending')",
            rusqlite::params![abs.to_string_lossy()],
        )
        .unwrap();
        assert_eq!(staged_paths(&conn).len(), 1);

        enqueue_vault_event(
            &mut conn,
            notify::EventKind::Remove(notify::event::RemoveKind::Any),
            &p,
            Some(&root),
        )
        .unwrap();

        assert!(
            staged_paths(&conn).is_empty(),
            "Remove must run BEFORE the gate so old rows can reconcile"
        );
    }

    // ---- issue #203: extension gate ------------------------------------

    /// Spec tests 1, 3, 4, 5: non-ingestable files never stage; an
    /// ingestable sibling in the same vault still does.
    #[test]
    fn extension_gate_rejects_non_ingestable_and_stages_control() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();

        let mut conn = open_seeded_conn();
        for rel in ["app.log", "SHOUT.LOG", "Makefile", "photo.png"] {
            let p = write_at(&root, rel, b"x");
            enqueue_vault_event(&mut conn, modify(), &p, Some(&root)).unwrap();
        }
        assert!(
            staged_paths(&conn).is_empty(),
            "non-ingestable extensions (incl. uppercase and extensionless) \
             must not stage: {:?}",
            staged_paths(&conn)
        );

        let md = write_at(&root, "note.md", b"y");
        enqueue_vault_event(&mut conn, modify(), &md, Some(&root)).unwrap();
        let abs = std::path::absolute(&md).unwrap();
        assert_eq!(
            staged_paths(&conn),
            vec![abs.to_string_lossy().into_owned()]
        );
    }

    /// Spec test 2: a row staged before the gate existed is still healed
    /// by its Remove event.
    #[test]
    fn extension_gate_does_not_block_remove_of_pre_gate_row() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let p = write_at(&root, "app.log", b"x");
        let abs = std::path::absolute(&p).unwrap();

        let mut conn = open_seeded_conn();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) \
             VALUES (?1, 'deadbeef', 'user_doc', 'pending')",
            rusqlite::params![abs.to_string_lossy()],
        )
        .unwrap();

        enqueue_vault_event(
            &mut conn,
            notify::EventKind::Remove(notify::event::RemoveKind::Any),
            &p,
            Some(&root),
        )
        .unwrap();
        assert!(
            staged_paths(&conn).is_empty(),
            "Remove must reconcile the row"
        );
    }

    /// Spec test 6: the gate does not depend on vault-root resolution
    /// (`ct watch` passes `None`; the desktop never sets the env var).
    #[test]
    fn extension_gate_active_without_vault_root() {
        let tmp = tempfile::TempDir::new().unwrap();
        let p = write_at(tmp.path(), "app.log", b"x");

        let _env = VAULT_ENV_LOCK.lock().unwrap();
        temp_env::with_var("CURATED_VAULT_ROOT", None::<&str>, || {
            let mut conn = open_seeded_conn();
            enqueue_vault_event(&mut conn, modify(), &p, None).unwrap();
            assert!(staged_paths(&conn).is_empty());
        });
    }

    /// Spec test 7: the gate runs before `std::fs::read`. Without it, the
    /// read's NotFound arm would DELETE this seeded row; with it, the event
    /// returns before any I/O and the row is untouched.
    #[test]
    fn extension_gate_precedes_file_read() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let p = root.join("gone.log"); // never written to disk
        let abs = std::path::absolute(&p).unwrap();

        let mut conn = open_seeded_conn();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) \
             VALUES (?1, 'deadbeef', 'user_doc', 'pending')",
            rusqlite::params![abs.to_string_lossy()],
        )
        .unwrap();

        enqueue_vault_event(&mut conn, modify(), &p, Some(&root)).unwrap();
        assert_eq!(
            staged_paths(&conn),
            vec![abs.to_string_lossy().into_owned()],
            "gate must return before the NotFound delete arm"
        );
    }

    // ---- issue #211: deletion provenance -------------------------------

    /// Spec test 10, Remove branch.
    #[test]
    fn remove_event_records_deleted_source_for_pending_proposal() {
        use crate::db::proposals::test_support::{deleted_source_rows, seed_pending_proposal};
        use crate::db::proposals::ProposalSourceRole::Trigger;

        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        let p = write_at(&root, "cited.md", b"cited");
        let path_str = std::path::absolute(&p)
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let mut conn = open_seeded_conn();
        let doc_id = upsert_document(&conn, &path_str, "h-cited").unwrap();
        seed_pending_proposal(&conn, "prop-remove", &[(doc_id, Trigger)]);

        enqueue_vault_event(
            &mut conn,
            notify::EventKind::Remove(notify::event::RemoveKind::Any),
            &p,
            Some(&root),
        )
        .unwrap();

        assert!(staged_paths(&conn).is_empty(), "Remove must delete the row");
        assert_eq!(
            deleted_source_rows(&conn, "prop-remove"),
            vec![(path_str, "h-cited".into(), "trigger".into())]
        );
    }

    /// Spec test 10, NotFound branch (a Modify for a file that vanished).
    #[test]
    fn vanished_file_records_deleted_source_for_pending_proposal() {
        use crate::db::proposals::test_support::{deleted_source_rows, seed_pending_proposal};
        use crate::db::proposals::ProposalSourceRole::Trigger;

        let dir = tempfile::TempDir::new().unwrap();
        // Canonicalized for the same reason as `vanished_file_is_treated_as_a_delete`.
        let root = dir.path().canonicalize().unwrap();
        let p = write_at(&root, "racy.md", b"# racy");

        let mut conn = open_seeded_conn();
        enqueue_vault_event(&mut conn, modify(), &p, Some(&root)).unwrap();
        let path_str = staged_paths(&conn).pop().expect("staged while present");
        let doc_id: i64 = conn
            .query_row(
                "SELECT id FROM documents WHERE path = ?1",
                [&path_str],
                |r| r.get(0),
            )
            .unwrap();
        seed_pending_proposal(&conn, "prop-vanished", &[(doc_id, Trigger)]);

        std::fs::remove_file(&p).unwrap();
        enqueue_vault_event(&mut conn, modify(), &p, Some(&root)).unwrap();

        assert!(
            staged_paths(&conn).is_empty(),
            "the row must not outlive the file"
        );
        assert_eq!(deleted_source_rows(&conn, "prop-vanished").len(), 1);
    }
}

// ---------------------------------------------------------------------------
// Confirmation queue tests (user-confirmation-queue plan Task 4; spec rev 4.1
// §3.2). The queue is a QUERY over llm_wiki_entries, not a table: live entries
// whose provenance is not human-tier, minus deny-suppressed rows.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod signature_list_tests {
    use super::{
        confirm_fact_at, run_signatures_read, signature_list, signature_list_with_config,
        SignatureRow,
    };
    use crate::chunker::{Chunk, ChunkStrategyTag};
    use crate::db::connection::{open_app_db, open_in_memory};
    use crate::db::contradiction_read::ReadError;
    use crate::db::proposals::{
        insert_proposal, NewProposal, NewProposalItem, NewProposalSource, ProposalKind,
        ProposalSourceRole, StoredEvidenceChunk,
    };
    use crate::db::queries::{insert_chunk, upsert_document};
    use crate::librarian::precedence::{judge, load_target_snapshot, Candidate, Detector, Verdict};
    use rusqlite::{params, Connection};

    /// One fact whose evidence is the deposit at `doc`, written by `model`.
    fn seed_correction(conn: &Connection, id: &str, model: &str, doc: &str, attributed: bool) {
        conn.execute(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, source_type, okf_type, created_at, updated_at)
             VALUES (?1, 'ent', ?1, 'new body', 'librarian_inferred', 'decision', 1, 1)",
            [id],
        )
        .unwrap();
        let proposal = format!("prop_{id}");
        seed_proposal(
            conn,
            &proposal,
            model,
            "approved",
            "retire/x: r",
            doc,
            attributed,
        );
        crate::db::commit::insert_librarian_evidence(
            conn,
            id,
            &proposal,
            &serde_json::json!({ "proposal_id": proposal, "evidence": [] }).to_string(),
            false,
            1,
        )
        .unwrap();
    }

    fn seed_proposal(
        conn: &Connection,
        id: &str,
        model: &str,
        status: &str,
        reasoning: &str,
        doc: &str,
        attributed: bool,
    ) {
        let doc_id = crate::db::queries::upsert_document(conn, doc, "h").unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, status, reasoning, created_at)
             VALUES (?1, 'update_entity', ?2, ?3, ?4, 1)",
            params![id, model, status, reasoning],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES (?1, ?2, 'trigger')",
            params![id, doc_id],
        )
        .unwrap();
        if attributed {
            conn.execute(
                "INSERT INTO deposit_attribution
                    (document_path, speaker, kind, source, deposited_at)
                 VALUES (?1, 'kurt', 'verbatim', 'discord:1', 'now')",
                [doc],
            )
            .unwrap();
        }
    }

    fn fact_ids(rows: &[SignatureRow]) -> Vec<&str> {
        rows.iter().filter_map(|r| r.fact_id.as_deref()).collect()
    }

    #[test]
    fn signature_list_holds_attributed_corrections() {
        let conn = open_in_memory().unwrap();
        seed_correction(&conn, "fact_mine", "precedence-rules", "/v/a.md", true);
        seed_correction(&conn, "fact_anon", "precedence-rules", "/v/b.md", false);
        seed_correction(&conn, "fact_note", "some-model", "/v/c.md", true);
        // A routed correction: pending, against a human-tier fact.
        conn.execute(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, source_type, created_at, updated_at)
             VALUES ('fact_h', 'ent', 'Port', 'old', 'user_confirmed', 1, 1)",
            [],
        )
        .unwrap();
        seed_proposal(
            &conn,
            "prop_routed",
            "precedence-rules",
            "pending",
            "route/human_target: r",
            "/v/d.md",
            true,
        );
        conn.execute(
            "INSERT INTO curated_proposal_items (id, proposal_id, item_type, target_id, payload)
             VALUES ('item_r', 'prop_routed', 'fact_update', 'fact_h', '{\"body\":\"9090\"}')",
            [],
        )
        .unwrap();

        let got = signature_list(&conn).unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(fact_ids(&got), ["fact_mine"]);
        assert_eq!(got[0].attributed_speaker.as_deref(), Some("kurt"));
        let routed = &got[1];
        assert_eq!(routed.proposal_id.as_deref(), Some("prop_routed"));
        assert_eq!(routed.item_ids, ["item_r"]);
        assert_eq!(
            (routed.title.as_str(), routed.body.as_str()),
            ("Port", "9090")
        );

        // Owner ruling on PR #441 (2026-12-04, Q3 = No): a CLI
        // `ct proposals review` approval is NOT a confirmation — the
        // correction stays listed until the person signs it in the app.
        conn.execute(
            "UPDATE curated_proposals SET reviewed_by = ?1 WHERE id = 'prop_fact_mine'",
            [crate::db::proposals_review::os_account().unwrap_or_else(|| "cli-operator".into())],
        )
        .unwrap();
        assert_eq!(
            fact_ids(&signature_list(&conn).unwrap()),
            ["fact_mine"],
            "a CLI review approval must not clear the signing list"
        );
    }

    /// CLI-then-app signing round trip (PR #441 owner-approved edge case 1):
    /// a REAL CLI approval (`review_approve`, agent tier,
    /// `reviewed_by = os_account()`) leaves the correction listed, and the
    /// app's sign path (`confirm_fact_at` — what the "Your corrections"
    /// Sign/Confirm button calls) then succeeds cleanly on that fact: no
    /// "already resolved" guard trips on the approved proposal row, the
    /// stamp is `user_confirmed`, and the row leaves the list.
    #[test]
    fn cli_reviewed_correction_stays_listed_until_app_signs() {
        let mut conn = open_in_memory().unwrap();
        let vault = tempfile::TempDir::new().unwrap();
        // Pending supersession proposal: precedence model, attributed
        // deposit, one anchored fact_add item (real evidence chunk so the
        // committed fact is anchored, per commit.rs Phase 2).
        let doc_id = upsert_document(&conn, "/v/cli-round-trip.md", "h").unwrap();
        let chunk = Chunk {
            text: "evidence".into(),
            start_line: 1,
            end_line: 2,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        let chunk_id = insert_chunk(&conn, doc_id, &chunk, 0, "tier_fact", "").unwrap();
        conn.execute(
            "INSERT INTO deposit_attribution
                (document_path, speaker, kind, source, deposited_at)
             VALUES ('/v/cli-round-trip.md', 'kurt', 'verbatim', 'discord:1', 'now')",
            [],
        )
        .unwrap();
        insert_proposal(
            &conn,
            &NewProposal {
                id: "prop_cli_rt".into(),
                kind: ProposalKind::NewEntity,
                entity_id: None,
                proposed_name: Some("Cli round trip".into()),
                proposed_type: Some("project".into()),
                reasoning: Some("retire/x: r".into()),
                model: crate::librarian::supersession::PRECEDENCE_MODEL.to_string(),
            },
            &[NewProposalItem {
                id: "item_cli_rt".into(),
                item_type: "fact_add".into(),
                target_id: None,
                payload: serde_json::json!({
                    "body": "new body",
                    "tags": [],
                    "confidence": "inferred"
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "evidence".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            }],
            &[NewProposalSource {
                doc_id,
                role: ProposalSourceRole::Trigger,
            }],
        )
        .unwrap();

        // review_approve reads `wiki.deposit_default_tier` from the resolved
        // config on disk, so the brain path must be redirected away from the
        // live ~/.brain (issue #178) — same guard as the review-shim tests.
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(vault.path().to_str().unwrap())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                // The real CLI decision path (agent tier, human_surface:
                // false), reviewed_by = the OS account.
                let reviewer = crate::db::proposals_review::os_account()
                    .unwrap_or_else(|| "cli-operator".into());
                let out = crate::db::proposals_review::review_approve(
                    &mut conn,
                    "prop_cli_rt",
                    &reviewer,
                )
                .unwrap();
                assert_eq!(out.status, "approved", "{out:?}");
            },
        );

        let fact_id: String = conn
            .query_row(
                "SELECT entry_id FROM librarian_evidence WHERE proposal_id = 'prop_cli_rt' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Q3 = No: the CLI approval did NOT clear the signing list.
        let listed = signature_list(&conn).unwrap();
        assert_eq!(fact_ids(&listed), [fact_id.as_str()], "{listed:?}");

        // The person signs in the app: clean success — the resolved proposal
        // row does not block the fact-level confirm — human stamp, row leaves.
        confirm_fact_at(&conn, vault.path(), &fact_id).unwrap();
        assert!(signature_list(&conn).unwrap().is_empty());
        let source_type: String = conn
            .query_row(
                "SELECT source_type FROM llm_wiki_entries WHERE id = ?1",
                [&fact_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(source_type, "user_confirmed");
    }

    /// PR #441 review BLOCKER (T1.5 rung 2): a CLI REJECT of a routed
    /// correction must refuse. Routed rows (the fixed rules' proposals
    /// against human-tier facts) sit in `signature_list` while PENDING —
    /// resolving one to `rejected` off-app would silence the person's
    /// most sensitive review surface with no un-reject path. Approves were
    /// already refused by the #346 W2 guard; rejects now refuse too, and
    /// the row stays listed.
    #[test]
    fn cli_reject_of_routed_correction_refuses_and_row_stays_listed() {
        let mut conn = open_in_memory().unwrap();
        // Routed pending proposal against a human-tier fact (the W4 shape:
        // exactly one fact_update item, model = precedence, route/% reasoning).
        conn.execute(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, source_type, created_at, updated_at)
             VALUES ('fact_h_routed', 'ent', 'Port', 'old', 'user_confirmed', 1, 1)",
            [],
        )
        .unwrap();
        seed_proposal(
            &conn,
            "prop_routed_reject",
            "precedence-rules",
            "pending",
            "route/human_target: r",
            "/v/routed.md",
            true,
        );
        conn.execute(
            "INSERT INTO curated_proposal_items (id, proposal_id, item_type, target_id, payload)
             VALUES ('item_routed_reject', 'prop_routed_reject', 'fact_update', 'fact_h_routed',
                     '{\"body\":\"9090\"}')",
            [],
        )
        .unwrap();
        assert_eq!(
            fact_ids(&signature_list(&conn).unwrap()),
            [] as [&str; 0],
            "routed rows surface with proposal_id, not fact_id — sanity check via routed ids"
        );
        let routed_before = signature_list(&conn).unwrap();
        assert_eq!(routed_before.len(), 1, "{routed_before:?}");

        let brain_dir = tempfile::TempDir::new().unwrap();
        temp_env::with_vars(
            [
                (
                    "CURATED_BRAIN_DIR",
                    Some(brain_dir.path().to_str().unwrap()),
                ),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let err = crate::db::proposals_review::review_reject(
                    &mut conn,
                    "prop_routed_reject",
                    "cli-operator",
                    "test reject",
                )
                .expect_err("an off-app REJECT of a routed correction must refuse");
                assert!(
                    format!("{err:#}").contains("desktop app"),
                    "refusal names the app-only surface: {err:#}"
                );
            },
        );

        // The proposal stays pending and the row STAYS LISTED.
        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposals WHERE id = 'prop_routed_reject'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "pending", "no off-app decision may be recorded");
        let listed = signature_list(&conn).unwrap();
        assert_eq!(
            listed.len(),
            1,
            "the routed row must stay listed: {listed:?}"
        );
        assert_eq!(listed[0].proposal_id.as_deref(), Some("prop_routed_reject"));

        // PR #441 T3-tail item 2: the queue must flag the routed row for the
        // card hint (SELECT column indices moved when model/reasoning were
        // added — a mis-index would silently read false while the resolver
        // guard still refuses, hiding the bug).
        seed_proposal(
            &conn,
            "prop_plain_pending",
            "some-model",
            "pending",
            "plain reasoning",
            "/v/plain.md",
            true,
        );
        let queue =
            crate::db::proposals_review::pending_review_queue(&conn, "pending", 10).unwrap();
        let routed_row = queue
            .iter()
            .find(|q| q.proposal_id == "prop_routed_reject")
            .expect("routed row pending in the review queue");
        assert!(routed_row.routed, "routed row must be flagged routed");
        let plain_row = queue
            .iter()
            .find(|q| q.proposal_id == "prop_plain_pending")
            .expect("plain row pending in the review queue");
        assert!(!plain_row.routed, "plain row must NOT be flagged routed");
    }

    /// PR #441 T3 review item 1: the item-less ROUTED early guard. A routed
    /// proposal with NO items (legacy shape; routed rows are written by the
    /// fixed rules and always carry exactly one fact_update item — W4) also
    /// refuses off-app rejection via the item-less early path in
    /// `review_reject_with`. Documented residual (spec §7.6 item 6): such a
    /// row, if it ever existed, would stay pending forever — it cannot be
    /// signed anywhere (the resolver bails on empty items; the routed
    /// `signature_list` JOIN skips item-less rows) — and the guard keeps
    /// the human checkpoint rather than letting a CLI silently clear it.
    #[test]
    fn itemless_routed_reject_refuses_and_row_stays_pending() {
        let mut conn = open_in_memory().unwrap();
        // Routed pending proposal with NO curated_proposal_items row.
        seed_proposal(
            &conn,
            "prop_routed_itemless",
            "precedence-rules",
            "pending",
            "route/human_target: r",
            "/v/routed.md",
            true,
        );

        let brain_dir = tempfile::TempDir::new().unwrap();
        temp_env::with_vars(
            [
                (
                    "CURATED_BRAIN_DIR",
                    Some(brain_dir.path().to_str().unwrap()),
                ),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let err = crate::db::proposals_review::review_reject(
                    &mut conn,
                    "prop_routed_itemless",
                    "cli-operator",
                    "test reject",
                )
                .expect_err("an off-app REJECT of an item-less routed correction must refuse");
                assert!(
                    format!("{err:#}").contains("desktop app"),
                    "refusal names the app-only surface: {err:#}"
                );
            },
        );

        // The row stays pending — nothing may clear it off-app.
        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposals WHERE id = 'prop_routed_itemless'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "pending", "no off-app decision may be recorded");
    }

    #[test]
    fn signed_correction_leaves_list_and_resists_agent_supersession() {
        let conn = open_in_memory().unwrap();
        let vault = tempfile::TempDir::new().unwrap();
        seed_correction(&conn, "fact_mine", "precedence-rules", "/v/a.md", true);
        assert_eq!(fact_ids(&signature_list(&conn).unwrap()), ["fact_mine"]);

        confirm_fact_at(&conn, vault.path(), "fact_mine").unwrap();

        assert!(signature_list(&conn).unwrap().is_empty());
        let snapshot = load_target_snapshot(&conn, "fact_mine").unwrap().unwrap();
        assert_eq!(snapshot.source_type.as_deref(), Some("user_confirmed"));
        let verdict = judge(
            &Candidate {
                detector: Detector::SupersessionDeposit,
                target_id: "fact_mine".into(),
                incoming_title: "t".into(),
                incoming_body: "later body".into(),
                incoming_date_ms: i64::MAX,
                incoming_human: false,
                declared_whole: true,
                source_path: "/v/z.md".into(),
            },
            Some(&snapshot),
        )
        .verdict;
        assert_eq!(verdict, Verdict::Route);
    }

    fn with_file_brain(config: &str, f: impl FnOnce(&Connection)) {
        let brain = tempfile::TempDir::new().unwrap();
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None),
            ],
            || f(&open_app_db(&brain.path().join("brain.db"), None).unwrap()),
        );
    }

    #[test]
    fn signature_list_empty_when_confirmations_disabled() {
        with_file_brain(r#"{"confirmations":{"enabled":false}}"#, |conn| {
            seed_correction(conn, "fact_mine", "precedence-rules", "/v/a.md", true);
            assert!(signature_list(conn).unwrap().is_empty());
        });
    }

    /// W6.2 item 2: flag mode adds automatic retirers of a listed kind.
    #[test]
    fn signature_list_flag_mode_adds_automatic_retirers_of_listed_kinds() {
        let config = r#"{"contradiction":{"mode":"flag_unsigned","signature_kinds":["decision"]}}"#;
        with_file_brain(config, |conn| {
            seed_correction(conn, "fact_auto", "some-model", "/v/a.md", false);
            seed_correction(conn, "fact_other_kind", "some-model", "/v/b.md", false);
            seed_correction(conn, "fact_person", "some-model", "/v/c.md", false);
            conn.execute(
                "UPDATE llm_wiki_entries SET okf_type = 'lesson' WHERE id = 'fact_other_kind'",
                [],
            )
            .unwrap();
            for (n, (incoming, reason)) in [
                ("fact_auto", "newer_replaces_older"),
                ("fact_other_kind", "newer_replaces_older"),
                ("fact_person", "person"),
            ]
            .iter()
            .enumerate()
            {
                conn.execute(
                    "INSERT INTO contradiction_log
                        (id, created_at, verdict, reason, detector, target_id, incoming_id)
                     VALUES (?1, 1, 'retire', ?2, 'synthesis', 'fact_old', ?3)",
                    params![format!("clog_{n}"), reason, incoming],
                )
                .unwrap();
            }
            assert_eq!(fact_ids(&signature_list(conn).unwrap()), ["fact_auto"]);
            // A kind that does not read as text is skipped, not fatal.
            conn.execute(
                "UPDATE llm_wiki_entries SET okf_type = x'00' WHERE id = 'fact_other_kind'",
                [],
            )
            .unwrap();
            assert_eq!(fact_ids(&signature_list(conn).unwrap()), ["fact_auto"]);
        });
    }

    /// A routed correction against `fact_t` (not `user_stated`, so no
    /// forgotten carve-out applies).
    fn seed_routed(conn: &Connection) {
        conn.execute(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, source_type, created_at, updated_at)
             VALUES ('fact_t', 'ent', 'Port', 'old', 'user_confirmed', 1, 1)",
            [],
        )
        .unwrap();
        seed_proposal(
            conn,
            "prop_r",
            "precedence-rules",
            "pending",
            "route/human_target: r",
            "/v/r.md",
            true,
        );
        conn.execute(
            "INSERT INTO curated_proposal_items (id, proposal_id, item_type, target_id, payload)
             VALUES ('item_r', 'prop_r', 'fact_update', 'fact_t', '{\"body\":\"9090\"}')",
            [],
        )
        .unwrap();
    }

    /// The not-live exclusion hides the row and leaves the proposal alone.
    fn assert_excluded_and_proposal_pending(conn: &Connection) {
        let got = signature_list(conn).expect("the list must not error");
        assert!(got.is_empty(), "{got:?}");
        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposals WHERE id = 'prop_r'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "pending");
    }

    #[test]
    fn routed_soft_deleted_target_is_excluded() {
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 5 WHERE id = 'fact_t'",
            [],
        )
        .unwrap();
        assert_excluded_and_proposal_pending(&conn);
    }

    #[test]
    fn routed_hard_deleted_target_is_excluded_without_error() {
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        conn.execute("DELETE FROM llm_wiki_entries WHERE id = 'fact_t'", [])
            .unwrap();
        assert_excluded_and_proposal_pending(&conn);
    }

    #[test]
    fn routed_forgotten_target_stays_listed_with_title() {
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        // `user_confirmed` is not carved out; only `user_stated` is.
        conn.execute(
            "INSERT INTO llm_wiki_events
                (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev_f', 'ent', 'forgotten', 'f', 'fact_t', 0, 5)",
            [],
        )
        .unwrap();
        // The fixture really is in the forgotten state.
        let arm = crate::wisdom_match::entry_not_forgotten_arm(&conn).unwrap();
        let visible: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM llm_wiki_entries e WHERE e.id = 'fact_t'{arm}"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(visible, 0);
        let got = signature_list(&conn).unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].title, "Port");
    }

    #[test]
    fn routed_in_effect_superseded_target_is_excluded() {
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        // An in-effect supersession: superseded_by set, superseded_at in the
        // past. Signing such a target fails ("already replaced",
        // commit.rs:2328-2334), so the row is excluded (owner ruling ②
        // extension, PR #443 code review).
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = 'fact_new', superseded_at = 5
              WHERE id = 'fact_t'",
            [],
        )
        .unwrap();
        assert_excluded_and_proposal_pending(&conn);
    }

    #[test]
    fn routed_scheduled_supersession_keeps_row_listed_with_title() {
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        // A supersession scheduled for later is not yet in effect: the row
        // stays listed and signable, with its title.
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = 'fact_new', superseded_at = ?1
              WHERE id = 'fact_t'",
            params![crate::db::commit::ms_now() + 86_400_000],
        )
        .unwrap();
        let got = signature_list(&conn).unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].title, "Port");
    }

    #[test]
    fn routed_future_supersession_does_not_leak_other_proposals() {
        // Regression for the unparenthesized-OR bug (code ladder Opus r1 B1):
        // a stray OR arm must not list proposals that fail the status/model/
        // routed filters just because their target has a future supersession.
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        // prop_r becomes NON-pending, and its target gets a FUTURE
        // supersession. Only prop_r exists, so the correct result is empty —
        // the buggy OR arm would have listed it anyway.
        conn.execute(
            "UPDATE curated_proposals SET status = 'approved' WHERE id = 'prop_r'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = 'fact_new', superseded_at = ?1
              WHERE id = 'fact_t'",
            params![crate::db::commit::ms_now() + 86_400_000],
        )
        .unwrap();
        let got = signature_list(&conn).expect("the list must not error");
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn routed_live_target_is_listed_with_title() {
        let conn = open_in_memory().unwrap();
        seed_routed(&conn);
        let got = signature_list(&conn).unwrap();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].proposal_id.as_deref(), Some("prop_r"));
        assert_eq!(got[0].title, "Port");
    }

    /// A brain that predates `contradiction_log`, under `config`.
    fn with_old_brain(config: &str, f: impl FnOnce(&Connection)) {
        with_file_brain(config, |conn| {
            seed_correction(conn, "fact_mine", "precedence-rules", "/v/a.md", true);
            conn.execute_batch("DROP TABLE contradiction_log").unwrap();
            f(conn)
        });
    }

    #[test]
    fn signatures_read_gate_wins_over_the_probe() {
        let config = r#"{"confirmations":{"enabled":false},
                         "contradiction":{"mode":"flag_unsigned"}}"#;
        with_old_brain(config, |conn| {
            assert!(run_signatures_read(conn).unwrap().is_empty());
        });
    }

    #[test]
    fn signatures_read_is_empty_when_confirmations_disabled() {
        with_file_brain(r#"{"confirmations":{"enabled":false}}"#, |conn| {
            seed_correction(conn, "fact_mine", "precedence-rules", "/v/a.md", true);
            assert!(run_signatures_read(conn).unwrap().is_empty());
        });
    }

    #[test]
    fn signatures_read_auto_mode_serves_an_old_brain() {
        with_old_brain("{}", |conn| {
            assert_eq!(fact_ids(&run_signatures_read(conn).unwrap()), ["fact_mine"]);
        });
    }

    #[test]
    fn signatures_read_flag_mode_refuses_an_old_brain() {
        with_old_brain(r#"{"contradiction":{"mode":"flag_unsigned"}}"#, |conn| {
            match run_signatures_read(conn) {
                Err(ReadError::Refused(r)) => assert_eq!(r.code, "schema_too_old"),
                other => panic!("expected the probe refusal, got {other:?}"),
            }
        });
    }

    /// T4 r1 m6: the probe-PASSES arm of the front door — a migrated brain in
    /// flag mode serves through `run_signatures_read`. A regression that
    /// always refused in flag mode would fail here, not just in the
    /// `signature_list` tests.
    #[test]
    fn signatures_read_flag_mode_serves_a_migrated_brain() {
        with_file_brain(r#"{"contradiction":{"mode":"flag_unsigned"}}"#, |conn| {
            seed_correction(conn, "fact_mine", "precedence-rules", "/v/a.md", true);
            assert_eq!(fact_ids(&run_signatures_read(conn).unwrap()), ["fact_mine"]);
        });
    }

    /// The caller-resolved config governs (the ONE read lives in the front
    /// door, spec §4.3 item 6): an auto snapshot serves the old brain with no
    /// log touch; a flag snapshot hits the missing table as the raw query
    /// error — which is exactly why the front door probes BEFORE the list,
    /// so agents only ever see the typed refusal.
    #[test]
    fn signature_list_with_config_honors_the_callers_snapshot() {
        let flag = crate::config::ContradictionConfig {
            mode: crate::config::ContradictionMode::FlagUnsigned,
            signature_kinds: Vec::new(),
        };
        // On-disk config reads auto ("{}"); the caller's snapshot wins both
        // ways, proving no second config read happens inside the list.
        with_old_brain("{}", |conn| {
            let rows = signature_list_with_config(conn, &Default::default()).unwrap();
            assert_eq!(fact_ids(&rows), ["fact_mine"]);
            match signature_list_with_config(conn, &flag) {
                Err(_) => {} // raw missing-table error; probe owned by the front door
                other => panic!("expected the raw missing-table error, got {other:?}"),
            }
        });
    }

    /// A failed fact query is an error, not an empty list.
    #[test]
    fn signature_list_propagates_a_failed_fact_query() {
        let conn = open_in_memory().unwrap();
        seed_correction(&conn, "fact_mine", "precedence-rules", "/v/a.md", true);
        conn.execute(
            "UPDATE llm_wiki_entries SET title = x'00' WHERE id = 'fact_mine'",
            [],
        )
        .unwrap();
        assert!(signature_list(&conn).is_err());
    }
}

#[cfg(test)]
mod confirmation_queue_tests {
    use super::{fact_text_hash, queue_rows, QueueRow};
    use crate::db::connection::open_in_memory;
    use rusqlite::params;
    use std::collections::HashSet;

    const DAY_MS: i64 = 86_400_000;

    fn conn() -> rusqlite::Connection {
        open_in_memory().expect("open migrated in-memory brain db")
    }

    fn insert_entry(
        conn: &rusqlite::Connection,
        id: &str,
        source_type: &str,
        title: &str,
        created_at: i64,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, source_type, created_at, updated_at)
             VALUES (?1, 'ent_queue', ?2, ?3, ?4, ?5, ?5)",
            params![id, title, format!("body of {title}"), source_type, created_at],
        )
        .unwrap();
    }

    /// Evidence-chain fixture: one proposal bound to one source document
    /// (curated_proposal_sources) — the `deposit_status_row` join chain's
    /// proposal→documents leg.
    fn seed_proposal_doc(conn: &rusqlite::Connection, proposal_id: &str, doc_path: &str) {
        let doc_id = crate::db::queries::upsert_document(conn, doc_path, "hash-q").unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES (?1, 'new_entity', 'test', ?2)",
            params![proposal_id, crate::wisdom_deposit::now_ms()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES (?1, ?2, 'evidence')",
            params![proposal_id, doc_id],
        )
        .unwrap();
    }

    /// One librarian_evidence row binding `entry_id` to the proposal, whose
    /// evidence_json carries the chunk hash + quote exactly like
    /// `evidence_json_with_hashes` writes them (commit.rs).
    fn seed_evidence_row(
        conn: &rusqlite::Connection,
        entry_id: &str,
        proposal_id: &str,
        chunk_hash: &str,
        quote: &str,
    ) {
        let evidence_json = serde_json::json!({
            "proposal_id": proposal_id,
            "evidence": [{
                "chunk_id": 1,
                "content_hash": chunk_hash,
                "quote": quote,
                "start_line": 1,
                "end_line": 2,
                "source_kind": null,
            }]
        })
        .to_string();
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, unanchored, created_at)
             VALUES (?1, ?2, ?3, 0, ?4)",
            params![entry_id, proposal_id, evidence_json, crate::wisdom_deposit::now_ms()],
        )
        .unwrap();
    }

    fn ids_of(rows: Vec<QueueRow>) -> HashSet<String> {
        rows.into_iter().map(|r| r.fact_id).collect()
    }

    /// #413 W9: a TEXT `superseded_at` or `valid_to` hides the fact from the
    /// confirmation queue.
    #[test]
    fn queue_hides_text_superseded_and_text_expired() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();
        for id in ["q-live", "q-text-superseded", "q-text-expired"] {
            insert_entry(&conn, id, "librarian_inferred", id, now);
        }
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by = 'x', superseded_at = 'garbage'
              WHERE id = 'q-text-superseded'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to = '2099-01-01' WHERE id = 'q-text-expired'",
            [],
        )
        .unwrap();
        assert_eq!(
            ids_of(queue_rows(&conn)),
            HashSet::from(["q-live".to_string()])
        );
    }

    #[test]
    fn queue_membership_live_not_human_tier() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();

        // In: agent-tier provenance.
        insert_entry(
            &conn,
            "q-inferred",
            "librarian_inferred",
            "Inferred fact",
            now,
        );
        insert_entry(
            &conn,
            "q-immutable",
            "immutable_document",
            "Document fact",
            now,
        );
        // In: out-of-vocabulary provenance counts as unverified (spec §3.2).
        // (The NULL case is admitted by the same SQL clause but is not
        // insertable on the current schema: source_type is NOT NULL there.)
        insert_entry(
            &conn,
            "q-future-tier",
            "some_future_tier",
            "Future tier fact",
            now,
        );

        // Out: human tier.
        insert_entry(&conn, "q-stated", "user_stated", "Stated fact", now);
        insert_entry(
            &conn,
            "q-confirmed",
            "user_confirmed",
            "Confirmed fact",
            now,
        );

        // Out: not live.
        insert_entry(
            &conn,
            "q-superseded",
            "librarian_inferred",
            "Superseded fact",
            now,
        );
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by = 'q-inferred', superseded_at = ?1
             WHERE id = 'q-superseded'",
            params![now],
        )
        .unwrap();
        insert_entry(
            &conn,
            "q-expired",
            "librarian_inferred",
            "Expired fact",
            now,
        );
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to = ?1 WHERE id = 'q-expired'",
            params![now - 1],
        )
        .unwrap();
        insert_entry(
            &conn,
            "q-deleted",
            "librarian_inferred",
            "Deleted fact",
            now,
        );
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = ?1 WHERE id = 'q-deleted'",
            params![now],
        )
        .unwrap();
        insert_entry(&conn, "q-draft", "librarian_inferred", "Draft fact", now);
        conn.execute(
            "UPDATE llm_wiki_entries SET lifecycle_status = 'draft' WHERE id = 'q-draft'",
            [],
        )
        .unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(ids.contains("q-inferred"), "librarian_inferred in: {ids:?}");
        assert!(
            ids.contains("q-immutable"),
            "immutable_document in: {ids:?}"
        );
        assert!(
            ids.contains("q-future-tier"),
            "out-of-vocab provenance in: {ids:?}"
        );
        assert!(!ids.contains("q-stated"), "user_stated out: {ids:?}");
        assert!(!ids.contains("q-confirmed"), "user_confirmed out: {ids:?}");
        assert!(!ids.contains("q-superseded"), "superseded out: {ids:?}");
        assert!(!ids.contains("q-expired"), "expired out: {ids:?}");
        assert!(!ids.contains("q-deleted"), "deleted out: {ids:?}");
        assert!(
            !ids.contains("q-draft"),
            "non-stable lifecycle out: {ids:?}"
        );

        // ORDER BY age DESC: the older fact comes FIRST.
        insert_entry(
            &conn,
            "q-older",
            "librarian_inferred",
            "Older fact",
            now - 30 * DAY_MS,
        );
        let rows = queue_rows(&conn);
        let pos = |id: &str| {
            rows.iter()
                .position(|r| r.fact_id == id)
                .unwrap_or_else(|| panic!("{id} present"))
        };
        assert!(
            pos("q-older") < pos("q-inferred"),
            "ORDER BY age DESC puts the oldest fact first"
        );
    }

    /// S5 (read-surface eligibility, spec §5.5): the confirmation queue drops
    /// forgotten facts via the shared temporal arms. A fact with a forgotten
    /// backing event and no live one is out; superseded/expired rows stay out
    /// (pre-existing behavior, pinned here); a live row stays in. Degraded
    /// shape (events table lacks `forgotten_at`) still returns rows — the
    /// queue is infallible and shape-conditional per arm.
    #[test]
    fn queue_drops_forgotten_facts_and_pins_temporal_hiding() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();

        // Live fact: no events at all — must stay visible.
        insert_entry(&conn, "q-live", "librarian_inferred", "Live fact", now);
        // Forgotten fact: a backing event carries forgotten_at, no live one.
        insert_entry(
            &conn,
            "q-forgotten",
            "librarian_inferred",
            "Forgotten fact",
            now,
        );
        conn.execute(
            "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev-q-fg', 'ent_queue', 'forgotten', 'forgotten fact', 'q-forgotten', ?1, ?1)",
            params![now],
        )
        .unwrap();
        // Superseded + expired: hidden BEFORE this change — pin it.
        insert_entry(&conn, "q-sup", "librarian_inferred", "Superseded fact", now);
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by = 'q-live', superseded_at = ?1
             WHERE id = 'q-sup'",
            params![now],
        )
        .unwrap();
        insert_entry(&conn, "q-exp", "librarian_inferred", "Expired fact", now);
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to = ?1 WHERE id = 'q-exp'",
            params![now - 1],
        )
        .unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(ids.contains("q-live"), "live fact stays visible: {ids:?}");
        assert!(
            !ids.contains("q-forgotten"),
            "forgotten fact dropped from the queue: {ids:?}"
        );
        assert!(!ids.contains("q-sup"), "superseded fact hidden: {ids:?}");
        assert!(!ids.contains("q-exp"), "expired fact hidden: {ids:?}");
    }

    /// Review fold (task 3 review MINOR 2), RED-first: on a schema with
    /// neither `superseded_by` nor `valid_to`, the assembled SQL contains no
    /// `:now` placeholder — binding `:now` anyway made rusqlite reject the
    /// statement as an unused named parameter, and the infallible wrapper
    /// (`queue_rows`) swallowed that failure into an EMPTY queue. This test
    /// documents a PRE-EXISTING bug that this fold fixes (the lane touched
    /// the exact statement): the queue must return rows on this shape.
    #[test]
    fn queue_returns_rows_on_shape_without_temporal_now_columns() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();
        insert_entry(
            &conn,
            "q-now-free",
            "librarian_inferred",
            "Fact on a pre-temporal shape",
            now,
        );
        // Rewind to a shape with no `:now`-referencing arm: drop the two
        // temporal indexes first (SQLite refuses to drop an indexed column),
        // then all three columns the superseded/valid_to arms need.
        conn.execute_batch(
            "DROP INDEX IF EXISTS llm_wiki_entries_superseded_idx;
             DROP INDEX IF EXISTS llm_wiki_entries_temporal_idx;
             ALTER TABLE llm_wiki_entries DROP COLUMN superseded_at;
             ALTER TABLE llm_wiki_entries DROP COLUMN superseded_by;
             ALTER TABLE llm_wiki_entries DROP COLUMN valid_to;",
        )
        .unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(
            ids.contains("q-now-free"),
            "queue returns rows when no arm references :now: {ids:?}"
        );
    }

    /// Review fold (task 3 review MINOR 3): a RE-LEARNED fact — one forgotten
    /// event AND one live event on the same entry — stays visible in the
    /// queue. The forgotten arm's live-event escape hatch (`le` inside the
    /// arm's `EXISTS` subquery; the exact branch the alias-shadowing comment
    /// in `queue_rows_inner` describes) must keep the row, so a future arm
    /// copy that drops the hatch fails here.
    #[test]
    fn queue_keeps_relearned_fact_with_forgotten_and_live_event() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();
        insert_entry(
            &conn,
            "q-relearned",
            "librarian_inferred",
            "Re-learned fact",
            now,
        );
        conn.execute(
            "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev-q-rl-fg', 'ent_queue', 'forgotten', 'older forgotten event', 'q-relearned', ?1, ?1)",
            params![now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at)
             VALUES ('ev-q-rl-live', 'ent_queue', 'learned', 'live re-learn event', 'q-relearned', ?1)",
            params![now],
        )
        .unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(
            ids.contains("q-relearned"),
            "re-learned fact (forgotten + live event) stays visible: {ids:?}"
        );
    }

    #[test]
    fn queue_returns_rows_on_degraded_shape_without_forgotten_column() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();
        insert_entry(
            &conn,
            "q-degraded",
            "librarian_inferred",
            "Degraded fact",
            now,
        );
        crate::db::test_support::drop_forgotten_column(&conn);

        let ids = ids_of(queue_rows(&conn));
        assert!(
            ids.contains("q-degraded"),
            "degraded shape (no forgotten_at column) still returns rows: {ids:?}"
        );
    }

    #[test]
    fn denied_fact_excluded_sibling_included() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();

        // Two facts extracted from the SAME document chunk: same doc path +
        // same chunk hash, different fact text.
        insert_entry(
            &conn,
            "q-sib-a",
            "librarian_inferred",
            "Denied fact title",
            now,
        );
        insert_entry(
            &conn,
            "q-sib-b",
            "librarian_inferred",
            "Sibling fact title",
            now,
        );
        seed_proposal_doc(&conn, "p-sib", "documents/note.md");
        seed_evidence_row(&conn, "q-sib-a", "p-sib", "chunkhash-sib", "shared quote");
        seed_evidence_row(&conn, "q-sib-b", "p-sib", "chunkhash-sib", "shared quote");

        // Deny fact A only: key = (doc path, chunk hash, A's fact-text hash).
        conn.execute(
            "INSERT INTO queue_denials (document_path, chunk_hash, fact_text_hash, denied_by, denied_at)
             VALUES ('documents/note.md', 'chunkhash-sib', ?1, 'test', ?2)",
            params![
                fact_text_hash("Denied fact title", "body of Denied fact title"),
                now
            ],
        )
        .unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(
            !ids.contains("q-sib-a"),
            "denied fact is suppressed: {ids:?}"
        );
        assert!(
            ids.contains("q-sib-b"),
            "sibling fact (same doc+chunk, different text) stays in: {ids:?}"
        );
    }

    #[test]
    fn evidence_quote_and_attribution_surfaces_on_row() {
        let conn = conn();
        let now = crate::wisdom_deposit::now_ms();

        insert_entry(
            &conn,
            "q-attr",
            "librarian_inferred",
            "Attributed fact",
            now - 2 * DAY_MS,
        );
        seed_proposal_doc(&conn, "p-attr", "documents/talk.md");
        seed_evidence_row(
            &conn,
            "q-attr",
            "p-attr",
            "chunkhash-attr",
            "the quoted sentence",
        );
        conn.execute(
            "INSERT INTO deposit_attribution (document_path, speaker, kind, source, deposited_at)
             VALUES ('documents/talk.md', 'kurt', 'verbatim', 'discord:123', ?1)",
            params![now],
        )
        .unwrap();

        let rows = queue_rows(&conn);
        assert_eq!(rows.len(), 1, "one queue row, no join fan-out: {rows:?}");
        let r = &rows[0];
        assert_eq!(r.fact_id, "q-attr");
        assert_eq!(r.title, "Attributed fact");
        assert_eq!(r.provenance.as_deref(), Some("librarian_inferred"));
        assert_eq!(r.entity_id, "ent_queue");
        assert_eq!(
            r.evidence_quote.as_deref(),
            Some("the quoted sentence"),
            "evidence quote via the deposit_status_row join chain"
        );
        assert_eq!(r.source_document.as_deref(), Some("documents/talk.md"));
        assert_eq!(
            r.attributed_speaker.as_deref(),
            Some("kurt"),
            "attributed deposit speaker joins on the source document path"
        );
        assert_eq!(
            r.instruction_source, None,
            "approval_instruction_source was DROPPED (spec rev 4.1 §6) — no carrier exists"
        );
        assert_eq!(r.age_days, 2, "age_days floors the ms age to whole days");
    }
}

// Task 5 (user-confirmation-queue plan): confirm/deny/undeny action tests.
#[cfg(test)]
mod confirmation_action_tests {
    use super::{
        confirm_fact_at, deny_fact_at, fact_text_hash, queue_rows, undeny_fact_at, DenialKey,
    };
    use crate::db::connection::open_in_memory;
    use rusqlite::params;
    use std::collections::HashSet;
    use std::path::PathBuf;

    fn conn() -> rusqlite::Connection {
        open_in_memory().expect("open migrated in-memory brain db")
    }

    /// Scratch vault root for the JSONL ledgers (explicit form — no env).
    fn vault() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir_all(&root).unwrap();
        (tmp, root)
    }

    fn insert_entry(conn: &rusqlite::Connection, id: &str, title: &str, created_at: i64) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, source_type, created_at, updated_at)
             VALUES (?1, 'ent_queue', ?2, ?3, 'librarian_inferred', ?4, ?4)",
            params![id, title, format!("body of {title}"), created_at],
        )
        .unwrap();
    }

    /// `archive_wisdom_in_tx` requires a live entity (production reality:
    /// every fact belongs to one).
    fn seed_entity(conn: &rusqlite::Connection) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent_queue', 'Queue', 'concept', '', 1, 1)",
            [],
        )
        .unwrap();
    }

    fn seed_proposal_doc(conn: &rusqlite::Connection, proposal_id: &str, doc_path: &str) {
        let doc_id = crate::db::queries::upsert_document(conn, doc_path, "hash-q").unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES (?1, 'new_entity', 'test', ?2)",
            params![proposal_id, crate::wisdom_deposit::now_ms()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES (?1, ?2, 'evidence')",
            params![proposal_id, doc_id],
        )
        .unwrap();
    }

    fn seed_evidence_row(
        conn: &rusqlite::Connection,
        entry_id: &str,
        proposal_id: &str,
        chunk_hash: &str,
        quote: &str,
    ) {
        let evidence_json = serde_json::json!({
            "proposal_id": proposal_id,
            "evidence": [{
                "chunk_id": 1,
                "content_hash": chunk_hash,
                "quote": quote,
                "start_line": 1,
                "end_line": 2,
                "source_kind": null,
            }]
        })
        .to_string();
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, unanchored, created_at)
             VALUES (?1, ?2, ?3, 0, ?4)",
            params![entry_id, proposal_id, evidence_json, crate::wisdom_deposit::now_ms()],
        )
        .unwrap();
    }

    fn ids_of(rows: Vec<super::QueueRow>) -> HashSet<String> {
        rows.into_iter().map(|r| r.fact_id).collect()
    }

    fn ledger_lines(vault: &std::path::Path, name: &str) -> Vec<serde_json::Value> {
        let path = vault.join("stated").join(name);
        let raw = std::fs::read_to_string(path).unwrap_or_default();
        raw.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).expect("ledger line is JSON"))
            .collect()
    }

    #[test]
    fn confirm_stamps_the_full_shape() {
        let conn = conn();
        let (_tmp, vault) = vault();
        let now = crate::wisdom_deposit::now_ms();
        insert_entry(&conn, "c1", "Confirmed fact", now);

        confirm_fact_at(&conn, &vault, "c1").unwrap();

        // The brain row: provenance + confidence + verified append + mirror;
        // lifecycle_status and updated_at UNTOUCHED (spec §3.3).
        let (
            source_type,
            confidence,
            okf_verified,
            last_verified_by,
            last_verified_at,
            lifecycle_status,
            updated_at,
        ): (
            String,
            String,
            String,
            Option<String>,
            Option<i64>,
            String,
            i64,
        ) = conn
            .query_row(
                "SELECT source_type, confidence, okf_verified, last_verified_by,
                        last_verified_at, lifecycle_status, updated_at
                   FROM llm_wiki_entries WHERE id = 'c1'",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(source_type, "user_confirmed");
        assert_eq!(
            confidence, "confirmed",
            "D7: the app's own direct-write convention"
        );
        let verified: serde_json::Value = serde_json::from_str(&okf_verified).unwrap();
        assert_eq!(verified.as_array().unwrap().len(), 1);
        assert_eq!(
            verified[0]["by"], "human:kurt",
            "spec §3 pins the confirmer"
        );
        assert!(
            verified[0]["at"]
                .as_str()
                .and_then(|a| chrono::DateTime::parse_from_rfc3339(a).ok())
                .is_some(),
            "okf_verified at is ISO-8601: {:?}",
            verified[0]["at"]
        );
        assert_eq!(last_verified_by.as_deref(), Some("human:kurt"), "mirror");
        assert!(
            last_verified_at.is_some_and(|at| at >= now),
            "last_verified_at mirrors in ms: {last_verified_at:?}"
        );
        assert_eq!(
            lifecycle_status, "stable",
            "lifecycle_status is NOT touched"
        );
        assert_eq!(
            updated_at, now,
            "updated_at is not bumped (drafts.rs shape)"
        );

        // Outbox Update row carrying the stamped state (Rule 5 sync).
        let (table, operation, payload): (String, String, String) = conn
            .query_row(
                "SELECT table_name, operation, payload FROM llm_wiki_outbox
                  WHERE record_id = 'c1' ORDER BY rowid",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((table.as_str(), operation.as_str()), ("entries", "UPDATE"));
        let p: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(p["source_type"], "user_confirmed");
        assert_eq!(p["confidence"], "confirmed");
        assert_eq!(p["last_verified_by"], "human:kurt");

        // One event.
        let (event_type, related): (String, Option<String>) = conn
            .query_row(
                "SELECT event_type, related_entry_id FROM llm_wiki_events
                  WHERE entity_id = 'ent_queue'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(event_type, "fact_confirmed");
        assert_eq!(related.as_deref(), Some("c1"));

        // The durable ledger line (spec §8): fact_id, content_hash, by, at.
        let lines = ledger_lines(&vault, ".confirmations.jsonl");
        assert_eq!(lines.len(), 1, "exactly one ledger line: {lines:?}");
        assert_eq!(lines[0]["fact_id"], "c1");
        assert_eq!(
            lines[0]["content_hash"],
            crate::db::stated_ledger::confirmation_content_hash(
                "Confirmed fact",
                "body of Confirmed fact"
            ),
            "ledger is keyed by content hash, the rebuild's stable key"
        );
        assert_eq!(lines[0]["by"], "human:kurt");
        assert!(lines[0]["at"].is_string());
    }

    #[test]
    fn confirm_is_idempotent() {
        let conn = conn();
        let (_tmp, vault) = vault();
        let now = crate::wisdom_deposit::now_ms();
        insert_entry(&conn, "c1", "Confirmed fact", now);
        // A pre-existing agent trust entry so the append is observable.
        conn.execute(
            "UPDATE llm_wiki_entries SET okf_verified = ?1 WHERE id = 'c1'",
            params![r#"[{"by":"agent:librarian","at":"2026-01-01T00:00:00.000Z"}]"#],
        )
        .unwrap();

        confirm_fact_at(&conn, &vault, "c1").unwrap();
        confirm_fact_at(&conn, &vault, "c1").unwrap();

        let (events, ledger): (i64, Vec<serde_json::Value>) = (
            conn.query_row(
                "SELECT COUNT(*) FROM llm_wiki_events WHERE entity_id = 'ent_queue'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
            ledger_lines(&vault, ".confirmations.jsonl"),
        );
        assert_eq!(events, 1, "no duplicate event on re-confirm");
        assert_eq!(ledger.len(), 1, "no duplicate ledger line on re-confirm");

        let okf_verified: String = conn
            .query_row(
                "SELECT okf_verified FROM llm_wiki_entries WHERE id = 'c1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let verified: serde_json::Value = serde_json::from_str(&okf_verified).unwrap();
        assert_eq!(
            verified.as_array().unwrap().len(),
            2,
            "agent entry preserved, exactly one human append"
        );
    }

    #[test]
    fn deny_suppresses_and_undeny_restores() {
        let conn = conn();
        let (_tmp, vault) = vault();
        seed_entity(&conn);
        let now = crate::wisdom_deposit::now_ms();

        // Two facts from the SAME chunk — denying one must not hide the other.
        insert_entry(&conn, "q-denied", "Denied fact title", now);
        insert_entry(&conn, "q-sibling", "Sibling fact title", now);
        seed_proposal_doc(&conn, "p-deny", "documents/note.md");
        seed_evidence_row(
            &conn,
            "q-denied",
            "p-deny",
            "chunkhash-deny",
            "shared quote",
        );
        seed_evidence_row(
            &conn,
            "q-sibling",
            "p-deny",
            "chunkhash-deny",
            "shared quote",
        );

        deny_fact_at(&conn, &vault, "q-denied").unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(
            !ids.contains("q-denied"),
            "denied fact is out of the queue: {ids:?}"
        );
        assert!(ids.contains("q-sibling"), "sibling stays in: {ids:?}");

        // Archived (spec §3.3 deny = archive + suppress) + suppression row.
        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'q-denied'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(deleted_at.is_some(), "deny archives the fact");

        let key = DenialKey {
            document_path: "documents/note.md".into(),
            chunk_hash: "chunkhash-deny".into(),
            fact_text_hash: fact_text_hash("Denied fact title", "body of Denied fact title"),
        };
        let in_table: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM queue_denials
                  WHERE document_path = ?1 AND chunk_hash = ?2 AND fact_text_hash = ?3",
                params![key.document_path, key.chunk_hash, key.fact_text_hash],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(in_table, 1, "queue_denials row keyed by the triple");

        let lines = ledger_lines(&vault, ".denials.jsonl");
        assert_eq!(lines.len(), 1, "durable denial ledger line: {lines:?}");
        assert_eq!(lines[0]["document_path"], key.document_path);
        assert_eq!(lines[0]["chunk_hash"], key.chunk_hash);
        assert_eq!(lines[0]["fact_text_hash"], key.fact_text_hash);
        assert_eq!(lines[0]["denied_by"], "human:kurt");
        assert!(lines[0]["denied_at"].is_string());

        // Un-deny: suppression drops everywhere, the fact is un-archived and
        // returns to the queue.
        undeny_fact_at(&conn, &vault, &key).unwrap();

        let ids = ids_of(queue_rows(&conn));
        assert!(ids.contains("q-denied"), "un-denied fact is back: {ids:?}");
        assert!(ids.contains("q-sibling"), "sibling unaffected: {ids:?}");
        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'q-denied'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(deleted_at.is_none(), "un-denying un-archives the fact");
        let remaining: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_denials", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining, 0, "suppression row dropped");
        let lines = ledger_lines(&vault, ".denials.jsonl");
        assert!(
            lines.is_empty(),
            "ledger no longer carries the denial: {lines:?}"
        );
    }

    /// D4 (PR #294 round 2): a fact whose proposal carries MULTIPLE source
    /// documents must get its denial keyed to the SAME evidence row the
    /// queue displays. `queue_rows_inner` and `deny_fact_at` both take the
    /// "first" row of the same fan-out join (librarian_evidence →
    /// curated_proposal_sources → documents); without a shared deterministic
    /// ORDER BY the pick is plan-dependent, so the denial could key a
    /// different (document, chunk) than the queue's anti-match — the denied
    /// fact would then SURVIVE in the queue. The sibling pins the negative
    /// direction: denying via the displayed key removes exactly this fact,
    /// not its same-text sibling seeded WITHOUT that evidence.
    #[test]
    fn deny_keys_the_evidence_row_the_queue_displays_for_multi_source_facts() {
        let conn = conn();
        let (_tmp, vault) = vault();
        seed_entity(&conn);
        let now = crate::wisdom_deposit::now_ms();

        // Canonical-form document keys (B1): the virtual-absolute key the
        // watcher stores — derived via the shared helper, not hand-rolled.
        let doc_a =
            super::virtual_path_key_at_root(&vault, std::path::Path::new("documents/d4-a.md"))
                .unwrap();
        let doc_b =
            super::virtual_path_key_at_root(&vault, std::path::Path::new("documents/d4-b.md"))
                .unwrap();
        let doc_c =
            super::virtual_path_key_at_root(&vault, std::path::Path::new("documents/d4-c.md"))
                .unwrap();

        // The fact and a same-normalized-text sibling.
        insert_entry(&conn, "q-d4", "D4 twin fact", now);
        insert_entry(&conn, "q-d4-sib", "D4 twin fact", now);

        // ONE evidence blob for the fact, TWO proposal sources: role
        // 'trigger' on the LATER-inserted document, 'evidence' on the
        // earlier one — so rowid order and d.id order disagree and an
        // unordered pick is plan-dependent. (`librarian_evidence.entry_id`
        // is a PRIMARY KEY, so the fan-out comes from
        // `curated_proposal_sources` alone.)
        let id_a = crate::db::queries::upsert_document(&conn, &doc_a, "hash-d4").unwrap();
        let id_b = crate::db::queries::upsert_document(&conn, &doc_b, "hash-d4").unwrap();
        assert!(id_a < id_b, "documents.id follows insert order");
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES ('p-d4', 'new_entity', 'test', ?1)",
            params![now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('p-d4', ?1, 'trigger')",
            params![id_b],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('p-d4', ?1, 'evidence')",
            params![id_a],
        )
        .unwrap();
        seed_evidence_row(&conn, "q-d4", "p-d4", "chunkhash-d4", "d4 quote");

        // The sibling: its OWN single-source proposal on a THIRD document —
        // it never carries the denial evidence.
        seed_proposal_doc(&conn, "p-d4-sib", &doc_c);
        seed_evidence_row(&conn, "q-d4-sib", "p-d4-sib", "chunkhash-d4", "d4 quote");

        // The queue's displayed evidence document...
        let rows = queue_rows(&conn);
        let displayed = rows
            .iter()
            .find(|r| r.fact_id == "q-d4")
            .map(|r| r.source_document.clone().unwrap())
            .expect("multi-source fact is in the queue");
        assert!(
            rows.iter().any(|r| r.fact_id == "q-d4-sib"),
            "sibling seeded live"
        );

        // ...must be the document the denial is keyed to.
        deny_fact_at(&conn, &vault, "q-d4").unwrap();

        let (denied_doc, denied_chunk): (String, String) = conn
            .query_row(
                "SELECT document_path, chunk_hash FROM queue_denials",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            denied_doc, displayed,
            "D4: deny keys the SAME evidence row the queue displays"
        );
        assert_eq!(denied_chunk, "chunkhash-d4");

        let ids = ids_of(queue_rows(&conn));
        assert!(
            !ids.contains("q-d4"),
            "denied fact leaves the queue: {ids:?}"
        );
        assert!(
            ids.contains("q-d4-sib"),
            "same-text sibling WITHOUT that evidence stays: {ids:?}"
        );
    }

    /// Task-5 Low-2 closeout pin: a second deny arriving on the same key
    /// never appends a duplicate `.denials.jsonl` line — in BOTH retry
    /// shapes. (1) The landed idempotency semantics: a re-kicked duplicate
    /// fact (identical normalized text, same source document/chunk) denied
    /// after the original. (2) The Low-2 crash shape: the ledger append
    /// landed but the brain transaction did not (queue_denials empty) — the
    /// retry presence-checks the LEDGER itself, so no duplicate line.
    #[test]
    fn deny_retry_does_not_duplicate_ledger_line() {
        let now = crate::wisdom_deposit::now_ms();
        // Aliases: the second part binds `conn`-shaped locals of its own, and
        // a local binding would shadow the module fns for the whole body.
        let mk_conn = conn;
        let mk_vault = vault;

        // (1) Landed semantics: duplicate fact, same key, both live rows.
        let conn = mk_conn();
        let (_tmp, vault) = mk_vault();
        seed_entity(&conn);
        insert_entry(&conn, "q-dup-1", "Dup deny title", now);
        insert_entry(&conn, "q-dup-2", "Dup deny title", now);
        seed_proposal_doc(&conn, "p-dup", "documents/dup.md");
        seed_evidence_row(&conn, "q-dup-1", "p-dup", "chunkhash-dup", "dup quote");
        seed_evidence_row(&conn, "q-dup-2", "p-dup", "chunkhash-dup", "dup quote");
        deny_fact_at(&conn, &vault, "q-dup-1").unwrap();
        deny_fact_at(&conn, &vault, "q-dup-2").unwrap();
        let lines = ledger_lines(&vault, ".denials.jsonl");
        assert_eq!(lines.len(), 1, "re-deny on the same key: ONE ledger line");
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_denials", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1, "re-deny on the same key: ONE suppression row");

        // (2) Low-2 crash shape: ledger line present, brain row absent.
        let conn2 = mk_conn();
        let (_tmp2, vault2) = mk_vault();
        seed_entity(&conn2);
        insert_entry(&conn2, "q-crash", "Crash retry title", now);
        seed_proposal_doc(&conn2, "p-crash", "documents/crash.md");
        seed_evidence_row(
            &conn2,
            "q-crash",
            "p-crash",
            "chunkhash-crash",
            "crash quote",
        );
        crate::db::stated_ledger::append_denial(
            &vault2,
            &crate::db::stated_ledger::DenialLine {
                document_path: "documents/crash.md".into(),
                chunk_hash: "chunkhash-crash".into(),
                fact_text_hash: fact_text_hash("Crash retry title", "body of Crash retry title"),
                denied_by: "human:kurt".into(),
                denied_at: "2026-10-21T00:00:00Z".into(),
            },
        )
        .unwrap();
        let in_table: i64 = conn2
            .query_row("SELECT COUNT(*) FROM queue_denials", [], |r| r.get(0))
            .unwrap();
        assert_eq!(in_table, 0, "brain tx never landed (the Low-2 shape)");
        deny_fact_at(&conn2, &vault2, "q-crash").unwrap();
        let lines = ledger_lines(&vault2, ".denials.jsonl");
        assert_eq!(
            lines.len(),
            1,
            "retry after ledger-landed/brain-failed: no duplicate line"
        );
        // Tier-1.5 high BLOCKER-1 closeout: the retry must COMPLETE the deny
        // (the old early-return reported success while the fact stayed live,
        // un-archived and unsuppressed — superseding Task-11 Info-1, whose
        // "converges at the next rebuild" premise ended with the once-per-
        // brain §8 rederive).
        let suppressed: i64 = conn2
            .query_row("SELECT COUNT(*) FROM queue_denials", [], |r| r.get(0))
            .unwrap();
        assert_eq!(suppressed, 1, "crash-retry must land the suppression row");
        let archived: i64 = conn2
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries
                  WHERE id = 'q-crash' AND deleted_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(archived, 1, "crash-retry must archive the fact");
    }

    /// Tier-1.5 medium MINOR-1 closeout: the confirm path gets the same
    /// ledger-duplicate guard the deny path has (Task-5 Low-2 / Task-11 A2
    /// mirror). Crash shape: the first confirm landed the ledger line, then
    /// the brain transaction failed (confidence never set). The retry must
    /// (a) NOT append a duplicate `.confirmations.jsonl` line, and (b) still
    /// complete the stamp — the two-condition early-return guard
    /// (`source_type` AND `confidence`) deliberately lets a half-applied row
    /// back into the full transaction.
    #[test]
    fn confirm_retry_does_not_duplicate_ledger_line_and_reconciles() {
        let now = crate::wisdom_deposit::now_ms();
        let conn = conn();
        let (_tmp, vault) = vault();
        seed_entity(&conn);
        insert_entry(&conn, "q-confirm-retry", "Confirm retry title", now);

        confirm_fact_at(&conn, &vault, "q-confirm-retry").unwrap();
        let lines = ledger_lines(&vault, ".confirmations.jsonl");
        assert_eq!(lines.len(), 1, "first confirm: one ledger line");

        // Simulate the crash: the tx rolled back its half (confidence back to
        // a non-confirmed value), leaving the autocommit hash-stamp from
        // record_confirmation_at in place.
        conn.execute(
            "UPDATE llm_wiki_entries SET confidence = 'inferred'
              WHERE id = 'q-confirm-retry'",
            [],
        )
        .unwrap();

        // The user's natural retry: full stamp must complete, ledger grows
        // by ZERO lines.
        confirm_fact_at(&conn, &vault, "q-confirm-retry").unwrap();
        let lines = ledger_lines(&vault, ".confirmations.jsonl");
        assert_eq!(
            lines.len(),
            1,
            "retry after ledger-landed/tx-failed: no duplicate line"
        );
        let (source_type, confidence): (String, String) = conn
            .query_row(
                "SELECT source_type, confidence FROM llm_wiki_entries
                  WHERE id = 'q-confirm-retry'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(source_type, "user_confirmed", "retry completes the stamp");
        assert_eq!(
            confidence, "confirmed",
            "retry reconciles the half-applied row (the MAJOR-2 refute: nothing is stuck)"
        );
    }

    /// Task-5 Low-3 closeout pin (documented behavior, no code change): the
    /// un-deny restore matches by FACT-TEXT HASH alone — it restores ALL
    /// archived rows sharing the hash (including one archived from a
    /// DIFFERENT source document) and ONLY those. Identical content makes
    /// this semantically correct (Task-5 verdict Low-3: acceptable for v1).
    #[test]
    fn undeny_restores_all_rows_sharing_the_fact_text_hash_only() {
        let conn = conn();
        let (_tmp, vault) = vault();
        seed_entity(&conn);
        let now = crate::wisdom_deposit::now_ms();

        // fact A: the fact we actually deny. fact B: identical normalized
        // text, DIFFERENT source document, archived directly (simulating an
        // independently archived same-text fact). fact C: different text.
        insert_entry(&conn, "q-hash-a", "Hash twin title", now);
        insert_entry(&conn, "q-hash-b", "Hash twin title", now);
        insert_entry(&conn, "q-hash-c", "Unrelated title", now);
        seed_proposal_doc(&conn, "p-hash-a", "documents/a.md");
        seed_evidence_row(&conn, "q-hash-a", "p-hash-a", "chunkhash-a", "quote a");
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 12345 WHERE id = 'q-hash-b'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 12345 WHERE id = 'q-hash-c'",
            [],
        )
        .unwrap();

        deny_fact_at(&conn, &vault, "q-hash-a").unwrap();
        let key = DenialKey {
            document_path: "documents/a.md".into(),
            chunk_hash: "chunkhash-a".into(),
            fact_text_hash: fact_text_hash("Hash twin title", "body of Hash twin title"),
        };

        undeny_fact_at(&conn, &vault, &key).unwrap();

        let deleted: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT id FROM llm_wiki_entries WHERE deleted_at IS NOT NULL")
                .unwrap();
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            rows
        };
        assert_eq!(
            deleted,
            vec!["q-hash-c".to_string()],
            "un-deny restores every hash-matching archived row (a AND b) and ONLY those (c stays archived): {deleted:?}"
        );
    }
}

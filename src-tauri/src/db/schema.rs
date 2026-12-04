// `embeddings` BLOB table (V2). Vector ANN (e.g. sqlite-vec) is a future perf path; see `search` module docs.

/// Boundary that separates `llm_wiki_entries.deleted_at` values written in
/// milliseconds (`>=` this) from the historical seconds-valued rows (`<`
/// this). Twelve zeros, not eleven: 1_000_000_000_000 ms = 2001-09-09,
/// 100_000_000_000 (11 zeros) = 1973-03-03 in seconds. The off-by-one-zero
/// variant was the bug caught in spec review for the V12 migration; both
/// constants are pinned by U1/U2.
pub const SEC_VS_MS_THRESHOLD: i64 = 1_000_000_000_000;

/// Normalize a possibly-seconds epoch timestamp to milliseconds.
///
/// Values `>= SEC_VS_MS_THRESHOLD` are already ms and pass through unchanged;
/// positive values below it are seconds and are scaled. Zero and negatives
/// are sentinels ("no timestamp"), not times, and pass through.
///
/// Defense-in-depth for replicas and imported bundles that have not taken
/// V19 (issue #191). V19 is what makes the column single-unit; this keeps a
/// stale input from reading as 1970.
pub fn normalize_epoch_ms(value: i64) -> i64 {
    if value > 0 && value < SEC_VS_MS_THRESHOLD {
        value * 1000
    } else {
        value
    }
}

pub const MIGRATION_V1: &str = "
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS documents (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    path            TEXT    NOT NULL UNIQUE,
    hash            TEXT    NOT NULL,
    tier            TEXT    NOT NULL CHECK(tier IN ('user_doc', 'wiki')),
    folder_rules_id INTEGER,
    last_indexed    INTEGER,
    status          TEXT    NOT NULL DEFAULT 'pending'
                    CHECK(status IN ('pending', 'pending_reindex', 'indexed', 'error', 'orphaned'))
);

CREATE TABLE IF NOT EXISTS chunks (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id     INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    chunk_text TEXT    NOT NULL,
    position   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS wiki_pages (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    path           TEXT    NOT NULL UNIQUE,
    source_doc_ids TEXT    NOT NULL DEFAULT '[]',
    generated_by   TEXT    NOT NULL,
    last_synced    INTEGER,
    status         TEXT    NOT NULL DEFAULT 'pending_review'
                   CHECK(status IN ('pending_review', 'approved', 'rejected'))
);

CREATE TABLE IF NOT EXISTS folder_rules (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_path     TEXT    NOT NULL UNIQUE,
    librarian_mode  TEXT    NOT NULL DEFAULT 'index'
                    CHECK(librarian_mode IN ('index', 'summarize', 'synthesize')),
    provider_override TEXT,
    model_override    TEXT,
    auto_approve      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY
);

INSERT OR IGNORE INTO schema_version (version) VALUES (1);
";

pub const MIGRATION_V2: &str = "
CREATE TABLE IF NOT EXISTS embeddings (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    chunk_id INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
    vector   BLOB    NOT NULL
);

INSERT OR IGNORE INTO schema_version (version) VALUES (2);
";

pub const MIGRATION_V3: &str = "
CREATE TABLE IF NOT EXISTS wiki_pages_new (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    path           TEXT    NOT NULL UNIQUE,
    source_doc_ids TEXT    NOT NULL DEFAULT '[]',
    generated_by   TEXT    NOT NULL,
    last_synced    INTEGER,
    status         TEXT    NOT NULL DEFAULT 'pending_review'
                   CHECK(status IN ('pending_review', 'approved', 'rejected', 'orphaned'))
);

INSERT OR IGNORE INTO wiki_pages_new SELECT * FROM wiki_pages;
DROP TABLE wiki_pages;
ALTER TABLE wiki_pages_new RENAME TO wiki_pages;

INSERT OR IGNORE INTO schema_version (version) VALUES (3);
";

pub const MIGRATION_V4: &str = "
ALTER TABLE chunks ADD COLUMN start_line   INTEGER NOT NULL DEFAULT 1;
ALTER TABLE chunks ADD COLUMN end_line     INTEGER NOT NULL DEFAULT 1;
ALTER TABLE chunks ADD COLUMN symbol_name  TEXT;
ALTER TABLE chunks ADD COLUMN strategy     TEXT NOT NULL DEFAULT 'prose';

INSERT OR IGNORE INTO schema_version (version) VALUES (4);
";

pub const MIGRATION_V5: &str = "
ALTER TABLE chunks ADD COLUMN defined_symbol TEXT DEFAULT NULL;
ALTER TABLE chunks ADD COLUMN entity_id TEXT;

UPDATE chunks SET entity_id = (
  SELECT CASE
    WHEN d.path LIKE '%/documents/%' THEN 'tier_fact'
    WHEN d.path LIKE '%/wiki/%' THEN 'tier_wisdom'
    ELSE 'tier_working'
  END
  FROM documents d WHERE d.id = chunks.doc_id
);

CREATE INDEX IF NOT EXISTS idx_chunks_defined_symbol
    ON chunks (defined_symbol, entity_id)
    WHERE defined_symbol IS NOT NULL;

CREATE TABLE IF NOT EXISTS curated_relationships (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    from_id     INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
    to_id       INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
    rel_type    TEXT    NOT NULL,
    symbol      TEXT    NOT NULL,
    entity_id   TEXT    NOT NULL,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE INDEX IF NOT EXISTS idx_rel_symbol
    ON curated_relationships (symbol, entity_id);

CREATE INDEX IF NOT EXISTS idx_rel_to_id
    ON curated_relationships (to_id, entity_id);

CREATE INDEX IF NOT EXISTS idx_rel_from_id
    ON curated_relationships (from_id, entity_id);

CREATE UNIQUE INDEX IF NOT EXISTS idx_rel_unique
    ON curated_relationships (from_id, to_id, rel_type);

INSERT OR IGNORE INTO schema_version (version) VALUES (5);
";

pub const MIGRATION_V6: &str = "
INSERT OR IGNORE INTO schema_version (version) VALUES (6);
";

pub const MIGRATION_V9: &str = "
ALTER TABLE chunks ADD COLUMN content_hash TEXT NOT NULL DEFAULT '';

-- Partial unique index: dedup by real hash, but allow multiple placeholder
-- (empty) hashes per doc. Empty `content_hash` rows are pre-migration test
-- fixtures / backfill-skip rows; real ingest always writes a non-empty hash.
CREATE UNIQUE INDEX IF NOT EXISTS idx_chunks_doc_hash
    ON chunks(doc_id, content_hash) WHERE content_hash != '';

INSERT OR IGNORE INTO schema_version (version) VALUES (9);
";

pub const MIGRATION_V10: &str = "
-- Per-doc ingest history: documents.last_indexed is overwritten on every
-- re-ingest, so temporal questions ('when did X last change BEFORE today?')
-- were unanswerable. This table preserves one row per ingest attempt.
CREATE TABLE IF NOT EXISTS ingest_runs (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id  INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    run_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    outcome TEXT    NOT NULL CHECK(outcome IN ('indexed', 'error'))
);

CREATE INDEX IF NOT EXISTS idx_ingest_runs_doc_time
    ON ingest_runs (doc_id, run_at);

INSERT OR IGNORE INTO schema_version (version) VALUES (10);
";

pub const MIGRATION_V11: &str = "
-- Synthesis watermark columns: track which document hash was last
-- summarized by which model, so unchanged docs can be skipped.
ALTER TABLE documents ADD COLUMN synth_hash TEXT;
ALTER TABLE documents ADD COLUMN synth_model TEXT;
ALTER TABLE documents ADD COLUMN synth_at INTEGER;

CREATE INDEX idx_documents_dirty
    ON documents(status) WHERE synth_hash IS NULL;

-- Best-effort backfill: a doc whose most recent ingest attempt succeeded
-- predates watermarking entirely, so its current hash must have been what
-- was last synthesized. Mark it clean without pretending any model ran.
UPDATE documents
   SET synth_hash = hash,
       synth_model = 'pre-watermark'
 WHERE EXISTS (
     SELECT 1 FROM ingest_runs ir
      WHERE ir.doc_id = documents.id
        AND ir.outcome = 'indexed'
        AND ir.run_at = (
            SELECT MAX(ir2.run_at) FROM ingest_runs ir2
             WHERE ir2.doc_id = documents.id
         )
 );

INSERT OR IGNORE INTO schema_version (version) VALUES (11);
";

/// Heal-writer timestamp-unit migration. Two writers in `lib.rs` were writing
/// `deleted_at = unixepoch()` (seconds) while every other `llm_wiki_entries`
/// writer used milliseconds (`commit.rs:733`, `facts.rs:232`, etc.). This
/// migration multiplies any seconds-valued `deleted_at` by 1000 so the column
/// is uniformly milliseconds after the heal writers are fixed.
///
/// Boundary: `deleted_at < SEC_VS_MS_THRESHOLD` (1_000_000_000_000 = 2001-09-09
/// in ms). Every real-world row, present or future, is well past that in ms
/// or well below it in seconds, so the heuristic is safe. Idempotent: a
/// second run finds zero rows to update because the first run already pushed
/// all candidates above the threshold.
pub const MIGRATION_V12: &str = "
-- Promote seconds-valued soft-deletes to milliseconds so the timestamp-unit
-- audit (curated-thoughts-runwikiheal-bug-2026-08-26 §C) sees a single
-- convention across the column.
UPDATE llm_wiki_entries
   SET deleted_at = deleted_at * 1000
 WHERE deleted_at IS NOT NULL
   AND deleted_at < 1000000000000;

INSERT OR IGNORE INTO schema_version (version) VALUES (12);
";

pub const MIGRATION_V13: &str = "
-- Watchdog state. Spec: docs/superpowers/specs/2026-08-31-ingest-drain-stall-watchdog-design.md §2.4
-- Single-row mirror of the in-memory heartbeat, so worker state survives to
-- post-mortem and is readable by the headless CLI.
CREATE TABLE IF NOT EXISTS pipeline_heartbeat (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    epoch            INTEGER NOT NULL DEFAULT 0,
    seq              INTEGER NOT NULL DEFAULT 0,
    stage            TEXT    NOT NULL DEFAULT 'idle',
    subject          TEXT,
    stage_started_ms INTEGER NOT NULL DEFAULT 0,
    updated_ms       INTEGER NOT NULL DEFAULT 0
);
INSERT OR IGNORE INTO pipeline_heartbeat (id) VALUES (1);

-- One row per watchdog trip. Written BEFORE any recovery action (§3).
CREATE TABLE IF NOT EXISTS pipeline_stalls (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    tripped_ms    INTEGER NOT NULL,
    kind          TEXT    NOT NULL,   -- 'stage_stall' | 'drain_stall'
    stage         TEXT    NOT NULL,
    subject       TEXT,
    stalled_ms    INTEGER NOT NULL,
    heartbeat_seq INTEGER NOT NULL,
    epoch         INTEGER NOT NULL,
    pending_count INTEGER NOT NULL,
    embed_endpoint TEXT,
    gen_endpoint   TEXT,
    action        TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_pipeline_stalls_tripped ON pipeline_stalls(tripped_ms);

-- Strike ledger keyed by document path (§4.2).
CREATE TABLE IF NOT EXISTS stall_strikes (
    path        TEXT PRIMARY KEY,
    strikes     INTEGER NOT NULL DEFAULT 0,
    last_ms     INTEGER NOT NULL
);

INSERT OR IGNORE INTO schema_version (version) VALUES (13);
";

pub const MIGRATION_V14: &str = "
-- Single-row ledger for unattributed system strikes. Used when the stall is
-- caused by a shared local dependency (e.g. brain SQLite contention under
-- Committing/Deleting) so that no innocent document inherits blame (§4.2).
CREATE TABLE IF NOT EXISTS system_strikes (
    id       INTEGER PRIMARY KEY CHECK (id = 1),
    strikes  INTEGER NOT NULL DEFAULT 0,
    last_ms  INTEGER NOT NULL
);
INSERT OR IGNORE INTO system_strikes (id, strikes, last_ms) VALUES (1, 0, 0);

INSERT OR IGNORE INTO schema_version (version) VALUES (14);
";

pub const MIGRATION_V15: &str = "
-- Widen `documents.status` to admit 'pending_reindex'.
--
-- `queue_full_reindex` and `run_wiki_reembed` stage rows as 'pending_reindex'
-- when the pipeline channel is full, so the §5 sweep can re-enqueue them as a
-- forced rechunk. The V1 CHECK constraint never listed that value, so every
-- staging UPDATE failed with a constraint violation and the deferred work was
-- silently dropped — the exact data loss the deferral exists to prevent.
--
-- SQLite cannot ALTER a CHECK constraint, so the table is rebuilt with the
-- full column set as of V14: the V1 columns, the V11 synthesis watermark
-- (synth_hash/synth_model/synth_at) and the V13 quarantine stamp. Columns are
-- listed explicitly rather than via SELECT * so the copy does not depend on
-- the order the ALTERs appended them in. `idx_documents_dirty` is dropped
-- with the old table and recreated against the new one.
PRAGMA foreign_keys = OFF;

DROP INDEX IF EXISTS idx_documents_dirty;

CREATE TABLE documents_v15 (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    path            TEXT    NOT NULL UNIQUE,
    hash            TEXT    NOT NULL,
    tier            TEXT    NOT NULL CHECK(tier IN ('user_doc', 'wiki')),
    folder_rules_id INTEGER,
    last_indexed    INTEGER,
    status          TEXT    NOT NULL DEFAULT 'pending'
                    CHECK(status IN ('pending', 'pending_reindex', 'indexed', 'error', 'orphaned')),
    synth_hash      TEXT,
    synth_model     TEXT,
    synth_at        INTEGER,
    quarantined_at  INTEGER
);

INSERT INTO documents_v15
    (id, path, hash, tier, folder_rules_id, last_indexed, status,
     synth_hash, synth_model, synth_at, quarantined_at)
SELECT id, path, hash, tier, folder_rules_id, last_indexed, status,
       synth_hash, synth_model, synth_at, quarantined_at
  FROM documents;

DROP TABLE documents;
ALTER TABLE documents_v15 RENAME TO documents;

CREATE INDEX IF NOT EXISTS idx_documents_dirty
    ON documents(status) WHERE synth_hash IS NULL;

PRAGMA foreign_keys = ON;

INSERT OR IGNORE INTO schema_version (version) VALUES (15);
";

/// Tier as a stored dimension on wiki entries.
///
/// `'fact'` is anchor truth (the librarian must not propose modifications),
/// `'wisdom'` is curated and proposal-updatable, NULL is working/unclassified
/// — the posture of every entry that exists at migration time.
///
/// The CHECK is the invariant's floor. A bare `TEXT NULL` accepts any string,
/// and an entry with an out-of-vocabulary tier would carry no prompt semantics
/// and match no filter. Write boundaries validate the same set so callers get
/// a diagnostic instead of a constraint violation, but the database is the
/// authority. Every existing row is NULL, so no data pass is needed.
///
/// Spec: `2026-09-01-memory-architecture-intent-implementation-design.md` §3.1.
pub const MIGRATION_V16: &str = "
ALTER TABLE llm_wiki_entries
    ADD COLUMN tier TEXT NULL
    CHECK (tier IN ('fact', 'wisdom') OR tier IS NULL);

CREATE INDEX IF NOT EXISTS idx_llm_wiki_entries_tier
    ON llm_wiki_entries(tier) WHERE tier IS NOT NULL;

INSERT OR IGNORE INTO schema_version (version) VALUES (16);
";

/// V18: CT-owned evidence storage for librarian-inferred facts (issue #186).
///
/// Structured evidence moves out of `llm_wiki_entries.source_ref` — which the
/// JS engine's `setup()` rewrites unconditionally through `normalizeSourceRef`,
/// destroying any JSON in it — and into this table, which the engine never
/// touches. `source_ref` keeps only a normalizer-idempotent token.
///
/// The `json_valid` CHECK is the guardrail: JSON is universally required in
/// this column, so any future mangling fails loudly at write time instead of
/// silently corrupting provenance.
///
/// The FK CASCADE documents intent only. SQLite enforces foreign keys per
/// connection (`PRAGMA foreign_keys=ON`) and brain.db has several connections
/// whose pragma state we do not control, so every deletion path issues an
/// explicit paired `DELETE FROM librarian_evidence`. See spec §2.1.
/// V18 DDL only — deliberately carries **no** schema_version stamp. The V18
/// one-shot repair (connection.rs) runs after this DDL and stamps version 18
/// itself, so a crash mid-repair leaves the database unstamped and the next
/// open re-enters the migration and retries. Every statement here is
/// idempotent (`IF NOT EXISTS`) to make that re-entry safe. Spec §2.5.
pub const MIGRATION_V18: &str = "
CREATE TABLE IF NOT EXISTS librarian_evidence (
  entry_id      TEXT PRIMARY KEY REFERENCES llm_wiki_entries(id) ON DELETE CASCADE,
  proposal_id   TEXT NOT NULL,
  evidence_json TEXT NOT NULL CHECK(json_valid(evidence_json)),
  unanchored    INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  adjudication_hold INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS librarian_evidence_proposal_idx
  ON librarian_evidence(proposal_id);
";

/// V19 — repair `llm_wiki_edges.created_at` (issue #191).
///
/// The commit path wrote epoch **seconds** into a column every other writer
/// filled with **milliseconds**, so time-windowed queries assuming ms silently
/// missed every recent edge. The writer is fixed; this converts the rows it
/// already wrote.
///
/// Idempotent for the production data range: any realistic seconds-epoch
/// value (today ~1.7e9) is multiplied once and lands at or above
/// `SEC_VS_MS_THRESHOLD`, so a crash-and-retry or a double-applied replica
/// finds no match and leaves the row alone. `created_at > 0` leaves the
/// "no timestamp" sentinel alone.
///
/// Bounded behavior for sub-1e9 values: a row in `(0, 1e9)` (ancient
/// seconds-epoch or a test fixture) is still below the threshold after one
/// multiplication, so a retry matches it again. Each application multiplies
/// by 1000 while the value stays below the threshold, so the value converges
/// upward and then stops:
///
/// * **At most four applications.** The smallest positive value is 1, and
///   `1 * 1000^4 == SEC_VS_MS_THRESHOLD`; every larger value needs fewer.
/// * **It lands in `[1e12, 1e15)`, not at the threshold.** The final
///   application starts from a value below 1e12, so the result is below
///   1e15 — 999 converges to 9.99e14, not to `SEC_VS_MS_THRESHOLD`. Only
///   exact powers of 1000 land on the threshold itself.
/// * **It cannot overflow.** 1e15 is four orders of magnitude below
///   `i64::MAX`, for any starting value the `WHERE` admits.
///
/// The first applications are *not* idempotent — only the converged value is
/// stable. Production data is never in this band;
/// `v19_converges_for_tiny_values` in `tests/okf_migration.rs` pins each
/// claim above. Spec §2.5.
///
/// The literal below is `SEC_VS_MS_THRESHOLD` — twelve zeros, 2001-09-09 in
/// ms. SQLite cannot read the Rust constant, so the two are pinned together
/// by `v19_literal_matches_the_threshold_constant` in
/// `tests/okf_migration.rs`. Changing one without the other is the failure
/// that test exists to catch.
pub const MIGRATION_V19: &str = "
UPDATE llm_wiki_edges
   SET created_at = created_at * 1000
 WHERE created_at > 0
   AND created_at < 1000000000000;
";

/// Human Verification Gate (hvg): nullable reviewer stamp on
/// `curated_proposals`. Written only by `resolve_proposal` when a human
/// decision names its reviewer; the automatic path leaves it NULL, and every
/// row that predates this migration reads back NULL for the same reason —
/// the ALTER appends the column without touching stored rows.
///
/// Unlike the CREATE TABLE / UPDATE migrations above, ALTER TABLE ADD COLUMN
/// has no `IF NOT EXISTS` and is not idempotent: a crash after the ALTER but
/// before the version stamp replays the statement and fails with a loud
/// duplicate-column error. That failure is deliberate — matching the V13
/// "documents predates this migration" precedent, a loud error at open beats
/// silently skipping a migration whose effects were already applied. The
/// apply site in `connection.rs` therefore stamps LAST, not inside the
/// constant.
pub const MIGRATION_V21: &str = "
ALTER TABLE curated_proposals ADD COLUMN reviewed_by TEXT;
";

/// V23 — deleted-source provenance for pending proposals (issue #211 spec D2).
///
/// Idempotent DDL executed on EVERY `migrate()` call, not gated on
/// `version < 23`. The stamp is separate and gated on V22 having stamped:
/// see the apply site in `connection.rs`.
pub const DELETED_SOURCES_DDL: &str = "
CREATE TABLE IF NOT EXISTS curated_proposal_deleted_sources (
    proposal_id TEXT    NOT NULL REFERENCES curated_proposals(id) ON DELETE CASCADE,
    doc_path    TEXT    NOT NULL,
    doc_hash    TEXT    NOT NULL,
    role        TEXT    NOT NULL CHECK(role IN ('trigger','evidence')),
    deleted_at  INTEGER NOT NULL,
    PRIMARY KEY (proposal_id, doc_path)
);
CREATE INDEX IF NOT EXISTS idx_curated_proposal_deleted_sources_hash
    ON curated_proposal_deleted_sources(doc_hash);
";

/// #346 W8.1 contradiction log. Unlike its neighbours it carries NO
/// `schema_version` stamp: it is the ungated, idempotent `0003` DDL.
pub const MIGRATION_V27: &str = include_str!("migrations/0003_contradiction_log.sql");

/// V26 — ontology node-type gate wave-1 tables (spec
/// `2026-10-03-ontology-node-type-gate-and-heal-design.md` §2.9.1/§3).
///
/// Three CT-owned tables, one per wave-1 concern:
///
/// * `entity_type_origin` — the degrade/import ORIGIN LEDGER (R2.4.6,
///   plan-p6-m5 chose the ledger-table option over a column). Every degrade
///   and every bundle-imported fallback landing records the entity's
///   original label here so heal can surface origin-tagged rows and a
///   stale-hash off entity never silently climbs to a strict rung and gets
///   retyped (the D8 case). `source_directory` sits beside the original
///   label because R2.3.5's off-sourced mint record needs the directory:
///   without it the stale-hash climb above is undetectable. Nullable — a
///   bundle-imported fallback has no source directory. `original_type` is
///   nullable too (spec r21): NULL means no label was supplied (a bundle
///   carries no graph type), never `''` or a sentinel a reader could take
///   for a real label. `reason` says why the row exists — one of
///   [`OriginReason`]; writers go through that enum, and there is no SQL
///   CHECK so adding a reason never needs a table rebuild. Rows are
///   first-origin-wins (`INSERT OR IGNORE`): later transitions never
///   overwrite an entity's origin.
/// * `entity_redirects` — merge-duplicates loser→survivor redirects
///   (R2.7.5). One row per loser (`entity_id` PK; chain compression keeps
///   it pointing at the FINAL survivor); the loser row itself stays live in
///   `curated_entities` and is excluded by readers, never dropped.
/// * `ct_entity_optouts` — deliberate entity-level opt-outs (r6-M5/r12-M1:
///   a TABLE, never a manifest-row column or a `manifest_json` key — the
///   engine UPSERTs manifest rows in place today but is versioned
///   independently, and a future `INSERT OR REPLACE` there would silently
///   reset any CT column). A row here is rung 1(a) of the ordered skip
///   rule: checked FIRST, SKIP.
/// * `manifest_ensure_memo` — `ensure_manifest_vocabulary` (Task 2)
///   idempotency memo, keyed `(entity_id, sha256(manifest_json))` and
///   recorded ONLY after the write commits (r11-m4: an in-transaction memo
///   + rollback would leave the row un-ensured but memo-marked until
///     restart).
/// * the `live_entities` VIEW (Task 7, R2.7.5 r21) — the one shared
///   read-side exclusion of redirected merge losers; see the DDL below.
///
/// Deliberately NO foreign keys to `curated_entities`: redirect losers and
/// origin records must be insertable/deletable in any order across
/// connections whose `PRAGMA foreign_keys` state CT does not control (the
/// same reason `librarian_evidence` pairs every cascade with explicit
/// deletes), and `clear_vault_tables` deletes these tables alongside —
/// not after — their parent rows.
///
/// Like V23/V24/V25, this DDL runs UNGATED on every `migrate()` call and
/// carries no version stamp: the stamp is written by the apply site in
/// `connection.rs`, gated on V22 having stamped. All statements are
/// idempotent (`IF NOT EXISTS`), so the every-open replay is free.
pub const MIGRATION_V26: &str = "
CREATE TABLE IF NOT EXISTS entity_type_origin (
    entity_id        TEXT PRIMARY KEY,
    original_type    TEXT,
    reason           TEXT NOT NULL,
    source_directory TEXT,
    recorded_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS entity_redirects (
    entity_id   TEXT PRIMARY KEY,
    merged_into TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

-- Cluster expansion (`cluster_ids`, every cluster-closed read) walks
-- redirects BY SURVIVOR; without this every call scans the table.
CREATE INDEX IF NOT EXISTS idx_entity_redirects_merged_into
    ON entity_redirects(merged_into);

-- The shared source-resolution core (`resolve_source_core`) looks chunks up
-- by content_hash alone, per evidence entry, from the heal scan and from
-- the edge gate inside the commit write lock; `idx_chunks_doc_hash` leads
-- with doc_id and cannot serve it.
CREATE INDEX IF NOT EXISTS idx_chunks_content_hash ON chunks(content_hash);

CREATE TABLE IF NOT EXISTS ct_entity_optouts (
    entity_id  TEXT PRIMARY KEY,
    reason     TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS manifest_ensure_memo (
    entity_id      TEXT NOT NULL,
    manifest_hash  TEXT NOT NULL,
    recorded_at    INTEGER NOT NULL,
    PRIMARY KEY (entity_id, manifest_hash)
);

-- Task 7 (spec R2.7.5 r21): the ONE shared read-side exclusion predicate.
-- `live_entities` = curated_entities rows with no entity_redirects row; it
-- does NOT filter deleted_at (readers keep their own archived-row rules --
-- get_entity deliberately returns archived detail). Every READER selects
-- from live_entities; writers and the few readers that must see redirected
-- rows (redirect resolution, the merge sweep, clear_vault_tables, edge
-- endpoint-liveness) keep the base table -- pinned by the source-scan test
-- in db::redirect_scan.
CREATE VIEW IF NOT EXISTS live_entities AS
SELECT ce.*
FROM curated_entities ce
WHERE NOT EXISTS (
    SELECT 1 FROM entity_redirects r WHERE r.entity_id = ce.id
);
";

/// The complete stored-tier vocabulary for `llm_wiki_entries.tier`.
///
/// The V16 CHECK is the database-level floor; this is the same set expressed
/// once for every write boundary above it, so a caller gets a diagnostic
/// instead of a constraint violation. Adding a tier means editing the CHECK in
/// [`MIGRATION_V16`] and this slice together — nothing else hard-codes the set.
pub const VALID_TIERS: &[&str] = &["fact", "wisdom"];

/// Whether `tier` is a value the V16 CHECK will admit as non-NULL.
///
/// NULL (working/unclassified) is represented by `Option::None` at every
/// boundary rather than by a string, so it is deliberately not a member here.
pub fn is_valid_tier(tier: &str) -> bool {
    VALID_TIERS.contains(&tier)
}

/// Why an `entity_type_origin` row exists (spec R2.4.6). The single
/// writer-side owner of the `reason` column's vocabulary — the column has no
/// SQL CHECK, so this enum is the only thing standing between a writer and an
/// unknown reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginReason {
    /// The gate degraded an undeclared label to `fallback_node_type`.
    Degraded,
    /// A bundle import landed a label-less entity as the fallback.
    UnlabeledLanding,
    /// The gate SKIPped: the mint landed ungated (its own label, or the
    /// `'concept'` literal when it had none), or the mint's mode came from
    /// an `off` `folder_ontology` entry.
    GateSkipped,
    /// Heal applied a signed alias. A reversibility record, never drift.
    AliasRetype,
    /// An approved queue item retyped the entity. A reversibility record,
    /// never drift.
    QueueRetype,
}

impl OriginReason {
    pub const ALL: [OriginReason; 5] = [
        OriginReason::Degraded,
        OriginReason::UnlabeledLanding,
        OriginReason::GateSkipped,
        OriginReason::AliasRetype,
        OriginReason::QueueRetype,
    ];

    /// The stored `reason` value.
    pub fn as_str(self) -> &'static str {
        match self {
            OriginReason::Degraded => "degraded",
            OriginReason::UnlabeledLanding => "unlabeled_landing",
            OriginReason::GateSkipped => "gate_skipped",
            OriginReason::AliasRetype => "alias_retype",
            OriginReason::QueueRetype => "queue_retype",
        }
    }

    /// Inverse of [`OriginReason::as_str`]; `None` for an unknown value.
    pub fn parse(stored: &str) -> Option<OriginReason> {
        Self::ALL.into_iter().find(|r| r.as_str() == stored)
    }
}

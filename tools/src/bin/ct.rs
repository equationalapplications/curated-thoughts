use anyhow::{bail, Result};
use clap::{ArgGroup, CommandFactory, FromArgMatches, Parser, Subcommand};
use curated_thoughts_tools::cli_common::{self, print_json, redact_home};
use serde_json::json;
use std::path::PathBuf;

/// `ct` — headless CLI for Curated Thoughts brains.
#[derive(Parser)]
struct Ct {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Vault + database summary.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Semantic search over indexed chunks.
    Search {
        query: String,
        #[arg(long, default_value_t = 5)]
        k: usize,
        #[arg(long)]
        json: bool,
    },
    /// Recall context for a prompt (chunks + wiki entries).
    Recall {
        query: String,
        #[arg(long, default_value_t = 5)]
        k: usize,
        #[arg(long)]
        json: bool,
    },
    /// Search code chunks (ast strategies only).
    Code {
        query: String,
        #[arg(long, default_value_t = 5)]
        k: usize,
        #[arg(long)]
        json: bool,
    },
    /// Knowledge-graph lookups around a symbol.
    Graph {
        symbol: String,
        #[arg(long, value_enum, default_value = "both")]
        dir: cli_common::GraphDir,
        #[arg(long, default_value_t = 1)]
        hops: u32,
        #[arg(long)]
        json: bool,
    },
    /// Wiki entry operations.
    Wiki {
        #[command(subcommand)]
        cmd: WikiCmd,
    },
    /// Ontology configuration (spec 2026-10-03 §2.11).
    Ontology {
        #[command(subcommand)]
        cmd: OntologyCmd,
    },
    /// Librarian evidence operations (#186 provenance).
    Evidence {
        #[command(subcommand)]
        cmd: EvidenceCmd,
    },
    /// Curated proposal operations (read-only).
    Proposals {
        #[command(subcommand)]
        cmd: ProposalsCmd,
    },
    /// Ingest the vault into the brain database (write; requires --yes).
    Ingest {
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
        /// Approve every pending symlink before ingesting. For scripted
        /// setups only — this bypasses the per-link review, though never the
        /// non-approvable deny rules.
        #[arg(long)]
        trust_new_links: bool,
    },
    /// Wisdom deposit operations (the sanctioned agent write path; INTENT rule 1).
    Wisdom {
        #[command(subcommand)]
        cmd: WisdomCmd,
    },
    /// Librarian operations.
    Librarian {
        #[command(subcommand)]
        cmd: LibrarianCmd,
    },
    /// Report what reconcile would repair (read-only; no writes).
    Drift {
        #[arg(long)]
        json: bool,
    },
    /// Soft-delete wiki entries whose source references are demonstrably
    /// ungrounded (write; requires --yes). The REAL reconcile command (D14);
    /// `ct heal` remains as a deprecated non-breaking alias (`ReconcileAlias`).
    Reconcile {
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
        /// Confirm the drift report's echoed old hash and proceed with
        /// retypes/remaps + watermark storage (requires --yes). The drift
        /// gate scopes to the ONTOLOGY repair section, which lives on its
        /// own subcommand (`ct ontology-repair`) since the D14 split; the
        /// flag stays parse-identical here for script compatibility.
        #[arg(long, requires = "yes", conflicts_with = "waive_drift")]
        confirm_drift: Option<String>,
        /// Acknowledge the drift report and proceed WITHOUT retypes,
        /// remaps, or watermark storage (requires --yes). See
        /// --confirm-drift: the drift gate scopes to `ct ontology-repair`.
        #[arg(long, requires = "yes")]
        waive_drift: Option<String>,
        /// Task 10 (spec §10): delete the breaker epoch timestamp, the shared
        /// spent counter and both `breaker_L_*` keys (one IMMEDIATE
        /// transaction) and exit WITHOUT running the reconcile — the operator
        /// surface for a tripped breaker (requires --yes).
        #[arg(long, requires = "yes", conflicts_with = "allow_bulk")]
        reset_breaker: bool,
        /// Task 10 (spec §10): skip the bulk-deletion breaker for THIS one
        /// run — the only sanctioned way to run a full-population pass after
        /// investigating (requires --yes).
        #[arg(long, requires = "yes")]
        allow_bulk: bool,
    },
    /// Run the ontology repair pass ALONE (D14 split): census + drift gate +
    /// ontology writes, exactly the section the former combined `ct heal`
    /// ran after the source sweep (write; requires --yes).
    OntologyRepair {
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
        /// Confirm the drift report's echoed old hash and proceed with
        /// retypes/remaps + watermark storage (requires --yes).
        #[arg(long, requires = "yes", conflicts_with = "waive_drift")]
        confirm_drift: Option<String>,
        /// Acknowledge the drift report and proceed WITHOUT retypes,
        /// remaps, or watermark storage (requires --yes).
        #[arg(long, requires = "yes")]
        waive_drift: Option<String>,
    },
    /// DEPRECATED alias for `ct reconcile` (D14): prints a deprecation
    /// notice on stderr, then runs the pre-split combined behavior (source
    /// sweep + ontology repair section, the exact former `ct heal` output)
    /// so existing scripts keep working.
    #[command(name = "heal")]
    ReconcileAlias {
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
        /// Confirm the drift report's echoed old hash and proceed with
        /// retypes/remaps + watermark storage (requires --yes).
        #[arg(long, requires = "yes", conflicts_with = "waive_drift")]
        confirm_drift: Option<String>,
        /// Acknowledge the drift report and proceed WITHOUT retypes,
        /// remaps, or watermark storage (requires --yes).
        #[arg(long, requires = "yes")]
        waive_drift: Option<String>,
        /// Task 10 (spec §10): delete the breaker epoch timestamp, the shared
        /// spent counter and both `breaker_L_*` keys (one IMMEDIATE
        /// transaction) and exit WITHOUT running the reconcile — the operator
        /// surface for a tripped breaker (requires --yes).
        #[arg(long, requires = "yes", conflicts_with = "allow_bulk")]
        reset_breaker: bool,
        /// Task 10 (spec §10): skip the bulk-deletion breaker for THIS one
        /// run — the only sanctioned way to run a full-population pass after
        /// investigating (requires --yes).
        #[arg(long, requires = "yes")]
        allow_bulk: bool,
    },
    /// Reindex operations (issue #271 Task 12): repair stale/NULL-key
    /// candidate docs from stored chunk text.
    Reindex {
        #[command(subcommand)]
        cmd: ReindexCmd,
    },
    /// Approve, list, or revoke symlinks the ingest walker may follow.
    Trust {
        /// Vault-relative path of the symlink, e.g. `documents/specs`.
        link: Option<String>,
        /// Print the current ledger and exit.
        #[arg(long)]
        list: bool,
        /// Remove an approval by link path.
        #[arg(long)]
        revoke: Option<String>,
    },
    /// Run the headless vault watcher (foreground daemon).
    Watch {
        /// Run in bounded watchdog mode (exit after --once-timeout; default
        /// 60s). The runtime exits on timeout alone — there is no idle
        /// early-exit; without events the watcher idles for the full
        /// timeout window. CodeRabbit review on PR #96.
        #[arg(long)]
        once: bool,
        /// Emit structured JSON event lines to stdout (one per event). Use
        /// 2>/dev/null or `--stderr` redirection only for human-readable
        /// mode. Schema: {"kind": "<start|added|modified|removed|error|shutdown>",
        /// "path": "<absolute>", "ts_ms": <i64 unix millis>}.
        #[arg(long)]
        json: bool,
        /// Maximum time to wait in --once mode (default 60s). Format: e.g. "60s", "5m", "500ms".
        #[arg(long, value_parser = parse_secs)]
        once_timeout: Option<std::time::Duration>,
        /// Run as a foreground daemon (the only mode in v1; flag exists for spec parity + future systemd use).
        // TODO(phase3): `foreground` is a no-op in v1 — daemon is always foreground.
        // Future: --background spawns a detached systemd-style service.
        #[arg(long)]
        foreground: bool,
    },
}

/// Parse a human-friendly duration string ("60s", "5m", "500ms", "2h") into a
/// `std::time::Duration`. Used by the `watch --once-timeout` flag so we don't
/// pull in the `humantime` crate just for one flag.
fn parse_secs(s: &str) -> Result<std::time::Duration, String> {
    let s = s.trim();
    if let Some(num) = s.strip_suffix("ms") {
        num.parse::<u64>()
            .map(std::time::Duration::from_millis)
            .map_err(|e| format!("invalid ms: {e}"))
    } else if let Some(num) = s.strip_suffix('s') {
        num.parse::<u64>()
            .map(std::time::Duration::from_secs)
            .map_err(|e| format!("invalid s: {e}"))
    } else if let Some(num) = s.strip_suffix('m') {
        num.parse::<u64>()
            .map(|n| std::time::Duration::from_secs(n * 60))
            .map_err(|e| format!("invalid m: {e}"))
    } else if let Some(num) = s.strip_suffix('h') {
        num.parse::<u64>()
            .map(|n| std::time::Duration::from_secs(n * 3600))
            .map_err(|e| format!("invalid h: {e}"))
    } else {
        Err(format!(
            "unrecognized duration format: {s:?} (use 60s, 5m, 500ms, 2h)"
        ))
    }
}

#[derive(Subcommand)]
enum WikiCmd {
    List {
        #[arg(long)]
        json: bool,
    },
    /// Print full wiki row(s) for an entity id (body included).
    Get {
        entity_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Hard-delete wiki entries by source_ref (incident cleanup).
    Forget {
        /// Exact source_ref to delete. Repeatable.
        #[arg(long = "ref", value_name = "REF", action = clap::ArgAction::Append)]
        refs: Vec<String>,
        /// Anchored prefix; resolved to exact refs before deleting.
        #[arg(long, value_name = "PREFIX")]
        like: Option<String>,
        /// Print what would be deleted without writing.
        #[arg(long)]
        dry_run: bool,
        /// Confirm the destructive write.
        #[arg(long)]
        yes: bool,
    },
    /// Sweep edges whose `edge_type` is not declared by the entity's strict
    /// ontology manifest (spec §4 trigger (c)). Refuses without `--yes` so a
    /// mistyped intent never silently deletes live rows. Also carries the
    /// §2.10 node-type extension: a node-type drift pass over the same
    /// resolved vocabulary + alias table `ct reconcile` uses (report-only; with
    /// `--yes` the pass applies).
    Sweep {
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
    },
    /// ONE-TIME duplicate merge sweep (spec §2.7): group live entities by
    /// punctuation-normalized name, demote losers behind `merged_into`
    /// redirects. Report-only without `--yes`; refuses until `ct ontology-repair --yes`
    /// has run the signed-alias remap. Same `--confirm-drift`/`--waive-drift`
    /// FINAL-RULE flags as `ct ontology-repair`; the merge never writes the watermark.
    MergeDuplicates {
        /// Confirm the destructive merge.
        #[arg(long)]
        yes: bool,
        /// Confirm the drift report's echoed old hash and proceed (requires --yes).
        #[arg(long, requires = "yes", conflicts_with = "waive_drift")]
        confirm_drift: Option<String>,
        /// Acknowledge the drift report and proceed without watermark storage
        /// (requires --yes).
        #[arg(long, requires = "yes")]
        waive_drift: Option<String>,
    },
}

#[derive(Subcommand)]
enum OntologyCmd {
    /// Set an ontology mode target (spec §2.11). Bare `--mode` (no --entity,
    /// no --dir) writes the host-wide `ingest.ontology_default` config
    /// default; `--dir <prefix>` writes the `ingest.folder_ontology` config
    /// map; `--entity <id>` targets one entity — `--mode off` writes a
    /// deliberate `ct_entity_optouts` row, `--mode strict` DELETES that row
    /// in the same transaction as a strict manifest-ROW write whose
    /// `node_types` + `fallback_node_type` are copied verbatim from the
    /// resolved `tier_fact` manifest (r13-MAJOR-2 / r13-m4). `--fallback
    /// <type>` writes `fallback_node_type` into the target manifest
    /// (`tier_fact` unless `--entity` names one). One target per invocation:
    /// `--entity` and `--dir` are mutually exclusive.
    Set {
        /// `off` or `strict`. Optional when only `--fallback` is being set.
        #[arg(long)]
        mode: Option<String>,
        #[arg(long, conflicts_with = "dir")]
        entity: Option<String>,
        #[arg(long)]
        dir: Option<String>,
        #[arg(long)]
        fallback: Option<String>,
    },
}

#[derive(Subcommand)]
enum ProposalsCmd {
    List {
        #[arg(long)]
        json: bool,
    },
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Interactive review of the pending queue (hvg): y approve / n reject /
    /// d detail / s skip / q quit. Approvals resolve at AGENT tier and stamp
    /// reviewed_by (the `user_confirmed` human stamp is app-only, spec
    /// §3.7-A); rejects record a reason. Gate refusals and resolutions log
    /// best-effort to `curated_agent_log` (routed-guard refusals are not
    /// logged — spec §7.6 item 5). Nothing commits without an explicit y —
    /// the human verification gate.
    Review,
    /// Export resolved proposals (status rejected or partial) as label packs.
    /// Read-only: opens brain.db with SQLITE_OPEN_READ_ONLY, never migrates.
    #[command(group(ArgGroup::new("mode").required(true).args(["list", "out"])))]
    Harvest {
        /// Print one summary line per proposal. No paths, no text.
        #[arg(long, conflicts_with = "out")]
        list: bool,
        /// Write one pack per proposal into DIR. DIR must be outside every
        /// git working tree and outside the vault (spec §6.2).
        #[arg(long, value_name = "DIR", conflicts_with = "list")]
        out: Option<PathBuf>,
        /// Only this proposal. Repeatable.
        #[arg(long = "id", value_name = "PROPOSAL_ID", conflicts_with = "since")]
        ids: Vec<String>,
        /// Also export agent-tier reviews (any non-null reviewed_by other than
        /// desktop-ui). For inspection only; never the default (owner OQ-5).
        #[arg(long)]
        include_agent_reviews: bool,
        /// Only proposals with resolved_at at or after 00:00 UTC on this date.
        #[arg(long, value_name = "YYYY-MM-DD", conflicts_with = "ids")]
        since: Option<String>,
    },
}

#[derive(Subcommand)]
enum EvidenceCmd {
    /// Re-run the V20 unanchored-evidence re-grade (export + purge).
    /// Idempotent; the same lib fn the V20 migration gate calls.
    Regrade {
        /// Confirm the destructive write (export + purge).
        #[arg(long)]
        yes: bool,
        /// Task 10 (spec §10): skip the bulk-deletion breaker for THIS one
        /// run (requires --yes).
        #[arg(long, requires = "yes")]
        allow_bulk: bool,
    },
    /// Re-anchor dead evidence hashes to current chunks by quote-text match.
    /// Recovery for boundary-shift orphaning (hash binds text+path+position):
    /// the quote and chunks are NORMALIZED (case, whitespace, punctuation);
    /// the full normalized quote living in exactly one current chunk anchors
    /// there, else a >=60-char normalized prefix match is used with the
    /// quote's tail breaking ties — unresolved ties stay flagged, never
    /// guessed. The content_hash/chunk_id are rewritten and, if the row
    /// grounds, its `unanchored` flag cleared — pulling entries back from
    /// the nightly reconcile's soft-delete path. Flag dispositions follow the
    /// adjudication class: unresolved-only rows are flagged `unanchored = 1`
    /// for the regrade flow; ambiguous/drift rows are kept CLEAR of regrade's
    /// purge scan. Rows are only UPDATED, never deleted, but it is still a
    /// brain write: without --yes it prints the dry-run summary only.
    ReAnchor {
        /// Confirm the write (hash rewrites + flag hand-offs 0→1, flag
        /// clears 1→0, and adjudication-hold set/clear writes).
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum LibrarianCmd {
    /// Run the Active Librarian over indexed documents (write; requires --yes).
    Run {
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
        /// Re-run every document, bypassing the synthesis watermark gate.
        #[arg(long)]
        force: bool,
    },
    /// Set Librarian guidance, folder tiers, or the ontology schema (spec
    /// 2026-11-28-deposit-kind-guidance §D). Validates every value BEFORE it
    /// writes anything; a refusal leaves config.json byte-unchanged; a
    /// degraded or tied config refuses exactly like `ct ontology set`.
    /// Privacy: guidance goes to the generation provider on every call —
    /// hold no secrets in it. Diagnostics print length + source, never text.
    Set {
        /// Brain-wide guidance text (trimmed; empty/whitespace-only counts
        /// as unset and is refused as a no-op).
        #[arg(long)]
        guidance: Option<String>,
        /// Read the guidance text from a UTF-8 file (trimmed). Same
        /// validation as `--guidance`.
        #[arg(long, value_name = "PATH")]
        guidance_file: Option<String>,
        /// Vault-relative folder prefix: scope the text form to a
        /// per-folder entry, or (with --clear) remove that folder's entry.
        #[arg(long)]
        dir: Option<String>,
        /// Remove guidance — brain-wide, or per-folder with --dir.
        #[arg(long)]
        clear: bool,
        /// `<prefix>=<full|chunks-only|none>`; repeatable. Writes
        /// `ingest.folder_tiers` through the same key validation as
        /// `folder_ontology`.
        #[arg(long = "tier", value_name = "PREFIX=TIER", action = clap::ArgAction::Append)]
        tiers: Vec<String>,
        /// Ontology schema selection (`schema-org`|`schema-software-org`|
        /// `emergent`|`off`). Writes top-level `ontology.schema` — the same
        /// target the Desktop settings writer uses, one writer discipline
        /// shared with `ct ontology set`. Note: this write DOES enter
        /// `ontology_config_watermark_hash` when `ontology_default` is
        /// absent and fires a drift report on the next pass.
        #[arg(long)]
        schema: Option<String>,
        /// Print the resulting settings: length, source and a hash per
        /// guidance entry — NEVER the text.
        #[arg(long)]
        json: bool,
        /// Confirm the write; without it only the plan is printed.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum ReindexCmd {
    /// Re-embed the STORED CHUNKS of every stale/NULL-key candidate doc
    /// directly from the DB (spec 2026-10-09-issue271 §6 repair path): no
    /// file read, no status/tier precondition, no stamp. Per doc ONE
    /// IMMEDIATE transaction covers the in-place vector updates and the
    /// `documents.embed_key` write; the chunk-id set is re-checked under
    /// the lock (swap-race rule; a mismatch skips the doc — the next run
    /// retries). Exit 0; per-doc verdicts + final coverage.
    RepairEmbedKey {
        /// Repair every stale/NULL-key candidate doc (the current and only
        /// selection).
        #[arg(long)]
        stale: bool,
    },
    /// Bootstrap (spec 2026-10-09-issue271 §6): copy the live DB to a scratch
    /// file, rechunk every doc CHUNK-ONLY under the current binary, and —
    /// iff every live evidence hash ref resolves on the scratch rechunk AND
    /// every gate-eligible entry stays hop-resolvable — write the
    /// CHUNKER-ONLY stamp (`llm_wiki_meta`.`reindex_stamp` =
    /// `CHUNKER_FINGERPRINT`) to the LIVE DB. A chunker bump FAILS the
    /// check (the rechunk must be LOSSLESS) and writes no stamp. Sampled
    /// backfill: per chunk-bearing doc the FIRST + LAST chunk are
    /// re-embedded from STORED CHUNK TEXT and matched by cosine ≥ 1−1e−3;
    /// on match `documents.embed_key` is backfilled under a GUARDED
    /// per-doc IMMEDIATE transaction (r28-m6 chunk-set + key re-check;
    /// `--dry-run` runs the SAME analysis (sample, scratch rechunk, lossless
    /// checks, per-doc verdicts) with ALL live writes suppressed: nothing is
    /// written to either DB, the stamp/refusal outcome is printed as WOULD-be.
    /// Per-doc verdicts + final candidate-set coverage; exit 0 or 1.
    VerifyScratch {
        /// Print-only: no stamp, no embed_key, nothing on either DB.
        #[arg(long)]
        dry_run: bool,
    },
}
#[derive(Subcommand)]
enum WisdomCmd {
    /// Append-only deposit of a fact file under immutable-source-files/agents/.
    Deposit {
        /// Vault-relative path under immutable-source-files/agents/ (supersessions/ refused here).
        #[arg(long)]
        path: String,
        /// Fact title (becomes the file's H1).
        #[arg(long)]
        title: String,
        /// Fact body.
        #[arg(long)]
        body: String,
        /// Optional tags (repeatable).
        #[arg(long = "tag")]
        tags: Vec<String>,
        /// Optional ABSOLUTE path of the checkout this deposit concerns;
        /// resolved against the configured wisdom.areas_paths roots and
        /// rendered as a `hub:` frontmatter key. Relative paths are resolved
        /// against the current directory.
        #[arg(long = "repo-path")]
        repo_path: Option<String>,
        /// Optional statement kind (rule|decision|lesson|trap); rendered as a
        /// `kind:` frontmatter key. Absent means untyped.
        #[arg(long)]
        kind: Option<String>,
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
    },
    /// Ingest state of one deposited file (by vault-relative path).
    Status {
        path: String,
        #[arg(long)]
        json: bool,
    },
    /// Propose superseding an existing fact (writes a supersession deposit).
    ProposeSupersession {
        /// Target fact's librarian source_ref token (exactly one of --ref/--fact-id).
        #[arg(long = "ref")]
        target_ref: Option<String>,
        /// Target fact id (exactly one of --ref/--fact-id).
        #[arg(long = "fact-id")]
        fact_id: Option<String>,
        #[arg(long)]
        title: String,
        #[arg(long)]
        body: String,
        #[arg(long)]
        reason: String,
        /// Correction note: who gave the correction. The three attribution
        /// flags come together or not at all.
        #[arg(long, requires_all = ["attribution_kind", "attribution_source"])]
        attributed_speaker: Option<String>,
        /// verbatim | restated_at_direction.
        #[arg(long, requires = "attributed_speaker")]
        attribution_kind: Option<String>,
        /// Source handle, e.g. discord:123.
        #[arg(long, requires = "attributed_speaker")]
        attribution_source: Option<String>,
        /// Confirm the write.
        #[arg(long)]
        yes: bool,
    },
    /// List deposits without librarian evidence (read-only; never in recall).
    Pending {
        #[arg(long)]
        json: bool,
    },
    /// Relevance-gated match of wisdom facts (writes no facts; appends a
    /// best-effort audit row when it delivers) against a message
    /// OR an activity target (issues #265 + #282; consumer: CTI live
    /// delivery). The message goes after `--`; an activity target goes in
    /// `--path=`/`--command=`/`--pattern=` (exactly one of the four — the
    /// `activity_target` group owns the rule). Callers MUST use the `=`
    /// form for activity targets so values beginning with `-` stay
    /// unambiguous (caller convention, not enforceable).
    Match {
        #[arg(long)]
        json: bool,
        /// Most relevance-gated entries to return (clamped to 0..=10; corrections are extra).
        #[arg(long, default_value_t = 2)]
        max: usize,
        /// Fact id already in the caller's context (repeatable; use the --exclude=<id> form).
        #[arg(long = "exclude", value_parser = parse_fact_id, action = clap::ArgAction::Append)]
        exclude: Vec<String>,
        /// Force the two-stage retrieval path (issue #271 §5). Mutually
        /// exclusive with --single-stage. Until the calibrated two-stage
        /// floors land (Task 15), this degrades to the v1 path with the
        /// seven-field `wisdom_two_stage_audit` stderr line. On an activity
        /// target this is the DEFAULT (issue #282 §3.3).
        #[arg(long = "two-stage", group = "stage_sel")]
        two_stage: bool,
        /// Force the plain v1 path (issue #271 §5 off-switch). Mutually
        /// exclusive with --two-stage.
        #[arg(long = "single-stage", group = "stage_sel")]
        single_stage: bool,
        /// Activity target: a relative file path, sent VERBATIM as the bare
        /// target (issue #282). Exactly one of {this, --command, --pattern,
        /// the positional message}.
        #[arg(long = "path", group = "activity_target")]
        path: Option<String>,
        /// Activity target: a program-plus-subcommand string, sent VERBATIM
        /// (issue #282). Exactly one of the four target forms.
        #[arg(long = "command", group = "activity_target")]
        command: Option<String>,
        /// Activity target: a search pattern, sent VERBATIM (issue #282).
        /// Exactly one of the four target forms.
        #[arg(long = "pattern", group = "activity_target")]
        pattern: Option<String>,
        /// The message to match. Only accepted after `--`. Optional: the
        /// `activity_target` arg group satisfies the exactly-one rule when
        /// an activity flag is used (rev-3 m3).
        #[arg(last = true, group = "activity_target")]
        text: Vec<String>,
    },
    /// The standing statements for a project (repo hub + company hub) plus a
    /// covered-topics index. No query, no embedding. Read-only on facts.
    Brief {
        #[arg(long)]
        json: bool,
        /// Checkout this brief is for. Relative paths are resolved against
        /// the current directory. Never printed.
        #[arg(long = "repo-path", default_value = ".")]
        repo_path: String,
        /// Output budget in UTF-16 units (600..=8000).
        #[arg(long = "max-chars", default_value_t = 2200)]
        max_chars: usize,
    },
    /// Embed-scheme administration (issue #265 cutover): status / sweep / activate.
    Scheme {
        #[command(subcommand)]
        cmd: SchemeCmd,
    },
    /// Areas administration (specs 2026-11-14-areas §12 + 2026-11-28-wisdom-areas-cli): set / check / rename.
    Areas {
        #[command(subcommand)]
        cmd: AreasCmd,
    },
    /// Kind-tagging of stored facts (spec 2026-12-06-lane5-kind-tagging §A;
    /// rulings Q2/Q5/Q7/Q8/Q11). CLI-only surface — NO MCP tool, NO Tauri
    /// command (Q2). Dry-run preview by default; `--yes` executes.
    Kind {
        #[command(subcommand)]
        cmd: KindCmd,
    },
    /// The contradiction report, newest first (read-only).
    Contradictions {
        #[arg(long)]
        json: bool,
        /// Only rows created at or after this time (ms). Negative values are
        /// legal (epoch-relative cursors), so clap must parse them rather
        /// than read `-5` as a flag — same CLI/MCP parity as `--limit`
        /// (T4 delta r2 m3).
        #[arg(long, allow_negative_numbers = true)]
        since_ms: Option<i64>,
        /// Page size, at least 1 (default 200, at most 1000). `i64`, not `u32`,
        /// so a negative value reaches the shared validation (DD6) and returns
        /// the JSON error object instead of a clap parse refusal (T4 r1 m3);
        /// `allow_negative_numbers` is what makes `-1` parse at all — clap
        /// would otherwise read it as a flag.
        #[arg(long, allow_negative_numbers = true)]
        limit: Option<i64>,
        /// Cursor: `created_at` of the last row seen; needs --before-id.
        #[arg(long, allow_negative_numbers = true)]
        before_ms: Option<i64>,
        /// Cursor: `id` of the last row seen; needs --before-ms.
        #[arg(long)]
        before_id: Option<String>,
    },
    /// Corrections waiting for a person's signature (read-only; signing is
    /// app-only).
    Signatures {
        #[arg(long)]
        json: bool,
    },
}

/// The kind target: exactly one of `--kind <slug>` / `--clear` (spec §A).
/// The clap ArgGroup enforces required + multiple=false at PARSE time, so
/// neither `--kind X --clear` nor a missing target ever reaches the runner.
#[derive(clap::Args, Debug)]
#[group(required = true, multiple = false)]
pub struct KindTargetArg {
    /// The new kind slug — validated against KIND_VOCAB (case-sensitive)
    /// before any database read.
    #[arg(long)]
    kind: Option<String>,
    /// Clear the kind back to NULL (Q8).
    #[arg(long)]
    clear: bool,
}

#[derive(Subcommand, Debug)]
enum KindCmd {
    /// Set / retype / clear the `okf_type` kind on explicit fact ids
    /// (spec 2026-12-06-lane5-kind-tagging §A/§B). No filter or wildcard
    /// selector of any kind exists (Q11); at most 50 DISTINCT ids per run,
    /// duplicates deduped before the cap check. Dry-run preview by default;
    /// `--yes` executes all-or-nothing (one refused id refuses the run).
    /// Refused ids are listed with reasons. Eligibility: live entries only —
    /// deleted, superseded-in-effect, expired, forgotten, foreign-type, and
    /// container rows are refused.
    Set {
        /// The fact ids to tag (repeatable, explicit — Q11). At least one
        /// is required: an empty list is a parse refusal (F2, ladder c2).
        #[arg(long = "id", required = true)]
        ids: Vec<String>,
        #[command(flatten)]
        target: KindTargetArg,
        /// Execute. Without it: read-only preview (nothing written,
        /// including schema — the db opens READ-ONLY).
        #[arg(long)]
        yes: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum AreasCmd {
    /// Rename an area across the hub's merge group, through the commit/outbox
    /// path (spec §12). Dry-run preview by default; `--yes` executes.
    Rename {
        /// The hub's entity id, named DIRECTLY by its configured
        /// `wisdom.areas_paths` key (owner ruling 2026-11-16). No --path
        /// resolution on a write.
        #[arg(long)]
        hub: String,
        /// The area name to rename FROM.
        old: String,
        /// The area name to rename TO — must be defined by the hub's areas file.
        new: String,
        /// Execute the rename. Without it: read-only preview.
        #[arg(long)]
        yes: bool,
    },
    /// Set the hub's areas file (spec 2026-11-28-wisdom-areas-cli §4):
    /// validate the candidate, then write it — dry-run preview by default,
    /// `--yes` executes, `--force` replaces an existing file (never merge).
    Set {
        /// The hub's entity id, named DIRECTLY by its configured
        /// `wisdom.areas_paths` key (no path resolution on a write).
        #[arg(long)]
        hub: String,
        /// Read the candidate areas YAML from stdin (bytes written VERBATIM
        /// after validation — comments survive).
        #[arg(long, conflicts_with_all = ["area", "pattern"])]
        stdin: bool,
        /// Inline input: repeatable area name. Each `--pattern` binds to the
        /// most recent `--area`.
        #[arg(long)]
        area: Vec<String>,
        /// Inline input: pattern for the most recent `--area`.
        #[arg(long)]
        pattern: Vec<String>,
        /// Replace an EXISTING areas file (whole-file replace, never merge).
        #[arg(long)]
        force: bool,
        /// Execute the write. Without it: validated preview, writes NOTHING.
        #[arg(long)]
        yes: bool,
        /// Print the preview/result as one JSON object.
        #[arg(long)]
        json: bool,
        /// Register an UNREGISTERED hub at this ABSOLUTE path
        /// (decision 5): `wisdom.areas_paths[<hub>] = <path>` is written on
        /// `--yes`; a registered hub is never re-pointed.
        #[arg(long = "file")]
        file: Option<String>,
    },
    /// Check one hub's areas file against the disk and the brain (lane 4).
    /// Exit 0 when clean; exit 3 when any finding exists or the walk was
    /// truncated; exit 1 on refusal or error. See section 5.3.
    Check {
        /// The hub's entity id, named DIRECTLY by its configured
        /// `wisdom.areas_paths` key.
        #[arg(long)]
        hub: String,
        /// Print the report as JSON (owner decision 4, section 12).
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum SchemeCmd {
    /// Per-`embed_scheme` counts over live entries + the active read scheme.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Re-embed live rows not yet stamped `instr1` (the cutover precondition
    /// workset). Bounded and resumable: re-run until `remaining raw` is 0.
    Sweep {
        /// Provider calls of up to 64 entries each, per run.
        #[arg(long, default_value_t = 100)]
        max_batches: usize,
        #[arg(long)]
        json: bool,
    },
    /// Flip the active read scheme to `instr1` (the only valid target).
    /// Refuses while any live non-null row is unstamped; idempotent.
    Activate {
        /// Target scheme. Only `instr1` is accepted (fail-closed).
        target: String,
    },
}

// ---------------------------------------------------------------------------
// Wisdom deposit commands (INTENT rule 1 sanctioned write path)
// ---------------------------------------------------------------------------

fn require_yes(yes: bool, what: &str) -> Result<()> {
    if !yes {
        bail!("refusing: {what} is a write; pass --yes to proceed");
    }
    Ok(())
}

/// Reconstruct the inline `--area`/`--pattern` interleaving for
/// `wisdom areas set` (spec 2026-11-28-wisdom-areas-cli §4).
///
/// clap's two `Vec<String>` fields lose WHICH `--pattern` followed WHICH
/// `--area`, so pair them back from the raw argument indices: each flag's
/// value indices (`ArgMatches::indices_of`) live in one shared index space
/// per subcommand, so merging both streams in index order recovers the
/// typed order. Each `--pattern` binds to the most recent `--area`; a
/// `--pattern` before any `--area` is the only arity error.
fn areas_set_inline_pairs(matches: &clap::ArgMatches) -> Result<Vec<(String, Vec<String>)>> {
    let Some(sm) = matches
        .subcommand_matches("wisdom")
        .and_then(|w| w.subcommand_matches("areas"))
        .and_then(|a| a.subcommand_matches("set"))
    else {
        bail!("internal error: `wisdom areas set` dispatch without its matches");
    };
    let mut events: Vec<(usize, bool, String)> = Vec::new();
    // T4 delta fold (review m2): the zip below assumes exactly ONE index per
    // value — true while `area`/`pattern` stay single-value Append args. A
    // future `num_args`/`value_delimiter` would break the pairing silently;
    // the debug assert makes it loud in tests instead.
    debug_assert_eq!(
        sm.indices_of("area").map(|i| i.count()),
        sm.get_many::<String>("area").map(|v| v.count()),
        "clap area arg must stay single-value for index pairing"
    );
    debug_assert_eq!(
        sm.indices_of("pattern").map(|i| i.count()),
        sm.get_many::<String>("pattern").map(|v| v.count()),
        "clap pattern arg must stay single-value for index pairing"
    );
    if let (Some(idx), Some(vals)) = (sm.indices_of("area"), sm.get_many::<String>("area")) {
        events.extend(idx.zip(vals).map(|(i, v)| (i, true, v.clone())));
    }
    if let (Some(idx), Some(vals)) = (sm.indices_of("pattern"), sm.get_many::<String>("pattern")) {
        events.extend(idx.zip(vals).map(|(i, v)| (i, false, v.clone())));
    }
    events.sort_by_key(|(i, _, _)| *i);
    let mut pairs: Vec<(String, Vec<String>)> = Vec::new();
    for (_, is_area, value) in events {
        if is_area {
            pairs.push((value, Vec::new()));
        } else {
            let Some((_, pats)) = pairs.last_mut() else {
                bail!(
                    "set refused: --pattern before any --area — each --pattern binds to the most recent --area"
                );
            };
            pats.push(value);
        }
    }
    Ok(pairs)
}

/// clap value parser for `--exclude`: `^[A-Za-z0-9._:-]{1,128}$`.
fn parse_fact_id(s: &str) -> Result<String, String> {
    if tauri_app_lib::wisdom_match::valid_fact_id(s) {
        Ok(s.to_string())
    } else {
        Err(format!(
            "invalid fact id {s:?} (expected ^[A-Za-z0-9._:-]{{1,128}}$)"
        ))
    }
}

/// Open a migrated brain connection and build the same ToolDispatchContext the
/// sidecar builds (migrate-first + read connection + lazy RW). Mirrors
/// `mcp_server::async_run`'s open sequence so CLI and MCP share semantics.
fn wisdom_ctx() -> Result<(
    tauri_app_lib::tool_dispatch::ToolDispatchContext,
    tauri_app_lib::retrieval::BrainPaths,
)> {
    use tauri_app_lib::tool_dispatch::ToolDispatchContext;

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        bail!(
            "brain.db not found at {} — run ingest first",
            paths.db_path.display()
        );
    }
    tauri_app_lib::db::connection::migrate_and_activate_brain_db(
        &paths.db_path,
        &paths.config_path,
    );

    let conn = rusqlite::Connection::open_with_flags(
        &paths.db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )
    .map_err(|e| anyhow::anyhow!("open rw {}: {e}", paths.db_path.display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

    let profile = tauri_app_lib::retrieval::load_embed_profile(&paths.config_path)?;
    let vault_dir = tauri_app_lib::vault::VaultConfig::new(paths.config_path.clone())
        .get_vault_path()
        .ok()
        .flatten()
        .map(std::path::PathBuf::from)
        .and_then(|path| path.canonicalize().ok());

    let ctx = ToolDispatchContext {
        conn: std::sync::Arc::new(std::sync::Mutex::new(conn)),
        profile,
        vault_dir,
        client: "ct-cli".into(),
        db_path: paths.db_path.clone(),
        rw_conn: Default::default(),
    };
    Ok((ctx, paths))
}

fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(fut)
}

fn wisdom_deposit_cmd(
    path: &str,
    title: &str,
    body: &str,
    tags: &[String],
    repo_path: Option<&str>,
    kind: Option<&str>,
    yes: bool,
) -> Result<i32> {
    use tauri_app_lib::wisdom_deposit::{
        dispatch_wisdom_deposit_awaiting_kick, WisdomDepositParams,
    };
    require_yes(yes, "wisdom deposit")?;
    // #367 item 7: refuse a padded or empty --repo-path BEFORE any brain or
    // vault access. Refuse, never trim: a trailing space is a legal path
    // character, so a silent trim could change which path the caller meant.
    if let Some(p) = repo_path {
        if p.trim().is_empty() {
            bail!(
                "--repo-path is empty or whitespace-only; pass the checkout path or omit the flag"
            );
        }
        if p.trim() != p {
            bail!("--repo-path has leading or trailing whitespace; pass the path without padding");
        }
    }
    // §6.8.2: absolutize a given --repo-path against the cwd (pure string
    // operation); there is NO cwd default — the param either comes or it
    // doesn't, and the door maps a missing param to `hub_reason: "absent"`.
    let repo_path = repo_path
        .map(std::path::absolute)
        .transpose()?
        .map(|p| p.to_string_lossy().into_owned());
    let (ctx, _paths) = wisdom_ctx()?;
    let v = block_on(dispatch_wisdom_deposit_awaiting_kick(
        &ctx,
        WisdomDepositParams {
            path: path.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            tags: (!tags.is_empty()).then(|| tags.to_vec()),
            attribution: None,
            repo_path,
            kind: kind.map(str::to_string),
        },
    ))?;
    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    Ok(0)
}

fn wisdom_status_cmd(path: &str, json: bool) -> Result<i32> {
    use tauri_app_lib::wisdom_deposit::{
        dispatch_wisdom_deposit_status, WisdomDepositStatusParams,
    };
    let (ctx, _paths) = wisdom_ctx()?;
    let v = block_on(dispatch_wisdom_deposit_status(
        &ctx,
        WisdomDepositStatusParams {
            path: path.to_string(),
        },
    ))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else {
        println!(
            "{}: {} (facts: {})",
            path,
            v.get("state").and_then(|s| s.as_str()).unwrap_or("?"),
            v.get("facts")
                .and_then(|f| f.as_array())
                .map(|a| a.len())
                .unwrap_or(0)
        );
    }
    Ok(0)
}

fn wisdom_supersede_cmd(
    target_ref: Option<&str>,
    fact_id: Option<&str>,
    title: &str,
    body: &str,
    reason: &str,
    attribution: (Option<String>, Option<String>, Option<String>),
    yes: bool,
) -> Result<i32> {
    use tauri_app_lib::wisdom_deposit::{
        dispatch_wisdom_propose_supersession_awaiting_kick, AttributionKind, DepositAttribution,
        WisdomProposeSupersessionParams,
    };
    // clap enforces all-or-none.
    let attribution = match attribution {
        (Some(speaker), Some(kind), Some(source)) => Some(DepositAttribution {
            speaker,
            kind: AttributionKind::try_from(kind.as_str()).map_err(anyhow::Error::msg)?,
            source,
        }),
        _ => None,
    };
    require_yes(yes, "wisdom propose-supersession")?;
    if (target_ref.is_none()) == (fact_id.is_none()) {
        bail!("exactly one of --ref / --fact-id is required");
    }
    let (ctx, _paths) = wisdom_ctx()?;
    let v = block_on(dispatch_wisdom_propose_supersession_awaiting_kick(
        &ctx,
        WisdomProposeSupersessionParams {
            target_source_ref: target_ref.map(str::to_string),
            target_fact_id: fact_id.map(str::to_string),
            replacement_title: title.to_string(),
            replacement_body: body.to_string(),
            reason: reason.to_string(),
            attribution,
        },
    ))?;
    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    Ok(0)
}

fn wisdom_pending_cmd(json: bool) -> Result<i32> {
    use tauri_app_lib::wisdom_deposit::dispatch_wisdom_pending;
    let (ctx, _paths) = wisdom_ctx()?;
    let v = block_on(dispatch_wisdom_pending(&ctx))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else {
        let empty: Vec<serde_json::Value> = Vec::new();
        for item in v
            .get("pending")
            .and_then(|p| p.as_array())
            .unwrap_or(&empty)
        {
            println!(
                "{}",
                item.get("path").and_then(|p| p.as_str()).unwrap_or("?")
            );
        }
    }
    Ok(0)
}

fn main() {
    // T4 fold (review M1): parse once into raw `ArgMatches` so the
    // `wisdom areas set` arm can reconstruct the `--area`/`--pattern`
    // interleaving from argument indices (clap's two `Vec<String>`s drop
    // which pattern followed which area); the typed `Ct` is then built
    // from the same matches. Error handling is identical to the former
    // `Ct::try_parse()` path.
    let matches = match Ct::command().try_get_matches() {
        Ok(m) => m,
        Err(e) => {
            // --help is a successful invocation: print help, exit 0.
            if e.kind() == clap::error::ErrorKind::DisplayHelp {
                let _ = e.print();
                std::process::exit(0);
            }
            // Parse errors go through here; clap exits 2 on usage errors by
            // default, but our contract wants 1.
            let _ = e.print();
            std::process::exit(1);
        }
    };
    let cmd = match Ct::from_arg_matches(&matches) {
        Ok(ct) => ct.cmd,
        Err(e) => {
            let _ = e.print();
            std::process::exit(1);
        }
    };
    let code = match run(cmd, &matches) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    };
    std::process::exit(code);
}

/// One dispatch path; returns the process exit code
/// (0 ok, 1 error, 2 no results).
fn run(cmd: Cmd, matches: &clap::ArgMatches) -> Result<i32> {
    match cmd {
        Cmd::Status { json } => status(json),
        Cmd::Search { query, k, json } => cli_common::search_cmd(&query, k, json),
        Cmd::Recall { query, k, json } => cli_common::recall_cmd(&query, k, json),
        Cmd::Code { query, k, json } => cli_common::code_cmd(&query, k, json),
        Cmd::Graph {
            symbol,
            dir,
            hops,
            json,
        } => cli_common::graph_cmd(&symbol, dir, hops, json),
        Cmd::Wiki { cmd } => match cmd {
            WikiCmd::List { json } => cli_common::wiki_list_cmd(json),
            WikiCmd::Get { entity_id, json } => cli_common::wiki_get_cmd(&entity_id, json),
            WikiCmd::Forget {
                refs,
                like,
                dry_run,
                yes,
            } => cli_common::wiki_forget_cmd(refs, like, dry_run, yes),
            WikiCmd::Sweep { yes } => cli_common::wiki_sweep_cmd(yes),
            WikiCmd::MergeDuplicates {
                yes,
                confirm_drift,
                waive_drift,
            } => {
                curated_thoughts_tools::cmds::merge_duplicates_run(confirm_drift, waive_drift, yes)
            }
        },
        Cmd::Ontology { cmd } => match cmd {
            OntologyCmd::Set {
                mode,
                entity,
                dir,
                fallback,
            } => curated_thoughts_tools::cmds::ontology_set_run(
                mode.as_deref(),
                entity.as_deref(),
                dir.as_deref(),
                fallback.as_deref(),
            ),
        },
        Cmd::Evidence { cmd } => match cmd {
            EvidenceCmd::Regrade { yes, allow_bulk } => {
                cli_common::evidence_regrade_cmd(yes, allow_bulk)
            }
            EvidenceCmd::ReAnchor { yes } => cli_common::evidence_reanchor_cmd(yes),
        },
        Cmd::Proposals { cmd } => match cmd {
            ProposalsCmd::List { json } => proposals_list(json),
            ProposalsCmd::Show { id, json } => proposals_show(&id, json),
            ProposalsCmd::Review => {
                cli_common::proposals_review_cmd()?;
                Ok(0)
            }
            ProposalsCmd::Harvest {
                list: _,
                out,
                ids,
                include_agent_reviews,
                since,
            } => proposals_harvest(out, ids, include_agent_reviews, since),
        },
        Cmd::Ingest {
            yes,
            trust_new_links,
        } => {
            if !yes {
                // Path-only resolution so a fresh brain (no brain.db yet)
                // can still print the refusal with the planned db path.
                let db_path = tauri_app_lib::retrieval::resolve_brain_paths().db_path;
                eprintln!(
                    "refusing: `ct ingest` would ingest the configured vault into {} (a write). Pass --yes to proceed.",
                    db_path.display()
                );
                return Ok(1);
            }
            cli_common::ingest_run(trust_new_links)?;
            Ok(0)
        }
        Cmd::Librarian { cmd } => match cmd {
            LibrarianCmd::Run { yes, force } => librarian_run_cmd(yes, force),
            LibrarianCmd::Set {
                guidance,
                guidance_file,
                dir,
                clear,
                tiers,
                schema,
                json,
                yes,
            } => curated_thoughts_tools::cmds::librarian_set_run(
                curated_thoughts_tools::cmds::LibrarianSetArgs {
                    guidance: guidance.as_deref(),
                    guidance_file: guidance_file.as_deref(),
                    dir: dir.as_deref(),
                    clear,
                    tiers: &tiers,
                    schema: schema.as_deref(),
                    json,
                    yes,
                },
            ),
        },
        Cmd::Wisdom { cmd } => match cmd {
            WisdomCmd::Deposit {
                path,
                title,
                body,
                tags,
                repo_path,
                kind,
                yes,
            } => wisdom_deposit_cmd(
                &path,
                &title,
                &body,
                &tags,
                repo_path.as_deref(),
                kind.as_deref(),
                yes,
            ),
            WisdomCmd::Status { path, json } => wisdom_status_cmd(&path, json),
            WisdomCmd::ProposeSupersession {
                target_ref,
                fact_id,
                title,
                body,
                reason,
                attributed_speaker,
                attribution_kind,
                attribution_source,
                yes,
            } => wisdom_supersede_cmd(
                target_ref.as_deref(),
                fact_id.as_deref(),
                &title,
                &body,
                &reason,
                (attributed_speaker, attribution_kind, attribution_source),
                yes,
            ),
            WisdomCmd::Pending { json } => wisdom_pending_cmd(json),
            WisdomCmd::Match {
                json,
                max,
                exclude,
                two_stage,
                single_stage,
                path,
                command,
                pattern,
                text,
            } => {
                if exclude.len() > tauri_app_lib::wisdom_match::MAX_EXCLUDES {
                    bail!(
                        "at most {} --exclude values",
                        tauri_app_lib::wisdom_match::MAX_EXCLUDES
                    );
                }
                let mode = if two_stage {
                    cli_common::WisdomStageMode::TwoStage
                } else if single_stage {
                    cli_common::WisdomStageMode::SingleStage
                } else {
                    cli_common::WisdomStageMode::Auto
                };
                // Issue #282: the `activity_target` group guarantees
                // AT-MOST-one of the four forms (clap implicit groups cannot
                // be `required`), so the exactly-one rule finishes here:
                // zero targets is a usage error, same as a mix.
                let target_count = path.is_some() as usize
                    + command.is_some() as usize
                    + pattern.is_some() as usize
                    + (!text.is_empty()) as usize;
                if target_count != 1 {
                    bail!(
                        "exactly one target required: --path=<path> | --command=<cmd> | \
                         --pattern=<pattern> | a message after `--`"
                    );
                }
                // Map the activity kinds to their bare target (passed
                // through VERBATIM — no normalization, no quoting repair).
                // the SCOPED resolver consumes `--path=` verbatim, so the
                // activity-kind match borrows it and the call hands the
                // owned value over afterwards.
                let target_kind = if path.is_some() {
                    "path"
                } else if command.is_some() {
                    "command"
                } else if pattern.is_some() {
                    "pattern"
                } else {
                    "message"
                };
                let (kind, target) = if let Some(t) = path.as_deref() {
                    (
                        tauri_app_lib::wisdom_match::QueryKind::Activity,
                        t.to_owned(),
                    )
                } else if let Some(t) = command {
                    (tauri_app_lib::wisdom_match::QueryKind::Activity, t)
                } else if let Some(t) = pattern {
                    (tauri_app_lib::wisdom_match::QueryKind::Activity, t)
                } else {
                    (
                        tauri_app_lib::wisdom_match::QueryKind::Message,
                        text.join(" "),
                    )
                };
                cli_common::wisdom_match_cmd(
                    &target,
                    kind,
                    max,
                    &exclude,
                    json,
                    mode,
                    path.as_deref(),
                    target_kind,
                )
            }
            WisdomCmd::Brief {
                json,
                repo_path,
                max_chars,
            } => cli_common::wisdom_brief_cmd(json, &repo_path, max_chars),
            WisdomCmd::Scheme { cmd } => match cmd {
                SchemeCmd::Status { json } => cli_common::wisdom_scheme_status_cmd(json),
                SchemeCmd::Sweep { max_batches, json } => {
                    cli_common::wisdom_scheme_sweep_cmd(max_batches, json)
                }
                SchemeCmd::Activate { target } => cli_common::wisdom_scheme_activate_cmd(&target),
            },
            WisdomCmd::Contradictions {
                json,
                since_ms,
                limit,
                before_ms,
                before_id,
            } => curated_thoughts_tools::cmds::wisdom_contradictions_cmd(
                tauri_app_lib::db::contradiction::ReportFilter {
                    since_ms,
                    limit,
                    before_ms,
                    before_id,
                },
                json,
            ),
            WisdomCmd::Signatures { json } => {
                curated_thoughts_tools::cmds::wisdom_signatures_cmd(json)
            }
            WisdomCmd::Kind { cmd } => match cmd {
                KindCmd::Set {
                    ids,
                    target: KindTargetArg { kind, clear },
                    yes,
                    json,
                } => curated_thoughts_tools::cmds::wisdom_kind_set_cmd(
                    &ids,
                    kind.as_deref(),
                    clear,
                    yes,
                    json,
                ),
            },
            WisdomCmd::Areas { cmd } => match cmd {
                AreasCmd::Rename { hub, old, new, yes } => {
                    curated_thoughts_tools::cmds::wisdom_areas_rename_cmd(&hub, &old, &new, yes)
                }
                AreasCmd::Set {
                    hub,
                    stdin,
                    force,
                    yes,
                    json,
                    file,
                    ..
                } => {
                    // T4 fold (review M1): the ordered `--area`/`--pattern`
                    // pairing comes from the raw matches, not from the two
                    // derive vectors (which drop the interleaving).
                    let pairs = areas_set_inline_pairs(matches)?;
                    curated_thoughts_tools::cmds::wisdom_areas_set_cmd(
                        curated_thoughts_tools::cmds::AreasSetCli {
                            hub: &hub,
                            stdin,
                            pairs: &pairs,
                            force,
                            yes,
                            json,
                            file: file.as_deref(),
                        },
                    )
                }
                AreasCmd::Check { hub, json } => {
                    curated_thoughts_tools::cmds::wisdom_areas_check_cmd(&hub, json)
                }
            },
        },
        Cmd::Drift { json } => curated_thoughts_tools::drift::drift_cmd(json),
        Cmd::Reindex { cmd } => match cmd {
            ReindexCmd::RepairEmbedKey { stale } => {
                if !stale {
                    bail!("`ct reindex repair-embed-key` requires --stale (the only supported selection)");
                }
                curated_thoughts_tools::reindex::repair_embed_key_stale()
            }
            ReindexCmd::VerifyScratch { dry_run } => {
                curated_thoughts_tools::reindex::verify_scratch(dry_run)
            }
        },
        Cmd::Reconcile {
            yes,
            confirm_drift,
            waive_drift,
            reset_breaker,
            allow_bulk,
        } => {
            if !yes {
                reconcile_refuse(false)
            } else {
                // plan-p6-m1: the --yes arm returns the sweep's own exit code.
                cli_common::reconcile_run(confirm_drift, waive_drift, reset_breaker, allow_bulk)
            }
        }
        Cmd::OntologyRepair {
            yes,
            confirm_drift,
            waive_drift,
        } => {
            if !yes {
                ontology_repair_refuse()
            } else {
                cli_common::ontology_repair_run(confirm_drift, waive_drift)
            }
        }
        Cmd::ReconcileAlias {
            yes,
            confirm_drift,
            waive_drift,
            reset_breaker,
            allow_bulk,
        } => {
            // D14 deprecation notice: the alias keeps the pre-split combined
            // behavior so scripts keep working, but points operators at the
            // real commands.
            eprintln!("ct heal is deprecated; use ct reconcile for the source sweep and ct ontology-repair for the ontology pass");
            if !yes {
                reconcile_refuse(true)
            } else {
                cli_common::reconcile_alias_run(
                    confirm_drift,
                    waive_drift,
                    reset_breaker,
                    allow_bulk,
                )
            }
        }
        Cmd::Trust { link, list, revoke } => trust_cmd(link, list, revoke),
        Cmd::Watch {
            once,
            json,
            once_timeout,
            foreground: _,
        } => {
            use curated_thoughts_tools::cli_common::WatchOpts;
            let opts = WatchOpts {
                once,
                json_mode: json,
                background: false,
                once_timeout,
            };
            // For `--json` mode, the spec §6 wire format covers
            // `{kind, path, ts_ms}` events. The shutdown event is emitted
            // from inside `watch_run` (line ~780) on EVERY outcome —
            // clean, classified, and unclassified. Here we just emit
            // an `error` line so consumers see the reason first; the
            // shutdown follows immediately. CodeRabbit review on PR #96
            // (pass 3): the previous comment promised a "paired" event
            // but the shutdown never fired for classified exits.
            match cli_common::watch_run(opts) {
                Ok(0) => Ok(0),
                Ok(code) => {
                    if json {
                        // Classified exit (lock conflict → 2,
                        // DB → 3, notify-init → 4). The shutdown event
                        // for this run has already been emitted by
                        // `watch_run`'s wrapper (line ~780), so we
                        // only need the error line here. Consumers see
                        // error → shutdown in stdout.
                        println!(
                            "{}",
                            cli_common::format_event(
                                "error",
                                &format!("classified exit code {code}"),
                                cli_common::now_ms()
                            )
                        );
                    }
                    Ok(code)
                }
                Err(e) => {
                    if json {
                        // Emit a structured error line so log
                        // scrapers see the failure reason.
                        println!(
                            "{}",
                            cli_common::format_event(
                                "error",
                                &format!("{e}"),
                                cli_common::now_ms()
                            )
                        );
                    }
                    Err(e)
                }
            }
        }
    }
}

/// Parse `--since` (spec §4.1, E1: exit 1 outside `YYYY-MM-DD`). chrono's
/// numeric parser accepts unpadded fields (`2026-1-05`), so the exact shape
/// is checked first (run 7 CR5), then the date's validity.
fn parse_since(raw: &str) -> std::result::Result<chrono::NaiveDate, String> {
    let shaped = raw.len() == 10
        && raw.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    shaped
        .then(|| chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok())
        .flatten()
        .ok_or_else(|| {
            format!("harvest: --since {raw:?} is not a date in the exact YYYY-MM-DD form")
        })
}

/// `ct proposals harvest` (spec §4). `--since` is parsed before anything
/// opens (spec §4.1); the `--out` path guard runs inside `harvest::run` before
/// the database opens. Clap guarantees exactly one of `--list` / `--out`.
fn proposals_harvest(
    out: Option<PathBuf>,
    ids: Vec<String>,
    include_agent_reviews: bool,
    since: Option<String>,
) -> Result<i32> {
    use curated_thoughts_tools::harvest;
    let since = match since {
        None => None,
        Some(raw) => match parse_since(&raw) {
            Ok(date) => Some(date),
            Err(msg) => {
                eprintln!("{msg}");
                return Ok(1);
            }
        },
    };
    let brain = cli_common::resolve()?;
    let cwd = std::env::current_dir()?;
    let opts = harvest::HarvestOpts {
        mode: match out {
            Some(dir) => harvest::Mode::Out(dir),
            None => harvest::Mode::List,
        },
        filter: harvest::Filter {
            ids,
            since,
            include_agent_reviews,
        },
    };
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    harvest::run(
        &opts,
        &brain.paths.db_path,
        &brain.paths.config_path,
        &cwd,
        &mut lock,
    )
}

/// `ct proposals list` — pending proposals, oldest first. Empty list is the
/// no-results case (exit 2), matching search/recall.
fn proposals_list(json_mode: bool) -> Result<i32> {
    let brain = cli_common::resolve()?;
    let conn = cli_common::open_ro(&brain)?;
    let proposals = cli_common::list_pending_proposals(&conn)?;
    if proposals.is_empty() {
        return Ok(cli_common::EXIT_NO_RESULTS);
    }
    if json_mode {
        print_json(&proposals);
    } else {
        for p in &proposals {
            println!(
                "{}\t{}\t{} items\t{}",
                p.id,
                p.created_at,
                p.item_count,
                p.source_doc_path.as_deref().unwrap_or("-")
            );
        }
    }
    Ok(0)
}

/// `ct proposals show <id>` — full proposal detail. `--json` prints the
/// ProposalDetail JSON verbatim; default renders the detail card including
/// each item's hydrated evidence (quote + line range + source doc path).
/// Unknown id exits 2 per the no-results contract.
fn proposals_show(id: &str, json_mode: bool) -> Result<i32> {
    let brain = cli_common::resolve()?;
    let conn = cli_common::open_ro(&brain)?;
    match cli_common::show_proposal(&conn, id)? {
        None => Ok(cli_common::EXIT_NO_RESULTS),
        Some(detail) => {
            if json_mode {
                print_json(&detail);
            } else {
                cli_common::print_proposal_detail(&detail);
            }
            Ok(0)
        }
    }
}

fn status(json_mode: bool) -> Result<i32> {
    let brain = cli_common::resolve()?;
    let conn = cli_common::open_ro(&brain)?;
    let count = |sql: &str| -> Result<i64> { Ok(conn.query_row(sql, [], |r| r.get(0))?) };
    let docs = count("SELECT COUNT(*) FROM documents")?;
    let chunks = count("SELECT COUNT(*) FROM chunks")?;
    let wiki_entries = count("SELECT COUNT(*) FROM llm_wiki_entries WHERE deleted_at IS NULL")?;
    let proposals_pending = count("SELECT COUNT(*) FROM curated_proposals WHERE status='pending'")?;
    let schema_version: Option<i64> = conn
        .query_row(
            "SELECT version FROM schema_version ORDER BY version DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    let last_ingest_run: Option<(i64, i64, String)> = conn
        .query_row(
            "SELECT id, doc_id, outcome FROM ingest_runs \
             WHERE id = (SELECT MAX(id) FROM ingest_runs)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    // wisdom_floor state (spec §8.4): the SAME Task 1 helper the doctor uses,
    // fed the read-only connection so the scheme resolution is fail-closed
    // (unreadable scheme meta degrades inside the helper — no extra fallback).
    // T1.5 r1 MAJOR fold: `ct status` is a diagnostic — a malformed
    // config.json must degrade to the default profile (uncalibrated), never
    // hard-fail the command (the doctor surfaces malformed config on its own
    // exit path).
    let profile = tauri_app_lib::retrieval::load_embed_profile(&brain.paths.config_path)
        .unwrap_or_else(|_| {
            eprintln!("warning: embed profile unreadable; assuming default profile");
            tauri_app_lib::embedder::EmbedProfile::default()
        });
    let stub = std::env::var("CURATED_EMBED_STUB").ok();
    let floor_str =
        match tauri_app_lib::wisdom_match::wisdom_floor_state(&profile, stub.as_deref(), &conn) {
            tauri_app_lib::wisdom_match::WisdomFloorState::Calibrated => "calibrated",
            // SchemeUnreadable is the fail-closed arm: report the abstaining
            // state, keep the JSON field two-valued per spec §8.4.
            tauri_app_lib::wisdom_match::WisdomFloorState::SchemeUnreadable => "uncalibrated",
            tauri_app_lib::wisdom_match::WisdomFloorState::Uncalibrated { .. } => "uncalibrated",
        };

    if json_mode {
        print_json(&json!({
            "docs": docs,
            "chunks": chunks,
            "wiki_entries": wiki_entries,
            "proposals_pending": proposals_pending,
            "db_path": brain.paths.db_path.display().to_string(),
            "schema_version": schema_version,
            "wisdom_floor": floor_str,
            "last_ingest_run": last_ingest_run
                .map(|(id, doc_id, outcome)| json!({
                    "id": id, "doc_id": doc_id, "outcome": outcome
                })),
        }));
    } else {
        println!("{:<20}{}", "docs", docs);
        println!("{:<20}{}", "chunks", chunks);
        println!("{:<20}{}", "wiki_entries", wiki_entries);
        println!("{:<20}{}", "proposals_pending", proposals_pending);
        println!(
            "{:<20}{}",
            "schema_version",
            schema_version
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into())
        );
        println!("{:<20}{}", "db_path", brain.paths.db_path.display());
        println!("{:<20}{}", "wisdom_floor", floor_str);
        println!(
            "{:<20}{}",
            "last_ingest_run",
            last_ingest_run
                .map(|(id, _, o)| format!("#{id} ({o})"))
                .unwrap_or_else(|| "never".into())
        );
    }
    Ok(0)
}

/// `ct librarian run` — requires --yes; prints the planned action otherwise.
fn librarian_run_cmd(yes: bool, force: bool) -> Result<i32> {
    if !yes {
        let brain = cli_common::resolve()?;
        let conn = cli_common::open_ro(&brain)?;
        let docs: i64 = conn.query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))?;
        eprintln!(
            "refusing: `ct librarian run` would run the Active Librarian over {docs} indexed document(s) in {} (a write). Pass --yes to proceed.",
            brain.paths.db_path.display()
        );
        return Ok(1);
    }
    cli_common::librarian_run("llama3.2:3b", force)?;
    Ok(0)
}

/// The `ct reconcile` / `ct heal` (alias) no-`--yes` refusal (write gate).
/// The read-only ontology census below runs ONLY on the alias path: the
/// split `ct reconcile --yes` no longer performs the ontology writes, so
/// reporting them as pending from the split command's refusal would
/// misdirect the operator (T4 cycle-1 item 3) — `ct ontology-repair` has
/// its own refusal (`ontology_repair_refuse`) that prints the same census.
/// Path-only resolution so a fresh brain (no brain.db yet) can still print
/// the refusal with the planned db path (same gate shape as `Ingest`,
/// ct.rs:303-318). Spec §6 also asks for the live-row count the pass WOULD
/// evaluate; a count failure falls back to "?" rather than masking the
/// refusal itself. The open MUST be read-only (round-2 M1): a default
/// `Connection::open` would CREATE brain.db on a fresh brain, making the
/// refusal path a write. Note: on a WAL-mode brain.db whose `-shm` sidecar
/// is missing or unwritable, the read-only open itself can fail — the count
/// then shows "?" on a populated brain, which is the documented fallback,
/// not a bug (round-3 m4).
fn reconcile_refuse(alias: bool) -> Result<i32> {
    let db_path = tauri_app_lib::retrieval::resolve_brain_paths().db_path;
    let live = tauri_app_lib::retrieval::open_brain_readonly(&db_path)
        .ok()
        .and_then(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries \
                 WHERE deleted_at IS NULL \
                   AND source_ref IS NOT NULL \
                   AND source_type = 'librarian_inferred'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .ok()
        })
        .map(|n| n.to_string())
        .unwrap_or_else(|| "?".to_string());
    eprintln!(
        "refusing: `ct reconcile` would evaluate {live} live librarian_inferred row(s) and soft-delete the ungrounded ones in {} (a write). Pass --yes to proceed.",
        db_path.display()
    );
    // Read-only ontology census + drift section (plan-p3-M1), ALIAS PATH
    // ONLY (T4 cycle-1 item 3): the SAME computation as the --yes pass but
    // strictly read-only — the manifest ensure is computed in memory and
    // reported as "ensure pending (read-only)" (R2.4.4 r12-m4), NO
    // watermark stamp, NO brain.db creation. All census and drift text goes
    // to STDERR; stdout stays empty so scripts reading stdout keep working
    // (plan-p10-m8). On an old-schema database the census reports "schema
    // pending (read-only)" instead of failing (plan-p9-M3). The split
    // `ct reconcile` skips this block: its --yes pass performs no ontology
    // writes, and `ct ontology-repair --yes` is the operator's recovery.
    if alias {
        if let Ok(mut ro) = tauri_app_lib::retrieval::open_brain_readonly(&db_path) {
            let report = tauri_app_lib::db::ontology_repair::ontology_repair_pass(
                &mut ro,
                tauri_app_lib::db::ontology_repair::DriftFlag::None,
                false,
            );
            // Final-review folded minor: the refusal arm used to discard the
            // report (`let _ =`), swallowing a census fault the operator needs
            // to see before --yes.
            if let Some(err) = &report.error {
                eprintln!("ontology census: error: {err}");
            }
        }
    }
    Ok(1)
}

/// The `ct ontology-repair` no-`--yes` refusal (D14 split): the ontology
/// pass writes (manifest ensure + watermark), so it keeps its own --yes
/// gate; the read-only census below gives the operator the same stderr
/// signal the combined refusal used to print.
fn ontology_repair_refuse() -> Result<i32> {
    let db_path = tauri_app_lib::retrieval::resolve_brain_paths().db_path;
    eprintln!(
        "refusing: `ct ontology-repair` performs ontology writes (manifest ensure + watermark) in {} (a write). Pass --yes to proceed.",
        db_path.display()
    );
    if let Ok(mut ro) = tauri_app_lib::retrieval::open_brain_readonly(&db_path) {
        let report = tauri_app_lib::db::ontology_repair::ontology_repair_pass(
            &mut ro,
            tauri_app_lib::db::ontology_repair::DriftFlag::None,
            false,
        );
        if let Some(err) = &report.error {
            eprintln!("ontology census: error: {err}");
        }
    }
    Ok(1)
}

/// `ct trust` — the CLI half of the trust-on-first-use flow (spec D3a).
///
/// - `ct trust <link>`        — classify the link, persist if Pending.
/// - `ct trust --list`        — print every entry in the ledger.
/// - `ct trust --revoke <link>` — drop one entry from the ledger.
///
/// Denied (non-approvable) targets exit 1 with the rule name; broken or
/// non-symlink paths exit 1 with a brief diagnostic. Successful approvals
/// and revokes exit 0.
fn trust_cmd(link: Option<String>, list: bool, revoke: Option<String>) -> Result<i32> {
    use tauri_app_lib::config::BrainConfig;
    use tauri_app_lib::trusted_links::{approve_into, is_vault_relative_link, LinkVerdict};

    // Exactly one of `<link>`, `--list`, or `--revoke <link>` must be present.
    // Otherwise `ct trust --list --revoke documents/specs` would silently
    // print the ledger and exit 0 without removing anything.
    let actions = (link.is_some() as u32) + (list as u32) + (revoke.is_some() as u32);
    if actions != 1 {
        eprintln!(
            "error: pass exactly one of <link>, --list, or --revoke <link> \
             (got {actions} actions)"
        );
        return Ok(1);
    }

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    let mut cfg = BrainConfig::load(&paths)?;

    if list {
        for entry in &cfg.trusted_links {
            // Both fields on this line are sanitised by `redact_home` before
            // printing: the `$HOME` prefix is collapsed to `~`, so the values
            // this statement writes cannot contain an absolute path under the
            // home (e.g. `~/.ssh/keys`). `entry.link` is sanitised too, not
            // just `entry.target`: `TrustedLink::link` is *documented* as
            // vault-relative, but `BrainConfig::load_lenient` deserialises it
            // with no path-shape check, so a hand-edited config can put an
            // absolute path there (tracked as #140). CodeQL
            // rust/cleartext-logging flags this anyway (it does not model
            // `redact_home` as a sanitiser); the persisted alert dismissed as
            // a false positive citing this sanitiser. Inline `// codeql[...]`
            // suppression does NOT work for Rust — do not re-add it.
            println!(
                "{} -> {}",
                redact_home(&entry.link),
                redact_home(&entry.target)
            );
        }
        return Ok(0);
    }

    if let Some(target_link) = revoke {
        let before = cfg.trusted_links.len();
        cfg.trusted_links.retain(|e| e.link != target_link);
        if cfg.trusted_links.len() == before {
            eprintln!("error: {} is not in the ledger", redact_home(&target_link));
            return Ok(1);
        }
        cfg.write(&paths)?;
        println!("revoked {}", redact_home(&target_link));
        return Ok(0);
    }

    let link = match link {
        Some(l) => l,
        None => {
            eprintln!("error: pass a link path, --list, or --revoke <link>");
            return Ok(1);
        }
    };

    let vault_root = match cfg.vault_path.clone() {
        Some(v) => std::path::PathBuf::from(v),
        None => bail!("no vault configured; run `curated-thoughts --onboard` first"),
    };
    // Refuse a `link` that is not vault-relative, *before* any join. The
    // predicate lives in the shared crate (`is_vault_relative_link`,
    // src-tauri/src/trusted_links.rs) so this CLI check and `approve_into`'s
    // own guard are ONE definition, not two. The hazard it guards:
    // `vault_root.join(&link)` — here and inside `approve_into` —
    // **replaces** the base when the argument is absolute — or, on Windows,
    // merely carries a prefix (`C:foo`) or a root (`\foo`). So
    // `ct trust /Users/me/.ssh` would escape the vault entirely, classify a
    // path the vault does not contain, and on a `Pending` verdict persist
    // that absolute string into the ledger as `TrustedLink::link`, which
    // every consumer documents as vault-relative — reaching the #140 gap
    // from the CLI instead of only by hand-editing. This early check keeps
    // every `{link}` echo below structurally incapable of carrying a
    // `$HOME`-rooted absolute path (the helper's own error is redacted at
    // the print site below).
    if !is_vault_relative_link(&link) {
        eprintln!(
            "error: link must be vault-relative, got {}",
            redact_home(&link)
        );
        return Ok(1);
    }
    // Canonicalize so classify_link's path comparisons see matching
    // prefixes (macOS /var → /private/var is the common case).
    let vault_root = std::fs::canonicalize(&vault_root).unwrap_or(vault_root);
    let link_path = vault_root.join(&link);

    // CLI-only guards: refuse to claim approval for a missing or non-symlink
    // path up-front so the user gets a useful diagnostic instead of a
    // canonicalize error from the helper.
    let meta = match std::fs::symlink_metadata(&link_path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("error: no such link {}: {e}", redact_home(&link));
            return Ok(1);
        }
    };
    if !meta.file_type().is_symlink() {
        eprintln!("error: {} is not a symlink", redact_home(&link));
        return Ok(1);
    }

    match approve_into(
        &mut cfg.trusted_links,
        &link,
        &vault_root,
        dirs::home_dir().as_deref(),
    ) {
        Ok(LinkVerdict::Denied(reason)) => {
            let target_display = std::fs::canonicalize(&link_path)
                .map(|t| t.display().to_string())
                .unwrap_or_else(|_| link_path.display().to_string());
            eprintln!(
                "refused: {} -> {} ({})",
                redact_home(&link),
                redact_home(&target_display),
                reason.message()
            );
            Ok(1)
        }
        Ok(LinkVerdict::Trusted) => {
            println!("{} is already trusted", redact_home(&link));
            Ok(0)
        }
        Ok(LinkVerdict::Pending) => {
            cfg.write(&paths)?;
            let target_display = std::fs::canonicalize(&link_path)
                .map(|t| t.display().to_string())
                .unwrap_or_else(|_| link_path.display().to_string());
            println!(
                "trusted {} -> {}",
                redact_home(&link),
                redact_home(&target_display)
            );
            Ok(0)
        }
        Err(e) => {
            eprintln!("error: {}", redact_home(&e));
            Ok(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_app_lib::db::ontology_set::{set_command, SetCommand};

    /// Split a printed command the way a POSIX shell would for the subset
    /// `set_command` emits: whitespace-separated words, single quotes
    /// literal, an unquoted `\` escapes the next character.
    fn shell_words(cmd: &str) -> Vec<String> {
        let (mut words, mut cur, mut quoted, mut in_word) =
            (Vec::new(), String::new(), false, false);
        let mut chars = cmd.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' if !quoted => {
                    cur.extend(chars.next());
                    in_word = true;
                }
                '\'' => {
                    quoted = !quoted;
                    in_word = true;
                }
                c if c.is_whitespace() && !quoted => {
                    if in_word {
                        words.push(std::mem::take(&mut cur));
                        in_word = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_word = true;
                }
            }
        }
        if in_word {
            words.push(cur);
        }
        words
    }

    /// Every `ct ontology set` fix command the gate, okf/bundle aborts and
    /// reconcile print comes from `set_command`; it must parse against THIS
    /// clap definition (review finding: freehand templates could drift
    /// from the flags and print commands that fail at the parser).
    #[test]
    fn printed_ontology_set_commands_parse() {
        for entity in [
            None,
            Some("ent_0a1b"),
            Some("ent_a; echo pwned"),
            Some("it's"),
            // A leading hyphen must stay attached (`--entity=`), else clap
            // reads the id as an option.
            Some("-ent_lead"),
        ] {
            for strict in [false, true] {
                for fallback in [false, true] {
                    if !strict && !fallback {
                        continue; // never printed: sets nothing
                    }
                    let printed = set_command(SetCommand {
                        entity,
                        strict,
                        fallback,
                    })
                    .replace("<type>", "person");
                    let words = shell_words(&printed);
                    let parsed = Ct::try_parse_from(&words)
                        .unwrap_or_else(|e| panic!("`{printed}` does not parse: {e}"));
                    let Cmd::Ontology {
                        cmd:
                            OntologyCmd::Set {
                                mode,
                                entity: e,
                                dir,
                                fallback: f,
                            },
                    } = parsed.cmd
                    else {
                        panic!("`{printed}` parsed as another command");
                    };
                    assert_eq!(e.as_deref(), entity, "{printed}");
                    assert_eq!(mode.as_deref(), strict.then_some("strict"), "{printed}");
                    assert_eq!(f.as_deref(), fallback.then_some("person"), "{printed}");
                    assert_eq!(dir, None);
                }
            }
        }
    }

    /// Task 10 (spec §10): `ct reconcile --reset-breaker` and `--allow-bulk` parse
    /// against THIS clap definition, so the printed refusal/reset guidance
    /// (and every script copying it) cannot drift from the real flags.
    /// `--allow-bulk` requires `--yes` — it is a one-run skip for an operator
    /// who has already confirmed the write, never a standalone bypass.
    #[test]
    fn reconcile_breaker_flags_parse() {
        // reset-breaker requires --yes.
        let parsed = Ct::try_parse_from(["ct", "reconcile", "--yes", "--reset-breaker"])
            .expect("reconcile --yes --reset-breaker must parse");
        let Cmd::Reconcile {
            yes,
            reset_breaker,
            allow_bulk,
            ..
        } = parsed.cmd
        else {
            panic!("parsed as another command");
        };
        assert!(yes);
        assert!(reset_breaker);
        assert!(!allow_bulk);

        // Without --yes the reset flag refuses to parse (the human gate holds).
        assert!(
            Ct::try_parse_from(["ct", "reconcile", "--reset-breaker"]).is_err(),
            "--reset-breaker must require --yes"
        );

        // allow-bulk requires --yes and is distinct from the reset.
        let parsed = Ct::try_parse_from(["ct", "reconcile", "--yes", "--allow-bulk"])
            .expect("reconcile --yes --allow-bulk must parse");
        let Cmd::Reconcile {
            yes,
            reset_breaker,
            allow_bulk,
            ..
        } = parsed.cmd
        else {
            panic!("parsed as another command");
        };
        assert!(yes);
        assert!(!reset_breaker);
        assert!(allow_bulk);
        assert!(Ct::try_parse_from(["ct", "reconcile", "--allow-bulk"]).is_err());

        // D14: `ct ontology-repair` parses with its own --yes gate and the
        // drift flags that scope to the ontology section.
        let parsed = Ct::try_parse_from([
            "ct",
            "ontology-repair",
            "--yes",
            "--confirm-drift",
            "old-hash",
        ])
        .expect("ontology-repair --yes --confirm-drift must parse");
        let Cmd::OntologyRepair {
            yes,
            confirm_drift,
            waive_drift,
        } = parsed.cmd
        else {
            panic!("parsed as another command");
        };
        assert!(yes);
        assert_eq!(confirm_drift.as_deref(), Some("old-hash"));
        assert!(waive_drift.is_none());
        assert!(Ct::try_parse_from(["ct", "ontology-repair", "--confirm-drift", "h"]).is_err());
        assert!(Ct::try_parse_from([
            "ct",
            "ontology-repair",
            "--yes",
            "--confirm-drift",
            "h",
            "--waive-drift",
            "h"
        ])
        .is_err());

        // D14: `ct heal` remains a deprecated non-breaking alias — it parses
        // to the alias variant and accepts the exact pre-split flag set.
        let parsed = Ct::try_parse_from([
            "ct",
            "heal",
            "--yes",
            "--allow-bulk",
            "--waive-drift",
            "old-hash",
        ])
        .expect("ct heal alias must parse");
        let Cmd::ReconcileAlias {
            yes,
            confirm_drift,
            waive_drift,
            reset_breaker,
            allow_bulk,
        } = parsed.cmd
        else {
            panic!("parsed as another command");
        };
        assert!(yes);
        assert!(allow_bulk);
        assert!(!reset_breaker);
        assert!(confirm_drift.is_none());
        assert_eq!(waive_drift.as_deref(), Some("old-hash"));

        // regrade gains --allow-bulk (the breaker-skip on its destructive batch).
        let parsed = Ct::try_parse_from(["ct", "evidence", "regrade", "--yes", "--allow-bulk"])
            .expect("evidence regrade --yes --allow-bulk must parse");
        let Cmd::Evidence {
            cmd: EvidenceCmd::Regrade { yes, allow_bulk },
        } = parsed.cmd
        else {
            panic!("parsed as another command");
        };
        assert!(yes);
        assert!(allow_bulk);
        assert!(
            Ct::try_parse_from(["ct", "evidence", "regrade", "--allow-bulk"]).is_err(),
            "regrade --allow-bulk must require --yes"
        );

        // re-anchor gains --yes; it is a write so the flag is the only gate.
        let parsed = Ct::try_parse_from(["ct", "evidence", "re-anchor", "--yes"])
            .expect("evidence re-anchor --yes must parse");
        let Cmd::Evidence {
            cmd: EvidenceCmd::ReAnchor { yes },
        } = parsed.cmd
        else {
            unreachable!("expected EvidenceCmd::ReAnchor");
        };
        assert!(yes);
        assert!(
            Ct::try_parse_from(["ct", "evidence", "re-anchor"]).is_ok(),
            "re-anchor without --yes must parse (dry-run default)"
        );
    }

    #[test]
    fn harvest_requires_exactly_one_of_list_out() {
        let both = ["ct", "proposals", "harvest", "--list", "--out", "/tmp/x"];
        assert!(
            Ct::try_parse_from(both).is_err(),
            "--list --out must be refused"
        );
        assert!(
            Ct::try_parse_from(["ct", "proposals", "harvest"]).is_err(),
            "neither flag must be refused"
        );
        assert!(Ct::try_parse_from(["ct", "proposals", "harvest", "--list"]).is_ok());
        assert!(Ct::try_parse_from(["ct", "proposals", "harvest", "--out", "/tmp/x"]).is_ok());
    }

    #[test]
    fn harvest_id_conflicts_with_since() {
        let both = [
            "ct",
            "proposals",
            "harvest",
            "--list",
            "--id",
            "a",
            "--since",
            "2026-12-01",
        ];
        assert!(
            Ct::try_parse_from(both).is_err(),
            "--id with --since must be refused"
        );
        assert!(Ct::try_parse_from(["ct", "proposals", "harvest", "--list", "--id", "a"]).is_ok());
        assert!(Ct::try_parse_from([
            "ct",
            "proposals",
            "harvest",
            "--out",
            "/tmp/x",
            "--since",
            "2026-12-01"
        ])
        .is_ok());
    }

    #[test]
    fn harvest_id_is_repeatable_and_agent_flag_combines() {
        let parsed = Ct::try_parse_from([
            "ct",
            "proposals",
            "harvest",
            "--list",
            "--id",
            "a",
            "--id",
            "b",
            "--include-agent-reviews",
        ])
        .expect("repeatable --id with --include-agent-reviews must parse");
        let Cmd::Proposals {
            cmd:
                ProposalsCmd::Harvest {
                    list,
                    out,
                    ids,
                    include_agent_reviews,
                    since,
                },
        } = parsed.cmd
        else {
            unreachable!("expected ProposalsCmd::Harvest");
        };
        assert!(list);
        assert_eq!(out, None);
        assert_eq!(ids, ["a", "b"]);
        assert!(include_agent_reviews);
        assert_eq!(since, None);
    }

    /// Run 7 CR5: `--since` must be exactly `YYYY-MM-DD` (spec §4.1 E1);
    /// chrono alone accepts unpadded fields.
    #[test]
    fn harvest_since_requires_exact_shape() {
        assert!(parse_since("2026-1-05").is_err(), "unpadded month");
        assert!(parse_since("2026-01-5").is_err(), "unpadded day");
        assert!(parse_since("2026-13-40").is_err(), "invalid date");
        assert!(parse_since(" 2026-01-05").is_err(), "leading space");
        let msg = parse_since("2026-1-05").unwrap_err();
        assert!(
            msg.contains("2026-1-05") && msg.contains("YYYY-MM-DD"),
            "{msg}"
        );
        assert_eq!(
            parse_since("2026-01-05").unwrap(),
            chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
        );
    }
}

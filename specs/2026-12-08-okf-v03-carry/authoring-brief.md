# AUTHORING BRIEF — spec rev 1, kanban card t_5c3efdeb (okf-v03-carry lane)

You are authoring a delivery SPEC (not implementing). Repo: curated-thoughts
worktree at your cwd, branch `lane/okf-v03-carry`. Read these first:

1. `specs/2026-12-08-okf-v03-carry/investigation.md` — THE authoritative
   investigation (committed, rev 2). It carries: the problem statement, the
   16 verified production row-rebuilding sites, the test-fixture site list,
   the OWNER RULING verbatim (preserved-absent vs explicit-null), and the
   controller's wire-contract verification (4 numbered evidence items).
   Every load-bearing claim you write must trace to this doc or to code you
   personally verified with Read/Grep in this worktree.
2. `specs/2026-12-07-expo-llm-wiki-9230-adoption/spec.md` — the house spec
   shape exemplar (this lane's parent PR #456; its §5 writer disposition
   created this lane). Match its section style: Summary, Goals/Non-goals,
   numbered Tasks with pinned file:line evidence, accepted/deferred
   dispositions, test plan, risks/rollback.
3. `src-tauri/src/db/commit.rs:1364` (`wiki_fact_outbox_payload`) and
   `:1421` (`wiki_task_outbox_payload`) — the two payload builders; verify
   their current key sets yourself before citing.

## Deliverable

Write `specs/2026-12-08-okf-v03-carry/spec.md` (rev 1) in this worktree.
It must specify:

- **Scope (owner ruling, binding):** all 16 production row-rebuilding INSERT
  sites carry `stale_after_raw` and `okf_extra` end-to-end (local row +
  outbox payload via the two builders), so local `brain.db` never drops
  engine-written values and sync payloads carry them. Targeted field
  UPDATEs (carry-safe, non-rebuild) are explicitly out of scope with the
  reason. No DDL changes: the columns exist since V34 (PR #456).
- **Ruling semantics stated exactly**: key omitted from a snapshot JSON =
  preserved-absent (leave existing value untouched); key present with
  explicit `null` = explicit clear (set NULL). CT's writers emit the keys
  when the columns are non-NULL and OMIT them when NULL? — NO: decide and
  state the emission shape carefully. The wire has no key-set validation
  (verified), so choose the shape that makes the Postgres preserved-absent
  vs explicit-null distinction DECIDABLE from the payload alone: a NULL
  column value must serialize as key-present-with-null (explicit clear),
  and the payload must never use key-omission to mean NULL. Carry the
  distinction through both builders and every rebuild INSERT (SQL NULL bind
  vs omitted bind is fine locally since the INSERT names every column — but
  the JSON payload key must always be PRESENT, null or value).
- **Wire-contract paragraph**: state the verified finding (CT transport
  schema-blind, engine pass-through verbatim, golden fixtures are
  self-referential round-trip tests) and that Postgres-side apply
  (preserved-absent/explicit-null implementation) is a companion cloud-side
  adoption, out of this repo; this PR documents the contract.
- **Per-task granularity**: one task per file cluster (commit.rs builders +
  its rebuild sites; bundle_apply.rs; tasks.rs; entities.rs;
  restore_sync.rs incl. the production-vs-cfg(test) verification), each
  with pinned file:line, the exact column-list change shape, and the RED
  test that proves the current drop (write tests FIRST, per repo
  RED-first convention — a test that inserts an engine-written
  `stale_after_raw`/`okf_extra`, runs the rebuild path, asserts
  preservation; expect it to FAIL on current main).
- **Test plan**: CI-exact commands from investigation.md's Constraints
  section (src-tauri is a standalone crate — use --manifest-path;
  --test-threads=1 with mcp-server feature for CI-verbatim; name the known
  parallel-run flakes and their serial receipt).
- **Rollback**: single revert; no data migration implications (columns
  nullable, additive carry only). Guardrails: live `~/.brain/brain.db`
  never touched; no cargo runs during spec authoring.
- **Non-goals**: OKF v0.3 exporter/importer profile lane; Postgres apply
  implementation; golden-fixture regeneration beyond what carry-through
  tests require (the golden round-trip fixtures may be extended only if a
  task needs it — call this out explicitly if so).

## Rules

- Verify every file:line you cite in THIS worktree before writing it; if a
  line drifted from investigation.md, trust the code, cite the code, and
  note the drift in the spec.
- Do not modify any source file. Deliverable is the spec.md only (you may
  run git log/show to read history; no mutations).
- Budget discipline: this is a single authoring pass, effort high. Write
  the complete spec in one go; do not iterate on style.

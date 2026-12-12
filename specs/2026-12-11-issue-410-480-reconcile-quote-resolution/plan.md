# Reconcile quote-resolution (#410 + #480) — Implementation Plan (PR #491)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The reconcile sweep grounds a `librarian_inferred` entry by its existing GLOBAL hash probe plus a quote-resolution fallback confined to the entry's own document set (owner ruling 2026-12-12, option 1: the hash probes stay global; only the quote-fallback search space is scoped). The pipeline's embedding-recovery job does not start a synthesis attempt on a document without a current watermark. One PR fixes #410 and #480: branch `lane/410-reconcile-quote-resolution`, PR #491. Commits 1–3 (rename `0151a5d2`, spec, comment fix `4d4b587d`) and the follow-up fix commits (`b6542074`, `1510ac66`) are already on the branch.

**Architecture:** A new module `src-tauri/src/db/quote_match.rs` holds the one quote matcher. The verdict path (`evidence_has_live_chunk` in `db/commit.rs`) and the re-anchor path (`db/evidence_reanchor.rs`) both call it. A `DocScope` value carries the document set of an evidence blob: the `curated_proposal_sources.doc_id` rows of the blob's `proposal_id`. The hash probes stay GLOBAL (spec §3.1 as amended, owner ruling 2026-12-12 — the chunk hash binds the document path and `documents.path` is UNIQUE); the scope confines only the quote-resolution fallback and the re-anchor quote match for linked rows. `src-tauri/src/pipeline/mod.rs` gains a new job flag (`embed_recovery`) and a watermark guard. The guard satisfies the synthesis-ledger-honesty §7.5.6 rule under owner ruling (b).

**Tech Stack:** Rust (rusqlite, tokio). Two standalone crates: `src-tauri/` (Tauri app library) and `tools/` (the `ct` CLI). They are not a cargo workspace, so every cargo command uses `--manifest-path`. This plan does not change the vitest frontend; the final task runs vitest only as a guard.

**Spec:** `specs/2026-12-11-issue-410-480-reconcile-quote-resolution/spec.md` (status `Reviewed`; owner rulings (a), (b), (c) of 2026-12-11 are in its §8).

**Status:** plan written 2026-12-11 at HEAD `1510ac66`; amended 2026-12-12 for the owner's doc-scope ruling (option 1: hash probes global, quote-fallback search space scoped) and the G2 waiver; no task has started. Task 2 is UNBLOCKED — see 'Spec deviations' item 11 and the 'Controller dispositions on owner rulings (2026-12-12)' block.

---

## Global Constraints

Each line is binding for every task.

- **RED first.** Every behavior change lands its failing test first. The task runs the RED test and records the failure text in `LEDGER.md` before it changes production code.
- **Live DB safety.** Never open a writable handle on `~/.brain/brain.db`. Tests use in-memory SQLite or scratch brains under the system temp dir or `target/tmp`. A manual inspection queries a read-only copy in scratch (`mode=ro` URI or `immutable=1`).
- **Heavy-build claim.** Before the first cargo command of each cargo phase, claim `~/.hermes/resource-coordination/heavy-build.owner` with the printf one-liner in the step. Release the claim in the phase's final step.
- **Disk floor.** Every cargo step first runs `df -Bm --output=avail /mnt/kv-work | tail -1`. Below 30720 MB, the step stops cleanly and reports. Never delete a cache to free space.
- **Build location.** `CARGO_TARGET_DIR=/mnt/kv-work/ct-worktrees/410-reconcile-lane/.cargo-shared-target` (absolute path, per `AGENTS.md` §Disk storage). A controller dispatch can name another absolute path; never use a relative path.
- **Runner env.** Every cargo command runs with `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2`. Every test run is serial: `-- --test-threads=1`.
- **CI-exact suites.** src-tauri: `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`. tools: `cargo test --manifest-path tools/Cargo.toml -- --test-threads=1`.
- **CI-exact clippy.** `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings` and `cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings`.
- **CI-exact fmt.** `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` and `cargo fmt --manifest-path tools/Cargo.toml -- --check`.
- **Formatting.** Do not hand-edit formatting. If a task's edits drift rustfmt, run `rustfmt --edition 2021 <touched file>` on each touched `.rs` file only. Never run rustfmt on `src-tauri/src/db/mod.rs`, because rustfmt then formats every child module.
- **Commits.** Each task ends with exactly one commit. Stage by an explicit file list, never a directory pathspec. The message format is `fix|test|docs|style: <summary>`, and the message ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Run `git show --stat HEAD` and confirm that the file list matches the message before the next task starts.
- **Pinned strings.** Spec §5 pins the user-facing strings that `0151a5d2` landed. No test may regress them. The historical storage identifiers stay untouched: the `healed` event kind, the `heal_checked_at` columns, the `breaker_L_heal` breaker key.
- **Owner ruling (a), 2026-12-11, verbatim:** "Approved — keep flat `ct ontology-repair`". `tools/src/bin/ct.rs` stays untouched.
- **Owner ruling (b), 2026-12-11, verbatim:** "Approved — use the ledger-state guard (§7.5.6 transient-watermark rule) rather than an attempt-count cap or permitting autonomous synthesis re-entry on un-embedded docs." Task 5 implements it.
- **Owner ruling (c), 2026-12-11, verbatim:** "Approved — keep the combined pre-split behavior with byte-identical stdout". This plan makes no change to the `ct heal` alias.
- **File boundary (parallel lane, CT kanban 1).** Do not edit these surfaces: the areas-rename body in `tools/src/cmds.rs` (`wisdom_areas_rename_cmd` and its helpers), `tools/src/bin/areas_rename.rs`, the wisdom-deposit helper lines in `tools/src/bin/ct.rs`, the watcher latch in `src-tauri/src/lib.rs`, and the `EphemeralDisclosureModal` frontend files. If a task needs one of them, stop that task and report "controller escalation" with the reason.
- **Held actions.** `gh pr ready` and the merge are held for the owner's word. No task runs them. No task pushes; the controller pushes.
- **Cite drift.** Line numbers in this plan were read at HEAD `1510ac66`. Before each edit, find the code by its symbol name (`grep -n "fn evidence_has_live_chunk" src-tauri/src/db/commit.rs`), not by line number. If a symbol is missing, stop and report.

### Shell blocks used by every cargo phase

The tasks repeat these blocks in full. They are shown here once for review.

Pre-flight (environment and disk floor):

```bash
cd /mnt/kv-work/ct-worktrees/410-reconcile-lane
export CARGO_TARGET_DIR=/mnt/kv-work/ct-worktrees/410-reconcile-lane/.cargo-shared-target
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2
avail=$(df -Bm --output=avail /mnt/kv-work | tail -1 | tr -dc '0-9')
[ "$avail" -ge 30720 ] || { echo "STOP: ${avail}MB free on /mnt/kv-work, floor is 30720MB"; exit 1; }
```

Claim (first cargo step of a phase; replace `T<n>` with the task number):

```bash
owner="$HOME/.hermes/resource-coordination/heavy-build.owner"
if [ -s "$owner" ] && ! grep -q 'lane=410-reconcile' "$owner"; then cat "$owner"; echo "STOP: heavy-build is claimed by another session"; exit 1; fi
mkdir -p "$(dirname "$owner")" && printf '%s pid=%s lane=410-reconcile task=T<n>\n' "$(date -Is)" "$$" > "$owner"
```

Release (last step of a phase):

```bash
owner="$HOME/.hermes/resource-coordination/heavy-build.owner"
grep -q 'lane=410-reconcile' "$owner" && rm -f "$owner"
```

On a linker `Bus error` (signal 7), `ENOSPC` or `os error 122`: the disk is full. Stop, release the claim, and report. Do not delete caches.

---

## File map

| File | Task | Change |
|---|---|---|
| `src-tauri/src/db/quote_match.rs` (new) | 1, 2, 3, 4 | The shared matcher, the doc-set scope type (`DocScope`), the chunk index, the match tier. The hash probe stays global — no scoped hash probe lives here. |
| `src-tauri/src/db/mod.rs` | 1 | `pub mod quote_match;` |
| `src-tauri/src/db/evidence_reanchor.rs` | 1, 2, 3, 4 | Consume the shared matcher; the `:303`/`:593` hash EXISTS probes stay global; the quote match is scoped to the row's own document set for linked rows; straddle-rescue report. |
| `src-tauri/src/db/commit.rs` | 2, 3 | Unchanged global hash probe; doc-set-scoped quote fallback in `evidence_has_live_chunk`; RED tests in `mod source_ref_grounded_tests`. |
| `tools/src/cmds.rs` | 4 | Print `straddle_rescued=` in the `ct evidence re-anchor` output lines only (not the areas-rename body). |
| `src-tauri/src/pipeline/mod.rs` | 5 | `embed_recovery` job flag, `PipelineJob::embed_recovery`, the watermark guard, RED tests. |
| `docs/ROADMAP.md` | 6 | Step 4 done mark and the corrected status lines. |
| `specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md` (new) | 1–7 | RED/GREEN records, cite drift, cycle times. |

Files this plan does not touch: `src-tauri/src/db/reconcile.rs` (spec §4: no logic change), `tools/src/bin/ct.rs` (ruling (a)), `src-tauri/src/lib.rs`, `schema.rs`, `schema_guard.rs`, every frontend file.

---

## Task outline

- Task 1 — Extract the shared quote matcher into `db/quote_match.rs` (no behavior change).
- Task 2 — Add the doc-set derivation and scope the re-anchor match (RED: a linked row must not re-anchor into another document).
- Task 3 — Quote-resolution fallback in `evidence_has_live_chunk` (RED: a hash-dead, quote-alive entry must stay grounded).
- Task 4 — Re-anchor policy: match tier and the straddle-rescue report.
- Task 5 — `pipeline/mod.rs` watermark guard per ruling (b) (RED: an embedding-recovery job must not start synthesis without a current watermark).
- Task 6 — ROADMAP Step 4 done mark (pre-merge commit).
- Task 7 — Gate battery and rebase check. The task stops before `gh pr ready`.

---

## Task 1 — Extract the shared quote matcher (no behavior change)

**Why:** Spec §3.2 step 1 requires one matcher for the verdict path and the re-anchor path, so the two paths cannot drift. Spec §4 lets the plan pin the location. This plan pins a new module, `src-tauri/src/db/quote_match.rs`. Reason: `evidence_reanchor.rs` already imports `evidence_has_live_chunk` from `commit.rs`. If `commit.rs` imported the matcher from `evidence_reanchor.rs`, the two modules would import each other.

**Files:** create `src-tauri/src/db/quote_match.rs`; modify `src-tauri/src/db/mod.rs`, `src-tauri/src/db/evidence_reanchor.rs`; create `specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md`.

**RED-first note:** This task changes no behavior, so it has no RED test. The existing `evidence_reanchor` tests are the guard. They must pass before and after the move.

- [ ] **Step 1.0: Record the baseline.** Run the pre-flight block, then the claim block with `task=T1`, then:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server db::evidence_reanchor -- --test-threads=1
```

  Expected: `0 failed`. Write down the passed count. Step 1.7 compares against it. The claim stays held until Step 1.9.

- [ ] **Step 1.1: Find the block to move.** Run:

```bash
cd /mnt/kv-work/ct-worktrees/410-reconcile-lane
grep -n "^/// One current chunk a quote matched\|^fn drift_checked\|^// Tests —" src-tauri/src/db/evidence_reanchor.rs
```

Expected at `1510ac66`: `721:/// One current chunk a quote matched.`, `942:fn drift_checked`, `962:// Tests —`. The block to move starts at the `/// One current chunk a quote matched.` line. It ends at the closing `}` of `fn drift_checked`, which is the last `}` before the `// ----` banner line above `// Tests —`. The block holds exactly these items, in this order: `MatchedChunk`, `QuoteMatch`, `normalize_for_match`, `MATCH_PREFIX_CHARS`, `MATCH_SUFFIX_CHARS`, `normalized_prefix`, `normalized_suffix`, `ChunkIndex`, `ChunkIndexRow`, `load_chunk_index`, `chunk_hash_inputs`, `match_quote_prefix`, `drift_checked`. If the block holds any other item, stop and report.

- [ ] **Step 1.2: Create `src-tauri/src/db/quote_match.rs`.** Write this header, then paste the moved block below it verbatim:

```rust
//! Shared quote matcher (#410, spec §3.2 step 1).
//!
//! One implementation for the two consumers that resolve a minted evidence
//! `quote` against the current chunks:
//!
//! - the verdict path — `crate::db::commit::evidence_has_live_chunk`, the
//!   grounding contract behind the reconcile sweep, the commit gate, regrade
//!   and repair;
//! - the re-anchor path — `crate::db::evidence_reanchor::re_anchor`
//!   (`ct evidence re-anchor`), which rewrites dead anchors.
//!
//! Moved verbatim from `evidence_reanchor.rs` (match tiers, normalization,
//! the chunk index, the drift gate); see `evidence_reanchor.rs` module docs
//! for the matching rules and their adjudication history.

use rusqlite::{Connection, OptionalExtension};

use crate::db::chunk_hash::compute_chunk_hash;
```

- [ ] **Step 1.3: Apply the mechanical edits in `quote_match.rs`.** Make exactly these edits and no others:
  1. Add `pub(crate)` to each moved `struct`, `enum`, `const` and `fn`, and to each field of `MatchedChunk`, `ChunkIndex` and `ChunkIndexRow`.
  2. Change each return type `Result<…>` to `rusqlite::Result<…>`. Every moved function performs only rusqlite operations; `compute_chunk_hash` cannot fail.
  3. In `chunk_hash_inputs`, delete the final `.map_err(Into::into)` line, so the function returns the `rusqlite::Result` from `.optional()` directly.

  After the edits, the signatures must read exactly:

```rust
pub(crate) struct MatchedChunk {
    pub(crate) chunk_id: i64,
    pub(crate) content_hash: String,
    pub(crate) start_line: i64,
    pub(crate) end_line: i64,
}
pub(crate) enum QuoteMatch { None, Ambiguous, HashMismatch, One(MatchedChunk) }
pub(crate) fn normalize_for_match(s: &str) -> String
pub(crate) const MATCH_PREFIX_CHARS: usize = 60;
pub(crate) const MATCH_SUFFIX_CHARS: usize = 60;
pub(crate) fn normalized_prefix(qn: &str) -> String
pub(crate) fn normalized_suffix(qn: &str) -> Option<String>
pub(crate) struct ChunkIndex { pub(crate) rows: Vec<ChunkIndexRow> }
pub(crate) struct ChunkIndexRow { pub(crate) id: i64, pub(crate) stored_hash: String, pub(crate) norm: String }
pub(crate) fn load_chunk_index(conn: &Connection) -> rusqlite::Result<ChunkIndex>
pub(crate) fn chunk_hash_inputs(conn: &Connection, id: i64) -> rusqlite::Result<Option<(String, i64, String)>>
pub(crate) fn match_quote_prefix(conn: &Connection, index: &ChunkIndex, quote: &str) -> rusqlite::Result<QuoteMatch>
pub(crate) fn drift_checked(conn: &Connection, row: &ChunkIndexRow) -> rusqlite::Result<QuoteMatch>
```

  (The block above lists signatures for review. The code keeps the moved bodies and the existing `#[derive(Debug, Clone)]` on `MatchedChunk`.)

- [ ] **Step 1.4: Register the module.** In `src-tauri/src/db/mod.rs`, add one line between `pub mod queue;` and `pub mod reconcile;`:

```rust
pub mod quote_match;
```

- [ ] **Step 1.5: Import the matcher in `evidence_reanchor.rs`.** Delete the moved block from `evidence_reanchor.rs`. Add this line after `use crate::db::commit::evidence_has_live_chunk;`:

```rust
use crate::db::quote_match::{load_chunk_index, match_quote_prefix, QuoteMatch};
```

  Then delete each top-level `use` item that the move left unused. The compiler names them as `unused import` warnings in Step 1.7. Expected candidates: `crate::db::chunk_hash::compute_chunk_hash` (the tests module imports it on its own) and `OptionalExtension` (only if no remaining code in the file calls `.optional()`).

- [ ] **Step 1.6: Fix test-module imports.** The `mod tests` block in `evidence_reanchor.rs` calls `normalize_for_match` (in `tier2_parts`) and can call other moved items. For each name the compiler reports as unresolved inside `mod tests`, add one import line inside `mod tests`, below `use super::*;`:

```rust
    use crate::db::quote_match::normalize_for_match;
```

  Never add a test-only name to the top-level `use` line; clippy `-D warnings` fails on an import that only tests use.

- [ ] **Step 1.7: Build and run the guard tests.** Run the pre-flight block again (the claim from Step 1.0 is still held), then:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server db::evidence_reanchor -- --test-threads=1
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server db::commit -- --test-threads=1
```

  Expected: both runs report `test result: ok.` with `0 failed`. The `db::evidence_reanchor` passed count must equal the baseline count from Step 1.0.

- [ ] **Step 1.8: Clippy and fmt.** Run:

```bash
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
```

  Expected: clippy exits 0; fmt prints no diff. On fmt drift, run `rustfmt --edition 2021 src-tauri/src/db/quote_match.rs src-tauri/src/db/evidence_reanchor.rs` and re-run the check.

- [ ] **Step 1.9: Release the claim.** Run the release block.

- [ ] **Step 1.10: Create `LEDGER.md`.** Write `specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md` with this content, and fill each `<…>` field from the real output of Step 1.7:

```markdown
# LEDGER — #410 + #480 reconcile quote-resolution (PR #491)

Lane record. Archived in-tree with the PR (AGENTS.md §Lifecycle).

## Cite drift (read at 1510ac66)

- `reconcile.rs` grounded calls: spec §2 says `:97`, `:142`; HEAD has `:100`, `:145` (b6542074 fmt drift).

## Task records

- T1 (matcher extraction, no behavior change): db::evidence_reanchor <N> passed before, <N> passed after; db::commit <M> passed.
```

- [ ] **Step 1.11: Commit.**

```bash
git add src-tauri/src/db/quote_match.rs src-tauri/src/db/mod.rs src-tauri/src/db/evidence_reanchor.rs specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "fix: extract the shared quote matcher into db/quote_match.rs (#410 prep, no behavior change)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: the four files above, nothing else.

---

## Task 2 — Doc-set derivation and the scoped re-anchor match

**Why:** Spec §3.1, §3.2 and §3.4 as amended (owner ruling 2026-12-12, option 1). The hash probes stay GLOBAL and unmodified: `evidence_has_live_chunk`'s probe (`commit.rs:728`, served by the global `idx_chunks_content_hash`) and the re-anchor EXISTS probes (`evidence_reanchor.rs:303`, `:593`) keep exactly today's SQL, because the chunk hash binds the document path (`chunk_hash.rs:16-26`) and `documents.path` is UNIQUE (`schema.rs:33`) — a doc-scoped hash probe protects nothing and adds doc-id-churn risk (Tier-3 review MAJOR-1, verified). What IS scoped: the re-anchor QUOTE match (linked rows search only the row's own document set; unlinked rows keep today's global match) and, in Task 3, the quote-fallback search space.

**Doc scope rule (spec §3.2/§3.4 as amended):** The scope is a SET, and it feeds ONLY the quote-fallback search space (verdict path, Task 3) and the re-anchor quote match. The blob's top-level `proposal_id` key selects the rows `SELECT doc_id FROM curated_proposal_sources WHERE proposal_id = ?1`. A proposal can have more than one source document (one `trigger` row and zero or more `evidence` rows, `okf_ddl.rs:271-276`), so the scope is a set, not one `doc_id`. A blob without a `proposal_id`, or a proposal without source rows, gets `DocScope::Global`: the hash probes are global either way (spec §3.1 as amended), Global runs no quote fallback (Task 3), and Global keeps today's unconfined re-anchor match. The hash probes never consult the scope — today's SQL is untouched. See "Spec deviations" items 1 and 2.

**Files:** modify `src-tauri/src/db/quote_match.rs`, `src-tauri/src/db/commit.rs` (tests only — the hash probe itself is untouched), `src-tauri/src/db/evidence_reanchor.rs`, `LEDGER.md`.

- [ ] **Step 2.1: Write the RED and pin tests in `commit.rs`.** Find the module with `grep -n "^mod source_ref_grounded_tests" src-tauri/src/db/commit.rs`. Append these items at the end of that module, before its closing `}`:

```rust
    // ── #410 doc scope + quote resolution (spec 2026-12-11 §3, §6) ──────────

    /// #410 fixture: one document row; returns its id.
    fn doc_410(conn: &Connection, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES (?1, 'h', 'user_doc', 'indexed')",
            [path],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// #410 fixture: one chunk carrying the REAL position-bound hash
    /// (text || path || position); returns (chunk_id, hash).
    fn chunk_410(
        conn: &Connection,
        doc_id: i64,
        path: &str,
        text: &str,
        position: usize,
    ) -> (i64, String) {
        let hash = crate::db::chunk_hash::compute_chunk_hash(text, path, position);
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, ?2, ?3, 1, 9, 'ent', ?4)",
            rusqlite::params![doc_id, text, position as i64, hash],
        )
        .unwrap();
        (conn.last_insert_rowid(), hash)
    }

    /// #410 fixture: a proposal whose source documents are `doc_ids`
    /// (first = trigger, rest = evidence).
    fn link_proposal_410(conn: &Connection, proposal_id: &str, doc_ids: &[i64]) {
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES (?1, 'new_entity', 'test-model', 1)",
            [proposal_id],
        )
        .unwrap();
        for (i, doc_id) in doc_ids.iter().enumerate() {
            let role = if i == 0 { "trigger" } else { "evidence" };
            conn.execute(
                "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![proposal_id, doc_id, role],
            )
            .unwrap();
        }
    }

    /// #410 fixture: a live librarian_inferred entry plus its evidence row on
    /// a settled (V20-stamped) brain; returns the entry's source_ref token.
    fn fact_410(conn: &Connection, entry_id: &str, proposal_id: &str, evidence_json: &str) -> String {
        conn.execute("INSERT OR IGNORE INTO schema_version (version) VALUES (20)", [])
            .unwrap();
        let token = librarian_source_ref_token(entry_id);
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES (?1,'ent','t','b','[]','inferred','librarian_inferred',?2,1,1,0)",
            rusqlite::params![entry_id, token],
        )
        .unwrap();
        insert_librarian_evidence(conn, entry_id, proposal_id, evidence_json, false, 1).unwrap();
        token
    }

    /// #410 spec §6 test 2 — the "Hash-probe scope pin" (pin, green before
    /// and after; owner ruling 2026-12-12): the hash probe is GLOBAL — an
    /// entry whose evidence hash is live in ANY document stays grounded even
    /// when its own document set misses that document; the doc set can never
    /// narrow the hash probe. A cross-document hash match is unreachable in
    /// live data (the hash binds the path, `chunk_hash.rs:16-26`;
    /// `documents.path` UNIQUE, `schema.rs:33`), so this pin uses a synthetic
    /// shared hash string.
    #[test]
    fn hash_probe_is_global_when_own_doc_set_misses_the_document() {
        let conn = open_in_memory().unwrap();
        let doc_a = doc_410(&conn, "/v/a.md");
        let doc_b = doc_410(&conn, "/v/b.md");
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, 'unrelated text in another document', 0, 1, 1, 'ent', 'h_shared')",
            [doc_b],
        )
        .unwrap();
        link_proposal_410(&conn, "prop_cross", &[doc_a]);
        let token = fact_410(
            &conn,
            "fact_cross",
            "prop_cross",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"h_shared","quote":"","start_line":1,"end_line":1}],"proposal_id":"prop_cross"}"#,
        );
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "the hash probe is global: a hash live in any document grounds the entry even when its own document set misses that document (spec §3.1/§6 test 2, owner ruling 2026-12-12)"
        );
    }

    /// #410 pin (green before and after): a hash live in the proposal's own
    /// document still grounds the entry.
    #[test]
    fn same_doc_hash_still_grounds_linked_entry() {
        let conn = open_in_memory().unwrap();
        let doc_a = doc_410(&conn, "/v/a.md");
        let (chunk_id, hash) = chunk_410(&conn, doc_a, "/v/a.md", "kept text", 0);
        link_proposal_410(&conn, "prop_same", &[doc_a]);
        let evidence = serde_json::json!({
            "proposal_id": "prop_same",
            "evidence": [{"chunk_id": chunk_id, "content_hash": hash, "quote": "kept text",
                          "start_line": 1, "end_line": 9}],
        })
        .to_string();
        let token = fact_410(&conn, "fact_same", "prop_same", &evidence);
        assert!(source_ref_is_still_grounded(&conn, &token));
    }

    /// #410 pin (green before and after; spec §3.2 as amended): a blob whose
    /// proposal has no source rows runs no quote fallback and keeps the
    /// global probe.
    #[test]
    fn unlinked_proposal_keeps_global_hash_probe() {
        let conn = open_in_memory().unwrap();
        let doc_b = doc_410(&conn, "/v/b.md");
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, 'text', 0, 1, 1, 'ent', 'h_global')",
            [doc_b],
        )
        .unwrap();
        let token = fact_410(
            &conn,
            "fact_unlinked",
            "prop_unlinked",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"h_global","quote":"","start_line":1,"end_line":1}],"proposal_id":"prop_unlinked"}"#,
        );
        assert!(source_ref_is_still_grounded(&conn, &token));
    }
```

- [ ] **Step 2.2: Write the RED test in `evidence_reanchor.rs`.** Append this test at the end of `mod tests`, before its closing `}`:

```rust
    /// #410 doc scope (spec §3.4; RED before Task 2): a linked row whose
    /// quote survives only in ANOTHER document must not re-anchor there.
    #[test]
    fn linked_row_does_not_reanchor_into_another_document() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/source.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        let source_doc = conn.last_insert_rowid();
        // seed_chunk writes into DOC_PATH — a document outside the proposal.
        let text = "the decisive quote here";
        let other_hash = compute_chunk_hash(text, DOC_PATH, 0usize);
        seed_chunk(&conn, text, 0, &other_hash);
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES ('prop_scoped', 'new_entity', 'test-model', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop_scoped', ?1, 'trigger')",
            [source_doc],
        )
        .unwrap();
        seed_flagged(
            &conn,
            "fact_scoped",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_scoped"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    "the decisive quote here"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(
            report.items_reanchored, 0,
            "the rescue must stay inside the proposal's documents"
        );
        assert_eq!(report.items_unresolved, 1);
        assert!(!stored_json(&conn, "fact_scoped").contains(&other_hash));
    }
```

- [ ] **Step 2.3: Run the RED tests.** Run the pre-flight block, then the claim block with `task=T2`, then:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server -- --test-threads=1 hash_probe_is_global_when_own_doc_set_misses_the_document linked_row_does_not_reanchor_into_another_document same_doc_hash_still_grounds_linked_entry unlinked_proposal_keeps_global_hash_probe
```

  Expected: `3 passed; 1 failed`. The three pins (`hash_probe_is_global_when_own_doc_set_misses_the_document`, `same_doc_hash_still_grounds_linked_entry`, `unlinked_proposal_keeps_global_hash_probe`) are green before and after — the global probe is today's behavior (spec §3.1 as amended, owner ruling 2026-12-12). The failure must be exactly this one, with this text:
  - `linked_row_does_not_reanchor_into_another_document` panics with `assertion \`left == right\` failed: the rescue must stay inside the proposal's documents` and `left: 1`, `right: 0`.

  If a failure has any other cause (for example, a fixture `INSERT` error), fix the fixture, not the production code, and re-run. Record the failure text in `LEDGER.md` under `T2 RED`.

- [ ] **Step 2.4: Add the scope type to `quote_match.rs`.** Add `use serde_json::Value;` below the existing `use` lines. Append this code at the end of the file. Note there is NO scoped hash-probe helper here: the hash probes stay global (spec §3.1 as amended), so the callers keep today's probe SQL untouched.

```rust
/// The documents an evidence blob's QUOTE may resolve in (#410, spec §3.2/§3.4
/// as amended by the owner ruling 2026-12-12). The hash probes are GLOBAL for
/// every blob (spec §3.1 as amended); this scope confines only the
/// quote-fallback search space and the re-anchor quote match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DocScope {
    /// The blob names no proposal with recorded source documents. The
    /// verdict path runs no quote fallback (global quote resolution is
    /// rejected, spec §7), and the re-anchor match is unconfined (today's
    /// behavior for unlinked rows).
    Global,
    /// The `curated_proposal_sources.doc_id` set of the blob's proposal.
    Docs(Vec<i64>),
}

impl DocScope {
    /// True when a chunk of `doc_id` is inside the scope.
    pub(crate) fn admits(&self, doc_id: i64) -> bool {
        match self {
            DocScope::Global => true,
            DocScope::Docs(ids) => ids.contains(&doc_id),
        }
    }
}

/// Derive the scope from the blob's top-level `proposal_id` key (the same
/// value `librarian_evidence.proposal_id` carries — both are written by
/// `evidence_json_with_hashes`).
pub(crate) fn doc_scope_for(conn: &Connection, evidence: &Value) -> rusqlite::Result<DocScope> {
    let Some(proposal_id) = evidence
        .get("proposal_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    else {
        return Ok(DocScope::Global);
    };
    let mut stmt = conn.prepare(
        "SELECT doc_id FROM curated_proposal_sources WHERE proposal_id = ?1 ORDER BY doc_id",
    )?;
    let ids = stmt
        .query_map([proposal_id], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(if ids.is_empty() {
        DocScope::Global
    } else {
        DocScope::Docs(ids)
    })
}
```

- [ ] **Step 2.5: Give the chunk index a doc id and scope the match.** In `quote_match.rs`, make these edits:
  1. Add the field `pub(crate) doc_id: i64,` to `ChunkIndexRow`, after `id`.
  2. Replace the body of `load_chunk_index` with the code below. It adds `index_from_rows`, which Task 3 reuses.
  3. Add the parameter `scope: &DocScope` to `match_quote_prefix`, after `quote`. In both tiers, add the filter `scope.admits(r.doc_id)` to the row scan.

```rust
pub(crate) fn load_chunk_index(conn: &Connection) -> rusqlite::Result<ChunkIndex> {
    // Memory note (T3 m8): this keeps the NORMALIZED TEXT of every chunk in
    // RAM for the whole pass, and matching cost is dead_items × chunks —
    // fine at the current brain size (~413 docs), but a brain an order of
    // magnitude larger needs a bounded/LRU index or a SQL-side candidate
    // prefilter before calling re_anchor on it.
    let mut stmt = conn.prepare(
        "SELECT c.id, c.doc_id, c.chunk_text, c.content_hash
           FROM chunks c
           JOIN documents d ON d.id = c.doc_id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(index_from_rows(rows))
}

/// Build the normalized index from `(id, doc_id, chunk_text, content_hash)`.
fn index_from_rows(rows: Vec<(i64, i64, String, String)>) -> ChunkIndex {
    ChunkIndex {
        rows: rows
            .into_iter()
            .map(|(id, doc_id, text, stored_hash)| ChunkIndexRow {
                id,
                doc_id,
                stored_hash,
                norm: format!(" {} ", normalize_for_match(&text)),
            })
            .collect(),
    }
}
```

  The new signature and the two scoped scans in `match_quote_prefix`:

```rust
pub(crate) fn match_quote_prefix(
    conn: &Connection,
    index: &ChunkIndex,
    quote: &str,
    scope: &DocScope,
) -> rusqlite::Result<QuoteMatch> {
    // … unchanged normalization and padding …

    // Tier 1: full normalized quote in exactly one in-scope chunk.
    let mut full: Vec<&ChunkIndexRow> = index
        .rows
        .iter()
        .filter(|r| scope.admits(r.doc_id) && r.norm.contains(padded_qn.as_str()))
        .collect();

    // … unchanged tier-1 decision and tier-2 length/prefix setup …

    // Tier 2 textual candidates (distinct in-scope chunk ids).
    let mut candidates: Vec<&ChunkIndexRow> = Vec::new();
    for row in &index.rows {
        if scope.admits(row.doc_id)
            && row.norm.contains(padded_prefix.as_str())
            && !candidates.iter().any(|c| c.id == row.id)
        {
            candidates.push(row);
        }
    }

    // … unchanged suffix narrowing and drift gate …
}
```

  The `// … unchanged …` comments mark code that stays as it is; do not type them into the file.

- [ ] **Step 2.6: Leave `evidence_has_live_chunk`'s hash probe global.** Spec §3.1 as amended (owner ruling 2026-12-12, option 1): `evidence_has_live_chunk`'s hash probe (`SELECT 1 FROM chunks WHERE content_hash = ?1`, `commit.rs:728`, served by the global `idx_chunks_content_hash`) is UNMODIFIED in this task. The chunk hash binds the document path (`chunk_hash.rs:16-26`) and `documents.path` is UNIQUE (`schema.rs:33`), so a global probe can never ground an entry from a different LIVE document, and doc-scoping it would only add doc-id-churn risk (Tier-3 review MAJOR-1, verified 2026-12-12). `evidence_has_live_chunk` gains no production code in this task; the doc-set derivation joins the fallback in Step 3.5. The `idx_chunks_doc_hash` (`schema.rs:163-166`) partial index is not consumed by this fix. (No edit in `commit.rs` production code in this step; Step 2.1 added only tests.)

- [ ] **Step 2.7: Scope the re-anchor quote match; the hash EXISTS probes stay global.** In `evidence_reanchor.rs`:
  1. Extend the import line to `use crate::db::quote_match::{doc_scope_for, load_chunk_index, match_quote_prefix, QuoteMatch};` (there is no `hash_is_live` import — the probes stay global).
  2. In `re_anchor`'s match loop (`for (entry_id, evidence_json, unanchored_flag, held) in live_rows`), add this line directly after the `let Ok(mut value) = … else { continue; };` statement and before `let Some(evidence) = value.get_mut(…)`:

```rust
        // #410 spec §3.2/§3.4 (owner ruling 2026-12-12): the hash EXISTS
        // probes stay global; only the quote match below is confined to the
        // row's own document set for linked rows (Global keeps today's
        // unconfined match for unlinked blobs).
        let scope = doc_scope_for(conn, &value)?;
```

  3. The hash EXISTS probes at the `:303` and `:593` sites stay UNCHANGED — today's global shape (`SELECT EXISTS(SELECT 1 FROM chunks WHERE content_hash = ?1)`), spec §3.4 as amended: only the quote match is scoped; the probe needs no confinement.
  4. Change the call `match_quote_prefix(conn, &chunk_index, quote)?` to `match_quote_prefix(conn, &chunk_index, quote, &scope)?`.

  Leave the `:312` chunk-id probe unchanged (no probe of any kind is scoped in this plan; see "Spec deviations" item 4).

- [ ] **Step 2.8: Run GREEN.** Run the Step 2.3 command again. Expected: `4 passed; 0 failed`. Then run the module guards:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server db::evidence_reanchor -- --test-threads=1
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server db:: -- --test-threads=1
```

  Expected: `0 failed` in both. If an existing test fails, classify it before any change: (a) the test seeds a linked proposal whose quote survives outside the row's own document set and expects a re-anchor there — the test encodes the #410 quote-rescue leak; update its assertion, add a comment citing spec §3.2/§3.4 as amended, and record the test name in `LEDGER.md`; (b) any other cause — stop and report. (No existing test can fail because a hash grounds across documents: the probes are global before and after, owner ruling 2026-12-12.)

- [ ] **Step 2.9: Clippy, fmt, release.** Run:

```bash
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
```

  Expected: clippy exits 0; fmt prints no diff (on drift: `rustfmt --edition 2021` on the three touched `.rs` files). Then run the release block.

- [ ] **Step 2.10: LEDGER and commit.** Append the `T2 RED` failure texts (Step 2.3) and the `T2 GREEN` counts (Step 2.8) to `LEDGER.md`. Then:

```bash
git add src-tauri/src/db/quote_match.rs src-tauri/src/db/commit.rs src-tauri/src/db/evidence_reanchor.rs specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "fix: scope the re-anchor quote match to the proposal's source documents (#410; hash probes stay global)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: the four files above, nothing else.

---

## Task 3 — Quote-resolution fallback in `evidence_has_live_chunk`

**Why:** Spec §3.2. The quote survives the chunk wipe inside `librarian_evidence.evidence_json` (minted at `synthesis.rs:1038` as the whole old chunk text). When no evidence item's hash is live under the GLOBAL probe (spec §3.1 as amended — the probe itself is untouched), `evidence_has_live_chunk` must try quote resolution before it returns `false`. A unique tier-1 or tier-2 match (`QuoteMatch::One`) grounds the entry. `Ambiguous`, `HashMismatch` and `None` do not ground it (spec §3.2 step 5). The fallback runs only for `DocScope::Docs`; an unlinked blob gets no fallback and keeps today's global-probe-only behavior (spec §3.2 as amended; spec §7 rejects global quote resolution).

**Effect on every caller:** `evidence_has_live_chunk` is the shared grounding contract. The reconcile sweep (`source_ref_is_still_grounded`), the commit gate (`commit.rs:2018`, `:2544`), regrade (`evidence_regrade.rs:234`, `:333`), repair (`evidence_repair.rs:313`), bundle apply (`bundle_apply.rs:601`), re-anchor and `tools/src/reindex.rs:726` all gain the fallback. This is intended: a quote-resolvable entry is grounded for every writer, so the `unanchored == !grounded` invariant holds everywhere. The adjudication-hold check in `source_ref_is_still_grounded` runs before `evidence_has_live_chunk` and stays unchanged (spec §3.2 step 5).

**Files:** modify `src-tauri/src/db/quote_match.rs`, `src-tauri/src/db/commit.rs`, `src-tauri/src/db/evidence_reanchor.rs` (tests only), `LEDGER.md`.

- [ ] **Step 3.1: Write the RED and pin tests in `commit.rs`.** Append these items at the end of `mod source_ref_grounded_tests`, after the Task 2 tests:

```rust
    /// The #410 resplit fixture: a long quote (the librarian quotes the WHOLE
    /// old chunk) and a current chunk that holds only its first twelve
    /// sentences, re-cased and re-wrapped. The full quote fits no chunk, so
    /// only tier 2 (the normalized 60-char prefix) can resolve it.
    fn resplit_410() -> (String, String) {
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!("Word number {i} in the long, decisive quote text. "));
        }
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!("WORD  NUMBER {i} IN THE long decisive\nquote text,\n"));
        }
        (quote, chunk_text)
    }

    fn dead_hash_evidence_410(proposal_id: &str, quote: &str) -> String {
        serde_json::json!({
            "proposal_id": proposal_id,
            "evidence": [{"chunk_id": 999, "content_hash": "dead_hash_410", "quote": quote,
                          "start_line": 10, "end_line": 20}],
        })
        .to_string()
    }

    /// #410 spec §6 test 1, verdict half (RED before Task 3): a re-chunked
    /// entry whose hash died but whose quote tier-2-resolves in its own
    /// document stays grounded.
    #[test]
    fn rechunked_same_doc_quote_keeps_entry_grounded() {
        let conn = open_in_memory().unwrap();
        let path = "/v/rechunked.md";
        let doc = doc_410(&conn, path);
        let (quote, chunk_text) = resplit_410();
        chunk_410(&conn, doc, path, &chunk_text, 3);
        link_proposal_410(&conn, "prop_rechunk", &[doc]);
        let token = fact_410(
            &conn,
            "fact_rechunk",
            "prop_rechunk",
            &dead_hash_evidence_410("prop_rechunk", &quote),
        );
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "a hash-dead entry whose quote resolves in its own document must stay grounded (spec §3.2)"
        );
    }

    /// #410 end to end (RED before Task 3): the reconcile sweep keeps the
    /// quote-resolvable entry. `allow_bulk` is set because a one-row
    /// selection whose only row is doomed trips the breaker
    /// (doomed == selection), which would hide the pre-fix soft-delete.
    #[test]
    fn reconcile_sweep_keeps_quote_resolvable_entry() {
        let mut conn = open_in_memory().unwrap();
        let path = "/v/sweep.md";
        let doc = doc_410(&conn, path);
        let (quote, chunk_text) = resplit_410();
        chunk_410(&conn, doc, path, &chunk_text, 3);
        link_proposal_410(&conn, "prop_sweep", &[doc]);
        fact_410(
            &conn,
            "fact_sweep",
            "prop_sweep",
            &dead_hash_evidence_410("prop_sweep", &quote),
        );
        let summary = crate::db::reconcile::reconcile_invalid_sources_conn_opts(
            &mut conn,
            std::path::PathBuf::new(),
            crate::db::reconcile::ReconcileOpts { allow_bulk: true },
        )
        .unwrap();
        assert_eq!(summary.evaluated, 1);
        assert_eq!(
            summary.soft_deleted, 0,
            "the sweep must keep an entry whose quote resolves in its own document (#410)"
        );
        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'fact_sweep'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(deleted_at.is_none());
    }

    /// #410 spec §6 test 5 (pin, green before and after): a quote that
    /// resolves nowhere in the entry's documents still falls.
    #[test]
    fn quote_resolving_nowhere_still_falls() {
        let conn = open_in_memory().unwrap();
        let path = "/v/edited.md";
        let doc = doc_410(&conn, path);
        chunk_410(&conn, doc, path, "completely rewritten words with nothing in common", 0);
        link_proposal_410(&conn, "prop_edited", &[doc]);
        let token = fact_410(
            &conn,
            "fact_edited",
            "prop_edited",
            &dead_hash_evidence_410("prop_edited", "the decisive quote here"),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }

    /// #410 spec §3.2 step 5 (pin, green before and after): an ambiguous
    /// same-doc match never silently rescues.
    #[test]
    fn ambiguous_same_doc_quote_does_not_rescue() {
        let conn = open_in_memory().unwrap();
        let path = "/v/twice.md";
        let doc = doc_410(&conn, path);
        chunk_410(&conn, doc, path, "intro the decisive quote here", 0);
        chunk_410(&conn, doc, path, "the decisive quote here again", 1);
        link_proposal_410(&conn, "prop_twice", &[doc]);
        let token = fact_410(
            &conn,
            "fact_twice",
            "prop_twice",
            &dead_hash_evidence_410("prop_twice", "the decisive quote here"),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }
```

  Spec §6 test 3 (the adjudication hold stays blocking) is the existing test `adjudication_hold_keeps_ungrounded_row_from_reconcile` in the same module. Task 3 runs it by name; it needs no new test.

- [ ] **Step 3.2: Write the re-anchor pin in `evidence_reanchor.rs`.** This test pins spec §6 test 1, re-anchor half: the rewrite carries the recomputed hash, the chunk id and the line bounds. It passes after Task 2 and must still pass after Task 3. Append it at the end of `mod tests`:

```rust
    /// #410 spec §6 test 1, re-anchor half (pin): a linked row re-anchors
    /// inside its own document with the RECOMPUTED hash and the chunk's
    /// line bounds.
    #[test]
    fn linked_row_reanchors_in_own_document_with_recomputed_hash() {
        let conn = open_in_memory().unwrap();
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!(
                "Word number {} in the long, decisive quote text. ",
                i
            ));
        }
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!(
                "WORD  NUMBER {} IN THE long decisive\nquote text,\n",
                i
            ));
        }
        let live_hash = compute_chunk_hash(&chunk_text, DOC_PATH, 3usize);
        let chunk_id = seed_chunk(&conn, &chunk_text, 3, &live_hash);
        let doc_id: i64 = conn
            .query_row(
                "SELECT id FROM documents WHERE path = ?1",
                [DOC_PATH],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES ('prop_own', 'new_entity', 'test-model', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop_own', ?1, 'trigger')",
            [doc_id],
        )
        .unwrap();
        seed_flagged(
            &conn,
            "fact_own",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_own"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        let v: Value = serde_json::from_str(&stored_json(&conn, "fact_own")).unwrap();
        let item = &v["evidence"][0];
        assert_eq!(item["chunk_id"], Value::from(chunk_id));
        assert_eq!(item["content_hash"], Value::from(live_hash.as_str()));
        assert_eq!(item["start_line"], Value::from(1));
        assert_eq!(item["end_line"], Value::from(99));
        assert_eq!(stored_unanchored(&conn, "fact_own"), 0);
    }
```

- [ ] **Step 3.3: Run the RED tests.** Run the pre-flight block, then the claim block with `task=T3`, then:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server -- --test-threads=1 rechunked_same_doc_quote_keeps_entry_grounded reconcile_sweep_keeps_quote_resolvable_entry quote_resolving_nowhere_still_falls ambiguous_same_doc_quote_does_not_rescue linked_row_reanchors_in_own_document_with_recomputed_hash adjudication_hold_keeps_ungrounded_row_from_reconcile
```

  Expected: `4 passed; 2 failed`. The failures must be exactly these two:
  - `rechunked_same_doc_quote_keeps_entry_grounded` panics with `a hash-dead entry whose quote resolves in its own document must stay grounded (spec §3.2)`.
  - `reconcile_sweep_keeps_quote_resolvable_entry` panics with `assertion \`left == right\` failed: the sweep must keep an entry whose quote resolves in its own document (#410)` and `left: 1`, `right: 0`. If it instead panics on the `.unwrap()` of the reconcile call, the pre-fix soft-delete path failed inside the fixture. Read the error, fix the fixture (not production code), and re-run until the assertion failure above appears.

  Record both failure texts in `LEDGER.md` under `T3 RED`.

- [ ] **Step 3.4: Add the scoped chunk index to `quote_match.rs`.** Append this function after `index_from_rows`:

```rust
/// The chunk index for the given documents only — the verdict path's quote
/// fallback loads it per call, so its cost is bounded by the entry's own
/// documents, not the whole brain.
pub(crate) fn load_chunk_index_for_docs(
    conn: &Connection,
    doc_ids: &[i64],
) -> rusqlite::Result<ChunkIndex> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.doc_id, c.chunk_text, c.content_hash
           FROM chunks c
           JOIN documents d ON d.id = c.doc_id
          WHERE c.doc_id = ?1",
    )?;
    let mut rows = Vec::new();
    for doc_id in doc_ids {
        let part = stmt
            .query_map([doc_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.extend(part);
    }
    Ok(index_from_rows(rows))
}
```

- [ ] **Step 3.5: Add the fallback to `evidence_has_live_chunk`.** In `commit.rs`, add the scope derivation inside `evidence_has_live_chunk` — directly after the `let Some(evidence) = …` statement, before the hash-probe loop. The hash probe itself stays global; the scope feeds ONLY this fallback:

```rust
    // #410 spec §3.2 (owner ruling 2026-12-12): the scope feeds ONLY the
    // quote fallback below. The hash probe above stays global (spec §3.1
    // as amended).
    let scope = crate::db::quote_match::doc_scope_for(conn, &value)?;
```

  and replace the final `Ok(false)` of `evidence_has_live_chunk` with:

```rust
    // #410 spec §3.2: no hash is live under the global probe — try quote
    // resolution against the entry's own document set (never the whole
    // brain: global quote resolution is rejected, spec §7). A unique tier-1
    // or tier-2 match grounds the entry; ambiguous, drifted and unmatched
    // quotes do not (never a silent rescue). An unlinked blob
    // (DocScope::Global) gets no fallback and keeps the global-probe-only
    // behavior.
    if let crate::db::quote_match::DocScope::Docs(doc_ids) = &scope {
        let quotes: Vec<&str> = evidence
            .iter()
            .filter_map(|e| e.get("quote").and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .collect();
        if !quotes.is_empty() {
            let index = crate::db::quote_match::load_chunk_index_for_docs(conn, doc_ids)?;
            for quote in quotes {
                if let crate::db::quote_match::QuoteMatch::One(_) =
                    crate::db::quote_match::match_quote_prefix(conn, &index, quote, &scope)?
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
```

  Add one sentence to the doc comment of `evidence_has_live_chunk`: `When no anchor is live and the scope is known, a unique quote match inside the scope grounds the blob (#410, spec §3.2).`

- [ ] **Step 3.6: Run GREEN.** Run the Step 3.3 command again. Expected: `6 passed; 0 failed`. Then run the full src-tauri suite INCLUDING the integration targets, because every caller of `evidence_has_live_chunk` gains the fallback (the contract is also called from `tools/src/reindex.rs:726` and exercised by the integration targets — T3 review MINOR-4), then the tools suite:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1
cargo test --manifest-path tools/Cargo.toml -- --test-threads=1
```

  Classification rule for a failure in either run: read the failing test. If it encodes the #410 bug (a quote rescue that ignores the entry's own document set — a rescue the fix intentionally narrows; the hash probes are global before and after, owner ruling 2026-12-12), update the test to the fixed behavior and note it in `LEDGER.md` under `T3 GREEN classifications`. Any other failure: STOP and report — do not fix unrelated tests in this lane.

  Expected: `0 failed`. If an existing test fails, classify it before any change: (a) the test seeds a linked proposal, re-chunks or deletes an anchor while the quote text survives in a same-proposal document, and expects the entry to fall or the flag to read 1 — the test encodes the #410 bug; update its assertion, add a comment citing spec §3.2, and record the test name in `LEDGER.md`; (b) any other cause — stop and report.

- [ ] **Step 3.7: Clippy, fmt, release.** Run:

```bash
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
```

  Expected: clippy exits 0; fmt prints no diff (on drift: `rustfmt --edition 2021` on the touched `.rs` files). Then run the release block.

- [ ] **Step 3.8: LEDGER and commit.** Append `T3 RED` and `T3 GREEN` records to `LEDGER.md`. Add this note under `T3`: `Re-anchor report: a linked, quote-resolvable row now counts as entries_already_anchored (the shared contract grounds it before the pass), not entries_regrounded; its dead items are still rewritten.` Then:

```bash
git add src-tauri/src/db/quote_match.rs src-tauri/src/db/commit.rs src-tauri/src/db/evidence_reanchor.rs specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "fix: ground evidence by doc-scoped quote resolution when no anchor hash is live (#410)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: the four files above, nothing else.

---

## Task 4 — Re-anchor policy: match tier and the straddle-rescue report

**Why:** Spec §3.3. Tier 1 anchors to the containing chunk's own span (today's behavior). A tier-2 match is a straddle rescue: the quote spans a chunk seam, and the anchor is the prefix chunk. The report must flag each straddle rescue. The Q5 default stands: a verbatim quote anywhere in the same document counts as live.

**Files:** modify `src-tauri/src/db/quote_match.rs`, `src-tauri/src/db/evidence_reanchor.rs`, `tools/src/cmds.rs` (the `ct evidence re-anchor` output lines only), `LEDGER.md`.

- [ ] **Step 4.1: Write the RED tests in `evidence_reanchor.rs`.** Append at the end of `mod tests`:

```rust
    /// #410 spec §3.3 (RED before Task 4): a tier-2 rescue is a straddle
    /// rescue — anchored to the prefix chunk and named in the report.
    #[test]
    fn tier2_rescue_is_reported_as_straddle() {
        let conn = open_in_memory().unwrap();
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!(
                "Word number {} in the long, decisive quote text. ",
                i
            ));
        }
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!(
                "WORD  NUMBER {} IN THE long decisive\nquote text,\n",
                i
            ));
        }
        let live_hash = compute_chunk_hash(&chunk_text, DOC_PATH, 3usize);
        seed_chunk(&conn, &chunk_text, 3, &live_hash);
        seed_flagged(
            &conn,
            "fact_straddle",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_straddle"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.items_straddle_rescued, 1);
        assert_eq!(
            report.items_straddle_detail,
            vec![("fact_straddle".to_string(), 0usize)]
        );
        assert!(stored_json(&conn, "fact_straddle").contains(&live_hash));
    }

    /// #410 spec §6 test 4 (RED before Task 4): a unique full-quote match
    /// wins at tier 1 and anchors to the containing chunk's own span, even
    /// when another chunk shares the quote's 60-char prefix.
    #[test]
    fn tier1_full_quote_anchors_containing_chunk_span() {
        let conn = open_in_memory().unwrap();
        let quote = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november";
        let a_text = format!("{quote} oscar papa");
        let b_text = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo different ending words";
        let h_a = compute_chunk_hash(&a_text, DOC_PATH, 0usize);
        let h_b = compute_chunk_hash(b_text, DOC_PATH, 1usize);
        let id_a = seed_chunk(&conn, &a_text, 0, &h_a);
        seed_chunk(&conn, b_text, 1, &h_b);
        seed_flagged(
            &conn,
            "fact_tier1",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_tier1"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.items_ambiguous, 0);
        assert_eq!(
            report.items_straddle_rescued, 0,
            "a tier-1 match is not a straddle rescue"
        );
        let v: Value = serde_json::from_str(&stored_json(&conn, "fact_tier1")).unwrap();
        let item = &v["evidence"][0];
        assert_eq!(item["chunk_id"], Value::from(id_a));
        assert_eq!(item["content_hash"], Value::from(h_a.as_str()));
        assert_eq!(item["start_line"], Value::from(1));
        assert_eq!(item["end_line"], Value::from(99));
    }
```

- [ ] **Step 4.2: Run the RED tests.** Run the pre-flight block, then the claim block with `task=T4`, then:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server -- --test-threads=1 tier2_rescue_is_reported_as_straddle tier1_full_quote_anchors_containing_chunk_span
```

  Expected: the test build fails with `error[E0609]: no field \`items_straddle_rescued\` on type \`ReanchorReport\`` (and the same error for `items_straddle_detail`). A compile failure on the new fields is the RED for this task. Record the error lines in `LEDGER.md` under `T4 RED`.

- [ ] **Step 4.3: Add the match tier to `quote_match.rs`.** Add this enum after `MatchedChunk`:

```rust
/// Which tier resolved a quote (#410 spec §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchTier {
    /// Tier 1: the full normalized quote sits inside one chunk; the anchor is
    /// the containing chunk's own span.
    FullQuote,
    /// Tier 2: only the ≥60-char normalized prefix matched — the quote
    /// straddles a chunk seam, and the anchor is the prefix chunk.
    Prefix,
}
```

  Then make these edits:
  1. Add the field `pub(crate) tier: MatchTier,` to `MatchedChunk`, after `end_line`.
  2. Change the signature of `drift_checked` to `pub(crate) fn drift_checked(conn: &Connection, row: &ChunkIndexRow, tier: MatchTier) -> rusqlite::Result<QuoteMatch>`, and add `tier,` to the `MatchedChunk { … }` literal it returns.
  3. In `match_quote_prefix`, change the tier-1 call to `return drift_checked(conn, full.remove(0), MatchTier::FullQuote);` and the final call to `drift_checked(conn, survivor, MatchTier::Prefix)`.

- [ ] **Step 4.4: Add the report fields and counting in `evidence_reanchor.rs`.**
  1. Extend the import to `use crate::db::quote_match::{doc_scope_for, load_chunk_index, match_quote_prefix, MatchTier, QuoteMatch};` (no `hash_is_live` — the hash probes stay global, owner ruling 2026-12-12).
  2. In `ReanchorReport`, add these fields directly after `items_hash_mismatch`:

```rust
    /// Dead items re-anchored by the tier-2 prefix match: the quote straddles
    /// a chunk seam, and the anchor is the prefix chunk (#410 spec §3.3). A
    /// subset of `items_reanchored`, rolled back the same way on a race-skip.
    pub items_straddle_rescued: usize,
    /// The straddle rescues as `(entry_id, item_index)`.
    pub items_straddle_detail: Vec<(String, usize)>,
```

  3. In `struct Candidate`, add after `items_reanchored: usize,`:

```rust
    /// Straddle rescues this pass queued for the row — rolled back with
    /// `items_reanchored` on a race-skip.
    items_straddle: usize,
```

  4. In `re_anchor`'s match loop, add `let mut items_straddle = 0usize;` directly after `let mut items_reanchored = 0usize;`.
  5. In the `QuoteMatch::One(chunk) => { … }` arm, add this code after `changed = true;`:

```rust
                    if chunk.tier == MatchTier::Prefix {
                        report.items_straddle_rescued += 1;
                        report
                            .items_straddle_detail
                            .push((entry_id.clone(), item_idx));
                        items_straddle += 1;
                    }
```

  6. In the `candidates.push(Candidate { … })` literal, add `items_straddle,` after `items_reanchored,`.
  7. Find every rollback site with `grep -n "saturating_sub(cand.items_reanchored)" src-tauri/src/db/evidence_reanchor.rs` (two sites at `1510ac66`: near `:610` and `:679`). Directly after each `report.items_reanchored = … .saturating_sub(cand.items_reanchored);` statement, add:

```rust
                    report.items_straddle_rescued = report
                        .items_straddle_rescued
                        .saturating_sub(cand.items_straddle);
                    report
                        .items_straddle_detail
                        .retain(|(id, _)| id != &cand.entry_id);
```

- [ ] **Step 4.5: Print the counter in the CLI.** In `tools/src/cmds.rs`, find the `ct evidence re-anchor` command with `grep -n "evidence_reanchor::re_anchor" tools/src/cmds.rs`. Do not edit any other function in this file. Make exactly these edits:
  1. Dry-run `eprintln!`: change the format line `reanchored={} ambiguous={} unresolved={} hash_mismatch={} \` to `reanchored={} straddle_rescued={} ambiguous={} unresolved={} hash_mismatch={} \`, and add the argument `report.items_straddle_rescued,` directly after `report.items_reanchored,` in that call.
  2. Apply `println!`: change the format line `"[ct::reanchor] entries_examined={} already_anchored={} reanchored_items={} \` to `"[ct::reanchor] entries_examined={} already_anchored={} reanchored_items={} straddle_rescued={} \`, and add the argument `report.items_straddle_rescued,` directly after `report.items_reanchored,` in that call.
  3. Add the straddle-rescue listing in BOTH output paths (T3 review MINOR-3: the dry run is the review step a person reads before `--yes`):
     - Dry-run branch: directly after the `items_flagged_detail` block (`tools/src/cmds.rs:2415-2421`), before its `return Ok(1)`:
     - Apply path: directly before the final `Ok(0)` of that function.

```rust
    if !report.items_straddle_detail.is_empty() {
        eprintln!("[ct::reanchor] straddle rescues (entry_id #item) — anchored to the prefix chunk:");
        for (entry_id, item_idx) in &report.items_straddle_detail {
            eprintln!("  {} #{}", entry_id, item_idx);
        }
    }
```

- [ ] **Step 4.6: Run GREEN.** Run the Step 4.2 command again. Expected: `2 passed; 0 failed`. Then run:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server db::evidence_reanchor -- --test-threads=1
cargo test --manifest-path tools/Cargo.toml -- --test-threads=1
```

  Expected: `0 failed` in both. The tools run proves the CLI edit compiles and that no tools test pins the old output line.

- [ ] **Step 4.7: Clippy, fmt, release.** Run:

```bash
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo fmt --manifest-path tools/Cargo.toml -- --check
```

  Expected: both clippy runs exit 0; both fmt checks print no diff (on drift: `rustfmt --edition 2021` on the touched `.rs` files only). Then run the release block.

- [ ] **Step 4.8: LEDGER and commit.** Append `T4 RED` and `T4 GREEN` records to `LEDGER.md`. Then:

```bash
git add src-tauri/src/db/quote_match.rs src-tauri/src/db/evidence_reanchor.rs tools/src/cmds.rs specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "fix: flag tier-2 straddle rescues in the re-anchor report (#410)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: the four files above, nothing else.

---

## Task 5 — `pipeline/mod.rs` watermark guard (#480, owner ruling (b))

**Why:** Spec §1.4 and §8(b). `requeue_unembedded_docs` (`pipeline/mod.rs:1357`) selects `indexed` documents with a NULL `embed_key` (`:1368-1372`) and sends `PipelineJob::rechunk` (`:1384`). The worker's ingest `Ok` arm calls `generate_summary` (`:342`). So an embedding-recovery tick can start a synthesis attempt and re-pay an LLM call for a document whose deposit landed `failed`.

**The rule (pinned):** `specs/2026-12-08-synthesis-ledger-honesty/spec.md:1271-1272`, §7.5 item 6 (the "`Ok`-return census"; that spec's Errata names it "§7.5.6" at `:1566`). Operative sentence, verbatim: "A transient condition, such as an unavailable model, must never reach `Ok` without a current watermark." That spec defines the term at `:134-136`: "**Current watermark** — a watermark that certifies the bytes now on disk under the active model." Its Errata (17) at `:1712-1722` records this exact path as the open #480 gap.

**Guard design:** A new job flag, `embed_recovery`, marks the reconcile tick's jobs. The worker runs the librarian leg for an embedding-recovery job only when the document already carries a current watermark. In that case `generate_summary`'s own watermark gate (`synthesis.rs:1843-1861`, `is_doc_clean`) returns before any LLM call, and the existing `mark_watcher_lane_synthesis_succeeded` write is honest. Without a current watermark the job is embedding-only: no synthesis attempt, no `Ok`, no ledger write. A watermark read error also skips synthesis. This is the "ledger-state guard" of ruling (b); it is not an attempt counter, and it never permits autonomous synthesis on an un-embedded document.

**Scope of the flag:** Only `requeue_unembedded_docs` sends `PipelineJob::embed_recovery`. `PipelineJob::rechunk` keeps its behavior. Its other production caller, `queue_full_reindex` in `src-tauri/src/lib.rs` (`:2718`), is a person's action; synthesis-ledger-honesty D8 lists human-started passes as allowed triggers. `lib.rs` stays untouched (file boundary).

**Files:** modify `src-tauri/src/pipeline/mod.rs`, `LEDGER.md`.

- [ ] **Step 5.1: Write the RED tests.** Find the tests module's reconcile-tick block with `grep -n "fn reconcile_tick_requeue_is_bounded_and_id_ordered" src-tauri/src/pipeline/mod.rs`. Add these two tests directly after that test's closing `}`:

```rust
    /// #480 (RED before Task 5): the reconcile tick marks its jobs as
    /// embedding recovery, so the worker can apply the watermark guard.
    #[test]
    fn reconcile_tick_requeue_sends_embed_recovery_jobs() {
        let conn = open_in_memory().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        let file = tmp.path().join("documents").join("recover.md");
        seed_gated(&conn, &file, &prose_body("recover", 3));
        in_brain(CONNECTED_CFG, Some("constant8"), None, |paths| {
            let (tx, rx) = mpsc::sync_channel(8);
            let queued = requeue_unembedded_docs(&conn, &external_profile(), paths, &tx).unwrap();
            assert_eq!(queued, 1);
            drop(tx);
            let jobs: Vec<PipelineJob> = rx.into_iter().collect();
            assert_eq!(jobs.len(), 1);
            let PipelineJob::Ingest {
                force,
                count_pending,
                embed_recovery,
                ..
            } = &jobs[0];
            assert!(*force, "embedding recovery stays a forced rechunk");
            assert!(!*count_pending);
            assert!(
                *embed_recovery,
                "#480: reconcile-tick jobs must be marked as embedding recovery"
            );
        });
    }

    /// #480 guard (RED before Task 5; owner ruling (b) 2026-12-11;
    /// synthesis-ledger-honesty §7.5.6): an embedding-recovery job may enter
    /// the librarian leg only on a current watermark.
    #[test]
    fn embed_recovery_synthesizes_only_on_a_current_watermark() {
        let conn = open_in_memory().unwrap();
        let p = "/v/documents/g.md";
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES (?1, 'hash_now', 'user_doc', 'indexed')",
            [p],
        )
        .unwrap();
        // No watermark (a `failed` deposit's document): refused.
        assert!(!embed_recovery_may_synthesize(&conn, p, "model-a").unwrap());
        // Watermark over older bytes: refused.
        conn.execute(
            "UPDATE documents SET synth_hash = 'hash_old', synth_model = 'model-a' WHERE path = ?1",
            [p],
        )
        .unwrap();
        assert!(!embed_recovery_may_synthesize(&conn, p, "model-a").unwrap());
        // Current bytes under another model: refused.
        conn.execute(
            "UPDATE documents SET synth_hash = 'hash_now', synth_model = 'model-b' WHERE path = ?1",
            [p],
        )
        .unwrap();
        assert!(!embed_recovery_may_synthesize(&conn, p, "model-a").unwrap());
        // Current watermark: allowed (generate_summary's gate then returns
        // before any LLM call).
        conn.execute(
            "UPDATE documents SET synth_model = 'model-a' WHERE path = ?1",
            [p],
        )
        .unwrap();
        assert!(embed_recovery_may_synthesize(&conn, p, "model-a").unwrap());
        // Unknown path: refused.
        assert!(!embed_recovery_may_synthesize(&conn, "/v/documents/missing.md", "model-a").unwrap());
    }
```

  Also add the worker-level RED test the T3 plan review requires (MAJOR-2). In `src-tauri/tests/pipeline.rs`, add a job-parameterized helper beside `run_vault_ingest` (`tests/pipeline.rs:455`) — same body, but it sends `PipelineJob::embed_recovery(doc.to_string())` instead of `PipelineJob::ingest(doc.to_string())` — and this test following the `run_wiring_case_with` fixture pattern (`tests/pipeline.rs:514`; listener-backed contact detection, `PIPELINE_STUB_GUARD`, env ownership):

```rust
/// #480 (owner ruling (b) 2026-12-11; synthesis-ledger-honesty §7.5.6): the
/// embedding-recovery job must never start a synthesis attempt on a stale or
/// missing watermark — the worker guard short-circuits before any LLM call.
#[test]
fn embed_recovery_job_never_synthesizes_without_a_current_watermark() {
    // Stale watermark: the fixture stamps the document's watermark
    // `synth_model` to "stale-model" (the first argument is the stamped
    // watermark, not the config `model_name`, which stays WIRING_MODEL —
    // that is the model string the worker resolves). Same setup as the
    // #396 negative control (`tests/pipeline.rs:708`), but here the #480
    // guard must short-circuit BEFORE the provider call, so expect NO
    // provider contact and NO ledger state advance: the deposit row keeps
    // its pre-synthesis state.
    let out = run_vault_embed_recovery_case(Some("stale-model"), true);
    assert_eq!(
        out.contact,
        Err(std::io::ErrorKind::WouldBlock),
        "the #480 guard must short-circuit before any LLM call"
    );
    assert_eq!(out.state, "queued_watcher", "got: {:?}", out.error);
}

#[test]
fn embed_recovery_job_synthesizes_on_a_current_watermark() {
    // Current watermark (config model_name = WIRING_MODEL, the string the
    // worker resolves): the guard passes and the librarian leg runs to
    // `ingested` exactly like the ingest path (tests/pipeline.rs:693).
    let out = run_vault_embed_recovery_case(Some(WIRING_MODEL), true);
    assert_eq!((out.state.as_str(), out.error), ("ingested", None));
}
```

  The helper `run_vault_embed_recovery_case` follows `run_wiring_case_with`'s fixture (temp vault, ledger row, provider listener, `WiringOutcome` reader); only the job it sends differs. If the fixture's row state does not reach this helper's path naturally, parameterize `run_wiring_case_with` with the job instead of duplicating the fixture. The assertions are controller-pinned; the fixture wiring is the implementer's to complete from the harness it extends.

- [ ] **Step 5.2: Run the RED tests.** Run the pre-flight block, then the claim block with `task=T5`, then:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1 reconcile_tick_requeue_sends_embed_recovery_jobs embed_recovery_synthesizes_only_on_a_current_watermark embed_recovery_job
```

  Expected: the test build fails with `error[E0026]: variant \`PipelineJob::Ingest\` does not have a field named \`embed_recovery\`` and `error[E0425]: cannot find function \`embed_recovery_may_synthesize\` in this scope` (the integration tests fail on the same missing constructor). Record the error lines in `LEDGER.md` under `T5 RED`.

- [ ] **Step 5.3: Add the job flag and constructor.** In `pipeline/mod.rs`, make these edits:
  1. In `pub enum PipelineJob`, add this field to `Ingest`, after `count_pending: bool,`:

```rust
        /// #480: set only by [`PipelineJob::embed_recovery`]. The worker runs
        /// the librarian leg for this job only on a current watermark (owner
        /// ruling (b) 2026-12-11; synthesis-ledger-honesty §7.5.6).
        embed_recovery: bool,
```

  2. Add `embed_recovery: false,` to the `Self::Ingest { … }` literal in each of the four existing constructors: `ingest`, `ingest_counted`, `rechunk`, `rechunk_for_reembed`.
  3. Add this constructor after `rechunk_for_reembed`:

```rust
    /// #480 embedding-recovery job, sent only by `requeue_unembedded_docs`:
    /// a forced rechunk that starts no synthesis attempt without a current
    /// watermark.
    pub fn embed_recovery(path: impl Into<String>) -> Self {
        Self::Ingest {
            path: path.into(),
            force: true,
            count_pending: false,
            embed_recovery: true,
        }
    }
```

- [ ] **Step 5.4: Add the guard function.** Add this function directly before `pub(crate) fn requeue_unembedded_docs`:

```rust
/// #480 guard (owner ruling (b) 2026-12-11). Synthesis-ledger-honesty spec
/// §7.5.6: "A transient condition, such as an unavailable model, must never
/// reach `Ok` without a current watermark." An embedding-recovery job may
/// enter `generate_summary` only when the document already carries a current
/// watermark; `generate_summary`'s own watermark gate then returns before any
/// LLM call. Without one, the job is embedding-only: no synthesis attempt and
/// no ledger write. Same check as that gate: `documents.hash` against
/// `synth_hash`/`synth_model` via `is_doc_clean`.
pub(crate) fn embed_recovery_may_synthesize(
    conn: &Connection,
    path: &str,
    model: &str,
) -> rusqlite::Result<bool> {
    use rusqlite::OptionalExtension;
    let row: Option<(String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT hash, synth_hash, synth_model FROM documents WHERE path = ?1",
            [path],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(match row {
        Some((hash, synth_hash, synth_model)) => crate::librarian::is_doc_clean(
            synth_hash.as_deref(),
            synth_model.as_deref(),
            &hash,
            model,
        ),
        None => false,
    })
}
```

- [ ] **Step 5.5: Send the new job from the tick.** In `requeue_unembedded_docs`, change `tx.try_send(PipelineJob::rechunk(path))` to `tx.try_send(PipelineJob::embed_recovery(path))`. Append this paragraph to the function's doc comment, after the "Docs with no chunks are skipped" paragraph:

```rust
///
/// #480 (owner ruling (b) 2026-12-11): the jobs are
/// [`PipelineJob::embed_recovery`] jobs. The worker runs the librarian leg
/// for one only on a current watermark, so this tick never starts a
/// synthesis attempt (synthesis-ledger-honesty §7.5.6).
```

- [ ] **Step 5.6: Wire the guard into the worker.** In `PipelineWorker`'s job loop, find the arm with `grep -n "PipelineJob::Ingest { path, force, .. } => {" src-tauri/src/pipeline/mod.rs` (the arm inside `std::panic::catch_unwind`). Change the pattern to `PipelineJob::Ingest { path, force, embed_recovery, .. } => {`. In that arm's `Ok(())` branch, directly after the statement `let model = crate::librarian::active_generation_model(crate::setup::recommended_model());` and before `match crate::librarian::generate_summary(`, insert:

```rust
                                // #480 guard (owner ruling (b) 2026-12-11):
                                // an embedding-recovery job starts no
                                // synthesis attempt without a current
                                // watermark.
                                if embed_recovery {
                                    match embed_recovery_may_synthesize(&conn, &path, &model) {
                                        Ok(true) => {}
                                        Ok(false) => {
                                            eprintln!(
                                                "[pipeline] embed recovery: no current watermark for {path}; synthesis skipped (#480)"
                                            );
                                            return;
                                        }
                                        Err(e) => {
                                            eprintln!(
                                                "[pipeline] embed recovery: watermark read failed for {path}: {e}; synthesis skipped (#480)"
                                            );
                                            return;
                                        }
                                    }
                                }
```

  The `return` leaves the `catch_unwind` closure, as the existing `if !self.enter(…) { return; }` lines in the same arm do. The linker set already holds the entity, and the post-job code (pending counter, `Stage::Idle`) runs after the closure.

- [ ] **Step 5.7: Verify the wiring by reading.** Run:

```bash
grep -n "embed_recovery" src-tauri/src/pipeline/mod.rs
```

  Expected: the enum field, the five constructor literals, the `embed_recovery` constructor, the guard function, the `requeue_unembedded_docs` send, the worker pattern and the worker `if embed_recovery` line, plus the two tests. If the worker lines are missing, the guard is not wired; fix it before Step 5.8.

- [ ] **Step 5.8: Run GREEN and the D8 pins.** Run the Step 5.2 command again. Expected: the src-tauri lib target prints `2 passed; 0 failed` (the two `reconcile_tick_*` / `embed_recovery_synthesizes_*` lib tests) and the `--test pipeline` target prints `2 passed; 0 failed` (the two `embed_recovery_job_*` integration tests) — 4 passed in total. Then run the existing pins that the synthesis-ledger-honesty spec §7.5 item 1 names (the heal-tick test carries its post-rename name):

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server -- --test-threads=1 persistently_failing_doc_is_attempted_once_per_reconcile_tick reconcile_tick_ enqueue_modify_indexed_with_diff_hash_flips_to_pending enqueue_modify_indexed_with_same_hash_is_noop status_suppresses_stale_failed_error_after_later_success rechunk_does_not_count_pending_by_default
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils,mcp-server pipeline:: -- --test-threads=1
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --test pipeline -- --test-threads=1
```

  Expected: `0 failed` in all three runs, and the first run reports at least 6 passed tests. If a pin name matches no test, find its current name with `grep -rn "fn <name>" src-tauri/src` and record the rename in `LEDGER.md`.

- [ ] **Step 5.9: Clippy, fmt, release.** Run:

```bash
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
```

  Expected: clippy exits 0; fmt prints no diff (on drift: `rustfmt --edition 2021 src-tauri/src/pipeline/mod.rs`). Then run the release block.

- [ ] **Step 5.10: LEDGER and commit.** Append `T5 RED` and `T5 GREEN` records to `LEDGER.md`, with the rule cite `specs/2026-12-08-synthesis-ledger-honesty/spec.md:1271-1272`. Then:

```bash
git add src-tauri/src/pipeline/mod.rs specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "fix: embedding-recovery jobs start no synthesis without a current watermark (#480)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: the two files above, nothing else.

---

## Task 6 — ROADMAP Step 4 done mark (pre-merge commit)

**Why:** `AGENTS.md` and `docs/ROADMAP.md` "How status works": the completing PR writes the dated done mark in a pre-merge commit, never in the post-merge follow-through commit. When a PR absorbs part of a step, the corrected status line lands in the same PR. This PR closes #410 and #480; #341 and #331 stay with Step 4.

**Files:** modify `docs/ROADMAP.md`, `LEDGER.md`.

- [ ] **Step 6.1: Choose the date.** The date is the expected merge day, Eastern time. If the controller's dispatch names an expected merge day, use it. Otherwise run `TZ=America/New_York date +%F` and use its output. A wrong date is corrected by the next PR that works on the file (ROADMAP rule).

- [ ] **Step 6.2: Write the done mark.** In `docs/ROADMAP.md`, find `### Step 4 — Reconcile never throws away good facts`. Insert one blank line and this line directly after the heading, with the Step 6.1 date in place of `YYYY-MM-DD`:

```markdown
#410, #480 — Done — merged YYYY-MM-DD, PR #491, spec specs/2026-12-11-issue-410-480-reconcile-quote-resolution/spec.md (#480 folded into the #410 spec by owner ruling 2026-12-11; #341 stays parked)
```

- [ ] **Step 6.3: Correct the Absorbs line.** Replace `**Absorbs:** #410, #341, #331.` with:

```markdown
**Absorbs:** #410, #480 (folded into the #410 spec by owner ruling 2026-12-11), #341, #331.
```

- [ ] **Step 6.4: Correct the stale Step-0 sentence (past tense only).** Replace the three lines

```markdown
question returns to the owner. #410 waits on its Step-0 dry run — a count,
taken before any code changes, of how many facts the new rule would
treat differently. #341 needs the owner to pick option (a), (b) or (c).
```

  with

```markdown
question returns to the owner. #410's Step-0 dry run ran on 2026-12-11,
before any code change: the old rule doomed 23 of 206 live facts, and
all 23 resolve by quote (spec Errata). #341 needs the owner to pick option (a), (b) or (c).
```

  Do not change any other line in the file.

- [ ] **Step 6.5: Check and commit.** Run `git diff --stat docs/ROADMAP.md`. Expected: one file, about 4 insertions and 3 deletions. Append `T6: ROADMAP done mark dated <date>, source <dispatch|date command>` to `LEDGER.md`. Then:

```bash
git add docs/ROADMAP.md specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "docs: ROADMAP step 4 — #410/#480 done mark and Step-0 status line (PR #491)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: the two files above, nothing else.

---

## Task 7 — Gate battery and rebase check

**Why:** Spec §6 gate battery (CI-exact), plus the rebase check onto current `origin/main`. This task never runs `gh pr ready`, never merges and never pushes; the owner's word gates those actions.

**Files:** `LEDGER.md` only. If Step 7.3 finds fmt drift, the drifted `.rs` files join a separate `style:` commit.

- [ ] **Step 7.1: Rebase check (read-only).** Run:

```bash
cd /mnt/kv-work/ct-worktrees/410-reconcile-lane
git fetch origin main
if git merge-base --is-ancestor origin/main HEAD; then echo "UP-TO-DATE"; else echo "BEHIND"; git log --oneline HEAD..origin/main; git merge-tree --write-tree origin/main HEAD >/dev/null && echo "MERGES CLEAN" || echo "CONFLICTS"; fi
```

  Expected: `UP-TO-DATE`, or `BEHIND` followed by `MERGES CLEAN`. Do not rebase in this task; a rebase rewrites the published PR branch, so the controller decides it. On `CONFLICTS`, record the conflicted paths and report "controller escalation: rebase conflict". In both cases continue with Step 7.2 on the current HEAD.

- [ ] **Step 7.2: Pre-flight and claim.** Run the pre-flight block, then the claim block with `task=T7`.

- [ ] **Step 7.3: fmt.** Run:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo fmt --manifest-path tools/Cargo.toml -- --check
```

  Expected: no diff. On drift, run `rustfmt --edition 2021` on each drifted file that this PR touched, then commit those files alone: `git add <files>` and `git commit -m "style: rustfmt drift in <files>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`. Drift in a file this PR did not touch is a stop-and-report.

- [ ] **Step 7.4: clippy.** Run:

```bash
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings
```

  Expected: both exit 0.

- [ ] **Step 7.5: src-tauri CI-exact suite.** Run:

```bash
start=$SECONDS
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1 2>&1 | tee /tmp/ct410-src-tauri-tests.log | grep -E "^test result:|FAILED|panicked"
echo "elapsed $((SECONDS-start))s"
```

  Expected: every `test result:` line reads `ok` with `0 failed`. This run covers the lib target and every integration target (spec §6 "lib + integration targets").

- [ ] **Step 7.6: tools suite.** Run:

```bash
start=$SECONDS
cargo test --manifest-path tools/Cargo.toml -- --test-threads=1 2>&1 | tee /tmp/ct410-tools-tests.log | grep -E "^test result:|FAILED|panicked"
echo "elapsed $((SECONDS-start))s"
```

  Expected: every `test result:` line reads `ok` with `0 failed`. This run includes `tools/tests/ct_reconcile.rs`, whose `heal_alias_*` tests cover ruling (c)'s combined alias behavior. This plan adds no alias test, because spec §6 calls for none.

- [ ] **Step 7.7: vitest guard.** Run `pnpm test`. Expected: vitest reports all test files passed. This PR changes no frontend file; the run guards the UI strings that `0151a5d2` renamed (spec §6).

- [ ] **Step 7.8: Release and sweep.** Run the release block. Then run:

```bash
du -sh "$CARGO_TARGET_DIR"
find . -maxdepth 3 -type d -name target -not -path './node_modules/*'
df -h /mnt/kv-work
```

  Expected: `find` prints nothing. If it prints a `target/` directory, check `lsof +D <dir>`; with no open handles, remove it (AGENTS.md "No stray target dirs").

- [ ] **Step 7.9: LEDGER and commit.** Append a `T7 gate battery` section to `LEDGER.md`: the rebase-check result, each suite's `test result:` lines, the elapsed seconds of Steps 7.5 and 7.6 (warm-cache cycle times, spec §6), the vitest summary, and the G2 waiver state from "Spec deviations" item 6 (record it as `G2: WAIVED by owner 2026-12-12, spec Errata + PR #491 body` — no longer 'pending owner'). Then:

```bash
git add specs/2026-12-11-issue-410-480-reconcile-quote-resolution/LEDGER.md
git commit -m "docs: LEDGER — gate battery results for PR #491" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
git show --stat HEAD
```

  Expected `--stat`: `LEDGER.md` only.

- [ ] **Step 7.10: Stop and report.** Report to the controller: the commit list (`git log --oneline origin/main..HEAD`), the gate results, the rebase-check result, and every open escalation. Do not run `gh pr ready`. Do not merge. Do not push. The spec status line stays `Reviewed` until the post-merge follow-through commit.

---

## Spec deviations and open points

The spec wins on detail. Each item below is a point where the spec is silent or this plan reads it in a specific way. The controller confirmed items 1–3 on 2026-12-11; the owner's 2026-12-12 rulings (doc-scope option 1; G2 waiver) are folded in — see the "Controller dispositions on owner rulings (2026-12-12)" block below. The 2026-12-11 disposition blocks below are kept verbatim as history; where they record wording the 2026-12-12 rulings supersede, the ruling block and the rewritten items govern.

**Controller dispositions (2026-12-11, CT kanban 2):** Items 1, 2, 3 CONFIRMED. (1) the `curated_proposal_sources` DDL (`okf_ddl.rs:271-276`, PK `(proposal_id, doc_id)`, roles `trigger`/`evidence`) grounds the set reading; a single-doc probe would ground only the trigger document. (2) the unlinked-blob fallback to the pre-#410 global probe adds no new soft-delete and matches the Step-0 corpus (all 23 doomed entries are linked and quote-resolvable); the strict reading would mass-retire legacy entries on the next sweep. (3) §3.4's "confines both the probe and the rescue" requires the doc-scoped match. Item 8 verified against the rule text (§7.5.6: "A transient condition, such as an unavailable model, must never reach `Ok` without a current watermark", `specs/2026-12-08-synthesis-ledger-honesty/spec.md`). Item 9 accepted: the plan carries `:100`/`:145` as its working cites. Item 6 is escalated to the owner with the plan review (G2 two-machine gate vs. Errata waiver).

**Controller dispositions on the T3 plan review (2026-12-11, verdict REQUEST CHANGES — 2 MAJOR, 4 MINOR, $2.93 of $8 cap; findings transcribed to `.superpowers/plan-review-t3-findings.md`):**
- **MAJOR-1 (doc-scope rationale):** every premise VERIFIED by the controller (hash construction `chunk_hash.rs:16-26`, `documents.path` UNIQUE `schema.rs:33`, sources cascade `okf_ddl.rs:273`, FK-pragma caveat `commit.rs:576-580`); the reverse Step-0 count the review required is RUN (see deviation item 11): 0 reverse-doomed on the live corpus. Task 2 HELD for the owner ruling between keeping the scoped probe and dropping it; recorded as deviation item 11.
- **MAJOR-2 (worker RED test):** ACCEPTED. Two worker-level integration tests added to Step 5.1 through the `run_wiring_case_with` fixture pattern; Step 5.2's RED command extended; the stale "no runtime test" risk line replaced.
- **MINOR-1 (test 4 is a pin):** ACCEPTED — deviation item 5 corrected.
- **MINOR-2 (undeclared re-anchor reading):** ACCEPTED — declared as deviation item 10.
- **MINOR-3 (dry-run straddle listing):** ACCEPTED — Step 4.5 item 3 prints the listing in both the dry-run and apply paths.
- **MINOR-4 (GREEN coverage):** ACCEPTED — Step 3.6 now runs the full src-tauri suite (integration targets included) plus the tools suite, with a failure-classification rule.

1. **The doc scope is a set — and it feeds ONLY the quote-fallback search space (CONFIRMED 2026-12-11; owner ruling 2026-12-12, option 1).** The set reading applies only to the quote-fallback search space, per spec §3.2 as amended: the blob's proposal can hold several `curated_proposal_sources` documents (one `trigger` row, zero or more `evidence` rows; `okf_ddl.rs:271-276`), so the fallback's search space is that set, not one `doc_id` — scoping to the trigger document alone would miss quotes that live in an evidence document. The HASH probe is GLOBAL: spec §3.1 as amended (owner ruling 2026-12-12, superseding the Reviewed rev) keeps `SELECT 1 FROM chunks WHERE content_hash = ?1` exactly as today; the plan never runs a doc-scoped hash probe, and the Reviewed rev's per-document shape `content_hash = ?1 AND doc_id = ?2` is superseded and not implemented.
2. **Unlinked blobs keep the global probe and run no fallback (spec-mandated; spec §3.2 as amended).** No longer a deviation: the amended spec states it — an entry with no `proposal_id`, or whose proposal has no `curated_proposal_sources` rows, runs no quote fallback and keeps today's global-probe-only behavior (adds no new soft-delete). The substance and rationale stand: this keeps every existing fixture that seeds no source rows unchanged, and the other reading (an unlinked blob is never grounded by hash) would soft-delete legacy entries on the next sweep.
3. **Re-anchor: the quote match is doc-set-scoped; the hash EXISTS probes stay global (owner ruling 2026-12-12; spec §3.2/§3.4 as amended).** The re-anchor QUOTE match (`match_quote_prefix` over the chunk index) is confined to the row's own document set for linked rows (`librarian_evidence.proposal_id` → `curated_proposal_sources.doc_id`); unlinked rows keep today's global match. The re-anchor hash EXISTS probes (`evidence_reanchor.rs:303`, `:593`) stay GLOBAL and unmodified — only the quote match is scoped, because the probe needs no confinement (spec §3.4 as amended).
4. **Chunk-id probes stay unscoped.** `evidence_reanchor.rs:312` and the hash-less branch of `evidence_has_live_chunk` probe `chunks.id`. No probe is scoped in this plan — the hash probes stay global (spec §3.1 as amended, owner ruling 2026-12-12) and the chunk-id probes stay unchanged too.
5. **Four of the five §6 tests are pins as to the probe, three are RED.** Spec §6 (as amended) calls its tests "new failing tests", but test 2 is now the "Hash-probe scope pin": the global probe is today's behavior, so the pin (`hash_probe_is_global_when_own_doc_set_misses_the_document`) passes before and after — the amended spec explicitly notes no cross-doc test is written (a cross-document hash match is unreachable in live data). Test 3 (adjudication hold) and test 5 (edited text) pin behavior that this PR does not change, so they pass before and after. Test 3 is the existing `adjudication_hold_keeps_ungrounded_row_from_reconcile`; test 5 is `quote_resolving_nowhere_still_falls`. Test 4 (`tier1_full_quote_anchors_containing_chunk_span`) also passes before this PR: tier 1 already wins today (`evidence_reanchor.rs:880-890`, the `full.len() == 1` path); it goes RED only because Step 4.2 adds the `items_straddle_rescued` field the test asserts (T3 review MINOR-1). It is a pin on the re-anchor policy plus a compile-anchored assertion on the new field, not a behavior RED. Test 1 and test 4-as-to-the-field are RED as specified; test 2 pins the §6.2 replacement ruling (hash probe is global) instead of going RED.
6. **G2 two-machine gate: OWNER WAIVED (2026-12-12).** The obligation (`CONTRIBUTING.md` §Benchmark gates G2 — "Ingest and reconcile changes must pass the two-machine test"; ROADMAP Step 4's Gate repeats it) is WAIVED by the owner on 2026-12-12, on the #396 (2026-12-05) / PR #477 (2026-12-10) precedent: this change makes zero outbox payload schema or peer-replication transport changes. The waiver is recorded in the spec Errata and the PR #491 body. Task 7 records the waiver state in `LEDGER.md` (as `G2: WAIVED by owner 2026-12-12` — no longer "pending owner"); nothing blocks Task 7 on G2. (The 2026-12-11 escalation note in the disposition block above is historical.)
7. **Re-anchor report semantics shift.** After Task 3, the shared contract grounds a linked, quote-resolvable row before `re_anchor` runs. Such a row counts as `entries_already_anchored`, not `entries_regrounded`, and its `unanchored` flag reads 0 for every writer. Its dead items are still rewritten. No test pins the old counter for linked rows.
8. **"Ledger-state guard" reads the watermark.** Ruling (b) names "the ledger-state guard (§7.5.6 transient-watermark rule)". The §7.5.6 rule is stated in terms of the current watermark (`documents.synth_hash` / `synth_model`), so the guard reads the watermark, not `wisdom_deposits` rows. The guard covers the reconcile tick's job only; the manual full reindex (`lib.rs` `queue_full_reindex`) keeps today's behavior.
9. **Cite drift.** Spec §2 was read at `0151a5d2`. At `1510ac66`, `reconcile.rs`'s grounded calls are at `:100` and `:145` (spec: `:97`, `:142`). Every other cite in spec §2 that this plan uses matched at `1510ac66`.
10. **The verdict path grounds without re-anchoring (controller-confirmed reading, T3 review MINOR-2).** Spec §6 test 1 says a quote-resolving entry "must re-anchor". This plan reads that as: the sweep grounds the entry (spares it) and leaves `chunk_id`/`content_hash`/line numbers untouched; only `ct evidence re-anchor` rewrites the anchors (Step 3.2). Consequence: a dead-hash-but-live-quote entry keeps its dead hash and the sweep re-runs the fallback for it on every tick. The re-anchor pass consumes the same matcher to repair the anchors on demand. This is the only reading consistent with §3.2 (verdict path) versus §3.3 (re-anchor policy); declared here so the controller and reviewer see it explicitly.
11. **Doc-scope rationale — RESOLVED (owner ruled option 1, 2026-12-12; Task 2 UNBLOCKED).** The verified premises stand: the chunk hash is `sha256(text || doc_path || position)` (`chunk_hash.rs:16-26`) and `documents.path` is UNIQUE (`schema.rs:33`), so two LIVE documents can never share a content hash — the Reviewed rev's "a different document that re-chunked to the same bytes" scenario cannot occur (Tier-3 review MAJOR-1, verified 2026-12-12). The reverse Step-0 count the review required (`~/.hermes/cache/scratch/ct410-step0/step0_reverse.py`, read-only scratch copy) measured **0 reverse-doomed entries** on the live corpus — all 23 differently-treated entries are forward rescues (quote-in-scope), the same 23 as the original Step-0. OWNER RULING (2026-12-12, option 1): drop the hash-probe scoping — the hash probes stay exactly today's global shape — and scope ONLY the quote-fallback search space to the entry's own document set. This supersedes the Reviewed rev's §3.1/§3.4; the superseded rationale is recorded in the spec Errata. Task 2 is UNBLOCKED and implements the ruling; the residual risk is future doc-id churn only, which the ruling accepts.

**Controller dispositions on owner rulings (2026-12-12):**
- **Doc-scope ruling, option 1 — folded.** The owner ruled (2026-12-12, option 1 of the doc-scope question): the hash probes stay GLOBAL (exactly today's code) and only the quote-fallback search space is scoped to the entry's own document set (`librarian_evidence.proposal_id` → `curated_proposal_sources.doc_id`, a set per `okf_ddl.rs:271-276`); unlinked blobs keep the global probe and run no fallback. Plan sections rewritten to the ruling: header (Goal, Architecture, Status), File map rows for `quote_match.rs`/`evidence_reanchor.rs`/`commit.rs`, Task outline (Task 2), Task 2 (title, Why, doc-scope rule, Files, Step 2.1 tests — the cross-doc RED test became the §6.2-replacement pin `hash_probe_is_global_when_own_doc_set_misses_the_document` — Steps 2.3, 2.4 (`hash_is_live` removed), 2.6 (probe left global), 2.7 (probes global, match scoped), 2.8 classification, 2.10 commit message), Task 3 (Why, Step 3.5 scope derivation, Step 3.6 classification), Task 4 Step 4.4 import, Task 7 Step 7.9, and "Spec deviations" items 1, 2, 3, 4, 5, 11. The T3 review's MAJOR-1 disposition block above (2026-12-11) is kept as history; its "Task 2 HELD" state is superseded.

**Delta rung 1 (2026-12-12, same reviewer session resumed, effort medium):** verdict REQUEST CHANGES (delta) — five of six findings closed with quotes; one MAJOR + one MINOR remained, both in Task 5's worker tests:
- **MAJOR: the "never synthesizes" test used a CURRENT watermark.** `run_wiring_case_with(Some(WIRING_MODEL), true)` writes `model_name = WIRING_MODEL` — the string the worker resolves — so the negative case would fail at GREEN. FIXED per the reviewer's prescription: the test now uses `Some("stale-model")` (the same setup as the `#396` negative control at `tests/pipeline.rs:708`), keeps `contact == Err(WouldBlock)`, asserts the row stays `queued_watcher`, and the comment states the guard short-circuits BEFORE the provider call (unlike the ingest path's §7.6 errata control, where a stale watermark reaches the LLM).
- **MINOR: Step 5.8 expected count.** FIXED: the lib target expects `2 passed; 0 failed` and the `--test pipeline` target `2 passed; 0 failed` — 4 passed in total.

**Delta rung 2 (2026-12-12, same reviewer session, effort low): VERDICT: APPROVE (delta) — FINDINGS: 0 MAJOR, 0 MINOR.** Both fixes verified with quotes (plan :1301-:1307, :1439). One non-blocking note applied in the same commit: the Step 5.1 test comment now states the fixture stamps `synth_model` (the first argument), not the config `model_name`. The plan gate is CLOSED; implementation Tasks 1-7 may start on the owner's explicit go. Reviewer-session cumulative cost $4.96 (full review $2.93 + delta-1 ≈ $1.85 + delta-2 ≈ $0.17), all under the announced per-run caps.
- **G2 two-machine gate — OWNER WAIVED (2026-12-12)** on the #396 (2026-12-05) / PR #477 (2026-12-10) precedent: zero outbox payload schema or peer-replication transport changes. The waiver is recorded in the spec Errata and the PR #491 body. Task 7 records the waiver state in `LEDGER.md`; nothing blocks Task 7 on G2 (the 2026-12-11 disposition block's "escalated to the owner" note above is historical).

## Risks

- **Every grounding caller changes (Task 3).** Regrade's destructive purge, repair, bundle apply and the commit gate all gain the quote fallback. The fallback can only turn `false` into `true`, so it can only remove soft-deletes and purges, never add them. Task 3 runs the full src-tauri lib suite and classifies each failure.
- **Fallback cost.** The fallback loads a chunk index for the entry's own documents on each call for an ungrounded linked entry. The Step-0 corpus had 23 such entries of 206. The reconcile sweep calls the contract twice per row (breaker pre-count and per-row transaction), so the cost doubles; it stays bounded by per-document chunk counts.
- **The `curated_proposal_sources` table must exist.** `doc_scope_for` errors if the table is missing. Callers already handle a DB error: the reconcile path treats it as grounded; destructive paths halt. The table is base OKF DDL (`okf_ddl.rs`), present on every migrated brain.
- **Worker wiring RED test added (T3 review MAJOR-2 folded).** Task 5 now carries two worker-level integration tests through the `run_wiring_case_with` fixture pattern (`tests/pipeline.rs:514`): no provider contact and no ledger advance on a stale/missing watermark, `ingested` on a current watermark. The Step 5.7 read-verification remains as a belt-and-braces check.
- **Parallel lane on `tools/src/cmds.rs`.** Task 4 edits only the `ct evidence re-anchor` function. The parallel lane edits the areas-rename body in the same file. A textual merge conflict is possible but not a logic conflict.

## Self-check (EA Simplified, `.superpowers/ea-simplified-spec-plan-language.md`)

- [x] One term per concept: "doc scope", "quote resolution", "straddle rescue", "current watermark", "embedding-recovery job" keep one meaning each.
- [x] Each requirement says "must"; steps are imperative.
- [x] No placeholders: each `<…>` field is filled from a named command's real output, and each date comes from a named source.
- [x] Each code step shows the code; the moved block in Task 1 is a verbatim move with listed edits and the final signatures.

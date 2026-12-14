# Ledger-honesty Wave A Implementation Plan — #479/#481/#482/#483/#484

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the deposit kick ledger honest in the five owner-ruled gaps: pre-seed watcher outcomes are retained (WI-A), unknown-target designed empties complete as designed empties (WI-B), kick failure persists read back before being reported (WI-C), the watcher lane gains the kick's config gate (WI-D), and ingest-leg errors advance `queued_watcher` (WI-E).

**Architecture:** All five WIs edit three files (`src-tauri/src/wisdom_deposit.rs`, `src-tauri/src/librarian/synthesis.rs`, `src-tauri/src/pipeline/mod.rs`) plus one new SQLite table (in a NEW V37 migration, r1 B1). Each WI lands as its own TDD task with its own commit. They are SEQUENCED, not fully independent (r1 B2): WI-D and WI-E route more traffic through WI-A's staging path, so WI-A's stage guards (B2) and reaper land FIRST (Task 1) — the later tasks' correctness depends on the staging table staying bounded and deposit-lane-only. WI-A stages outcomes in a durable table so a watcher outcome landing before `audit_and_seed_kick` survives to seed time; WI-B splits `validate_llm_output`'s drop list into a failing predicate list and a reported-only list; WI-C wraps the kick's outer-Err persist in persist → read-back → return-read; WI-D and WI-E edit the pipeline worker's two leg arms.

**Tech Stack:** Rust (src-tauri crate, rusqlite, anyhow, tokio `spawn_blocking` kick seam), `#[cfg(test)] mod tests` unit tests, `tempfile` + `temp_env` + `with_brain`/`wisdom_ctx`/`run_kick_with`/`PipelineWorker::new_with_vault` test harnesses already in the repo.

**Spec:** `specs/2026-12-12-ledger-honesty-waveA/spec.md` (owner rulings §1 verbatim; per-WI problem/design/tests §3; re-verified anchors §8).

## Global Constraints

- CARGO HOLD: no cargo command runs until PR #495 (line-tables-only profiles) merges to main and this branch rebases onto it; tasks are sequenced so all test-writing happens first and test RUNS are gated.
- When cargo runs: `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (shared warm cache), ZERO `CARGO_PROFILE_*` env overrides, NEVER a bare `cargo clean` (and never delete the shared `CARGO_TARGET_DIR`). A PACKAGE-SCOPED clean (`cargo clean -p <pkg>`) IS permitted when switching lanes — the owner staleness rule requires it, and the baseline battery used it (LEDGER rung 2: 284 files/792.3MiB src + 1 file/73.0MiB tools). Disk-tight remedy = prune only top-level hashed test executables in `$CARGO_TARGET_DIR/debug/deps/`.
  - AUTHORITY (r1 M7): that path is OWNER-DIRECTED — Kurt (Discord msg 1581846457256910889, 2026-12-13) ruled to point `CARGO_TARGET_DIR` at the shared warm cache. This SUPERSEDES the checked-in AGENTS.md `<repo-root>/.cargo-shared-target` rule; AGENTS.md is amended by PR #495 (unmerged at plan-approval time). The plan keeps the owner-directed path. When PR #495 merges, AGENTS.md and this plan agree.
- The repo is NOT a cargo workspace: `tools/` and `src-tauri/` are standalone crates. Every cargo command MUST use `--manifest-path` (e.g. `cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils`). NEVER `cargo test -p ...`.
- Every cargo run announces on the `heavy-build.owner` coordination card and runs serial in the shared machine cache (owner rule, see M7 above).
- COMMIT HYGIENE (r1 m1): every commit step adds ONLY the files that task's steps actually modify — named file paths, never a bare `git add specs/` or a directory add. The two spec files this lane touches are `specs/2026-12-12-ledger-honesty-waveA/spec.md` and the #477 spec `specs/2026-12-08-synthesis-ledger-honesty/spec.md` (verified path); name whichever the task's steps edited.
- `/mnt/kv-work` free floor: 30720 MiB. Check before each battery run.
- No new GitHub issues from this lane; discoveries go to the spec's §9 Errata.
- WI-D/WI-E must NOT disturb the #480 watermark guard (`embed_recovery_may_synthesize`, `pipeline/mod.rs:1388` region) or `PipelineJob::Ingest`'s `embed_recovery` field semantics.
- EA Simplified prose: active voice, short sentences, "must" for requirements, no soft "should" in requirements.
- Never break a file path across lines in plan/spec prose.
- Do NOT commit plan.md or LEDGER.md on the drafting pass — they stay uncommitted in the worktree for plan review. Task commits below are implementation-time commits only.

**Verified live anchors (28fcf5e0, post-#491) — use these; do not re-derive:**

- `wisdom_deposit.rs`: `audit_and_seed_kick` fn `:1275`; `flip_queued_watcher_row` fn `:901`; `run_kick_with` fn `:1057`; `set_kick_state` fn `:298`; `set_kick_state` call site `:1250`; `fallback_queued_watcher_write` `:361`; `mark_watcher_lane_synthesis_failed` `:786`; `SUPERSESSIONS_PREFIX` `:23`. File byte-identical to the pre-draft base.
- `librarian/synthesis.rs`: `has_mode_eligible_item` `:1415`; designed-empty discriminator region `:2037-2073` (predicate at `:2049`); `llm_generation_configured` `:1645`; candidate-gate branch `:1139-1158`; `validate_llm_output` fn `:1103`; `parse_and_validate` fn `:1483`.
- `pipeline/mod.rs`: worker `catch_unwind` legs `:275` and `:329`; librarian-Err arm `:407-445`; ingest-Err arm `:448-460`; panic arm `:465-468`; `embed_recovery_may_synthesize` `:1396`.
- `db/connection.rs`: `deposit_kick_state` DDL inside the V25 migration block `:828-841` (CREATE + version stamp 25 at `:834-841`). LATEST MIGRATION IS V36 — the V25 block has already run on every real brain, so WI-A's table MUST go in a new V37 (r1 B1), never in the V25 batch. Tests pin the V36 tail at `connection.rs:4275`, `:8861`, `:8989` (they must be updated to pin 37).

---

### Task 0: Re-verify anchors and locate the §7.3.8 pinned tests (no cargo, no commits)

**Files:**
- Modify: none (verification only)

**Interfaces:**
- Consumes: the anchor table above.
- Produces: confirmation that every anchor still resolves at the implementation base; the exact names of the two §7.3.8-pinned watcher no-host tests for Task 4.

**Where implementation runs (r1 M7):** this lane's implementation worktree is `/mnt/kv-work/ct-wavea-spec` (branch `lane/bundle2-waveA-spec`). Review seats live in ephemeral checkout copies and are NOT where tasks run. Every `cd` below targets the lane worktree.

- [ ] **Step 1: Re-verify the three files' anchors.** Run:

```bash
cd /mnt/kv-work/ct-wavea-spec
git log --oneline -1
grep -n "fn audit_and_seed_kick\|fn flip_queued_watcher_row\|fn run_kick_with\|fn set_kick_state\|fn fallback_queued_watcher_write\|fn mark_watcher_lane_synthesis_failed" src-tauri/src/wisdom_deposit.rs
grep -n "fn has_mode_eligible_item\|fn validate_llm_output\|fn parse_and_validate\|fn llm_generation_configured" src-tauri/src/librarian/synthesis.rs
grep -n "catch_unwind\|fn embed_recovery_may_synthesize" src-tauri/src/pipeline/mod.rs
```

Expected: every symbol resolves within ±10 lines of the anchor table. If any drifts, fold the new line numbers into the task bodies below before starting Task 1, and record the drift in LEDGER.md's rungs log.

- [ ] **Step 2: Locate the two §7.3.8-pinned watcher no-host tests.** The spec pins them by section, not by name. Run:

```bash
# r1 m5: the §7.3.8-pinned no-host tests may live in wisdom_deposit.rs OR
# pipeline/mod.rs — grep BOTH files for BOTH greps.
grep -rn "queued_watcher" src-tauri/src/wisdom_deposit.rs src-tauri/src/pipeline/mod.rs | grep -i "test\|fn "
grep -rn "no_ingest_host\|LLM provider not configured\|provider not configured" src-tauri/src/wisdom_deposit.rs src-tauri/src/pipeline/mod.rs | grep "fn "
```

Read each candidate test. Record its name and current expectation in LEDGER.md. These two tests are Task 4's update targets; Task 4's test (d) step names them by the names you found.

- [ ] **Step 3: (r2 disposition 4) Verify the WI-E(a) missing-file stimulus reaches the ingest `Err` arm.** The ingest leg has early `return Ok(())` paths (`pipeline/mod.rs:968-999`: excluded extension, wiki path, superseded heartbeat, `none` tier) that would turn the stimulus into a silent no-op instead of an ingest error. Run:

```bash
grep -n "return Ok(())" src-tauri/src/pipeline/mod.rs | head
sed -n '960,1010p' src-tauri/src/pipeline/mod.rs
```

Read the early-return conditions and confirm the plan's stimulus (a tracked deposit-lane `.md` in an eligible tier whose read fails) does NOT hit any of them BEFORE the failing read. If it does, adjust the stimulus (still a missing/unreadable file, but with an extension+tier combination that passes the early gates) and record the adjustment in LEDGER.md. Do not assume the RED expectation.

- [ ] **Step 4: Confirm no cargo runs.** Run `git status --short` — expect only `specs/2026-12-12-ledger-honesty-waveA/` artifacts. Do NOT run any cargo command (CARGO HOLD).

---

### Task 1: WI-A (#479) — stage pre-seed watcher outcomes and apply them at seed time

**Files:**
- Modify: `src-tauri/src/db/connection.rs` — NEW V37 migration (r1 B1: the table must go in a fresh migration, never the V25 batch every real brain has already run), after the V36 block; plus the V36-tail-pinning tests (`:4275`, `:8861`, `:8989` region) and a new upgrade test in the same file's test module
- Modify: `src-tauri/src/wisdom_deposit.rs:901-942` (`flip_queued_watcher_row` no-match arms), `:1275+` (`audit_and_seed_kick`), and the two `spawn_kick_if` call sites `:1682` and `:1998` (r1 M1)
- Test: `src-tauri/src/wisdom_deposit.rs` `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `flip_queued_watcher_row(conn, vault_root, doc_path, error, gate)` (existing, `wisdom_deposit.rs:901`); `deposit_doc_key_forms`, `deposit_root_forms`, `set_kick_state_if_non_terminal`, `now_ms`, `SUPERSESSIONS_PREFIX` (all existing, same file); `librarian::is_supersession_deposit`'s root-strip pattern (`librarian/mod.rs:219-222`).
- Produces:
  - `stage_pending_watcher_outcome(conn: &rusqlite::Connection, vault_root: &std::path::Path, doc_path: &str, doc_key: &str, state: &'static str, error: Option<&str>) -> Result<()>` — writes one row into `deposit_pending_watcher_outcome` keyed by the watcher's virtual-absolute document key, ONLY when (r1 B2) (i) no `deposit_kick_state` row exists for ANY key form of the document (any state), AND (ii) the path sits in a deposit lane (under `immutable-source-files/agents/` relative to the configured root, root-stripped).
  - `apply_staged_watcher_outcome(tx: &rusqlite::Connection, vault: &std::path::Path, kick_rel: &str) -> Result<bool>` — called by `audit_and_seed_kick` inside its transaction immediately after `set_kick_state(&tx, &kick_rel, initial_state, kick_error)`. Returns `Ok(true)` when it applied a staged outcome that left the seeded row TERMINAL (`failed`/`ingested`/`skipped`) — the dispatcher uses this to skip `spawn_kick_if` (r1 M1). `Ok(false)` = nothing staged, nothing applied, or the staged outcome was stale.
  - New table `deposit_pending_watcher_outcome(path TEXT PRIMARY KEY, state TEXT NOT NULL CHECK(state IN ('ingested','skipped','failed','no_ingest_host')), error TEXT, outcome_ms INTEGER NOT NULL)` — durable in brain.db like the ledger, so a restart between stage and seed loses nothing (spec test d).

**Design decision (spec §9 leaves storage to implementation):** a new small table, not a kick-state row reuse — the kick-state table's CHECK vocabulary and D5.3 guard semantics must not carry staging rows, and a separate table makes the seed-time consume-and-clear one statement. Token semantics: `outcome_ms` (staging time) vs the deposit FILE's mtime (the "seed's own token" — a newer deposit for the same path has a newer mtime). Apply the staged outcome only when `outcome_ms >= mtime_ms`; clear the staging row in every case, so a newer deposit always consumes/clears the stale record (spec design point 4). **Failed-deposit lifecycle rule (CodeRabbit 4916473155):** when the failed-deposit cleanup removes the deposit FILE, the staging row is cleared for EVERY key form of the path at that same moment — otherwise a staged outcome from the failed lifecycle survives cleanup and a same-millisecond replacement (new mtime == old `outcome_ms`) slips past the `outcome_ms >= mtime_ms` guard and consumes the old outcome. The staged record must never bridge two deposit lifecycles of one path, whatever mtime the replacement receives.

**Design note (honest):** at stage time the documents row for this deposit may not exist yet (the ingest stages it before the flip in the normal watcher flow, but a crash-window staging run may see none). The success gate then reads not-current → `skipped`, which is the same outcome a post-seed flip would produce for a not-clean document. The tests below pin this behavior; do not "improve" it by deferring gate evaluation.

**Design note (r1 m8, cost accepted; wording corrected per r2 nit):** before
the B2 guards run, the flip's stage path must decide "is this a deposit lane?"
The B2 lane check short-circuits FIRST, so ordinary vault notes pay NOTHING
(the check returns before any DB read — no documents query, no kick-state
SELECT; `any_document_clean` is only evaluated inside `gate(&keys)` for actual
deposit-lane matches). Deposit-lane docs pay the no-row guard: a
`deposit_kick_state` lookup across the expanded key forms (the on-open reaper
bounds `deposit_pending_watcher_outcome` — the staging table — not this
lookup; the kick-state table is already keyed `path TEXT PRIMARY KEY`). The
controller accepts this cost.

- [ ] **Step 1: Write the failing tests.** Add to `#[cfg(test)] mod tests` in `wisdom_deposit.rs`, next to the `ledger442_*` watcher tests (fixture pattern mirrored from `ledger442_watcher_outcome_writes_reach_pending_queued_and_no_ingest_host`, `wisdom_deposit.rs:5141` — `with_brain` + `wisdom_ctx` + `write_deposit` + `seed_watermark` + `ledger_row` helpers, all already defined in this test module):

```rust
// ── WI-A (#479): pre-seed watcher outcomes are retained ────────────────

/// Seed-time helper: run the staging-table apply the way
/// `audit_and_seed_kick` does, against a seeded `queued_watcher` row.
fn seed_queued_row_and_apply_staged(ctx: &ToolDispatchContext, real: &Path, rel: &str) {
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
        let n = mark_watcher_lane_synthesis_failed(&ctx.conn.lock().unwrap(), &root, &doc_path, "early boom").unwrap();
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
            assert_eq!((staged.0.as_str(), staged.1.as_deref()), ("failed", Some("early boom")));

            // Seed the row the way audit_and_seed_kick does, then apply.
            set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            apply_staged_watcher_outcome(&conn, &root, rel).unwrap();
            assert_eq!(
                ledger_row(&conn, rel),
                ("failed".to_string(), Some("early boom".into())),
                "the staged outcome must reach the freshly seeded row"
            );
            let left: i64 = conn
                .query_row("SELECT COUNT(*) FROM deposit_pending_watcher_outcome", [], |r| r.get(0))
                .unwrap();
            assert_eq!(left, 0, "the staging row is consumed at seed time");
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
            .query_row("SELECT COUNT(*) FROM deposit_pending_watcher_outcome", [], |r| r.get(0))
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
        let n = mark_watcher_lane_synthesis_failed(&ctx.conn.lock().unwrap(), &root, &doc_path, "boom").unwrap();
        assert_eq!(n, 0, "no row to flip");
        let conn = ctx.conn.lock().unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM deposit_pending_watcher_outcome", [], |r| r.get(0))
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
        let n = mark_watcher_lane_synthesis_failed(&ctx.conn.lock().unwrap(), &root, &doc_path, "late boom").unwrap();
        assert_eq!(n, 0, "terminal rows are fenced from the flip");
        let conn = ctx.conn.lock().unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM deposit_pending_watcher_outcome", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0, "RED (r1 B2): a tracked deposit must stage NOTHING");
        let (state, error): (String, Option<String>) = conn
            .query_row("SELECT state, error FROM deposit_kick_state WHERE path = ?1", [rel], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((state.as_str(), error.as_deref()), ("failed", Some("already resolved")));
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
            mark_watcher_lane_synthesis_failed(&conn, &root, &doc_path, "symlink boom").unwrap();
        }
        // Apply through the SYMLINKED vault spelling: the derived key
        // differs from the staged key unless every key form is matched.
        let conn = ctx.conn.lock().unwrap();
        set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
        let applied = apply_staged_watcher_outcome(&conn, &link, rel).unwrap();
        assert!(applied, "RED (r1 M2): the staged outcome must be found under the symlinked root spelling");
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
            .query_row("SELECT state, error FROM deposit_kick_state WHERE path = ?1", [rel], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .expect("seeded row");
        assert_eq!(
            (state.as_str(), error.as_deref()),
            ("failed", Some("early boom")),
            "the applied `failed` outcome must survive the seed (got {state}, {error:?})"
        );
        // The dispatcher's skip decision: apply → NO spawn_kick_if. The call
        // sites gate on the same `applied` flag this test just asserted;
        // pre-fix the flag does not exist, so this compiles only GREEN.
        if applied {
            // seeded row is already terminal: dispatcher must NOT spawn.
        } else {
            let _ = spawn_kick_if(usable, &ctx, &root, rel);
        }
    });
}
```

- [ ] **Step 2: (GATED — CARGO HOLD) Run the tests to verify they fail.** Only after PR #495 merges and this branch rebases onto it; announce on the coordination card, then:

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_a_ -- --nocapture
```

Expected: COMPILE ERROR first (`deposit_pending_watcher_outcome` table, `apply_staged_watcher_outcome`, and `stage_pending_watcher_outcome` do not exist). That is the failing state.

- [ ] **Step 3: Add the staging table as a NEW V37 migration (r1 B1).** The V25 block that creates `deposit_kick_state` (anchor `:828-841`) has ALREADY RUN on every real brain — adding the table there would leave every existing database without `deposit_pending_watcher_outcome`, and every no-match stage INSERT would then fail (in the worst case aborting the `audit_and_seed_kick` transaction and deleting the deposit). Follow the V35/V36 pattern: a new migration block with its own body and version stamp at the END of the migration ladder (after the V36 block), plus the on-open reaper (r1 B2) OUTSIDE the one-shot `if version < 37` gate so it runs on every open:

```rust
    // V37 — WI-A (#479): deposit_pending_watcher_outcome (pre-seed watcher
    // outcome staging). NEW migration, never the V25 batch: every real
    // brain is already past V25 (r1 B1). The bounded on-open reaper below
    // sits OUTSIDE the stamp gate — it must sweep on EVERY open.
    static MIGRATION_V37: &str = "
        CREATE TABLE IF NOT EXISTS deposit_pending_watcher_outcome (
             path       TEXT PRIMARY KEY,
             state      TEXT NOT NULL
                        CHECK(state IN ('ingested','skipped','failed','no_ingest_host')),
             error      TEXT,
             outcome_ms INTEGER NOT NULL
        );";
    conn.execute_batch(MIGRATION_V37)?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (37)",
        [],
    )?;
    // r1 B2 reaper: drop staged rows older than 7 days, bounded per open.
    // A staged outcome older than this can no longer win the mtime token
    // comparison against any live deposit; it would sit unconsumed forever.
    let cutoff = now_ms() - 7 * 24 * 60 * 60 * 1000;
    conn.execute(
        "DELETE FROM deposit_pending_watcher_outcome
          WHERE outcome_ms < ?1
            AND rowid IN (SELECT rowid FROM deposit_pending_watcher_outcome
                           WHERE outcome_ms < ?1 LIMIT 1000)",
        [cutoff],
    )?;
```

(If `now_ms` is not in scope in `connection.rs`, inline the `SystemTime::now()` duration expression `wisdom_deposit::now_ms` uses.)

Then update the V36-tail-pinning tests (`connection.rs:4275`, `:8861`, `:8989` region — each asserts `MAX(version) == EVENTS_SKIPPED_IDS_VERSION` as "V36 is the stamp tail") to assert the new tail (37, or the V37 constant the file names), and ADD this upgrade test in `connection.rs`'s test module:

```rust
/// r1 B1 upgrade test: a database stamped V36 (i.e. every pre-WI-A brain)
/// gains `deposit_pending_watcher_outcome` on the next open.
#[test]
fn v37_upgrade_gives_a_v36_database_the_staging_table() {
    let conn = crate::db::connection::open_in_memory().unwrap();
    // Roll the DB back to a V36 state: drop the V37 table and its stamp,
    // then re-run the migration ladder and assert the table returns.
    conn.execute("DROP TABLE deposit_pending_watcher_outcome", []).unwrap();
    conn.execute("DELETE FROM schema_version WHERE version = 37", []).unwrap();
    crate::db::connection::migrate_open_db(&conn, None).unwrap();
    let v: i64 = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
        .unwrap();
    assert!(v >= 37, "the ladder must stamp V37");
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'deposit_pending_watcher_outcome'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(exists, 1, "RED (r1 B1): a V36 brain must gain the staging table on upgrade");
}

/// r1 B2 reaper test: a staged row older than 7 days is swept on open.
#[test]
fn v37_reaper_sweeps_stale_staged_rows_on_open() {
    let conn = crate::db::connection::open_in_memory().unwrap();
    let old = 0i64; // UNIX_EPOCH: always older than 7 days
    conn.execute(
        "INSERT INTO deposit_pending_watcher_outcome (path, state, error, outcome_ms)
         VALUES ('/v/old.md', 'failed', NULL, ?1)",
        [old],
    )
    .unwrap();
    crate::db::connection::migrate_open_db(&conn, None).unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM deposit_pending_watcher_outcome", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0, "the on-open reaper must delete staged rows older than 7 days");
}
```

- [ ] **Step 4: Write the staging + apply helpers.** In `wisdom_deposit.rs`, directly after `flip_queued_watcher_row` (`:942`):

```rust
/// WI-A (#479): a watcher outcome landing in the PRE-SEED window (the deposit
/// file exists but `audit_and_seed_kick` has not yet seeded the ledger row)
/// used to vanish — `flip_queued_watcher_row` silently no-oped. The outcome
/// is staged here instead, keyed by the watcher's virtual-absolute document
/// key, and consumed by `apply_staged_watcher_outcome` at seed time. The
/// table is durable in brain.db, so a restart between stage and seed loses
/// nothing. `outcome_ms` is the comparison token: a NEWER deposit's seed
/// (newer file mtime) drops a stale staged outcome instead of poisoning the
/// fresh row (spec §3.1 design 4).
///
/// r1 B2 GUARDS — stage ONLY when BOTH hold:
///   (i) NO `deposit_kick_state` row exists for ANY key form of the document
///       (ANY state — a tracked row, terminal or not, means the deposit's
///       lifecycle owns the outcome and the staged record would never be
///       consumed: deposits are refused as `deposit_exists` on rewrite);
///  (ii) the path sits in a DEPOSIT LANE — under
///       `immutable-source-files/agents/` relative to the configured root,
///       root-stripped the same way `librarian::is_supersession_deposit`
///       strips the root (`librarian/mod.rs:219-222`). Ordinary vault notes
///       never stage a row, no matter how many times the worker's markers
///       fire on them.
/// A on-open reaper (V37, connection.rs) deletes staged rows older than
/// 7 days, so no row sits unconsumed forever.
fn stage_pending_watcher_outcome(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
    doc_key: &str,
    state: &'static str,
    error: Option<&str>,
) -> Result<()> {
    // Guard (ii): deposit lane only, root-stripped (both root forms, like
    // is_supersession_deposit's candidate list).
    const DEPOSIT_LANE_PREFIX: &str = "immutable-source-files/agents/";
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault_root));
    let in_lane = [canonical_root.as_deref(), virtual_root.as_deref()]
        .into_iter()
        .flatten()
        .any(|root| {
            std::path::Path::new(doc_path)
                .strip_prefix(root)
                .map(|rel| rel.to_string_lossy().replace('\\', "/").starts_with(DEPOSIT_LANE_PREFIX))
                .unwrap_or(false)
        });
    if !in_lane {
        return Ok(());
    }
    // Guard (i): any kick-state row for ANY key form of this doc, ANY state?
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
                .contains(doc_key)
        });
    if tracked {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO deposit_pending_watcher_outcome (path, state, error, outcome_ms)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(path) DO UPDATE SET state = ?2, error = ?3, outcome_ms = ?4",
        rusqlite::params![doc_key, state, error, now_ms()],
    )
    .map_err(|e| anyhow!("pending-watcher-outcome write failed: {e}"))?;
    Ok(())
}

/// WI-A (#479) seed-time arm of the D5.1 flip: apply the staged outcome to
/// the JUST-SEEDED row through the SAME guarded UPDATE the post-seed flip
/// uses (terminal and `chunked` rows are never clobbered). The staged row is
/// consumed (deleted) whether or not it applied — a newer deposit's seed
/// always clears the stale record. The token rule: apply only when
/// `outcome_ms` is not older than the deposit FILE's mtime (the seed's own
/// token); an unreadable file counts as no token → apply (a vanished file
/// cannot be a newer deposit).
///
/// r1 M2: the staged row was keyed by the WORKER's key spelling; the seed
/// derives `virtual_path_key_at_root(vault, kick_rel)`, which DIFFERS under
/// a symlinked configured root (the key-forms doc at :780-784 warns a
/// canonical-only match silently never fires). Build ALL key forms via
/// `deposit_doc_key_forms(deposit_root_forms(vault), kick_rel)` and match
/// `WHERE path IN (...)`.
///
/// r1 M1: returns Ok(true) when the seeded row ended TERMINAL
/// ('failed'/'ingested'/'skipped') after the apply — the dispatcher skips
/// `spawn_kick_if` in that case (the kick's success write is unguarded and
/// would otherwise clobber the applied outcome with a fresh state).
pub(crate) fn apply_staged_watcher_outcome(
    conn: &rusqlite::Connection,
    vault: &std::path::Path,
    kick_rel: &str,
) -> Result<bool> {
    let (canonical_root, virtual_root) = deposit_root_forms(Some(vault));
    let keys = deposit_doc_key_forms(canonical_root.as_deref(), virtual_root.as_deref(), kick_rel);
    let mut staged: Option<(i64, String, Option<String>)> = None;
    {
        let mut stmt = conn
            .prepare(
                "SELECT outcome_ms, state, error FROM deposit_pending_watcher_outcome
                  WHERE path IN (SELECT value FROM json_each(?1))",
            )
            .map_err(|e| anyhow!("pending-watcher-outcome read failed: {e}"))?;
        let keys_json = serde_json::to_string(&keys)
            .map_err(|e| anyhow!("pending-watcher-outcome keys: {e}"))?;
        let mut rows = stmt
            .query_map([&keys_json], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
            })
            .map_err(|e| anyhow!("pending-watcher-outcome read failed: {e}"))?;
        if let Some(row) = rows.next() {
            staged = Some(row.map_err(|e| anyhow!("pending-watcher-outcome read failed: {e}"))?);
        }
    }
    conn.execute(
        "DELETE FROM deposit_pending_watcher_outcome
          WHERE path IN (SELECT value FROM json_each(?1))",
        [&serde_json::to_string(&keys).map_err(|e| anyhow!("pending-watcher-outcome keys: {e}"))?],
    )
    .map_err(|e| anyhow!("pending-watcher-outcome clear failed: {e}"))?;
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
            return Ok(false);
        }
    }
    let updated = conn.execute(
        "UPDATE deposit_kick_state
            SET state = ?2, error = ?3, updated_ms = ?4
          WHERE path = ?1 AND state IN ('pending','queued_watcher','no_ingest_host')",
        rusqlite::params![kick_rel, state, error, now_ms()],
    )
    .map_err(|e| anyhow!("kick-state write failed: {e}"))?;
    Ok(updated > 0 && matches!(state, "failed" | "ingested" | "skipped"))
}
```

Then change `flip_queued_watcher_row`'s two no-match arms (`:921-923` and `:931-933`) from silent no-ops to guard-and-stage (r1 B2: the guards live inside `stage_pending_watcher_outcome`, so BOTH arms funnel through it):

```rust
    if rows.is_empty() {
        let state = gate(&[want.clone()])?;
        stage_pending_watcher_outcome(conn, vault_root, doc_path, &want, state, error)?;
        return Ok(0);
    }
```

and

```rust
    let Some((rel, keys)) = matched else {
        let state = gate(&[want.clone()])?;
        stage_pending_watcher_outcome(conn, vault_root, doc_path, &want, state, error)?;
        return Ok(0);
    };
```

(`vault_root` and `doc_path` are already parameters of `flip_queued_watcher_row`; `want` is the computed virtual-absolute key.)

- [ ] **Step 5: Call the apply at seed time and thread "applied" up to the dispatcher (r1 M1 + r1 M3).** In `audit_and_seed_kick` (`:1275`):

1. Change its return type to `Result<bool>` — `Ok(true)` when the seeded row ended terminal after the staged apply.
2. BEFORE `ctx.with_rw(move |conn| {` (`:1307`), clone the vault path — the `with_rw` closure is `Send + 'static` (`tool_dispatch.rs:1010-1013`) and cannot borrow `vault: &Path` (r1 M3):

```rust
    let vault_owned = vault.to_path_buf();
```

3. Inside the `ctx.with_rw` closure's transaction, directly AFTER `set_kick_state(&tx, &kick_rel, initial_state, kick_error)?;` (anchor `:1321`), add — BEST-EFFORT, per controller adjudication on r1 M3 (an apply error is logged and the seed CONTINUES; the deposit is NEVER aborted — worst case degrades to today's fresh-kick behavior):

```rust
        // WI-A (#479): a watcher outcome that landed before this seed is
        // staged in deposit_pending_watcher_outcome; apply it to the fresh
        // row now (same D5.1 guard the post-seed flip uses) and clear it.
        // BEST-EFFORT (r1 M3 adjudication): an apply error is logged and the
        // seed proceeds — NEVER abort the deposit here; worst case degrades
        // to today's fresh-kick behavior.
        let applied_terminal = match
            crate::wisdom_deposit::apply_staged_watcher_outcome(&tx, &vault_owned, &kick_rel)
        {
            Ok(applied) => applied,
            Err(apply_err) => {
                eprintln!(
                    "[wisdom_deposit] staged watcher-outcome apply failed for {kick_rel} (best-effort, seed continues): {apply_err:#}"
                );
                false
            }
        };
```

(`vault_owned` is moved into the closure alongside the existing captures; `apply_staged_watcher_outcome` takes `&Connection`, and `&tx` derefs to it.)

4. At the end of the closure, return `applied_terminal` so `with_rw` yields it, and make `audit_and_seed_kick` return it.
5. At BOTH `spawn_kick_if` call sites (`:1682` and `:1998`), capture the result and SKIP the spawn when the row is already final (r1 M1 — the kick's success write at `set_kick_state :1231` is unguarded and would clobber the applied `failed`/`ingested`/`skipped` with a fresh state, re-running the synthesis #479 describes). **R3 FINDING 1 — the edit must preserve THREE things the previous snippet dropped:**

   - **(a) The seed-failure cleanup.** Both real sites wrap the seed in
     `if let Err(e) = audit_and_seed_kick(...) { let _ = std::fs::remove_file(&validated); return Err(e); }`
     (`:1664-1670` site 1; same shape at site 2). A literal `.await?` would
     leak the deposit file on seed failure — the caller's retry then hits the
     `deposit_exists` bail (`:1579-1580`) and wedges. Keep the arm.
   - **(b) The kick handle.** `handle` is returned in `Ok((reply, handle))`
     (`:1698`, `:2007`). The spawn result must stay bound:
     `let handle = if applied_final { None } else { spawn_kick_if(..) };`
   - **(c) The reply label — OWNER RULING REQUIRED (STOP gate).** Today the
     reply says a kick started unconditionally: `kick_label` is `"started"`
     whenever `usable` (`:1683`) and the supersession reply hard-codes
     `"kick": "started"` (`:2005`), while the comment at `:1681` pins
     "`started` when a kick spawned". When a staged terminal outcome applies,
     NO kick spawns, so the truthful label needs a new value in the §6.8.5
     reply contract — a spec-contract change the implementer must NOT invent.

```rust
    // Site 1 (:1664 region) — full shape, cleanup + handle + label preserved:
    let applied_final = match audit_and_seed_kick(
        ctx, "wisdom_deposit", rel.clone(), initial_kick_state(usable),
        kick_error, p.attribution.clone(), &vault,
    ).await {
        Ok(applied) => applied,
        Err(e) => {
            let _ = std::fs::remove_file(&validated); // r3-1a: keep the cleanup
            return Err(e);
        }
    };
    // r3-1 + r4 fix 2: extract the skip-and-label decision into a PURE
    // helper (testable without a runtime) and wire the spawn at the site.
    let (do_spawn, kick_label) = kick_decision(applied_final, usable);
    let handle = if do_spawn { spawn_kick_if(usable, ctx, &vault, &rel) } else { None };
    // reply["kick"] = kick_label; ... Ok((reply, handle)) — unchanged shape.

    // Site 2 (:1998 region, supersession): same two lines, with the reply's
    // hard-coded "kick": "started" (:2005) replaced by the helper's label.
```

   The helper and its constant:

```rust
/// (r3-1c) Owner-ruled reply label for "the seed applied a staged TERMINAL
/// outcome; no kick spawned". Ruling: Kurt VanDusen, Discord msg
/// `1581867429640806502` (2026-12-13): `"skipped"` — the reply's `kick`
/// field reports kick-SPAWN action (`started | no_ingest_host | skipped`);
/// ledger row state stays in `wisdom_deposit_status`.
pub(crate) const KICK_LABEL_APPLIED_TERMINAL: &str = "skipped";

/// (r3-1, r4 fix 2) PURE decision — no runtime, no context, unit-testable in
/// a plain `#[test]` (test (i)). Returns (spawn: bool, reply `kick` label).
/// The label mapping mirrors the existing `:1683` inline ternary; the
/// `applied_final` arm replaces it with the ruled value. Call sites become:
///
///     let (do_spawn, kick_label) = kick_decision(applied_final, usable);
///     let handle = if do_spawn { spawn_kick_if(usable, ctx, &vault, &rel) } else { None };
///
/// NOTE (r4 fix 2): `spawn_kick_if` itself returns `None` when
/// `!generation_configured` (`:1391-1393`), so `usable=false` naturally
/// yields `(true, "no_ingest_host")` -> `None` handle — the reply still says
/// `no_ingest_host`, matching `:1683` today.
pub(crate) fn kick_decision(applied_final: bool, usable: bool) -> (bool, &'static str) {
    if applied_final {
        // r1 M1: the staged outcome already left the row terminal — spawning
        // would overwrite it (the :1231 success write is unguarded).
        (false, KICK_LABEL_APPLIED_TERMINAL)
    } else if usable {
        (true, "started") // existing :1683 mapping, unchanged for the spawn path
    } else {
        (true, "no_ingest_host")
    }
}
// (r4 fix 2) The real spawn type is `ToolDispatchContext` (passed to
// `spawn_kick_if` at :1385-1388); the thin per-call-site wiring above stays
// inline at both sites — no async helper needed, so no runtime in tests.
```

   - [ ] **Test (i, r3-1 + r4 fixes 1-2): unit-test the PURE decision helper.**
     Plain `#[test]` — no tokio, no context. Assert
     `kick_decision(true, true)` returns `(false, "skipped")`;
     `kick_decision(false, true)` returns `(true, "started")`;
     `kick_decision(false, false)` returns `(true, "no_ingest_host")` —
     note the SPAWN flag is `true` in the last two cases; `spawn_kick_if`
     itself returns `None` when unconfigured (`:1391-1393`), which is the
     existing behavior and NOT this helper's concern. (r4 fix 1: the earlier
     draft asserted `(Some(_), "no_ingest_host")` here, which contradicts
     `:1391-1393` and could never pass.) With the helper extracted, the skip
     branch is genuinely covered — the pre-helper shape left points (a)/(c)
     invisible to every planned test.
   - [x] **STOP GATE (r3-1c): RESOLVED.** Owner ruled 2026-12-13 (Discord msg
     `1581867429640806502`): `KICK_LABEL_APPLIED_TERMINAL = "skipped"`; the
     `kick` reply vocabulary is `started | no_ingest_host | skipped` (spawn
     action), row state stays in `wisdom_deposit_status`, and BOTH call sites
     route through `kick_decision` + the site-level spawn guard (no
     hard-coded `"started"` anywhere). Spec §3.1 amended accordingly
     (design item 5 + test (e)).

- [ ] **Step 6: (GATED — CARGO HOLD) Run the tests to verify they pass.**

   - [ ] **(r4 fix 3) Code-search check: no hard-coded spawn label remains.**
     Run `grep -n '"kick": "started"' src-tauri/src/wisdom_deposit.rs` —
     expect ZERO matches (the `:2005` supersession literal must be gone;
     `kick_label` at `:1683` is replaced by the `kick_decision` mapping).
     Also `grep -cn 'kick_decision' src-tauri/src/wisdom_deposit.rs` — expect
     the helper definition + BOTH call sites (3+). If site 2 still
     hard-codes `"started"`, fix it before running tests: with only the
     helper test passing, a missed site-2 edit would be invisible (the
     spec's §3.1 test (e) covers this gap).

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_a_ -- --nocapture
```

Expected: the eight `wi_a_*` tests PASS (a–d plus e–h from the r1 folds: no-stage ordinary note, no-stage tracked deposit, symlinked-root apply, dispatcher no-second-kick). Also run the new `connection.rs` tests:

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils v37_ -- --nocapture
```

Expected: the `v37_upgrade_*` and `v37_reaper_*` tests PASS.

- [ ] **Step 7: (GATED — CARGO HOLD) Run the pre-existing ledger regression set.** The staging change touches the flip used by every `ledger442_*` test:

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils ledger442_ -- --nocapture
```

Expected: ALL PASS. If a test asserts a flip returns 0 with NO staging side effect, update its comment (behavior change is the point of WI-A); record the update in LEDGER.md.

- [ ] **Step 8: Add the one-line errata note to the #477 spec.** In the #477 spec's D5 race section (the "strictly transient" claim lives at `:33`/`:276`/`:1406` on r7), append one line: "Errata (17): the pre-seed window is now covered — see specs/2026-12-12-ledger-honesty-waveA/spec.md §3.1 (WI-A, owner ruling b)."

- [ ] **Step 9: Commit.**

```bash
# r1 m1: ONLY the files this task's steps modified — no bare `git add specs/`.
git add src-tauri/src/wisdom_deposit.rs src-tauri/src/db/connection.rs specs/2026-12-08-synthesis-ledger-honesty/spec.md
git commit -m "feat(deposit): stage pre-seed watcher outcomes and apply at seed time (#479)"
```

---

### Task 2: WI-B (#481) — unknown-target designed empty completes as a designed empty

**Files:**
- Modify: `src-tauri/src/librarian/synthesis.rs:1103-1402` (`validate_llm_output` signature + candidate-gate branch `:1139-1158`), `:1483-1515` (`parse_and_validate` threading), `:1982-2073` (run path: journal reported drops; predicate unchanged)
- Test: `src-tauri/src/librarian/synthesis.rs` `#[cfg(test)] mod tests` (pattern mirrored from `synth331_unknown_existing_id_reports_not_a_candidate`, `:4872`, and `synth331_case_a_kick_lane_ledger_failed`, `wisdom_deposit.rs:3990`)

**Interfaces:**
- Consumes: `has_mode_eligible_item(mode, &LlmProposal) -> bool` (`:1415`), `SynthesisMode::{Synthesize, Summarize}`, `mk_add_fact`, `areas_vocab`, `CandidateEntity` test fixtures.
- Produces:
  - `validate_llm_output(...) -> Result<(Vec<ValidatedProposal>, Vec<String>, Vec<String>)>` — third element is `reported_drops`: D7 reasons that are REPORTED but do NOT participate in the `!dropped.is_empty()` failure predicate. Old callers destructure two elements — every call site must be updated in this task (grep `validate_llm_output(` and `parse_and_validate(`; the only production callers are `parse_and_validate` and the run path).
  - `parse_and_validate(...) -> Result<(Vec<ValidatedProposal>, Vec<String>, Vec<String>, usize)>` — `(validated, dropped, reported_drops, eligible)`.

- [ ] **Step 1: Write the failing unit tests.** Add next to `synth331_unknown_existing_id_reports_not_a_candidate` (`:4872`):

```rust
// ── WI-B (#481): unknown-target designed empty completes as designed empty ──

/// (a) Summarize mode, single unknown-target area-carrying fact-only
/// proposal: the leg is a designed empty (`has_mode_eligible_item` = false),
/// so the candidate-gate drop goes to `reported_drops` — REPORTED, but not
/// part of the `dropped` failure predicate. RED (pre-WI-B): the reason lands
/// in `dropped` and the run path fails the leg.
#[test]
fn wi_b_unknown_target_designed_empty_reports_without_failing() {
    let candidates = vec![CandidateEntity {
        id: "ent-alpha".into(),
        name: "Alpha".into(),
        entity_type: "concept".into(),
        summary_snippet: "alpha".into(),
        facts: vec![],
    }];
    let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
    let raw = LlmSynthesisOutput {
        proposals: vec![LlmProposal {
            target: LlmTarget::Existing {
                existing_id: "ent-ghost".into(),
            },
            reasoning: "Because".into(),
            summary_update: None,
            facts: vec![mk_add_fact(Some("A fact with an area."), Some("deploy"))],
            edges: vec![],
            tasks: vec![],
        }],
    };
    let (validated, dropped, reported) = validate_llm_output(
        &raw,
        SynthesisMode::Summarize,
        &candidates,
        &[],
        "test",
        10,
        &areas,
        true,
    )
    .unwrap();
    assert!(validated.is_empty(), "the unknown target still drops the proposal");
    assert!(
        dropped.is_empty(),
        "a designed empty must NOT carry a predicate drop: {dropped:?}"
    );
    assert!(
        reported
            .iter()
            .any(|d| d.contains("not in the batch's candidate set")),
        "the unknown-target drop must still be REPORTED (D7): {reported:?}"
    );
}

/// (b) The same proposal in Synthesize mode (the item IS mode-eligible):
/// the drop stays in `dropped` — the leg still fails as today (the ruling
/// covers the designed-empty case only).
#[test]
fn wi_b_unknown_target_on_eligible_item_still_fails() {
    let candidates = vec![CandidateEntity {
        id: "ent-alpha".into(),
        name: "Alpha".into(),
        entity_type: "concept".into(),
        summary_snippet: "alpha".into(),
        facts: vec![],
    }];
    let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
    let raw = LlmSynthesisOutput {
        proposals: vec![LlmProposal {
            target: LlmTarget::Existing {
                existing_id: "ent-ghost".into(),
            },
            reasoning: "Because".into(),
            summary_update: None,
            facts: vec![mk_add_fact(Some("A fact with an area."), Some("deploy"))],
            edges: vec![],
            tasks: vec![],
        }],
    };
    let (validated, dropped, reported) = validate_llm_output(
        &raw,
        SynthesisMode::Synthesize,
        &candidates,
        &[],
        "test",
        10,
        &areas,
        true,
    )
    .unwrap();
    assert!(validated.is_empty());
    assert!(
        dropped
            .iter()
            .any(|d| d.contains("not in the batch's candidate set")),
        "an eligible item's unknown-target drop stays a predicate drop: {dropped:?}"
    );
    assert!(reported.is_empty(), "no reported-only drop in this case");
}

/// (a′, r1 M5) Summarize mode, fact-only proposal with NO `area` and an
/// unknown non-hub target — the OTHER unknown-target branch
/// (`synthesis.rs:1150-1156`, "unknown existing_id … not a candidate
/// entity") must ALSO route through the mode-eligibility check. The leg is
/// a designed empty, so this is a REPORTED drop, not a predicate drop.
/// RED (r1 M5): pre-fix this branch pushes straight into `dropped` and the
/// leg fails — ruling (a) covers ANY unknown target in a designed empty.
#[test]
fn wi_b_unknown_target_without_area_designed_empty_reports_without_failing() {
    let candidates = vec![CandidateEntity {
        id: "ent-alpha".into(),
        name: "Alpha".into(),
        entity_type: "concept".into(),
        summary_snippet: "alpha".into(),
        facts: vec![],
    }];
    let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
    let raw = LlmSynthesisOutput {
        proposals: vec![LlmProposal {
            target: LlmTarget::Existing {
                existing_id: "ent-ghost".into(),
            },
            reasoning: "Because".into(),
            summary_update: None,
            facts: vec![mk_add_fact(Some("A fact with no area."), None)],
            edges: vec![],
            tasks: vec![],
        }],
    };
    let (validated, dropped, reported) = validate_llm_output(
        &raw,
        SynthesisMode::Summarize,
        &candidates,
        &[],
        "test",
        10,
        &areas,
        true,
    )
    .unwrap();
    assert!(validated.is_empty(), "the unknown target still drops the proposal");
    assert!(
        dropped.is_empty(),
        "RED (r1 M5): a designed empty must NOT carry a predicate drop even without `area`: {dropped:?}"
    );
    assert!(
        reported
            .iter()
            .any(|d| d.contains("not a candidate entity")),
        "the no-area unknown-target drop must still be REPORTED (D7): {reported:?}"
    );
}
```

- [ ] **Step 2: Write the failing end-to-end test.** Add to `wisdom_deposit.rs` tests, mirroring `synth331_case_a_kick_lane_ledger_failed` (`:3990`) but with a `summarize` folder rule:

```rust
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
        assert!(
            matches!(state.as_str(), "ingested" | "skipped"),
            "RED (WI-B): a designed empty must not fail the leg, got {state} ({error:?})"
        );
    });
}
```

- [ ] **Step 3: (GATED — CARGO HOLD) Run to verify failure.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_b_ -- --nocapture
```

Expected: COMPILE ERROR first (the 3-tuple return does not exist), then the assertion failures as described.

- [ ] **Step 4: Split the candidate-gate drop.** In `validate_llm_output` (`:1103`): change the return type to `Result<(Vec<ValidatedProposal>, Vec<String>, Vec<String>)>`; add `let mut reported_drops: Vec<String> = Vec::new();` next to `dropped` (`:1127`); in the candidate-gate branch (`:1139-1158`), route the area/hub branch through the mode test:

```rust
                if !candidate_ids.contains(existing_id.as_str()) {
                    // §6.3(c) + D7: ANY unknown target is REPORTED before the
                    // drop — still not committed, but never lost silently.
                    // WI-B (#481, owner ruling a) + r1 M5: the mode test runs
                    // BEFORE BOTH branches — the area/hub branch AND the
                    // plain "not a candidate entity" branch
                    // (`synthesis.rs:1150-1156`). A fact-only proposal with
                    // no `area` in Summarize mode is still a designed empty
                    // and must not fail the leg. When the proposal is NOT
                    // mode-eligible the drop goes to `reported_drops` —
                    // reported, but outside the `!dropped.is_empty()` failure
                    // predicate, so the leg completes AS a designed empty
                    // (§7.2 amendment, ruling cited). A MODE-ELIGIBLE item's
                    // unknown target still fails the leg (D7 mandates
                    // reporting; the ruling covers the designed-empty case
                    // only).
                    let reason = if areas.contains_key(existing_id)
                        || llm_prop.facts.iter().any(|f| f.area.is_some())
                    {
                        format!(
                            "proposal target {} dropped: not in the batch's candidate set (candidate gate); its facts were not committed",
                            clean_reason_value(existing_id)
                        )
                    } else {
                        // D7: an unknown non-hub target was previously a
                        // silent drop — report it with the D7 reason text.
                        format!(
                            "unknown existing_id {}: not a candidate entity",
                            clean_reason_value(existing_id)
                        )
                    };
                    if has_mode_eligible_item(mode, llm_prop) {
                        dropped.push(reason);
                    } else {
                        reported_drops.push(reason);
                    }
                    continue;
                }
```

Return `Ok((validated, dropped, reported_drops))` at `:1401`.

- [ ] **Step 5: Thread through `parse_and_validate` and the run path.** `parse_and_validate` (`:1483`): return type becomes `Result<(Vec<ValidatedProposal>, Vec<String>, Vec<String>, usize)>`; destructure the 3-tuple; return all four. In `run_synthesis` (destructure site `:1982-1997`): bind `reported_drops`; journal them exactly like `dropped` (extend the loop at `:2001-2003` to iterate both lists); the failure predicate at `:2049` stays `if !dropped.is_empty() || eligible > 0` — UNCHANGED. Add a comment above it: "WI-B: `reported_drops` are journaled but never feed this predicate (§7.2 designed-empty amendment, owner ruling a)."

- [ ] **Step 6: Update every other caller.** Run `grep -n "validate_llm_output(\|parse_and_validate(" src-tauri/src/librarian/synthesis.rs` — update each remaining call site's destructuring (existing unit tests destructure 2-tuples; change to 3-tuples with `_` for `reported` where the test doesn't assert it).

- [ ] **Step 7: Add the §7.2 amendment line to the #477 spec.** In the #477 spec's §7.2 case table (anchor `:1087` on r7), add one row/line: "Amendment (WI-B, #481, owner ruling a 2026-12-12): a designed empty may carry reported drops that are not eligible-item drops; such drops do not fail the leg."

- [ ] **Step 8: (GATED — CARGO HOLD) Run the WI tests + the pinned §7.2 set.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_b_ -- --nocapture
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils synth331_ -- --nocapture
```

Expected: the two `wi_b_*` unit tests and the end-to-end test PASS; ALL `synth331_*` (existing §7.2 pins, including case a) stay GREEN unchanged.

- [ ] **Step 9: Commit.**

```bash
# r1 m1: ONLY the files this task's steps modified — no bare `git add specs/`.
git add src-tauri/src/librarian/synthesis.rs src-tauri/src/wisdom_deposit.rs specs/2026-12-08-synthesis-ledger-honesty/spec.md
git commit -m "feat(librarian): unknown-target designed empty completes as designed empty (#481)"
```

---

### Task 3: WI-C (#482) — kick failure persist reads back before reporting

**Files:**
- Modify: `src-tauri/src/wisdom_deposit.rs:1243-1256` (`run_kick_with` outer Err arm); extract a helper next to `read_kick_state` (`:324`)
- Test: `src-tauri/src/wisdom_deposit.rs` `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `read_kick_state(conn, path) -> Result<String>` (`:324`), `set_kick_state(conn, path, state, error)` (`:298`).
- Produces: `persist_failure_and_read_back(conn: &rusqlite::Connection, rel_path: &str, err: &anyhow::Error) -> String` — the outer Err arm's whole body, extracted. Returns the state ACTUALLY on the row after the persist attempt; "failed" when the read-back itself errors (double failure, logged).

- [ ] **Step 1: Write the failing tests.** The SQLite ABORT trigger is the injection seam: it fails the persist write while SELECTs keep working — exactly the persist-fails/read-succeeds split test (b) needs. Pattern note: raw `rusqlite::Connection` DDL mirrors `db/connection.rs` tests (`connection.rs:6401` seeds rows directly on a test connection).

```rust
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
    let err = anyhow::anyhow!("synthesis exploded");
    let reported = persist_failure_and_read_back(&conn, "immutable-source-files/agents/wi-c.md", &err);
    assert_eq!(reported, "failed");
    let (state, error): (String, Option<String>) = conn
        .query_row(
            "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
            ["immutable-source-files/agents/wi-c.md"],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, "failed");
    assert!(error.as_deref().unwrap_or_default().contains("synthesis exploded"));
}

/// (b) Persist fails, read-back shows the prior state → returns the PRIOR
/// state, not a hard-coded "failed" (owner ruling a: return the state that
/// was read).
#[test]
fn wi_c_persist_failure_returns_the_read_state() {
    let conn = crate::db::connection::open_in_memory().unwrap();
    set_kick_state(&conn, "immutable-source-files/agents/wi-c-prior.md", "queued_watcher", None).unwrap();
    arm_ledger_write_abort_trigger(&conn);
    let err = anyhow::anyhow!("synthesis exploded");
    let reported =
        persist_failure_and_read_back(&conn, "immutable-source-files/agents/wi-c-prior.md", &err);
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
    conn.execute("DROP TABLE deposit_kick_state", []).unwrap();
    let err = anyhow::anyhow!("synthesis exploded");
    let reported =
        persist_failure_and_read_back(&conn, "immutable-source-files/agents/wi-c-gone.md", &err);
    assert_eq!(reported, "failed", "double failure degrades to the intended state");
}
```

(r1 M8: all three tests open through `crate::db::connection::open_in_memory().unwrap()` — `connection.rs:3600` — which returns an ALREADY-INITIALIZED connection. `crate::db::connection::initialize_schema` does not exist and the old mid-thought note about it is gone.)

- [ ] **Step 2: (GATED — CARGO HOLD) Run to verify failure.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_c_ -- --nocapture
```

Expected: COMPILE ERROR (`persist_failure_and_read_back` does not exist).

- [ ] **Step 3: Extract and implement the helper.** Place after `read_kick_state` (`:331`):

```rust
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
        eprintln!(
            "[wisdom_deposit] kick failure persist failed for {rel_path}: {persist_err:#}"
        );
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
```

Then replace the outer Err arm body (`:1243-1256`) with:

```rust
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
```

Update `run_kick_with`'s doc comment (the paragraph at `:1050-1056`) to say: "On any `Err` outcome the kick persists `failed` and returns the state it reads back after the persist (WI-C, owner ruling a); when the read-back also fails it returns `failed`."

- [ ] **Step 4: Add the Errata (5) clarifying line to the #477 spec.** At the #477 spec's Errata (5) (anchor `:1651` on r7), append: "Clarification (WI-C, #482, owner ruling a): the Err outcome persists `failed` and returns the state it reads back after that persist; a failed read-back returns `failed`."

- [ ] **Step 5: (GATED — CARGO HOLD) Run the WI tests + the kick regression set.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_c_ -- --nocapture
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils kick_ -- --nocapture
```

Expected: the three `wi_c_*` tests PASS; existing kick tests (which never inject a persist failure) stay GREEN — their observable behavior is unchanged (persist succeeds → read-back returns "failed").

- [ ] **Step 6: Commit.**

```bash
# r1 m1: ONLY the files this task's steps modified — no bare `git add specs/`.
git add src-tauri/src/wisdom_deposit.rs specs/2026-12-08-synthesis-ledger-honesty/spec.md
git commit -m "feat(deposit): kick failure persist reads back before reporting (#482)"
```

---

### Task 4: WI-D (#483) — the watcher worker gains the kick's config gate

**Files:**
- Modify: `src-tauri/src/pipeline/mod.rs:364-390` region (gate check before `generate_summary`); Task 0-found pinned tests
- Modify: `src-tauri/src/wisdom_deposit.rs` (new `mark_watcher_lane_no_ingest_host` helper next to `mark_watcher_lane_synthesis_failed` `:786`)
- Modify (conditional): `src-tauri/src/librarian/mod.rs` (`is_supersession_deposit` visibility → `pub(crate)` if private; r1 M4)
- Test: `src-tauri/src/pipeline/mod.rs` `#[cfg(test)] mod watchdog_integration_tests` (fixture mirrored from `worker_returns_to_idle_after_draining`, `:2025`, and `run_drain_waves`, `:2139` — `temp_env::with_vars` brain-dir redirect + `sync_channel` + `PipelineWorker::new_with_vault` + worker thread), and the parity test in `wisdom_deposit.rs` tests (kick side via `run_kick_with`)

**Interfaces:**
- Consumes: `crate::librarian::llm_generation_configured() -> LlmGenerationReadiness` (`synthesis.rs:1645`); `flip_queued_watcher_row` via the D5.1 guard.
- Produces:
  - `pub(crate) fn mark_watcher_lane_no_ingest_host(conn, vault_root: &Path, doc_path: &str) -> Result<usize>` in `wisdom_deposit.rs` — the no-host route through the same D5.1 guard (`no_ingest_host` is already in the flip guard's admit set).
  - Worker behavior: with no usable generation host, the watcher worker runs ingest only, routes the ledger row to `no_ingest_host` (non-terminal, no attempt), and runs NO synthesis. Genuinely untyped provider errors during a configured attempt still land `failed` (unchanged).

- [ ] **Step 1: Write the failing worker tests.** Add to `mod watchdog_integration_tests` in `pipeline/mod.rs` — every test inlines the full harness exactly like `worker_returns_to_idle_after_draining` (`:2025`): `temp_env::with_vars` brain-dir redirect → scratch vault + `open_app_db` → seed the ledger row → `sync_channel` + `PipelineWorker::new_with_vault` → worker thread → `join`.

```rust
/// (a) Watcher, no host configured → row lands `no_ingest_host`, no attempt
/// recorded (no watermark, no entries). RED (pre-WI-D): the attempt errors
/// untyped and the row lands terminal `failed`.
#[test]
fn wi_d_watcher_no_host_routes_no_ingest_host() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-d-nohost.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            std::fs::write(vault.join(rel), "The exporter ships with retry budgets disabled.\n")
                .unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }

            let (tx, rx) = sync_channel::<PipelineJob>(8);
            let heartbeat = Arc::new(Heartbeat::new());
            let pending = Arc::new(AtomicUsize::new(0));
            let (status_tx, _status_rx) = mpsc::channel();
            let worker = PipelineWorker::new_with_vault(
                db_path.clone(),
                rx,
                pending,
                Some(vault.clone()),
                status_tx,
                heartbeat,
            );
            tx.send(PipelineJob::ingest_counted(vault.join(rel).to_string_lossy().into_owned()))
                .unwrap();
            drop(tx);
            let join = std::thread::spawn(move || worker.run());
            join.join().unwrap();

            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                (state.as_str(), error.as_deref()),
                ("no_ingest_host", None),
                "RED (WI-D): no-host watcher attempt must be a non-outcome, got {state} ({error:?})"
            );
            // No attempt: no watermark, no entries.
            let synth: Option<String> = conn
                .query_row(
                    "SELECT synth_hash FROM documents WHERE path = ?1",
                    [crate::db::queue::virtual_path_key(&vault.join(rel)).unwrap()],
                    |r| r.get(0),
                )
                .unwrap_or(None);
            assert!(synth.is_none(), "no synthesis attempt may stamp a watermark");
        },
    );
}

/// (b, r1 M6) Watcher, CONFIGURED host whose URL refuses → `failed` with the
/// provider error (unchanged). Config shape mirrored from the repo's
/// configured-provider tests (`wisdom_deposit.rs:3358`
/// `strict_privacy_blocked_deposit_seeds_privacy_marker_in_kick_error`,
/// `librarian/synthesis.rs:13178`): `config.json` BESIDE brain.db (the
/// brain-dir config the env-redirected worker reads, via
/// `retrieval::brain_paths_for(dir).config_path`), generation provider
/// `external` with `external_url` on a closed port, privacy `connected` +
/// `chosen: true` (strict would block BEFORE the attempt and land
/// `no_ingest_host`, which is not this test's stimulus).
/// (r2 disposition 2b, verified: `llm_generation_configured` reads via
/// `get_brain_dir_inner()` = the `CURATED_BRAIN_DIR` env, so the config
/// belongs in `brain_tmp/` — NOT beside the worker's `db_path`, which is a
/// different brain. The beside-db `config.json` is only needed by
/// `is_supersession_deposit` (test (e), which is this test's sibling below).)
#[test]
fn wi_d_watcher_configured_host_error_still_lands_failed() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-d-configured-error.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            std::fs::write(vault.join(rel), "The exporter ships with retry budgets disabled.\n")
                .unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            // Configured provider pointing at a CLOSED port (127.0.0.1:1 —
            // the well-known refused port; nothing can listen there without
            // root). Same shape as the repo's configured-provider tests
            // (`external_url` grep: wisdom_deposit.rs:3358,
            // synthesis.rs:13178).
            let config = serde_json::json!({
                "vault_path": vault.to_string_lossy(),
                "generation": {
                    "provider": "external",
                    "external_url": "http://127.0.0.1:1/v1",
                    "api_key": "FAKE-KEY-NOT-REAL",
                    "model_name": "m"
                },
                "privacy": { "mode": "connected", "chosen": true }
            });
            std::fs::write(
                brain_tmp.path().join("config.json"),
                config.to_string(),
            )
            .unwrap();

            let (tx, rx) = sync_channel::<PipelineJob>(8);
            let heartbeat = Arc::new(Heartbeat::new());
            let pending = Arc::new(AtomicUsize::new(0));
            let (status_tx, _status_rx) = mpsc::channel();
            let worker = PipelineWorker::new_with_vault(
                db_path.clone(),
                rx,
                pending,
                Some(vault.clone()),
                status_tx,
                heartbeat,
            );
            tx.send(PipelineJob::ingest_counted(vault.join(rel).to_string_lossy().into_owned()))
                .unwrap();
            drop(tx);
            let join = std::thread::spawn(move || worker.run());
            join.join().unwrap();

            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                state, "failed",
                "a CONFIGURED host's genuine provider error still lands terminal failed"
            );
            let msg = error.as_deref().unwrap_or_default();
            assert!(
                !msg.is_empty(),
                "the provider error text must be journaled in the ledger row"
            );
        },
    );
}
```

```rust
/// (c, r1 M6 written in full) Cross-lane parity: the same no-host input
/// through the kick and the watcher ends in the IDENTICAL row state
/// (`no_ingest_host`, NULL error). Watcher side: test (a)'s harness. Kick
/// side: `run_kick_with` with `EmbedProfile::default()` under the same
/// no-host env (the kick's `host_unavailable_exit` is pinned NULL-error by
/// `kick_ingests_from_vault_not_cwd`, wisdom_deposit.rs:3445). Each side
/// gets its own scratch brain; stimuli are identical: same rel path, same
/// file body, no generation host.
#[test]
fn wi_d_kick_and_watcher_parity_on_no_host() {
    // ── WATCHER side: test (a)'s harness verbatim (different rel name). ──
    let brain_tmp_w = tempfile::TempDir::new().unwrap();
    let brain_w = brain_tmp_w.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain_w.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-d-parity.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            std::fs::write(vault.join(rel), "The exporter ships with retry budgets disabled.\n")
                .unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            let (tx, rx) = sync_channel::<PipelineJob>(8);
            let heartbeat = Arc::new(Heartbeat::new());
            let pending = Arc::new(AtomicUsize::new(0));
            let (status_tx, _status_rx) = mpsc::channel();
            let worker = PipelineWorker::new_with_vault(
                db_path.clone(),
                rx,
                pending,
                Some(vault.clone()),
                status_tx,
                heartbeat,
            );
            tx.send(PipelineJob::ingest_counted(vault.join(rel).to_string_lossy().into_owned()))
                .unwrap();
            drop(tx);
            let join = std::thread::spawn(move || worker.run());
            join.join().unwrap();
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                (state.as_str(), error.as_deref()),
                ("no_ingest_host", None),
                "watcher side must land the non-outcome"
            );
        },
    );

    // ── KICK side: same rel path, same body, no host, via run_kick_with. ──
    let brain_tmp_k = tempfile::TempDir::new().unwrap();
    let brain_k = brain_tmp_k.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain_k.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-d-parity.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            std::fs::write(vault.join(rel), "The exporter ships with retry budgets disabled.\n")
                .unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            crate::wisdom_deposit::run_kick_with(
                db_path.clone(),
                vault.clone(),
                rel.to_string(),
                crate::embedder::EmbedProfile::default(),
                None,
            );
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                (state.as_str(), error.as_deref()),
                ("no_ingest_host", None),
                "kick side must land the identical non-outcome"
            );
        },
    );
}
```

```rust
/// (e, r1 M4) A SUPERSESSION-lane deposit with no host must NOT route to
/// `no_ingest_host` — the supersession lane needs no generation host (the
/// kick applies fixed rules there, and `librarian::is_supersession_deposit`
/// strips the configured root before the prefix check). RED (r1 M4): the
/// old gate checked the raw ABSOLUTE worker path against the vault-relative
/// `SUPERSESSIONS_PREFIX`, which never matches — the supersession deposit
/// wrongly landed `no_ingest_host` instead of being applied by the fixed
/// rules.
#[test]
fn wi_d_supersession_deposit_with_no_host_is_not_gated() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/supersessions/wi-d-super.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents/supersessions"))
                .unwrap();
            std::fs::write(vault.join(rel), "# Supersession\n\nSupersedes the old note.\n")
                .unwrap();
            // (r2 disposition 2) `is_supersession_deposit` relativizes the
            // worker's ABSOLUTE path via the vault root in the config.json
            // BESIDE the connection's own brain.db (`librarian/mod.rs:190-207`:
            // `brain_paths_for(db.parent()).config_path` ->
            // `VaultConfig::vault_root`). Without this file the absolute-only
            // walk never matches `SUPERSESSIONS_PREFIX` and the test stays RED
            // even with correct production code.
            let vault_canon = vault.canonicalize().unwrap();
            std::fs::write(
                tmp.path().join("config.json"),
                format!("{{\"vault_path\": \"{}\"}}", vault_canon.display()),
            )
            .unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            let (tx, rx) = sync_channel::<PipelineJob>(8);
            let heartbeat = Arc::new(Heartbeat::new());
            let pending = Arc::new(AtomicUsize::new(0));
            let (status_tx, _status_rx) = mpsc::channel();
            let worker = PipelineWorker::new_with_vault(
                db_path.clone(),
                rx,
                pending,
                Some(vault.clone()),
                status_tx,
                heartbeat,
            );
            tx.send(PipelineJob::ingest_counted(
                // (r3 nit) send the CANONICALIZED vault spelling: the worker
                // receives this path as-is, while `source_path_candidates`
                // strips a CANONICALIZED root (`librarian/mod.rs:208-210`).
                // On hosts where the temp dir sits under a symlink (macOS
                // /var -> /private/var, symlinked $TMPDIR) the uncanonicalized
                // prefix strip fails and the test goes RED regardless of the
                // production code. (Test (g) covers the genuinely-differing
                // symlink spellings; this is about env-independent determinism.)
                vault_canon.join(rel).to_string_lossy().into_owned(),
            ))
                .unwrap();
            drop(tx);
            let join = std::thread::spawn(move || worker.run());
            join.join().unwrap();

            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_ne!(
                state, "no_ingest_host",
                "RED (r1 M4): a supersession deposit needs no generation host and must NOT be gated to no_ingest_host (got {state}, {error:?})"
            );
        },
    );
}
```

- [ ] **Step 2: (GATED — CARGO HOLD) Run to verify failure.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_d_ -- --nocapture
```

Expected: test (a) FAILS — the row lands `failed` with an untyped "LLM provider not configured" error (today's behavior). Test (e) FAILS too — the supersession deposit lands `no_ingest_host` (r1 M4's bug).

- [ ] **Step 3: Add the helper.** In `wisdom_deposit.rs`, after `mark_watcher_lane_synthesis_failed` (`:793`):

```rust
/// WI-D (#483, owner ruling a): the no-host route for the WATCHER worker —
/// the same non-outcome the kick's `host_unavailable_exit` produces. Through
/// the SAME D5.1 guard (admits `pending`/`queued_watcher`/`no_ingest_host`),
/// so a terminal or `chunked` row is never touched. NULL error, matching the
/// kick's unconfigured-provider cause (#362). Returns rows updated (0 or 1).
pub(crate) fn mark_watcher_lane_no_ingest_host(
    conn: &rusqlite::Connection,
    vault_root: &std::path::Path,
    doc_path: &str,
) -> Result<usize> {
    flip_queued_watcher_row(conn, vault_root, doc_path, None, |_| Ok("no_ingest_host"))
}
```

- [ ] **Step 4: Insert the gate in the worker.** In `pipeline/mod.rs`, inside the `catch_unwind` closure, AFTER the `#480` `embed_recovery` guard block (`:371-387`) and BEFORE the `match crate::librarian::generate_summary(...)` (`:388`):

```rust
                                // WI-D (#483, owner ruling a): harmonize with
                                // the kick lane's config gate — with no
                                // usable generation host the watcher attempt
                                // is a NON-outcome: row → `no_ingest_host`
                                // (non-terminal), no synthesis attempt.
                                // Supersession lane files need no generation
                                // host (same exemption the kick applies).
                                // r1 M4: check the supersession exemption
                                // through librarian::is_supersession_deposit,
                                // which STRIPS the configured root before the
                                // prefix check — the worker's `path` is
                                // absolute and a raw starts_with against the
                                // vault-relative SUPERSESSIONS_PREFIX never
                                // matches. `conn` is alive here and the helper
                                // takes it (`is_supersession_deposit(conn,
                                // source_path)`).
                                if !crate::librarian::is_supersession_deposit(&conn, &path)
                                    && !matches!(
                                        crate::librarian::llm_generation_configured(),
                                        crate::librarian::LlmGenerationReadiness::Usable
                                    )
                                {
                                    if let Some(root) = worker_vault_root.as_deref() {
                                        if let Err(ledger_err) = crate::wisdom_deposit::mark_watcher_lane_no_ingest_host(&conn, root, &path) {
                                            eprintln!("[pipeline] kick ledger write failed: {ledger_err:#}");
                                        }
                                    }
                                    return;
                                }
```

Note `path` here is the worker's document path (the virtual-absolute form); `is_supersession_deposit` (`librarian/mod.rs:219-222`) is already `fn`-visible in-crate via `crate::librarian::` — if it is private to `librarian`, widen it to `pub(crate)` in this task (one-line visibility change). The #480 guard above is untouched.

**Scope (r1 m4):** this gate applies to the WATCHER's attempt on DEPOSIT lanes — the ledger mark only matches deposit `queued_watcher` rows, and supersession files are exempt above. ORDINARY (non-deposit) notes with no host also skip synthesis now, WITHOUT an errors.log line (today's librarian error path writes `errors.log`). This is the intended behavior: silent skip for ordinary notes, `no_ingest_host` ledger row for deposit lanes. The §7.3.8 amendment line and the test updates below cover the deposit-lane behavior only.

- [ ] **Step 5: Update the two §7.3.8-pinned tests** (names found in Task 0 Step 2) to expect `no_ingest_host` for the no-host case, and add the §7.3.8/D2-table amendment line to the #477 spec at the untyped-Err row (anchor `:370` on r7): "Amendment (WI-D, #483, owner ruling a): no-host routes to `no_ingest_host` in BOTH lanes; genuinely untyped provider errors during a configured attempt still land `failed`."

- [ ] **Step 6: (GATED — CARGO HOLD) Run the WI tests + the watcher/worker regression set.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_d_ -- --nocapture
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils ledger442_ -- --nocapture
```

Expected: the `wi_d_*` tests PASS; ALL `ledger442_*` stay GREEN.

- [ ] **Step 7: Commit.**

```bash
# r1 m1: ONLY the files this task's steps modified — no bare `git add specs/`.
git add src-tauri/src/pipeline/mod.rs src-tauri/src/wisdom_deposit.rs src-tauri/src/librarian/mod.rs specs/2026-12-08-synthesis-ledger-honesty/spec.md
git commit -m "feat(pipeline): watcher worker gains the kick lane's config gate (#483)"
```

---

### Task 5: WI-E (#484) — ingest-leg errors advance `queued_watcher`

**Files:**
- Modify: `src-tauri/src/pipeline/mod.rs:448-460` (ingest `Err` arm) and `:465-468` (panic arm)
- Modify (comment-only, conditional): `src-tauri/src/mcp_server.rs:332` description + the V35 schema comment in `src-tauri/src/db/connection.rs` (~`:824`) IF they say "synthesis" only
- Test: `src-tauri/src/pipeline/mod.rs` `mod watchdog_integration_tests`

**Interfaces:**
- Consumes: `crate::wisdom_deposit::mark_watcher_lane_synthesis_failed(conn, vault_root, doc_path, reason)` (`wisdom_deposit.rs:786`) — reused unchanged; its D5.1 guard admits `queued_watcher` rows.
- Produces: worker behavior — an ingest `Err` best-effort marks the row terminal `failed` with an honest `ingest_failed:` reason; a PANIC in either leg marks it `failed` with the neutral `worker_panic:` reason (r1 m3 — the arm cannot tell which leg panicked); a ledger-write failure during either mark is journaled and never crashes the worker. Plus a `cfg(test)`-only panic-injection seam (`pipeline::test_only`, r1 M6).

- [ ] **Step 1: Write the failing tests.** Stimulus (r1 m2): a MISSING FILE — the job's document path is deleted before the worker runs, so `ingest_file`'s read fails with NotFound → the ingest `Err` arm, deterministically for EVERY user including root. (The old plan's `chmod 000` stimulus silently fails when tests run as root, as in many CI containers — we do not use it and do not need an euid skip.) Injection for the panic arm (r1 M6): no panic-on-ingest hook exists in the worker (verified — the only hook is the post-drain confirmations hook), so this task adds a `cfg(test)`-only injection seam (Step 3c). Injection for the ledger-write-failure path: a BEFORE-UPDATE ABORT trigger on `deposit_kick_state` makes the mark's write fail (same seam as the `wi_c` tests in `wisdom_deposit.rs`).

```rust
// ── WI-E (#484): ingest-leg errors advance queued_watcher ──────────────

/// Shared body: brain + vault + `queued_watcher` row for `rel`, one ingest
/// job through a real worker with vault_root set. `deny_ledger_writes`
/// arms an ABORT trigger on the kick ledger (tests the journaled
/// double-failure path).
fn wie_run_ingest_failing_job(db_path: &Path, vault: &Path, rel: &str, deny_ledger_writes: bool) {
    if deny_ledger_writes {
        let conn = rusqlite::Connection::open(db_path).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER wie_abort_kick_update
             BEFORE UPDATE ON deposit_kick_state
             FOR EACH ROW BEGIN SELECT RAISE(ABORT, 'wi-e injected ledger failure'); END;",
        )
        .unwrap();
    }
    let (tx, rx) = sync_channel::<PipelineJob>(8);
    let heartbeat = Arc::new(Heartbeat::new());
    let pending = Arc::new(AtomicUsize::new(0));
    let (status_tx, _status_rx) = mpsc::channel();
    let worker = PipelineWorker::new_with_vault(
        db_path.to_path_buf(),
        rx,
        pending,
        Some(vault.to_path_buf()),
        status_tx,
        heartbeat,
    );
    tx.send(PipelineJob::ingest_counted(vault.join(rel).to_string_lossy().into_owned()))
        .unwrap();
    drop(tx);
    let join = std::thread::spawn(move || worker.run());
    join.join().unwrap();
}

/// (a, r1 m2) Ingest `Err` → the row lands terminal `failed` with an
/// `ingest_failed:` reason. Stimulus: the document file is DELETED before
/// the worker runs (missing-file stimulus — works for every user including
/// root; r1 m2). RED (pre-WI-E): the arm only journals; the row stays
/// `queued_watcher` forever.
#[test]
fn wi_e_ingest_err_lands_failed_with_ingest_reason() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-e-err.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            let file = vault.join(rel);
            std::fs::write(&file, "The exporter ships.\n").unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            // The ingest stimulus (r1 m2): the file is DELETED before the
            // worker runs — ingest_file's read fails NotFound → Err arm.
            std::fs::remove_file(&file).unwrap();

            wie_run_ingest_failing_job(&db_path, &vault, rel, false);

            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(state, "failed", "RED (WI-E): the row must not hang in queued_watcher");
            assert!(
                error.as_deref().unwrap_or_default().starts_with("ingest_failed:"),
                "the reason must be honest, got: {error:?}"
            );
        },
    );
}

/// (b, r1 M6 written in full) A panic OR an error on a DIRECTORY stimulus →
/// terminal `failed`. The deposit file is replaced by a DIRECTORY:
/// `ingest_file`'s read errors (Err arm) on most platforms; where the
/// platform's read panics instead, this exercises the panic arm. Both arms
/// must land `failed` with an honest reason and leave the worker alive.
#[test]
fn wi_e_panic_or_err_on_directory_stimulus_lands_failed() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-e-dir.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            let file = vault.join(rel);
            std::fs::write(&file, "The exporter ships.\n").unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            // The stimulus: the file becomes a DIRECTORY.
            std::fs::remove_file(&file).unwrap();
            std::fs::create_dir_all(&file).unwrap();

            wie_run_ingest_failing_job(&db_path, &vault, rel, false);

            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(state, "failed", "the row must not hang in queued_watcher");
            let msg = error.as_deref().unwrap_or_default();
            assert!(
                msg.starts_with("ingest_failed:") || msg.starts_with("worker_panic:"),
                "either leg's failure must be recorded honestly, got: {error:?}"
            );
        },
    );
}

/// (c, r1 M6 written in full) A panic in the INGEST LEG → the panic arm
/// fires: the row lands terminal `failed` with a neutral `worker_panic:`
/// reason (r1 m3 — the arm cannot tell which leg panicked, so the reason
/// must not claim `ingest_failed:`), the worker does NOT die, and the job
/// queue drains. Stimulus: a `cfg(test)`-only injection seam (no
/// panic-on-ingest hook exists in the worker — verified); assertions are
/// OBSERVABLE STATE only, never stderr.
#[test]
fn wi_e_ingest_leg_panic_lands_failed_with_worker_panic_reason() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-e-panic.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            std::fs::write(vault.join(rel), "The exporter ships.\n").unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            // Arm the cfg(test) injection seam for THIS path (Step 3c).
            crate::pipeline::test_only::arm_ingest_panic(
                vault.join(rel).to_string_lossy().as_ref(),
            );

            let (tx, rx) = sync_channel::<PipelineJob>(8);
            let heartbeat = Arc::new(Heartbeat::new());
            let pending = Arc::new(AtomicUsize::new(0)); // (r2 disposition 3) seed 0:
            // `ingest_counted` makes the worker `fetch_add(1)` BEFORE the leg
            // and decrement after (`pipeline/mod.rs:319-321`), so a seed of 1
            // ends at 1 and the drained assert would fail regardless of the
            // panic arm. The existing harness seeds 0 (e.g. `:1287`).
            let (status_tx, _status_rx) = mpsc::channel();
            let worker = PipelineWorker::new_with_vault(
                db_path.clone(),
                rx,
                pending.clone(),
                Some(vault.clone()),
                status_tx,
                heartbeat,
            );
            tx.send(PipelineJob::ingest_counted(vault.join(rel).to_string_lossy().into_owned()))
                .unwrap();
            drop(tx);
            let join = std::thread::spawn(move || worker.run());
            // Observable 1: the worker thread survives the panic.
            join.join().unwrap();
            // Observable 2: the queue drained (pending count returned to 0).
            assert_eq!(
                pending.load(std::sync::atomic::Ordering::SeqCst),
                0,
                "the worker must drain the queue after the panic"
            );
            // Observable 3: the row left queued_watcher via the panic arm.
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                state, "failed",
                "RED (r1 M6): the panic arm must advance the row, got {state}"
            );
            assert!(
                error
                    .as_deref()
                    .unwrap_or_default()
                    .starts_with("worker_panic:"),
                "RED (r1 m3): the panic arm's reason must be neutral worker_panic:, got {error:?}"
            );
        },
    );
}

/// (c′, r1 M6 written in full) The ledger write fails during the mark → the
/// error is journaled, the worker does NOT crash, and the row honestly stays
/// `queued_watcher` (the mark never landed — nothing may claim otherwise).
#[test]
fn wi_e_ledger_write_failure_is_journaled_not_fatal() {
    let brain_tmp = tempfile::TempDir::new().unwrap();
    let brain = brain_tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let tmp = tempfile::TempDir::new().unwrap();
            let vault = tmp.path().join("vault");
            let rel = "immutable-source-files/agents/wi-e-ledger-fail.md";
            std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
            let file = vault.join(rel);
            std::fs::write(&file, "The exporter ships.\n").unwrap();
            let db_path = tmp.path().join("brain.db");
            crate::db::connection::open_app_db(&db_path, None).unwrap();
            {
                let conn = rusqlite::Connection::open(&db_path).unwrap();
                crate::wisdom_deposit::set_kick_state(&conn, rel, "queued_watcher", None).unwrap();
            }
            std::fs::remove_file(&file).unwrap();

            wie_run_ingest_failing_job(&db_path, &vault, rel, true);

            let conn = rusqlite::Connection::open(&db_path).unwrap();
            let (state, _): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                state, "queued_watcher",
                "the mark's write failed: the row must honestly remain queued_watcher, not pretend failed"
            );
        },
    );
}

/// (d) The existing synthesis-error rows' behavior is unchanged — covered by
/// the pre-existing pins: `ledger442_watcher_outcome_writes_reach_pending_
/// queued_and_no_ingest_host` (failed-reason flip) and
/// `kick_records_failed_when_synthesis_output_is_not_json`. No new test; the
/// Task 6 battery must show them green.
```

(The old "test (b)'s body must be written out fully at implementation time … no design decisions remain" note is GONE — r1 M6: every body above is written in full, real code. The claim "no design decisions remain" was false — the panic stimulus required the new `cfg(test)` seam designed in Step 3c.)

- [ ] **Step 2: (GATED — CARGO HOLD) Run to verify failure.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_e_ -- --nocapture
```

Expected: tests (a) and (b) FAIL — the row stays `queued_watcher` (RED). Test (c) FAILS too — the panic arm does not mark the row yet.

- [ ] **Step 3: Add the mark to the ingest `Err` arm.** In `pipeline/mod.rs:448-460`, after `write_error_log(vault_root.as_deref(), &msg);`:

```rust
                                // WI-E (#484, owner ruling a): an ingest-leg
                                // error must advance `queued_watcher` — the
                                // description promises it is transient. Same
                                // best-effort marker the synthesis side uses,
                                // with an honest reason. Refusals returned
                                // above and never reach this arm.
                                if let Some(root) = worker_vault_root.as_deref() {
                                    let reason = format!("ingest_failed: {e:#}");
                                    if let Err(ledger_err) = crate::wisdom_deposit::mark_watcher_lane_synthesis_failed(&conn, root, &path, &reason) {
                                        eprintln!("[pipeline] kick ledger write failed: {ledger_err:#}");
                                    }
                                }
```

- [ ] **Step 4: Add the mark to the panic arm.** In `pipeline/mod.rs:465-468`, after the existing `eprintln!`:

```rust
            if let Err(e) = result {
                let msg = format!("panic processing {}: {:?}", job_path, e);
                eprintln!("[pipeline] {}", msg);
                // WI-E (#484): a panic here must also advance
                // `queued_watcher` (best-effort). r1 m3: this arm catches a
                // panic in EITHER leg (ingest or synthesis), so the reason
                // prefix is the neutral `worker_panic:` — never
                // `ingest_failed:`, which would name the wrong cause.
                if let Some(root) = worker_vault_root.as_deref() {
                    let reason = format!("worker_panic: {msg}");
                    if let Err(ledger_err) = crate::wisdom_deposit::mark_watcher_lane_synthesis_failed(&conn, root, &job_path, &reason) {
                        eprintln!("[pipeline] kick ledger write failed: {ledger_err:#}");
                    }
                }
            }
```

(`worker_vault_root` and `conn` are both alive at this point in `run_inner`; `job_path` is the worker's document path — the key form the flip matches.)

- [ ] **Step 4c: Add the `cfg(test)` panic-injection seam (r1 M6).** No panic-on-ingest hook exists in the worker (verified: the only hook is the post-drain confirmations hook, `pipeline/mod.rs:255-289`). Add a `cfg(test)`-only seam in `pipeline/mod.rs` — compiled out in production, so the production binary carries zero of it:

```rust
/// WI-E (c) test seam (cfg(test)-only): when armed for a path, the next
/// ingest leg that processes that path panics before ingest, exercising the
/// worker's panic arm deterministically. Production never compiles this.
#[cfg(test)]
pub(crate) mod test_only {
    use std::sync::Mutex;

    static INJECT_INGEST_PANIC: Mutex<Option<String>> = Mutex::new(None);

    /// Arm the seam: the ingest leg panics when it processes `path`.
    pub(crate) fn arm_ingest_panic(path: &str) {
        *INJECT_INGEST_PANIC.lock().unwrap() = Some(path.to_string());
    }

    /// (worker-internal) True when the ingest leg must panic for `path`.
    pub(crate) fn take_injected_ingest_panic(path: &str) -> bool {
        INJECT_INGEST_PANIC.lock().unwrap().as_deref() == Some(path)
    }
}
```

And inside the worker's `catch_unwind` ingest closure, BEFORE the ingest call (in the same scope where `path` is the job's document path):

```rust
                                // WI-E (c) test seam (cfg(test)-only).
                                #[cfg(test)]
                                if crate::pipeline::test_only::take_injected_ingest_panic(&path) {
                                    panic!("injected ingest-leg panic (WI-E test seam)");
                                }
```

- [ ] **Step 5: Verify the wording covers ingest errors.** Read `mcp_server.rs:332` and the V35 schema comment in `db/connection.rs` (~`:820-827`). If either says "synthesis error" only, widen to "ingest or synthesis error" (comment-only change; update the D9 text-source pin accordingly). The current `mcp_server.rs` description says "advances it to ingested on successful synthesis, skipped for a skip..." — widen to "...advances it to ingested on successful synthesis, failed on an ingest or synthesis error, skipped for a skip...".

- [ ] **Step 6: (GATED — CARGO HOLD) Run the WI tests + the worker regression set.**

```bash
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils wi_e_ -- --nocapture
CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils -- watchdog_integration_tests
```

Expected: the `wi_e_*` tests PASS; the pre-existing worker tests stay GREEN.

- [ ] **Step 7: Commit.**

```bash
# r1 m1: ONLY the files this task's steps modified — no bare `git add specs/`.
git add src-tauri/src/pipeline/mod.rs src-tauri/src/mcp_server.rs src-tauri/src/db/connection.rs specs/2026-12-08-synthesis-ledger-honesty/spec.md
git commit -m "feat(pipeline): ingest-leg errors advance queued_watcher to failed (#484)"
```

---

### Task 6: Gate battery (fully GATED on the cargo hold + rebase)

**Files:**
- Modify: none (verification + LEDGER.md rows)

**Interfaces:**
- Consumes: all five WI commits.
- Produces: the §4 gate battery results, recorded in LEDGER.md.

- [ ] **Step 1: Verify the hold lifted.** PR #495 merged to main AND this branch rebased onto it (`git log --oneline -3` shows the rebase). Announce on the `heavy-build.owner` coordination card. Check `/mnt/kv-work` free space ≥ 30720 MiB.

- [ ] **Step 2: Run the full battery, serial, shared cache:**

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
cargo --manifest-path src-tauri/Cargo.toml check
cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils,mcp-server
cargo --manifest-path src-tauri/Cargo.toml test --tests --features test-utils,mcp-server
```

Plus the frontend suite and CodeQL per the repo's §4 gate definitions. NEVER `cargo clean`; NEVER delete the shared `CARGO_TARGET_DIR`. If disk runs tight, prune ONLY top-level hashed test executables in `$CARGO_TARGET_DIR/debug/deps/` (files matching `[[a-f0-9]-]*<crate>-<hash>` executables), then re-run the affected suite.

- [ ] **Step 3: Read the real output.** Every suite's exit code must be 0. Record suite names, test counts, and durations in LEDGER.md's rungs log. Never claim a pass without reading the output.

- [ ] **Step 4: Executable prune after the battery-bearing close, per the standing rule** — top-level hashed test executables only, as above.

- [ ] **Step 5: Final spec/plan/ledger consistency sweep.** `git status --short` — only expected artifacts. Grep the spec for superseded claims (the pre-WI no-host row, the silent pre-seed window). Confirm every WI's errata/amendment line landed in the #477 spec.

- [ ] **Step 5b: Ready-time cleanup + receipt fold (CodeRabbit 4916473176; AGENTS.md §Lifecycle, owner ruling 2026-12-12 PR #492).** BEFORE merge, in a ready-time cleanup commit: (i) fold `plan.md`'s and `LEDGER.md`'s durable receipts — review verdicts, dispositions, waivers — into the spec's Errata; (ii) REMOVE both scaffolding files from the tree (a cleanup PR that only deletes scaffolding is never needed). The rung artifacts were already archived in-repo under `specs/2026-12-12-ledger-honesty-waveA/reviews/` (commit `65539347`); anything further archives there post-merge per the rule. A cleanup PR that only deletes scaffolding is never needed — this step IS the cleanup.

- [ ] **Step 6: Close-of-lane status moves (r1 m6, per AGENTS.md §Lifecycle).** The spec's status line (`specs/2026-12-12-ledger-honesty-waveA/spec.md:3`, currently `PRE-DRAFT (2026-12-12)`) MUST move with the lane's real state — flip it at each milestone, citing the event:
  - At PR open: `PRE-DRAFT` → `Draft` (the plan and spec are complete and reviewed; the PR exists).
  - After the review ladder converges: → `Reviewed` (cite the review rungs in LEDGER.md).
  - At merge: → `Implemented` (cite the merge SHA).
- [ ] **Step 7: docs/ROADMAP.md done-mark (r1 m6, PRE-MERGE per repo rule).** Mark the lane's entry done in `docs/ROADMAP.md` (the entry covering #479/#481/#482/#483/#484) in a **pre-merge commit of THIS PR**, dated with the expected merge day — the done mark is written "only in a pull request that works on the step — a pre-merge commit in the completing PR," and NEVER in the post-merge follow-through commit on `main`, which "touches the spec folder only" (`docs/ROADMAP.md` "Done mark" rules; AGENTS.md §Lifecycle). Do NOT schedule the roadmap update as a separate status-only PR (`docs/ROADMAP.md` prohibits that too). The post-merge follow-through commit is the spec status line flip only (`Reviewed` → `Implemented`, citing the merge SHA).

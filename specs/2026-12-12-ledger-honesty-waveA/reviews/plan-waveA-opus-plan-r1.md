# Review: Ledger-honesty Wave A implementation plan (`waveA-plan-review.md`)

I checked the plan against the code on `b46757e6`. All the anchors it lists resolve to the right places: `wisdom_deposit.rs:298/324/361/786/901/1034/1057/1275`, `synthesis.rs:1103/1415/1483/1645/2049`, `pipeline/mod.rs:275/329/388/1396`, and `connection.rs:828`. These helpers exist where the plan says they do: `ledger_row`, `write_deposit`, `LEDGER_BODY`, `wisdom_ctx`, `with_brain`, `WatcherLegCompleter`, `mk_add_fact`, `areas_vocab` and `open_app_db`. The problems are in what the plan changes, not in where it points.

## BLOCKER

**B1. WI-A adds its table inside a migration that existing databases have already run (plan L250–258).**
- **What the code does:** `deposit_kick_state` is created at `connection.rs:828` inside the V25 migration block, which records version 25 at `:837-840`. The latest migration is V36, and several tests pin that (for example `connection.rs:4275`, `:8861`, `:8989`).
- **What the plan says:** it calls this "the fresh-brain base DDL" and says to add the new table "to the same … batch". It even allows "if `CREATE TABLE IF NOT EXISTS` in the base batch suffices, use only that".
- **Failure:** any brain already past V25 (every real user) never gets `deposit_pending_watcher_outcome`.
  - Every no-match flip then fails on the staging `INSERT`, so each watcher synthesis prints "kick ledger write failed".
  - Worse, `apply_staged_watcher_outcome` errors inside the `audit_and_seed_kick` transaction. That fails the transaction, and the caller then deletes the deposit file. **Every deposit fails.**
- The new tests still pass, because `with_brain` builds a fresh database. So the tests hide the bug.
- **Fix:**
  - Add a new V37 migration with its own body and version stamp, following the V35/V36 pattern.
  - Update the tests that pin "V36 is the tail".
  - Add an upgrade test: open a database stamped V36 and assert the new table exists.

**B2. WI-A's staging table has no real limit and fills with records that are never used (plan L350–363, L280–296).**
- **What the code does:** `flip_queued_watcher_row` (`wisdom_deposit.rs:909-935`) finds "no match" in several common cases:
  - (i) any vault file that is not a deposit. The worker calls the `mark_*` helpers for every ingest whenever `worker_vault_root` is set (`pipeline/mod.rs:395`, `:422`).
  - (ii) deposits whose row is already final (`ingested`/`skipped`/`failed`) or `chunked`. The `SELECT` deliberately leaves these out.
  - (iii) the case where there are no in-flight rows at all.
- **What the plan does:** it stages a row in every one of these cases.
- **Why nothing cleans them up:**
  - Rows are only removed when a deposit is seeded for the same path.
  - But deposits can't be written twice: `host_unavailable_exit`'s doc says an existing path is refused as `deposit_exists`. So for almost every row that day never comes.
  - The spec's design point 4 asks for "a reaper (or seed of a NEWER deposit)". The plan has no reaper.
- **WI-D and WI-E make it worse:** with no generation host, every vault file goes through `mark_watcher_lane_no_ingest_host`, and every ingest error goes through the failure marker. Each of those adds a staging row.
- The plan says the five items are independent (L7); they are not.
- **Fix:**
  - Stage only when no `deposit_kick_state` row exists for *any* form of the document key.
  - Stage only when the path is in a deposit lane (under `immutable-source-files/agents/`, relative to the configured root).
  - Add a time-based reaper, for example on open.
  - Add a test that an ordinary note produces no staging row.

## MAJOR

**M1. An applied outcome does not stop the second kick (plan L366–376; spec §3.1 test (a)).**
- After `audit_and_seed_kick` returns, the callers still run `spawn_kick_if(usable, …)` (`wisdom_deposit.rs:1682`, `:1998`).
- The kick's success write is a plain `set_kick_state` with no guard (`:1231`), so it overwrites the applied `failed` or `ingested`.
- Result: the synthesis runs again, which is exactly the "fresh kick" #479 describes.
- The plan's test (a) only calls the helpers, so it never sees this.
- **Fix:** `apply_staged_watcher_outcome` should return whether it applied anything; `audit_and_seed_kick` passes that up; the dispatcher skips `spawn_kick_if` when the row is already final. Add a test through `dispatch_wisdom_deposit_awaiting_kick`.

**M2. Staging and applying use different key spellings (plan L301 vs L350–363).**
- Staging uses `want = virtual_path_key(doc_path)`, the worker's absolute spelling.
- Applying uses `virtual_path_key_at_root(vault, kick_rel)`.
- The code itself warns about this: the doc at `wisdom_deposit.rs:780-784` says the two differ under a symlinked configured root, and "a canonical-only match would silently never fire".
- The tests canonicalize the root first, so they pass and hide the mismatch.
- **Fix:** on apply, build every key form with `deposit_doc_key_forms(deposit_root_forms(vault), kick_rel)` and use `WHERE path IN (...)`. Add a test with a symlinked vault.

**M3. The `audit_and_seed_kick` edit does not compile (plan L373, L376).**
- `ctx.with_rw` requires a closure that is `Send + 'static` (`tool_dispatch.rs:1010-1013`).
- `vault: &Path` is a borrowed reference, so capturing it in the `move` closure fails.
- The plan's note "`vault` is already a parameter" is therefore misleading.
- **Fix:** clone it before the closure (`let vault_owned = vault.to_path_buf();`) and decide whether an apply error should be best-effort (just logged) or abort the deposit. Right now `?` aborts the deposit.

**M4. WI-D's supersession exemption never matches (plan L1005).**
- In the worker, `path` is the absolute document path, while `SUPERSESSIONS_PREFIX` is relative to the vault (`wisdom_deposit.rs:23`).
- The kick checks the prefix against `rel_path` (`:1174`), and the librarian strips the root first (`librarian/mod.rs:210-222`).
- Result: with no host configured, supersession deposits processed by the watcher go to `no_ingest_host` instead of being applied by the fixed rules.
- **Fix:** strip `worker_vault_root` (the canonical form) before the prefix check, or reuse `librarian::is_supersession_deposit`. Add a test for a supersession file with no host.

**M5. WI-B's split covers only one of the two unknown-target branches (plan L630–651).**
- Only the branch for hub targets or proposals that carry `area` goes through `has_mode_eligible_item`.
- The other branch is unchanged: an unknown target that is not a hub and has no `area` still records "unknown existing_id … not a candidate entity" (`synthesis.rs:1150-1156`) as a failing drop.
- So a fact-only proposal in Summarize mode that has no `area` still fails the leg. That goes against ruling (a), which covers any unknown target in a designed empty.
- **Fix:** run the mode check before both branches. Add a test (a′) for the no-area case.

**M6. Several tests are empty and would pass with no assertions (plan L957–969, L1155–1163, L1167–1176, and `#[ignore]` (b) at L937–945).**
- Each body is only comments. An empty `#[test]` passes.
- The plan also claims "no design decisions remain".
- On top of that, WI-E (c) can't check stderr as written ("assert by behavior"), and WI-E (b) admits a directory input probably never reaches the panic arm. So spec test 3.5(b), which needs the panic arm covered, has no real test.
- **Fix:**
  - Write out the full bodies now.
  - Give (c) a way to inject a panic, for example a panic-on-ingest hook if the worker has one.
  - Check (c) through something you can observe, such as the row staying `queued_watcher` and the job queue draining.
  - Replace the `#[ignore]` on WI-D (b) with the actual config shape (grep `external_url` before writing the plan, not during implementation).

**M7. The build directory conflicts with the checked-in AGENTS.md (plan L16 and every cargo line; spec §2).**
- AGENTS.md requires exactly one build location, `<repo-root>/.cargo-shared-target/`, set by absolute path, with `df -h "$(dirname "$CARGO_TARGET_DIR")"` checked first.
- The plan uses `/mnt/kv-work/build/cargo/curated-thoughts` and cites AGENTS.md as its authority.
- If a newer standing rule exists, it isn't in this checkout. Per the authority chain, the plan can't override AGENTS.md.
- **Fix:** either cite the owner rule that replaces it and amend AGENTS.md in the same PR, or use the AGENTS.md path. Also, Task 0 runs `cd /mnt/kv-work/ct-wavea-spec` (L47), but this worktree is `/tmp/ct-wavea-seat`.

**M8. The WI-C test code calls a function that doesn't exist, and the instructions trail off mid-thought (plan L715/736/754, L763).**
- There is no `crate::db::connection::initialize_schema`.
- The note at L763 ends with "…and attach... no: `open_in_memory()` …".
- **Fix:** put `let conn = crate::db::connection::open_in_memory().unwrap();` (`connection.rs:3600`) in all three tests and delete the note.

## MINOR

- **m1 (L399, L657, L833, …):** `git add specs/` will also commit the untracked `LEDGER.md` and `plan.md`. That contradicts the plan's own rule (L22). Add only the named files.
- **m2 (L1122):** the `chmod 000` input doesn't work when tests run as root, as in many CI containers, so test (a) fails falsely. Skip it when running as root, or use a missing file or a different way to force the error.
- **m3 (L1222):** the panic arm also catches panics in the synthesis leg, so `ingest_failed: panic:` gives the wrong cause. Use a neutral reason such as `worker_panic:`.
- **m4 (WI-D, L998–1018):** the gate also covers every ordinary note. Today an ordinary note with no host is logged to `errors.log` through the librarian error path; after this change it is skipped silently. State that this is intended, or limit the gate to deposit lanes.
- **m5 (Task 0 Step 2, L55–58):** the grep looks in `pipeline/*.rs`, but the pinned no-host tests are probably in `wisdom_deposit.rs`. Widen the search.
- **m6:** the plan never moves the spec status from `PRE-DRAFT` to `Draft`/`Reviewed`, and has no `docs/ROADMAP.md` done-mark step. AGENTS.md requires both.
- **m7 (spec, not plan):** spec §8 says the WI-E arms are "both … in `wisdom_deposit.rs`". They are in `pipeline/mod.rs:448-468`; the plan has this right. Fix the spec while you're in it.
- **m8 (WI-A design note, L104):** at staging time the success check runs `any_document_clean` against the new key. This works, but it adds a documents query to every ordinary note's synthesis until B2 is fixed.

**Verdict: REQUEST CHANGES.** WI-A has two blockers (B1, B2) and three serious gaps (M1–M3). WI-B (M5) and WI-D (M4) each have a logic hole, and several tests are empty (M6). WI-C is sound once M8 is fixed, and WI-E is sound apart from M6 and m3.
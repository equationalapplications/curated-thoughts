# Plan — access-pair-carry (issue #459)

Status: Implemented (merged to main 2026-12-08 as PR #460, merge commit `adfe994e87160781b86902ec02eb1bf3a64f124a`).

- Lane: issue #459. Branch: `lane/459-fabricated-clear`. Base: `36c770f0` (release 3.35.0).
- Authority: [`spec.md`](spec.md) rev 5, status **reviewed-rev-5**
  (owner design approval 2026-12-08).
- Inventory: [`investigation.md`](investigation.md) S1-S9.
- Receipts: `LEDGER.md` in this folder. The implementer creates it at T0.

The plan adds no design. Each task cites its spec section. If a task and
the spec disagree, the spec wins. The implementer must STOP and ask on any
gap. Line cites resolve at `86abab45` (spec rev 4 head).

Task order: T0 (RED battery) → T1 (carry struct) → T2-T8 (fact sites, spec
§3.2/§3.3 order) → T9 (task emitters) → T10 (GREEN gates) → T11 (closeout).

## Wire-format invariants (spec §3.1-§3.3, binding on every task)

- I1. Every fact snapshot SELECT appends the four carry columns in this
  fixed order: `stale_after_raw, okf_extra, last_accessed_at, access_count`.
- I2. `from_row(r, first)` reads `first..first+3` in the I1 order.
- I3. The task payload does not change. `wiki_task_outbox_payload`
  (`commit.rs:1465-1508`) is untouched. No task payload carries an access key.
- I4. A fresh-id INSERT payload still carries `"last_accessed_at": null`
  and `"access_count": 0`. The INSERT SQL keeps its literal `NULL, 0`
  (for example `commit.rs:1954`, `commit.rs:2406`). Add no INSERT binds.
- I5. `wiki_fact_outbox_payload` keeps its parameter list. The
  `#[allow(clippy::too_many_arguments)]` at `commit.rs:1404` must stay.
  The stray allow at `commit.rs:1363` must stay too (spec §6).
- I6. RED tests use the distinct values `555` (`last_accessed_at`) and
  `7` (`access_count`). A swapped SELECT order then fails visibly (spec §5).

## T0 — Resource prelude and RED battery (spec §5, §8 ruling 3)

**Step 0.1 — Resource prelude.** Run this ONCE before the first cargo command:

```bash
pgrep -af cargo                       # must be empty, or queue behind the owner
# claim the ownership marker BEFORE the first cargo command:
printf 'CLAIMED 2026-12-08 CT lane #459 access-pair-carry (impl run)\n' \
  > ~/.hermes/resource-coordination/heavy-build.owner
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts   # absolute
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
df -h /mnt/kv-work                    # must show >= 30G free
```

- The shared seat may already hold a warm cache from a sibling lane.
  The implementer must preserve it. Never delete it without a stated
  reason (ruling 3). This lane's own first build on it is cold.
- The live `~/.brain/brain.db` stays closed. All tests use
  `open_in_memory()` or temp dirs (INTENT rule 13).
- On `Bus error` or `ENOSPC`, STOP and report (AGENTS.md). Do not delete caches.

CONTROLLER RULING (OPEN-QUESTION 1, adjudicated 2026-12-08): this lane
uses `/mnt/kv-work/build/cargo/curated-thoughts` for every cargo
invocation, as written in Step 0.1. The worktree already sits on
`/mnt/kv-work`, so the canonical location would land there too. The deciding reason is warm-cache reuse, extending ruling 3's venue
discipline (controller adjudication, not owner authority). The shared
seat on kv-work survives across lanes; the repo-root seat does not (the
2026-12-08 disk pass deleted it). This is a recorded divergence
from the AGENTS.md build-location line. The implementer must note the
divergence in `LEDGER.md` and the PR body.

**Step 0.2 — Write ALL tests before any production edit.** The tests use
only existing APIs, so the tests-only state compiles.

| Test | File (`mod tests` block) | Pins | Assertion |
|---|---|---|---|
| RED 1 | `src-tauri/src/db/areas_rename.rs:514` | S7 | Rename to `rename_payload_carries_stored_usage_fields`. Assert `555`, `7`. Rewrite the doc comment `:508-512` to the carry contract. |
| RED 2 | `src-tauri/src/db/drafts.rs` (`:159`) | S3 | Seed `555`/`7`. Call `fact_row_outbox_payload`. Assert `555`, `7`. |
| RED 3 | `src-tauri/src/db/restore_sync.rs` (`:848`) | S9 | Seed `555`/`7`. Run `sync` (`:466`; it calls `reassert_entries` at `:526`). Assert the entry payload carries `555`, `7`. |
| RED 4 | `src-tauri/src/db/bundle_apply.rs` (`:1278`) | S8 | Import a fact with `last_accessed_at = Some(555)`, `access_count = 7`. Assert the outbox payload carries `555`, `7`. |
| RED 5 | `src-tauri/src/db/commit.rs` (`mod tests`, `:3965`) | S4 | Seed `555`/`7`. Re-commit with the body unchanged. Assert the `Update` payload carries `555`, `7`. |
| RED 6 | `src-tauri/src/db/wisdom.rs` (`:603`) | S5 | Seed `555`/`7`. Run the synthesis `Update` (`update_wisdom`, `:362`). Assert `555`, `7`. |
| RED 7 | `src-tauri/src/db/commit.rs` (`mod tests`) | S2 + S3 | Seed `555`/`7`. Drive `supersede_with_new_row`. New row `Insert`: `null`, `0`. Old row `Update`: `555`, `7`. |
| GUARD A | `src-tauri/tests/kind_retag.rs:187` (exists, no edit) | S6 | `outbox_payload_carries_stored_usage_fields` stays green. |
| GUARD B | `src-tauri/src/db/commit.rs` (`mod tests`) | S1 | `commit_fact_add` payload: `"last_accessed_at": null`, `"access_count": 0`, both keys present. |
| GUARD C | `src-tauri/src/db/tasks.rs:439` and `:419` (exist) | task posture | Both stay green. |
| GUARD D | `src-tauri/src/db/tasks.rs` (`:374`) | I3 | Task payloads carry NO `last_accessed_at` key and NO `access_count` key. |
| GUARD E | `src-tauri/src/db/restore_sync.rs` (`:848`) | `:807` | `reassert_tasks` payload: v0.3 keys present, access keys absent. |

Cite notes (no design change):

- `tasks.rs:439` (`set_task_status`) pins `tasks.rs:205`. The `:419`
  sibling (`create_task`) pins the task fresh-INSERT posture at
  `tasks.rs:111-149`, not `:205`.
- `tasks.rs:306` (`archive_task`) has no named guard. GUARD D must
  therefore assert over the `create_task` `Insert`, the `set_task_status`
  `Update`, and the `archive_task` `Update` payloads.
- RED 7's `Insert` half passes on base by construction. Its `Update` half
  makes the test RED.

**Step 0.3 — Run the RED battery on the tests-only state.**

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1
```

- Expected: exactly RED 1-7 fail; every GUARD and every pre-existing test passes.
- Each RED failure must show the base value: `null` for `last_accessed_at`, `0` for `access_count`.
- Record each failing test name and its exact assertion message in `LEDGER.md`.
- If any other test fails, STOP and report. Do not start T1.

## T1 — Carry struct extension (spec §3.1)

File: `src-tauri/src/db/commit.rs`.

1. Add two private fields to `OkfV03Cols` (`:1369-1372`):
   `last_accessed_at: Option<i64>` and `access_count: i64`. Add no `Default` impl.
2. `absent_at_writer()` (`:1379`) keeps its name and `const fn`. It binds
   v0.3 `None` and access `{None, 0}`.
3. `from_row(r, first)` (`:1385`) reads four columns, `first..first+3`, in the I1 order.
4. Add `from_task_row(r, first)`. It reads the two v0.3 columns at
   `first`, `first+1`. It binds access `{None, 0}`.
5. Add `from_bundle_profile(last_accessed_at: Option<i64>, access_count: i64)`.
   It binds v0.3 `None` and the parsed pair.
6. Add getters `last_accessed_at()` and `access_count()`.
7. In `wiki_fact_outbox_payload`, replace the literals at `:1456-1457`
   with the two getters. Keep the key positions and the parameter list (I5).
8. Rewrite the struct doc comment (`:1364-1368`). It must state the four
   constructors and where each is legal (spec §3.1 table). The rewritten
   comment must not contain the literal `OkfV03Cols::` (audit rule, T10.3).

Verify: T1 compiles alone, but the suite fails until T2-T9 land. The
four-column `from_row` reads past the end of each unextended SELECT at run
time. Therefore T1 has no standalone test gate. T10 is its gate.

## T2-T8 — Fact sites (spec §3.2, §3.3)

Each SELECT change appends `last_accessed_at, access_count` after
`okf_extra` (I1). The implementer must re-count the index at each SELECT.

| Task | Site | File:lines | Change | `from_row` index | RED pin |
|---|---|---|---|---|---|
| T2 | S3 | `src-tauri/src/db/drafts.rs:44-49` | Append the pair to the SELECT. | 20 at `:71` (unchanged) | RED 2, RED 7 |
| T3 | S4 | `src-tauri/src/db/commit.rs:2101-2105` | Append the pair to the SELECT. | 14 at `:2128` (unchanged) | RED 5 |
| T4 | S5 | `src-tauri/src/db/wisdom.rs:418-421` | Append the pair to the SELECT. | 16 at `:448` (unchanged) | RED 6 |
| T5 | S6 | `src-tauri/src/db/kind_retag.rs:287-291` | Reorder (see below). | 24 → 22 at `:305` | GUARD A |
| T6 | S7 | `src-tauri/src/db/areas_rename.rs:242-246` | Append the pair to the SELECT. | 22 at `:263` (unchanged) | RED 1 |
| T7 | S8 | `src-tauri/src/db/bundle_apply.rs:535-536`, `:572` | Constructor switch (see below). | n/a | RED 4 |
| T8 | S9 | `src-tauri/src/db/restore_sync.rs:652-656` | Append the pair to the SELECT. | 25 at `:689` (unchanged) | RED 3 |

Every RED pin asserts `555` and `7`.

**T5 detail (S6).**

1. Move `last_accessed_at, access_count` from before `stale_after_raw`
   (`:291`) to after `okf_extra`.
2. Change `from_row(r, 24)` to `from_row(r, 22)` at `:305`.
3. Delete the override at `:337-339` (the comment and two assignments).
4. Change `let mut payload` (`:309`) to `let payload`. Clippy fails on `unused_mut` otherwise.
5. Rewrite the step-6 comment (`:279-284`) and the module doc sentence
   (`:9-12`, spec cites `:10-11`). Both must state that the shared carry
   struct carries the stored pair. The rewritten comments must not
   contain the literal `OkfV03Cols::` (audit rule, T10.3).
6. The rewritten docs must add no `crate::` path. The allow-list test at
   `kind_retag.rs:424-444` scans the module source above `#[cfg(test)]`.

**T7 detail (S8).** At `:535-536` and `:572`, replace
`absent_at_writer()` with
`from_bundle_profile(fact.last_accessed_at, fact.access_count)`. Keep the
#458 inline-at-both form. Update the comment at `:532-534` to name the
parsed pair. The bundle task import (`:657-658`, `:685`) keeps
`absent_at_writer()`. The local INSERT binds at `:529-530` stay (spec §6).
The rewritten comment at `:532-534` must not contain the literal
`OkfV03Cols::` (audit rule, T10.3).

**S1/S2 (spec §3.3).** `commit_fact_add` (`:1972-1973`, `:2031`),
`supersede_with_new_row` (`:2425-2426`), and `commit_task_add`
(`:2615-2616`, `:2646`) need no edit. GUARD B and RED 7 pin them.

Verify per task: none standalone. The mixed state does not pass the
suite until T9 lands. T10 runs the full gate once.

## T9 — Task emitters switch to `from_task_row` (spec §3.2, Q1 ruling)

| Site | File:line | Change |
|---|---|---|
| `set_task_status` | `src-tauri/src/db/tasks.rs:205` | `from_row(r, 14)` → `from_task_row(r, 14)` |
| `archive_task` | `src-tauri/src/db/tasks.rs:306` | `from_row(r, 17)` → `from_task_row(r, 17)` |
| `reassert_tasks` | `src-tauri/src/db/restore_sync.rs:807` | `from_row(r, 18)` → `from_task_row(r, 18)` |

The task SELECTs do not change. Pins: GUARD C (`tasks.rs:439`), GUARD D, GUARD E.

## T10 — GREEN gate battery (spec §5 gates 1-4)

Re-run `pgrep -af cargo` and `df -h /mnt/kv-work` before each command.

1. Clippy (CI runs it remotely; run it locally before push):

   ```bash
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
   ```

   Expected: zero warnings. #458 lost the allow at `commit.rs:1404` and failed this gate.
   The implementer must confirm that allow is still present (I5).
2. Serial suite:

   ```bash
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1
   ```

   Expected: zero failures. RED 1-7 now pass. Every GUARD still passes.
   Record the pass/fail counts in `LEDGER.md`.
3. Constructor audit: run `rg -n 'OkfV03Cols::' src-tauri/src`. Exclude
   every `#[cfg(test)] mod` block. Do not cut at the first `#[cfg(test)]`
   line. Two traps exist (spec §3.3):
   - `bundle_apply.rs:21` gates a helper; the test module starts at `:1277`.
   - `commit.rs` has two test modules: `mod tests` `:3964-10596` and
     `mod source_ref_grounded_tests` `:10604` to end of file.

   Expected survivors (production only), 26 total:

   | Constructor | Count | Sites |
   |---|---|---|
   | `absent_at_writer` | 14 | `commit.rs:1972,1973,2031,2425,2426,2615,2616,2646`; `tasks.rs:111,112,149`; `bundle_apply.rs:657,658,685` |
   | `from_bundle_profile` | 3 | `bundle_apply.rs:535,536,572` |
   | `from_row` | 6 | `drafts.rs:71`, `commit.rs:2128`, `wisdom.rs:448`, `kind_retag.rs:305`, `areas_rename.rs:263`, `restore_sync.rs:689` |
   | `from_task_row` | 3 | `tasks.rs:205`, `tasks.rs:306`, `restore_sync.rs:807` |

   Line numbers shift after edits; match each hit by site, not by line.
   A `from_bundle_profile` or `from_task_row` hit outside its row is a
   review-blocking defect. Record the survivor list in `LEDGER.md`.
4. Remote-only gate: "Outbox Postgres integration tests"
   (`.github/workflows/ci.yml:152`, `--lib outbox`). It needs a Postgres
   service. It is not part of the local chain. The implementer must cite
   its CI result in `LEDGER.md` after push.

Benchmark gates: none triggered (spec §5; G1-G3, G5 untouched).

Post-session sweep (AGENTS.md): run `du -sh` on the build dir.
Check for stray `target/` dirs. Confirm no `.cargo-shared-target/`
appeared in the worktree (build-location divergence, Step 0.1 ruling).
Release `heavy-build.owner`:

```bash
printf 'RELEASED 2026-12-08 CT lane #459 access-pair-carry — gates done\n' \
  > ~/.hermes/resource-coordination/heavy-build.owner
```

## T11 — Closeout (spec §4, §10)

1. `LEDGER.md` must hold:
   - the T0 RED receipts (test name plus exact failing assertion);
   - the T10 pass/fail counts;
   - the audit survivor list;
   - the remote CI result;
   - the build-location divergence note (Step 0.1 controller adjudication).
2. `plan.md` and `LEDGER.md` stay in-tree. Do NOT delete them. This is
   the owner-directed single-PR waiver (spec §4, §10 Errata).
3. Keep the spec status line `Reviewed` in this PR. The post-merge
   follow-through commit flips BOTH the spec and plan status lines to
   `Implemented` (the `63e69bb5` pattern; spec §4 and §10 Rev 5) and
   updates or strikes the LEDGER "PENDING OWNER SIGN-OFF" heading.
4. The PR body must add:
   - the waiver note (AGENTS.md lifecycle line waived for this PR only; owner msg 1579886211403616338);
   - **the build-location waiver (spec §10 Rev 5, controller adjudication; owner sign-off required before merge)**;
   - the delta-review verdict lines (round 1 APPROVE WITH MINORS $0.78/9t; round 2 REQUEST CHANGES $0.38/5t; round 3 REQUEST CHANGES $0.35/5t; round 4 APPROVE WITH MINORS $0.33/5t — CONVERGED), recorded in the PR body, not here;
   - the spec costs: authoring `$1.36` (`spec-author-out.json`), review r1 `$1.81` (`spec-review-r1-out.json`), both under `.superpowers/sdd/access-pair-carry/`.
5. The PR stays draft. The owner decides when to un-draft.
6. The owner decides when to merge.

## Files touched (spec §4; no other file changes)

`src-tauri/src/db/commit.rs`, `drafts.rs`, `wisdom.rs`, `kind_retag.rs`,
`areas_rename.rs`, `restore_sync.rs`, `bundle_apply.rs`, `tasks.rs`
(all under `src-tauri/src/db/`), plus `specs/2026-12-08-access-pair-carry/LEDGER.md`.
`src-tauri/tests/kind_retag.rs` is read-only (GUARD A).

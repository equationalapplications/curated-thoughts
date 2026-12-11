---
status: merged (PR #490, merge commit 7aae4f5, 2026-12-11)
date: 2026-12-10
lane: #474 + #487 burn-down bundle (owner-approved), kanban card t_dcdfffda, CT kanban 2
spec: specs/2026-12-10-474-487-ledger-payload/spec.md (Reviewed 2026-12-10)
---

# LEDGER — #474 + #487 burn-down lane

MERGED (2026-12-11): PR #490 landed as merge commit `7aae4f5` on `origin/main`
(merge-commit method per EA merge policy; owner executed the merge turn after
the unattended-approval gate held the write, thread msg 1580991448441167904).
Issues #474 + #487 auto-closed on merge; #451 stays OPEN (Related ref, D2 on
expo-llm-wiki#535). Post-merge closeout: spec Status → Implemented, this
ledger's status flipped, lane worktree + local branch removed, card
t_dcdfffda updated with the merge SHA.

What's in flight: implementation complete, awaiting merge (2026-12-11) — spec Reviewed + plan v1 signed off
(owner msg 1580590064440836228, 2026-12-10); implementation complete, CI
green on `b34cacca`, Opus code-r2 APPROVE WITH NITS (five doc folds landed).
Owner T4 pins: clean up the stale #474 comments
(wisdom_deposit.rs:378 region; check connection.rs comments only after
verifying kanban 1 is not touching connection.rs); keep the mod.rs edit to
the single module declaration.

> RECEIPT-TRAIL AUDIT NOTE (Opus code-r2 NIT): the dated sections below are
> NOT in chronological order — they are append-per-adjudication-round. True
> order: T1/T3/T4/T5 rung sections and CodeRabbit R1 (2026-12-10) PRECEDE
> the 2026-12-11 CodeRabbit R2/R3 + R3-fold sections that appear above them.
> Audit accordingly.

## Checklist

- [x] T-0: card context recorded on t_dcdfffda (audit + bundle proposal
      comment, 2026-12-10); owner approved bundle #474 + #487.
- [x] T-0.1: open-issue audit for the burn-down PR — 33 open issues checked;
      zero 0-PR stale closures verified (#297/#307/#390/#367 all genuinely
      open or kanban 1's turf); #488 + #324 parked by owner ruling.
- [x] T-0.2: anchors re-derived on origin/main `bde3618c` by direct read
      (wisdom_deposit.rs, pipeline/mod.rs, connection.rs, kind_retag.rs,
      tier_switch_clear.rs); worktree created
      `/mnt/kv-work/ct-worktrees/474-487-ledger-payload`, branch
      `lane/474-487-ledger-payload`.
- [x] S1: spec.md drafted (Draft).
- [x] S2: plan.md v0 drafted (contingent, marked as such).
- [x] S3: owner spec/plan sign-off (msg 1580590064440836228, 2026-12-10);
      spec Draft → Reviewed, plan v0 → v1-signed-off.
- [x] T1: RED baseline — the prior lane's pinning test
      `ledger442_race_typed_refusal_row_is_not_rewritten_at_host_exit`
      PASSES on origin/main `bde3618c` (chunked/NULL pinned as the known
      gap), which IS the dishonest-row repro; the flipped assertions
      contradict it by construction. End-to-end refusal is unreachable in
      the kick path (sole raise site force-gated, `force=false`), so the
      exit-helper seam is the sanctioned pin (per the prior lane's recorded
      deviation, kept).
- [x] T2: #474 implemented — `host_unavailable_exit` →
      `ingest_refusal: Option<&str>`, refusal arm writes `failed` + true
      text via the D5.3 guard; downcast site captures `format!("{e:#}")`;
      stale `#474` comments in wisdom_deposit.rs rewritten (owner pin 1).
- [x] T3: #487 implemented — new `src-tauri/src/db/entry_outbox_payload.rs`
      (shared 26-column SELECT const + `entry_row_outbox_payload`);
      kind_retag.rs + tier_switch_clear.rs rewired; helper-level parity
      test added; db/mod.rs edit is the single module declaration (owner
      pin). **Second spec-level deviation recorded:** the tags JSON parse
      stays in the CALLERS (helper takes parsed `tags: &[String]`) — the
      writers deliberately diverge (kind_retag `unwrap_or_default`,
      id-capped batch; tier_switch_clear fail-closed, tier-wide sweep, T4
      m3 fold). Behavior preserved byte-for-byte both sides.
- [x] T4: consumer sweep — deposit_kick_state readers (queries.rs DELETE,
      wisdom.rs status SELECTs, synthesis.rs read-backs, mcp_server.rs
      description) all treat `failed` as the pre-existing terminal state;
      no new consumer arm needed. Stale `#474` mentions cleaned:
      wisdom_deposit.rs ×3 (T2), connection.rs:799 base-DDL comment
      (comment-only edit; VERIFIED kanban 1 not touching connection.rs —
      PR #489 files are specs-only and connection.rs is not in their
      declared touched set), mcp_server.rs `wisdom_deposit_status`
      description rewritten (user-facing known-gap wording was now false)
      + its source-level pin test updated.
- [x] T5: gate suite under heavy-build.owner. Gate findings from run 1:
      fmt had 2 diffs in new code (fixed, clean); clippy caught 2
      `clippy::needless_borrow` (`&r` where `r` is already `&Row` — the
      extraction initially re-borrowed; fixed); the Q10 verb-module
      allow-list guard (`kind_retag.rs`
      `verb_modules_reference_no_provider_surface`) caught the new
      `crate::db::entry_outbox_payload` import — added to the allowed
      dependency set (it IS the shared payload provider, same family as
      `db::commit`; deliberate, recorded here per owner pin on
      non-blocking discoveries). CI-exact suite run 1: 2424 passed / 1
      failed (the Q10 guard itself). Frontend vitest run 1: exit 0.
      Run 2 (all gates after fixes) **ALL GREEN**: fmt clean; clippy
      src-tauri (all-targets, test-utils) OK; clippy tools (CI shape) OK;
      CI-exact suite **2906 passed / 0 failed** (SUITE_EXIT=0); frontend
      vitest **715 passed / 1 skipped, 106 files**. heavy-build.owner
      released after gates.
- [x] T6: PR **#490** opened `--draft` on `lane/474-487-ledger-payload`
      (`Closes #474, closes #487.` / `Related #451` in body; isDraft
      verified true on read-back). `gh pr ready` and `--merge` HELD for
      owner word. Post-gate cleanup: `cargo clean` on the worktree target
      (48.2 GiB freed; /mnt/kv-work back to 67G free, above the 30G floor).

## Working notes

- **Spec-level deviation from the #487 issue sketch:** the suggested
  `okf_type_override: Option<&str>` parameter is dropped; the helper reads
  `okf_type` from the row and both writers already guarantee
  column-payload parity by write order (kind_retag.rs:306-309 comment;
  tier_switch_clear NULLs the column before its push). Same invariant,
  smaller surface. Recorded here per the no-new-issues rule.
- Owner design pin: NO V36 migration — PR E already shipped the V35
  `'skipped'` widening; `failed` + true refusal text is terminal under the
  D5.3 guard, and the cadence is bounded because nothing re-kicks
  automatically (deposits are append-only; the only `pending` reset is the
  app's capture-time `register_app_kick` plain write on a newly captured
  file) — corrected per T1.5 rung 3 (OQ-4 part 2 interaction guards
  inherited).
- Boundary: zero edits to commit.rs / areas_rename.rs / okf_ddl.rs /
  proposals_api.rs / tools/src/harvest.rs; read-only imports from commit.rs.
- No cargo run yet → no heavy-build.owner claim yet; claim at T5 (and any
  full-suite run), coordinated with CT kanban 1.

## Tier-1.5 review ladder (post-T6, 2026-12-10 evening)

- Rung 1 — `pr-review` haiku-5-5 `--review-depth high`, cap $0.15 announced
  in-thread: **APPROVE WITH NITS**, $0.0094 / 3 turns. Receipt (vault):
  `records/runs/2026-12-10-ct-474-487-pr490/t15-r1-haiku-high.md`.
- F1 (MAJOR, latent): the usable-host path drops a typed refusal —
  `wisdom_deposit.rs` consumes `ingest_refusal` only at the
  host-unavailable exit, so a refused document on a usable-host path can
  proceed to summary generation and record `ingested`. Pre-existing (the
  old `ingest_refused` flag had the same gap) and unreachable today
  (`force=false`; the funnel does not refuse). **Adjudicated
  OUT-OF-SCOPE**: spec §2.1 + the owner design pin (Ruling B) cover the
  host-gate arm only; fixing the usable-host arm mid-lane would expand the
  PR's single purpose. Flagged to the owner at the merge ask; recorded
  here as a known gap, NOT filed as an issue.
- F2 (MINOR): helper-level test replaces the spec §3.1 end-to-end kick —
  deviation already recorded in the test doc comment + checklist; no
  further action.
- F3 confirmation item VERIFIED (rung-1 open question): `clear_table`
  (tier_switch_clear.rs:98-120) runs `update_okf_null` per chunk BEFORE
  the `push` callback re-SELECTs the rows, so the shared payload builder
  reads `okf_type` strictly after the NULL UPDATE — column/payload parity
  holds by write order, as the code comment claims.
- Rung 2 — `pr-review` sonnet-5-5 `--effort high --review-depth xhigh`, cap
  $0.50 announced in-thread: **APPROVE WITH NITS**, $0.3015 / 13 turns.
  Receipt (vault):
  `records/runs/2026-12-10-ct-474-487-pr490/t15-r2-sonnet-xhigh.md`.
- R2-M1 (same latent gap as F1, new in-scope angle): the rung-2 fix
  suggestion (handle the refusal before the host gate) is **REJECTED as
  scope expansion** — same OUT-OF-SCOPE adjudication as F1. The in-scope
  part is FOLDED: the `wisdom_deposit_status` tool description now says
  "**when no generation host is available**, a typed ingest refusal lands
  failed…" (it previously stated the contract unconditionally, which is
  only true on the no-host arm), and its source-level pin test follows.
- R2-M2: spec §3 test 4 (bounded retry) had no test — **FOLDED**: new
  helper-level test `ledger474_bounded_retry_refusal_relands_failed_with_text`
  (re-kick resets `pending` via the plain register-kick write; refusal
  re-lands `failed` + text; same sanctioned seam).
- R2 nits FOLDED: "25-column" → "26-column" everywhere (count verified
  programmatically: 26 names; spec §1.2/§2.2, plan T3, LEDGER T3, module
  doc comment); LEDGER T5 checkbox ticked (text already reported green).
- Rung-2 fix-fold gates (heavy-build.owner claimed/released, ALL EXIT=0):
  fmt clean; clippy src-tauri `--all-targets --features test-utils -D
  warnings` clean; clippy tools (CI shape) clean; targeted ledger474 3/3
  (incl. the new bounded-retry test); CI-exact suite
  `--features test-utils,mcp-server --test-threads=1`: **2426 lib passed /
  0 failed** (489.6s) + all integration binaries green. Receipts in the
  vault run dir (`rung2-*.log`).

## CodeRabbit R2 adjudication (2026-12-11, CT kanban 1 per owner order-swap)

CodeRabbit R2 (CHANGES_REQUESTED on `17593578`, 05:41Z): 4 unresolved Minors.
Every premise was verified against the tree before folding; all four landed
in the combined T3 fold commit `fc9d3004` and CodeRabbit's R3 pass
(`fc9d3004`, 11:02Z) auto-resolved all four threads:

- R2#1 (LEDGER.md:193 "explicit re-kick" reads as a supported retry action on
  an existing file): re-kick wording corrected across LEDGER:96-97/:193-195
  and spec §2.1/§3-test-4 — the only `pending` reset is the app's
  capture-time `register_app_kick` plain write on a NEWLY captured file; no
  caller re-kicks an existing deposit path (append-only, `deposit_exists`
  bail).
- R2#2 (spec §2.2 documented `entry_row_outbox_payload(&r, &tags,
  &temporals.get(...))` call would not compile): corrected to the compiled
  shape — `temporals.get(&id).ok_or(rusqlite::Error::QueryReturnedNoRows)?`.
- R2#3 (downcast coverage claim had no structural assertion): the T3
  nit-3 pin test `ledger474_refusal_downcast_threads_to_exit` IS that
  assertion — folded in the same commit wave.
- R2#4 (`wisdom_deposit_status` description promised forced-rechunk
  refusals land `failed` + expose the reason): clause replaced — the
  forced-rechunk refusal resets the documents row and the pipeline worker
  logs one informational line; the kick-ledger row is untouched
  (verified: `pipeline/mod.rs:1040-1041` raise, `:407-412` worker consume,
  `reset_pending_row` documents-row-only).

## CodeRabbit R3 fold (2026-12-11, CT kanban 1)

R3 (on `fc9d3004`) opened ONE new Minor — and it was real: the R2#3 pin
test's `include_str!("wisdom_deposit.rs")` included its own test module, so
the three assertions matched their own string literals (a production exit
passing `None` would still pass). FOLDED: the test now truncates `src`
before `#[cfg(test)]\nmod tests` (production slice, lines 1-2015), all three
fragments verified present in the production slice
(`wisdom_deposit.rs:1151/1152/1187` — line cites shifted +6/+7 by the
cycle-2 F1-note comment above them; cycle-3 MINOR 4), and the doc comment + spec §3-test-1
record the production-only restriction.

## CodeRabbit R1 adjudication (post ready-flip, 2026-12-10 evening)

CodeRabbit: CHANGES_REQUESTED, 4 threads, all Minor. Every finding
premise-verified against the code before disposition:

- CR-1 (spec §2.1 said the guarded `chunked` write was "unreachable on the
  refusal path") — **VERIFIED REAL, FOLDED**: the downcast converts the
  refusal to `Ok(Some(reason))` and execution falls through the guarded
  `chunked` write (wisdom_deposit.rs:1153) to the host gate. Spec §2.1
  items 2-3 rewritten to the actual transition; the usable-host gap is
  cross-referenced (F1).
- CR-2 (spec §2.2 documented signature missing `tags`) — **VERIFIED REAL,
  FOLDED**: signature block corrected to `(r, tags, temporal)` + bullet
  documenting the pre-parsed tags and the writers' divergent malformed-tags
  policies; call-site sketch updated.
- CR-3 (spec §3 test 1 described a kick seam that cannot trigger a
  refusal) — **VERIFIED REAL, FOLDED**: test 1 rewritten to the sanctioned
  helper-level seam with the force-gate evidence cited (matches the
  recorded deviation from rung-1 F2).
- CR-4 (OUTDATED, description retry guidance) — **underlying claim VERIFIED
  REAL, FOLDED**: `deposit_inner` refuses an existing path as
  `deposit_exists` (append-only, wisdom_deposit.rs:1570-1571), so
  "re-depositing the same content refuses again" was false guidance. The
  description now says the refusal re-fires on a **forced pure rechunk**,
  with the append-only behavior stated explicitly. (Thread marked outdated
  because the fold commit changed the surrounding sentence; the fixed text
  is on the new head.)

## Tier-1.5 rung 3 + close of ladder (2026-12-10 night)

- Rung 3 — `pr-review` haiku-5-5 `--review-depth max`, cap $0.45 announced
  in-thread: **APPROVE WITH NITS**, $0.0191 / 12 turns. Receipt (vault):
  `records/runs/2026-12-10-ct-474-487-pr490/t15-r3-haiku-max.md`.
- R3-M1 ("content-version-bound" rationale) — **VERIFIED REAL, FOLDED**:
  the doc comment at :377-383, spec §2.1, and the new test's comments
  claimed a content-version-bound reset "through the plain write at
  wisdom_deposit.rs:753" — but :753 sits inside the `KICK_SERIAL` doc
  comment; the actual reset is app-side `register_app_kick`
  (:761-762) with no content-version check. All three reworded to the real
  mechanism: nothing re-kicks automatically (deposits are append-only —
  `deposit_exists` bail), `pending` resets only via the app's capture-time
  `register_app_kick` plain write on a newly captured file (no caller
  re-kicks an existing deposit path), so the refusal fires at most once per
  capture.
  The rung's failure scenario (identical-bytes re-deposit re-firing) is
  actually blocked by the append-only guard — noted, wording only.
- Rung-3 acknowledged (no new finding): F1 usable-host gap (agrees with
  OUT-OF-SCOPE) and the helper-level test-1 deviation (asks for explicit
  ratification at the merge ask — will surface to the owner).
- Rung-3 fold gates (heavy-build.owner claim, ALL EXIT=0): fmt clean;
  clippy src-tauri + tools clean; ledger474 targeted green; CI-exact suite
  `--features test-utils,mcp-server --test-threads=1` green. Receipts:
  vault run dir (`cr1-*.log`, `r3-*.log`).
- **T1.5 ladder closed: 3/3 APPROVE WITH NITS, $0.3298 total.** Proceeding
  to T3 (opus, cap $3.00, announced in-thread 2026-12-10 evening).

## Tier-3 Opus review (2026-12-10 night)

- `opus-review` opus-5-5 (read-only), cap $3.00: **APPROVE WITH NITS**,
  $0.5506 / 4 turns. Zero BLOCKER, zero MAJOR (verified holds: #487
  extraction byte-exact + the tier_switch_clear None→row-read is behavior-
  identical because the NULL UPDATE precedes the push; caller-side tag
  policies preserved; #474 flow legal transitions only; connection.rs edit
  comment-only outside the CREATE TABLE batch). Receipt (vault):
  `records/runs/2026-12-10-ct-474-487-pr490/t3-opus.md` (JSON envelope;
  result text extracted to the receipt).
- T3 nits — all six FOLDED:
  1. spec §3 test 4 still carried the stale content-version wording →
     reworded (explicit re-kick, nothing re-kicks automatically).
  2. LEDGER working note "content-version-bounded re-kicks" → reworded to
     the corrected mechanism (marked "corrected per T1.5 rung 3").
  3. spec §3 test 1 claimed a "structural assertion" that did not exist →
     ADDED the source-level pin `ledger474_refusal_downcast_threads_to_exit`
     (downcast → `format!("{e:#}")` → `ingest_refusal.as_deref()`), spec
     updated to cite it.
  4. connection.rs `failed`-state DDL comment → now notes the #474 typed
     ingest refusal also lands there (comment-only, outside the CREATE
     TABLE batch).
  5. wisdom_deposit.rs :377-379 garbled double negative → reworded.
  6. mcp description → added "(the refusal arm is not reachable via the
     kick path today — the kick passes force=false…)" so agents are not
     sent looking for an unreachable state.
- T3 item 7 = the known gap F1: owner acknowledgement required at the
  merge ask (already queued there with the helper-level test-seam
  ratification).
- T3 fold gates, first pass (claim `ct-474-487-pr490-t3-folds`): fmt, clippy
  ×2 and ledger474 targeted (4 tests incl. the new pin) EXIT=0
  (`t3-fmt.log`, `t3-clippy-*.log`, `t3-ledger474-tests.log`). The CI-exact
  suite was **killed twice by systemd-oomd** before it could finish:
  2026-12-11 00:52:01 (worker scope at 54.32% user-slice pressure, Pgscan
  26.9M) and 01:09:25 (55.26%) — journal receipts; both killed runs executed
  in the hermes-worker scope WITHOUT the heavy-build wrapper, which is what
  allowed the kill to reach the chain (procedure violation, corrected below).
- **Deviation recorded (test selection/semantics unchanged):** the suite
  rerun adopted the proven low-memory shape — `CARGO_INCREMENTAL=0`,
  `-j 2`, `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` — per the
  heavy-build resource procedure's Rust gate recipe (debuginfo is the
  decisive lever). The third interruption was not an OOM: the session reset
  (06:17 UTC) killed the unwrapped retry mid-compile at reqwest; its
  partial log is `t3-ci-exact-suite-retry2.log`.
- **Resumed run (2026-12-11 05:25 EST, CT kanban 2 successor session):**
  full chain re-run behind `heavy-build` (wrapper scope
  `heavy-build-522883.scope`), 51.9G of stale pre-deviation debuginfo target
  variants pruned first (kv-work 17G → 65G free, above the 30G floor).
  **ALL SIX STEPS EXIT=0** (05:23–05:56, no OOM under the low-memory shape):
  fmt; clippy tools + src-tauri; ledger474 targeted **4/0** (incl. the new
  downcast pin); tools suite **567/0**; CI-exact suite **2908/0**
  (`--features test-utils,mcp-server --test-threads=1`, 65 test binaries).
  Receipts: vault run dir (`gate-*.log`, one per step).

## Opus 3-3 cycle 2 (2026-12-11 morning, CT kanban 2 session)

- Second Opus code-rung on the accumulated range (opus-5-5, effort medium,
  fence + cycle-1 verdict + CodeRabbit dispositions as context,
  **$0.5736 / 3 turns**): **APPROVE WITH NITS — 0 BLOCKER, 0 MAJOR,
  7 MINOR.** Fence held (no fenced item re-raised). Receipt: vault run dir
  (`t3-cycle2.log` / `t3-cycle2.json`). Coordination note: a parallel
  resume of this lane ran its own code-r2 round whose five doc folds landed
  in `b34cacca`; this cycle-2 rung reviewed that head fresh and surfaced
  seven NEW minors — both rounds' dispositions are recorded here, and the
  duplicate rung spend ($0.57) is disclosed to the owner.
- Folds (each premise verified in-tree before folding):
  1. mcp description "(#474)" cite → "— by design, per the #474 owner
     design pin)" (PR body carries Closes #474; the cite would rot post-merge).
  2. Downcast-site comment now documents the usable-host F1 gap in code
     (`ingest_refusal` dropped there today; e.g. force=true would reach it).
  3. plan.md T1 note credits the BEHAVIORAL pin
     (`ledger474_typed_refusal_lands_failed_with_true_refusal_text`); the
     downcast test named as wiring-only.
  4. LEDGER header "SHIPPED" → "implementation complete, awaiting merge"
     (frontmatter `in-flight` stays until merge).
  5. bounded-retry test doc comment reworded to what it actually pins
     (refusal over a `pending` row; no full second kick through `chunked`).
  6. NEW `entry_payload_columns_count_is_26` unit test pins the positional
     26-column payload shape independent of the caller-parity tests.
  7. ROADMAP check: zero mentions of #474/#487/#451 — no done-mark owed;
     verified, no change.
- Owner T4 pins (recorded by the parallel resume) verified: the
  wisdom_deposit.rs:378-region doc comments read clean and current at this
  head (every #474 mention carries a dated owner pin); kanban 1's branch
  `lane/423-424-365-commit-contract` DOES actively modify connection.rs
  (V36 migration, +138/−17) → this lane makes NO further connection.rs
  edits (merge-order watch item); db/mod.rs remains the single module
  declaration.
- **Collision repair (09:16–09:56):** the parallel session's `467fc758`
  (Fable T4 r1 folds, 09:06:36) landed mid-fold — it carried two of this
  session's in-progress wisdom_deposit hunks (the F1 note + the test doc
  reword) into its commit, and introduced an **E0425**
  (`crate::db::wisdom::register_app_kick`; the function lives in
  `crate::wisdom_deposit`). This session's cycle-2 fold gate caught it
  (clippy exit 101). Path fixed to the same-module call (compile-verified
  36s), and the FULL gate chain re-run on the repaired head: **ALL SEVEN
  STEPS EXIT=0** (09:26–09:56, heavy-build-640147.scope) — fmt, clippy ×2,
  ledger474 **4/0**, payloadpin **1/0** (new), tools suite **567/0**,
  CI-exact suite **2909/0**. One combined commit carries the path fix +
  cycle-2 minors 1/3/4/6. Lane protocol note: one writer at a time — the
  Fable T4 phase continues on this repaired head from the LEDGER's
  recorded state.

## Opus 3-3 cycle 3 — CONFIRMATION DELTA, Tier-3 phase CONVERGED (2026-12-11)

- Cycle 3 (opus-5-5 medium @ 1bab028e, **$0.5307 / 3 turns**): **APPROVE
  WITH NITS — 0 BLOCKER, 0 MAJOR, 5 MINOR.** The reviewer verified the
  #487 extraction reads, the #474 refusal flow, and the fail-closed
  `split_once` pin against the tree, and left F1 + the helper-level seam
  fenced (both queued for the owner at the merge ask). Receipt: vault run
  dir (`t3-cycle3.log` / `t3-cycle3.json`).
- Folds (commit following this entry): (1) mcp description stray `)`
  dropped (introduced by the cycle-2 fold itself) + clause re-punctuated;
  (2) bounded-retry test now pins the reset's effect (row == pending/NULL
  right after `register_app_kick` — a future terminal-guard routing cannot
  silently no-op); (3) payload pin strengthened with name asserts at the
  load-bearing offsets (0/1/4/9/22) + doc de-stated; (4) records-only:
  production slice 1-2009 → **1-2015**, fragment cites →
  `wisdom_deposit.rs:1151/1152/1187`; (5) spec §3 item 6 count replaced by
  a pointer to the LEDGER's T5 entries.
- Fold-gate chain on the cycle-3 fold head: **ALL SEVEN STEPS EXIT=0**
  (10:03–10:33, heavy-build-663681.scope) — fmt, clippy ×2, ledger474
  **4/0**, payloadpin **1/0**, tools suite **567/0**, CI-exact suite
  **2909/0**.
- **Tier-3 phase: converged after 3 cycles** (all APPROVE WITH NITS:
  cycle 1 $0.5506, cycle 2 $0.5736, cycle 3 $0.5307 — $1.65 this session's
  three rungs). Fable T4 r1 (parallel session) folded in 467fc758; the
  Fable phase continues on this head per its recorded plan. Merge remains
  HELD for owner word (F1 + helper-seam ratifications queued).

## Owner merge ruling (2026-12-11, msg 1580973302376177818)

- **Approved to merge #490 @ 4f0d4ff2 once CI is green.** Rulings: F1
  routed OUT of the PR as in-code comment + durable spec Errata +
  ROADMAP note (not LEDGER-only), zero new issues; helper-level seam
  APPROVED; Fable r2 SKIPPED (converged as-is), parallel Fable session
  to be parked.
- Durability folds in the merge head: spec §5 Errata (E1 F1 gap, E2 seam)
  + `docs/ROADMAP.md` "Outside the steps" F1 entry; PR body amended to
  add `Closes #487` (previously only #474 auto-closed; #451 stays open
  via its `Related` ref, D2 on expo-llm-wiki#535).

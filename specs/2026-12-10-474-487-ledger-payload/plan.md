---
status: v1-signed-off
date: 2026-12-10
lane: #474 + #487 burn-down bundle (owner-approved), kanban card t_dcdfffda, CT kanban 2
spec: specs/2026-12-10-474-487-ledger-payload/spec.md (Reviewed 2026-12-10)
rulings: owner design pin 2026-12-10 msg 1580588140660392020 (#474 → failed + true refusal text, NO V36 migration; #487 read-only commit.rs imports OK)
sign-off: spec + plan v1 owner-signed-off (msg 1580590064440836228, 2026-12-10)
---

# Plan: #474 + #487 burn-down bundle (v1, signed off)

Proportional lane: two-module change (wisdom_deposit.rs; kind_retag.rs +
tier_switch_clear.rs + new entry_outbox_payload.rs), no schema change, no
frontend. Anchors re-derive by symbol name at implementation time (post-fmt
tree; the cites in spec §1/§2 are base `bde3618c`).

## T1 — Scratch repro of #474 (evidence baseline)

On a scratch brain (never `~/.brain/brain.db`), drive a kick whose ingest leg
refuses (`IngestRefused` test seam), dump `deposit_kick_state` and confirm the
dishonest row (`chunked`, NULL error). Gate: dump matches spec §1.1 before any
code edit. No heavy-build.owner claim needed for the RED test run if it rides
the normal test binary; claim before any full-suite/heavy cargo run.

> IMPLEMENTATION NOTE (added post-run, Opus code-r2 NIT): the kick-path
> refusal could not be reached through the kick seam — see the ledger's T1
> entry for the recorded deviation and where the dishonest-row behavior is
> actually pinned (`ledger474_typed_refusal_lands_failed_with_true_refusal_text`;
> `ledger474_refusal_downcast_threads_to_exit` pins the downcast-to-exit
> wiring only).

## T2 — #474 implementation (RED → GREEN)

1. RED: spec §3 tests 1-4 written first against current main behavior.
2. `host_unavailable_exit` signature `bool` → `Option<&str>` refusal reason;
   refusal arm writes `failed` + text via the D5.3 guard.
3. Downcast site captures `format!("{e:#}")` and threads the reason.
4. Rewrite the :1119-1124 comment block to the new contract.
5. GREEN: tests 1-4 pass; tests 3-4 prove no ruling-A regression and no
   terminal clobber.

## T3 — #487 implementation (RED → GREEN)

1. New module `src-tauri/src/db/entry_outbox_payload.rs`: shared 26-column
   SELECT + `entry_row_outbox_payload(&r, &tags, temporals.get(&id).ok_or(
   rusqlite::Error::QueryReturnedNoRows)?)` (spec §2.2 invariant as fixed by
   CR-2: payload okf_type == row column; tags are row-authoritative).
2. `kind_retag.rs` + `tier_switch_clear.rs` rewire to the helper; delete both
   duplicated ~60-line bodies.
3. Existing payload-parity tests stay untouched and green (drift alarm);
   add the helper-level unit test (spec §3 test 5).
4. Register the module in `src-tauri/src/db/mod.rs` (module list only — not a
   forbidden file).

## T4 — Consumer sweep

`git grep` every reader of `deposit_kick_state.state` / `.error` (status
surface, kick outcome reporting, census queries, tools/) and confirm `failed`
+ refusal text needs no consumer arm. Record the sweep list in LEDGER.

## T5 — Gate suite

heavy-build.owner claim (coordinate with CT kanban 1) → `cargo fmt --all --
--check`, clippy src-tauri + tools `-D warnings`, all-targets test suite,
frontend suite. /mnt/kv-work > 30 GB check before the claim. Release the
claim immediately after.

## T6 — PR

Open `curated-thoughts` PR from `lane/474-487-ledger-payload` as `--draft`,
body citing `Closes #474, closes #487.` + `Related #451` (follow-through
anchor), spec/plan/LEDGER in-tree in the same PR. HOLD `gh pr ready` and
`--merge` for owner word. Proportional review ladder per pr-review-efficiency
(small two-module lane).

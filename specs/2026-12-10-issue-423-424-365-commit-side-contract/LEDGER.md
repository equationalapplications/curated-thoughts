# LEDGER — commit-side contract lane (#423 + #424 + #365)

Disciplines: record rung/file/probe receipts at the moment they happen; record blocking questions as decisions with context and a lean, never as bare open flags.

## Gate log

| Gate | Result |
|---|---|
| Spec authored | 2026-12-10 (CT kanban 1) |
| Draft PR opened | pending |
| Owner spec approval | pending |
| Opus plan review | pending (before implementation) |
| Owner plan approval | pending |

## Working notes

- Owner rulings embedded in spec §"Owner rulings this spec implements" (msg 1580562564931264593; D10 2026-12-01 decision log; #424 issue-body direction).
- Burn-down directive (owner, 2026-12-10): no new GitHub issues from this lane; findings land here.
- #351 conditional close: RESOLVED 2026-12-10. The pin survived PR #283's rework, moved to `src-tauri/tests/pipeline.rs:326`; run on main `bde3618c` with `--features test-utils --test pipeline` → 1 passed, 0 failed. Closed with receipts (comment 7586586591). Learning kept: integration targets need `--features test-utils` and are NOT covered by `--lib`/CI lib gates (PR #395 precedent) — a green main alone proved nothing for this issue for a month.
- #351 verification mechanics: heavy-build.owner claimed 07:33-12:50 EST for the cold lib build; released after the green run.

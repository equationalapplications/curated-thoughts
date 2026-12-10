# LEDGER — commit-side contract lane (#423 + #424 + #365)

Disciplines: record rung/file/probe receipts at the moment they happen; record blocking questions as decisions with context and a lean, never as bare open flags.

## Gate log

| Gate | Result |
|---|---|
| Spec authored | 2026-12-10 (CT kanban 1) |
| Draft PR opened | 2026-12-10 — #489 (draft, head `ae126c78`, base `bde3618c`) |
| Owner spec approval | 2026-12-10 (recorded in handoff `records/sessions/2026-12-10-ct-commit-contract-lane-handoff-pr489.md`; authorized msgs 1580585209953517680 + 1580585261291540511) |
| Owner pins folded | 2026-12-10 — four pins (§3.1 in-tx check + TS caller verification; §3.2 row shape + legacy fallback + V36 home; §3.3 dual pending filter + byte-identity + outbox note; §5 integration ship gates). Spec Status → Reviewed. |
| Owner scope constraint received | 2026-12-10 msg 1580586576898166805 — hands off `librarian/`/ontology/watcher files; `#451 + #474` bundle re-assigned to CT kanban 2. |
| Opus plan review | pending (before implementation) |
| Owner plan approval | pending |

## Working notes

- Owner rulings embedded in spec §"Owner rulings this spec implements" (msg 1580562564931264593; D10 2026-12-01 decision log; #424 issue-body direction).
- Burn-down directive (owner, 2026-12-10): no new GitHub issues from this lane; findings land here.
- #351 conditional close: RESOLVED 2026-12-10. The pin survived PR #283's rework, moved to `src-tauri/tests/pipeline.rs:326`; run on main `bde3618c` with `--features test-utils --test pipeline` → 1 passed, 0 failed. Closed with receipts (comment 7586586591). Learning kept: integration targets need `--features test-utils` and are NOT covered by `--lib`/CI lib gates (PR #395 precedent) — a green main alone proved nothing for this issue for a month.
- #351 verification mechanics: heavy-build.owner claimed 07:33-12:50 EST for the cold lib build; released after the green run.
- Pin-fold verification receipts (2026-12-10, live tree @ `ae126c78`): TS desk caller complete-set (`src/lib/tauri.ts` single `resolve_proposal_cmd` invoke ← `buildDecisions` maps ALL items, `src/lib/reviewDecisions.ts:11`); corroborated by CT kanban 2 board comment 09:04. V36 home verified: `llm_wiki_events` base CREATE TABLE is engine-mirrored package DDL (CT-local columns excluded, `okf_ddl.rs` partial-index comment + `package_ddl_matches_rust` parity test); `ddl_compat::add_column_if_missing` exists but has zero production call sites; V35 mirror (`apply_deposit_ledger_skipped`, `connection.rs`) is the tail precedent. serde_json 1.0.154 locks indexmap (order-preserving Map) though no repo toml pins `preserve_order` explicitly — round-trip test verifies live. No outbox writer touches `curated_proposals` rows.

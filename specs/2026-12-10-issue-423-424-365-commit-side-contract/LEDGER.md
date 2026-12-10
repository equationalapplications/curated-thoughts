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
| #390 fold ruling | 2026-12-10 msg 1580588219458912409 — items 1–3 folded (mechanical, <40 LOC, all `commit.rs`; verified live vs origin/main); items 4–6 stay parked. Spec §3.4. |
| Opus plan review r1 | 2026-12-10 — REQUEST CHANGES (2 BLOCKER / 3 MAJOR / 5 minor), **$0.72 / 18 turns / $3.00 cap** (cycle ceiling $8). Verdict archived `review/opus-plan-r1.json`. All 10 findings premise-verified against the tree and folded same-session. |
| Opus plan review r2 (delta) | 2026-12-10 — REQUEST CHANGES (2 MAJOR / 1 minor), **$0.43 / 9 turns / $2.00 cap**; all nine r1 findings verified FIXED. Folds: ROADMAP Step 5/6 done-mark + stale-Gate coverage (F1), `Refs #390` instead of `Closes #390` (F2), C5 test line (F3). Verdict archived `review/opus-plan-r2.json`. |
| Opus plan review r3 (delta) | 2026-12-10 — **APPROVE WITH NITS** (2 nits), **$0.39 / 6 turns / $2.00 cap**. Cycle **CONVERGED** — spend **$1.54** of $8.00. Nits folded: RED-waiver for C5 recorded in the spec Errata (CONTRIBUTING §Standing exceptions placement) + PR-body restatement; ROADMAP mark format gains spec links. Verdict archived `review/opus-plan-r3.json`. |
| Owner plan approval | pending |

## Working notes

- Owner rulings embedded in spec §"Owner rulings this spec implements" (msg 1580562564931264593; D10 2026-12-01 decision log; #424 issue-body direction).
- Burn-down directive (owner, 2026-12-10): no new GitHub issues from this lane; findings land here.
- #351 conditional close: RESOLVED 2026-12-10. The pin survived PR #283's rework, moved to `src-tauri/tests/pipeline.rs:326`; run on main `bde3618c` with `--features test-utils --test pipeline` → 1 passed, 0 failed. Closed with receipts (comment 7586586591). Learning kept: integration targets need `--features test-utils` and are NOT covered by `--lib`/CI lib gates (PR #395 precedent) — a green main alone proved nothing for this issue for a month.
- #351 verification mechanics: heavy-build.owner claimed 07:33-12:50 EST for the cold lib build; released after the green run.
- Pin-fold verification receipts (2026-12-10, live tree @ `ae126c78`): TS desk caller complete-set (`src/lib/tauri.ts` single `resolve_proposal_cmd` invoke ← `buildDecisions` maps ALL items, `src/lib/reviewDecisions.ts:11`); corroborated by CT kanban 2 board comment 09:04. V36 home verified: `llm_wiki_events` base CREATE TABLE is engine-mirrored package DDL (CT-local columns excluded, `okf_ddl.rs` partial-index comment + `package_ddl_matches_rust` parity test); `ddl_compat::add_column_if_missing` exists but has zero production call sites; V35 mirror (`apply_deposit_ledger_skipped`, `connection.rs`) is the tail precedent. serde_json 1.0.154 locks indexmap (order-preserving Map) though no repo toml pins `preserve_order` explicitly — round-trip test verifies live. No outbox writer touches `curated_proposals` rows.
- CORRECTION (Opus r1 M2): the serde_json note above understated the risk — `evidence_repair.rs:94-97` documents `preserve_order` as INACTIVE for this crate's runtime graph (Map = BTreeMap) while the lockfile shows an indexmap dependency via feature unification; resolver-2 graphs can differ between test and production. The C4 sweep does not rely on either reading: surgical top-level-`area` string replacement is primary.
- R1 adjudications (all premise-verified against the tree before folding): B1 CONFIRMED — repo AGENTS.md §Lifecycle owner-approved 2026-12-08 (#462) supersedes the generic 2026-11-14 Step-8 board rule for CT; the spec header's Cleanup line was a misquote of AGENTS.md and is corrected. B2 CONFIRMED — workspace + missing tools feature. M1/M2/M3 CONFIRMED. m1–m4 CONFIRMED (m4's `areas_rename.rs` dual-path affected-set capture verified at ~:150-160). m5 positive. The lifecycle conflict (board rule vs repo AGENTS.md) is flagged to the owner for a board-skill carve-out note; repo rule followed here.
- #390 verification receipts (2026-12-10 vs `origin/main`): item 2 NOT fully fixed — stale cite survives at commit.rs:394 (field is `edge_endpoint_strict`, ~:2903). Item 3: 4 of 5 named functions gone from main; `endpoint_fact_source_paths` (~:3204) propagates via `?`; the surviving fail-open site is the opt-out lookup arm (~:3008, "continuing with the edge ladder (fail-safe)"). Item 1 test at ~:10540. Propagation change has no practical fault-injection RED test (no fault hook) — accepted, covered by the tightened gate test + review.

# Spend ledger — CT Step 7 lane #346+#328+#413 (PR #438)

| When | Rung | Cost | Note |
|------|------|------|------|
| 2026-12-03 09:21 | Investigation (glm-5.3-flash subagent) | $0 | 28 calls, 296s; controller cite-adjudicated 12/12 |
| 2026-12-03 09:31 | Spec authoring (opus/high) | $6.02 | 98t, cap $12; spec 1224 lines, 8caf8122 |
| 2026-12-03 09:54 | Owner spec gate | $0 | Kurt msg 1578061398964043871: OQ1–OQ7 defaults; DD defaults except DD10 fail-closed; guardrails 1–3 pinned; spec → Reviewed (22b4b75d) |
| 2026-12-03 09:5x | Plan + LEDGER authoring (controller) | $0 | this file + plan.md |
| 2026-12-04 05:22 | Controller warm baseline gate | $0 | lib/test-utils serial debug=0: 2180/0/2 GREEN, 431s; fresh-worktree prereqs staged (pnpm frozen, dist, sidecar placeholder) |
| 2026-12-04 05:30 | P1 implementer (sonnet/high) | $4.23 | 64 min; W1+W5+W2+W3; RED-first partial (W2 fixture-RED weak, 3 tests post-code — recorded); no commits (lane law). NOTE: --max-turns 120 did not bind (211 turns observed) — the $ budget cap is the reliable binding limit |
| 2026-12-04 06:55 | Controller boundary gates + commit | $0 | full CI-recipe serial suite GREEN (lib 2200/0/2, integration 0 fail), tools 531/0, clippy -D warnings clean both manifests; counts adjudicated (+19 lane lib tests, +1 mcp-server-gated pre-existing, 0 removed); commit 2dcab8bc |
| 2026-12-04 07:02 | P2 implementer (sonnet/high) | $2.34 | 45 min; W4 (judge-at-synthesis + E1 sweep exclusion) + W7 (signature-flag mode, DD10 owner-override fail-closed); RED-first honest; no commits |
| 2026-12-04 08:10 | Controller boundary gates + commit (P2) | $0 | ONE clean run: suite GREEN (lib 2211/0/2, integration 0 fail), tools 532/0, clippy clean both manifests; commit b839820a. Decision items logged for phase report (corrupt-block-kinds semantics, cross-bundle sweep gap, DD4 duplicate-drop tension) |
| 2026-12-04 08:12 | P3 implementer (sonnet/high) | $3.65 | 57 min; W6 (attribution, signature list, signing, guardrail 2a) + W8 (log via 0003 DDL + MIGRATION_V27 pin, report + timeline 4th source, reversal); clippy-last applied; no commits |
| 2026-12-04 09:31 | Controller boundary gates + commit (P3) | $0 | SIX legs one clean run: suite GREEN (lib 2220/0/2), tools 533/0, clippy clean both, tsc --noEmit clean (child couldn't run it), vitest 656/0/1; commit c44e15e1. MIGRATION_V27 name verified unused prior (cosmetic label overlap only) |

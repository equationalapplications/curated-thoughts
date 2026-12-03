# Spend ledger — CT #393 lane (PR #437)

| When | Rung | Cost | Note |
|------|------|------|------|
| 2026-12-03 07:57 | T3 authoring (opus/high) | $7.55 | 124t, cap $12; spec rev 1 |
| 2026-12-03 08:15 | T3 cycle-2 full review (opus/high) | $2.22 | 51t, cap $7; REQUEST CHANGES → rev 3 |
| 2026-12-03 08:21 | T3 cycle-3 delta (opus/low) | $0.33 | 4t, cap $2; REQUEST CHANGES → rev 4 |
| 2026-12-03 08:41 (r3) | T3 cycle-4 delta (opus/low) | $0.24 | 3t; APPROVE WITH NITS → rev 5 |
| 2026-12-03 08:31 | T4 Fable gate cycle 1 (fable/high) | $4.50 | 60t, cap $8; REQUEST CHANGES → rev 6 |
| 2026-12-03 08:39 | T4 fix-verify delta (opus/low) | $0.36 | 2t; REQUEST CHANGES → rev 7 |
| 2026-12-03 08:41 (r6) | T4 fix-verify delta #2 (opus/low) | $0.25 | 3t; APPROVE WITH NITS → rev 8 |
| 2026-12-03 pre-impl | Owner spec gate | $0 | Kurt: GO W1–W10, R6 rulings → rev 9 |
| 2026-12-03 08:58 | P1 implementer run 1 (sonnet/high) | ≤$20 (unrecoverable) | OOM-killed by systemd-oomd 31min in, during full-suite build spike; usage JSON lost; tree survived (W1–W4 code, filtered tests GREEN) |
| 2026-12-03 09:30–10:33 | P1 remaining gates (controller-run) | $0 | serial lib suite GREEN; fullfeat --lib 2163/0/2 GREEN; tools battery GREEN; vitest 1/1; integration links → CI (disk incident, see receipt) |
| 2026-12-03 10:33 | P1 impl gate review (opus/low) | $0.52 | 3t, cap $5; APPROVE WITH NITS (0 blockers/majors, 5 minors deferred w/ disclosure); receipt `review-p1-impl-gate.md` |
| 2026-12-03 10:53 | P2 implementer run 1 (sonnet/high) | ≤$10 (unrecoverable) | OOM-killed 11:10 by cross-lane cargo collision (ct-414 held heavy-build hold); partial W5 diff survived, audited + kept by run 2 |
| 2026-12-03 11:11 | P2 implementer run 2 (sonnet/high) | $2.45 | 7t, cap $8; W5+W6 complete; frontend verified; Rust gates deferred (hold respected) |
| 2026-12-03 12:05–12:59 | P2 Rust gates (controller-run) | $0 | filtered suites + full serial test-utils suite + fullfeat --lib 2168/0/2 + both clippies + fmt + tsc + vitest 642/1 — all GREEN |
| 2026-12-03 12:56 | P2 impl gate review (opus/low) | $0.49 | 2t, cap $5; Approve with minor fixes (0 blockers/majors, 6 minors: 3 folded, 3 deferred w/ disclosure); receipt `review-p2-impl-gate.md` |
| 2026-12-03 13:38 | P3 implementer run (sonnet/high, W8-only per owner ruling) | ≤$10 (unrecoverable) | OOM-killed 14:20 by own test-binary link spike (lane held the lock; 3rd oom incident); W8 code essentially complete in-tree on death; tree-wide fmt sweep reverted to lane scope |
| 2026-12-03 14:30–15:45 | P3 gates + fix-verify (controller-run) | $0 | battery 22/0, MCP egress 2/0, seam 18/0, doctor 19/0, embedder 30/0, full serial suite EXIT=0 (2170/0/2), fullfeat --lib EXIT=0, clippy both, fmt, tsc, vitest 646/1; AC8.2 trip observed (fail→revert→pass) |
| 2026-12-03 15:37 | P3 impl gate review (opus/low) | $0.53 | 10t, cap $5; REQUEST CHANGES → both majors FIXED + fix-verified (FASTEMBED_CACHE_DIR-aware legacy path; outbox respawn on leaving Strict), minor 3 folded, 4-6 deferred w/ disclosure; receipt `review-p3-impl-gate.md` |

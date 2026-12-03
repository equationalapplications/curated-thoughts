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

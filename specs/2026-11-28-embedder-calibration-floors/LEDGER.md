# Delivery ledger — embedder-calibration-floors (Lane 3, PR #408)

Row per task: status, head SHA, adjudication summary. Companion crash-resume surface (gitignored): `.superpowers/sdd/lane3-embedder-floors/progress.md`. Deleted in the same-PR cleanup commit per the delivery flow.

| Task | Status | Head | Summary |
|---|---|---|---|
| (baseline) | PENDING | (branch head at plan commit) | Gate baseline in flight at plan commit — counts recorded in the SDD ledger when green. Known baseline facts: `gate_floor("local:nomic-embed-code")` is `None` (`wisdom_match.rs:2931`); `wisdom_gate_bench` runs only under `--features slow-tests`. |
| 1 — Shared floor-state helper | PENDING | | |
| 2 — Doctor uncalibrated warning | PENDING | | |
| 3 — `ct status` `wisdom_floor` | PENDING | | |
| 4 — Exact-key + guard pin tests | PENDING | | |
| 5 — OD-4 follow-up issue + closeout sweep | PENDING | | |
| 6 — Calibration CAMPAIGN (OWNER-BLOCKED: host pending) | BLOCKED | | OD-2 stop rule binding: FP ≤ 0.05 AND hit@2 ≥ 0.44 raw / 0.57 instr1; miss on either scheme → STOP, post both full sweep tables, no row without written approval, ruling in spec Errata. |

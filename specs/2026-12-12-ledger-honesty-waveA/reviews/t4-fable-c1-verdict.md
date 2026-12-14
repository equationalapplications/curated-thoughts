## Review: `origin/main...origin/lane/bundle2-waveA-spec` (Wave A, #479/#481/#482/#483/#484)

Static review only: I read the spec, the full production diff and the surrounding source, but ran no cargo commands. `plan.md` and most of the test bodies were skimmed, not audited line by line.

### BLOCKER

None.

### MAJOR

**M1 — The watcher's no-host flip erases the `blocked_by_privacy_mode` marker.**
- `src-tauri/src/pipeline/mod.rs:407-425` gates on anything other than `Usable`, so `PrivacyBlocked` takes this path too.
- It calls `mark_watcher_lane_no_ingest_host` (`src-tauri/src/wisdom_deposit.rs:825-831`), which always passes `error = None`.
- The flip's `UPDATE ... SET error = ?3` (`wisdom_deposit.rs:983-988`) admits `no_ingest_host` rows, so it overwrites the seeded marker with NULL.
- Scenario: strict privacy with an External provider. The deposit seeds `(no_ingest_host, blocked_by_privacy_mode)` per `kick_error_marker` (`wisdom_deposit.rs:1623-1628`). The desktop watcher then ingests the new file, hits the gate, and the row becomes `(no_ingest_host, NULL)`.
- Before this branch the watcher lane landed `failed` with the provider/privacy error text, so the cause survived. Now it is lost shortly after deposit in the normal app-plus-sidecar setup.
- The same NULL write also reaches the seed via staging: a staged `no_ingest_host` is applied by `apply_staged_watcher_outcome` and clears the marker inside the seed transaction.
- No test covers `PrivacyBlocked` in the watcher lane; `wi_d_kick_and_watcher_parity_on_no_host` exercises Unconfigured only.
- Fix: pass `kick_error_marker(readiness)` through the watcher mark (or leave `error` untouched when writing `no_ingest_host`), do not stage non-outcomes, and add a PrivacyBlocked watcher test.

### MINOR

**m1 — WI-D changes a third pinned behaviour that the spec does not record.**
- `src-tauri/tests/pipeline.rs:857-861` re-stimulates `ledger442_worker_wisdom_false_deposit_ends_skipped` with a configured host.
- Without a host, a `wisdom: false` deposit in the watcher lane now parks at `no_ingest_host` instead of reaching terminal `skipped`, although that skip class needs no generation host.
- This matches the kick lane (`wisdom_deposit.rs:1398-1413`, which exempts supersession only), so it is defensible parity.
- Spec §3.4 and the ruling name "the two pinned tests", and §9 Errata is silent on this one. It needs an Errata line and owner acknowledgement, or skip-class detection ahead of the gate.
- The gate's early `return` at `pipeline/mod.rs:424` also logs nothing, unlike the embed-recovery skip at `:380`. With no host, synthesis is now skipped silently for every note.

**m2 — WI-A and WI-E interact, though the spec calls the work items independent.**
- WI-E routes `ingest_failed:` and `worker_panic:` outcomes through the same flip (`pipeline/mod.rs:504-515`, `:529-538`), so they are staged when no ledger row exists (`wisdom_deposit.rs:959-966`).
- A transient ingest error in the pre-seed window is therefore applied as terminal `failed`, and `kick_decision` suppresses the kick.
- Deposits are append-only, so the path cannot be retried.
- After the seed, the same failure is recoverable, because the in-flight kick's unguarded success write overrides it.
- Each half is owner-ruled, but the combination is not stated or tested. Record it in Errata for explicit owner acknowledgement.

**m3 — Staging accrues rows that can never be consumed.**
- `staging_eligible` (`wisdom_deposit.rs:~1001-1039`) admits any path under `immutable-source-files/agents/` that has no ledger row.
- That includes hand-authored files in the lane and every deposit re-ingested after `clear_vault_tables`.
- A later deposit to an existing path is refused as `deposit_exists`, so those staged rows are never applied.
- Each such outcome costs two full `deposit_kick_state` scans plus the success gate's file read and hash.
- The only cleanup is the on-open reaper (`db/connection.rs:2042-2049`): 7-day TTL, 1000 rows per open.
- The table is bounded by file count, so this is waste rather than a leak. Consider staging only when the file's mtime is recent.

**m4 — The receipts are stale at tip.**
- `specs/2026-12-12-ledger-honesty-waveA/spec.md:3-6` cites the full battery at `3e038885`.
- `aabfd5c8` then changed production `source_path_candidates` (`src-tauri/src/librarian/mod.rs:213-236`), and LEDGER row 10 records only the pipeline target, fmt and clippy.
- That change widens folder-rule matching: source paths spelled through a symlink now resolve to `synthesize` + auto-approve where they previously fell back to `summarize`.
- It post-dates the whole-branch review and is absent from spec §9 Errata; it must be folded in before LEDGER is deleted.
- `spec.md:13` still reads "pre-draft awaiting delta-review", contradicting the `Reviewed` status line.

### NIT

- `librarian/mod.rs:210-212` and `:225-236`: the raw spelling is relativized twice; the first block is now redundant.
- `db/connection.rs:2019-2021`: the comment that rows older than 7 days "can no longer win the mtime-token comparison" is inaccurate. An old outcome still wins against an older file.
- `supersession_inner` reply (`wisdom_deposit.rs:~2286-2290`): it returns `"pending": true` alongside `"kick": "skipped"` when a staged terminal outcome was applied.
- `wi_a_dispatcher_sites_route_through_kick_decision` is a source-text pin, so spec test (e) "both call sites" has no behavioural coverage.
- `v37_upgrade_gives_a_v36_database_the_staging_table` passes on the ungated DDL alone and does not exercise the stamp gate.

### Checked and found sound

- **V37 migration:** the tail-stamp predicate and ungated DDL are correct, and `migrate` is only reached from read-write opens, so the reaper's `DELETE` is safe.
- **WI-A races:** the stage-then-re-probe closes the stranding window, the mtime token drops stale outcomes in the delete-and-redeposit and failed-seed-retry cases, and the seed-time apply reuses the D5.1 guard.
- **WI-B:** per-proposal eligibility is equivalent to the spec's leg-level wording, because `eligible > 0` still fails an empty leg (`librarian/synthesis.rs:2076`).
- **WI-C:** the read-back matches the ruling, with no signature churn.
- **Clear-vault:** the new table is swept and added to the test's table list.

**Verdict: REQUEST CHANGES — no blockers; fix M1 (carry the privacy marker, add a test) and fold m1, m2 and m4 into the spec Errata, then this is mergeable.**

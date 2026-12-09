**Date:** 2026-12-09
**Status:** Approved (r6; owner approval 2026-12-09; T0→T10 authorized to launch once PR #476 merges)
**Spec:** `specs/2026-12-08-synthesis-ledger-honesty/spec.md` (r7, Reviewed)
**Branch:** none yet. No branch or worktree exists now: the spec
folder lives in the lane scratch workspace, not in the repository. The
implementation branch lands when PR C merges. It carries the spec
folder, this plan, the LEDGER and the code in ONE PR (ONE-PR
lifecycle; repo `AGENTS.md` §Spec workflow). `plan.md` and `LEDGER.md`
are archived in-tree and are NOT deleted pre-merge.
**Priority:** normal
**Plan revision history:**

- **r1** — authored by the fresh authoring run.
- **r2** — folds all 14 Tier-3 findings controller-side, plus the
  owner directives: the T10 rework to the #466 lifecycle; follow-up
  issue #475 filed and wired; the T0 pin re-anchor rule.
- **r3** — folds the DELTA-1 findings: the T0 staging step; the
  LEDGER-tick-per-commit rule; the T10 push and LEDGER-box scoping;
  the build-location stop rules; prose splits.
- **r4** — folds the DELTA-2 findings: the T0 heading and step order;
  the T8 description carrying the OQ-4 rulings and the untyped-exception
  meaning; the T0/T9/T10 tick placement; the §1 count; the T4 reflow;
  the evidence-link rule.
- **r5** — folds the DELTA-3 findings: the T10 staged-change-set
  order (verify, then commit); the three unbacked T0 duties (path
  confirmation, schema-guard name, integration-flag result) as steps
  12–14 with the results commit as step 15; the TS-runner evidence
  wording; the LEDGER T0 line order; two reflows.
- **r6** — owner approval 2026-12-09 (plan r5 + LEDGER approved) plus
  three execution guardrails: the `gh pr ready` and `--merge` hold in
  T10 (the PR stays Draft through the implementation review ladder;
  the flip and the merge wait for owner word); the post-#476
  `cargo fmt` gate; the heavy-build.owner claim/release discipline
  around every cargo gate on the shared warm cache.

# Plan: Honest synthesis outcomes and deposit-ledger states (#331, #396, #442)

This plan orders the work that spec r7 defines. The spec wins on every
detail. INTENT wins on intent. This plan adds no design decision. Each
term keeps its spec §1 meaning.

**Plan-local terms.**

- **Lane** — the implementation agent that executes this plan.
- **Base commit** — the `origin/main` commit that the branch syncs onto
  before task T0.
- **RED** — a new test that fails on the task's parent commit for the
  reason the spec names. The spec states its marks at `fe772f21`. A
  compile failure counts as RED only when the test references a symbol
  that the commit adds.

---

## 1. Implementation prerequisites

The lane must satisfy all seven conditions before it edits any file.

1. **PR C merges first.** PR C is the `cargo fmt` sweep. The lane must
   not create the branch or a worktree before PR C merges. The gate
   comes from spec §9 and the owner ruling on the delivery card.
2. **Sync onto `origin/main`.** The lane must create the branch from, or
   rebase it onto, the newest `origin/main`. The spec pins lines at
   `fe772f21`. After the sync, the lane must re-read each pinned site
   before it edits it (spec §12 item 8).
3. **Not a cargo workspace.** The repository root has no workspace
   manifest. Every cargo command must use
   `--manifest-path src-tauri/Cargo.toml`. All work in this plan is on
   the `src-tauri` side, except the TS (TypeScript) consumers that the
   §6.3 sweep names.
4. **Clippy pre-flight.** The lane must run the clippy gate on the base
   commit before task T1:

   ```sh
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
   ```

   A fresh worktree also needs the gitignored sidecar placeholder, as CI
   creates it (#396 spec §7 item 7). If the base commit shows zero
   findings, the gate is "zero findings". If the base commit shows
   findings, the gate is "no NEW findings". The lane then records the
   base findings in the spec Errata, by lint name and file.
5. **Scratch brains only.** The lane must use scratch brains only
   (INTENT rule 13). It must not open the dogfood or live brain. It
   must not change any dependency version.
6. **One canonical build location.** Before every cargo command, the
   lane exports `CARGO_TARGET_DIR=<repo root>/.cargo-shared-target`
   (absolute path; repo `AGENTS.md`). The pre-flight
   `df -h "$(dirname "$CARGO_TARGET_DIR")"` must show at least 30G
   free. Rust work runs serial, never inside a parallel wave. On a
   linker `Bus error` (signal 7), `ENOSPC` or `os error 122`, the lane
   stops and reports. It never deletes caches to unblock itself. Only
   one target directory may exist.
7. **Gate build discipline (owner directive, 2026-12-09).** Every cargo
   test or clippy gate uses the shared warm cache:
   `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts`. This
   supersedes the AGENTS.md repo-root location for this lane's gates.
   Around every such gate, the lane claims
   `/mnt/kv-work/heavy-build.owner` and releases it immediately after
   the gate. PR D (`#463` + `#464`) runs in parallel with zero file
   overlap, so the claim discipline keeps the cache exclusive. The lane
   keeps `/mnt/kv-work` above the 30 GB floor. The live
   `~/.brain/brain.db` stays untouched. Once PR C (`#476`) merges,
   `cargo fmt --all -- --check` on both cargo manifests is an enforced
   CI gate. The lane runs `cargo fmt` before it pushes each commit, so
   CI never bounces on whitespace.

**Path note.** These full paths come from the controller investigation:
`src-tauri/src/db/connection.rs`, `src-tauri/src/librarian/mod.rs`,
`src-tauri/src/librarian/synthesis.rs`, `src-tauri/src/wisdom_deposit.rs`,
`src-tauri/src/pipeline/mod.rs`. Two more paths are known from the
parent spec: `src-tauri/src/mcp_server.rs` and `src-tauri/tests/pipeline.rs`.
The staged context gives no full path for `tool_dispatch.rs`,
`fs_watcher.rs`, `db/queue.rs` or `db/wisdom.rs`. The lane must confirm
each one in T0 with `rg --files | rg '<name>'`. This plan writes the
unknown ones with an assumed `src-tauri/src/` prefix, marked
"(confirm)". It re-confirms the two parent-spec paths in T0 too, since
they come from an older spec.

**Test-name prefixes.** The spec names some tests. This plan assigns a
prefix to each unnamed test, so each per-commit filter is exact:

| Prefix | Tests | Target |
|---|---|---|
| `v35_` | §7.1 | lib |
| `synth331_` | §7.2 | lib |
| `ledger442_watcher_` | §7.3.2, §7.3.3, §7.3.5–8 (watcher side), §7.4.5 | lib |
| `ledger442_kick_` | §7.3.1, §7.3.5–7 (kick side) | lib |
| `ledger442_race_` | §7.4.1–4, §7.4.6–10 | lib |
| `ledger442_sweep_` | §7.6.1–3 | lib |
| `ledger442_worker_` | §7.3.4 | `--test pipeline` |
| `cadence442_` | §7.5.2, §7.5.3 | `--test pipeline` |

§7.5.4 keeps its spec name, `two_lane_all_dropped_is_bounded_at_two`.
The schema-guard test (§7.1.5) keeps its existing name.

---

## 2. Ordered tasks

Each task T1–T8 is one commit. Each commit must leave the lib tests
and the clippy gate GREEN. Each task commit also carries its LEDGER
tick for that task. The T0 tick lands in the T0 results commit. The T9
tick lands in the T10 commit. The lane writes each RED test first,
runs it, records the RED output in the LEDGER evidence link, then makes
it GREEN.

### T0 — Staging commit, draft PR, pre-flight reads and sweeps

**Scope.** The lane first confirms the prerequisites, then stages the
spec folder and opens the draft PR. It then runs every "before writing
code" check that the spec requires. T0 changes no code. It records its
results in the spec-folder files — this plan (§3 table) and the spec
Errata (§5) — and commits them.

**Steps.**

1. Confirm the prerequisites in §1. Record the base commit hash.
2. Copy the spec folder — `spec.md`, `plan.md`, `LEDGER.md` — from the
   lane scratch workspace into `specs/2026-12-08-synthesis-ledger-honesty/`
   in the repository. Commit it as the first commit. Push and open the
   PR with `gh pr create --draft`.
3. Re-anchor every `.rs` line pin by symbol name against post-PR-C
   `origin/main`. PR C is a `cargo fmt` sweep; it moves lines. The
   spec's pins are `fe772f21` readings. Treat them as symbol addresses,
   never as line addresses after the sync. Record the old → new pin
   map in the T0 evidence.
4. Run the baseline suites on the base commit. Record pass counts:

   ```sh
   cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils --test pipeline --test pipeline_config --test librarian_evidence_e2e --test mcp_write_integration
   ```

5. **§7.5.5 call-site sweep.** Run `rg -n "generate_summary" .`. Confirm
   the D8 caller table:
   - the pipeline worker (`pipeline/mod.rs:342`);
   - the kick-owned lane (`wisdom_deposit.rs:935/:940`);
   - `ct librarian run` (`README.md:242`);
   - the test seams `db/wisdom.rs:1224/1522/1628`.

   Record the trigger of each caller. Confirm by reading that the
   startup reconcile scan reaches synthesis only through the pipeline
   worker. Confirm that its queueing applies the same-hash no-op.
6. **§7.5.6 `Ok`-return census.** Re-read every `return Ok` in
   `generate_summary_inner` and `run_synthesis_with_completer`. Match each
   exit to a row of the §7.5.6 table.
7. **§12 evidence limits.** Read each site that spec §12 items 1–5, 12,
   15 and 16 name. For item 16, list each item kind of
   `validate_llm_output` with the modes that read it. For item 15,
   confirm the refusal path and the `:921` gate, and list every
   `set_kick_state` call that writes `chunked` in the kick-owned lane.
8. **§6.1 index check.** Search the source for index or trigger DDL on
   the table (`rg -n "CREATE (UNIQUE )?(INDEX|TRIGGER)" src-tauri/src`).
   Confirm on a scratch brain built by a test, never on a real brain.
   The inventory shows none.
9. **§6.3 searches.** Run the five searches in §3 of this plan. Record
   each hit.
10. **TS runner.** Identify the existing TS test runner and its exact
   command. Record the command in the T0 evidence (log or PR comment)
   and in the Errata.
11. **§7.1.6 fixture.** Confirm that the deferred-V22 fixture, which
   §7.1.6 relies on, exists in the `connection.rs` test module.
12. **Path confirmation.** Confirm each full path in the §1 path note
   with `rg --files | rg '<name>'`.
13. **Schema-guard name.** Record the fresh-brain schema-guard test
   name for the T1 filter (§7.1.5).
14. **Integration flag.** Confirm that step 4's integration run built
   with `--features test-utils`, and record that result.
15. Commit the T0 results (the §3 table, the Errata, the LEDGER T0
   tick).

**Stop rules.** The lane must stop and report to the owner when:

- the §7.5.5 sweep finds a new production caller or a re-queue loop
  (the D8 bound then fails);
- the §7.5.6 census finds an `Ok` exit that is not in the table or fits
  no class;
- a refused ingest reaches the librarian leg (spec §12 item 15);
- the §12 item 16 read contradicts the D6 mode rule;
- the §7.1.6 deferred-V22 fixture does not exist (T1 needs it);
- another lane took schema slot 35 (then T1 renumbers per §6.1 step 6,
  and the lane records the renumber in the Errata);
- the disk pre-flight shows under 30G free, or a build hits `Bus error`,
  `ENOSPC` or `os error 122` (environment failure; stop and report).

**Risk.** A stale pin after the sync can send an edit to the wrong line.
The lane re-reads each site by symbol name, not by line number.

### T1 — V35 migration (owner pin 1)

**Scope.** Add the `skipped` state to the deposit ledger. Add
`DEPOSIT_LEDGER_SKIPPED_VERSION = 35` as a literal after
`OKF_V03_MIRROR_VERSION` (`connection.rs:1439-1458`). Add the V35 step
after `apply_okf_v03_mirror(conn)` in `migrate()`. Gate the body and the
stamp on `stamped >= 22`. Stamp 35 only when the fresh stamp equals the
preceding tail version, 34 today (§6.1 step 2). Rebuild the table in the
V15 shape (`connection.rs:3832-3875`). The step runs in one
transaction. The rebuild body runs only when the fresh table SQL lacks
`'skipped'` (§6.1 step 4). Copy the column definitions from
`connection.rs:793-800` verbatim, with `path TEXT PRIMARY KEY`
(`connection.rs:793`). Add `'skipped'` to the base DDL at
`connection.rs:790-800`. Add `35` to the schema-guard fresh-brain test.

**Why first.** No writer may emit `skipped` before the CHECK accepts it.
Every later task writes `skipped` or tests a `skipped` row. A writer that
lands before T1 fails the CHECK on every brain.

**Files.** `src-tauri/src/db/connection.rs`.

**Carries.** D1; §6.1 steps 1–6; §6.2; §7.1 tests 1–7.

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils v35_
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils schema_guard
```

The spec marks no RED state for §7.1. The new tests fail on the parent
commit, because `DEPOSIT_LEDGER_SKIPPED_VERSION` and the `skipped`
value do not exist. The lane records the observed state.
The lane must confirm the real schema-guard test name in T0 and use it
as the second filter. The lane builds the V33 and V34 brains with the
existing V33 and V34 test pattern. If none exists, the lane uses the
pre-V35 DDL literal (§7.1 closing note).

**Risk.** The rebuild can drop a column, a constraint or an index. §7.1.1
asserts four-column byte identity. §7.1.7 proves the primary key
survives. T0 step 8 finds any index. If §7.1.6 shows a stamp past an
unrun gated step, the lane fixes the stamp predicate, not the test.

### T2 — Report the silent drops (D7)

**Scope.** Each of the three silent drops pushes one reason to `dropped`
before its `continue`, with the D7 reason text. Add the value-cleaning
helper: remove control characters, truncate to 80 Unicode scalar values,
append `...` on truncation. Record `dropped.len()` at the start of each
proposal. Add `has_mode_eligible_item`. It must use the same mode
test as the item loop in `validate_llm_output`. Push the empty-item
reason only when that proposal added no reason and
`has_mode_eligible_item` finds a mode-eligible item.

**Why before T3.** Ruling 2A says silent drops must become reported drops
first (spec §3). D6 prints `dropped` as the failure text. Without T2, an
all-dropped output of silent drops fails with the fallback text only.

**Files.** `src-tauri/src/librarian/synthesis.rs`.

**Carries.** D7; §7.2 case e (no duplicated empty-item reason, message
byte-identical); §7.2 case g (`dropped` contains the reason); the D6 pin
that every known drop class produces a non-empty reason; §7.2 case h
runs here and must stay GREEN (T3 owns it).

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils synth331_
```

The spec marks no RED state for case g. It fails on the parent commit,
because `dropped` has no reason for the silent drop. The lane records
the observed state. Case e and case h are GREEN before and after. The
unsupported fact `op` site has no excerpt (§12 item 3). The lane locates
it in T0 step 7.

**Risk.** A partial-drop output now prints more stderr lines (spec §10).
Its completion behavior must not change. If case g shows a changed
watermark or a missing proposal, the lane reverts the commit and
re-reads the drop site.

### T3 — Fail all-dropped output (D6, #331)

**Scope.** Replace the branch at `synthesis.rs:1976-1996` with the D6
design shape. Use `has_mode_eligible_item` (added in T2) to compute
`eligible`. The branch fires on
`!dropped.is_empty() || eligible > 0` when `validated` is empty. It
returns through `finish_failed_synthesis` (`synthesis.rs:2115-2132`).
The designed-empty and `{"proposals": []}` path keeps the watermark
stamp at `synthesis.rs:1995`.

**Files.** `src-tauri/src/librarian/synthesis.rs`.

**Carries.** D6; §7.2 cases a, b, c, d, f, h, i; the §7.2 ledger
end-to-end pair (case a through the kick-owned lane ends `failed`; case
a through the watcher-lane failure helper ends `failed`).

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils synth331_
```

Expected RED on `fe772f21`: cases a, b, c, d and i (spec §7.2). Each
returns `Ok` and stamps the watermark today. Cases f and h stay GREEN
before and after. Case e stays byte-identical. The ledger end-to-end
pair uses existing `failed` writers, so it turns GREEN with this commit.

**Risk.** A wrong mode test turns a `Summarize`-mode designed empty into
`failed`, with a repeat LLM cost. Case h guards this. If case h turns
RED, the lane must fix `has_mode_eligible_item`, never the test.

### T4 — Watcher lane: `skipped`, state guard, untyped errors

**Scope.** Change `flip_queued_watcher_row` (`wisdom_deposit.rs:696-742`)
so the gate selects `ingested` or `skipped` (D4). Keep the match logic,
the key forms and the single root resolution unchanged. Widen its select
and update guard to `pending`, `queued_watcher` and `no_ingest_host`
(D5.1 SQL). Log the probe-side read error inside the helper on one
stderr line, and still return `Ok` (D2 stderr rule). Change the worker
`Err` arm (`mod.rs:340-408`, pipeline) to call the failure helper for
every error. It must not gate on a typed `SynthesisFailure`
(OQ-2 ruling A). A watermark-read error keeps today's behavior: the
helper returns `Err`, and the row keeps its state (D4). The worker
still skips the helper when no vault root is configured. When the
ledger write itself fails, print one stderr line and continue. Keep
the #298 journal rule. Update both helper doc comments (D4, D5.1, D9).

**Files.** `src-tauri/src/wisdom_deposit.rs`, `src-tauri/src/pipeline/mod.rs`, `src-tauri/tests/pipeline.rs` (confirm).

**Carries.** D2 (watcher rows); D4; D5.1; OQ-2 ruling A; OQ-4 part 1
ruling A; §7.3.2, §7.3.3, §7.3.4, §7.3.5, §7.3.6 (watcher side), §7.3.7
(watcher side), §7.3.8; §7.4.5.

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils ledger442_watcher_
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils --test pipeline ledger442_worker_
```

Expected RED on `fe772f21`: §7.3.8 (spec: the untyped error leaves the
row at `queued_watcher`). The spec marks no RED state for the other
tests in this commit. The lane records the observed state of each test
on the parent commit in the LEDGER evidence line.

**Risk.** The probe-side file read error must not take the helper's
`Err` path. That path skips the row write and breaks §7.3.6 (spec D2).
The watermark-read (DB) error keeps the helper's `Err` path (D4). The
§7.4.5 fence must show no write to `chunked` or a terminal row. If the
DB-fault companion test of §7.3.8 shows a retry or a panic, the lane
fixes the worker arm before it continues.

### T5 — Kick-owned lane: probe selects `skipped` (D3)

**Scope.** In the kick-owned `Ok` arm (`wisdom_deposit.rs:925-940`), run
the watermark probe before the outcome write. Use the same `model`
binding and the same `doc_key` that the ingest staged. A current
watermark writes `ingested`. Any other result writes `skipped`. Keep the
`Err` arm unchanged. Keep the outcome writes in the `:936/:940` region
and at `wisdom_deposit.rs:955` as plain writes (D3). Apply the D2 stderr
rule for an unreadable file.

**Files.** `src-tauri/src/wisdom_deposit.rs`.

**Carries.** D3 (probe part); D2 (kick rows); §7.3.1; §7.3.5, §7.3.6
and §7.3.7 (kick side).

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils ledger442_kick_
```

Expected RED on `fe772f21`: each §7.3.1 skip class (`index`-mode folder,
chunks-only tier, `wisdom: false` note, supersession deposit, empty
chunk set). Today each ends `ingested`. The real-synthesis case and the
zero-proposal case stay GREEN.

**Risk.** A model string that differs between the stamp and the probe
reads not current and writes a false `skipped`. §7.3.5 pins one model
string per test. The lane must not add an outcome write at the
host-unavailable exit (`wisdom_deposit.rs:921`; D3).

### T6 — Close the fast-failure race (D5.2, D5.3, OQ-4 part 2)

**Scope.** Three changes, all in the kick write sequence (D5.0):

1. **D5.2.** Read the row state inside the `BEGIN IMMEDIATE` transaction
   of the lock-lost write (`wisdom_deposit.rs:794`, via
   `wisdom_deposit.rs:784`). Write nothing on a terminal state. Replace
   the degraded fallback with the D5.2 conditional statement. Read the
   row back after the fallback. Return the state actually on the row.
2. **D5.3.** Make each kick-owned `chunked` write conditional on a
   non-terminal row, with the D5.3 statement. This includes
   `wisdom_deposit.rs:901` and the typed-refusal write at
   `wisdom_deposit.rs:887-901`. It includes every other `chunked` write
   that T0 step 7 lists (spec §12 item 15).
3. **OQ-4 part 2 ruling A.** At the host-unavailable exit
   (`wisdom_deposit.rs:921`), rewrite a non-terminal parked row to
   `no_ingest_host`, guarded as D5.3. Return the state on the row. Do
   not touch the typed-refusal exit (ruling B).

**Files.** `src-tauri/src/wisdom_deposit.rs`.

**Carries.** D5.0 (order kept); D5.2; D5.3; OQ-4 part 2 rulings A and B;
§7.4.1, §7.4.2, §7.4.3, §7.4.4, §7.4.6, §7.4.7, §7.4.8, §7.4.9,
§7.4.10.

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils ledger442_race_
```

Expected RED on `fe772f21`: §7.4.1, §7.4.7 and §7.4.9 (spec §7.4). The
spec marks no RED state for the other §7.4 tests in this commit.
§7.4.10 pins today's refusal shape. It must not change. §7.4.6 is one
of only two lock-held cases. It keeps the #396 budget rule:
`KICK_SERIAL` serializes all kick calls.

**Risk.** A guard on the kick-owned outcome write breaks D3. The lane
must leave the `:936/:940` writes and the `:955` write plain. A
read-back failure must keep the plain write's `Err` behavior (D5.2;
#396 spec §9). If §7.4.6 shows `chunked` inside the lock window, the
D5.0 order is broken; the lane stops and reports.

### T7 — Retry-cadence pins (owner pin 2)

**Scope.** Add the three §7.5 cadence tests with a counting stub
completer that returns all-dropped output. Keep the four existing pins
unchanged (§7.5.1). This task adds no guard. D8 shows that the
two-attempt bound for each content version follows from existing
triggers. The tests pin that bound; no new code enforces it.

**Files.** `src-tauri/tests/pipeline.rs` (confirm).

**Carries.** D8; §7.5.1; §7.5.2; §7.5.3; §7.5.4
(`two_lane_all_dropped_is_bounded_at_two`).

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils --test pipeline cadence442_
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils --test pipeline two_lane_all_dropped_is_bounded_at_two
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils enqueue_modify_indexed_with_diff_hash_flips_to_pending
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils enqueue_modify_indexed_with_same_hash_is_noop
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils status_suppresses_stale_failed_error_after_later_success
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils persistently_failing_doc_is_attempted_once_per_heal_tick
```

The spec marks no RED state for §7.5. The four existing pins must pass
unchanged, and `git diff` must show no edit to their bodies. In
§7.5.4, the test drops the lock guard at the modeled watcher stop point.
The stub returns at once, so the release lands inside the kick's retry
window.

**Risk.** §7.5.4 depends on timing inside the ~2.5 s window. If it is
flaky, the lane fixes the harness order, not the bound. If a count
exceeds the D8 bound, the lane stops and reports to the owner. A
new guard is outside this spec.

### T8 — Documentation and consumer sweep fixes (D9, §6.3)

**Scope.** Apply the D9 text.

The schema comment on `deposit_kick_state` defines all seven states
with the §1 meanings, and matches the OQ-4 rulings:

- a `no_ingest_host` row advances when a generation host is configured
  and synthesis runs (part 1 A);
- the `:921` exit rewrites a parked `chunked` row to `no_ingest_host`
  (part 2 A);
- the typed-refusal `chunked` row does not advance and is a documented
  known gap (part 2 B, follow-up issue #475).

The schema comment and the `wisdom_deposit_status` description
(`mcp_server.rs:332`) both must match the three OQ-4 rulings above,
including the #475 known gap. The description must:

- remove "may remain when synthesis is skipped";
- state that a `queued_watcher` row advances to `ingested`, `skipped`
  or `failed`;
- add the supersession text;
- carry no untyped watcher-lane exception text (OQ-2 ruling A: every
  synthesis error ends `failed`).

The supersession text must say that an agent that reads `skipped` must
not re-deposit the supersession. Apply each "change" hit from
the §3 sweep table: status mapping, `match` arms, serde enums, TS types,
TS badges and CLI readers. Generated TS types change through the Rust
source and a regeneration.

**Files.** `src-tauri/src/db/connection.rs`, `src-tauri/src/mcp_server.rs` (confirm), plus each file that the §3 table marks "change".

**Carries.** D9; §6.3 checklist; §7.6.1–4; spec §10 downgrade record.

**Verification.**

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils ledger442_sweep_
```

The lane runs the TS command recorded in T0 step 10 for each TS file
it changes (§7.6.4). The spec marks no RED state for §7.6.1–4. The lane
records the observed state on the parent commit.

**Risk.** A catch-all arm can hide `skipped` and show it as "unknown" or
"pending". §7.6.1 requires one test for each `match` or enum. No D9 text
may merge the `wisdom_pending` meaning with the ledger state `pending`
(§6.3).

---

## 3. Consumer sweep step (§6.3)

The lane runs these searches verbatim in T0 step 9, and again after T8:

```sh
rg -n "deposit_kick_state" .
rg -n "queued_watcher|no_ingest_host" .
rg -n "set_kick_state|wisdom_deposit_status" .
rg -n "\"(ingested|failed|pending)\"|'(ingested|failed|pending)'" .
rg -n "ts-rs|specta|typeshare" .
```

The fifth search finds a TS type generator (§6.3). The lane records each
hit in this table, one row per hit. The disposition is one of: `change`
(fixed in T8 or an earlier task), `no change` (with the reason), or
`out of scope` (with the reason).

| Search | Hit (`file:line`) | Checklist item | Disposition | Task |
|---|---|---|---|---|
| (filled in T0) | | | | |

Fixed dispositions from the spec:

- **`wisdom_pending`** (`tool_dispatch.rs:1749` to
  `wisdom_deposit.rs:1457`) — `no change`. It does not read
  `deposit_kick_state`. Its "pending" means a deposit that awaits
  librarian evidence, not the ledger state.
- **Outbox** — confirm that no outbox module carries the ledger. Record
  the result in the PR body.

The checklist items map to tasks: Rust schema → T1; Rust writers → T4,
T5, T6; serde enums and `match` arms → T8; `wisdom_deposit_status` → T8;
`wisdom_pending` → no change; status error suppression → T8 (with a
`skipped` row case); TS badges and types → T8; CLI readers → T8;
outbox → PR body.

---

## 4. Review and ship sequence

### T9 — Independent review (no commit unless fixes)

After T8, the lane dispatches an independent reviewer subagent over the
full branch diff against the base commit. The reviewer must:

1. compare the diff with spec r7 and this plan, decision by decision;
2. re-run every suite and gate in §7.7:

   ```sh
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils --test pipeline --test pipeline_config --test librarian_evidence_e2e --test mcp_write_integration
   ```

   plus the TS command from T0 step 10;
3. run `git status --short` and confirm no stray file;
4. adjudicate each deviation from the spec as accepted (recorded in the
   Errata) or rejected (fixed before push).

The lane pushes only after the reviewer reports no open finding.

### T10 — Pre-merge records, then the post-merge status flip

There is no cleanup commit and no scaffolding deletion. `plan.md` and
`LEDGER.md` stay archived in-tree (repo `AGENTS.md` §Spec workflow,
codified by #466).

Before the ready flip (held for owner word; see below), the lane
stages one pre-merge change set that:

1. Copies each durable record from this plan into the spec Errata (§5).
2. Writes the `docs/ROADMAP.md` done mark for this step, with its dated
   done mark. The ROADMAP mark never lands in the post-merge
   follow-through commit.
3. Sets the LEDGER in-flight line to: "nothing — awaiting merge; the
   card or the orchestrator owns the post-merge status flip."

The lane runs `git status --short` and the clippy gate on the staged
tree. The T9 reviewer confirms the Errata entries. The lane then
commits the change set with the T9 and T10 ticks and pushes it.

**Ready hold (owner directive, 2026-12-09).** The lane keeps the PR in
Draft through T9, T10 and the implementation review ladder. The
`draft → ready` flip and the `--merge` stay strictly held for owner
word. They wait for the implementation review ladder to converge and
CI to go green. The lane must not run `gh pr ready` or merge on its
own.

The PR body carries:

- the outbox result (§6.3);
- the glossary proposal for the new §1 terms (spec §1);
- the downgrade behavior record (spec §10);
- the two-machine benchmark result or the owner waiver (spec §11).

After merge, a follow-through commit lands directly on `main`. It
touches spec-folder status lines only. It flips the status to
`Implemented`, citing the merge commit. The post-merge flip is not a
LEDGER box; the card tracks it. The orchestrator owns it when the
lane's session has ended.

---

## 5. Errata discipline

Every measurement record that the test plan promises lives in the spec
Errata. This plan and the LEDGER stay archived in-tree, but they are
scaffolding, never the durable home. The Errata must hold:

- the base commit hash and the clippy baseline (§1 condition 4);
- the §7.5.5 caller table with triggers;
- the §7.5.6 census result;
- the §12 evidence-limit results, item by item;
- the final §3 sweep table;
- the downgrade record: how an older `wisdom_deposit_status` shows an
  unknown state (spec §10);
- the two-machine benchmark result or the owner waiver (spec §11);
- any V35 slot renumber (§6.1 step 6);
- each deviation that T9 accepted.

---

## 6. Rejected alternatives

**Land D6 before D7.** We rejected this order. Ruling 2A requires
reported drops first (spec §3). D6 without D7 fails silent-drop outputs
with the fallback text only.

**Put the migration after the writers.** We rejected this order. A
writer that emits `skipped` before T1 fails the CHECK on every brain.

**One commit for all ledger changes.** We rejected it. Separate commits
for the watcher lane (T4), the kick lane (T5) and the race (T6) keep each
RED set independently testable.

**Add a retry guard in T7.** We rejected it. D8 states that no new guard
is necessary. T7 pins the existing bound with tests.

**Keep the sweep dispositions only in this plan.** We rejected it. The
plan is scaffolding that stays archived in-tree, not an authority. T10
copies the final table to the Errata.

---

## 7. Open items

1. **Full paths not staged.** The context gives no full path for
   `tool_dispatch.rs`, `fs_watcher.rs`, `db/queue.rs` or `db/wisdom.rs`.
   T0 confirms them. It re-confirms the two parent-spec paths
   (`src-tauri/src/mcp_server.rs`, `src-tauri/tests/pipeline.rs`).
2. **TS test runner.** The spec names no TS command. T0 step 10
   records it. The plan cannot give an exact TS command before then. If
   the §3 sweep finds a TS type generator, T0 step 10 also records the
   exact regeneration command.
3. **Follow-up issue for the refusal gap.** Filed as #475 on
   2026-12-09 with owner authorization (recorded in-thread and on the
   delivery card). Spec §12 ruling B cites it. T8 cites its number in
   the D9 known-gap text.
4. **Schema-guard test name.** The spec does not name the fresh-brain
   schema-guard test. T0 records its name for the T1 filter.
5. **Integration feature flag.** The #396 gates pass `--features
   test-utils` to the lib run. The integration targets may not need it.
   This plan passes it to every run; T0 confirms that the integration
   targets build with it.
6. **Two-machine benchmark (spec §11).** The lane cannot produce the
   two-machine benchmark alone. The owner must supply a second machine
   or record a waiver before T10. T10 needs one of the two for the PR
   body.
---

## 8. T0 results (recorded 2026-12-09, CT kanban 1)

**Base commit.** `origin/main` = `13cd614e` (post-#476 fmt-clean, includes
the #476 spec follow-through). Worktree
`curated-thoughts-prE`, branch `pr-e-synthesis-ledger-honesty`.
First commit `24d6266f` (this folder). Draft PR: **#477**.

**Prerequisites (§1).** All seven confirmed. #476 MERGED (11:59:55Z);
branch cut from post-#476 `origin/main`; not a workspace; clippy
pre-flight below; scratch brains only; gate build discipline per owner
directive 2026-12-09; fmt gates live in `ci.yml:114-117` (both
manifests).

**Pin re-anchor map (`fe772f21` → `13cd614e`, by symbol).**

| Pin (old) | New | Note |
|---|---|---|
| `wisdom_deposit.rs:298` | `:298` | unchanged |
| `wisdom_deposit.rs:615` pending seed | `:612` | −3 (fmt) |
| `wisdom_deposit.rs:634-644` failure helper | `:631-` | −3 |
| `wisdom_deposit.rs:645-668` success twin | `:648-` | −3 |
| `wisdom_deposit.rs:696-742` `flip_queued_watcher_row` | `:693-` | −3 |
| `wisdom_deposit.rs:784` probe write | `:781` | −3 |
| `wisdom_deposit.rs:794` fallback write | `:791` | −3 |
| `wisdom_deposit.rs:817-866` lock retry + kick body | `:812-` | `run_kick_with` def |
| `wisdom_deposit.rs:887-901` refusal region | `:884-898` | downcast `:891`, chunked write `:898` |
| `wisdom_deposit.rs:901` | `:898` | −3 |
| `wisdom_deposit.rs:921` no-host gate | `:918` | −3 |
| `wisdom_deposit.rs:925-940` outcome match | `:920-937` | ingested `:933`, failed `:937` |
| `wisdom_deposit.rs:955` outer failed | `:952` | −3 |
| `wisdom_deposit.rs:1077-1083` seed | `fn initial_kick_state` `:1071` | |
| `wisdom_deposit.rs:1457` `dispatch_wisdom_pending` | `:1444` | |
| `wisdom_deposit.rs:3925` status-suppression test | `:3919` | |
| `librarian/synthesis.rs:1976-1996` all-dropped region | `:1965-2000` | `validated.is_empty()` `:1965`, stamp `:2000` |
| `librarian/synthesis.rs:2115-2132` typed failure return | `finish_failed_synthesis` `:2125`; struct `:151` | |
| `librarian/synthesis.rs` D7 silent drops | reasons `:1143/:1202/:1228`; unsupported-op `_ => {}` catch-all `:1298` | item 3 site |
| `db/connection.rs:790-800` CHECK DDL region | `:774-` | −16 |
| `db/connection.rs:1439-1458` version literals | `:1436-` | `OKF_V03_MIRROR_VERSION` `:1454` |
| `db/connection.rs:3832-3875` V15 shape | comment `:3863`; test `v15_rebuild_…` `:3910` | |
| `pipeline/mod.rs:342` worker arms | `:342` | unchanged |
| `pipeline/mod.rs:340-408` Err arm | `:340-` | unchanged |
| `fs_watcher.rs:58-74` session-long lock | **moved**: `watcher/fs_watcher.rs:208` struct, `:222` acquire | directory module now |
| `mcp_server.rs:332` status description | `:332` | unchanged; old text confirmed verbatim |
| `tool_dispatch.rs:1749` dispatch | `:1749` | unchanged |
| `db/queue.rs:1253-1300` same-hash tests | `:1248-` | −5 |
| `README.md:242` | `:242` | unchanged |

**Baselines (§1 condition 4 + step 4).** Clippy pre-flight:
**zero findings** (gate = "zero findings"; `CLIPPY_RC=0`). Lib:
2360 passed / 4 failed / 2 ignored — the 4 are exactly the wiki-known
parallel-run flake set (`outbox::sync_batch_tests` ×3,
`strict_embed_command_tests::search_vault_returns_exactly_the_refusal_constant`,
issue #178 family). Canonical serial receipt: **8 passed / 0 failed**
(`--test-threads=1`). Effective lib baseline GREEN. Integration:
**31 passed / 0 failed**. Logs: `prE-t0-logs/` (mirrored to the
`t_925495e1` card workspace).

**§7.5.5 caller sweep.** Production callers confirmed: pipeline worker
(`pipeline/mod.rs:342`), kick-owned lane (`wisdom_deposit.rs:933/:937`),
`ct librarian run` (`tools/src/cmds.rs:1304`; `README.md:242`), test
seams `db/wisdom.rs:1232/:1528/:1634` (was `:1224/:1522/:1628`). The
startup reconcile scan reaches synthesis only through the pipeline
worker; the same-hash no-op is pinned by
`enqueue_modify_indexed_with_diff_hash_flips_to_pending`
(`db/queue.rs:1248`) and `enqueue_modify_indexed_with_same_hash_is_noop`.
No new production caller; no re-queue loop.

**§7.5.6 `Ok` census.** `generate_summary_inner` (`mod.rs:314`): 5
exits (`:324`, `:334`, `:345`, `:354`, `:441`) — the five
deliberate-skip rows, +9. `run_synthesis_with_completer`
(`synthesis.rs:1633`): 5 exits — `:1788` clean-watermark gate,
`:2001` trigger vanished, `:2011` failure-with-vanished-source,
`:2088` evidence-vanished continue, `:2135` success. Every exit
matches a table row. No unclassified exit; no stop.

**§12 evidence-limit reads.** Items 1, 2, 3, 4, 5, 12, 15, 16 all
verified by reading: empty-`validated` guard `:1965` with stamp `:2000`
(item 1); candidate-gate drop + `continue` ~`:1147` (item 2);
unsupported-op silent drop `_ => {}` `:1298` (item 3); hub-target /
area-carrier drops carry reasons `:1202/:1228` (item 4);
`validate_llm_output(raw: &LlmSynthesisOutput)` `:1103` (item 5);
watermark gate `if !force` `:1771` + `is_doc_clean` `:1782` (item 12);
refusal downcast `:891` → chunked NULL-error write `:898` → `Ok`,
`:918` gate no ledger write, outer failed `:952`, and the only kick
`chunked` write site is `:898` (item 15); the fact/edge/task loop is
gated by `if mode == SynthesisMode::Synthesize` `:1180` — only
Synthesize (item 16).

**§6.1 index check.** No index or trigger DDL on `deposit_kick_state`
(source hits only in `outbox/postgres.rs:34/:40` and
`librarian/synthesis.rs` test triggers on `contradiction_log`). The
scratch-brain confirm lands with the T1 tests.

**§6.3 searches (hits recorded).** `deposit_kick_state`:
`wisdom_deposit.rs` (27), `db/queries.rs` (8), `db/wisdom.rs` (7),
`db/connection.rs` (3), `librarian/synthesis.rs` (1),
`tests/areas_carrier.rs` (5), `tests/pipeline.rs` (2).
`queued_watcher|no_ingest_host`: `pipeline/mod.rs`, `mcp_server.rs`,
`db/connection.rs`, `wisdom_deposit.rs`, `db/queries.rs`, `db/wisdom.rs`.
`set_kick_state|wisdom_deposit_status`: `search/mod.rs`,
`tool_dispatch.rs`, `mcp_server.rs`, `librarian/supersession.rs`,
`librarian/synthesis.rs`, `wisdom_deposit.rs`. Quoted literals: 12 files
(`proposals_api.rs`, `db/proposals.rs`, `tool_dispatch.rs`,
`db/commit.rs`, `okf/task_file.rs`, `db/queries.rs`,
`db/proposals_review.rs`, `db/queue.rs`, `wisdom_deposit.rs`,
`pipeline/watchdog/sweep.rs`, `db/entities.rs`, `pipeline/mod.rs`).
The T8 disposition table fills from these.

**TS runner (step 10).** `vitest run` (root `package.json` "test").

**§7.1.6 fixture (step 11).** EXISTS: rootless-open V22 deferral
mechanism confirmed (`connection.rs:763`, `:846`, `:1258`, `:1418`);
fixture test `v25_never_stamps_past_deferred_v22` (`:6186`). Stop rule
not triggered.

**Path confirmations (step 12).** `tool_dispatch.rs` ✓, `db/queue.rs` ✓,
`db/wisdom.rs` ✓, `mcp_server.rs` ✓, `tests/pipeline.rs` ✓;
`fs_watcher.rs` confirmed at its new home `src-tauri/src/watcher/fs_watcher.rs`.

**Schema-guard test names (step 13).** Fresh-brain guard:
`verify_passes_on_fresh_rooted_file_brain` (`db/schema_guard.rs:408`)
and `verify_passes_on_fresh_v7_database` (`:445`). V34 stamp-tail
literal assertion: `connection.rs:3972`. The T1 `v35_` tests are new
names; the slot-35 literal pins to the fresh-brain guard.

**Integration feature flag (step 14).** The four integration targets
build and pass with `--features test-utils` (31/0). Flag confirmed.

**Stop rules.** None triggered.

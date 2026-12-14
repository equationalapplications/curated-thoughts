**Date:** 2026-12-08
**Status:** Implemented (r7; owner rulings on OQ-2 and OQ-4 folded,
2026-12-09; the ready-state review ladder converged — T1.5 three rungs
+ T3 Opus effort medium + T4 Fable effort high, the last APPROVE WITH
NITS with every before-merge finding folded or recorded in the
Errata (14)–(21); merged 2026-12-09 as PR #477, commit 7c971a4a5f)
**Branch:** `pr-e-synthesis-ledger-honesty` (PR #477; authored in
scratch, archived in-tree with the implementation PR)
**Priority:** normal

# Spec: Honest synthesis outcomes and deposit-ledger states (#331, #396, #442)

**Issues closed:** #331 (all-dropped synthesis output reads as success),
#442 (honest ledger states for skip-class deposits; lane asymmetry;
fast-failure race). This spec also closes the D3 deliberate gap of the
merged #396 spec (`specs/2026-12-04-396-kick-ledger-advance/spec.md`).

**Owner rulings:** `1A, 2A`, plus the race-fix ruling (Kurt, 2026-12-08,
recorded verbatim in §3), plus the OQ rulings (Kurt, 2026-12-09): OQ-2 →
A, OQ-4 part 1 → A, OQ-4 part 2 → A on `:921` and B on `:887-901`
(recorded in §3 and §12).

**Code base:** `origin/main` = `fe772f21` (release 3.35.2). Every
`file:line` pin in this spec comes from one of three controller-verified
sources: the excerpt inventory for this lane, the receipts in the cycle-2
dispositions, or the receipts in the Fable gate 1 dispositions. Section 12
lists each claim that these sources do not fully show.

**Revision:** r7 (current). Revision r7 folds the owner rulings on OQ-2
and OQ-4 (Kurt, 2026-12-09) controller-side, with no paid review rung.
OQ-2 ruling A writes `failed` for every watcher-lane synthesis error,
with the error reason in `error` and a best-effort write when the error
itself is a DB fault, so `queued_watcher` is strictly transient with zero
exceptions (D2, D5.1, §7.3, §12). OQ-4 part 1 ruling A lets the outcome
writes advance `no_ingest_host` rows (D5.1). OQ-4 part 2 takes ruling A
for the host-unavailable exit (`:921`), which rewrites a non-terminal
parked row to `no_ingest_host`, and ruling B for the typed ingest
refusal (`:887-901`), which stays a documented known gap with
follow-up issue #475 (D3, D5.3, §7.4, §7.5.6, §12). The controller verified
at `origin/main` (`eee4cbbb`) that the refusal path is not an
error-returning refusal: it downcasts `IngestRefused` to `Ok` and writes
`chunked` with a NULL `error` (`wisdom_deposit.rs:901`), so ruling B
applies strictly. The Fable gate 1 (Tier 4) returned REQUEST CHANGES with
2 MAJOR and 7 MINOR findings. Revision r4 folds all of them as the
controller dispositions direct. MAJOR-1: only kick-owned outcome writes
may replace a terminal state; the `chunked` write and other ingest-leg
writes are conditional (§1, D3, D5.3, §7.4.7). MAJOR-2 (partial): the
host-unavailable exit writes no outcome (D3), OQ-4 covers the parked
`chunked` row, and an `Ok`-return census joins §7.5.6. MINOR-1: the
guarded kick returns the state on the row (D5.2, §7.4). MINOR-2: the
watcher lock is session-long (D5.0, D8, §7.5.4). MINOR-3: the V35 stamp
needs a fresh stamp of 34 (§6.1, §7.1.6). MINOR-4: supersession wording
(D9, §7.6). MINOR-5: rejected values are truncated and cleaned (D7,
§7.2). MINOR-6: the discriminator counts only mode-eligible items, and
the byte-identical claim is scoped (D6, D7, §7.2). MINOR-7: the §6.3(c)
citation moves to the areas spec (§3), the D5 fence wording is
reconciled, and `wisdom_pending` joins §6.3. §10 states the downgrade
behavior.

**Revision history (r2–r6).** Cycle 2 (Tier 3) returned REQUEST CHANGES with 5 MAJOR
and 5 MINOR findings. Revision r2 folds all of them as the controller
dispositions direct: M1 (D8 bound, §7.5), M2 (§6.1 V22 gate, §7.1), M3
(§1 terms, D5.0, §7.4.6), M4 (OQ-4), M5 (D9), m1 (OQ-1 and OQ-3
closed, D8), m2 (§1, D1, D2 stderr rule, §7.3), m3 (§6.1, §7.1), m4
(§3), m5 (§6.3). Cycle 3 (Tier 3 delta) returned APPROVE WITH NITS with
two MINOR nits. Revision r3 applies both controller-side: the §7.5.4
two-lane test setup (the watcher-lane attempt itself holds the lock; the
stub returns immediately, so the release lands inside the kick's retry
window) and the D2 stderr routing rule (the probe-side read error logs
inside the helper, which still returns `Ok` and writes `skipped`). The
T4 Fable gate (cycle 1) returned REQUEST CHANGES with 2 MAJOR and
7 MINOR findings; revision r4 folds all of them (terminal-state guard on
kick `chunked` writes, the `:921` exit exclusion, OQ-4 in two parts, the
session-long watcher lock, the preceding-tail stamp predicate, the
mode-eligible discriminator, D7 truncation, the `Ok` census, and the
citation fixes). The Fable delta returned APPROVE WITH NITS; revision r5
applies its two text-level MINORs and four nits controller-side (r5 note: the
`carries` definition and the `!dropped.is_empty() || eligible > 0`
discriminator, the refused-ingest parked row under OQ-4 part 2, the
three-exit census list, the guard-any-`chunked`-write lane instruction,
the seed exemption from the terminal-state rule, and the §7.5.4
assertion pointer. Revision r6 applies the Opus delta tail's three
one-line residuals controller-side: D9 and §8 name both parked exits,
the OQ-4 part 2 caveat keeps the true refusal error when a rewrite runs,
and the header gains this revision history. The owner's 2026-12-09
rulings supersede that caveat: the refusal exit takes ruling B, so no
refusal rewrite exists.

---

## 1. Terms

This section defines each term on first use. Each term keeps this one
meaning in the whole document. The implementation PR proposes the new
terms for the EA glossary.

- **Deposit ledger** — the `deposit_kick_state` table. It has one
  **ledger row** for each deposit path.
- **State** — the value of the `deposit_kick_state.state` column.
- **Terminal state** — `ingested`, `skipped` or `failed`. Only a
  kick-owned outcome write may replace a terminal state (§4 D3). No other
  kick write may replace it (§4 D5.2, D5.3). The deposit-time seed is not
  subject to this rule: a new deposit of the same path starts a new row
  lifecycle (§4 D5.0 step 1).
- **`chunked`** — the kick-owned lane finished its ingest leg
  (`wisdom_deposit.rs:901`). The librarian leg is still to run, or the
  librarian host was unavailable (`wisdom_deposit.rs:921`). At the
  host-unavailable exit, the kick returns without a synthesis attempt and
  writes no outcome. OQ-4 part 2 ruling A rewrites that parked row to
  `no_ingest_host`. A typed ingest refusal records `chunked` with a NULL
  `error`: the code downcasts `IngestRefused` to `Ok` and calls
  `set_kick_state(..., "chunked", None)` (`wisdom_deposit.rs:887-901`,
  verified at `origin/main` `eee4cbbb`). OQ-4 part 2 ruling B leaves that
  row parked as a documented known gap with follow-up issue #475. Any
  other ingest-leg failure aborts the
  kick before the librarian leg. The outer handler then writes `failed`
  (`wisdom_deposit.rs:955`). §12 item 15 records this reading. Only the
  kick-owned lane writes `chunked`.
- **`no_ingest_host`** — the seed state when no generation host is
  configured at deposit time (`initial_kick_state`,
  `wisdom_deposit.rs:1077-1083`). Only the seed writes it. Nothing drives
  the row again automatically. OQ-4 part 1 ruling A lets the outcome
  writes advance this row once synthesis runs.
- **Kick** — the deposit-time request that asks CT to ingest the new file
  (`run_kick_with`).
- **Kick-owned lane** — the path where the kick holds the vault lock and
  calls `generate_summary` itself.
- **Watcher lane** — the path where the kick loses the vault lock to a
  running watcher. The pipeline worker then calls `generate_summary` and
  owns the outcome.
- **Synthesis attempt** — one call of `generate_summary` for one document.
- **Watermark** — the `documents.synth_hash` and `documents.synth_model`
  stamp that the librarian writes after a completed synthesis.
- **Current watermark** — a watermark that certifies the bytes now on
  disk under the active model. The check hashes the disk bytes with
  `crate::hasher::hash_bytes`, as the #396 helpers do.
- **Watermark probe** — the check that answers "is the watermark current".
- **Skip class** — a document that the librarian processes without
  synthesis. Either the librarian deliberately skips it, or its source is
  no longer present. The attempt returns `Ok`, writes no current
  watermark and extracts no facts.
- **Outcome write** — a write of `ingested`, `skipped` or `failed` to a
  ledger row after a synthesis attempt. The kick's outer failure write
  (`wisdom_deposit.rs:955`) is also an outcome write.
- **Mode-eligible item** — an item kind that `validate_llm_output` reads
  in the current synthesis mode. The fact, edge and task loop runs only in
  `Synthesize` mode. So in `Summarize` mode, fact, edge and task items are
  not mode-eligible. A proposal that carries only such items is a designed
  empty, not a drop. A proposal CARRIES a mode-eligible item when the raw
  proposal has a field of a mode-read kind, blank or not — a blank field
  counts as carried; only a missing field does not.
- **Dropped item** — an LLM (large language model) proposal or fact item
  that `validate_llm_output` removes.
- **Reported drop** — a dropped item whose reason is pushed to the
  `dropped` list.
- **Silent drop** — a dropped item removed with a plain `continue` and no
  reason.
- **All-dropped output** — LLM output that is schema-valid, has one or more
  proposals with a mode-eligible item, and has zero validated proposals.

---

## 2. Problem

Four linked defects make the deposit ledger or the watermark say something
that did not happen. INTENT rule 3 requires an honest deposit status.
INTENT rule 14 forbids silent failure.

### 2.1 Defect A (#331): all-dropped output reads as success

`validate_llm_output` returns the validated proposals and the reported
drop reasons (`synthesis.rs:1101-1118`). Some drops are silent:

- A proposal that targets an unknown, non-hub `existing_id` ends in a
  plain `continue` (`synthesis.rs:1148-1170`).
- A proposal whose items are all empty ends in
  `if items.is_empty() { continue; }` (`synthesis.rs:1349-1372`).
- An unknown or unsupported fact `op` is dropped without a reason. The
  controller investigation records this drop. The inventory has no
  excerpt for it (§12).

A proposal with zero items yields no validated bundle
(`synthesis.rs:1349-1372`). So `validated` is not one-to-one with the raw
proposals.

When `validated` is empty, the code fails the attempt only when an area
vocabulary drop is present (`synthesis.rs:1976-1996`). Every other
all-dropped output calls `write_synth_watermark` and returns `Ok(())`.
The kick then records `ingested` with zero facts. Later
`ct librarian run` passes skip the document because the watermark is
current. The model misread the document, but the brain records "nothing
to extract".

### 2.2 Defect B (#442 item 1): skip-class deposits get no honest state

The ledger CHECK allows six states: `pending`, `chunked`, `ingested`,
`failed`, `no_ingest_host` and `queued_watcher` (`connection.rs:790-800`).
No state means "the librarian deliberately did not synthesize this
deposit".

`generate_summary_inner` returns `Ok(())` without synthesis on these skip
paths (`librarian_mod.rs:311-350`):

- an `index`-mode folder;
- a tier that skips fact extraction (`chunks-only` or `none`);
- a note that declares `wisdom: false`;
- a supersession deposit, which goes to the fixed rules, not to synthesis.

Two more `Ok` paths write no watermark:

- an empty chunk set (`librarian_mod.rs:431-437`; see §12 for the limit
  of this excerpt);
- a source that vanished during synthesis, on the success path
  (`synthesis.rs:1998-2006`) and on the failure path
  (`synthesis.rs:2115-2132`).

The #396 watcher-lane success helper writes only on a current watermark
(`wisdom_deposit.rs:645-668`). So in the watcher lane, every skip-class
deposit keeps `queued_watcher` forever. The #396 spec chose this gap on
purpose (its D2 and D3) and moved it to #442.

### 2.3 Defect C (#442 item 2): the two lanes disagree on success

The kick-owned lane writes `ingested` for every `Ok` from
`generate_summary` (`wisdom_deposit.rs:925-940`). That includes all skip
classes. The watcher lane writes `ingested` only on a current watermark
(`wisdom_deposit.rs:645-668`). The pipeline worker comment states the same
rule: "`Ok` includes skip paths" (`mod.rs:340-408`, pipeline).

So one skip-class deposit reads `ingested` when its kick held the lock.
The same deposit reads `queued_watcher` when the watcher lane handled it.
The state depends on lock timing, not on what the librarian did.

### 2.4 Defect D (#442 item 3): a fast watcher failure is lost

Both watcher-lane helpers go through `flip_queued_watcher_row`
(`wisdom_deposit.rs:634-644`, `wisdom_deposit.rs:645-668`). That helper
selects only rows in `queued_watcher`. Its `UPDATE` also requires
`state = 'queued_watcher'` (`wisdom_deposit.rs:696-742`).

The kick writes `queued_watcher` only after its lock-retry loop ends. The
#396 spec measures that window at about 2.5 s. This sequence loses the
failure:

1. The deposit seed writes `pending` (`wisdom_deposit.rs:615`). The kick
   then starts its lock-retry loop (`wisdom_deposit.rs:817-866`).
2. The watcher synthesizes the deposit and gets a `SynthesisFailure`.
3. `mark_watcher_lane_synthesis_failed` finds no `queued_watcher` row and
   updates 0 rows.
4. The kick leaves the loop and writes `queued_watcher`.
5. No later event reports the failure. The row reads `queued_watcher`
   forever.

A skip-class deposit has the same exposure after this spec adds
`skipped`. A skip outcome that arrives while the row is `pending` is lost
the same way.

---

## 3. Owner rulings (settled)

The owner ruled on 2026-12-08 (Discord thread 1574816807137841193,
message 1579938370228981763). The ruling text, verbatim:

> **`1A, 2A`** — both recommendations approved, including the fast-failure
> race fix (`pending` → `failed` guard + kick write never overwriting
> terminal states `ingested`/`skipped`/`failed`) and keeping partial-drop
> runs + genuinely empty `{"proposals": []}` behavior unchanged.

The owner ruled on the open questions on 2026-12-09 (same thread,
message 1580179551378477168). The ruling text, condensed verbatim:

> **`OQ-2 → A`** — align the watcher lane with the kick lane: write
> `failed` (with the error reason in `error`, best-effort if the error
> itself is a DB fault) on every watcher synthesis error, not just a
> typed `SynthesisFailure`, so `queued_watcher` is strictly transient
> with zero exceptions.
>
> **`OQ-4` part 1 `→ A`** — allow outcome writes (`ingested`, `skipped`,
> `failed`) to advance `no_ingest_host` rows too, so deposits made
> before a generation host was configured resolve honestly once
> synthesis runs.
>
> **`OQ-4` part 2 `→ A` on `:921` (no librarian host), `B` on
> `:887-901` (typed ingest refusal)** — the host-unavailable exit
> rewrites `chunked` to `no_ingest_host`; a refusal is never mislabeled
> as `no_ingest_host` (that would make the `status` column lie to any
> caller checking status without parsing `error`). The refusal row
> stays a documented known gap with a follow-up issue for
> refusal-state semantics.

These decisions are settled. This spec does not reopen them.

**Ruling 1A — honest skip state, both lanes aligned.** A V35 migration
widens the `deposit_kick_state.state` CHECK with `skipped`. Both lanes use
the watermark rule. A real synthesis records `ingested`. A deliberate skip
records `skipped`. `queued_watcher` is only a transient state.
Tradeoff accepted: a schema migration and a sweep of every ledger-state
consumer.

**Ruling 2A — all-dropped output fails the attempt.** An all-dropped
output returns a typed `SynthesisFailure`. It writes no watermark. The
ledger records `failed` with the drop reasons. Silent legacy drops must
become reported drops first, to match the reporting rule in §6.3(c) of
the areas spec (`specs/2026-11-14-areas/spec.md`). `{"proposals": []}`
stays `Ok` and stamps the watermark. Partial-drop outputs keep today's pinned completion behavior.
Tradeoff accepted: a document that the model misreads again and again
costs LLM calls on later triggers. §4 D8 states the normative bound: at
most two attempts for each content version of a deposit, plus one for
each human-started pass.

**Race-fix ruling.** The failure outcome write must reach `pending` rows.
The kick's own write must never replace a terminal state (`ingested`,
`skipped`, `failed`). This spec applies that rule to every kick write
except the kick-owned outcome write. The outcome write reports a newer
synthesis attempt, so it may replace a terminal state (D3, per the
controller's MAJOR-1 disposition).

**Owner verification pins** (folded into §6 and §7):

1. A migration test covers `V33 → V35` and `V34 → V35`, with existing
   ledger rows intact through the multi-step boot. A consumer sweep covers
   every Rust, TypeScript (TS) and MCP (Model Context Protocol) reader of
   the ledger state.
2. The spec states how re-synthesis is scheduled for an un-watermarked
   `failed` document. It proves that no lane can enter a retry loop. D8
   bounds the automatic attempts at two for each content version.

**Owner-ruled out of scope:** #351, #422, and any change to the
partial-drop policy (§9).

---

## 4. Approach

### D1 — Add the `skipped` state (V35)

A new migration step at schema version 35 rebuilds `deposit_kick_state`
with this CHECK:

```sql
CHECK(state IN ('pending','chunked','ingested','failed',
                'no_ingest_host','queued_watcher','skipped'))
```

The base DDL (data definition language) at `connection.rs:790-800` gains
the same `'skipped'` value. A fresh brain then creates the widened table
directly. §6 gives the migration mechanics.

`skipped` means: the librarian processed the deposit without synthesis
and extracted no facts. Either the librarian deliberately skipped it, or
its source was no longer present. INTENT rule 3 calls a deposit pending
"until it has been processed". A `skipped` deposit is processed, so it is
no longer pending. It is also not `ingested`, because no synthesis ran.

The deposit ledger already holds CT-local states, such as
`queued_watcher` and `no_ingest_host`. `skipped` extends that local
vocabulary. It changes no memory-engine state, so INTENT rule 12 is not
engaged.

### D2 — One outcome rule for both lanes

Both lanes map a synthesis attempt to a state with one rule:

| Synthesis attempt result | Watermark probe | State |
|---|---|---|
| `Ok(())` | current | `ingested` |
| `Ok(())` | not current | `skipped` |
| `Err` with a typed `SynthesisFailure` | not run | `failed`, `error` = the failure text |
| `Err` of any other type (untyped) | not run | `failed`, `error` = the error text (OQ-2 ruling A) |

Amendment (WI-D, #483, owner ruling a): no-host routes to `no_ingest_host` in BOTH lanes; genuinely untyped provider errors during a configured attempt still land `failed`.

The watermark probe is the #396 probe without change. It hashes the disk
bytes with `crate::hasher::hash_bytes`. It calls `any_document_clean`
under the exact model string that the lane passed to `generate_summary`
(`wisdom_deposit.rs:645-668`). An unreadable file reads as not current.

OQ-2 ruling A adds the untyped `Err` row for the watcher lane. The
kick-owned lane already wrote `failed` for every error. When the error
itself is a DB fault, the `failed` write is best-effort: the lane
attempts it once and surfaces the fault on stderr rather than
crash-looping on a broken ledger. A DB fault is an infrastructure
failure, not a deposit outcome. Every synthesis error that reaches an
outcome decision writes `failed`, so `queued_watcher` stays strictly
transient with zero typed-error exceptions.

**Unreadable file: stderr rule (normative).** When the probe cannot read
the file, it reads not current, and the lane writes `skipped`. The lane
must then print one stderr line that names the path and the read error.
This rule applies to both lanes. Today the watcher-lane gate returns
`Ok(false)` for an unreadable file (`wisdom_deposit.rs:645-668`), so the
worker prints nothing. The worker prints `kick ledger write failed` only
when the helper returns `Err`, for example on a watermark-read error
(`mod.rs:340-408`, pipeline). §7.3 pins the stderr line. The probe-side
read error is logged INSIDE the helper, which still returns `Ok` and
writes `skipped`. The implementation must not route this stderr line
through the helper's `Err` path: that path makes the worker print
`kick ledger write failed` and skip the row write, which breaks §7.3.6.

**The rule holds in every folder mode.** `write_synth_watermark` is
defined at `synthesis.rs:1564`. It has exactly two call sites, both in
`run_synthesis_with_completer`, and neither depends on the folder mode:
the empty-`validated` branch (`synthesis.rs:1995`) and the success path
after all bundles commit (`synthesis.rs:2089`). So a `summarize`-mode
attempt that completes reads `ingested`. A `summarize`-mode skip path
reads `skipped`.

A zero-proposal synthesis stamps the watermark (#298 D4 pin, cited in the
#396 spec D1). So `{"proposals": []}` still reads `ingested`. A
partial-drop output stamps the watermark, so it also reads `ingested`.
An all-dropped output returns a `SynthesisFailure` under D6, so it reads
`failed`.

The kick-owned lane writes `failed` for every error today. The watcher
lane writes `failed` only for a typed `SynthesisFailure`. OQ-2 ruling A
aligns the lanes: the watcher lane writes `failed` for every synthesis
error (D2).

### D3 — Align the kick-owned lane

The kick-owned lane today writes `ingested` for every `Ok`
(`wisdom_deposit.rs:925-940`). Under this spec, the `Ok` arm runs the
watermark probe first. The probe uses the same `model` binding that the
lane passes to `generate_summary`. It uses the same `doc_key` that the
ingest staged. A current watermark writes `ingested`. Any other result
writes `skipped`.

The kick-owned lane's `Err` arm is unchanged: it writes `failed` with the
error text (`wisdom_deposit.rs:925-940`).

**Which kick writes may replace a terminal state (normative).** Only the
kick-owned outcome writes may replace a terminal state. They are the
librarian-leg writes in the `wisdom_deposit.rs:936/:940` region and the
outer failure write (`wisdom_deposit.rs:955`). They stay plain writes.
That lane ran the attempt itself, so its result is the newest fact about
the deposit. No other kick write may replace a terminal state:

- the lock-lost write (D5.2);
- the `chunked` write after the ingest leg (`wisdom_deposit.rs:901`);
- any other ingest-leg intermediate write, such as the `chunked` write
  with a NULL `error` after a typed ingest refusal
  (`wisdom_deposit.rs:887-901`).

D5.3 makes the last two writes conditional on a non-terminal row state.

**The host-unavailable exit writes no outcome (normative).** When the
librarian host is unavailable, the kick returns `Ok("chunked")` at
`wisdom_deposit.rs:921` without a synthesis attempt
(`wisdom_deposit.rs:880-945`). The D2 outcome rule does not apply to this
exit. The implementation must not add an outcome write there. No attempt
ran, so no outcome exists to report. At this exit, the kick returns the
state actually on the row, by the D5.2 read-back rule. OQ-4 part 2
ruling A directs this exit to rewrite a non-terminal parked row to
`no_ingest_host` — a non-outcome write, guarded by D5.3.

### D4 — The watcher lane writes `skipped`

The pipeline worker's `Ok` arm calls the success helper
(`mod.rs:340-408`, pipeline). Today the helper writes nothing when the
watermark is not current (`wisdom_deposit.rs:645-668`). Under this spec,
the helper resolves the state from the probe. A current watermark writes
`ingested`. A not-current watermark writes `skipped`.

`flip_queued_watcher_row` takes one fixed state and a boolean gate
(`wisdom_deposit.rs:696-742`). The implementation must let the gate
choose between `ingested` and `skipped`. The match logic, the key forms
and the single resolution of the root forms must not change.

A watermark-read error keeps today's behavior. The helper returns `Err`.
The worker prints `kick ledger write failed` on stderr
(`mod.rs:340-408`, pipeline). The row keeps its state.

The worker skips the helper when no vault root is configured, as today
(`mod.rs:340-408`, pipeline). The success helper and the failure helper
keep their names. Each doc comment must state the new semantics.

### D5 — Close the fast-failure race

Two changes close defect D. Both follow the race-fix ruling. They depend
on the ordered kick write sequence below.

**D5.0 — The kick write sequence (normative pin).** The kick writes the
ledger row in this order. The implementation must keep this order.

1. **Seed.** `audit_and_seed_kick` writes `pending` in the same
   transaction as the deposit file write (`wisdom_deposit.rs:615`). When
   no generation host is configured, `initial_kick_state` seeds
   `no_ingest_host` instead (`wisdom_deposit.rs:1077-1083`).
2. **Lock window.** `run_kick_with` (`wisdom_deposit.rs:815`) takes
   `KICK_SERIAL`. It then runs the lock-retry loop, for about 2.5 s
   (`wisdom_deposit.rs:817-866`). The kick writes nothing in this window.
   The row reads `pending`.
3. **Lock lost.** The kick writes its lock-lost result: `ingested` on a
   current watermark, else `queued_watcher` (`wisdom_deposit.rs:794`, via
   `wisdom_deposit.rs:784`). D5.2 adds the terminal-state guard here.
4. **Lock won.** The ingest leg runs. The kick then writes `chunked`
   (`wisdom_deposit.rs:901`). D5.3 makes this write conditional on a
   non-terminal row state. A non-refusal ingest failure aborts here, and
   the outer handler writes `failed` (`wisdom_deposit.rs:955`).
5. **Host-unavailable exit.** When the librarian host is unavailable, the
   kick returns at `wisdom_deposit.rs:921`. It writes no outcome (D3).
6. **Librarian leg.** The kick calls `generate_summary` with
   `force = false` under the held vault lock (`wisdom_deposit.rs:935/:940`).
7. **Outcome.** The kick writes `ingested` (`wisdom_deposit.rs:936`) or
   `failed` (`wisdom_deposit.rs:940`). D3 adds `skipped`.

**Mutual exclusion.** The vault lock serializes the synthesis legs of the
two lanes. The watcher's `VaultLock` is session-long. It is attached to
the `WatcherHandle` and released only at `stop()` or when the handle is
dropped (`fs_watcher.rs:58-74`). So the watcher cannot synthesize while
the kick holds the lock. While a watcher session runs, every kick loses
the lock. A kick wins the lock late only in a watcher-stop window (vault
switch, app exit, restart) or in a headless context. The kick writes
`chunked` only after it wins the lock. So during the lock window, the row
reads `pending`, never `chunked`. Because the seed and the file write
share one transaction, a watcher outcome cannot arrive before the
`pending` row exists.

**D5.1 — Outcome writes reach `pending`, `queued_watcher` and
`no_ingest_host`.** `flip_queued_watcher_row` selects and updates rows
in `pending`, `queued_watcher` or `no_ingest_host`. It must touch no
other state. OQ-4 part 1 ruling A adds `no_ingest_host`: a deposit made
before a generation host was configured resolves honestly once synthesis
runs. The changed guard:

```sql
SELECT path FROM deposit_kick_state
 WHERE state IN ('pending','queued_watcher','no_ingest_host');
-- ...
UPDATE deposit_kick_state
   SET state = ?2, error = ?3, updated_ms = ?4
 WHERE path = ?1 AND state IN ('pending','queued_watcher','no_ingest_host');
```

The ruling names the failure outcome write. This spec applies the same
guard to the `ingested` and `skipped` outcome writes. Without it, a skip
outcome that arrives during the lock-retry window is lost, and the row
stays `queued_watcher`. Ruling 1A forbids that result. A success outcome
that reaches `pending` gives the same answer as the #396 D5 probe, so it
adds no new behavior.

Errata (20): the pre-seed window is now covered — see specs/2026-12-12-ledger-honesty-waveA/spec.md §3.1 (WI-A, owner ruling b).

**D5.2 — The kick never replaces a terminal state.** After the lock-retry
loop fails, the kick writes its lock-lost result. Today that result is
`ingested` (current watermark) or `queued_watcher` (#396 D5). Under this
spec, the kick reads the row state inside the same `BEGIN IMMEDIATE`
transaction as the probe. When the state is terminal, the kick writes
nothing.

The #396 spec defines a degraded fallback. When `BEGIN IMMEDIATE` fails
twice, the kick does a plain `queued_watcher` write. That fallback must
also respect terminal states. It becomes one conditional statement:

```sql
INSERT INTO deposit_kick_state (path, state, error, updated_ms)
VALUES (?1, 'queued_watcher', NULL, ?2)
ON CONFLICT(path) DO UPDATE
   SET state = 'queued_watcher', error = NULL, updated_ms = excluded.updated_ms
 WHERE deposit_kick_state.state NOT IN ('ingested','skipped','failed');
```

SQLite runs one statement atomically, so the fallback needs no
transaction. SQLite's write lock serializes the kick write and the
watcher outcome write.

**Return value (normative).** `run_kick_with` returns the state string
(`wisdom_deposit.rs:925-940`). After the lock-lost write, the kick must
return the state actually on the row, not the state it tried to write.
When the guard finds a terminal state and writes nothing, the kick
returns that terminal state. After the degraded fallback statement, the
kick reads the row back and returns the state it reads. A read-back
failure keeps the pre-existing `Err` behavior of the plain write (#396
spec §9). §7.4.1 to §7.4.4 pin the return value.

**D5.3 — Intermediate kick writes respect terminal states.** The kick
writes `chunked` after the ingest leg (`wisdom_deposit.rs:901`). The
typed ingest refusal reaches the same write with a NULL `error`
(`wisdom_deposit.rs:887-901`; §12 records the controller verification).
Each of these writes must be conditional on a non-terminal row state.
Under OQ-4 part 2 ruling A, the host-unavailable exit adds a guarded
rewrite of a non-terminal parked row to `no_ingest_host`. Design shape:

```sql
INSERT INTO deposit_kick_state (path, state, error, updated_ms)
VALUES (?1, 'chunked', ?2, ?3)
ON CONFLICT(path) DO UPDATE
   SET state = 'chunked', error = excluded.error, updated_ms = excluded.updated_ms
 WHERE deposit_kick_state.state NOT IN ('ingested','skipped','failed');
```

Without D5.3, this sequence erases a watcher outcome. The watcher writes
a terminal state on the `pending` row (D5.1). The kick wins the lock late
and writes `chunked`. If the kick then exits at `wisdom_deposit.rs:921`,
the row reads `chunked` forever, although the outcome was known. With
D5.3, the row keeps the terminal state. Under OQ-4 part 2 ruling A, the
host-unavailable exit also rewrites a non-terminal row to
`no_ingest_host`, so a late lock win never parks a processed deposit at
`chunked`. If the kick then runs its own
librarian leg, its outcome write replaces the state, as D3 allows.

**Effect on the race.** In the §2.4 sequence, step 3 now writes `failed`
to the `pending` row. Step 4 finds a terminal state and writes nothing.
The row reads `failed`.

**Replaced #396 pin.** The #396 test plan §7.2 pinned that "neither flip
touches a row a re-deposit moved to `pending`". This spec deliberately
replaces that pin. The new pin: outcome writes touch `pending` and
`queued_watcher` rows, and no other state. Deposits are `create_new` and
append-only (#396 spec D5). A repeat kick of the same deposit never
rewrites a `failed` outcome. A new deposit or a supersession of the same
path re-kicks by design. The seed doc comment states this rule
(`wisdom_deposit.rs:1077-1083`). That new seed starts a new row
lifecycle. §10 records the remaining exposure.

### D6 — Fail all-dropped output (#331)

The branch at `synthesis.rs:1976-1996` changes. The new discriminator is
"the raw output has one or more proposals with a mode-eligible item AND
`validated` is empty". `dropped.len()` must not be the test, because today
it misses every silent drop.

The discriminator counts only mode-eligible items (§1). The branch fires
when the output reports ANY drop OR at least one proposal carries a
mode-eligible item: `!dropped.is_empty() || eligible > 0`. After D7 makes
every silent drop reported, a designed-empty-only output is exactly the
output with no reported drop and zero carried items, so this keeps the
designed-empty rule and the area-vocabulary failure from r3 both intact.
`validate_llm_output` takes `mode` (`synthesis.rs:1101-1118`). Its fact,
edge and task loop runs only in `Synthesize` mode. So in `Summarize`
mode, a proposal with only fact items yields no items by design. That
proposal is a designed empty, not a drop. An output of designed empties
only stays `Ok` and stamps the watermark, as `{"proposals": []}` does.
Without this rule, D6 would turn a designed empty into `failed`, with a
repeat LLM cost. Design shape:

```rust
// A proposal counts only when it carries an item that this mode reads.
let eligible = raw
    .proposals
    .iter()
    .filter(|p| has_mode_eligible_item(p, mode))
    .count();
if validated.is_empty() {
    if !dropped.is_empty() || eligible > 0 {
        // #331 (ruling 2A): all-dropped output is a failure.
        let reasons = if dropped.is_empty() {
            "no drop reason recorded".to_string()
        } else {
            dropped.join("; ")
        };
        return finish_failed_synthesis(
            conn,
            trigger_doc_id,
            source_path,
            vault_root,
            format!("synthesis dropped every item for {source_path}: {reasons}"),
        );
    }
    // {"proposals": []} or designed empties only: unchanged — watermark + Ok.
    write_synth_watermark(conn, trigger_doc_id, watermark_model)?;
    return Ok(());
}
```

`has_mode_eligible_item` is a new helper. It must use the same mode test
as the item loop in `validate_llm_output`, so the two cannot drift apart.

The new branch replaces the area-vocabulary branch. The area-vocabulary
case is one member of the new case. For a pure area-vocabulary output
(§7.2 case e), the message stays byte-identical to today's message
(`synthesis.rs:1976-1996`), so the existing area-vocabulary pin still
holds. An output that mixes an area-vocabulary drop with a D7 drop in
another proposal gets a longer message than today. That change is
intended.

After D7, `dropped` is never empty in this branch. The
`"no drop reason recorded"` text is a defensive fallback. A test pins
that every known drop class produces a non-empty reason (§7.2).

`finish_failed_synthesis` writes the journal entry and returns the typed
`SynthesisFailure` (`synthesis.rs:2115-2132`). When the source vanished,
it returns `Ok(())` and the #299 rule holds without change. Under D2 that
vanished case reads `skipped`.

The kick-owned lane then writes `failed` (`wisdom_deposit.rs:925-940`).
The watcher lane writes `failed` through the typed-failure arm
(`mod.rs:340-408`, pipeline).

A partial-drop output (one or more validated proposals) does not enter
this branch. Its completion behavior does not change.

### D7 — Report the silent drops

Each silent drop must push one reason to `dropped` before its `continue`.
Each reason names the drop class and the rejected value:

| Silent drop | Required reason text |
|---|---|
| unknown non-hub `existing_id` (`synthesis.rs:1148-1170`) | `unknown existing_id {existing_id}: not a candidate entity` |
| unknown or unsupported fact `op` (no excerpt, §12) | `unsupported fact op {op}` |
| proposal with no non-empty item (`synthesis.rs:1349-1372`) | `proposal for {target} has no non-empty item` |

`{target}` is the `existing_id` for an update and the proposed name for a
new entity.

**Clean the rejected values (normative).** `{existing_id}`, `{op}` and
`{target}` come from the model, so their length and content are not
bounded. Before a value enters a reason string, the code must:

1. remove each control character, including newlines, carriage returns
   and tabs;
2. truncate the result to at most 80 characters, counted as Unicode
   scalar values, so that no UTF-8 sequence is split;
3. append `...` when it truncated the value.

The cleaned reason reaches `deposit_kick_state.error`, stderr and the
`wisdom_deposit_status` response. Each of these then stays one line with
a bounded value. §7.2 case i pins this rule.

The empty-item reason must not duplicate an earlier reason. Other drops
can empty a proposal's items first. The code records `dropped.len()` at
the start of each proposal. It pushes the empty-item reason only when no
reason was added for that proposal. The empty-item reason also applies
only to a proposal with a mode-eligible item. A designed empty (§1, D6)
gets no reason. These rules keep the message for a pure area-vocabulary
output unchanged.

The reasons go through the existing `dropped` reporting path. A
partial-drop output therefore prints more reasons on stderr. Its
completion behavior, its watermark and its proposals do not change.

### D8 — Retry cadence for un-watermarked `failed` documents

Ruling 2A removes the watermark from an all-dropped attempt. The
watermark gate in `run_synthesis_with_completer` returns early only on a
clean watermark, and only when `force` is false. So the next synthesis
trigger for that document calls the LLM again. This section lists every
trigger and states the bound.

**The callers (complete list).** At `fe772f21`, exactly three production
code paths call `generate_summary` or `generate_summary_with`:

| Caller | Trigger | Ledger outcome write |
|---|---|---|
| Pipeline worker `Ok`/`Err` arms (`pipeline/mod.rs:342`) | a queued file event | the watcher-lane helpers (D4, D5.1) |
| Kick-owned lane (`wisdom_deposit.rs:935/:940`) | the kick wins the vault lock | the kick outcome write (D3) |
| `ct librarian run` (`README.md:242`) | a person's command | none |

`db/wisdom.rs:1224/1522/1628` are test seams, not production callers. The
startup reconcile scan queues ingest jobs through the same pipeline
worker. It does not call `generate_summary` directly.

**Bound (normative).** A deposit gets at most two synthesis attempts for
each content version. A person's `ct librarian run` pass adds at most one
attempt for each document in that pass. The two automatic attempts come
from two named triggers:

1. **The watcher-lane attempt.** The watcher queues a document again only
   when its bytes change. A `Modify` event with a different hash moves the
   queue row to `pending`. A `Modify` event with the same hash is a no-op.
   Controller-verified tests pin both rules:
   `enqueue_modify_indexed_with_diff_hash_flips_to_pending` and
   `enqueue_modify_indexed_with_same_hash_is_noop` (`db/queue.rs`, about
   lines 1253-1300). After a `SynthesisFailure` or any untyped error
   (OQ-2 ruling A), the worker completes the job and journals the error.
   It does not queue the document again.
   The watermark stays unset. Bound: one watcher-lane attempt for each
   content version.
2. **The kick-owned attempt.** Each deposit gets one kick. `run_kick_with`
   retries only the vault lock, for about 2.5 s. It does not retry
   synthesis. No scheduler kicks a deposit again. Deposits are append-only
   (#396 spec D5). Bound: one kick-owned attempt for each deposit.

**The two-attempt case.** The watcher holds its `VaultLock` for its
whole session (`fs_watcher.rs:58-74`). The watcher synthesizes during the
kick's lock window. The output is all-dropped, so the watcher writes
`failed` on the `pending` row (D5.1). The watcher then stops, for example
on a vault switch, an app exit or a restart. The stop releases the lock
inside the kick's ~2.5 s window. The kick wins the lock late and runs its
own attempt. D5.3 keeps the row `failed` across the `chunked` write. No
watermark exists, so the watermark gate does not stop the attempt. That
is the second LLM call on the same bytes. The kick's outcome write then
records `failed` again (D3). No third attempt follows until the bytes
change or a person starts a pass. While the watcher session runs, the
kick cannot win the lock, so this case needs a watcher stop or a headless
context.

**Why the kick attempt stays.** The kick-owned attempt is the recovery
path for a transient watcher failure. The #325 precedent is that a later
attempt lands the facts. An all-dropped output wastes at most one extra
call for each content version. The owner accepted that cost under ruling
2A.

**Human-started passes.** The README describes `ct librarian run --yes`
as "run a synthesis pass on demand" (`README.md:242`). A person starts
each pass. No timer starts it. The pass calls `generate_summary` directly
and writes no ledger outcome. Status suppression carries its honesty: the
test `status_suppresses_stale_failed_error_after_later_success` pins that
a later `ct librarian run`, "NOT a second kick", recovers a `failed`
deposit (`wisdom_deposit.rs`, about line 3925).

**Embedding heal tick.** This is the only autonomous heal loop.
`requeue_unembedded_docs` in `pipeline/mod.rs` (doc comment at about line
1348) gives a failing document "one more attempt on the next tick, never
a tighter loop". The test
`persistently_failing_doc_is_attempted_once_per_heal_tick` (about line
3029) pins that rule. The heal tick queues `indexed` documents for
embedding only. It never reaches `generate_summary`.

**Conclusion.** No autonomous scheduler retries synthesis. After the two
automatic attempts, each new LLM call for a `failed` document needs a new
external event: new bytes on disk, or a person's command. The same bytes
cannot cause a third attempt, because the same-hash `Modify` is a no-op.
So no new guard is necessary. §7.5 pins the bound with tests.

In Ephemeral and Connected privacy modes, each retry sends text to the
configured outside AI service. That service is already in use for every
synthesis attempt. D8 adds no new network path. The bound above also
bounds those sends.

### D9 — Documentation

- The schema comment on `deposit_kick_state` must define each of the
  seven states with the §1 meanings. That includes `chunked`,
  `no_ingest_host` and `skipped`.
- The `wisdom_deposit_status` tool description lives at
  `mcp_server.rs:332`. It must say that `queued_watcher` advances to
  `ingested`, `skipped` or `failed`. It already carries the #396 skip-gap
  wording, "may remain when synthesis is skipped". That text must go.
- The description must say that a supersession deposit ends `skipped`.
  For a supersession deposit, `skipped` means "handled by the fixed
  rules, not ignored". The fixed rules process the deposit
  (`librarian/mod.rs:344-349`); only synthesis does not run. An agent
  that reads `skipped` must not re-deposit the supersession. §7.6 pins
  this text.
- OQ-2 ruling A aligns the lanes, so the description states no untyped
  watcher-lane exception: every synthesis error ends `failed`, and no
  exception text is necessary.
- The description and the schema comment must match the OQ-4 rulings: a
  `no_ingest_host` row advances when a generation host is configured and
  synthesis runs (part 1 ruling A); the host-unavailable exit rewrites a
  parked `chunked` row to `no_ingest_host` (part 2 ruling A); a `chunked`
  row left by the typed-refusal exit does not advance and is a
  documented known gap tracked by follow-up issue #475 (part 2 ruling
  B).
- The doc comments of the two watcher-lane helpers must describe D4 and
  D5.1.

### Rejected alternatives

**Ruling 1B — documentation only.** This alternative keeps the gap and
rewrites the schema comment and the MCP description. We rejected it
because skip-class rows still read `queued_watcher` forever. The ledger
still depends on lock timing (defect C). The owner ruled 1A.

**Ruling 1C — derive `skipped` at read time in `wisdom_deposit_status`.**
We rejected it because the stored row keeps lying. Every other reader of
the ledger must then copy the same derivation. The read-time probe also
needs a disk read and a hash for each status call.

**Ruling 2B — keep the watermark and `Ok`, and only report the drops.**
We rejected it because the watermark still seals the document from later
`ct librarian run` passes. The ledger still reads `ingested` with zero
facts. The owner ruled 2A and accepted the repeat-LLM cost.

**Use `dropped.len()` as the #331 discriminator.** We rejected it because
silent drops leave `dropped` empty. An all-dropped output made only of
silent drops would still read as success.

**Add an outcome enum to `generate_summary`.** The #396 spec rejected this
signature change (its §5). The watermark probe already separates real
synthesis from a skip in every folder mode (D2). This spec keeps that
rejection.

**Skip the kick-owned attempt when a watcher outcome already made the row
terminal.** After the kick wins the lock, it could read the row and skip
`generate_summary` on a terminal state. We rejected it because the
kick-owned attempt is the recovery path for a transient watcher failure
(D8). The cost of keeping it is one extra LLM call for each content
version of an all-dropped deposit. D8 states that bound, and §7.5 pins
it.

**Leave the success and skip outcome writes guarded on `queued_watcher`
only.** We rejected it because a skip outcome during the lock-retry window
is lost (§2.4). That breaks ruling 1A.

**Apply the terminal-state guard to the kick-owned lane's own outcome
write.** We rejected it. That lane ran the synthesis attempt itself, so
its result is authoritative.

**Write an outcome at the host-unavailable exit.** We rejected it. No
synthesis attempt ran at `wisdom_deposit.rs:921`, so no outcome exists to
report. A `skipped` or `failed` write there would claim a librarian
decision that did not happen. OQ-4 part 2 ruling A covers the parked
row with a guarded `no_ingest_host` rewrite instead.

**Leave the `chunked` writes plain and let the outcome write repair the
row.** We rejected it. The host-unavailable exit writes no outcome, so a
plain `chunked` write there erases a terminal state for good (D5.3).

---

## 5. Changes to the #396 decisions

| #396 decision | Change in this spec |
|---|---|
| D1 watermark-governed success write | Kept. The probe also selects `skipped` (D4). |
| D2 skips are not success | Kept. A skip now records `skipped`, not "no write". |
| D3 no new state, no migration | Replaced by D1 (V35 adds `skipped`). |
| D4 `queued_watcher` is transient | Made strict by D4 and D5.1. |
| D5 kick-side atomic probe and write | Kept. It gains the terminal-state guard and the read-back return value (D5.2). |
| §4 non-goal: kick-owned lane semantics | Replaced by D3. |
| §7.2 clobber pin on `pending` | Replaced by the D5.1 pin. |

---

## 6. Migration and consumer sweep

### 6.1 V35 mechanics

The version constants are literals. `ENGINE9_MIRROR_VERSION` is 33 and
`OKF_V03_MIRROR_VERSION` is 34 (`connection.rs:1439-1458`). These two
V22-gated mirror steps are the tail today. V35 becomes the new tail.

1. Add `pub(crate) const DEPOSIT_LEDGER_SKIPPED_VERSION: i64 = 35;` after
   `OKF_V03_MIRROR_VERSION`. Use a literal, not an expression, as the
   comment at `connection.rs:1439-1458` requires.
2. Gate the step on V22, as the V33 and V34 steps are gated. The house
   pattern runs an idempotent step body and fires the stamp only when
   `stamped >= 22` (`connection.rs:711-721`, `connection.rs:744-750`,
   `connection.rs:762-772`, `connection.rs:814-822`). V35 differs in one
   point: its body is also gated on `stamped >= 22`. The reason: V25
   creates `deposit_kick_state`, and V25 stamps only past a settled V22.
   On a brain with a deferred V22, the table does not exist yet. Rules:
   - `migrate()` calls the V35 step after `apply_okf_v03_mirror(conn)`.
     V35 is the new tail.
   - The V35 body and the V35 stamp both run only when `stamped >= 22`.
   - The V35 body is idempotent. It reads the table SQL from
     `sqlite_master`. It rebuilds the table only when that SQL does not
     contain `'skipped'`.
   - The V35 step must not advance the stamp past a gated step that has
     not run. Call order alone does not guarantee this: a gated step can
     decline to stamp in one open, as the sso9 exact-membership rule
     allows. So V35 stamps 35 only when the stamp, read fresh just before
     the V35 stamp, equals the immediately preceding tail version —
     `OKF_V03_MIRROR_VERSION` (34) today. If another lane later takes 35,
     this step renumbers, and the fresh read is that lane's stamp; the
     predicate is the preceding tail, never a fixed constant. This
     follows the sso9 exact-membership precedent.
   - The stamp has the house shape: `INSERT OR IGNORE INTO schema_version
     (version) VALUES (35)`, gated on `stamped >= 22`. `connection.rs:805-830`
     shows that shape for V26.
3. Rebuild the table in one transaction, in the V15 shape. The V15 step
   widened the `documents.status` CHECK with a rebuild, and its test
   requires the rebuild to "carry every column forward"
   (`connection.rs:3832-3875`). Steps:
   - Create `deposit_kick_state_v35`. Copy the full column definitions
     verbatim from `connection.rs:793-800`, constraints included. Only the
     CHECK list changes. `path TEXT PRIMARY KEY` must stay
     (`connection.rs:793`): the D5.2 fallback uses `ON CONFLICT(path)`,
     and SQLite rejects that statement when `path` has no PRIMARY KEY or
     UNIQUE constraint.
   - Copy `path`, `state`, `error` and `updated_ms` with
     `INSERT ... SELECT`.
   - Drop the old table. Rename the new table to `deposit_kick_state`.
   - Before the drop, read `sqlite_master` for indexes or triggers on
     `deposit_kick_state`. Re-create each one after the rename. The
     inventory shows none; the implementation lane must confirm.
4. Add `'skipped'` to the base DDL at `connection.rs:790-800`. On a fresh
   brain, the table SQL already contains `'skipped'`, so the V35 body does
   not rebuild. The V35 stamp still fires once V22 is settled.
5. Add `35` to the schema-guard fresh-brain test. That test pins earlier
   slots as literals (`connection.rs:1439-1458`).
6. If another lane takes slot 35 before merge, renumber the constant. The
   V27 renumber precedent applies (`connection.rs:1439-1458`).

### 6.2 Dogfood upgrade path

The owner's dogfood `brain.db` runs 3.33.1 and is stamped V33. The first
boot of a build with this spec runs V34 and then V35 in one boot. §7.1
pins this path on scratch brains. No test touches the dogfood brain or
the live brain (INTENT rule 13).

### 6.3 Consumer sweep checklist

Every reader or writer of the ledger state must handle `skipped`. The
implementation lane must run these searches across the whole repository:

```sh
rg -n "deposit_kick_state" .
rg -n "queued_watcher|no_ingest_host" .
rg -n "set_kick_state|wisdom_deposit_status" .
```

`queued_watcher` and `no_ingest_host` appear only in ledger code. So the
second search finds each place that lists all the states. It misses a
consumer that matches only `ingested` or `failed` and has a default arm.
The fourth search finds those consumers by their quoted literals:

```sh
rg -n "\"(ingested|failed|pending)\"|'(ingested|failed|pending)'" .
```

TS types can come from a Rust enum through a type generator. The
implementation lane must check for a generator before it edits a TS
type by hand. Search for generator attributes or build steps, for example
`ts-rs`, `specta` or `typeshare`. A generated type changes through its
Rust source and a regeneration, not by hand.

The implementation lane records each hit of each search in the plan, with
its disposition. The checklist:

- [ ] **Rust schema** — base DDL and V35 (§6.1).
- [ ] **Rust writers** — every `set_kick_state` caller, the two
      watcher-lane helpers, and the D5 lock-lost write. Each writes only a
      CHECK-valid state.
- [ ] **Rust serde enums or `match` arms** — any enum or `match` over the
      state strings gains a `skipped` variant or arm. A catch-all arm
      must not hide `skipped`.
- [ ] **`wisdom_deposit_status` (MCP)** — the status mapping shows
      `skipped` as processed and not pending. The tool description at
      `mcp_server.rs:332` changes per D9.
- [ ] **`wisdom_pending` (MCP)** — dispatched at `tool_dispatch.rs:1749`
      to `wisdom_deposit.rs:1457`. It does not read `deposit_kick_state`.
      Its "pending" means a deposit that awaits librarian evidence. That
      meaning differs from the ledger state `pending` (INTENT rule 3 uses
      the word for both). The tool needs no `skipped` case. The plan
      records this distinct meaning, and no D9 text may merge the two.
- [ ] **Status error suppression** — the logic pinned by
      `status_suppresses_stale_failed_error_after_later_success` handles a
      `skipped` row.
- [ ] **TS UI (user interface) badges** — each badge or label for a
      ledger state gains a `skipped` case. It must not fall through to an
      "unknown" or "pending" badge.
- [ ] **TS types** — each string-union type of ledger states gains
      `'skipped'`.
- [ ] **CLI (command line interface) readers** — each `ct` output that
      prints a ledger state prints `skipped`.
- [ ] **Outbox** — confirm that no outbox module carries the ledger. The
      #396 spec found none on 2026-12-04. Record the result in the PR body.

---

## 7. Testing

All tests run on scratch brains (INTENT rule 13). New tests are written
RED first, then made GREEN.

### 7.1 Migration (owner pin 1)

In the `db/connection.rs` test module:

1. **`v35_from_v33_keeps_ledger_rows`.** Build a scratch brain at the V33
   schema, stamped 33, with the V22 gate state of a released 3.33.1
   brain. Insert one ledger row in each of the six old states. Give each
   row a distinct `error` value (with one `NULL`) and a distinct
   `updated_ms`. Open the brain with the new binary. Assert:
   - the stamp is 35, and the V34 step ran in the same open;
   - every row is byte-identical in all four columns;
   - an `UPDATE` to `skipped` succeeds;
   - an `UPDATE` to `bogus` fails (the V15 test shape,
     `connection.rs:3832-3875`).
2. **`v35_from_v34_keeps_ledger_rows`.** The same test from a V34 brain.
3. **`v35_fresh_brain_accepts_skipped`.** A fresh brain is stamped 35 and
   accepts `skipped`.
4. **`v35_reopen_is_noop`.** Open a V35 brain twice. The rows stay
   identical and the stamp stays 35.
5. **Schema guard.** The fresh-brain schema-guard test pins `35`.
6. **`v35_waits_for_v22_gate`.** Build a scratch brain stamped below 33
   with the V22 gate closed. Open it. Assert that the stamp stays below 33
   and that the V35 body did not run. Then open the gate with the
   fixture's deferred-V22 mechanism, and open the brain again. Assert that
   V33, V34 and V35 all stamp, in that order, in the same open. Assert
   that `deposit_kick_state` exists with the widened CHECK. (The table
   does not exist before V22 settles, so this test has no rows to carry.
   Tests 1 and 2 pin row survival.) Second part: call the V35 step
   directly on a brain with V22 settled whose fresh stamp is 33, not 34.
   Assert that the V35 step does not stamp 35 (§6.1 step 2).
7. **`v35_keeps_path_primary_key`.** On the migrated brain from test 1,
   run the D5.2 `ON CONFLICT(path)` statement against an existing row and
   against a new path. Assert that the statement prepares and runs. This
   proves that the rebuild kept `path TEXT PRIMARY KEY`
   (`connection.rs:793`).

The implementation lane builds the V33 and V34 brains with the pattern
that the V33 and V34 tests already use. If no such pattern exists, it
builds them from the pre-V35 DDL literal.

### 7.2 #331 RED tests

Drive `generate_summary_with` with a stub completer on a scratch brain.

| Case | Stub output | Expected |
|---|---|---|
| a | one proposal, unknown non-hub `existing_id` | `Err(SynthesisFailure)`; `synth_hash` NULL; message contains `unknown existing_id` |
| b | one proposal, only unsupported fact `op` items | same; message contains `unsupported fact op` |
| c | one proposal, all items empty | same; message contains `has no non-empty item` |
| d | proposals removed only by candidate-gate drops (hub-target or area-carrier) | same; message contains the candidate-gate reason |
| e | proposals removed only by area-vocabulary drops | same as today; message byte-identical to today |
| f | `{"proposals": []}` | `Ok`; watermark stamped (unchanged) |
| g | partial drop: one valid proposal and one silent drop | `Ok`; watermark stamped; the valid proposal is written (unchanged); `dropped` now contains the reason |
| h | `Summarize` mode: proposals that carry only fact items (designed empties) | `Ok`; watermark stamped; no drop reason; ledger `ingested` |
| i | as case a, with an `existing_id` of 5,000 characters that contains newlines and tabs | `Err(SynthesisFailure)`; the value in the reason has at most 80 characters plus `...`, and no control character; the ledger `error` is the same cleaned text |

Amendment (WI-B, #481, owner ruling a 2026-12-12): a designed empty may carry reported drops that are not eligible-item drops; such drops do not fail the leg.

Cases a to d are RED on `fe772f21`: today each returns `Ok` and stamps the
watermark. Case e also asserts that no empty-item reason is duplicated
(D7). Case h guards the D6 mode rule: it must stay GREEN before and after
the change. Case i is RED on `fe772f21`.

Ledger end-to-end: case a through the kick-owned lane ends `failed`, with
the reason in `error`. Case a through the watcher-lane failure helper
ends `failed`.

### 7.3 Lane alignment

1. **Kick-owned lane.** One test for each skip class: `index`-mode folder,
   chunks-only tier, `wisdom: false` note, supersession deposit, empty
   chunk set. Each ends `skipped`. A real synthesis ends `ingested`. A
   zero-proposal synthesis ends `ingested`. All RED on `fe772f21` except
   the last two: today the skip classes end `ingested`.
2. **Watcher lane, helper level.** The same matrix through the `Ok`-arm
   helper on a `queued_watcher` row. Skip classes end `skipped`, real
   synthesis ends `ingested`.
3. **Key forms.** The #396 key-form matrix gains the `skipped` outcome:
   canonical root, virtual spelling, symlinked root, pre-B1 legacy key.
4. **Worker wiring (`tests/pipeline.rs`).** Extend the #396 §7.6 harness
   with a `wisdom: false` deposit on a `queued_watcher` row. Run the real
   `PipelineWorker`. Assert that the row ends `skipped`.
5. **Model-string pin.** Each test uses one model string for the
   watermark stamp and for the probe (#396 round-2 M1).
6. **Unreadable-file stderr line (D2).** In each lane, make the probe
   unable to read the file after an `Ok` attempt. Assert that the row
   ends `skipped`. Assert that stderr has exactly one line that names the
   path and the read error.
7. **`summarize` mode (D2).** A completed `summarize`-mode attempt ends
   `ingested`. A `summarize`-mode skip path ends `skipped`.
8. **Watcher-lane untyped error (OQ-2 ruling A).** In both watcher-lane
   helpers, make the completer fail with an untyped error (not a
   `SynthesisFailure`). Assert that the row ends `failed` and that the
   `error` column carries the error text. RED on `fe772f21`: today the
   untyped error leaves the row at `queued_watcher`. A companion test
   makes the ledger write itself fail (DB fault). Assert one stderr
   line, no crash loop, and the fault surfaced (best-effort rule).

### 7.4 Race reproduction

1. **Failure on `pending`.** Seed a `pending` row. Call the failure
   helper. Assert `failed`. Then run the D5 lock-lost write for that path.
   Assert that the row stays `failed`, and that the write returns
   `failed` (D5.2 read-back). RED on `fe772f21`.
2. **Skip on `pending`.** The same sequence ends `skipped`. The write
   returns `skipped`.
3. **Success on `pending`.** The same sequence ends `ingested`. The write
   returns `ingested`.
4. **Fallback guard.** Run the D5.2 degraded fallback path against rows in
   each terminal state. Each row keeps its state, and the path returns
   that state from its read-back. Against `pending`, the path writes and
   returns `queued_watcher`. Against no row, it inserts and returns
   `queued_watcher`.
5. **State fence.** The outcome writes do not touch rows in `chunked` or
   any terminal state. Against a `no_ingest_host` row, an outcome write
   lands its outcome (OQ-4 part 1 ruling A). This pin replaces #396
   §7.2.
6. **One lock-held end-to-end case.** Seed the deposit through the real
   seed path, not a direct `pending` insert. Hold the vault lock and drive
   `run_kick_with` into its retry loop. While the kick is inside the lock
   window, read the row and assert the OBSERVED state is `pending`, not
   `chunked` (D5.0). Then land a watcher failure on that row and assert
   `failed`. Let the kick give up. Assert that the row still reads
   `failed`. Keep the #396 budget rule: `KICK_SERIAL` serializes all kick
   calls. This case and the §7.5 two-lane case are the only lock-held
   cases.
7. **Terminal state survives a late lock win and the host-unavailable
   exit (MAJOR-1).** Seed a `pending` row through the real seed path.
   Land a terminal watcher outcome on it (one run for each of `ingested`,
   `skipped` and `failed`). Configure no librarian host. Run
   `run_kick_with` with the lock free, so the kick wins it at once; this
   models the late win. The kick runs the ingest leg, then exits at
   `wisdom_deposit.rs:921`. Assert that the row still reads the terminal
   state, with its `error` value unchanged. Assert that the kick returns
   that terminal state. RED on `fe772f21`. No lock is held, so this case
   adds no retry wait.
8. **Intermediate write fence (D5.3).** Run the guarded `chunked` statement
   directly against rows in each terminal state. Each row keeps its state.
   Against `pending`, the statement writes `chunked`.
9. **Host-unavailable exit rewrite (OQ-4 part 2 ruling A).** Seed a
   `pending` row through the real seed path. Configure no librarian
   host. Run `run_kick_with` with the lock free, so the kick wins it and
   exits at `wisdom_deposit.rs:921`. Assert that the row reads
   `no_ingest_host` with a NULL `error`. RED on `fe772f21`. The §7.4.7
   terminal-survival case covers the guarded side of the same exit.
10. **Typed-refusal pin (OQ-4 part 2 ruling B).** Trigger a typed ingest
   refusal through the real kick path. Assert that the row reads
   `chunked` with a NULL `error` (the verified `:901` shape) and that no
   rewrite to `no_ingest_host` runs. This pins the known-gap behavior as
   deliberate, so a future refusal-semantics PR starts from a named
   state.

### 7.5 Retry cadence (owner pin 2)

1. **Existing pins.** The plan lists these tests as the structural
   guard. The PR must not weaken them:
   `enqueue_modify_indexed_with_diff_hash_flips_to_pending`,
   `enqueue_modify_indexed_with_same_hash_is_noop`,
   `status_suppresses_stale_failed_error_after_later_success`,
   `persistently_failing_doc_is_attempted_once_per_heal_tick`.
2. **New test, same bytes.** Use a counting stub completer that returns
   all-dropped output. Run one watcher-lane attempt; the document ends
   `failed` with no watermark. Send a same-hash `Modify` event, then drain
   the queue. Assert that the completer call count stays 1.
3. **New test, new bytes.** Continue test 2. Change the file bytes and send
   a `Modify` event. Assert that the count becomes 2. This pins "one
   attempt for each content version".
4. **New test, two lanes (`two_lane_all_dropped_is_bounded_at_two`).** Use
   the counting stub completer with all-dropped output; the stub returns
   immediately. The watcher's `VaultLock` is session-long: only the
   watcher's stop releases it (`fs_watcher.rs:58-74`). Setup: the
   watcher session holds the vault lock. Seed the deposit, so the kick
   enters its lock window. The watcher-lane attempt runs under the
   session lock. It ends `failed` with no watermark, and the row reads
   `failed` (D5.1 on `pending`). Then the watcher stops. The watcher stop
   is the lock release. The in-process test drops the lock guard at the
   modeled stop point. This pins the real release, not a harness artifact.
   The stub returns immediately, so the stop lands inside the kick's
   ~2.5 s retry window, and the kick wins the lock late. Assert that the
   completer count is 2. Assert that the row reads `failed`. The D5.3
   guard itself is pinned by §7.4.7 and §7.4.8, not by this assertion.
   Send a same-hash
   `Modify` event and drain the queue. Assert that the count stays 2.
   This pins the D8 bound.
5. **Call-site sweep.** Before writing code, the implementation lane runs
   `rg -n "generate_summary" .`. It confirms the D8 caller table: the
   pipeline worker, the kick-owned lane and `ct librarian run`, plus the
   test seams in `db/wisdom.rs`. For each caller, it records the trigger
   in the plan. It confirms two more facts by reading: the startup
   reconcile scan reaches synthesis only through the pipeline worker, and
   its queueing applies the same-hash no-op. If the sweep finds a new
   production caller or a re-queue loop, the lane stops and reports to
   the owner, because the D8 bound then fails.
6. **`Ok`-return census (normative).** D2 maps every `Ok` without a
   current watermark to `skipped`, and `skipped` is terminal. So every
   `Ok` exit must be a deliberate skip, a vanished source, a
   mode-designed empty, or a path that is not an attempt. The controller
   census at `fe772f21` (Fable gate 1, RR-2):

   | `Ok` exit | Pin | Watermark | State | Class |
   |---|---|---|---|---|
   | `index`-mode folder | `librarian/mod.rs:315-317` | none | `skipped` | deliberate skip |
   | tier skips fact extraction | `librarian/mod.rs:323-326` | none | `skipped` | deliberate skip |
   | `wisdom: false` note | `librarian/mod.rs:332-338` | none | `skipped` | deliberate skip |
   | supersession deposit | `librarian/mod.rs:344-349` | none | `skipped` | deliberate skip; the fixed rules process it (D9) |
   | empty chunk set | `librarian/mod.rs:433-436` | none | `skipped` | deliberate skip |
   | clean watermark, `force` false | no pin (§12 item 12) | current | `ingested` | not an attempt |
   | trigger source vanished | `synthesis.rs:2000-2006` | none | `skipped` | vanished source |
   | failure with vanished source | `synthesis.rs:2115-2132` | none | `skipped` | vanished source |
   | empty `validated`, designed empties only (after D6) | `synthesis.rs:1995` | current | `ingested` | mode-designed empty |
   | evidence source vanished for one bundle (`continue`), then the stamp | `synthesis.rs:2079-2093`, `synthesis.rs:2089` | current | `ingested` | completed attempt |
   | success after all bundles commit | `synthesis.rs:2089` | current | `ingested` | completed attempt |

   Three kick exits never reach D2. A non-refusal ingest failure aborts
   before the librarian leg, and the outer handler writes `failed`
   (`wisdom_deposit.rs:955`). It never yields `skipped`. The
   host-unavailable exit (`wisdom_deposit.rs:921`) makes no attempt and
   writes no outcome (D3); OQ-4 part 2 ruling A rewrites its parked row
   to `no_ingest_host`. A typed ingest refusal records `chunked` with a
   NULL `error` (`wisdom_deposit.rs:887-901`) and returns without
   synthesis; it writes no outcome (D3). OQ-4 part 2 ruling B leaves
   that row parked as a known gap tracked by follow-up issue #475.

   Before writing code, the implementation lane re-reads every `return
   Ok` in `generate_summary_inner` and `run_synthesis_with_completer`. If
   it finds an `Ok` exit that is not in the table, or that fits no class,
   it stops and reports to the owner. A transient condition, such as an
   unavailable model, must never reach `Ok` without a current watermark.

### 7.6 Consumer sweep

1. Each Rust `match` or enum over the state strings has a test for
   `skipped`.
2. `wisdom_deposit_status` on a `skipped` row returns the processed,
   not-pending status.
3. The `wisdom_deposit_status` tool description (`mcp_server.rs:332`)
   contains the D9 supersession text: a supersession deposit ends
   `skipped`, which means "handled by the fixed rules, not ignored". The
   test also asserts that the #396 text "may remain when synthesis is
   skipped" is gone.
4. Each TS badge or type that the sweep changes has a test that renders
   `skipped`. The implementation lane uses the existing TS test runner.

### 7.7 Gates

The gates are the #396 gates (its §7.7): canonical `cargo clippy` with
`--all-targets --features test-utils -- -D warnings`, the lib tests, and
the integration targets `pipeline`, `pipeline_config`,
`librarian_evidence_e2e` and `mcp_write_integration`. The TS tests run
for every TS file that the sweep changes.

---

## 8. Files touched

This is the expected surface. The implementation lane confirms it.

- `db/connection.rs` — base DDL CHECK, V35 constant and step, §7.1 tests.
- `librarian/synthesis.rs` — the D6 branch and the `has_mode_eligible_item`
  helper, the D7 reasons and value cleaning, §7.2 tests.
- `librarian/mod.rs` — no change expected. The skip outcome comes from the
  watermark probe in every folder mode (D2).
- `wisdom_deposit.rs` — D3 kick-owned probe, D4 `skipped` outcome, D5.1
  state guard, D5.2 terminal-state guard, fallback and read-back return,
  D5.3 guarded `chunked` writes, D9 doc comments, §7.3 and §7.4 tests.
  The OQ-4 rulings make the D5.1 state guard admit `no_ingest_host`, and
  the host-unavailable exit rewrites a non-terminal parked row to
  `no_ingest_host`. The typed-refusal exit stays as today (ruling B).
- `pipeline/mod.rs` — worker arms if D4 changes the helper's signature;
  OQ-2 ruling A aligns untyped errors, so the worker arm change applies.
- `mcp_server.rs` — `wisdom_deposit_status` description and mapping (D9).
- `tests/pipeline.rs` — the §7.3 wiring test and the §7.5 cadence tests.
- TS and MCP consumers that the §6.3 sweep names.

---

## 9. Out of scope

- **#351** (pipeline embed contract) — owner-ruled standalone.
- **#422** (4000-byte gate fidelity) — owner-ruled standalone.
- **The partial-drop policy** — owner-ruled unchanged. D7 adds stderr
  reasons only.
- **Any `.rs` edit now.** Implementation waits until PR C (the `cargo fmt`
  sweep) merges. No implementation worktree exists before then.
- **Ledger replication.** The ledger stays brain-local (#396 §8).
- **A `generate_summary` signature change** — see Rejected alternatives.

---

## 10. Risks

- **False `skipped` after a byte change.** If the file bytes change
  between synthesis and the probe, the probe reads not current. The row
  then reads `skipped`. Deposits are `create_new` and append-only, so the
  agent tools cannot cause this. The watcher then queues the new bytes,
  but D5.1 does not reopen a terminal row. Today an `ingested` row has the
  same limit (#396 round-6 M1). Accepted.
- **Downgrade.** An older binary that knows only V34 can open a V35
  brain. The stamp rows persist. The older binary's stamps are
  `INSERT OR IGNORE` statements gated on `stamped >= 22`
  (`connection.rs:805-830`), so they do nothing and never stamp the brain
  down. The widened CHECK is backward-compatible, because the older binary
  never writes `skipped`. The older binary does read `skipped` rows that
  it does not know. The PR must record how an older
  `wisdom_deposit_status` shows an unknown state.
- **More stderr lines.** D7 adds reasons for partial-drop outputs. No
  completion behavior changes.
- **Repeat LLM cost (accepted, ruling 2A).** D8 bounds it to two
  automatic attempts for each content version of a deposit, plus one
  attempt for each document in each human-started pass.
- **No-ledger recovery pass.** `ct librarian run` writes no ledger
  outcome (D8). A `failed` row therefore stays `failed` after a pass
  recovers the facts. Status suppression is the honesty carrier for that
  case (`status_suppresses_stale_failed_error_after_later_success`).

---

## 11. INTENT alignment and gates

- **Rule 3 (honest pending).** Each deposit leaves `queued_watcher` and
  `pending` with a true terminal state. The owner resolved the two
  exceptions on 2026-12-09: OQ-2 ruling A writes `failed` for every
  watcher-lane synthesis error, so `queued_watcher` is strictly
  transient; OQ-4 ruling A lets outcome writes advance `no_ingest_host`
  rows and rewrites the host-unavailable parked row to `no_ingest_host`.
  One documented exception remains: the typed-refusal parked row (OQ-4
  part 2 ruling B), tracked by follow-up issue #475.
- **Rule 14 (never silent).** D7 turns silent drops into reported drops.
  D6 turns an unreported failure into a typed failure.
- **Rules 1, 2, 4.** No change to who writes facts or to trust.
- **Rule 13.** All tests use scratch brains.
- **Part 7, multi-device safety.** D6 changes the synthesis completion
  path. An all-dropped output produces zero facts before and after this
  change. Only the watermark and the ledger differ. The PR must carry the
  two-machine benchmark result, or an owner waiver recorded like the #396
  §8 Errata.
- **Part 7, privacy.** No new network path (D8).

---

## 12. Open questions and evidence limits

### Open questions

Revision r2 closes OQ-1 and OQ-3. Revision r7 closes OQ-2 and OQ-4 by
owner ruling (Kurt, 2026-12-09); their text records the ruling and the
evidence. The questions keep their numbers, so earlier review records
stay valid.

- **OQ-1 (closed).** The watermark rule holds in `summarize` mode. Both
  `write_synth_watermark` call sites are mode-independent
  (`synthesis.rs:1564`, `synthesis.rs:1995`, `synthesis.rs:2089`; D2).
- **OQ-3 (closed).** The headless `ct watch` lane drives the same
  pipeline worker. The #396 spec §1 states that when the kick loses the
  vault-lock race, "the pipeline worker owns the deposit's outcome". So
  the D4 and D5.1 outcome writes cover that lane. `ct librarian run`
  writes no ledger outcome. Status suppression covers it (D8).

**OQ-2 (closed).** Owner ruling A (Kurt, 2026-12-09): write `failed`,
with the error reason in `error`, on every watcher synthesis error — not
only a typed `SynthesisFailure` (#325, `mod.rs:340-408`, pipeline) — so
`queued_watcher` is strictly transient with zero exceptions. When the
error itself is a DB fault, the `failed` write is best-effort: the lane
attempts it once and surfaces the fault on stderr rather than
crash-looping on a broken ledger. The kick-owned lane already wrote
`failed` for every error (`wisdom_deposit.rs:925-940`). The #298 journal
rule is unchanged. The D2 table carries the untyped `Err` row; §7.3.8
pins it; D9 needs no exception text.

**OQ-4 (closed).** Owner rulings (Kurt, 2026-12-09), two parts:

**OQ-4 part 1 (closed, ruling A).** The outcome writes (`ingested`,
`skipped`, `failed`) also advance `no_ingest_host` rows (D5.1, §7.4.5).
The seed writes `no_ingest_host` when no generation host is configured
(`wisdom_deposit.rs:1077-1083`). The deposit file is still written to the
vault, so the watcher later ingests and synthesizes it. Under ruling A,
such a row resolves honestly once synthesis runs, instead of reading
`no_ingest_host` forever.

**OQ-4 part 2 (closed: ruling A on `:921`, ruling B on `:887-901`).**
Two kick exits park a `chunked` row. A kick that wins the lock but finds
no librarian host exits at `wisdom_deposit.rs:921`. A typed ingest
refusal returns without synthesis. Both write no outcome (D3), so the
row stays `chunked`. No automatic re-kick exists.

- **Ruling A (`:921`, no librarian host).** The host-unavailable exit
  rewrites a non-terminal parked row to `no_ingest_host` (D3, §7.4.9).
  The rewrite is a non-outcome kick write, so it obeys the D5.3
  terminal-state guard. With part 1 ruling A, a later watcher outcome
  then reaches the row.
- **Ruling B (`:887-901`, typed ingest refusal).** The refusal row stays
  `chunked` as a documented known gap; follow-up issue #475 tracks
  refusal-state semantics (§7.4.10 pins the behavior). The controller
  verified at `origin/main` (`eee4cbbb`) why B applies strictly: the
  refusal path is not an error-returning refusal. It downcasts
  `IngestRefused` to `Ok` and writes `chunked` with a NULL `error`
  (`set_kick_state(..., "chunked", None)`, `wisdom_deposit.rs:901`).
  `failed` plus a refusal message is therefore not 100% accurate today
  and carries no clean test, and a `no_ingest_host` rewrite would make
  the `status` column lie to any caller that checks status without
  parsing `error`. This spec invents no refusal semantics at r7.

### Evidence limits

The inventory, the cycle-2 controller receipts or the Fable gate 1
controller receipts support each pin in this spec. These claims rest on the inventory's section labels, on the
investigation notes or on controller tree reads. The excerpts do not fully
show them. The implementation lane must verify each one by
reading before editing:

1. `synthesis.rs:1976-1996` starts below the outer `if validated.is_empty()`
   line. The guard line itself has no pin. Partly resolved in r2:
   `synthesis.rs:1995` is the watermark stamp inside the empty-`validated`
   branch.
2. `synthesis.rs:1148-1170` shows only the `continue;` end of the unknown
   `existing_id` drop. The condition comes from the inventory label.
3. The unknown or unsupported fact `op` silent drop has no excerpt.
4. The candidate-gate reported drops (hub-target, area-carrier) have no
   excerpt.
5. The field name `raw.proposals` has no excerpt. `validate_llm_output`
   takes `raw: &LlmSynthesisOutput` (`synthesis.rs:1101-1118`).
6. `librarian_mod.rs:431-437` shows chunk-row assembly, not the
   empty-chunk-set `return Ok(())`. Resolved in r4 by the RR-2 receipt:
   the empty-chunk return is at `librarian/mod.rs:433-436`.
7. `librarian_mod.rs:311-350` ends at the start of the supersession
   comment. The supersession return is not shown. Resolved in r4 by the
   RR-2 receipt: the supersession path is at `librarian/mod.rs:344-349`.
8. Resolved in r2 by controller tree reads, not by inventory excerpts:
   the kick write sequence (`wisdom_deposit.rs:615`,
   `wisdom_deposit.rs:815`, `wisdom_deposit.rs:817-866`,
   `wisdom_deposit.rs:794`, `wisdom_deposit.rs:784`,
   `wisdom_deposit.rs:901`, `wisdom_deposit.rs:921`,
   `wisdom_deposit.rs:935/:940`), the seed (`wisdom_deposit.rs:1077-1083`)
   and the V22-gated stamp pattern (`connection.rs:711-721`,
   `connection.rs:744-750`, `connection.rs:762-772`,
   `connection.rs:814-822`). The implementation lane must still read each
   site before it edits it. `wisdom_deposit.rs:696-742` ends at the start
   of the D5 doc comment. Added in r4 from the Fable gate 1 receipts: the
   lock-won kick body (`wisdom_deposit.rs:880-945`), the outer failure
   write (`wisdom_deposit.rs:955`), the session-long watcher lock
   (`fs_watcher.rs:58-74`), the stamp shape (`connection.rs:805-830`) and
   the `Ok`-return census pins in §7.5.6.
9. The `db/queue.rs`, `wisdom_deposit.rs` status-test, and
   `pipeline/mod.rs` heal-tick locations in D8 are approximate ("about")
   in the inventory. `README.md:242` is exact.
10. The TS UI badges and any serde enum have no excerpt. §6.3 finds them
    by search. Resolved in r4 for `mcp_server.rs`: the tool description is
    at `mcp_server.rs:332` (RR-4). The status mapping itself has no pin.
11. The #442 issue body and the #396 spec cite older line numbers that
    have drifted. This spec uses only the `fe772f21` inventory pins and
    the controller receipts in the cycle-2 and Fable gate 1 dispositions.
12. The D8 watermark gate (`if !force` and `is_doc_clean` in
    `run_synthesis_with_completer`) comes from a controller tree read. The
    receipt gives no exact line range, so this spec cites no pin for it.
13. Corrected in r4. The r2 and r3 text placed the §6.3(c) reporting rule
    in the #396 spec. That was wrong: the #396 spec's §6 is "Files
    touched" (`parent-spec-396.md:299`). The controller verified the real
    home: §6.3(c) of the areas spec (`specs/2026-11-14-areas/spec.md`),
    which carries the negative-case reporting rule. §3 now cites that
    spec. The staged context has no copy of the areas spec, so this spec
    does not quote the rule.
14. The D8 caller table and the facts behind it come from controller tree
    reads: the startup reconcile scan, the worker's handling of a
    `SynthesisFailure` and the heal tick. §7.5.5 confirms them before
    code is written.
15. The ingest-leg failure path has two receipts. The cycle-2 receipt (R2)
    says an ingest-leg failure records `chunked` with an error
    (`wisdom_deposit.rs:887-901`). The Fable gate 1 receipt (RR-2) says a
    non-`IngestRefused` failure aborts, and the outer handler writes
    `failed` (`wisdom_deposit.rs:955`). This spec reads them together: a
    typed ingest refusal records `chunked` with an error, and any other
    failure aborts. The implementation lane must confirm this reading
    before it writes D5.3. It must also guard ANY
    `set_kick_state("chunked")` it finds in the kick-owned lane — the
    cycle-2 and gate-1 receipts disagree on whether `:921` writes, and
    D5.3's guard must cover every write site, not only the ones this
    census names. Both parked rows sit under OQ-4 part 2. If a refused
    ingest still reaches the librarian leg, the lane stops and reports,
    because that path could then yield
    `skipped` (§7.5.6).
    Resolved in r7 by controller reads at `origin/main` (`eee4cbbb`):
    the two receipts read together are confirmed. The refusal downcast
    reaches the `:901` write with a NULL `error` and returns `Ok`
    without synthesis; the `:921` gate performs no ledger write of its
    own. The r7 correction: the refusal row carries no error text, so
    "with an error" earlier in this item reads "with a NULL `error`".
16. The mode rule for `has_mode_eligible_item` rests on the RR-3 receipt:
    the fact, edge and task loop runs only in `Synthesize` mode. The
    receipt gives no line pin. The implementation lane must read the
    `validate_llm_output` body and list each item kind with the modes
    that read it before it writes the helper.

---

## Errata

Every measurement record this test plan promises (implementation-plan §5),
recorded by the implementation lane (CT kanban 1, PR #477, 2026-12-09).
The T9 independent reviewer confirmed each entry (review report 12m8s,
2026-12-09; all gates re-run green, zero open findings, every deviation
ACCEPTED).

**Base commit and clippy baseline (§1 condition 4).** Branch base:
`origin/main` = `13cd614e` (post-#476). Clippy pre-flight at the base:
zero findings (`CLIPPY_RC=0`). Lib baseline: 2360 passed / 4 failed /
2 ignored — the 4 exactly the wiki-known issue-#178 parallel-run flake
set; canonical serial receipt 8 passed / 0 failed. Integration baseline
31/0. Final state at review: lib 2406 passed / 0 failed / 2 ignored
(the flake set was fixed in T6), clippy `-D warnings` clean, integration
38/0 across `pipeline`, `pipeline_config`, `librarian_evidence_e2e`,
`mcp_write_integration`, `vitest run` green.

**§7.5.5 caller table (D8).** Production `generate_summary` callers:
pipeline worker (`pipeline/mod.rs:342`, trigger: vault ingest jobs incl.
sweep/rescue and reconcile), kick-owned lane (`wisdom_deposit.rs`
outcome writes, trigger: deposit-time kick), `ct librarian run`
(`tools/src/cmds.rs:1304`; README.md:242, trigger: human-started pass),
test seams `db/wisdom.rs` (capture-path kicks). The startup reconcile
scan reaches synthesis only through the pipeline worker and applies the
same-hash no-op. No new production caller; no re-queue loop.

**§7.5.6 `Ok`-return census.** `generate_summary_inner` (mod.rs:314): 5
exits — index-mode folder, tier skips fact extraction, supersession
deposit, recall-style folder, and the vanished-source class (the five
deliberate-skip rows, spec table +9). `run_synthesis_with_completer`
(synthesis.rs:1633): 5 exits — clean-watermark gate (`:1788`), trigger
vanished (`:2001`), failure-with-vanished-source (`:2011`),
evidence-vanished continue (`:2088`), success (`:2135`). Every exit
matches a table row; no unclassified exit.

**§12 evidence-limit results (item by item, controller reads at
`origin/main` `eee4cbbb` + T0).** (1) empty-`validated` guard at
`synthesis.rs:1965` with watermark stamp `:2000`; (2) candidate-gate
drop + `continue` ~`:1147`; (3) unsupported-op silent drop `_ => {}`
`:1298` — now a reported drop (D7); (4) hub-target/area-carrier drops
carry reasons `:1202/:1228`; (5) `validate_llm_output(raw:
&LlmSynthesisOutput)` `:1103`; (12) watermark gate `if !force` `:1771`
+ `is_doc_clean` `:1782`; (15) refusal downcast → chunked NULL-error
write → `Ok`, the `:921` gate performs no ledger write, the outer
failed write, and the only kick `chunked` write site is the one guarded
write (D5.3); (16) the fact/edge/task loop is gated by
`mode == SynthesisMode::Synthesize` `:1180`. All verified; no stop
rule triggered.

**Final §6.3 sweep table.** Dispositions (hits recorded in the LEDGER
T0 and T8 entries; searches re-run post-T8): `deposit_kick_state` 110
hits (Rust schema `db/connection.rs` — T1; Rust writers
`wisdom_deposit.rs`/`db/wisdom.rs` — T4/T5/T6; readers
`db/queries.rs`, `librarian/synthesis.rs`, integration tests — no
change); `queued_watcher|no_ingest_host` 145 hits (status mapping and
descriptions — T8 D9; CHECK DDL — T1; writers — T4/T5/T6; no change
elsewhere); `set_kick_state|wisdom_deposit_status` 77 hits (writers —
T4/T5/T6; description — T8; `search/mod.rs`, `tool_dispatch.rs`,
`librarian/{supersession,synthesis}.rs` readers — no change); quoted
state literals 12 files — no ledger `match` arm or serde enum exists in
production (the SQL CHECK is the only enforcement, T1-covered);
`ts-rs|specta|typeshare` 1 hit (`db/wisdom.rs` `QueueStatementOutcome`
— different domain, no ledger states); TS state consumers 0 (the
`ingested` hits in `src/` are timeline event-kind labels — a different
domain) → no TS regeneration; **outbox**: confirmed — no outbox module
carries the ledger (the T0 §6.1 index check found the only
`deposit_kick_state` hits in `outbox/postgres.rs` are SQL-text
mentions, not consumers). `wisdom_pending`
(`tool_dispatch.rs:1749` → `wisdom_deposit.rs:1444`): no change — it
does not read `deposit_kick_state`; its "pending" means a deposit that
awaits librarian evidence, never the ledger state.

**Downgrade record (§10).** An older binary that knows only V34 opens a
V35 brain: its V25/V35 stamps are `INSERT OR IGNORE` gated on
`stamped >= 22`, so it never stamps the brain down and never writes
`skipped` (backward-compatible CHECK). An older `wisdom_deposit_status`
reads a `skipped` row it does not know as an unknown state: the status
row passes the stored state string through verbatim (no match arm, no
catch-all remap — verified in T8's §7.6.1 disposition), so the UI shows
the literal `skipped` token rather than silently misreporting it as
`pending` or `ingested`; the description's state list (D9) documents
the token for newer consumers.

**Two-machine benchmark (§11).** WAIVED by owner ruling 2026-12-09
(Kurt VanDusen, Discord msg 1580332408295657663): same rationale as the
Dec 5 #396 waiver — synthesis completion and local deposit-ledger state
transitions only; zero cross-machine fact/outbox changes. Recorded here
and in the PR body (T10 appendix).

**V35 slot renumber (§6.1 step 6).** None — slot 35 was free and held;
the tail predicate reads the live preceding stamp (`OKF_V03_MIRROR_VERSION`).

**Deviations accepted by the T9 reviewer (2026-12-09).**
(1) §7.4.10's typed-refusal pin goes through the extracted
`host_unavailable_exit` helper instead of the real kick path — the sole
`IngestRefused` raise site is force-gated (`pipeline/mod.rs:1041`,
inside `if force_rechunk`) and the kick passes `force=false`, so the
real kick path cannot trigger a typed refusal today; the ruling-B
branch is pinned at the helper (reviewer verified the premise).
(2) T6 converted the pre-existing raw `std::env` test-env mutation
(outbox `ConnectedBrainEnv`, tool_dispatch `test_ctx`) to
`temp_env`-scoped helpers (`connected_brain_test`, `stub_env_test`, 11
`#[tokio::test]` conversions) — behavior-preserving, and it FIXES the
wiki-known issue-#178 parallel flake set (full lib 0 failed since T6).
(3) T7 re-exported `pipeline::watchdog::sweep::{InFlightClaims, sweep}`
from lib.rs (Heartbeat pattern) so the integration tests drive the
production drain; `InFlightClaims` gained `is_empty()` (clippy
`missing_is_empty`) and one sweep test asserts `!is_empty()`.
(4) OQ-4 part 2 ruling A flipped two pre-existing pins
(`capture_statement_dedupes_duplicate_slugs`,
`kick_ingests_from_vault_not_cwd`) from `chunked` to `no_ingest_host`.
(5) `run_kick_with`/`run_kick` return the D5.2 state string (Err
outcome persists `failed` and returns `failed`; the dispatch handle
stays `JoinHandle<()>`). Clarification (WI-C, #482, owner ruling a): the
Err outcome persists `failed` and returns the state it reads back after
that persist; a failed read-back returns `failed`.
(6)-(13) The eight queued acceptance-pin flips recorded in the LEDGER
(T2/T3/T4/T6 entries): `areas_write_path_candidate_gate_drop_is_reported`
asserts the D7 reason; the areas_carrier no-prefix e2e admits `failed`
with the candidate-gate reason; the areas_write_path measurement helper
admits the two deliberate drop-class failures;
`watcher_lane_success_resolves_ingested_or_skipped_by_watermark` rename;
the failure-helper pending case; the non-synthesis-error rename to
`_lands_failed_under_oq2_a`; the clobber-test pending case; the T6
`chunked`→`no_ingest_host` flips (same as (4)). Each verified in code
and green by the reviewer.

**Post-T10 pre-merge ladder additions (2026-12-09, ready-state review).**

(14) **Kick probe DB error is `Err`, never `skipped`** — the probe
error propagates through the closure `Err` arm and the outer failure
write records `failed` with the reason;
`resolve_kick_outcome_probe` pins it (RED→GREEN: the
pre-fix helper returned `Ok("skipped")` on a probe DB error, silently
recording a terminal state for a successfully synthesized deposit —
ladder rung 1 finding, verified against the census table). The D2
file-read degradation (None hash → not-current skip) is unchanged.
(15) **`two_lane_all_dropped_is_bounded_at_two` load-sensitivity
(known limitation, no code change).** The test's shape is normative
(§7.5 item 4: the modeled watcher stop must land inside the kick's
~2.5 s lock-retry window); a poll/barrier restructure would deviate
from the mandated description. Under CI scheduler load the kick could
give up as `queued_watcher` before the release (count stays 1, row
reads `queued_watcher` — a diagnosable failure signature, not a
silent false pass). Accepted with that signature documented here.

(16) **CodeRabbit ready-state review (19 findings) — controller
dispositions (2026-12-09, verified read-only by two verification
children).** VALID, fixed this fold: the candidate-gate drop reason
interpolates the raw `existing_id` (`synthesis.rs:1147`) — now
`clean_reason_value`-cleaned like the D7 branch (r7 MINOR-5); five
test-strengthening folds (`areas_carrier` no-prefix e2e asserts
`failed` + reason + zero rows unconditionally; `areas_write_path`
`run_deposit` takes a per-fixture expected outcome; the T4 fault
injection is an explicit child-arm argument, no longer an env read in
the shared wiring fixture; the T4 parent rejects any `panic
processing` line; the §7.5.3 fixture replays the §7.5.2 same-hash step
before the byte edit; the §7.4.3 test's fixed sleep is replaced by a
cfg(test) retry gate parked at the kick's first rejected lock
acquisition — production retry policy unchanged). REFUTED (premise
false / spec-conformant): the `wisdom_deposit_status` D9 text is
mandated verbatim by D9 and pinned by a source-level test; the
"configured completer" §7.3.8 pin is satisfied by the untyped
completer-build failure; the stamp/probe model re-resolution is
deterministic under a stable config (divergence needs a mid-job config
mutation, out of scope). DEFERRED to follow-up issues / owner menu:
the pre-seed watcher-outcome window (#479), the heal-tick rechunk
census correction below (#480), the facts-only designed-empty
discriminator ruling (#481), the kick persistence-error signaling
contract (#482), and the #475 closes-line question (owner, per
handoff — #474/#475 verified DUPLICATES 2026-12-09; OWNER RULING
2026-12-09, Discord msg 1580344389643931759: option 1 — the
owner-approved `closes #475` line stands; at merge #475 closes and
#474 REMAINS OPEN as the single tracked follow-up for the gap).
(17) **Census correction (§7.5 item 6 area, heal tick).** The claim
"the heal tick queues `indexed` documents for embedding only. It never
reaches `generate_summary`" is WRONG in one path:
`requeue_unembedded_docs` sends `PipelineJob::rechunk`
(`pipeline/mod.rs:1384`), whose `Ok` arm reaches
`generate_summary` (`pipeline/mod.rs:337-339`) — an indexed document
with NULL `embed_key` can re-enter synthesis autonomously (and
re-pay an LLM call). Whether that path needs a D8-style guard is
OPEN (follow-up issue #480); the census table above is otherwise
unchanged.

(18) **Rung 2 (Sonnet xhigh, 2026-12-09) MAJOR refuted as
spec-conformant; residue tracked.** The rung claimed the watcher lane
"defeats OQ-4 part 1 ruling A" by landing a seeded `no_ingest_host`
row at terminal `failed` when no provider is configured. Verified
against the settled rulings: OQ-2 → A mandates `failed` on EVERY
watcher synthesis error (zero exceptions; the §7.3.8 table pins
untyped → failed; two tests + the Errata pin-flip record the
behavior), OQ-4 part 1 → A is satisfied because synthesis DID run
(and errored) — the outcome write advanced the row — and D8's
normative conclusion pins that no autonomous scheduler re-drives a
`failed` row (recovery: new bytes/deposit → new row lifecycle, or a
person's pass, pinned by
`status_suppresses_stale_failed_error_after_later_success`). §12
settles the rulings; no amendment. The REAL residue — the watcher
worker lacks the kick's generation-config gate, so the same no-host
condition lands `no_ingest_host` on the kick and `failed` on the
watcher — is recorded as follow-up #483 (harmonization candidate;
owner ruling required before implementation).

(19) **Rung 3 (Haiku depth-max, 2026-12-09, APPROVE WITH NITS) —
dispositions.** (a) MINOR, spec gap → owner menu: the `archive` op's
unresolvable/unknown-target paths (`synthesis.rs` ~1273/~1295)
`continue` without pushing a D7 reason, so an archive-only bad output
fails with the defensive "no drop reason recorded" text. Amending the
D7 table (a fourth reported drop class) is an owner amendment — NOT
folded in this PR. (b) MINOR, explicitly non-blocking per the rung
("consistent with the spec's D5.1 wording… not a defect against the
spec"): a terminal `failed` row is not overridden by a later
current-watermark success on this lane; this is D8's own
no-autonomous-retry design (recovery: new bytes/deposit → new row
lifecycle, or a person's pass, pinned by
`status_suppresses_stale_failed_error_after_later_success`) — recorded
here as an accepted limitation; overriding `failed` on success would
need a ruling. (c) MINOR, fixed here: the ROADMAP done-mark wording
now follows the ROADMAP/AGENTS lifecycle rule (done mark written
pre-merge, recording the expected merge day; the follow-through
commit touches the spec folder only).

(20) **T3 (Opus effort medium, 2026-12-09, REQUEST CHANGES, no
blockers) — dispositions.** M1 VERIFIED REAL and fixed RED→GREEN
(`synth331_summarize_blank_summary_update_is_all_dropped_not_
designed_empty`): a PRESENT-but-blank `summary_update` was silently
filtered out of the Summarize-mode eligibility count, contradicting
the §1 normative definition ("a blank field counts as carried; only a
missing field does not") and leaving the §2.1 silent-success path open
on the Summarize lane (blank summary → designed empty → `Ok` +
watermark → `ingested`). The fix counts a present `summary_update` as
carried; the existing empty-item mechanism then fails the leg with the
reported reason. M2 (a `queued_watcher` row is never advanced when the
watcher-lane INGEST leg errors — embed failures, read errors, panics —
though the description promises transience) is an owner menu item: the
OQ-2 ruling covers SYNTHESIS errors only and the spec does not answer
the ingest-leg case → follow-up #484 (options: a best-effort failure
write in the ingest `Err` arm, or a scoped caveat in the description).
m1 (in-code `#475` citations) fixed: retargeted to #474 per the owner's
duplicates ruling (Errata (16); the LEDGER records the retarget). m2
(the D7 unknown-target reason failing a Summarize designed empty) is
the same class as follow-up #481 and is cited there. m3 (LEDGER vs
Errata/ROADMAP drift) fixed (see the LEDGER reconciliation). m4 (the
`sweep`/`InFlightClaims` re-export shipped ungated) fixed: gated on
`test-utils` like the Heartbeat export it mirrors — CI builds all
integration targets with the feature. m5 (schema-comment indent)
fixed.

(21) **T4 (Fable effort high, 2026-12-09, APPROVE WITH NITS — no
blockers, no majors) — dispositions.** MINOR 1 (the supersession
"not applied yet" arm at wisdom_deposit.rs:569 is unreachable after
D3/D4 — a supersession deposit always lands `skipped`, census
librarian/mod.rs:344-349): RECORDED, no code change — the spec never
mentions the arm and extending it to `skipped` is a behavior change
needing a ruling. MINOR 2 (the outer failure persist is unguarded and
the return is not a read-back): APPENDED to follow-up #482 (its
scope; the narrow overwrite window is recorded there). MINOR 3 (the
description's "queued_watcher is transient" overstates — the
out-of-worker case and the `worker_vault_root` None skip): APPENDED
to follow-up #484. MINOR 4 (the "defensive only" comment contradicts
Errata (19a)): FIXED. MINOR 5 (clean_reason_value's partial
guarantee): doc comment corrected to state the actual scope; the
pre-existing §6.5/§6.6 raw interpolation is byte-pinned (§7.2 case
i) and left unchanged. MINOR 6 (a model emitting `""` instead of
null for "no change" now fails no-op Summarize documents —
spec-conformant per §1): RECORDED as a post-merge watch item; the
prompt does not instruct null/omit and a prompt change is product
behavior outside this spec. MINOR 7 (the flip scan is O(rows) over
long-lived `no_ingest_host` rows per job): RECORDED as a cheap
pre-filter optimization (agents-prefix pre-filter); deposit counts
do not warrant it in this PR. MINOR 8 (the §7.4.3 test retry gate is
process-global): RECORDED — `KICK_SERIAL` bounds it (only one kick
is inside the retry loop at a time; a cross-test arrival pollutes
the counter but the owning test's assertions remain valid and the
gate degrades gracefully when unarmed). NITs fixed: the
"after the rename" comment (the rebuild does not rename), the V25
fixture comment (clarified the six-state shape is pre-V35), the
ROADMAP glued sentence, the stale spec Branch line. LEDGER T6/T8
historical `#475` citations left as-written (correct at the time);
the reconciliation note explains the retarget.

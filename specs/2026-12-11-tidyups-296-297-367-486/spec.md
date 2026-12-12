# Spec: Tidy-ups bundle — #296, #297, #367 (items 2/3/4/5/7), #486

Status: Implemented (2026-12-12 — merge commit aeea108c, PR #492; T0-T10 complete, 16/16 battery legs RC=0; 3-3 review cycle converged, receipts in reviews/ledger.md)
Issues: #296, #297, #367, #486
Branch: lane/296-297-367-486-tidyups

This spec bundles four low-risk tidy-ups into one pull request (PR).
Each work item (WI) stands alone. No WI depends on another WI.

| WI | Issue | Kind | Surface |
|----|-------|------|---------|
| WI-A | #296 | CSS change | queue modal width |
| WI-B | #486 | test-only change | focus assertion race |
| WI-C | #297 | Rust change | watcher re-arm with backoff |
| WI-D | #367 | Rust changes + spec errata + one test-only change | items 2, 3, 4, 5, 7, 8 |
| WI-E | — | docs folds | ROADMAP entries, status-line ruling |

Lane constraints (hard, from the lane brief):

- The PR must open zero new GitHub issues. Discoveries go to §9 Errata
  or `docs/ROADMAP.md`.
- `ct.rs` edits must stay inside the wisdom-deposit helper region
  (`tools/src/bin/ct.rs:891-925`). The command enum must not change.
- `tools/src/cmds.rs` edits must stay inside the
  `wisdom_areas_rename_cmd` body (`tools/src/cmds.rs:2713-2790`).
- The PR must not edit `src-tauri/src/librarian/synthesis.rs`.
- `src-tauri/src/lib.rs` edits must stay inside the watcher monitor
  block (`src-tauri/src/lib.rs:126-341`; see §3.3 for the boundary).

## 1. Problem

**WI-A (#296).** The queue modal is too narrow for long facts. A long
fact body wraps into a tall, thin column. The reader must scroll a
34-rem-wide box to read one fact.

**WI-B (#486).** One frontend test fails under full-suite load. The
test "returns focus to the re-enabled Continue button when the ack
fails (PR #478)" asserts focus once, with no wait. Under parallel
worker load, focus is still on `div.dialog-surface`. In isolation the
test passes 3 of 3 runs.

**WI-C (#297).** A transient vault-lock contention at watcher start
latches the watcher health to `Degraded`. No code path re-arms the
watcher afterwards. The degraded badge stays until the person restarts
the app. INTENT rule 14 requires CT to degrade and recover, not to
stay broken behind a stale badge.

**WI-D (#367).** The areas follow-up issue lists ten items. This PR
fixes five of them:

- Item 2: `ct wisdom areas rename` refuses with a false "not
  configured" reason when the `wisdom` block failed to load. The
  strict loader discards the real reason.
- Item 3: the rename SQL builds one `IN (?, …)` list per statement. A
  large rename can exceed the SQLite host-parameter limit.
- Item 4: the areas spec §9.2 describes a `band_predicate_where`
  signature that the shipped code does not have.
- Item 5: the glob semantics for areas patterns are implicit. No test
  pins whether `*` matches `/`.
- Item 7: a whitespace-padded `--repo-path` value degrades silently to
  `no_prefix` instead of a clear refusal.

§7 records the disposition of the other five items (1, 6, 8, 9, 10).

## 2. Root cause with evidence

### 2.1 WI-A — queue modal width (#296)

Two components render the shared `.queue-modal` class:

- `src/components/queue/ConfirmDenyModal.tsx:61` — the per-fact
  Confirm/Deny dialog that Queue mode opens
  (`src/components/modes/QueueMode.tsx:370`).
- `src/components/queue/UnverifiedPromptModal.tsx:182` — the
  "Worth verifying?" prompt (class `queue-modal queue-prompt-modal`).

The width rule is `src/index.css:3794`:

```css
.queue-modal { ... max-width: 34rem; width: min(34rem, 92vw); max-height: 80vh; overflow-y: auto; ... }
```

`git log -S 'width: min(34rem, 92vw)' -- src/index.css` returns only
`a69b1e5e` (2026-10-21). The rule is unchanged since the modal
shipped. No `.queue-prompt-modal` rule exists in `src/index.css`, so
both modals share the one width.

**Finding 1 verification (out of scope).** Issue #296 finding 1 said
the modal had no visible close control. The spec author read
`ConfirmDenyModal.tsx` on this tree. The close paths exist:

- A visible Cancel button: `src/components/queue/ConfirmDenyModal.tsx:95-97`.
- Escape closes the modal: `src/components/queue/ConfirmDenyModal.tsx:34-40`.
- A backdrop click closes the modal: `src/components/queue/ConfirmDenyModal.tsx:55-57`.

`a69b1e5e` (2026-10-21) added the Cancel button and backdrop click.
`8b074816` (2026-10-22) added the focus trap and the prompt-modal
Escape mapping. The prompt modal also has two visible close buttons
("Snooze for a week", "Not now") and Escape
(`src/components/queue/UnverifiedPromptModal.tsx:95-99`). §7 records
the disposition.

### 2.2 WI-B — focus flake (#486)

The failing assertion is
`src/__tests__/EphemeralDisclosureModal.test.tsx:153`:

```tsx
await screen.findByText(/could not save the acknowledgement/i);
const button = screen.getByRole("button", { name: "Continue" });
expect(button).toBeEnabled();
expect(button).toHaveFocus();
```

The component moves focus in two separate effects
(`src/components/privacy/EphemeralDisclosureModal.tsx:36-41`):

1. A layout effect parks focus on the dialog while the acknowledgement
   is in flight (`:36-38`). The dialog element carries
   `className="dialog-surface"` (`:74`).
2. A passive effect hands focus back to Continue when the
   acknowledgement fails (`:39-41`).

The race:

1. The rejected promise sets `ackError` and clears `acknowledging`.
2. React commits the error text. `findByText` resolves on that commit.
3. React runs the passive effect after the commit. Under load, the
   scheduler runs it late.
4. Line 153 asserts before the passive effect runs. Focus is still on
   `div.dialog-surface` from step 1 of the parking sequence.

This matches the observed failure exactly: focus on
`div.dialog-surface`, not on Continue. The product behavior is
correct. The defect is a test-side race only. It is the same race
class that spec `specs/issue-386-focus-flake/spec.md` fixed for
`UnverifiedPromptModal`.

**Sibling with the same race.**
`src/__tests__/MigrationDisclosureModal.test.tsx:124` makes the same
unwaited `toHaveFocus()` assertion. Its component uses the same
layout-park plus passive-return pair
(`src/components/privacy/MigrationDisclosureModal.tsx:34-39`). No run
has failed there yet. §3.2 fixes it defensively.

### 2.3 WI-C — watcher stays degraded after a transient failure (#297)

The watcher lifecycle in `src-tauri/src/lib.rs`:

1. `start_file_watcher_inner` (`:1539`) acquires the vault lock with
   `VaultLock::acquire` (`:1901-1906`). Contention returns `Err`.
2. The wrapper's `Err` arm latches degraded and spawns a fresh monitor
   (`:2046-2054`): `latch_watcher_degraded(app, "watcher start failed:
   …")` then `replace_monitor(&monitor, app)`.
3. `latch_watcher_degraded` (`:161`) appends to `errors.log` and sets
   `WatcherHealth::Degraded`.
4. `spawn_watcher_monitor` (`:246`) ticks after 5 s, then every 60 s.
   No handle is registered in `WatcherStarted`, so each tick reads
   `None`.
5. `monitor_tick_verdict` (`:207`) maps `None` to
   `degraded_now: true` (`:208-214`). The monitor logs once and then
   `continue`s (`:309-327`).
6. Only `clear_watcher_degraded` (`:180`) sets `Working` again. Two
   paths call it: a clean monitor tick (`:337`) and a successful
   registration (`:2043`). A clean tick needs a registered handle.
   A registration needs a new `start_file_watcher` call.

No code path calls `start_file_watcher_inner` again after step 2. The
`spawn_watcher_monitor` doc comment (`:236-245`) already accepts a
stale `Degraded` "until the next start/restart". For a transient lock
contention, nothing triggers that next start. The badge persists
until the app restarts.

### 2.4 WI-D item 2 — rename uses the strict loader

`wisdom_areas_rename_cmd` (`tools/src/cmds.rs:2713`) loads the config
with strict `BrainConfig::load` (`tools/src/cmds.rs:2741-2742`). A
missing `wisdom` value refuses with "rename refused:
wisdom.areas_paths is not configured" (`tools/src/cmds.rs:2743-2749`).

The strict loader falls back to the lenient loader when the typed
parse fails (`src-tauri/src/config/mod.rs:2150-2168`). The fallback
keeps `report.config` and discards `report.diagnostics`. The
`WisdomConfig` deserializer routes a bad `wisdom` block into that
fallback (`src-tauri/src/config/mod.rs:1647-1653`). The lenient loader
then drops the block and records the reason as a diagnostic
(`src-tauri/src/config/mod.rs:2304-2323`).

The result: both loaders produce the same `wisdom` value. Only the
lenient loader keeps the reason. The strict path swallows the reason,
so the refusal says "not configured" for a block that IS configured
but did not load. The operator gets a false reason and no repair hint.

`wisdom_match_cmd` already uses the lenient loader and prints every
diagnostic (`tools/src/queries.rs:1249-1265`).

**Why the lenient loader is safe here.** Write commands use the strict
loader on purpose (`tools/src/cmds.rs:632-635`,
`tools/src/cmds.rs:862-864`). The
lenient loader resets unparseable generation, embedding and privacy
blocks to defaults. A write-back would then persist those defaults.
The rename never writes the config back:

- The command body reads `cfg.wisdom` only (`tools/src/cmds.rs:2743`).
- `areas_rename` takes `&WisdomConfig` and writes database rows only.
  `src-tauri/src/db/areas_rename.rs` holds no `BrainConfig` reference
  and no `write(` call.

A read-only consumer cannot persist the reset defaults. The hazard
that forces strict loading on writers does not apply.

### 2.5 WI-D item 3 — unchunked `IN` lists

`src-tauri/src/db/areas_rename.rs` binds whole id lists into single
statements. Each list builds its placeholders with `in_placeholders`
(`src-tauri/src/db/entities.rs:396-398`), with no chunking:

| Site | Statement | List | Extra binds |
|------|-----------|------|-------------|
| `:166-180` (`IN` at `:170`) | capture `SELECT id` | `repo_group` | 1 (`?1` = old) |
| `:223-232` (`IN` at `:227`) | `MAX(updated_at)` | `ids` | 0 |
| `:241-254` (`IN` at `:246`) | `UPDATE … SET area` | `ids` | 2 (`?1`, `?2`) |
| `:276-290` (`IN` at `:284`) | payload re-`SELECT` | `ids` | 1 (`?1` = new) |
| `:484-499` (`IN` at `:489`) | `probe_pending_area_sweep` | `repo_group` | 0 |
| `:551-562` (`IN` at `:556`) | `sweep_pending_proposal_areas` | `repo_group` | 0 |

The lane brief named five sites. The tree shows a sixth at `:556`,
with the same shape as `:489`. This spec covers all six.

`ids` grows with the number of facts in the renamed area. A rename of
more than 32,766 facts exceeds `SQLITE_MAX_VARIABLE_NUMBER` on the
bundled build (`src-tauri/src/db/edge_purge.rs:77-79`). The statement
then fails with "too many SQL variables". The rename refuses on the
areas that need it most.

`FactTemporal::load_many` (`src-tauri/src/db/commit.rs:1368`) already
chunks its own `IN` list at 500 ids (`:1374`). It needs no change.

The precedent is `purge_edges_for_entries`
(`src-tauri/src/db/edge_purge.rs:113-130`): a
`for chunk in entry_ids.chunks(BATCH_PURGE_CHUNK)` loop
(`src-tauri/src/db/edge_purge.rs:115`), with placeholders built per
chunk. `BATCH_PURGE_CHUNK` is 8000 (`src-tauri/src/db/edge_purge.rs:80`).

### 2.6 WI-D item 4 — spec §9.2 diverges from `band_predicate_where`

`specs/2026-11-14-areas/spec.md:100` (§9 item 2) declares
`band_predicate_where(bindings: &BandBindings) -> String`.

The shipped function is `pub fn band_predicate_where` at
`src-tauri/src/wisdom_match.rs:788`:

```rust
pub fn band_predicate_where(
    bindings: &BandBindings,
    has_area: bool,
) -> (String, Vec<(String, rusqlite::types::Value)>)
```

Two differences:

1. The function takes a second parameter, `has_area`. It selects the
   pre-V30 degraded shape, where the `area` column does not exist
   (`src-tauri/src/wisdom_match.rs:822-829`).
2. The function returns a pair: the SQL fragment and the named binds.
   Every config value travels as a `:band_N` bind, never inline
   (`src-tauri/src/wisdom_match.rs:781-785`).

The one call site passes `temporal.has_area`
(`src-tauri/src/wisdom_match.rs:1237`). The code doc comment already
names this as a "post-merge errata candidate"
(`src-tauri/src/wisdom_match.rs:786-787`). The code is correct. The
spec text is stale.

### 2.7 WI-D item 5 — implicit glob semantics

CT builds every areas glob with plain `Glob::new`. No site calls
`GlobBuilder` or `literal_separator`. The four build sites:

- `src-tauri/src/config/hub_resolver.rs:112` — parse-time validation.
- `src-tauri/src/config/hub_resolver.rs:172` — the resolver cache set
  that `match_area` uses (`src-tauri/src/config/hub_resolver.rs:569-582`).
- `src-tauri/src/db/areas_set.rs:452` — the overlap-warning walk.
- `src-tauri/src/db/areas_check.rs:217` — the `ct wisdom areas check`
  walk.

Verified fact from the vendored crate source (globset 0.4.22,
`src/glob.rs:250`): `literal_separator` defaults to `false`. With that
default, `*` matches `/`. So the areas pattern `src/*` matches
`src/a/b.rs`, not only `src/b.rs`.

No test pins this. No comment at a build site states it. A future
`globset` default change, or a well-meant "fix" at one site, would
change matching silently. A change at one site only would also make
the four sites disagree.

### 2.8 WI-D item 7 — `--repo-path` whitespace

`wisdom_deposit_cmd` (`tools/src/bin/ct.rs:891-925`) absolutizes the
`--repo-path` value (`tools/src/bin/ct.rs:904-910`):

```rust
let repo_path = repo_path
    .map(std::path::absolute)
    .transpose()?
    .map(|p| p.to_string_lossy().into_owned());
```

`std::path::absolute` treats leading whitespace as part of a relative
path. The value `"  /home/u/repo"` becomes `<cwd>/  /home/u/repo`. No
configured root prefixes that path. The deposit door then reports
`hub_reason: "no_prefix"`
(`src-tauri/src/config/hub_resolver.rs:356-358`). The operator sees a
generic miss, not the padding mistake. Two worse cases follow from the
same code:

- The empty value `""` makes `std::path::absolute` return an
  `InvalidInput` error. The command fails with an opaque I/O message.
- A whitespace-only value `"  "` becomes `<cwd>/  `. When the current
  directory sits inside a configured checkout, the deposit can bind to
  that checkout's hub. The operator never asked for that hub.

## 3. Proposed change

### 3.1 WI-A — widen the queue modal (#296)

Edit the one `.queue-modal` rule at `src/index.css:3794`:

- Change `max-width: 34rem` to `max-width: 48rem`.
- Change `width: min(34rem, 92vw)` to `width: min(48rem, 92vw)`.
- Add `overflow-wrap: anywhere`. A long path or URL in a fact body
  must wrap inside the box, not force a horizontal scroll.
- Keep `max-height: 80vh` and `overflow-y: auto` unchanged. A tall
  fact must still scroll inside the modal.

All other declarations in the rule stay byte-identical. The change
applies to both modals that render `.queue-modal` (§2.1). Both modals
show fact bodies, so both gain the width. The rule must stay outside
the `prefers-reduced-motion` block; that block must remain the final
rule in the file (`src/__tests__/a11y-contrast.test.ts` asserts its
position).

The `92vw` bound keeps the modal responsive. On a window narrower than
about 52rem, the `92vw` term governs, as it does today.

No component file changes. Finding 1 stays out of scope (§7).

### 3.2 WI-B — wait for focus settlement (#486)

This change is test-only. No product file changes.

Fix 1 — `src/__tests__/EphemeralDisclosureModal.test.tsx:153`. Wrap
the focus assertion in `waitFor`:

```tsx
await screen.findByText(/could not save the acknowledgement/i);
const button = screen.getByRole("button", { name: "Continue" });
expect(button).toBeEnabled();
await waitFor(() => expect(button).toHaveFocus());
```

Add `waitFor` to the existing `@testing-library/react` import
(`src/__tests__/EphemeralDisclosureModal.test.tsx:7`).

Fix 2 (defensive, same race class) —
`src/__tests__/MigrationDisclosureModal.test.tsx:124`. Apply the same
wrap and the same import change
(`src/__tests__/MigrationDisclosureModal.test.tsx:6`). No run of this
test has failed. The component has the same passive focus-return
effect (§2.2), so the same race exists. The implementer must not wrap
any other assertion in either file.

`waitFor` polls until the assertion holds or its default timeout
expires. If the passive effect never runs, `waitFor` times out and the
test fails. The wrap keeps the assertion strength. It removes only the
race. The `toBeEnabled()` line stays unwrapped: `findByText` resolves
on the same commit that re-enables the button, so it does not race.

### 3.3 WI-C — re-arm the watcher with bounded backoff (#297)

**Region boundary.** All edits must stay inside the watcher monitor
block of `src-tauri/src/lib.rs`: from `struct WatcherStarted` (`:126`)
to the end of `spawn_watcher_monitor` (`:341`). The lane brief gave
this region as "~120-260". `spawn_watcher_monitor` starts at `:246`
and its loop body ends at `:341`, so the boundary follows the
function's real end. The edits must not change `start_file_watcher_inner`
(`:1539`), its wrapper `Err` arm (`:2046-2054`), or `replace_monitor`
(`:2065`). The new code calls `start_file_watcher_inner`; it does not
edit it.

**Term.** This spec uses "re-arm attempt" for one call of
`start_file_watcher_inner` that the monitor triggers after a failed
start. The glossary has no term for this; propose it with the PR.

**Behavior.** When a monitor tick finds no registered watcher handle,
the monitor must schedule a re-arm attempt on a bounded backoff. A
successful attempt registers the watcher and clears the degraded latch
through the existing success path (`:2042-2043`). After the last
attempt fails, the watcher must stay degraded with one final
`errors.log` line that tells the person how to restore it.

**State.** Add one process-wide backoff record inside the region:

```rust
struct RearmBackoff {
    attempts: u32,
    last_attempt: Option<std::time::Instant>,
    in_flight: bool,
    exhausted_logged: bool,
}

static WATCHER_REARM: Mutex<RearmBackoff> = Mutex::new(RearmBackoff {
    attempts: 0,
    last_attempt: None,
    in_flight: false,
    exhausted_logged: false,
});
```

The record must be process-wide, not per monitor. Every start, success
or failure, replaces the monitor (`:2042`, `:2052`). A per-monitor
counter would reset on each failure, and the backoff would never end.
A `static` keeps the change inside the region; a new Tauri managed
state would need a `.manage(...)` call outside the region.

**Schedule.** Add a constant and a pure decision function beside
`monitor_tick_verdict`:

```rust
/// Minimum gap before re-arm attempt N+1, measured from attempt N.
/// Attempt 1 fires at the first tick that finds no handle.
const REARM_MIN_GAPS: [Duration; 5] = [
    Duration::from_secs(0),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
    Duration::from_secs(600),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RearmDecision { Attempt, Wait, Exhausted }

fn rearm_decision(attempts: u32, since_last: Option<Duration>) -> RearmDecision
```

The function must return:

- `Exhausted` when `attempts >= REARM_MIN_GAPS.len()`.
- `Attempt` when `since_last` is `None` or at least
  `REARM_MIN_GAPS[attempts]`.
- `Wait` in every other case.

The maximum is five re-arm attempts. The monitor ticks at 5 s and then
every 60 s, so the real gaps round up to the next tick. The last
attempt lands roughly 18 minutes after the first failure.

**Monitor change.** In the degraded branch of the monitor loop
(`:309-327`), after the existing latch logic, add one step. It runs
only when `tick` is `None`:

1. Lock `WATCHER_REARM`. If `in_flight` is true, do nothing.
2. Call `rearm_decision(attempts, last_attempt.map(|t| t.elapsed()))`.
3. On `Wait`, do nothing.
4. On `Exhausted`, if `exhausted_logged` is false: set it, then call
   `latch_watcher_degraded` with the reason "watcher re-arm gave up
   after 5 attempts; restart the app, or switch to another vault and
   back, to retry". This writes one `errors.log` line, once per
   exhausted episode.
5. On `Attempt`: increment `attempts`, set `last_attempt` to now, set
   `in_flight` to true. Release the lock. Spawn one detached thread.
   The thread resolves the seven managed states through
   `app.try_state::<T>()`. When a state is missing, the thread clears
   `in_flight` and returns. Otherwise it calls
   `start_file_watcher_inner(&app, …)` and discards the result. It
   then clears `in_flight`.

The monitor must not call `start_file_watcher_inner` on its own
thread. That function calls `replace_monitor`, which stops the calling
monitor and joins it. A self-join would wait the full 2 s timeout and
log a false "did not exit" line (`:148-156`). The detached thread
avoids the self-join: `replace_monitor` stops the old monitor from
another thread, and the old monitor exits within about 200 ms.

A failed attempt needs no new logging as long as it reaches the start
wrapper's `Err` arm, which latches and writes one line (`:2046-2054`)
and then starts a fresh monitor. That fresh monitor's first tick finds
no registered handle and latches its own line, so an attempt that
reaches the arm writes at most two lines, and five attempts bound the
total.

An early `?` inside `start_file_watcher_inner` (e.g.
`canonical_vault_from_config` when the vault directory is missing or
unmounted) bypasses that arm and consumes the attempt silently; the
exhausted line is then the only trace. Two shapes of that bypass are
distinguished:

- **Re-arm failure.** The attempt runs while a monitor already exists,
  and the failure returns before the `Err` arm, so no monitor is
  created or replaced. The existing monitor keeps ticking; it latched
  its "no registered handle" line once at its first degraded tick and
  does not re-write it, but every no-handle tick re-runs the re-arm
  decision, so the gap schedule still drives the next attempt.
- **Initial-start failure.** If the first `start_file_watcher` call
  fails at the same early `?`, no monitor exists at all — no tick
  driver, therefore no re-arm attempt, no exhaustion line, and no
  Degraded latch. The watcher stays down silently until a
  user-initiated `start_file_watcher` or `switch_vault` call succeeds.
  Initial failures do not self-recover by design: the re-arm monitor
  is itself the recovery mechanism, and it cannot exist before a start
  succeeds.

**Reset.** `clear_watcher_degraded` (`:180`) must reset the record:
`attempts = 0`, `last_attempt = None`, `exhausted_logged = false`. It
must not touch `in_flight`; the detached thread owns that flag. Both
recovery paths already call `clear_watcher_degraded`: a successful
registration (`:2043`) and a clean monitor tick (`:337`). A later
failure therefore starts a fresh five-attempt episode.

**Scope of the trigger.** Only the "no registered handle" verdict
(`tick == None`) triggers a re-arm. A registered handle that is dead,
never armed, or reported a notify error keeps today's behavior. §9
records that boundary.

**Comment update.** The `spawn_watcher_monitor` doc comment
(`:236-245`) says a stale `Degraded` lasts "until the next
start/restart". The implementer must add one sentence: a missing
handle now triggers bounded re-arm attempts (#297).

### 3.4 WI-D item 2 — lenient load in rename (#367)

Inside `wisdom_areas_rename_cmd` only (`tools/src/cmds.rs:2713-2790`):

1. Replace `BrainConfig::load(&paths)` (`:2741`) with
   `BrainConfig::load_lenient(&paths)`. Keep the existing `map_err`
   wording for the `Err` case.
2. Print each `report.diagnostics` line to stderr as
   `config: <line>`, before the `wisdom` check. Pass each line through
   `tauri_app_lib::config::redact_wisdom_dup_drop_dir` first, as
   `wisdom_brief_cmd` does (`tools/src/queries.rs:1593-1595`). The
   `config: ` prefix matches the strict loader's own stderr lines
   (`src-tauri/src/config/mod.rs:2133-2137`).
3. Split the refusal on `report.config.wisdom == None`:
   - When `report.config.raw_wisdom` is `Some`, refuse with: "rename
     refused: the wisdom block in <config path> did not load (see the
     config: lines above); fix the block, then retry".
   - Otherwise keep today's "not configured" refusal text unchanged.

Add a comment above the load call. It must state why the lenient
loader is safe here: the command never writes the config back (§2.4).

One message changes for a missing `config.json`. Today the strict
loader fails with an I/O error. The lenient loader returns `Ok` with a
"config.json not found" diagnostic
(`src-tauri/src/config/mod.rs:2196-2215`). The command then prints that
line and refuses as "not configured". Both paths exit nonzero.

`raw_wisdom` is a public field (`src-tauri/src/config/mod.rs:1830`).
The lenient loader sets it only when the block failed to load
(`src-tauri/src/config/mod.rs:2306-2314`).

### 3.5 WI-D item 3 — chunk the rename `IN` lists (#367)

In `src-tauri/src/db/areas_rename.rs`, chunk all six `IN` lists from
§2.5. Mirror `purge_edges_for_entries`
(`src-tauri/src/db/edge_purge.rs:113-130`).

1. Chunk size: reuse `crate::db::edge_purge::BATCH_PURGE_CHUNK` (8000).
   Each rename statement binds the list once, plus at most two scalar
   binds. 8002 stays far below 32,766. Do not add a second constant.
2. Make the chunk size a parameter of a private inner function, so
   tests can run with a small chunk. `areas_rename` keeps its public
   signature and passes `BATCH_PURGE_CHUNK`.
3. Deduplicate `repo_group` once, order-preserving, before any chunk
   loop. A repeated id across two chunks would capture a fact twice.
   The `UPDATE` count check (`:256-262`) would then refuse a valid
   rename.
4. Per statement:
   - Capture `SELECT` (`:170`): loop `repo_group` chunks; append ids.
   - `MAX(updated_at)` (`:227`): loop `ids` chunks; keep the maximum.
   - `UPDATE` (`:246`): loop `ids` chunks; sum the changed counts.
     Keep the single `changed != ids.len()` check after the loop.
   - Payload re-`SELECT` (`:284`): loop `ids` chunks; process rows per
     chunk with the same body. `FactTemporal::load_many` stays one
     call on the full `ids`; it chunks internally.
   - `probe_pending_area_sweep` (`:489`) and
     `sweep_pending_proposal_areas` (`:556`): loop `repo_group`
     chunks; concatenate the rows before the existing per-row logic.
5. Every chunk loop must run inside the existing transaction. A chunk
   failure must roll back the whole rename, as today.

Outbox push order may change within one rename: rows now arrive per
chunk. No consumer depends on cross-row order inside one rename; the
outbox drain orders by `created_at, rowid`
(`src-tauri/src/db/areas_rename.rs:336-340`).

### 3.6 WI-D item 4 — amend the areas spec text (#367)

This change is spec errata only. No code logic changes.

1. In `specs/2026-11-14-areas/spec.md:100` (§9 item 2), replace the
   signature `band_predicate_where(bindings: &BandBindings) -> String`
   with the shipped signature from §2.6. Add one sentence: `has_area`
   selects the pre-V30 degraded shape, and the return carries the
   named binds.
2. Append a new final section `## 20. Errata` to that spec. Add one
   dated entry: "2026-12-11 (#367 item 4, PR for spec
   `2026-12-11-tidyups-296-297-367-486`): §9 item 2 signature amended
   to the shipped form (`wisdom_match.rs:788`, call site `:1237`)."
3. Replace the "Post-merge errata candidate" doc lines
   (`src-tauri/src/wisdom_match.rs:786-787`) with one line: "Spec §9.2
   amended to this signature (areas spec §20 Errata, #367 item 4)."

The areas spec status line must not change. The amendment rides an
owner-reviewed PR, as AGENTS.md requires for spec amendments.

### 3.7 WI-D item 5 — pin the glob semantics (#367)

1. Add a doc comment at each of the four build sites (§2.7). The text
   must be identical at each site:

   ```rust
   // Areas glob semantics (#367 item 5): plain `Glob::new` keeps
   // globset's default `literal_separator(false)`, so `*` matches `/`
   // (`src/*` matches `src/a/b.rs`). Every areas build site must use
   // the same default; tests in hub_resolver.rs pin it.
   ```

2. Add tests to the existing `mod tests` in
   `src-tauri/src/config/hub_resolver.rs` (`:635`). §5 lists them.

No matching behavior changes.

### 3.8 WI-D item 7 — refuse a padded `--repo-path` (#367)

Inside `wisdom_deposit_cmd` only (`tools/src/bin/ct.rs:891-925`),
before the `std::path::absolute` call (`:907-910`):

1. When the value is `Some(p)` and `p.trim().is_empty()`, refuse with
   exit 1: "--repo-path is empty or whitespace-only; pass the checkout
   path or omit the flag".
2. When `p.trim() != p`, refuse with exit 1: "--repo-path has leading
   or trailing whitespace; pass the path without padding".
3. Both refusals must fire before `wisdom_ctx()` (`:911`). The command
   must not touch the brain or the vault on refusal.

The command must refuse, not trim. A trailing space is a legal path
character on Linux, so a silent trim could change the meaning of a
path. §6 records the rejected trim.

The command enum and the `Deposit` argument definitions must not
change.

### 3.9 WI-E — docs folds

1. `docs/ROADMAP.md`, section "Outside the steps" (`:313`): add two
   entries in the format of the existing "Known gap routed out of PR
   #490" entry:
   - "Deferred from #367 by owner ruling (2026-12-11)": item 1 (the
     config reloads 2-4 times per synthesis, and its diagnostics reach
     the output unfiltered) and item 6 (§7). Reason: the item-1 fix
     edits `src-tauri/src/librarian/synthesis.rs`, the re-entry surface
     of the sibling lane's #480. Item 6 shares the diagnostic-filter
     design. No tracking issue under the owner's burn-down freeze.
   - "Optional, not built (#367 items 9 and 10, 2026-12-11)": item 9
     (harden the status-hub re-read) and item 10 (bound the dedupe set
     with a least-recently-used (LRU) policy). Recorded only.
2. `docs/ROADMAP.md`, Step 3 (`:177-194`), in a pre-merge commit:
   - Add dated per-issue done lines for #296, #297 and #367 under the
     step, per the file's done-mark rule (`:40-52`). Name this PR and
     this spec folder.
   - Correct the #465 text. The Gate paragraph says the #354 residual
     ask "spun out to #465 (2026-12-08) and starts here". The Absorbs
     line lists #465. Both must instead record: closed as not planned
     by owner ruling 2026-12-11.
3. `specs/2026-11-13-working-memory-age/spec.md:4`, the Status line:
   - Replace "the residual gap, opt-in to search older records, stays
     tracked in issue #354" with "the residual gap, opt-in to search
     older records, was spun out to #465 (closed 2026-12-11)".
   - Append: "Owner ruled 2026-12-11: the 'search may ask for older
     records on purpose' opt-in is DROPPED as enhancement-scope (not a
     regression), deferred until real caller demand justifies it;
     GitHub issue #465 closed as not planned."

   This edit touches the status line only. No other line in that spec
   changes.

### 3.10 WI-D item 8 — derive the gate-drops count (#367, added by owner ruling 2026-12-12)

The measurement print in `src-tauri/tests/areas_write_path.rs:658`
reports "candidate-gate drops" from a hardcoded `let gate_drops = 1;`
(`:651`). The count must be derived from the measured bucket, not
asserted as a constant. The change is test-only.

Replace the constant with a derivation from the bucket the test
already measures:

```rust
// The fixture deploys exactly one gate-bait proposal (stderr names
// hub-gate). Its drop is measured: the assert above proves it
// committed zero rows.
let gate_drops = usize::from(gate_dropped_committed == 0);
```

And relabel the print so it names the derivation:

```rust
println!(
    "  candidate-gate drops: {gate_drops} (derived: bait committed {gate_dropped_committed} rows)"
);
```

No production file changes. The test file imports no
`heal.rs` / `reconcile` / `synthesis.rs` surface (controller-verified
against the sibling lane's #480 files).

## 4. Files touched

| File | WI | Change |
|------|----|--------|
| `src/index.css` | A | the `.queue-modal` rule at `:3794` only |
| `src/__tests__/queue-modal-width.test.ts` | A | new CSS pin test |
| `src/__tests__/EphemeralDisclosureModal.test.tsx` | B | `waitFor` wrap at `:153`, import at `:7` |
| `src/__tests__/MigrationDisclosureModal.test.tsx` | B | `waitFor` wrap at `:124`, import at `:6` |
| `src-tauri/src/lib.rs` | C | watcher monitor block `:126-341` only |
| `tools/src/cmds.rs` | D2 | `wisdom_areas_rename_cmd` body `:2713-2790` only |
| `tools/tests/ct_areas_rename.rs` | D2 | new CLI tests |
| `src-tauri/src/db/areas_rename.rs` | D3 | chunk loops, inner fn, tests |
| `specs/2026-11-14-areas/spec.md` | D4 | §9 item 2 text, new §20 Errata |
| `src-tauri/src/wisdom_match.rs` | D4 | doc lines `:786-787` only |
| `src-tauri/src/config/hub_resolver.rs` | D5 | comments at `:112`, `:172`; tests |
| `src-tauri/src/db/areas_set.rs` | D5 | comment at `:452` |
| `src-tauri/src/db/areas_check.rs` | D5 | comment at `:217` |
| `tools/src/bin/ct.rs` | D7 | `wisdom_deposit_cmd` `:891-925` only |
| `tools/tests/ct_wisdom_deposit_repo_path.rs` | D7 | new CLI test file |
| `src-tauri/tests/areas_write_path.rs` | D8 | gate-drops derivation at `:651` and print at `:658` only |
| `docs/ROADMAP.md` | E | two "Outside the steps" entries; Step 3 lines |
| `specs/2026-11-13-working-memory-age/spec.md` | E | status line `:4` only |
| `specs/2026-12-11-tidyups-296-297-367-486/` | — | this spec, `plan.md`, `LEDGER.md` |

Files that must NOT change: `src-tauri/src/librarian/synthesis.rs`;
the `Cmd`/`WisdomCmd` enums in `tools/src/bin/ct.rs`; any
`src-tauri/src/lib.rs` line outside `:126-341`; any
`tools/src/cmds.rs` line outside `:2713-2790`; any `tools/src/bin/ct.rs`
line outside `:891-925`; `tools/src/queries.rs` (item 6 is OUT, §7).

## 5. Test plan

### 5.1 Commands

The repo root `Cargo.toml` IS a cargo workspace (`members = ["src-tauri",
"tools"]`, one shared root `Cargo.lock`), but the established convention
still passes `--manifest-path` on every cargo command — keep that.

Before any cargo command, run this pre-flight from the checkout root
(owner directive, see §9 Errata E7 — it supersedes the AGENTS.md
`.cargo-shared-target` default, which is per-worktree for worktrees and
is exactly the duplicate-cache growth the owner banned):

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
df -h /mnt/kv-work   # must show >= 30G free (floor: 30720 MiB)
```

Run Rust commands serially. Do not run two cargo builds at once.

Rust, focused (run first):

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib watcher_ -- --test-threads=1
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib areas_rename -- --test-threads=1
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib hub_resolver -- --test-threads=1
cargo test --manifest-path tools/Cargo.toml --test ct_areas_rename -- --test-threads=1
cargo test --manifest-path tools/Cargo.toml --test ct_wisdom_deposit_repo_path -- --test-threads=1
```

Rust, full gates (the CI commands, verbatim):

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo fmt --manifest-path tools/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1
cargo test --manifest-path tools/Cargo.toml -- --test-threads=1
```

Node (vitest), from the checkout root:

```bash
pnpm vitest run src/__tests__/EphemeralDisclosureModal.test.tsx src/__tests__/MigrationDisclosureModal.test.tsx src/__tests__/queue-modal-width.test.ts
pnpm test
pnpm run lint
pnpm run typecheck
pnpm run test:a11y
```

The implementer must read the real output of every command. A
summary line alone is not evidence.

### 5.2 What each test pins

**WI-A.** New file `src/__tests__/queue-modal-width.test.ts`. It reads
`src/index.css` as text, as `src/__tests__/a11y-contrast.test.ts:9`
does. It extracts the `.queue-modal {` rule body and asserts:

- `max-width: 48rem` is present;
- `width: min(48rem, 92vw)` is present;
- `max-height: 80vh` and `overflow-y: auto` are present;
- `overflow-wrap: anywhere` is present.

jsdom computes no layout, so a text pin is the honest check. The
existing a11y suite (`pnpm run test:a11y`) must stay green. Visual
check: the implementer must open one long fact in Queue mode and
attach a screenshot to the PR body.

**WI-B.** The two wrapped tests. Stability bar, following the #386
precedent (`specs/issue-386-focus-flake/spec.md` §Test plan):

1. Run the two files 100 times in a loop under load (6 spinner
   processes on 4 cores). All 100 runs must pass.
2. Run the full suite (`pnpm test`) once. All tests must pass.
3. Record both results in §9 Errata of this spec.

The mechanism argument is the primary evidence (§2.2). The loop
backs it up; it does not prove it alone.

**WI-C.** New in-region module
`#[cfg(test)] mod watcher_rearm_tests` in `src-tauri/src/lib.rs`,
placed directly after `rearm_decision`. Tests:

1. `rearm_first_attempt_fires_at_once` — `rearm_decision(0, None)` is
   `Attempt`.
2. `rearm_waits_for_the_gap` — `rearm_decision(1, Some(59 s))` is
   `Wait`; `rearm_decision(1, Some(60 s))` is `Attempt`.
3. `rearm_schedule_is_non_decreasing` — each `REARM_MIN_GAPS` entry is
   at least the previous one.
4. `rearm_exhausts_after_five` — `rearm_decision(5, Some(1 h))` is
   `Exhausted`.
5. `clear_resets_the_backoff_record` — a pure helper
   `RearmBackoff::reset(&mut self)` sets `attempts`, `last_attempt`
   and `exhausted_logged` back, and leaves `in_flight` unchanged.
   `clear_watcher_degraded` calls this helper.

The existing `watcher_monitor_verdict_tests` (`:1324`) must stay
green unchanged.

Manual check (no automated harness drives an `AppHandle` through a
lock contention): hold the vault lock with a headless `ct watch`.
Start the app; the watcher badge must show degraded. Stop `ct watch`.
Within about two minutes the badge must clear without an app restart.
Record the observed timing and the `errors.log` lines in §9 Errata.

**WI-D item 2.** In `tools/tests/ct_areas_rename.rs`:

1. `malformed_wisdom_block_refuses_with_its_reason` — a config whose
   `wisdom` block is unparseable (for example
   `"wisdom": {"areas_paths": 7}`). The command must exit nonzero.
   Stderr must contain a `config: wisdom block unparseable:` line and
   the "did not load" refusal, and must not contain "not configured".
2. `absent_wisdom_block_keeps_not_configured_text` — a config with no
   `wisdom` key. The refusal text must stay "wisdom.areas_paths is not
   configured".
3. The existing tests in the file must pass unchanged. They prove a
   clean config still renames.

**WI-D item 3.** In the `mod tests` of
`src-tauri/src/db/areas_rename.rs` (`:594`):

1. `chunked_rename_matches_unchunked` — run the inner function with
   chunk size 2 on a fixture of 5 facts across a 3-id merge group.
   The rows, the outbox payload count, the swept count and the report
   must equal a run with the default chunk.
2. `rename_over_the_variable_limit` — seed 33,000 facts in one area,
   then rename with the default chunk. Pre-fix, this fails with "too
   many SQL variables". Post-fix, all 33,000 rows must carry the new
   area.
3. `duplicate_repo_group_ids_do_not_double_capture` — a `repo_group`
   with one id repeated across a chunk boundary (chunk size 1). The
   rename must succeed, and `report.rows` must equal the distinct
   fact count.

**WI-D item 4.** No test. The change is spec text and one doc line.
Review checks the amended signature against
`src-tauri/src/wisdom_match.rs:788-791`.

**WI-D item 5.** In the `mod tests` of
`src-tauri/src/config/hub_resolver.rs` (`:635`):

1. `glob_star_crosses_separator_by_default` — `Glob::new("src/*")`
   compiled to a matcher matches `src/a/b.rs`. This pins the crate
   default. A `globset` upgrade that flips the default fails here.
2. `match_area_star_crosses_separator` — write an areas file with
   `core: ["src/*"]` in a temp checkout. `match_area` on
   `<root>/src/a/b.rs` must return `Some("core")`.
3. `match_area_star_matches_nested_markdown` — pattern `*.md` must
   match `docs/guide/x.md` under the same checkout.

**WI-D item 7.** New file `tools/tests/ct_wisdom_deposit_repo_path.rs`,
using `tools/tests/common` (`run_ct`):

1. `padded_repo_path_refuses` — `--repo-path "  /tmp/x"` with `--yes`
   exits nonzero. Stderr names the whitespace reason.
2. `whitespace_only_repo_path_refuses` — `--repo-path "   "` exits
   nonzero with the empty reason.
3. `empty_repo_path_refuses` — `--repo-path ""` exits nonzero with the
   empty reason, not the `std::path::absolute` I/O message.
4. Each test asserts that no file appears under the deposit folder of
   the seeded vault.

**WI-D item 8.** In `src-tauri/tests/areas_write_path.rs`, the
existing measurement test itself is the pin: after the edit, the
"candidate-gate drops" line must print `1 (derived: bait committed 0
rows)`. The test's own assertions must stay green. Run:

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
cargo test --manifest-path src-tauri/Cargo.toml \
  --test areas_write_path -- --nocapture
```

The command must exit 0 and the four-bucket measurement must print
with the derived count.

**WI-E.** No test. Review reads the three docs diffs.

## 6. Rejected alternatives

**WI-D item 8.** Relabeling the constant (keeping `let gate_drops = 1;`
with a longer comment) was rejected: a relabeled constant can still
drift from the measured bucket. Deriving from `gate_dropped_committed`
makes the print track the measurement the test already asserts.

**WI-A.**

- We rejected a fixed `width: 48rem` without the `92vw` bound. The
  modal would overflow a narrow window.
- We rejected removing `max-height: 80vh`. A very long fact would push
  the action buttons off the screen.
- We rejected a separate wide class for one modal only. Both modals
  show fact bodies, and one shared rule keeps them consistent.

**WI-B.**

- We rejected moving the focus-return into a layout effect. That
  changes product timing to fix a test-side race.
- We rejected deleting the focus assertion. Focus return after a
  failed acknowledgement is an accessibility requirement from PR #478.
- We rejected a custom short `waitFor` timeout. The default timeout
  already covers loaded runners, as the #386 precedent showed.

**WI-C.**

- We rejected the issue's alternative: relabel the badge only. A new
  label tells the truth about a broken watcher, but the watcher stays
  broken until restart. INTENT rule 14 asks CT to keep working and to
  recover where it can.
- We rejected an unbounded retry loop. A lock held for hours by a
  headless `ct watch` would write `errors.log` lines forever.
- We rejected a retry loop inside the wrapper's `Err` arm
  (`src-tauri/src/lib.rs:2046-2054`). It would block the Tauri command
  thread for the backoff period. It also sits outside the lane's
  `lib.rs` region.
- We rejected a per-monitor attempt counter. Each failed start
  replaces the monitor, so the counter would reset and never exhaust.
- We rejected a new Tauri managed state for the backoff record. It
  needs a `.manage(...)` call outside the region; a `static` does not.
- We rejected calling `start_file_watcher_inner` on the monitor
  thread. Its `replace_monitor` call would self-join the monitor
  (§3.3).
- We rejected re-arm for a registered but dead handle. That failure
  class has different causes (a crashed notify loop, not lock
  contention). It needs its own analysis (§9).

**WI-D item 2.**

- We rejected keeping strict `load` and only rewording the refusal.
  The strict fallback discards the diagnostics, so the command cannot
  name the real reason.
- We rejected reading the raw `config.json` a second time to find the
  reason. Two reads can disagree under a concurrent write.

**WI-D item 3.**

- We rejected a new chunk constant. `BATCH_PURGE_CHUNK` already
  carries the variable-limit reasoning.
- We rejected one statement per id. It multiplies round trips inside
  the write transaction for no gain.
- We rejected a temporary table of ids joined into each statement. It
  is a larger change than the chunk pattern the codebase already uses.

**WI-D item 4.**

- We rejected changing the code to match the spec. The shipped
  signature is correct. Named binds keep a quoted area name such as
  `o'reilly` valid SQL. `has_area` keeps pre-V30 brains working.

**WI-D item 5.**

- We rejected `literal_separator(true)`. It would silently change
  matching for every existing areas file: `src/*` would stop matching
  nested files, and facts would move between areas without notice.
- We rejected a shared `build_area_glob` helper in this PR. It is a
  sound refactor, but it touches three modules for no behavior change.
  The identical comment plus the pin tests give the same protection.

**WI-D item 7.**

- We rejected a silent trim of the value. A trailing space is a legal
  path character, and a silent rewrite breaks INTENT rule 14.
- We rejected a change in the deposit door
  (`resolve_deposit_hub`). The Model Context Protocol (MCP) door
  receives JSON strings that callers build, not shell input. The
  command-line interface (CLI) is where padding comes from.

## 7. Dispositions

| Item | Disposition | Evidence |
|------|-------------|----------|
| #296 finding 1 (no visible close) | OUT — already fixed on main | `a69b1e5e` (2026-10-21) and `8b074816` (2026-10-22); Cancel, Escape and backdrop click verified on this tree (§2.1) |
| #296 finding 2 (modal too small) | IN this PR | §3.1 |
| #297 | IN this PR | §3.3 |
| #486 | IN this PR | §3.2 |
| #367 item 1 (config reloaded 2-4 times per synthesis; unfiltered diagnostics) | DEFERRED to `docs/ROADMAP.md` by owner ruling | The fix edits `src-tauri/src/librarian/synthesis.rs`, the sibling lane's #480 re-entry surface; ROADMAP entry lands in this PR (§3.9) |
| #367 item 2 | IN this PR | §3.4 |
| #367 item 3 | IN this PR | §3.5 |
| #367 item 4 | IN this PR (spec errata) | §3.6 |
| #367 item 5 | IN this PR | §3.7 |
| #367 item 6 (filter unrelated diagnostics from the `wisdom_scoped_diagnostic` token) | OUT — verified at spec time; routed to `docs/ROADMAP.md` with item 1 | See below |
| #367 item 7 | IN this PR | §3.8 |
| #367 item 8 (hardcoded `gate_drops = 1`) | IN this PR — owner ruling 2026-12-12 (test-only derive) | §3.10; prior routing to ROADMAP superseded; see §9 Errata E2 for the evidence history |
| #367 item 9 (status-hub re-read hardening) | OPTIONAL — recorded, not built; routed to `docs/ROADMAP.md` | §3.9 |
| #367 item 10 (LRU for the dedupe set) | OPTIONAL — recorded, not built; routed to `docs/ROADMAP.md` | §3.9 |
| #465 (opt-in to search older records) | CLOSED as not planned by owner ruling 2026-12-11 | Status-line fold and ROADMAP correction (§3.9) |

**Item 6 verification (spec time, this tree).** The token printer is
`print_scoped_diagnostic` (`tools/src/queries.rs:1713-1715`). The
region moved from the issue's `queries.rs:890` to
`tools/src/queries.rs:1648-1714`. `wisdom_match_cmd` prints every
lenient-load diagnostic under the token
(`tools/src/queries.rs:1249-1265`). The disposition is OUT for four
reasons:

1. The diagnostics are untyped strings. `src-tauri/src/config/mod.rs`
   holds 21 `diagnostics.push(` sites. A filter needs either a prefix
   match on free text or a typed category in `LoadReport`. A typed
   category changes a struct that many readers share.
2. A dropped line must still reach the operator (INTENT rule 14). The
   filter therefore needs a second output channel, not just a skip.
   That is a stderr contract change for a token that
   `tools/tests/ct_wisdom_match.rs:523-530` parses.
3. `wisdom_brief_cmd` has the same unfiltered pattern under its own
   token (`tools/src/queries.rs:1591-1595`). A coherent fix covers
   both commands.
4. Item 1's deferred fix needs the same filter design on the
   synthesis side. Designing the filter once, with item 1, avoids two
   divergent filters.

None of these is a low-risk tidy-up. The ROADMAP entry for item 1
carries item 6 (§3.9).

## 8. PR body closing line

The PR body must end its issue references with exactly this line, and
it must appear once:

Closes #296, closes #297, closes #367, closes #486.

The PR body must also echo §7's #367 dispositions, so the issue
record carries them at close.

## 9. Errata

- **E7 — owner build-location directive (recorded 2026-12-11, per the
  Tier-3 plan review M3).** Owner directive (Kurt VanDusen, 2026-12-11,
  Discord, quoted in substance): when this lane's Cargo turn arrives,
  point the worktree's `CARGO_TARGET_DIR` at the existing shared cargo
  target `/mnt/kv-work/build/cargo/curated-thoughts` (~26G warm) — a
  per-worktree `target/` is forbidden (the sibling #410 lane grew one to
  66G). Every cargo run is additionally gated on `/mnt/kv-work` free
  space above the 30720 MiB floor. This entry supersedes the AGENTS.md
  `<repo root>/.cargo-shared-target` pre-flight for this lane, because
  that default is per-worktree for worktrees. The owner may later
  promote this to a repo-wide standing exception (CONTRIBUTING); that
  decision is his and is out of this PR's scope.

- **E1 — brief anchors re-derived (2026-12-11, spec time).** The lane
  brief cites `ct.rs` and `tools/src/ct.rs`. The file is
  `tools/src/bin/ct.rs`; the wisdom-deposit helper is
  `wisdom_deposit_cmd` at `tools/src/bin/ct.rs:891-925`. The brief's
  `lib.rs` region "~120-260" ends inside `spawn_watcher_monitor`; this
  spec uses the function's real end, `src-tauri/src/lib.rs:341`
  (§3.3). The brief listed five `IN` sites in `areas_rename.rs`; the
  tree shows a sixth at `:556` (§2.5). The brief's `queries.rs:1648-1714`
  holds the token printer at `:1713-1715`; the printing call sites sit
  in `wisdom_match_cmd` at `:1249-1273`.
- **E2 — item 8 receipt disproof (RESOLVED by controller, 2026-12-11).**
  The lane brief said receipt `37614d83` removed a production
  `gate_drops` constant and made item 8 moot. Git evidence disproves
  the premise: `git log -S gate_drops` over `src-tauri/tests/areas_write_path.rs`
  returns exactly one commit, `37614d83` (2026-11-16), which ADDED the
  line `let gate_drops = 1;`; no commit ever removed it, and no
  production file ever held the name (no `src-tauri/src/db/areas_write_path.rs`
  exists; the issue's cite was the test file, drifted `:607` → `:651`).
  Item 8 is LIVE: the test's "candidate-gate drops" line
  (`src-tauri/tests/areas_write_path.rs:658`) prints a hardcoded 1
  instead of the bait proposal's measured outcome. Disposition: routed
  to `docs/ROADMAP.md` with items 1/6/9/10 (§3.9); the owner may pull
  it into this PR as a test-only derive-or-relabel at spec review.
  Owner ruling 2026-12-12: item 8 is pulled INTO this PR as a
  test-only derive (§3.10); the ROADMAP routing above is superseded.
  The test file imports no `heal.rs` / `reconcile` / `synthesis.rs`
  surface (controller-verified).
- **E3 — WI-B scope widened by one defensive wrap.** §3.2 Fix 2
  wraps `src/__tests__/MigrationDisclosureModal.test.tsx:124`. #486
  names only the Ephemeral test. The Migration test has the same race
  (§2.2). The owner may strike Fix 2 at spec review. Owner ruling
  2026-12-12: Fix 2 stays.
- **E4 — WI-C open boundary.** A concurrent `switch_vault` and a
  re-arm attempt can overlap. In that window, the two starts can
  contend for the vault lock, and one of them fails. The
  `start_file_watcher_inner` generation check keeps the final state
  consistent, and a failed re-arm costs one attempt. This spec accepts
  the window. Re-arm for a registered but dead handle stays out of
  scope; no issue is opened (lane rule).
- **E5 — new term.** "re-arm attempt" (§3.3) is not in the
  Equational Applications (EA) glossary. The PR must propose it for
  the glossary, per the EA Simplified new-term gate.
- **E6 — WI-D item 2 premise refined.** The lane brief says the
  strict-load fallback "dropped the wisdom block". On this tree both
  loaders produce the same `wisdom` value; the strict path loses only
  the reason (§2.4). The fix is the same either way.
- **Stability-bar results (WI-B, 2026-12-12):** 100/100 passes, 0
  failures, elapsed 807 s under 6 spinner processes on 4 cores
  (`nproc=4`), target files
  `src/__tests__/EphemeralDisclosureModal.test.tsx` +
  `src/__tests__/MigrationDisclosureModal.test.tsx`, loop script with a
  trap on EXIT/INT/TERM, `ps -p` on the six recorded PIDs confirmed
  zero survivors. Spinner cleanup verified.
- Manual-check results (WI-C), owner waiver (2026-12-12): the two
  live-window checks — the T1 Queue-mode screenshot (long fact in the
  widened modal) and the §5.2 manual lock-contention check — are
  **owner-waived to normal post-merge dogfooding** (Kurt VanDusen,
  2026-12-12, Discord). Rationale: all 16 automated T10 legs are green
  (2,930 src-tauri / 576 tools / 718+1sk vitest) and 8/8 independent
  Opus reviews approved; launching desktop app windows was declined for
  this session. Zero new GitHub issues (lane rule holds); findings from
  dogfooding go to ROADMAP as normal follow-ups.
- **Full-suite result (WI-B, T10, 2026-12-12):** `pnpm test` on the
  final tree: 107 files passed (107), 718 passed + 1 skipped (719).
  Both wrapped modal tests passed under full-suite parallelism.
- T10 battery: all 16 legs RC=0 (5 focused, fmt ×2, clippy ×2, full
  serial src-tauri **2930 passed / 0 failed**, full serial tools **576
  passed / 0 failed**, 5 Node gates); lane-constraint checks pass
  (forbidden diffstat empty; hunk anchors lib 177-326 within 126-341,
  cmds 2741-2743 within 2713-2790, ct 903 within 891-925; 21 changed
  files all in spec §4); sweep: shared cache 24G, no per-worktree
  target dirs, 61G free.
- **Review ledger — durable receipts (folded from the transient
  LEDGER.md before its cleanup deletion, 2026-12-12).** Baseline: GREEN
  8/8 legs on base tree 279a6dba (lib 2,434 passed / 0 failed; tools,
  clippy ×2, tsc, vitest 106 files / 715+1sk). Per-task independent
  Opus reviews, all VERDICT APPROVE: T1 $0.36 (2 plan-level NITs, no
  change requested), T2 $0.33 (2 NITs noted), T4 $0.45 (2 rustfmt-only
  NITs), T5 $0.41 (NIT 1 discharged by commit `1ed79a25`; NITs 2-3
  noted), T7 $0.32 (1 comment-stacking NIT noted), T8 $0.34 (NIT 1
  discharged by commit `14b33de3`; NIT 2 recorded-not-built), T3 $0.47
  (NITs 1-2 discharged by test-hardening commit `7efaf838`; NITs 3-4
  bounded manual-check guidance). Whole-branch Opus review: APPROVE,
  $1.03, 3 doc-precision NITs — NIT 1 discharged (areas spec §20 errata
  anchors cite the post-merge tree, verified live: `band_predicate_where`
  at `wisdom_match.rs:787`, call site `:1236`); NIT 2 noted-no-change
  (the reviewer's own disposition: `REARM_MIN_GAPS` index-0 reading,
  guarded by `rearm_gaps_match_the_spec_table`); NIT 3 discharged in
  the cleanup commit (ROADMAP #296 done-line wording). Full findings
  files: task-T*-review-findings.md + branch-review-findings.md in the
  lane's `.superpowers` scaffold, archived in-repo at closeout per the
  delivery-flow house rule.
- **Ready-time cleanup commit (2026-12-12).** Removes the transient
  `LEDGER.md` + `plan.md` (house rule; their durable content lives in
  this Errata and the plan's rulings are quoted in §7/§9) and adds
  `docs/a11y/index.css` — the CI payload-parity companion to WI-A
  (generated copy had not been regenerated after the `.queue-modal`
  widening; fix commit `5555e49c`). Final PR diff: **20 paths** (17
  modified, 3 added) — `plan.md`/`LEDGER.md` were created and deleted
  within the branch, so they never appear in the three-dot range diff
  at all; `docs/a11y/index.css` is the one added parity companion.
  Done-line dates corrected to the
  authorized merge day 2026-12-12 (owner authorization supersedes the
  earlier 2026-12-14 placeholder).
- **T4 Fable cycle-1 fold (2026-12-12; verdict REQUEST CHANGES, $4.11,
  48 turns — code sound, no blockers).** Findings and dispositions:
  **M1** (restore `plan.md`/`LEDGER.md`, citing AGENTS.md "NOT deleted
  pre-merge") — **REJECTED by owner ruling**: the lane plan (owner-
  approved 2026-12-12) and the owner's explicit same-day authorization
  both mandate ready-time deletion, and their durable content lives in
  this Errata. The owner has since ruled explicitly (2026-12-12, chat,
  verbatim: "Clean up merge is required per SOP. The spec is wrong in
  that regard."): the ready-time cleanup commit is the standing
  practice and the AGENTS.md lifecycle line is wrong; a post-merge
  AGENTS.md correction lands on main alongside the E7 promotion (kept
  out of #492 per ruling 4 of the lane record). **m1** (the exhausted
  "re-select the vault to
  retry" advice is dead — re-selecting the same vault early-returns at
  `switching_to_same_vault_as_configured`, `lib.rs:2466-2469`, and the
  AppShell start effect is keyed on `vaultPath`) — **FIXED**: message
  now reads "restart the app, or switch to another vault and back, to
  retry" (§3.3 step 4 amended to match; no test pinned the old string).
  **m2** (re-arm wiring — `maybe_rearm_watcher`/`run_rearm_attempt`/
  loop hook — has no automated coverage; reviewer found no defect) —
  **ACCEPTED residual risk** under the owner's live-window-check
  waiver; noted, no change. **m3** (`last_attempt` stamped at attempt
  start, so a slow reconcile collapses the early gaps; bounded at five
  attempts) — **DEFERRED to ROADMAP** (re-arm spacing follow-up);
  semantics are spec'd and were reviewed 8×, changing timing recovery
  behavior after the manual-check waiver would add untested risk.
  **m4** (doc comment + spec §3.3 overstate the logging guarantee —
  the early `?` at `canonical_vault_from_config` bypasses the wrapper's
  `Err` arm) — **FIXED** (comment and spec wording now precise).
  **m5** (derived `gate_drops` cannot be anything but 1) — **NOTED**,
  owner-ruled test-only derive; observation, not a deviation. **m6**
  (`BATCH_PURGE_CHUNK` unclamped vs `commit.rs` clamping) — **NOTED**,
  correct on the bundled build (8002 binds vs 32,766 limit) and matches
  the `edge_purge` precedent the spec names. **m7** (errata said "22
  paths") — **FIXED** (actual 20; counted above).
- **T3 tail convergence cycle (2026-12-12; opus medium, $0.96, 21
  turns, over `fd613051` — verdict REQUEST CHANGES, "code is sound").**
  **M1** (restore `plan.md`/`LEDGER.md` or record an owner waiver) —
  **DISCHARGED via the reviewer's own alternative arm**: the single-PR
  owner waiver IS recorded in this Errata (verbatim owner ruling above)
  AND in the PR body's Ready-time section, satisfying both conditions
  the reviewer named. **m1** (re-arm wiring untested by automation:
  `maybe_rearm_watcher`/`RearmInFlightGuard`/`run_rearm_attempt`) —
  **ACCEPTED coverage note** under the owner's live-window-check
  waiver; the reviewer hand-checked the locking (guard drop before
  latch/spawn, join on replace) and found it correct. **m2** (the
  "switch to another vault and back, to retry" advice — if the switch's
  start also fails, no automatic retry follows) — **NOTED-no-change**,
  mechanism verified: a vault switch issues a fresh `start_file_watcher`
  call outside the re-arm path, so each switch-and-back IS one genuine
  retry, and the text does not promise automatic success; the residual
  (failed switch leaves degraded until the person retries manually) is
  inherent to manual-recovery advice. **m3** (errata "22 paths") —
  **STALE**: the reviewer quoted the diff's minus side; the current
  errata at `fd613051` already states the corrected count (20 paths,
  transient files vanish from the three-dot diff). **n1** (derived
  `gate_drops` always 1) — **NOTED**, owner-ruled test-only derive
  (same finding as T4 m5). **n2** (shared `areas_glob(p)` helper instead
  of four comment copies) — **NOTED, out of lane scope**: the comment
  approach at all four build sites is the spec'd D5 design; a helper
  refactor is a ROADMAP-class follow-up. Convergence: all findings
  adjudicated; no code changes required by the tail.
- **CodeRabbit round on `e8b0be69` (2026-12-12; bot review, watchdog
  adjudication).** Inline Minor at spec §3.3 (residual of the T4 m4
  fold): the paragraph's "fresh monitor's first tick" sentence sat
  after the early-`?` bypass discussion and read as covering it, but a
  bypass attempt creates no monitor; and the initial-start failure case
  (the first `start_file_watcher` call failing at
  `canonical_vault_from_config` before any monitor exists) was
  uncovered — no tick driver, so no re-arm attempt, no exhaustion line,
  and no Degraded latch — **FIXED** (spec-only rewrite: the
  fresh-monitor sentence is attached to the `Err`-arm path it
  describes, and the bypass is split into re-arm failure — existing
  monitor keeps ticking, latch written once per episode, every
  no-handle tick re-runs the re-arm decision — versus initial-start
  failure — no self-recovery by design, waits for a user-initiated
  `start_file_watcher` or `switch_vault`; verified against
  `start_file_watcher_inner`'s first-statement `?` at `e8b0be69`,
  identical on `main`). "Linked Issues check" (the PR body's `closes
  #367` with items 1 and 6 deferred) — **REJECTED**: the closing
  keyword is deliberate per the owner rulings recorded in §7/§9 and the
  ROADMAP entry ("items 2, 3, 4, 5, 7 and 8 built; items 1, 6, 9 and 10
  recorded under 'Outside the steps'"); under the owner's burn-down
  freeze deferred work is recorded in ROADMAP, not kept open on the
  issue, so auto-close loses nothing. The two earlier findings (restore
  `plan.md`/`LEDGER.md`) were **WITHDRAWN by the reviewer** after the
  owner-ruling dispositions recorded above. No code changes.

# Spec: PTY Human Verification Gate — `ct proposals review` (#327 item 2, D12)

**Status:** Draft — awaiting owner review. No implementation starts until the owner rules on §7.
**Base:** `origin/main` `9e07a07b`. All cites verified live on 2026-12-04.
**Owner rulings honored:** D12 (`docs/ROADMAP.md`, "Owner rulings" item 11, lines 320–324); DD11 and DD12 (`specs/2026-12-03-contradiction-precedence/spec.md`); INTENT rules 1, 2, 4, and 8.
**Issue:** #327 item 2: "`ct proposals review` can be driven through a pseudo-terminal, bypassing the human-only intent."

## 1. Problem

D12 rules: block PTY-driven automation of `ct proposals review`, require an
interactive terminal, and log refused attempts. The must-not-break set is
legitimate human sessions over `tmux`, `ssh`, and standard terminal
emulators — they are PTYs too. The ruling also forbids treating only
`/dev/tty*` hardware consoles as human. The ruling demands a concrete signal
that separates agent PTYs from human PTYs, and orders a return to the owner
if none is robust.

Today the gate is one check. In `tools/src/cmds.rs`, `proposals_review_cmd`
runs:

```rust
if !std::io::stdin().is_terminal() {
    anyhow::bail!("ct proposals review requires an interactive terminal ...");
}
```

Its own comment concedes the limit, verbatim:

> Hygiene, not authentication — a PTY-allocating agent defeats
> is_terminal(); the real boundary is the rule-1 sandbox plus the audit log
> (spec D7 threat-model).

An agent that allocates a PTY (Rust `pty` crate `openpty()`, `script -c`,
node-pty, or a pty wrapper around a subprocess) gets a real terminal on
stdin and walks straight past. This spec makes that honesty into a design:
either name a signal that actually separates agent PTYs from human PTYs, or
hand the boundary to a layer that can enforce it, and say plainly what each
choice does not stop.

## 2. Evidence — the surface map, verified on `9e07a07b`

### 2.1 The CLI decision surface

- `tools/src/cmds.rs` — `proposals_review_cmd` is the ONLY CLI path that
  approves or rejects curated proposals. The old headless `ct approve`
  command was deleted in PR #201 (commit `47423003`, 2026-10-01, "remove ct
  approve"; INTENT rule 1 pins that the removed tools "must not return").
  `tools/src/bin/ct.rs` has no approve variant today.
- The gate refuses piped and redirected stdin. The refusal prints an error
  and exits. It writes no log row anywhere (verified: no audit call in the
  bail path; D12's "log refused attempts" is not yet implemented).

### 2.2 The MCP surface

- The live MCP registry (`src-tauri/src/mcp_server.rs`) registers
  `curated_proposals_list` and `curated_queue_list` — both read-only. No
  decide, approve, or review tool is registered.
- The old `curated_proposal_decide` MCP write tool is gone from the
  registry and the dispatch match (`src-tauri/src/tool_dispatch.rs` handles
  only `curated_proposals_list` in the curated proposals arm). Stale
  comments that still name it survive at `src-tauri/src/mcp_server.rs`
  (the `async_run` migration comment) and `src-tauri/src/tool_dispatch.rs`
  (the "hvg Task 4" header) — hygiene cleanup, §7.4.

### 2.3 The app surface

- The desktop app resolves proposals through `src-tauri/src/proposals_api.rs`
  (`get_review_queue`, `approve_wiki_page`, `reject_wiki_page`,
  `resolve_proposal_cmd`). These pass `human_surface: true` and stamp
  `reviewed_by = DESKTOP_REVIEWER` (`"desktop-ui"`). The comment on
  `approve_wiki_page` reads: "the ONLY human-tier surface (spec §3.7-A)".
- Tauri commands are reachable only inside the running app process. The app
  opens no listener an agent could call (verified: no `TcpListener` bind in
  `src-tauri/src/lib.rs`).

### 2.4 What a CLI review decision actually stamps

This is the fact that bounds the whole problem. The CLI review loop calls
`review_approve_with_profile` in `src-tauri/src/db/proposals_review.rs`,
which passes `human_surface: false` (line 171). The resolver
(`src-tauri/src/db/commit.rs`, source-type arms) then:

- stamps `user_stated` ONLY when every source row carries an app-written
  attestation (the tier derives from the app's attestation table, not from
  the approval);
- stamps `user_confirmed` ONLY on `human_surface: true` — the app;
- otherwise stamps `librarian_inferred` plus an `approved_at_agent_tier`
  event.

Pinned by tests: `review_approve_stamps_reviewer_and_resolves_at_agent_tier`
and `desktop_surface_stamps_user_confirmed` (both in
`src-tauri/src/db/proposals_review.rs`). INTENT rule 2 states the same law:
attestations and confirmations "are written only by the app, never by agent
tools". INTENT rule 8: agent-relayed facts "stay agent tier until the
person confirms them in the app".

So the human-provenance boundary is ALREADY app-only. A PTY-driving agent
cannot mint `user_confirmed` facts through the CLI. What the bypass does
change is §4 below — and one of the three changes is worse than the gate's
comment suggests.

### 2.5 Two stale doc comments

Both say CLI approvals stamp `user_confirmed`. Both are false since the
tier law landed:

- `tools/src/cmds.rs` line 2367: "`y` approve (review_approve_with_profile:
  entries stamp user_confirmed + reviewed_by)".
- `tools/src/bin/ct.rs` `Review` variant doc: "Approved entries stamp
  user_confirmed + reviewed_by".

### 2.6 The signing-list interaction (guardrail 2a) — the real exposure

`signature_list` in `src-tauri/src/db/queue.rs` (owner guardrail 2a, PR
#438 phase P3) decides which facts the person still needs to sign in the
app's "Your corrections" flow. Its comment: "an approval by a person — in
the app, or in `ct proposals review` (which records the OS account) —
already counts as the confirmation." It excludes proposals whose
`reviewed_by` matches the app label OR the CLI's OS account.

Consequence: a PTY-driven agent that completes `ct proposals review` under
the user's own `$USER` empties the human's signing queue without a human
ever seeing the rows. The entries stay agent tier, but the surface whose
job is "show the person what their agents did, and collect signatures"
reports nothing to sign. D12's goal — a human decision behind the review —
is defeated at exactly this point, not at the provenance stamp.

## 3. Threat model (honest)

The adversary is an agent running on the same machine, under the same OS
user, invoked or tolerated by the same person. That agent can:

- allocate PTYs at will;
- set any environment variable, including `USER`, `SSH_CONNECTION`, and
  every agent self-label;
- read and write every file the user can — including `brain.db` itself;
- run any `ct` command it likes.

What no in-process gate can do: stop that agent from writing the database
directly. INTENT rule 5 ("never touch the live brain outside the app") is a
rule agents are expected to honor, not a mechanism the kernel enforces. The
gate's own comment names the real boundary: the rule-1 sandbox (agent
conduct rules) plus the audit log. Any option in this spec must therefore
be judged as: how much does it raise the cost of deliberate circumvention,
and how well does it stop unthinking automation — not as an absolute wall.

The one boundary that IS absolute-by-construction is the provenance law
(§2.4): human tier requires app-written rows. This spec must not weaken it.

Two OS facts matter for §7:

- On Ubuntu defaults, `kernel.yama.ptrace_scope=1` blocks a same-user agent
  from reading the running app's memory (ptrace is limited to a direct
  parent). A secret that lives only in the app's memory is not trivially
  readable by the agent.
- On Wayland (Ubuntu default session), screen capture requires a portal
  grant the agent does not hold. On X11 it does not — an X11-session agent
  can screenshot the app window. The signal below is strong on Wayland,
  weak on X11. Say so; do not oversell it.

## 4. What a PTY bypass changes today (bounded, verified)

1. **Queue decisions without a human.** The agent approves (agent tier) or
   rejects every pending proposal. Rejections record the default reason.
   The human checkpoint on agent-deposited knowledge never happens.
2. **Attribution to the human.** `reviewed_by` records `os_account()` —
   `$USER`/`$USERNAME` (and `review_approve_with_profile` writes it on the
   proposal row). A bypass under the user's own account makes the audit
   trail say the person reviewed. The stamp is spoofable env anyway.
3. **The signing queue goes quiet (worst item).** Per §2.6, guardrail 2a
   counts the CLI approval as the person's own confirmation for the
   "Your corrections" list. The agent can silence the person's review
   surface.
4. **What it does NOT do:** stamp `user_confirmed`, mint human-tier facts,
   or touch attestations. Verified by the §2.4 test pins.

## 5. Design constraints

- **C1 (D12).** The design must block PTY-driven automation of
  `ct proposals review`, or the spec must return to the owner.
- **C2 (D12).** Human sessions over `tmux`, `ssh`, and standard terminal
  emulators must keep working. Hardware-console-only checks are ruled out.
- **C3 (D12).** Refused attempts must be logged, preserving the audit
  trail. The audit table `curated_agent_log` and its fail-closed writer
  `log_agent_access_checked_with_summary` (`src-tauri/src/db/commit.rs`)
  exist; the `ct wisdom areas rename` command already writes one
  in-transaction row through it (the sole sanctioned CLI precedent).
- **C4 (tier law).** Nothing in this spec may create a CLI path that
  stamps `user_confirmed` or writes attestations. The app stays the only
  human-tier surface (INTENT rules 2 and 8, spec §3.7-A).
- **C5 (guardrail 2a).** The `signature_list` semantics must not change
  silently. If the owner re-scopes which approvals count as the person's
  confirmation, that is a ruling, not an implementer choice (§10, Q3).
- **C6 (convention placement).** Any new session/grant mechanism must not
  invent a hard-coded vault file convention (owner product rule: CT stays
  convention-free; opinionated layout belongs to CTI). The mechanism in
  §7 keeps state in process memory or existing tables only.

## 6. Options

### Option A — harden a CLI-only signal

Candidates examined, each against the §3 adversary:

| Signal | Why it fails |
|---|---|
| Env markers (`CLAUDECODE`, `TERM_PROGRAM`, agent vars) | The agent sets or unsets any env var it likes. |
| Only `/dev/tty*` counts as human | Ruled out by D12 (breaks tmux, ssh, and every terminal emulator — the whole must-not-break set). |
| Ancestor-process scan (look for `sshd`/`tmux`, refuse under `node`/`python`) | The agent detaches (`setsid`), execs via a plain shell, or renames its binary; racy; and it would also refuse a human who pipes legitimate input. |
| `SSH_CONNECTION` present means human | Env-spoofable; fails local console humans. |
| Interaction timing / typing cadence | Imitable with random delays; punishes fast typists; flaky. Security theater. |
| TTY device heuristics (`/dev/pts/N` vs others) | Humans and agents both get `pts` devices; no separation exists to detect. |

**Verdict: no robust CLI-only signal exists.** Every candidate either
walks past in one line of the adversary's code or breaks C2. This matches
the D12 anticipation ("return to the owner if none is robust") and the
gate comment's own admission. Recommend against shipping any of these as
if they closed the gap.

### Option B — app-only decision boundary (the DD11 precedent)

DD11 ("Only the app reverses... No agent surface (MCP or CLI) reverses",
`specs/2026-12-03-contradiction-precedence/spec.md`) already moved one
human-verification-gated action into the app, and the app shipped the
review queue UI (`get_review_queue` / `approve_wiki_page` /
`reject_wiki_page`). This option repeats the move: `ct proposals review`
keeps rendering the queue read-only and points the person at the app; the
CLI takes no decisions.

- Stops: every CLI automation path, PTY or not — the strongest closure.
- Breaks: C2. A human over `ssh` on a headless machine can no longer
  review at all; the app is a desktop GUI. D12's must-not-break set names
  exactly those sessions.
- Costs: an owner amendment to D12's must-not-break set, plus app-side
  work to make the in-app loop cover the full card/skip/detail flow the
  CLI loop offers today.

**Verdict: honest and strong, but it conflicts with the ruling as
written.** Ship only if the owner amends D12.

### Option C — app-issued review session code (the OS/app confirmation factor)

The gate stops asking "is this a terminal?" and starts asking "did a human
start this session from the app?". Mechanism:

1. The app grows one command (§8): `start_review_session`. It generates a
   short single-use code (eight characters, ~10-minute TTL), shows the
   plaintext ONLY in the app UI (the plaintext never touches disk), and
   writes the code's SHA-256 digest as a short-lived row of the existing
   `curated_agent_log` table — the cross-process handshake of §7.2.
2. `ct proposals review` replaces the `is_terminal` check with the code
   prompt. The person reads the code from the app and types it. Correct
   code: the session proceeds; the code burns (single use). The CLI
   confirms the CLI and app share a brain before accepting the code
   (vault/db path check) so a code from another brain fails.
3. Wrong or expired code: refuse, and log the refusal (C3) — one
   `curated_agent_log` row via `log_agent_access_checked_with_summary`,
   `client = "cli"`, `tool = "proposals_review_gate"`, `operation =
   "write"`, summary naming the reason. The `ct wisdom areas rename`
   in-transaction row is the precedent; here the row rides no other
   transaction, so the plain fail-closed writer call is enough.
4. `is_terminal` stays as the cheap first check: piped stdin refuses
   before any code prompt (the existing refusal test keeps passing).
5. No new files, no config keys, no vault conventions (C6). No schema
   migration: session issuance and refusal rows reuse `curated_agent_log`.

What it stops:

- All unthinking automation: every scripted or agent-driven PTY run lacks
  the code. This closes the actual D12 hole (an agent driving the loop).
- Most deliberate circumvention on Wayland: the code exists only in app
  memory (yama blocks same-user ptrace on Ubuntu defaults) and on screen
  (Wayland capture needs a portal grant). The agent would need the person
  to read the code to it — which is a deceived human, a different threat.

What walks past (stated plainly):

- **An X11-session agent screenshots the code.** On X11 the signal
  collapses to theater. The spec must ship with this limit documented in
  the command's help text.
- **A rule-1-violating agent writes `brain.db` directly.** No CLI gate
  addresses that (§3); the audit log stays the detection surface.
- **The person pastes the code into a prompt they did not verify.** Social
  engineering is out of scope.

Costs:

- Friction: the app must be running for a human to review from a terminal.
  A human over plain `ssh` on a machine where the app cannot run loses the
  review path — the same C2 tension as Option B, but narrower: any desktop
  session of the app unlocks the terminal loop, and Kurt's normal pattern
  (app on the desktop, terminal work alongside) keeps working. If the
  owner rules headless-app-free review must survive, that is Option D or
  an owner-issued standing grant — both are owner calls (§10, Q2).
- New app surface: one command plus a small UI element (~a day of
  implementation with tests, both crates).

**Verdict: the only option that names a concrete, real agent-vs-human
signal without breaking tmux/ssh humans on a desktop machine.** Its
limits are documented, not hidden.

### Option D — keep the gate, document the limit, log refusals (accepted risk)

Keep `is_terminal` exactly as shipped. Add the C3 refusal log. Fix the two
stale comments (§2.5). Rewrite the gate comment to state the bounded harm
(§4) instead of the vague "rule-1 sandbox" line, and note the §2.6
signing-queue consequence in the docs.

- Stops: nothing new. The PTY walk-through stays open.
- Justified only if the owner judges the §4 harms acceptable. §4.3 (the
  quiet signing queue) is the hard one: DD11's precedent — the owner
  already moved reversal app-only because agent surfaces must not close
  human loops — suggests it is not acceptable.

**Verdict: honest minimum, but it leaves D12's own goal unmet and the
guardrail-2a hole open.**

## 7. Proposed change (recommended: Option C + the D hygiene items)

If the owner rules Option C:

### 7.1 App side (`src-tauri`)

- New `start_review_session` Tauri command (home: `src-tauri/src/queue_api.rs`,
  next to the confirmation-surface commands). The command generates the
  code (crypto-random, 8 chars, no ambiguous glyphs, 10-minute TTL),
  shows the plaintext to the UI caller only, and writes the SHA-256
  digest row of §7.2 into `curated_agent_log` (`client = "app"`,
  `tool = "review_session"`, `operation = "write"`, digest + expiry in
  `summary`). Consumption burns the row at first match; expired rows are
  inert and pruned opportunistically on read.
- UI: the review/corrections view gains a "Start terminal review" affordance
  that calls the command and displays the code until expiry or use.
- No migration. No new table. No config key.

### 7.2 CLI side (`tools`) — the process boundary, stated honestly

The CLI and the app are separate OS processes. The CLI cannot read the
app's memory, so the session code must cross a process boundary. On one
machine under one OS user, every writable shared channel (a DB row, a
file, an env var) can also be written by the adversary. There is no
same-user channel the adversary cannot forge. The design choice is
therefore not "forgeable vs unforgeable" but "what does a forgery cost,
and what does it leave behind":

- **C-shared (recommended):** the app writes the code's SHA-256 digest as
  a short-lived row of the EXISTING `curated_agent_log` table (no schema
  change: `client = "app"`, `tool = "review_session"`, `operation =
  "write"`, digest in `summary`). The CLI prompts the person, hashes the
  typed code, and matches the unexpired, unconsumed row for its own brain
  path; match burns the row and writes the consumption log row. A forged
  row is possible for a same-user writer (§3) — but it is an active,
  visible act: the Timeline shows the issuance row, a planted row leaves
  a fingerprint beside the app's real rows, and the automation it unlocks
  still logs its own consumption row. Compared with today's gate (the
  agent needs nothing at all), this converts silent bypass into auditable
  bypass.
- **C-strong (rejected for this lane):** a channel the same-user adversary
  cannot write requires privilege separation (a review broker running as
  another uid). That is a system-level redesign, far beyond this lane;
  §11 notes it as the end-state if the threat model ever hardens.

C-shared's label, carried into the help text and the gate comment:
"stops unthinking automation; raises deliberate circumvention to an
auditable, visible act; does not stop a rule-1-violating agent writing
the database."

### 7.3 Refusal and consumption logging (C3, ships in every variant)

- Every refusal (piped stdin, wrong code, expired code, no session row)
  writes one `curated_agent_log` row through
  `log_agent_access_checked_with_summary` (client `cli`, tool
  `proposals_review_gate`, operation `write`, summary with the reason and
  the tty state). Fail-closed: a failed insert aborts the refusal path
  with the insert error.
- A successful session start also logs (tool `proposals_review_gate`,
  operation `write`, summary `session code accepted`), so the audit trail
  pairs every grant with its use.

### 7.4 Hygiene (ships in every variant)

- Fix the two stale comments (§2.5) to state the agent-tier truth: CLI
  approvals stamp `reviewed_by` and resolve at agent tier; `user_confirmed`
  is app-only (spec §3.7-A).
- Update the stale `curated_proposal_decide` mentions at
  `src-tauri/src/mcp_server.rs` and `src-tauri/src/tool_dispatch.rs` to
  past tense with the removal cite (PR #201 / INTENT rule 1).
- Rewrite the gate comment to carry the §4 bounded-harm statement and, per
  the shared-constant rule, note that any message-matching on the refusal
  string depends on no extra `.context()` wrapping upstream.

## 8. Files touched (Option C-shared)

- `src-tauri/src/queue_api.rs` — `start_review_session` command + UI-side
  store helpers (issuance row write, burn on match).
- `src-tauri/src/db/queue.rs` or a small sibling — session row
  issue/match/burn queries over `curated_agent_log` (no schema change).
- `src-tauri/src/lib.rs` — register the new command (both invoke-handler
  lists, matching the existing double-registration pattern).
- App UI review view — the code display affordance (frontend, TS).
- `tools/src/cmds.rs` — gate swap, code prompt, refusal/consumption
  logging, gate comment rewrite, stale comment fix (line 2367).
- `tools/src/bin/ct.rs` — `Review` variant doc fix (lines ~292–295).
- Tests: `src-tauri` unit tests for issue/match/burn/expiry;
  `tools/tests/ct_proposals.rs` for the gate behaviors (piped refusal
  retained, wrong/expired/absent code refusals logged, correct code
  proceeds; env `CURATED_REVIEW_CODE`-style override for tests only if a
  non-interactive seam is needed — name it in the plan, never document it
  for operators).

## 9. Test plan

1. Piped stdin still refuses before any prompt (existing test keeps
   passing, byte-identical refusal string or an updated pinned string —
   pin whichever the plan chooses; refusal strings shared with the log
   summary stay byte-identical).
2. Wrong code: refusal + one `curated_agent_log` row with the reason.
3. Expired code (> TTL): refusal + log row.
4. Correct code: loop proceeds; issuance row paired by a consumption log
   row; code cannot match twice (single use).
5. Code from another brain path: refusal (path check).
6. No `user_confirmed` regression: the §2.4 pins stay green unchanged.
7. `signature_list` unchanged: a CLI-approved proposal still counts as
   confirmed for the signing list (C5); a refusal leaves the row pending.
8. Cross-crate gates: `cargo --manifest-path tools/Cargo.toml test` and
   the `src-tauri` lib suite through heavy-build per repo law.

## 10. Open questions for the owner (the stop)

- **Q1 (the ruling this spec exists for).** Which option?
  1. **Option C-shared** (recommended): app-issued review session code,
     hashed in an existing table, refusals logged, limits documented.
     Real friction reduction for automation; auditable fingerprints for
     deliberate bypass; does not stop a rule-1-violating agent writing
     the DB.
  2. **Option B** (DD11 precedent): decisions app-only; strongest
     closure; requires amending D12's must-not-break set (ssh/tmux humans
     lose CLI review).
  3. **Option D** (accepted risk): keep today's gate, add refusal
     logging + comment fixes; leaves the §4 harms open, notably the
     quiet signing queue.
  4. Option A: rejected — no robust CLI-only signal exists (§6.A);
     listed so the ruling sees the full space.
- **Q2 (only if C).** Is the app-must-run friction acceptable? If a
  headless, app-free human review path must survive, that is Option D or
  an owner-issued standing grant — the latter is a stored capability an
  agent could find, so it needs its own ruling.
- **Q3 (independent of the option).** Should guardrail 2a keep counting a
  CLI review approval as the person's confirmation for the signing list?
  Option C makes a CLI approval strictly harder to fake (code required),
  which argues yes; Option B makes the question moot; Option D leaves the
  quiet-queue hole open. Recommended: keep the counting under C, revisit
  under B or D.

## 11. Rejected alternatives

- **Option A signals** (§6 table): theater or C2-breaking; rejected.
- **Env-var grant** (`CURATED_REVIEW_GRANTED=1` set by the app when it
  launches the CLI): same-user env is spoofable; also `argv`/env leak
  through `/proc/<pid>`. Rejected.
- **Config-held grant file**: a persisted capability any same-user agent
  reads; also drifts toward a CT-held convention artifact (C6). Rejected.
- **Hardware-console check**: ruled out by D12/ruling 11.
- **Timing heuristics**: imitable, flaky; rejected.
- **Privilege separation** (review broker running as another uid): the
  only true C-strong closure; a system-level redesign far beyond this
  lane; rejected for now, noted for the owner as the end-state if the
  threat model ever hardens.

## 12. Out of scope

- Enforcing against agents that write `brain.db` directly (§3: impossible
  in-process; audit log is the detection surface).
- Hardening `os_account()` attribution (spoofable env is a labeling
  caveat, not this lane).
- The stale-comment cleanups are IN scope (§7.4) because the touched
  files carry them; everything else in the hvg comment cluster is not.
- CTI-side guidance changes (no integration surface changes here).

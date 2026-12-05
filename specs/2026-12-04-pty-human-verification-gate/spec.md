# Spec: PTY Human Verification Gate — `ct proposals review` (#327 item 2, D12)

**Status:** IMPLEMENTED (2026-12-04/05) — owner approved implementation (msg `1578579265560252628`); implementation on `lane/327-pty-spec` with both owner edge cases pinned, plus the T1.5 ladder folds (rung 1: refusal-message byte-identity on audit failure; rung 2: routed corrections undecidable off-app, W6.3 supersession recorded, audit-retention limit documented). Merge held for owner's final word; review ladder in flight.
**Base:** `origin/main` `9e07a07b`. Cites verified live on 2026-12-04.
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
  trail — as amended by §7.3: the log write is best-effort with the
  failure disclosed on stderr (T4 review item 5: aligned with §7.3; a
  hard-fail log would contradict the byte-identical refusal contract).
  The audit table `curated_agent_log` and its fail-closed writer
  `log_agent_access_checked_with_summary` (`src-tauri/src/db/commit.rs`)
  exist; the `ct wisdom areas rename` command already writes one
  in-transaction row through it (the sole sanctioned CLI precedent).
- **C4 (tier law).** Nothing in this spec may create a CLI path that
  stamps `user_confirmed` or writes attestations. The app stays the only
  human-tier surface (INTENT rules 2 and 8, spec §3.7-A).
- **C5 (guardrail 2a).** The `signature_list` semantics change only by
  owner ruling. RULED (2026-12-04, msg `1578577854294392895`): Q3 = No —
  the CLI no longer counts as the person's confirmation; the app-only
  signing boundary applies (§7.1).
- **C6 (convention placement).** The ruled design adds no session or
  grant mechanism; the only new persisted rows live in the EXISTING
  `curated_agent_log` table. No hard-coded vault file convention, no
  config key (owner product rule: CT stays convention-free; opinionated
  layout belongs to CTI).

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
written.** Ship only if the owner amends D12. **NOT TAKEN** (owner ruling
2026-12-04: headless-SSH ergonomics kept; see §7).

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
  (app on the desktop, terminal work alongside) keeps working. The owner
  ruled against this friction (headless SSH has no app window at all) —
  see §11.
- New app surface: one command plus a small UI element (~a day of
  implementation with tests, both crates).

**Verdict: the only option that names a concrete, real agent-vs-human
signal without breaking tmux/ssh humans on a desktop machine.** Its
limits are documented, not hidden. **NOT TAKEN** (owner ruling
2026-12-04: the GUI-to-CLI code-copy friction also breaks headless SSH,
where no desktop app window exists to read the code from; the same
ruling closes the real hole at the guardrail-2a source instead — §7).

### Option D — keep the gate, document the limit, log refusals (accepted risk) — **CHOSEN, with the Q3 decoupling**

Keep `is_terminal` exactly as shipped. Add the C3 refusal log. Fix the two
stale comments (§2.5). Rewrite the gate comment to state the bounded harm
(§4) instead of the vague "rule-1 sandbox" line, and note the §2.6
signing-queue consequence in the docs.

- Stops: nothing new at the terminal itself. The PTY walk-through stays
  open.
- Justified only if the §4 harms are acceptable. The owner ruled they are,
  ON THE CONDITION that the worst harm (§4.3, the quiet signing queue) is
  removed at the source: **Q3 = No — CLI review no longer counts as the
  person's confirmation for `signature_list`**, and the CLI writes audit
  rows for refusals AND for every resolution, making any unwanted queue
  drain visible and reversible (§7). The ruling cites DD11 and the
  app-only signing boundary as the precedent for decoupling.

## 7. Proposed change — the ruled design: Option D + Q3 decoupling

Ruled by the owner 2026-12-04 (Discord msg `1578577854294392895`). Four
work items; no app surface, no migration, no new convention.

### 7.1 Q3 decoupling — `signature_list` clears only on the app (the source fix)

- `src-tauri/src/db/queue.rs` `signature_list` (the "Your corrections"
  query): drop the `cli` term from the review filter. Today line 536 reads
  `AND (p.reviewed_by IS NULL OR p.reviewed_by NOT IN (?2, ?3))` with
  `?2 = DESKTOP_REVIEWER` and `?3 = os_account()`. After the change the
  filter keeps ONLY the desktop term. A CLI-reviewed proposal then stays
  in the person's corrections list until the person signs it in the app —
  a PTY-driving agent can no longer silence the human's review surface.
  This matches DD11's app-only boundary and INTENT rule 8 ("the person
  confirms them in the app").
- Rewrite the owner-guardrail-2a comment above the query: it currently
  says a CLI approval "already counts as the confirmation"; the ruled
  text states the opposite (CLI approvals resolve at agent tier and never
  clear the signing list; only the app signs).
- Update the `queue.rs` test that pins the CLI exclusion (line ~2060) to
  pin the NEW behavior: a CLI-reviewed proposal remains listed.

### 7.2 The TTY gate stays exactly as shipped

The `is_terminal()` check in `tools/src/cmds.rs` `proposals_review_cmd`
keeps its bail, its behavior, and its refusal semantics for piped stdin.
No code prompt, no app dependency, no session code — tmux/ssh/headless
human workflows keep working unchanged (C2 satisfied with zero friction).

### 7.3 Refusal logging (D12's "log refused attempts")

Every gate refusal (piped/redirected stdin) attempts ONE
`curated_agent_log` row through `log_agent_access_checked_with_summary`:
`client = "cli"`, `tool = "proposals_review_gate"`, `operation =
"write"`, summary naming the reason and the observed stdin state.

- **Amended on T1.5 rung-1 review (supersedes the original fail-closed
  insert clause):** the operator-facing refusal is the byte-identical
  pinned message on EVERY refused path. An audit-insert failure (an
  unmigrated brain without the `curated_agent_log` table, a locked DB) is
  disclosed on stderr as a warning; the refusal itself never changes and
  the gate stays fail-closed. The original design propagated the insert
  error before the bail — that broke the §9.1 byte-identical contract
  this same spec pins, so the contract wins and the amendment is
  recorded here.
- The never-create-a-brain precondition stands: no audit attempt against
  a nonexistent DB file.
- The `ct wisdom areas rename` single-row precedent
  (`src-tauri/src/db/commit.rs`, spec §12.5 rev 12) is the sanctioned CLI
  writer; here the row rides no other transaction.

### 7.4 Resolution audit logging (new per the ruling)

CLI review resolutions currently pass `audit: None` (the
`ResolveOptions` doc lists "the CLI" among paths that log "elsewhere or
not at all" — verified: the CLI writes nothing today). The ruling makes
every resolution visible:

- `proposals_review_cmd` passes a `ResolveAudit` through
  `ReviewOptions.audit` on BOTH decision paths (approve via
  `run_review_decision` → `review_approve_with`, embed profile handed
  through `ReviewOptions::embed_profile`; reject via `review_reject_with`):
  `client = "cli"`, `tool = "proposals_review"`, `operation = "write"`.
- The audit row writes INSIDE the resolution transaction (the existing
  `ResolveOptions::audit` mechanism), so the decision and its record
  commit or roll back together.
- Effect: an agent-tier queue drain leaves one audit row per resolution
  (plus `reviewed_by` and the `approved_at_agent_tier` event), queryable
  and reviewable after the fact.

### 7.5 Hygiene (the two stale comments and the dead-tool mentions)

- Fix `tools/src/cmds.rs` line 2367 and the `Review` variant doc in
  `tools/src/bin/ct.rs` (§2.5): CLI approvals stamp `reviewed_by` and
  resolve at agent tier; `user_confirmed` is app-only (spec §3.7-A).
- Update the stale `curated_proposal_decide` mentions in
  `src-tauri/src/mcp_server.rs` and `src-tauri/src/tool_dispatch.rs` to
  past tense with the removal cite (PR #201, commit `47423003`; INTENT
  rule 1 pins the tool "must not return").
- Rewrite the gate comment to carry the §4 bounded-harm statement, the
  §7.6 residual-exposure list, and the refusal-log behavior.

### 7.6 Remaining exposure after the decoupling (owner-requested sweep)

The owner asked: name any side effect of an agent draining the queue at
agent tier that is not visible or auditable once `signature_list` is
decoupled. The sweep (all consumers of `os_account`/`reviewed_by`/`DESKTOP_REVIEWER`
grepped across `src-tauri/src` and `tools/src`; the `queue.rs:536` filter
is the ONLY consumer of the CLI-counts-as-confirmation coupling):

0. **Routed corrections are undecidable off-app (rung-2 fold).** The
   sweep missed that a CLI REJECT still resolved routed proposals to
   `rejected`, removing them from the person's list with no un-reject
   path — silencing the most sensitive rows. Fixed: the resolver now
   refuses EVERY manual off-app decision (approve and reject) on routed
   proposals (`model = PRECEDENCE_MODEL`, `reasoning LIKE 'route/%'`),
   including the item-less early path; routed corrections are decided
   only in the desktop app.
1. **All-accept approvals land agent-tier content without human eyes.**
   Trust-equivalent to what the agent can achieve through its normal
   deposit → Librarian path anyway (agent tier; no provenance gain).
   Visible after §7.4: one `curated_agent_log` row + `reviewed_by` +
   `approved_at_agent_tier` event per resolution. Reversible: agent-tier
   facts are superseded by deposits (INTENT rule 4). Residual: the human
   checkpoint is skipped, not prevented — that residual is inherent to
   Option D and accepted by the ruling.
2. **Mass rejections deny service to the review pipeline.** Each
   rejection records `reject_reason` + `reviewed_by` and, after §7.4, an
   audit row. Per-proposal the reject is FINAL — there is no un-reject
   path (the proposal row resolves to `rejected`; only raw SQL could
   revive it, which INTENT rule 5 forbids). Recovery is re-proposal:
   source files persist, so re-synthesis or re-deposit can re-create the
   proposal. Named honestly: the ROW is not reversible; the CONTENT is.
3. **Attribution stays spoofable.** `reviewed_by` comes from
   `$USER`/`$USERNAME` env. After §7.4 the audit trail proves a CLI
   resolution happened and what it decided; it cannot prove WHO ran the
   terminal. Not fixable CLI-side; accepted.
4. **Audit retention is 90 days (rung-2 fold).** `curated_agent_log`
   rows older than 90 days are pruned when the database opens
   (`src-tauri/src/db/connection.rs`, "90-day pruning of
   curated_agent_log"). Refusal and resolution rows are therefore a
   SHORT-HORIZON audit trail; `reviewed_by`, proposal status, and the
   `approved_at_agent_tier` events outlive it. Exempting these tool
   names from pruning is an owner decision — flagged, not taken.
5. **Routed-guard refusals write no audit row (rung-3 fold).** The
   routed guard refuses BEFORE the resolution transaction's audit
   insert (`commit.rs` resolver guard; the item-less early path in
   `proposals_review.rs`), and §7.3's C3 refusal log covers only the
   piped-stdin gate refusal — so a refused off-app attempt on a routed
   correction leaves no `curated_agent_log` trace. The refused row stays
   `pending`, keeps surfacing in every review queue and in the person's
   `signature_list`, and repeated attempts change nothing — the
   exposure is bounded to "the attempt itself is not recorded".
   Extending refusal logging to routed refusals is an owner decision —
   flagged, not taken.
6. **An item-less routed row, if one ever existed, could not be decided
   anywhere (T3 fold).** The routed early-path guard (rung 2) refuses
   off-app decisions on it; the desktop resolver bails on empty items
   ("proposal has no items"); the routed `signature_list` JOIN skips
   item-less rows, so it would never surface for signing. The shape is
   effectively unreachable — routed rows are written by the fixed rules
   and always carry exactly one `fact_update` item (W4), and the
   insert-time item guard predates routed routing. The guard is KEPT
   (rung-2 fold: the human checkpoint must not be clearable off-app) and
   is now pinned by `itemless_routed_reject_refuses_and_row_stays_pending`
   (T3 review item 1); the theoretical stuck-pending state is named here
   rather than silently traded away.
7. **A library-level caller can still stamp the reserved label verbatim
   (T4 fold, owner-flagged).** The CodeRabbit fix filters
   `DESKTOP_REVIEWER` in `os_account()` — the CLI's attribution source —
   but `review_approve(conn, pid, "desktop-ui")` remains a valid
   library call: §5 gate N1 (rev 4.1) PINS verbatim carriage ("the
   predicate is the boolean flag set by app code, never a label"), so
   resolver-side refusal/normalization of the label would need a spec
   amendment, not a drive-by fold. Post-decoupling the label DOES buy
   concealment the N1 docstring's "confers nothing" no longer describes:
   a `desktop-ui`-stamped agent-tier approval drops out of the person's
   `signature_list` unsigned. Latent only — no production surface passes
   a caller-chosen reviewer label (the CLI resolves via
   `os_account()`; the write-side MCP tool is removed, PR #201; the
   `review_shim` desk shims have no live callers). Owner decision
   flagged, not taken; the N1 test message now points here.

## 8. Files touched (ruled design)

- `src-tauri/src/db/queue.rs` — `signature_list` filter decoupling
  (§7.1), guardrail-2a comment rewrite, exclusion-test flip (line ~2060),
  routed-queue LIKE cross-reference comment (T3).
- `src-tauri/src/db/commit.rs` — `ResolveAudit` in-transaction mechanism
  (§7.4), routed-correction resolver guard (§7.6 item 0, via the shared
  `is_routed_correction` helper + `ROUTED_REFUSAL` const — T3
  de-duplication), `ResolveOptions::audit`/`ResolveAudit` doc updates
  (T3).
- `src-tauri/src/db/proposals_review.rs` — module doc de-staled (§7.5),
  routed item-less early-path guard (§7.6 item 0), `os_account`
  reserved-label filter (§7.6 attribution), shared
  `is_routed_correction`/`ROUTED_REFUSAL` definitions (T3),
  `review_approve_with_profile` docs re-pointed (T3, no production
  caller remains).
- `tools/src/cmds.rs` — refusal logging (§7.3), `ResolveAudit` plumbing
  into both decision paths via the new `pub` `run_review_decision`
  (§7.4), gate comment rewrite, stale comment fix (line 2367).
- `tools/src/bin/ct.rs` — `Review` variant doc fix (lines ~292–295).
- `src-tauri/src/mcp_server.rs`, `src-tauri/src/tool_dispatch.rs` —
  stale `curated_proposal_decide` comment cleanups (§7.5).
- Review artifacts: `reviews/` — ledger + verbatim rung verdicts
  (archived at fold time; disposition in the cleanup commit).
- Tests: `src-tauri` — `signature_list` includes CLI-reviewed proposals
  and excludes only desktop/auto (new pin); resolve-with-audit row
  assertions for the CLI audit shape (mirror the areas-rename row
  checks). `tools/tests/ct_proposals.rs` — piped-stdin refusal kept
  byte-identical AND now accompanied by the audit row; approve/reject
  success paths unchanged apart from the audit row.

No schema migration. No new table. No config key. No app/UI change —
the CLI review card gains a routed-correction hint line, and the
`PendingReviewItem` shape (shared by the CLI queue and the MCP
`curated_proposals_list` output) gains a `routed: bool` field (T3-tail
item 1).

## 9. Test plan

1. Piped stdin refuses exactly as shipped: the refusal message stays
   byte-identical (existing test), and the refusal now ALSO attempts one
   `curated_agent_log` row (§7.3) — new pins assert the row with
   `client="cli"`, `tool="proposals_review_gate"`, reason in `summary`,
   AND (rung-1 amendment) that an existing-but-unmigrated brain still
   gets the byte-identical refusal with the audit failure disclosed on
   stderr instead of replacing the message.
2. CLI approve: resolution commits as before (agent-tier pins from §2.4
   stay green) AND one in-transaction `curated_agent_log` row with
   `client="cli"`, `tool="proposals_review"`, `operation="write"`.
3. CLI reject: same audit-row pin; `reject_reason` + `reviewed_by`
   unchanged.
4. `signature_list` DECoupled (the §7.1 flip): a proposal approved through
   the CLI (or by any non-desktop `reviewed_by`) REMAINS in the list; only
   desktop-approved rows stay excluded, and automatic approvals
   (`reviewed_by` NULL) stay LISTED — the query's `IS NULL` arm keeps
   them, matching the §2.6 baseline. This test
   REPLACES the old CLI-exclusion pin at `queue.rs` line ~2060.
5. Crash-consistency: a forced failure between the decision write and the
   audit insert rolls BOTH back (in-transaction audit, §7.4).
6. No `user_confirmed` regression anywhere: the §2.4 pins stay green
   unchanged.
7. Cross-crate gates: `cargo --manifest-path tools/Cargo.toml test` and
   the `src-tauri` lib suite through heavy-build per repo law (spec lane:
   benchmark gate applies at implementation, not to the spec PR).

## 10. Owner rulings (recorded)

- **Q1 — RULED (2026-12-04, msg `1578577854294392895`).** Option D +
  Q3 = No. The GUI-to-CLI one-time-code friction (Option C) breaks
  headless SSH and was rejected; Option B not taken; Option A rejected
  on its merits (§6).
- **Q3 — RULED: No.** CLI review no longer counts as the person's
  confirmation for `signature_list`. Clearing/signing the list is
  app-only, matching DD11 and the app-only signing boundary (§7.1).
- **Side-effect sweep — delivered (§7.6).** All residual effects are
  visible after §7.4 and auditable within the §7.6 limits (the 90-day
  `curated_agent_log` prune, item 4, and the unlogged routed-guard
  refusals, item 5 — T4 review item 5 wording fix); the named residuals
  (checkpoint skip, final-per-row rejects recoverable by re-proposal,
  spoofable attribution) are accepted by the ruling unless the owner
  objects at delta sign-off.

## 11. Rejected alternatives

- **Option C-shared** (app-issued session code): REJECTED by the owner
  ruling — GUI-to-CLI code-copy friction, and headless SSH has no app
  window to read the code from. The design detail survives here for the
  record: the plaintext never touched disk; the SHA-256 handshake row in
  `curated_agent_log` was forgeable by a same-user writer; limits were
  documented, not hidden.
- **Option A signals** (§6 table): theater or C2-breaking; rejected.
- **Env-var grant** (`CURATED_REVIEW_GRANTED=1` set by the app when it
  launches the CLI): same-user env is spoofable; also `argv`/env leak
  through `/proc/<pid>`. Rejected.
- **Config-held grant file**: a persisted capability any same-user agent
  reads; also drifts toward a CT-held convention artifact (C6). Rejected.
- **Hardware-console check**: ruled out by D12/ruling 11.
- **Timing heuristics**: imitable, flaky; rejected.
- **Privilege separation** (review broker running as another uid): the
  only true same-user-proof closure; a system-level redesign far beyond
  this lane; rejected for now, noted for the owner as the end-state if
  the threat model ever hardens.

## 12. Out of scope

- Enforcing against agents that write `brain.db` directly (§3: impossible
  in-process; audit log is the detection surface).
- Hardening `os_account()` attribution (spoofable env is a labeling
  caveat, not this lane — **amended by the CodeRabbit fold (T4 review
  item 5)**: the RESERVED-label half DID ship in this lane — `os_account()`
  filters `desktop-ui` at the source so it can never masquerade as the
  app label; general env-spoofable attribution hardening stays out of
  scope, §7.6 item 3).
- The stale-comment cleanups are IN scope (§7.5) because the touched
  files carry them; everything else in the hvg comment cluster is not.
- CTI-side guidance changes (no integration surface changes here).

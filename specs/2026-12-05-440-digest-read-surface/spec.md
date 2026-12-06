# Spec: Agent-readable read-only surface for the contradiction report and pending-signature queue (issue #440)

**Status:** Implemented (rev 16; spec ladder converged rev 10, owner rulings folded rev 11, implementation T1–T8 complete, post-closeout review folds revs 13–16 — T1.5×2 + Opus r1/r2 code ladder, CodeRabbit round folded, T4 Fable full r1 (APPROVE WITH MINORS, $2.68) + delta r2 ($1.42) + delta r3 ($1.35, APPROVE WITH MINORS — T4 cap 3/3, ladder converged) — all gates green at every pushed head; full closeout sweep 2026-12-05: clippy ×2 clean, src-tauri green, tools green, vitest 665 passed / 102 files. Owner rulings ①–⑥ folded 2026-12-05; owner ack on the supersession exclusion (ruling ② extension) recorded verbatim in DD3.)

**Owner rulings (PR #443 review, 2026-12-05):** ① listing amendment
approved; ② not-live routed rows EXCLUDED from `signature_list`;
③ forgotten routed targets keep titles; ④ benchmark-gates
classification confirmed; ⑤ rule-8 scoping classification confirmed;
⑥ both surfaces approved.
**Branch:** lane/440-digest-read-surface
**Issue:** #440 — Agent-readable read-only surface: contradiction report + pending-signature queue (the executive digest's read half)
**Dossier:** `specs/2026-12-05-440-digest-read-surface/investigation.md` (converged, 6-cycle review ladder: Opus r1–r2, Fable r1–r3).
**Base:** `fa76c812` (release 3.31.0).

## 1. Summary

This spec adds a strictly read-only agent surface over two #346 data sets:

- the **contradiction report** (#346 W8.2, `contradiction::report`),
- the **pending-signature queue** (#346 W6.2, `queue::signature_list`).

Both surfaces are thin shells over those existing database functions. No
brain-content mutation occurs. The only write on the MCP path is each
tool's fail-closed access-audit row (`log_curated_access_rw`,
`tool_dispatch.rs:1628-1642`).

Consumer: the CTI executive digest skill (CTI #124), gated on this issue.

## 2. The amendment

This spec **supersedes the *listing* half of #346 W6.2 item 5**
(`specs/2026-12-03-contradiction-precedence/spec.md:836`):

> "No agent surface lists or signs (INTENT rule 2)."

The owner's #440 ruling (issue #440, 2026-12-04, folded into CTI #98 /
CTI PR #123) amends the listing half: agents may read the pending-
signature queue under a binding strictly-read-only scope guard. The
ruling text, quoted verbatim from the issue (equationalapplications/
curated-thoughts#440): "Give agents a **strictly read-only** surface
over the contradiction report (#346 W8.2) and the pending-signature
queue (W6.2)"; scope guard: "strictly read-only. Reversal … and human
signing stay app-only — only the read half crosses to agents." The
signing half is unchanged: signing stays app-only (DD11, D2 at
`queue.rs:632-635`).

INTENT.md is unchanged by this spec. INTENT rule 2 (`INTENT.md:90`)
governs human trust via app-written attestations and confirmations — a
write property. Reading the signature queue writes no trust, so the
listing amendment is not an INTENT rule-2 violation; the binding rule
amended is the #346 spec's W6.2 item 5, which the owner's issue ruling
supersedes for the listing half.

This PR's implementation commits (they land here before the PR leaves
draft):

1. Adds a dated errata line to the #346 spec's W6.2 section noting the
   listing amendment by issue #440, and noting the app-visible routed-
   branch change (DD3, owner ruling ②): not-live routed targets are
   EXCLUDED from "Your corrections" / `signature_list`.
2. Amends the code comment at `queue.rs:509-510` from "App-only (INTENT
   rule 2): no agent surface lists or signs" to: "Signing is app-only
   (INTENT rule 2, DD11); listing is exposed read-only to agents per
   issue #440."
3. Amends the code comment at `queue_api.rs:38` ("App-only") to note
   that listing is now agent-readable per #440.

## 3. Design decisions

### DD1 — Both surfaces (CLI and MCP)

INTENT defines "agent tools" as both the MCP sidecar and the `ct`
command line (`INTENT.md:30-32`: "agent tools always means both"). A
single-surface read strands the other half. Both are thin shells over
the same db functions — zero duplication, and no divergence in the rows
returned on a live-schema brain (DD2 records the one intended
divergence: refusal behavior on an old brain, where the shipped MCP
server migrates first).

### DD2 — Shared `contradiction_log` existence probe

The contradiction report and the signature queue (in `flag_unsigned`
mode) both depend on the `contradiction_log` table, created by ungated,
unstamped DDL (`connection.rs:896-897`). A brain that predates the table
cannot serve these reads.

The spec defines one shared **table-existence probe for
`contradiction_log`** — a PRAGMA-based, read-only check that never
migrates. The probe is new code with its own hint text and its own JSON
error-object shape; it does NOT reuse the areas-check constant
`UPGRADE_HINT` (a private, areas-specific `const` at
`areas_check.rs:372`). Areas' refusal is cited as the pattern only.

Where the refusal fires, CLI and MCP emit the same hint text and the
same error-object shape:

- **CLI:** hint printed + JSON error object on stdout, exit `Ok(1)`.
- **MCP:** tool error carrying the hint.

**Reachability differs by server, by design.** The shipped full MCP
server (the app binary with `--mcp` — where the new tools register) runs
a BEST-EFFORT `migrate_brain_for_mcp` at startup before opening its read
connection (`mcp_server.rs:381-383`), so on a pre-`contradiction_log`
brain it normally migrates and then answers (rows or `[]`); the MCP
refusal fires only when migration fails (best-effort by design) or the
database changes under a running server. The `ct` CLI never migrates and
refuses until something upgrades the brain. This divergence is intended
(migration is the app's job; the CLI never migrates) — this spec states
it rather than claiming unconditional parity. The probe is therefore a
dispatcher-level fallback on the MCP path, tested at unit level (a
spawned `--mcp` integration test would never see the refusal on a
migrated brain).

### DD3 — Routed-branch unsignable-row exclusion (owner ruling ② + code-review extension)

The investigation's exposure audit (§2, §7.4) proved that
`signature_list`'s routed-proposal branch (`queue.rs:597-607`) serves
the title of a target whose row is present but SOFT-DELETED (app
archive `commit.rs:2431`, `ct heal` `heal.rs:145` — both set
`deleted_at` without closing the routed proposal). NOT-LIVE targets —
soft-deleted OR hard-deleted (row absent) — are unsignable: both
sign/apply paths refuse them, because an absent row and a
`deleted_at`-set row hit the same "not found" bail
(`queue.rs:688-694`; `commit.rs:2054,2096`). Superseded-in-effect
targets (below) are unsignable too — a third class the code review
found.

**Owner ruling 2026-12-05 (PR #443 review): EXCLUDE, don't blank.**
Not-live routed targets are dropped from `signature_list` entirely —
the routed join filters them out (`e.id IS NOT NULL AND
e.deleted_at IS NULL` on the `LEFT JOIN llm_wiki_entries`), and the
underlying proposal row is NOT mutated (it stays `pending` in
`curated_proposals`, visible through `ct proposals`). Rationale the
owner gave: keeping permanently unsignable rows with blank titles
would (a) leave un-clearable entries in the app's "Your corrections"
UI — clicking Sign just errors "not found" — and (b) permanently
pollute CTI #124's `(fact_id, proposal_id)` identity-diff set (or
force a fragile `title === ''` heuristic). Filtering not-live routed
targets fixes both surfaces cleanly. Symmetry: the fact branch's
`queue_rows_inner` already filters `deleted_at IS NULL`
(`queue.rs:316-328`), so the routed branch now matches it.

**Owner ack 2026-12-05 (PR #443 chat, verbatim, T4 r1 m2):** "1 — Keep the
exclusion. This follows the exact same invariant as Gate ②: "Your
corrections" (`signature_list`, across both the desktop app and the new
CLI/MCP read surfaces) should only list corrections whose targets are
actually signable, matching the fact branch (`lifecycle_status =
'stable'`). Showing a row whose Sign action deterministically errors with
"target already replaced" creates an un-clearable dead end in both the app
UI and the CTI #124 digest diff set, while the underlying proposal remains
intact and resolvable through normal proposal review."

Per-state behavior after the exclusion:

- **live target** (`deleted_at` NULL, no forgotten event) → row listed
  WITH title. Signable.
- **forgotten target** (`deleted_at` NULL, forgotten backing event) →
  row listed WITH title (owner ruling ③: keep titles — signing those
  targets succeeds in the app, and blanking would force blind signing
  in `QueueMode.tsx`; dropping them would hide signable work). The
  commit path has no forgotten filter (`commit.rs:2054`), so signing
  succeeds. Accepted note: a forgotten routed target's title reaches
  agents through the read — same as the app's QueueMode, and the
  report's blanking (its arm) reflects its incident-record purpose.
- **soft-deleted target** (`deleted_at` set) → row EXCLUDED (not live;
  unsignable; the proven exposure).
- **hard-deleted target** (row absent, `LEFT JOIN` all-NULL) → row
  EXCLUDED, and the list must not error.
- **superseded-in-effect target** (`superseded_by` set with
  `superseded_at` in the past or NULL) → row EXCLUDED. Signing such a
  target fails "fact_update target already replaced"
  (`commit.rs:2328-2334`), so it is unsignable in the same sense —
  this class was found by the code review (sonnet depth-xhigh r2) and
  excluded as an extension of owner ruling ②'s rationale, flagged to
  the owner at the merge ask. A supersession SCHEDULED for later
  (`superseded_at > :now`) does NOT exclude the row — it stays listed
  and signable, with its title.

Because excluded rows never appear, no title-blanking expression is
needed — the branch keeps `e.title` directly and the NULL-trap the
earlier blank-title design worried about (unwrapped CASE on an all-NULL
`LEFT JOIN` row) cannot occur. `SignatureRow.title: String`
(`queue.rs:502`) is safe: every listed routed row has a live target
row.

**Terminology (INTENT rule 4 clash guard):** INTENT calls `deleted_at`
"the engine's forgotten state" (`INTENT.md:136-137`). This spec uses
different words: **"soft-deleted"** means `llm_wiki_entries.deleted_at`
set (INTENT's forgotten state); **"forgotten"** means a backing
`llm_wiki_events.forgotten_at` with no live event (the
`temporal_arms_sql` / `entry_not_forgotten_arm_for` state). Read every
state above with those meanings.

This lane adds the not-live exclusion to the routed branch — a small
shared-logic change inside `signature_list` that fixes the app surface
too. The app-visible change ("Your corrections" no longer lists routed
corrections whose target was archived or healed) is recorded in the
#346 errata alongside the listing amendment (§2 item 1).

### DD4 — Probe order for signatures

The DD9 gate (`confirmations.enabled`) is checked FIRST.
`signature_list` returns `[]` at `queue.rs:514-516` before resolving
the mode, so a confirmations-off surface answers `[]`, never an upgrade
refusal.

The `contradiction_log` probe fires only when BOTH:

1. the DD9 gate is satisfied (confirmations on), AND
2. the mode resolves to `flag_unsigned` — the only mode where
   `signature_list` touches `contradiction_log` (`queue.rs:546-557`).

In default `auto` mode the signatures read succeeds on a brain that has
the older tables it touches (`deposit_attribution` at `queue.rs:536`,
`queue_denials` at `queue.rs:366`) but lacks `contradiction_log`.

Note: an unreadable config fail-closes to `flag_unsigned`
(`config/mod.rs:1405-1412`), which flips the signatures probe outcome.
Test fixtures pin the exact shape (old brain minus `contradiction_log`,
readable config, `auto` mode).

### DD5 — MCP params as own schema structs

MCP parameter structs are per-tool, mirroring `CuratedQueueListParams`
(`tool_dispatch.rs:1057-1059`). `ReportFilter` derives only `Debug,
Default, Deserialize` (`contradiction.rs:49`) and is not reused for the
MCP schema (which needs `schemars::JsonSchema`). The MCP params struct
maps to `ReportFilter` in the dispatcher.

### DD6 — Cursor pair rule on both surfaces

The `ReportFilter` doc comment (`contradiction.rs:53-54`) documents the
lone-`before_ms` form as legal for the app path ("rows strictly older
than `before_ms`"). The agent surfaces are DELIBERATELY narrower: the
params struct rejects a lone `before_ms` without `before_id` (and vice
versa). ONE shared validation function is the single authority for
BOTH surfaces and BOTH rules (cursor pair + `limit` >= 1): the CLI
calls it after parsing and emits the JSON error object with exit 1
(the areas-check contract — NOT clap `requires`, which would exit 2
with stderr usage and break `--json` consumers); the MCP params struct
runs the same function.
The shared validation rejects `limit` < 1 on both surfaces: a `limit`
of 0 returns zero rows and would hang a consumer that reads the paging
stop condition literally (§5). `limit` parses as `i64` on BOTH
surfaces (clap with `allow_negative_numbers`, so `-1` reaches this
validation as the JSON error object rather than a clap parse refusal)
and `report` clamps it to `[0, 1000]` — the app's timeline command
deserializes `ReportFilter` and calls `report` directly without this
validation, and SQLite reads a negative LIMIT as unbounded (rev
15/16). It is PURE — no database access — so the
cursor-existence check (a `before_id` matching no row silently drops
boundary rows, exactly like a lone `before_ms`) does NOT live here: it
belongs to the report-side library function (§4.3 item 5 — placed
next to `report`), after the probe, where a
connection exists.

This deliberate asymmetry is stated so nobody "fixes" `report` to match
the agent restriction.

### DD7 — Fallible `signature_list` propagation

Unlike the infallible `queue_rows` (degrades to `[]`,
`queue.rs:296-303`), `signature_list` is deliberately fallible
(`queue.rs:571-573`). The new MCP dispatcher propagates that failure —
it does NOT swallow it into an empty list.

### DD8 — Access-audit row as the only write

Both MCP reads, like every curated read tool, write one fail-closed
access-audit row (`log_curated_access_rw`, `tool_dispatch.rs:1628-1642`
— routed through the lazy RW connection because the readonly connection
cannot INSERT; a failed log write fails the tool call). "Read-only" for
these surfaces means no brain-content mutation; the audit row is by-
design and desirable (the digest's reads are visible in the agent-access
audit).

### DD9 — Benchmark-gates classification

The read surface is not a recall or injection change. Nothing enters the
recall pipeline; the digest makes an explicit pull and presents rows it
fetched. `report` serves retired facts' titles by design (that is what
a contradiction log is). No LongMemEval/abstention/paraphrase gate
applies; the no-superseded-fact-injection rule governs recall paths, not
explicit reads.

**CONFIRMED by the owner, 2026-12-05 (PR #443 review).**

**INTENT rule 8 (project scoping, `INTENT.md:176-189`) — CONFIRMED by
the owner, 2026-12-05 (PR #443 review).** Both reads return titles and
bodies across all projects; `curated_queue_list` is the existing
precedent, and the executive digest covers the whole brain —
cross-project visibility matches the app's review/audit surfaces and
imposes no new scoping behavior.

### DD10 — Unsignable routed rows are EXCLUDED (owner ruling 2026-12-05; investigation §6)

**Fact rows are not affected — they already drop out.**
`signature_list` builds fact rows ONLY from `queue_rows_inner`, which
filters `e.deleted_at IS NULL`, `lifecycle_status = 'stable'`, and the
temporal/forgotten arms (`queue.rs:316-328`). A soft-deleted OR
forgotten fact target is simply not listed — on the app and on the new
surfaces alike.

**Routed rows now match that behavior (owner ruling ②):** a routed
correction whose target is not live — soft-deleted (`deleted_at` set
via the `fact_archive` commit or `ct heal`) or hard-deleted (row
absent) — is EXCLUDED from `signature_list`. Both sign/apply paths
verifiably refuse such targets (`confirm_fact_at`, `queue.rs:688-694`;
`commit_fact_update`, `commit.rs:2054` + `:2096`), so the excluded rows
were permanently unsignable; keeping them listed would have left
un-clearable entries in "Your corrections" and polluted CTI #124's
`(fact_id, proposal_id)` identity-diff set. The underlying proposal
row is NOT mutated. **Forgotten routed targets (deleted_at NULL) are
KEPT with titles** (owner ruling ③) — they are signable.

## 4. Work items

### 4.1 — CLI commands

New read-only commands in `tools/src/`:

- `ct wisdom contradictions [--json] [--since-ms N] [--limit N] [--before-ms N] [--before-id S]`
- `ct wisdom signatures [--json]`

Properties:

1. Read-only DB open: `SQLITE_OPEN_READ_ONLY`, never migrates. Follows
   the `wisdom_areas_check_cmd` precedent (`cmds.rs:3035-3078`).
2. Canonical `brain.db` path from config, so the DD9 gate and flag-
   unsigned mode read real config: `signature_list` reads
   `confirmation_enabled_for_db(conn.path())` and
   `contradiction_config_for_db(conn.path())` (`queue.rs:514,546`).
3. Cursor pair and `limit` >= 1 enforced via ONE shared validation both
   surfaces call — the CLI emits the JSON error object with exit 1
   (no clap-level refusal; DD6).
4. No `--yes` anywhere. No write path.
5. `ct wisdom contradictions --json` outputs the `ReportRow` array
   (15 fields per `contradiction.rs:60-77`). The `reason` field is
   reduced to its code only (`contradiction.rs:81,173`).
6. `ct wisdom signatures --json` outputs the `SignatureRow` array.
   With `confirmations.enabled = false`, outputs `[]` (DD4).
7. The `contradiction_log` probe runs before `report` on the
   contradictions command — via the report-side library function
   (§4.3 item 5), never directly in the shell. On the signatures
   command the probe fires only under the DD4 conditions — via the
   signatures-side library function (§4.3 item 6).

**Acceptance criteria:**

- `ct wisdom contradictions --json` returns the report rows, newest
  first, with the same content as the app's `contradiction_report_cmd`.
- `ct wisdom signatures --json` returns the signature list, same content
  as the app's `signature_list_cmd`.
- `ct wisdom signatures --json` outputs `[]` when `confirmations.enabled`
  is false.
- `--before-ms` without `--before-id` (and vice versa) is refused on
  the CLI.
- A pre-`contradiction_log` brain produces the JSON error object and
  exit code 1, not a crash.

### 4.2 — MCP tools and registry/dispatch

New MCP read tools registered in `mcp_server.rs` and dispatched in
`tool_dispatch.rs`:

- `curated_contradictions` — params: optional `since_ms`, `limit`,
  `before_ms`, `before_id`. Delegates to `contradiction::report`
  verbatim.
- `curated_signature_list` — no params. Calls `signature_list` (with the
  routed-branch live-target guard added in-lane, DD3).

Pattern: follow `curated_queue_list` end-to-end
(`tool_dispatch.rs:1057-1059,1246-1257,1581-1586`) with these carve-
outs:

- The signature dispatcher propagates `signature_list`'s fallible errors
  (DD7), unlike `curated_queue_list` which calls the infallible
  `queue_rows` and degrades to `[]`.
- `curated_queue_list` has no `confirmations.enabled` gate (the gate
  lives only in the app command, `queue_api.rs:32-34`); with
  confirmations off the new signature tool returns `[]` while
  `curated_queue_list` still lists. That divergence is pre-existing app
  behavior.

Each tool:

1. Has its own params struct deriving `JsonSchema` (DD5).
2. The contradictions params struct rejects a lone `before_ms` or
   `before_id` (DD6).
3. Runs through a public library function, per tool: the CONTRADICTIONS
   tool runs the report-side function (§4.3 item 5 — pure validation →
   probe → cursor-existence → `report`, typed refusal); the SIGNATURES
   tool runs the signatures-side function (§4.3 item 6 — gate → mode →
   probe → list). The CLI never runs the probe, cursor check, gate, or
   mode reads itself — it calls the library function.
4. Runs on the readonly `ctx.conn`.
5. Writes only via `log_curated_access_rw` (DD8): ONE audit row per
   SUCCESSFUL call, ZERO rows on a probe refusal or propagated error
   (the `curated_queue_list` precedent writes after the read —
   `tool_dispatch.rs:1248-1255`); the refusal path is pinned by test.

The MCP tool count moves 17 → 19 (curated ×5 → ×7; vault/wiki/wisdom
unchanged at 4/4/4).

**Acceptance criteria:**

- `curated_contradictions` returns the same rows as
  `ct wisdom contradictions --json`.
- `curated_signature_list` returns the same rows as
  `ct wisdom signatures --json`.
- Both tools write exactly one `curated_agent_log` row per SUCCESSFUL
  call; probe refusals and propagated errors write NONE (DD8).
- A pre-`contradiction_log` brain returns a tool error with the shared
  hint text, not a crash.
- The params struct for `curated_contradictions` rejects `before_ms`
  without `before_id`.

### 4.3 — Probe and refusal paths

One shared `contradiction_log` existence probe (DD2):

1. PRAGMA-based (`table_info('contradiction_log')` returning rows).
2. Read-only. No migration.
3. Own hint text (not areas-check's `UPGRADE_HINT`).
4. Own JSON error-object shape (consistent across CLI and MCP). Both
   refusals AND failures of the read itself travel as the object on
   every surface (failures: `read_failed` + the chain as `hint`);
   the MCP hint layer (`mcp_error_hint`) folds any matched arm
   guidance INTO the object's `hint` value instead of appending — the
   object stays parseable (rev 15/16).
5. The report surface runs through ONE public library function placed
   next to `report` — pure validation → probe → cursor-existence →
   `report`, same typed refusal — which both the CLI shell and the MCP
   dispatcher call (§4.1 item 7, §4.2 item 3).
6. The signatures surface calls it only under DD4 conditions — via ONE
   public library function placed next to `signature_list` that
   performs gate → mode → probe → list and returns a typed refusal
   (both the Tauri layer and the CLI shell call only that; the gate and
   mode reads stay in ONE place instead of being repeated per crate).
   The signatures function takes NO cursor and runs NO
   cursor-existence check — that check belongs to the report-side
   function (item 5), because only `curated_contradictions` takes a
   `before_id`. The DD6 shared validation stays PURE (pair rule +
   `limit` >= 1, no DB access) and runs before either function.

**Acceptance criteria:**

- On a brain without `contradiction_log`: the contradictions command/tool
  returns the probe's error shape; the signatures command/tool in `auto`
  mode succeeds; the signatures command/tool in `flag_unsigned` mode
  returns the probe's error shape.
- The probe never writes.

### 4.4 — Routed-branch exclusion

The routed-proposal branch of `signature_list` (`queue.rs:597-607`)
gains the not-live exclusion (DD3). NO forgotten arm is added —
forgotten targets are live rows and stay listed with titles.

The branch's `LEFT JOIN llm_wiki_entries e ON e.id = i.target_id`
gains the live-target filter, and not-live rows are excluded before
row construction: a target row that is absent (`e.id IS NULL`) or
soft-deleted (`e.deleted_at IS NOT NULL`) drops the routed row from
the result. A target with an IN-EFFECT supersession (`superseded_by`
set, `superseded_at <= now`) drops the row too — the T1.5 ruling-②
extension, owner-CONFIRMED 2026-12-05 (verbatim ack in DD3, recorded at
T4 r1 m2); a supersession
scheduled for the future (`superseded_at > :now`) keeps the row listed.
Listed routed rows always have a live target, so
`e.title` is served directly (no CASE, no COALESCE wrap needed — the
NULL-trap the earlier blank-title design worried about cannot occur).

**Acceptance criteria (tests committed with the fix):**

Seven fixtures:

1. **RED-first.** Target row present with `deleted_at` SET
   (archive/heal soft state) — row EXCLUDED from the result. Fails on
   base (base lists it with the stale title).
2. **RED-first.** Target row HARD-deleted (`LEFT JOIN` all-NULL) — row
   EXCLUDED, AND the list does not error. Fails on base (base lists it
   with `''`).
3. **Regression pin (green on base).** Target `deleted_at` NULL with a
   forgotten backing event and no live event
   (`wisdom_match.rs:961-968` state; target avoiding carve-outs, not
   `user_stated`) — row listed WITH title.
4. **Regression pin (green on base).** Live target — row listed with
   title.
5. **RED-first (ruling ② extension, `f2ff58c4`).** Target with an
   in-effect supersession — row EXCLUDED.
6. **Regression pin.** Supersession scheduled for the future — row
   listed WITH title.
7. **Regression pin (the B1 blocker, `df0c28d2`).** The parenthesized
   supersession arm does not leak unrelated (resolved / non-routed)
   proposals into the list.

Errata note (§4.9 item 1) records the app-visible change: "Your
corrections" (QueueMode) no longer lists routed corrections whose
target was archived, healed, deleted, or already superseded in effect.

### 4.5 — Old-schema battery

Test battery covering the probe and mode interactions:

1. Report refusal — CLI: pre-`contradiction_log` brain →
   `ct wisdom contradictions --json` outputs the error object, exit 1.
2. Report refusal — MCP: same brain → `curated_contradictions` returns
   tool error with the hint text.
3. Signatures `auto` mode success: pre-`contradiction_log` brain,
   `auto` mode → `ct wisdom signatures --json` outputs `[]` or the
   non-flag rows (the probe does not fire).
4. Signatures `flag_unsigned` mode refusal: pre-`contradiction_log`
   brain, `flag_unsigned` mode → `ct wisdom signatures --json` outputs
   the error object, exit 1; `curated_signature_list` returns tool error.
5. DD9×old-brain: confirmations off + `flag_unsigned` +
   pre-`contradiction_log` brain → signatures surfaces output `[]`, NOT
   an upgrade refusal (the DD9 gate fires first).

Same hint text and error shape on both surfaces in every case.

### 4.6 — DD9-empty test

`ct wisdom signatures --json` with `confirmations.enabled = false`
outputs `[]`.

### 4.7 — Lone-cursor, limit, and cursor-existence tests

`--before-ms` without `--before-id` (and vice versa) is refused on the
CLI exactly as the MCP params struct does: JSON error object on stdout,
exit 1 (the shared validation, DD6 — no clap-level refusal). The
shared validation also rejects `limit` < 1 (DD6): a `limit=0` refusal
test exists on BOTH surfaces (CLI flag and MCP params), pinning the
paging-loop-hang fix and the exit code. The report-side library
function's cursor-existence check (§4.3 item 5) gets its own refusal
tests on BOTH surfaces: a `before_id` matching no
row, and a `before_id` present with a different `created_at` — same
JSON error shape, exit 1.

### 4.8 — Registry exact-name pin update

`src-tauri/tests/mcp_integration.rs:551-571` — the sorted expected-name
list updated to 19 names (adding `curated_contradictions` and
`curated_signature_list`).

The stale comment at `:547` ("16") is fixed to "19". The assert message
at `:572` ("17") is fixed to "19". Same commit.

### 4.9 — Comment and errata amendments

1. `queue.rs:509-510` comment → "Signing is app-only (INTENT rule 2,
   DD11); listing is exposed read-only to agents per issue #440."
2. `queue_api.rs:38` comment → note that listing is agent-readable per
   #440.
3. Dated errata line in `specs/2026-12-03-contradiction-precedence/
   spec.md` W6.2 section, noting: (a) the listing amendment by issue
   #440, and (b) the app-visible routed-branch guard change (DD3).

### 4.10 — Docs touch-points

1. `docs/config-reference.md` — no new config keys (none needed).
   Document the new CLI commands.
2. README command list — add `ct wisdom contradictions` and
   `ct wisdom signatures`.
3. README MCP tool tables — `README.md:152` (full server "read +
   write (16)") gains the new count 19; `README.md:155` (the full-server
   tool list) is the stale one — it already omits `curated_queue_list`
   and gains the two new tools. `README.md:157` (the read-only dev
   server's 7-tool list) is CORRECT and unchanged: the dev server does
   NOT get the new tools (it has no RW connection for DD8's audit write;
   same reasoning as the `curated_queue_list` precedent).
   `src-tauri/tests/mcp_integration.rs:457`'s "all 16 tools" comment
   joins the §4.8 comment fixes.

### 4.11 — QueueMode frontend

REMOVED by owner ruling ② (2026-12-05): the earlier design blanked
titles of not-live routed rows, which would have needed a
`(title unavailable)` placeholder here; the exclusion design (DD3) drops
those rows entirely, so QueueMode renders only live-target rows with
real titles — no frontend change, no vitest case needed. (The
aria-label concern from T1.5 sonnet r2 MINOR-4 applied only to blanked
rows, which no longer exist.)

## 5. Consumer notes for the CTI follow-up lane (CTI #124)

1. **Tool count:** 17 → 19 (curated ×7). The CTI-side compatibility
   mechanism is tier-minimum based: `curated-thoughts-integrations/
   shared/compat.yaml` tier `v2.5-full` sets `tools: 14` as the minimum;
   19 ≥ 14 stays green. The CTI lane should update `compat.yaml` notes
   to reflect the new count.

2. **Signature rows carry no timestamp.** "Nothing changed since
   yesterday" detection must diff the identity set (`fact_id` +
   `proposal_id`), not timestamps. `ReportRow.id` + `created_at` + the
   cursor filter cover the report side.

3. **Report paging.** `report` defaults `limit` to 200 and caps at 1000
   (`contradiction.rs:165`). It returns no `has_more` marker. A digest
   that calls once with `since_ms` silently truncates and must page
   (keyset cursor) until the page has ZERO rows or fewer rows than the
   effective limit `min(limit, 1000)` (a `limit` above the cap still
   returns at most 1000 rows; the shared validation rejects `limit` < 1,
   DD6).

4. **Cursor fields travel together, must exist, and are per-machine.**
   `before_ms` without `before_id` makes the tie-break subquery NULL
   (`contradiction.rs:159-161`) and silently drops rows sharing the
   boundary millisecond; a `before_id` matching no row — or belonging
   to a different millisecond — does the same. The agent surfaces
   reject the pair violation via the shared validation (DD6) and a
   nonexistent or mismatched `before_id` via the report-side library
   function's cursor-existence check (§4.3 item 5).
   `contradiction_log` is local to this
   machine — cursors are not portable across machines or brains; a
   carried-over cursor must be treated as invalid.

5. **`can_reverse` / `can_retire_older` are app-only affordances.**
   `ReportRow` carries them (`contradiction.rs:75-76`) as informational
   booleans for the app's Timeline actions; the digest must NOT offer
   them as agent actions (DD11).

6. **The audit row makes digest reads visible.** Both MCP reads write a
   fail-closed access-audit row (DD8). The digest's reads appear in the
   agent-access audit.

7. **`SignatureRow` content is unvouched corrections.** The digest
   presents them as "waiting for your signature", never as trusted facts
   (INTENT rule 2 context).

8. **Unsignable routed rows are EXCLUDED (owner ruling ②, extended by
   code review).** Routed corrections whose target is soft-deleted,
   hard-deleted, or superseded-in-effect never appear in
   `signature_list` — so they also never enter the digest's
   `(fact_id, proposal_id)` identity-diff set. When a target goes
   not-live or is superseded, its pending correction silently leaves
   the digest set; the digest needs no `title === ''` heuristic. The
   underlying proposal stays `pending` in `curated_proposals` (visible
   via `ct proposals`) — cleanup, if wanted, is a future lane.

## 6. Out of scope

- Reversal / `retire_older` (stay app-only, DD11).
- Signing / confirm / deny (app-only, D2 at `queue.rs:632-635`).
- The CTI digest skill itself (CTI #124).
- New config keys.
- Schema changes (none needed — both reads sit on existing tables).
- Any brain-content write path on the new surfaces (no `--yes`; the
  access-audit row per DD8 is the only write).

## 7. Verification

### 7.1 Gate recipes

Before any cargo command, export
`CARGO_TARGET_DIR=<absolute repo root>/.cargo-shared-target`. Confirm
at least 30 GB free with `df -h "$(dirname "$CARGO_TARGET_DIR")"`.

1. **Clippy (src-tauri):**
   `cargo clippy --all-targets --features test-utils,mcp-server -- -D warnings`
   (from `src-tauri/`). The `mcp-server` feature is REQUIRED here:
   `mcp_server.rs` compiles only under it (`lib.rs:23-24`), so a
   default clippy pass never lints the new tool registrations.

2. **Clippy (tools):**
   `cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings`
   (`.github/workflows/ci.yml:109`).

3. **Library and integration tests (src-tauri):**
   `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`
   (`.github/workflows/ci.yml:112`).

4. **Tools tests:**
   `cargo test --manifest-path tools/Cargo.toml -- --test-threads=1`
   (`.github/workflows/ci.yml:127`).

5. **Frontend:**
   `npx vitest run`.

6. **Benchmark gate:** DD9 classification — not recall/injection, to be
   confirmed by the owner at PR review. No LongMemEval, abstention or
   paraphrase run.

### 7.2 New test inventory

| Test | Location | What it pins |
|---|---|---|
| Contradictions CLI `--json` shape | `tools/tests/` | 15-field `ReportRow` output matches the app command |
| Signatures CLI `--json` shape | `tools/tests/` | `SignatureRow` output matches the app command |
| DD9-empty (CLI) | `tools/tests/` | `confirmations.enabled=false` → `[]` |
| Lone-cursor refusal (CLI) | `tools/tests/` | `--before-ms` without `--before-id` refused |
| MCP dispatch (contradictions) | `tool_dispatch.rs` tests | Dispatcher runs on readonly conn, writes only via audit log |
| MCP dispatch (signatures) | `tool_dispatch.rs` tests | Dispatcher propagates `signature_list` failure |
| Routed-exclusion: `deleted_at` set | `db/queue.rs` tests | Row EXCLUDED (RED-first) |
| Routed-exclusion: hard-deleted target | `db/queue.rs` tests | Row EXCLUDED, list does NOT error (RED-first) |
| Routed-exclusion: forgotten target | `db/queue.rs` tests | Row listed WITH title (regression pin) |
| Routed-exclusion: live target | `db/queue.rs` tests | Row listed with title (regression pin) |
| Limit validation (CLI) | `tools/tests/` | `limit=0` refused (DD6) |
| Limit validation (MCP) | `tool_dispatch.rs` tests | `limit=0` refused (DD6) |
| Cursor-existence (CLI) | `tools/tests/` | `before_id` matching no row, or mismatched `created_at`, refused (report-side library function, §4.3 item 5) |
| Cursor-existence (MCP) | `tool_dispatch.rs` tests | Same refusal, same error shape (report-side library function, §4.3 item 5) |
| Old-schema: report refusal CLI+MCP | `tools/tests/` + `tool_dispatch.rs` tests | Probe error shape, same both surfaces |
| Old-schema: signatures auto success | `tools/tests/` + `tool_dispatch.rs` tests | No probe in auto mode |
| Old-schema: signatures flag refusal | `tools/tests/` + `tool_dispatch.rs` tests | Probe fires in flag mode |
| DD9×old-brain | `tools/tests/` + `tool_dispatch.rs` tests | Confirmations off → `[]`, not upgrade refusal |
| Registry exact-name pin | `mcp_integration.rs:551-572` | 19 sorted names |
| Access-audit pin | `tool_dispatch.rs` tests | Successful read: exactly one audit row; refusal/error: zero rows |

## Open questions

None remaining — all were resolved by the owner's 2026-12-05 rulings
(PR #443 review): the listing amendment, the benchmark-gates
classification, the rule-8 scoping classification, and the not-live
routed-row exclusion are CONFIRMED; forgotten routed targets keep their
titles. The naming choices followed §3's bounds.

## Revision history

- **Rev 16 (2026-12-05, T4 delta r3 folds — ladder CONVERGED):** Fable delta cycle 3 (final, $1.35, APPROVE WITH MINORS — 0 blockers/0 majors, 7 minors incl. 2 nits) folded: (m1) `mcp_error_hint` FOLDS matched arm guidance into a structured object's `hint` value instead of dropping it — the passthrough keeps the lock-contention guidance on MCP and the object parseable; (m2) the structured-object contract pinned in `hint_tests` (object folds guidance; context-wrapped free text still appends); (m3) negative `--before-ms` pinned in the CLI battery (reaches the cursor check, not clap exit 2); (m4) the missed "read ONCE" doc on `signature_list_with_config` softened; (m5) wire-test doc/assertions match the enrichment behaviour (byte-identical pinned for no-arm cases); (m6) pointer comment on the clamp pin's location; (m7) §4.3 item 4 and DD6 now carry the normative behaviour in the spec body. T4 cycle cap (3/3) reached — ladder converged.
- **Rev 15 (2026-12-05, T4 delta r2 folds):** Fable delta cycle 2 ($1.42, REQUEST CHANGES — 0 blockers, 1 major, 5 minors) folded: (M1) `mcp_error_hint` passes a structured error object through byte-identical — appending a hint to `{"error":…}` corrupts it mid-string, and the locked-DB arm matched exactly that case; the wire test now covers the locked-DB failure (the likeliest real failure) and asserts no `\n\nHint:` is appended; (m1) `contradiction::report` clamps `limit` to `[0,1000]` — `ReportFilter` is shared with the app's timeline command which never validates, and SQLite reads a negative LIMIT as unbounded; RED-first test at the report level; (m2) `read_error`'s doc narrowed to failures of the read itself (dispatcher-infrastructure errors stay free text); (m3) `--since-ms`/`--before-ms` gained `allow_negative_numbers` — same CLI/MCP parity as `--limit`; (m4) the "read ONCE" wording softened to "resolve at ONE call site" (the gate and config stores each get their own read); (m5) the stale Status line updated to rev 15.
- **Rev 14 (2026-12-05, T4 r1 folds):** Fable cycle 1 (full, $2.68, APPROVE WITH MINORS, 0 blockers/0 majors) folded: (m1) the gate+config reads now live in ONE resolver (`signature_inputs`, `Option<ContradictionConfig>`; None = DD9 off) shared by the app wrapper and the agent front door; (m3) `limit` parses as `i64` on BOTH surfaces (CLI clap arg, MCP params struct, `ReportFilter`) so a negative value reaches the shared DD6 validation and returns the JSON error object instead of a clap/serde parse refusal — pinned at all three layers (shared validator, MCP dispatch, CLI `--limit -1`); (m4) MCP read failures now carry the same `{"error":"read_failed",…}` object the CLI prints, and the refusal wire shape is pinned through `mcp_error_hint` (fails loudly if a hint ever starts matching a refusal); (m5) stale "six curated names alongside the eight existing ones" comment corrected to 19; (m6) front-door test added for the probe-PASSES arm (flag mode on a migrated brain); (m2) the superseded-in-effect exclusion is now named in the #346 errata and §4.4 (seven fixtures listed; DD3 already carried the class); the owner ack Fable required before merge was RECORDED 2026-12-05, verbatim in DD3 ("keep the exclusion — same invariant as Gate ②, only signable targets listed, matching the fact branch"). Gate receipts: clippy all-targets clean; src-tauri + tools suites green (counts in the fold commit).
- **Rev 13 (2026-12-05, bot-review folds):** folded the PR #443 CodeRabbit round on the implemented head (`20ca14f1`): (1) §4.3 item 6's single-read rule is now enforced IN CODE — `signature_list` split into a config-taking core (`signature_list_with_config`, no config reads) plus the gate+config wrapper; `run_signatures_read` reads the gate and config ONCE and the SAME snapshot drives probe decision and list, closing the config-rewrite race that could pair a skipped probe with a flag-mode `contradiction_log` query (pinned by `signature_list_with_config_honors_the_callers_snapshot`); the routed branch's supersession probe also switched to the shape-only form (`temporal_columns_shape_only`, the forgotten-arm builder's doctrine — a corrupt scheme meta value must not fail a gate read). (2) The `digest_read_tests` module runs under a scoped env (`with_digest_brain` clears `CURATED_BRAIN_CONFIG`/`CURATED_BRAIN_DB` — an inherited value overrides the temp brain's config.json via `brain_paths_for`). (3) The investigation doc carries dated supersession banners over the pre-ruling blank-title design (§2 audit row, §5 items 2–3, §6 sign-path question). (4) The #407 read-surface spec gains §13: the dated owner-ruled exception recording ruling ③ (forgotten routed targets keep titles) against its "no surface may show a forgotten fact" rule.
- **Rev 12 (2026-12-05, closeout):** implementation complete (T1–T8, all gates green — see the plan/LEDGER receipts, deleted at closeout per AGENTS.md). Owner rulings ①–⑥ recorded in the header and folded: DD3/DD10 now implement the not-live + superseded-in-effect EXCLUSION (owner ruling ② extended by code review, owner-flagged at the merge ask); DD9 and the rule-8 classification are owner-confirmed. Code ladder: T1.5 haiku r1 + sonnet r2 + Opus r1 (B1 parenthesization blocker caught and fixed) + Opus delta r2 (no blockers/majors). Known accepted deviations, recorded in the PR body and LEDGER receipts (deleted here; preserved in git history and the lane session record): MCP refusal ErrorData code is `internal_error` per the 17-tool sibling precedent (follow-up issue filed); CLI refusal text goes to stdout per the plan's output contract (areas-check uses stderr); `e.title` reads rely on the not-live exclusion (comment at `queue.rs` marks the coupling).

## Errata

- 2026-12-05 (#440): W6.2 item 5 amended — the LISTING half is superseded by the owner's #440 ruling (agent surfaces may list the pending-signature queue read-only); the SIGNING half is unchanged (signing stays app-only, INTENT rule 2/DD11). Additionally, "Your corrections" / `signature_list` no longer lists routed corrections whose target is not live (archived/healed) or superseded-in-effect — such corrections are permanently unsignable (owner ruling ②, extended by code review); the underlying proposals remain `pending` in `curated_proposals`.

- **Rev 11 (2026-12-05):** folded the owner's six rulings (PR #443 review, 2026-12-05). ① Amendment approved as specified. ② DD3/DD10/§4.4 redesigned: not-live routed targets are EXCLUDED from `signature_list` (join filter `e.id IS NOT NULL AND e.deleted_at IS NULL`), not blank-titled — the underlying proposal stays `pending`; four fixtures (soft-deleted excluded RED, hard-deleted excluded + no error RED, forgotten kept-with-title pin, live pin); the COALESCE/CASE NULL-trap machinery is gone (excluded rows never render); §4.11 QueueMode placeholder work item REMOVED (moot); §4.9 errata records the app-visible "Your corrections" change; §5 item 8 rewritten (excluded rows leave the digest identity set). ③ Forgotten routed targets keep titles. ④ DD9 classification CONFIRMED. ⑤ Rule-8 scoping classification CONFIRMED. ⑥ Both surfaces approved. Kurt's plan pins added to plan.md: `curated_queue_list` lives only in the full server (verified in-tree); CLI non-`--json` vs `--json` stdout contract pinned against `wisdom_areas_check_cmd`.

- **Rev 10 (2026-12-05):** folded the Tier-3 Opus convergence check ($0.42, session 64e67ac9 — verdict APPROVE WITH NITS; SPEC LADDER CONVERGED). Nit set: (1) §4.7 and both §7.2 cursor-existence rows still cited "DD4" (the signatures probe order — following them would re-create the M1 bug); repointed to the report-side library function (§4.3 item 5). (2) §4.2 item 3 split per tool (contradictions → report-side function; signatures → signatures-side function) — the old wording would have forced `curated_signature_list` through the report path. (3) §4.1 item 7 routes through §4.3 item 5 (and keeps the DD4 signatures-side sentence). (4) "DD2" dropped from the report-side function cites (DD2 defines the probe only; §4.3 item 5 is the operative reference).

- **Rev 9 (2026-12-05):** folded the spec Fable delta r3 ($1.35, session d5c68d5f). M1 — the cursor-existence check was placed in the WRONG function (the signatures one); it belongs to a report-side library function: §4.3 item 5 now defines it (placed next to `report`; pure validation → probe → cursor-existence → `report`, typed refusal, called by both shells), §4.3 item 6 restored to gate → mode → probe → list with an explicit "signatures take no cursor" note, §4.1 item 7 and §4.2 item 3 route through it, and the DD6/§4.7/§5-item-4/§7.2 cites repointed. The check itself confirmed sound (`report`'s tie-break is `c.rowid < (SELECT rowid FROM contradiction_log WHERE id = ?4)`, so the `id = ? AND created_at = ?` lookup closes both hazards; nothing deletes from `contradiction_log`, so a cursor cannot be invalidated between pages). N1 — §4.11 swept to "(not-live targets, DD3)". Fable phase at its 3-cycle cap after this rev; convergence confirmed next via a Tier-3 Opus delta per the convergence rules.

- **Rev 8 (2026-12-05):** folded the spec Fable delta r2 ($1.35, session eabd6c90) — which caught that rev 7's M2 fix was only HALF-applied (DD3's SQL was updated but the heading, first paragraph, closing paragraph, §4.4, DD10 and the open question still carried the old "soft-deleted only" wording, leaving "unsignable" defined two ways). Full consistency sweep in this rev: DD3 heading/first paragraph/closing paragraph all say not-live; §4.4 carries the SAME guard SQL as DD3 (`e.id IS NOT NULL AND e.deleted_at IS NULL`); DD10, the open question, and §4.11 scoped to not-live; the drop/flag alternative's predicate (`e.id IS NULL OR e.deleted_at IS NOT NULL`) now stated in the open question; "five states" → four. F2 — §4.4 rationale corrected (on base a forgotten target serves its TITLE; only hard-deleted serves ''). F3 — §4.2 acceptance criterion aligned with the audit rule (one row per successful call, none on refusal). F4 — the before_id-existence check MOVED out of DD6's pure validation into the DD4 library function (after the probe, needs a connection), with the `id = ? AND created_at = ?` lookup (a mismatched-millisecond cursor is refused too), and refusal tests added on both surfaces (§4.7, §7.2).

**Review record (INTENT "How changes are made" step 3):** the Tier-2
GLM/GLM-5.3 rung of this spec's review ladder is replaced, per the
owner ruling of 2026-11-27 recorded in INTENT, by Claude reviews: the
T1.5 depth ladder (haiku r1/r3/r4, sonnet r2) plus the Opus doc review;
Fable provides the design/code gate. Each rung's verdict and
disposition live in this history and in
`~/.local/state/fable-review/ledger.jsonl`, summarized in the PR body.

- **Rev 7 (2026-12-05):** folded the spec Fable gate r1 ($2.86, session
  c92780e8). M1 — §4.10 README cites corrected: `:152` count 16 → 19;
  `:155` is the stale full-server tool list (gains the tools); `:157`
  (read-only dev server, 7 tools) is CORRECT and unchanged — the dev
  server does NOT get the new tools (no RW connection for DD8's audit
  write). M2 — "unsignable" redefined as NOT LIVE (soft-deleted OR
  hard-deleted: both take the same sign-refusal bail); guard SQL is now
  `CASE WHEN e.id IS NOT NULL AND e.deleted_at IS NULL`; the drop/flag
  alternative's predicate stated. m1 — §4.4 rationale corrected (on
  base, forgotten targets serve their TITLE, not ''). m2 — DD6 and §5
  also refuse a nonexistent `before_id`; §5 gains the per-machine
  cursor note. m3 — ONE shared validation is the single authority; NO
  clap `requires` (exit 2 + stderr would break `--json` consumers);
  §4.7 pins exit 1 + JSON shape. m4 — DD4: ONE public library function
  (gate → mode → probe → list, typed refusal) next to `signature_list`;
  both shells call only that. m5 — audit-row rule pinned: one row per
  successful call, zero on refusal/error. m6 — INTENT rule 8
  classification added beside DD9 (owner confirms). m7 — §7.1 clippy
  recipe gains the `mcp-server` feature (required to lint the new
  registrations). m8 — comment cite settled at `queue.rs:509-510`.
  m9 — §5 gains the `can_reverse`/`can_retire_older` app-only-affordance
  note, and the INTENT step-3 review record above.

- **Rev 6 (2026-12-05):** folded the spec Opus doc review r1 ($0.75, session 92fcee8f). M1 — §5 item 7 (the CTI consumer contract) still carried the pre-narrowing 'soft-deleted or forgotten → blank titles' wording; rewritten per the reviewer's fix: only soft-deleted/hard-deleted blank, forgotten keeps titles, and the digest must not assume 'blank ⇔ archived/forgotten' nor rely on blanks to keep forgotten content out. m1 — §4.4 labels fixed: only fixture 1 is RED-first; fixtures 2/3 are regression pins expected green on base. m2 — DD3 gains a terminology note resolving the INTENT rule 4 clash (INTENT's 'forgotten state' = deleted_at; this spec's 'forgotten' = the events arm). m3 — §4.11 corrected: the visible button text is fixed 'Sign', the accessibility issue is the empty `<h3>` + 'Sign'-only aria-label; placeholder applies to both, vitest asserts the aria-label, and button-disable on unsignable rows rides the DD10 owner decision. m4 — cites standardized (`queue.rs:508-510`; `tool_dispatch.rs:1628-1642`). m5 — §4.4 NULL-trap wording marked as regression-risk prevention, not a current bug.

- **Rev 5 (2026-12-05):** folded the T1.5 depth-ladder r4 (haiku-medium, $0.014). Finding 1 — the forgotten-title divergence between the two surfaces is reframed from "accepted consequence" to an explicit OPEN-FOR-OWNER decision with three options (keep titles — recommended; blank on agent surfaces only — costs a function split; exclude forgotten routed rows — hides pending work), noting `report` blanks while DD3 keeps and why the purposes differ (incident record vs person-action list). Finding 2 — §7.2 gains the hard-deleted NULL-trap fixture row and the forgotten row now pins title-KEPT. Finding 3 — §4.7 + §7.2 gain the `limit=0` refusal tests on both surfaces. Finding 4 — the QueueMode placeholder moves to its own work item (§4.11) with a §7.2 vitest row.

- **Rev 4 (2026-12-05):** folded the T1.5 depth-ladder r3 (haiku-medium, $0.019). MAJOR-1 — DD3 narrowed: the guard blanks ONLY soft-deleted targets (`COALESCE(CASE WHEN e.deleted_at IS NULL THEN e.title END, '')`); forgotten routed targets KEEP their titles (they are signable — blanking would regress the app's existing sign UX); the no-forgotten-arm form also simplifies the NULL trap away; fixture 2 now pins title-KEPT. The accepted consequence (forgotten routed titles reach agents via the pull-based action list, never recall) is surfaced to the owner. MAJOR-2 — §2 reworded: the errata + comment amendments land in this PR's IMPLEMENTATION commits (the PR is a draft; sequencing made explicit). MINOR-3 — already recorded in rev 2 (folder shape per lane SOP). MINOR-4 — cites reconciled (`queue.rs:508-510` comment; flag branch `546-557`) and the placeholder renamed to `(title unavailable)` (correct for both blanking causes).

- **Rev 3 (2026-12-05):** folded the T1.5 depth-ladder r2 (sonnet-high/depth-xhigh, $0.68, PR #443 scope). MAJOR-1 — DD10 corrected: fact rows DROP OUT of `signature_list` (`queue_rows_inner` filters `deleted_at IS NULL` + lifecycle + forgotten arms, `queue.rs:316-328`), they are never blank-titled; the open question is scoped to soft-deleted ROUTED targets, and forgotten routed targets are separately noted as SIGNABLE (the commit path has no forgotten filter). MAJOR-2 — the guard SQL is now `COALESCE(CASE … END, '')` with the NULL-trap explained (all-NULL LEFT-JOIN row makes an unwrapped CASE return NULL and fail the whole list via the plain-`String` title) and a THIRD fixture (hard-deleted target) added. MAJOR-3 — investigation §2/§7.3 and DD2 corrected: the shipped full MCP server (app binary `--mcp`) runs BEST-EFFORT `migrate_brain_for_mcp` at startup (`mcp_server.rs:381-383`) — the earlier "no migration on open" evidence cited the read-only DEV server; the MCP refusal is reachable only on migration failure, the probe is a dispatcher-level fallback, and the unconditional "cannot diverge" claims are narrowed to where the refusal actually fires. MINOR-4 — new frontend work item: blank-title placeholder in QueueMode + vitest. MINOR-5 — README MCP tool tables (`README.md:152/:157`, both stale at 16) and the `mcp_integration.rs:457` "all 16 tools" comment added to the docs/test work items.

- **Rev 2 (2026-12-05):** folded the spec T1.5 depth-ladder r1 ($0.014, haiku-medium, PR #443 scope). MAJOR-1 — DD10 reframed from "RESOLVED-BY-SPEC" to an explicit OWNER DECISION with a recommendation; the routed-branch apply-path liveness gap closed with fresh in-tree cites (`commit.rs:2054,2096` — both branches verifiably refuse soft-deleted targets). MAJOR-2 — §2 now quotes the owner ruling verbatim with the issue link, states INTENT.md is unchanged, and explains why the listing amendment is not an INTENT rule-2 violation. MINOR — zero-limit loop hazard: DD6 rejects `limit` < 1; §5 paging stop condition restated as "zero rows or fewer rows than the effective limit". MINOR (scaffolding) — plan.md/LEDGER.md arrive with the implementation commits per the lane SOP; investigation.md rides the branch pre-authoring by design (lane-gate SOP), not an accident to clean up. MINOR (cite drift) — deferred to the implementation closeout re-cite. MINOR (out-of-repo ruling unverifiable by the reviewer) — resolved by the §2 verbatim quote; the reviewer's `gh` access was blocked.
- **Rev 1 (2026-12-05):** initial spec, authored by Opus. Converges the
  investigation's 6-cycle review ladder (Opus r1–r2, Fable r1–r3).
  Resolves investigation §6 (sign path vs soft-deleted target) as DD10.

# Spec — Issues #474 + #487: honest ledger state for typed ingest refusals + shared entry-row outbox payload builder

**Date:** 2026-12-10
**Status:** Implemented — merged as PR #490 (merge commit `7aae4f5`, 2026-12-11 16:54 UTC; merge-commit method). Issues #474 + #487 auto-closed on merge; #451 stays OPEN via its `Related` ref (D2 follow-through on expo-llm-wiki#535). Previously Reviewed (owner sign-off 2026-12-10, msg 1580590064440836228); owner merge ruling msg 1580973302376177818.
**Branch:** lane/474-487-ledger-payload (worktree `/mnt/kv-work/ct-worktrees/474-487-ledger-payload`)
**Priority:** P2 — ledger honesty (known-gap close-out) + payload-builder dedup (#451 follow-through). No production ingest, recall or injection behavior changes beyond the refusal ledger write.
**Cite base:** every `file:line` below was read on disk / via `git show origin/main` at base `bde3618c` (2026-12-10). `wisdom_deposit.rs` means `src-tauri/src/wisdom_deposit.rs`, `connection.rs` means `src-tauri/src/db/connection.rs`, `pipeline/mod.rs` means `src-tauri/src/pipeline/mod.rs`.

**Lane framing:** this is the **`#451+` burn-down bundle** (owner ruling 2026-12-10, msg 1580588140660392020): one net-negative PR closing `#474` and `#487` (`Closes #474, closes #487.`). Issue #451 stays OPEN on its external gate (engine lane `expo-llm-wiki#535`, 14-day npm maturity). Issues #488 and #324 are explicitly parked (owner ruling, same message).

## Terms

- **Kick ledger** — the `deposit_kick_state` table: one row per deposit path, `state` CHECKed to `('pending','chunked','ingested','failed','no_ingest_host','queued_watcher','skipped')` (connection.rs:827-828 fresh-brain DDL; the PR E widening rebuild at connection.rs:1749-1787 added `'skipped'`).
- **Typed ingest refusal** — the unit-struct error `crate::pipeline::IngestRefused` (pipeline/mod.rs:812). Its `Display` is the true refusal reason: *"ingest refused: forced pure rechunk would orphan evidence hashes (chunker drift; bootstrap via `ct reindex verify-scratch`)"* (pipeline/mod.rs:814-821). Raised by `ingest_document_virtual` when the §8(c) funnel would force a pure rechunk.
- **D5.3 guard** — `set_kick_state_if_non_terminal` (wisdom_deposit.rs:339-360): INSERT-or-conditional-UPDATE that never replaces a terminal state (`ingested`, `skipped`, `failed`).
- **Ruling A arm / ruling B arm** — the two arms of `host_unavailable_exit` (wisdom_deposit.rs:379-391): host-unavailable → rewrite `no_ingest_host` (NULL error) through the D5.3 guard; typed refusal → NO rewrite (row stays as the ingest leg left it).

## 1. Problem

### 1.1 #474 — a typed ingest refusal parks a dishonest ledger row

In the kick path (wisdom_deposit.rs:1123-1145), `ingest_document_virtual`'s `IngestRefused` is downcast to a boolean flag **before** `map_err`, i.e. treated as success; the ingest leg then writes `chunked` with a NULL error (`set_kick_state_if_non_terminal(&conn, &rel_path, "chunked", None)` at :1143). At the host gate, ruling B leaves the row untouched (wisdom_deposit.rs:379-391, comment "known gap tracked by #474"). Result: the ledger records *parked/chunked with no error and no reason* — the true refusal text ("forced pure rechunk would orphan evidence hashes…") is discarded, and the row does not map to any honest terminal state.

Owner ruling on record: **OQ-4 part 2 = B** (2026-12-09) — the refusal must land in an honest ledger state and keep the true error text; never a `chunked` row with NULL error. This spec owns the fix.

### 1.2 #487 — the entries outbox payload SELECT is duplicated across two writers

`kind_retag.rs` `push_entry_updates` (:286-335 region) and `tier_switch_clear.rs` `push_entry_updates` (:181) each carry a ~60-line copy of the same 26-column `llm_wiki_entries` SELECT + positional `wiki_fact_outbox_payload` call. When an entries column is added, a missed column silently drops it from one writer's payloads. Both call sites are covered by payload-parity unit tests (drift fails loudly), but the structural duplication is the #451 follow-through debt (filed from the T3 review of PR #485).

## 2. Design

### 2.1 #474 — refusal lands `failed` + true refusal text (owner design pin, NO migration)

**Owner pin (2026-12-10, msg 1580588140660392020):** prefer reusing the existing terminal **`failed`** carrying the true refusal error text, with bounded (effectively zero) retry — **not** a new `V36` CHECK-rebuild migration in connection.rs. Rationale: PR E (`#477`) already shipped the `V35` `'skipped'` widening on main, kanban 1's PR #489 may touch schema versioning next, and a new state buys nothing that `failed` + text doesn't already express. No invariant forbids it: `failed` is terminal under the D5.3 guard (OQ-4 part 2 interaction guards: outcome writes never clobber terminal states), and the retry cadence is bounded by construction — nothing re-kicks automatically: deposits are append-only (an existing path is refused as `deposit_exists`, wisdom_deposit.rs:1570-1571) and a `pending` reset only happens through the app-side `register_app_kick` plain write at capture time (a fresh capture writes a NEW file — no caller re-kicks an existing deposit path, wisdom_deposit.rs:761-762), so the refusal fires at most once per capture — no tight retry loop).

Changes, all inside `wisdom_deposit.rs`:

1. `host_unavailable_exit` (wisdom_deposit.rs:379-391): the ruling B arm (typed refusal) writes `failed` + the refusal text through the D5.3 guard instead of leaving the `chunked`/NULL row. Signature: replace `ingest_refused: bool` with `ingest_refusal: Option<&str>` (the refusal reason). `None` keeps ruling A exactly as shipped; `Some(reason)` → `set_kick_state_if_non_terminal(conn, rel_path, "failed", Some(reason))`.
2. The downcast site (wisdom_deposit.rs:1127-1136): the `or_else` arm captures the true text — `format!("{e:#}")` of the original error (the chain renders the `IngestRefused` Display verbatim) — and threads it to `host_unavailable_exit` as `Some(reason)`. The existing belt-and-suspenders comment block (:1119-1124) is rewritten: the refusal text is captured into `ingest_refusal` and threaded to the host gate, which lands the honest terminal `failed` **at the host-unavailable exit**; the row itself passes through the guarded `chunked` intermediate write first (see item 3). On the usable-host path the refusal text is not consumed today — the latent pre-existing gap adjudicated OUT-OF-SCOPE (LEDGER, T1.5 rung 1 F1).
3. **The `chunked` write at :1153 runs on every path, including the refusal path**: the downcast converts the refusal to `Ok(Some(reason))` before it, so execution falls through to the (D5.3-guarded) intermediate write and then the host gate. Order: ingest leg → guarded `chunked` intermediate write → host gate → at the host-unavailable exit the refusal rewrites the row to `failed` (legal over the non-terminal `chunked`).
4. No schema change, no migration, no `connection.rs` edit. The CHECK list is untouched.

Consumer sweep (T4): confirm every reader of `deposit_kick_state.state` treats `failed` uniformly (status surface, kick outcome reporting, census queries) — the refusal text rides the existing `error` column, so no consumer needs a new arm.

### 2.2 #487 — one shared payload builder, two thin call sites

New helper in a small new module `src-tauri/src/db/entry_outbox_payload.rs`:

```rust
pub(crate) fn entry_row_outbox_payload(
    r: &rusqlite::Row<'_>,
    tags: &[String],
    temporal: &crate::db::commit::FactTemporal,
) -> Result<serde_json::Value>
```

- `tags` is passed in **pre-parsed** (the helper does not parse the tags JSON): the two writers deliberately diverge on malformed tags — `kind_retag` defaults to empty (`unwrap_or_default`, id-capped batch), `tier_switch_clear` fails the transaction (tier-wide sweep). Preserving that divergence byte-for-byte is why parsing stays at the call sites.

- Re-derives `OkfV03Cols::from_row(r, 22)` inside the helper.
- Reads `okf_type` **from the row** — invariant pinned: **payload `okf_type` == the row's column** for both writers (kind_retag updates the column first and re-reads it, kind_retag.rs:306-309; tier_switch_clear NULLs the column first, so the payload carries the explicit null). This is a deliberate simplification of the issue's suggested `okf_type_override: Option<&str>` parameter: both call sites already guarantee column-payload parity by write order, so an override parameter would add a second way to be wrong. Recorded in LEDGER as a spec-level deviation from the issue sketch (same invariant, smaller surface).
- The 26-column SELECT string also moves into the helper module (`pub(crate) const ENTRY_PAYLOAD_COLS_SQL` or a `prepare_entry_payload_query` helper) so the column list exists exactly once; each writer keeps its own `WHERE` clause and `FactTemporal::load_many`.
- `kind_retag.rs` and `tier_switch_clear.rs` shrink to: SELECT with the shared column list → `FactTemporal::load_many` → parse tags per their own policy → loop calling `entry_row_outbox_payload(&r, &tags, temporals.get(&id).ok_or(rusqlite::Error::QueryReturnedNoRows)?)` → push (both writers resolve each temporal the same way — `get` returns `Option<&FactTemporal>`, and the `ok_or` unwraps it before the call).
- **Boundary:** the helper imports `wiki_fact_outbox_payload`, `FactTemporal`, `OkfV03Cols` from `commit.rs` **read-only** (owner-confirmed). Zero edits to `commit.rs`, `areas_rename.rs`, `okf_ddl.rs`, `proposals_api.rs`, `tools/src/harvest.rs`.

## 3. Tests (RED first)

1. **#474 refusal → `failed` + text (helper-level seam, sanctioned deviation):** the sole `IngestRefused` raise site is force-gated (`pipeline/mod.rs:1041`) and the kick passes `force=false` (T0 evidence), so no end-to-end kick seam can trigger a refusal; the ruling-B branch is pinned through the extracted `host_unavailable_exit` helper instead (same seam the implementation exercises), and the downcast → `format!("{e:#}")` → `ingest_refusal.as_deref()` threading is pinned by a source-level pin test (`ledger474_refusal_downcast_threads_to_exit`, the same pattern the MCP-description pin uses — its `include_str!` slice is truncated before the tests module, so the assertions run against production code only and a production exit call passing `None` fails the check). Seed the row `chunked`/NULL, call the exit with the refusal text, and assert the `deposit_kick_state` row is `state='failed'`, `error` carries the true refusal text ("would orphan evidence hashes"), and no `chunked`-with-NULL row remains. The deviation is recorded in the test doc comment + LEDGER (T1.5 rung 1 F2).
2. **#474 terminal guard:** with a pre-existing terminal row (`ingested`), a refused kick must NOT clobber it (D5.3 guard asserted).
3. **#474 ruling A unchanged:** host-unavailable (non-refusal) still writes `no_ingest_host` NULL — regression guard.
4. **#474 bounded retry:** a deliberate plain-write reset to `pending` (the `register_app_kick` seam — capture-time, on a newly captured file) re-lands `failed` with the text; no state loop (nothing re-kicks automatically — deposits are append-only, and no caller re-kicks an existing deposit path).
5. **#487 payload parity:** existing payload-parity tests for both writers must stay green untouched (they are the drift alarm); add one helper-level unit test pinning `payload.okf_type == row.okf_type` for a non-NULL and a NULL row.
6. Full gates: `cargo fmt --all -- --check`, clippy src-tauri + tools `-D warnings`, all-targets suite, frontend suite (714 baseline at spec time; each post-fold gate run's counts live in the ledger's T5 entries) — proportional to a two-module change, per the plan's T5.

## 4. Guardrails (owner-ruled, 2026-12-10)

- Zero edits to `commit.rs`, `areas_rename.rs`, `okf_ddl.rs`, `proposals_api.rs`, `tools/src/harvest.rs`; read-only imports from `commit.rs` allowed.
- Zero new GitHub issues in `curated-thoughts` — non-blocking discoveries go in `LEDGER.md` (or `docs/ROADMAP.md`).
- Scratch brains only; `~/.brain/brain.db` (dogfood 3.33.1/V33) off-limits.
- `heavy-build.owner` claim/release around every cargo run, coordinated with CT kanban 1 (PR #489 lane is active on the same host).
- PR opens `--draft` (branch `lane/474-487-ledger-payload`); `gh pr ready` and `--merge` held for owner word.
- `/mnt/kv-work` free space checked before each heavy step (> 30 GB floor).

## 5. Errata

- **E1 — F1 usable-host refusal gap (owner ruling 2026-12-11, msg
  1580973302376177818):** the typed ingest refusal is honored only on the
  no-host exit; on the usable-generation-host path `ingest_refusal` is
  dropped, so a refused document can still end `ingested`. Ruled OUT OF
  SCOPE for this PR (latent, unreachable today — the kick passes
  `force=false`, so the ingest funnel never refuses); documented in code
  at the wisdom_deposit.rs downcast site and in `docs/ROADMAP.md`
  ("Outside the steps"). No tracking issue (owner burn-down freeze);
  surface if that path ever opens.
- **E2 — helper-level test seam (owner ruling 2026-12-11, same msg):** the
  §3 pins ride the sanctioned helper seam (`ledger474_*` tests) rather
  than an end-to-end kick-path test, because the refusal arm is not
  reachable through kick end-to-end today. Approved by the owner.

review: T1 review cycle 1 | rung T3 Opus | model claude-opus-5-5 | cost $0.76 | verdict REQUEST CHANGES
findings 1-5 folded this commit; finding 6 deferred to T2
archive of /tmp/lane5-t1-review-r1-result.md follows

VERDICT: REQUEST CHANGES

One finding blocks approval. The `valid_to` refusal is a hand-copied version of the shared recall condition, and spec C3 says that condition is bound and "never copies". Everything else holds. Q7's forgotten rule is applied with no carve-outs and is covered by both pure and DB tests. C5 refuses a foreign kind for both set and clear. Target validation and the 50-id cap both run before the first database read. Q8 is untouched: the diff only adds `wisdom_kind.rs` and one export line in `lib.rs`, and `fact_update` is not touched. Scope is clean: no CLI verb, no transaction, no outbox or audit writes, no frontend.

## Findings

**1. MAJOR: the `valid_to` arm is copied, which spec C3 forbids**
- **Where:** `src-tauri/src/wisdom_kind.rs:167`
- **Rule broken:** spec §Eligibility rule C3: "binds the superseded arm and the `valid_to` arm from the shared arm text … and never copies it." Plan T1 says "liveness terms as the spec defines".
- **Problem:** this is controller item 3. Line 167 retypes the `valid_to` condition from `wisdom_match.rs:931-936` inside `NOT(...)`. If someone later edits the shared arm (for example a new `typeof` guard like #413 added for `superseded_at`), retag eligibility and recall would quietly disagree. That is the #378 copy-drift problem `wisdom_match` was built to close. The superseded flag has no such problem because it interpolates `SUPERSEDED_ARM_CLAUSE`.
- **Fix:**
  - In `wisdom_match.rs`, add `pub const VALID_TO_ARM_CLAUSE: &str = "e.valid_to IS NULL OR (typeof(e.valid_to) IN ('integer','real') AND e.valid_to > :now)";`.
  - Have `temporal_arms_sql` push `format!(" AND ({VALID_TO_ARM_CLAUSE})")` and have `wisdom_kind.rs` push `format!(", NOT ({VALID_TO_ARM_CLAUSE})")`.
  - This changes no behaviour, and the existing recall and eligibility tests cover the refactor.
- **On wrapping in `NOT(...)`:** it is safe under SQL's three-valued logic. Both arms always come out true or false, never NULL: each starts with an `IS NULL` test, and the `typeof` guard keeps NULL out of the comparison. I'm noting this only to show the negation is correct; it is not a finding.

**2. MINOR: the forgotten-event subqueries are retyped and pinned only by behaviour**
- **Where:** `src-tauri/src/wisdom_kind.rs:177-180`
- **Rule:** spec C4 ("builds the refusal from the arm's two event subqueries alone … and pins it by test"); Q7.
- **What is right:** the two subqueries are built correctly, and the code does not use `FORGOTTEN_ENTRY_ARM_SQL` or `entry_not_forgotten_arm_for`. The DB test covers forgotten rows with `librarian_inferred` and `user_stated` source types and a forgotten entity root (`:569-593`, `:682-693`).
- **Problem:** the subquery text is still a copy of `wisdom_match.rs:965-968`. If that text changes, nothing here fails.
- **Fix (either):**
  - (a) Move both subqueries into `wisdom_match` constants (say `FORGOTTEN_EVENT_EXISTS` and `LIVE_EVENT_EXISTS`), have `FORGOTTEN_ENTRY_ARM_SQL` use them, and build C4 as `EXISTS(..) AND NOT EXISTS(..)` from the same constants.
  - (b) At minimum, add a test asserting that `FORGOTTEN_ENTRY_ARM_SQL` contains both subquery strings exactly as `wisdom_kind` uses them.
- **Coverage gap:** no test seeds a forgotten event together with a live event. That case must stay eligible, and it is what checks the `NOT EXISTS` half.

**3. MINOR: some columns are not shape-graceful**
- **Where:** `src-tauri/src/wisdom_kind.rs:155` and `:202`
- **Rule:** the standing constraint that arms degrade on older table shapes, following the `temporal_arms_sql` pattern.
- **Problem:**
  - The SELECT always names `e.okf_type` and `e.source_type`. Line 202 then checks `tm.has_okf_type`, but by then `prepare` has already failed on any shape missing that column, so the check is dead code.
  - `RecallArms.has_source_type` exists, which means `source_type` can also be missing on some shapes.
- **Fix:** write `NULL` in place of each missing column when building the SELECT, using `tm.has_okf_type` and a `source_type` probe from the same column snapshot. Add a test on a degraded shape, or document why this verb can never see a pre-V-n shape.

**4. MINOR: stale process comments in shipped code (controller items 1 and 2)**
- **Where:** `src-tauri/src/wisdom_kind.rs:56` and `:5-6`
- **Problem:**
  - Line 56 says `// RED STUBS (deliberately wrong)` but sits above the real `validate_target`. That is now false and will mislead the next reader.
  - The module doc (lines 5-6) says the "file starts as tests-only". That is commit-history narrative, not a description of the module.
- **Fix:**
  - Delete line 56 and replace it with a doc comment on `validate_target` (KIND_VOCAB bound, case-sensitive, applied before any DB read).
  - Delete doc lines 5-6. The RED evidence belongs in LEDGER.

**5. MINOR: one test depends on row order and two "before DB" claims are untested**
- **Where:** `src-tauri/src/wisdom_kind.rs:793`, `:802-803`, `:807-815`
- **Problems:**
  - `db_unchanged_and_clear_classification` checks `out[0]` and `out[1]`. That depends on the order SQLite returns rows for an `IN` query, which is not guaranteed. Look the rows up by id instead, as the other DB tests do.
  - The cap test proves the call fails, but not that the failure happens before any DB read. The code clearly does check first (`:142-148`), so this is a coverage nit.
  - There is no classify-level test that a bad `--kind` is rejected before any DB read (test plan item 1). For example, pass a non-vocab slug and an id list on a connection with no tables, and assert the validation error comes back rather than a SQL error.

**6. NIT: duplicate ids**
- **Where:** `src-tauri/src/wisdom_kind.rs:185-187` and `:213-228`
- **Behaviour:** `[a, a]` produces one classification but counts as two against the cap.
- **Why it matters:** this is harmless here, but T2 or T3 will need a policy (refuse, or dedupe before the cap). Raise it in T2's door.

## Controller items

| Item | Ruling |
|---|---|
| 1, 2 | Upheld as Finding 4 (MINOR). |
| 3 | Upheld as Finding 1 (MAJOR). This is a literal C3 violation, not just a drift risk, and the fix is a small constant extraction. |
| 4 | **Precedence is acceptable. No finding.** |
| 5 | **Acceptable. No finding.** |

**Item 4 detail:**
- Each refusal reason hides only reasons that are also terminal:
  - A deleted, superseded, expired or forgotten row with a foreign kind can't be retagged whatever the kind label says.
  - A forgotten entity root reporting "Forgotten" rather than "Container" fits test plan item 6, which lists it as a forgotten-event case.
- Lifecycle checks first, then structural, then kind is the most useful order for an operator.
- Which ids land in the write set does not depend on the order, because `would_write_ids` passes only `Eligible` rows.
- Recommend recording the order in the spec's Errata, or in T2's report format, so the report labels are a documented contract.

**Item 5 detail:**
- At most 50 indexed primary-key lookups, only for ids missing from entries, all read-only, on a manual operator verb.
- It could be folded into one `SELECT id FROM llm_wiki_tasks WHERE id IN (...)`, but that is optional.

## Confirmed correct

- C1: tasks and absent ids are told apart (`:213-228`).
- C2: soft-deleted rows are refused.
- C3 superseded check uses the shared `SUPERSEDED_ARM_CLAUSE`.
- C6: prefix checks match SQL's case-sensitive `GLOB 'tier_*'`.
- C5 binds both set and clear (`:458-462`).
- No-op retags come back as `Unchanged`, for set and for clear on a NULL row.
- Live `user_stated` and `user_confirmed` rows are eligible and keep their `source_type` (`:720-758`).
- The `:now` literal is inlined through `arms_with_now_literal`, which correctly avoids the clash between the named parameter and the `?N` placeholders.
- `would_write_ids` excludes refused and unchanged rows, which is the guarantee T3 relies on to keep them out of outbox and audit.

Re-review after Findings 1 and 4 are fixed. Findings 2, 3 and 5 should be fixed in the same pass if it's cheap.
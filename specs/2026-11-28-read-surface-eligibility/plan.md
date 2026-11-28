# Implementation plan — read-surface-eligibility (Lane 1, PR #407)

**Authority chain:** spec > plan > briefs. The spec (`spec.md`, rev 2, owner-approved 2026-11-28) binds on every conflict. Owner rulings Q-D1..Q-D7 + Q-G1/G2 are SETTLED (rulings recorded verbatim in PR #407 comment `7244316095`); never re-open them. When neither spec nor ruling answers: STOP and escalate to the controller — never invent.

**Worktree:** `~/code/github/equationalapplications/ct-lane1-read-surface` (branch `lane1-read-surface-eligibility`). Spec rev2 `dffff93a`; status flip `82252b2f`.

**Execution:** TDD, RED-first, one task in flight. Implementer = GLM-5.3-flash delegate children (owner directive 2026-11-28, session-scoped — deviation from the Claude-Code-Sonnet default, ledgered). Per-task independent Opus review (fresh context, deciding seat); whole-branch Opus review before ready-flip. Conventional commits, never force-push, `git push origin HEAD:lane1-read-surface-eligibility` + origin readback.

**Environment (every brief, verbatim):** `CARGO_TARGET_DIR=<abs repo root>/.cargo-shared-target` (absolute), `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; pre-flight `df -h` ≥ 30G; Rust gates strictly SERIAL machine-wide; full chains through `~/.hermes/bin/heavy-build`; disk <30G / ENOSPC / linker Bus error = STOP and report, never delete caches; scratch HOME + scratch brain, never the live brain; no Ollama on this host (owner rule) — bench embeddings go through the external OpenRouter profile.

**Gate recipes (from the repo gate reference — re-verify counts at baseline):**
- Canonical lib: `cargo test --lib` (two result lines; judge delta on `-p curated-thoughts --lib` only).
- Tools suites: `cargo test -p curated-thoughts-tools`.
- Byte-identity gate: `cargo test -p curated-thoughts-tools --test ct_wisdom_match` — must stay green after EVERY task.
- CI lint mirror: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings` (the `mcp-server` derive sweep uses the combined `--features mcp-server,test-utils` form when a touched surface sits behind that derive).
- `cargo check --tests --features test-utils` (plain form fails: test helpers are feature-gated).
- Whole-tree `cargo fmt --check` is RED at baseline (rustfmt drift, controller-verified) — new/edited hunks fmt-clean; never whole-file `cargo fmt`.
- MCP suite needs `--features mcp-server` when touched: `cargo test -p curated-thoughts --features mcp-server --test mcp_integration`.

---

## Task 1 — Shared alias variant of the temporal arms (foundation, no behavior change)

- **Goal:** add `temporal_arms_sql_for_alias(t, alias)` beside `entry_not_forgotten_arm_for_temporal` in `src-tauri/src/wisdom_match.rs` (~`:864` area — re-locate by symbol; plan line numbers are stale anchors).
- **Rules (spec §5.1):** derives its text from `temporal_arms_sql` by rewriting ONLY the `e.` prefix — never a copy of the arm strings. Its own shape guard: temporal arm text starts with ` AND (e.superseded_by` or ` AND (e.valid_to` (the forgotten variant's `starts_with(" AND (e.source_type = ")` check does NOT carry over). Must reject aliases `fe` and `le` like the forgotten variant.
- **RED:** unit tests in the `wisdom_match.rs` test module — (a) alias variant output equals `temporal_arms_sql` output with `e.` rewritten to the target alias on the same `Temporal`; (b) `fe`/`le` rejected; (c) shape guard fires when fed a non-arm string.
- **Gates:** lib + clippy + ct_wisdom_match. Expected delta: new tests only, no production behavior change.

## Task 2 — S7: corrections chain gates forgotten facts (spec §5.6, §6.2)

- **Goal:** `load_item` (`wisdom_match.rs:1960`, filter `:1966`) and `resolve_head` (`:1905`, hop query `:1926-1929`) alias the table as `e` and interpolate `forgotten_entry_arm(temporal)`. `load_item` signature changes `has_okf_type: bool` → `&Temporal` (caller `:1892` already holds one). EVERY hop gated, not only terminal (spec-named choice): a forgotten hop returns no row, the existing `None` branch ends the chain — no new branch.
- **RED tests (§6.1, beside `correction_chain_resolution` `:2795`):** forgotten head → no correction; forgotten mid-chain hop A → B(forgotten) → C(live) pins "no correction"; superseded fact stays hidden when its head is forgotten; live correction still resolves. Plus §6.1 additions: corrections arms keep every existing green test green.
- **Pin updates (§6.2):** `message_mode_output_byte_identical` (`tool_dispatch.rs:2401`) must split — keep byte-identical proof on a brain with NO forgotten correction heads, add a changed-output test on a forgotten head beside it (this IS the owner-ruled Q-D6 fixture proof for S7).
- **Exactly-once:** the existing suite incl. `pipeline/mod.rs:2813` must stay green — name it in the report.
- **Gates:** lib + tools + clippy + `ct_wisdom_match` (byte-identity gate explicitly re-run) + exactly-once suite.

## Task 3 — S5: confirmation queue drops forgotten facts (spec §5.5)

- **Goal:** replace the two `push_str` calls at `db/queue.rs:318-323` (inside `queue_rows_inner`, `:303`) with one call to `temporal_arms_sql(&t)`. The queue keeps its own base (it deliberately omits embedding/scheme arms — preserve the `:304-310` comment intent). Add a comment naming the `le` alias scope fact: the forgotten arm's subquery binds `le` and the queue SELECT aliases `librarian_evidence` as `le` (`:344`); SQLite resolves the inner scope first, result correct.
- **RED (§6.1, fixture at `queue.rs` tests `:1869-1904`):** forgotten fact absent from queue; superseded and expired rows already hidden (exist); a live row stays visible; degraded shape (no events table column) still returns rows.
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 4 — S6: calibration driver matches the core on forgotten shapes (spec §5.5, §6.2)

- **Goal:** `tools/src/bin/calibrate_two_stage.rs` — `eligibility_where` (`:1155`, arms `:1162-1167`) becomes base + `entry_recall_arms(conn).sql`. `TemporalShape` gains `has_forgotten_at` so the pure pin stays database-free; `temporal_shape` (`:1137-1145`) probes BOTH `superseded_by` and `superseded_at` (core does, `wisdom_match.rs:431-432`). Flags must NOT decide the `:now` bind — only `RecallArms::needs_now` may (half-migrated shape + unused `:now` = rusqlite rejection, `wisdom_match.rs:398-400`).
- **RED (§6.1, beside `calibrate_two_stage_harness.rs:375`):** forgotten-shape parity — on a shape with the forgotten column, the driver now excludes forgotten facts (pin test maps each `TemporalShape` combination to the new probe, database-free).
- **Pin updates (§6.2):** `eligibility_where_pins_the_core_fragment_by_literal` (`:375`, literals `:358-372` and `:398-406`) — BOTH literals gain the forgotten arm; plan how each TemporalShape combination maps to the new probe.
- **Correction-head consistency (§5.5):** state in the report whether any existing calibration output must be re-run (expected: no — existing benchmark brains hold no forgotten facts — and say so explicitly).
- **Gates:** tools suites + clippy (tools manifest too) + lib.

## Task 5 — S1a/S1b: `curated_get_wiki_entry` hides superseded/expired + confidence ordering (spec §5.2, §5.7)

- **Goal:** both copies (sidecar `tools/src/queries.rs:671` `wiki_entry_sql`, handler `curated_thoughts_mcp.rs:258`; app `tool_dispatch.rs:738`, arm `:748`, SQL `:759`/`:769`) interpolate the shared arms (sidecar: `entry_recall_arms`; app: `temporal_arms_sql`). SQL bodies stay SEPARATE; their existing difference stays (S1b matches `e.entity_id = ?1 OR e.id = ?1`; S1a matches `entity_id` only).
- **Binding rule (state it in code):** `:now` follows `?1`, so it is parameter 2 — positional binding `[topic, now]`; bind `:now` by index only when `needs_now`. Both copies take a clock-injectable core (model: `rank_wiki_entries_at`).
- **Ordering (Q-G2):** topic query only — `confidence_ordinal` desc, `updated_at` asc, `id` asc. SQL cannot call `confidence_ordinal`: select `e.confidence`, stable-sort in Rust reusing `confidence_ordinal` (`:310`). Entity query keeps `ORDER BY e.updated_at`.
- **RED (§6.1):** per-copy tests — superseded hidden, expired hidden, forgotten hidden (already), live visible; degraded shapes; confidence order `confirmed`/`certain`/`verified` above `inferred` with distinct `updated_at` then `id` tie. Sidecar tests in new `tools/tests/read_surface_eligibility.rs` (reuse `tools/tests/common/mod.rs` `seed_fact`, `with_seeded_brain` — seed through the real migration path).
- **Must-edit (§6.2):** `tools/tests/forgotten_read_gate.rs` — `mcp_bodies` (`:21-28`) binds `[arg]`; after S1a adds `:now` it needs 2 parameters; call at `:48` passes the new `wiki_rows` mode arg (Task 6 lands the mode — coordinate: this file's edits land in whichever task changes the signature first; if Task 5 changes the bind first, edit the body bind here and leave the mode arg for Task 6).
- **Gates:** lib + tools + clippy + ct_wisdom_match.

## Task 6 — S2/S3: `ct wiki list` hides, `ct wiki get` labels (spec §5.3, Q-D2)

- **Goal:** `wiki_rows` (`queries.rs:695`) gains a mode: `Live` (interpolates `entry_recall_arms`; used by `wiki_list_cmd` `:733`) and `History` (interpolates only the forgotten arm; used by `wiki_get_cmd` `:752`).
- **State label (SQL-derived, never Rust-recomputed):** the History query derives a `live` flag from the shared arms, e.g. `e.id IN (SELECT e.id FROM llm_wiki_entries e WHERE 1=1{arms})`. Rows gain additive `state` (`live`|`superseded`|`expired`), `superseded_by`, `valid_to` keys; superseded wins when both apply. Text mode needs no change (`queries.rs:767` prints rows as JSON). If a cell read in Rust is unavoidable: read as `Value` and state the TEXT behavior.
- **Drift guard:** parity test — `state == live` iff the row passes the arms, for every seeded state (superseded, expired, both → `superseded`, live, forgotten never returned).
- **RED (§6.1):** S2 tests through `wiki_rows` (three states hidden, live visible); S3 tests through `wiki_get_cmd` + extend `tools/tests/ct_graph_wiki.rs:139` for the CLI shape; degraded-shape test.
- **Gates:** tools + lib + clippy + ct_wisdom_match.

## Task 7 — S4: wiki graph + search gate temporal arms (spec §5.4, §5.1)

- **Goal:** `wiki_search_in_scheme` (`wiki_graph.rs:366`, SQL `:396-400`) replaces `forgotten_entry_arm` (`:393`) with shared temporal arms; add `wiki_search_in_scheme_at(.., now_ms)` with the existing fn as a thin real-clock wrapper. `TraversalGate` (`:479`) gains temporal arms for `entry_arm` (alias `e`) and `arm_s`/`arm_t` (via the Task 1 alias variant); keeps the no-`Default` rule; resolves once per public traversal entry; entry points (`wiki_traverse_graph`, `wiki_context`) name their clock source; gate resolution sites today `:826`, `:2650` gain `now_ms`. `live_entry_exists` (`:1201`) takes the same arm. Entity-space path stays ungated.
- **Binding (rev 2 B-M3 — NEVER bind `:now` by name in the edge JOIN arms):** in `fetch_outbound_neighbors`/`fetch_inbound_neighbors` (`:676-682`, `:717-723`) the arm sits inside the JOIN before `WHERE .. = ?2`; a named `:now` takes slot 2 and collides. Use explicit `?NNN` placeholders bound by index, or fold `now_ms` into the arm text as a literal integer — one option, every gate consumer. `params![..]` fixed-length sites `:506` (`load_live_entry`) and `:1209` change to match.
- **RED (§6.1, beside `forgotten_gate_closes_graph_bypass_sites` `:1251` and `forgotten_neighbor_edges_are_gated_in_traversal` `:1291`):** superseded neighbor unreachable; expired neighbor unreachable; superseded-neighbor edge-row assertion (rev 2); live neighbor reachable; search hides superseded/expired with live visible.
- **Must-rewrite (§6.2):** `traversal_gate_resolves_both_shapes` (`:2369-2374`) — after this lane "pre-v19 shape" means the forgotten arm is absent, not that the gate is inert.
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 8 — S8a–S8d: chunk search gates factless deposits (spec §5.8, Q-D5)

- **Rule (owner-ruled):** exclude a chunk when its document is in the deposit lane AND has no live librarian evidence. Evidence-join predicate WINS (doc_id join `ps.doc_id = d.id` in a `NOT EXISTS`); the `synth_hash`/`synth_at` watermark option is REJECTED by the Q-D5 default; `SUPERSESSIONS_PREFIX` zero-fact behavior ACCEPTED as recommended (supersession files are instructions, not knowledge).
- **Predicate:** ONE shared SQL fragment interpolated by all four surfaces, no copies (#378 class): deposit-lane discrimination MUST reuse or derive `is_deposit_path` (`vault/safe_path.rs:67-71`) or the `tier_backfill.rs:31-43` two-shape SQL predicate (handles vault-relative key form `wisdom_deposit.rs:332-349`, normalizes `\`). Never a third path-match rule.
- **Surfaces in lockstep (S8d is a verbatim twin of S8c):** `semantic_search` (`search/mod.rs:145`, filter `:158`); `related_chunks` (`:215`, filters `:227` AND `:270`); `RECALL_CHUNKS_SQL_BASE` (`tools/src/queries.rs:76-91`) used by `recall_chunks` (`:364`, `:377`); app twin (`tool_dispatch.rs:374`, used `:714`, `:841`).
- **AST-filter confirmation (spec §2/§7):** confirm the sidecar `curated_recall_context`/`curated_search_code` legs' `RECALL_CHUNKS_AST_FILTER` excludes `.md` chunks; if it does NOT, pull those legs into the gate in this task.
- **RED (§6.1, fixtures `search/mod.rs` tests `:363-370` hand-build tables — that is allowed for S8):** chunked deposit without evidence hidden; deposit with evidence shown; ordinary document shown; markdown deposit without facts hidden, with facts shown (S8c through `recall_chunks`; S8d through tool_dispatch tests); live-fact rows unaffected; the all-facts-archived case behaves per §5.8 honest-cases analysis (state which side it lands on and why).
- **Must-update (§6.2):** `tools/tests/shared_queries.rs` `:56-62` parity — both copies edited in lockstep, parity stays.
- **Gates:** lib + tools + clippy + ct_wisdom_match.

## Task 9 — Q-D7 timing bench: S8 cost check

- **Goal (owner-set bound):** `semantic_search` p95 on a scratch brain with 10,000 facts and many chunks: `< 250 ms` AND `<= 1.5x` the pre-lane baseline measured the same way. Real embeddings, scratch brain, never the live brain. NO Ollama (owner machine rule): build the scratch brain with the external OpenRouter embed profile per the scratch-brain bootstrap procedure (`config.json` written BEFORE first ingest; `HOME` + `CURATED_BRAIN_DIR` scratch).
- **Method:** measure p95 before Task 8's predicate (same binary/method) and after; both runs recorded in the LEDGER with counts, embed profile, machine, and raw numbers. `--features slow-tests` if the bench module needs it (bench modules silently run 0 tests without it).
- **STOP rule:** if the bound is missed, STOP — never ship a failing floor; bring both tables to the owner.
- **Gates:** the bench run itself + lib (no production delta expected beyond any bench harness file).

## Task 10 — Synthesis candidates gate temporal arms (spec §2 "Inspected", §6.1)

- **Goal:** `librarian/synthesis.rs:570` and `:592-595` (synthesis candidate facts) add the temporal arms (forgotten arm present, temporal absent today; hazard comment at `:564-568` names it).
- **RED (§6.1):** a superseded fact does not feed the candidate read (`:570`); live fact still does.
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 11 — Q-G1 guard test: arm-token source-scan inventory (spec §6.3)

- **Goal:** guard fails when a production SQL literal reads `llm_wiki_entries` with `deleted_at IS NULL` and interpolates NO arm token; named exemption list with one reason per entry; count reported in the LEDGER. If the list passes 15, STOP and surface to the owner (Q-G1's own limit).
- **Limits (rev 2 A-m4, binding):** scan BOTH crates (`src-tauri/src` AND `tools/src`); handle `push_str`-built statements (join the statement's literals or exempt by name — false offenders otherwise); define a naming rule for arm tokens (no common substring: `{arm}`, `{forgotten_arm}`, `{arm_s}`, `{arm_t}`); do NOT count lines (multi-line statements).
- **Model:** `embed_scheme.rs` `production_literals()` (`:464-486`) + writer/reader inventory tests (`:620`, `:662`).
- **Gates:** lib + tools + clippy.

## Task 12 — Docs, ruling recording, closeout prep

- **Spec §8 ruling record (INTENT-mandated):** record the Q-D6 waiver scope (extended to S7 with the §6.2 fixture proof, S4a, S8a–S8d) and the Q-D7 bound in spec §8 AND in the PR body. No INTENT edit.
- **Follow-up issue (§9):** file "Non-numeric TEXT `superseded_at`/`valid_to` defeats the temporal arms" and link it from §9.
- **CHANGELOG + version bump** per repo convention; expect conflicts with sibling lanes at merge (accepted).
- **Cleanup commit in THIS PR:** delete `plan.md` and `LEDGER.md` from `specs/2026-11-28-read-surface-eligibility/` (never a separate cleanup PR).
- Then: whole-branch independent Opus review; CodeRabbit sweep at ready-flip; CI green; merge ask to the owner.

---

## Standing brief rules for every task

- Brief carries: spec-authority pointer, symbol-site re-lookup duty (line cites are stale anchors), the environment block verbatim, exact gate commands, RED-first requirement with revert grants, push form + origin readback duty, report path pinned INSIDE the gitignored SDD dir (`.superpowers/sdd/lane1-read-surface-eligibility/task-N-report.md`), incremental report writes, push at green BEFORE report prose.
- Controller re-runs every gate at acceptance (children's green claims are claims); counts judged against the ledger baseline + task delta.
- Ledger: `.superpowers/sdd/lane1-read-surface-eligibility/progress.md` (crash-resume, append-only) + `specs/2026-11-28-read-surface-eligibility/LEDGER.md` (committed, row per task).
- Off-lane findings: issue comment, not a fix (scope discipline).

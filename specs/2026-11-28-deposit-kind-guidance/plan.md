# Implementation plan — deposit-kind-guidance (Lane 2, PR #406) — CRITICAL PATH

**Authority chain:** spec > plan > briefs. The spec (`spec.md`, rev 2, owner-approved 2026-11-28) binds on every conflict. Owner rulings Q1–Q8 + the Q5 addendum are SETTLED (PR #406 comment `7244331398`); never re-open them. When neither spec nor ruling answers: STOP and escalate to the controller — never invent.

**Worktree:** `~/code/github/equationalapplications/ct-lane2-deposit-kind` (branch `lane2-deposit-kind-guidance`). Spec rev2 `e1351d4e`; status flip `e354f90c`.

**Execution:** TDD, RED-first, one task in flight. Implementer = GLM-5.3-flash delegate children (owner directive 2026-11-28, session-scoped — deviation from the Claude-Code-Sonnet default, ledgered). Per-task independent Opus review (fresh context, deciding seat); whole-branch Opus review before ready-flip. Conventional commits, never force-push, `git push origin HEAD:lane2-deposit-kind-guidance` + origin readback.

**Environment (every brief, verbatim):** `CARGO_TARGET_DIR=<abs repo root>/.cargo-shared-target` (absolute), `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; pre-flight `df -h` ≥ 30G; Rust gates strictly SERIAL machine-wide (Lane 1 and Lane 2 interleave on the heavy-build flock); full chains through `~/.hermes/bin/heavy-build`; disk <30G / ENOSPC / linker Bus error = STOP and report; scratch HOME + scratch brain only; no Ollama on this host — the benchmark gate's live-LLM runs go through the pinned EXTERNAL generation profile (ZAI/GLM), never a local model.

**Gates (re-verify counts at baseline):** canonical lib `cargo test --lib` (two result lines); tools `cargo test -p curated-thoughts-tools`; byte-identity `cargo test -p curated-thoughts-tools --test ct_wisdom_match` after every task; CI lint mirror `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings`; `cargo check --tests --features test-utils`; whole-tree `cargo fmt --check` is RED at baseline (rustfmt drift) — new hunks fmt-clean only, never whole-file fmt; MCP suite `cargo test -p curated-thoughts --features mcp-server --test mcp_integration` when the touched surface sits behind the derive.

**Ruling-specific bindings (settled):**
- Q1: guidance is Synthesize-mode only; the leave-out rule is in BOTH bases (per #343 ruling 1, unconditional).
- Q2: append, one newline, deepest folder last; the 2,000 UTF-16 cap counts each value AND the assembled text.
- Q3: malformed or tied guidance → fall back to the built-in prompt for that document + loud load diagnostic.
- Q4: 2,000 UTF-16 code units; over-cap (per part or assembled) refuses with `guidance_too_long`; never truncate, never silently fall back.
- Q5 + addendum: `ct librarian set` as spec'd §D, AND `--dir <prefix>` must also combine with `--guidance-file <path>`.
- Q6: always-on leave-out rule stays if the benchmark passes; gating is an owner amendment, only on a failed bench.
- Q7: keep-recall floor 38/40 (95%), losing at most 1 fixture vs arm (a).
- Q8: `fact_update` keeps existing `okf_type`; the lost deposit kind is logged; Lane 5 owns repair.

---

## Task 1 — Deposit carries `kind` (spec §A.1–A.3; test plan 1)

- `WisdomDepositParams` gains `kind: Option<String>`; `ct wisdom deposit` gains `--kind`; fix the struct literal at `tools/src/bin/ct.rs:647` + any test literals. `schemars` derive re-derives the MCP schema (verify-only `mcp_server.rs:261`).
- Door validation against `KIND_VOCAB` — invalid value fails the deposit BEFORE any file exists; absent = untyped.
- `render_deposit_file` renders `kind: <value>` in the leading frontmatter; with no attribution, no hub AND no kind the output is byte-identical to today.
- RED: valid kinds render; invalid kind refuses pre-file; legacy byte-identical case.
- Gates: lib + tools + clippy + ct_wisdom_match.

## Task 2 — Hand-written deposit files carry `kind:` (spec §A.4; test plan 4 part)

- New `deposit_kind_from_content` shaped like `deposit_hub_from_content` (uses `parse_frontmatter`), but GATED on the deposit directory via the same deposit-path test as `deposit_origin_tier` — a user note with `kind: book` must never type a fact (INTENT rule 1).
- Value outside `KIND_VOCAB`: ignored + one log line; fact stays untyped.
- RED: good kind parsed from a hand-written deposit; bad kind ignored+logged; `kind:` on a non-deposit path ignored.
- Gates: lib + clippy + ct_wisdom_match.

## Task 3 — Kind reaches the row (spec §A.5–A.8; test plan 2, 3, 14, 15, 16)

- Synthesis stamps the parsed deposit kind onto each validated `fact_add` payload AFTER the build (the builder drops a model-returned `kind` today). Stub-model test: model returning `kind: rule` on an untyped deposit yields NULL (the fast model never decides).
- `commit_fact_add` binds `okf_type` from payload kind (NULL when absent) and passes the SAME value into the outbox payload (`commit.rs:1780`) — column and payload never disagree.
- Multi-fact deposit: every derived fact gets the deposit's one kind.
- `fact_update` untouched: keeps existing `okf_type`; when a declared kind is lost to an update, ONE diagnostic line logs it (Q8).
- `ct recall` + `ct wisdom brief` return `kind: trap` for a typed deposit; untyped returns no kind; typed facts enter the brief at `kind_tier` slots with existing order/budget/determinism fixtures green.
- Two-machine parity tests: same bytes → same `okf_type`; received-sync fact keeps its `okf_type` (`bundle_apply.rs:501` path).
- Gates: lib + tools + clippy + ct_wisdom_match.

## Task 4 — Built-in leave-out rule (spec §B; test plan 5, 6)

- Both prompt bases gain, character for character, the rule sentence ("Memory leaves out what a better record already holds, and points to that record.") and the filter question ("Would an agent act differently knowing this?") in their `Rules:` lists — UNCONDITIONAL in both bases (Q1 scope note; #343 ruling 1).
- Freeze the pre-rule prompt constants as goldens BEFORE editing (old-prompts arm for the benchmark).
- RED: rule sentence present character-for-character in Synthesize; post-rule no-guidance golden parity test scaffolded (golden committed after this task lands); diff vs pre-rule golden = exactly the rule.
- Gates: lib + clippy + ct_wisdom_match.

## Task 5 — `librarian_guidance` config (spec §C; test plan 8, 9, 10)

- `IngestConfig.librarian_guidance` (`default` + `folders` map); added to BOTH `known_ingest_keys` lists (strict `config/mod.rs:1707`, lenient `:2199`); lenient salvage handles it alone like `folder_ages`.
- Resolution through the cached `IngestPolicy` route (policy supplies vault root so absolute `source_path` resolves); deepest prefix wins via `resolve_prefix` (needs a `HashMap<String, &str>` view or `Clone` — String is not Copy).
- Q2 append semantics: default + folder text joined by one newline, deepest folder last. Q3: malformed or tied → built-in prompt for that document + loud load diagnostic. Empty/whitespace-only after trim = unset. Q4 cap: 2,000 UTF-16 code units per value AND assembled; over-cap refuses with `guidance_too_long` diagnostic; no truncation; no silent fallback.
- Watermark exclusion: guidance enters neither `ontology_config_watermark_hash` nor `is_doc_clean`; a guidance edit alone leaves a clean document clean.
- RED: resolution matrix (deepest wins, no match → default, Unplaceable → default, tie → fallback), cap cases (2000 pass / 2001 refuse / two-unit chars / under-cap parts + over-cap sum), salvage beside a bad key, both-lists presence, watermark invariance.
- Gates: lib + clippy + ct_wisdom_match.

## Task 6 — Prompt guidance section (spec §C; test plan 7)

- `build_system_prompt` gains one trailing guidance parameter (touches the production caller `synthesis.rs:1668` + three test callers `:3551`, `:3570`, `:4517`); caller resolves once per document. Q1: Synthesize mode only — Summarize never receives guidance.
- Marked section appended after the vocabulary clauses exactly as spec'd; with no guidance the prompt equals the post-rule built-in byte for byte; `{{...}}` passes through verbatim (no placeholder expansion); guidance never enters the grounding/evidence corpus.
- RED: placement-once test, byte-equality test, verbatim-`{{}}` test, corpus-exclusion test.
- Gates: lib + clippy + ct_wisdom_match.

## Task 7 — `ct librarian set` (spec §D; test plan 11)

- Full flag surface: `--guidance`/`--guidance-file`, `--dir` (works with BOTH text and file forms — Q5 addendum), `--clear` (+optional `--dir`), `--tier` repeatable, `--schema` (must call the same code path as `ontology_set_run`), `--json` (length, source, hash per entry — NEVER text), `--yes`.
- Validate everything before writing anything; refusal leaves the file byte-unchanged; refuse on degraded/tied config like `ontology_set_run`; reuse `validated_folder_key`; write only via `BrainConfig::write`; diagnostics never echo guidance text.
- RED: per-flag write assertions, invalid-value byte-unchanged assertion, degraded refusal, `--json` shape, no-text-leak assertion.
- Gates: tools + lib + clippy + ct_wisdom_match.

## Task 8 — Benchmark gate (spec "Benchmark gate"; test plan 12, 13)

- Harness: 80 fixture deposits in `src-tauri/tests/fixtures/leave_out/` (40 keep + 40 leave-out, each leave-out citing its record in-text) + sidecar key-phrase JSONs. In-crate `#[cfg(test)]` test, `#[ignore]` + `CT_LIVE_LLM=1` gate (skips, never fails, without it); three arms (a frozen pre-rule golden / b new prompts / c new prompts + one fixed committed guidance string), each arm three runs, sidecar-phrase matching only, case/whitespace normalized.
- Pass numbers: arm (b) keep-recall median ≥ 38/40; arm (b) loses ≤ 1 fixture vs arm (a); arm (b) leave-out restatements ≤ 50% of arm (a) (ratio counts only if arm (a) ≥ 20/40); two full ingests create no duplicates via the watermark skip (not via ID reuse).
- Pinned gate model (owner-approved 2026-11-28, msg `1576316866601681107`): **`zai-org/GLM-5.3-Flash`** via the external ZAI generation profile (temperature/seed recorded at run time in the Errata). Live runs go through the pinned EXTERNAL generation profile on a scratch brain (never Ollama, never the live brain). Controller announces the spend budget before the run; a failed floor = STOP and post both full sweep tables to the owner before committing anything (Q6).
- Gates: the gate run itself + lib (harness file only otherwise).

## Task 9 — Docs, errata, closeout

- Config reference: `librarian_guidance` semantics, the `chunks-only` pairing recommendation with the `ct librarian set --tier` example, the `attribution_kind:` distinction note, the privacy warning (guidance goes to the generation provider every call; hold no secrets); `ct` help text; `--schema` drift-report doc line (§C last bullet).
- Spec Errata: pinned model + benchmark numbers. PR body: ruling record reference. CHANGELOG + version bump (merge conflicts with sibling lanes accepted). Cleanup commit in THIS PR deletes `plan.md` + `LEDGER.md`.
- Then: whole-branch independent Opus review; CodeRabbit sweep at ready-flip; CI green; merge ask to the owner.

---

## Standing brief rules for every task

- Brief carries: spec-authority pointer, symbol-site re-lookup duty (line cites are stale anchors), the environment block verbatim, exact gate commands, RED-first with revert grants, push form + origin readback duty, report path pinned inside the gitignored SDD dir (`.superpowers/sdd/lane2-deposit-kind-guidance/task-N-report.md`), incremental report writes, push at green BEFORE report prose.
- Controller re-runs every gate at acceptance; counts judged against the ledger baseline + task delta.
- Ledger: `.superpowers/sdd/lane2-deposit-kind-guidance/progress.md` (crash-resume) + `specs/2026-11-28-deposit-kind-guidance/LEDGER.md` (committed, row per task).
- Off-lane findings: issue comment, not a fix.

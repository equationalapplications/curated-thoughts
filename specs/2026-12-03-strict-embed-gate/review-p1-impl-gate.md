# P1 implementation gate — CT #393 (PR #437, 2026-12-03)

Scope reviewed: uncommitted Phase-1 diff (W1/W2/W3/W11/W4 Rust privacy core),
`opus-review --uncommitted`, model opus, effort low, cap $5 (suspended-Tier-2
ladder delta run per handoff). 3 turns, **$0.52**. Verdict: **APPROVE with
minor nits** — 0 blockers, 0 majors, 5 minors.

## Gates run before review (controller-run after implementer OOM-kill)

- Full serial lib suite, `--features test-utils`, `--test-threads=1`: GREEN
  (cargo reached doc-tests last; no failing target precedes them).
- Full-features CI-shape parity (`--features test-utils,mcp-server`) `--lib`:
  GREEN — **2163 passed / 0 failed / 2 ignored** serial (374.7s).
  Predecessor baseline on `196b8845` was 2133/0/2; lane static delta +29
  src-tauri / +2 tools test fns, +1 frontend test file (adaptation of spec
  recipe 2: merge-base == branch HEAD since implementation uncommitted).
- Remaining fullfeat integration-test links deferred to the `rust-ubuntu`
  CI job on the pushed head (identical shape; local disk hit 100% during
  the first fullfeat attempt — see kanban card `t_511abc4d` incident notes;
  reclaimed stale `ct-414-scheme` target 18G, lsof-clean, noted on its card).
- Tools battery serial (`tools/Cargo.toml`, covers `cli_reindex_repair`
  incl. new AC4.6/4.7 cases): EXIT=0 GREEN.
- Vitest `src/__tests__/embedPrivacyRefusal.test.ts`: 1/1 GREEN.
- Clippy `--all-targets --features test-utils -- -D warnings`: clean
  (implementer status file; no Rust changes after it except controller-verified).

## Implementer run history

- Run 1 (staged runner, sonnet/high, cap $20): OOM-killed by systemd-oomd
  31 min in during full-suite build spike. Usage unrecoverable (no output
  JSON; <=$20 exposed). Tree survived: W1/W2/W3/W11/W4 implemented, 277
  filtered lib tests GREEN, clippy clean per status file.
- Remaining gates completed by controller with bounded parallelism
  (`CARGO_BUILD_JOBS=2`), $0 agent spend.

## Reviewer findings (verbatim)

**Code review: #393 Strict-mode embedding gate (uncommitted diff, `lane/393-strict-embed`)**

### BLOCKER
None found.

### MAJOR
None found. I read the code behind the risky spots and none of them is a problem:
- **New `privacy_gated` field:** `SweepReport` and `SchemeSweepReport` both derive `Default` (`embed_sweep.rs:20,230`), and nothing builds them by listing every field. Adding the field can't break other code.
- **External/Cloud profiles can't slip past the loopback check:** `embedding_gate_open_for` only treats a profile as loopback when `OllamaEmbedder::from_profile` succeeds. That call returns `Err` for External and Cloud (`embedder/ollama.rs:213`).
- **`run_wiki_heal` pipeline state:** the new `State<'_, PipelineHolder>` argument is the same managed state other commands already take (`lib.rs:1515`, `2064`). The `try_send` is non-blocking, so holding the DB lock while queueing can't deadlock.
- **Watchdog `ReadFailed → false`:** in `supervisor_loop` (`watchdog/mod.rs:393-396`), a failed probe on a network check means "another dependency failed", so no document gets a strike. That matches the comment. When Strict returns `true`, a wedged document gets a path strike, which is fair: a gated embed involves no network, so the wedge really does belong to the document.
- **Gated ingest with zero vectors:** the length guard is skipped only when `gated` is set. Switching to `zip` means `vector_of` stays empty, and `embed_key` is stored as NULL. Every recovery path picks the document up again, and the tests cover the new-doc, edit, forced re-embed and key-repair cases.

### MINOR
1. **`pipeline/watchdog/mod.rs:518`:** the `Stage::Summarizing` probe checks `external_embedding_allowed` (the embedding rule) instead of a generation rule. Both rules give the same answer today. But `enforce.rs` keeps the two predicates separate on purpose, so a later ruling can change one without the other. If that happens, the Summarizing probe will follow the wrong rule. Use a generation-based check for that stage.
2. **`tools/src/reindex.rs:258-268`:** when Strict stops the pass, only the current document is counted in `skipped`. The ones never attempted show up only in the "remaining candidate(s)" line, so the final `N repaired, M skipped` summary under-reports. This is disclosed, but a reader of the summary alone could miss it.
3. **`embedder/mod.rs` `is_embed_privacy_refusal`:** the `downcast_ref` check is redundant, because `chain()` already includes the root error. Harmless.
4. **`lib.rs` `requeue_unembedded_documents`:** it checks every candidate path with `Path::new(&path).exists()` while holding the DB mutex. The cap of 64 limits the queued jobs but not the scanning: missing files are skipped without counting. A brain with many missing-file rows that have a NULL key would stat each of them on every heal tick while holding the lock. Consider adding a limit to the SQL query or releasing the lock before the filesystem checks.
5. **`retrieval/mod.rs:191`:** the code matches `lowered` against a constant that is only correct because it is already all lowercase. A comment, or lowercasing the constant too, would protect this if the message ever changes.

I didn't run the build or tests for this review.

**Verdict:** APPROVE with minor nits. The gate is applied at the single place every embed passes through, the failure paths are correct, and the tests cover the acceptance criteria.

## Nit disposition (all deferred with disclosure)

1. Watchdog `Stage::Summarizing` probe uses the embedding tri-state instead
   of a generation rule — behavior coincides today (loopback probes exempt;
   non-loopback refused under both rules). Fixing requires a generation
   tri-state helper the spec (rev 9) does not define; fold on a later
   owner ruling, do not invent unspecified API now.
2. `tools/reindex.rs` Strict-stop skip counting under-reports `skipped` in
   the final summary — disclosed behavior, cosmetic.
3. Redundant `downcast_ref` in `is_embed_privacy_refusal` — harmless.
4. `requeue_unembedded_documents` fs-stat under DB lock, capped candidates
   but uncapped scan — perf note for a P2/P3 pass.
5. `retrieval/mod.rs` constant-match relies on lowercase constant — comment nit.

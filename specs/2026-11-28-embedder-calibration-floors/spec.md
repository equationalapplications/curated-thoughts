# Local embedder calibration floors (CT #356, lane 3)

**Status:** Implemented (code tasks 1–5 merged via PR #408; Task 6 executed via
OpenRouter substitutions — floors landed in PR #417 per Errata E9; the
default-profile campaign is deferred to issue #415) — rev 2, owner-approved
2026-11-28 with explicit rulings
OD-1..OD-4; rulings recorded verbatim in PR #408 comment and §9

**Authority:** INTENT.md rule 7 and "How changes are made" step 4. Owner ruling
2026-11-26 (issue #356 comment) settles the approach. This spec does not reopen it.

## 1. Problem

A default CT install abstains on every recall query, and it does so silently.

The root cause has two parts. The gate table has no `local:` floor row, and the
fresh-brain scheme state means the raw floor alone would fix nothing (section 1.2).

- The default embed profile is `EmbedProfile::Local { model: "nomic-embed-code" }`
  (`src-tauri/src/embedder/mod.rs:173-178`). Ollama serves it
  (`src-tauri/src/embedder/ollama.rs:210-212`). Onboarding offers the same default
  (`src-tauri/src/onboard/mod.rs:76`).
- The gate key for that profile is `local:nomic-embed-code`
  (`src-tauri/src/wisdom_match.rs:242`, pinned by the test at `:2909`).
- `WISDOM_GATE_FLOORS` has no `local:` row (`src-tauri/src/wisdom_match.rs:88-132`).
  The test at `:2931` asserts `gate_floor("local:nomic-embed-code")` is `None`.
- With no floor, `match_with_resolved_floor` passes `floor = None`
  (`src-tauri/src/wisdom_match.rs:580-583`). `wisdom_match_impl` then returns
  `gate = "uncalibrated"` and no entries (`:636-659`).
- Neither `curated-thoughts --doctor` (`src-tauri/src/doctor/mod.rs:27-150`) nor
  `ct status` (`tools/src/bin/ct.rs:1149`) reports this state.

INTENT rule 7 requires this refusal: no calibrated cutoff, no answer. The defect is
that the out-of-box model has no calibrated cutoff and nothing tells the operator.

### 1.1 Which model is "the bundled local embedder"

The brief says "fastembed default". The code says otherwise.

- The wisdom gate never calls fastembed. `embed_batch` sends `EmbedProfile::Local`
  to Ollama (`src-tauri/src/embedder/mod.rs:238-241`).
- fastembed `AllMiniLML6V2` (`src-tauri/src/embedder/mod.rs:254-265`) serves the
  desktop `embed_text` command (`src-tauri/src/lib.rs:3378-3384`) and benchmark
  fixtures only. It has no `EmbedProfile` and no gate key.

This spec therefore calibrates the **default profile**: Ollama `nomic-embed-code`.
Section 9 lists this as OD-1 for the owner to confirm.

### 1.2 Fresh default installs read `raw` but write `instr1`

The V27 migration seeds `wisdom_active_scheme = 'raw'`
(`src-tauri/src/db/connection.rs:1113-1119`). A missing key also reads as `raw`
(`src-tauri/src/embed_scheme.rs:124-127`). The write scheme is always `instr1`;
there is no raw write path (`src-tauri/src/embed_scheme.rs:32-33`). The gate
filters candidates by the read scheme (`src-tauri/src/embed_scheme.rs:212-217`).
Only the manual `activate_instr1` CLI command flips the active scheme.

Consequence: on a fresh default install the gate reads under `raw` and finds zero
`raw` rows. Recall returns nothing even after a raw floor lands. The key the gate
actually resolves on a fresh default install is `local:nomic-embed-code` (the
read-scheme raw key) — the state the shared helper reports is E2's
`Uncalibrated { gate_key }`, and it stays Uncalibrated until the raw row lands.
The DOCTOR warning is the surface that names the key (§8.2); `ct status` reports
only the `uncalibrated` label in its text row and `wisdom_floor` JSON field
(§8.4), and the raw row in §3's floor-keys table is the documented operator
reference for the key itself. `local:nomic-embed-code:instr1` becomes the
operative key only after `activate_instr1` flips the read scheme; the guarantee
tension once the raw row lands is E7.

**The `local:nomic-embed-code:instr1` floor is the primary deliverable of this
lane.** The `raw` floor is secondary: it serves brains whose operator has not yet
activated `instr1`. OD-4 covers the fresh-brain scheme state itself.

## 2. Requirements

1. The floor table must contain calibrated rows for the default local embedder.
2. A floor must exist only if a recorded calibration run meets the gate in section 6.
3. The floor lookup must key on the exact string `gate_floor` receives. No fuzzy
   or prefix model match is allowed.
4. The gate must never apply a floor to vectors of another scheme or dimension.
5. `curated-thoughts --doctor` must warn when the operative floor key for the
   brain's current read scheme has no row (section 8.1).
6. The calibration run must happen in this lane. The lane must stop if no floor
   passes.

## 3. Floor keys

`gate_model_key` lowercases the model name (`src-tauri/src/wisdom_match.rs:237-254`).
`floor_key_for` appends `:instr1` for the instruction scheme
(`src-tauri/src/embed_scheme.rs:135-137`). The default profile yields these exact keys:

| Scheme | Floor key (verbatim) |
| --- | --- |
| `raw` | `local:nomic-embed-code` |
| `instr1` | `local:nomic-embed-code:instr1` |

A different model tag, such as `local:nomic-embed-code:latest`, is a different key.
It abstains and triggers the doctor warning. The lookup stays the exact-match `find`
in `gate_floor` (`src-tauri/src/wisdom_match.rs:166-171`). No code change to the
lookup is needed. A unit test must pin this behavior (section 8).

The word "scheme" has one meaning here: the `embed_scheme` value `raw` or `instr1`
(`src-tauri/src/embed_scheme.rs:30-33`). It does not name the model.

## 4. Calibration method

### 4.1 Inputs

- Fixtures: `src-tauri/tests/fixtures/wisdom_gate/facts.jsonl` (100 facts) and
  `src-tauri/tests/fixtures/wisdom_gate/probes.jsonl` (200 probes).
  Facts are in the repo. The fixtures are model-independent text.
- The tool refuses fixtures below 100 facts, 200 probes, 80 relevant probes or
  80 irrelevant probes (`tools/src/bin/calibrate_wisdom_gate.rs:123-129`).
- The embedder: a running Ollama with `nomic-embed-code` pulled, at its
  default base URL.
- No live brain is involved. The tool builds a scratch brain in a temp dir
  (`tools/src/bin/calibrate_wisdom_gate.rs:151-152`).

OD-2 records a blocking deviation: INTENT's 2026-11-26 ruling names the corpus as
the engine repo's `packages/benchmarks/` battery. That corpus was not readable from
this lane's sandbox, so this spec substitutes the in-repo 200-probe fixture. The
#265 design spec (`docs/superpowers/specs/2026-10-06-issue265-wisdom-match-design.md`,
about lines 192-196) is precedent only for this fixture as the cross-model
**paraphrase** set. There is no precedent for it as a LongMemEval stand-in. Section
9 covers this.

### 4.2 Command sequence (EA operator, offline)

Export the build directory first, per AGENTS.md:

```bash
export CARGO_TARGET_DIR=<absolute repo root>/.cargo-shared-target
df -h "$(dirname "$CARGO_TARGET_DIR")"   # must show >= 30G free
cargo build --release --manifest-path tools/Cargo.toml --bin calibrate_wisdom_gate
```

Run one calibration per scheme. Each run freezes its own directory:

```bash
PROFILE='{"type":"local","model":"nomic-embed-code"}'
"$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme raw \
  --freeze src-tauri/tests/fixtures/wisdom_gate_bench/local_nomic-embed-code

"$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme instr1 \
  --freeze src-tauri/tests/fixtures/wisdom_gate_bench/local_nomic-embed-code_instr1
```

These freeze paths are exact. `freeze_dir_for`
(`src-tauri/tests/wisdom_gate_bench.rs:58-69`) replaces `:` and `/` with `_` and
keeps hyphens. Any other name fails
`every_non_stub_floor_key_has_a_freeze_dir` (`:71-92`) in CI.

The tool does the following:

1. It embeds facts with `doc_text_for_scheme` and probes with
   `query_text_for_scheme` (`tools/src/bin/calibrate_wisdom_gate.rs:130-143`).
2. It stamps the scratch rows with the scheme (`:153-164`).
3. It sweeps floors 0.20 to 0.90 through `wisdom_match_with_floor` (`:168-181`).
4. It picks the floor with the highest hit@2 where the FP rate is at most 0.05.
   Ties go to the higher floor (`:31`, `:191-193`).
5. It exits with an error only if even the highest swept floor (0.90) leaks above
   the FP bound (`:195-197`). In practice that bail rarely fires: a 0.90 floor
   usually has FP 0, so the tool almost always emits a floor. The tool does not
   enforce a hit@2 minimum. The hit@2 bar in section 6 is a human check against
   the sweep table.
6. It prints the key to register on stderr (`:211-215`). The record must use that
   printed key, not `expected.json`'s `model_key` field, which stays the raw key
   even for instr1 runs (`tools/src/bin/calibrate_wisdom_gate.rs:199`, `:223`).

The freeze directory name must follow the rule in
`src-tauri/tests/wisdom_gate_bench.rs` (section 5 below).

### 4.3 Gate families: go or no-go for this model

| Family | Key form | Verdict | Reason |
| --- | --- | --- | --- |
| Plain | `local:nomic-embed-code[:instr1]` | **GO** | `calibrate_wisdom_gate` needs only fixtures and a real embedder. |
| Two-stage | `…:two-stage:chunk-hop` | **DEFERRED (out of scope)** | `calibrate_two_stage` can open a scratch brain (`resolve_brain_paths` honors `CURATED_BRAIN_DIR`/`CURATED_BRAIN_DB`, `tools/src/write.rs:27-42`), but it needs a labeled 150-probe real-traffic probe set (`tools/src/bin/calibrate_two_stage.rs:4-6`, `:103-104`), 100% candidate coverage under the target key (`:28-31`, `:288-307`), and a registered v1 floor for its baseline arm (`:15-18`). Only re-embedding the live brain is forbidden (INTENT step 5, `INTENT.md:312-313`); step 4 sanctions scratch brains (`:306-307`). |
| Activity | `…:activity:two-stage:restricted-cosine` | **DEFERRED (out of scope)** | Same live-brain harness and a mixed-provenance pool (`src-tauri/src/wisdom_match.rs:108-131`). The same probe-labeling blocker applies. |

Two-stage and activity floors for `local:` keys stay absent. A later lane may
calibrate them on a labeled scratch brain embedded with this model.

Fallback behavior when the composite floors are absent:

- The plain single-stage cell-1 fallback lives at
  `src-tauri/src/wisdom_match.rs:1764` and `:1810` (ts floor missing plus v1
  present falls back to v1). `:178-182` is its doc comment, not the code.
- For activity, the v1 key is `<key>:activity` (`:77`, `:1745`). No `:activity`
  v1 row exists for `local:` keys, so the core abstains and the CLI falls back
  to the message-call path (test at `:4264`). This spec does not change either
  path.

### 4.4 Record document

The lane must add `docs/benchmarks/<run-date>-wisdom-gate-local-nomic-embed-code.md`
and, for the instruction scheme, a `-instr1` twin. Follow
`docs/benchmarks/2026-10-07-wisdom-gate-qwen3-embedding-4b.md`. Each record needs
these sections:

1. What ran: the exact commands from section 4.2.
2. Environment: Ollama version, the exact model tag pulled, model digest, the
   `OLLAMA_HOST` value, vector dimension, machine, fixture sha256 values (the
   tool prints them as `facts_sha256` and `probes_sha256`). The record must also
   state two model-path properties: the `QUERY_INSTRUCTION_PREFIX` applied to
   instr1 runs is the Qwen3 web-search instruction (`src-tauri/src/embed_scheme.rs:25-26`),
   applied to both sides, so the instr1 result measures a foreign prompt, not
   nomic's native query prefix; and Ollama re-aggregates per-subchunk embeddings
   for long inputs (`src-tauri/src/embedder/ollama.rs:216-220`), which differs
   from qwen3/OpenRouter.
3. The full sweep table, floors 0.20 to 0.90.
4. Result: chosen floor, hit@2, FP rate, and the comparison to the qwen3 bar (section 6).
5. The WISDOM_GATE_FLOORS row added.

## 5. Floor-entry mechanism

The lane adds one row to `WISDOM_GATE_FLOORS` per passing scheme, in
`src-tauri/src/wisdom_match.rs`. Each row carries a comment with the date, hit@2, FP
rate and the record path, like the qwen3 rows (`:95-101`). The doc-comment contract
stays true: the value comes only from a recorded `calibrate_wisdom_gate` run
(`:82-87`).

The bench test `src-tauri/tests/wisdom_gate_bench.rs` already requires a freeze dir
for every table key (`:78-86`). The snapshot-match claim needs care: the generic
hit@2/FP replay `replay()` runs only from the two explicit qwen3 test fns
(`:22-44`); the directory-existence test only checks that `expected.json` exists
and `:156` is the activity-key assert. The lane must add two new `#[test]` fns,
one per scheme, each calling `replay(<freeze dir>, RAW_DIR,
"local:nomic-embed-code[_instr1]", Scheme::{Raw,Instr1})` (section 10). The replay
helper reads `expected.json`'s `model_key` (~`:428`), which stays the raw key even
for instr1 (`tools/src/bin/calibrate_wisdom_gate.rs:199`, `:223`). The new tests
must mirror the existing instr1 test's handling of that quirk.

## 6. Benchmark gate

INTENT step 4 names the gate: "LongMemEval hit rate and abstention precision;
paraphrase tests across models (at least 200)" (`INTENT.md:299-302`). INTENT gives
**no numeric threshold**. The spec does not invent one. It pins these:

- **Abstention precision (hard bound):** the FP rate must be at most 0.05. The
  calibration tool enforces this bound (`tools/src/bin/calibrate_wisdom_gate.rs:31`),
  and the qwen3 floor met it exactly (0.05 at floor 0.70).
- **Hit rate (reported bar):** the record must show hit@2 next to the qwen3 results:
  0.44 raw and 0.57 instr1 (`src-tauri/src/wisdom_match.rs:95-101`).
- **Paraphrase set:** the 200 probes in `probes.jsonl` are the paraphrase set. They
  meet the "at least 200" count.
- **No-superseded, exactly-once, byte-identical:** the change adds no matcher SQL.
  The existing tests cover them and must stay green.
- The 2026-11-27 waivers (`INTENT.md:309`, `:311`) do not apply. This change adds a
  floor value and affects what recall returns.

OD-2 asks the owner to set a minimum hit@2, because INTENT gives none. Until then,
the lane must not ship a floor with a hit@2 below the scheme's qwen3 bar without
the owner's written approval. The bars are 0.44 raw and 0.57 instr1
(`src-tauri/src/wisdom_match.rs:95-101`). The instr1 row must meet the 0.57 bar,
not 0.44.

**Stop rule.** If no floor meets FP at most 0.05 and the scheme's hit@2 bar, the
lane must stop. The hit@2 bar is the gate that actually stops a bad floor: at
swept floors near 0.90 the FP rate is usually 0, so the FP bound alone rarely
stops a run.

- **Decider:** the owner.
- **Input:** the record's full sweep table plus hit@2 and FP at the chosen floor.
- **When:** after the calibration run, before the row commit.
- **Where approval is recorded:** this spec's Errata section, next to the
  measured numbers.
- **Partial outcomes:** raw passes and instr1 fails (or the reverse) is a stop.
  The lane must report both sweep tables. It must add the passing row only with
  the owner's written approval, and the record must state the consequence: an
  instr1-only row leaves fresh and un-migrated brains (which read `raw`)
  abstaining, and a raw-only row leaves every instr1-stamped deposit unrecallable
  (section 1.2).

## 7. Mixed-scheme guard

### 7.1 What exists

- One `Temporal` value carries one scheme. It drives both the floor lookup and the
  SELECT filter (`src-tauri/src/wisdom_match.rs:565-583`, `:615-617`).
- `scheme_filter_sql` adds `AND embed_scheme = '<scheme>'` to candidate reads
  (`src-tauri/src/embed_scheme.rs:212-217`). A row of another scheme never scores.
- `resolve_reader_scheme` fails closed on an unknown scheme value and on an `instr1`
  declaration against a pre-V27 table (`src-tauri/src/embed_scheme.rs:179-198`).
- A reader inventory test requires every candidate SELECT to filter the scheme
  (`src-tauri/src/embed_scheme.rs:662`).
- `activate_instr1` flips the active scheme only when zero rows remain unstamped
  (`src-tauri/src/embed_scheme.rs:230-281`).
- The gate skips any row whose blob length differs from the query vector length
  (`src-tauri/src/wisdom_match.rs:1037`, `:1090-1092`).

A vault mid-sweep from `raw` to `instr1` is therefore safe today. The active scheme
stays `raw` until the sweep completes. During that window the gate reads only `raw`
rows against the `raw` floor.

This safety claim holds only for a vault that already has `raw` vectors. On a
fresh default install there are no `raw` rows at all: every new deposit is stamped
`instr1` while the reader still reads `raw` (section 1.2). During that window a
`raw` read recalls nothing for new deposits. Automatic fact delivery (wisdom
match) abstains until the operator runs `activate_instr1`. This state is OD-4.

### 7.2 What does not exist

The `embed_scheme` stamp records the text scheme, not the model. The V28 migration
already stamps the model key on documents as `embed_key`
(`src-tauri/src/db/connection.rs:1147-1209`); two-stage coverage and
`repair-embed-key --stale` use it. But a vault that changes its embed model, and
keeps the scheme `raw`, has old and new vectors under one `embed_scheme` stamp.
The scheme filter does not separate them. Only the dimension check does. It
protects only when the two models differ in vector size.

### 7.3 Requirement

The lane must keep the existing guard unchanged for scheme transitions. The lane
must not apply a `local:` floor to vectors of an unknown model. The spec leaves
the mechanism for the model gap to the owner (OD-3). The recommended choice is
**no code change in this lane**. The reason: the floor for a key applies to the
profile that embeds the query. A mixed-model vault is a defect in the re-embed
workflow, not in the floor table. The doctor warning (section 8) does not detect a
mixed-model vault today; this lane records that as a known gap. The alternative is
to extend the existing V28 `embed_key` stamp to `llm_wiki_entries`. That is a
schema migration and needs its own spec.

## 8. Doctor and status warning

### 8.1 Trigger

The check warns when all of these hold:

1. The doctor has reached its exit-0 path. The doctor returns early with exit 3
   when `generation_missing || embedding_missing` and exits 1 or 2 on a missing or
   malformed config (`src-tauri/src/doctor/mod.rs:61-74`). The new check lives at
   the `:133-149` insertion point, so it runs only on a fully onboarded config.
2. The active profile resolves. The check must use
   `BrainConfig::load_lenient` and `report.config.embed_profile`, as the doctor does
   today (`src-tauri/src/doctor/mod.rs:48`, `:133`). When the key is absent, it must
   resolve to `EmbedProfile::default()`, like `get_embed_profile`
   (`src-tauri/src/vault/config.rs:97-119`).
3. `gate_floor(&gate_model_key_for_scheme(profile, None, read_scheme_for_reader(conn)))`
   is `None`. This is the exact key the runtime resolves at recall time
   (`src-tauri/src/wisdom_match.rs:576-583`; the CLI path
   `tools/src/queries.rs:946-957`). The check must not test the raw key as a
   fallback when the scheme is known: a brain whose active scheme is `instr1` with
   only a raw row ships a floor row but recalls nothing, and that is exactly the
   case this warning exists for. The raw key is the fallback only when the brain
   has no readable scheme (no `brain.db`, or a pre-V27 table).
4. `CURATED_EMBED_STUB` is unset. The stub has its own test floors.

The same trigger logic must drive `ct status` through the shared helper (8.4).

### 8.2 Text

The doctor must print exactly:

```
WARNING: embed model "<gate key>" has no calibrated wisdom floor — automatic fact delivery (wisdom match) will abstain. See docs/benchmarks/ for calibrated models.
```

`<gate key>` is the scheme-suffixed key from 8.1 step 3. Search and explicit
recall still work; only automatic fact delivery abstains. The warning does not
change the doctor exit code. It does not print credential material.

### 8.3 Insertion point

Add the check in `src-tauri/src/doctor/mod.rs` after the `embed_profile.api_key`
block and before `Ok(0)` (`:133-149`). That block already reads the profile from the
lenient report. The active scheme read must use a read-only connection and must not
fail the doctor when `brain.db` is absent. The doctor already tolerates that case
(`:96-102`).

### 8.4 Status

`ct status` (`tools/src/bin/ct.rs:1149`) must add one line and one JSON field,
`wisdom_floor`, with the value `calibrated` or `uncalibrated`. It must use the same
resolution function as the doctor. One shared helper in `wisdom_match.rs` must serve
both callers.

### 8.5 Related defect, out of scope

CTI #94 reports that doctor's embedding-backend check ignores the brain-config
`embed_profile`. That check lives in the integrations repo's `ct_doctor.py`, not
this doctor, so this lane cannot repeat it. This spec does not fix it. The new
check reads the same config source that the brain uses
(`BrainConfig::load_lenient`, `doctor/mod.rs:48`, versus `queries.rs:938` →
`vault/config.rs:97-119`), so it stays consistent with brain-config reality.

## 9. Open decisions for the owner

- **OD-1: model identity.** The brief says "fastembed default". The code default is
  Ollama `nomic-embed-code`. The "fastembed default" in the brief most likely comes
  from `EmbeddingProviderKind::default()` = `Fastembed`
  (`src-tauri/src/inference/config.rs:30-35`), which doctor surfaces as
  "Embedding: configured" (`src-tauri/src/doctor/mod.rs:61`, `:107`). That field is
  inert for recall: it has no `EmbedProfile` variant, no gate key, and no consumer
  outside `inference/config.rs`. The spec calibrates `local:nomic-embed-code`.
  Confirm this is the intended model. If the owner wants MiniLM, the work needs a
  new `EmbedProfile` variant and a new spec. Note also the issue's out-of-box
  scenario "Strict mode, no API keys, no Ollama" (#356 body, citing #393): a
  `local:nomic-embed-code` floor does nothing there, because embedding itself
  fails. That case stays out of scope for this lane.
- **OD-2: corpus and hit-rate minimum (blocking deviation).** The 2026-11-26
  ruling names the corpus: "calibrated offline against `packages/benchmarks` to
  satisfy INTENT step-4 hit-rate and abstention precision". This spec substitutes
  the in-repo 200-probe fixture. That is a deviation from the ruling's corpus. The
  owner must either direct the lane to run the LongMemEval battery from
  `packages/benchmarks`, or rule that the 200-probe fixture stands in for it,
  recorded the way the 2026-11-27 waivers are recorded in INTENT step 4. The
  fixture is precedent only as the cross-model paraphrase set (#265 spec,
  about lines 192-196); there is no precedent for it as a LongMemEval stand-in.
  Separately, INTENT gives no hit-rate number; the owner must set one.
- **OD-3: model-mix guard.** Section 7.3 recommends no code change. Confirm.
- **OD-4: fresh-brain scheme state (recommended out of scope, referred issue).** On
  a fresh default install the reader reads `raw` while every writer stamps
  `instr1` (section 1.2), so recall returns nothing until the operator manually
  runs `activate_instr1`. This predates lane 3: it is a property of the V27/V28
  migrations and the write paths, not of the floor table. Recommended: keep it out
  of scope here and file a separate issue to auto-activate `instr1` (or seed the
  active scheme) on fresh brains. The doctor/status warning in section 8 must not
  report "calibrated" on such a brain; it resolves the read scheme, so it warns
  correctly only while the brain's read-scheme key has NO floor row. Once a raw
  row exists for that key — true since 2026-10-07 for
  `external:qwen/qwen3-embedding-4b` (its row plus the
  `wisdom_floor_state_reports_calibrated_external` pin), from the 2026-11-30
  external substitutions for the 8b pair (Errata E9), and later for the default
  profile via issue #415 — the warning goes
  quiet and recall abstains until the owner runs `activate_instr1`. This is the
  E7 ruling's explicit operator contract (Errata E7, RESOLVED 2026-11-30): the
  never-activated-vs-skipped distinction would need brain-content inspection,
  which the owner declined (recorded verbatim on #414, comment `7299759217`).

AGENTS.md says to stop and ask when the spec does not answer a question. These four
decisions blocked the `Reviewed` status; all four were settled by the owner on
2026-11-28 (rulings recorded verbatim in the PR #408 comment; OD-4 referred to
follow-up issue #414; OD-2's campaign park recorded in Errata E1).

## 10. Test plan

Unit tests (CI):

1. **Exact-key lookup.** `gate_floor("local:nomic-embed-code")` returns the calibrated
   value. `gate_floor("local:nomic-embed-code:latest")` and
   `gate_floor("local:nomic-embed")` return `None`. An upper-case variant also
   returns `None` from `gate_floor`; this is a raw-lookup pin only, since
   `gate_model_key` lowercases the model name, so the case cannot reach
   `gate_floor` from config.
2. **Gate key from profile.** A `Local { model: "Nomic-Embed-Code" }` profile yields the
   `raw` and `instr1` keys in section 3. This extends the test at
   `src-tauri/src/wisdom_match.rs:2905`. The test at `:2931` must change from `None`
   to the calibrated value.
3. **Scheme guard.** A scratch brain holds `raw` and `instr1` rows. A match under
   `raw` must return only `raw` rows. A match under `instr1` must return only `instr1`
   rows. No entry scores against the other floor.
4. **Dimension guard.** A row with a different vector length must produce no entry.
5. **Doctor warning.** A config with an uncalibrated `external` model prints the
   warning. A config with the default profile prints no warning once the row exists.
   A config with no `embed_profile` key resolves to the default. A stub run prints
   none. An instr1-active brain with only a raw floor row prints the warning (the
   instr1 key has no row).
6. **Status.** `ct status --json` carries `wisdom_floor` in both states.
7. **Existing tests.** `wisdom_gate_bench` and the reader inventory must pass.

The calibration run itself is a recorded artifact. It is **not** a CI test. It needs a
live Ollama and takes minutes. CI replays the frozen vectors through the two new
bench test fns (section 5):

8. **Freeze replay, raw.** A new `#[test]` fn in
   `src-tauri/tests/wisdom_gate_bench.rs` calls
   `replay(<raw freeze dir>, RAW_DIR, "local:nomic-embed-code", Scheme::Raw)`.
9. **Freeze replay, instr1.** A new `#[test]` fn calls
   `replay(<instr1 freeze dir>, RAW_DIR, "local:nomic-embed-code:instr1", Scheme::Instr1)`.
   It must mirror the existing instr1 test's handling of `expected.json`'s
   `model_key` quirk (section 5).

## 11. Calibration in this lane

The implementation PR must run the calibration in section 4.2. It must record the
measured numbers in two places: this spec's Errata section and the `docs/benchmarks/`
record. If the numbers miss the gate in section 6, the lane stops and reports to the
owner. The lane never ships a failing floor.

This authoring run did not build code and did not run the calibration.

## 12. Files touched

- `src-tauri/src/wisdom_match.rs`: new `WISDOM_GATE_FLOORS` rows, shared
  floor-resolution helper, updated tests.
- `src-tauri/src/doctor/mod.rs`: new warning.
- `tools/src/bin/ct.rs`: `wisdom_floor` in `status`.
- `src-tauri/tests/wisdom_gate_bench.rs`: two new `#[test]` freeze-replay fns
  (section 10 items 8-9). Required.
- `src-tauri/tests/fixtures/wisdom_gate_bench/local_nomic-embed-code/` and its
  `local_nomic-embed-code_instr1` twin: frozen vectors and `expected.json`.
- `docs/benchmarks/<run-date>-wisdom-gate-local-nomic-embed-code.md` and its twin.
- `src-tauri/tests/cli_doctor.rs`: doctor warning tests.

INTENT.md stays unchanged.

## 13. Rejected alternatives

- **Per-vault auto-calibration.** The owner rejected it on 2026-11-26 (issue #356
  comment). A user's own vault has no ground-truth distractors. Small and new vaults
  overfit. A wrong floor would pass INTENT rule 7 silently.
- **Fuzzy model match.** A prefix or family match could apply a floor to a model it
  was never measured on. The owner requires the exact key.
- **Copy the qwen3 floor to `local:`.** Floors do not transfer between models. The
  qwen3 record shows heavy overlap between relevant and irrelevant scores.
- **Calibrate two-stage and activity on the live brain.** INTENT step 5 forbids
  re-embedding the live brain. Scratch brains are allowed (step 4) but need
  labeled probes this lane does not have (section 4.3).

## Errata

Calibration numbers: recorded in **Errata E9** below (Task 6's campaign,
2026-11-30; owner rulings through 2026-12-01).
Implementation-phase amendments (T3 Opus r1 folds, 2026-11-29, head `5263f25d`):

**E1. Task 6 deliverable split (owner ruling recorded).** §2 req 1 (a
calibrated local row exists) and §2 req 6 (the calibration run) are unmet by
this PR: §2/§11/§12 originally placed the campaign in this PR, but the owner
ruled on 2026-11-28 (msg 1576316866601681107, recorded in the plan and the SDD
ledger): the calibration CAMPAIGN (plan Task 6) is PARKED until the owner
provides a sanctioned GPU host, and lands as a FOLLOW-UP PR against this same
spec, run verbatim from the plan text on the sanctioned host with the OD-2
stop rule binding (FP ≤ 0.05 AND hit@2 ≥ 0.44 raw / 0.57 instr1; miss → STOP,
post both full sweep tables, no row without written approval). This PR
ships code Tasks 1–5 and stays the spec's authority; the follow-up PR owns
the §12 floor rows, freeze fixtures, `wisdom_gate_bench.rs` replay tests and
benchmark records. §11's "implementation PR must run the calibration"
sentence is superseded by this Errata. Status may read `Implemented
(code tasks 1–5)` while the campaign is outstanding; §2 req 6 (a calibrated
local row exists) remains unmet until the follow-up PR.

**E2. `WisdomFloorState::SchemeUnreadable` (§8.1 step 3, §8.2 addendum).**
The T1.5 r1 delta review surfaced a third scheme case beyond §8.1's two: a
V27-shaped brain whose stored `wisdom_active_scheme` value is UNKNOWN (or an
unreadable table at read time). Recall fails closed there, so the shared
helper returns a new `SchemeUnreadable` arm instead of resolving a key —
naming a gate key in that state could print a key that IS calibrated under
its raw row (external qwen). The doctor prints a DISTINCT fail-closed line
(`WARNING: embed scheme state unreadable — automatic fact delivery (wisdom
match) will abstain. Check llm_wiki_meta.wisdom_active_scheme.`) rather than
the §8.2 key-naming text. `ct status` maps the arm to `wisdom_floor:
"uncalibrated" — §8.4's two JSON values are unchanged. The §8.2
"must print exactly" clause applies to the Uncalibrated arm only. T4 Fable
m3 adds a THIRD, distinct line for the case where `brain.db` exists but
cannot be OPENED (permissions/lock): `WARNING: brain.db could not be opened
— automatic fact delivery (wisdom match) will abstain.` — the scheme meta is
not the problem there, so naming it would misdirect. The open-failure skip
branch is untested by design (open-time errors are hard to fixture
portably); the corrupt-file variant of the state IS tested.

**E3. Profile source parity note (§8.4).** Doctor and `ct status` share the
floor-state helper, but take the embed profile from their established config
paths: the doctor from `BrainConfig::load_lenient` (exits 1/2 on malformed
config before the check), `ct status` from `retrieval::load_embed_profile` →
`VaultConfig::get_embed_profile` — the same loader the CLI recall path uses
(`tools/src/queries.rs:938`) — degrading to `EmbedProfile::default()` with a
stderr note when the config is unreadable. Parity is at the floor-state
resolution, not the config loader; on a malformed config the two surfaces
can differ (doctor exits, status degrades).

**E4. Stub-handling note (amended by T4 Fable m2).** Originally the doctor
suppressed the entire floor check whenever `CURATED_EMBED_STUB` was set
(spec §8.1 step 4), while `ct status` passed the stub through. Folded for
parity: BOTH callers now pass the stub through the helper. The documented
stub (`constant8`) is calibrated under both schemes → silent; a STRAY stub
value uses real embeddings, abstains at recall, and now warns with its
`stub:<value>` key instead of the doctor going quiet. Spec §8.1 step 4's
"CURATED_EMBED_STUB is unset" trigger clause is superseded by this Errata.
Recorded separately: `get_embed_profile` prints a one-line stderr note when
`embed_profile` is absent (`vault/config.rs`), so `ct status` emits that
line on every default install — new-but-benign diagnostic output (T4 m4).

**E5. Cite drift (cosmetic).** §4.4's `ollama.rs:216-220` is `:219-224` at
plan-time; §1.2's `embed_scheme.rs:124-127` is `:126-127` inside
`read_scheme` at `:118`. Locate by symbol; line numbers drift. T4 Fable adds:
this PR's own helper insertion shifted `wisdom_match.rs` cites by ~+42 —
§1's `:580-583`→`:622-625`, `:2931`→`:2973`, `:2905`→`:2947`, §7's
`:1090-1092`→`:1132`; §10 pointer at §1.2's end reads "section 8", the test
plan is section 10. Body cites were verified at spec time and are left
as-written; locate by symbol.

**E6. DURABLE HOME FOR TASK 6 (the follow-up PR runs from THIS entry —
`plan.md` and `LEDGER.md` are deleted by this PR's cleanup commit).**
Owner ruling 2026-11-28 (msg 1576316866601681107): the calibration CAMPAIGN
is PARKED until the owner provides a sanctioned GPU host (no Ollama on any
of his machines); it lands as ONE follow-up PR against this spec, one commit
with the rows it justifies. Procedure (verbatim from plan Task 6):
- Preconditions: owner-designated host, Ollama running with `nomic-embed-code`
  pulled (OD-1: this model only); `df -h` ≥ 30G;
  `cargo build --release --manifest-path tools/Cargo.toml --bin calibrate_wisdom_gate`.
- Run (spec §4.2 verbatim): one run per scheme — `--scheme raw --freeze
  src-tauri/tests/fixtures/wisdom_gate_bench/local_nomic-embed-code` and
  `--scheme instr1 --freeze .../local_nomic-embed-code_instr1` (names forced
  by `freeze_dir_for`; any other name fails
  `every_non_stub_floor_key_has_a_freeze_dir` in CI).
- Read the sweep table BEFORE the row (§4.2 steps 4–6): row uses the
  tool-printed `floor_key_for` key from stderr, never `expected.json`'s
  `model_key`.
- OD-2 stop rule (binding): chosen floor must meet FP ≤ 0.05 AND hit@2 ≥ 0.44
  raw / 0.57 instr1. EITHER scheme short (partial pass is a stop) → STOP,
  post BOTH full sweep tables (0.20–0.90) to the owner, add NO row without
  written approval, record the ruling in this Errata next to the numbers.
- **E7 GATE on the raw row (binding, post-ready CodeRabbit fold 2026-11-30,
  see E8):** the raw row does NOT land while E7 is unresolved. The owner ruling
  on E7 (recorded in this Errata next to the numbers, or in E7) precedes the
  follow-up commit. If ruling (a) — accept + amend §8 — the amended §8 text
  lands in the same commit; if ruling (b) — distinct-state design — the design
  lands per the ruling, before or with the row. Landing the raw row first would
  reintroduce the §1.2 silent-abstention defect for fresh brains.
- Land in the single commit: (a) one `WISDOM_GATE_FLOORS` row per passing
  scheme with dated hit@2/FP/record-path comment (qwen3-row pattern);
  (b) flip `gate_keys`' `gate_floor("local:nomic-embed-code")` None-assert to
  the calibrated value + the §10 item 1 calibrated-value exact-key asserts;
  (c) two freeze-replay fns in `wisdom_gate_bench.rs` (§10 items 8–9);
  (d) benchmark records `docs/benchmarks/<run-date>-wisdom-gate-local-nomic-embed-code.md`
  + `-instr1` twin with the five §4.4 sections (instr1 = Qwen3
  QUERY_INSTRUCTION_PREFIX on both sides; Ollama re-aggregates per-subchunk);
  (e) measured numbers in this Errata.
- **MUTATION-PIN OBLIGATION (T3 delta MAJOR fold — binding):** until the raw
  row lands, the instr1 pin tests CANNOT observe a raw-first fallback
  mutation (no base key has a raw row without its `:instr1` row). When the
  raw row lands, this PR MUST add the raw-row-present variant of the instr1
  pin (spec §10 item 5: instr1-active brain, raw row present, no instr1 row →
  `Uncalibrated { "local:nomic-embed-code:instr1" }`), flipping the existing
  tests into true mutation pins.
- **Doctor/status flip check (amended per E7):** after the rows land, the
  default-profile no-warning / `calibrated` cases go green for brains whose
  read scheme has rows. The "warning must still fire for the OD-4 fresh-brain
  state" check in plan Task 6 is UNSATISFIABLE with the current helper once
  the raw row exists — see E7; it is deferred to the owner ruling there.
- Other STOP conditions: fixtures changed since calibration (replay sha256
  assert); scope creep into two-stage/activity keys (§4.3 DEFERRED) or the
  OD-3 mixed-model mechanism (§7.3, no code). Gates: calibration runs + full
  recipe sweep with `--features slow-tests`.

**E7. OWNER QUESTION — OD-4 warning vs. the future raw row (referred to
#414; T4 Fable M1).** §8's OD-4 guarantee ("it will warn correctly until
activation happens") holds only while NO raw floor row exists. Once E6 lands
`local:nomic-embed-code`, a fresh default install (reads `raw`, rows stamped
`instr1`) resolves its read-scheme key to the calibrated raw row → doctor
SILENT, `ct status` `calibrated`, recall returns nothing: the lane's own
silent-abstention defect, reintroduced for §1.2's primary population. The
helper cannot distinguish "raw-reading brain with raw rows" from
"raw-reading brain whose rows are all instr1" — that needs brain-content
inspection (e.g. `embed_scheme` row census), a distinct helper state. Owner
to rule: (a) accept and amend the §8 guarantee text accordingly (OD-4 owner
action = run `activate_instr1`), or (b) direct the distinct-state design
(referred implementation home: #414). The §8 sentence stands as-written until
this ruling; the E6 flip-check defers to it.

**RESOLVED 2026-11-30 ~22:20 ET, owner ruling verbatim (msg
`1577164480972988477`):** "1 — accept the explicit `activate_instr1`
operator contract in the spec/docs text (no new brain-inspection warning
code on #414)". Recorded verbatim on #414 (comment `7299759217`). Ruling
(a) adopted: the §9 OD-4 guarantee sentence is amended in this PR's commit
(satisfying E6's E7-GATE bullet — the amendment lands with the rows); no
distinct warning state is built. Note the ruling is model-agnostic: it
covers the raw rows this PR lands for the external keys, not only the
deferred default-profile row.

**E8. Post-ready CodeRabbit folds (2026-11-30, review `6112136153`, against
cleanup head `50868370`).** The post-ready-flip incremental review raised three
findings, adjudicated as follows. (1) Status "Implemented (code tasks 1–5)"
while the campaign is outstanding — NOT adopted: the owner's 2026-11-28 split
ruling (E1, msg `1576316866601681107`) IS the workflow amendment permitting the
split, and E1's "Status may read" sentence governs. (2) §1 operative-key naming
— ADOPTED: §1 now names `local:nomic-embed-code` as the key the gate resolves
on a fresh install (the key the doctor/status warning names), with
`local:nomic-embed-code:instr1` operative only after `activate_instr1`.
(3) E6 raw-row landing vs E7 — ADOPTED as an explicit binding gate: the E7
owner ruling precedes the raw-row commit (the E7 GATE bullet in E6); E6's
existing flip-check deferral is unchanged.
(4) Incremental re-review of `091ac3c7` (2026-11-30 13:40Z, review
`6113175048`) raised one Minor: this E8 fold (2) claimed the doctor AND status
warning name the key — only the doctor does (`doctor/mod.rs:183` prints
`{gate_key}`; `ct.rs:1205/1224` emit only the label). ADOPTED: the §1 sentence
now attributes key-naming to the doctor warning alone, states `ct status`
reports only the `uncalibrated` label, and points operators to §3's floor-keys
table for the key itself. (Cross-reference initially mis-stated as §12 —
corrected to §3 in this same errata item per the re-review.)

**E9. TASK 6 EXECUTED VIA OPENROUTER SUBSTITUTION (owner rulings 2026-11-30,
msgs `1577168708751859802` + model-selection reply (reply id not captured in
lane records — thread 1576792477128589464), thread
1576792477128589464).** E6's host/model premises changed by owner ruling: the
route is OpenRouter INSTEAD of macbook-01/Ollama (the macbook-01 Axon HOLD of
card `t_49005a62` stays active; the deterministic daemon-env failure needs a
LaunchAgent bounce). OpenRouter serves NO nomic model (live catalog check
2026-11-30: 40 embedding models, zero nomic), so OD-1's
`local:nomic-embed-code` is unreachable via this route; the owner selected two
substitutions, each run on both schemes (4 runs per §4.2's recipe — command
shape verbatim; the runs' `CARGO_TARGET_DIR` was the lane machine's shared
cache seat, disclosed in the bench docs, not AGENTS.md's canonical build
location; `PROFILE =
{"type":"external","model":"<id>"}`, key resolved from `OPENROUTER_API_KEY`
env only — never persisted):

- `external:mongodb/voyage-code-4` — Voyage AI (MongoDB distribution) via
  OpenRouter, **1024-d** (live-probed; NOT the 2048 marketing figure),
  $0.00000012/tok.
- `external:qwen/qwen3-embedding-8b` — Qwen via OpenRouter, **4096-d**,
  $0.00000001/tok.

Pre-flight spend estimate **$0.0100 combined** (exact fixture char counts
136,876/model at 0.28 tok/char) vs the owner's **$0.25 cap**; smoke probes (5-6
tokens, ~$0.0000007) confirmed both IDs + dims before any batch. Runs executed
2026-11-30 ~22:58-23:03 ET (build 3m42s warm, 4 runs ~5 min total, actual spend
under the estimate). MEASURED, against the binding OD-2 bars (FP ≤ 0.05 AND
hit@2 ≥ 0.44 raw / 0.57 instr1):

- `external:qwen/qwen3-embedding-8b` raw: floor 0.69, hit@2 0.60, FP 0.05 —
  **PASS** → row landed (0.69).
- `external:qwen/qwen3-embedding-8b:instr1`: floor 0.63, hit@2 0.70, FP 0.04 —
  **PASS** → row landed (0.63).
- `external:mongodb/voyage-code-4` raw: floor 0.60, hit@2 0.44, FP 0.05 — at
  the raw bar (exactly 0.44), passes.
- `external:mongodb/voyage-code-4:instr1`: floor 0.72, hit@2 0.44, FP 0.05 —
  **MISSES the 0.57 instr1 bar**.

**Voyage-code-4 = STOP per §6/E6:** partial pass (raw passes, instr1 misses) is
a stop. NO voyage rows are landed; both full sweep tables are recorded in
`docs/benchmarks/2026-11-30-wisdom-gate-external-mongodb-voyage-code-4{,-instr1}.md`
and its freeze dirs are committed as evidence. A raw-only voyage pair would
leave every instr1-stamped deposit unrecallable (§6 consequence), so nothing
ships without the owner's written approval. The measured instr1 0.44 equals the
qwen3 RAW bar — consistent with the instruction prefix being a FOREIGN prompt
for voyage-code-4 (§4.4 model-path property), unlike the qwen3 family where it
is native.

**Voyage-code-4 RESOLVED — owner ruling (a), 2026-12-01 (msg
`1577268136477204552`, thread 1576792477128589464):** `mongodb/voyage-code-4`
stays uncalibrated — NO floor rows added; its freeze vectors and bench records
stay committed as empirical evidence only. Voyage hit **0.44** on BOTH schemes
(**0.00 lift** from the `instr1` text prefix, failing the 0.57 instr1 bar),
indicating Voyage expects native asymmetric `input_type` (`query`/`document`)
handling rather than `instr1`'s inline instruction prefix. Shipping a raw-only
**0.60** row is **rejected per §6/E6** because instr1-stamped deposits would be
unrecallable under that profile. Option (c) — a provider-native asymmetric
query/document scheme — stays **deferred to backlog** unless demand arises;
`local:nomic-embed-code[:instr1]` remains tracked separately pending the
macbook-01 Ollama run (issue **#415**). PR #417 ships with the passing
qwen3-embedding-8b pair (0.69 raw / 0.63 instr1) plus the §9 OD-4 guarantee
amendment (E7 ruling (a)).

Also landed in this PR's commit: the §9 OD-4 guarantee sentence amended per the
E7 ruling (a) (operator contract — see E7 RESOLVED), which the E6 E7-GATE
bullet required to land with rows (satisfied: it is model-agnostic and covers
the external raw rows landed here). Fixture sha256s are byte-identical to the
2026-10-07 qwen3-4b run (fixtures unchanged since). The default-profile
deliverable (`local:nomic-embed-code[:instr1]`) is NOT landed — deferred to
issue **#415** (blocked on the macbook-01 LaunchAgent bounce); E6's None-assert
flips and the mutation-pin obligation stay OPEN, tracked there. Freeze dirs
follow `freeze_dir_for`'s sanitized-key convention:
`external_mongodb_voyage-code-4{,_instr1}`, `external_qwen_qwen3-embedding-8b{,_instr1}`.
Two freeze-replay test fns landed for the qwen3-8b rows (voyage has no rows →
no replay fns, per E6's rows-justified-by-snapshots symmetry). LEDGER: the
in-PR LEDGER was deleted at cleanup (E6); this Errata is the durable record —
nothing was written to a LEDGER file.

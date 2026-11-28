# Local embedder calibration floors (CT #356, lane 3)

**Status:** Draft

**Authority:** INTENT.md rule 7 and "How changes are made" step 4. Owner ruling
2026-11-26 (issue #356 comment) settles the approach. This spec does not reopen it.

## 1. Problem

A default CT install abstains on every recall query, and it does so silently.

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
- Neither `ct doctor` (`src-tauri/src/doctor/mod.rs:27-150`) nor `ct status`
  (`tools/src/bin/ct.rs:1149`) reports this state.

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

## 2. Requirements

1. The floor table must contain calibrated rows for the default local embedder.
2. A floor must exist only if a recorded calibration run meets the gate in section 6.
3. The floor lookup must key on the exact string `gate_floor` receives. No fuzzy
   or prefix model match is allowed.
4. The gate must never apply a floor to vectors of another scheme or dimension.
5. `ct doctor` must warn when the active embedder has no floor.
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

OD-2 records one open input: the engine repo's `packages/benchmarks/` corpus was not
readable from this lane's sandbox. The author did not verify whether it adds
LongMemEval fixtures. Section 9 covers this.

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
  --freeze src-tauri/tests/fixtures/wisdom_gate_local_nomic_embed_code

"$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme instr1 \
  --freeze src-tauri/tests/fixtures/wisdom_gate_local_nomic_embed_code_instr1
```

The tool does the following:

1. It embeds facts with `doc_text_for_scheme` and probes with
   `query_text_for_scheme` (`tools/src/bin/calibrate_wisdom_gate.rs:130-143`).
2. It stamps the scratch rows with the scheme (`:153-164`).
3. It sweeps floors 0.20 to 0.90 through `wisdom_match_with_floor` (`:168-181`).
4. It picks the floor with the highest hit@2 where the FP rate is at most 0.05.
   Ties go to the higher floor (`:31`, `:191-193`).
5. It exits with an error if no floor meets the FP bound (`:195-197`).
   It prints the key to register on stderr (`:211-215`).

The freeze directory name must follow the rule in
`src-tauri/tests/wisdom_gate_bench.rs` (section 5 below).

### 4.3 Gate families: go or no-go for this model

| Family | Key form | Verdict | Reason |
| --- | --- | --- | --- |
| Plain | `local:nomic-embed-code[:instr1]` | **GO** | `calibrate_wisdom_gate` needs only fixtures and a real embedder. |
| Two-stage | `…:two-stage:chunk-hop` | **NO-GO** | `calibrate_two_stage` runs against the live brain, and refuses below 100% candidate coverage (`tools/src/bin/calibrate_two_stage.rs:1-37`). The brain would need re-embedding under this model. INTENT step 5 forbids touching the live brain. |
| Activity | `…:activity:two-stage:restricted-cosine` | **NO-GO** | It uses the same live-brain harness and a mixed-provenance pool (`src-tauri/src/wisdom_match.rs:108-131`). |

The owner's 2026-11-28 directive says to cover those families only if the method
supports them. It does not. Two-stage and activity floors for `local:` keys stay
absent. The code treats an absent composite floor as the single-stage fallback
(`src-tauri/src/wisdom_match.rs:178-182`, cell-1 fallback). The spec does not
change that path. A later lane may calibrate them on a scratch brain that is embedded
with this model.

### 4.4 Record document

The lane must add `docs/benchmarks/<run-date>-wisdom-gate-local-nomic-embed-code.md`
and, for the instruction scheme, a `-instr1` twin. Follow
`docs/benchmarks/2026-10-07-wisdom-gate-qwen3-embedding-4b.md`. Each record needs
these sections:

1. What ran: the exact commands from section 4.2.
2. Environment: Ollama version, model digest, vector dimension, machine, fixture
   sha256 values (the tool prints them as `facts_sha256` and `probes_sha256`).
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
for every table key (`:78-86`) and a snapshot match per floor (`:156`). The new rows
must satisfy it. The implementer must read its key-to-directory mapping before naming
the freeze directories, and must adapt the names from section 4.2 if the mapping differs.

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
the lane must not ship a floor with a hit@2 below the qwen3 raw bar of 0.44 without
the owner's written approval.

**Stop rule.** If no floor meets FP at most 0.05 and the hit@2 bar, the lane must stop.
It must report the sweep tables to the owner. It must not add a row.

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

### 7.2 What does not exist

The `embed_scheme` stamp records the text scheme, not the model. A vault that changes
its embed model, and keeps the scheme `raw`, has old and new vectors under one stamp.
The scheme filter does not separate them. Only the dimension check does. It protects
only when the two models differ in vector size.

### 7.3 Requirement

The lane must keep the existing guard unchanged for scheme transitions. The lane
must not apply a `local:` floor to vectors of an unknown model. The spec leaves the
mechanism for the model gap to the owner (OD-3). The recommended choice is **no code
change in this lane**. The reason: the floor for a key applies to the profile that
embeds the query. A mixed-model vault is a defect in the re-embed workflow, not in
the floor table. The doctor warning (section 8) and a recorded known gap cover it.
The alternative is a new `embed_model` stamp column. That is a schema migration and
needs its own spec.

## 8. Doctor and status warning

### 8.1 Trigger

The check warns when all of these hold:

1. `config.json` loads.
2. The active profile resolves. The check must use
   `BrainConfig::load_lenient` and `report.config.embed_profile`, as the doctor does
   today (`src-tauri/src/doctor/mod.rs:48`, `:133`). When the key is absent, it must
   resolve to `EmbedProfile::default()`, like `get_embed_profile`
   (`src-tauri/src/vault/config.rs:97-119`).
3. Neither `gate_floor(&gate_model_key(profile, None))` nor
   `gate_floor(&gate_model_key_for_scheme(profile, None, scheme))` has a row. The
   `scheme` is the brain's active read scheme. When the brain has no readable scheme
   (no `brain.db`, or a pre-V27 table), the check must test the `raw` key only.
4. `CURATED_EMBED_STUB` is unset. The stub has its own test floors.

### 8.2 Text

The doctor must print exactly:

```
WARNING: embed model "<gate key>" has no calibrated wisdom floor — recall will abstain on every query. See docs/benchmarks/ for calibrated models.
```

`<gate key>` is the scheme-suffixed key from 8.1 step 3. The warning does not change
the doctor exit code. It does not print credential material.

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
`embed_profile`. This spec does not fix it. The new check reads the same config
source that the brain uses, so it stays consistent with brain-config reality.

## 9. Open decisions for the owner

- **OD-1: model identity.** The brief says "fastembed default". The code default is
  Ollama `nomic-embed-code`. The spec calibrates `local:nomic-embed-code`. Confirm
  this is the intended model. If the owner wants MiniLM, the work needs a new
  `EmbedProfile` variant and a new spec.
- **OD-2: hit-rate minimum and corpus.** INTENT gives no hit-rate number. Set one.
  Also confirm whether the engine repo's `packages/benchmarks/` adds a LongMemEval
  corpus beyond the 200-probe fixture. The lane's sandbox could not read that path.
- **OD-3: model-mix guard.** Section 7.3 recommends no code change. Confirm.

AGENTS.md says to stop and ask when the spec does not answer a question. These three
decisions block the `Reviewed` status.

## 10. Test plan

Unit tests (CI):

1. **Exact-key lookup.** `gate_floor("local:nomic-embed-code")` returns the calibrated
   value. `gate_floor("local:nomic-embed-code:latest")`,
   `gate_floor("local:nomic-embed")` and an upper-case variant return `None`.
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
   A config with no `embed_profile` key resolves to the default. A stub run prints none.
6. **Status.** `ct status --json` carries `wisdom_floor` in both states.
7. **Existing tests.** `wisdom_gate_bench` and the reader inventory must pass.

The calibration run itself is a recorded artifact. It is **not** a CI test. It needs a
live Ollama and takes minutes. CI replays only the frozen vectors, as it does for qwen3.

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
- `src-tauri/tests/wisdom_gate_bench.rs`: only if the freeze-dir mapping needs it.
- `src-tauri/tests/fixtures/wisdom_gate_local_nomic_embed_code/` and its `instr1`
  twin: frozen vectors and `expected.json`.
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
- **Calibrate two-stage and activity on the live brain.** INTENT step 5 forbids it.

## Errata

None yet. The implementation PR records the measured calibration numbers here.

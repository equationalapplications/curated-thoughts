# Wisdom gate calibration — `external:qwen/qwen3-embedding-8b` (2026-11-30, Task 6 OpenRouter substitution pass)

Spec: `specs/2026-11-28-embedder-calibration-floors/spec.md` §4.2/§4.4; owner rulings in Errata E9/E7 (PR-#408 follow-up). Executed by the Lane 3 SDD controller session (thread 1576792477128589464).

## What ran

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
cargo build --release --manifest-path tools/Cargo.toml --bin calibrate_wisdom_gate
PROFILE='{"type":"external","model":"qwen/qwen3-embedding-8b"}'
  "$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme raw \
  --freeze src-tauri/tests/fixtures/wisdom_gate_bench/external_qwen_qwen3-embedding-8b
```

> Build-cache note: `/mnt/kv-work/build/cargo/curated-thoughts` is this lane machine's shared cache seat (heavy-build procedure, 2026-11-30). Per AGENTS.md (Disk storage), reruns must use the canonical absolute `CARGO_TARGET_DIR=<repo-root>/.cargo-shared-target`.
>
> Addendum (2026-12-14, CodeRabbit fold on #495): reruns from a git worktree must use the shared machine cache `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (AGENTS.md Disk storage — worktree lanes build into the SHARED machine cache); the `<repo-root>/.cargo-shared-target` path in the note above applies to the primary clone only.

## Environment

- **Embedder:** Qwen (Alibaba) via OpenRouter, model id `qwen/qwen3-embedding-8b`, **4096-d** (verified from the frozen vectors: 4096), pricing $0.00000001/tok (OpenRouter catalog).
- **Profile:** `{"type":"external","model":"<id>"}` — `base_url` defaults to `https://openrouter.ai/api/v1`; API key from the `OPENROUTER_API_KEY` **environment variable only** (never persisted to any file, fixture, or committed artifact).
- **Run completed:** ~2026-11-30T23:01:10-05:00 ET (freeze-file mtime; ThinkPad kv-thinkpad-t420-ubuntu, Ubuntu; embeddings via OpenRouter HTTPS; scratch brain in a temp dir — no live brain involved).
- **Fixtures:** 100 facts, 200 probes (100 relevant / 100 irrelevant) — identical files to the 2026-10-07 qwen3-embedding-4b run:
  - `facts.jsonl` sha256 `63c0349c8d95902769b50d9635c933108f33cfbc451fba3ae24caac714533f51`
  - `probes.jsonl` sha256 `6124b38562c5c6340a769b242bfa781397ffde7549d5ea78074af2f226a00ac1`
- **Scheme text paths:** `doc_text_for_scheme` raw = `title\n\nbody`; `query_text_for_scheme` raw = verbatim probe text (no prefix).
- **Model-path property:** OpenRouter returns one vector per input text directly — no per-subchunk re-aggregation (contrast: Ollama re-aggregates subchunk embeddings, spec §4.4).

## Sweep (floor on raw cosine → hit@2, FP rate)

```
floor  hit@2  fp_rate
0.20   0.980   1.000
0.21   0.980   1.000
0.22   0.980   1.000
0.23   0.980   1.000
0.24   0.980   1.000
0.25   0.980   1.000
0.26   0.980   1.000
0.27   0.980   1.000
0.28   0.980   1.000
0.29   0.980   0.990
0.30   0.980   0.980
0.31   0.980   0.980
0.32   0.980   0.950
0.33   0.980   0.950
0.34   0.980   0.940
0.35   0.980   0.930
0.36   0.980   0.870
0.37   0.980   0.830
0.38   0.980   0.790
0.39   0.980   0.760
0.40   0.980   0.720
0.41   0.980   0.670
0.42   0.980   0.640
0.43   0.980   0.590
0.44   0.980   0.580
0.45   0.980   0.580
0.46   0.980   0.520
0.47   0.980   0.500
0.48   0.980   0.470
0.49   0.970   0.450
0.50   0.970   0.440
0.51   0.970   0.420
0.52   0.970   0.420
0.53   0.970   0.390
0.54   0.960   0.380
0.55   0.950   0.350
0.56   0.930   0.320
0.57   0.910   0.310
0.58   0.890   0.300
0.59   0.890   0.250
0.60   0.880   0.220
0.61   0.870   0.210
0.62   0.870   0.200
0.63   0.840   0.150
0.64   0.770   0.130
0.65   0.740   0.120
0.66   0.690   0.110
0.67   0.680   0.090
0.68   0.660   0.060
0.69   0.600   0.050
0.70   0.550   0.040
0.71   0.500   0.040
0.72   0.460   0.020
0.73   0.360   0.020
0.74   0.320   0.020
0.75   0.240   0.020
0.76   0.210   0.010
0.77   0.150   0.010
0.78   0.120   0.010
0.79   0.090   0.010
0.80   0.060   0.010
0.81   0.050   0.010
0.82   0.020   0.010
0.83   0.020   0.000
0.84   0.020   0.000
0.85   0.000   0.000
0.86   0.000   0.000
0.87   0.000   0.000
0.88   0.000   0.000
0.89   0.000   0.000
0.90   0.000   0.000
```

## Result

**RESULT: PASS** — chosen floor, hit@2, FP vs the OD-2 bars (FP ≤ 0.05 AND hit@2 ≥ 0.44 for raw):
- Chosen floor **0.69**, hit@2 **0.60**, FP **0.05** (n=100 relevant, 100 irrelevant). FP sits exactly on the ≤ 0.05 bar — with n=100 one probe moves FP by 0.01, so margin is zero (same shape as the 4b raw row).
- qwen3-embedding-4b reference bars: 0.44 raw / 0.57 instr1 (`wisdom_match.rs` qwen3-4b rows, 2026-10-07).
- **WISDOM_GATE_FLOORS row landed:** `("external:qwen/qwen3-embedding-8b", 0.69)` with dated comment.
- **Operator contract (Errata E7, RESOLVED):** with this raw row landed, a never-activated brain on `qwen/qwen3-embedding-8b` gets a QUIET doctor while recall still abstains — instr1-stamped deposits become recallable only after the brain's instr1 scheme is activated (`activate_instr1`).

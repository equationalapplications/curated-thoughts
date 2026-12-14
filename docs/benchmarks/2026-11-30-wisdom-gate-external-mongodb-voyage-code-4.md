# Wisdom gate calibration — `external:mongodb/voyage-code-4` (2026-11-30, Task 6 OpenRouter substitution pass)

Spec: `specs/2026-11-28-embedder-calibration-floors/spec.md` §4.2/§4.4; owner rulings in Errata E9/E7 (PR-#408 follow-up). Executed by the Lane 3 SDD controller session (thread 1576792477128589464).

## What ran

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
cargo build --release --manifest-path tools/Cargo.toml --bin calibrate_wisdom_gate
PROFILE='{"type":"external","model":"mongodb/voyage-code-4"}'
  "$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme raw \
  --freeze src-tauri/tests/fixtures/wisdom_gate_bench/external_mongodb_voyage-code-4
```

> Build-cache note: `/mnt/kv-work/build/cargo/curated-thoughts` is this lane machine's shared cache seat (heavy-build procedure, 2026-11-30). Per AGENTS.md (Disk storage), reruns must use the canonical absolute `CARGO_TARGET_DIR=<repo-root>/.cargo-shared-target`.
>
> Addendum (2026-12-14, CodeRabbit fold on #495): reruns from a git worktree must use the shared machine cache `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (AGENTS.md Disk storage — worktree lanes build into the SHARED machine cache); the `<repo-root>/.cargo-shared-target` path in the note above applies to the primary clone only.

## Environment

- **Embedder:** Voyage AI (MongoDB distribution) via OpenRouter, model id `mongodb/voyage-code-4`, **1024-d** (verified from the frozen vectors: 1024), pricing $0.00000012/tok (OpenRouter catalog).
- **Profile:** `{"type":"external","model":"<id>"}` — `base_url` defaults to `https://openrouter.ai/api/v1`; API key from the `OPENROUTER_API_KEY` **environment variable only** (never persisted to any file, fixture, or committed artifact).
- **Run completed:** ~2026-11-30T22:58:44-05:00 ET (freeze-file mtime; ThinkPad kv-thinkpad-t420-ubuntu, Ubuntu; embeddings via OpenRouter HTTPS; scratch brain in a temp dir — no live brain involved).
- **Fixtures:** 100 facts, 200 probes (100 relevant / 100 irrelevant) — identical files to the 2026-10-07 qwen3-embedding-4b run:
  - `facts.jsonl` sha256 `63c0349c8d95902769b50d9635c933108f33cfbc451fba3ae24caac714533f51`
  - `probes.jsonl` sha256 `6124b38562c5c6340a769b242bfa781397ffde7549d5ea78074af2f226a00ac1`
- **Scheme text paths:** `doc_text_for_scheme` raw = `title\n\nbody`; `query_text_for_scheme` raw = verbatim probe text (no prefix).
- **Model-path property:** OpenRouter returns one vector per input text directly — no per-subchunk re-aggregation (contrast: Ollama re-aggregates subchunk embeddings, spec §4.4).

## Sweep (floor on raw cosine → hit@2, FP rate)

```
floor  hit@2  fp_rate
0.20   0.910   0.940
0.21   0.910   0.930
0.22   0.910   0.920
0.23   0.910   0.890
0.24   0.910   0.850
0.25   0.910   0.830
0.26   0.910   0.790
0.27   0.910   0.740
0.28   0.910   0.710
0.29   0.910   0.640
0.30   0.910   0.590
0.31   0.900   0.580
0.32   0.900   0.550
0.33   0.890   0.540
0.34   0.880   0.510
0.35   0.880   0.500
0.36   0.880   0.490
0.37   0.880   0.460
0.38   0.880   0.440
0.39   0.870   0.430
0.40   0.870   0.430
0.41   0.870   0.410
0.42   0.860   0.390
0.43   0.830   0.320
0.44   0.820   0.300
0.45   0.810   0.270
0.46   0.810   0.260
0.47   0.780   0.240
0.48   0.780   0.240
0.49   0.730   0.240
0.50   0.720   0.210
0.51   0.690   0.190
0.52   0.680   0.180
0.53   0.680   0.130
0.54   0.660   0.110
0.55   0.630   0.090
0.56   0.590   0.080
0.57   0.530   0.080
0.58   0.500   0.070
0.59   0.490   0.060
0.60   0.440   0.050
0.61   0.420   0.040
0.62   0.390   0.040
0.63   0.350   0.040
0.64   0.310   0.040
0.65   0.280   0.030
0.66   0.260   0.030
0.67   0.220   0.030
0.68   0.190   0.030
0.69   0.180   0.030
0.70   0.160   0.020
0.71   0.150   0.020
0.72   0.140   0.020
0.73   0.130   0.020
0.74   0.110   0.010
0.75   0.080   0.010
0.76   0.070   0.010
0.77   0.060   0.010
0.78   0.060   0.010
0.79   0.050   0.010
0.80   0.030   0.010
0.81   0.020   0.010
0.82   0.020   0.010
0.83   0.020   0.010
0.84   0.010   0.010
0.85   0.000   0.000
0.86   0.000   0.000
0.87   0.000   0.000
0.88   0.000   0.000
0.89   0.000   0.000
0.90   0.000   0.000
```

## Result

**RESULT: STOP (OD-2 bar miss on the paired scheme)** — raw met its bar exactly, but the paired instr1 scheme missed, so per spec §6/Errata E6 this is a stop:
- Chosen floor **0.60**, hit@2 **0.44**, FP **0.05** (n=100 relevant, 100 irrelevant). Note: hit@2 0.44 sits exactly at the raw bar and FP exactly at the ≤ 0.05 bar — with n=100 one probe moves FP by 0.01, so margin is zero.
- qwen3-embedding-4b reference bars: 0.44 raw / 0.57 instr1 (`wisdom_match.rs` qwen3-4b rows, 2026-10-07).
- **NO row landed** (partial pass = stop per spec §6/Errata E6): the paired instr1 run missed its 0.57 bar (`2026-11-30-wisdom-gate-external-mongodb-voyage-code-4-instr1.md`), and a raw-only pair would leave every instr1-stamped deposit unrecallable (§6 consequence). The committed freeze dir (`src-tauri/tests/fixtures/wisdom_gate_bench/external_mongodb_voyage-code-4/`) is evidence ONLY — NOT a floor source. Owner ruled 2026-12-01 (msg `1577268136477204552`): voyage-code-4 stays uncalibrated — NO rows; freeze dir + bench records kept as evidence (Errata E9, RESOLVED).
- **Operator contract (Errata E7, RESOLVED):** a landed floor row quiets the doctor warning on never-activated brains while recall still abstains — instr1-stamped deposits become recallable only after the brain's instr1 scheme is activated (`activate_instr1`). The qwen3-8b rows land under this contract; voyage lands none, so no voyage profile reaches the gate at all.

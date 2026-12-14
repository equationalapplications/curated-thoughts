# Wisdom gate calibration — `external:qwen/qwen3-embedding-8b:instr1` (2026-11-30, Task 6 OpenRouter substitution pass)

Spec: `specs/2026-11-28-embedder-calibration-floors/spec.md` §4.2/§4.4; owner rulings in Errata E9/E7 (PR-#408 follow-up). Executed by the Lane 3 SDD controller session (thread 1576792477128589464).

## What ran

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
cargo build --release --manifest-path tools/Cargo.toml --bin calibrate_wisdom_gate
PROFILE='{"type":"external","model":"qwen/qwen3-embedding-8b"}'
  "$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme instr1 \
  --freeze src-tauri/tests/fixtures/wisdom_gate_bench/external_qwen_qwen3-embedding-8b_instr1
```

> Build-cache note: `/mnt/kv-work/build/cargo/curated-thoughts` is this lane machine's shared cache seat (heavy-build procedure, 2026-11-30). Per AGENTS.md (Disk storage), reruns must use the canonical absolute `CARGO_TARGET_DIR=<repo-root>/.cargo-shared-target`.
>
> Addendum (2026-12-14, CodeRabbit fold on #495): reruns from a git worktree must use the shared machine cache `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (AGENTS.md Disk storage — worktree lanes build into the SHARED machine cache); the `<repo-root>/.cargo-shared-target` path in the note above applies to the primary clone only.

## Environment

- **Embedder:** Qwen (Alibaba) via OpenRouter, model id `qwen/qwen3-embedding-8b`, **4096-d** (verified from the frozen vectors: 4096), pricing $0.00000001/tok (OpenRouter catalog).
- **Profile:** `{"type":"external","model":"<id>"}` — `base_url` defaults to `https://openrouter.ai/api/v1`; API key from the `OPENROUTER_API_KEY` **environment variable only** (never persisted to any file, fixture, or committed artifact).
- **Run completed:** ~2026-11-30T23:03:11-05:00 ET (freeze-file mtime; ThinkPad kv-thinkpad-t420-ubuntu, Ubuntu; embeddings via OpenRouter HTTPS; scratch brain in a temp dir — no live brain involved).
- **Fixtures:** 100 facts, 200 probes (100 relevant / 100 irrelevant) — identical files to the 2026-10-07 qwen3-embedding-4b run:
  - `facts.jsonl` sha256 `63c0349c8d95902769b50d9635c933108f33cfbc451fba3ae24caac714533f51`
  - `probes.jsonl` sha256 `6124b38562c5c6340a769b242bfa781397ffde7549d5ea78074af2f226a00ac1`
- **Scheme text paths (instr1):** the byte-exact `QUERY_INSTRUCTION_PREFIX` is prepended to BOTH sides — doc: `Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:{title}\n\n{body}`, query: `Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:{query}` (`src-tauri/src/embed_scheme.rs`).
- **Model-path property:** this instruction is Qwen3's native query-instruction format. No per-subchunk re-aggregation (external path).

## Sweep (floor on raw cosine → hit@2, FP rate)

```
floor  hit@2  fp_rate
0.20   0.970   1.000
0.21   0.970   1.000
0.22   0.970   1.000
0.23   0.970   1.000
0.24   0.970   1.000
0.25   0.970   1.000
0.26   0.970   1.000
0.27   0.970   1.000
0.28   0.970   1.000
0.29   0.970   0.980
0.30   0.970   0.950
0.31   0.970   0.920
0.32   0.970   0.890
0.33   0.970   0.820
0.34   0.970   0.730
0.35   0.970   0.690
0.36   0.970   0.640
0.37   0.970   0.640
0.38   0.970   0.610
0.39   0.970   0.580
0.40   0.970   0.550
0.41   0.970   0.530
0.42   0.970   0.500
0.43   0.970   0.470
0.44   0.970   0.450
0.45   0.960   0.440
0.46   0.960   0.420
0.47   0.960   0.390
0.48   0.960   0.370
0.49   0.950   0.310
0.50   0.940   0.280
0.51   0.940   0.260
0.52   0.930   0.250
0.53   0.920   0.230
0.54   0.900   0.220
0.55   0.890   0.190
0.56   0.880   0.170
0.57   0.870   0.120
0.58   0.860   0.120
0.59   0.860   0.110
0.60   0.850   0.100
0.61   0.780   0.070
0.62   0.750   0.060
0.63   0.700   0.040
0.64   0.600   0.040
0.65   0.570   0.040
0.66   0.520   0.030
0.67   0.470   0.030
0.68   0.410   0.020
0.69   0.370   0.020
0.70   0.290   0.020
0.71   0.280   0.020
0.72   0.240   0.010
0.73   0.200   0.010
0.74   0.160   0.010
0.75   0.140   0.010
0.76   0.100   0.010
0.77   0.090   0.010
0.78   0.060   0.010
0.79   0.040   0.010
0.80   0.010   0.010
0.81   0.010   0.000
0.82   0.000   0.000
0.83   0.000   0.000
0.84   0.000   0.000
0.85   0.000   0.000
0.86   0.000   0.000
0.87   0.000   0.000
0.88   0.000   0.000
0.89   0.000   0.000
0.90   0.000   0.000
```

## Result

**RESULT: PASS** — chosen floor, hit@2, FP vs the OD-2 bars (FP ≤ 0.05 AND hit@2 ≥ 0.57 for instr1):
- Chosen floor **0.63**, hit@2 **0.70**, FP **0.04** (n=100 relevant, 100 irrelevant).
- qwen3-embedding-4b reference bars: 0.44 raw / 0.57 instr1 (`wisdom_match.rs` qwen3-4b rows, 2026-10-07).
- **WISDOM_GATE_FLOORS row landed:** `("external:qwen/qwen3-embedding-8b:instr1", 0.63)` with dated comment.

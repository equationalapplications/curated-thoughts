# Wisdom gate calibration — `external:mongodb/voyage-code-4:instr1` (2026-11-30, Task 6 OpenRouter substitution pass)

Spec: `specs/2026-11-28-embedder-calibration-floors/spec.md` §4.2/§4.4; owner rulings in Errata E9/E7 (PR-#408 follow-up). Executed by the Lane 3 SDD controller session (thread 1576792477128589464).

## What ran

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
cargo build --release --manifest-path tools/Cargo.toml --bin calibrate_wisdom_gate
PROFILE='{"type":"external","model":"mongodb/voyage-code-4"}'
  "$CARGO_TARGET_DIR/release/calibrate_wisdom_gate" \
  --facts src-tauri/tests/fixtures/wisdom_gate/facts.jsonl \
  --probes src-tauri/tests/fixtures/wisdom_gate/probes.jsonl \
  --profile "$PROFILE" --scheme instr1 \
  --freeze src-tauri/tests/fixtures/wisdom_gate_bench/external_mongodb_voyage-code-4_instr1
```

> Build-cache note: `/mnt/kv-work/build/cargo/curated-thoughts` is this lane machine's shared cache seat (heavy-build procedure, 2026-11-30). Per AGENTS.md (Disk storage), reruns must use the canonical absolute `CARGO_TARGET_DIR=<repo-root>/.cargo-shared-target`.
>
> Addendum (2026-12-14, CodeRabbit fold on #495): reruns from a git worktree must use the shared machine cache `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (AGENTS.md Disk storage — worktree lanes build into the SHARED machine cache); the `<repo-root>/.cargo-shared-target` path in the note above applies to the primary clone only.

## Environment

- **Embedder:** Voyage AI (MongoDB distribution) via OpenRouter, model id `mongodb/voyage-code-4`, **1024-d** (verified from the frozen vectors: 1024), pricing $0.00000012/tok (OpenRouter catalog).
- **Profile:** `{"type":"external","model":"<id>"}` — `base_url` defaults to `https://openrouter.ai/api/v1`; API key from the `OPENROUTER_API_KEY` **environment variable only** (never persisted to any file, fixture, or committed artifact).
- **Run completed:** ~2026-11-30T22:59:04-05:00 ET (freeze-file mtime; ThinkPad kv-thinkpad-t420-ubuntu, Ubuntu; embeddings via OpenRouter HTTPS; scratch brain in a temp dir — no live brain involved).
- **Fixtures:** 100 facts, 200 probes (100 relevant / 100 irrelevant) — identical files to the 2026-10-07 qwen3-embedding-4b run:
  - `facts.jsonl` sha256 `63c0349c8d95902769b50d9635c933108f33cfbc451fba3ae24caac714533f51`
  - `probes.jsonl` sha256 `6124b38562c5c6340a769b242bfa781397ffde7549d5ea78074af2f226a00ac1`
- **Scheme text paths (instr1):** the byte-exact `QUERY_INSTRUCTION_PREFIX` is prepended to BOTH sides — doc: `Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:{title}\n\n{body}`, query: `Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:{query}` (`src-tauri/src/embed_scheme.rs`).
- **Model-path property:** this instruction is Qwen3's native query-instruction format; for voyage-code-4 it is a FOREIGN prompt (measured as such). No per-subchunk re-aggregation (external path).

## Sweep (floor on raw cosine → hit@2, FP rate)

```
floor  hit@2  fp_rate
0.20   0.960   1.000
0.21   0.960   1.000
0.22   0.960   1.000
0.23   0.960   0.980
0.24   0.960   0.970
0.25   0.960   0.930
0.26   0.960   0.920
0.27   0.960   0.890
0.28   0.960   0.840
0.29   0.960   0.820
0.30   0.960   0.820
0.31   0.960   0.790
0.32   0.960   0.760
0.33   0.960   0.760
0.34   0.960   0.750
0.35   0.960   0.730
0.36   0.960   0.680
0.37   0.960   0.670
0.38   0.960   0.660
0.39   0.960   0.640
0.40   0.960   0.590
0.41   0.950   0.580
0.42   0.950   0.560
0.43   0.940   0.540
0.44   0.940   0.540
0.45   0.930   0.540
0.46   0.930   0.480
0.47   0.920   0.450
0.48   0.920   0.450
0.49   0.910   0.440
0.50   0.910   0.410
0.51   0.910   0.410
0.52   0.900   0.380
0.53   0.880   0.360
0.54   0.880   0.340
0.55   0.870   0.280
0.56   0.860   0.240
0.57   0.860   0.240
0.58   0.860   0.190
0.59   0.850   0.190
0.60   0.830   0.180
0.61   0.820   0.150
0.62   0.780   0.150
0.63   0.760   0.120
0.64   0.730   0.100
0.65   0.690   0.100
0.66   0.650   0.090
0.67   0.620   0.070
0.68   0.590   0.060
0.69   0.560   0.060
0.70   0.490   0.060
0.71   0.470   0.060
0.72   0.440   0.050
0.73   0.400   0.040
0.74   0.330   0.030
0.75   0.300   0.020
0.76   0.270   0.010
0.77   0.240   0.010
0.78   0.170   0.010
0.79   0.140   0.010
0.80   0.130   0.010
0.81   0.110   0.010
0.82   0.050   0.010
0.83   0.040   0.010
0.84   0.020   0.010
0.85   0.010   0.010
0.86   0.010   0.010
0.87   0.000   0.010
0.88   0.000   0.000
0.89   0.000   0.000
0.90   0.000   0.000
```

## Result

**RESULT: STOP (OD-2 bar MISS)** — hit@2 0.44 < 0.57 instr1 bar (FP 0.05 is within bound):
- Chosen floor **0.72**, hit@2 **0.44**, FP **0.05** (n=100 relevant, 100 irrelevant).
- qwen3-embedding-4b reference bars: 0.44 raw / 0.57 instr1 (`wisdom_match.rs` qwen3-4b rows, 2026-10-07).
- **NO row landed** (partial pass = stop per spec §6/Errata E6): the raw scheme passed at its bar but this scheme missed, and a raw-only pair would leave every instr1-stamped deposit unrecallable. Freeze dir committed as evidence. Owner ruled 2026-12-01 (msg `1577268136477204552`): voyage-code-4 stays uncalibrated — NO rows; freeze dir + bench records kept as evidence (Errata E9, RESOLVED).

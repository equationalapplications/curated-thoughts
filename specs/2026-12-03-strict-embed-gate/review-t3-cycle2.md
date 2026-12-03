# T3 cycle 2 (full review) — findings and controller dispositions

Reviewer: opus/high, doc mode, session f92843a2-b435-4917-84d7-bee5ddae2a0f, $2.22 of $7 cap, 51 turns.
Verdict: REQUEST CHANGES. Controller adjudication: **every finding REAL; zero false positives.** All folded in rev 3 (same commit as this file).

## Changed text since your last review (rev 2 → rev 3)

- **B1 (REAL — premise verified: startup spawns directly at `lib.rs:4858-4867`; `spawn_outbox_worker_if_configured` has only the two `switch_vault` callers).** W8.4 rewritten: the gate lives in `spawn_postgres_worker` (the chokepoint all three spawn paths share — startup block, `switch_vault` path, `start_outbox_worker` command). All three sites named in W8.4 item 1 and survey row 13. W8.2 item 7 adds the startup-path case.
- **M1 (REAL).** New W8.4 item 3: a privacy stop must NOT emit `outbox-worker-stopped`; "configured" split from "worker running" so writes under Strict keep queuing pending rows. New AC8.6.
- **M2 (REAL — `vectors[pos]` panic loop verified at `pipeline/mod.rs:1210-1212`).** W4.1: gated branch keeps `vector_of` empty; loop skipped.
- **M3 (REAL).** New W3 item 7: MCP surface text = constant + hint suffix; AC5.2 is now `starts_with`; exact-string predicates stay on the raw Rust error (AC3.3).
- **M4 (REAL — hard-coded model verified at `embedder/mod.rs:260-263`).** W8.5 item 3 rewritten: pin cache via explicit `with_cache_dir` under the brain dir (probe and loader share the path constant); refusal-before-`TextEmbedding::try_new` is the AC8.4 proof (listener assertion dropped); cold-cache refusal surfaces via `embed-init-error` + W5/G2; W6 copy names the degraded recovery.
- **M5 (REAL — `llama_server_release_url` pre-gate failure verified at `inference/mod.rs:663`).** W8.5 items 1–2 rewritten: stable constant + prefix predicate defined in the spec; gate is an `AppHandle`-free helper called FIRST in each command, before the URL check; tests target the helper.
- **M6 (REAL).** DD1 AMENDED: Local arm gated under Strict when the resolved host is non-loopback; rows 9–12 annotated "loopback by default"; the generation Sidecar residual (`OLLAMA_BASE_URL`, `synthesis.rs:325`, PR #434 territory) is a flagged KNOWN RESIDUAL for the owner spec gate (W7 item 3) — NOT silently accepted.
- **n1 (REAL — verified `:1326`).** Evidence-table row 2 cite fixed.
- **n2 (REAL).** W8.4 item 6: the `set_privacy_mode_inner` parameter change + `provider_privacy_gates.rs:450,472` seam updates are IN scope; AC8.5 names its test file.
- **n3 (REAL).** Tripwire patterns extended: `sqlx::`, `fastembed::`, `TextEmbedding::`.
- **n4 (REAL).** `start_outbox_worker` covered by the chokepoint gate (W8.4 item 1).
- **n5 (REAL).** W4.7(a) caveat added (repair runs only for `status == 'pending'`, `pipeline/mod.rs:1035`); W6.2 warning text says docs already indexed re-embed only on edit/re-embed/re-queue.

## Explicitly NOT changed

- W7 copy text itself stays (the absoluteness question is routed to the owner at the spec gate per W7 item 3, not silently softened).
- DD2 unchanged (Cloud arm keeps its error).

# T4 Fable gate cycle 1 (full review of rev 5) — findings and controller dispositions

Reviewer: fable/high, doc mode, session 8810265f-f796-4f26-aff1-4dc7a9b6f916, $4.50 of $8 cap, 60 turns.
Verdict: REQUEST CHANGES. Adjudication: **B1′, M1–M4, m1–m9, nits all REAL** (premises verified in-tree; Fable's own "verified accurate" section corroborated ~40 cite groups). All folded in rev 6.

## Dispositions (fold decisions)

- **B1′ (REAL — verified `curated_thoughts_mcp.rs:629`: `let _ = spawn_postgres_worker(config, None)`).** Adopted Fable's fix: the PRIMARY outbox gate is a per-poll raw-mode check inside the worker loop (connect-retry + `OutboxWorker::run`), live in EVERY process including the MCP binary; the spawn `Option` gate and the `set_privacy_mode` handle-cancel become fast paths. Row 13 corrected to FOUR spawn paths; MCP-binary battery case added (W8.2 item 10); `spawn_postgres_worker` added to tripwire patterns. Side benefit adopted: closes the `start_outbox_worker` spawn/flip race.
- **M1 (REAL — internal inconsistency).** Host-aware DD1 STANDS (option A): W2 Local arm now host-gated (loopback = `localhost` / `127.0.0.0/8` / `::1`, string rules, undecidable → gate), watchdog probes included, AC2.4 rewritten, rows 9–10 corrected, self-check table and §11 fixed.
- **M2 (REAL — verified `inference/mod.rs:217-223` spurious-fallback comment).** Refusal cause SPLIT: gate helper returns tri-state (`GateOpen`/`Gated`/`ReadFailed`); `ReadFailed` routes down the FAILURE path; plus heal-tick auto-recovery re-queues `status='indexed' AND embed_key IS NULL` docs when the gate is open. DD5 amended; W6 warnings updated.
- **M3 (REAL, all five sub-items).** (e) gate in `Embedder::new`; (a) legacy-cache migration before the verdict; (d) shared exact-file-list probe; (b) wizard navigable with inline refusals (files join §8); (c) `fastembed_gated` status field + fact-writes-complete statement.
- **M4 (REAL — verified `:204/:331` raw `format!`).** `:204` reclassified MIXED with the twin's degraded shape; `:331` routed through `mcp_error_hint`; §8 + AC5.10 added.
- **m1 (REAL).** Copy says "DIRECT model downloads"; Ollama daemon-mediated pulls documented as R5-exempt residual at the owner gate (W7 item 3).
- **m2 (REAL — zero test callers verified).** False sentence dropped.
- **m3 (REAL).** `OutboxWorkerState` + dummy handle get `test-utils` re-exports (W10.4 scope).
- **m4 (REAL).** Gated spawn emits nothing (`outbox-worker-started` emitters named: `lib.rs:587`, `:5299`).
- **m5 (REAL).** Formula settled: `env_configured AND (mode == Strict OR live handle)` — supersedes the cycle-4 non-Strict clause; flip-away staleness resolved.
- **m6 (REAL).** `&BrainPaths` plumbing rule added (W2); `resolve_brain_paths()` only at process-level entries.
- **m7 (REAL).** Tripwire patterns extended; StepOllama shell-opens annotated as survey row 16.
- **m8 (REAL).** `_inner` helper testability + construction proof named (W8.2 item 8).
- **m9 (REAL).** AC2.2/2.3 profiles carry `api_key` so `resolved_api_key` runs.
- **Nits (REAL).** Status wording fixed; W8.5 item 1 cites W3 item 7; `.gitignore` cite dropped with the M3 rewrite; ordering sentence marked belt-and-braces.

## RESEARCH_REQUEST answers

1. fastembed 4 `try_new` warm-cache behavior + exact file set + cache-dir resolution → RESEARCH ITEM pinned for implementation time (W8.5 item 3(d)); the AC is call-order (refusal before `try_new`), which holds regardless of the file-set details.
2. wiki engine embed-reject → fact writes complete, entry lands `embedding_blob` NULL (evidence rows 3–4, `db/commit.rs`/`db/wisdom.rs` precompute paths); stated in W8.5 item 3(c).
3. wizard error phase → answered by the M3(b) fold: refusals inline, wizard navigable.
4. files the reviewer did not open → covered by the implementation lane's whole-tree test-fallout survey obligation (brief self-check 1).
5. which MCP binary is deployed and whether deployments set `DATABASE_URL` → **flagged to the OWNER at the spec gate** (deployment knowledge, not derivable from the repo). B1′'s per-poll fix covers the binary regardless of the answer; the answer only sizes the exposure.

## Changed text since your last review (rev 5 → rev 6)

- Front-matter status (rev 6).
- W2: Local-arm host-aware gate item; tri-state helper item; `&BrainPaths` plumbing item.
- §5.2: DD1 (propagation note), DD5 (amended to heal-tick recovery).
- W4: rule sentence (explicit-Strict scoping); W4.7 row (a) + automatic-recovery paragraph.
- W5: AC5.10 (new), test-placement paragraph.
- W6.2: warning text (heal-tick recovery wording).
- W7: item 2 copy ("direct model downloads"), item 3 (two owner residuals).
- W8.1: rows 9, 10, 13, 16 (rewritten/new).
- W8.2: items 7–10 (rewritten/new).
- W8.3: tripwire pattern list extended.
- W8.4: items 1 (per-poll + fourth path + started-event), 2 (fast-path framing), 3 (formula), 5 (true test statement), 6 (m5 pointer).
- W8.5: items 1 (cite), 3 (full rewrite).
- W10.4: test-utils exposure addition.
- §11: Local-arm non-goal rewritten.

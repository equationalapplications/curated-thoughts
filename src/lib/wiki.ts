import { createWiki, WikiBusyError, type ClassifyRequest, type ClassifyResponse, type WikiDiagnostic, type WikiLintReport, type WikiOptions } from "@equationalapplications/react-llm-wiki";
import type { GraphExpansionOptions } from './wikiGraphAdapter';
import { tauriGraphAdapter } from './wikiGraphAdapter';
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { guardListen, safeUnlisten, type UnlistenFn } from "./events";
import { tauriWikiAdapter, runQueued } from "./wikiAdapter";
import { entityIdForPath } from "./wikiTiers";
import { getClassifierStatus, getOntologySelection, type ClassifierStatus, type OntologySelection, type WikiStatusEventPayload } from "./tauri";
import { manifestFor, modeFor, ontologyConfigFor } from "./ontology";
import { seedManifestsIfAbsent } from "./ontologySeed";

let _workspaceId: string = 'tier_working::default';
let _workspaceIdRequest = 0;

// Pending setupWiki lifecycle subscriptions, held as PROMISES so the boot
// gate can await them even if a listen() is still registering. The wiki
// listeners live for the session; there is intentionally no teardown
// consumer. setupWiki must be called ONCE per session (main.tsx guarantees
// this): a second call would register duplicate lifecycle listeners.
let wikiLifecycleListeners: Array<Promise<UnlistenFn>> = [];

// Tracks the in-flight `initWorkspaceId` promise so callers like
// `applyOntologyChange` can wait for the workspace entity to resolve before
// iterating tiers. Without this, a setup-wizard click that fires before
// `initWorkspaceId` settles would reseed `tier_working::default` instead of
// the real workspace tier.
let _workspaceIdInflight: Promise<void> | null = null;

/**
 * Empty manifest for selections without a fixed schema (`off`, `emergent`).
 * core-llm-wiki 6.3.0 requires a non-null `OntologyManifest` on
 * `setOntologyManifest`; an empty manifest signals "no typed schema" rather
 * than "schema mismatch".
 */
const EMPTY_MANIFEST = { node_types: [] as never[], edge_types: [] as never[] };

/**
 * Every tier that carries a seeded manifest (spec D5). Exposed so the
 * shared `applyOntologyChange` helper can iterate without each caller
 * duplicating the list.
 */
export function seededOntologyEntityIds(): string[] {
  return [...STABLE_ONTOLOGY_ENTITY_IDS, getWorkspaceId()];
}

/**
 * The tiers whose entity ids are compile-time constants, so they are correct
 * before `initWorkspaceId` has resolved. The workspace tier is deliberately
 * excluded: its id is derived from the vault path at runtime and is
 * `tier_working::default` until then (see `seedWorkspaceOntologyManifest`).
 */
const STABLE_ONTOLOGY_ENTITY_IDS = ["tier_fact", "tier_wisdom"] as const;

/**
 * Seed manifests for `entityIds`, logging a health warning on failure.
 *
 * Never throws: a failed seed leaves mode `off`, which is a working state, and
 * must not block ingest or wiki tools (PR #78 graceful-degradation contract).
 */
async function seedOntologyManifests(entityIds: string[]): Promise<void> {
  const outcome = await seedManifestsIfAbsent(
    wiki as never,
    _ontologySelection,
    entityIds,
  );
  if (outcome.failed) {
    console.warn(
      `[wiki] ontology seed failed for ${entityIds.join(", ")}, continuing at mode off: ${outcome.reason}`,
    );
  }
}

// core-llm-wiki 6.3.0 defaults `config.tablePrefix` to `llm_wiki_`; the app
// never overrides it (see `makeWikiOptions` below — no `tablePrefix` key).
// `setOntologyManifest`/`runOntologyBackfill` have no "clear existing
// classifications" API — `runOntologyBackfill` only fills `okf_type IS
// NULL` rows and never overwrites one that is already set — so clearing
// stale classifications before a schema switch requires reaching past the
// package's public surface to the tables it owns. If a future core-llm-wiki
// release adds a table-prefix accessor or a native clear API, prefer that
// over this constant.
const WIKI_TABLE_PREFIX = "llm_wiki_";

/**
 * Librarian kind slugs (rule/decision/lesson/trap) that must outlive a
 * schema switch: under `schema-software-org` the engine's LLM backfill may
 * write them too, so the clear SKIPS every row holding one of these slugs
 * whoever wrote it. The backfill itself is additive-only and never rewrites
 * a row that already holds a slug — survival across a switch comes from this
 * skip, not from the backfill re-writing them (rows the clear does touch
 * get their types added back fresh by the post-switch backfill — which
 * does NOT run on a switch to `off`: no backfill runs, so ontology-typed
 * rows stay cleared and kind rows keep their slug). Mirrors
 * `KIND_VOCAB` in `src-tauri/src/wisdom_match.rs`
 * (the engine manifest's kind node types). The frontend duplicates the list
 * because no runtime export from the Rust side reaches this call site; the
 * Rust↔TS equality is pinned IN ORDER by the drift-guard vitest
 * (`KIND_VOCAB matches the Rust KIND_VOCAB from wisdom_match.rs` in
 * `src/__tests__/clearTierTypedData.test.ts`), which parses the Rust source —
 * change either side without the other and that test fails.
 */
// Exported for the Rust↔TS drift-guard vitest (spec test-plan item 15);
// see the comment above.
export const KIND_VOCAB = ["rule", "decision", "lesson", "trap"] as const;

/**
 * Null out `okf_type` on every entry/task row for `entityId` that is NOT
 * holding a KIND_VOCAB slug (NO deleted_at filter — tombstoned rows clear
 * too, matching the Rust command's WHERE). The entity-wide edge delete is
 * NOT part of this function since the M1 split — `deleteTierEdges` owns it
 * (the `edges` table holds only ontology-classified edges — see
 * `edgeRepo.addIgnoreDuplicate`, never other kinds of links).
 *
 * Required because `runOntologyBackfill` is additive-only: without this,
 * switching between disjoint schemas (e.g. `schema-org` →
 * `schema-software-org`) would leave every previously-typed fact stamped
 * with a node/edge type that no longer exists in the new manifest (spec D6,
 * verification item 15). Switching **to** `off` also routes through this —
 * it clears without reclassifying (skips the backfill loop below).
 */
async function clearTierTypedData(entityId: string): Promise<void> {
  // Issue #451 (spec §4.1, owner ruling Q1 "emit"): the typed-data clear
  // rides the `wiki_clear_tier_typed_data` Rust command instead of this
  // function's old raw-SQL UPDATE pair. One BEGIN IMMEDIATE transaction
  // NULLs `okf_type` on every entry/task row for the tier (NO deleted_at
  // filter — parity with the old raw-SQL clear, which also swept
  // tombstoned rows; skipping
  // KIND_VOCAB slugs — the Q6 fold, mirrored from `wisdom_match.rs`'s
  // `pub const KIND_VOCAB` so both sides share one list), bumps
  // `updated_at` skew-safe, and emits ONE full-row outbox Update per
  // changed row whose payload carries `okf_type` as an EXPLICIT null and
  // replays the row's stored carry fields (`last_accessed_at`,
  // `access_count`, `stale_after_raw`, `okf_extra` — the #458/#459
  // contract). The old raw-SQL UPDATE pair left the outbox empty (spec D1):
  // peers never learned the clear and drifted. The vocab-skip NOT IN
  // posture lives Rust-side now; the drift-guard vitest
  // (src/__tests__/clearTierTypedData.test.ts, 'Rust↔TS KIND_VOCAB drift
  // guard') pins the slug list, and the command's unit tests pin the
  // payload parity.
  // route through the adapter's operation queue — the command runs its own
  // BEGIN IMMEDIATE transaction Rust-side; issuing it bare (direct invoke)
  // could nest a transaction inside an open engine `withTransactionAsync`
  // on the shared connection, and SQLite rejects nested BEGIN loudly
  // (T4 fold M2, PR #485).
  //
  // SPLIT (3-3 cycle-1 fold M1): this function now performs ONLY the
  // command; the entity-wide edge delete moved to `deleteTierEdges` and is
  // called by `applyOntologyChange` AFTER the tier is registered in
  // `clearedTiers`. Previously the DELETE ran inside this function, so a
  // DELETE failure threw before the caller could register the tier and the
  // rollback skipped it entirely — while the clear (and its now-replicating
  // events) had already committed.
  await runQueued(() => invoke("wiki_clear_tier_typed_data", { entityId }));
}

/**
 * The entity-wide edge delete for one tier — frontend-side and LOCAL-ONLY
 * (owner ruling Q3: `commit.rs` "No outbox rows: edges are not replicated"
 * stays authoritative), no selective edge retention (edge restoration is
 * issue #451 / tracking expo-llm-wiki#535, out of lane). Edges hold only
 * ontology-classified links — see `edgeRepo.addIgnoreDuplicate`, never
 * other kinds of links. Called by `applyOntologyChange` AFTER the tier is
 * registered in `clearedTiers` (3-3 cycle-1 fold M1) so a failure here
 * still rolls the tier back.
 */
async function deleteTierEdges(entityId: string): Promise<void> {
  await tauriWikiAdapter.runAsync(
    `DELETE FROM ${WIKI_TABLE_PREFIX}edges WHERE entity_id = ?`,
    [entityId],
  );
}

/**
 * Spec D6: switching ontology invalidates typed classifications. Persists
 * the new selection, clears each tier's stale typed data and
 * manifest-derived edges, reseeds every tier, and loops backfill until the
 * engine reports no remaining work. Confirmation UX lives in the caller
 * (the wizard skips it because the first run has no prior data).
 *
 * Shared by the Settings panel and the setup wizard so the contract is the
 * same regardless of which surface the user switches from — every caller
 * triggers D6 once a wiki instance is available.
 *
 * Transactional across tiers: if a later tier's clear/reseed/backfill
 * fails, every tier already cleared for this attempt (including the one
 * that just failed) is rolled back to `prior`'s manifest before rethrowing,
 * so the cached selection and every tier's typed data stay mutually
 * consistent with whichever manifest is actually active.
 */
export async function applyOntologyChange(next: OntologySelection): Promise<void> {
  // Wait for any in-flight `initWorkspaceId` so the iteration sees a real
  // workspace id, not the seed `tier_working::default`. The settle is
  // idempotent: callers that already awaited init get a no-op, callers
  // racing init get the latest workspace id before the first
  // `setOntologyManifest` call.
  await _workspaceIdInflight;

  const prior = _ontologySelection;
  if (next === prior) return;

  const mode = modeFor(next);
  const manifest = manifestFor(next) ?? EMPTY_MANIFEST;
  const priorMode = modeFor(prior);
  const priorManifest = manifestFor(prior) ?? EMPTY_MANIFEST;
  // Every tier whose typed data has been cleared for this attempt — as soon
  // as a tier is cleared it needs a rollback path, even if the failure
  // happens on that same tier's reseed/backfill (the clear already ran).
  const clearedTiers: string[] = [];
  try {
    for (const entityId of seededOntologyEntityIds()) {
      await clearTierTypedData(entityId);
      // Registered BEFORE the edge delete (3-3 cycle-1 fold M1): a DELETE
      // failure must roll this tier back — the clear already committed and
      // emitted replicating events.
      clearedTiers.push(entityId);
      await deleteTierEdges(entityId);
      await wiki.setOntologyManifest(entityId, manifest, { mode });
      // `off` does not classify facts and the engine reports `remaining === 0`
      // immediately; skip the loop to avoid the no-op round-trip.
      if (mode !== "off") {
        // Always the generative path: backfill only scans untyped facts and
        // classifier mode proposes no edges, so a switch must use 'llm' to
        // rebuild manifest edges (spec §5.3 rev 2).
        let remaining = Infinity;
        while (remaining > 0) {
          const result = await wiki.runOntologyBackfill(entityId, { classifier: "llm" });
          // No-progress guard: a pass that types 0 while work remains would
          // spin forever. Surface it so the caller can roll back / retry
          // instead of silently looping until the engine hits a timeout.
          if (result.typed === 0 && result.remaining > 0) {
            throw new Error(
              `[applyOntologyChange] ontology backfill made no progress for ${entityId}: ` +
                `typed=0, remaining=${result.remaining}`,
            );
          }
          remaining = result.remaining;
        }
      }
    }
    // All tiers committed: publish the new selection so any outbox
    // transition that fires from this point rebuilds the wiki with
    // `next`'s manifest (spec D6 step 5: "Hot-swap the wiki instance on
    // next outbox transition"). Persisting happens in the Tauri setter
    // before this helper runs, so on-disk and in-memory agree here.
    _ontologySelection = next;
  } catch (err) {
    // Roll back every tier already cleared for this attempt, then rethrow
    // so the caller can surface the error and (in the Settings panel)
    // restore the persisted selection. The wiki instance has not been
    // rebuilt, so the next read sees `prior`'s manifest once the rollback
    // completes. Rollback reclassifies from the just-cleared state via
    // backfill rather than restoring from a snapshot — the engine has no
    // snapshot/undo API for typed data.
    for (const entityId of clearedTiers) {
      try {
        await wiki.setOntologyManifest(entityId, priorManifest, { mode: priorMode });
        if (priorMode !== "off") {
          let remaining = Infinity;
          while (remaining > 0) {
            const result = await wiki.runOntologyBackfill(entityId, { classifier: "llm" });
            // Same no-progress guard as the forward path: a rollback that
            // types nothing while work remains means the prior manifest can
            // not be restored either. Log and let the outer catch record the
            // inconsistency rather than spinning forever.
            if (result.typed === 0 && result.remaining > 0) {
              throw new Error(
                `[applyOntologyChange] rollback backfill made no progress for ${entityId}: ` +
                  `typed=0, remaining=${result.remaining}`,
              );
            }
            remaining = result.remaining;
          }
        }
      } catch (rollbackErr) {
        // Surface both: the original failure that triggered rollback
        // and the rollback failure itself, so the log captures why
        // state may be inconsistent.
        console.error(`[applyOntologyChange] rollback failed for ${entityId}:`, rollbackErr);
      }
    }
    throw err;
  }

  // Spec §4 trigger (a): retroactive sweep of off-manifest edges.
  // Placement is intentional — outside the try/catch so a sweep failure
  // cannot trigger the rollback path above. The rollback path re-runs
  // backfill and has no undo, and a hard delete inside that window is
  // unrecoverable: a later tier's failure would restore manifests while
  // the swept edges are gone forever. The new manifest is already
  // committed at this point — we are cleaning grandfathered rows that
  // the retroactive gate at `db::commit` does not write today. On
  // sweep failure we surface the error but do not roll the ontology
  // change back: the user has already committed to `next`.
  try {
    const purged = await invoke<number>("purge_off_manifest_edges_cmd");
    if (purged > 0) {
      console.info(
        `[applyOntologyChange] swept ${purged} off-manifest edge(s) for new manifest`,
      );
    }
  } catch (sweepErr) {
    console.error(
      "[applyOntologyChange] off-manifest edge sweep failed:",
      sweepErr,
    );
  }
}

/** Read-only lint report for every seeded tier (spec CT-REQ-LINT-01). */
export async function lintSeededTiers(): Promise<Array<{ entityId: string; report: WikiLintReport }>> {
  await _workspaceIdInflight;
  const out: Array<{ entityId: string; report: WikiLintReport }> = [];
  for (const entityId of seededOntologyEntityIds()) {
    out.push({ entityId, report: await wiki.lint(entityId) });
  }
  return out;
}

/**
 * Type the untyped-fact backlog Rust ingest leaves behind (spec §5.3 rev 2).
 * `classifier: 'auto'` uses the Jev classifier when one is wired in and falls
 * back to the generative path otherwise. A pass that types nothing stops the
 * tier's loop: low-confidence facts are cooldown-stamped and would spin.
 */
export async function typeUntypedFacts(): Promise<{ typed: number; remaining: number }> {
  await _workspaceIdInflight;
  let typed = 0;
  let remaining = 0;
  for (const entityId of seededOntologyEntityIds()) {
    for (;;) {
      const result = await wiki.runOntologyBackfill(entityId, { classifier: "auto" });
      typed += result.typed;
      if (result.remaining === 0 || result.typed === 0) {
        remaining += result.remaining;
        break;
      }
    }
  }
  return { typed, remaining };
}

export async function initWorkspaceId(vaultPath: string): Promise<void> {
  // Stash the in-flight promise so callers that race the resolve (e.g.
  // `applyOntologyChange` immediately after a wizard click) can await
  // the latest init instead of reading the `tier_working::default`
  // seed.
  const requestId = ++_workspaceIdRequest;
  const promise = (async () => {
    const id = await invoke<string>('get_workspace_id', { path: vaultPath });
    if (requestId !== _workspaceIdRequest) return;
    _workspaceId = id;
    // The workspace tier could not be seeded during `setupWiki` because its id
    // was not known yet. Seed it here, now that it is. `seedManifestsIfAbsent`
    // is once-per-DB, so a vault reopened against the same workspace is a
    // no-op rather than a rewrite.
    await seedOntologyManifests([id]);
  })();
  _workspaceIdInflight = promise;
  try {
    await promise;
  } finally {
    if (_workspaceIdInflight === promise) {
      _workspaceIdInflight = null;
    }
  }
}

export function getWorkspaceId(): string {
  return _workspaceId;
}

export function getEntityRoutingForPath(vaultRelativePath: string) {
  return entityIdForPath(vaultRelativePath, _workspaceId);
}

/**
 * Ingest any vault-relative path using canonical tier routing.
 * entityId is derived from the path: documents/ → tier_fact, wiki/ → tier_wisdom,
 * everything else → tier_working::<hash>. The package infers source_type from entityId.
 */
export async function ingestDocumentByPath(
  vaultRelativePath: string,
  params: {
    sourceRef: string;
    sourceHash: string;
    documentChunk: string;
    maxChunkLength?: number;
    chunkOverlap?: number;
    chunkConcurrency?: number;
  },
) {
  const { entityId } = getEntityRoutingForPath(vaultRelativePath);
  return wiki.ingestDocument(entityId, params);
}

/**
 * Engine `onDiagnostic` hook (spec CT-REQ-DIAG-01). Must never throw: an
 * IPC failure is logged and dropped so a diagnostic can never affect the
 * operation that emitted it.
 */
export function forwardWikiDiagnostic(diagnostic: WikiDiagnostic): void {
  try {
    invoke("record_wiki_diagnostic", { diagnostic }).catch((err: unknown) => {
      console.warn("[wiki] diagnostic forward failed:", err);
    });
  } catch (err) {
    console.warn("[wiki] diagnostic forward failed:", err);
  }
}

export function makeWikiOptions(
  enableOutbox: boolean,
  selection: OntologySelection,
  classifier: ClassifierStatus = CLASSIFIER_OFF,
): WikiOptions & Record<string, unknown> {
  // Seed only the stable tiers here. `setupWiki()` runs before
  // `initWorkspaceId` resolves, so `getWorkspaceId()` is still the
  // `tier_working::default` placeholder — passing it to
  // `ontologyConfigFor` would write a manifest for an entity no data
  // ever lands in. The real workspace tier is seeded by
  // `initWorkspaceId` once its id is known (see comment above).
  const ontology = ontologyConfigFor(selection, ['tier_fact', 'tier_wisdom']);
  return {
    llmProvider: {
      async generateText({ systemPrompt, userPrompt }: { systemPrompt: string; userPrompt: string }) {
        try {
          return await invoke<string>("generate_text", { systemPrompt, userPrompt });
        } catch (error) {
          const message = typeof error === "string"
            ? error
            : error instanceof Error
            ? error.message
            : String(error);
          if (message === "provider-not-ready") {
            throw new WikiBusyError("librarian", "provider-not-ready");
          }
          throw error;
        }
      },
      async embed(text: string): Promise<number[]> {
        return invoke<number[]>("embed_text", { text });
      },
      // Spec CT-REQ-CLASS-01: present only when a classifier is configured
      // and the privacy mode allows it; capability alone never changes core.
      ...(classifier.available && {
        classify: (request: ClassifyRequest) => invoke<ClassifyResponse>("classify", { request }),
      }),
    },
    config: {
      hybridWeight: 0.7,
      preFilterLimit: 50,
      // Behavior pin (spec 2026-11-10-llm-wiki-8-bump): 8.0.0 flipped the
      // engine defaults to `librarian: { strategy: 'ops' }` and
      // `maintenance: 'deferred'` — under `'deferred'`, write() only
      // records events and nothing is extracted or healed until the host
      // calls `runPendingMaintenance()`. CT keeps the 7.13.0 behavior this
      // app was built against; adopting ops/deferred is a separate spec
      // (needs runPendingMaintenance wiring + benchmark gates). Never pair
      // 'deferred' with 'legacy' without that wiring: the legacy strategy
      // advances the watermark past only the newest ~50 events per pass,
      // so a bigger deferred backlog is never extracted.
      librarian: { strategy: "legacy" },
      maintenance: "auto",
      ontology: classifier.available
        ? { ...ontology, backfillClassifier: "auto", classifyMinConfidence: classifier.min_confidence }
        : ontology,
      ...(enableOutbox && { enableOutbox: true }),
    },
    onRetrievalFallback: (err: Error) => {
      console.warn("[wiki] embed unavailable, using keyword search:", err.message);
    },
    onDiagnostic: forwardWikiDiagnostic,
    graphAdapter: tauriGraphAdapter,
  } as WikiOptions & Record<string, unknown>;
}

// Desktop default until setupWiki() reads the persisted choice. The CLI writes
// its own default during --onboard, so an unreadable config here means a
// Desktop-first vault.
let _ontologySelection: OntologySelection = 'schema-org';

/**
 * Test-only: reset the cached selection to its compiled default so suites
 * can rely on a known starting state. Production code must not call this.
 */
export function __resetOntologySelectionForTests(): void {
  _ontologySelection = 'schema-org';
}

const CLASSIFIER_OFF: ClassifierStatus = { available: false, min_confidence: 0.5 };
let _classifier: ClassifierStatus = CLASSIFIER_OFF;
let _outboxEnabled = false;
let _wikiUpdateGeneration = 0;

// --- Keyword-index convergence (core-llm-wiki host contract; introduced
// 7.13.0, reverified on 8.0.2 and 9.18.0) ------------------------------------------
//
// The engine bounds FTS (re)build work per setup()/syncSearchIndex() quantum
// (config.setupBudgetMs, default 1500 ms). On an existing vault the first open
// can leave the index "rebuilding"; until it converges, keyword search is
// unavailable (WikiSearchUnavailableError) — which degrades embed-fallback
// retrieval, librarian and reconcile passes. core never schedules its own catch-up:
// the host must call the no-arg syncSearchIndex() on its own schedule (see the
// syncSearchIndex JSDoc in the engine dist). No-arg calls never reject and the
// engine self-cools re-init attempts (5 s doubling to 5 min), so a bounded
// host-side retry loop is safe — attempts inside the cooldown are near-free.
// The diagnostic channel has no keyword-unavailability code, so convergence
// is driven purely from setup() completion.

const SEARCH_CATCHUP_INTERVAL_MS = 30_000;
const SEARCH_CATCHUP_MAX_ATTEMPTS = 10;

let _searchCatchupTimer: ReturnType<typeof setInterval> | null = null;

/**
 * Fire-and-forget convergence loop for one wiki instance: an immediate no-arg
 * `syncSearchIndex()` quantum, then up to
 * `SEARCH_CATCHUP_MAX_ATTEMPTS` more at `SEARCH_CATCHUP_INTERVAL_MS`. A newer
 * call replaces the previous loop (same generation contract as rebuildWiki).
 * Healthy indexes resolve each call in milliseconds (ledger check + drain of
 * nothing), so the loop is cheap noise when there is nothing to converge.
 */
export function scheduleSearchIndexCatchup(target: typeof wiki): void {
  if (_searchCatchupTimer) {
    clearInterval(_searchCatchupTimer);
    _searchCatchupTimer = null;
  }
  let attempts = 0;
  const runOnce = () => {
    attempts += 1;
    // Test doubles created via vi.mock may not implement syncSearchIndex;
    // a synchronous TypeError inside the interval callback would crash the
    // suite rather than degrade — so probe before invoking.
    if (typeof target.syncSearchIndex === 'function') {
      void target.syncSearchIndex().catch((err: unknown) => {
        console.warn('[wiki] syncSearchIndex catch-up failed:', err);
      });
    }
    if (attempts >= SEARCH_CATCHUP_MAX_ATTEMPTS && _searchCatchupTimer) {
      clearInterval(_searchCatchupTimer);
      _searchCatchupTimer = null;
    }
  };
  runOnce();
  _searchCatchupTimer = setInterval(runOnce, SEARCH_CATCHUP_INTERVAL_MS);
}

// Vite HMR: a module reload orphans the old 30s interval, which would keep
// calling syncSearchIndex on a superseded wiki instance for up to
// SEARCH_CATCHUP_MAX_ATTEMPTS attempts (~5 min). Bounded and self-terminating
// either way; dispose anyway so dev reloads stay clean.
if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    if (_searchCatchupTimer) {
      clearInterval(_searchCatchupTimer);
      _searchCatchupTimer = null;
    }
  });
}

async function readClassifierStatus(): Promise<ClassifierStatus> {
  const s = await getClassifierStatus().catch(() => null);
  return s && typeof s.available === "boolean" ? s : CLASSIFIER_OFF;
}

// Initialized in setupWiki(). The live binding is updated before the app renders,
// so all callers that access `wiki` after setupWiki() resolves see the correct instance.
export let wiki = createWiki(tauriWikiAdapter, makeWikiOptions(false, _ontologySelection, CLASSIFIER_OFF));

/**
 * Rebuild the engine with the current outbox/ontology/classifier state and
 * publish it. The generation counter drops a rebuild superseded by a newer
 * one (same contract the outbox listeners had inline).
 */
async function rebuildWiki(): Promise<void> {
  const gen = ++_wikiUpdateGeneration;
  const updatedWiki = createWiki(
    tauriWikiAdapter,
    makeWikiOptions(_outboxEnabled, _ontologySelection, _classifier),
  );
  await updatedWiki.setup();
  if (gen !== _wikiUpdateGeneration) return;
  wiki = updatedWiki;
  // core-llm-wiki host contract (introduced 7.13.0, reverified 8.0.2 and 9.18.0):
  // converge a rebuilding FTS index after
  // the bounded setup quantum (see scheduleSearchIndexCatchup).
  scheduleSearchIndexCatchup(updatedWiki);
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new Event('wiki-updated'));
  }
}

export async function setupWiki() {
  // A rejected read must surface — silently defaulting to `schema-org`
  // would seed strict manifests even when the persisted selection is
  // `off` or `emergent`, leaving typed data misclassified.
  _ontologySelection = await getOntologySelection();
  _classifier = await readClassifierStatus();
  const genAtStart = _wikiUpdateGeneration;

  // Register worker lifecycle listeners before running the initial wiki setup.
  // This prevents a race where the worker starts or stops during setup and the
  // module keeps a stale wiki instance based on the earlier outbox status value.
  // Classifier availability depends on both its config and the privacy mode.
  const onClassifierInputsChanged = async () => {
    _classifier = await readClassifierStatus();
    await rebuildWiki();
  };
  // Assign (not push): this module array is the boot-gate input. setupWiki
  // is a once-per-session call (main.tsx); re-calling it would register
  // duplicate lifecycle listeners — see the comment at the declaration.
  wikiLifecycleListeners = [
    guardListen(listen<void>('outbox-worker-started', async () => {
      _outboxEnabled = true;
      await rebuildWiki();
    }), 'outbox-worker-started'),
    guardListen(listen<void>('outbox-worker-stopped', async () => {
      _outboxEnabled = false;
      await rebuildWiki();
    }), 'outbox-worker-stopped'),
    guardListen(listen<void>('classifier-config-changed', onClassifierInputsChanged), 'classifier-config-changed'),
    guardListen(listen<void>('privacy-mode-changed', onClassifierInputsChanged), 'privacy-mode-changed'),
  ];
  // Boot gate (allSettled — never fail boot over a subscription): outcomes
  // are settled before the initial setup runs, preserving the
  // register-before-setup intent. A rejected listener degrades its feature
  // (worker-lifecycle rebuilds / classifier refreshes) while the wiki engine
  // still comes up.
  await Promise.allSettled(wikiLifecycleListeners);

  _outboxEnabled = await invoke<boolean>('outbox_is_configured').catch(() => false);
  let newWiki;
  try {
    newWiki = createWiki(tauriWikiAdapter, makeWikiOptions(_outboxEnabled, _ontologySelection, _classifier));
    await newWiki.setup();
  } catch (e) {
    // No fallback to an untyped engine: running untyped is indistinguishable
    // from a deliberate "off" selection, so the failure must reach the user.
    const detail = e instanceof Error ? e.message : String(e);
    throw new Error(
      `Knowledge schema "${_ontologySelection}" failed to load: ${detail}`,
    );
  }
  if (_wikiUpdateGeneration === genAtStart) {
    wiki = newWiki;
    // core-llm-wiki host contract (introduced 7.13.0, reverified 8.0.2 and 9.18.0):
    // converge a rebuilding FTS index
    // after the bounded setup quantum (see scheduleSearchIndexCatchup). A
    // superseded instance is owned by rebuildWiki, which schedules its own.
    scheduleSearchIndexCatchup(newWiki);
  }

  // Seed the manifest for a brain whose selection was recorded before the
  // seed path existed (spec G1). Once-per-DB and non-blocking: a failure
  // leaves mode off and raises a health warning rather than stopping setup.
  //
  // Only the stable tiers are seeded here. `main.tsx` awaits `setupWiki()`
  // before rendering, and `initWorkspaceId` runs from an `App` effect — so at
  // this point `getWorkspaceId()` is still the `tier_working::default`
  // placeholder. Seeding it would write a manifest for an entity no data ever
  // lands in and leave the real workspace tier untyped. The workspace tier is
  // seeded by `initWorkspaceId` once its id is known.
  await seedOntologyManifests([...STABLE_ONTOLOGY_ENTITY_IDS]);
}

/** Tiered read: Facts (1.5×) > Wisdom (1.0×) > Working (0.6×). */
export async function tieredRead(
  query: string,
  opts: { graphExpansion?: GraphExpansionOptions } = {}
) {
  return wiki.read(
    ['tier_fact', 'tier_wisdom', _workspaceId],
    query,
    {
      tierWeights: {
        tier_fact:     1.5,
        tier_wisdom:   1.0,
        [_workspaceId]: 0.6,
      },
      // Drafts stay visible (spec CT-REQ-DRAFT-01); explicit so the choice is reviewable.
      excludeDrafts: false,
      // graphExpansion passed through; handled by host-app layer when supported
      ...(opts.graphExpansion !== undefined && { graphExpansion: opts.graphExpansion }),
    } as Parameters<typeof wiki.read>[2] & { graphExpansion?: GraphExpansionOptions }
  );
}

type VaultEventPayload = {
  kind: 'Added' | 'Modified' | 'Deleted';
  path: string;
};

export function startAutoReconcile(): () => void {
  let debounce: ReturnType<typeof setTimeout> | null = null;
  let active = true;
  const scheduleReconcile = () => {
    if (!active) return;
    if (debounce) clearTimeout(debounce);
    debounce = setTimeout(async () => {
      if (!active) return;
      try {
        await invoke('run_wiki_reconcile');
      } catch (err) {
        if (!(err instanceof WikiBusyError)) console.error('[auto-reconcile]', err);
      }
    }, 3000);
  };

  const subscriptions = [
    guardListen(
      listen<VaultEventPayload>('vault-event', (event) => {
        if (!active) return;
        if (event.payload.kind === 'Deleted') {
          scheduleReconcile();
        }
      }),
      'vault-event (auto-reconcile)',
    ),
  ];

  return () => {
    active = false;
    if (debounce) {
      clearTimeout(debounce);
      debounce = null;
    }
    subscriptions.forEach((p) => void safeUnlisten(p));
  };
}

export function startAutoMaintenance(): () => void {
  let isBusy = false;
  const handleStatusChange = (event: { payload: WikiStatusEventPayload }) => {
    const p = event.payload;
    isBusy = !!(
      (p.ingest && p.ingest !== "idle") ||
      p.librarian ||
      (p.reconciling ?? p.heal) ||
      (p.pruning ?? p.prune) ||
      p.forgetting
    );
  };

  const runPrune = async () => {
    if (isBusy) {
      console.info('[auto-maintenance] skipping prune while system is busy');
      return;
    }

    try {
      await invoke('run_wiki_prune');
    } catch (err) {
      console.error('[auto-maintenance] prune failed', err);
    }
  };

  const subscriptions = [guardListen(listen('wiki-status-change', handleStatusChange), 'wiki-status-change (auto-maintenance)')];

  // Run a prune once at startup, then every 24 hours.
  void runPrune();
  const interval = window.setInterval(runPrune, 24 * 60 * 60 * 1000);

  return () => {
    window.clearInterval(interval);
    subscriptions.forEach((p) => void safeUnlisten(p));
  };
}

export { WikiBusyError };

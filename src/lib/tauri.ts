import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * Mirror of Rust `embedder::EMBED_PRIVACY_REFUSAL_MSG` (#393). String
 * boundaries match on it exactly; both copies are pinned by tests.
 */
export const EMBED_PRIVACY_REFUSAL_MSG =
  "privacy-mode-strict: external embedding is disabled";

export interface OllamaStatus {
  installed: boolean;
  running: boolean;
  models: string[];
}

export const getVaultPath = (): Promise<string | null> =>
  invoke("get_vault_path");

export const setVaultPath = (path: string): Promise<void> =>
  invoke("set_vault_path", { path });

interface VaultFolder {
  name: string;
  label: string;
}

// `get_vault_layout` returns `[immutable, wiki]` as `Vec<VaultFolder>`;
// reshape it into the named dirs and labels the UI reads.
export const getVaultLayout = async (): Promise<{
  immutableDir: string;
  wikiDir: string;
  labels: {
    immutableDir: string;
    wikiDir: string;
  };
}> => {
  const [immutable, wiki] = await invoke<VaultFolder[]>("get_vault_layout");
  return {
    immutableDir: immutable.name,
    wikiDir: wiki.name,
    labels: { immutableDir: immutable.label, wikiDir: wiki.label },
  };
};

export const checkOllama = (): Promise<OllamaStatus> =>
  invoke("check_ollama");

export const listLocalModels = (): Promise<string[]> =>
  invoke("list_local_models");

export const pullModel = (modelId: string): Promise<void> =>
  invoke("pull_model", { modelId });

export const startFileWatcher = (): Promise<void> =>
  invoke("start_file_watcher");

export const runWikiReindex = (): Promise<number> =>
  invoke("run_wiki_reindex");

export const startOllamaServer = (): Promise<void> =>
  invoke("start_ollama_server");

export const getRecommendedModel = (): Promise<string> =>
  invoke("get_recommended_model");

export const getBrainDir = (): Promise<string> => invoke("get_brain_dir");

/** Returns the resolved brain dir plus the source that produced it
 * (env override vs. home-dir default) so the AgentIntegrationPanel can
 * display a status line. */
export interface BrainDirInfo {
  brain_dir: string;
  source: "env" | "default";
}

export const getBrainDirInfo = (): Promise<BrainDirInfo> =>
  invoke("get_brain_dir_info");

export const getBinaryPath = (): Promise<string> => invoke("get_binary_path");

export const resolveChunkOverlay = (
  path: string,
  hash: string,
): Promise<{ startLine: number; endLine: number } | null> =>
  invoke("resolve_chunk_overlay", { path, hash });

/** Phase 8 Plan B: fetch the raw text of the chunk identified by
 * `(path, hash)` for the source-peek panel. Resolves `null` when the
 * hash no longer resolves ("source moved"); rejects on backend failure. */
export const fetchChunkContent = (path: string, hash: string): Promise<string | null> =>
  invoke("fetch_chunk_content", { path, hash });

/** Phase 9: gate query for the one-time chunk-hash migration. Returns
 * `true` while at least one chunk row lacks `content_hash` (i.e. the
 * migration still has work to do and the splash should mount). Mirrors
 * the check the backend uses internally in `lib.rs` to dispatch
 * `run_chunk_hash_migration` at startup. */
export const needsChunkHashMigration = (): Promise<boolean> =>
  invoke("needs_chunk_hash_migration");

export interface GenerationConfig {
  provider: "unconfigured" | "sidecar" | "external";
  model_path: string | null;
  model_name: string | null;
  external_url: string | null;
  api_key: string | null;
}

export interface LlmConfig {
  generation: GenerationConfig;
  embedding: {
    provider: "fastembed" | "external";
    external_url: string | null;
  };
}

export const getProviderConfig = (): Promise<LlmConfig> =>
  invoke("get_provider_config");

/** Payload of the `config-malformed` event emitted by the desktop startup
 * hook when `BrainConfig::load_lenient` reports fatal diagnostics. */
export interface ConfigMalformedPayload {
  config_path: string;
  diagnostics: string[];
  remediation: string;
}

/** Non-destructive read of the most recent `config-malformed` payload
 * stashed by the setup hook. Called on `AppShell` mount because the setup
 * thread can emit the event before the React listener registers (Tauri
 * does not buffer events) — see `PendingConfigMalformed` in
 * `src-tauri/src/lib.rs`. Resolves to `null` if the startup hook never
 * produced a malformed-config report. Pairs with
 * `ackPendingConfigMalformed`, which the caller MUST invoke after
 * successfully rendering the payload — CodeRabbit #21, PR #120. The
 * earlier destructive `takePendingConfigMalformed` dropped the payload
 * whenever cleanup ran before the IPC `.then` resolved. */
export const peekPendingConfigMalformed = (): Promise<ConfigMalformedPayload | null> =>
  invoke("peek_pending_config_malformed");

/** Clears the stashed `config-malformed` payload after the caller has
 * successfully rendered it — pairs with `peekPendingConfigMalformed`.
 * No-op if no payload is pending. Safe to call multiple times. */
export const ackPendingConfigMalformed = (): Promise<void> =>
  invoke("ack_pending_config_malformed");

export const updateProvider = (config: GenerationConfig): Promise<void> =>
  invoke("update_provider", { config });

export const initFastembed = (): Promise<void> => invoke("init_fastembed");

export const downloadSidecarEngine = (): Promise<void> =>
  invoke("download_sidecar_engine");

export const downloadModelWeights = (
  url: string,
  filename: string,
  expectedSha256: string,
): Promise<void> =>
  invoke("download_model_weights", { url, filename, expectedSha256 });

export interface IndexingStatus {
  indexed: number;
  pending: number;
}

export const getIndexingStatus = (): Promise<IndexingStatus> =>
  invoke("get_indexing_status");

export interface SearchResult {
  doc_path: string;
  chunk_text: string;
  chunk_position: number;
  score: number;
  start_line: number;
  end_line: number;
  symbol_name: string | null;
  strategy: string;
  // Phase 2: structural graph neighbors
  structural?: boolean;
  rel_type?: string;
  // Phase 3: authoritative tier from chunks.entity_id (tier_fact | tier_wisdom | tier_working)
  entity_id?: string;
}

export const searchVault = (query: string, limit = 10): Promise<SearchResult[]> =>
  invoke("search_vault", { query, limit });

/** Mirror of the Rust `get_embedding_privacy_status` return (#393 W6). */
export interface EmbeddingPrivacyStatus {
  profile_kind: "local" | "cloud" | "external" | "unknown";
  /** True when the CURRENT embed profile is refused by the privacy mode
   *  (External profiles, and Local profiles whose OLLAMA_HOST is not
   *  loopback — T4 c2 m4). */
  gated: boolean;
  /** Local profile, Strict, and the local vector model is not cached. */
  fastembed_gated: boolean;
  unembedded_chunks: number;
  unembedded_entries: number;
}

export const getEmbeddingPrivacyStatus = (): Promise<EmbeddingPrivacyStatus> =>
  invoke("get_embedding_privacy_status");

export const getRelatedChunks = (docPath: string, limit = 5): Promise<SearchResult[]> =>
  invoke("get_related_chunks", { docPath, limit });

export const getStructuralNeighbors = (docPath: string, maxHops = 2): Promise<SearchResult[]> =>
  invoke("get_structural_neighbors", { docPath, maxHops });

export interface VaultFile {
  path: string;
  name: string;
  tier: "user_doc" | "wiki";
}

export const listVaultFiles = (): Promise<VaultFile[]> =>
  invoke("list_vault_files");

export const readDocument = (path: string): Promise<string> =>
  invoke("read_document", { path });

export interface ProposalItemCounts {
  total: number;
  facts: number;
  edges: number;
  tasks: number;
  summary_updates: number;
}

export interface ProposalSummary {
  id: string;
  kind: "new_entity" | "update_entity";
  target_name: string;
  entity_id?: string | null;
  source_doc_paths: string[];
  deleted_source_paths: string[];
  item_counts: ProposalItemCounts;
  created_at: number;
  age_secs: number;
  model: string;
}

export interface HydratedEvidenceChunk {
  chunk_id: number;
  quote: string;
  start_line: number;
  end_line: number;
  doc_path?: string | null;
  source_deleted: boolean;
}

export interface ProposalItem {
  id: string;
  item_type: string;
  target_id?: string | null;
  payload: Record<string, unknown>;
  evidence: HydratedEvidenceChunk[];
  status: string;
  edited_payload?: Record<string, unknown> | null;
}

export interface ProposalDetail {
  id: string;
  kind: "new_entity" | "update_entity";
  entity_id?: string | null;
  proposed_name?: string | null;
  proposed_type?: string | null;
  target_name: string;
  reasoning?: string | null;
  model: string;
  status: string;
  created_at: number;
  source_doc_paths: string[];
  deleted_source_paths: string[];
  items: ProposalItem[];
}

export interface ItemDecision {
  item_id: string;
  decision: "accept" | "reject";
  edited_payload?: Record<string, unknown> | null;
}

export interface CommitResult {
  committed: { item_id: string; table: string; record_id: string }[];
  conflicts: string[];
  dropped_edges: string[];
  proposal_status: string;
}

export const listProposals = (filter?: { status?: string }): Promise<ProposalSummary[]> =>
  invoke("list_proposals_cmd", { filter: filter ?? {} });

export const getProposalDetail = (proposalId: string): Promise<ProposalDetail | null> =>
  invoke("get_proposal_detail_cmd", { proposalId });

export const resolveProposal = (
  proposalId: string,
  decisions: ItemDecision[],
  rejectReason?: string,
  autoApprove?: boolean,
): Promise<CommitResult> =>
  invoke("resolve_proposal_cmd", {
    proposalId,
    decisions,
    rejectReason: rejectReason ?? null,
    autoApprove: autoApprove ?? false,
  });

export type EntitySort = "updated_desc" | "name_asc" | "name_desc" | "created_desc";

export interface EntityListFilter {
  entity_type?: string | null;
  include_archived?: boolean | null;
}

export interface EntitySummary {
  id: string;
  name: string;
  entity_type: string;
  summary_snippet: string;
  fact_count: number;
  open_task_count: number;
  created_at: number;
  updated_at: number;
}

export interface SourceDocRef {
  path: string;
  chunkId: string | null;
}

export interface EntityFact {
  id: string;
  title: string;
  body: string;
  tags: string[];
  confidence: string;
  source_type: string;
  source_docs: SourceDocRef[];
  updated_at: number;
  lifecycle_status: string;
  stale_after?: number | null;
  generated_by?: string | null;
  okf_sources: OkfSourceEntry[];
  okf_verified: OkfVerifiedEntry[];
  okf_usage_window?: OkfUsageWindow | null;
  last_verified_at?: number | null;
  last_verified_by?: string | null;
}

export interface OkfSourceEntry {
  id?: string | null;
  resource: string;
  title?: string | null;
  author?: string | null;
  usage_count?: number | null;
  last_modified?: string | null;
}

export interface OkfVerifiedEntry {
  by: string;
  at: number;
}

export interface OkfUsageWindow {
  from: string;
  to: string;
}

export interface EntityTask {
  id: string;
  description: string;
  status: string;
  priority: number;
  created_at: number;
}

export interface EntityEvent {
  id: string;
  event_type: string;
  summary: string;
  related_entry_id?: string | null;
  created_at: number;
}

export interface EntityDetail {
  id: string;
  name: string;
  entity_type: string;
  summary: string;
  created_at: number;
  updated_at: number;
  deleted_at?: number | null;
  facts: EntityFact[];
  tasks: EntityTask[];
  events: EntityEvent[];
}

export interface CreateEntityInput {
  name: string;
  entity_type?: string | null;
  summary?: string | null;
}

export const listEntities = (
  sort?: EntitySort,
  filter?: EntityListFilter,
): Promise<EntitySummary[]> =>
  invoke("list_entities_cmd", { sort: sort ?? null, filter: filter ?? {} });

export const getEntity = (entityId: string): Promise<EntityDetail | null> =>
  invoke("get_entity_cmd", { entityId });

export const createEntity = (input: CreateEntityInput): Promise<EntityDetail> =>
  invoke("create_entity_cmd", { input });

export const updateEntitySummary = (
  entityId: string,
  summary: string,
): Promise<void> =>
  invoke("update_entity_summary_cmd", { entityId, summary });

export const archiveEntity = (entityId: string): Promise<void> =>
  invoke("archive_entity_cmd", { entityId });

export interface EntityEdgeView {
  id: string;
  edge_type: string;
  source_id: string;
  source_label: string;
  target_id: string;
  target_label: string;
}

export interface EntityBacklink {
  entity_id: string;
  name: string;
  entity_type: string;
}

export interface EntityConnections {
  outgoing: EntityEdgeView[];
  backlinks: EntityBacklink[];
}

export const getEntityConnections = (entityId: string): Promise<EntityConnections> =>
  invoke("get_entity_connections_cmd", { entityId });

/** Task 9 retirement: the direct `user_stated` INSERT is gone. Statements
 * typed in the app are captured as stated/ files and ingested through the
 * Librarian — resolves to the vault-relative stated/ path. */
export const addEntityFact = (entityId: string, body: string): Promise<string> =>
  invoke("add_entity_fact_cmd", { entityId, body });

export const updateEntityFact = (
  entityId: string,
  factId: string,
  body: string,
): Promise<void> => invoke("update_entity_fact_cmd", { entityId, factId, body });

export const archiveEntityFact = (entityId: string, factId: string): Promise<void> =>
  invoke("archive_entity_fact_cmd", { entityId, factId });

export type TimelineKind =
  | "synthesized" | "approved" | "rejected" | "healed"
  | "imported" | "exported" | "agent_access" | "ingested" | "other";

export interface TimelineEvent {
  id: string;
  kind: TimelineKind;
  summary: string;
  entity_id?: string | null;
  entity_name?: string | null;
  doc_path?: string | null;
  raw_type: string;
  client?: string | null;
  created_at_ms: number;
}

export interface TimelineFilter {
  kinds?: TimelineKind[];
  entity_id?: string;
  since_ms?: number;
  until_ms?: number;
  before_ms?: number;
  /** Composite-cursor tie-breaker: when an event shares `before_ms`'s
   * timestamp, skip those whose id is >= this. */
  before_id?: string;
  limit?: number;
}

export const listEvents = (filter?: TimelineFilter): Promise<TimelineEvent[]> =>
  invoke("list_events_cmd", { filter: filter ?? {} });

export interface TaskRow {
  id: string;
  entity_id: string;
  entity_name: string;
  description: string;
  status: "pending" | "done";
  priority: number;
  created_at: number;
  resolved_at?: number | null;
}

export const listTasks = (
  status?: "pending" | "done",
  includeArchived?: boolean,
): Promise<TaskRow[]> =>
  invoke("list_tasks_cmd", { status, includeArchived });

export const createTask = (entityId: string, description: string): Promise<TaskRow> =>
  invoke("create_task_cmd", { entityId, description });

export const setTaskStatus = (taskId: string, status: "pending" | "done"): Promise<void> =>
  invoke("set_task_status_cmd", { taskId, status });

export const archiveTask = (taskId: string): Promise<void> =>
  invoke("archive_task_cmd", { taskId });

export interface FolderRule {
  id: number;
  folder_path: string;
  librarian_mode: "index" | "summarize" | "synthesize";
  auto_approve: boolean;
}

export const getFolderRules = (): Promise<FolderRule[]> =>
  invoke("get_folder_rules");

export const setFolderRule = (
  folderPath: string,
  librarianMode: string,
  autoApprove: boolean
): Promise<void> =>
  invoke("set_folder_rule", { folderPath, librarianMode, autoApprove });

export const deleteFolderRule = (id: number): Promise<void> =>
  invoke("delete_folder_rule", { id });

export const saveWikiPage = (path: string, content: string): Promise<void> =>
  invoke("save_wiki_page", { path, content });

export const deleteVaultFile = (path: string): Promise<void> =>
  invoke("delete_vault_file", { path });

export const switchVault = (newPath: string, restoreBackup: boolean): Promise<void> =>
  invoke("switch_vault", { newPath, restoreBackup });

export const backupVaultDb = (): Promise<string> =>
  invoke("backup_vault_db");

export const checkVaultBackup = (path: string): Promise<boolean> =>
  invoke("check_vault_backup", { path });

export const revealVault = (): Promise<void> =>
  invoke("reveal_vault");

export interface NeighborRow {
  chunk_id: number;
  depth: number;
  rel_type: string;
}

export const getChunkIdsForWikiEntry = (
  entryId: string,
  entityId: string,
): Promise<number[]> =>
  invoke('get_chunk_ids_for_wiki_entry', { entryId, entityId });

export const getImpactRadius = (
  rootChunkId: number,
  entityId: string,
  direction: 'callers' | 'callees' | 'both',
  maxHops: number,
): Promise<NeighborRow[]> =>
  invoke('get_impact_radius', { rootChunkId, entityId, direction, maxHops });

export type IngestHealth = 'idle' | 'working' | 'stalled' | 'degraded';

export interface WikiStatusPayload {
  ingest: IngestHealth;
  ingestStage?: string | null;
  ingestSubject?: string | null;
  librarian: boolean;
  healing: boolean;
  pruning: boolean;
  forgetting: boolean;
  diagnosticErrors?: number;
  diagnosticWarnings?: number;
  /** Vault-watcher self-check result (spec 2026-09-24 §3): 'working' =
   * armed and alive at the last monitor tick; 'degraded' = never armed,
   * died, or recorded a notify error. Absent on older backends → treated
   * as 'working' (no signal ≠ known-bad). */
  watcherHealth?: 'working' | 'degraded';
}

export type WikiStatusEventPayload = Partial<WikiStatusPayload> & {
  heal?: boolean;
  prune?: boolean;
};

export const subscribeEntityStatus = (
  callback: (event: { payload: WikiStatusEventPayload }) => void,
): Promise<UnlistenFn> => listen<WikiStatusEventPayload>('wiki-status-change', callback);

/// Snapshot of the current wiki status. Used by hooks that subscribe to
/// `wiki-status-change` so they hydrate counters the engine already
/// accumulated during `setupWiki`, before the listener was installed.
export const getWikiStatus = (): Promise<WikiStatusPayload> => invoke<WikiStatusPayload>('get_wiki_status');

export const runWikiHeal = (): Promise<void> => invoke('run_wiki_heal');
export const runWikiPrune = (): Promise<void> => invoke('run_wiki_prune');
export const runWikiReembed = (): Promise<number> => invoke('run_wiki_reembed');
export const forgetWikiSource = (sourcePath: string): Promise<void> =>
  invoke('run_wiki_forget', { sourcePath });

export const promoteDraft = (entryId: string, entityId: string): Promise<void> =>
  invoke('promote_draft_cmd', { entryId, entityId });

export type ClassifierProviderKind = 'unconfigured' | 'jev_http' | 'cloudflare_jev';

export interface ClassifierConfig {
  provider: ClassifierProviderKind;
  url?: string | null;
  account_id?: string | null;
  /** Credential-presence indicator. The actual key lives in the OS keychain
   * and is never sent over IPC (CT-REQ-CLASS-01 §5.2). */
  has_api_key?: boolean;
  /** Save payload only: when set, replaces the keyring value (non-empty
   * string) or deletes it (""). Omit or null to leave the keyring alone. */
  api_key?: string | null;
  min_confidence?: number | null;
  timeout_secs?: number | null;
  /** Classifier model id (jev_http pin). Empty string = unpin the model;
   * null/omitted leaves the stored model untouched. */
  model?: string | null;
}

export interface ClassifierStatus {
  available: boolean;
  min_confidence: number;
}

export const getClassifierConfig = (): Promise<ClassifierConfig> => invoke('get_classifier_config');
export const setClassifierConfig = (config: ClassifierConfig): Promise<void> =>
  invoke('set_classifier_config', { config });
export const getClassifierStatus = (): Promise<ClassifierStatus> => invoke('classifier_status');

export interface CloudBridgeStatus {
  configured: boolean;
  connection_status:
    | 'disconnected'
    | 'connecting'
    | 'authenticating'
    | 'connected'
    | 'reconnecting'
    | 'auth_rejected';
}

export const setCloudBridgePairingToken = (token: string): Promise<void> =>
  invoke('set_cloud_bridge_pairing_token', { token });

export const clearCloudBridgePairingToken = (): Promise<void> =>
  invoke('clear_cloud_bridge_pairing_token');

export const getCloudBridgeStatus = (): Promise<CloudBridgeStatus> =>
  invoke('get_cloud_bridge_status');

export const retryCloudBridgeNow = (): Promise<void> =>
  invoke('retry_cloud_bridge_now');

export type PrivacyMode = 'strict' | 'ephemeral' | 'connected';

export interface PrivacyState {
  mode: PrivacyMode;
  chosen: boolean;
  needs_migration_disclosure: boolean;
  ephemeral_disclosure_acknowledged: boolean;
}

export interface SetPrivacyModeResult {
  disconnected_bridge: boolean;
  state: PrivacyState;
}

export const getPrivacyMode = (): Promise<PrivacyState> => invoke('get_privacy_mode');

export const setPrivacyMode = (mode: PrivacyMode): Promise<SetPrivacyModeResult> =>
  invoke('set_privacy_mode', { mode });

export const acknowledgeMigrationDisclosure = (): Promise<void> =>
  invoke('acknowledge_migration_disclosure');

export const acknowledgeEphemeralDisclosure = (): Promise<void> =>
  invoke('acknowledge_ephemeral_disclosure');

export type OntologySelection =
  | 'schema-org'
  | 'schema-software-org'
  | 'emergent'
  | 'off';

export const getOntologySelection = (): Promise<OntologySelection> =>
  invoke('get_ontology_selection');

export const setOntologySelection = (selection: OntologySelection): Promise<void> =>
  invoke('set_ontology_selection', { selection });

/** A symlink under documents/ that resolves outside the vault and is not yet
 * approved by the trusted-links ledger. The Desktop review surface renders
 * one card per pending link so the user can approve or revoke in place. */
export interface PendingLink {
  link: string;
  target: string;
}

export const listPendingLinks = (): Promise<PendingLink[]> =>
  invoke('list_pending_links');

export const approveLink = (link: string): Promise<void> =>
  invoke('approve_link', { link });

export const revokeLink = (link: string): Promise<void> =>
  invoke('revoke_link', { link });

export interface OkfExportSummary {
  path: string;
  entities: number;
  files: number;
}

export interface OkfEntityImportPreview {
  entity_id: string;
  name: string;
  entity_exists: boolean;
  facts_new: number;
  facts_existing: number;
  tasks_new: number;
  tasks_existing: number;
  edges_total: number;
  events_new: number;
  events_duplicate: number;
  summary_action: string;
}

export interface OkfImportPreview {
  profile: string | null;
  entities: OkfEntityImportPreview[];
  warnings: string[];
}

export interface OkfImportResult {
  entities_touched: number;
  facts_added: number;
  facts_skipped: number;
  tasks_added: number;
  tasks_skipped: number;
  edges_added: number;
  events_added: number;
  events_skipped: number;
  /** Non-fatal provenance losses; the dropped data is preserved verbatim. */
  warnings: string[];
}

export type OkfImportMode = "merge" | "replace" | "clone";

export const exportOkfBundle = (
  destPath: string,
  entityIds: string[] | null = null,
  profile: "llm-wiki/1" | "llm-wiki/2" | null = null,
): Promise<OkfExportSummary> =>
  invoke("okf_export_bundle_cmd", { destPath, entityIds, profile });

export const previewOkfImport = (
  srcPath: string,
  mode: OkfImportMode,
): Promise<OkfImportPreview> =>
  invoke("okf_import_preview_cmd", { srcPath, mode });

export const applyOkfImport = (
  srcPath: string,
  mode: OkfImportMode,
): Promise<OkfImportResult> =>
  invoke("okf_import_apply_cmd", { srcPath, mode });

export const ingestDocument = (path: string): Promise<void> =>
  invoke("ingest_document_cmd", { path });

// ---------------------------------------------------------------------------
// Confirmation queue + Path B capture + Active Verification Prompting
// (user-confirmation-queue plan, Task 9). Confirm/deny/capture are app-only.
// ---------------------------------------------------------------------------

/** One row of the human confirmation queue. Word for queue state is
 * "unconfirmed" — never "pending" (Rule 3 reserves pending for un-processed
 * deposits). */
export interface QueueRow {
  fact_id: string;
  title: string;
  body: string;
  provenance: string | null;
  entity_id: string;
  evidence_quote: string | null;
  source_document: string | null;
  attributed_speaker: string | null;
  instruction_source: string | null;
  age_days: number;
}

/** One `queue_denials` row (the queue screen's denied section). */
export interface DenialKey {
  document_path: string;
  chunk_hash: string;
  fact_text_hash: string;
}

export interface DenialRow extends DenialKey {
  denied_by: string;
  denied_at: string;
}

export const listQueue = (): Promise<QueueRow[]> => invoke("queue_list_cmd");

/** A person's own correction waiting for a signature (#346 W6.2): a live fact
 * (`fact_id`) or a routed proposal (`proposal_id` + `item_ids`). */
export interface SignatureRow {
  fact_id: string | null;
  proposal_id: string | null;
  item_ids: string[];
  title: string;
  body: string;
  attributed_speaker: string | null;
  source_document: string | null;
}

export const listSignatures = (): Promise<SignatureRow[]> =>
  invoke("signature_list_cmd");

export interface ContradictionRow {
  id: string;
  created_at: number;
  verdict:
    | "retire"
    | "keep_both"
    | "route"
    | "no_target"
    | "already_replaced"
    | "reversed";
  reason: string;
  remainders: string | null;
  detector: string;
  target_id: string;
  target_title: string | null;
  incoming_id: string | null;
  incoming_title: string | null;
  proposal_id: string | null;
  proposal_status: string | null;
  source_path: string | null;
  reverses_id: string | null;
  can_reverse: boolean;
  can_retire_older: boolean;
}

export const contradictionReport = (filter?: {
  since_ms?: number;
  limit?: number;
  /** Cursor: rows older than this one (`created_at` of the last row seen). */
  before_ms?: number;
  /** Its `id`, to keep rows that share that timestamp. */
  before_id?: string;
}): Promise<ContradictionRow[]> =>
  invoke("contradiction_report_cmd", { filter: filter ?? {} });

export const reverseContradiction = (logId: string): Promise<void> =>
  invoke("contradiction_reverse_cmd", { logId });

export const retireOlderFact = (logId: string): Promise<void> =>
  invoke("contradiction_retire_older_cmd", { logId });

export const confirmQueueFact = (factId: string): Promise<void> =>
  invoke("queue_confirm_cmd", { factId });

/** The UI must surface denial errors, never swallow them (Task 8 review). */
export const denyQueueFact = (factId: string): Promise<void> =>
  invoke("queue_deny_cmd", { factId });

export const unDenyQueueFact = (key: DenialKey): Promise<void> =>
  invoke("queue_undeny_cmd", { key });

export const listDenied = (): Promise<DenialRow[]> => invoke("queue_denied_cmd");

/** Path B capture (spec §3.7): returns the vault-relative stated/ path. */
export const captureStatement = (text: string): Promise<string> =>
  invoke("queue_capture_cmd", { text });

/** Rule 15 / spec §9: the queue-level confirm; confirm-with-no-fact routes
 * through capture. Returns "confirmed" or the stated/ path. */
export const confirmOrCapture = (
  factId: string | null,
  freshText: string | null,
): Promise<string> => invoke("queue_confirm_or_capture_cmd", { factId, freshText });

/** M1 contract: the prompting modal re-reads the fact BY ID from the brain
 * and renders THIS — never the drop-file payload text. */
export const getQueueFact = (factId: string): Promise<QueueRow | null> =>
  invoke("queue_fact_get_cmd", { factId });

export interface DrainedPrompt {
  fact_id: string;
  ts: number;
}

export interface PromptDrain {
  prompts: DrainedPrompt[];
  total_unacked: number;
}

export const drainUnverifiedPrompts = (): Promise<PromptDrain | null> =>
  invoke("unverified_prompts_drain_cmd");

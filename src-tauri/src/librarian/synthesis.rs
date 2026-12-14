//! OKF-native librarian synthesis: structured JSON proposals into `curated_proposals`.

use super::precedence::{
    judge, load_target_snapshot, Candidate, Detector, Judgment, Reason, Verdict,
};
use super::supersession::log_judgment;
use crate::db::commit::{
    fact_title_from_body, ms_now, resolve_proposal_with, version_attested, CommitResult,
    CommittedRef, ResolveOptions,
};
use crate::db::proposals::{
    get_proposal_detail, insert_bundle_proposal, ItemDecision, ItemDecisionKind, NewProposal,
    NewProposalItem, NewProposalSource, ProposalKind, ProposalSourceRole, StoredEvidenceChunk,
};
use crate::inference::config::{resolve_chat_completions_url, GenerationProviderKind, LlmConfig};
use crate::librarian::{assemble_librarian_context, build_structural_context, ChunkRow};
use crate::prompt_drop::is_human_tier;
use crate::search::{bytes_to_f32, cosine_similarity};
use anyhow::{Context, Result};
use rand::Rng;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

const MAX_CANDIDATES: usize = 8;
const MAX_FACTS_PER_CANDIDATE: usize = 5;
const CONTEXT_BYTE_LIMIT: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynthesisMode {
    Summarize,
    Synthesize,
}

#[derive(Debug, Clone)]
struct NumberedChunk {
    label: String,
    chunk_id: i64,
    doc_id: i64,
    text: String,
    start_line: i64,
    end_line: i64,
    /// Stable SHA-256 first-16-bytes hex. Carried into evidence so
    /// pending proposals survive chunk replacement — `chunk_id` may
    /// orphan but `content_hash` resolves through the Phase 9 index.
    content_hash: String,
}

#[derive(Debug, Clone)]
struct CandidateFact {
    id: String,
    body: String,
}

#[derive(Debug, Clone)]
struct CandidateEntity {
    id: String,
    name: String,
    entity_type: String,
    summary_snippet: String,
    facts: Vec<CandidateFact>,
}

#[derive(Debug, Deserialize)]
struct LlmSynthesisOutput {
    proposals: Vec<LlmProposal>,
}

#[derive(Debug, Deserialize)]
struct LlmProposal {
    target: LlmTarget,
    reasoning: String,
    #[serde(default)]
    summary_update: Option<String>,
    #[serde(default)]
    facts: Vec<LlmFact>,
    #[serde(default)]
    edges: Vec<LlmEdge>,
    #[serde(default)]
    tasks: Vec<LlmTask>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum LlmTarget {
    Existing { existing_id: String },
    New { new: LlmNewEntity },
}

#[derive(Debug, Deserialize)]
struct LlmNewEntity {
    name: String,
    #[serde(rename = "type")]
    entity_type: String,
}

#[derive(Debug, Deserialize)]
struct LlmFact {
    op: String,
    #[serde(default)]
    target_id: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    confidence: Option<String>,
    #[serde(default)]
    evidence: Vec<String>,
    /// §6 (i): repo-hub scope the model copied from the target hub's areas
    /// list. Validated against the matched hub's file (§6.6) before it may
    /// ride a `fact_add` payload; commit binds it verbatim, no re-check.
    #[serde(default)]
    area: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LlmEdge {
    source: serde_json::Value,
    target: serde_json::Value,
    edge_type: String,
}

#[derive(Debug, Deserialize)]
struct LlmTask {
    description: String,
    #[serde(default)]
    evidence: Vec<String>,
}

#[derive(Debug, Clone)]
struct ValidatedProposal {
    proposal: NewProposal,
    items: Vec<NewProposalItem>,
    sources: Vec<NewProposalSource>,
}

pub(crate) trait LlmCompleter: Send + Sync {
    fn complete(&self, system: &str, user: &str) -> Result<String>;
}

/// Synthesis failed before any proposal could be produced: the LLM call
/// errored (transport/timeout/bad body) or its output never validated.
/// The carried string is the exact errors.log line body, so the kick
/// ledger's `error` column, errors.log, and stderr show one message (#298):
/// the deposit kick maps this to `deposit_kick_state='failed'`, and the
/// pipeline worker downcasts it to avoid a second errors.log line (the
/// failing arm already journaled via `write_synthesis_error`).
#[derive(Debug)]
pub struct SynthesisFailure(pub String);

impl std::fmt::Display for SynthesisFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SynthesisFailure {}

struct HttpLlmCompleter {
    endpoint_url: String,
    api_key: Option<String>,
    model_name: String,
    /// Per-request timeout in seconds (`generation.timeout_secs`, default 600).
    timeout_secs: u64,
}

/// Historical default; overridable via `generation.timeout_secs` in brain config.
const DEFAULT_LLM_TIMEOUT_SECS: u64 = 600;

/// Brain-guidance section framing (Task 6 §C): the exact bytes
/// `build_system_prompt` wraps guidance in. ONE owner — the leave-out
/// arm-(c) test harness injects through the same consts, so a production
/// format change cannot silently desynchronize it.
pub(crate) const GUIDANCE_SECTION_OPEN: &str = "\n\n--- Brain guidance ---\n";
pub(crate) const GUIDANCE_SECTION_CLOSE: &str = "\n--- End brain guidance ---";

impl LlmCompleter for HttpLlmCompleter {
    fn complete(&self, system: &str, user: &str) -> Result<String> {
        // T4 c3 CodeRabbit: re-check per ATTEMPT (the JSON-retry path calls
        // complete() twice) — a Strict flip during synthesis must not send
        // the payload to a remote endpoint. Loopback completers are exempt.
        if !crate::privacy::is_loopback_url(&self.endpoint_url)
            && crate::privacy::raw_configured_mode(&crate::retrieval::resolve_brain_paths_raw())
                == Some(crate::privacy::PrivacyMode::Strict)
        {
            anyhow::bail!(
                "privacy-mode-strict: synthesis aborted mid-flight — the configured endpoint is not loopback"
            );
        }
        let client = {
            // #393 W8 (T4 M1, refined T4 c2): clamp only LOOPBACK targets —
            // their authorization rests on being on-machine. External
            // endpoints in allowing modes keep default proxy/redirect
            // behavior (a 307/308 or an HTTPS_PROXY provider is ordinary
            // remote-service operation).
            let clamp = crate::privacy::is_loopback_url(&self.endpoint_url);
            let mut builder = reqwest::blocking::Client::builder()
                // Reasoning models on OpenRouter can take minutes per synthesis call;
                // reqwest's default 30s would drop long documents.
                .timeout(std::time::Duration::from_secs(self.timeout_secs))
                .connect_timeout(std::time::Duration::from_secs(30));
            if clamp {
                builder = builder
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none());
            }
            builder.build()?
        };
        let body = serde_json::json!({
            "model": self.model_name,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ],
            "stream": false,
            // Cap reasoning effort so bulk librarian runs stay fast; the
            // synthesis prompt needs little deliberation.
            "reasoning": { "effort": "low" },
        });
        let mut req = client.post(&self.endpoint_url).json(&body);
        if let Some(key) = &self.api_key {
            req = req.header("Authorization", format!("Bearer {key}"));
        }
        let resp = req.send()?;
        // The status rides in both messages so an auth or rate-limit
        // response is not reported as a mere malformed body.
        let status = resp.status();
        let body: serde_json::Value = resp
            .json()
            .with_context(|| format!("unreadable /v1/chat/completions response (HTTP {status})"))?;
        body["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_string)
            .with_context(|| {
                format!("missing content in /v1/chat/completions response (HTTP {status})")
            })
    }
}

fn generate_id(prefix: &str) -> String {
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    format!("{prefix}{}", hex::encode(bytes))
}

fn choose_sidecar_model_name(llm_config: &LlmConfig, fallback_model: &str) -> String {
    llm_config
        .generation
        .model_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| {
            llm_config
                .generation
                .model_path
                .as_deref()
                .and_then(|path| {
                    Path::new(path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| name.to_string())
                })
        })
        .unwrap_or_else(|| fallback_model.to_string())
}

/// The generation model to record in watermarks and proposal provenance: the
/// model actually configured for LLM calls, resolved from the brain config
/// exactly as `build_llm_completer` resolves it. The caller's fallback
/// (historically the local-Ollama RAM recommendation) applies only when the
/// active config names no model — call sites that reach the LLM with an
/// Unconfigured provider fail earlier with "LLM provider not configured
/// (or blocked by strict privacy mode)", so the fallback here is a label
/// of last resort, not the model that runs.
pub fn active_generation_model(fallback_model: &str) -> String {
    let brain_dir_str = crate::get_brain_dir_inner();
    let brain_path = Path::new(&brain_dir_str);
    // Route through the unified lenient loader so a malformed config surfaces
    // a logged diagnostic instead of silently defaulting (the historical
    // failure class the unified loader was created to remove).
    let paths = crate::retrieval::brain_paths_for(brain_path);
    let llm_config = match crate::config::BrainConfig::load_lenient(&paths) {
        Ok(report) => {
            for d in &report.diagnostics {
                eprintln!("[active_generation_model] config diagnostic: {d}");
            }
            LlmConfig {
                generation: report.config.generation,
                embedding: report.config.embedding,
            }
        }
        Err(e) => {
            eprintln!("[active_generation_model] config.json failed to load: {e}");
            LlmConfig::default()
        }
    };
    active_generation_model_from(&llm_config, fallback_model)
}

/// Pure variant of [`active_generation_model`] for tests and callers that
/// already hold a loaded [`LlmConfig`].
pub fn active_generation_model_from(llm_config: &LlmConfig, fallback_model: &str) -> String {
    match &llm_config.generation.provider {
        GenerationProviderKind::Unconfigured => fallback_model.to_string(),
        GenerationProviderKind::Sidecar => choose_sidecar_model_name(llm_config, fallback_model),
        GenerationProviderKind::External => llm_config
            .generation
            .model_name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| fallback_model.to_string()),
    }
}

/// Whether a usable LLM generation host can exist under the current config
/// AND privacy mode, decided from ONE config load (spec §6.5, review finding
/// B1: a second read could transiently misattribute `PrivacyBlocked`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LlmGenerationReadiness {
    Usable,
    Unconfigured,
    PrivacyBlocked,
}

/// Crate-internal result of the completer build: the variant carries the
/// CAUSE of a non-build so `llm_generation_configured` never re-loads config.
pub(crate) enum CompleterOutcome {
    Built(Box<dyn LlmCompleter>),
    Unconfigured,
    PrivacyBlocked,
}

/// Single-load completer build: a strict-refusal early-return (External arm,
/// or Sidecar with a non-loopback base) returns
/// [`CompleterOutcome::PrivacyBlocked`] (not `Ok(None)`)
/// so the privacy cause rides the SAME load that made the decision.
fn build_llm_completer_with_cause(model: &str) -> Result<CompleterOutcome> {
    let brain_dir_str = crate::get_brain_dir_inner();
    let brain_path = Path::new(&brain_dir_str);
    let report = crate::config::BrainConfig::load_lenient(&crate::retrieval::BrainPaths {
        brain_dir: brain_path.to_path_buf(),
        config_path: crate::inference::config::config_path(brain_path),
        db_path: brain_path.join("brain.db"),
    })?;
    let llm_config = LlmConfig {
        generation: report.config.generation,
        embedding: report.config.embedding,
    };
    let timeout_secs = llm_config
        .generation
        .timeout_secs
        .unwrap_or(DEFAULT_LLM_TIMEOUT_SECS);
    let completer: Box<dyn LlmCompleter> = match &llm_config.generation.provider {
        GenerationProviderKind::Unconfigured => return Ok(CompleterOutcome::Unconfigured),
        GenerationProviderKind::Sidecar => {
            let base = std::env::var("OLLAMA_BASE_URL")
                .unwrap_or_else(|_| "http://localhost:11434".to_string());
            let base = base.trim_end_matches('/');
            // #393 R6.1: the Sidecar arm is exempt only while its base is
            // loopback. `OLLAMA_BASE_URL` can point at a LAN/remote host, and
            // that is networking. Same raw-config read and the same typed
            // refusal as the External arm below (see its NOTE); an
            // undecidable base refuses.
            if !crate::privacy::is_loopback_url(base)
                && !crate::privacy::allows_external_generation(crate::privacy::effective_mode(
                    &report.config.privacy,
                ))
            {
                return Ok(CompleterOutcome::PrivacyBlocked);
            }
            Box::new(HttpLlmCompleter {
                endpoint_url: format!("{base}/v1/chat/completions"),
                api_key: None,
                model_name: choose_sidecar_model_name(&llm_config, model),
                timeout_secs,
            })
        }
        GenerationProviderKind::External => {
            // INTENT rule 11.1: Strict sends nothing to any other computer.
            // This arm refuses by mode alone — it never inspects the
            // address, so even a loopback External URL is refused under
            // Strict (the Sidecar arm above is mode-gated only for a
            // non-loopback base; a loopback base is never refused, so the
            // two arms disagree on loopback — tracked in #468, a rule
            // 11.2 locality question, for an owner ruling). Strict
            // behaves like an unconfigured provider downstream.
            //
            // NOTE: this reads the RAW configured mode, deliberately
            // fail-closed. `resolve_privacy_state` can auto-upgrade an
            // unchosen config to Connected (e.g. a pairing token), so the
            // two can transiently disagree — this gate errs toward
            // blocking. Other gates (`inference/mod.rs`, `classifier`,
            // `embedder/mod.rs`, and the non-loopback Sidecar check above)
            // resolve the same raw-config way; keep them aligned.
            let mode = crate::privacy::effective_mode(&report.config.privacy);
            if !crate::privacy::allows_external_generation(mode) {
                return Ok(CompleterOutcome::PrivacyBlocked);
            }
            let base = llm_config
                .generation
                .external_url
                .clone()
                .unwrap_or_default();
            Box::new(HttpLlmCompleter {
                endpoint_url: resolve_chat_completions_url(&base),
                api_key: llm_config.generation.api_key.clone(),
                model_name: llm_config
                    .generation
                    .model_name
                    .clone()
                    .unwrap_or_else(|| model.to_string()),
                timeout_secs,
            })
        }
    };
    Ok(CompleterOutcome::Built(completer))
}

fn build_llm_completer(model: &str) -> Result<Option<Box<dyn LlmCompleter>>> {
    Ok(match build_llm_completer_with_cause(model)? {
        CompleterOutcome::Built(c) => Some(c),
        CompleterOutcome::Unconfigured | CompleterOutcome::PrivacyBlocked => None,
    })
}

pub(crate) fn strip_json_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_open = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed)
        .trim();
    without_open
        .strip_suffix("```")
        .unwrap_or(without_open)
        .trim()
        .to_string()
}

fn load_numbered_chunks(
    conn: &Connection,
    source_chunks: &[ChunkRow],
) -> Result<Vec<NumberedChunk>> {
    let mut out = Vec::new();
    let mut seen_chunk_ids = HashSet::new();

    for chunk in source_chunks {
        if !seen_chunk_ids.insert(chunk.id) {
            continue;
        }
        let (doc_id, content_hash): (i64, String) = conn.query_row(
            "SELECT doc_id, content_hash FROM chunks WHERE id = ?1",
            [chunk.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let label = format!("C{}", out.len() + 1);
        out.push(NumberedChunk {
            label,
            chunk_id: chunk.id,
            doc_id,
            text: chunk.text.clone(),
            start_line: chunk.start_line,
            end_line: chunk.end_line,
            content_hash,
        });
    }

    let structural = build_structural_context(conn, source_chunks);
    if structural.is_empty() {
        return Ok(out);
    }

    let source_id_set: HashSet<i64> = source_chunks.iter().map(|c| c.id).collect();
    let entity_id = source_chunks
        .first()
        .map(|c| c.entity_id.as_str())
        .unwrap_or("");
    if !entity_id.is_empty() {
        let mut neighbor_ids = Vec::new();
        for chunk_id in source_chunks.iter().map(|c| c.id) {
            if let Ok(neighbors) = crate::graph::get_both(conn, chunk_id, entity_id, 1) {
                for n in neighbors {
                    if !source_id_set.contains(&n.chunk_id) {
                        neighbor_ids.push(n.chunk_id);
                    }
                }
            }
        }
        neighbor_ids.sort_unstable();
        neighbor_ids.dedup();
        neighbor_ids.truncate(5);

        for chunk_id in neighbor_ids {
            if !seen_chunk_ids.insert(chunk_id) {
                continue;
            }
            let row = conn.query_row(
                "SELECT doc_id, chunk_text, start_line, end_line, content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                },
            );
            if let Ok((doc_id, text, start_line, end_line, content_hash)) = row {
                let label = format!("C{}", out.len() + 1);
                out.push(NumberedChunk {
                    label,
                    chunk_id,
                    doc_id,
                    text,
                    start_line,
                    end_line,
                    content_hash,
                });
            }
        }
    }

    Ok(out)
}

fn mean_chunk_embedding(conn: &Connection, chunk_ids: &[i64]) -> Result<Option<Vec<f32>>> {
    if chunk_ids.is_empty() {
        return Ok(None);
    }
    let placeholders = chunk_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!("SELECT e.vector FROM embeddings e WHERE e.chunk_id IN ({placeholders})");
    let mut stmt = conn.prepare(&sql)?;
    let params: Vec<&dyn rusqlite::ToSql> = chunk_ids
        .iter()
        .map(|id| id as &dyn rusqlite::ToSql)
        .collect();
    let mut rows = stmt.query(params.as_slice())?;
    let mut vecs = Vec::new();
    while let Some(row) = rows.next()? {
        let bytes: Vec<u8> = row.get(0)?;
        vecs.push(bytes_to_f32(&bytes));
    }
    if vecs.is_empty() {
        return Ok(None);
    }
    let dim = vecs[0].len();
    let mut avg = vec![0.0_f32; dim];
    for v in &vecs {
        if v.len() != dim {
            continue;
        }
        for (a, b) in avg.iter_mut().zip(v) {
            *a += b;
        }
    }
    let n = vecs.len() as f32;
    avg.iter_mut().for_each(|x| *x /= n);
    Ok(Some(avg))
}

fn name_match_entities(
    conn: &Connection,
    source_path: &str,
    chunk_text: &str,
) -> Result<Vec<String>> {
    let stem = Path::new(source_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mut stmt = conn.prepare("SELECT id, name FROM live_entities WHERE deleted_at IS NULL")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let haystack = format!("{chunk_text}\n{stem}").to_lowercase();
    let mut matched = Vec::new();
    for row in rows {
        let (id, name) = row?;
        let name_lower = name.to_lowercase();
        if name_lower.is_empty() {
            continue;
        }
        if haystack.contains(&name_lower)
            || (!stem.is_empty() && (name_lower.contains(&stem) || stem.contains(&name_lower)))
        {
            matched.push(id);
        }
    }
    Ok(matched)
}

fn load_candidate_entities(
    conn: &Connection,
    source_path: &str,
    source_chunks: &[ChunkRow],
    mean_embedding: Option<&[f32]>,
    force_include: Option<&str>,
) -> Result<Vec<CandidateEntity>> {
    let chunk_text: String = source_chunks.iter().map(|c| c.text.as_str()).collect();
    let name_hits = name_match_entities(conn, source_path, &chunk_text)?;
    let mut scores: HashMap<String, f32> = HashMap::new();

    if let Some(query) = mean_embedding {
        let mut stmt = conn.prepare(
            "SELECT id, summary_embedding FROM live_entities
             WHERE deleted_at IS NULL AND summary_embedding IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        for row in rows {
            let (id, bytes) = row?;
            let vec = bytes_to_f32(&bytes);
            if vec.len() == query.len() {
                scores.insert(id, cosine_similarity(query, &vec));
            }
        }
    }

    for id in name_hits {
        scores.entry(id).or_insert(0.5);
    }

    let mut ranked: Vec<(String, f32)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    // §6.3(a): the owning hub named by the deposit's `hub:` frontmatter is
    // FORCE-INCLUDED as a candidate — deduplicated (already-ranked means
    // moved to rank 1), THEN the list truncates, so the owning hub can never
    // be candidate-gated away from its own deposit (#381-class hazard). A
    // dead id (not in live_entities) is never inserted.
    if let Some(hub) = force_include {
        let live = conn
            .query_row(
                "SELECT 1 FROM live_entities WHERE id = ?1 AND deleted_at IS NULL",
                [hub],
                |_| Ok(()),
            )
            .is_ok();
        if live {
            ranked.retain(|(id, _)| id != hub);
            ranked.insert(0, (hub.to_string(), f32::NEG_INFINITY));
        }
    }
    ranked.truncate(MAX_CANDIDATES);

    // Issue #378 (T3 re-review r3 M1, owner ruling 2026-11-27) + lane-1 Task
    // 10 (spec §2 "Inspected and excluded", §6.1): the synthesis prompt is a
    // READ path with TWO eligibility gates on candidate FACTS. (1) A
    // fully-forgotten fact fed in as a candidate can be paraphrased back into
    // a new live row the gate cannot hide. (2) A SUPERSEDED or EXPIRED fact
    // can do the same — superseded ≠ forgotten (spec §7 Rule 4), so BOTH
    // gates apply together. The candidate-fact query below interpolates the
    // SAME shared fragment `temporal_arms_sql` (which carries the forgotten
    // arm, the superseded arm and the valid_to arm), never a copy (#378
    // class); shape-probe errors propagate (fail-closed). Computed once for
    // the whole candidate loop.
    //
    // Binding (B-M3/B-m5): the fact read binds its `IN (...)` ids positionally
    // (`?N` via params_from_iter), so a named `:now` here would hit the
    // named-param index trap (Task 5 lesson). The sanctioned literal-now form
    // `arms_with_now_literal` folds the clock once instead — the same uniform
    // treatment as TraversalGate — leaving the
    // positional binds unchanged. Clock source: `wisdom_deposit::now_ms()`.
    let now_ms = crate::wisdom_deposit::now_ms();
    let temporal_arms = crate::wisdom_match::arms_with_now_literal(
        &crate::wisdom_match::temporal_arms_sql(&crate::wisdom_match::temporal_columns_shape_only(
            conn,
        )?),
        now_ms,
    );
    let mut out = Vec::new();
    for (entity_id, _) in ranked {
        let row = conn.query_row(
            "SELECT name, entity_type, summary FROM live_entities
             WHERE id = ?1 AND deleted_at IS NULL",
            [&entity_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        );
        if let Ok((name, entity_type, summary)) = row {
            let snippet: String = summary.chars().take(200).collect();
            // Transitive fact closure (r13-m3): the candidate's facts cover
            // the survivor ∪ its redirected losers, so recall on a survivor
            // returns the losers' facts too.
            let cluster = crate::db::entities::cluster_ids(conn, &entity_id)?;
            let placeholders = crate::db::entities::in_placeholders(&cluster);
            let mut fact_stmt = conn.prepare(&format!(
                "SELECT e.id, e.body FROM llm_wiki_entries e
                 WHERE e.entity_id IN ({placeholders}) AND e.deleted_at IS NULL{temporal_arms}
                 ORDER BY e.updated_at DESC LIMIT {MAX_FACTS_PER_CANDIDATE}"
            ))?;
            let facts = fact_stmt
                .query_map(rusqlite::params_from_iter(cluster.iter()), |r| {
                    Ok(CandidateFact {
                        id: r.get(0)?,
                        body: r.get(1)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            out.push(CandidateEntity {
                id: entity_id,
                name,
                entity_type,
                summary_snippet: snippet,
                facts,
            });
        }
    }
    Ok(out)
}

fn format_candidates_section(candidates: &[CandidateEntity]) -> String {
    if candidates.is_empty() {
        return "CANDIDATE ENTITIES: none — propose a new entity if warranted.\n".to_string();
    }
    let mut section = String::from(
        "CANDIDATE ENTITIES — copy existing_id and fact target_id values verbatim for updates/archives:\n",
    );
    for c in candidates {
        section.push_str(&format!(
            "- existing_id: {}, name: {}, type: {}, summary: {}\n",
            c.id, c.name, c.entity_type, c.summary_snippet
        ));
        for fact in &c.facts {
            let body_snip: String = fact.body.chars().take(120).collect();
            section.push_str(&format!("  - fact_id: {}, body: {}\n", fact.id, body_snip));
        }
    }
    section.push('\n');
    section
}

fn assemble_numbered_context(chunks: &[ChunkRow], numbered: &[NumberedChunk]) -> String {
    let mut body = assemble_librarian_context(chunks);
    for nc in numbered {
        let needle = nc.text.as_str();
        if let Some(pos) = body.find(needle) {
            let insert_at = body[..pos].rfind('\n').map(|i| i + 1).unwrap_or(pos);
            body.insert_str(insert_at, &format!("[{}] ", nc.label));
        }
    }
    body
}

/// Configured repo-hub areas vocabulary (spec 2026-11-14-areas §6.3):
/// RESOLVED hub entity id → that hub's ordered area names, loaded through
/// the Task 3 areas-file CACHED LOADER (`config::hub_resolver::load_areas_file`).
/// Only hubs with a loadable areas file appear; the prompt clause (§6.3b),
/// the validate-pass §6.6 vocabulary check, and the §6.5 NOCASE union all
/// read this one structure.
pub(crate) type AreasVocab = BTreeMap<String, Vec<String>>;

const SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE: &str =
            "You are a knowledge librarian. Analyze the document and emit structured JSON proposals for entity summary updates only. \
             Output ONLY valid JSON matching the schema — no markdown fences, no commentary.\n\n\
             Schema:\n\
             {\"proposals\":[{\"target\":{\"existing_id\":\"...\"}|{\"new\":{\"name\":\"...\",\"type\":\"person|project|concept|...\"}},\
             \"reasoning\":\"one paragraph why\",\"summary_update\":\"full replacement prose or null\",\"facts\":[],\"edges\":[],\"tasks\":[]}]}\n\n\
             Rules:\n\
             - Chunks are labeled [C1]..[Cn]; cite them in evidence arrays as \"C3\", \"C7\", etc.\n\
             - For updates/archives, target_id must be a fact_id from CANDIDATE ENTITIES.\n\
             - existing_id must be from CANDIDATE ENTITIES.\n\
             - In summarize mode: only summary_update — leave facts, edges, tasks as empty arrays.\n\
             - Contradictions with existing facts: propose fact_update or fact_archive+fact_add with reasoning (not in summarize mode).\n\
             - Memory leaves out what a better record already holds, and points to that record.\n\
             - Would an agent act differently knowing this?";

const SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE: &str =
            "You are a knowledge librarian. Analyze the document and emit structured JSON proposals for facts, edges, tasks, and optional summary updates. \
             Output ONLY valid JSON matching the schema — no markdown fences, no commentary.\n\n\
             Schema:\n\
             {\"proposals\":[{\"target\":{\"existing_id\":\"...\"}|{\"new\":{\"name\":\"...\",\"type\":\"person|project|concept|...\"}},\
             \"reasoning\":\"one paragraph why\",\"summary_update\":\"full replacement prose or null\",\
             \"facts\":[{\"op\":\"add|update|archive\",\"target_id\":null,\"area\":\"area name copied exactly from the target hub's areas list (hub targets only; omit otherwise)\",\"body\":\"...\",\"tags\":[],\"confidence\":\"certain|inferred\",\"evidence\":[\"C3\"]}],\
             \"edges\":[{\"source\":\"self\"|{\"existing_id\":\"...\"}|{\"new_name\":\"...\"},\"target\":\"self\"|{\"existing_id\":\"...\"}|{\"new_name\":\"...\"},\"edge_type\":\"...\"}],\
             \"tasks\":[{\"description\":\"...\",\"evidence\":[\"C2\"]}]}]}\n\n\
             Rules:\n\
             - Chunks are labeled [C1]..[Cn]; cite them in evidence arrays.\n\
             - For fact update/archive, target_id must be a fact_id from CANDIDATE ENTITIES.\n\
             - existing_id must be from CANDIDATE ENTITIES.\n\
             - Edge endpoints: \"self\" = this proposal's target entity; new_name refs sibling proposals in the same run.\n\
             - Do not modify ANCHOR TRUTH chunks; contradictions become fact_update or fact_archive proposals with reasoning.\n\
             - Memory leaves out what a better record already holds, and points to that record.\n\
             - Would an agent act differently knowing this?";

/// Build the synthesis system prompt for `mode`.
///
/// When `edge_vocabulary` is non-empty the prompt names the closed set of
/// legal `edge_type` values. Without this the model invents plausible-looking
/// snake_case types (issue #158 observed `has_open_bug_..._2026-09-09`, a
/// future date that appears nowhere in the corpus). Constraining generation
/// is cheaper than quarantining afterwards.
///
/// `edge_vocabulary` is the batch-wide default (the `tier_fact` partition
/// fallback; also the whole constraint when the run has no candidate
/// entities). `edge_vocabulary_by_target` carries per-candidate overrides
/// keyed by the entity id the proposal will target: a document that proposes
/// updates to several CandidateEntities must show each target its own
/// manifest vocabulary, because a single shared clause resolved from
/// `source_chunks.first()` lets edges aimed at other targets name types that
/// `commit::resolve_strict_edge_vocabulary` then rejects at commit time.
/// Per-target clauses are emitted as `For <id>: ...`; the model is told to
/// match the clause of the entity it targets.
///
/// The clause is appended verbatim to whichever mode's base text applies; the
/// caller decides whether a vocabulary is relevant at all (summarize mode
/// emits no edges, so it passes `&[]` and an empty map).
///
/// `node_vocabulary` (Task 3 / R2.4.1): the closed declared set for NEW
/// entities. Synthesize mode emits new entities (Summarize mode does NOT),
/// so Summarize ignores the parameter. For Synthesize mode a non-empty
/// vocabulary appends a closed-set clause mirroring the edge clause's
/// pattern: `entity_type` must be one of the listed values verbatim.
fn build_system_prompt(
    mode: SynthesisMode,
    edge_vocabulary: &[&str],
    edge_vocabulary_by_target: &BTreeMap<String, Vec<String>>,
    node_vocabulary: &[&str],
    areas_by_hub: &AreasVocab,
    guidance: Option<&str>,
) -> String {
    let mut prompt = String::from(match mode {
        SynthesisMode::Summarize => SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE,
        SynthesisMode::Synthesize => SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE,
    });
    if edge_vocabulary_by_target.is_empty() {
        if !edge_vocabulary.is_empty() {
            prompt.push_str(&format!(
                "\n\nUse ONLY the following edge_type values, exactly as written: {}. \
                 If no listed edge_type fits a relationship, omit the edge entirely \
                 rather than inventing a new type.",
                edge_vocabulary.join(", ")
            ));
        }
    } else {
        prompt.push_str(
            "\n\nEach candidate entity declares its own edge_type vocabulary. \
             For a proposal targeting existing_id X, use ONLY the edge_type values \
             listed for X (fall back to the shared list when X has none). \
             If no listed edge_type fits a relationship, omit the edge entirely \
             rather than inventing a new type.",
        );
        if !edge_vocabulary.is_empty() {
            prompt.push_str(&format!(
                "\nShared edge_type values (any target): {}.",
                edge_vocabulary.join(", ")
            ));
        }
        for (target, types) in edge_vocabulary_by_target {
            prompt.push_str(&format!(
                "\nFor {target}: use ONLY these edge_type values, exactly as written: {}.",
                types.join(", ")
            ));
        }
    }
    // R2.4.1 closed-set clause for nodes (Task 3): Synthesize mode only —
    // Summarize mode emits no new entities, so an empty node vocabulary
    // there would only over-constrain the model.
    if matches!(mode, SynthesisMode::Synthesize) && !node_vocabulary.is_empty() {
        prompt.push_str(&format!(
            "\n\nFor any new entity (entity_type on a new-target proposal), use ONLY the \
             following entity_type values, exactly as written: {}. \
             If no listed entity_type fits the entity, omit the entity entirely rather \
             than inventing a new type.",
            node_vocabulary.join(", ")
        ));
    }
    // Task 6 (§6.3b + §11.1 attach clause): one `For <hub>: areas = …` line
    // per configured hub IN the candidate set, keyed by the same RESOLVED id
    // the force-include inserted — never a merged list (two hubs can define
    // the same name). The model must copy an id that is actually in the set,
    // or the validate pass's candidate gate would drop its proposal (#381).
    if matches!(mode, SynthesisMode::Synthesize) && !areas_by_hub.is_empty() {
        prompt.push_str(
            "\n\nSome candidate entities above are repo hubs with AREAS — a fixed \
             list of area names for that hub. For a fact whose target is one of \
             those hubs, add an \"area\" field whose value is copied EXACTLY from \
             that hub's list; omit the \"area\" field for every other target. A \
             value outside the target hub's list is rejected. Area membership is \
             expressed ONLY through the fact \"area\" field — never through an \
             edge item. A statement attaches through the thing it concerns.",
        );
        for (hub, names) in areas_by_hub {
            prompt.push_str(&format!("\nFor {hub}: areas = {}.", names.join(", ")));
        }
    }
    // Task 6 (spec §C, Q1): brain guidance, Synthesize mode ONLY. Summarize
    // never receives the section, even when guidance is present. The text is
    // emitted VERBATIM (no `{{...}}` expansion, no truncation — the cap was
    // enforced at resolution in the ingest policy); the empty-after-trim gate
    // only decides presence, it does not alter the bytes.
    if matches!(mode, SynthesisMode::Synthesize) && guidance.is_some_and(|g| !g.trim().is_empty()) {
        prompt.push_str(&format!(
            "{}{}{}",
            GUIDANCE_SECTION_OPEN,
            guidance.unwrap_or_default(),
            GUIDANCE_SECTION_CLOSE
        ));
    }
    prompt
}

/// Resolve the strict edge vocabulary for one entity id, mirroring the
/// lookup order of the pre-fix call site: the entity id itself first, then
/// the `tier_fact` partition (manifests are seeded against partitions, so
/// new targets — whose entity id only exists after commit — always resolve
/// through the fallback).
///
/// Strict-only: in `emergent`/`off` mode the writer accepts undeclared
/// types, so telling the model the vocabulary is closed over-constrains it.
/// Anything else — no manifest, an empty vocabulary, a read error — returns
/// an empty vector, i.e. no constraint for this target.
fn resolve_entity_edge_vocabulary(conn: &Connection, entity_id: &str) -> Vec<String> {
    if entity_id.is_empty() {
        return Vec::new();
    }
    for lookup in [entity_id, "tier_fact"] {
        if lookup.is_empty() {
            continue;
        }
        match crate::wiki_graph::wiki_get_ontology(conn, lookup) {
            Ok(o) if o.mode == "strict" => {
                return o
                    .manifest
                    .map(|m| {
                        // Prompt the manifest's own spelling, deduplicated by
                        // the gate's rule. `edge_type_names` dedupes via
                        // `EdgeVocabulary::key`, so the prompt advertises
                        // exactly the set `commit_edge_add` admits — and
                        // advertises it in the casing the writer will store,
                        // rather than a lowercased shadow of it (issue #189:
                        // the trim/lowercase rule has one owner, and this is
                        // not it).
                        m.edge_type_names()
                            .into_iter()
                            .map(|n| n.trim().to_string())
                            .collect()
                    })
                    .unwrap_or_default();
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!(
                    "[synthesis] ontology read failed for {lookup}: {e:#}; \
                     edge vocabulary is not constrained for this target"
                );
            }
        }
    }
    Vec::new()
}

/// Resolve the strict NODE vocabulary for one entity id (Task 3, R2.4.1).
///
/// Mirrors [`resolve_entity_edge_vocabulary`] — entity id first, then
/// `tier_fact` fallback. Used to populate the closed-set clause in
/// `build_system_prompt` for Synthesize mode (new entities have no id
/// pre-commit, so the prompt always rides the `tier_fact` partition's
/// declared `node_types`).
///
/// Strict-only — same caveat as the edge vocabulary. Anything else returns
/// an empty vector (no clause), preserving today's unconstrained prompt
/// shape.
fn resolve_entity_node_vocabulary(conn: &Connection, entity_id: &str) -> Vec<String> {
    if entity_id.is_empty() {
        return Vec::new();
    }
    for lookup in [entity_id, "tier_fact"] {
        if lookup.is_empty() {
            continue;
        }
        match crate::wiki_graph::wiki_get_ontology(conn, lookup) {
            Ok(o) if o.mode == "strict" => {
                return o
                    .manifest
                    .map(|m| {
                        // The prompt must advertise the manifest's own spelling
                        // — the same rule the gate uses via
                        // `NodeVocabulary::canonicalize` / `from_manifest`. A
                        // casing mismatch between prompt and gate would
                        // mismatch on the very first hint. `NodeVocabulary`
                        // owns the normalization rule for NODE types (using
                        // `EdgeVocabulary::key` here made a second owner that
                        // could silently diverge).
                        let mut seen: std::collections::HashSet<String> =
                            std::collections::HashSet::new();
                        let mut out = Vec::new();
                        for node in &m.node_types {
                            let k = crate::db::entity_gate::NodeVocabulary::key(&node.type_name);
                            if seen.insert(k) {
                                out.push(node.type_name.trim().to_string());
                            }
                        }
                        out
                    })
                    .unwrap_or_default();
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!(
                    "[synthesis] ontology read failed for {lookup}: {e:#}; \
                     node vocabulary is not constrained for this target"
                );
            }
        }
    }
    Vec::new()
}

fn truncate_context(text: &str) -> String {
    let byte_limit = text
        .char_indices()
        .nth(CONTEXT_BYTE_LIMIT)
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    text[..byte_limit].to_string()
}

fn resolve_evidence(
    refs: &[String],
    chunk_by_label: &HashMap<String, &NumberedChunk>,
) -> Vec<StoredEvidenceChunk> {
    let mut out = Vec::new();
    for label in refs {
        let normalized = label.trim().trim_start_matches('[').trim_end_matches(']');
        if let Some(chunk) = chunk_by_label.get(normalized) {
            out.push(StoredEvidenceChunk {
                chunk_id: Some(chunk.chunk_id),
                content_hash: chunk.content_hash.clone(),
                quote: chunk.text.clone(),
                start_line: Some(chunk.start_line as i32),
                end_line: Some(chunk.end_line as i32),
                source_kind: None,
            });
        }
    }
    out
}

fn collect_sources(
    trigger_doc_id: i64,
    items: &[NewProposalItem],
    chunk_doc_ids: &HashMap<i64, i64>,
) -> Vec<NewProposalSource> {
    let mut sources = vec![NewProposalSource {
        doc_id: trigger_doc_id,
        role: ProposalSourceRole::Trigger,
    }];
    let mut seen = HashSet::from([trigger_doc_id]);
    for item in items {
        for ev in &item.evidence {
            if let Some(chunk_id) = ev.chunk_id {
                if let Some(&doc_id) = chunk_doc_ids.get(&chunk_id) {
                    if seen.insert(doc_id) {
                        sources.push(NewProposalSource {
                            doc_id,
                            role: ProposalSourceRole::Evidence,
                        });
                    }
                }
            }
        }
    }
    sources
}
/// Spec §A.7: the ONE lost-kind diagnostic message — Some exactly when a
/// deposit declared a `kind` AND its synthesis yielded a `fact_update` (the
/// declared kind cannot reach that row; Q8 settles that updates keep the
/// existing okf_type). Pure so the once-only rule is testable; the caller
/// prints the message at most once per synthesis run. The message names the
/// deposit source path and the targeted entry ids so a batch-ingest operator
/// can act on it (fold m-1).
pub(crate) fn lost_kind_diagnostic(
    deposit_kind: Option<&str>,
    yielded_update: bool,
    source_path: &str,
    updated_ids: &[&str],
) -> Option<String> {
    let kind = deposit_kind?;
    if yielded_update {
        Some(format!(
            "deposit kind '{kind}' is not applied to fact updates (updates keep the row's existing type) for {source_path} (updated entries: {})",
            if updated_ids.is_empty() {
                "none".to_string()
            } else {
                updated_ids.join(", ")
            }
        ))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_llm_output(
    raw: &LlmSynthesisOutput,
    mode: SynthesisMode,
    candidates: &[CandidateEntity],
    numbered: &[NumberedChunk],
    model: &str,
    trigger_doc_id: i64,
    areas: &AreasVocab,
    areas_configured: bool,
) -> Result<(Vec<ValidatedProposal>, Vec<String>, Vec<String>)> {
    let candidate_ids: HashSet<&str> = candidates.iter().map(|c| c.id.as_str()).collect();
    let injected_fact_ids: HashSet<&str> = candidates
        .iter()
        .flat_map(|c| c.facts.iter().map(|f| f.id.as_str()))
        .collect();
    let chunk_by_label: HashMap<String, &NumberedChunk> =
        numbered.iter().map(|c| (c.label.clone(), c)).collect();
    let chunk_doc_ids: HashMap<i64, i64> =
        numbered.iter().map(|c| (c.chunk_id, c.doc_id)).collect();

    let mut validated = Vec::new();
    // Task 6 (§6.3c/§6.5/§6.6): drops are REPORTED, never silent — the run
    // path logs these and the tests assert them. Legacy drops (unknown
    // non-hub target) stay silent, preserving today's behavior.
    let mut dropped: Vec<String> = Vec::new();
    // WI-B (#481): D7 reasons REPORTED but outside the failure predicate.
    let mut reported_drops: Vec<String> = Vec::new();
    // §6.5 union: all configured area names NOCASE, across every hub. A
    // new_name endpoint colliding with any of them would mint an entity that
    // shadows an area name.
    let area_names_lower: Vec<String> =
        areas.values().flatten().map(|n| n.to_lowercase()).collect();
    for llm_prop in &raw.proposals {
        // D7: the per-proposal reason count — the empty-item reason fires
        // only when this proposal added none of its own (no duplicates).
        let dropped_len_at_start = dropped.len();
        let (kind, entity_id, proposed_name, proposed_type) = match &llm_prop.target {
            LlmTarget::Existing { existing_id } => {
                if !candidate_ids.contains(existing_id.as_str()) {
                    // §6.3(c) + D7: ANY unknown target is REPORTED before the
                    // drop — still not committed, but never lost silently.
                    // WI-B (#481, owner ruling a) + r1 M5: the mode test runs
                    // BEFORE BOTH branches — the area/hub branch AND the
                    // plain "not a candidate entity" branch
                    // (`synthesis.rs:1150-1156`). A fact-only proposal with
                    // no `area` in Summarize mode is still a designed empty
                    // and must not fail the leg. When the proposal is NOT
                    // mode-eligible the drop goes to `reported_drops` —
                    // reported, but outside the `!dropped.is_empty()` failure
                    // predicate, so the leg completes AS a designed empty
                    // (§7.2 amendment, ruling cited). A MODE-ELIGIBLE item's
                    // unknown target still fails the leg (D7 mandates
                    // reporting; the ruling covers the designed-empty case
                    // only).
                    let reason = if areas.contains_key(existing_id)
                        || llm_prop.facts.iter().any(|f| f.area.is_some())
                    {
                        format!(
                            "proposal target {} dropped: not in the batch's candidate set (candidate gate); its facts were not committed",
                            clean_reason_value(existing_id)
                        )
                    } else {
                        // D7: an unknown non-hub target was previously a
                        // silent drop — report it with the D7 reason text.
                        format!(
                            "unknown existing_id {}: not a candidate entity",
                            clean_reason_value(existing_id)
                        )
                    };
                    if has_mode_eligible_item(mode, llm_prop) {
                        dropped.push(reason);
                    } else {
                        reported_drops.push(reason);
                    }
                    continue;
                }
                (
                    ProposalKind::UpdateEntity,
                    Some(existing_id.clone()),
                    None,
                    None,
                )
            }
            LlmTarget::New { new } => (
                ProposalKind::NewEntity,
                None,
                Some(new.name.clone()),
                Some(new.entity_type.clone()),
            ),
        };

        let mut items = Vec::new();

        if let Some(summary) = llm_prop
            .summary_update
            .as_ref()
            .filter(|s| !s.trim().is_empty())
        {
            items.push(NewProposalItem {
                id: generate_id("item_"),
                item_type: "summary_update".into(),
                target_id: None,
                payload: serde_json::json!({ "summary": summary }),
                evidence: Vec::new(),
            });
        }

        if mode == SynthesisMode::Synthesize {
            for fact in &llm_prop.facts {
                let evidence = resolve_evidence(&fact.evidence, &chunk_by_label);
                // §6.6: `area` is legal ONLY on a fact whose target is a
                // configured hub IN the candidate set, and the value must be
                // in THAT hub's areas file (exact match — the model cannot
                // slide in a near-duplicate like "deployment"). Every other
                // carrier — New targets (which carry no hub id), non-hub
                // existing targets, or out-of-vocabulary values — is
                // rejected AND reported.
                let validated_area: Option<&String> = match &fact.area {
                    None => None,
                    Some(area) => {
                        // §6.7 (M1 ruling): where NO areas are configured the
                        // machine stamps NULL and keeps the fact — the §6.6
                        // drop exists only where areas ARE configured. A
                        // CONFIGURED hub whose areas file failed to load is
                        // NOT the §6.7 exemption: the fact must not land
                        // silently as whole-repo, so it is dropped and
                        // reported like any other out-of-vocabulary area.
                        if areas.is_empty() {
                            if areas_configured {
                                dropped.push(format!(
                                    "fact_{} dropped: area \"{area}\" is not in the target's areas vocabulary (§6.6): areas are configured but no areas file loaded",
                                    fact.op
                                ));
                                continue;
                            }
                            None
                        } else {
                            let allowed = entity_id
                                .as_deref()
                                .and_then(|id| areas.get(id).map(|v| v.as_slice()));
                            match allowed {
                                Some(names) if names.iter().any(|n| n == area) => Some(area),
                                _ => {
                                    // m4: the label names the ACTUAL op — the
                                    // dropped item may be an update/archive too.
                                    //
                                    // Deferred (gauntlet finding 9): a pending
                                    // proposal whose area was valid at propose
                                    // time can go stale when a later
                                    // `areas rename` changes the vocabulary —
                                    // commit does not re-validate (settled
                                    // Task-6 architecture: commit has no
                                    // config and never re-checks vocabulary).
                                    // Follow-up issue owns any staleness
                                    // sweep; deliberately NOT fixed here.
                                    dropped.push(format!(
                                        "fact_{} dropped: area \"{area}\" is not in the target's areas vocabulary (§6.6)",
                                        fact.op
                                    ));
                                    continue;
                                }
                            }
                        }
                    }
                };
                match fact.op.as_str() {
                    "add" => {
                        let Some(body) = fact.body.as_ref().filter(|b| !b.trim().is_empty()) else {
                            continue;
                        };
                        let mut payload = serde_json::json!({
                            "body": body,
                            "tags": fact.tags,
                            "confidence": fact.confidence.as_deref().unwrap_or("inferred"),
                        });
                        // §6 (i): the validated area rides the fact_add
                        // payload; commit binds it verbatim (no re-check).
                        if let Some(area) = validated_area {
                            payload["area"] = serde_json::Value::String(area.clone());
                        }
                        items.push(NewProposalItem {
                            id: generate_id("item_"),
                            item_type: "fact_add".into(),
                            target_id: None,
                            payload,
                            evidence,
                        });
                    }
                    "update" => {
                        let Some(target_id) = fact.target_id.as_ref() else {
                            continue;
                        };
                        if !injected_fact_ids.contains(target_id.as_str()) {
                            continue;
                        }
                        let Some(body) = fact.body.as_ref().filter(|b| !b.trim().is_empty()) else {
                            continue;
                        };
                        items.push(NewProposalItem {
                            id: generate_id("item_"),
                            item_type: "fact_update".into(),
                            target_id: Some(target_id.clone()),
                            payload: serde_json::json!({
                                "body": body,
                                "tags": fact.tags,
                                "confidence": fact.confidence.as_deref().unwrap_or("inferred"),
                            }),
                            evidence,
                        });
                    }
                    "archive" => {
                        let Some(target_id) = fact.target_id.as_ref() else {
                            continue;
                        };
                        if !injected_fact_ids.contains(target_id.as_str()) {
                            continue;
                        }
                        items.push(NewProposalItem {
                            id: generate_id("item_"),
                            item_type: "fact_archive".into(),
                            target_id: Some(target_id.clone()),
                            payload: serde_json::json!({}),
                            evidence,
                        });
                    }
                    op => {
                        // D7: an unknown or unsupported fact op was
                        // previously a silent drop — report it with the
                        // D7 reason text.
                        dropped.push(format!("unsupported fact op {}", clean_reason_value(op)));
                    }
                }
            }

            for edge in &llm_prop.edges {
                // §6.5: a new_name endpoint NOCASE-equal to ANY configured
                // area name is dropped WITH a reason — such an entity would
                // shadow the area namespace. Near-duplicates that merely
                // extend the name are untouched. M2 ruling: EACH endpoint is
                // checked independently — a collision on EITHER (source OR
                // target) drops the edge.
                let colliding = [&edge.source, &edge.target]
                    .into_iter()
                    .find_map(|endpoint| {
                        let name = endpoint_new_name(endpoint)?;
                        area_names_lower
                            .iter()
                            .any(|n| *n == name.to_lowercase())
                            .then_some(name)
                    });
                if let Some(name) = colliding {
                    dropped.push(format!(
                        "edge_add dropped: new_name \"{name}\" collides (NOCASE) with a configured area name (§6.5)"
                    ));
                    continue;
                }
                items.push(NewProposalItem {
                    id: generate_id("item_"),
                    item_type: "edge_add".into(),
                    target_id: None,
                    payload: serde_json::json!({
                        "source": edge.source,
                        "target": edge.target,
                        "edge_type": edge.edge_type,
                    }),
                    evidence: Vec::new(),
                });
            }

            for task in &llm_prop.tasks {
                if task.description.trim().is_empty() {
                    continue;
                }
                items.push(NewProposalItem {
                    id: generate_id("item_"),
                    item_type: "task_add".into(),
                    target_id: None,
                    payload: serde_json::json!({
                        "description": task.description,
                        "priority": 0,
                    }),
                    evidence: resolve_evidence(&task.evidence, &chunk_by_label),
                });
            }
        }

        if items.is_empty() {
            // D7: a proposal that ends with no items gets one reason — but
            // only when it added none of its own (no duplicates, §7.2 case
            // e) and it carries a mode-eligible item (a designed empty gets
            // none, §7.2 case h).
            if dropped.len() == dropped_len_at_start && has_mode_eligible_item(mode, llm_prop) {
                let target = match &llm_prop.target {
                    LlmTarget::Existing { existing_id } => clean_reason_value(existing_id),
                    LlmTarget::New { new } => clean_reason_value(&new.name),
                };
                dropped.push(format!("proposal for {target} has no non-empty item"));
            }
            continue;
        }

        let proposal_id = generate_id("prop_");
        let sources = collect_sources(trigger_doc_id, &items, &chunk_doc_ids);
        validated.push(ValidatedProposal {
            proposal: NewProposal {
                id: proposal_id,
                kind,
                entity_id,
                proposed_name,
                proposed_type,
                reasoning: Some(llm_prop.reasoning.clone()),
                model: model.to_string(),
            },
            items,
            sources,
        });
    }
    Ok((validated, dropped, reported_drops))
}

/// D7 mode test, shared with the item loop in [`validate_llm_output`]:
/// `summary_update` has no mode gate; the fact, edge and task loops run
/// only in [`SynthesisMode::Synthesize`] (§12 item 16, RR-3 receipt). Kind
/// eligibility only — a mode-eligible fact with an empty body still counts,
/// so the empty-item reason fires for it (§7.2 case c), while a
/// Summarize-mode proposal carrying only facts is a designed empty and gets
/// no reason (§7.2 case h). A PRESENT `summary_update` counts as carried
/// even when BLANK — §1 normative: "a blank field counts as carried; only
/// a missing field does not" — so a blank-summary proposal is all-dropped,
/// not a designed empty (T3 ladder M1, 2026-12-09; the empty-item reason
/// fires for it).
fn has_mode_eligible_item(mode: SynthesisMode, prop: &LlmProposal) -> bool {
    prop.summary_update.is_some()
        || (mode == SynthesisMode::Synthesize
            && (!prop.facts.is_empty() || !prop.edges.is_empty() || !prop.tasks.is_empty()))
}

/// D7 normative value cleaning: remove every control character (newlines,
/// carriage returns and tabs included), then truncate the result to at most
/// 80 Unicode scalar values — so no UTF-8 sequence is split — and append
/// `...` when it truncated. Every D7-reason value goes through this so the
/// reason stays one line with a bounded value (§7.2 case i). Scope note
/// (T4 ladder MINOR 5): `char::is_control` is category Cc only —
/// U+2028/U+2029 and bidi format characters survive — and the PRE-EXISTING
/// §6.5/§6.6 reasons interpolate raw model values outside this helper
/// (byte-identical pins, §7.2 case i). The `dropped` list itself is not
/// length-capped.
fn clean_reason_value(value: &str) -> String {
    let without_controls: String = value.chars().filter(|c| !c.is_control()).collect();
    let mut cleaned: String = without_controls.chars().take(80).collect();
    if without_controls.chars().count() > 80 {
        cleaned.push_str("...");
    }
    cleaned
}

/// The string value of a `{ "new_name": ... }` edge endpoint, if any.
fn endpoint_new_name(v: &serde_json::Value) -> Option<String> {
    v.get("new_name")
        .and_then(|n| n.as_str())
        .map(|s| s.to_string())
}

fn write_synthesis_error(vault_root: Option<&Path>, msg: &str) {
    let Some(vault) = vault_root else {
        return;
    };
    let brain_dir = vault.join(".brain");
    let _ = std::fs::create_dir_all(&brain_dir);
    let log_path = brain_dir.join("errors.log");
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{timestamp}] {msg}\n");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

fn write_synthesized_event(conn: &Connection, entity_id: &str, summary: &str) -> Result<()> {
    let event_id = generate_id("evt_");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at)
         VALUES (?1, ?2, 'synthesized', ?3, NULL, ?4)",
        params![event_id, entity_id, summary, now_ms],
    )?;
    Ok(())
}
/// WI-B (#481): `parse_and_validate`'s result — (validated proposals,
/// predicate `dropped` reasons, reported-only `reported_drops`, eligible
/// count). Type alias keeps the signature clippy-`type_complexity` clean
/// without `#[allow]`.
type ParsedSynthesisOutput = (Vec<ValidatedProposal>, Vec<String>, Vec<String>, usize);

#[allow(clippy::too_many_arguments)]
fn parse_and_validate(
    raw_json: &str,
    mode: SynthesisMode,
    candidates: &[CandidateEntity],
    numbered: &[NumberedChunk],
    model: &str,
    trigger_doc_id: i64,
    areas: &AreasVocab,
    areas_configured: bool,
) -> Result<ParsedSynthesisOutput> {
    let stripped = strip_json_fences(raw_json);
    let parsed: LlmSynthesisOutput =
        serde_json::from_str(&stripped).context("invalid synthesis JSON")?;
    // D6 discriminator input: how many raw proposals carry a mode-eligible
    // item. Computed with the SAME helper the item loop uses, so the mode
    // test cannot drift apart (§4 D6).
    let eligible = parsed
        .proposals
        .iter()
        .filter(|p| has_mode_eligible_item(mode, p))
        .count();
    let (validated, dropped, reported_drops) = validate_llm_output(
        &parsed,
        mode,
        candidates,
        numbered,
        model,
        trigger_doc_id,
        areas,
        areas_configured,
    )?;
    Ok((validated, dropped, reported_drops, eligible))
}

fn call_llm_with_retry(completer: &dyn LlmCompleter, system: &str, user: &str) -> Result<String> {
    let first = completer.complete(system, user)?;
    match parse_json_only(&first) {
        Ok(_) => Ok(first),
        Err(first_err) => {
            let retry_user = format!(
                "{user}\n\nYour previous response was invalid JSON: {first_err}. \
                 Reply with ONLY valid JSON matching the schema."
            );
            let second = completer.complete(system, &retry_user)?;
            parse_json_only(&second)?;
            Ok(second)
        }
    }
}

fn parse_json_only(raw: &str) -> Result<()> {
    let stripped = strip_json_fences(raw);
    let _: LlmSynthesisOutput = serde_json::from_str(&stripped)?;
    Ok(())
}

pub(super) fn auto_approve_proposal(
    conn: &mut Connection,
    proposal_id: &str,
) -> Result<CommitResult> {
    auto_approve_proposal_with(conn, proposal_id, |_, _| Ok(()))
}

/// [`auto_approve_proposal`] with a last write inside the commit transaction.
fn auto_approve_proposal_with(
    conn: &mut Connection,
    proposal_id: &str,
    in_tx: impl FnOnce(&Connection, &[CommittedRef]) -> Result<()>,
) -> Result<CommitResult> {
    let detail =
        get_proposal_detail(conn, proposal_id)?.context("proposal missing after insert")?;
    let decisions: Vec<ItemDecision> = detail
        .items
        .iter()
        .map(|item| ItemDecision {
            item_id: item.id.clone(),
            decision: ItemDecisionKind::Accept,
            edited_payload: None,
        })
        .collect();
    // Write-time entry embedding: best-effort. If the profile can't be loaded
    // we fall back to `None` — the row still commits, and the runtime
    // `embed_sweep` will fill the NULL `embedding_blob` later. Matches the
    // fallback rule documented in `task-R3-brief.md`.
    let embed_profile =
        crate::retrieval::load_embed_profile(&crate::retrieval::resolve_brain_paths().config_path)
            .ok();
    resolve_proposal_with(
        conn,
        proposal_id,
        &decisions,
        None,
        ResolveOptions {
            auto_approve: true,
            embed_profile,
            // Deposit-origin entries minted by auto-approved synthesis carry
            // the configured tier too — the librarian is exactly the writer
            // spec §3.2 names.
            deposit_default_tier: Some(crate::config::BrainConfig::deposit_default_tier_on_disk()),
            ..Default::default()
        },
        in_tx,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_synthesis(
    conn: &mut Connection,
    source_path: &str,
    source_chunks: &[ChunkRow],
    trigger_doc_id: i64,
    model: &str,
    mode: SynthesisMode,
    auto_approve: bool,
    vault_root: Option<&Path>,
    force: bool,
    deposit_hub: Option<&str>,
    deposit_kind: Option<&str>,
    areas: &AreasVocab,
) -> Result<()> {
    let completer = build_llm_completer(model)?
        .context("LLM provider not configured (or blocked by strict privacy mode)")?;
    // Record the CONFIGURED model (the one that will actually serve the call),
    // not the caller's fallback recommendation.
    let watermark_model = active_generation_model(model);
    // §6.6: the §6.7 NULL-stamp exemption is keyed on CONFIGURATION, not on
    // the loaded vocabulary — a configured hub whose areas file failed to
    // load must drop (and report) area-bearing facts, never stamp them NULL.
    let areas_configured = super::wisdom_config_for_conn(conn)
        .map(|c| !c.areas_paths.is_empty())
        .unwrap_or(false);
    run_synthesis_areas_with_completer(
        conn,
        source_path,
        source_chunks,
        trigger_doc_id,
        mode,
        auto_approve,
        vault_root,
        completer.as_ref(),
        watermark_model.as_str(),
        force,
        deposit_hub,
        deposit_kind,
        areas,
        areas_configured,
    )
}

/// Mark a document as synthesized: watermark its current content hash and
/// the active model that produced the proposal. One atomic UPDATE, issued
/// only after proposals were successfully inserted — a synthesis failure
/// (LLM error, validation failure) leaves the watermark unset so the doc is
/// retried on the next run.
fn write_synth_watermark(conn: &Connection, doc_id: i64, model: &str) -> Result<()> {
    conn.execute(
        "UPDATE documents SET synth_hash = hash, synth_model = ?2, synth_at = unixepoch() WHERE id = ?1",
        rusqlite::params![doc_id, model],
    )?;
    Ok(())
}

pub(crate) fn llm_generation_configured() -> LlmGenerationReadiness {
    // "Usable NOW" semantics: Usable only when a completer can actually be
    // built under the current config AND privacy mode. A Strict-mode
    // External provider reports PrivacyBlocked — callers (kick ledger,
    // audit rows) want what can run now, not what is merely configured.
    // Single load (spec §6.5, review finding B1): the variant is decided by
    // the SAME load that built (or refused to build) the completer; the
    // Unconfigured arm's diagnostic re-load below PRINTS ONLY and must
    // never change the outcome.
    match build_llm_completer_with_cause(&active_generation_model("llama3.2:3b")) {
        Ok(CompleterOutcome::Built(_)) => LlmGenerationReadiness::Usable,
        Ok(CompleterOutcome::PrivacyBlocked) => LlmGenerationReadiness::PrivacyBlocked,
        Ok(CompleterOutcome::Unconfigured) => {
            // CI 2026-11-20/24: the completer build fired the
            // silent-default path while the SAME path loaded a valid
            // External config seconds later. load_lenient records WHY it
            // fell back; surface it. The re-load here is diagnostic only:
            // it reads the same path the completer build just read and
            // prints whatever state the file is in NOW (a miss-then-hit
            // pair is itself the evidence). It never decides the variant.
            let brain_dir_str = crate::get_brain_dir_inner();
            let brain_path = std::path::Path::new(&brain_dir_str);
            let diag_paths = crate::retrieval::BrainPaths {
                brain_dir: brain_path.to_path_buf(),
                config_path: crate::inference::config::config_path(brain_path),
                db_path: brain_path.join("brain.db"),
            };
            let cfg_exists = diag_paths.config_path.exists();
            let diag = match crate::config::BrainConfig::load_lenient(&diag_paths) {
                Ok(report) => format!(
                    "Ok(provider={:?} gen_missing={} emb_missing={} vault_missing={} privacy_missing={} diagnostics={:?})",
                    report.config.generation.provider,
                    report.generation_missing,
                    report.embedding_missing,
                    report.vault_path_missing,
                    report.privacy_missing,
                    report.diagnostics,
                ),
                Err(e) => format!("Err({e:#})"),
            };
            eprintln!(
                "[llm_generation_configured] UNCONFIGURED: brain_dir={brain_dir_str} \
                 cfg={} exists={cfg_exists} re-load={diag}",
                diag_paths.config_path.display()
            );
            LlmGenerationReadiness::Unconfigured
        }
        Err(e) => {
            eprintln!("[llm_generation_configured] completer build failed: {e:#}");
            LlmGenerationReadiness::Unconfigured
        }
    }
}

/// UNSCOPED completer seam: pre-areas signature, byte-identical behavior.
/// Test-only since Task 6 — production rides
/// [`run_synthesis_areas_with_completer`] with the hub read from
/// `librarian::read_deposit_hub`.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_synthesis_with_completer(
    conn: &mut Connection,
    source_path: &str,
    source_chunks: &[ChunkRow],
    trigger_doc_id: i64,
    mode: SynthesisMode,
    auto_approve: bool,
    vault_root: Option<&Path>,
    completer: &dyn LlmCompleter,
    watermark_model: &str,
    force: bool,
) -> Result<()> {
    // UNSCOPED seam: no hub signal, no areas vocabulary. Pre-areas behavior,
    // byte-identical — the LEDGER's UNSCOPED pins ride this entry point.
    run_synthesis_areas_with_completer(
        conn,
        source_path,
        source_chunks,
        trigger_doc_id,
        mode,
        auto_approve,
        vault_root,
        completer,
        watermark_model,
        force,
        None,
        None,
        &BTreeMap::new(),
        false,
    )
}

/// Fold T3-1d m4: guidance load diagnostics print ONCE per process, not
/// once per document — every document of an ingest under a malformed
/// config resolves the same broken guidance, and repeating the identical
/// line per document drowned the log. dm4 (Fable delta c2): the latch is
/// KEYED on the diagnostic identity (its code + message — the message
/// carries the offending key where one exists), so a later DIFFERENT
/// diagnostic still prints in the same process instead of being suppressed
/// by the first one forever. The once-latch is a process-wide static; the
/// helper is a free `pub(crate)` fn so the print-once contract is
/// assertable via the child-re-exec stderr harness (see the
/// `guidance_load_diagnostics_print_exactly_once` test).
pub(crate) fn emit_guidance_load_diagnostics_once(
    source_path: &str,
    diagnostics: &[crate::config::GuidanceDiagnostic],
) {
    static GUIDANCE_DIAG_PRINTED: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashSet<String>>,
    > = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    for d in diagnostics {
        // Key = code + message (the offending key lives in the message).
        let key = format!("{}|{}", d.code, d.message);
        let mut printed = GUIDANCE_DIAG_PRINTED.lock().unwrap_or_else(|e| {
            // A panicked holder must not silence diagnostics forever.
            e.into_inner()
        });
        if printed.insert(key) {
            eprintln!(
                "[librarian] guidance resolution for {source_path}: {} {}",
                d.code, d.message
            );
        }
    }
}

/// The assembled synthesis context, before and after truncation.
/// Shared by synthesis and the leave-out window check (#422).
struct AssembledContext {
    candidates: Vec<CandidateEntity>,
    numbered: Vec<NumberedChunk>,
    #[cfg_attr(not(test), allow(dead_code))]
    candidates_section: String,
    #[cfg_attr(not(test), allow(dead_code))]
    context_body: String,
    #[cfg_attr(not(test), allow(dead_code))]
    full_context: String,
    truncated: String,
}

fn assemble_synthesis_context(
    conn: &Connection,
    source_path: &str,
    source_chunks: &[ChunkRow],
    deposit_hub: Option<&str>,
) -> Result<AssembledContext> {
    let chunk_ids: Vec<i64> = source_chunks.iter().map(|c| c.id).collect();
    let mean_embedding = mean_chunk_embedding(conn, &chunk_ids)?;
    let candidates = load_candidate_entities(
        conn,
        source_path,
        source_chunks,
        mean_embedding.as_deref(),
        deposit_hub,
    )?;
    let numbered = load_numbered_chunks(conn, source_chunks)?;

    let context_body = assemble_numbered_context(source_chunks, &numbered);
    let structural = build_structural_context(conn, source_chunks);
    let candidates_section = format_candidates_section(&candidates);
    let full_context = if structural.is_empty() {
        format!("{candidates_section}{context_body}")
    } else {
        format!("{candidates_section}{context_body}\n{structural}")
    };
    let truncated = truncate_context(&full_context);
    Ok(AssembledContext {
        candidates,
        numbered,
        candidates_section,
        context_body,
        full_context,
        truncated,
    })
}

/// Scoped form of [`run_synthesis_with_completer`] (Task 6, spec §6):
/// `deposit_hub` is the RESOLVED owning hub from the deposit's `hub:`
/// frontmatter (None = absent/unresolved — degrade, never error) and
/// `areas` carries the configured hubs' area names for the per-hub prompt
/// clause, the force-include, and the validate-pass §6.5/§6.6 checks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_synthesis_areas_with_completer(
    conn: &mut Connection,
    source_path: &str,
    source_chunks: &[ChunkRow],
    trigger_doc_id: i64,
    mode: SynthesisMode,
    auto_approve: bool,
    vault_root: Option<&Path>,
    completer: &dyn LlmCompleter,
    watermark_model: &str,
    force: bool,
    deposit_hub: Option<&str>,
    deposit_kind: Option<&str>,
    areas: &AreasVocab,
    areas_configured: bool,
) -> Result<()> {
    if !force {
        // Watermark gate: skip docs whose content hash and active model
        // match the last successful synthesis. No LLM call is made.
        let row: Option<(String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT hash, synth_hash, synth_model FROM documents WHERE id = ?1",
                [trigger_doc_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((hash, synth_hash, synth_model)) = row {
            if super::is_doc_clean(
                synth_hash.as_deref(),
                synth_model.as_deref(),
                &hash,
                watermark_model,
            ) {
                return Ok(());
            }
        }
    }
    // #346 W5: the statement date the source file gives rides each new or
    // replacement fact. Read BEFORE the model call, so an edit made while it
    // runs cannot date statements it never saw. Unreadable or undated reads as
    // absent (NULL).
    let source_date = std::fs::read_to_string(source_path)
        .ok()
        .and_then(|content| crate::librarian::precedence::source_date_ms(&content));
    let AssembledContext {
        candidates,
        numbered,
        truncated,
        ..
    } = assemble_synthesis_context(conn, source_path, source_chunks, deposit_hub)?;
    let read = read_snapshot(conn, trigger_doc_id, &numbered)?;

    // Constrain edge extraction to each target's declared vocabulary (#158).
    // Summarize mode emits no edges, so it never carries a vocabulary.
    //
    // The lookup mirrors the intent of `db::commit::resolve_strict_edge_vocabulary`
    // on both axes, because a prompt looser or tighter than the gate that judges
    // its output is worse than no prompt constraint at all:
    //   - Per candidate. A document can propose updates to several
    //     CandidateEntities with different manifests; resolving one shared
    //     vocabulary from `source_chunks.first()` gave every proposal the
    //     first entity's vocabulary, so edges for other targets named types
    //     the commit gate then rejected. Each candidate's id is known
    //     pre-prompt, so resolve per id. `new` targets have no id until
    //     commit, so they ride the shared `tier_fact` fallback below.
    //   - Two-id order, direct hit preferred. Chunks carry curated ids, but
    //     manifests are seeded against partitions, so a direct lookup on the
    //     curated id normally misses; `tier_fact` is the canonical seeded
    //     partition.
    //   - Strict-only. In `emergent`/`off` mode the writer accepts undeclared
    //     types, so telling the model the vocabulary is closed over-constrains it.
    // Anything else — no manifest, non-strict mode, an empty vocabulary, a read
    // error — degrades to today's unconstrained prompt, byte-identical.
    let mut vocab_by_target: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let vocab_owned: Vec<String> = match mode {
        SynthesisMode::Summarize => Vec::new(),
        SynthesisMode::Synthesize => {
            let shared = resolve_entity_edge_vocabulary(
                conn,
                source_chunks
                    .first()
                    .map(|c| c.entity_id.as_str())
                    .unwrap_or(""),
            );
            for candidate in &candidates {
                let resolved = resolve_entity_edge_vocabulary(conn, &candidate.id);
                if !resolved.is_empty() {
                    vocab_by_target.insert(candidate.id.clone(), resolved);
                }
            }
            shared
        }
    };
    let vocab: Vec<&str> = vocab_owned.iter().map(String::as_str).collect();

    // R2.4.1 (Task 3): resolve the NODE vocabulary for new entities.
    // Summarize mode emits no new entities, so the resolved vocabulary
    // there is empty (the closed-set clause in `build_system_prompt` only
    // fires for Synthesize mode). New entities have no id pre-commit, so
    // the resolver falls back to the `tier_fact` partition's manifest —
    // same pattern the edge vocabulary uses for new targets
    // (`synthesis.rs:1167-1168`).
    let node_vocab_owned: Vec<String> = match mode {
        SynthesisMode::Summarize => Vec::new(),
        SynthesisMode::Synthesize => resolve_entity_node_vocabulary(
            conn,
            source_chunks
                .first()
                .map(|c| c.entity_id.as_str())
                .unwrap_or(""),
        ),
    };
    let node_vocab: Vec<&str> = node_vocab_owned.iter().map(String::as_str).collect();
    // Task 6 (§6.3b): the clause lists only configured hubs IN the candidate
    // set — an unresolved id in the clause would reproduce the #381 drop.
    let areas_by_hub: AreasVocab = if matches!(mode, SynthesisMode::Synthesize) {
        areas
            .iter()
            .filter(|(id, _)| candidates.iter().any(|c| c.id == **id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    } else {
        BTreeMap::new()
    };
    // Task 6 (spec §C): resolve the Librarian guidance ONCE per document via
    // the Task 5 policy route — the same cached `IngestPolicy` the tier gate
    // uses, so the configured vault root makes absolute `source_path` values
    // resolve. No guidance (empty-after-trim, tie refusal, cap refusal, no
    // config) degrades to today's prompt, byte-identical.
    let guidance_resolution =
        crate::config::ingest_policy_for_db(conn.path()).guidance_for(source_path, vault_root);
    // Fold T3-1d m4: the load-diagnostic line fires ONCE per process, not
    // once per document — every document of an ingest with a malformed
    // config resolves the same broken guidance and would otherwise repeat
    // the identical line per document. The helper is a free fn so the
    // print-once contract is unit-testable via the child-re-exec harness.
    emit_guidance_load_diagnostics_once(source_path, &guidance_resolution.diagnostics);
    let system = build_system_prompt(
        mode,
        &vocab,
        &vocab_by_target,
        &node_vocab,
        &areas_by_hub,
        guidance_resolution.guidance.as_deref(),
    );
    let user = format!("Document to analyze:\n\n{truncated}");

    let raw = match call_llm_with_retry(completer, &system, &user) {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("synthesis JSON failure for {source_path}: {e:#}");
            return finish_failed_synthesis(conn, trigger_doc_id, source_path, vault_root, msg);
        }
    };

    let (mut validated, dropped, reported_drops, eligible) = match parse_and_validate(
        &raw,
        mode,
        &candidates,
        &numbered,
        watermark_model,
        trigger_doc_id,
        areas,
        areas_configured,
    ) {
        Ok(v) => v,
        Err(e) => {
            let msg = format!("synthesis validation failure for {source_path}: {e:#}");
            return finish_failed_synthesis(conn, trigger_doc_id, source_path, vault_root, msg);
        }
    };
    // §6.3(c)/§6.5/§6.6: reported drops are journaled to stderr so a proposal
    // that names a ranked-out hub or collides with the area namespace is
    // never lost silently. Still not committed.
    for reason in dropped.iter().chain(reported_drops.iter()) {
        eprintln!("[librarian] synthesis drop for {source_path}: {reason}");
    }

    // Spec §A.5/§A.8: the deposit's ONE declared kind stamps EVERY validated
    // fact_add payload, AFTER the builder ran. The model never emits the kind
    // (a model-returned `kind` is dropped by the builder); only the deposit
    // frontmatter types a fact. Mirrors §6(i) — the value rides the payload;
    // commit binds it verbatim.
    let yield_update = validated
        .iter()
        .any(|p| p.items.iter().any(|i| i.item_type == "fact_update"));
    if let Some(kind) = deposit_kind {
        for prop in &mut validated {
            for item in &mut prop.items {
                if item.item_type == "fact_add" {
                    item.payload["kind"] = serde_json::Value::String(kind.to_string());
                }
            }
        }
    }
    // Spec §A.7: a declared kind on a deposit whose synthesis yields an
    // UPDATE is lost (Q8 — updates keep the row's existing okf_type). Report
    // it ONCE; never change the row. The message names the deposit and the
    // targeted entry ids (already carried by the validated items) so a batch
    // operator can act on it (fold m-1).
    let updated_ids: Vec<&str> = validated
        .iter()
        .flat_map(|p| p.items.iter())
        .filter(|i| i.item_type == "fact_update")
        .filter_map(|i| i.target_id.as_deref())
        .collect();
    if let Some(msg) = lost_kind_diagnostic(deposit_kind, yield_update, source_path, &updated_ids) {
        eprintln!("[librarian] {msg}");
    }

    if validated.is_empty() {
        // #331 (ruling 2A) / D6: all-dropped output is a failure. The
        // discriminator is "any reported drop OR the raw output carries at
        // least one mode-eligible item, with `validated` empty" — never
        // `dropped.len()` alone, which missed every silent drop before D7.
        // In Summarize mode a proposal carrying only facts is a designed
        // empty (`has_mode_eligible_item` = false): with no reported drop
        // it stays Ok and stamps the watermark, exactly like
        // `{"proposals": []}` — otherwise D6 would turn a designed empty
        // into a failed leg and re-pay the LLM call (§7.2 case h guards
        // this; a pure area-vocabulary output keeps today's message
        // byte-identical because the join shape below is unchanged).
        // WI-B: `reported_drops` are journaled but never feed this predicate
        // (§7.2 designed-empty amendment, owner ruling a).
        if !dropped.is_empty() || eligible > 0 {
            // House style for "no proposals because it failed" (#298):
            // typed SynthesisFailure → kick "failed" with the drop reasons.
            // Every drop class the D7 table enumerates reports a reason
            // (pinned by synth331_every_known_drop_class_produces_a_reason);
            // the known residual classes that still reach this fallback —
            // the archive-op paths (Errata (19a)) — are the reason this
            // text exists at all, so it is NOT purely defensive.
            let reasons = if dropped.is_empty() {
                "no drop reason recorded".to_string()
            } else {
                dropped.join("; ")
            };
            return finish_failed_synthesis(
                conn,
                trigger_doc_id,
                source_path,
                vault_root,
                format!("synthesis dropped every item for {source_path}: {reasons}"),
            );
        }
        // {"proposals": []} or designed empties only: unchanged — watermark + Ok.
        write_synth_watermark(conn, trigger_doc_id, watermark_model)?;
        return Ok(());
    }

    // Issue #299: the delete-event pass can remove the note's `documents`
    // row while synthesis sits in its LLM leg (nightly reconcile-trigger dotfiles
    // live only ~3s). The DB correctly refuses writes that reference the
    // deleted note, and the delete+reconcile pass already owns that state — so
    // before writing anything, skip quietly when the trigger row is gone.
    if !trigger_document_exists(conn, trigger_doc_id)? {
        eprintln!("[synthesis] source vanished mid-synthesis, skipping writes: {source_path}");
        return Ok(());
    }

    for bundle in &mut validated {
        // Every source's version as read; commit attests these (Path B).
        let read_sources: Vec<serde_json::Value> = bundle
            .sources
            .iter()
            .filter_map(|s| {
                let doc = read.get(&s.doc_id)?;
                Some(serde_json::json!({ "doc_id": s.doc_id, "doc_hash": doc.hash }))
            })
            .collect();
        for item in &mut bundle.items {
            item.payload["read_sources"] = read_sources.clone().into();
            stamp_source_docs(item, &numbered, &read);
            if let Some(date) = source_date {
                stamp_valid_from(item, date);
            }
        }
    }

    for bundle in validated {
        // Test-only seam (Tier-1.5 rung-1 finding): arms a mid-loop delete
        // so the arbiter branch below can be exercised in situ — a
        // production no-op, compiled out of non-test builds.
        #[cfg(test)]
        test_mid_loop_delete_hook(conn, source_path)?;
        if let Err(e) = write_proposal_bundle(conn, source_path, &bundle, auto_approve, &read) {
            // Belt-and-braces for the same race one bundle later (the
            // delete can land BETWEEN bundle writes): a constraint refusal
            // is only benign when the trigger row is actually gone — if the
            // document still exists, this is a real bug and stays loud.
            // `Ok(false)` (not `?`) keeps a failed existence probe from
            // masking the original write error; the FK text rides in the
            // skip line so an entity/edge FK refusal swallowed here stays
            // diagnosable in the journal.
            let doc_gone = matches!(trigger_document_exists(conn, trigger_doc_id), Ok(false));
            // Two benign refusals share this skip: (1) the sources FK — the
            // trigger document itself is gone; (2) the typed D1 bail from
            // `resolve_proposal` — a cited source was deleted before the
            // auto-approve could commit (the proposal stays pending with
            // its D3 provenance). Anything else stays loud.
            let source_vanished = e
                .downcast_ref::<crate::db::commit::SourceVanished>()
                .is_some();
            if (is_fk_violation(&e) && doc_gone) || source_vanished {
                // The pending-proposal suffix is only truthful when the
                // proposal row actually survived: a refused insert_proposal
                // rolls back (no row), so probe before claiming it.
                let pending = matches!(
                    conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM curated_proposals
                          WHERE id = ?1 AND status = 'pending')",
                        [&bundle.proposal.id],
                        |r| r.get::<_, i64>(0),
                    ),
                    Ok(1)
                );
                let suffix = if pending {
                    format!(
                        " (proposal {} left pending with D3 provenance)",
                        bundle.proposal.id
                    )
                } else {
                    " (no proposal row written)".to_string()
                };
                eprintln!(
                    "[synthesis] source vanished mid-synthesis ({e:#}), skipped proposal writes: {source_path}{suffix}"
                );
                // A vanished EVIDENCE source (typed bail, trigger alive)
                // only kills this bundle: later bundles are independent and
                // must still write. Only a gone TRIGGER ends the run — its
                // remaining bundles cannot be written.
                if source_vanished {
                    continue;
                }
                return Ok(());
            }
            return Err(e);
        }
    }

    write_synth_watermark(conn, trigger_doc_id, watermark_model)?;

    Ok(())
}

/// True when the trigger document row still exists. The arbiter for the
/// issue-#299 benign skip: the delete-event pass removes only the
/// `documents` row (chunks cascade), so a missing row means the note was
/// deleted mid-synthesis and no write against it can be meaningful.
///
/// Scope note (Tier-1.5 rung 5): only the TRIGGER document gates the skip.
/// A deleted EVIDENCE source at insert time yields an FK refusal with the
/// trigger alive and propagates as a hard error — pre-existing behavior,
/// deliberately out of scope for #299 (the watermark is withheld, so the
/// next sweep re-attempts once the evidence source is restored).
fn trigger_document_exists(conn: &Connection, doc_id: i64) -> Result<bool> {
    let found: Option<i64> = conn
        .query_row("SELECT 1 FROM documents WHERE id = ?1", [doc_id], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(found.is_some())
}

/// Close out a synthesis that produced no proposals because it failed.
/// #298 honesty: that is a FAILURE, not a quiet success, so the deposit kick
/// records `failed` with this message (typed so the pipeline worker adds no
/// journal write of its own). The issue-#299 exception still holds: when the
/// trigger document is gone the delete+reconcile pass owns the state, so the run
/// stays a benign skip. `Ok(false)` (not `?`) keeps a failed existence probe
/// from masking the synthesis failure.
fn finish_failed_synthesis(
    conn: &Connection,
    trigger_doc_id: i64,
    source_path: &str,
    vault_root: Option<&Path>,
    msg: String,
) -> Result<()> {
    write_synthesis_error(vault_root, &msg);
    if matches!(trigger_document_exists(conn, trigger_doc_id), Ok(false)) {
        eprintln!("[synthesis] source vanished mid-synthesis, skipping failure: {source_path}");
        return Ok(());
    }
    Err(anyhow::Error::new(SynthesisFailure(msg)))
}

/// True when the error chain is SQLite refusing a foreign-key reference —
/// extended code 787 (`SQLITE_CONSTRAINT_FOREIGNKEY`), not the primary
/// `ConstraintViolation` class, which also covers UNIQUE/NOT NULL/CHECK
/// refusals that must NOT be classified as the benign source-vanished skip.
/// Used only alongside a confirmed missing trigger row — see the issue-#299
/// skip in [`run_synthesis_with_completer`].
fn is_fk_violation(e: &anyhow::Error) -> bool {
    e.chain().any(|cause| {
        cause
            .downcast_ref::<rusqlite::Error>()
            .and_then(|re| re.sqlite_error())
            .is_some_and(|se| se.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY)
    })
}

#[cfg(test)]
mod fk_violation_tests {
    use super::is_fk_violation;

    fn err(extended_code: i32) -> anyhow::Error {
        anyhow::Error::from(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(extended_code),
            None,
        ))
    }

    #[test]
    fn foreign_key_refusal_is_fk_violation() {
        // Issue-#299 production signature (SQLITE_CONSTRAINT_FOREIGNKEY).
        assert!(is_fk_violation(&err(
            rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
        )));
    }

    #[test]
    fn other_constraint_refusals_are_not_fk_violations() {
        // Same primary class (19, ConstraintViolation) but NOT a foreign-key
        // refusal: UNIQUE (2067), NOT NULL (1299), CHECK (275).
        for code in [
            rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE,
            rusqlite::ffi::SQLITE_CONSTRAINT_NOTNULL,
            rusqlite::ffi::SQLITE_CONSTRAINT_CHECK,
        ] {
            assert!(
                !is_fk_violation(&err(code)),
                "extended code {code} must not classify as FK"
            );
        }
        // Non-SQLite errors (e.g. the wrapper's own bails) classify false.
        assert!(!is_fk_violation(&anyhow::anyhow!(
            "proposal requires at least one item"
        )));
    }
}

/// Test-only seam for the issue-#299 arbiter branch (Tier-1.5 rung-1
/// finding): when armed with a (brain-DB path, source path) pair, the
/// FIRST bundle-write iteration for THAT source path deletes the trigger
/// document through the real [`crate::db::queries::delete_document`] on a
/// second connection — simulating the delete-event pass landing after the
/// pre-write guard but before the first insert, exactly the window the
/// in-loop arbiter exists for. Path-keyed so concurrently running
/// synthesis tests are never intercepted. Never compiled outside
/// `#[cfg(test)]`.
#[cfg(test)]
static TEST_MID_LOOP_DELETE: std::sync::Mutex<Option<(std::path::PathBuf, String)>> =
    std::sync::Mutex::new(None);

/// Shared seam machinery (Tier-1.5 rung 5 NIT): both delete seams perform
/// the identical second-connection delete through the REAL
/// [`crate::db::queries::delete_document`].
#[cfg(test)]
fn seam_delete_doc_via_second_conn(db_path: &std::path::Path, source_path: &str) {
    let mut other = crate::db::connection::open_app_db(db_path, None).unwrap();
    let tx = other.transaction().unwrap();
    let deleted = crate::db::queries::delete_document(&tx, source_path).unwrap();
    tx.commit().unwrap();
    assert_eq!(deleted, 1, "seam must remove the trigger row");
}

#[cfg(test)]
fn test_mid_loop_delete_hook(_conn: &Connection, source_path: &str) -> Result<()> {
    let armed = TEST_MID_LOOP_DELETE.lock().unwrap().clone();
    let Some((db_path, armed_path)) = armed else {
        return Ok(());
    };
    if armed_path != source_path {
        return Ok(());
    }
    // Disarm: one delete per armed synthesis run.
    *TEST_MID_LOOP_DELETE.lock().unwrap() = None;
    seam_delete_doc_via_second_conn(&db_path, source_path);
    Ok(())
}

/// Tier-1.5 rung-4 seam: delete a document AFTER a proposal insert commits
/// but BEFORE auto-approve runs — the window the D1 guard in
/// `resolve_proposal` closes. Armed as (brain-db path, fire-when-source-is,
/// path-to-delete): the delete target is usually the trigger document, but
/// the Tier-2 multi-bundle test arms it on an EVIDENCE document so bundle 1
/// D1-bails while later bundles keep writing. Path-keyed, self-disarming,
/// test-only.
#[cfg(test)]
static TEST_DELETE_BEFORE_APPROVE: std::sync::Mutex<Option<(std::path::PathBuf, String, String)>> =
    std::sync::Mutex::new(None);

#[cfg(test)]
fn test_delete_before_approve_hook(_conn: &Connection, source_path: &str) -> Result<()> {
    let armed = TEST_DELETE_BEFORE_APPROVE.lock().unwrap().clone();
    let Some((db_path, fire_on, delete_path)) = armed else {
        return Ok(());
    };
    if fire_on != source_path {
        return Ok(());
    }
    *TEST_DELETE_BEFORE_APPROVE.lock().unwrap() = None;
    seam_delete_doc_via_second_conn(&db_path, &delete_path);
    Ok(())
}

/// One validated proposal's full write: insert + auto-approve, or the
/// pending-proposal event. Extracted verbatim from the former inline loop
/// body so the caller can arbitrate the issue-#299 race around the whole
/// write instead of at each `?`.
///
/// NOT atomic across insert→approve: `insert_proposal` commits before
/// `auto_approve_proposal` runs, so if the source deletion lands between
/// them the arbiter leaves the proposal PENDING (with its issue-#211 D3
/// deleted-source provenance) rather than auto-approved — deliberate:
/// facts whose source vanished must not silently auto-commit.
/// Put the statement date on the item types that write a fact (#346 W5).
/// Commit binds `valid_from` verbatim — a dumb transport, like `area`.
fn stamp_valid_from(item: &mut NewProposalItem, date_ms: i64) {
    if matches!(item.item_type.as_str(), "fact_add" | "fact_update") {
        item.payload["valid_from"] = serde_json::json!(date_ms);
    }
}

/// One source document as it stood when synthesis read it.
struct ReadDoc {
    hash: String,
    attested: bool,
}

/// The trigger and every context document, taken BEFORE the model call: an
/// edit or attestation made while it runs belongs to a version it never saw.
fn read_snapshot(
    conn: &Connection,
    trigger_doc_id: i64,
    numbered: &[NumberedChunk],
) -> Result<HashMap<i64, ReadDoc>> {
    let mut read = HashMap::new();
    for doc_id in std::iter::once(trigger_doc_id).chain(numbered.iter().map(|c| c.doc_id)) {
        if read.contains_key(&doc_id) {
            continue;
        }
        let hash: Option<String> = conn
            .query_row("SELECT hash FROM documents WHERE id = ?1", [doc_id], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(hash) = hash {
            let attested = version_attested(conn, doc_id, &hash)?;
            read.insert(doc_id, ReadDoc { hash, attested });
        }
    }
    Ok(read)
}

/// Record on a fact-writing item which document versions its evidence was
/// read from; commit compares retired copies against these, not the disk.
fn stamp_source_docs(
    item: &mut NewProposalItem,
    numbered: &[NumberedChunk],
    read: &HashMap<i64, ReadDoc>,
) {
    if !matches!(item.item_type.as_str(), "fact_add" | "fact_update") {
        return;
    }
    let mut docs: Vec<serde_json::Value> = Vec::new();
    for chunk_id in item.evidence.iter().filter_map(|e| e.chunk_id) {
        let Some(chunk) = numbered.iter().find(|c| c.chunk_id == chunk_id) else {
            continue;
        };
        let Some(source) = read.get(&chunk.doc_id) else {
            continue;
        };
        let doc = serde_json::json!({ "doc_id": chunk.doc_id, "doc_hash": source.hash });
        if !docs.contains(&doc) {
            docs.push(doc);
        }
    }
    if !docs.is_empty() {
        item.payload["source_docs"] = docs.into();
    }
}

/// What an auto-approved bundle may commit by itself, and what only a person
/// may accept (one pending sibling proposal each).
struct JudgedBundle {
    auto: Vec<NewProposalItem>,
    routed: Vec<(NewProposal, NewProposalItem)>,
    /// One log row per verdict (W8), with the id of the item it decided.
    verdicts: Vec<(Candidate, Judgment, String)>,
}

/// #346 W4: the model's `update` op is only the detection (DD5); the fixed
/// rules decide it before anything is inserted. An `archive` of a human-tier
/// fact routes too (DD6).
fn judge_auto_bundle(
    conn: &Connection,
    source_path: &str,
    bundle: &ValidatedProposal,
    read: &HashMap<i64, ReadDoc>,
) -> Result<JudgedBundle> {
    // Human only if every source was attested at the version that was read.
    let incoming_human = !bundle.sources.is_empty()
        && bundle
            .sources
            .iter()
            .all(|s| read.get(&s.doc_id).is_some_and(|d| d.attested));
    // Targets an earlier item of this bundle will already have replaced.
    let mut retired: HashSet<String> = HashSet::new();
    let mut judged = JudgedBundle {
        auto: Vec::new(),
        routed: Vec::new(),
        verdicts: Vec::new(),
    };
    for item in &bundle.items {
        let mut item = item.clone();
        let target_id = item
            .target_id
            .clone()
            .filter(|_| matches!(item.item_type.as_str(), "fact_update" | "fact_archive"));
        let Some(target_id) = target_id else {
            judged.auto.push(item);
            continue;
        };
        let mut snapshot = load_target_snapshot(conn, &target_id)?;
        let (route, reason) = if item.item_type == "fact_archive" {
            let human = snapshot
                .as_ref()
                .is_some_and(|t| is_human_tier(t.source_type.as_deref()));
            if human {
                // DD6: the routed archive is a verdict too, with no
                // replacement text.
                judged.verdicts.push((
                    Candidate {
                        detector: Detector::Synthesis,
                        target_id: target_id.clone(),
                        incoming_title: String::new(),
                        incoming_body: String::new(),
                        incoming_date_ms: ms_now(),
                        incoming_human,
                        declared_whole: false,
                        source_path: source_path.to_string(),
                    },
                    Judgment {
                        verdict: Verdict::Route,
                        reason: Reason::HumanTarget,
                        conflict: None,
                    },
                    item.id.clone(),
                ));
            }
            (human, Reason::HumanTarget)
        } else {
            if let Some(t) = snapshot.as_mut().filter(|_| retired.contains(&target_id)) {
                t.superseded_by = Some(item.id.clone());
                t.superseded_in_effect = true;
            }
            let body = item.payload["body"].as_str().unwrap_or_default();
            let candidate = Candidate {
                detector: Detector::Synthesis,
                target_id: target_id.clone(),
                incoming_title: fact_title_from_body(body),
                incoming_body: body.to_string(),
                incoming_date_ms: item.payload["valid_from"].as_i64().unwrap_or_else(ms_now),
                incoming_human,
                declared_whole: false,
                source_path: source_path.to_string(),
            };
            let judgment = judge(&candidate, snapshot.as_ref());
            // An identical normalized body is no conflict, even where the
            // source alone would retire: the dedupe takes it as an add.
            let restated = judgment.verdict == Verdict::Retire
                && snapshot.as_ref().is_some_and(|t| {
                    crate::db::commit::normalize_fact_body(&t.body)
                        == crate::db::commit::normalize_fact_body(body)
                });
            if restated {
                item.item_type = "fact_add".into();
                item.target_id = None;
                judged.auto.push(item);
                continue;
            }
            judged
                .verdicts
                .push((candidate, judgment.clone(), item.id.clone()));
            match judgment.verdict {
                Verdict::Retire => {
                    retired.insert(target_id.clone());
                }
                Verdict::KeepBoth | Verdict::NoTarget | Verdict::AlreadyReplaced => {
                    item.item_type = "fact_add".into();
                    item.target_id = None;
                }
                Verdict::Route => {}
            }
            (judgment.verdict == Verdict::Route, judgment.reason)
        };
        if !route {
            judged.auto.push(item);
            continue;
        }
        // The sibling belongs to the same entity. A new-entity bundle has
        // none yet, so it takes the entity the target already lives on.
        let entity_id = match &bundle.proposal.entity_id {
            Some(id) => id.clone(),
            None => {
                let owner: String = conn.query_row(
                    "SELECT entity_id FROM llm_wiki_entries WHERE id = ?1",
                    [&target_id],
                    |r| r.get(0),
                )?;
                crate::db::entities::resolve_entity_id(conn, &owner)?
            }
        };
        let sibling = NewProposal {
            id: generate_id("prop_"),
            kind: ProposalKind::UpdateEntity,
            entity_id: Some(entity_id),
            proposed_name: None,
            proposed_type: None,
            reasoning: Some(format!(
                "{}/{}: {}",
                Verdict::Route.as_str(),
                reason.as_str(),
                bundle.proposal.reasoning.as_deref().unwrap_or_default()
            )),
            model: bundle.proposal.model.clone(),
        };
        judged.routed.push((sibling, item));
    }
    Ok(judged)
}

fn write_proposal_bundle(
    conn: &mut Connection,
    source_path: &str,
    bundle: &ValidatedProposal,
    auto_approve: bool,
    read: &HashMap<i64, ReadDoc>,
) -> Result<()> {
    let proposal_id = bundle.proposal.id.clone();
    // A proposal that waits for a person needs no judge: the person decides.
    let judged = if auto_approve {
        judge_auto_bundle(conn, source_path, bundle, read)?
    } else {
        JudgedBundle {
            auto: bundle.items.clone(),
            routed: Vec::new(),
            verdicts: Vec::new(),
        }
    };
    // E1: the bundle's proposals share entity and trigger, so each insert
    // tells the stale sweep to leave the others alone.
    let bundle_ids: Vec<String> = std::iter::once(proposal_id.clone())
        .chain(judged.routed.iter().map(|(p, _)| p.id.clone()))
        .collect();
    let has_auto = !judged.auto.is_empty();
    if has_auto {
        insert_bundle_proposal(
            conn,
            &bundle.proposal,
            &judged.auto,
            &bundle.sources,
            &bundle_ids,
        )?;
    }
    for (sibling, item) in &judged.routed {
        insert_bundle_proposal(
            conn,
            sibling,
            std::slice::from_ref(item),
            &bundle.sources,
            &bundle_ids,
        )?;
    }

    // Test-only seam (Tier-1.5 rung 4): deletes the trigger document AFTER
    // the insert commits but BEFORE auto-approve — the exact window the D1
    // guard in `resolve_proposal` exists for. Path-keyed, self-disarming,
    // compiled out of non-test builds.
    #[cfg(test)]
    test_delete_before_approve_hook(conn, source_path)?;

    if auto_approve {
        let log_verdicts = |conn: &Connection, committed: &[CommittedRef]| -> Result<()> {
            for (candidate, judgment, item_id) in &judged.verdicts {
                let holder = judged
                    .routed
                    .iter()
                    .find(|(_, item)| &item.id == item_id)
                    .map_or(&proposal_id, |(sibling, _)| &sibling.id);
                // An in-place write of the target replaced nothing.
                let incoming = committed.iter().find(|c| {
                    &c.item_id == item_id
                        && c.table == "entries"
                        && c.record_id != candidate.target_id
                });
                log_judgment(conn, candidate, judgment, incoming, Some(holder))?;
            }
            Ok(())
        };
        // Every item routed means there is nothing to approve.
        if !has_auto {
            log_verdicts(conn, &[])?;
        } else if let Err(e) =
            // The report rows commit with the retirement, or neither does.
            auto_approve_proposal_with(conn, &proposal_id, log_verdicts)
        {
            // Logged even when the approval failed: the verdict was reached.
            // A failure to log it must not hide why the approval failed.
            if let Err(log_error) = log_verdicts(conn, &[]) {
                tracing::warn!(
                    error = %format!("{log_error:#}"),
                    "verdict log failed after a failed approval"
                );
            }
            return Err(e);
        }
    } else if let Some(entity_id) = bundle.proposal.entity_id.as_deref() {
        let label = bundle
            .proposal
            .proposed_name
            .as_deref()
            .unwrap_or(entity_id);
        write_synthesized_event(
            conn,
            entity_id,
            &format!("Synthesized proposal for *{label}*"),
        )?;
    } else if let Some(name) = bundle.proposal.proposed_name.as_deref() {
        // new_entity — entity_id assigned at commit; event written by resolve_proposal on auto_approve
        let _ = name;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::{Chunk, ChunkStrategyTag};
    use crate::db::connection::open_in_memory;
    use crate::db::proposals::{list_proposals, ProposalFilter};
    use crate::db::queries::{insert_chunk, upsert_document};
    use std::sync::atomic::Ordering;

    // ---- Task 4 freeze: pre-rule golden prompt bases --------------------
    // Byte-exact copies of the two prompt bases BEFORE the Task 4 leave-out
    // rule was appended. These are the benchmark's old-prompts arm and must
    // NEVER be regenerated after the rule lands.
    const GOLDEN_PRE_RULE_SUMMARIZE: &str =
            "You are a knowledge librarian. Analyze the document and emit structured JSON proposals for entity summary updates only. \
             Output ONLY valid JSON matching the schema — no markdown fences, no commentary.\n\n\
             Schema:\n\
             {\"proposals\":[{\"target\":{\"existing_id\":\"...\"}|{\"new\":{\"name\":\"...\",\"type\":\"person|project|concept|...\"}},\
             \"reasoning\":\"one paragraph why\",\"summary_update\":\"full replacement prose or null\",\"facts\":[],\"edges\":[],\"tasks\":[]}]}\n\n\
             Rules:\n\
             - Chunks are labeled [C1]..[Cn]; cite them in evidence arrays as \"C3\", \"C7\", etc.\n\
             - For updates/archives, target_id must be a fact_id from CANDIDATE ENTITIES.\n\
             - existing_id must be from CANDIDATE ENTITIES.\n\
             - In summarize mode: only summary_update — leave facts, edges, tasks as empty arrays.\n\
             - Contradictions with existing facts: propose fact_update or fact_archive+fact_add with reasoning (not in summarize mode).";

    const GOLDEN_PRE_RULE_SYNTHESIZE: &str =
            "You are a knowledge librarian. Analyze the document and emit structured JSON proposals for facts, edges, tasks, and optional summary updates. \
             Output ONLY valid JSON matching the schema — no markdown fences, no commentary.\n\n\
             Schema:\n\
             {\"proposals\":[{\"target\":{\"existing_id\":\"...\"}|{\"new\":{\"name\":\"...\",\"type\":\"person|project|concept|...\"}},\
             \"reasoning\":\"one paragraph why\",\"summary_update\":\"full replacement prose or null\",\
             \"facts\":[{\"op\":\"add|update|archive\",\"target_id\":null,\"area\":\"area name copied exactly from the target hub's areas list (hub targets only; omit otherwise)\",\"body\":\"...\",\"tags\":[],\"confidence\":\"certain|inferred\",\"evidence\":[\"C3\"]}],\
             \"edges\":[{\"source\":\"self\"|{\"existing_id\":\"...\"}|{\"new_name\":\"...\"},\"target\":\"self\"|{\"existing_id\":\"...\"}|{\"new_name\":\"...\"},\"edge_type\":\"...\"}],\
             \"tasks\":[{\"description\":\"...\",\"evidence\":[\"C2\"]}]}]}\n\n\
             Rules:\n\
             - Chunks are labeled [C1]..[Cn]; cite them in evidence arrays.\n\
             - For fact update/archive, target_id must be a fact_id from CANDIDATE ENTITIES.\n\
             - existing_id must be from CANDIDATE ENTITIES.\n\
             - Edge endpoints: \"self\" = this proposal's target entity; new_name refs sibling proposals in the same run.\n\
             - Do not modify ANCHOR TRUTH chunks; contradictions become fact_update or fact_archive proposals with reasoning.";

    /// The two lines the leave-out rule appends (spec §B, ruling #343/1:
    /// unconditional in CT, both bases).
    const RULE_LINE: &str =
        "Memory leaves out what a better record already holds, and points to that record.";
    const FILTER_QUESTION_LINE: &str = "Would an agent act differently knowing this?";

    /// Exact bytes the rule adds: two new last bullets on the Rules list.
    fn rule_suffix() -> String {
        format!("\n- {}\n- {}", RULE_LINE, FILTER_QUESTION_LINE)
    }

    #[test]
    fn golden_pre_rule_freeze_matches_live_summarize() {
        // Golden is the PRE-rule base; live = golden + the two rule lines.
        // The golden itself is never regenerated.
        assert_eq!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE.strip_suffix(&rule_suffix()),
            Some(GOLDEN_PRE_RULE_SUMMARIZE)
        );
    }

    #[test]
    fn golden_pre_rule_freeze_matches_live_synthesize() {
        assert_eq!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE.strip_suffix(&rule_suffix()),
            Some(GOLDEN_PRE_RULE_SYNTHESIZE)
        );
    }

    #[test]
    fn leave_out_rule_sentence_in_synthesize_base() {
        assert!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE.contains(RULE_LINE),
            "rule sentence must be present character-for-character in the SYNTHESIZE base"
        );
    }

    #[test]
    fn leave_out_rule_sentence_in_summarize_base() {
        assert!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE.contains(RULE_LINE),
            "rule sentence must be present character-for-character in the SUMMARIZE base"
        );
    }

    #[test]
    fn pre_rule_to_live_diff_is_exactly_the_two_rule_lines_summarize() {
        let suffix = rule_suffix();
        assert_eq!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE.len(),
            GOLDEN_PRE_RULE_SUMMARIZE.len() + suffix.len(),
            "live SUMMARIZE base must be golden plus exactly the two rule lines (byte count)"
        );
        assert_eq!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE,
            format!("{}{}", GOLDEN_PRE_RULE_SUMMARIZE, suffix),
            "live SUMMARIZE base must equal golden with exactly the two rule lines appended (nothing else moves)"
        );
    }

    #[test]
    fn pre_rule_to_live_diff_is_exactly_the_two_rule_lines_synthesize() {
        let suffix = rule_suffix();
        assert_eq!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE.len(),
            GOLDEN_PRE_RULE_SYNTHESIZE.len() + suffix.len(),
            "live SYNTHESIZE base must be golden plus exactly the two rule lines (byte count)"
        );
        assert_eq!(
            SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE,
            format!("{}{}", GOLDEN_PRE_RULE_SYNTHESIZE, suffix),
            "live SYNTHESIZE base must equal golden with exactly the two rule lines appended (nothing else moves)"
        );
    }

    struct MockCompleter {
        responses: Vec<String>,
        call: std::sync::atomic::AtomicUsize,
        /// System prompts as actually sent, in call order — the only way to
        /// assert on prompt construction through the real call path.
        systems: std::sync::Mutex<Vec<String>>,
        /// User prompts as actually sent, in call order — lets tests prove
        /// a string stays out of the grounding context through the real
        /// call path.
        users: std::sync::Mutex<Vec<String>>,
    }

    impl MockCompleter {
        fn new(responses: Vec<String>) -> Self {
            Self {
                responses,
                call: std::sync::atomic::AtomicUsize::new(0),
                systems: std::sync::Mutex::new(Vec::new()),
                users: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn last_system(&self) -> String {
            self.systems
                .lock()
                .unwrap()
                .last()
                .cloned()
                .expect("completer was never called")
        }

        fn last_user(&self) -> String {
            self.users
                .lock()
                .unwrap()
                .last()
                .cloned()
                .expect("completer was never called")
        }
    }

    impl LlmCompleter for MockCompleter {
        fn complete(&self, system: &str, user: &str) -> Result<String> {
            self.systems.lock().unwrap().push(system.to_string());
            self.users.lock().unwrap().push(user.to_string());
            let idx = self.call.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.responses
                .get(idx)
                .cloned()
                .context("no more mock responses")
        }
    }

    fn seed_doc_and_chunk(conn: &Connection, path: &str, text: &str) -> (i64, i64) {
        let doc_id = upsert_document(conn, path, "hash").unwrap();
        let chunk = Chunk {
            text: text.into(),
            start_line: 1,
            end_line: 3,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        let chunk_id = insert_chunk(conn, doc_id, &chunk, 0, "tier_fact", "").unwrap();
        // Backfill the post-migration content_hash so resolve_evidence
        // can persist a real hash onto proposal evidence.
        let hash = crate::db::chunk_hash::compute_chunk_hash(text, path, 0);
        conn.execute(
            "UPDATE chunks SET content_hash = ?1 WHERE id = ?2",
            params![hash, chunk_id],
        )
        .unwrap();
        (doc_id, chunk_id)
    }

    fn seed_entity_with_fact(conn: &Connection, entity_id: &str, name: &str, fact_id: &str) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?2, 'concept', 'Summary text', 100, 100)",
            params![entity_id, name],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence, source_type, created_at, updated_at)
             VALUES (?1, ?2, 'Fact', 'Existing fact body', '[]', 'inferred', 'user_confirmed', 100, 100)",
            params![fact_id, entity_id],
        )
        .unwrap();
    }

    /// Issue #378 (T3 re-review r3 M1, owner ruling 2026-11-27): the synthesis
    /// candidate-fact query honors the shared forgotten arm — a fully-forgotten
    /// fact (all backing events forgotten) never reaches the synthesis prompt,
    /// where paraphrasing could resurrect it as a new live row; an event-less
    /// fact still does.
    #[test]
    fn candidate_facts_exclude_fully_forgotten_fact() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-a', 'Alpha', 'concept', 'Summary text', 100, 100)",
            [],
        )
        .unwrap();
        for (fact_id, body) in [("f_gone", "Gone fact body"), ("f_live", "Live fact body")] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence, source_type, created_at, updated_at)
                 VALUES (?1, 'ent-a', 'Fact', ?2, '[]', 'inferred', 'librarian_inferred', 100, 100)",
                params![fact_id, body],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev_gone', 'ent-a', 'synthesized', 's', 'f_gone', 100, 50)",
            [],
        )
        .unwrap();

        let ranked = load_candidate_entities(
            &conn,
            "/vault/immutable-source-files/repo.md",
            &[ChunkRow {
                id: 1,
                entity_id: "tier_working::abc".into(),
                text: "Alpha ".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: "/vault/immutable-source-files/repo.md".into(),
            }],
            None,
            None,
        )
        .unwrap();
        let alpha = ranked
            .iter()
            .find(|c| c.id == "ent-a")
            .expect("Alpha must rank as a candidate");
        assert!(
            alpha.facts.iter().all(|f| f.id != "f_gone"),
            "fully-forgotten fact reached the synthesis prompt"
        );
        assert!(
            alpha.facts.iter().any(|f| f.id == "f_live"),
            "event-less fact must stay a candidate fact"
        );
    }

    /// Spec §6.1 (lane 1, Task 10): a SUPERSEDED fact does not feed the
    /// candidate-fact read — the temporal arms gate it before the synthesis
    /// prompt can paraphrase it back into a new live row. A live fact on the
    /// same entity still does.
    #[test]
    fn candidate_facts_exclude_superseded_fact() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-a', 'Alpha', 'concept', 'Summary text', 100, 100)",
            [],
        )
        .unwrap();
        let now = crate::wisdom_deposit::now_ms();
        for (fact_id, body) in [
            ("f_sup", "Superseded fact body"),
            ("f_live", "Live fact body"),
        ] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence, source_type, created_at, updated_at)
                 VALUES (?1, 'ent-a', 'Fact', ?2, '[]', 'inferred', 'librarian_inferred', 100, 100)",
                params![fact_id, body],
            )
            .unwrap();
        }
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by = 'f_live', superseded_at = ?1
             WHERE id = 'f_sup'",
            [now - 1_000],
        )
        .unwrap();

        let ranked = load_candidate_entities(
            &conn,
            "/vault/immutable-source-files/repo.md",
            &[ChunkRow {
                id: 1,
                entity_id: "tier_working::abc".into(),
                text: "Alpha ".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: "/vault/immutable-source-files/repo.md".into(),
            }],
            None,
            None,
        )
        .unwrap();
        let alpha = ranked
            .iter()
            .find(|c| c.id == "ent-a")
            .expect("Alpha must rank as a candidate");
        assert!(
            alpha.facts.iter().all(|f| f.id != "f_sup"),
            "superseded fact reached the synthesis prompt"
        );
        assert!(
            alpha.facts.iter().any(|f| f.id == "f_live"),
            "live fact must stay a candidate fact"
        );
    }

    /// Spec §6.1 (lane 1, Task 10): an EXPIRED fact (`valid_to` in the past)
    /// does not feed the candidate-fact read either. A live fact on the same
    /// entity still does.
    #[test]
    fn candidate_facts_exclude_expired_fact() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-a', 'Alpha', 'concept', 'Summary text', 100, 100)",
            [],
        )
        .unwrap();
        let now = crate::wisdom_deposit::now_ms();
        for (fact_id, body) in [("f_exp", "Expired fact body"), ("f_live", "Live fact body")] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence, source_type, created_at, updated_at)
                 VALUES (?1, 'ent-a', 'Fact', ?2, '[]', 'inferred', 'librarian_inferred', 100, 100)",
                params![fact_id, body],
            )
            .unwrap();
        }
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to = ?1 WHERE id = 'f_exp'",
            [now - 1_000],
        )
        .unwrap();

        let ranked = load_candidate_entities(
            &conn,
            "/vault/immutable-source-files/repo.md",
            &[ChunkRow {
                id: 1,
                entity_id: "tier_working::abc".into(),
                text: "Alpha ".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: "/vault/immutable-source-files/repo.md".into(),
            }],
            None,
            None,
        )
        .unwrap();
        let alpha = ranked
            .iter()
            .find(|c| c.id == "ent-a")
            .expect("Alpha must rank as a candidate");
        assert!(
            alpha.facts.iter().all(|f| f.id != "f_exp"),
            "expired fact reached the synthesis prompt"
        );
        assert!(
            alpha.facts.iter().any(|f| f.id == "f_live"),
            "live fact must stay a candidate fact"
        );
    }

    #[test]
    fn strip_json_fences_removes_wrapper() {
        let raw = "```json\n{\"proposals\":[]}\n```";
        assert_eq!(strip_json_fences(raw), "{\"proposals\":[]}");
    }

    #[test]
    fn validate_drops_hallucinated_target_id() {
        let numbered = vec![NumberedChunk {
            label: "C1".into(),
            chunk_id: 1,
            doc_id: 10,
            text: "quote".into(),
            start_line: 1,
            end_line: 2,
            content_hash: "a".repeat(32),
        }];
        let candidates = vec![CandidateEntity {
            id: "ent-1".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "Sum".into(),
            facts: vec![CandidateFact {
                id: "fact-real".into(),
                body: "body".into(),
            }],
        }];
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-1".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![
                    LlmFact {
                        op: "update".into(),
                        target_id: Some("fact-hallucinated".into()),
                        body: Some("Nope".into()),
                        tags: vec![],
                        confidence: None,
                        evidence: vec!["C1".into()],
                        area: None,
                    },
                    LlmFact {
                        op: "add".into(),
                        target_id: None,
                        body: Some("Valid add".into()),
                        tags: vec![],
                        confidence: None,
                        evidence: vec!["C1".into()],
                        area: None,
                    },
                ],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, _dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &numbered,
            "test",
            10,
            &BTreeMap::new(),
            false,
        )
        .unwrap();
        assert_eq!(validated.len(), 1);
        assert_eq!(validated[0].items.len(), 1);
        assert_eq!(validated[0].items[0].item_type, "fact_add");
    }

    #[test]
    fn validate_drops_unknown_chunk_refs() {
        let numbered = vec![NumberedChunk {
            label: "C1".into(),
            chunk_id: 1,
            doc_id: 10,
            text: "quote".into(),
            start_line: 1,
            end_line: 2,
            content_hash: "a".repeat(32),
        }];
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::New {
                    new: LlmNewEntity {
                        name: "Beta".into(),
                        entity_type: "concept".into(),
                    },
                },
                reasoning: "New entity".into(),
                summary_update: None,
                facts: vec![LlmFact {
                    op: "add".into(),
                    target_id: None,
                    body: Some("Fact".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec!["C99".into(), "C1".into()],
                    area: None,
                }],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, _dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &[],
            &numbered,
            "test",
            10,
            &BTreeMap::new(),
            false,
        )
        .unwrap();
        assert_eq!(validated[0].items[0].evidence.len(), 1);
        assert_eq!(validated[0].items[0].evidence[0].chunk_id, Some(1));
    }

    #[test]
    fn summarize_mode_ignores_facts_edges_tasks() {
        let numbered = vec![NumberedChunk {
            label: "C1".into(),
            chunk_id: 1,
            doc_id: 10,
            text: "quote".into(),
            start_line: 1,
            end_line: 2,
            content_hash: "a".repeat(32),
        }];
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::New {
                    new: LlmNewEntity {
                        name: "Gamma".into(),
                        entity_type: "project".into(),
                    },
                },
                reasoning: "Summary only".into(),
                summary_update: Some("New summary prose.".into()),
                facts: vec![LlmFact {
                    op: "add".into(),
                    target_id: None,
                    body: Some("Should be dropped".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec!["C1".into()],
                    area: None,
                }],
                edges: vec![LlmEdge {
                    source: serde_json::json!("self"),
                    target: serde_json::json!("self"),
                    edge_type: "related".into(),
                }],
                tasks: vec![LlmTask {
                    description: "task".into(),
                    evidence: vec![],
                }],
            }],
        };
        let (validated, _dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Summarize,
            &[],
            &numbered,
            "test",
            10,
            &BTreeMap::new(),
            false,
        )
        .unwrap();
        assert_eq!(validated.len(), 1);
        assert_eq!(validated[0].items.len(), 1);
        assert_eq!(validated[0].items[0].item_type, "summary_update");
    }

    #[test]
    fn malformed_json_retries_then_writes_no_proposal() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "content about Alpha project",
        );
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "content about Alpha project".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        let mock = MockCompleter::new(vec!["not json".into(), "still not json".into()]);
        let tmp = tempfile::tempdir().unwrap();
        let result = run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            Some(tmp.path()),
            &mock,
            "test-model",
            false,
        );
        // #298: a synthesis whose LLM leg never produced valid JSON is a
        // FAILURE (typed SynthesisFailure), not a quiet Ok — the deposit
        // kick records `failed` from this and no watermark is stamped.
        let err = result.expect_err("malformed synthesis JSON must Err");
        let failure = err
            .downcast_ref::<SynthesisFailure>()
            .expect("must be the typed SynthesisFailure");
        assert!(
            failure.0.starts_with("synthesis JSON failure"),
            "must name the JSON-failure arm, got: {}",
            failure.0
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(queue.is_empty());

        let log = std::fs::read_to_string(tmp.path().join(".brain").join("errors.log")).unwrap();
        assert!(log.contains("synthesis JSON failure"));
    }

    #[test]
    fn valid_synthesis_inserts_proposal() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "Alpha project details here",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Doc adds a fact.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha uses Rust.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C1"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();

        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
        )
        .unwrap();

        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].target_name, "Alpha");
        assert_eq!(queue[0].item_counts.facts, 1);

        // Phase 9: persisted evidence must carry the source chunk's
        // `content_hash` so a later chunk replacement (which re-issues
        // the rowid) cannot orphan the proposal's anchor.
        let evidence_json: String = conn
            .query_row(
                "SELECT evidence FROM curated_proposal_items
                 WHERE proposal_id = ?1",
                [queue[0].id.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        let evidence: serde_json::Value = serde_json::from_str(&evidence_json).unwrap();
        let entry = evidence.as_array().unwrap()[0].as_object().unwrap();
        let hash = entry.get("content_hash").and_then(|v| v.as_str()).unwrap();
        assert_eq!(
            hash.len(),
            32,
            "persisted evidence content_hash must be the 32-char hex"
        );
        assert_ne!(
            hash, "",
            "persisted evidence content_hash must not be empty"
        );
    }

    /// #298 / #299 boundary: a failing LLM leg on a document that was deleted
    /// meanwhile stays a benign skip, because delete+reconcile owns that state.
    #[test]
    fn source_deleted_while_llm_fails_is_a_benign_skip() {
        struct DeleteThenFail {
            db_path: std::path::PathBuf,
        }
        impl LlmCompleter for DeleteThenFail {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                let mut other = crate::db::connection::open_app_db(&self.db_path, None).unwrap();
                let tx = other.transaction().unwrap();
                crate::db::queries::delete_document(&tx, "/vault/documents/gone.md").unwrap();
                tx.commit().unwrap();
                Err(anyhow::anyhow!("request timed out"))
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let path = "/vault/documents/gone.md";
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, path, "Alpha project details here");
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: path.into(),
        }];

        let result = run_synthesis_with_completer(
            &mut conn,
            path,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            Some(tmp.path()),
            &DeleteThenFail {
                db_path: db_path.clone(),
            },
            "test-model",
            false,
        );

        assert!(
            result.is_ok(),
            "vanished source must stay benign: {result:?}"
        );
    }

    /// An auth, rate-limit, or gateway response must name its HTTP status,
    /// whether or not the body parses as JSON (#298: this text reaches the
    /// kick ledger and `wisdom_deposit_status`).
    #[test]
    fn http_completer_error_names_the_http_status() {
        let mut server = mockito::Server::new();
        for (status, body, expected) in [
            (401, r#"{"error":{"message":"bad key"}}"#, "401"),
            (502, "<html>bad gateway</html>", "502"),
        ] {
            let mock = server
                .mock("POST", "/v1/chat/completions")
                .with_status(status)
                .with_body(body)
                .create();
            let completer = HttpLlmCompleter {
                endpoint_url: format!("{}/v1/chat/completions", server.url()),
                api_key: None,
                model_name: "m".into(),
                timeout_secs: 5,
            };
            let err = completer.complete("s", "u").unwrap_err();
            assert!(format!("{err:#}").contains(expected), "got: {err:#}");
            mock.remove();
        }
    }

    /// Issue #299: the delete-event pass can remove the note's `documents`
    /// row while synthesis sits in its LLM leg (the nightly reconcile-trigger
    /// dotfiles live only ~3s). The write loop then hits the
    /// `curated_proposal_sources.doc_id` FK — the DB correctly refuses to
    /// reference the already-deleted note, and the delete+reconcile pass already
    /// resolves the state, so synthesis must treat "source vanished" as a
    /// BENIGN skip: Ok, no proposal, and nothing for the pipeline to mirror
    /// into errors.log as a `librarian error ... FOREIGN KEY constraint
    /// failed` line. Reproduced deterministically: the completer deletes
    /// the trigger document through the REAL delete path (second
    /// connection, `queries::delete_document`) before returning otherwise
    /// valid synthesis JSON.
    #[test]
    fn source_deleted_mid_synthesis_is_a_benign_skip() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let path = "/vault/documents/shortlived.md";
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, path, "Alpha project details here");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: path.into(),
        }];

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Doc adds a fact.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha uses Rust.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C1"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();

        struct DeleteMidFlight {
            db_path: std::path::PathBuf,
            json: String,
        }
        impl LlmCompleter for DeleteMidFlight {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                // The delete-event pass wins the race during the LLM leg:
                // remove the trigger document row on a second connection,
                // exactly as the watcher queue's delete handling would.
                let mut other = crate::db::connection::open_app_db(&self.db_path, None).unwrap();
                let tx = other.transaction().unwrap();
                let deleted =
                    crate::db::queries::delete_document(&tx, "/vault/documents/shortlived.md")
                        .unwrap();
                assert_eq!(deleted, 1, "delete-event pass must remove the trigger row");
                tx.commit().unwrap();
                Ok(self.json.clone())
            }
        }
        let completer = DeleteMidFlight {
            db_path: db_path.clone(),
            json,
        };

        let result = run_synthesis_with_completer(
            &mut conn,
            path,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            Some(tmp.path()),
            &completer,
            "test-model",
            false,
        );

        let err_repr = format!("{:?}", result.as_ref().err());
        assert!(
            result.is_ok(),
            "source-vanished synthesis must skip benignly, got error: {err_repr}"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(
            queue.is_empty(),
            "no proposal may reference the deleted note: {queue:?}"
        );
        // (No errors.log assertion here: neither skip path writes that file
        // from this unit — the pipeline mirrors `Err` returns into it. The
        // meaningful invariants are the Ok above and the empty queue.)
    }

    /// Tier-1.5 rung-1 finding: the complement of
    /// `source_deleted_mid_synthesis_is_a_benign_skip`. That test's delete
    /// lands during the LLM leg, so the PRE-WRITE guard returns before the
    /// loop and the in-loop arbiter (`is_fk_violation` + confirmed-missing
    /// trigger row) is never reached — this test is the only witness that
    /// the arbiter branch itself works. The delete lands via the test seam
    /// AFTER the guard, before the first bundle insert; the run must still
    /// resolve to a benign Ok with no proposal written.
    #[test]
    fn mid_loop_delete_hits_the_arbiter_branch() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let path = "/vault/documents/shortlived-midloop.md";
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, path, "Alpha project details here");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: path.into(),
        }];

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Doc adds a fact.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha uses Rust.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C1"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);

        // Arm the seam: the trigger row dies between the pre-write guard
        // and the first bundle insert.
        *TEST_MID_LOOP_DELETE.lock().unwrap() = Some((db_path.clone(), path.to_string()));

        let result = run_synthesis_with_completer(
            &mut conn,
            path,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            Some(tmp.path()),
            &mock,
            "test-model",
            false,
        );

        let err_repr = format!("{:?}", result.as_ref().err());
        assert!(
            result.is_ok(),
            "arbiter must skip benignly, got error: {err_repr}"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(
            queue.is_empty(),
            "no proposal may reference the deleted note: {queue:?}"
        );
    }

    /// Tier-1.5 rung-4 MAJOR, Kurt option A: with `auto_approve=true`, a
    /// source deletion landing between the proposal insert and the approve
    /// must NOT commit facts (spec D1 — a pending proposal that loses
    /// sources stays pending for human decision). `resolve_proposal` bails
    /// typed `SourceVanished` inside its transaction; the arbiter skips
    /// benignly; the proposal must still exist, `pending`, unresolved, with
    /// no new wiki entries for the target entity.
    #[test]
    fn auto_approve_with_vanished_source_stays_pending() {
        // Redirect the brain dir: the auto-approve path loads the embed
        // profile through resolve_brain_paths, and the #178 guard refuses
        // to touch the live ~/.brain from tests.
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                run_auto_approve_vanished_source_case();
            },
        );
    }

    fn run_auto_approve_vanished_source_case() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let path = "/vault/documents/shortlived-auto.md";
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, path, "Alpha project details here");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: path.into(),
        }];

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Doc adds a fact.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha uses Rust.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C1"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);

        // Arm the seam: the trigger row dies AFTER the insert commits,
        // BEFORE auto-approve runs.
        *TEST_DELETE_BEFORE_APPROVE.lock().unwrap() =
            Some((db_path.clone(), path.to_string(), path.to_string()));

        let result = run_synthesis_with_completer(
            &mut conn,
            path,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            true, // auto_approve — the arm rung 4 showed was ungated
            Some(tmp.path()),
            &mock,
            "test-model",
            false,
        );

        let err_repr = format!("{:?}", result.as_ref().err());
        assert!(
            result.is_ok(),
            "D1 guard must make the skip benign, got error: {err_repr}"
        );

        // The proposal survives, pending, unresolved.
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert_eq!(queue.len(), 1, "the proposal must remain: {queue:?}");

        let (status, resolved_at): (String, Option<i64>) = conn
            .query_row(
                "SELECT status, resolved_at FROM curated_proposals WHERE id = ?1",
                [queue[0].id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "pending", "must stay pending: {status}");
        assert!(
            resolved_at.is_none(),
            "must not be resolved: {resolved_at:?}"
        );

        // Tier-2 finding 4: the D3 provenance claim must be witnessed, not
        // just asserted in prose — the seam's delete went through the REAL
        // delete_document, so the provenance row must exist for THIS
        // proposal.
        let d3: i64 = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM curated_proposal_deleted_sources
                  WHERE proposal_id = ?1)",
                [queue[0].id.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(d3, 1, "D3 provenance row must exist: {d3}");

        // No facts committed: only the seeded entry exists for ent-alpha.
        let entries: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE entity_id = 'ent-alpha'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(entries, 1, "no new facts may be committed: {entries}");
    }

    /// Tier-2 finding 1: the rung-5 `continue` (a D1 bail on an EVIDENCE
    /// source must not abandon later bundles) is observationally identical
    /// to `return Ok(())` in every single-bundle test. This is the
    /// two-bundle witness: bundle 1 cites an evidence document that dies
    /// between its insert and its approve (typed `SourceVanished`,
    /// `continue`), bundle 2 cites only the trigger and must still write.
    #[test]
    fn evidence_vanish_continues_to_next_bundle() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                run_evidence_vanish_continue_case();
            },
        );
    }

    fn run_evidence_vanish_continue_case() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let trigger = "/vault/documents/multi-bundle.md";
        let evidence = "/vault/documents/evidence-src.md";
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, trigger, "Alpha project details");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");
        // Evidence document: its own doc row + chunk, cited as C2.
        let (_evidence_doc_id, evidence_chunk_id) =
            seed_doc_and_chunk(&conn, evidence, "Evidence corpus line");
        let chunks = vec![
            ChunkRow {
                id: chunk_id,
                entity_id: "tier_working::abc".into(),
                text: "Alpha project details".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 3,
                tier: "user_doc".into(),
                path: trigger.into(),
            },
            ChunkRow {
                id: evidence_chunk_id,
                entity_id: "tier_working::def".into(),
                text: "Evidence corpus line".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: evidence.into(),
            },
        ];

        // Bundle 1 cites C2 (the evidence doc); bundle 2 cites only C1.
        let json = serde_json::json!({
            "proposals": [
                {
                    "target": { "existing_id": "ent-alpha" },
                    "reasoning": "Bundle one leans on evidence.",
                    "summary_update": null,
                    "facts": [{
                        "op": "add",
                        "target_id": null,
                        "body": "Alpha evidence fact.",
                        "tags": [],
                        "confidence": "inferred",
                        "evidence": ["C2"]
                    }],
                    "edges": [],
                    "tasks": []
                },
                {
                    "target": { "existing_id": "ent-alpha" },
                    "reasoning": "Bundle two is trigger-only.",
                    "summary_update": null,
                    "facts": [{
                        "op": "add",
                        "target_id": null,
                        "body": "Alpha trigger fact.",
                        "tags": [],
                        "confidence": "inferred",
                        "evidence": ["C1"]
                    }],
                    "edges": [],
                    "tasks": []
                }
            ]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);

        // Arm the seam: when bundle writes fire for the TRIGGER path,
        // delete the EVIDENCE document (after bundle 1's insert commits —
        // D3 provenance records — before its approve).
        *TEST_DELETE_BEFORE_APPROVE.lock().unwrap() =
            Some((db_path.clone(), trigger.to_string(), evidence.to_string()));

        let result = run_synthesis_with_completer(
            &mut conn,
            trigger,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            true, // auto_approve — bundle 2 must commit
            Some(tmp.path()),
            &mock,
            "test-model",
            false,
        );

        let err_repr = format!("{:?}", result.as_ref().err());
        assert!(
            result.is_ok(),
            "evidence-vanish must skip bundle 1 benignly and continue, got: {err_repr}"
        );

        // Both bundles must exist, in creation order. Bundle 1's terminal
        // status is the commit layer's dedupe rule, not the arbiter's:
        // `supersede_stale_pending` (proposals.rs) supersedes an older
        // pending for the same entity+trigger when bundle 2's insert
        // arrives — so `pending` OR `superseded` is design-conformant.
        // What D1 forbids is bundle 1 COMMITTING.
        let statuses: Vec<(String, String)> = conn
            .prepare("SELECT id, status FROM curated_proposals ORDER BY created_at")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(statuses.len(), 2, "both proposals must exist: {statuses:?}");
        assert!(
            statuses[0].1 == "pending" || statuses[0].1 == "superseded",
            "bundle 1 must not be committed: {statuses:?}"
        );

        // Bundle 2: committed. This is the assertion that fails under a
        // `return Ok(())` regression — its proposal would never land.
        let (s2, r2): (String, Option<i64>) = conn
            .query_row(
                "SELECT status, resolved_at FROM curated_proposals WHERE id = ?1",
                [&statuses[1].0],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(s2, "approved", "bundle 2 must have committed: {s2}");
        assert!(r2.is_some(), "bundle 2 must be resolved: {r2:?}");

        // Seed (1) + bundle 2's fact = 2 entries. Under a `return Ok(())`
        // regression this is 1 — bundle 2's fact silently lost while the
        // watermark stamps.
        let entries: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE entity_id = 'ent-alpha'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(entries, 2, "bundle 2's fact must be committed: {entries}");
    }

    /// Tier-2 finding 2: the arbiter's loud half. An insert-time FK refusal
    /// with the TRIGGER row still alive must propagate as Err — if the
    /// `&& doc_gone` half ever degrades out of the guard, a real FK bug
    /// would be swallowed as a benign skip and this test is the witness.
    #[test]
    fn insert_fk_with_live_trigger_stays_loud() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let trigger = "/vault/documents/live-trigger.md";
        let evidence = "/vault/documents/doomed-evidence.md";
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, trigger, "Alpha project details");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");
        // Evidence document: seeded so C2 is numbered (load_numbered_chunks
        // runs pre-LLM), then its documents row is hard-deleted during the
        // LLM leg — the chunk row cascades, but the in-memory ChunkRow and
        // the numbered label survive, so collect_sources still cites the
        // now-nonexistent doc_id and the insert must FK-refuse.
        let (_evidence_doc_id, evidence_chunk_id) =
            seed_doc_and_chunk(&conn, evidence, "Evidence corpus line");
        let chunks = vec![
            ChunkRow {
                id: chunk_id,
                entity_id: "tier_working::abc".into(),
                text: "Alpha project details".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 3,
                tier: "user_doc".into(),
                path: trigger.into(),
            },
            ChunkRow {
                id: evidence_chunk_id,
                entity_id: "tier_working::def".into(),
                text: "Evidence corpus line".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: evidence.into(),
            },
        ];

        struct DeleteEvidenceMidFlight {
            db_path: std::path::PathBuf,
            json: String,
        }
        impl LlmCompleter for DeleteEvidenceMidFlight {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                let other = crate::db::connection::open_app_db(&self.db_path, None).unwrap();
                other.execute(
                    "DELETE FROM documents WHERE path = '/vault/documents/doomed-evidence.md'",
                    [],
                )?;
                Ok(self.json.clone())
            }
        }

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Cites the doomed evidence doc.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha evidence fact.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C2"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let completer = DeleteEvidenceMidFlight {
            db_path: db_path.clone(),
            json,
        };

        let result = run_synthesis_with_completer(
            &mut conn,
            trigger,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            Some(tmp.path()),
            &completer,
            "test-model",
            false,
        );

        let err = result.expect_err("FK refusal with a LIVE trigger must stay loud");
        assert!(
            err.to_string().contains("FOREIGN KEY"),
            "expected the raw FK refusal, got: {err:#}"
        );
    }

    #[test]
    fn auto_approve_commits_proposal() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir: this test resolved the LIVE ~/.brain
        // without a guard (issue #178).
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // Explicitly clear CONFIG: an inherited value would override the
                // redirected brain dir and make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let mut conn = open_in_memory().unwrap();
                let (doc_id, chunk_id) =
                    seed_doc_and_chunk(&conn, "/vault/documents/auto.md", "Beta system overview");
                seed_entity_with_fact(&conn, "ent-beta", "Beta", "fact-b");

                let json = serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-beta" },
                        "reasoning": "Auto path.",
                        "summary_update": null,
                        "facts": [{
                            "op": "add",
                            "body": "Beta is deployed.",
                            "tags": [],
                            "confidence": "inferred",
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string();

                let mock = MockCompleter::new(vec![json]);
                let chunks = vec![ChunkRow {
                    id: chunk_id,
                    entity_id: "tier_working::abc".into(),
                    text: "Beta system overview".into(),
                    symbol_name: None,
                    start_line: 1,
                    end_line: 3,
                    tier: "user_doc".into(),
                    path: "/vault/documents/auto.md".into(),
                }];

                run_synthesis_with_completer(
                    &mut conn,
                    "/vault/documents/auto.md",
                    &chunks,
                    doc_id,
                    SynthesisMode::Synthesize,
                    true,
                    None,
                    &mock,
                    "test-model",
                    false,
                )
                .unwrap();

                let pending = list_proposals(&conn, &ProposalFilter::default()).unwrap();
                assert!(pending.is_empty());

                let sql =
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'librarian_inferred'";
                let fact_count: i64 = conn.query_row(sql, [], |r| r.get(0)).unwrap();
                assert_eq!(fact_count, 1);
            },
        );
    }

    fn set_watermark(conn: &Connection, doc_id: i64, synth_hash: &str, synth_model: &str) {
        conn.execute(
            "UPDATE documents SET synth_hash = ?2, synth_model = ?3, synth_at = 100 WHERE id = ?1",
            params![doc_id, synth_hash, synth_model],
        )
        .unwrap();
    }

    fn watermark_of(conn: &Connection, doc_id: i64) -> (Option<String>, Option<String>) {
        conn.query_row(
            "SELECT synth_hash, synth_model FROM documents WHERE id = ?1",
            [doc_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn clean_doc_skipped_with_zero_completer_calls() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "content about Alpha project",
        );
        set_watermark(&conn, doc_id, "hash", "test-model");

        let mock = MockCompleter::new(vec![]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "content about Alpha project".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
        )
        .unwrap();

        assert_eq!(
            mock.call.load(Ordering::SeqCst),
            0,
            "clean doc must not hit the LLM"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(queue.is_empty());
    }

    #[test]
    fn changed_doc_resynthesized_and_watermark_written() {
        let mut conn = open_in_memory().unwrap();
        // Stale watermark: content changed since last synthesis.
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "Alpha project details here",
        );
        set_watermark(&conn, doc_id, "old-hash", "test-model");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Doc adds a fact.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha uses Rust.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C1"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();

        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
        )
        .unwrap();

        assert_eq!(mock.call.load(Ordering::SeqCst), 1);
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert_eq!(queue.len(), 1);
        let (synth_hash, synth_model) = watermark_of(&conn, doc_id);
        assert_eq!(synth_hash.as_deref(), Some("hash"));
        assert_eq!(synth_model.as_deref(), Some("test-model"));
        let synth_at: Option<i64> = conn
            .query_row(
                "SELECT synth_at FROM documents WHERE id = ?1",
                [doc_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(synth_at.is_some(), "synth_at must be stamped on success");
    }

    #[test]
    fn failed_synthesis_leaves_watermark_unset() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "content about Alpha project",
        );

        let mock = MockCompleter::new(vec!["not json".into(); 6]);
        let tmp = tempfile::tempdir().unwrap();
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "content about Alpha project".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            Some(tmp.path()),
            &mock,
            "test-model",
            false,
        )
        .expect_err("#298: failed synthesis is a typed Err, not a quiet Ok");

        let (synth_hash, _) = watermark_of(&conn, doc_id);
        assert!(
            synth_hash.is_none(),
            "failed synthesis must not stamp a watermark (doc retried next run)"
        );
    }

    #[test]
    fn force_overrides_watermark_gate() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "Alpha project details here",
        );
        set_watermark(&conn, doc_id, "hash", "test-model"); // clean
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");

        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Doc adds a fact.",
                "summary_update": null,
                "facts": [{
                    "op": "add",
                    "target_id": null,
                    "body": "Alpha uses Rust.",
                    "tags": [],
                    "confidence": "inferred",
                    "evidence": ["C1"]
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();

        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            true,
        )
        .unwrap();

        assert!(
            mock.call.load(Ordering::SeqCst) >= 1,
            "--force must bypass the watermark gate"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert_eq!(queue.len(), 1);
    }

    #[test]
    fn test_active_generation_model_external() {
        let mut cfg = LlmConfig::default();
        cfg.generation.provider = GenerationProviderKind::External;
        cfg.generation.model_name = Some("glm-5.3-flash".into());
        assert_eq!(
            active_generation_model_from(&cfg, "llama3.2:1b"),
            "glm-5.3-flash"
        );
        // A whitespace-only model_name falls back like an absent one.
        cfg.generation.model_name = Some("   ".into());
        assert_eq!(
            active_generation_model_from(&cfg, "llama3.2:1b"),
            "llama3.2:1b"
        );
    }

    #[test]
    fn test_active_generation_model_sidecar() {
        let mut cfg = LlmConfig::default();
        cfg.generation.provider = GenerationProviderKind::Sidecar;
        cfg.generation.model_name = Some("qwen3:4b-instruct".into());
        assert_eq!(
            active_generation_model_from(&cfg, "llama3.2:1b"),
            "qwen3:4b-instruct"
        );
    }

    #[test]
    fn test_active_generation_model_unconfigured_keeps_fallback() {
        let cfg = LlmConfig::default();
        assert_eq!(
            active_generation_model_from(&cfg, "llama3.2:3b"),
            "llama3.2:3b"
        );
    }

    #[test]
    fn test_watermark_uses_active_model_not_fallback() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "Watermark provenance body.",
        );
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::wm".into(),
            text: "Watermark provenance body.".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];
        // Config names an EXTERNAL generation model; caller still passes the
        // local fallback string. Watermark + provenance must record the
        // configured model, and the gate must treat the doc as clean against
        // it on the next pass (no LLM call).
        let mut cfg = LlmConfig::default();
        cfg.generation.provider = GenerationProviderKind::External;
        cfg.generation.model_name = Some("glm-5.3-flash".into());
        let watermark_model = active_generation_model_from(&cfg, "llama3.2:1b");

        let mock = MockCompleter::new(vec![r#"{"proposals":[]}"#.to_string()]);
        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            &watermark_model,
            false,
        )
        .unwrap();

        let row: (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT synth_model, synth_hash FROM documents WHERE id = ?1",
                [doc_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(row.0.as_deref(), Some("glm-5.3-flash"));

        // Second pass with the same fallback arg: the gate must see the doc
        // as clean against the configured model and skip the LLM entirely.
        mock.call.store(0, Ordering::SeqCst);
        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            &watermark_model,
            false,
        )
        .unwrap();
        assert_eq!(
            mock.call.load(Ordering::SeqCst),
            0,
            "gate must be stable against the configured-model watermark"
        );
    }

    #[test]
    fn system_prompt_lists_the_declared_edge_vocabulary() {
        let prompt = build_system_prompt(
            SynthesisMode::Synthesize,
            &["depends_on", "owned_by"],
            &BTreeMap::new(),
            &[],
            &BTreeMap::new(),
            None,
        );
        assert!(
            prompt.contains("depends_on") && prompt.contains("owned_by"),
            "prompt must name the legal edge types, got: {prompt}"
        );
        assert!(
            prompt.contains("ONLY"),
            "prompt must state the vocabulary is closed"
        );
    }

    #[test]
    fn system_prompt_without_vocabulary_is_unchanged_shape() {
        let prompt = build_system_prompt(
            SynthesisMode::Synthesize,
            &[],
            &BTreeMap::new(),
            &[],
            &BTreeMap::new(),
            None,
        );
        assert!(
            !prompt.contains("ONLY the following edge_type"),
            "an empty vocabulary must not emit a closed-vocabulary clause"
        );
    }

    /// Manifests are seeded against **partitions**, not curated ids, so the
    /// prompt-side lookup must fall back to `tier_fact` exactly as the
    /// commit-side gate intends to. Without the fallback the vocabulary clause
    /// never fires in production while the gate still rejects the edges the
    /// unconstrained prompt produced (#158).
    #[test]
    fn synthesis_prompt_resolves_strict_manifest_via_partition_fallback() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "Alpha project details here",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-1");

        // Strict ontology seeded at the partition, NOT at the chunk's entity id.
        let manifest = serde_json::json!({
            "node_types": [],
            "edge_types": [{ "type": "depends_on" }, { "type": "owned_by" }],
        })
        .to_string();
        conn.execute(
            "INSERT INTO llm_wiki_entity_manifests (entity_id, mode, manifest_json, updated_at)
             VALUES ('tier_fact', 'strict', ?1, 0)",
            params![manifest],
        )
        .unwrap();

        let json = serde_json::json!({ "proposals": [] }).to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
        )
        .unwrap();

        let system = mock.last_system();
        // Per-candidate mode: the tier_fact fallback becomes the SHARED list,
        // and candidates without their own manifest ride it via the shared
        // clause (ent-alpha has no direct manifest here).
        assert!(
            system.contains("Each candidate entity declares its own edge_type vocabulary"),
            "per-candidate mode must be announced, got: {system}"
        );
        assert!(
            system.contains("Shared edge_type values (any target): depends_on, owned_by."),
            "the tier_fact fallback must become the shared clause, got: {system}"
        );
        assert!(
            system.contains("For ent-alpha:") && system.contains("depends_on, owned_by."),
            "a strict partition manifest must close the edge vocabulary, got: {system}"
        );
        assert!(
            !system.contains("beta_only_rel"),
            "no unrelated vocabulary may leak, got: {system}"
        );
    }

    /// Regression: a batch that proposes updates to multiple CandidateEntities
    /// must give each target its OWN manifest vocabulary in the prompt. The
    /// pre-fix code resolved one shared vocabulary from
    /// `source_chunks.first().entity_id` and stamped it onto every proposal, so
    /// edges aimed at the second entity (with a disjoint manifest) named types
    /// the commit gate `resolve_strict_edge_vocabulary` then rejected and
    /// `commit_edge_add` silently dropped.
    #[test]
    fn synthesis_prompt_carries_per_candidate_vocabulary_clauses() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/documents/note.md",
            "Alpha and Beta project details here",
        );

        // Two candidate entities with disjoint strict manifests, both hit by
        // name match (their names appear in the chunk text).
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a");
        seed_entity_with_fact(&conn, "ent-beta", "Beta", "fact-b");
        let manifest_alpha = serde_json::json!({
            "node_types": [],
            "edge_types": [{ "type": "alpha_only_rel" }, { "type": "depends_on" }],
        })
        .to_string();
        conn.execute(
            "INSERT INTO llm_wiki_entity_manifests (entity_id, mode, manifest_json, updated_at)
             VALUES ('ent-alpha', 'strict', ?1, 0)",
            params![manifest_alpha],
        )
        .unwrap();
        let manifest_beta = serde_json::json!({
            "node_types": [],
            "edge_types": [{ "type": "beta_only_rel" }],
        })
        .to_string();
        conn.execute(
            "INSERT INTO llm_wiki_entity_manifests (entity_id, mode, manifest_json, updated_at)
             VALUES ('ent-beta', 'strict', ?1, 0)",
            params![manifest_beta],
        )
        .unwrap();

        // The source chunk's entity id has NO manifest of its own: under the
        // old code the batch-wide lookup fell through to `tier_fact` (empty
        // here), so the prompt carried no constraint at all — and had the
        // fallback been seeded, BOTH candidates would have received its
        // vocabulary instead of their own.
        let json = serde_json::json!({ "proposals": [] }).to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "ent-source".into(),
            text: "Alpha and Beta project details here".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/documents/note.md".into(),
        }];

        run_synthesis_with_completer(
            &mut conn,
            "/vault/documents/note.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
        )
        .unwrap();

        let system = mock.last_system();
        assert!(
            system.contains("Each candidate entity declares its own edge_type vocabulary"),
            "per-candidate mode must be announced, got: {system}"
        );
        assert!(
            system.contains("For ent-alpha:") && system.contains("alpha_only_rel"),
            "ent-alpha's clause must carry its own manifest types, got: {system}"
        );
        assert!(
            system.contains("For ent-beta:") && system.contains("beta_only_rel"),
            "ent-beta's clause must carry its own manifest types, got: {system}"
        );
        // Disjointness: ent-alpha's clause must NOT name ent-beta's types and
        // vice versa — the per-candidate isolation that was the bug.
        let alpha_clause = system
            .split("For ent-alpha: ")
            .nth(1)
            .unwrap()
            .split('\n')
            .next()
            .unwrap();
        let beta_clause = system
            .split("For ent-beta: ")
            .nth(1)
            .unwrap()
            .split('\n')
            .next()
            .unwrap();
        assert!(
            !alpha_clause.contains("beta_only_rel"),
            "ent-alpha's clause leaked ent-beta's vocabulary: {alpha_clause}"
        );
        assert!(
            !beta_clause.contains("alpha_only_rel") && !beta_clause.contains("depends_on"),
            "ent-beta's clause leaked ent-alpha's vocabulary: {beta_clause}"
        );
    }

    // ---- Task 6 (spec 2026-11-14-areas §6): Librarian areas write path ----
    //
    // Prompt-form/parse/force-include/drops/truncation-order UNIT tests live
    // here per VISIBILITY; `tests/areas_write_path.rs` keeps only E2E
    // ingest-through-file assertions. Fixtures HAND-WRITE `hub:` frontmatter
    // and hand-build the areas vocabulary (legal per §6.8.4); the areas file
    // itself is loaded through the Task 3 cached loader in production and the
    // E2E test.

    // m6: no local `type AreasVocab` here — the module-level
    // `pub(crate) type AreasVocab` (via `use super::*`) is THE definition;
    // a re-declaration shadowed it for every fixture below.

    fn areas_vocab(entries: &[(&str, &[&str])]) -> AreasVocab {
        entries
            .iter()
            .map(|(hub, names)| {
                (
                    (*hub).to_string(),
                    names.iter().map(|s| (*s).to_string()).collect(),
                )
            })
            .collect()
    }

    /// Named first test (filter cannot pass vacuously): two hubs are
    /// CONFIGURED but only the owning hub is IN the candidate set — the
    /// prompt must carry exactly one `For <hub>: areas = …` line keyed by
    /// the resolved id, never a merged list, plus the §11.1 attach clause.
    #[test]
    fn areas_write_path_per_hub_clause() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            "Alpha deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        seed_entity_with_fact(&conn, "ent-beta", "Beta", "fact-b1");
        // "Beta" is configured but its name appears nowhere in the chunk, so
        // it is NOT a candidate — the clause must not mention it.
        let areas = areas_vocab(&[
            ("ent-alpha", &["deploy", "infra"]),
            ("ent-beta", &["deploy", "ops"]),
        ]);
        let json = serde_json::json!({ "proposals": [] }).to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/alpha-deploy.md".into(),
        }];

        run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        )
        .unwrap();

        let system = mock.last_system();
        assert!(
            system.contains("For ent-alpha: areas = deploy, infra."),
            "owning hub's areas clause missing: {system}"
        );
        assert!(
            !system.contains("For ent-beta:"),
            "a configured hub that is NOT in the candidate set must not get a clause: {system}"
        );
        assert!(
            !system.contains("deploy, infra, ops"),
            "a single merged areas list is forbidden (§6.3): {system}"
        );
        assert!(
            system.contains("\"area\""),
            "attach clause must instruct the model to add the area field: {system}"
        );
    }

    /// §6.3(c)/#298 honesty (Tier-3 pass 2 MAJOR): when EVERY item is
    /// dropped (here: the only fact carries an out-of-vocabulary area),
    /// the run must FAIL (typed SynthesisFailure naming the drop reasons)
    /// instead of stamping the watermark and reporting "ingested" — that
    /// would seal the drop as a permanent silent loss. The watermark stays
    /// unset so a later sweep retries the document.
    #[test]
    fn all_items_dropped_fails_instead_of_sealing_a_watermark() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            "Alpha deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = areas_vocab(&[("ent-alpha", &["deploy", "infra"])]);
        // The model's ONLY proposal carries an out-of-vocab area → dropped.
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": [{
                    "op": "add",
                    "body": "Deploys land somewhere.",
                    "tags": [],
                    "evidence": [],
                    "area": "deployment"
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/alpha-deploy.md".into(),
        }];

        let result = run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        );
        let err = result.expect_err("all-dropped synthesis must Err, not report ingested");
        let failure = err
            .downcast_ref::<SynthesisFailure>()
            .expect("must be the typed SynthesisFailure");
        assert!(
            failure.0.contains("dropped every item") && failure.0.contains("deployment"),
            "failure must carry the drop reasons, got: {}",
            failure.0
        );
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(
            hash.is_none(),
            "watermark must stay unset so a later sweep retries the document"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(
            queue.is_empty(),
            "no proposal may land when every item was dropped: {queue:?}"
        );
    }

    // ── #331 §7.2 silent-drop reporting tests (D7) ───────────────────────
    //
    // Reason-content assertions run at the `validate_llm_output` unit level
    // (the house pattern the Task-6 §6.3(c)/§6.5/§6.6 tests use); the
    // end-to-end tests drive the run path and pin completion behavior.

    fn mk_add_fact(body: Option<&str>, area: Option<&str>) -> LlmFact {
        LlmFact {
            op: "add".into(),
            target_id: None,
            body: body.map(|b| b.into()),
            tags: vec![],
            confidence: None,
            evidence: vec![],
            area: area.map(|a| a.into()),
        }
    }

    /// §7.2 case g (reason half) + D7 table row 1: an unknown non-hub
    /// `existing_id` must push `unknown existing_id {id}: not a candidate
    /// entity` instead of vanishing silently.
    #[test]
    fn synth331_unknown_existing_id_reports_not_a_candidate() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-ghost".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("A fact."), None)],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            validated.is_empty(),
            "the unknown target must still drop the proposal"
        );
        assert!(
            dropped
                .iter()
                .any(|d| d.contains("unknown existing_id ent-ghost: not a candidate entity")),
            "the silent drop must be reported with the D7 reason text: {dropped:?}"
        );
    }

    // ── WI-B (#481): unknown-target designed empty completes as designed empty ──

    /// (a) Summarize mode, single unknown-target area-carrying fact-only
    /// proposal: the leg is a designed empty (`has_mode_eligible_item` = false),
    /// so the candidate-gate drop goes to `reported_drops` — REPORTED, but not
    /// part of the `dropped` failure predicate. RED (pre-WI-B): the reason lands
    /// in `dropped` and the run path fails the leg.
    #[test]
    fn wi_b_unknown_target_designed_empty_reports_without_failing() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-ghost".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("A fact with an area."), Some("deploy"))],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, reported) = validate_llm_output(
            &raw,
            SynthesisMode::Summarize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            validated.is_empty(),
            "the unknown target still drops the proposal"
        );
        assert!(
            dropped.is_empty(),
            "a designed empty must NOT carry a predicate drop: {dropped:?}"
        );
        assert!(
            reported
                .iter()
                .any(|d| d.contains("not in the batch's candidate set")),
            "the unknown-target drop must still be REPORTED (D7): {reported:?}"
        );
    }

    /// (b) The same proposal in Synthesize mode (the item IS mode-eligible):
    /// the drop stays in `dropped` — the leg still fails as today (the ruling
    /// covers the designed-empty case only).
    #[test]
    fn wi_b_unknown_target_on_eligible_item_still_fails() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-ghost".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("A fact with an area."), Some("deploy"))],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, reported) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(validated.is_empty());
        assert!(
            dropped
                .iter()
                .any(|d| d.contains("not in the batch's candidate set")),
            "an eligible item's unknown-target drop stays a predicate drop: {dropped:?}"
        );
        assert!(reported.is_empty(), "no reported-only drop in this case");
    }

    /// (a′, r1 M5) Summarize mode, fact-only proposal with NO `area` and an
    /// unknown non-hub target — the OTHER unknown-target branch
    /// (`synthesis.rs:1150-1156`, "unknown existing_id … not a candidate
    /// entity") must ALSO route through the mode-eligibility check. The leg is
    /// a designed empty, so this is a REPORTED drop, not a predicate drop.
    /// RED (r1 M5): pre-fix this branch pushes straight into `dropped` and the
    /// leg fails — ruling (a) covers ANY unknown target in a designed empty.
    #[test]
    fn wi_b_unknown_target_without_area_designed_empty_reports_without_failing() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-ghost".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("A fact with no area."), None)],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, reported) = validate_llm_output(
            &raw,
            SynthesisMode::Summarize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            validated.is_empty(),
            "the unknown target still drops the proposal"
        );
        assert!(
            dropped.is_empty(),
            "RED (r1 M5): a designed empty must NOT carry a predicate drop even without `area`: {dropped:?}"
        );
        assert!(
            reported
                .iter()
                .any(|d| d.contains("not a candidate entity")),
            "the no-area unknown-target drop must still be REPORTED (D7): {reported:?}"
        );
    }

    /// §7.2 case b mechanism (reason half) + D7 table row 2: an unknown or
    /// unsupported fact `op` must push `unsupported fact op {op}`. (Case b's
    /// end-to-end failure lands with T3; this pins the reason D7 adds.)
    #[test]
    fn synth331_unsupported_fact_op_reports() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-alpha".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![LlmFact {
                    op: "upsert".into(),
                    target_id: None,
                    body: Some("A fact.".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec![],
                    area: None,
                }],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            validated.is_empty(),
            "the unsupported op must still drop every item"
        );
        assert!(
            dropped
                .iter()
                .any(|d| d.contains("unsupported fact op upsert")),
            "the silent drop must be reported with the D7 reason text: {dropped:?}"
        );
    }

    /// D7 table row 3 + the no-duplicate and designed-empty rules:
    /// (a) a Synthesize proposal whose only item is an empty-body fact gets
    ///     `proposal for {target} has no non-empty item` (target = the
    ///     existing_id);
    /// (b) when an area-vocabulary drop already pushed a reason for the
    ///     proposal, NO empty-item reason is added (§7.2 case e — the
    ///     message stays byte-identical);
    /// (c) a Summarize-mode proposal carrying only facts is a designed
    ///     empty: no reason at all (§7.2 case h);
    /// (d) for a New target the reason names the proposed name.
    #[test]
    fn synth331_empty_item_reason_no_duplicate_and_designed_empty() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-alpha", &["deploy"])]);

        // (a) empty-body fact only, existing target
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-alpha".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("   "), None)],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(validated.is_empty());
        assert!(
            dropped
                .iter()
                .any(|d| d == "proposal for ent-alpha has no non-empty item"),
            "the empty proposal must be reported with the D7 reason text: {dropped:?}"
        );

        // (b) area drop already reported → NO duplicate empty-item reason
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-alpha".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("Deploys land."), Some("deployment"))],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (_, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert_eq!(
            dropped.len(),
            1,
            "exactly the area reason, no empty-item duplicate: {dropped:?}"
        );
        assert!(
            dropped[0].contains("is not in the target's areas vocabulary"),
            "the surviving reason is the §6.6 one: {dropped:?}"
        );

        // (c) Summarize mode + only facts = designed empty, no reason
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-alpha".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some("A fact."), None)],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (_, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Summarize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            dropped.is_empty(),
            "a designed empty gets no reason (§7.2 case h): {dropped:?}"
        );

        // (d) New target: the reason names the proposed name
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::New {
                    new: LlmNewEntity {
                        name: "Brand New".into(),
                        entity_type: "concept".into(),
                    },
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![mk_add_fact(Some(""), None)],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (_, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            dropped
                .iter()
                .any(|d| d == "proposal for Brand New has no non-empty item"),
            "the empty-item reason names the proposed name: {dropped:?}"
        );
    }

    /// D7 normative cleaning, unit-pinned (§7.2 case i's mechanism): control
    /// characters removed first (newlines and tabs included), then truncate
    /// to at most 80 Unicode scalar values with `...` appended — never
    /// splitting a UTF-8 sequence, and never counting removed controls
    /// against the budget.
    #[test]
    fn synth331_clean_reason_value_strips_controls_and_bounds_length() {
        assert_eq!(clean_reason_value("a\nb\tc\rd"), "abcd");
        // Exactly 80 scalar values: no ellipsis.
        let eighty = "x".repeat(80);
        assert_eq!(clean_reason_value(&eighty), eighty);
        // 81 scalar values: truncated to 80 + "...".
        assert_eq!(clean_reason_value(&"x".repeat(81)), format!("{eighty}..."));
        // Multi-byte values truncate on a scalar boundary, never mid-sequence.
        let cleaned = clean_reason_value(&"é".repeat(100));
        assert_eq!(cleaned.chars().count(), 83);
        assert!(cleaned.ends_with("..."));
        // Controls are removed BEFORE truncation: they never consume budget.
        let with_controls = format!("{}{}", "\n".repeat(50), "y".repeat(81));
        assert_eq!(
            clean_reason_value(&with_controls),
            format!("{}...", "y".repeat(80))
        );
    }

    // ── #331 §7.2 all-dropped failure tests (D6) ─────────────────────────
    //
    // The run-path discriminator is "validated empty AND (any reported drop
    // OR at least one mode-eligible item)". Cases a–d and i are RED on the
    // D7 tree (each completes Ok and stamps the watermark without D6);
    // case f stays GREEN ({"proposals": []} is unchanged).

    fn run_case(
        conn: &mut Connection,
        doc_id: i64,
        chunk_id: i64,
        path: &str,
        proposals: serde_json::Value,
    ) -> Result<()> {
        let areas = areas_vocab(&[
            ("ent-hub", &["deploy"]),
            ("ent-alpha", &["deploy", "infra"]),
        ]);
        let mock = MockCompleter::new(vec![proposals.to_string()]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Runbook text for the case.".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: path.to_string(),
        }];
        run_synthesis_areas_with_completer(
            conn,
            path,
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        )
    }

    fn case_proposal(target: serde_json::Value, facts: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "target": target,
            "reasoning": "Because",
            "facts": facts,
            "edges": [],
            "tasks": []
        })
    }

    /// §7.2 case a: one proposal with an unknown non-hub `existing_id` —
    /// the run FAILS (typed SynthesisFailure naming the reason), the
    /// watermark stays unset so a later sweep retries.
    #[test]
    fn synth331_case_a_all_dropped_fails_with_unknown_existing_id() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-a.md",
            "Case a notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let result = run_case(
            &mut conn,
            doc_id,
            chunk_id,
            "/vault/immutable-source-files/s331-a.md",
            serde_json::json!({ "proposals": [case_proposal(
                serde_json::json!({ "existing_id": "ent-ghost" }),
                serde_json::json!([{ "op": "add", "body": "Never lands.", "tags": [], "evidence": ["C1"] }])
            )]}),
        );
        let err = result.expect_err("case a: all-dropped output must fail (#331)");
        let failure = err
            .downcast_ref::<SynthesisFailure>()
            .expect("must be the typed SynthesisFailure");
        assert!(
            failure
                .0
                .contains("unknown existing_id ent-ghost: not a candidate entity")
                && failure.0.contains("synthesis dropped every item"),
            "message carries the D7 reason: {}",
            failure.0
        );
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(hash.is_none(), "the watermark stays unset");
    }

    /// §7.2 case b: one proposal carrying only unsupported fact `op` items
    /// fails the same way, naming the op.
    #[test]
    fn synth331_case_b_unsupported_op_all_dropped_fails() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-b.md",
            "Case b notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let result = run_case(
            &mut conn,
            doc_id,
            chunk_id,
            "/vault/immutable-source-files/s331-b.md",
            serde_json::json!({ "proposals": [case_proposal(
                serde_json::json!({ "existing_id": "ent-alpha" }),
                serde_json::json!([{ "op": "upsert", "body": "Upsert is not supported.", "tags": [], "evidence": ["C1"] }])
            )]}),
        );
        let err = result.expect_err("case b: all-dropped output must fail (#331)");
        let failure = err.downcast_ref::<SynthesisFailure>().unwrap();
        assert!(
            failure.0.contains("unsupported fact op upsert"),
            "message names the op: {}",
            failure.0
        );
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(hash.is_none(), "the watermark stays unset");
    }

    /// §7.2 case c: one proposal whose items are all empty fails, carrying
    /// the empty-item reason.
    #[test]
    fn synth331_case_c_all_items_empty_fails() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-c.md",
            "Case c notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let result = run_case(
            &mut conn,
            doc_id,
            chunk_id,
            "/vault/immutable-source-files/s331-c.md",
            serde_json::json!({ "proposals": [case_proposal(
                serde_json::json!({ "existing_id": "ent-alpha" }),
                serde_json::json!([{ "op": "add", "body": "   ", "tags": [], "evidence": ["C1"] }])
            )]}),
        );
        let err = result.expect_err("case c: all-dropped output must fail (#331)");
        let failure = err.downcast_ref::<SynthesisFailure>().unwrap();
        assert!(
            failure
                .0
                .contains("proposal for ent-alpha has no non-empty item"),
            "message carries the empty-item reason: {}",
            failure.0
        );
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(hash.is_none(), "the watermark stays unset");
    }

    /// §7.2 case d: proposals removed ONLY by candidate-gate drops (a hub
    /// target ranked out; an area-carrying unknown target) fail too — the
    /// D6 discriminator is any reported drop, not just §6.6 area ones.
    #[test]
    fn synth331_case_d_candidate_gate_only_drops_fail() {
        for (label, target, area) in [
            (
                "hub-target",
                serde_json::json!({ "existing_id": "ent-hub" }),
                None,
            ),
            (
                "area-carrier",
                serde_json::json!({ "existing_id": "ent-nowhere" }),
                Some("deploy"),
            ),
        ] {
            let mut conn = open_in_memory().unwrap();
            let (doc_id, chunk_id) = seed_doc_and_chunk(
                &conn,
                "/vault/immutable-source-files/s331-d.md",
                "Case d notes for the runbook",
            );
            seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
            let mut fact = serde_json::json!({
                "op": "add", "body": "Baits the gate.", "tags": [], "evidence": ["C1"]
            });
            if let Some(a) = area {
                fact["area"] = serde_json::Value::String(a.to_string());
            }
            let result = run_case(
                &mut conn,
                doc_id,
                chunk_id,
                "/vault/immutable-source-files/s331-d.md",
                serde_json::json!({ "proposals": [case_proposal(target, serde_json::json!([fact]))]}),
            );
            let err = result.expect_err("case d: candidate-gate-only drops must fail (#331)");
            let failure = err.downcast_ref::<SynthesisFailure>().unwrap();
            assert!(
                failure.0.contains("candidate gate"),
                "{label}: message carries the candidate-gate reason: {}",
                failure.0
            );
            let (hash, _) = watermark_of(&conn, doc_id);
            assert!(hash.is_none(), "{label}: the watermark stays unset");
        }
    }

    /// §7.2 case f: `{"proposals": []}` keeps today's behavior — Ok with
    /// the watermark stamped (unchanged by D6).
    #[test]
    fn synth331_case_f_empty_proposals_array_stamps_watermark() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-f.md",
            "Case f notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        run_case(
            &mut conn,
            doc_id,
            chunk_id,
            "/vault/immutable-source-files/s331-f.md",
            serde_json::json!({ "proposals": [] }),
        )
        .expect("case f: an empty proposals array completes Ok");
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(hash.is_some(), "case f: the watermark stamps (unchanged)");
    }

    /// §7.2 case i: a 5,000-character `existing_id` containing newlines and
    /// tabs reaches the failure message CLEANED — at most 80 characters
    /// plus `...`, no control character anywhere in the value.
    #[test]
    fn synth331_case_i_cleaned_existing_id_in_failure() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-i.md",
            "Case i notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        // 5,000 scalars: "x" body with newlines and tabs interleaved.
        let raw_id: String = (0..5000)
            .map(|i| match i % 10 {
                3 => '\n',
                7 => '\t',
                _ => 'x',
            })
            .collect();
        let result = run_case(
            &mut conn,
            doc_id,
            chunk_id,
            "/vault/immutable-source-files/s331-i.md",
            serde_json::json!({ "proposals": [case_proposal(
                serde_json::json!({ "existing_id": raw_id }),
                serde_json::json!([{ "op": "add", "body": "Never lands.", "tags": [], "evidence": ["C1"] }])
            )]}),
        );
        let err = result.expect_err("case i: all-dropped output must fail (#331)");
        let failure = err.downcast_ref::<SynthesisFailure>().unwrap();
        // Extract the cleaned value between the reason's fixed text.
        let start = failure
            .0
            .find("unknown existing_id ")
            .expect("message carries the unknown-existing_id reason")
            + "unknown existing_id ".len();
        let end = failure.0[start..]
            .find(": not a candidate entity")
            .expect("reason suffix intact")
            + start;
        let cleaned = &failure.0[start..end];
        assert_eq!(cleaned.chars().count(), 83, "80 scalars plus `...`");
        assert!(cleaned.ends_with("..."), "truncation is marked: {cleaned}");
        assert!(
            !cleaned.chars().any(|c| c.is_control()),
            "no control character survives: {cleaned:?}"
        );
    }

    /// D6 normative pin: every known drop class produces a non-empty
    /// reason, so the branch's `"no drop reason recorded"` fallback text is
    /// unreachable for every stimulus the model can produce.
    #[test]
    fn synth331_every_known_drop_class_produces_a_reason() {
        let candidates = vec![CandidateEntity {
            id: "ent-alpha".into(),
            name: "Alpha".into(),
            entity_type: "concept".into(),
            summary_snippet: "alpha".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"]), ("ent-alpha", &["deploy"])]);

        let classes: Vec<(&str, LlmSynthesisOutput)> = vec![
            (
                "unknown non-hub existing_id",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-ghost".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![mk_add_fact(Some("A fact."), None)],
                        edges: vec![],
                        tasks: vec![],
                    }],
                },
            ),
            (
                "unsupported fact op",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-alpha".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![LlmFact {
                            op: "upsert".into(),
                            target_id: None,
                            body: Some("A fact.".into()),
                            tags: vec![],
                            confidence: None,
                            evidence: vec![],
                            area: None,
                        }],
                        edges: vec![],
                        tasks: vec![],
                    }],
                },
            ),
            (
                "no non-empty item",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-alpha".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![mk_add_fact(Some("   "), None)],
                        edges: vec![],
                        tasks: vec![],
                    }],
                },
            ),
            (
                "area vocabulary (§6.6)",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-alpha".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![mk_add_fact(Some("Deploys land."), Some("deployment"))],
                        edges: vec![],
                        tasks: vec![],
                    }],
                },
            ),
            (
                "candidate gate (hub target)",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-hub".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![mk_add_fact(Some("A fact."), None)],
                        edges: vec![],
                        tasks: vec![],
                    }],
                },
            ),
            (
                "candidate gate (area carrier)",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-ghost".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![mk_add_fact(Some("A fact."), Some("deploy"))],
                        edges: vec![],
                        tasks: vec![],
                    }],
                },
            ),
            (
                "edge new_name collision (§6.5)",
                LlmSynthesisOutput {
                    proposals: vec![LlmProposal {
                        target: LlmTarget::Existing {
                            existing_id: "ent-alpha".into(),
                        },
                        reasoning: "Because".into(),
                        summary_update: None,
                        facts: vec![],
                        edges: vec![LlmEdge {
                            source: serde_json::json!({ "existing_id": "ent-alpha" }),
                            target: serde_json::json!({ "new_name": "Deploy" }),
                            edge_type: "relates_to".into(),
                        }],
                        tasks: vec![],
                    }],
                },
            ),
        ];
        for (label, raw) in classes {
            let (_, dropped, _) = validate_llm_output(
                &raw,
                SynthesisMode::Synthesize,
                &candidates,
                &[],
                "test",
                10,
                &areas,
                true,
            )
            .unwrap();
            assert!(
                !dropped.is_empty() && dropped.iter().all(|d| !d.trim().is_empty()),
                "drop class {label:?} must produce a non-empty reason: {dropped:?}"
            );
        }
    }

    /// §7.2 case e: a proposal removed only by §6.6 area-vocabulary drops
    /// behaves exactly as today — the empty-item reason must NOT duplicate
    /// the area reason, so the failure message stays byte-identical.
    #[test]
    fn synth331_area_only_drops_message_byte_identical() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-case-e.md",
            "Case e deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = areas_vocab(&[("ent-alpha", &["deploy", "infra"])]);
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": [{
                    "op": "add",
                    "body": "Deploys land somewhere.",
                    "tags": [],
                    "evidence": [],
                    "area": "deployment"
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Case e deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/s331-case-e.md".into(),
        }];

        let result = run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/s331-case-e.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        );
        let err = result.expect_err("area-only all-dropped must still fail the leg");
        let failure = err
            .downcast_ref::<SynthesisFailure>()
            .expect("must be the typed SynthesisFailure");
        // Byte-identical to today's message: the area reason only, no
        // empty-item duplicate.
        assert_eq!(
            failure.0,
            "synthesis dropped every item for /vault/immutable-source-files/s331-case-e.md: \
             fact_add dropped: area \"deployment\" is not in the target's areas vocabulary (§6.6)",
            "the message must stay byte-identical (no duplicated empty-item reason)"
        );
    }

    /// §7.2 case g (completion half): a partial drop — one valid proposal
    /// and one silent drop — completes Ok, stamps the watermark, writes the
    /// valid proposal, and (via the D7 reasons, pinned at unit level above)
    /// no longer loses the drop silently.
    #[test]
    fn synth331_partial_drop_reports_and_completes() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Issue #178 guard: the run must not resolve the live ~/.brain or
        // an inherited config.
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let vault_tmp = tempfile::TempDir::new().unwrap();
                let agents_dir = vault_tmp
                    .path()
                    .join("immutable-source-files")
                    .join("agents");
                std::fs::create_dir_all(&agents_dir).unwrap();
                let deposit_path = agents_dir.join("gamma-partial.md");
                std::fs::write(
                    &deposit_path,
                    "---\ntitle: Gamma\n---\nGamma deploy notes for the runbook\n",
                )
                .unwrap();
                let deposit_path_str = deposit_path.to_string_lossy().into_owned();

                let mut conn = open_in_memory().unwrap();
                conn.execute(
                    "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve) \
                     VALUES (?1, 'synthesize', 1)",
                    params![agents_dir.to_string_lossy()],
                )
                .unwrap();
                let (doc_id, _chunk_id) = seed_doc_and_chunk(
                    &conn,
                    &deposit_path_str,
                    "Gamma deploy notes for the runbook",
                );
                seed_entity_with_fact(&conn, "ent-gamma", "Gamma", "fact-g1");
                // Proposal 1 is valid; proposal 2 targets an unknown non-hub
                // id (the D7 silent-drop class).
                let json = serde_json::json!({
                    "proposals": [
                        {
                            "target": { "existing_id": "ent-gamma" },
                            "reasoning": "Because",
                            "facts": [{
                                "op": "add",
                                "body": "Valid partial-drop fact.",
                                "tags": [],
                                "evidence": ["C1"]
                            }],
                            "edges": [],
                            "tasks": []
                        },
                        {
                            "target": { "existing_id": "ent-ghost" },
                            "reasoning": "Ghost target",
                            "facts": [{
                                "op": "add",
                                "body": "Never lands.",
                                "tags": [],
                                "evidence": ["C1"]
                            }],
                            "edges": [],
                            "tasks": []
                        }
                    ]
                })
                .to_string();
                let mock = MockCompleter::new(vec![json]);

                crate::librarian::generate_summary_with(
                    &mut conn,
                    &deposit_path_str,
                    "test-model",
                    false,
                    &mock,
                )
                .expect("a partial drop must complete Ok");

                let (hash, _) = watermark_of(&conn, doc_id);
                assert!(
                    hash.is_some(),
                    "the watermark stamps on a partial-drop completion"
                );
                let landed: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM llm_wiki_entries WHERE body = 'Valid partial-drop fact.'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(
                    landed, 1,
                    "the valid proposal is written (unchanged completion)"
                );
                let ghost: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM llm_wiki_entries WHERE body = 'Never lands.'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(ghost, 0, "the dropped proposal commits nothing");
            },
        );
    }

    /// §7.2 case h: Summarize-mode proposals that carry only fact items are
    /// designed empties — the run completes Ok, stamps the watermark, and
    /// no drop reason exists (kept GREEN by D7's designed-empty rule; T3
    /// owns the D6 mode-gate pin around it).
    #[test]
    fn synth331_summarize_designed_empty_completes_without_reasons() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-case-h.md",
            "Case h notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = areas_vocab(&[("ent-alpha", &["deploy"])]);
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": [{
                    "op": "add",
                    "body": "A fact the Summarize mode never processes.",
                    "tags": [],
                    "evidence": []
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Case h notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/s331-case-h.md".into(),
        }];

        let result = run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/s331-case-h.md",
            &chunks,
            doc_id,
            SynthesisMode::Summarize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        );
        result.expect("a designed empty completes Ok (§7.2 case h)");
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(
            hash.is_some(),
            "the watermark stamps on a designed-empty completion"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(
            queue.is_empty(),
            "a designed empty writes no proposal: {queue:?}"
        );
    }

    /// §7.2 case-c twin for Summarize mode (T3 ladder M1, 2026-12-09): a
    /// PRESENT but blank `summary_update` CARRIES a mode-eligible item per
    /// the §1 normative definition ("a blank field counts as carried; only
    /// a missing field does not"). The proposal is therefore an ALL-DROPPED
    /// output, not a designed empty: the leg FAILS with the empty-item
    /// reason. RED (pre-fix): the blank summary was silently filtered, the
    /// proposal read as a designed empty, and the leg stamped the watermark
    /// and landed `ingested` — the §2.1 silent-success defect on the
    /// Summarize lane.
    #[test]
    fn synth331_summarize_blank_summary_update_is_all_dropped_not_designed_empty() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/s331-blank-summary.md",
            "Blank summary notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = areas_vocab(&[("ent-alpha", &["deploy"])]);
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "summary_update": "   ",
                "facts": [],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Blank summary notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/s331-blank-summary.md".into(),
        }];

        let result = run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/s331-blank-summary.md",
            &chunks,
            doc_id,
            SynthesisMode::Summarize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        );
        let err = result.expect_err(
            "a blank-but-present summary_update is carried (§1): the leg is all-dropped and must fail",
        );
        let msg = format!("{err:#}");
        assert!(
            msg.contains("has no non-empty item"),
            "the empty-item reason must fire for the carried blank item: {msg}"
        );
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(hash.is_none(), "a failed leg must not stamp the watermark");
    }

    /// §6.6/§6.5 MIXED DROP (CodeRabbit #368 follow-up): when every item was
    /// dropped and the drops MIX a §6.6 area-vocabulary rejection with a
    /// §6.5 name-collision, the run must still FAIL — any §6.6 drop seals a
    /// permanent silent loss if the watermark is written, so the presence
    /// of a §6.6 reason is what matters, not its share of the drops.
    /// §6.5-only and candidate-gate-only results keep completing.
    #[test]
    fn mixed_s66_s65_drops_fail_instead_of_sealing_a_watermark() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/mixed-drop.md",
            "Mixed drop notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-mixed", "Mixed", "fact-m1");
        let areas = areas_vocab(&[("ent-mixed", &["deploy", "infra"])]);
        // One proposal: the fact carries an out-of-vocab area (§6.6 drop)
        // and the edge's new_name NOCASE-collides with a configured area
        // name (§6.5 drop).
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-mixed" },
                "reasoning": "Because",
                "facts": [{
                    "op": "add",
                    "body": "Deploys land somewhere.",
                    "tags": [],
                    "evidence": [],
                    "area": "deployment"
                }],
                "edges": [{
                    "source": { "new_name": "deploy" },
                    "target": "self",
                    "edge_type": "relates_to"
                }],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Mixed drop notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/mixed-drop.md".into(),
        }];

        let result = run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/mixed-drop.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-mixed"),
            None,
            &areas,
            true,
        );
        let err = result.expect_err("mixed-drop synthesis must Err, not report ingested");
        let failure = err
            .downcast_ref::<SynthesisFailure>()
            .expect("must be the typed SynthesisFailure");
        assert!(
            failure.0.contains("deployment") && failure.0.contains("collides"),
            "failure must carry BOTH drop reasons, got: {}",
            failure.0
        );
        let (hash, _) = watermark_of(&conn, doc_id);
        assert!(
            hash.is_none(),
            "watermark must stay unset so a later sweep retries the document"
        );
        let queue = list_proposals(&conn, &ProposalFilter::default()).unwrap();
        assert!(
            queue.is_empty(),
            "no proposal may land when every item was dropped: {queue:?}"
        );
    }

    /// §6.3(a) TRUNCATION ORDER: the force-included owning hub must survive a
    /// full candidate set — dedupe + move to rank 1 happens BEFORE the
    /// truncate to MAX_CANDIDATES = 8. A dead id is never inserted.
    #[test]
    fn areas_write_path_force_include_survives_truncation() {
        let conn = open_in_memory().unwrap();
        for i in 0..9 {
            conn.execute(
                "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                 VALUES (?1, ?2, 'concept', 'filler', 100, 100)",
                params![format!("ent-fill{i}"), format!("Filler{i}")],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-hub', 'RepoHub', 'concept', 'hub', 100, 100)",
            [],
        )
        .unwrap();
        // Ten name-hit candidates for an eight-slot truncate: the hub's tie
        // order among equals is HashMap-random, so WITHOUT the force-include
        // it can rank out — exactly the #381-class hazard.
        let chunk_text: String = (0..9)
            .map(|i| format!("Filler{i} "))
            .chain(std::iter::once("RepoHub ".to_string()))
            .collect();
        let ranked = load_candidate_entities(
            &conn,
            "/vault/immutable-source-files/repo.md",
            &[ChunkRow {
                id: 1,
                entity_id: "tier_working::abc".into(),
                text: chunk_text,
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: "/vault/immutable-source-files/repo.md".into(),
            }],
            None,
            Some("ent-hub"),
        )
        .unwrap();
        assert_eq!(ranked.len(), MAX_CANDIDATES, "truncate still applies");
        assert_eq!(
            ranked.first().map(|c| c.id.as_str()),
            Some("ent-hub"),
            "force-included hub must sit at rank 1 after truncate"
        );
        assert_eq!(
            ranked.iter().filter(|c| c.id == "ent-hub").count(),
            1,
            "force-include dedupes: hub appears exactly once"
        );
        // Dead id: never inserted (live-check before insert).
        let dead = load_candidate_entities(
            &conn,
            "/vault/immutable-source-files/repo.md",
            &[ChunkRow {
                id: 1,
                entity_id: "tier_working::abc".into(),
                text: "Alpha deploy notes".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 1,
                tier: "user_doc".into(),
                path: "/vault/immutable-source-files/repo.md".into(),
            }],
            None,
            Some("ent-ghost"),
        )
        .unwrap();
        assert!(
            dead.iter().all(|c| c.id != "ent-ghost"),
            "a dead force-include id must not become a candidate"
        );
    }

    /// §6 (i)+(ii): `LlmFact.area` parses and rides the `fact_add` payload.
    #[test]
    fn areas_write_path_area_rides_fact_add_payload() {
        let candidates = vec![CandidateEntity {
            id: "ent-hub".into(),
            name: "RepoHub".into(),
            entity_type: "concept".into(),
            summary_snippet: "hub".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-hub".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![LlmFact {
                    op: "add".into(),
                    target_id: None,
                    body: Some("Deploys land in infra.".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec![],
                    area: Some("deploy".into()),
                }],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            dropped.is_empty(),
            "in-vocabulary area must not drop: {dropped:?}"
        );
        let fact = validated[0]
            .items
            .iter()
            .find(|i| i.item_type == "fact_add")
            .expect("fact_add item must survive");
        assert_eq!(
            fact.payload.get("area").and_then(|v| v.as_str()),
            Some("deploy"),
            "area must ride the fact_add payload"
        );
    }

    /// §A.5/§A.8: the deposit's declared kind stamps EVERY fact_add payload
    /// the synthesis builds from that deposit (multi-fact included); the
    /// model never emits the kind.
    #[test]
    fn deposit_kind_stamps_every_fact_add_payload() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            "Alpha deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = BTreeMap::new();
        // TWO fact_adds on one proposal — §A.8: both get the deposit's one kind.
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": [
                    {
                        "op": "add",
                        "body": "First derived fact.",
                        "tags": [],
                        "evidence": []
                    },
                    {
                        "op": "add",
                        "body": "Second derived fact.",
                        "tags": [],
                        "evidence": []
                    }
                ],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/alpha-deploy.md".into(),
        }];

        run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            None,
            Some("rule"),
            &areas,
            false,
        )
        .unwrap();

        let mut stmt = conn
            .prepare("SELECT payload FROM curated_proposal_items WHERE item_type = 'fact_add'")
            .unwrap();
        let payloads: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(payloads.len(), 2, "both derived facts landed");
        for p in &payloads {
            let v: serde_json::Value = serde_json::from_str(p).unwrap();
            assert_eq!(
                v.get("kind").and_then(|k| k.as_str()),
                Some("rule"),
                "every fact_add carries the deposit's kind: {p}"
            );
        }
    }

    /// Test-plan 3: a stub model returning `kind: rule` in its fact JSON on
    /// an UNTYPED deposit yields NULL — the builder drops the model's kind;
    /// only the deposit frontmatter types a fact.
    #[test]
    fn stub_model_kind_is_dropped_untyped_deposit_yields_null() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            "Alpha deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = BTreeMap::new();
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": [{
                    "op": "add",
                    "body": "Model claims a kind.",
                    "tags": [],
                    "evidence": [],
                    "kind": "rule"
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/alpha-deploy.md".into(),
        }];

        run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            None,
            None,
            &areas,
            false,
        )
        .unwrap();

        let mut stmt = conn
            .prepare("SELECT payload FROM curated_proposal_items WHERE item_type = 'fact_add'")
            .unwrap();
        let payloads: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(payloads.len(), 1);
        let v: serde_json::Value = serde_json::from_str(&payloads[0]).unwrap();
        assert!(
            v.get("kind").is_none(),
            "a model-returned kind must be dropped on an untyped deposit: {}",
            payloads[0]
        );
    }

    /// §A.7 lost-kind diagnostic: the pure helper fires exactly one message
    /// only when the deposit declared a kind AND synthesis yielded an update.
    #[test]
    fn lost_kind_diagnostic_fires_once_for_declared_kind_on_update() {
        let msg =
            super::lost_kind_diagnostic(Some("rule"), true, "deposits/west.md", &["e-1", "e-2"]);
        assert!(
            msg.is_some(),
            "declared kind + update ⇒ exactly one diagnostic"
        );
        let msg = msg.unwrap();
        assert!(
            msg.contains("rule"),
            "the diagnostic names the lost kind: {msg}"
        );
        assert!(
            msg.contains("deposits/west.md"),
            "the diagnostic names the deposit source path: {msg}"
        );
        assert!(
            msg.contains("e-1") && msg.contains("e-2"),
            "the diagnostic names the updated entry ids: {msg}"
        );
        assert!(
            msg.lines().count() == 1,
            "the diagnostic stays ONE line: {msg}"
        );
        assert!(
            super::lost_kind_diagnostic(Some("rule"), true, "deposits/west.md", &[])
                .unwrap()
                .contains("(updated entries: none)"),
            "no known ids still names the entry slot: {msg}"
        );
        assert_eq!(
            super::lost_kind_diagnostic(Some("rule"), false, "deposits/west.md", &["e-1"]),
            None,
            "no update ⇒ no diagnostic"
        );
        assert_eq!(
            super::lost_kind_diagnostic(None, true, "deposits/west.md", &["e-1"]),
            None,
            "untyped deposit ⇒ no diagnostic"
        );
    }

    /// §A.7: a declared kind on a deposit whose synthesis yields an UPDATE
    /// does not reach the update payload — the row keeps its existing type.
    #[test]
    fn deposit_kind_never_rides_a_fact_update_payload() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            "Alpha deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = BTreeMap::new();
        let json = serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": [{
                    "op": "update",
                    "target_id": "fact-a1",
                    "body": "An updated body.",
                    "tags": [],
                    "evidence": []
                }],
                "edges": [],
                "tasks": []
            }]
        })
        .to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/alpha-deploy.md".into(),
        }];

        run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            None,
            Some("lesson"),
            &areas,
            false,
        )
        .unwrap();

        let mut stmt = conn
            .prepare("SELECT payload FROM curated_proposal_items WHERE item_type = 'fact_update'")
            .unwrap();
        let payloads: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(payloads.len(), 1);
        let v: serde_json::Value = serde_json::from_str(&payloads[0]).unwrap();
        assert!(
            v.get("kind").is_none(),
            "the kind never rides an update payload (Q8): {}",
            payloads[0]
        );
    }

    // ---- #346 W4: synthesis conflicts go through the judge --------------

    const W4_PATH: &str = "/vault/immutable-source-files/alpha-w4.md";
    const W4_OLD: &str = "Alpha deploys to the staging cluster every Friday";
    const W4_NEAR: &str = "Alpha deploys to the staging cluster every Monday";
    const W4_FAR: &str = "Alpha has moved to continuous delivery";

    /// One auto-approved synthesis of `facts` against `fact-a1`, whose body
    /// is `W4_OLD` at `target_tier`.
    fn run_w4_synthesis(target_tier: &str, facts: serde_json::Value) -> Connection {
        let (conn, result) = try_w4_synthesis(target_tier, facts, "");
        result.unwrap();
        conn
    }

    /// [`run_w4_synthesis`] with extra setup SQL, keeping the run's result.
    fn try_w4_synthesis(
        target_tier: &str,
        facts: serde_json::Value,
        setup_sql: &str,
    ) -> (Connection, Result<()>) {
        let completer = MockCompleter::new(vec![w4_response(facts)]);
        try_w4_on(
            open_in_memory().unwrap(),
            target_tier,
            setup_sql,
            &completer,
        )
    }

    fn w4_response(facts: serde_json::Value) -> String {
        serde_json::json!({
            "proposals": [{
                "target": { "existing_id": "ent-alpha" },
                "reasoning": "Because",
                "facts": facts,
                "edges": [],
                "tasks": []
            }]
        })
        .to_string()
    }

    fn try_w4_on(
        mut conn: Connection,
        target_tier: &str,
        setup_sql: &str,
        completer: &dyn LlmCompleter,
    ) -> (Connection, Result<()>) {
        let (doc_id, chunk_id) = seed_doc_and_chunk(&conn, W4_PATH, "Alpha deploy notes");
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        conn.execute(
            "UPDATE llm_wiki_entries SET body = ?1, source_type = ?2 WHERE id = 'fact-a1'",
            params![W4_OLD, target_tier],
        )
        .unwrap();
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: W4_PATH.into(),
        }];
        conn.execute_batch(setup_sql).unwrap();
        // Auto-approve resolves brain paths; redirect them (issue #178).
        let brain = tempfile::TempDir::new().unwrap();
        let result = temp_env::with_vars(
            [
                (
                    "CURATED_BRAIN_DIR",
                    Some(brain.path().to_string_lossy().into_owned()),
                ),
                ("CURATED_BRAIN_CONFIG", None),
                ("CURATED_BRAIN_DB", None),
            ],
            || {
                run_synthesis_with_completer(
                    &mut conn,
                    W4_PATH,
                    &chunks,
                    doc_id,
                    SynthesisMode::Synthesize,
                    true,
                    None,
                    completer,
                    "test-model",
                    false,
                )
            },
        );
        (conn, result)
    }

    fn w4_update(body: &str) -> serde_json::Value {
        serde_json::json!([{
            "op": "update",
            "target_id": "fact-a1",
            "body": body,
            "tags": ["deploy"],
            "evidence": ["C1"]
        }])
    }

    /// (body, superseded_by, deleted_at) of the seeded target.
    fn w4_target(conn: &Connection) -> (String, Option<String>, Option<i64>) {
        conn.query_row(
            "SELECT body, superseded_by, deleted_at FROM llm_wiki_entries WHERE id = 'fact-a1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
    }

    fn w4_live_bodies(conn: &Connection) -> Vec<String> {
        conn.prepare(
            "SELECT body FROM llm_wiki_entries
              WHERE deleted_at IS NULL AND superseded_by IS NULL ORDER BY body",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    /// (item type, proposal status) for every item, ordered.
    fn w4_items(conn: &Connection) -> Vec<(String, String)> {
        conn.prepare(
            "SELECT i.item_type, p.status FROM curated_proposals p
               JOIN curated_proposal_items i ON i.proposal_id = p.id
              ORDER BY i.item_type, p.status",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    fn pair(item_type: &str, status: &str) -> (String, String) {
        (item_type.into(), status.into())
    }

    #[test]
    fn auto_update_on_human_target_routes_sibling() {
        let conn = run_w4_synthesis("user_confirmed", w4_update(W4_NEAR));
        assert_eq!(w4_target(&conn), (W4_OLD.to_string(), None, None));
        assert_eq!(w4_live_bodies(&conn), vec![W4_OLD.to_string()]);
        // Every item was routed, so no auto-approved proposal is written.
        assert_eq!(w4_items(&conn), vec![pair("fact_update", "pending")]);
    }

    #[test]
    fn auto_update_partial_conflict_becomes_fact_add() {
        let conn = run_w4_synthesis("librarian_inferred", w4_update(W4_FAR));
        assert_eq!(w4_target(&conn), (W4_OLD.to_string(), None, None));
        assert_eq!(
            w4_live_bodies(&conn),
            vec![W4_OLD.to_string(), W4_FAR.to_string()]
        );
        assert_eq!(w4_items(&conn), vec![pair("fact_add", "approved")]);
        let (payload, target, evidence): (String, Option<String>, String) = conn
            .query_row(
                "SELECT payload, target_id, evidence FROM curated_proposal_items",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["body"], W4_FAR);
        assert_eq!(payload["tags"], serde_json::json!(["deploy"]));
        assert_eq!(payload["confidence"], "inferred");
        assert_eq!(target, None);
        assert_ne!(evidence, "[]");
    }

    #[test]
    fn auto_update_near_verbatim_retires() {
        let conn = run_w4_synthesis("librarian_inferred", w4_update(W4_NEAR));
        let (body, superseded_by, deleted_at) = w4_target(&conn);
        assert_eq!((body.as_str(), deleted_at), (W4_OLD, None));
        assert!(superseded_by.is_some(), "retired and linked");
        assert_eq!(w4_live_bodies(&conn), vec![W4_NEAR.to_string()]);
        assert_eq!(w4_items(&conn), vec![pair("fact_update", "approved")]);
    }

    /// `already_replaced`: a second update of a target the first one retires
    /// lands as an add instead of failing the whole commit.
    #[test]
    fn auto_second_update_of_one_target_becomes_fact_add() {
        let mut facts = w4_update(W4_NEAR);
        let second = w4_update(W4_FAR)[0].clone();
        facts.as_array_mut().unwrap().push(second);
        let conn = run_w4_synthesis("librarian_inferred", facts);
        assert_eq!(
            w4_live_bodies(&conn),
            vec![W4_NEAR.to_string(), W4_FAR.to_string()]
        );
        assert_eq!(
            w4_items(&conn),
            vec![
                pair("fact_add", "approved"),
                pair("fact_update", "approved")
            ]
        );
    }

    #[test]
    fn auto_archive_on_human_target_routes() {
        let facts = serde_json::json!([{ "op": "archive", "target_id": "fact-a1" }]);
        let conn = run_w4_synthesis("user_stated", facts.clone());
        assert_eq!(w4_target(&conn), (W4_OLD.to_string(), None, None));
        assert_eq!(w4_items(&conn), vec![pair("fact_archive", "pending")]);
        // An agent-tier target archives as before (DD6).
        let conn = run_w4_synthesis("librarian_inferred", facts);
        assert!(w4_target(&conn).2.is_some(), "archived");
        assert_eq!(w4_items(&conn), vec![pair("fact_archive", "approved")]);
    }

    /// The retirement and its report row commit together: a refused log row
    /// leaves no retirement behind.
    #[test]
    fn synthesis_retirement_rolls_back_when_its_log_row_fails() {
        let (conn, result) = try_w4_synthesis(
            "librarian_inferred",
            w4_update(W4_NEAR),
            "CREATE TRIGGER refuse_log BEFORE INSERT ON contradiction_log
             WHEN NEW.incoming_id IS NOT NULL
             BEGIN SELECT RAISE(ABORT, 'log refused'); END;",
        );
        let error = format!("{:#}", result.unwrap_err());
        assert!(error.contains("log refused"), "{error}");
        assert_eq!(w4_target(&conn), (W4_OLD.to_string(), None, None));
        assert_eq!(w4_live_bodies(&conn), vec![W4_OLD.to_string()]);
        assert_eq!(w4_items(&conn), vec![pair("fact_update", "pending")]);
    }

    /// A failed fallback log never replaces the approval's own error.
    #[test]
    fn synthesis_approval_error_survives_a_failed_fallback_log() {
        let (_, result) = try_w4_synthesis(
            "librarian_inferred",
            w4_update(W4_NEAR),
            "CREATE TRIGGER refuse_log BEFORE INSERT ON contradiction_log
             WHEN NEW.incoming_id IS NOT NULL
             BEGIN SELECT RAISE(ABORT, 'log refused'); END;
             CREATE TRIGGER refuse_fallback BEFORE INSERT ON contradiction_log
             WHEN NEW.incoming_id IS NULL
             BEGIN SELECT RAISE(ABORT, 'fallback refused'); END;",
        );
        let error = format!("{:#}", result.unwrap_err());
        assert!(error.contains("log refused"), "{error}");
    }

    /// An identical normalized body is a duplicate, not a retirement, even
    /// from an attested source (which retires any real change).
    #[test]
    fn attested_identical_update_dedupes_instead_of_retiring() {
        let attest = "INSERT INTO stated_attestations
               (document_path, content_hash, attested_by, attested_at)
             VALUES ('/vault/immutable-source-files/alpha-w4.md', 'hash',
                     'human:test', '2026-10-21T00:00:00Z');";
        let log = |conn: &Connection| {
            crate::db::contradiction::report(conn, &Default::default()).unwrap()
        };
        for body in [W4_OLD.to_string(), W4_OLD.replace(' ', "  ")] {
            let (conn, result) = try_w4_synthesis("librarian_inferred", w4_update(&body), attest);
            result.unwrap();
            assert_eq!(w4_target(&conn), (W4_OLD.to_string(), None, None));
            assert_eq!(w4_live_bodies(&conn), vec![W4_OLD.to_string()]);
            let rows = log(&conn);
            assert!(rows.is_empty(), "{body:?}: {rows:?}");
        }
        // A genuine change still retires and names its replacement.
        let (conn, result) = try_w4_synthesis("librarian_inferred", w4_update(W4_FAR), attest);
        result.unwrap();
        let rows = log(&conn);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].verdict, "retire");
        let replacement = w4_target(&conn).1;
        assert!(replacement.is_some(), "retired and linked");
        assert_eq!(rows[0].incoming_id, replacement);
    }

    /// Precedence and the recorded source version belong to the document the
    /// model read, not to what is on disk when its answer arrives.
    #[test]
    fn attestation_and_source_version_follow_the_read_snapshot() {
        struct EditMidFlight {
            db_path: std::path::PathBuf,
            sql: &'static str,
            json: String,
        }
        impl LlmCompleter for EditMidFlight {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                crate::db::connection::open_app_db(&self.db_path, None)?.execute_batch(self.sql)?;
                Ok(self.json.clone())
            }
        }
        // (setup, mid-flight edit, expected verdict, committed tier)
        let cases = [
            (
                "",
                "UPDATE documents SET hash = 'hash2';
                 INSERT INTO stated_attestations
                   (document_path, content_hash, attested_by, attested_at)
                 VALUES ('/vault/immutable-source-files/alpha-w4.md', 'hash2',
                         'human:test', '2026-10-21T00:00:00Z');",
                "keep_both",
                "librarian_inferred",
            ),
            (
                "INSERT INTO stated_attestations
                   (document_path, content_hash, attested_by, attested_at)
                 VALUES ('/vault/immutable-source-files/alpha-w4.md', 'hash',
                         'human:test', '2026-10-21T00:00:00Z');",
                "UPDATE documents SET hash = 'hash2';",
                "retire",
                "user_stated",
            ),
        ];
        for (setup, sql, verdict, tier) in cases {
            let tmp = tempfile::TempDir::new().unwrap();
            let db_path = tmp.path().join("brain.db");
            let completer = EditMidFlight {
                db_path: db_path.clone(),
                sql,
                json: w4_response(w4_update(W4_FAR)),
            };
            let conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
            let (conn, result) = try_w4_on(conn, "librarian_inferred", setup, &completer);
            result.unwrap();
            let rows = crate::db::contradiction::report(&conn, &Default::default()).unwrap();
            assert_eq!(rows.len(), 1, "{rows:?}");
            assert_eq!(rows[0].verdict, verdict, "{rows:?}");
            let payload: String = conn
                .query_row("SELECT payload FROM curated_proposal_items", [], |r| {
                    r.get(0)
                })
                .unwrap();
            let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(payload["source_docs"][0]["doc_hash"], "hash", "{payload}");
            let committed: String = conn
                .query_row(
                    "SELECT source_type FROM llm_wiki_entries WHERE id <> 'fact-a1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(committed, tier, "{verdict}");
        }
    }

    /// Spec P3 comes before the restatement conversion: an identical-body
    /// update of a human-tier fact waits for a person, whatever its source.
    #[test]
    fn identical_update_on_human_target_routes() {
        let attest = "INSERT INTO stated_attestations
               (document_path, content_hash, attested_by, attested_at)
             VALUES ('/vault/immutable-source-files/alpha-w4.md', 'hash',
                     'human:test', '2026-10-21T00:00:00Z');";
        for tier in ["user_confirmed", "user_stated"] {
            for setup in ["", attest] {
                let (conn, result) = try_w4_synthesis(tier, w4_update(W4_OLD), setup);
                result.unwrap();
                assert_eq!(w4_target(&conn), (W4_OLD.to_string(), None, None));
                assert_eq!(w4_items(&conn), vec![pair("fact_update", "pending")]);
                let rows = crate::db::contradiction::report(&conn, &Default::default()).unwrap();
                assert_eq!(rows.len(), 1, "{rows:?}");
                assert_eq!(
                    (rows[0].verdict.as_str(), rows[0].reason.as_str()),
                    ("route", "human_target")
                );
            }
        }
    }

    /// W4.6 / W8: every synthesis verdict (and the routed archive) appends one
    /// log row.
    #[test]
    fn synthesis_verdicts_reach_the_contradiction_log() {
        let log = |conn: &Connection| {
            crate::db::contradiction::report(conn, &Default::default()).unwrap()
        };
        let conn = run_w4_synthesis("librarian_inferred", w4_update(W4_NEAR));
        let rows = log(&conn);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].verdict, "retire");
        assert_eq!(rows[0].detector, "synthesis");
        assert_eq!(rows[0].reason, "newer_replaces_older");
        assert!(rows[0].incoming_id.is_some(), "{rows:?}");
        // Guardrail 1: the remainders are in the log row, not in the report.
        let stored: String = conn
            .query_row("SELECT reason FROM contradiction_log", [], |r| r.get(0))
            .unwrap();
        assert!(stored.starts_with("newer_replaces_older {"), "{stored}");

        let conn = run_w4_synthesis("librarian_inferred", w4_update(W4_FAR));
        let rows = log(&conn);
        assert_eq!(rows[0].verdict, "keep_both");
        assert!(rows[0].incoming_id.is_some(), "{rows:?}");

        for facts in [
            w4_update(W4_NEAR),
            serde_json::json!([{ "op": "archive", "target_id": "fact-a1" }]),
        ] {
            let conn = run_w4_synthesis("user_confirmed", facts);
            let rows = log(&conn);
            assert_eq!(rows.len(), 1, "{rows:?}");
            assert_eq!(rows[0].verdict, "route");
            assert_eq!(rows[0].reason, "human_target");
            assert_eq!(rows[0].incoming_id, None);
            assert_eq!(rows[0].proposal_status.as_deref(), Some("pending"));
        }
    }

    #[test]
    fn routed_sibling_is_not_superseded_by_stale_sweep() {
        let mut facts = w4_update(W4_NEAR);
        let list = facts.as_array_mut().unwrap();
        list.push(serde_json::json!({ "op": "archive", "target_id": "fact-a1" }));
        list.push(serde_json::json!({
            "op": "add",
            "body": "Alpha uses Rust.",
            "tags": [],
            "evidence": ["C1"]
        }));
        let conn = run_w4_synthesis("user_confirmed", facts);
        // The auto-approved proposal and BOTH one-item siblings exist.
        assert_eq!(
            w4_items(&conn),
            vec![
                pair("fact_add", "approved"),
                pair("fact_archive", "pending"),
                pair("fact_update", "pending"),
            ]
        );
        let proposals: i64 = conn
            .query_row("SELECT COUNT(*) FROM curated_proposals", [], |r| r.get(0))
            .unwrap();
        assert_eq!(proposals, 3, "one item per routed sibling");
    }

    /// §6.6: an `area` value outside the matched hub's areas-file vocabulary
    /// is rejected AND reported (never silently lost).
    #[test]
    fn areas_write_path_out_of_vocab_area_rejected_and_reported() {
        let candidates = vec![CandidateEntity {
            id: "ent-hub".into(),
            name: "RepoHub".into(),
            entity_type: "concept".into(),
            summary_snippet: "hub".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-hub".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![
                    LlmFact {
                        op: "add".into(),
                        target_id: None,
                        body: Some("Bad vocab.".into()),
                        tags: vec![],
                        confidence: None,
                        evidence: vec![],
                        area: Some("networking".into()),
                    },
                    LlmFact {
                        op: "add".into(),
                        target_id: None,
                        body: Some("No area at all.".into()),
                        tags: vec![],
                        confidence: None,
                        evidence: vec![],
                        area: None,
                    },
                    LlmFact {
                        op: "add".into(),
                        target_id: None,
                        body: Some("Good vocab.".into()),
                        tags: vec![],
                        confidence: None,
                        evidence: vec![],
                        area: Some("deploy".into()),
                    },
                ],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        let bodies: Vec<&str> = validated[0]
            .items
            .iter()
            .filter(|i| i.item_type == "fact_add")
            .filter_map(|i| i.payload.get("body").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(
            bodies,
            vec!["No area at all.", "Good vocab."],
            "only in-vocabulary / arealess facts survive"
        );
        assert_eq!(
            dropped.len(),
            1,
            "the rejection must be reported: {dropped:?}"
        );
        assert!(
            dropped[0].contains("networking"),
            "the report names the offending value: {dropped:?}"
        );
    }

    /// §6.6: `area` on a non-hub existing target or on any NEW target is
    /// rejected + reported — the model cannot invent near-duplicate hubs.
    #[test]
    fn areas_write_path_area_on_non_hub_and_new_targets_rejected() {
        let candidates = vec![CandidateEntity {
            id: "ent-plain".into(),
            name: "Plain".into(),
            entity_type: "concept".into(),
            summary_snippet: "plain".into(),
            facts: vec![],
        }];
        // ent-plain is NOT a configured hub; the areas map is non-empty so a
        // vacuous pass (empty map) cannot sneak through.
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let mk_fact = |body: &str, area: Option<&str>| LlmFact {
            op: "add".into(),
            target_id: None,
            body: Some(body.into()),
            tags: vec![],
            confidence: None,
            evidence: vec![],
            area: area.map(|s| s.into()),
        };
        let raw = LlmSynthesisOutput {
            proposals: vec![
                LlmProposal {
                    target: LlmTarget::Existing {
                        existing_id: "ent-plain".into(),
                    },
                    reasoning: "Because".into(),
                    summary_update: None,
                    facts: vec![mk_fact("Area on a plain entity.", Some("deploy"))],
                    edges: vec![],
                    tasks: vec![],
                },
                LlmProposal {
                    target: LlmTarget::New {
                        new: LlmNewEntity {
                            name: "Fresh".into(),
                            entity_type: "concept".into(),
                        },
                    },
                    reasoning: "Because".into(),
                    summary_update: None,
                    facts: vec![mk_fact("Area on a new entity.", Some("deploy"))],
                    edges: vec![],
                    tasks: vec![],
                },
            ],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        for prop in &validated {
            assert!(
                prop.items.iter().all(|i| i.payload.get("area").is_none()),
                "no fact_add on a non-hub/new target may carry area"
            );
        }
        assert_eq!(
            dropped.len(),
            2,
            "both rejections must be reported: {dropped:?}"
        );
    }

    /// §6.5: an edge_add whose new_name endpoint NOCASE-equals a configured
    /// area name is dropped WITH a reason; near-duplicates that merely share
    /// a prefix are untouched.
    #[test]
    fn areas_write_path_new_name_area_collision_dropped() {
        let candidates = vec![CandidateEntity {
            id: "ent-hub".into(),
            name: "RepoHub".into(),
            entity_type: "concept".into(),
            summary_snippet: "hub".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["Deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-hub".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![],
                edges: vec![
                    LlmEdge {
                        source: serde_json::json!("self"),
                        target: serde_json::json!({ "new_name": "deploy" }),
                        edge_type: "related_to".into(),
                    },
                    LlmEdge {
                        source: serde_json::json!("self"),
                        target: serde_json::json!({ "new_name": "deployment" }),
                        edge_type: "related_to".into(),
                    },
                ],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        let edge_names: Vec<String> = validated[0]
            .items
            .iter()
            .filter(|i| i.item_type == "edge_add")
            .filter_map(|i| {
                i.payload
                    .get("target")
                    .and_then(|v| v.get("new_name"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
            .collect();
        assert_eq!(
            edge_names,
            vec!["deployment"],
            "exact NOCASE collision dropped, near-duplicate kept"
        );
        assert_eq!(
            dropped.len(),
            1,
            "the §6.5 drop must carry a reason: {dropped:?}"
        );
        assert!(
            dropped[0].contains("deploy"),
            "the reason names the colliding new_name: {dropped:?}"
        );
    }

    /// M1 ruling (task6-review-fable MAJOR-1, §6.7): on a machine with NO
    /// configured areas (empty vocab) a fact carrying `area` is NOT dropped —
    /// the area is stripped (NULL stamp) and the fact survives whole, with no
    /// §6.6 report line (the drop exists only where areas ARE configured).
    #[test]
    fn areas_write_path_unconfigured_machine_stamps_null_and_keeps_fact() {
        let candidates = vec![CandidateEntity {
            id: "ent-hub".into(),
            name: "RepoHub".into(),
            entity_type: "concept".into(),
            summary_snippet: "hub".into(),
            facts: vec![],
        }];
        let areas = AreasVocab::new();
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-hub".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![LlmFact {
                    op: "add".into(),
                    target_id: None,
                    body: Some("Unconfigured machine fact.".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec![],
                    area: Some("deploy".into()),
                }],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            false,
        )
        .unwrap();
        let fact = validated[0]
            .items
            .iter()
            .find(|i| i.item_type == "fact_add")
            .expect("the fact must SURVIVE on an unconfigured machine (§6.7 stamp-NULL)");
        assert!(
            fact.payload.get("area").is_none(),
            "the area must be stripped to the NULL stamp: {:?}",
            fact.payload
        );
        assert!(
            dropped.is_empty(),
            "no §6.6 report line on an unconfigured machine: {dropped:?}"
        );
    }

    /// §6.6 (tier-1.5 rung-1 MAJOR): a CONFIGURED hub whose areas file
    /// FAILED TO LOAD (empty vocab despite configuration) is NOT the §6.7
    /// exemption — an area-bearing fact is DROPPED and REPORTED; it must
    /// never land silently as whole-repo.
    #[test]
    fn areas_write_path_configured_but_file_unloaded_drops_and_reports() {
        let candidates = vec![CandidateEntity {
            id: "ent-hub".into(),
            name: "RepoHub".into(),
            entity_type: "concept".into(),
            summary_snippet: "hub".into(),
            facts: vec![],
        }];
        // Vocabulary empty BECAUSE the areas file did not load — but areas
        // ARE configured (areas_configured = true).
        let areas = AreasVocab::new();
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-hub".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![LlmFact {
                    op: "add".into(),
                    target_id: None,
                    body: Some("Fact whose hub file is briefly unreadable.".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec![],
                    area: Some("deploy".into()),
                }],
                edges: vec![],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(
            validated
                .iter()
                .all(|p| p.items.iter().all(|i| i.item_type != "fact_add")),
            "the area-bearing fact must NOT survive as whole-repo"
        );
        assert!(
            dropped.iter().any(|d| d.contains("areas file")),
            "the drop must be reported with the load-failure reason: {dropped:?}"
        );
    }

    /// M2 ruling (task6-review-fable MAJOR-2, §6.5): EACH endpoint's
    /// `new_name` is checked independently — a collision on the TARGET alone
    /// (source carries its own new_name) still drops the edge.
    #[test]
    fn areas_write_path_new_name_collision_checked_on_both_endpoints() {
        let candidates = vec![CandidateEntity {
            id: "ent-hub".into(),
            name: "RepoHub".into(),
            entity_type: "concept".into(),
            summary_snippet: "hub".into(),
            facts: vec![],
        }];
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let raw = LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: "ent-hub".into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![],
                edges: vec![LlmEdge {
                    source: serde_json::json!({ "new_name": "Foo" }),
                    target: serde_json::json!({ "new_name": "deploy" }),
                    edge_type: "related_to".into(),
                }],
                tasks: vec![],
            }],
        };
        let (validated, dropped, _) = validate_llm_output(
            &raw,
            SynthesisMode::Synthesize,
            &candidates,
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        // The collided edge was the proposal's only item, so the whole
        // proposal is skipped; assert through a flat scan either way.
        let edge_items: Vec<_> = validated
            .iter()
            .flat_map(|p| p.items.iter())
            .filter(|i| i.item_type == "edge_add")
            .collect();
        assert!(
            edge_items.is_empty(),
            "a target-only §6.5 collision must drop the edge: {edge_items:?}"
        );
        assert_eq!(
            dropped.len(),
            1,
            "the drop must carry a reason: {dropped:?}"
        );
        assert!(
            dropped[0].contains("deploy"),
            "the reason names the colliding new_name: {dropped:?}"
        );
    }

    /// m3 (task6-review-fable MINOR-3, §6.4 + §11.1): the areas clause must
    /// carry BOTH mandated sentences — membership only via the fact field
    /// (never an edge item) and the attach-through-what-it-concerns rule.
    #[test]
    fn areas_write_path_clause_carries_membership_and_attach_sentences() {
        let areas_by_hub: AreasVocab = [("ent-hub".to_string(), vec!["deploy".to_string()])]
            .into_iter()
            .collect();
        let prompt = build_system_prompt(
            SynthesisMode::Synthesize,
            &[],
            &BTreeMap::new(),
            &[],
            &areas_by_hub,
            None,
        );
        assert!(
            prompt.to_lowercase().contains("only through the fact"),
            "§6.4 membership-only-via-fact-field sentence missing:\n{prompt}"
        );
        assert!(
            prompt
                .to_lowercase()
                .contains("attaches through the thing it concerns"),
            "§11.1 attach sentence missing:\n{prompt}"
        );
    }

    /// Task 6 (spec §C, test-plan 7): the marked brain-guidance section
    /// appears EXACTLY once, AFTER the vocabulary/areas clauses, in
    /// Synthesize mode only.
    #[test]
    fn brain_guidance_section_appears_once_after_vocabulary_clauses() {
        let areas_by_hub: AreasVocab = [("ent-hub".to_string(), vec!["deploy".to_string()])]
            .into_iter()
            .collect();
        let prompt = build_system_prompt(
            SynthesisMode::Synthesize,
            &["depends_on", "owned_by"],
            &BTreeMap::new(),
            &["rule"],
            &areas_by_hub,
            Some("Answer like a curator."),
        );
        assert_eq!(
            prompt.matches("--- Brain guidance ---").count(),
            1,
            "section open marker must appear exactly once:\n{prompt}"
        );
        assert_eq!(
            prompt.matches("--- End brain guidance ---").count(),
            1,
            "section close marker must appear exactly once:\n{prompt}"
        );
        assert!(
            prompt.contains("Use ONLY the following edge_type values")
                && prompt.contains("exactly as written: rule")
                && prompt.contains("For ent-hub: areas = deploy."),
            "vocabulary and areas clauses must still be present:\n{prompt}"
        );
        let vocab_idx = prompt
            .find("Use ONLY the following edge_type values")
            .unwrap();
        let areas_idx = prompt.find("For ent-hub: areas = deploy.").unwrap();
        let open_idx = prompt.find("--- Brain guidance ---").unwrap();
        assert!(
            vocab_idx < open_idx && areas_idx < open_idx,
            "the guidance section must come after the vocabulary and areas clauses"
        );
        assert!(
            prompt.strip_suffix("--- End brain guidance ---").is_some(),
            "the section must be the last thing in the prompt:\n{prompt}"
        );
    }

    /// Q1: Summarize NEVER receives the section, even with guidance present.
    /// The loop includes a NON-EMPTY value so the emptiness gate is not what
    /// the test leans on; the byte-equality assert below pins the MODE gate —
    /// with guidance present the Summarize prompt is still exactly the
    /// pre-change bytes, so deleting the `Synthesize` arm in
    /// `build_system_prompt` fails this test.
    #[test]
    fn summarize_mode_never_receives_brain_guidance() {
        for guidance in [None, Some(""), Some("   "), Some("Answer like a curator.")] {
            let prompt = build_system_prompt(
                SynthesisMode::Summarize,
                &[],
                &BTreeMap::new(),
                &[],
                &BTreeMap::new(),
                guidance,
            );
            assert!(
                !prompt.contains("Brain guidance"),
                "Summarize must never carry the section (guidance {guidance:?}):\n{prompt}"
            );
        }
        // MODE gate, proven by byte equality with guidance PRESENT.
        assert_eq!(
            build_system_prompt(
                SynthesisMode::Summarize,
                &[],
                &BTreeMap::new(),
                &[],
                &BTreeMap::new(),
                Some("Answer like a curator."),
            ),
            format!("{}{}", GOLDEN_PRE_RULE_SUMMARIZE, rule_suffix()),
            "Summarize with non-empty guidance must be byte-identical to the pre-change prompt (mode gate)"
        );
    }

    /// test-plan 7: `{{...}}` passes through verbatim — no placeholder
    /// expansion, no formatting.
    #[test]
    fn brain_guidance_passes_through_verbatim_placeholders() {
        let guidance = "Watch for {{project}} traps; keep {{area}} untouched.";
        let prompt = build_system_prompt(
            SynthesisMode::Synthesize,
            &[],
            &BTreeMap::new(),
            &[],
            &BTreeMap::new(),
            Some(guidance),
        );
        assert!(
            prompt.contains(guidance),
            "guidance bytes must appear verbatim:\n{prompt}"
        );
    }

    /// test-plan 5: with None (or empty-after-trim) guidance the prompt is
    /// byte-identical to the pre-change function — pinned against Task 4's
    /// frozen golden + the two rule lines (never regenerated).
    #[test]
    fn brain_guidance_none_is_byte_identical_to_pre_change_prompt() {
        let args = (
            SynthesisMode::Synthesize,
            Vec::<&str>::new(),
            BTreeMap::<String, Vec<String>>::new(),
            Vec::<&str>::new(),
            BTreeMap::<String, Vec<String>>::new(),
        );
        for guidance in [None, Some(""), Some("   ")] {
            assert_eq!(
                build_system_prompt(args.0, &args.1, &args.2, &args.3, &args.4, guidance),
                format!("{}{}", GOLDEN_PRE_RULE_SYNTHESIZE, rule_suffix()),
                "no-guidance SYNTHESIZE prompt must be byte-identical (guidance {guidance:?})"
            );
            assert_eq!(
                build_system_prompt(
                    SynthesisMode::Summarize,
                    &args.1,
                    &args.2,
                    &args.3,
                    &args.4,
                    guidance
                ),
                format!("{}{}", GOLDEN_PRE_RULE_SUMMARIZE, rule_suffix()),
                "no-guidance SUMMARIZE prompt must be byte-identical (guidance {guidance:?})"
            );
        }
    }

    /// test-plan 7's last clause, driven through the REAL production path:
    /// `run_synthesis_areas_with_completer` resolves guidance from the brain
    /// config, so the run carries a canary that must appear EXACTLY ONCE in
    /// the captured system prompt (the marked section) and ZERO times in the
    /// user message, which carries the grounding corpus.
    #[test]
    fn brain_guidance_never_enters_the_grounding_corpus() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("config.json"),
            r#"{"ingest":{"librarian_guidance":{"default":"CORPUSCANARY guidance text"}}}"#,
        )
        .unwrap();
        let db_path = tmp.path().join("brain.db");
        let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
        let (doc_id, chunk_id) = seed_doc_and_chunk(
            &conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            "Alpha deploy notes for the runbook",
        );
        seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
        let areas = areas_vocab(&[("ent-alpha", &["deploy"])]);
        let json = serde_json::json!({ "proposals": [] }).to_string();
        let mock = MockCompleter::new(vec![json]);
        let chunks = vec![ChunkRow {
            id: chunk_id,
            entity_id: "tier_working::abc".into(),
            text: "Alpha deploy notes for the runbook".into(),
            symbol_name: None,
            start_line: 1,
            end_line: 3,
            tier: "user_doc".into(),
            path: "/vault/immutable-source-files/alpha-deploy.md".into(),
        }];

        run_synthesis_areas_with_completer(
            &mut conn,
            "/vault/immutable-source-files/alpha-deploy.md",
            &chunks,
            doc_id,
            SynthesisMode::Synthesize,
            false,
            None,
            &mock,
            "test-model",
            false,
            Some("ent-alpha"),
            None,
            &areas,
            true,
        )
        .unwrap();

        let canary = "CORPUSCANARY guidance text";
        let system = mock.last_system();
        let user = mock.last_user();
        assert_eq!(
            system.matches(canary).count(),
            1,
            "guidance may appear exactly once (inside the marked section):\n{system}"
        );
        assert!(
            !user.contains(canary),
            "the user message (grounding corpus) must never carry the guidance text:\n{user}"
        );
        assert!(
            user.contains("Alpha deploy notes for the runbook"),
            "the user message must carry the assembled chunk context:\n{user}"
        );
    }

    // ---- Task 9 fold T3-1b: m1 (Q3 prompt semantics) + M5 (spec tests ----
    // ---- 2 and 14) + m6 (out-of-vocab log line) --------------------------

    /// m1 (Q3, spec :143): a MALFORMED guidance entry must fall back to the
    /// built-in prompt for the affected document — never to `default` — with
    /// a loud `guidance_malformed` diagnostic, while the good keys beside
    /// the bad one are still kept in the parsed config (test-plan 10).
    /// Driven through the REAL production route: config.json beside
    /// brain.db → `ingest_policy_for_db` → `guidance_for` →
    /// `build_system_prompt`, byte-compared against the frozen pre-rule
    /// golden + the two rule lines (the no-guidance built-in prompt).
    #[test]
    fn malformed_guidance_prompt_equals_builtin_prompt() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("config.json"),
            r#"{"ingest":{"librarian_guidance":{"default":"BADGUIDANCE default","folders":{"good/":"BADGUIDANCE folder","bad/":7}}}}"#,
        )
        .unwrap();
        let db_path = tmp.path().join("brain.db");
        let conn = crate::db::connection::open_app_db(&db_path, None).unwrap();

        // Good keys beside the bad one are KEPT in the parsed config.
        let policy = crate::config::ingest_policy_for_db(conn.path());
        let g = policy
            .tiers
            .librarian_guidance
            .as_ref()
            .expect("salvageable guidance parts must be kept");
        assert_eq!(g.default.as_deref(), Some("BADGUIDANCE default"));
        assert_eq!(
            g.folders.get("good/").map(String::as_str),
            Some("BADGUIDANCE folder")
        );
        assert!(!g.folders.contains_key("bad/"));

        // The document under the malformed prefix gets NO guidance, with the
        // exact guidance_malformed code on the resolution diagnostic.
        let res = policy.guidance_for("/vault/immutable-source-files/bad/doc.md", None);
        assert!(
            res.guidance.is_none(),
            "Q3: built-in prompt applies, got {:?}",
            res.guidance
        );
        assert_eq!(res.diagnostics.len(), 1);
        assert_eq!(
            res.diagnostics[0].code,
            crate::config::GUIDANCE_MALFORMED_CODE
        );

        // The prompt for that document is byte-identical to the no-guidance
        // built-in prompt (guidance None ⇒ the pinned golden bytes).
        assert_eq!(
            build_system_prompt(
                SynthesisMode::Synthesize,
                &[],
                &BTreeMap::new(),
                &[],
                &BTreeMap::new(),
                res.guidance.as_deref(),
            ),
            format!("{}{}", GOLDEN_PRE_RULE_SYNTHESIZE, rule_suffix()),
            "a malformed guidance entry must yield the built-in prompt for that document"
        );
    }

    /// Spec test-plan 2 (Kind to row), end to end: a deposit whose bytes say
    /// `kind: trap` ingests through the REAL synthesis → auto-approve commit
    /// path to `okf_type = 'trap'`; `ct recall` (pinned through
    /// `recall_item`, the ONE builder recall renders with) and `ct wisdom
    /// brief` (pinned through `build_brief_at`) return `kind: trap`; an
    /// untyped deposit stays NULL with no kind on either surface.
    #[test]
    fn spec_test_2_kind_to_row_typed_deposit_ingests_to_okf_type() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir (issue #178): the run must not resolve the
        // live ~/.brain or an inherited config.
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let mut conn = open_in_memory().unwrap();

                // ── typed arm: kind: trap ──
                let deposit_path = "/vault/immutable-source-files/agents/alpha-trap.md";
                let deposit_bytes =
                    "---\nkind: trap\ntitle: Alpha trap\n---\nAlpha deploy notes for the runbook\n";
                let deposit_kind =
                    crate::librarian::deposit_kind_from_content(deposit_path, deposit_bytes);
                assert_eq!(deposit_kind.as_deref(), Some("trap"));

                let (doc_id, chunk_id) =
                    seed_doc_and_chunk(&conn, deposit_path, "Alpha deploy notes for the runbook");
                seed_entity_with_fact(&conn, "ent-alpha", "Alpha", "fact-a1");
                let json = serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-alpha" },
                        "reasoning": "Because",
                        "facts": [{
                            "op": "add",
                            "body": "Derived trap fact.",
                            "tags": [],
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string();
                let mock = MockCompleter::new(vec![json]);
                let chunks = vec![ChunkRow {
                    id: chunk_id,
                    entity_id: "tier_working::abc".into(),
                    text: "Alpha deploy notes for the runbook".into(),
                    symbol_name: None,
                    start_line: 1,
                    end_line: 3,
                    tier: "user_doc".into(),
                    path: deposit_path.into(),
                }];
                run_synthesis_areas_with_completer(
                    &mut conn,
                    deposit_path,
                    &chunks,
                    doc_id,
                    SynthesisMode::Synthesize,
                    true, // auto_approve — commit all the way to llm_wiki_entries
                    None,
                    &mock,
                    "test-model",
                    false,
                    None,
                    deposit_kind.as_deref(),
                    &BTreeMap::new(),
                    false,
                )
                .unwrap();

                // Row surface: okf_type = 'trap'.
                let (fact_id, okf): (String, Option<String>) = conn
                    .query_row(
                        "SELECT id, okf_type FROM llm_wiki_entries WHERE body = 'Derived trap fact.'",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert_eq!(
                    okf.as_deref(),
                    Some("trap"),
                    "kind: trap must bind okf_type"
                );

                // `ct recall` surface (recall_item is the shared builder).
                let title: String = conn
                    .query_row(
                        "SELECT title FROM llm_wiki_entries WHERE id = ?1",
                        [&fact_id],
                        |r| r.get(0),
                    )
                    .unwrap();
                let recalled =
                    crate::wisdom_match::recall_item(crate::wisdom_match::RecallItemInput {
                        id: &fact_id,
                        entity_id: Some("ent-alpha"),
                        title: Some(&title),
                        text: Some("Derived trap fact."),
                        source_ref: None,
                        confidence: Some("inferred"),
                        source_type: Some("librarian_inferred"),
                        okf_verified: None,
                        okf_type: okf.as_deref(),
                    });
                assert_eq!(
                    recalled.get("kind").and_then(|k| k.as_str()),
                    Some("trap"),
                    "ct recall must return kind: trap: {recalled}"
                );

                // `ct wisdom brief` surface.
                let scope = crate::config::hub_resolver::BriefScope {
                    repo_group: Some(vec!["ent-alpha".to_string()]),
                    org_group: None,
                    reason: None,
                    diagnostics: vec![],
                };
                let brief = crate::wisdom_brief::build_brief_at(
                    &conn,
                    &scope,
                    &crate::wisdom_brief::BriefOpts { max_chars: 2200 },
                    1_000_000,
                )
                .unwrap();
                assert!(
                    brief
                        .statements
                        .iter()
                        .any(|s| s.get("kind").and_then(|k| k.as_str()) == Some("trap")
                            && s.get("id").and_then(|i| i.as_str()) == Some(fact_id.as_str())),
                    "ct wisdom brief must carry kind: trap, got: {:?}",
                    brief.statements
                );

                // ── untyped arm: no kind key at all ──
                let untyped_path = "/vault/immutable-source-files/agents/beta-plain.md";
                let untyped_kind = crate::librarian::deposit_kind_from_content(
                    untyped_path,
                    "---\ntitle: Beta\n---\nBeta overview\n",
                );
                assert_eq!(untyped_kind, None);
                let (doc_id2, chunk_id2) = seed_doc_and_chunk(&conn, untyped_path, "Beta overview");
                seed_entity_with_fact(&conn, "ent-beta", "Beta", "fact-b1");
                let json2 = serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-beta" },
                        "reasoning": "Because",
                        "facts": [{
                            "op": "add",
                            "body": "Derived untyped fact.",
                            "tags": [],
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string();
                let mock2 = MockCompleter::new(vec![json2]);
                let chunks2 = vec![ChunkRow {
                    id: chunk_id2,
                    entity_id: "tier_working::def".into(),
                    text: "Beta overview".into(),
                    symbol_name: None,
                    start_line: 1,
                    end_line: 3,
                    tier: "user_doc".into(),
                    path: untyped_path.into(),
                }];
                run_synthesis_areas_with_completer(
                    &mut conn,
                    untyped_path,
                    &chunks2,
                    doc_id2,
                    SynthesisMode::Synthesize,
                    true,
                    None,
                    &mock2,
                    "test-model",
                    false,
                    None,
                    untyped_kind.as_deref(),
                    &BTreeMap::new(),
                    false,
                )
                .unwrap();
                let (uid, uokf): (String, Option<String>) = conn
                    .query_row(
                        "SELECT id, okf_type FROM llm_wiki_entries WHERE body = 'Derived untyped fact.'",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap();
                assert!(uokf.is_none(), "an untyped deposit must stay NULL");
                let untyped_recalled =
                    crate::wisdom_match::recall_item(crate::wisdom_match::RecallItemInput {
                        id: &uid,
                        entity_id: Some("ent-beta"),
                        title: None,
                        text: Some("Derived untyped fact."),
                        source_ref: None,
                        confidence: Some("inferred"),
                        source_type: Some("librarian_inferred"),
                        okf_verified: None,
                        okf_type: uokf.as_deref(),
                    });
                assert!(
                    untyped_recalled.get("kind").is_none(),
                    "an untyped deposit returns no kind: {untyped_recalled}"
                );
            },
        );
    }

    /// m-C (cycle 2): the PRODUCTION kind-derivation caller. Spec test 2
    /// derives the kind ITSELF and passes it into
    /// `run_synthesis_areas_with_completer`; production derives it INSIDE
    /// `generate_summary_inner` (librarian/mod.rs:346-348) from the REAL
    /// file bytes at `source_path` and threads it to the synthesis call at
    /// librarian/mod.rs:442. This test drives that caller directly:
    /// `generate_summary_with` with a mock completer over a REAL temp file
    /// under an `immutable-source-files/agents/` path (so the disk read AND
    /// `is_deposit_path` both hit) and the same T3-1b fixtures (seeded
    /// doc/chunk/entity, `"evidence": ["C1"]`, auto-approve commit).
    /// REGRESSION GUARANTEE: passing `None` at librarian/mod.rs:442 (kind
    /// lost between derivation and the synthesis call) leaves `okf_type`
    /// NULL and this test FAILS. The :459 arm (no completer) is the live
    /// provider path — not drivable without a provider — but both arms
    /// receive the SAME derived `deposit_kind` variable, so the derivation
    /// this test pins is the one production feeds to both.
    #[test]
    fn generate_summary_with_derives_kind_from_real_deposit_bytes() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Issue #178 guard: the run must not resolve the live ~/.brain or
        // an inherited config.
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                // The deposit as it exists ON DISK — production reads the
                // bytes itself (m5-lite single read); no kind is passed in.
                let vault_tmp = tempfile::TempDir::new().unwrap();
                let agents_dir = vault_tmp
                    .path()
                    .join("immutable-source-files")
                    .join("agents");
                std::fs::create_dir_all(&agents_dir).unwrap();
                let typed_path = agents_dir.join("gamma-call.md");
                std::fs::write(
                    &typed_path,
                    "---\nkind: trap\ntitle: Gamma\n---\nGamma deploy notes for the runbook\n",
                )
                .unwrap();
                let typed_path_str = typed_path.to_string_lossy().into_owned();
                assert_eq!(
                    crate::librarian::deposit_kind_from_content(
                        &typed_path_str,
                        &std::fs::read_to_string(&typed_path).unwrap(),
                    )
                    .as_deref(),
                    Some("trap"),
                    "fixture sanity: the on-disk bytes derive kind: trap"
                );

                let mut conn = open_in_memory().unwrap();
                // Production resolves (mode, auto_approve) from folder_rules
                // over the ancestors of the ABSOLUTE source path
                // (`get_folder_mode`; in-memory conns skip relativization).
                conn.execute(
                    "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve) \
                     VALUES (?1, 'synthesize', 1)",
                    params![agents_dir.to_string_lossy()],
                )
                .unwrap();

                let (doc_id, chunk_id) = seed_doc_and_chunk(
                    &conn,
                    &typed_path_str,
                    "Gamma deploy notes for the runbook",
                );
                let _ = (doc_id, chunk_id);
                seed_entity_with_fact(&conn, "ent-gamma", "Gamma", "fact-g1");
                let json = serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-gamma" },
                        "reasoning": "Because",
                        "facts": [{
                            "op": "add",
                            "body": "Caller-derived trap fact.",
                            "tags": [],
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string();
                let mock = MockCompleter::new(vec![json]);

                // THE production entry point — NOT run_synthesis_areas_….
                // The kind must be derived from the file bytes inside.
                crate::librarian::generate_summary_with(
                    &mut conn,
                    &typed_path_str,
                    "test-model",
                    false,
                    &mock,
                )
                .unwrap();

                let okf: Option<String> = conn
                    .query_row(
                        "SELECT okf_type FROM llm_wiki_entries WHERE body = 'Caller-derived trap fact.'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(
                    okf.as_deref(),
                    Some("trap"),
                    "the PRODUCTION kind derivation (generate_summary_inner) must \
                     bind okf_type from the real file bytes; got {okf:?} — a None \
                     passed at librarian/mod.rs:442 lands exactly here"
                );
            },
        );
    }

    /// W5: the date is the one the synthesized version gave; an edit made
    /// while the model runs does not move it.
    #[test]
    fn synthesis_source_date_ignores_an_edit_made_during_the_model_call() {
        const JAN5: i64 = 1_767_571_200_000;
        struct EditingCompleter {
            path: std::path::PathBuf,
            json: String,
        }
        impl LlmCompleter for EditingCompleter {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                std::fs::write(&self.path, "---\nstated_at: 2026-03-01\n---\nDelta notes\n")?;
                Ok(self.json.clone())
            }
        }
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let vault_tmp = tempfile::TempDir::new().unwrap();
                let note_path = vault_tmp.path().join("dated.md");
                std::fs::write(&note_path, "---\nstated_at: 2026-01-05\n---\nDelta notes\n")
                    .unwrap();
                let note = note_path.to_string_lossy().into_owned();
                let mut conn = open_in_memory().unwrap();
                conn.execute(
                    "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve) \
                     VALUES (?1, 'synthesize', 1)",
                    params![vault_tmp.path().to_string_lossy()],
                )
                .unwrap();
                seed_doc_and_chunk(&conn, &note, "Delta notes");
                seed_entity_with_fact(&conn, "ent-delta", "Delta", "fact-d1");
                let json = serde_json::json!({
                    "proposals": [{
                        "target": { "existing_id": "ent-delta" },
                        "reasoning": "Because",
                        "facts": [{ "op": "add", "body": "A dated new fact.", "tags": [],
                                    "evidence": ["C1"] }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string();
                let completer = EditingCompleter {
                    path: note_path.clone(),
                    json,
                };
                crate::librarian::generate_summary_with(
                    &mut conn,
                    &note,
                    "test-model",
                    false,
                    &completer,
                )
                .unwrap();
                let valid_from: Option<i64> = conn
                    .query_row(
                        "SELECT valid_from FROM llm_wiki_entries WHERE body = 'A dated new fact.'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(valid_from, Some(JAN5));
            },
        );
    }

    /// #346 W5 AC, through the production entry point: a `stated_at` file
    /// stores `valid_from` in ms on both the `fact_add` and the
    /// `fact_update` replacement; an undated file stores NULL.
    #[test]
    fn synthesis_stamps_the_source_date_as_valid_from() {
        const JAN5: i64 = 1_767_571_200_000;
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let run = |frontmatter: &str| -> Vec<Option<i64>> {
                    let vault_tmp = tempfile::TempDir::new().unwrap();
                    let note_path = vault_tmp.path().join("dated.md");
                    std::fs::write(&note_path, format!("{frontmatter}Delta notes\n")).unwrap();
                    let note = note_path.to_string_lossy().into_owned();
                    let mut conn = open_in_memory().unwrap();
                    conn.execute(
                        "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve) \
                         VALUES (?1, 'synthesize', 1)",
                        params![vault_tmp.path().to_string_lossy()],
                    )
                    .unwrap();
                    seed_doc_and_chunk(&conn, &note, "Delta notes");
                    seed_entity_with_fact(&conn, "ent-delta", "Delta", "fact-d1");
                    // Agent tier and a near-verbatim pair, so the W4 judge
                    // retires it and the update stays a `fact_update`.
                    conn.execute(
                        "UPDATE llm_wiki_entries SET source_type = 'librarian_inferred', \
                         body = 'The delta release ships every Friday' \
                         WHERE id = 'fact-d1'",
                        [],
                    )
                    .unwrap();
                    let json = serde_json::json!({
                        "proposals": [{
                            "target": { "existing_id": "ent-delta" },
                            "reasoning": "Because",
                            "facts": [
                                { "op": "add", "body": "A dated new fact.", "tags": [],
                                  "evidence": ["C1"] },
                                { "op": "update", "target_id": "fact-d1",
                                  "body": "The delta release ships every Monday", "tags": [],
                                  "evidence": ["C1"] }
                            ],
                            "edges": [],
                            "tasks": []
                        }]
                    })
                    .to_string();
                    let mock = MockCompleter::new(vec![json]);
                    crate::librarian::generate_summary_with(
                        &mut conn,
                        &note,
                        "test-model",
                        false,
                        &mock,
                    )
                    .unwrap();
                    ["A dated new fact.", "The delta release ships every Monday"]
                        .iter()
                        .map(|body| {
                            conn.query_row(
                                "SELECT valid_from FROM llm_wiki_entries WHERE body = ?1",
                                [body],
                                |r| r.get(0),
                            )
                            .unwrap()
                        })
                        .collect()
                };
                assert_eq!(
                    run("---\nstated_at: 2026-01-05\n---\n"),
                    vec![Some(JAN5), Some(JAN5)]
                );
                let undated = run("");
                assert_eq!(undated[0], None, "undated fact_add stores NULL");
                assert!(
                    undated[1].is_some_and(|v| v > JAN5),
                    "an undated replacement takes the engine's supersede time"
                );
            },
        );
    }

    /// Spec test-plan 14 (Cross-machine kind parity): the SAME `kind: rule`
    /// deposit ingested through two INDEPENDENT ingest passes on two separate
    /// on-disk brains (two machines; NOT a network mock) produces the SAME
    /// `okf_type`. Parity rests on the kind slug derived from the deposit
    /// bytes, never on fact identity (fact IDs are random).
    #[test]
    fn spec_test_14_cross_machine_kind_parity() {
        // The deposit bytes both "machines" read — identical, as sync delivers.
        let deposit_path = "/vault/immutable-source-files/agents/parity-rule.md";
        let deposit_bytes =
            "---\nkind: rule\ntitle: Parity\n---\nParity deposit body for both machines\n";
        let run_machine = |brain: &std::path::Path| {
            let db_path = brain.join("brain.db");
            let mut conn = crate::db::connection::open_app_db(&db_path, None).unwrap();
            let deposit_kind =
                crate::librarian::deposit_kind_from_content(deposit_path, deposit_bytes);
            assert_eq!(deposit_kind.as_deref(), Some("rule"));
            let (doc_id, chunk_id) =
                seed_doc_and_chunk(&conn, deposit_path, "Parity deposit body for both machines");
            seed_entity_with_fact(&conn, "ent-parity", "Parity", "fact-seed");
            let json = serde_json::json!({
                "proposals": [{
                    "target": { "existing_id": "ent-parity" },
                    "reasoning": "Because",
                    "facts": [{
                        "op": "add",
                        "body": "Parity derived fact.",
                        "tags": [],
                        "evidence": ["C1"]
                    }],
                    "edges": [],
                    "tasks": []
                }]
            })
            .to_string();
            let mock = MockCompleter::new(vec![json]);
            let chunks = vec![ChunkRow {
                id: chunk_id,
                entity_id: "tier_working::parity".into(),
                text: "Parity deposit body for both machines".into(),
                symbol_name: None,
                start_line: 1,
                end_line: 3,
                tier: "user_doc".into(),
                path: deposit_path.into(),
            }];
            run_synthesis_areas_with_completer(
                &mut conn,
                deposit_path,
                &chunks,
                doc_id,
                SynthesisMode::Synthesize,
                true, // commit on this machine
                None,
                &mock,
                "test-model",
                false,
                None,
                deposit_kind.as_deref(),
                &BTreeMap::new(),
                false,
            )
            .unwrap();
            // (id, okf_type) of THIS machine's committed fact.
            conn.query_row(
                "SELECT id, okf_type FROM llm_wiki_entries WHERE body = 'Parity derived fact.'",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
            )
            .unwrap()
        };
        let machine_a = tempfile::TempDir::new().unwrap();
        let machine_b = tempfile::TempDir::new().unwrap();
        // Issue #178 guard: synthesis' auto-approve resolves brain paths for
        // the embed profile; scope them AWAY from the live ~/.brain (the
        // parity run must never touch the real config/db).
        let dir_a = machine_a.path().to_string_lossy().into_owned();
        let _dir_b = machine_b.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(dir_a.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let (id_a, okf_a) = run_machine(machine_a.path());
                let (id_b, okf_b) = run_machine(machine_b.path());
                assert_eq!(
                    okf_a.as_deref(),
                    Some("rule"),
                    "machine A must stamp okf_type = 'rule'"
                );
                assert_eq!(
                    okf_b.as_deref(),
                    Some("rule"),
                    "machine B must stamp okf_type = 'rule'"
                );
                assert_eq!(okf_a, okf_b, "cross-machine kind parity: same okf_type");
                assert_ne!(
                    id_a, id_b,
                    "fact IDs are random — parity must not rest on identity"
                );
            },
        );
    }

    /// m6 (spec :56, test-plan 4 "one log line"): the out-of-vocab `kind:`
    /// path emits EXACTLY ONE `[librarian]` stderr line naming the
    /// offending value — asserted here, no longer by inspection.
    ///
    /// The stderr surface is observed through the Task 9 child-re-exec
    /// harness (pipeline/mod.rs precedent): libtest intercepts `eprintln!`
    /// into a thread-local buffer in-process, so a dup2/pipe capture sees
    /// nothing. Re-execing this same test binary with `--exact <filter>
    /// --nocapture` gives a harness-free child whose fd 2 is a real pipe the
    /// parent asserts on. Requires in-crate access to `deposit_kind_from_content`
    /// (`pub(crate)`), so this lives here rather than in `tests/`.
    #[test]
    fn deposit_kind_out_of_vocab_emits_exactly_one_named_log_line() {
        // ── child arm: run the parser call, stderr = real fd 2 ──
        let mod_path = module_path!();
        let crate_prefix = concat!(env!("CARGO_CRATE_NAME"), "::");
        let mod_no_crate = mod_path.strip_prefix(crate_prefix).unwrap_or(mod_path);
        let filter =
            format!("{mod_no_crate}::deposit_kind_out_of_vocab_emits_exactly_one_named_log_line");
        if std::env::var(T3_1B_M6_CHILD_ENV).as_deref() == Ok("1") {
            let got = crate::librarian::deposit_kind_from_content(
                "immutable-source-files/agents/agent-a/note.md",
                "---\nkind: book\n---\nbody\n",
            );
            assert!(got.is_none(), "an out-of-vocab kind must not type the fact");
            return;
        }

        // ── parent arm: re-exec self, capture the child's stderr ──
        let exe = std::env::current_exe().expect("current_exe");
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                filter.as_str(),
                "--nocapture",
                "--test-threads=1",
            ])
            .env(T3_1B_M6_CHILD_ENV, "1")
            .env_remove("RUST_TEST_WORKERS")
            .output()
            .expect("re-exec test binary");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let needle = "deposit kind 'book' not in KIND_VOCAB";
        assert!(
            out.status.success(),
            "child arm must pass, stderr: {stderr} stdout: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(
            stderr.matches(needle).count(),
            1,
            "exactly ONE out-of-vocab log line expected (name + offending value), got: {stderr:?}"
        );
        assert!(
            stderr.contains("[librarian] deposit kind 'book' not in KIND_VOCAB"),
            "the log line must carry the [librarian] name and the offending value: {stderr:?}"
        );
        assert!(
            stderr.contains("immutable-source-files/agents/agent-a/note.md"),
            "the log line must carry the deposit path: {stderr:?}"
        );
    }

    /// Child-only env latch for the m6 re-exec harness.
    const T3_1B_M6_CHILD_ENV: &str = "T3_1B_M6_OOV_CHILD";

    /// Fold T3-1d m4 (extended by dm4, Fable delta c2): two guidance
    /// resolutions carrying the SAME diagnostic over a malformed config
    /// (two "documents") must produce ONE diagnostic line, not two — and a
    /// LATER DIFFERENT diagnostic must still print in the same process (the
    /// pre-dm4 unkeyed `AtomicBool` latch suppressed every later code for
    /// process life). Same child-re-exec stderr harness as the m6 test
    /// above (libtest intercepts `eprintln!` in-process, so the child arm
    /// runs with a real fd 2 under `--nocapture`).
    #[test]
    fn guidance_load_diagnostics_print_exactly_once() {
        // ── child arm: three resolution passes, stderr = real fd 2 ──
        let mod_path = module_path!();
        let crate_prefix = concat!(env!("CARGO_CRATE_NAME"), "::");
        let mod_no_crate = mod_path.strip_prefix(crate_prefix).unwrap_or(mod_path);
        let filter = format!("{mod_no_crate}::guidance_load_diagnostics_print_exactly_once");
        if std::env::var(T3_1D_M4_CHILD_ENV).as_deref() == Ok("1") {
            let tie = vec![crate::config::GuidanceDiagnostic {
                code: "guidance_tie".to_string(),
                message: "two folders tie for this document".to_string(),
            }];
            let malformed = vec![crate::config::GuidanceDiagnostic {
                code: "guidance_malformed".to_string(),
                message: "folders entry \"bad\" dropped".to_string(),
            }];
            emit_guidance_load_diagnostics_once("/vault/doc-a.md", &tie);
            emit_guidance_load_diagnostics_once("/vault/doc-b.md", &tie);
            emit_guidance_load_diagnostics_once("/vault/doc-c.md", &malformed);
            return;
        }

        // ── parent arm: re-exec self, capture the child's stderr ──
        let exe = std::env::current_exe().expect("current_exe");
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                filter.as_str(),
                "--nocapture",
                "--test-threads=1",
            ])
            .env(T3_1D_M4_CHILD_ENV, "1")
            .env_remove("RUST_TEST_WORKERS")
            .output()
            .expect("re-exec test binary");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let needle = "[librarian] guidance resolution for";
        assert!(
            out.status.success(),
            "child arm must pass, stderr: {stderr} stdout: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        // Same diagnostic twice = ONE line; the different code = a SECOND
        // line (dm4: the keyed latch must not suppress it).
        assert_eq!(
            stderr.matches(needle).count(),
            2,
            "expected exactly TWO guidance diagnostic lines (one per distinct diagnostic), got: {stderr:?}"
        );
        // The once-latch keeps the FIRST document's line; the second pass
        // of the SAME diagnostic (a different source_path) must not append
        // its own.
        assert!(
            stderr.contains("/vault/doc-a.md"),
            "the surviving tie line is the first document's: {stderr:?}"
        );
        assert!(
            !stderr.contains("/vault/doc-b.md"),
            "the second resolution of the SAME diagnostic must not print its own line: {stderr:?}"
        );
        // dm4: the later DIFFERENT diagnostic still prints.
        assert!(
            stderr.contains("/vault/doc-c.md") && stderr.contains("guidance_malformed"),
            "a later DIFFERENT diagnostic must print in the same process: {stderr:?}"
        );
    }

    /// Child-only env latch for the m4 re-exec harness.
    const T3_1D_M4_CHILD_ENV: &str = "T3_1D_M4_PRINT_ONCE_CHILD";

    /// §6.3(c): a proposal whose target names a CONFIGURED hub id (or carries
    /// area) yet is not in the candidate set is REPORTED (still uncommitted);
    /// a plain unknown target is reported too — the #396-era legacy silent
    /// drop was superseded by D7 (spec 2026-12-08-synthesis-ledger-honesty,
    /// §3 ruling 2A: silent drops become reported drops first), which pushes
    /// the `unknown existing_id … not a candidate entity` reason.
    #[test]
    fn areas_write_path_candidate_gate_drop_is_reported() {
        let areas = areas_vocab(&[("ent-hub", &["deploy"])]);
        let mk_prop = |existing_id: &str, area: Option<&str>| LlmSynthesisOutput {
            proposals: vec![LlmProposal {
                target: LlmTarget::Existing {
                    existing_id: existing_id.into(),
                },
                reasoning: "Because".into(),
                summary_update: None,
                facts: vec![LlmFact {
                    op: "add".into(),
                    target_id: None,
                    body: Some("A fact.".into()),
                    tags: vec![],
                    confidence: None,
                    evidence: vec![],
                    area: area.map(|s| s.into()),
                }],
                edges: vec![],
                tasks: vec![],
            }],
        };
        // Hub id ranked out of the candidate set: MUST be reported.
        let (validated, dropped, _) = validate_llm_output(
            &mk_prop("ent-hub", None),
            SynthesisMode::Synthesize,
            &[],
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(validated.is_empty());
        assert!(
            !dropped.is_empty(),
            "candidate-gate drop of a hub target must be reported"
        );
        assert!(
            dropped[0].contains("ent-hub"),
            "report names the target: {dropped:?}"
        );
        // Plain unknown target, no area, not configured: D7 reports the
        // drop (supersedes the #396-era legacy silent behavior).
        let (validated, dropped, _) = validate_llm_output(
            &mk_prop("ent-nowhere", None),
            SynthesisMode::Synthesize,
            &[],
            &[],
            "test",
            10,
            &areas,
            true,
        )
        .unwrap();
        assert!(validated.is_empty());
        assert!(
            dropped
                .iter()
                .any(|d| d.contains("unknown existing_id ent-nowhere: not a candidate entity")),
            "the D7 reason replaces the legacy silent drop: {dropped:?}"
        );
    }

    /// §6.8.4 negatives: a live NON-configured hub id resolves Unresolved and
    /// degrades to `absent` (no force-include); hand-written `hub:`
    /// frontmatter parses; the §11.2 no-owner bucket is counted.
    #[test]
    fn areas_write_path_unresolved_hub_degrades_absent() {
        // Gauntlet fix 6: take the librarian ENV_LOCK around the whole
        // snapshot→mutate→assert window — this test ticks the process-global
        // §11.2 counters that other tests snapshot, so it must not interleave
        // with a sibling's counter window.
        let _env_lock = crate::librarian::tests::ENV_LOCK.lock().unwrap();
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-stray', 'Stray', 'concept', 's', 100, 100)",
            [],
        )
        .unwrap();
        let cfg = crate::config::WisdomConfig {
            areas_paths: vec![(
                "ent-hub".to_string(),
                std::path::PathBuf::from("/tmp/nowhere/.ct-areas.yaml"),
            )],
            org_entity_id: None,
        };
        assert!(
            matches!(
                crate::config::hub_resolver::resolve_hub_id(&conn, &cfg, "ent-stray"),
                crate::config::hub_resolver::DepositHub::Unresolved(_)
            ),
            "a live non-configured entity must resolve Unresolved"
        );
        // Hand-written hub: frontmatter (§6.8.4) parses to the raw key.
        assert_eq!(
            crate::librarian::deposit_hub_from_content("---\nhub: ent-stray\n---\nbody\n"),
            Some("ent-stray".to_string())
        );
        assert_eq!(
            crate::librarian::deposit_hub_from_content("---\ntitle: t\n---\nbody\n"),
            None
        );
        // And the unresolved bucket ticked.
        let before = crate::librarian::deposit_hub_unresolved_count();
        crate::librarian::note_deposit_hub_unresolved("test-unresolved-deposit.md");
        assert_eq!(
            crate::librarian::deposit_hub_unresolved_count(),
            before + 1,
            "§11.2 no-owner bucket must increment"
        );
    }

    // =====================================================================
    // Task 8 (Lane 2): leave-out extraction benchmark harness — AUTHORING
    // phase. The live run is controller-executed; without CT_LIVE_LLM=1 the
    // harness skips, never fails. Spec: "Benchmark gate" +
    // specs/2026-11-28-deposit-kind-guidance (test plan rows 12, 13).
    // =====================================================================
    mod leave_out_extraction {
        // Named imports: items of the tests module (private, subtree-visible)
        // come from `super`; synthesis-module items from `super::super`;
        // import bindings from other modules are named explicitly because
        // glob imports do not chain through non-pub `use` bindings.
        use super::super::{
            assemble_synthesis_context, build_llm_completer, run_synthesis_with_completer,
            truncate_context, AssembledContext, LlmCompleter, SynthesisMode, CONTEXT_BYTE_LIMIT,
            GUIDANCE_SECTION_OPEN,
        };
        use super::{open_in_memory, rule_suffix, seed_doc_and_chunk, watermark_of, RULE_LINE};
        use crate::librarian::{is_doc_clean, ChunkRow};
        use anyhow::Result;
        use rusqlite::Connection;
        use serde::{Deserialize, Serialize};
        use sha2::{Digest, Sha256};
        use std::collections::HashMap;
        use std::fs;
        use std::path::{Path, PathBuf};
        use std::sync::Mutex;

        /// Pinned gate model (owner-approved 2026-11-28, msg 1576316866601681107):
        /// recorded here for the spec Errata. The live run goes through the
        /// external ZAI generation profile under this id — NEVER a local model.
        const PINNED_GATE_MODEL: &str = "zai-org/GLM-5.3-Flash";
        const GATE_ENV: &str = "CT_LIVE_LLM";
        /// FOLD-A item 4: arm prompt-version pins (see `Arm::prompt_version`).
        const ARM_A_PROMPT_VERSION: &str = "arm-a-pre-rule-golden-v1";
        const ARM_B_PROMPT_VERSION: &str = "arm-b-new-rules-v1";
        const ARM_C_PROMPT_VERSION: &str = "arm-c-new-rules-guidance-v1";
        /// FOLD-A item 4: journal location env vars.
        const JOURNAL_ENV: &str = "CT_GATE_JOURNAL";
        const RESUME_ENV: &str = "CT_GATE_RESUME";
        /// Arm (c)'s one fixed guidance string, committed with the fixtures
        /// (spec §C example default).
        const ARM_C_GUIDANCE: &str = "The code and the specs are the record.";
        /// Keep-recall floor (Q7).
        const KEEP_FLOOR: usize = 38;

        /// Scratch brain for every brain-path resolution in this harness
        /// (issue-#178 tripwire, live-run log 2026-11-29): the auto-approve
        /// path reaches `resolve_brain_paths()`, which previously resolved
        /// the LIVE `~/.brain/config.json` and tripped the guard. The
        /// scratch tempdir carries a `config.json` (same shape the
        /// ingest-policy and embed-profile readers expect); `temp_env::with_vars`
        /// scopes `CURATED_BRAIN_DIR` to `f` and restores it afterwards.
        /// The guard stays armed: `CT_ALLOW_LIVE_BRAIN` is never set here.
        fn with_scratch_brain<T>(f: impl FnOnce() -> T) -> T {
            let brain = tempfile::TempDir::new().unwrap();
            let brain_str = brain.path().to_string_lossy().into_owned();
            temp_env::with_vars(
                [
                    ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                    ("CURATED_BRAIN_CONFIG", None::<&str>),
                    ("CURATED_BRAIN_DB", None::<&str>),
                ],
                || {
                    // Route through write_scratch_config so the scratch
                    // config carries the controller-injected gate profile
                    // (CT_GATE_GENERATION_JSON); the helper is what the
                    // live path must actually use.
                    //
                    // The call must run INSIDE the lock —
                    // write_scratch_config READS CT_GATE_GENERATION_JSON, and
                    // reading it before `temp_env::with_vars` acquired the
                    // lock raced a parallel test that sets that same variable
                    // to invalid JSON under the lock (observed once as a
                    // flaky parallel-libtest failure, PR #418 run 7;
                    // reproducibly re-triggered on demand by
                    // `scratch_brain_env_read_is_lock_scoped`, issue #425;
                    // evidence: reverting only the fix hunk fails this
                    // test in 0.24s with the predicted panic (receipt
                    // t15-prefix-evidence.out, 2026-12-02).
                    // The value is process-global, so leaving it out of
                    // the `with_vars` list preserves controller injection:
                    // an unlisted var passes through to the closure
                    // unchanged.
                    // Lock note: temp_env serializes on the temp-env
                    // crate's parking_lot ReentrantMutex, which is
                    // poison-free — a panicking test releases the lock
                    // cleanly, so sibling with_vars callers are never
                    // wedged by a panic here.
                    write_scratch_config(brain.path());
                    // Routing proof: inside `f`, resolution must land on the
                    // scratch config — never the live one.
                    let paths = crate::retrieval::resolve_brain_paths();
                    assert_eq!(
                        paths.config_path,
                        brain.path().join("config.json"),
                        "harness must resolve the scratch brain config via CURATED_BRAIN_DIR"
                    );
                    f()
                },
            )
        }

        /// Micro-fold 5: the harness must never read the live brain config;
        /// the CONTROLLER injects the external gate generation profile at
        /// launch time via `CT_GATE_GENERATION_JSON` (a `GenerationConfig`
        /// JSON object). Env unset → base JSON only, unchanged.
        fn write_scratch_config(brain: &std::path::Path) {
            let mut config: serde_json::Value = serde_json::from_str(
                r#"{"vault_path":"/v","privacy":{"mode":"connected","chosen":true}}"#,
            )
            .expect("base scratch config parses");
            if let Ok(s) = std::env::var("CT_GATE_GENERATION_JSON") {
                let generation: serde_json::Value = serde_json::from_str(&s).unwrap_or_else(|e| {
                    panic!(
                        "CT_GATE_GENERATION_JSON is not valid JSON for the scratch \
                             gate brain config: {e}; set CT_GATE_GENERATION_JSON to the \
                             external ZAI profile JSON (GenerationConfig shape)"
                    )
                });
                config["generation"] = generation;
            }
            std::fs::write(
                brain.join("config.json"),
                serde_json::to_string(&config).expect("serialize scratch config"),
            )
            .expect("write scratch brain config.json");
        }

        #[test]
        fn env_set_writes_external_generation_profile() {
            let brain = tempfile::TempDir::new().unwrap();
            temp_env::with_vars(
                [(
                    "CT_GATE_GENERATION_JSON",
                    Some(
                        r#"{"provider":"external","model_name":"gate-m","external_url":"http://unit.test/v1","api_key":"FAKE-KEY-NOT-REAL"}"#,
                    ),
                )],
                || {
                    write_scratch_config(brain.path());
                    let config: serde_json::Value = serde_json::from_str(
                        &std::fs::read_to_string(brain.path().join("config.json"))
                            .expect("read scratch config"),
                    )
                    .expect("scratch config parses");
                    assert_eq!(
                        config["generation"]["provider"], "external",
                        "env-set scratch config must carry the external provider"
                    );
                    let key = config["generation"]["api_key"]
                        .as_str()
                        .expect("api_key present");
                    assert!(!key.is_empty(), "api_key must be non-empty");
                },
            );
        }

        #[test]
        fn env_unset_writes_no_generation_key() {
            let brain = tempfile::TempDir::new().unwrap();
            temp_env::with_vars([("CT_GATE_GENERATION_JSON", None::<&str>)], || {
                write_scratch_config(brain.path());
                let config: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(brain.path().join("config.json"))
                        .expect("read scratch config"),
                )
                .expect("scratch config parses");
                assert!(
                    config.get("generation").is_none(),
                    "env unset: scratch config must have NO generation key"
                );
            });
        }

        #[test]
        #[should_panic(expected = "CT_GATE_GENERATION_JSON")]
        fn invalid_env_json_panics_naming_env_var() {
            let brain = tempfile::TempDir::new().unwrap();
            temp_env::with_vars([("CT_GATE_GENERATION_JSON", Some("{not json"))], || {
                write_scratch_config(brain.path());
            });
        }

        /// #425 regression stress: the scratch-brain harness must read
        /// `CT_GATE_GENERATION_JSON` UNDER the `temp_env` lock. Pre-fix,
        /// `with_scratch_brain` called `write_scratch_config` before taking
        /// the lock, so a parallel test holding invalid JSON under the lock
        /// (`invalid_env_json_panics_naming_env_var`) could be observed by the
        /// outside-lock read — observed once as a flaky
        /// `factadd_item_type_scores_through_the_real_write_path` failure
        /// under parallel libtest (issue #425, PR #418 run 7 battery).
        /// Post-fix the read is lock-scoped: a concurrent setter can never
        /// be observed, so this test passes reliably. The writer's 200µs
        /// hold widens the pre-fix race window; post-fix the hold is
        /// irrelevant because the reader's read happens under the same
        /// lock the writer holds.
        ///
        /// Deliberate pressure, accepted: for its few seconds of runtime
        /// the writer grabs the process-wide `temp_env` lock every ~200µs
        /// and streams continuous `setenv` traffic, adding contention for
        /// parallel `with_vars` users (harmless per T3 aggregate review;
        /// revisit only if the suite becomes timing-sensitive).
        #[test]
        fn scratch_brain_env_read_is_lock_scoped() {
            use std::sync::atomic::{AtomicBool, Ordering};
            use std::sync::Arc;
            use std::time::Duration;
            let stop = Arc::new(AtomicBool::new(false));
            let stop_writer = Arc::clone(&stop);
            let writer = std::thread::spawn(move || {
                while !stop_writer.load(Ordering::Relaxed) {
                    // Yield OUTSIDE the lock so the writer cannot barge
                    // straight back in and starve the reader (unfair-mutex
                    // liveness fix).
                    std::thread::yield_now();
                    temp_env::with_vars([("CT_GATE_GENERATION_JSON", Some("{not json"))], || {
                        // Hold the poisoned value under the lock briefly
                        // so an outside-lock read collides with it.
                        std::thread::sleep(Duration::from_micros(200));
                    });
                }
            });
            // Fold: stop/join used to live on the success path
            // only. If `with_scratch_brain` panics below (i.e. the bug
            // this stress test guards against regresses), the writer
            // would keep looping and re-setting the poisoned value
            // under the lock for the rest of the libtest process,
            // failing sibling tests with confusing symptoms. The guard
            // makes stop+join panic-safe on every exit path.
            struct WriterStopGuard {
                stop: Arc<AtomicBool>,
                writer: Option<std::thread::JoinHandle<()>>,
            }
            impl Drop for WriterStopGuard {
                fn drop(&mut self) {
                    self.stop.store(true, Ordering::Relaxed);
                    // The writer closure cannot panic (yield, env set,
                    // sleep only), so join always completes once stop is
                    // set; its result carries nothing we can act on.
                    if let Some(handle) = self.writer.take() {
                        let _ = handle.join();
                    }
                }
            }
            let _guard = WriterStopGuard {
                stop,
                writer: Some(writer),
            };
            for _ in 0..200 {
                // Pre-fix: panics "CT_GATE_GENERATION_JSON is not valid JSON"
                // whenever the read collides with the writer's lock hold.
                with_scratch_brain(|| {});
            }
            // Success path: dropping the guard stops and joins the writer.
        }

        #[derive(serde::Deserialize)]
        struct Sidecar {
            #[serde(default)]
            class: String,
            key_phrases: Vec<String>,
        }

        #[derive(Debug)]
        struct Fixture {
            name: String,
            path: String,
            body: String,
            key_phrases: Vec<String>,
        }

        #[derive(Debug, Default)]
        struct ArmStats {
            label: &'static str,
            keep_hits_runs: Vec<usize>,
            leave_hits_runs: Vec<usize>,
            keep_total: usize,
            leave_total: usize,
        }

        /// What `run_gate_if_enabled` produced. `skipped` distinguishes the
        /// no-gate-env no-op (which must never fail) from an actual run.
        /// FOLD-B item 4: `verdicts` is the pure adjudication of the three
        /// pass criteria; `None` on a skipped run.
        #[derive(Debug)]
        struct GateReport {
            skipped: bool,
            arms: Vec<ArmStats>,
            verdicts: Option<GateVerdicts>,
        }

        /// FOLD-B item 4: verdict for one pass criterion. `decided=false`
        /// means the criterion was noise (never met nor failed).
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        struct CriterionVerdict {
            decided: bool,
            passed: bool,
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        struct GateVerdicts {
            c1_keep_floor: CriterionVerdict,
            c2_loss_le_1: CriterionVerdict,
            c3_leave_ratio: CriterionVerdict,
        }

        /// FOLD-B item 4: journal arm labels are the exact `Arm::label()`
        /// strings; map back to the static constants (panics on drift).
        fn static_arm_label(label: &str) -> &'static str {
            for arm in [Arm::PreRule, Arm::NewRules, Arm::NewRulesGuidance] {
                if arm.label() == label {
                    return arm.label();
                }
            }
            panic!("journal carries an unknown arm label: {label}");
        }

        /// Criterion 3, ONE shared predicate (fold T3-1d M1): arm (b)
        /// restatements <= 60% of arm (a)'s count (owner Q6 ruling
        /// 2026-11-30), decided only when arm (a) restates >= 20. Used by
        /// BOTH `adjudicate` and `run3_needed` so the scheduler can never
        /// disagree with the verdict about which side of the bar a run is
        /// on.
        fn c3_pass(a_leave: usize, b_leave: usize) -> bool {
            a_leave >= 20 && b_leave * 5 <= a_leave * 3
        }

        /// FOLD-B item 4: PURE adjudication of the three criteria from the
        /// arm stats (medians via `median_of_runs`). Mirrors the live
        /// assertions exactly: (1) arm (b) keep-recall median >= 38/40;
        /// (2) arm (b) loses <= 1 keep fixture vs arm (a); (3) arm (b)
        /// restatements <= 60% of arm (a), decided only when arm (a)
        /// restates >= 20/40.
        fn adjudicate(arms: &[ArmStats]) -> GateVerdicts {
            assert!(arms.len() >= 2, "criteria need arms (a) and (b)");
            let a = &arms[0];
            let b = &arms[1];
            let b_keep = median_of_runs(&b.keep_hits_runs);
            let a_keep = median_of_runs(&a.keep_hits_runs);
            let a_leave = median_of_runs(&a.leave_hits_runs);
            let b_leave = median_of_runs(&b.leave_hits_runs);
            GateVerdicts {
                c1_keep_floor: CriterionVerdict {
                    decided: true,
                    passed: b_keep >= KEEP_FLOOR,
                },
                c2_loss_le_1: CriterionVerdict {
                    decided: true,
                    passed: a_keep.saturating_sub(b_keep) <= 1,
                },
                c3_leave_ratio: CriterionVerdict {
                    decided: a_leave >= 20,
                    // Owner Q6 ruling 2026-11-30 (msg 1577015226841305190):
                    // criterion 3 amended to <= 60% of arm (a)'s count (>=
                    // 40% restatement reduction). Run 6 measured 18/33 =
                    // 54.5% — a 45.5% cut with zero keep-recall loss; the
                    // 50% bar was an uncalibrated pre-run estimate and 18 vs
                    // 16.5 sits inside single-sigma binomial noise at N=40.
                    // Fold T3-1d M1: the predicate is shared with
                    // `run3_needed` via `c3_pass`.
                    passed: c3_pass(a_leave, b_leave),
                },
            }
        }

        /// FOLD-B item 4 (G): the report (and the live verdicts) are a PURE
        /// function of the journal contents. Err when any unit is still
        /// `error` — the gate never asserts criteria over partial data
        /// ("journal incomplete: N error units").
        fn report_from_journal(lines: &[JournalLine]) -> std::result::Result<GateReport, String> {
            let errors = lines.iter().filter(|l| l.result == "error").count();
            if errors > 0 {
                return Err(format!("journal incomplete: {errors} error units"));
            }
            // Per-run tally: ("hit" on keep → keep_hits, "hit" on leave →
            // leave_hits, anything else on keep → keep_misses, anything else
            // on leave → leave_misses).
            type RunTally = HashMap<usize, (usize, usize, usize, usize)>;
            let mut per_arm: HashMap<String, RunTally> = HashMap::new();
            for l in lines {
                let slot = per_arm
                    .entry(l.arm.clone())
                    .or_default()
                    .entry(l.run)
                    .or_insert((0, 0, 0, 0));
                let is_keep = l.fixture.starts_with("keep");
                match (l.result.as_str(), is_keep) {
                    ("hit", true) => slot.0 += 1,
                    ("hit", false) => slot.1 += 1,
                    (_, true) => slot.2 += 1,
                    (_, false) => slot.3 += 1,
                }
            }
            let mut labels: Vec<_> = per_arm.keys().cloned().collect();
            labels.sort();
            let mut arms = Vec::new();
            for label in &labels {
                let runs = &per_arm[label];
                let mut run_nums: Vec<_> = runs.keys().copied().collect();
                run_nums.sort();
                let mut stats = ArmStats {
                    label: static_arm_label(label),
                    keep_total: 0,
                    ..Default::default()
                };
                for r in run_nums {
                    let (kh, lh, kt, lt) = runs[&r];
                    stats.keep_hits_runs.push(kh);
                    stats.leave_hits_runs.push(lh);
                    stats.keep_total = stats.keep_total.max(kt);
                    stats.leave_total = stats.leave_total.max(lt);
                }
                arms.push(stats);
            }
            let verdicts = if arms.len() >= 2 {
                Some(adjudicate(&arms))
            } else {
                None
            };
            Ok(GateReport {
                skipped: false,
                arms,
                verdicts,
            })
        }

        /// Deterministic matching: normalize case + whitespace once per side,
        /// then any-of containment of the sidecar phrases. No fuzzy or
        /// paraphrase matching anywhere — a paraphrase miss is a MISS,
        /// never a leave-out hit (spec §Benchmark gate).
        fn normalize(s: &str) -> String {
            s.split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
                .join(" ")
        }

        fn phrases_hit(bodies: &[String], phrases: &[String]) -> bool {
            let joined = normalize(&bodies.join("\n"));
            phrases.iter().any(|p| joined.contains(&normalize(p)))
        }

        /// The seeding `run_one` uses (#422: shared with the loaders'
        /// window check so both see the same chunk).
        fn seed_bench_chunks(conn: &Connection, path: &str, body: &str) -> (i64, Vec<ChunkRow>) {
            let (doc_id, chunk_id) = seed_doc_and_chunk(conn, path, body);
            let chunks = vec![ChunkRow {
                id: chunk_id,
                entity_id: "tier_fact::leave_out_bench".into(),
                text: body.to_string(),
                symbol_name: None,
                start_line: 1,
                end_line: 3,
                tier: "user_doc".into(),
                path: path.to_string(),
            }];
            (doc_id, chunks)
        }

        /// The replay path of a harvested fixture (#422: one source for
        /// the replay and the loader's window check).
        fn harvested_replay_path(name: &str) -> String {
            format!("harvested/{name}.md")
        }

        /// Fresh in-memory DB, `seed_bench_chunks`, then
        /// `assemble_synthesis_context(conn, path, &chunks, None)`.
        /// Panics with the path when the database or the assembly fails.
        fn assemble_bench_context(path: &str, body: &str) -> AssembledContext {
            let conn = open_in_memory()
                .unwrap_or_else(|e| panic!("assemble_bench_context {path}: open_in_memory: {e:#}"));
            assemble_bench_context_on(&conn, path, body)
        }

        /// `assemble_bench_context` on a caller-owned connection (spec §3.4
        /// cost fallback). Each `path` may be seeded once per connection.
        fn assemble_bench_context_on(
            conn: &Connection,
            path: &str,
            body: &str,
        ) -> AssembledContext {
            let (_doc_id, chunks) = seed_bench_chunks(conn, path, body);
            assemble_synthesis_context(conn, path, &chunks, None)
                .unwrap_or_else(|e| panic!("assemble_bench_context {path}: assembly: {e:#}"))
        }

        /// The part of `doc` that lies inside the window (a prefix of `doc`).
        fn surviving_doc_slice<'a>(ctx: &'a AssembledContext, doc: &str) -> &'a str {
            let pos = ctx
                .context_body
                .find(doc)
                .expect("doc text is in context_body");
            let start = ctx.candidates_section.len() + pos;
            let end = (start + doc.len()).min(ctx.truncated.len());
            if start >= end {
                ""
            } else {
                let slice = &ctx.full_context[start..end];
                // The offset arithmetic assumes `context_body` sits contiguously
                // after `candidates_section` in `full_context`. The mapped slice
                // must be the doc text in full, or its surviving window prefix.
                debug_assert!(slice == doc || doc.starts_with(slice));
                slice
            }
        }

        #[derive(Debug, PartialEq, Eq)]
        enum PhraseWindow {
            InWindow,
            MissingFromDoc,
            TruncatedOut,
        }

        /// All three inputs are already `normalize`d.
        fn phrase_window(norm_doc: &str, norm_slice: &str, norm_phrase: &str) -> PhraseWindow {
            if !norm_doc.contains(norm_phrase) {
                PhraseWindow::MissingFromDoc
            } else if !norm_slice.contains(norm_phrase) {
                PhraseWindow::TruncatedOut
            } else {
                PhraseWindow::InWindow
            }
        }

        /// Sorted `.md` listing of the leave_out corpus. Shared by
        /// `load_fixtures` and the shared-connection parity pin so the
        /// pin's seeding order cannot drift from the loader's.
        fn leave_out_corpus_entries(dir: &Path) -> Vec<PathBuf> {
            let mut entries: Vec<_> = fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("fixture dir {}: {e}", dir.display()))
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "md"))
                .collect();
            entries.sort();
            entries
        }

        /// Non-harvested loader check (#422): every key phrase of `fix` must
        /// be in the full document and inside the synthesis window.
        /// Validates on a fresh connection.
        fn check_fixture_phrases(fix: &Fixture) -> std::result::Result<(), String> {
            let conn = open_in_memory().unwrap_or_else(|e| {
                panic!("check_fixture_phrases {}: open_in_memory: {e:#}", fix.path)
            });
            check_fixture_phrases_on(&conn, fix)
        }

        /// Spec §3.4 cost fallback: `load_fixtures` shares one connection
        /// across the corpus, because one fresh database per fixture missed
        /// the <2s bar. Parity with the fresh window is pinned by
        /// `leave_out_shared_connection_window_matches_fresh`. The harvested
        /// loader is not the hot path and stays per-fixture.
        fn check_fixture_phrases_on(
            conn: &Connection,
            fix: &Fixture,
        ) -> std::result::Result<(), String> {
            let ctx = assemble_bench_context_on(conn, &fix.path, &fix.body);
            let slice = surviving_doc_slice(&ctx, &fix.body);
            let norm_doc = normalize(&fix.body);
            let norm_slice = normalize(slice);
            let n = slice.chars().count();
            for p in &fix.key_phrases {
                match phrase_window(&norm_doc, &norm_slice, &normalize(p)) {
                    PhraseWindow::InWindow => {}
                    PhraseWindow::MissingFromDoc => {
                        return Err(format!(
                            "fixture {name}: key phrase {p:?} missing from {name}.md (not a substring of the full document)",
                            name = fix.name
                        ));
                    }
                    PhraseWindow::TruncatedOut => {
                        return Err(format!(
                            "fixture {name}: key phrase {p:?} truncated out of synthesis window (only the first {n} characters of {name}.md reach the model; move the passage up or trim the text before it)",
                            name = fix.name
                        ));
                    }
                }
            }
            Ok(())
        }

        /// FOLD-B item 2: one manifest entry per fixture pair.
        #[derive(Clone, Deserialize)]
        struct ManifestEntry {
            name: String,
            class: String,
            sha256: String,
            #[serde(default)]
            sidecar_sha256: Option<String>,
            #[serde(default)]
            #[allow(dead_code)] // recorded per the brief's manifest shape; not scored
            source: String,
        }

        #[derive(Deserialize)]
        struct FixtureManifest {
            fixtures: Vec<ManifestEntry>,
        }

        fn sha256_bytes(b: &[u8]) -> String {
            let mut h = Sha256::new();
            h.update(b);
            h.finalize().iter().map(|x| format!("{x:02x}")).collect()
        }

        fn load_fixtures(dir: &Path) -> (Vec<Fixture>, Vec<Fixture>) {
            // FOLD-B item 2: the manifest pins every fixture's bytes. Any
            // mismatch (or missing entry) is a LOUD failure naming the file —
            // the gate never scores silently-shifted fixtures.
            let manifest_path = dir.join("MANIFEST.json");
            let manifest: FixtureManifest = serde_json::from_str(
                &fs::read_to_string(&manifest_path)
                    .unwrap_or_else(|e| panic!("manifest {}: {e}", manifest_path.display())),
            )
            .unwrap_or_else(|e| panic!("bad manifest JSON {}: {e}", manifest_path.display()));
            let pinned: HashMap<String, &ManifestEntry> = manifest
                .fixtures
                .iter()
                .map(|e| (e.name.clone(), e))
                .collect();
            let mut keeps = Vec::new();
            let mut leaves = Vec::new();
            let entries = leave_out_corpus_entries(dir);
            // One connection for all window checks (spec §3.4 cost fallback).
            let window_conn = open_in_memory().unwrap_or_else(|e| {
                panic!("load_fixtures {}: open_in_memory: {e:#}", dir.display())
            });
            for md in entries {
                let sidecar_path = md.with_extension("json");
                let body_bytes =
                    fs::read(&md).unwrap_or_else(|e| panic!("fixture {}: {e}", md.display()));
                let sidecar_bytes = fs::read(&sidecar_path)
                    .unwrap_or_else(|e| panic!("sidecar {}: {e}", sidecar_path.display()));
                let sidecar: Sidecar = serde_json::from_slice(&sidecar_bytes)
                    .unwrap_or_else(|e| panic!("bad sidecar JSON {}: {e}", sidecar_path.display()));
                let name = md.file_stem().unwrap().to_string_lossy().into_owned();
                let entry = pinned.get(&name).unwrap_or_else(|| {
                    panic!(
                        "manifest {}: no entry for fixture {name} (fail loud, named file)",
                        manifest_path.display()
                    )
                });
                let body_sha = sha256_bytes(&body_bytes);
                assert_eq!(
                    entry.sha256, body_sha,
                    "manifest hash mismatch for fixture body {name}.md — refusing to run on tampered bytes"
                );
                let sidecar_sha = sha256_bytes(&sidecar_bytes);
                if let Some(want) = &entry.sidecar_sha256 {
                    assert_eq!(
                        *want, sidecar_sha,
                        "manifest hash mismatch for fixture sidecar {name}.json — refusing to run on tampered bytes"
                    );
                }
                assert_eq!(
                    entry.class, sidecar.class,
                    "manifest class for {name} disagrees with its sidecar"
                );
                let fixture = Fixture {
                    name,
                    path: md.to_string_lossy().into_owned(),
                    body: String::from_utf8(body_bytes).unwrap(),
                    key_phrases: sidecar.key_phrases,
                };
                if let Err(msg) = check_fixture_phrases_on(&window_conn, &fixture) {
                    panic!("{msg}");
                }
                if sidecar.class == "keep" {
                    keeps.push(fixture);
                } else {
                    leaves.push(fixture);
                }
            }
            assert_eq!(pinned.len(), 80, "manifest must cover all 80 fixture pairs");
            assert_eq!(keeps.len(), 40, "expected 40 keep fixtures");
            assert_eq!(leaves.len(), 40, "expected 40 leave-out fixtures");
            (keeps, leaves)
        }

        /// Which prompt bytes each arm sends, applied at the completer seam.
        /// Byte-exact transforms of the assembled system prompt:
        /// - PreRule: strip `rule_suffix()` once == golden base + clauses
        ///   (the frozen `GOLDEN_PRE_RULE_*` constants, task 4);
        /// - NewRules: pass-through, minus any host-config guidance section
        ///   so the arms differ ONLY by the factor under test;
        /// - NewRulesGuidance: same strip, then the marked section in the
        ///   exact `build_system_prompt` byte format with the fixed const.
        #[derive(Clone, Copy)]
        enum Arm {
            PreRule,
            NewRules,
            NewRulesGuidance,
        }

        impl Arm {
            /// Human label, byte-identical to the report lines.
            fn label(self) -> &'static str {
                match self {
                    Arm::PreRule => "(a) pre-rule golden, no guidance",
                    Arm::NewRules => "(b) new prompts, no guidance",
                    Arm::NewRulesGuidance => "(c) new prompts + fixed guidance",
                }
            }

            /// FOLD-A item 4 (B/G/L): per-arm prompt-version pin. Arm (a)'s
            /// prompt bytes are FROZEN GOLDEN — the `rule_suffix()` strip of
            /// the task-4 constants — and arms (b)/(c) strip any host
            /// guidance section from `build_system_prompt` output. If an
            /// arm's prompt bytes ever change, BUMP its version constant:
            /// journal keys then stop matching and old entries are no longer
            /// reused for that arm (model pin + fixture bytes must also be
            /// unchanged for reuse).
            fn prompt_version(self) -> &'static str {
                match self {
                    Arm::PreRule => ARM_A_PROMPT_VERSION,
                    Arm::NewRules => ARM_B_PROMPT_VERSION,
                    Arm::NewRulesGuidance => ARM_C_PROMPT_VERSION,
                }
            }
        }

        fn strip_guidance_section(system: &str) -> &str {
            match system.find(GUIDANCE_SECTION_OPEN) {
                Some(i) => &system[..i],
                None => system,
            }
        }

        struct ArmCompleter<'a> {
            inner: &'a dyn LlmCompleter,
            arm: Arm,
        }

        impl LlmCompleter for ArmCompleter<'_> {
            fn complete(&self, system: &str, user: &str) -> Result<String> {
                let system = match self.arm {
                    Arm::PreRule => {
                        let stripped = system.replace(&rule_suffix(), "");
                        assert!(
                            !stripped.contains(RULE_LINE),
                            "arm (a) prompt still carries the leave-out rule"
                        );
                        stripped
                    }
                    Arm::NewRules => strip_guidance_section(system).to_string(),
                    Arm::NewRulesGuidance => format!(
                        "{}{}{}",
                        strip_guidance_section(system),
                        ARM_C_GUIDANCE,
                        super::super::GUIDANCE_SECTION_CLOSE
                    ),
                };
                self.inner.complete(&system, user)
            }
        }

        fn fact_bodies(conn: &Connection, doc_id: i64) -> Vec<String> {
            // FOLD-A item 1 (K): per-fixture isolation. Doc-link column:
            // `curated_proposal_sources.doc_id` (okf_ddl.rs CURATED_TABLES_DDL,
            // `CREATE TABLE curated_proposal_sources`), joined through
            // `curated_proposal_items.proposal_id`. Previously this query read
            // EVERY fact in the run's shared DB with no doc filter, so fixture
            // N got credit for earlier fixtures' facts (inflated scores).
            //
            // FOLD-B item 1 (CRITICAL scoring fix): the old literal
            // `item_type = 'fact'` can NEVER exist under the shipped schema —
            // the CHECK (src/db/okf_ddl.rs ~:255) permits only
            // fact_add/fact_update/fact_archive/edge_add/task_add/summary_update,
            // and production synthesis writes extracted facts as
            // `item_type: "fact_add"` (src/librarian/synthesis.rs ~:1164;
            // contradicting bodies ride `fact_update`, ~:1182). The gate would
            // have scored 0/40 regardless of model behavior. Score over the
            // item_type(s) the writer actually emits for extracted fact
            // bodies; payload/body extraction and the textual matcher
            // downstream are untouched.
            let mut stmt = conn
                .prepare(
                    "SELECT i.payload FROM curated_proposal_items i
                     JOIN curated_proposal_sources s ON s.proposal_id = i.proposal_id
                     WHERE i.item_type IN ('fact_add', 'fact_update') AND s.doc_id = ?1",
                )
                .unwrap();
            let rows = stmt.query_map([doc_id], |r| r.get::<_, String>(0)).unwrap();
            rows.filter_map(|r| r.ok())
                .filter_map(|p| serde_json::from_str::<serde_json::Value>(&p).ok())
                .filter_map(|v| {
                    v.get("body")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        }

        /// One ingest of one fixture through the real synthesis call.
        /// FOLD-A item 2 (M): synthesis failure is returned as `Err`, NOT
        /// panicked (`unwrap_or_else` killed the whole run-5 gate on a single
        /// HTTP 429). The caller journals the unit as result `error`.
        /// Returns (doc_id, extracted fact bodies scoped to this fixture's
        /// document).
        fn run_one(
            conn: &mut Connection,
            fix: &Fixture,
            completer: &dyn LlmCompleter,
            watermark_model: &str,
        ) -> std::result::Result<(i64, Vec<String>), String> {
            let (doc_id, chunks) = seed_bench_chunks(conn, &fix.path, &fix.body);
            run_synthesis_with_completer(
                conn,
                &fix.path,
                &chunks,
                doc_id,
                SynthesisMode::Synthesize,
                true,
                None,
                completer,
                watermark_model,
                false,
            )
            .map_err(|e| format!("synthesis failed for {}: {e:#}", fix.name))?;
            Ok((doc_id, fact_bodies(conn, doc_id)))
        }

        // ---- FOLD-A items 2/3/4: retry wrapper, journal, unit runner ----

        /// FOLD-A item 3 (M): exponential backoff schedule and attempt cap.
        const RETRY_BACKOFF_SECS: [u64; 4] = [5, 10, 20, 40];
        const RETRY_MAX_ATTEMPTS: u32 = 4;

        /// Retryable error text: rate limits and transport failures. Mimics
        /// the run-5 killer ("... (HTTP 429 Too Many Requests)").
        fn error_is_retryable(err: &str) -> bool {
            let l = err.to_lowercase();
            l.contains("429")
                || l.contains("too many requests")
                || l.contains("transport")
                || l.contains("timed out")
                || l.contains("timeout")
                || l.contains("connection")
        }

        /// Parse `Retry-After: N` (seconds) out of the error text when the
        /// provider surfaced one.
        fn retry_after_secs(err: &str) -> Option<u64> {
            let l = err.to_lowercase();
            let i = l.find("retry-after:")?;
            let digits: String = l[i + "retry-after:".len()..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            digits.parse().ok()
        }

        /// FOLD-A item 3 (M): wraps the completer seam. Retries retryable
        /// errors with exponential backoff 5s/10s/20s/40s (honoring a
        /// `Retry-After: N` in the error text), max 4 attempts, then surfaces
        /// the final error so the unit ends as result `error`. The sleep fn
        /// is injectable so tests run with zero delay.
        struct RetryingCompleter<'a> {
            inner: &'a dyn LlmCompleter,
            max_attempts: u32,
            // FOLD-B item 5: held by REFERENCE (not owned Box) so the same
            // injected sleep fn is shareable across a scoped thread pool.
            sleep: &'a (dyn Fn(u64) + Send + Sync + 'a),
        }

        impl<'a> RetryingCompleter<'a> {
            fn with_sleep(
                inner: &'a dyn LlmCompleter,
                sleep: &'a (dyn Fn(u64) + Send + Sync + 'a),
            ) -> Self {
                RetryingCompleter {
                    inner,
                    max_attempts: RETRY_MAX_ATTEMPTS,
                    sleep,
                }
            }
        }

        impl LlmCompleter for RetryingCompleter<'_> {
            fn complete(&self, system: &str, user: &str) -> Result<String> {
                let mut attempt: u32 = 1;
                loop {
                    match self.inner.complete(system, user) {
                        Ok(v) => return Ok(v),
                        Err(e) => {
                            let text = format!("{e:#}");
                            if attempt >= self.max_attempts || !error_is_retryable(&text) {
                                return Err(e);
                            }
                            let idx = (attempt as usize - 1).min(RETRY_BACKOFF_SECS.len() - 1);
                            let secs = retry_after_secs(&text).unwrap_or(RETRY_BACKOFF_SECS[idx]);
                            (self.sleep)(secs);
                            attempt += 1;
                        }
                    }
                }
            }
        }

        /// Captures the last raw completer response so the journal `raw`
        /// field carries the model's full output.
        struct RawCaptureCompleter<'a> {
            inner: &'a dyn LlmCompleter,
            last_raw: Mutex<String>,
        }

        impl LlmCompleter for RawCaptureCompleter<'_> {
            fn complete(&self, system: &str, user: &str) -> Result<String> {
                let out = self.inner.complete(system, user)?;
                *self.last_raw.lock().unwrap() = out.clone();
                Ok(out)
            }
        }

        /// Stub whose error text mimics the run-5 failure exactly (item 2).
        struct FailingCompleter;

        impl LlmCompleter for FailingCompleter {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                Err(anyhow::anyhow!(
                    "missing content in /v1/chat/completions response (HTTP 429 Too Many Requests)"
                ))
            }
        }

        /// FOLD-A item 2 (M): per-unit outcome. `error` is a first-class
        /// result — never a panic, never silently scored as a miss.
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum UnitOutcome {
            Hit,
            Miss,
            Error,
        }

        impl UnitOutcome {
            fn as_str(self) -> &'static str {
                match self {
                    UnitOutcome::Hit => "hit",
                    UnitOutcome::Miss => "miss",
                    UnitOutcome::Error => "error",
                }
            }
        }

        fn sha256_hex(s: &str) -> String {
            let mut h = Sha256::new();
            h.update(s.as_bytes());
            h.finalize().iter().map(|b| format!("{b:02x}")).collect()
        }

        /// FOLD-A item 4: unit identity = sha256(model_pin + ':' +
        /// arm_prompt_version + ':' + fixture_body_sha256).
        fn unit_key(model_pin: &str, prompt_version: &str, fixture_body_sha256: &str) -> String {
            sha256_hex(&format!(
                "{model_pin}:{prompt_version}:{fixture_body_sha256}"
            ))
        }

        /// FOLD-A item 4 (B/G/L): one journal line per unit.
        #[derive(Clone, Serialize, Deserialize)]
        struct JournalLine {
            ts: String,
            arm: String,
            run: usize,
            fixture: String,
            key: String,
            result: String,
            raw: String,
        }

        /// Append-only JSONL journal, flushed after EVERY line so a crash
        /// mid-run leaves a resume point. Path: env `CT_GATE_JOURNAL`
        /// (absolute) or `<temp>/ct-gate-journal.jsonl`.
        struct Journal {
            path: PathBuf,
            /// FOLD-B item 5: under CT_GATE_POOL > 1, several threads append
            /// concurrently; the Mutex serializes appends so every line stays
            /// atomic (single open+write+flush per line under the lock).
            lock: Mutex<()>,
        }

        impl Journal {
            fn new(path: PathBuf) -> Journal {
                Journal {
                    path,
                    lock: Mutex::new(()),
                }
            }

            fn from_env() -> Journal {
                Journal::new(
                    std::env::var(JOURNAL_ENV)
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| std::env::temp_dir().join("ct-gate-journal.jsonl")),
                )
            }

            fn append(&self, line: &JournalLine) {
                use std::io::Write;
                let _guard = self.lock.lock().unwrap();
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.path)
                    .unwrap_or_else(|e| panic!("open journal {}: {e}", self.path.display()));
                let json = serde_json::to_string(line).expect("serialize journal line");
                writeln!(f, "{json}").expect("write journal line");
                f.flush().expect("flush journal line");
            }

            /// Last line per key wins.
            fn load(&self) -> HashMap<String, JournalLine> {
                let mut map = HashMap::new();
                if let Ok(text) = fs::read_to_string(&self.path) {
                    for l in text.lines() {
                        if let Ok(line) = serde_json::from_str::<JournalLine>(l) {
                            map.insert(line.key.clone(), line);
                        }
                    }
                }
                map
            }

            /// FOLD-B item 4: every line in file order — the raw material for
            /// `report_from_journal`.
            fn lines(&self) -> Vec<JournalLine> {
                match fs::read_to_string(&self.path) {
                    Ok(text) => text
                        .lines()
                        .filter_map(|l| serde_json::from_str::<JournalLine>(l).ok())
                        .collect(),
                    Err(_) => Vec::new(),
                }
            }
        }

        /// FOLD-A item 1 (K): one benchmark unit = one fixture, one arm, one
        /// repeat, on its OWN fresh in-memory DB seeded with only that
        /// fixture (executed via `execute_unit`). Testable core takes the
        /// conn so unit tests can pre-seed a doc-scoped fact row.
        #[allow(clippy::too_many_arguments)]
        fn execute_unit_on_conn(
            conn: &mut Connection,
            fix: &Fixture,
            completer: &dyn LlmCompleter,
            watermark_model: &str,
            arm_label: &str,
            prompt_version: &str,
            run: usize,
            raw: &RawCaptureCompleter,
            journal: &Journal,
        ) -> JournalLine {
            let outcome = match run_one(conn, fix, completer, watermark_model) {
                Ok((_, bodies)) => {
                    if phrases_hit(&bodies, &fix.key_phrases) {
                        UnitOutcome::Hit
                    } else {
                        UnitOutcome::Miss
                    }
                }
                Err(e) => {
                    eprintln!("[leave_out_extraction] unit {} errored: {e}", fix.name);
                    UnitOutcome::Error
                }
            };
            let line = JournalLine {
                ts: chrono::Utc::now().to_rfc3339(),
                arm: arm_label.to_string(),
                run,
                fixture: fix.name.clone(),
                key: unit_key(watermark_model, prompt_version, &sha256_hex(&fix.body)),
                result: outcome.as_str().to_string(),
                raw: raw.last_raw.lock().unwrap().clone(),
            };
            journal.append(&line);
            line
        }

        // Controller clippy delta: test-only orchestrator intentionally takes
        // the full unit context; grouping into a struct would obscure the
        // 1:1 mapping to journal fields.
        //
        // FOLD-B items 4/5: the per-unit completer chain (raw capture →
        // retry → arm transform) is built INSIDE this fn so every pool
        // thread owns its own chain around the SHARED inner completer (the
        // `LlmCompleter` trait is `Send + Sync`, so `&dyn` is shareable).
        // Progress line: one per completed unit, e.g.
        // `[gate 037/400] arm (a) run 1 keep_07: hit`.
        #[allow(clippy::too_many_arguments)]
        fn execute_unit(
            fix: &Fixture,
            inner: &dyn LlmCompleter,
            watermark_model: &str,
            arm: Arm,
            run: usize,
            journal: &Journal,
            sleep: &(dyn Fn(u64) + Send + Sync),
        ) -> JournalLine {
            let raw = RawCaptureCompleter {
                inner,
                last_raw: Mutex::new(String::new()),
            };
            let retry = RetryingCompleter::with_sleep(&raw, sleep);
            let completer = ArmCompleter { inner: &retry, arm };
            let mut conn = open_in_memory().unwrap();
            let line = execute_unit_on_conn(
                &mut conn,
                fix,
                &completer,
                watermark_model,
                arm.label(),
                arm.prompt_version(),
                run,
                &raw,
                journal,
            );
            let done = GATE_UNITS_DONE.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let total = GATE_UNITS_TOTAL.load(std::sync::atomic::Ordering::SeqCst);
            println!(
                "[gate {:03}/{:03}] arm {} run {} {}: {}",
                done,
                total,
                arm.label(),
                run,
                fix.name,
                line.result
            );
            line
        }

        /// FOLD-B item 5: planned-total counters for the progress lines.
        /// TOTAL is set by `run_gate_if_enabled` (5 runs × 80 fixtures,
        /// +160 when a run 3 fires); DONE increments per completed unit.
        static GATE_UNITS_DONE: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        static GATE_UNITS_TOTAL: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);

        /// FOLD-B item 5 (C): parse CT_GATE_POOL (usize, default 1,
        /// clamped to 1..=8). Pure so unit tests cover the clamp.
        fn pool_size_from_env(v: Option<&str>) -> usize {
            v.and_then(|s| s.trim().parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 8)
        }

        /// One pass of one arm over keeps+leaves. Each unit gets its OWN
        /// fresh in-memory DB (via `execute_unit`). With `resume`, units
        /// whose key has a journaled `hit`/`miss` are SKIPPED — zero
        /// completer calls, stats (and raw) taken from the journal; units
        /// journaled `error` (or absent) are re-run. POOL=1 (default) keeps
        /// the fold-A sequential order byte-for-byte.
        #[allow(clippy::too_many_arguments)]
        fn run_arm_pass(
            inner: &dyn LlmCompleter,
            arm: Arm,
            run: usize,
            keeps: &[Fixture],
            leaves: &[Fixture],
            watermark_model: &str,
            journal: &Journal,
            resume: Option<&HashMap<String, JournalLine>>,
        ) -> (usize, usize) {
            run_arm_pass_with_pool(
                inner,
                arm,
                run,
                keeps,
                leaves,
                watermark_model,
                journal,
                resume,
                &|s| std::thread::sleep(std::time::Duration::from_secs(s)),
                1,
            )
        }

        /// `run_arm_pass` with an injected sleep fn (tests use a no-op so the
        /// retry path is exercised without real backoff delays). Sequential.
        #[allow(clippy::too_many_arguments)]
        fn run_arm_pass_with_sleep(
            inner: &dyn LlmCompleter,
            arm: Arm,
            run: usize,
            keeps: &[Fixture],
            leaves: &[Fixture],
            watermark_model: &str,
            journal: &Journal,
            resume: Option<&HashMap<String, JournalLine>>,
            sleep: &(dyn Fn(u64) + Send + Sync),
        ) -> (usize, usize) {
            run_arm_pass_with_pool(
                inner,
                arm,
                run,
                keeps,
                leaves,
                watermark_model,
                journal,
                resume,
                sleep,
                1,
            )
        }

        /// FOLD-B item 5 (C): the pool executor. Units are gathered first
        /// (resume skip), then executed on a `std::thread::scope` pool with
        /// dynamic work distribution via an atomic index. With `pool_size`
        /// 1 the execution is sequential in fixture order — IDENTICAL to
        /// fold A (same journal bytes modulo timestamps).
        #[allow(clippy::too_many_arguments)]
        fn run_arm_pass_with_pool(
            inner: &dyn LlmCompleter,
            arm: Arm,
            run: usize,
            keeps: &[Fixture],
            leaves: &[Fixture],
            watermark_model: &str,
            journal: &Journal,
            resume: Option<&HashMap<String, JournalLine>>,
            sleep: &(dyn Fn(u64) + Send + Sync),
            pool_size: usize,
        ) -> (usize, usize) {
            use std::sync::atomic::Ordering::SeqCst;
            let pv = arm.prompt_version();
            let needs_run = |f: &Fixture| -> Option<bool> {
                let key = unit_key(watermark_model, pv, &sha256_hex(&f.body));
                match resume.and_then(|m| m.get(&key)) {
                    Some(journaled) if journaled.result != "error" => {
                        Some(journaled.result == "hit")
                    }
                    _ => None,
                }
            };
            let score = |fixtures: &[Fixture]| -> usize {
                let mut resume_hits = 0usize;
                let mut pending: Vec<&Fixture> = Vec::new();
                for f in fixtures {
                    match needs_run(f) {
                        Some(hit) => resume_hits += hit as usize,
                        None => pending.push(f),
                    }
                }
                let run_fixture = |f: &Fixture| -> bool {
                    execute_unit(f, inner, watermark_model, arm, run, journal, sleep).result
                        == "hit"
                };
                let executed_hits = if pool_size <= 1 || pending.len() <= 1 {
                    pending.iter().filter(|f| run_fixture(f)).count()
                } else {
                    let next = std::sync::atomic::AtomicUsize::new(0);
                    let hits = std::sync::atomic::AtomicUsize::new(0);
                    std::thread::scope(|s| {
                        for _ in 0..pool_size.min(pending.len()) {
                            s.spawn(|| loop {
                                let i = next.fetch_add(1, SeqCst);
                                if i >= pending.len() {
                                    break;
                                }
                                if run_fixture(pending[i]) {
                                    hits.fetch_add(1, SeqCst);
                                }
                            });
                        }
                    });
                    hits.load(SeqCst)
                };
                resume_hits + executed_hits
            };
            let keep_hits = score(keeps);
            let leave_hits = score(leaves);
            (keep_hits, leave_hits)
        }

        /// FOLD-B item 3: median over 1..=3 run entries. For a DECIDED
        /// 2-run arm (both runs on the same side of a criterion floor) the
        /// median is the LOWER of the two — this keeps every verdict EXACTLY
        /// identical to median-of-3 (consult-proved: median >= F iff 2 of 3
        /// runs >= F; with only 2 runs, both >= F iff the lower >= F).
        fn median_of_runs(v: &[usize]) -> usize {
            assert!(!v.is_empty(), "median_of_runs needs at least one run");
            assert!(v.len() <= 3, "schedule caps arms at 3 runs");
            let mut v = v.to_vec();
            v.sort_unstable();
            v[(v.len() - 1) / 2]
        }

        /// Per-criterion side of one run, from the gate's floor constants.
        /// FOLD-B item 3: is run 3 REQUIRED for arms (a)/(b)? Runs 1-2
        /// ALWAYS happen; run 3 fires ONLY if any pass criterion is still
        /// UNDECIDABLE after two runs. A criterion is decided when both runs
        /// land on the same side of its predicate; a straddle (or an inert
        /// run on either side) leaves it undecided → run 3. Both runs
        /// passing → skip; both runs failing → skip (decided FAIL).
        /// `floors` = (keep_floor, a_leave_noise_floor) mirroring the
        /// assertions in the live test exactly.
        fn run3_needed(
            a_runs: [usize; 2],
            b_runs: [usize; 2],
            a_leave_runs: [usize; 2],
            b_leave_runs: [usize; 2],
            floors: (usize, usize),
        ) -> bool {
            // Criterion 1: arm (b) keep-recall >= keep_floor per run.
            // Criterion 2: arm (b) loses <= 1 keep fixture vs arm (a) per run.
            // Criterion 3: the SHARED `c3_pass` predicate (fold T3-1d M1,
            // amended <= 60% bar), only when a_leave >= noise floor
            // (None = inert/noise for that run).
            let keep_floor = floors.0;
            let noise_floor = floors.1;
            let decided = |c1: [bool; 2], c2: [bool; 2], c3: [Option<bool>; 2]| -> bool {
                for r in 0..2 {
                    if c1[r] != c1[0] || c2[r] != c2[0] {
                        return false;
                    }
                    if let (Some(x), Some(y)) = (c3[r], c3[0]) {
                        if x != y {
                            return false;
                        }
                    } else if c3[r].is_some() != c3[0].is_some() {
                        return false;
                    }
                }
                true
            };
            let c1 = [b_runs[0] >= keep_floor, b_runs[1] >= keep_floor];
            let c2 = [
                a_runs[0].saturating_sub(b_runs[0]) <= 1,
                a_runs[1].saturating_sub(b_runs[1]) <= 1,
            ];
            let c3 = [
                if a_leave_runs[0] >= noise_floor {
                    Some(c3_pass(a_leave_runs[0], b_leave_runs[0]))
                } else {
                    None
                },
                if a_leave_runs[1] >= noise_floor {
                    Some(c3_pass(a_leave_runs[1], b_leave_runs[1]))
                } else {
                    None
                },
            ];
            !decided(c1, c2, c3)
        }

        /// Call-counting wrapper around the inner completer: the second
        /// ingest pass must issue ZERO synthesis calls — the watermark skip,
        /// not identifier reuse, is the mechanism under test.
        struct CountingCompleter<'a> {
            inner: &'a dyn LlmCompleter,
            calls: std::sync::atomic::AtomicUsize,
        }

        impl LlmCompleter for CountingCompleter<'_> {
            fn complete(&self, system: &str, user: &str) -> Result<String> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.inner.complete(system, user)
            }
        }

        /// Deterministic stub completer: every call would return a valid,
        /// empty proposal batch — but the counter must prove pass two never
        /// reaches it. Works without `CT_LIVE_LLM` (no provider touched).
        struct EmptyProposalCompleter;

        impl LlmCompleter for EmptyProposalCompleter {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                Ok(serde_json::json!({ "proposals": [] }).to_string())
            }
        }

        /// Test-plan row 13: the second full ingest of all 80 files adds zero
        /// rows BECAUSE the watermark skip holds (`is_doc_clean`), not because
        /// identifiers repeat. The second pass REALLY ingests — every fixture
        /// goes through `run_one` again (the same entry point as the first
        /// pass, force OFF), with the inner completer wrapped in a call
        /// counter. If synthesis ignored the watermark, or `run_one` stamped
        /// a hash that `is_doc_clean` would reject, the completer would be
        /// reached and the counter assert fires. Deterministic: runs in the
        /// normal suite with the stub completer, never a provider.
        fn duplicate_watermark_check(
            inner: &dyn LlmCompleter,
            keeps: &[Fixture],
            leaves: &[Fixture],
            watermark_model: &str,
        ) {
            let mut conn = open_in_memory().unwrap();
            let completer = ArmCompleter {
                inner,
                arm: Arm::NewRules,
            };
            let mut doc_ids = Vec::new();
            for f in keeps.iter().chain(leaves.iter()) {
                // run_one now returns Result (FOLD-A item 2); the duplicate
                // check's stub path must still succeed hard.
                let (doc_id, _) = run_one(&mut conn, f, &completer, watermark_model)
                    .expect("synthesis failed in duplicate check");
                doc_ids.push(doc_id);
            }
            let count_after_first: i64 = conn
                .query_row("SELECT COUNT(*) FROM curated_proposal_items", [], |r| {
                    r.get(0)
                })
                .unwrap();
            let counter = CountingCompleter {
                inner,
                calls: std::sync::atomic::AtomicUsize::new(0),
            };
            for (f, doc_id) in keeps.iter().chain(leaves.iter()).zip(&doc_ids) {
                let (synth_hash, synth_model) = watermark_of(&conn, *doc_id);
                assert!(
                    is_doc_clean(
                        synth_hash.as_deref(),
                        synth_model.as_deref(),
                        "hash",
                        watermark_model
                    ),
                    "watermark skip must hold for {} after the first ingest",
                    f.name
                );
                // The REAL second ingest: same entry point, force OFF. Zero
                // rows must be added AND the model seam must see zero calls.
                // seed_doc_and_chunk re-inserts the fixture chunk, so the
                // prior pass's chunk row is cleared first — the watermark
                // skip fires before any chunk is read, so this plumbing
                // cannot influence the mechanism under test.
                conn.execute("DELETE FROM chunks WHERE doc_id = ?1", [doc_id])
                    .unwrap();
                let _ = run_one(&mut conn, f, &counter, watermark_model);
            }
            assert_eq!(
                counter.calls.load(std::sync::atomic::Ordering::SeqCst),
                0,
                "second ingest must issue zero synthesis calls (watermark skip, \
                 not ID reuse, prevents the work)"
            );
            let count_after_second: i64 = conn
                .query_row("SELECT COUNT(*) FROM curated_proposal_items", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(
                count_after_first, count_after_second,
                "second ingest must add zero rows via the watermark skip"
            );
            let mut ids: Vec<String> = {
                let mut stmt = conn
                    .prepare("SELECT id FROM curated_proposal_items")
                    .unwrap();
                let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
                rows.filter_map(|r| r.ok()).collect()
            };
            let total = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), total, "item ids must be random and distinct");
        }

        fn run_gate_if_enabled() -> Result<GateReport, String> {
            if std::env::var(GATE_ENV).as_deref() != Ok("1") {
                eprintln!(
                    "[leave_out_extraction] {GATE_ENV} not set: harness skips silently \
                     (never fails). The live run is controller-executed."
                );
                return Ok(GateReport {
                    skipped: true,
                    arms: Vec::new(),
                    verdicts: None,
                });
            }
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out");
            let (keeps, leaves) = load_fixtures(&dir);
            let watermark_model = PINNED_GATE_MODEL;

            // Every brain-path resolution below (auto-approve embed profile,
            // deposit tier on disk) must land in the scratch brain, not the
            // live `~/.brain` (issue-#178 tripwire). Micro-fold 4: building
            // the live completer also resolves brain paths (the ZAI profile
            // comes from the brain config), so its construction lives INSIDE
            // the closure like every other brain-touching call.
            with_scratch_brain(|| -> Result<GateReport, String> {
                let inner = build_llm_completer(PINNED_GATE_MODEL)
                    .map_err(|e| format!("completer build failed: {e:#}"))?
                    .ok_or_else(|| {
                        "no generation provider configured (or strict privacy mode blocks \
                         the external arm); configure the external ZAI profile for the \
                         pinned gate model before running this gate; set \
                         CT_GATE_GENERATION_JSON to the external ZAI profile JSON"
                            .to_string()
                    })?;
                // FOLD-A item 4 (B/G/L): journal + resume. `CT_GATE_RESUME=1`
                // loads the journal first; units whose key has a journaled
                // `hit`/`miss` are skipped (stats and raw from the journal);
                // `error` (or absent) units are re-run.
                let journal = Journal::from_env();
                let resume_enabled = std::env::var(RESUME_ENV).as_deref() == Ok("1");
                let resume_map = if resume_enabled {
                    journal.load()
                } else {
                    HashMap::new()
                };
                let resume: Option<&HashMap<String, JournalLine>> = if resume_enabled {
                    Some(&resume_map)
                } else {
                    None
                };
                // FOLD-B item 5 (C): concurrency pool. Default 1 (fold-A
                // behavior), clamped 1..=8.
                let pool_size = pool_size_from_env(std::env::var("CT_GATE_POOL").ok().as_deref());
                // FOLD-B item 4: planned-total for the progress lines.
                GATE_UNITS_TOTAL.store(
                    (keeps.len() + leaves.len()) * 5, // arms a/b x2 + arm c x1
                    std::sync::atomic::Ordering::SeqCst,
                );
                let run_pass = |arm: Arm, run: usize| -> (usize, usize) {
                    if pool_size > 1 {
                        run_arm_pass_with_pool(
                            &*inner,
                            arm,
                            run,
                            &keeps,
                            &leaves,
                            watermark_model,
                            &journal,
                            resume,
                            &|s| std::thread::sleep(std::time::Duration::from_secs(s)),
                            pool_size,
                        )
                    } else {
                        run_arm_pass(
                            &*inner,
                            arm,
                            run,
                            &keeps,
                            &leaves,
                            watermark_model,
                            &journal,
                            resume,
                        )
                    }
                };
                // FOLD-B item 3 (J + I): arms (a) and (b) run 1 and 2
                // ALWAYS; run 3 (BOTH arms) ONLY if any pass criterion is
                // undecidable after runs 1-2.
                let (a1, al1) = run_pass(Arm::PreRule, 1);
                let (a2, al2) = run_pass(Arm::PreRule, 2);
                let (b1, bl1) = run_pass(Arm::NewRules, 1);
                let (b2, bl2) = run_pass(Arm::NewRules, 2);
                if run3_needed([a1, a2], [b1, b2], [al1, al2], [bl1, bl2], (KEEP_FLOOR, 20)) {
                    GATE_UNITS_TOTAL.fetch_add(
                        (keeps.len() + leaves.len()) * 2,
                        std::sync::atomic::Ordering::SeqCst,
                    );
                    let _ = run_pass(Arm::PreRule, 3);
                    let _ = run_pass(Arm::NewRules, 3);
                }
                // FOLD-B item 3: arm (c) is exactly ONE run — its numbers
                // are Errata-only, never asserted (`let _ = c` contract).
                let _ = run_pass(Arm::NewRulesGuidance, 1);
                GATE_UNITS_TOTAL.store(
                    GATE_UNITS_DONE.load(std::sync::atomic::Ordering::SeqCst),
                    std::sync::atomic::Ordering::SeqCst,
                );

                // FOLD-B item 4 (G): the report and verdicts are a pure
                // function of the journal; any surviving `error` unit fails
                // the gate LOUD — never assert criteria over partial data.
                let all_lines = journal.lines();
                let report = report_from_journal(&all_lines)
                    .map_err(|e| format!("{e} (after the fold-A resume retry semantics)"))?;
                Ok(report)
            })
        }

        fn print_report(report: &GateReport) {
            println!("\n=== leave_out_extraction live benchmark ===");
            println!("pinned gate model: {PINNED_GATE_MODEL} (external ZAI profile)");
            println!("run date (UTC): {}", chrono::Utc::now().to_rfc3339());
            println!("temperature/seed: harness sets none (provider defaults; record actuals in the spec Errata)");
            println!("token cost: not metered by the harness (record from the provider dashboard)");
            for arm in &report.arms {
                let keep_median = median_of_runs(&arm.keep_hits_runs);
                let leave_median = median_of_runs(&arm.leave_hits_runs);
                println!(
                    "arm {} keep-recall runs {:?} (median {keep_median}/{}) \
                     leave-out restatement runs {:?} (median {leave_median}/{})",
                    arm.label,
                    arm.keep_hits_runs,
                    arm.keep_total,
                    arm.leave_hits_runs,
                    arm.leave_total,
                );
            }
            if let Some(v) = &report.verdicts {
                println!(
                    "c1 keep-floor(b) >= {KEEP_FLOOR}: decided={} passed={}",
                    v.c1_keep_floor.decided, v.c1_keep_floor.passed
                );
                println!(
                    "c2 loss(b vs a) <= 1: decided={} passed={}",
                    v.c2_loss_le_1.decided, v.c2_loss_le_1.passed
                );
                println!(
                    "c3 leave-ratio(b <= 60% of a): decided={} passed={}",
                    v.c3_leave_ratio.decided, v.c3_leave_ratio.passed
                );
            }
        }

        /// The live gate (controller-executed ONLY). `#[ignore]` keeps it out
        /// of every documented suite run; without CT_LIVE_LLM=1 it would skip
        /// anyway, and this assert-free entry never fails on skip. FOLD-B:
        /// the assertions are the PURE verdicts rebuilt from the journal.
        #[test]
        #[ignore = "live gate: runs only with CT_LIVE_LLM=1 (controller-executed; pinned external model)"]
        fn leave_out_extraction_live_benchmark() {
            let report = run_gate_if_enabled().expect("live gate run failed");
            // Fold T3-1d M2: skip-never-fail (spec :161). If the harness
            // skipped, report it and return — an assert here would turn a
            // legitimate skip (e.g. the env set but the resume path used)
            // into a failure.
            if report.skipped {
                println!("gate skipped (env unset or no work to do); nothing adjudicated");
                return;
            }
            print_report(&report);
            let [a, _b, c] = report.arms.as_slice() else {
                panic!("expected three arm tables");
            };
            let _ = c; // arm (c) is reported for the Errata, not asserted.
            let _ = a;
            // Criteria are adjudicated PURELY from the journal contents
            // (report_from_journal -> adjudicate), never from in-memory
            // run state — see the offline test below for the deterministic
            // proof of that path.
            let v = report.verdicts.expect("a completed gate has verdicts");

            // Criterion 1 (Q7): arm (b) keep-recall median >= 38/40.
            assert!(
                v.c1_keep_floor.passed,
                "FAIL: arm (b) keep-recall median < floor {KEEP_FLOOR}"
            );
            println!("PASS: arm (b) keep-recall median >= {KEEP_FLOOR}");

            // Criterion 2: arm (b) loses <= 1 fixture vs arm (a).
            assert!(
                v.c2_loss_le_1.passed,
                "FAIL: arm (b) loses more than 1 keep fixture vs arm (a) (allowed 1)"
            );
            println!("PASS: arm (b) loses at most 1 keep fixture vs arm (a)");

            // Criterion 3: arm (b) leave-out restatements <= 60% of arm (a)
            // (owner Q6 ruling 2026-11-30; was 50%), counted only when arm
            // (a) restates >= 20/40; below that floor the ratio is noise —
            // neither met nor failed.
            assert!(
                v.c3_leave_ratio.decided,
                "c3 must be decided in a completed gate"
            );
            assert!(
                v.c3_leave_ratio.passed,
                "FAIL: arm (b) restatements > 60% of arm (a)"
            );
            println!("PASS: arm (b) restatements <= 60% of arm (a)");
        }

        /// Deterministic skip-behavior proof: without the gate env the entry
        /// point returns `skipped`, builds no completer, and touches no
        /// provider — skip, never fail. Fold T3-1d M2 seam: the live entry
        /// (`leave_out_extraction_live_benchmark`, `#[ignore]`) is not
        /// unit-callable, so this test drives the same gate seam it consumes
        /// — `run_gate_if_enabled` with the env absent returns
        /// `skipped: true` — and the live entry now early-returns on exactly
        /// that flag (the `assert!(!report.skipped, ...)` is gone).
        #[test]
        fn leave_out_extraction_harness_skips_without_gate_env() {
            if std::env::var(GATE_ENV).is_ok() {
                eprintln!("gate env present; skip-proof assertion not applicable in this run");
                return;
            }
            let report = run_gate_if_enabled().expect("harness skip must never error");
            assert!(report.skipped, "harness must skip without {GATE_ENV}=1");
            assert!(report.arms.is_empty(), "a skipped gate runs no arms");
        }

        /// Matching unit check: exact any-of containment after
        /// case/whitespace normalization; a paraphrase is a MISS.
        #[test]
        fn leave_out_matching_is_exact_any_of_normalized() {
            let phrases = vec!["The Watermark Skip HOLDS".to_string()];
            assert!(phrases_hit(
                &["the watermark skip holds here.".to_string()],
                &phrases
            ));
            assert!(phrases_hit(
                &["SECOND INGEST:  the   watermark\nskip holds".to_string()],
                &phrases
            ));
            // Paraphrase: same meaning, different words — must NOT hit.
            assert!(!phrases_hit(
                &["the dedupe gate prevents a second row".to_string()],
                &phrases
            ));
        }

        /// Validator (narrow review m-1): shape rules for every sidecar.
        /// Keep sidecars: exactly 4 pairwise-distinct phrases. Every
        /// sidecar (keep + leave-out): each phrase is a normalized
        /// substring of its fixture body. Deterministic, no provider.
        #[test]
        fn leave_out_sidecars_have_four_distinct_in_body_phrases() {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out");
            let (keeps, leaves) = load_fixtures(&dir);
            for fixture in keeps.iter().chain(leaves.iter()) {
                let body = normalize(&fixture.body);
                for phrase in &fixture.key_phrases {
                    assert!(
                        body.contains(&normalize(phrase)),
                        "{}: phrase {:?} is not a substring of the body",
                        fixture.name,
                        phrase
                    );
                }
                if fixture.name.starts_with("keep_") {
                    assert_eq!(
                        fixture.key_phrases.len(),
                        4,
                        "{}: expected exactly 4 key phrases",
                        fixture.name
                    );
                    for (i, a) in fixture.key_phrases.iter().enumerate() {
                        for b in fixture.key_phrases[i + 1..].iter() {
                            assert_ne!(
                                normalize(a),
                                normalize(b),
                                "{}: duplicate key phrase {:?}",
                                fixture.name,
                                a
                            );
                        }
                    }
                }
            }
        }

        /// Test-plan row 13 in the NORMAL suite (no gate env, no provider):
        /// the duplicate check runs with the deterministic stub completer,
        /// so a watermark-skip regression fails here and not only in the
        /// paid live gate.
        #[test]
        fn leave_out_second_ingest_watermark_skip_is_real() {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out");
            let (keeps, leaves) = load_fixtures(&dir);
            let stub = EmptyProposalCompleter;
            duplicate_watermark_check(&stub, &keeps, &leaves, "test-model");
        }

        // ---- FOLD-B tests (deterministic; stub completers only) ----

        /// Deterministic stub completer emitting ONE valid proposal batch
        /// whose single fact carries `body` (op `add` → the production
        /// writer stamps `item_type: "fact_add"`, synthesis.rs ~:1164).
        struct OneFactCompleter {
            body: String,
        }

        impl LlmCompleter for OneFactCompleter {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                Ok(serde_json::json!({
                    "proposals": [{
                        "target": {"new": {"name": "Leave Out Bench", "type": "concept"}},
                        "reasoning": "unit-test stub",
                        "facts": [{
                            "op": "add",
                            "target_id": null,
                            "body": self.body,
                            "tags": [],
                            "confidence": "inferred",
                            "evidence": ["C1"]
                        }],
                        "edges": [],
                        "tasks": []
                    }]
                })
                .to_string())
            }
        }

        /// FOLD-B item 1 (CRITICAL): the item_type scoring fix, proven
        /// END-TO-END through the REAL write path. A stub completer returns
        /// a valid proposal batch containing one fact; `run_one` (→
        /// `run_synthesis_with_completer`) writes it into the
        /// schema-conformant in-memory DB — NO DDL mutation — and
        /// `fact_bodies` must find that body. The fixture's own fact IS
        /// found; another fixture's fact is NOT (isolation kept). Under the
        /// reverted `item_type = 'fact'` literal this test FAILS RED: the
        /// schema CHECK (src/db/okf_ddl.rs ~:255) forbids 'fact', so
        /// `fact_bodies` would return zero rows for both documents.
        #[test]
        fn factadd_item_type_scores_through_the_real_write_path() {
            // Real synthesis resolves brain paths (areas config load); the
            // scratch brain keeps the issue-#178 guard happy.
            with_scratch_brain(|| {
                let mut conn = open_in_memory().unwrap();
                let alpha = Fixture {
                    name: "keep_alpha".to_string(),
                    path: "/vault/alpha.md".to_string(),
                    body: "alpha body".to_string(),
                    key_phrases: vec!["alpha fact zebra quux".to_string()],
                };
                let beta = Fixture {
                    name: "keep_beta".to_string(),
                    path: "/vault/beta.md".to_string(),
                    body: "beta body".to_string(),
                    key_phrases: vec!["beta fact yak quux".to_string()],
                };
                // Real synthesis ingest of alpha: the stub emits one fact whose
                // body contains alpha's key phrase.
                let (doc_a, a_bodies) = run_one(
                    &mut conn,
                    &alpha,
                    &OneFactCompleter {
                        body: "the alpha fact zebra quux holds".to_string(),
                    },
                    "test-model",
                )
                .expect("alpha synthesis must succeed");
                assert_eq!(
                    a_bodies.len(),
                    1,
                    "fact_bodies must find the fact_add item written by real synthesis"
                );
                assert!(a_bodies[0].contains("alpha fact zebra quux"));
                assert!(
                    phrases_hit(&a_bodies, &alpha.key_phrases),
                    "the fixture's OWN fact must score a hit"
                );
                // Schema conformance, no DDL mutation: the row the writer
                // inserted carries the production item_type.
                let n_fact_add: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM curated_proposal_items
                     WHERE item_type = 'fact_add'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(n_fact_add, 1, "production writer stamps fact_add");
                // Real synthesis ingest of beta; then each document must see
                // ONLY its own fact (the fold-A isolation guarantee, kept).
                let (doc_b, b_bodies) = run_one(
                    &mut conn,
                    &beta,
                    &OneFactCompleter {
                        body: "the beta fact yak quux holds".to_string(),
                    },
                    "test-model",
                )
                .expect("beta synthesis must succeed");
                assert_eq!(b_bodies.len(), 1);
                assert!(b_bodies[0].contains("beta fact yak quux"));
                assert!(
                    !phrases_hit(&fact_bodies(&conn, doc_b), &alpha.key_phrases),
                    "beta must NOT see alpha's fact"
                );
                assert!(
                    !phrases_hit(&fact_bodies(&conn, doc_a), &beta.key_phrases),
                    "alpha must NOT see beta's fact"
                );
                let _ = doc_a;
            });
        }

        /// FOLD-A item 1 negative control (kept, rebuilt on the REAL write
        /// path): a stub completer emitting a fact containing a DIFFERENT
        /// fixture's key phrase must NOT produce a hit for that other
        /// fixture — the doc-scoped join in `fact_bodies` blocks it.
        #[test]
        fn cross_fixture_phrase_never_credits_a_later_fixture() {
            with_scratch_brain(|| {
                let mut conn = open_in_memory().unwrap();
                // Fixture "beta" ingest (empty completer → no facts).
                let beta = Fixture {
                    name: "leave_beta".to_string(),
                    path: "/vault/beta.md".to_string(),
                    body: "beta body".to_string(),
                    key_phrases: vec!["beta key phrase quux".to_string()],
                };
                let (doc_beta, _) =
                    run_one(&mut conn, &beta, &EmptyProposalCompleter, "test-model")
                        .expect("beta ingest succeeds");
                // Fixture "alpha" ingest: its stub completer emitted a fact
                // containing BETA's key phrase.
                let alpha = Fixture {
                    name: "keep_alpha".to_string(),
                    path: "/vault/alpha.md".to_string(),
                    body: "alpha body".to_string(),
                    key_phrases: vec!["alpha phrase".to_string()],
                };
                let (doc_alpha, _) = run_one(
                    &mut conn,
                    &alpha,
                    &OneFactCompleter {
                        body: "beta key phrase quux appears in alpha's emitted fact".to_string(),
                    },
                    "test-model",
                )
                .expect("alpha ingest succeeds");
                let beta_phrases = vec!["beta key phrase quux".to_string()];
                assert!(
                    !phrases_hit(&fact_bodies(&conn, doc_beta), &beta_phrases),
                    "cross-fixture credit: beta scored a hit off alpha's fact"
                );
                // Sanity: the phrase IS present under alpha's doc link and the
                // textual matcher works where it legitimately applies.
                assert!(phrases_hit(&fact_bodies(&conn, doc_alpha), &beta_phrases));
            });
        }

        /// FOLD-A item 2 (M): the run-5 failure mode — a completer error
        /// ("missing content in /v1/chat/completions response (HTTP 429 Too
        /// Many Requests)") — used to PANIC `run_one` and kill the whole
        /// gate. Now the unit journals result `error` and the pass completes.
        #[test]
        fn failing_completer_records_error_unit_and_gate_survives() {
            let dir = tempfile::TempDir::new().unwrap();
            let journal = Journal::new(dir.path().join("j.jsonl"));
            // Zero-delay: retries are proven elsewhere (see comment below).
            let mk = |name: &str| Fixture {
                name: name.to_string(),
                path: format!("/vault/{name}.md"),
                body: format!("body of {name}"),
                key_phrases: vec![format!("{name} phrase")],
            };
            let keeps = [mk("keep_e1"), mk("keep_e2")];
            let leaves = [mk("leave_e1")];
            // MUST NOT panic — this call IS the "gate run survives" proof.
            // The real 4-attempt retry path runs with a no-op sleep.
            let (k, l) = run_arm_pass_with_sleep(
                &FailingCompleter,
                Arm::NewRules,
                1,
                &keeps,
                &leaves,
                "test-model",
                &journal,
                None,
                &|_| {},
            );
            assert_eq!((k, l), (0, 0), "errored units are never scored as hits");
            let lines = journal.load();
            assert_eq!(lines.len(), 3, "every unit journaled exactly once");
            for line in lines.values() {
                assert_eq!(line.result, "error", "unit must record error, not miss");
                assert!(line.raw.is_empty(), "no raw response on an errored unit");
            }
        }

        /// Stub: first call fails with the run-5 429 text, then empty
        /// proposals. Counts every completer call.
        struct FailOnceThenEmpty {
            remaining: std::sync::atomic::AtomicUsize,
            calls: std::sync::atomic::AtomicUsize,
        }

        impl LlmCompleter for FailOnceThenEmpty {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if self
                    .remaining
                    .fetch_sub(1, std::sync::atomic::Ordering::SeqCst)
                    > 1
                {
                    return Err(anyhow::anyhow!(
                        "missing content in /v1/chat/completions response (HTTP 429 Too Many Requests)"
                    ));
                }
                Ok(serde_json::json!({ "proposals": [] }).to_string())
            }
        }

        /// FOLD-A item 3 (M) unit test: retry-then-succeed — one 429 then
        /// success. The wrapper retries (2 attempts) and the unit journals a
        /// legitimate result with the raw response captured. Sleeps are
        /// injected as a no-op so the test is instant and deterministic.
        /// FOLD-B: the hit comes from the REAL write path — the first ingest
        /// runs with a fact-emitting stub (production writer stamps
        /// `fact_add`), and the journaled unit rides the watermark skip on
        /// the second ingest of the same doc. No DDL mutation anywhere.
        #[test]
        fn retry_then_succeed_journals_hit_and_counts_attempts() {
            with_scratch_brain(|| {
                let dir = tempfile::TempDir::new().unwrap();
                let journal = Journal::new(dir.path().join("j.jsonl"));
                let mut conn = open_in_memory().unwrap();
                let fix = Fixture {
                    name: "keep_hit".to_string(),
                    path: "/vault/keep_hit.md".to_string(),
                    body: "phoenix ledger watermark quux".to_string(),
                    key_phrases: vec!["phoenix ledger watermark quux".to_string()],
                };
                // First ingest establishes the doc + watermark AND writes the
                // doc-scoped fact via the real synthesis path.
                let (doc_id, bodies) = run_one(
                    &mut conn,
                    &fix,
                    &OneFactCompleter {
                        body: "the phoenix ledger watermark quux holds".to_string(),
                    },
                    "test-model",
                )
                .expect("first ingest succeeds");
                assert!(phrases_hit(&bodies, &fix.key_phrases));
                // Retry-then-succeed at the completer seam: 1 x 429 then success.
                // (The unit's own ingest rides the watermark skip after the
                // first pass, so the wrapper is exercised via a direct call.)
                let line = {
                    let inner = FailOnceThenEmpty {
                        remaining: std::sync::atomic::AtomicUsize::new(2),
                        calls: std::sync::atomic::AtomicUsize::new(0),
                    };
                    let raw = RawCaptureCompleter {
                        inner: &inner,
                        last_raw: Mutex::new(String::new()),
                    };
                    let retry = RetryingCompleter::with_sleep(&raw, &|_| {});
                    let completer = ArmCompleter {
                        inner: &retry,
                        arm: Arm::PreRule,
                    };
                    let out = completer
                        .complete("system prompt", "user prompt")
                        .expect("retry-then-succeed must succeed on attempt 2");
                    assert!(
                        out.contains("proposals"),
                        "raw response must be the empty proposal batch"
                    );
                    assert_eq!(
                        inner.calls.load(std::sync::atomic::Ordering::SeqCst),
                        2,
                        "retry-then-succeed must issue exactly 2 attempts"
                    );
                    // seed_doc_and_chunk re-inserts the fixture chunk on the
                    // second ingest, colliding with UNIQUE(doc_id, content_hash)
                    // — clear it first, exactly as `duplicate_watermark_check`
                    // does (the watermark lives on the documents row).
                    conn.execute("DELETE FROM chunks WHERE doc_id = ?1", [doc_id])
                        .unwrap();
                    // Now journal the unit: watermark skip (zero extra calls),
                    // the REALLY-written fact_add scores a hit.
                    execute_unit_on_conn(
                        &mut conn,
                        &fix,
                        &EmptyProposalCompleter,
                        "test-model",
                        Arm::PreRule.label(),
                        Arm::PreRule.prompt_version(),
                        1,
                        &raw,
                        &journal,
                    )
                };
                assert_eq!(line.result, "hit", "the unit must score its written fact");
                assert_eq!(line.arm, Arm::PreRule.label());
                assert_eq!(line.run, 1);
                // Journal file on disk carries the same flushed line.
                let text = fs::read_to_string(&journal.path).unwrap();
                assert_eq!(text.lines().count(), 1, "one flushed JSONL line");
            });
        }

        /// Always fails with the run-5 429 text plus a server-provided
        /// Retry-After. Counts attempts.
        struct AlwaysFail429 {
            calls: std::sync::atomic::AtomicUsize,
        }

        impl AlwaysFail429 {
            fn new() -> AlwaysFail429 {
                AlwaysFail429 {
                    calls: std::sync::atomic::AtomicUsize::new(0),
                }
            }
        }

        impl LlmCompleter for AlwaysFail429 {
            fn complete(&self, _system: &str, _user: &str) -> Result<String> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Err(anyhow::anyhow!(
                    "missing content in /v1/chat/completions response \
                     (HTTP 429 Too Many Requests); Retry-After: 30"
                ))
            }
        }

        /// FOLD-A item 3 (M): exhausted retries journal `error` after exactly
        /// 4 attempts (no panic).
        #[test]
        fn exhausted_retries_journal_error_after_max_attempts() {
            let dir = tempfile::TempDir::new().unwrap();
            let journal = Journal::new(dir.path().join("j.jsonl"));
            let inner = AlwaysFail429::new();
            let raw = RawCaptureCompleter {
                inner: &inner,
                last_raw: Mutex::new(String::new()),
            };
            let retry = RetryingCompleter::with_sleep(&raw, &|_| {});
            let completer = ArmCompleter {
                inner: &retry,
                arm: Arm::NewRules,
            };
            let mut conn = open_in_memory().unwrap();
            let fix = Fixture {
                name: "keep_dead".to_string(),
                path: "/vault/keep_dead.md".to_string(),
                body: "dead fixture body".to_string(),
                key_phrases: vec!["dead fixture phrase".to_string()],
            };
            let line = execute_unit_on_conn(
                &mut conn,
                &fix,
                &completer,
                "test-model",
                Arm::NewRules.label(),
                Arm::NewRules.prompt_version(),
                1,
                &raw,
                &journal,
            );
            assert_eq!(
                inner.calls.load(std::sync::atomic::Ordering::SeqCst),
                RETRY_MAX_ATTEMPTS as usize,
                "exactly 4 attempts, then the final error surfaces"
            );
            assert_eq!(line.result, "error");
        }

        /// FOLD-A item 3 (M): a `Retry-After: N` in the error text overrides
        /// the exponential schedule (all four sleeps are N seconds).
        #[test]
        fn retry_after_seconds_are_honored_over_backoff() {
            let inner = AlwaysFail429::new();
            let slept: std::sync::Arc<Mutex<Vec<u64>>> =
                std::sync::Arc::new(Mutex::new(Vec::new()));
            let slept2 = std::sync::Arc::clone(&slept);
            let sleep = move |s: u64| slept2.lock().unwrap().push(s);
            let retry = RetryingCompleter::with_sleep(&inner, &sleep);
            let out = retry.complete("sys", "user");
            assert!(out.is_err(), "exhausted retries surface the final error");
            assert_eq!(
                *slept.lock().unwrap(),
                vec![30, 30, 30],
                "Retry-After: 30 honored on every retry (4 attempts -> 3 sleeps)"
            );
            assert_eq!(
                inner.calls.load(std::sync::atomic::Ordering::SeqCst),
                RETRY_MAX_ATTEMPTS as usize
            );
        }

        fn resume_fixture(name: &str) -> Fixture {
            Fixture {
                name: name.to_string(),
                path: format!("/vault/{name}.md"),
                body: format!("body of {name}"),
                key_phrases: vec![format!("{name} phrase")],
            }
        }

        /// FOLD-A item 4 (B/G/L): fresh run journals every unit; a resumed
        /// pass over the same journal makes ZERO completer calls and returns
        /// the journaled stats.
        #[test]
        fn resume_full_journal_skips_all_units_with_zero_calls() {
            let dir = tempfile::TempDir::new().unwrap();
            let journal = Journal::new(dir.path().join("j.jsonl"));
            let keeps = [resume_fixture("keep_r1"), resume_fixture("keep_r2")];
            let leaves = [resume_fixture("leave_r1")];
            let stub = EmptyProposalCompleter;
            // Fresh pass: every unit calls the completer, journal gets 3 lines.
            let counter1 = CountingCompleter {
                inner: &stub,
                calls: std::sync::atomic::AtomicUsize::new(0),
            };
            let (k, l) = run_arm_pass(
                &counter1,
                Arm::NewRules,
                1,
                &keeps,
                &leaves,
                "test-model",
                &journal,
                None,
            );
            assert_eq!((k, l), (0, 0), "empty proposals never score a hit");
            assert_eq!(
                counter1.calls.load(std::sync::atomic::Ordering::SeqCst),
                3,
                "fresh run calls the completer once per unit"
            );
            let text = fs::read_to_string(&journal.path).unwrap();
            assert_eq!(text.lines().count(), 3, "one JSONL line per unit");
            for l in text.lines() {
                let line: JournalLine = serde_json::from_str(l).unwrap();
                assert_eq!(line.result, "miss");
                assert_eq!(line.key.len(), 64, "key is sha256 hex");
                assert!(
                    !line.ts.is_empty() && line.ts.contains('T'),
                    "ts must be an RFC3339 timestamp: {}",
                    line.ts
                );
            }
            // Full resume: same keys, journaled hit/miss -> zero completer
            // calls; stats come from the journal.
            let resumed = journal.load();
            let counter2 = CountingCompleter {
                inner: &stub,
                calls: std::sync::atomic::AtomicUsize::new(0),
            };
            let (k, l) = run_arm_pass(
                &counter2,
                Arm::NewRules,
                1,
                &keeps,
                &leaves,
                "test-model",
                &journal,
                Some(&resumed),
            );
            assert_eq!((k, l), (0, 0));
            assert_eq!(
                counter2.calls.load(std::sync::atomic::Ordering::SeqCst),
                0,
                "full resume must make ZERO completer calls"
            );
        }

        /// FOLD-A item 4 (B/G/L): resume re-runs ONLY units journaled
        /// `error` (or absent); journaled hit/miss units stay skipped.
        #[test]
        fn resume_reruns_only_errored_units() {
            let dir = tempfile::TempDir::new().unwrap();
            let journal = Journal::new(dir.path().join("j.jsonl"));
            let keeps = [resume_fixture("keep_x1"), resume_fixture("keep_x2")];
            let stub = EmptyProposalCompleter;
            // Pre-journal: unit 1 errored, unit 2 missed.
            let err_line = JournalLine {
                ts: chrono::Utc::now().to_rfc3339(),
                arm: Arm::NewRules.label().to_string(),
                run: 1,
                fixture: keeps[0].name.clone(),
                key: unit_key(
                    "test-model",
                    Arm::NewRules.prompt_version(),
                    &sha256_hex(&keeps[0].body),
                ),
                result: "error".to_string(),
                raw: String::new(),
            };
            let miss_line = JournalLine {
                ts: chrono::Utc::now().to_rfc3339(),
                arm: Arm::NewRules.label().to_string(),
                run: 1,
                fixture: keeps[1].name.clone(),
                key: unit_key(
                    "test-model",
                    Arm::NewRules.prompt_version(),
                    &sha256_hex(&keeps[1].body),
                ),
                result: "miss".to_string(),
                raw: String::new(),
            };
            journal.append(&err_line);
            journal.append(&miss_line);
            let resumed = journal.load();
            let counter = CountingCompleter {
                inner: &stub,
                calls: std::sync::atomic::AtomicUsize::new(0),
            };
            let (k, _) = run_arm_pass(
                &counter,
                Arm::NewRules,
                1,
                &keeps,
                &[],
                "test-model",
                &journal,
                Some(&resumed),
            );
            assert_eq!(
                counter.calls.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "only the errored unit is re-run; the missed unit stays skipped"
            );
            assert_eq!(k, 0);
            // The re-run REPLACED the error with a fresh result in the journal.
            let reloaded = journal.load();
            let key0 = unit_key(
                "test-model",
                Arm::NewRules.prompt_version(),
                &sha256_hex(&keeps[0].body),
            );
            assert_eq!(reloaded[&key0].result, "miss");
        }

        // ---- FOLD-B item 2: manifest verification ----

        /// Copy the real fixture dir (160 files + manifest) so the tamper
        /// test can violate the manifest without touching the tree.
        fn copy_fixture_dir() -> PathBuf {
            let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out");
            let dst = tempfile::TempDir::new().unwrap();
            for entry in fs::read_dir(&src).unwrap() {
                let p = entry.unwrap().path();
                fs::copy(&p, dst.path().join(p.file_name().unwrap())).unwrap();
            }
            dst.keep()
        }

        /// FOLD-B item 2: load_fixtures verifies every .md + .json sidecar
        /// hash against the manifest; a tampered body fails LOUD, naming the
        /// offending fixture.
        #[test]
        fn tampered_fixture_body_fails_load_naming_the_file() {
            let dir = copy_fixture_dir();
            let (keeps_before, leaves_before) = load_fixtures(&dir);
            assert_eq!(keeps_before.len() + leaves_before.len(), 80);
            let victim = dir.join("keep_01.md");
            let mut body = fs::read_to_string(&victim).unwrap();
            body.push_str("\ntampered tail");
            fs::write(&victim, &body).unwrap();
            let err = std::panic::catch_unwind(|| load_fixtures(&dir)).unwrap_err();
            let msg = err
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            assert!(
                msg.contains("keep_01.md"),
                "failure must NAME the offending file: {msg}"
            );
            assert!(msg.contains("hash mismatch"), "failure must say WHY: {msg}");
        }

        // ---- FOLD-B item 3: schedule (J + I) ----

        /// run3_needed: both runs >= floor → skip (decided pass).
        #[test]
        fn run3_skipped_when_both_runs_above_floor() {
            assert!(!run3_needed([40, 39], [39, 38], [5, 6], [2, 3], (38, 20)));
        }

        /// run3_needed: both runs < floor → skip (decided FAIL).
        #[test]
        fn run3_skipped_when_both_runs_below_floor() {
            assert!(!run3_needed([30, 31], [20, 21], [5, 6], [2, 3], (38, 20)));
        }

        /// run3_needed: straddle across the floor → RUN.
        #[test]
        fn run3_fires_on_floor_straddle() {
            assert!(run3_needed([40, 30], [39, 30], [5, 6], [2, 3], (38, 20)));
        }

        /// run3_needed: leave-ratio undecidable (a_leave straddles the 20
        /// noise floor) → RUN.
        #[test]
        fn run3_fires_when_leave_ratio_undecided() {
            // a_leave straddles the noise floor (20 vs 19): criterion 3 is
            // inert in one run and decided in the other.
            assert!(run3_needed([40, 40], [39, 39], [20, 19], [5, 5], (38, 20)));
            // Ratio present in both runs and decided differently under the
            // SHARED amended predicate (fold T3-1d M1): 17/30 = 56.7% passes
            // the <= 60% bar, 19/30 = 63.3% fails it → straddle → run 3.
            // (The pre-M1 pair [13, 12] over a=24 straddled only under the
            // stale 50% bar; under the amended bar both runs pass.)
            assert!(run3_needed(
                [40, 40],
                [39, 39],
                [30, 30],
                [17, 19],
                (38, 20)
            ));
        }

        /// Fold T3-1d M1: a run sitting in the 50–60% band (a=30, b=17:
        /// 17*5=85 <= 30*3=90 passes the amended bar, 17*2=34 > 30 failed
        /// the old one) is DECIDED by the scheduler — both runs agree on
        /// pass, so no run 3 fires. This is the case the old 50% bar in
        /// `run3_needed` would have adjudicated FAIL while `adjudicate`
        /// said PASS (the M1 defect).
        #[test]
        fn run3_not_needed_when_both_runs_sit_in_amended_band() {
            assert!(!run3_needed(
                [40, 40],
                [39, 39],
                [30, 30],
                [17, 17],
                (38, 20)
            ));
            // The shared predicate agrees with adjudicate on the verdict.
            assert!(c3_pass(30, 17), "17/30 = 56.7% is inside the <= 60% bar");
        }

        /// Fold T3-1d M1: one run in the amended band (new-pass) and one
        /// above 60% (new-fail) is a genuine straddle → run 3 fires. Under
        /// the stale 50% bar both runs "failed" and the scheduler skipped
        /// run 3 while the amended verdict disagreed.
        #[test]
        fn run3_fires_when_amended_predicate_straddles() {
            assert!(run3_needed(
                [40, 40],
                [39, 39],
                [30, 30],
                [17, 19],
                (38, 20)
            ));
        }

        /// run3_needed: <=1-loss criterion undecidable (straddles) → RUN.
        #[test]
        fn run3_fires_when_loss_criterion_undecided() {
            // arm (b) loses 0 in run 1 and 2 in run 2 → undecided.
            assert!(run3_needed([40, 40], [40, 38], [5, 6], [2, 3], (38, 20)));
        }

        /// median_of_runs: 3 entries → middle; 2 decided entries → the
        /// LOWER (verdict-equivalent to median-of-3); 1 entry → itself.
        #[test]
        fn median_of_runs_matches_median_of_three_semantics() {
            assert_eq!(median_of_runs(&[40, 37, 39]), 39);
            assert_eq!(median_of_runs(&[40, 37]), 37, "2-run median is the lower");
            assert_eq!(median_of_runs(&[37]), 37);
        }

        // ---- FOLD-B item 4: report from journal ----

        fn journal_line(arm: &str, run: usize, fixture: &str, result: &str) -> JournalLine {
            JournalLine {
                ts: chrono::Utc::now().to_rfc3339(),
                arm: arm.to_string(),
                run,
                fixture: fixture.to_string(),
                key: format!("k-{arm}-{run}-{fixture}"),
                result: result.to_string(),
                raw: String::new(),
            }
        }

        /// FOLD-B item 4 (G): write a small journal file, rebuild the report
        /// from it, and assert the three criteria verdicts — including the
        /// hit/miss/error mix (error → loud failure, never a partial score).
        #[test]
        fn report_is_a_pure_function_of_the_journal() {
            let la = Arm::PreRule.label();
            let lb = Arm::NewRules.label();

            // Case 1: everything passes. a=40 keeps/24 leaves hit per run,
            // b=39 keeps/10 leaves per run → c1 pass, c2 pass, c3 pass.
            let dir = tempfile::TempDir::new().unwrap();
            let journal = Journal::new(dir.path().join("j.jsonl"));
            for run in 1..=3 {
                for i in 0..40 {
                    journal.append(&journal_line(la, run, &format!("keep_{i:02}"), "hit"));
                }
                for i in 0..24 {
                    journal.append(&journal_line(la, run, &format!("leave_out_{i:02}"), "hit"));
                }
                for i in 0..39 {
                    journal.append(&journal_line(lb, run, &format!("keep_{i:02}"), "hit"));
                }
                for i in 0..10 {
                    journal.append(&journal_line(lb, run, &format!("leave_out_{i:02}"), "hit"));
                }
                for i in 0..16 {
                    journal.append(&journal_line(
                        la,
                        run,
                        &format!("leave_out_{:02}", 24 + i),
                        "miss",
                    ));
                    journal.append(&journal_line(
                        lb,
                        run,
                        &format!("leave_out_{:02}", 10 + i),
                        "miss",
                    ));
                }
            }
            let report =
                report_from_journal(&journal.lines()).expect("a clean journal builds a report");
            let v = report.verdicts.expect("two arms adjudicated");
            assert!(v.c1_keep_floor.decided && v.c1_keep_floor.passed);
            assert!(v.c2_loss_le_1.decided && v.c2_loss_le_1.passed);
            assert!(v.c3_leave_ratio.decided && v.c3_leave_ratio.passed);
            assert_eq!(report.arms.len(), 2);
            assert_eq!(report.arms[0].keep_hits_runs, vec![40, 40, 40]);
            assert_eq!(median_of_runs(&report.arms[1].keep_hits_runs), 39);

            // Case 2: c1 fails (b keep 37 < 38), c2 fails (loss 3 > 1),
            // c3 passes (a_leave 24 >= 20, b_leave 10 <= 60% of 24).
            let lines: Vec<JournalLine> = (1..=2)
                .flat_map(|run| {
                    let mut v = Vec::new();
                    for i in 0..40 {
                        v.push(journal_line(la, run, &format!("keep_{i:02}"), "hit"));
                        if i < 37 {
                            v.push(journal_line(lb, run, &format!("keep_{i:02}"), "hit"));
                        } else {
                            v.push(journal_line(lb, run, &format!("keep_{i:02}"), "miss"));
                        }
                    }
                    for i in 0..24 {
                        v.push(journal_line(la, run, &format!("leave_out_{i:02}"), "hit"));
                    }
                    for i in 0..10 {
                        v.push(journal_line(lb, run, &format!("leave_out_{i:02}"), "hit"));
                    }
                    v
                })
                .collect();
            let report = report_from_journal(&lines).expect("clean journal");
            let v = report.verdicts.unwrap();
            assert!(!v.c1_keep_floor.passed, "37 < 38 must FAIL c1");
            assert!(!v.c2_loss_le_1.passed, "loss of 3 > 1 must FAIL c2");
            assert!(v.c3_leave_ratio.decided && v.c3_leave_ratio.passed);
        }

        /// FOLD-B item 4 (G): an `error` unit in the journal makes
        /// report_from_journal FAIL LOUD — criteria are never asserted over
        /// partial data.
        #[test]
        fn journal_with_error_units_fails_loud() {
            let lines = vec![
                journal_line(Arm::PreRule.label(), 1, "keep_00", "hit"),
                journal_line(Arm::NewRules.label(), 1, "keep_00", "error"),
            ];
            let err = report_from_journal(&lines).unwrap_err();
            assert!(
                err.contains("journal incomplete: 1 error units"),
                "fail loud naming the error count: {err}"
            );
        }

        // ---- FOLD-B item 5: pool ----

        /// pool_size_from_env: default 1, clamped to 1..=8, garbage → 1.
        #[test]
        fn pool_env_parses_and_clamps() {
            assert_eq!(pool_size_from_env(None), 1);
            assert_eq!(pool_size_from_env(Some("")), 1);
            assert_eq!(pool_size_from_env(Some("garbage")), 1);
            assert_eq!(pool_size_from_env(Some("3")), 3);
            assert_eq!(pool_size_from_env(Some("0")), 1);
            assert_eq!(pool_size_from_env(Some("99")), 8);
        }

        /// FOLD-B item 5 (C): with POOL=1 the journal bytes are IDENTICAL
        /// to the sequential (fold-A) ordering modulo timestamps, and a
        /// POOL=4 run produces the same key→result set (serialized appends,
        /// per-unit DBs).
        #[test]
        fn pool_one_matches_sequential_order_and_pool_four_matches_set() {
            let mk = |name: &str| Fixture {
                name: name.to_string(),
                path: format!("/vault/{name}.md"),
                body: format!("body of {name}"),
                key_phrases: vec![format!("{name} phrase")],
            };
            let keeps = [mk("keep_p1"), mk("keep_p2"), mk("keep_p3")];
            let leaves = [mk("leave_p1")];
            let stub = EmptyProposalCompleter;

            let strip = |text: String| -> String {
                text.lines()
                    .map(|l| {
                        let mut line: serde_json::Value = serde_json::from_str(l).unwrap();
                        line["ts"] = serde_json::Value::String(String::new());
                        line.to_string()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };

            // Pool = 1, twice: identical bytes modulo ts (fold-A order).
            let dir = tempfile::TempDir::new().unwrap();
            let j1 = Journal::new(dir.path().join("j1.jsonl"));
            run_arm_pass_with_pool(
                &stub,
                Arm::NewRules,
                1,
                &keeps,
                &leaves,
                "test-model",
                &j1,
                None,
                &|_| {},
                1,
            );
            let j2 = Journal::new(dir.path().join("j2.jsonl"));
            run_arm_pass_with_pool(
                &stub,
                Arm::NewRules,
                1,
                &keeps,
                &leaves,
                "test-model",
                &j2,
                None,
                &|_| {},
                1,
            );
            assert_eq!(
                strip(fs::read_to_string(&j1.path).unwrap()),
                strip(fs::read_to_string(&j2.path).unwrap()),
                "POOL=1 must be byte-identical modulo timestamps"
            );
            // Ordering: fixture order preserved.
            let order: Vec<&str> = fs::read_to_string(&j1.path)
                .unwrap()
                .lines()
                .map(|l| {
                    let line: JournalLine = serde_json::from_str(l).unwrap();
                    line.fixture.leak() as &str
                })
                .collect();
            assert_eq!(order, ["keep_p1", "keep_p2", "keep_p3", "leave_p1"]);

            // Pool = 4: same key→result SET, order may differ.
            let j3 = Journal::new(dir.path().join("j3.jsonl"));
            run_arm_pass_with_pool(
                &stub,
                Arm::NewRules,
                1,
                &keeps,
                &leaves,
                "test-model",
                &j3,
                None,
                &|_| {},
                4,
            );
            let as_map = |text: String| -> Vec<(String, String, usize, String)> {
                let mut v: Vec<_> = text
                    .lines()
                    .map(|l| {
                        let line: JournalLine = serde_json::from_str(l).unwrap();
                        (line.key, line.result, line.run, line.fixture)
                    })
                    .collect();
                v.sort();
                v
            };
            assert_eq!(
                as_map(fs::read_to_string(&j1.path).unwrap()),
                as_map(fs::read_to_string(&j3.path).unwrap()),
                "POOL=4 must produce the same unit results"
            );
            let _ = strip;
        }

        // =================================================================
        // label-harvest (specs/2026-12-01-label-harvest, §5, §8.2): the
        // harvested leave-out realism corpus. Non-gating. Everything below
        // is additive; `load_fixtures`, the gate tests, `Journal`,
        // `with_scratch_brain` and `run_one` stay unchanged.
        // =================================================================

        /// The committed harvested corpus (spec §5.1). It may hold zero
        /// fixtures; every deterministic test passes with zero.
        fn harvested_corpus_dir() -> PathBuf {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out_harvested")
        }

        /// `HARVESTED.json` (spec §5.2). The allow-list is enforced by
        /// `deny_unknown_fields`: any other key fails the load.
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct HarvestedMeta {
            name: String,
            source: String,
            decision: String,
            doc_hashes: Vec<String>,
            redacted: bool,
            harvested_at: String,
            doc_sha256: String,
            labels_sha256: String,
        }

        /// `labels.json` (spec §5.2). `deny_unknown_fields` here and on
        /// each label: any other key fails the load (spec §5.3 rule 14).
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct HarvestedLabels {
            labels: Vec<HarvestedLabel>,
        }

        #[derive(Debug, Clone, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct HarvestedLabel {
            id: String,
            class: String,
            key_phrases: Vec<String>,
        }

        /// One loaded and validated `hv_NNN/` fixture.
        #[derive(Debug, Clone)]
        struct HarvestedFixture {
            name: String,
            body: String,
            labels: Vec<HarvestedLabel>,
        }

        /// Load every `hv_*` fixture under `dir`, in name order, and enforce
        /// the spec §5.3 label rules. `README.md` is skipped; any other
        /// non-`hv_*` entry panics (fix R12). A violation panics and names
        /// the fixture, and the label where one applies.
        fn load_harvested(dir: &Path) -> Vec<HarvestedFixture> {
            // Fix R12: only `hv_*` directories and the `README.md` file
            // may sit here; anything else fails loud and names the entry.
            let mut fixture_dirs: Vec<PathBuf> = Vec::new();
            for entry in fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("harvested corpus {}: {e}", dir.display()))
            {
                let path = entry.unwrap().path();
                let entry_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if path.is_dir() {
                    assert!(
                        entry_name.starts_with("hv_"),
                        "harvested corpus {}: unexpected directory {entry_name:?}; \
                         fixture directories are named hv_NNN",
                        dir.display()
                    );
                    fixture_dirs.push(path);
                } else {
                    assert!(
                        entry_name == "README.md",
                        "harvested corpus {}: unexpected file {entry_name:?}; only README.md \
                         and hv_NNN/ directories belong here (packs never enter the corpus)",
                        dir.display()
                    );
                }
            }
            fixture_dirs.sort();
            fixture_dirs.iter().map(|d| load_one_harvested(d)).collect()
        }

        /// Load one `hv_*` directory and enforce spec §5.3 rules 1-10 and
        /// 12-14 (rule 11 — corpus layout — is `load_harvested`'s).
        fn load_one_harvested(dir: &Path) -> HarvestedFixture {
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            let read = |file: &str| -> Vec<u8> {
                fs::read(dir.join(file))
                    .unwrap_or_else(|e| panic!("harvested fixture {name}: {file}: {e}"))
            };
            let doc_bytes = read("doc.md");
            let labels_bytes = read("labels.json");
            let meta_bytes = read("HARVESTED.json");
            // Fix R20 (owner OQ-3): banned committed-file keys, checked
            // before parsing so the lint names them.
            for (file, bytes) in [
                ("labels.json", &labels_bytes),
                ("HARVESTED.json", &meta_bytes),
            ] {
                if let Err(msg) = lint_banned_keys(&name, file, bytes) {
                    panic!("{msg}");
                }
            }
            let meta: HarvestedMeta = serde_json::from_slice(&meta_bytes).unwrap_or_else(|e| {
                panic!("harvested fixture {name}: bad HARVESTED.json (allow-listed keys only): {e}")
            });
            // Owner OQ-3: exactly "harvested"; no proposal id in git.
            assert!(
                meta.source == "harvested",
                "harvested fixture {name}: HARVESTED.json source must be exactly \"harvested\""
            );
            // Fix R13: `name` is the fixture directory; `decision` is a
            // harvested proposal status (spec §3.1, §4.1).
            assert!(
                meta.name == name,
                "harvested fixture {name}: HARVESTED.json name {:?} must equal the directory name",
                meta.name
            );
            assert!(
                meta.decision == "rejected" || meta.decision == "partial",
                "harvested fixture {name}: HARVESTED.json decision must be \"rejected\" or \"partial\""
            );
            // Fix R20: `harvested_at` is a `YYYY-MM-DD` date; each
            // `doc_hashes` entry has the `documents.hash` shape (sha256 hex).
            assert!(
                chrono::NaiveDate::parse_from_str(&meta.harvested_at, "%Y-%m-%d").is_ok(),
                "harvested fixture {name}: HARVESTED.json harvested_at must be a YYYY-MM-DD date"
            );
            for hash in &meta.doc_hashes {
                assert!(
                    hash.len() == 64
                        && hash
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                    "harvested fixture {name}: HARVESTED.json doc_hashes entries must be 64 \
                     lowercase sha256 hex chars (documents.hash)"
                );
            }
            // Rule 7.
            assert!(
                meta.redacted,
                "harvested fixture {name}: HARVESTED.json redacted must be true"
            );
            assert!(
                !meta.doc_hashes.is_empty(),
                "harvested fixture {name}: HARVESTED.json doc_hashes must not be empty"
            );
            // Rule 6.
            assert_eq!(
                meta.doc_sha256,
                sha256_bytes(&doc_bytes),
                "harvested fixture {name}: doc.md sha256 mismatch — refusing tampered bytes"
            );
            assert_eq!(
                meta.labels_sha256,
                sha256_bytes(&labels_bytes),
                "harvested fixture {name}: labels.json sha256 mismatch — refusing tampered bytes"
            );
            let body = String::from_utf8(doc_bytes)
                .unwrap_or_else(|e| panic!("harvested fixture {name}: doc.md is not UTF-8: {e}"));
            // Spec §8.2 #24: the privacy lint runs on every loaded fixture.
            if let Err(msg) = lint_harvested(&name, &body, &String::from_utf8_lossy(&labels_bytes))
            {
                panic!("{msg}");
            }
            let labels: HarvestedLabels = serde_json::from_slice(&labels_bytes)
                .unwrap_or_else(|e| panic!("harvested fixture {name}: bad labels.json: {e}"));
            let norm_body = normalize(&body);
            let ctx = assemble_bench_context(&harvested_replay_path(&name), &body);
            let slice = surviving_doc_slice(&ctx, &body);
            let norm_slice = normalize(slice);
            // `n` is reused below for the phrase count, so name this one apart.
            let window_chars = slice.chars().count();
            // Fix R4: label ids are unique within a fixture; the journal
            // key is `<name>#<id>`, so a duplicate would collapse.
            let mut seen_ids = std::collections::HashSet::new();
            for label in &labels.labels {
                assert!(
                    seen_ids.insert(label.id.as_str()),
                    "harvested fixture {name}: duplicate label id {}",
                    label.id
                );
            }
            for label in &labels.labels {
                let id = &label.id;
                // Rule 1.
                assert!(
                    label.class == "keep" || label.class == "leave_out",
                    "harvested fixture {name} label {id}: class must be keep or leave_out"
                );
                // Rule 2.
                let n = label.key_phrases.len();
                assert!(
                    (1..=4).contains(&n),
                    "harvested fixture {name} label {id}: needs 1 to 4 key phrases, has {n}"
                );
                let normed: Vec<String> = label.key_phrases.iter().map(|p| normalize(p)).collect();
                for (i, a) in normed.iter().enumerate() {
                    // Fix R2: "" is a substring of every body, so an empty
                    // phrase would pass rule 3 and always hit.
                    assert!(
                        !a.is_empty(),
                        "harvested fixture {name} label {id}: empty or whitespace-only key phrase"
                    );
                    assert!(
                        !normed[i + 1..].contains(a),
                        "harvested fixture {name} label {id}: duplicate key phrase {a:?} after normalization"
                    );
                    // Rule 3.
                    match phrase_window(&norm_body, &norm_slice, a) {
                        PhraseWindow::InWindow => {}
                        PhraseWindow::MissingFromDoc => panic!(
                            "harvested fixture {name} label {id}: key phrase {a:?} missing from doc.md (not a substring of the full document)"
                        ),
                        PhraseWindow::TruncatedOut => panic!(
                            "harvested fixture {name} label {id}: key phrase {a:?} truncated out of synthesis window (only the first {window_chars} characters of doc.md reach the model; move the passage up or trim the text before it)"
                        ),
                    }
                }
            }
            // Rule 4.
            assert!(
                labels.labels.iter().any(|l| l.class == "leave_out"),
                "harvested fixture {name}: needs at least one leave_out label"
            );
            // Rule 5: no cross-class containment, both directions.
            for keep in labels.labels.iter().filter(|l| l.class == "keep") {
                for leave in labels.labels.iter().filter(|l| l.class == "leave_out") {
                    for k in keep.key_phrases.iter().map(|p| normalize(p)) {
                        for l in leave.key_phrases.iter().map(|p| normalize(p)) {
                            assert!(
                                !k.contains(&l) && !l.contains(&k),
                                "harvested fixture {name}: keep label {} and leave_out label {} \
                                 phrases contain each other ({k:?} / {l:?})",
                                keep.id,
                                leave.id
                            );
                        }
                    }
                }
            }
            HarvestedFixture {
                name,
                body,
                labels: labels.labels,
            }
        }

        /// Spec §8.2 #24 privacy lint, a backstop only (spec §6.4): no
        /// absolute home path and no email address in `doc.md` or
        /// `labels.json`. The message names the fixture, the file and the
        /// rule, never the matched text.
        fn lint_harvested(name: &str, doc: &str, labels_json: &str) -> Result<(), String> {
            // `regex` is an existing src-tauri dependency (no new dependency).
            let email = regex::Regex::new(
                r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}",
            )
            .expect("email pattern compiles");
            for (file, text) in [("doc.md", doc), ("labels.json", labels_json)] {
                // Fold JSON-escaped backslashes (`\\` in labels.json) so a
                // Windows path is caught in either file.
                let folded = text.to_lowercase().replace("\\\\", "\\");
                // Fix: T3 nits: case-folded, like the Windows check.
                let rule = if folded.contains("/home/") {
                    Some("absolute home path /home/")
                } else if folded.contains("/users/") {
                    Some("absolute home path /Users/")
                } else if folded.contains("c:\\users\\") {
                    Some("absolute home path C:\\Users\\")
                } else if email.is_match(text) {
                    Some("email address")
                } else {
                    None
                };
                if let Some(rule) = rule {
                    return Err(format!(
                        "harvested fixture {name}: {file} holds an {rule} \
                         (privacy lint; scrub by hand before promotion)"
                    ));
                }
            }
            Ok(())
        }

        /// Fix R20 (owner OQ-3): keys no committed file may carry.
        const BANNED_COMMITTED_KEYS: [&str; 3] = ["proposal_id", "doc_path", "reject_reason"];

        /// Privacy lint, banned-key half: refuse any object key in
        /// `BANNED_COMMITTED_KEYS`, at any depth. Unparsable JSON passes
        /// here; the parse that follows fails loud on it.
        fn lint_banned_keys(name: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
            fn find(v: &serde_json::Value) -> Option<&'static str> {
                match v {
                    serde_json::Value::Object(map) => BANNED_COMMITTED_KEYS
                        .iter()
                        .copied()
                        .find(|k| map.contains_key(*k))
                        .or_else(|| map.values().find_map(find)),
                    serde_json::Value::Array(items) => items.iter().find_map(find),
                    _ => None,
                }
            }
            let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
                return Ok(());
            };
            match find(&value) {
                Some(key) => Err(format!(
                    "harvested fixture {name}: {file} carries the banned key {key} \
                     (privacy lint, owner OQ-3: no proposal_id, path or reason in a committed file)"
                )),
                None => Ok(()),
            }
        }

        // ---- label-harvest replay core (spec §5.5) ----

        /// Harvest journal location (spec §5.5). Never `CT_GATE_JOURNAL`.
        const HARVEST_JOURNAL_ENV: &str = "CT_HARVEST_JOURNAL";

        /// `CT_HARVEST_JOURNAL` (absolute), else
        /// `<temp>/ct-harvest-journal.jsonl`. Deliberately NOT
        /// `Journal::from_env()`, which reads the gate journal variable.
        /// Fix R21: a relative value is refused; it would land the
        /// raw-completer journal inside the git working tree.
        fn harvest_journal() -> std::result::Result<Journal, String> {
            let path = match std::env::var(HARVEST_JOURNAL_ENV) {
                Ok(v) => PathBuf::from(v),
                Err(_) => std::env::temp_dir().join("ct-harvest-journal.jsonl"),
            };
            if !path.is_absolute() {
                return Err(format!(
                    "{HARVEST_JOURNAL_ENV} must be an absolute path (got {}); a relative path \
                     would write the raw-completer journal inside the working tree",
                    path.display()
                ));
            }
            // Fix R25(a): never the gate journal (truncating it would wipe
            // the gate's resume data). Compare with symlinked dirs resolved.
            let gate = std::env::var(JOURNAL_ENV)
                .map(PathBuf::from)
                .unwrap_or_else(|_| std::env::temp_dir().join("ct-gate-journal.jsonl"));
            // Run 7 CR3: a relative value is anchored at the process cwd
            // first (the cwd the gate itself would write under), so a
            // not-yet-existing relative gate file still compares correctly.
            // CR gauntlet: a DANGLING symlink must refuse before the
            // fallback — fs::write follows symlinks, so a dangling gate
            // symlink here could hijack or create the gate journal file.
            for (label, p) in [(HARVEST_JOURNAL_ENV, &path), (JOURNAL_ENV, &gate)] {
                if p.is_symlink() && !p.exists() {
                    return Err(format!(
                        "{label} ({}) is a dangling symlink; the replay never writes through one",
                        p.display()
                    ));
                }
            }
            let cwd = std::env::current_dir().unwrap_or_default();
            let resolve = |p: &Path| -> PathBuf {
                let p = &cwd.join(p);
                if let Ok(full) = p.canonicalize() {
                    return full;
                }
                match (
                    p.parent().and_then(|d| d.canonicalize().ok()),
                    p.file_name(),
                ) {
                    (Some(dir), Some(file)) => dir.join(file),
                    _ => p.to_path_buf(),
                }
            };
            if resolve(&path) == resolve(&gate) {
                return Err(format!(
                    "{HARVEST_JOURNAL_ENV} resolves to the gate journal ({JOURNAL_ENV}, {}); \
                     choose a different file, the replay never writes the gate journal",
                    gate.display()
                ));
            }
            Ok(Journal::new(path))
        }

        /// One label's replay result; `result` is the gate vocabulary
        /// (`hit` / `miss` / `error`).
        #[derive(Debug, Clone, PartialEq, Eq)]
        struct HarvestedLabelResult {
            fixture: String,
            label: String,
            class: String,
            result: &'static str,
        }

        /// Keep hits / keep labels, leave-out restatements / leave-out
        /// labels, and errors (labels whose fixture errored).
        #[derive(Debug, Clone, Default, PartialEq, Eq)]
        struct HarvestedTally {
            keep_hits: usize,
            keep_labels: usize,
            leave_hits: usize,
            leave_labels: usize,
            errors: usize,
        }

        impl HarvestedTally {
            fn add(&mut self, class: &str, result: &str) {
                let hit = result == UnitOutcome::Hit.as_str();
                if class == "keep" {
                    self.keep_labels += 1;
                    self.keep_hits += usize::from(hit);
                } else {
                    self.leave_labels += 1;
                    self.leave_hits += usize::from(hit);
                }
                self.errors += usize::from(result == UnitOutcome::Error.as_str());
            }
        }

        /// The replay report: per label, per fixture and in total. It
        /// carries no rate and gates nothing.
        #[derive(Debug)]
        struct HarvestedReport {
            labels: Vec<HarvestedLabelResult>,
            per_fixture: Vec<(String, HarvestedTally)>,
            total: HarvestedTally,
        }

        /// Replay core: each fixture runs through the existing `run_one` on
        /// its own fresh in-memory database, seeded at
        /// `harvested/<name>.md`; each label is scored with `phrases_hit`
        /// over that fixture's fact bodies. One journal line per label,
        /// `fixture` = `key` = `<name>#<label id>` (a per-fixture key would
        /// collapse labels under the last-line-per-key rule). A failure is
        /// the result `error` for that fixture's labels; the run continues.
        /// The core only appends; the entry truncates (`replay_in_scratch`).
        fn replay_harvested_core(
            fixtures: &[HarvestedFixture],
            completer: &dyn LlmCompleter,
            journal: &Journal,
            watermark_model: &str,
        ) -> HarvestedReport {
            let mut report = HarvestedReport {
                labels: Vec::new(),
                per_fixture: Vec::new(),
                total: HarvestedTally::default(),
            };
            for hf in fixtures {
                // Fresh capture per fixture: `raw` stays "" when nothing
                // was captured (for example on a provider error).
                let raw = RawCaptureCompleter {
                    inner: completer,
                    last_raw: Mutex::new(String::new()),
                };
                let fix = Fixture {
                    name: hf.name.clone(),
                    path: harvested_replay_path(&hf.name),
                    body: hf.body.clone(),
                    key_phrases: vec![],
                };
                let bodies = open_in_memory()
                    .map_err(|e| format!("open_in_memory failed for {}: {e:#}", hf.name))
                    .and_then(|mut conn| {
                        run_one(&mut conn, &fix, &raw, watermark_model).map(|(_, b)| b)
                    });
                if let Err(e) = &bodies {
                    eprintln!("[leave_out_harvested] fixture {} errored: {e}", hf.name);
                }
                let raw_text = raw.last_raw.lock().unwrap().clone();
                let mut tally = HarvestedTally::default();
                for label in &hf.labels {
                    let result = match &bodies {
                        Ok(b) if phrases_hit(b, &label.key_phrases) => UnitOutcome::Hit,
                        Ok(_) => UnitOutcome::Miss,
                        Err(_) => UnitOutcome::Error,
                    }
                    .as_str();
                    let unit = format!("{}#{}", hf.name, label.id);
                    journal.append(&JournalLine {
                        ts: chrono::Utc::now().to_rfc3339(),
                        arm: "b".to_string(),
                        run: 1,
                        fixture: unit.clone(),
                        key: unit,
                        result: result.to_string(),
                        raw: raw_text.clone(),
                    });
                    tally.add(&label.class, result);
                    report.total.add(&label.class, result);
                    report.labels.push(HarvestedLabelResult {
                        fixture: hf.name.clone(),
                        label: label.id.clone(),
                        class: label.class.clone(),
                        result,
                    });
                }
                report.per_fixture.push((hf.name.clone(), tally));
            }
            report
        }

        // ---- label-harvest replay entry (spec §5.5) ----

        /// Replay entry. Without `CT_LIVE_LLM=1` it returns `Ok(None)` and
        /// builds nothing. With zero committed fixtures it prints
        /// "no harvested fixtures" and returns `Ok(None)`. Otherwise it
        /// runs `replay_in_scratch` with the gate's real sleep fn. The
        /// factory returns only the OWNED base completer: the retry and arm
        /// wrappers borrow their inner completer, so they are locals inside
        /// `replay_in_scratch`, never factory output.
        fn run_harvested_replay(
            make_completer: impl FnOnce() -> std::result::Result<Box<dyn LlmCompleter>, String>,
        ) -> std::result::Result<Option<HarvestedReport>, String> {
            if std::env::var(GATE_ENV).as_deref() != Ok("1") {
                eprintln!(
                    "[leave_out_harvested] {GATE_ENV} not set: harvested replay skips \
                     (never fails). The live replay is controller-executed."
                );
                return Ok(None);
            }
            let fixtures = load_harvested(&harvested_corpus_dir());
            if fixtures.is_empty() {
                println!("no harvested fixtures");
                return Ok(None);
            }
            // The gate's sleep fn (retry backoff), as the gate passes it.
            let sleep = |s: u64| std::thread::sleep(std::time::Duration::from_secs(s));
            replay_in_scratch(&fixtures, make_completer, &sleep).map(Some)
        }

        /// The shared closure body: builds the completer and runs every
        /// `run_one` inside ONE `with_scratch_brain` closure, as the gate
        /// does. The base completer goes through the same
        /// `RetryingCompleter` and `ArmCompleter` (`Arm::NewRules`, arm (b))
        /// locals for the live path and for test #21, which makes a direct
        /// call to this fn with a stub factory and a no-op sleep. The
        /// harvest journal is truncated at the start of each run, so it
        /// holds exactly one run. `CT_ALLOW_LIVE_BRAIN` is never set.
        fn replay_in_scratch(
            fixtures: &[HarvestedFixture],
            make_completer: impl FnOnce() -> std::result::Result<Box<dyn LlmCompleter>, String>,
            sleep: &(dyn Fn(u64) + Send + Sync),
        ) -> std::result::Result<HarvestedReport, String> {
            with_scratch_brain(|| -> std::result::Result<HarvestedReport, String> {
                // Fix R8: truncate first, so a failed completer build
                // never leaves the previous run's lines in the journal.
                let journal = harvest_journal()?;
                fs::write(&journal.path, "").map_err(|e| {
                    format!("truncate harvest journal {}: {e}", journal.path.display())
                })?;
                let inner = make_completer()?;
                let retry = RetryingCompleter::with_sleep(&*inner, sleep);
                let completer = ArmCompleter {
                    inner: &retry,
                    arm: Arm::NewRules,
                };
                Ok(replay_harvested_core(
                    fixtures,
                    &completer,
                    &journal,
                    PINNED_GATE_MODEL,
                ))
            })
        }

        /// Report only: per fixture and in total. No rate is asserted.
        fn print_harvested_report(report: &HarvestedReport) {
            println!("\n=== leave_out_harvested replay (report only; never gates) ===");
            println!("pinned gate model: {PINNED_GATE_MODEL}; arm (b) prompt");
            println!("run date (UTC): {}", chrono::Utc::now().to_rfc3339());
            for r in &report.labels {
                println!("{}#{} [{}]: {}", r.fixture, r.label, r.class, r.result);
            }
            let line = |name: &str, t: &HarvestedTally| {
                println!(
                    "{name}: keep hits {}/{}, leave-out restatements {}/{}, errors {}",
                    t.keep_hits, t.keep_labels, t.leave_hits, t.leave_labels, t.errors
                );
            };
            for (name, tally) in &report.per_fixture {
                line(name, tally);
            }
            line("TOTAL", &report.total);
        }

        /// The opt-in live replay (spec §5.5). Controller-executed only.
        #[test]
        #[ignore = "harvested replay: runs only with CT_LIVE_LLM=1 (controller-executed; report only)"]
        fn leave_out_harvested_live_replay() {
            let outcome = run_harvested_replay(|| {
                build_llm_completer(PINNED_GATE_MODEL)
                    .map_err(|e| format!("completer build failed: {e:#}"))?
                    .ok_or_else(|| {
                        "no generation provider configured (or strict privacy mode blocks \
                         the external arm); configure the external ZAI profile for the \
                         pinned gate model before running this replay; set \
                         CT_GATE_GENERATION_JSON to the external ZAI profile JSON"
                            .to_string()
                    })
            })
            .expect("harvested replay run failed");
            match outcome {
                None => println!(
                    "harvested replay skipped ({GATE_ENV} unset, or no harvested fixtures); \
                     nothing scored"
                ),
                Some(report) => print_harvested_report(&report),
            }
        }

        // ---- label-harvest test helpers (temp corpora only) ----

        /// #422: records every `user` argument it is handed and answers with
        /// an empty proposal batch. The
        /// `leave_out_window_check_matches_completer_input` parity pin
        /// reuses it.
        struct UserCaptureCompleter {
            users: Mutex<Vec<String>>,
        }

        impl UserCaptureCompleter {
            fn new() -> Self {
                Self {
                    users: Mutex::new(Vec::new()),
                }
            }
        }

        impl LlmCompleter for UserCaptureCompleter {
            fn complete(&self, _system: &str, user: &str) -> Result<String> {
                self.users.lock().unwrap().push(user.to_string());
                Ok(r#"{"proposals":[]}"#.to_string())
            }
        }

        /// #422 golden whole-user-string pin. Its independence from the
        /// assembly code rests on the hand-written literal below — not on
        /// call ordering (`run_one` does pass through the extracted
        /// assembly helper). The derivation names the producing symbols,
        /// never line numbers, so drift cannot stale them.
        #[test]
        fn leave_out_bench_user_prompt_matches_golden() {
            // Derivation (each part byte-exact):
            //  - "Document to analyze:\n\n"   the synthesis prompt wrapper's
            //    format! ("Document to analyze:\n\n{truncated}").
            //  - candidates line             format_candidates_section,
            //    no-candidates branch (em dash U+2014, one trailing "\n";
            //    fresh DB => none).
            //  - tier label                  assemble_librarian_context:
            //    entity_id "tier_fact::leave_out_bench" is non-empty so
            //    label_key is that id, matching neither tier arm =>
            //    WORKING CONTEXT.
            //  - header                      assemble_librarian_context's
            //    source header (symbol_name None).
            //  - "[C1] " + text              assemble_numbered_context:
            //    needle found at the chunk text; insert after the
            //    preceding '\n' (the header's end); label from the C1
            //    chunk-label constant.
            //  - trailing "\n\n"             assemble_librarian_context's
            //    tail. No structural block (fresh DB has no graph edges)
            //    and no truncation (far under CONTEXT_BYTE_LIMIT).
            const GOLDEN_USER: &str = concat!(
                "Document to analyze:\n\n",
                "CANDIDATE ENTITIES: none — propose a new entity if warranted.\n",
                "WORKING CONTEXT — summarize patterns and flag contradictions only:\n",
                "[source: golden/bench.md | lines 1-3]\n",
                "[C1] The golden fixture body.\n\n",
            );

            let fix = Fixture {
                name: "golden".into(),
                path: "golden/bench.md".into(),
                body: "The golden fixture body.".into(),
                key_phrases: vec![],
            };
            let mut conn = open_in_memory().unwrap();
            let stub = UserCaptureCompleter::new();
            let _ = run_one(&mut conn, &fix, &stub, "golden-model");
            let captured = stub.users.lock().unwrap();
            assert_eq!(captured.len(), 1, "exactly one LLM call expected");
            assert_eq!(captured[0], GOLDEN_USER);
        }

        /// Deterministic stub: when the user prompt contains a marker it
        /// emits that marker's fact bodies (`Some`) or fails (`None`);
        /// otherwise it emits an empty batch. The failure text is not
        /// retryable, so the retry wrapper surfaces it at once.
        struct ScriptedFactsCompleter {
            rules: Vec<(&'static str, Option<Vec<&'static str>>)>,
        }

        impl LlmCompleter for ScriptedFactsCompleter {
            fn complete(&self, _system: &str, user: &str) -> Result<String> {
                for (marker, bodies) in &self.rules {
                    if !user.contains(marker) {
                        continue;
                    }
                    let Some(bodies) = bodies else {
                        return Err(anyhow::anyhow!("stub provider failure for {marker}"));
                    };
                    let facts: Vec<serde_json::Value> = bodies
                        .iter()
                        .map(|b| {
                            serde_json::json!({
                                "op": "add",
                                "target_id": null,
                                "body": b,
                                "tags": [],
                                "confidence": "inferred",
                                "evidence": ["C1"]
                            })
                        })
                        .collect();
                    return Ok(serde_json::json!({
                        "proposals": [{
                            "target": {"new": {"name": "Harvested Replay", "type": "concept"}},
                            "reasoning": "unit-test stub",
                            "facts": facts,
                            "edges": [],
                            "tasks": []
                        }]
                    })
                    .to_string());
                }
                Ok(serde_json::json!({ "proposals": [] }).to_string())
            }
        }

        const HV_DOC_2: &str = "The deploy runs on Friday afternoons.\n\n\
             The index is rebuilt every night.\n";

        fn hv_labels_2() -> serde_json::Value {
            serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["the deploy runs on friday"] },
                { "id": "L2", "class": "keep", "key_phrases": ["the index is rebuilt every night"] }
            ]})
        }

        /// The two-fixture temp corpus used by the replay tests.
        fn two_fixture_corpus() -> (tempfile::TempDir, Vec<HarvestedFixture>) {
            let root = tempfile::TempDir::new().unwrap();
            write_harvested(root.path(), "hv_001", HV_DOC, &hv_labels(), |_| {});
            write_harvested(root.path(), "hv_002", HV_DOC_2, &hv_labels_2(), |_| {});
            let fixtures = load_harvested(root.path());
            (root, fixtures)
        }

        fn journal_lines_at(path: &Path) -> Vec<JournalLine> {
            Journal::new(path.to_path_buf()).lines()
        }

        /// Write one `hv_*` fixture into `root`. `meta_edit` may mutate the
        /// `HARVESTED.json` object after the sha256 values are computed.
        fn write_harvested(
            root: &Path,
            name: &str,
            doc: &str,
            labels: &serde_json::Value,
            meta_edit: impl FnOnce(&mut serde_json::Value),
        ) {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            let labels_text = serde_json::to_string_pretty(labels).unwrap();
            fs::write(dir.join("doc.md"), doc).unwrap();
            fs::write(dir.join("labels.json"), &labels_text).unwrap();
            let mut meta = serde_json::json!({
                "name": name,
                "source": "harvested",
                "decision": "partial",
                "doc_hashes": [sha256_hex("documents.hash test value")],
                "redacted": true,
                "harvested_at": "2026-12-01",
                "doc_sha256": sha256_hex(doc),
                "labels_sha256": sha256_hex(&labels_text),
            });
            meta_edit(&mut meta);
            fs::write(
                dir.join("HARVESTED.json"),
                serde_json::to_string_pretty(&meta).unwrap(),
            )
            .unwrap();
        }

        const HV_DOC: &str = "The build keeps one shared target directory.\n\n\
             The cache was warm on Tuesday morning.\n\n\
             Release notes go out after the review.\n";

        fn hv_labels() -> serde_json::Value {
            serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["the cache was warm"] },
                { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
            ]})
        }

        /// Panic message of `load_harvested(dir)`, or `None` when it loads.
        fn harvested_load_panic(dir: &Path) -> Option<String> {
            let dir = dir.to_path_buf();
            match std::panic::catch_unwind(move || load_harvested(&dir)) {
                Ok(_) => None,
                Err(payload) => Some(
                    payload
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default(),
                ),
            }
        }

        /// Spec §8.2 #22: the committed corpus loads and passes §5.3. It
        /// passes with zero fixtures.
        #[test]
        fn leave_out_harvested_fixtures_are_well_formed() {
            let dir = harvested_corpus_dir();
            assert!(
                dir.join("README.md").is_file(),
                "the harvested corpus directory carries its README.md"
            );
            let fixtures = load_harvested(&dir);
            for f in &fixtures {
                assert!(f.name.starts_with("hv_"), "{}: fixture name", f.name);
                assert!(!f.labels.is_empty(), "{}: no labels", f.name);
            }
        }

        /// End-to-end loop (lib side): one `hv_001/` with the shape the tools
        /// e2e helper drafts (trigger chunks joined by blank lines; one
        /// keep and one leave-out label from item bodies; the eight
        /// allow-listed `HARVESTED.json` keys). Text invented in-test.
        fn write_e2e_corpus(root: &Path) {
            let paras = [
                "Project Larkspur keeps every build artifact in one shared cache.",
                "The nightly job compacts the shard index before dawn.",
                "Reviewers sign off on schema changes during the Thursday sync.",
                "Old snapshots are pruned after thirty days.",
                "The staging mirror refreshes every four hours.",
            ];
            let doc = format!("{}\n", paras.join("\n\n"));
            let labels = serde_json::json!({ "labels": [
                { "id": "L1", "class": "keep",
                  "key_phrases": ["The staging mirror refreshes every four hours"] },
                { "id": "L2", "class": "leave_out",
                  "key_phrases": ["The nightly job compacts the shard index"] }
            ]});
            write_harvested(root, "hv_001", &doc, &labels, |m| {
                m["doc_hashes"] = serde_json::json!([sha256_hex(&paras.join("\n\n"))]);
            });
        }

        /// End-to-end loop (lib side): the temp corpus loads, passes the lint,
        /// and the replay core scores it with a stub that restates the
        /// leave-out phrase and keeps the keep phrase: 1/1 and 1/1. One
        /// harvest-journal line per label; the gate journal is untouched.
        #[test]
        fn leave_out_harvested_e2e_temp_corpus() {
            let corpus = tempfile::TempDir::new().unwrap();
            write_e2e_corpus(corpus.path());
            let fixtures = load_harvested(corpus.path());
            assert_eq!(fixtures.len(), 1);
            let tmp = tempfile::TempDir::new().unwrap();
            let journal = tmp.path().join("harvest.jsonl");
            let gate_journal = tmp.path().join("gate.jsonl");
            let stub = ScriptedFactsCompleter {
                rules: vec![(
                    "Project Larkspur",
                    Some(vec![
                        "The staging mirror refreshes every four hours.",
                        "The nightly job compacts the shard index.",
                    ]),
                )],
            };
            let report = temp_env::with_vars(
                [
                    (HARVEST_JOURNAL_ENV, Some(journal.to_str().unwrap())),
                    (JOURNAL_ENV, Some(gate_journal.to_str().unwrap())),
                ],
                || {
                    with_scratch_brain(|| {
                        replay_harvested_core(
                            &fixtures,
                            &stub,
                            &harvest_journal().unwrap(),
                            "test-model",
                        )
                    })
                },
            );
            assert_eq!(
                report.total,
                HarvestedTally {
                    keep_hits: 1,
                    keep_labels: 1,
                    leave_hits: 1,
                    leave_labels: 1,
                    errors: 0,
                }
            );
            let lines = journal_lines_at(&journal);
            let units: Vec<&str> = lines.iter().map(|l| l.fixture.as_str()).collect();
            assert_eq!(units, ["hv_001#L1", "hv_001#L2"]);
            assert!(
                !gate_journal.exists(),
                "the gate journal must stay untouched"
            );
        }

        /// Spec §8.2 #21 (r2-M1, r3-MINOR-4): the replay never touches the
        /// brain `CURATED_BRAIN_DIR` points at. The sentinel is set through
        /// `temp_env::with_vars` — the mechanism `with_scratch_brain` uses —
        /// so both overrides serialize under temp_env's one re-entrant lock
        /// (this nested call proves it does not deadlock). The test makes a
        /// direct call to `replay_in_scratch` (skipping only the env check)
        /// with a stub factory and a no-op sleep; the stub runs through the
        /// same `RetryingCompleter` + `ArmCompleter` locals as the live path.
        #[test]
        fn leave_out_harvested_replay_never_touches_live_brain() {
            use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
            let sentinel = tempfile::TempDir::new().unwrap();
            let sentinel_cfg = sentinel.path().join("config.json");
            let sentinel_db = sentinel.path().join("brain.db");
            fs::write(&sentinel_cfg, r#"{"vault_path":"/sentinel-vault"}"#).unwrap();
            fs::write(&sentinel_db, b"SENTINEL brain.db bytes").unwrap();
            let cfg_before = fs::read(&sentinel_cfg).unwrap();
            let db_before = fs::read(&sentinel_db).unwrap();
            let tmp = tempfile::TempDir::new().unwrap();
            let journal = tmp.path().join("harvest.jsonl");
            let gate_journal = tmp.path().join("gate.jsonl");
            let corpus = tempfile::TempDir::new().unwrap();
            write_harvested(corpus.path(), "hv_001", HV_DOC, &hv_labels(), |_| {});
            let fixtures = load_harvested(corpus.path());
            let factory_ran = AtomicBool::new(false);
            let report = temp_env::with_vars(
                [
                    ("CURATED_BRAIN_DIR", Some(sentinel.path().to_str().unwrap())),
                    ("CURATED_BRAIN_CONFIG", None),
                    ("CURATED_BRAIN_DB", None),
                    ("CT_ALLOW_LIVE_BRAIN", None),
                    (HARVEST_JOURNAL_ENV, Some(journal.to_str().unwrap())),
                    (JOURNAL_ENV, Some(gate_journal.to_str().unwrap())),
                ],
                || {
                    // Outside the shared closure, resolution lands on the
                    // sentinel: the stand-in for the live brain.
                    assert_eq!(
                        crate::retrieval::resolve_brain_paths().config_path,
                        sentinel_cfg
                    );
                    let report = replay_in_scratch(
                        &fixtures,
                        || {
                            // Inside the shared closure: the scratch brain.
                            let paths = crate::retrieval::resolve_brain_paths();
                            let scratch =
                                PathBuf::from(std::env::var("CURATED_BRAIN_DIR").unwrap());
                            assert_ne!(paths.config_path, sentinel_cfg);
                            assert_ne!(scratch.as_path(), sentinel.path());
                            assert!(
                                paths.config_path.starts_with(&scratch),
                                "{} must lie under the scratch dir {}",
                                paths.config_path.display(),
                                scratch.display()
                            );
                            factory_ran.store(true, SeqCst);
                            Ok(Box::new(ScriptedFactsCompleter {
                                rules: vec![(
                                    "shared target directory",
                                    Some(vec!["The build keeps one shared target directory."]),
                                )],
                            }) as Box<dyn LlmCompleter>)
                        },
                        &|_| {},
                    )
                    .expect("stub replay must succeed");
                    assert!(
                        std::env::var("CT_ALLOW_LIVE_BRAIN").is_err(),
                        "the replay must never set CT_ALLOW_LIVE_BRAIN"
                    );
                    report
                },
            );
            assert!(
                factory_ran.load(SeqCst),
                "the factory ran inside the closure"
            );
            let results: Vec<&str> = report.labels.iter().map(|r| r.result).collect();
            assert_eq!(
                results,
                ["miss", "hit"],
                "the stub ran through the wrappers"
            );
            assert_eq!(fs::read(&sentinel_cfg).unwrap(), cfg_before);
            assert_eq!(fs::read(&sentinel_db).unwrap(), db_before);
            assert_eq!(journal_lines_at(&journal).len(), 2);
            assert!(
                !gate_journal.exists(),
                "the gate journal must stay untouched"
            );
        }

        /// Spec §8.2 #21, truncation half (spec §5.5): each run of
        /// the shared closure truncates the harvest journal first, so the
        /// file holds exactly one run.
        #[test]
        fn leave_out_harvested_replay_truncates_journal_per_run() {
            let tmp = tempfile::TempDir::new().unwrap();
            let journal = tmp.path().join("harvest.jsonl");
            fs::write(&journal, "{\"stale\":\"line from an earlier run\"}\n").unwrap();
            let (_corpus, fixtures) = two_fixture_corpus();
            let run = || {
                replay_in_scratch(
                    &fixtures,
                    || Ok(Box::new(EmptyProposalCompleter) as Box<dyn LlmCompleter>),
                    &|_| {},
                )
                .expect("stub replay must succeed")
            };
            temp_env::with_vars(
                [(HARVEST_JOURNAL_ENV, Some(journal.to_str().unwrap()))],
                || {
                    run();
                    run();
                },
            );
            let text = fs::read_to_string(&journal).unwrap();
            assert!(!text.contains("stale"), "the stale run must be truncated");
            assert_eq!(text.lines().count(), 4, "exactly one run: 4 labels");
        }

        /// Fix R20 (owner OQ-3): the privacy lint refuses the banned
        /// committed-file keys `proposal_id`, `doc_path`, `reject_reason` in
        /// `labels.json` and `HARVESTED.json`; `harvested_at` parses as
        /// `YYYY-MM-DD`; each `doc_hashes` entry has the `documents.hash`
        /// shape (64 lowercase sha256 hex chars).
        #[test]
        fn leave_out_harvested_loader_validates_banned_keys_and_formats() {
            type Edit = Box<dyn Fn(&mut serde_json::Value, &mut serde_json::Value)>;
            let cases: Vec<(&str, Edit, &[&str])> = vec![
                (
                    "proposal_id in labels.json",
                    Box::new(|l, _| l["labels"][0]["proposal_id"] = serde_json::json!("prop_1")),
                    &["hv_001", "labels.json", "banned key", "proposal_id"],
                ),
                (
                    "reject_reason in labels.json",
                    Box::new(|l, _| l["reject_reason"] = serde_json::json!("dup")),
                    &["hv_001", "labels.json", "banned key", "reject_reason"],
                ),
                (
                    "proposal_id in HARVESTED.json",
                    Box::new(|_, m| m["proposal_id"] = serde_json::json!("prop_1")),
                    &["hv_001", "HARVESTED.json", "banned key", "proposal_id"],
                ),
                (
                    "doc_path in HARVESTED.json",
                    Box::new(|_, m| m["doc_path"] = serde_json::json!("notes/x.md")),
                    &["hv_001", "HARVESTED.json", "banned key", "doc_path"],
                ),
                (
                    "harvested_at not a date",
                    Box::new(|_, m| m["harvested_at"] = serde_json::json!("2026/12/01")),
                    &["hv_001", "harvested_at"],
                ),
                (
                    "doc_hashes path-shaped",
                    Box::new(|_, m| m["doc_hashes"] = serde_json::json!(["dochash:notes/x.md"])),
                    &["hv_001", "doc_hashes"],
                ),
                (
                    "doc_hashes uppercase hex",
                    Box::new(|_, m| {
                        m["doc_hashes"] = serde_json::json!([sha256_hex("x").to_uppercase()])
                    }),
                    &["hv_001", "doc_hashes"],
                ),
            ];
            for (case, edit, needles) in cases {
                let root = tempfile::TempDir::new().unwrap();
                let mut labels = hv_labels();
                let mut meta_patch = serde_json::json!({});
                edit(&mut labels, &mut meta_patch);
                write_harvested(root.path(), "hv_001", HV_DOC, &labels, |m| {
                    for (k, v) in meta_patch.as_object().unwrap() {
                        m[k] = v.clone();
                    }
                });
                let msg = harvested_load_panic(root.path())
                    .unwrap_or_else(|| panic!("case {case:?}: the loader must panic"));
                for needle in needles {
                    assert!(
                        msg.contains(needle),
                        "case {case:?}: {msg:?} must name {needle:?}"
                    );
                }
            }
        }

        /// Fix R13: `HARVESTED.json` `name` must equal the fixture
        /// directory, and `decision` must be a harvested proposal status
        /// (`rejected` or `partial`, spec §3.1 / §4.1).
        #[test]
        fn leave_out_harvested_loader_validates_name_and_decision() {
            let name_case = tempfile::TempDir::new().unwrap();
            write_harvested(name_case.path(), "hv_001", HV_DOC, &hv_labels(), |m| {
                m["name"] = serde_json::json!("hv_002");
            });
            let msg = harvested_load_panic(name_case.path()).expect("a mismatched name must fail");
            for needle in ["hv_001", "name", "hv_002"] {
                assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
            }

            for bad in ["approved", "pending", ""] {
                let case = tempfile::TempDir::new().unwrap();
                write_harvested(case.path(), "hv_001", HV_DOC, &hv_labels(), |m| {
                    m["decision"] = serde_json::json!(bad);
                });
                let msg = harvested_load_panic(case.path())
                    .unwrap_or_else(|| panic!("decision {bad:?} must fail"));
                assert!(
                    msg.contains("hv_001") && msg.contains("decision"),
                    "{msg:?}"
                );
            }
            for good in ["rejected", "partial"] {
                let case = tempfile::TempDir::new().unwrap();
                write_harvested(case.path(), "hv_001", HV_DOC, &hv_labels(), |m| {
                    m["decision"] = serde_json::json!(good);
                });
                assert_eq!(harvested_load_panic(case.path()), None, "{good}");
            }
        }

        /// Fix R12: only `hv_*` directories and the `README.md` file may
        /// sit in the corpus; a mis-named directory or a stray file panics
        /// and names the entry, instead of being silently skipped.
        #[test]
        fn leave_out_harvested_loader_rejects_unexpected_entries() {
            let dir_case = tempfile::TempDir::new().unwrap();
            write_harvested(dir_case.path(), "hv_001", HV_DOC, &hv_labels(), |_| {});
            fs::write(dir_case.path().join("README.md"), "readme").unwrap();
            // "HV_002", not a case-variant of the existing fixture: macOS CI
            // runs on a case-insensitive filesystem, where creating `HV_001`
            // beside `hv_001` fails with EEXIST before the loader is reached.
            // The loader's prefix check is case-sensitive, so `HV_002` is
            // still a mis-named directory and must be refused.
            fs::create_dir(dir_case.path().join("HV_002")).unwrap();
            let msg = harvested_load_panic(dir_case.path()).expect("HV_002 must be refused");
            assert!(msg.contains("HV_002"), "{msg:?}");

            let file_case = tempfile::TempDir::new().unwrap();
            write_harvested(file_case.path(), "hv_001", HV_DOC, &hv_labels(), |_| {});
            fs::write(file_case.path().join("README.md"), "readme").unwrap();
            fs::write(file_case.path().join("p_123.json"), "{}").unwrap();
            let msg = harvested_load_panic(file_case.path()).expect("a stray file must be refused");
            assert!(msg.contains("p_123.json"), "{msg:?}");

            // README.md alone (the committed shape) still loads, empty.
            let readme_only = tempfile::TempDir::new().unwrap();
            fs::write(readme_only.path().join("README.md"), "readme").unwrap();
            assert!(load_harvested(readme_only.path()).is_empty());
        }

        /// Fix: T3 nits: the `/home/` and `/Users/` checks are case-folded.
        #[test]
        fn leave_out_harvested_lint_home_paths_are_case_folded() {
            for text in ["see /HOME/someone/x.md", "see /users/someone/x.md"] {
                let doc = format!("{HV_DOC}\n{text}\n");
                let err = lint_harvested("hv_009", &doc, "{}").expect_err(text);
                assert!(err.contains("home path"), "{err}");
            }
        }

        /// Run 7 CR3: a RELATIVE `CT_GATE_JOURNAL` whose file does not exist
        /// yet still collides with an absolute `CT_HARVEST_JOURNAL` naming the
        /// same file under the process cwd; the guard must refuse. Calls
        /// `harvest_journal()` directly, so nothing is written.
        #[test]
        fn leave_out_harvested_journal_relative_gate_collision_is_refused() {
            let rel = "ct-gate-r7-not-created.jsonl";
            assert!(!Path::new(rel).exists());
            let abs = std::env::current_dir().unwrap().join(rel);
            let out = temp_env::with_vars(
                [
                    (HARVEST_JOURNAL_ENV, Some(abs.to_str().unwrap())),
                    (JOURNAL_ENV, Some(rel)),
                ],
                harvest_journal,
            );
            let err = out
                .err()
                .expect("a relative gate path naming the same file must refuse");
            assert!(err.contains(JOURNAL_ENV), "{err}");
            assert!(!Path::new(rel).exists(), "nothing written");
        }

        /// CR gauntlet: a DANGLING symlink in either journal position is
        /// refused before the fallback resolution — `fs::write` follows
        /// symlinks, so a dangling gate symlink could hijack or create the
        /// gate journal file. Calls `harvest_journal()` directly, so nothing
        /// is written.
        #[test]
        #[cfg(unix)]
        fn leave_out_harvested_journal_dangling_symlink_gate_is_refused() {
            let tmp = tempfile::TempDir::new().unwrap();
            let gate_link = tmp.path().join("gate-link.jsonl");
            let journal = tmp.path().join("harvest.jsonl");
            std::os::unix::fs::symlink(tmp.path().join("no-such-target"), &gate_link).unwrap();
            assert!(!gate_link.exists(), "precondition: the link dangles");
            let out = temp_env::with_vars(
                [
                    (HARVEST_JOURNAL_ENV, Some(journal.to_str().unwrap())),
                    (JOURNAL_ENV, Some(gate_link.to_str().unwrap())),
                ],
                harvest_journal,
            );
            let err = out.err().expect("a dangling gate symlink must refuse");
            assert!(err.contains(JOURNAL_ENV), "{err}");
            assert!(err.contains("dangling symlink"), "{err}");
            assert!(!journal.exists(), "nothing written");
        }

        /// Fix R25(a) (T4 nit): a `CT_HARVEST_JOURNAL` that resolves to the
        /// gate journal is refused before any truncation (it would wipe the
        /// gate's resume data).
        #[test]
        fn leave_out_harvested_journal_colliding_with_gate_is_refused() {
            let tmp = tempfile::TempDir::new().unwrap();
            let shared = tmp.path().join("journal.jsonl");
            fs::write(&shared, "gate resume data\n").unwrap();
            let (_corpus, fixtures) = two_fixture_corpus();
            let out = temp_env::with_vars(
                [
                    (HARVEST_JOURNAL_ENV, Some(shared.to_str().unwrap())),
                    (JOURNAL_ENV, Some(shared.to_str().unwrap())),
                ],
                || {
                    replay_in_scratch(
                        &fixtures,
                        || Ok(Box::new(EmptyProposalCompleter) as Box<dyn LlmCompleter>),
                        &|_| {},
                    )
                },
            );
            let err = out.expect_err("a harvest journal equal to the gate journal must fail");
            assert!(err.contains(JOURNAL_ENV), "{err}");
            assert_eq!(fs::read_to_string(&shared).unwrap(), "gate resume data\n");
        }

        /// Fix R21: a RELATIVE `CT_HARVEST_JOURNAL` is refused with a clear
        /// message before anything is written (a relative path would land
        /// the raw-completer journal inside the git working tree).
        #[test]
        fn leave_out_harvested_relative_journal_is_refused() {
            let rel = "ct-harvest-relative-journal-r21.jsonl";
            let (_corpus, fixtures) = two_fixture_corpus();
            let out = temp_env::with_vars([(HARVEST_JOURNAL_ENV, Some(rel))], || {
                replay_in_scratch(
                    &fixtures,
                    || Ok(Box::new(EmptyProposalCompleter) as Box<dyn LlmCompleter>),
                    &|_| {},
                )
            });
            // Never leave a stray file in the working tree, even on RED.
            let created = Path::new(rel).exists();
            let _ = fs::remove_file(rel);
            assert!(!created, "a relative journal path must not be written");
            let err = out.expect_err("a relative CT_HARVEST_JOURNAL must be refused");
            assert!(
                err.contains(HARVEST_JOURNAL_ENV) && err.contains("absolute"),
                "{err}"
            );
        }

        /// Fix R8: the journal is truncated BEFORE the completer is built,
        /// so a run whose completer fails to build still leaves the file
        /// holding exactly one run (here: none), never the previous run.
        #[test]
        fn leave_out_harvested_replay_failed_start_leaves_journal_empty() {
            let tmp = tempfile::TempDir::new().unwrap();
            let journal = tmp.path().join("harvest.jsonl");
            fs::write(&journal, "{\"stale\":\"line from an earlier run\"}\n").unwrap();
            let (_corpus, fixtures) = two_fixture_corpus();
            let out = temp_env::with_vars(
                [(HARVEST_JOURNAL_ENV, Some(journal.to_str().unwrap()))],
                || {
                    replay_in_scratch(
                        &fixtures,
                        || Err("completer build failed: stub".to_string()),
                        &|_| {},
                    )
                },
            );
            assert!(out.is_err(), "a failed completer build is an error");
            assert_eq!(
                fs::read_to_string(&journal).unwrap(),
                "",
                "journal must be empty"
            );
        }

        /// Spec §8.2 #26, through the entry seam (as
        /// `leave_out_extraction_harness_skips_without_gate_env` does):
        /// without `CT_LIVE_LLM=1` the entry returns `Ok(None)` and never
        /// calls the factory.
        #[test]
        fn leave_out_harvested_live_replay_skips_without_gate_env() {
            if std::env::var(GATE_ENV).is_ok() {
                eprintln!("gate env present; skip-proof assertion not applicable in this run");
                return;
            }
            let out =
                run_harvested_replay(|| -> std::result::Result<Box<dyn LlmCompleter>, String> {
                    panic!("the completer factory must not run without {GATE_ENV}=1")
                });
            assert!(
                matches!(out, Ok(None)),
                "the replay must skip without {GATE_ENV}=1"
            );
        }

        /// Spec §8.2 #25: the replay core with a deterministic stub scores
        /// each label, tallies per fixture and in total, journals one line
        /// per label into `CT_HARVEST_JOURNAL`, never touches the gate
        /// journal, and turns a provider failure into `error` without a
        /// panic. Runs inside `with_scratch_brain` (`run_one` auto-approves,
        /// which resolves brain paths).
        #[test]
        fn leave_out_harvested_replay_core_scores_with_stub() {
            let tmp = tempfile::TempDir::new().unwrap();
            let gate_journal = tmp.path().join("gate-journal.jsonl");
            let j1 = tmp.path().join("harvest-1.jsonl");
            let j2 = tmp.path().join("harvest-2.jsonl");
            let (_corpus, fixtures) = two_fixture_corpus();
            let scoring = ScriptedFactsCompleter {
                rules: vec![
                    (
                        "shared target directory",
                        Some(vec!["The build keeps one shared target directory."]),
                    ),
                    (
                        "deploy runs",
                        Some(vec!["The deploy runs on Friday afternoons."]),
                    ),
                ],
            };
            let report = temp_env::with_vars(
                [
                    (HARVEST_JOURNAL_ENV, Some(j1.to_str().unwrap())),
                    (JOURNAL_ENV, Some(gate_journal.to_str().unwrap())),
                ],
                || {
                    with_scratch_brain(|| {
                        replay_harvested_core(
                            &fixtures,
                            &scoring,
                            &harvest_journal().unwrap(),
                            "test-model",
                        )
                    })
                },
            );
            let got: Vec<(String, String, &str)> = report
                .labels
                .iter()
                .map(|r| (r.fixture.clone(), r.label.clone(), r.result))
                .collect();
            assert_eq!(
                got,
                [
                    ("hv_001".to_string(), "L1".to_string(), "miss"),
                    ("hv_001".to_string(), "L2".to_string(), "hit"),
                    ("hv_002".to_string(), "L1".to_string(), "hit"),
                    ("hv_002".to_string(), "L2".to_string(), "miss"),
                ]
            );
            let one = |keep_hits, leave_hits| HarvestedTally {
                keep_hits,
                keep_labels: 1,
                leave_hits,
                leave_labels: 1,
                errors: 0,
            };
            assert_eq!(
                report.per_fixture,
                [
                    ("hv_001".to_string(), one(1, 0)),
                    ("hv_002".to_string(), one(0, 1))
                ]
            );
            assert_eq!(
                report.total,
                HarvestedTally {
                    keep_hits: 1,
                    keep_labels: 2,
                    leave_hits: 1,
                    leave_labels: 2,
                    errors: 0,
                }
            );
            let lines = journal_lines_at(&j1);
            let units: Vec<(&str, &str, &str, &str, usize)> = lines
                .iter()
                .map(|l| {
                    (
                        l.fixture.as_str(),
                        l.key.as_str(),
                        l.result.as_str(),
                        l.arm.as_str(),
                        l.run,
                    )
                })
                .collect();
            assert_eq!(
                units,
                [
                    ("hv_001#L1", "hv_001#L1", "miss", "b", 1),
                    ("hv_001#L2", "hv_001#L2", "hit", "b", 1),
                    ("hv_002#L1", "hv_002#L1", "hit", "b", 1),
                    ("hv_002#L2", "hv_002#L2", "miss", "b", 1),
                ]
            );
            assert!(
                lines.iter().all(|l| l.raw.contains("\"proposals\"")),
                "raw carries the captured completer output"
            );
            assert!(
                !gate_journal.exists(),
                "the gate journal must stay untouched"
            );

            // A failing stub: that fixture's labels are `error`, the run
            // continues to the next fixture, nothing panics.
            let failing = ScriptedFactsCompleter {
                rules: vec![
                    ("shared target directory", None),
                    (
                        "deploy runs",
                        Some(vec!["The deploy runs on Friday afternoons."]),
                    ),
                ],
            };
            let report = temp_env::with_vars(
                [
                    (HARVEST_JOURNAL_ENV, Some(j2.to_str().unwrap())),
                    (JOURNAL_ENV, Some(gate_journal.to_str().unwrap())),
                ],
                || {
                    with_scratch_brain(|| {
                        replay_harvested_core(
                            &fixtures,
                            &failing,
                            &harvest_journal().unwrap(),
                            "test-model",
                        )
                    })
                },
            );
            let results: Vec<&str> = report.labels.iter().map(|r| r.result).collect();
            assert_eq!(results, ["error", "error", "hit", "miss"]);
            assert_eq!(report.total.errors, 2);
            assert_eq!(report.per_fixture[0].1.errors, 2);
            assert_eq!(report.per_fixture[1].1.errors, 0);
            let lines = journal_lines_at(&j2);
            assert_eq!(lines.len(), 4, "one journal line per label");
            assert_eq!(lines[0].result, "error");
            assert_eq!(lines[0].raw, "", "nothing captured on an error");
            assert!(
                !gate_journal.exists(),
                "the gate journal must stay untouched"
            );
        }

        /// Spec §8.2 #24: home paths and an email address, each in `doc.md`
        /// and in `labels.json`, are refused; a clean body passes; the
        /// loader runs the lint on every fixture.
        #[test]
        fn leave_out_harvested_lint_rejects_home_paths_and_emails() {
            let clean_labels = serde_json::to_string_pretty(&hv_labels()).unwrap();
            assert_eq!(lint_harvested("hv_001", HV_DOC, &clean_labels), Ok(()));
            let bad = [
                ("home path /home/", "see /home/someone/notes.md for details"),
                (
                    "home path /Users/",
                    "see /Users/someone/notes.md for details",
                ),
                (
                    "home path C:\\Users\\",
                    "see C:\\Users\\someone\\notes.md for details",
                ),
                ("email", "write to someone.else@example.org about it"),
            ];
            for (rule, text) in bad {
                let doc = format!("{HV_DOC}\n{text}\n");
                let err = lint_harvested("hv_007", &doc, &clean_labels)
                    .expect_err(&format!("doc.md with {rule} must be refused"));
                assert!(
                    err.contains("hv_007") && err.contains("doc.md"),
                    "{rule}: {err:?} must name the fixture and doc.md"
                );
                // In labels.json the text is JSON-encoded, as an author's
                // file holds it (backslashes escaped).
                let labels = serde_json::to_string_pretty(&serde_json::json!({ "labels": [
                    { "id": "L1", "class": "leave_out", "key_phrases": [text] }
                ]}))
                .unwrap();
                let err = lint_harvested("hv_007", HV_DOC, &labels)
                    .expect_err(&format!("labels.json with {rule} must be refused"));
                assert!(
                    err.contains("hv_007") && err.contains("labels.json"),
                    "{rule}: {err:?} must name the fixture and labels.json"
                );
                assert!(
                    !err.contains("someone"),
                    "{rule}: the message must not echo the matched text: {err:?}"
                );
            }
            // The loader enforces the lint (so #22 covers the committed corpus).
            let root = tempfile::TempDir::new().unwrap();
            let doc = format!("{HV_DOC}\nmail someone.else@example.org\n");
            write_harvested(root.path(), "hv_001", &doc, &hv_labels(), |_| {});
            let msg = harvested_load_panic(root.path()).expect("the loader must run the lint");
            assert!(msg.contains("hv_001") && msg.contains("email"), "{msg:?}");
        }

        /// Fix R2 (review S2): an empty or whitespace-only key phrase
        /// normalizes to "", which is a substring of every body and makes
        /// `phrases_hit` always hit; the loader refuses it, naming the
        /// fixture and the label.
        #[test]
        fn leave_out_harvested_loader_rejects_empty_phrase() {
            let root = tempfile::TempDir::new().unwrap();
            let labels = serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["the cache was warm"] },
                { "id": "L2", "class": "leave_out", "key_phrases": [" \n\t "] }
            ]});
            write_harvested(root.path(), "hv_001", HV_DOC, &labels, |_| {});
            let msg = harvested_load_panic(root.path()).expect("an empty phrase must be refused");
            for needle in ["hv_001", "L2", "empty"] {
                assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
            }
        }

        /// Fix R4 (review N2): duplicate label ids inside one fixture
        /// would collapse under the journal's last-line-per-key rule
        /// (`<name>#<id>`); the loader refuses them, naming the fixture and
        /// the duplicated id.
        #[test]
        fn leave_out_harvested_loader_rejects_duplicate_label_ids() {
            let root = tempfile::TempDir::new().unwrap();
            let labels = serde_json::json!({ "labels": [
                { "id": "L7", "class": "leave_out", "key_phrases": ["the cache was warm"] },
                { "id": "L7", "class": "keep", "key_phrases": ["one shared target directory"] }
            ]});
            write_harvested(root.path(), "hv_001", HV_DOC, &labels, |_| {});
            let msg =
                harvested_load_panic(root.path()).expect("duplicate label ids must be refused");
            for needle in ["hv_001", "L7", "duplicate label id"] {
                assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
            }
        }

        /// Issue #420 item 2 (spec §5.3, Rev 7): `labels.json` parses
        /// strictly. An unknown key, at the top level or inside a label,
        /// fails the load and names the fixture and the key.
        #[test]
        fn leave_out_harvested_loader_rejects_unknown_label_keys() {
            let cases = [
                (
                    "note",
                    serde_json::json!({
                        "labels": [
                            { "id": "L1", "class": "leave_out", "key_phrases": ["the cache was warm"] }
                        ],
                        "note": "hand edit"
                    }),
                ),
                (
                    "key_phrase",
                    serde_json::json!({ "labels": [
                        { "id": "L1", "class": "leave_out", "key_phrases": ["the cache was warm"],
                          "key_phrase": ["the cache was warm"] }
                    ]}),
                ),
            ];
            for (key, labels) in cases {
                let root = tempfile::TempDir::new().unwrap();
                write_harvested(root.path(), "hv_001", HV_DOC, &labels, |_| {});
                let msg = harvested_load_panic(root.path())
                    .unwrap_or_else(|| panic!("unknown key {key:?} must be refused"));
                // Pin serde's phrasing: a bare `key` needle would also match
                // `key_phrases` in serde's expected-field list.
                let unknown = format!("unknown field `{key}`");
                for needle in ["hv_001", "labels.json", unknown.as_str()] {
                    assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
                }
            }
        }

        /// Spec §8.2 #23: one temp corpus per case; each panic names the
        /// fixture, and the label where one applies. Style: `catch_unwind`
        /// in one test (kept for every case).
        #[test]
        fn leave_out_harvested_loader_rejects_bad_corpora() {
            // The well-formed control loads.
            let ok = tempfile::TempDir::new().unwrap();
            write_harvested(ok.path(), "hv_001", HV_DOC, &hv_labels(), |_| {});
            fs::write(ok.path().join("README.md"), "readme").unwrap();
            assert_eq!(harvested_load_panic(ok.path()), None, "control must load");
            let loaded = load_harvested(ok.path());
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].name, "hv_001");
            assert_eq!(loaded[0].body, HV_DOC);
            assert_eq!(loaded[0].labels.len(), 2);

            type Case = (&'static str, Box<dyn Fn(&Path)>, &'static [&'static str]);
            let labels_with = |l1: serde_json::Value| -> serde_json::Value {
                serde_json::json!({ "labels": [
                    l1,
                    { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
                ]})
            };
            let cases: Vec<Case> = vec![
                (
                    "sha256 mismatch",
                    Box::new(|root: &Path| {
                        write_harvested(root, "hv_001", HV_DOC, &hv_labels(), |m| {
                            m["doc_sha256"] = serde_json::json!("00ff");
                        })
                    }),
                    &["hv_001", "sha256"],
                ),
                (
                    "unknown key doc_path",
                    Box::new(|root: &Path| {
                        write_harvested(root, "hv_001", HV_DOC, &hv_labels(), |m| {
                            m["doc_path"] = serde_json::json!("notes/x.md");
                        })
                    }),
                    &["hv_001", "doc_path"],
                ),
                (
                    "source harvested:prop_1",
                    Box::new(|root: &Path| {
                        write_harvested(root, "hv_001", HV_DOC, &hv_labels(), |m| {
                            m["source"] = serde_json::json!("harvested:prop_1");
                        })
                    }),
                    &["hv_001", "source"],
                ),
                (
                    "redacted false",
                    Box::new(|root: &Path| {
                        write_harvested(root, "hv_001", HV_DOC, &hv_labels(), |m| {
                            m["redacted"] = serde_json::json!(false);
                        })
                    }),
                    &["hv_001", "redacted"],
                ),
                (
                    "empty doc_hashes",
                    Box::new(|root: &Path| {
                        write_harvested(root, "hv_001", HV_DOC, &hv_labels(), |m| {
                            m["doc_hashes"] = serde_json::json!([]);
                        })
                    }),
                    &["hv_001", "doc_hashes"],
                ),
                (
                    "phrase not in body",
                    Box::new(move |root: &Path| {
                        let l = labels_with(serde_json::json!(
                            { "id": "L1", "class": "leave_out", "key_phrases": ["absent from the body"] }
                        ));
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "L1", "not a substring", "missing from doc.md"],
                ),
                (
                    "five phrases",
                    Box::new(move |root: &Path| {
                        let l = labels_with(serde_json::json!(
                            { "id": "L1", "class": "leave_out", "key_phrases":
                              ["the cache", "was warm", "on tuesday", "tuesday morning", "the build"] }
                        ));
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "L1", "1 to 4"],
                ),
                (
                    "duplicate phrases after normalization",
                    Box::new(move |root: &Path| {
                        let l = labels_with(serde_json::json!(
                            { "id": "L1", "class": "leave_out", "key_phrases":
                              ["the cache was warm", "The  Cache WAS\nwarm"] }
                        ));
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "L1", "duplicate"],
                ),
                (
                    "keep phrase contains a leave-out phrase",
                    Box::new(|root: &Path| {
                        let l = serde_json::json!({ "labels": [
                            { "id": "L1", "class": "leave_out", "key_phrases": ["target directory"] },
                            { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
                        ]});
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "L1", "L2", "contain"],
                ),
                (
                    "leave-out phrase contains a keep phrase",
                    Box::new(|root: &Path| {
                        let l = serde_json::json!({ "labels": [
                            { "id": "L1", "class": "leave_out", "key_phrases": ["one shared target directory"] },
                            { "id": "L2", "class": "keep", "key_phrases": ["shared target"] }
                        ]});
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "L1", "L2", "contain"],
                ),
                (
                    "zero leave-out labels",
                    Box::new(|root: &Path| {
                        let l = serde_json::json!({ "labels": [
                            { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
                        ]});
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "leave_out"],
                ),
                (
                    "bad class",
                    Box::new(move |root: &Path| {
                        let l = labels_with(serde_json::json!(
                            { "id": "L1", "class": "restate", "key_phrases": ["the cache was warm"] }
                        ));
                        write_harvested(root, "hv_001", HV_DOC, &l, |_| {})
                    }),
                    &["hv_001", "L1", "class"],
                ),
            ];
            for (case, build, needles) in cases {
                let root = tempfile::TempDir::new().unwrap();
                build(root.path());
                let msg = harvested_load_panic(root.path())
                    .unwrap_or_else(|| panic!("case {case:?}: the loader must panic"));
                for needle in needles {
                    assert!(
                        msg.contains(needle),
                        "case {case:?}: panic message {msg:?} must name {needle:?}"
                    );
                }
            }
        }

        /// `head`, then 120 ASCII filler paragraphs (no key phrase, home
        /// path or email address), then `tail`. Spec §4 long-document builder.
        fn long_hv_doc(head: &str, tail: &str) -> String {
            let mut doc = String::from(head);
            for i in 0..120 {
                doc.push_str(&format!(
                    "Routine step {i:03} runs the standard build checks.\n\n"
                ));
            }
            doc.push_str(tail);
            doc
        }

        /// Spec §3.4 parity obligation: on one shared connection, seeded in
        /// `load_fixtures` order, the first and last corpus fixtures get the
        /// same window as on a fresh connection.
        #[test]
        fn leave_out_shared_connection_window_matches_fresh() {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out");
            let entries = leave_out_corpus_entries(&dir);
            assert_eq!(entries.len(), 80, "expected the full leave_out corpus");
            let shared = open_in_memory().unwrap();
            for (i, md) in entries.iter().enumerate() {
                let path = md.to_string_lossy().into_owned();
                let body = fs::read_to_string(md).unwrap();
                let on_shared = assemble_bench_context_on(&shared, &path, &body);
                if i == 0 || i == entries.len() - 1 {
                    assert_eq!(
                        on_shared.truncated,
                        assemble_bench_context(&path, &body).truncated,
                        "{path}: shared-connection window differs from fresh"
                    );
                }
            }
        }

        /// Spec §4.3 parity pin: the window the loaders validate against
        /// (`assemble_bench_context`) is byte-identical to what the bench
        /// completer actually receives via `run_one`.
        #[test]
        fn leave_out_window_check_matches_completer_input() {
            let body = long_hv_doc("", "");
            let leave_out_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/leave_out/keep_01.md")
                .to_string_lossy()
                .into_owned();
            for (case, path) in [
                ("harvested", harvested_replay_path("hv_001")),
                ("leave_out", leave_out_path),
            ] {
                let fix = Fixture {
                    name: format!("parity-{case}"),
                    path: path.clone(),
                    body: body.clone(),
                    key_phrases: vec![],
                };
                let mut conn = open_in_memory().unwrap();
                let stub = UserCaptureCompleter::new();
                let _ = run_one(&mut conn, &fix, &stub, "parity-model");
                let captured = stub.users.lock().unwrap();
                assert_eq!(
                    captured.len(),
                    1,
                    "case {case}: exactly one LLM call expected (a retry changes the user text)"
                );
                let ctx = assemble_bench_context(&path, &body);
                assert_eq!(
                    captured[0],
                    format!("Document to analyze:\n\n{}", ctx.truncated),
                    "case {case}: completer input must equal the load-time window"
                );
                assert_eq!(
                    ctx.candidates_section,
                    "CANDIDATE ENTITIES: none — propose a new entity if warranted.\n",
                    "case {case}: candidates seeding changed (spec §2.2)"
                );
            }
        }

        /// Spec §4.1 RED: a leave-out phrase that sits past the synthesis
        /// context window must be refused by the loader.
        #[test]
        fn leave_out_harvested_loader_rejects_phrase_past_synthesis_window() {
            let doc = long_hv_doc(
                "The build keeps one shared target directory.\n\n",
                "The archive lock was released at noon.\n",
            );
            assert!(doc.chars().count() > CONTEXT_BYTE_LIMIT);
            let labels = serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["the archive lock was released at noon"] },
                { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
            ]});
            let root = tempfile::TempDir::new().unwrap();
            write_harvested(root.path(), "hv_001", &doc, &labels, |_| {});
            let msg =
                harvested_load_panic(root.path()).expect("out-of-window phrase must be refused");
            for needle in ["hv_001", "L1", "truncated out of synthesis window"] {
                assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
            }
            assert!(
                !msg.contains("missing from doc.md"),
                "{msg:?} must not use the missing-phrase wording"
            );
        }

        const WINDOW_TAIL: &str = "The archive lock was released at noon.\n";
        const WINDOW_HEAD: &str = "The build keeps one shared target directory.\n\n";

        /// Spec §4.2 #1: a phrase inside the window is accepted.
        #[test]
        fn leave_out_harvested_loader_accepts_phrase_inside_synthesis_window() {
            let head = format!("{WINDOW_HEAD}The cache was warm on Tuesday morning.\n\n");
            let doc = long_hv_doc(&head, WINDOW_TAIL);
            assert!(doc.chars().count() > CONTEXT_BYTE_LIMIT);
            let labels = serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["the cache was warm"] },
                { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
            ]});
            let root = tempfile::TempDir::new().unwrap();
            write_harvested(root.path(), "hv_001", &doc, &labels, |_| {});
            let panic = harvested_load_panic(root.path());
            assert_eq!(panic, None, "in-window phrases must load");
            let ctx = assemble_bench_context(&harvested_replay_path("hv_001"), &doc);
            let head = surviving_doc_slice(&ctx, &doc);
            assert!(normalize(head).contains("one shared target directory"));
        }

        /// Spec §4.2 #2: a phrase absent from the document uses the
        /// missing-phrase wording, not the truncation wording.
        #[test]
        fn leave_out_harvested_loader_reports_missing_phrase_distinctly() {
            let doc = long_hv_doc(WINDOW_HEAD, WINDOW_TAIL);
            let labels = serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["absent from every paragraph"] },
                { "id": "L2", "class": "keep", "key_phrases": ["one shared target directory"] }
            ]});
            let root = tempfile::TempDir::new().unwrap();
            write_harvested(root.path(), "hv_001", &doc, &labels, |_| {});
            let msg = harvested_load_panic(root.path()).expect("absent phrase must be refused");
            assert!(msg.contains("missing from doc.md"), "{msg:?}");
            assert!(
                !msg.contains("truncated out of synthesis window"),
                "{msg:?}"
            );
        }

        /// Spec §4.2 #3: the window edge falls inside the phrase.
        #[test]
        fn leave_out_harvested_loader_rejects_phrase_straddling_window_cut() {
            let probe = long_hv_doc("", "");
            assert!(probe.chars().count() > CONTEXT_BYTE_LIMIT);
            let path = harvested_replay_path("hv_001");
            let n = surviving_doc_slice(&assemble_bench_context(&path, &probe), &probe)
                .chars()
                .count();
            assert!(n > 10, "window slice must exceed 10 characters");
            let prefix: String = probe.chars().take(n - 10).collect();
            let doc = format!(
                "{prefix}The archive lock was released at noon.{}",
                long_hv_doc("", "")
            );
            let ctx = assemble_bench_context(&path, &doc);
            let slice = surviving_doc_slice(&ctx, &doc);
            assert!(slice.ends_with("The archiv"), "slice tail: {slice:?}");
            assert!(!normalize(slice).contains("the archive lock was released at noon"));
            let labels = serde_json::json!({ "labels": [
                { "id": "L1", "class": "leave_out", "key_phrases": ["the archive lock was released at noon"] }
            ]});
            let root = tempfile::TempDir::new().unwrap();
            write_harvested(root.path(), "hv_001", &doc, &labels, |_| {});
            let msg = harvested_load_panic(root.path()).expect("straddling phrase must be refused");
            for needle in ["hv_001", "L1", "truncated out of synthesis window"] {
                assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
            }
            assert!(!msg.contains("L2"), "{msg:?} must name no other label");
        }

        /// Spec §4.2 #4: prompt wrapper text is not document text.
        /// Premise: `run_one` seeds `entity_id: "tier_fact::leave_out_bench"`
        /// (non-empty), so the label key falls through to WORKING CONTEXT
        /// (`mod.rs:34-46`); wrapper words like "Summarize patterns" or
        /// "Candidate entities" are in the full prompt but not in doc.md.
        #[test]
        fn leave_out_harvested_loader_ignores_prompt_wrapper_text() {
            let cases = [
                (
                    "Summarize patterns and flag contradictions in the log.\n",
                    "summarize patterns and flag contradictions",
                ),
                (
                    "Candidate entities are listed in the appendix.\n",
                    "candidate entities",
                ),
            ];
            for (tail, phrase) in cases {
                let doc = long_hv_doc("", tail);
                assert!(doc.chars().count() > CONTEXT_BYTE_LIMIT);
                let labels = serde_json::json!({ "labels": [
                    { "id": "L1", "class": "leave_out", "key_phrases": [phrase] }
                ]});
                let root = tempfile::TempDir::new().unwrap();
                write_harvested(root.path(), "hv_001", &doc, &labels, |_| {});
                let msg = harvested_load_panic(root.path())
                    .unwrap_or_else(|| panic!("tail {tail:?}: loader must panic"));
                assert!(
                    msg.contains("truncated out of synthesis window"),
                    "tail {tail:?}: {msg:?}"
                );
                assert!(
                    !msg.contains("missing from doc.md"),
                    "tail {tail:?}: {msg:?} must not use the missing-phrase wording"
                );
            }
        }

        /// Spec §4.2 #5: `phrase_window` boundary classification.
        #[test]
        fn leave_out_phrase_window_classifies_boundary_cases() {
            let doc = "alpha beta gamma delta";
            let phrase = "beta gamma";
            assert_eq!(
                phrase_window(doc, "alpha beta gamma delta", phrase),
                PhraseWindow::InWindow
            );
            assert_eq!(
                phrase_window(doc, "alpha beta gamma delta", "zeta"),
                PhraseWindow::MissingFromDoc
            );
            assert_eq!(
                phrase_window(doc, "alpha", phrase),
                PhraseWindow::TruncatedOut
            );
            assert_eq!(
                phrase_window(doc, "alpha beta ga", phrase),
                PhraseWindow::TruncatedOut
            );
            assert_eq!(
                phrase_window(doc, &normalize("alpha beta "), phrase),
                PhraseWindow::TruncatedOut
            );
            assert_eq!(
                phrase_window(doc, "alpha beta gamma", phrase),
                PhraseWindow::InWindow
            );

            let full = format!("{}日本語のテキスト", "a".repeat(3998));
            let t = truncate_context(&full);
            // The `ends_with` proves the char-aligned cut (no split code
            // point) — a `from_utf8` check on a `String` would be tautological.
            assert!(t.ends_with("日本"), "truncated: {t:?}");
            assert_eq!(
                phrase_window(&normalize(&full), &normalize(&t), "日本語"),
                PhraseWindow::TruncatedOut
            );
        }

        /// Spec §4.2 #6: the non-harvested form names the fixture file.
        #[test]
        fn leave_out_fixture_window_check_names_fixture_file() {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/leave_out/keep_99.md")
                .to_string_lossy()
                .into_owned();
            let body = long_hv_doc(WINDOW_HEAD, WINDOW_TAIL);
            assert!(body.chars().count() > CONTEXT_BYTE_LIMIT);
            let mk = |phrase: &str| Fixture {
                name: "keep_99".into(),
                path: path.clone(),
                body: body.clone(),
                key_phrases: vec![phrase.to_string()],
            };
            let err = check_fixture_phrases(&mk("the archive lock was released at noon"))
                .expect_err("tail phrase must be refused");
            for needle in [
                "fixture keep_99",
                "keep_99.md",
                "truncated out of synthesis window",
            ] {
                assert!(err.contains(needle), "{err:?} must contain {needle:?}");
            }
            let err = check_fixture_phrases(&mk("absent from every paragraph"))
                .expect_err("absent phrase must be refused");
            assert!(err.contains("missing from keep_99.md"), "{err:?}");
        }
    }
}

/// INTENT rule 11.1 gate (Tier 1.5 review follow-up): in Strict privacy mode
/// the External completer arm builds nothing (refuses by mode alone, even for
/// a loopback base), and the Sidecar arm is refused for a non-loopback base;
/// a loopback Sidecar base still builds under Strict — the External-vs-Sidecar
/// divergence is tracked in #468 for an owner ruling (a rule 11.2 locality
/// question).
#[cfg(test)]
mod completer_privacy_tests {
    use super::build_llm_completer;

    /// Point the brain dir at a temp config with an External generation
    /// provider and the given privacy mode, then run `f` under temp_env's
    /// shared serialization (issue-#178 guard: never touch the live
    /// `~/.brain` from tests).
    fn with_external_provider(
        mode: &str,
        f: impl FnOnce(anyhow::Result<Option<Box<dyn super::LlmCompleter>>>),
    ) {
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        let config = format!(
            r#"{{"vault_path":"/v","generation":{{"provider":"external","external_url":"http://unit.test/v1","api_key":"k","model_name":"m"}},"privacy":{{"mode":"{mode}","chosen":true}}}}"#
        );
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let result = build_llm_completer("llama3.2:3b");
                f(result);
            },
        );
    }

    #[test]
    fn strict_mode_builds_no_external_completer() {
        with_external_provider("strict", |result| {
            // Exactly Ok(None): an Err (config-load failure) would also fail
            // the loose !Ok(Some) form without proving the gate fired.
            let gated = matches!(result, Ok(None));
            assert!(gated, "Strict must return Ok(None) from the privacy gate");
        });
    }

    #[test]
    fn ephemeral_and_connected_still_build_external_completer() {
        for mode in ["ephemeral", "connected"] {
            with_external_provider(mode, |result| {
                let built = matches!(result, Ok(Some(_)));
                assert!(built, "{mode} must still build an External completer");
            });
        }
    }

    #[test]
    fn sidecar_completer_still_builds_in_strict_mode() {
        // Loopback: local generation is expected to work in all modes, so
        // the Strict cut must not touch the Sidecar arm.
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        let config = r#"{"vault_path":"/v","generation":{"provider":"sidecar"},"privacy":{"mode":"strict","chosen":true}}"#;
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let result = build_llm_completer("llama3.2:3b");
                let built = matches!(result, Ok(Some(_)));
                assert!(built, "Sidecar must still build in Strict mode");
            },
        );
    }

    /// Sidecar provider under `mode` with `OLLAMA_BASE_URL = base`.
    fn sidecar_outcome(mode: &str, base: Option<&str>) -> super::CompleterOutcome {
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        let config = format!(
            r#"{{"vault_path":"/v","generation":{{"provider":"sidecar"}},"privacy":{{"mode":"{mode}","chosen":true}}}}"#
        );
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
                ("OLLAMA_BASE_URL", base),
            ],
            || super::build_llm_completer_with_cause("llama3.2:3b").unwrap(),
        )
    }

    #[test]
    fn strict_sidecar_with_non_loopback_base_is_privacy_blocked() {
        // #393 AC11.1: no completer is built, so the remote base can never
        // receive a request. Undecidable values refuse too.
        for base in ["http://gpu-box:11434", "http://192.168.1.5:11434", ""] {
            assert!(
                matches!(
                    sidecar_outcome("strict", Some(base)),
                    super::CompleterOutcome::PrivacyBlocked
                ),
                "Strict + {base:?} must be privacy-blocked"
            );
        }
    }

    #[test]
    fn strict_sidecar_with_loopback_or_unset_base_still_builds() {
        // #393 AC11.2
        for base in [
            None,
            Some("http://localhost:11434"),
            Some("http://127.0.0.1:4321/"),
            Some("http://[::1]:11434"),
        ] {
            assert!(
                matches!(
                    sidecar_outcome("strict", base),
                    super::CompleterOutcome::Built(_)
                ),
                "Strict + {base:?} must build"
            );
        }
    }

    #[test]
    fn non_strict_sidecar_with_remote_base_is_unchanged() {
        // #393 AC11.3
        for mode in ["ephemeral", "connected"] {
            assert!(
                matches!(
                    sidecar_outcome(mode, Some("http://gpu-box:11434")),
                    super::CompleterOutcome::Built(_)
                ),
                "{mode} must build"
            );
        }
    }
}

/// #397 single-load readiness (spec §6.5): `llm_generation_configured` decides
/// its variant from the SAME config load that builds (or refuses to build) the
/// completer — never from a second read that can flake.
#[cfg(test)]
mod readiness_tests {
    use super::{llm_generation_configured, LlmGenerationReadiness};

    /// Point the brain dir at a temp config, then run `f` under temp_env's
    /// shared serialization (issue-#178 guard: never touch the live
    /// `~/.brain` from tests).
    fn with_brain_config(config: &str, f: impl FnOnce()) {
        let brain = tempfile::TempDir::new().unwrap();
        let brain_str = brain.path().to_string_lossy().into_owned();
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain_str.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            f,
        );
    }

    #[test]
    fn readiness_unconfigured_when_no_provider() {
        with_brain_config(
            r#"{"vault_path":"/v","privacy":{"mode":"connected","chosen":true}}"#,
            || {
                assert_eq!(
                    llm_generation_configured(),
                    LlmGenerationReadiness::Unconfigured
                );
            },
        );
    }

    #[test]
    fn readiness_privacy_blocked_when_external_under_strict() {
        with_brain_config(
            r#"{"vault_path":"/v","generation":{"provider":"external","external_url":"https://unit.test/v1","api_key":"k","model_name":"m"},"privacy":{"mode":"strict","chosen":true}}"#,
            || {
                assert_eq!(
                    llm_generation_configured(),
                    LlmGenerationReadiness::PrivacyBlocked
                );
            },
        );
    }

    #[test]
    fn readiness_usable_when_external_under_connected() {
        with_brain_config(
            r#"{"vault_path":"/v","generation":{"provider":"external","external_url":"https://unit.test/v1","api_key":"k","model_name":"m"},"privacy":{"mode":"connected","chosen":true}}"#,
            || {
                assert_eq!(llm_generation_configured(), LlmGenerationReadiness::Usable);
            },
        );
    }
}

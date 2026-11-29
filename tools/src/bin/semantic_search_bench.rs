//! Q-D7 timing bench harness (spec §6.4, plan Task 9): measures
//! [`tauri_app_lib::search::semantic_search`] latency (p50/p95) on a large
//! deterministic scratch brain, with the corpus shaped like the deposit-gate
//! evidence join's worst case (live facts keyed `doc_id` to every deposit-lane
//! document, so the gate's EXISTS arm runs on every deposit-lane chunk row).
//!
//! Two subcommands:
//! - `--build <db-path> [--stub] [--docs N] [--chunks-per-doc N]` — build the
//!   scratch brain through the REAL migration path (`AppDb::open_with_config`),
//!   default corpus 2,000 docs (500 deposit-lane) / 10 chunks per doc, all
//!   indexed with embeddings. Embeddings cycle a sample pool (<=256 distinct
//!   texts) of REAL-dimension vectors through the configured embed profile
//!   (`retrieval::load_embed_profile` over the `CURATED_BRAIN_DIR` sibling
//!   config.json). `--stub` swaps in the `constant8` stub pool — for offline
//!   smoke tests only; measurement never uses it.
//! - `--measure <db-path> [--rounds N] [--stub]` — re-open the same db, embed
//!   the SAME fixed query string once, run 3 discarded warmups then N measured
//!   calls (default 40) of `semantic_search(conn, &query_vec, 10)`, each timed
//!   with `Instant`; prints machine-parsable output (corpus counts are read
//!   back from the db, not remembered from build).
//!
//! The controller runs the real before/after measurement campaign (Q-D7 owner
//! bound: p95 < 250 ms AND <= 1.5x the pre-change measurement at SHA
//! `9fd72467`); this binary only supplies the method. It never makes network
//! embed calls unless the real profile demands them in the controller's run.
//!
//! ```text
//! CT_BUILD_SHA=$(git rev-parse --short HEAD) \
//!   CARGO_TARGET_DIR="$PWD/.cargo-shared-target" \
//!   cargo build --manifest-path tools/Cargo.toml --release --bin semantic_search_bench
//! ./.cargo-shared-target/release/semantic_search_bench --build /tmp/bench/bench.db
//! ./.cargo-shared-target/release/semantic_search_bench --measure /tmp/bench/bench.db --rounds 40
//! ```

use std::path::PathBuf;
use std::time::Instant;

use tauri_app_lib::chunker::{Chunk, ChunkStrategyTag};
use tauri_app_lib::db::{
    insert_chunk, insert_embedding, mark_document_indexed, upsert_document, AppDb,
};
use tauri_app_lib::embedder::{active_embed_stub, embed_batch, EmbedProfile};
use tauri_app_lib::retrieval::{load_embed_profile, resolve_brain_paths};
use tauri_app_lib::search::semantic_search;
use tauri_app_lib::wisdom_match::gate_model_key;

/// Fixed query string: build and measure must embed the SAME text.
const QUERY: &str = "bench semantic_search deposit gate query";
/// Max distinct texts embedded to seed the cycling vector pool.
const SAMPLE_POOL_MAX: usize = 256;
const TOP_K: usize = 10;
const WARMUP_ROUNDS: u64 = 3;
const DEFAULT_MEASURE_ROUNDS: u64 = 40;
const DEFAULT_DOCS: usize = 2000;
const DEFAULT_CHUNKS_PER_DOC: usize = 10;
/// Deposit-lane share of the corpus (500 of 2000 at defaults).
const DEPOSIT_SHARE: usize = 4;

struct Args {
    mode: Mode,
    db_path: PathBuf,
    stub: bool,
    docs: usize,
    chunks_per_doc: usize,
    rounds: u64,
}

enum Mode {
    Build,
    Measure,
}

fn parse_args() -> Result<Args, String> {
    let mut mode = None;
    let mut db_path = None;
    let mut stub = false;
    let mut docs = DEFAULT_DOCS;
    let mut chunks_per_doc = DEFAULT_CHUNKS_PER_DOC;
    let mut rounds = DEFAULT_MEASURE_ROUNDS;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build" => mode = Some(Mode::Build),
            "--measure" => mode = Some(Mode::Measure),
            "--stub" => stub = true,
            "--docs" => {
                docs = it
                    .next()
                    .ok_or("--docs needs a value")?
                    .parse()
                    .map_err(|_| "--docs needs a number")?;
            }
            "--chunks-per-doc" => {
                chunks_per_doc = it
                    .next()
                    .ok_or("--chunks-per-doc needs a value")?
                    .parse()
                    .map_err(|_| "--chunks-per-doc needs a number")?;
            }
            "--rounds" => {
                rounds = it
                    .next()
                    .ok_or("--rounds needs a value")?
                    .parse()
                    .map_err(|_| "--rounds needs a number")?;
            }
            other if db_path.is_none() && !other.starts_with("--") => {
                db_path = Some(PathBuf::from(other));
            }
            other => return Err(format!("unrecognized argument: {other}")),
        }
    }

    Ok(Args {
        mode: mode.ok_or("usage: --build <db-path> | --measure <db-path> [--rounds N] [--stub]")?,
        db_path: db_path.ok_or("missing <db-path>")?,
        stub,
        docs: docs.max(1),
        chunks_per_doc: chunks_per_doc.max(1),
        rounds: rounds.max(1),
    })
}

/// Resolve the embed profile for this run. `--stub` forces the offline stub
/// (measurement mode must NOT pass `--stub`; the brief forbids stub vectors in
/// the Q-D7 measurement). Otherwise load the REAL profile from the
/// `CURATED_BRAIN_DIR` sibling config.json.
fn resolve_profile(stub: bool) -> anyhow::Result<EmbedProfile> {
    if stub {
        if std::env::var("CURATED_EMBED_STUB").is_err() {
            std::env::set_var("CURATED_EMBED_STUB", "constant8");
        }
        return Ok(EmbedProfile::default());
    }
    let paths = resolve_brain_paths();
    load_embed_profile(&paths.config_path).map_err(|e| {
        anyhow::anyhow!(
            "loading embed profile from {}: point CURATED_BRAIN_DIR at the \
             folder containing config.json (or pass --stub for an offline \
             smoke run): {e}",
            paths.config_path.display()
        )
    })
}

/// Embed `texts` in one batch through `embed_batch` (stub-aware like every
/// other caller).
fn embed_texts(profile: &EmbedProfile, texts: Vec<String>) -> anyhow::Result<Vec<Vec<f32>>> {
    embed_batch(profile, texts)
}

fn deposit_count(docs: usize) -> usize {
    docs / DEPOSIT_SHARE
}

fn doc_path(deposit: bool, i: usize) -> String {
    if deposit {
        format!("immutable-source-files/agents/note-{i}.md")
    } else {
        format!("notes/ordinary/ordinary-{i}.rs")
    }
}

fn chunk_text(doc_i: usize, c: usize) -> String {
    format!("bench chunk text doc-{doc_i} part-{c} about symbol bench_fn_{doc_i}_{c}")
}

fn build(args: &Args) -> anyhow::Result<()> {
    let paths = resolve_brain_paths();
    if let Some(parent) = args.db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let db = AppDb::open_with_config(&args.db_path, &paths.config_path)
        .map_err(|e| anyhow::anyhow!("open db at {}: {e}", args.db_path.display()))?;
    let conn = &db.0;

    let profile = resolve_profile(args.stub)?;
    let deposit_n = deposit_count(args.docs);
    let ordinary_n = args.docs - deposit_n;
    let total_chunks = args.docs * args.chunks_per_doc;

    // Sample pool of <=256 distinct short texts -> real-dimension vectors
    // cycled across all chunk rows (controller ruling: cycling keeps dims,
    // bytes, and cosine cost identical to fully-distinct vectors).
    let pool_len = SAMPLE_POOL_MAX.min(total_chunks);
    let pool_texts: Vec<String> = (0..pool_len)
        .map(|i| format!("sample pool text {i} used to cycle bench embedding vectors"))
        .collect();
    let pool = embed_texts(&profile, pool_texts)?;
    let query_vec = embed_one_fixed(&profile)?;
    let dims = query_vec.len();

    let started = Instant::now();
    conn.execute_batch("BEGIN IMMEDIATE;")?;
    let build_result = (|| -> anyhow::Result<()> {
        let mut doc_ids = Vec::with_capacity(args.docs);
        for i in 0..args.docs {
            let deposit = i < deposit_n;
            let doc_id = upsert_document(conn, &doc_path(deposit, i), &format!("bench-h-{i}"))?;
            doc_ids.push((doc_id, deposit));
        }
        for (doc_i, (doc_id, deposit)) in doc_ids.iter().enumerate() {
            let strategy = if *deposit {
                ChunkStrategyTag::Prose
            } else {
                ChunkStrategyTag::AstSymbolRust
            };
            for c in 0..args.chunks_per_doc {
                let chunk = Chunk {
                    text: chunk_text(doc_i, c),
                    start_line: (c * 4 + 1) as u32,
                    end_line: (c * 4 + 4) as u32,
                    symbol_name: None,
                    defined_symbol: None,
                    strategy: strategy.clone(),
                };
                let cid = insert_chunk(
                    conn,
                    *doc_id,
                    &chunk,
                    c,
                    "bench_entity",
                    &format!("bench-chunk-hash-{doc_i}-{c}"),
                )?;
                let vec = &pool[(doc_i * args.chunks_per_doc + c) % pool.len()];
                insert_embedding(conn, cid, vec)?;
            }
            mark_document_indexed(conn, *doc_id, &format!("bench-index-h-{doc_i}"))?;
        }

        // Worst-case evidence join: one live fact per deposit doc, keyed
        // through curated_proposal_sources.doc_id so the gate's EXISTS arm
        // matches on every deposit-lane chunk row.
        for (j, (doc_id, _deposit)) in doc_ids.iter().take(deposit_n).enumerate() {
            let proposal_id = format!("prop-{j}");
            let entry_id = format!("fact-{j}");
            conn.execute(
                "INSERT INTO curated_proposals (id, kind, entity_id, proposed_name, \
                     proposed_type, reasoning, model, status, created_at) \
                 VALUES (?1, 'new_entity', NULL, 'P', NULL, NULL, 'bench-model', 'pending', 1)",
                rusqlite::params![proposal_id],
            )?;
            conn.execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence, \
                     source_type, source_hash, source_ref, created_at, updated_at, \
                     last_accessed_at, access_count, deleted_at, embedding_blob, embedding) \
                 VALUES (?1, 'bench_entity', 'T', 'B', '[]', 'inferred', \
                     'librarian_inferred', NULL, NULL, 1, 1, NULL, 0, NULL, NULL, NULL)",
                rusqlite::params![entry_id],
            )?;
            conn.execute(
                "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, created_at) \
                 VALUES (?1, ?2, '{\"evidence\":[]}', 1)",
                rusqlite::params![entry_id, proposal_id],
            )?;
            let doc_id = *doc_id;
            conn.execute(
                "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role) \
                 VALUES (?1, ?2, 'evidence')",
                rusqlite::params![proposal_id, doc_id],
            )?;
        }
        Ok(())
    })();

    if let Err(e) = build_result {
        let _ = conn.execute_batch("ROLLBACK;");
        return Err(e);
    }
    conn.execute_batch("COMMIT;")?;

    let (_, chunk_count, embedding_count) = read_back_counts(conn)?;
    println!(
        "build: docs={} deposit_lane_docs={} ordinary_docs={} chunks={} embeddings={} \
         facts={deposit_n} pool_vectors={} embed_dims={dims} \
         profile={} elapsed_s={:.1} db={}",
        args.docs,
        deposit_n,
        ordinary_n,
        chunk_count,
        embedding_count,
        pool.len(),
        gate_model_key(&profile, active_embed_stub().as_deref()),
        started.elapsed().as_secs_f64(),
        args.db_path.display(),
    );
    Ok(())
}

/// Embed the fixed query string ONCE (both build and measure use this).
fn embed_one_fixed(profile: &EmbedProfile) -> anyhow::Result<Vec<f32>> {
    Ok(embed_batch(profile, vec![QUERY.to_string()])?
        .into_iter()
        .next()
        .unwrap_or_default())
}

/// Corpus counts read back FROM THE DB (not remembered from build).
/// Returns (fact_count, chunk_count, embedding_count).
fn read_back_counts(conn: &rusqlite::Connection) -> anyhow::Result<(i64, i64, i64)> {
    let fact_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM llm_wiki_entries WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let chunk_count: i64 = conn.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))?;
    let embedding_count: i64 =
        conn.query_row("SELECT COUNT(*) FROM embeddings", [], |r| r.get(0))?;
    Ok((fact_count, chunk_count, embedding_count))
}

fn percentile(sorted: &[f64], pct: f64) -> f64 {
    let idx = ((pct * sorted.len() as f64).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

fn measure(args: &Args) -> anyhow::Result<()> {
    let paths = resolve_brain_paths();
    let db = AppDb::open_with_config(&args.db_path, &paths.config_path)
        .map_err(|e| anyhow::anyhow!("open db at {}: {e}", args.db_path.display()))?;
    let conn = &db.0;

    let profile = resolve_profile(args.stub)?;
    let query_vec = embed_one_fixed(&profile)?;
    let dims = query_vec.len();

    // Corpus counts from the db, plus the live-fact count the gate joins on.
    let (fact_count, chunk_count, _embedding_count) = read_back_counts(conn)?;
    let live_evidence_rows: i64 = conn.query_row(
        "SELECT COUNT(*) FROM librarian_evidence le \
         JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id \
         JOIN llm_wiki_entries e ON e.id = le.entry_id AND e.deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;

    for _ in 0..WARMUP_ROUNDS {
        let _ = semantic_search(conn, &query_vec, TOP_K)?;
    }

    let mut per_round_ms: Vec<f64> = Vec::with_capacity(args.rounds as usize);
    for _ in 0..args.rounds {
        let t0 = Instant::now();
        let _ = semantic_search(conn, &query_vec, TOP_K)?;
        per_round_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let mut sorted = per_round_ms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = percentile(&sorted, 0.50);
    let p95 = percentile(&sorted, 0.95);
    let max = sorted[sorted.len() - 1];

    let rounds_list = per_round_ms
        .iter()
        .map(|v| format!("{v:.3}"))
        .collect::<Vec<_>>()
        .join(",");
    let build_sha = option_env!("CT_BUILD_SHA").unwrap_or("unknown");

    println!("p50_ms={p50:.3}");
    println!("p95_ms={p95:.3}");
    println!("max_ms={max:.3}");
    println!("rounds={}", args.rounds);
    println!("chunk_count={chunk_count}");
    println!("fact_count={fact_count}");
    println!("live_evidence_rows={live_evidence_rows}");
    println!(
        "embed_profile={}",
        gate_model_key(&profile, active_embed_stub().as_deref())
    );
    println!("embed_dims={dims}");
    println!("build_sha={build_sha}");
    println!("per_round_ms=[{rounds_list}]");
    Ok(())
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    let result = match args.mode {
        Mode::Build => build(&args),
        Mode::Measure => measure(&args),
    };
    if let Err(e) = result {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

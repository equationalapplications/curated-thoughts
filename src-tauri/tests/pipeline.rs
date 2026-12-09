mod helpers;

use std::sync::{atomic::AtomicUsize, mpsc, Arc, Mutex};

use tauri_app_lib::{Heartbeat, PipelineJob, PipelineWorker};
use tempfile::TempDir;

static PIPELINE_STUB_GUARD: Mutex<()> = Mutex::new(());

struct StubUnset;
impl Drop for StubUnset {
    fn drop(&mut self) {
        std::env::remove_var("CURATED_EMBED_STUB");
    }
}

fn run_pipeline_job(tmp: &TempDir, jobs: Vec<PipelineJob>) {
    run_pipeline_job_with_count_file(tmp, jobs, None)
}

/// The embed-count file env is set ONLY while the stub guard is held: the
/// env var is process-wide, so a sibling test running in parallel would
/// otherwise append ITS embed calls to the caller's count file between the
/// two pipeline legs (pre-existing flake: `n_after` read 4/5 vs `n_seed` 3
/// with default test parallelism; reproduced on origin/main at 35a51810).
fn run_pipeline_job_with_count_file(
    tmp: &TempDir,
    jobs: Vec<PipelineJob>,
    count_file: Option<&std::path::Path>,
) {
    let _stub_lock = PIPELINE_STUB_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("CURATED_EMBED_STUB", "constant8");
    struct CountFileUnset;
    impl Drop for CountFileUnset {
        fn drop(&mut self) {
            std::env::remove_var("CURATED_EMBED_COUNT_FILE");
        }
    }
    match count_file {
        Some(p) => std::env::set_var("CURATED_EMBED_COUNT_FILE", p.to_string_lossy().as_ref()),
        None => std::env::remove_var("CURATED_EMBED_COUNT_FILE"),
    }
    let _count_file_cleanup = CountFileUnset;
    let _stub_cleanup = StubUnset;

    // make_test_app opens the DB (running migrations), then drops it immediately.
    drop(tauri_app_lib::make_test_app(tmp.path()));

    let db_path = tmp.path().join("brain.db");
    let (tx, rx) = mpsc::sync_channel::<PipelineJob>(64);
    let (status_tx, _status_rx) = mpsc::channel();
    let worker = PipelineWorker::new(
        db_path,
        rx,
        Arc::new(AtomicUsize::new(0)),
        status_tx,
        Arc::new(Heartbeat::new()),
    );
    let handle = std::thread::spawn(move || worker.run());
    for job in jobs {
        tx.send(job).unwrap();
    }
    drop(tx); // closes channel; worker exits after draining
    handle.join().expect("pipeline worker panicked");
}

#[test]
fn ingest_skips_vault_wiki_markdown_under_vault_root() {
    let tmp = TempDir::new().unwrap();
    let vault = tmp.path().join("vault");
    let wiki_file = vault.join("wiki").join("legacy.md");
    std::fs::create_dir_all(wiki_file.parent().unwrap()).unwrap();
    std::fs::write(&wiki_file, "# Legacy\n\n".to_owned() + &"word ".repeat(20)).unwrap();

    let _stub_lock = PIPELINE_STUB_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("CURATED_EMBED_STUB", "constant8");
    let _stub_cleanup = StubUnset;

    drop(tauri_app_lib::make_test_app(tmp.path()));

    let db_path = tmp.path().join("brain.db");
    let (tx, rx) = mpsc::sync_channel::<PipelineJob>(64);
    let (status_tx, _status_rx) = mpsc::channel();
    let worker = PipelineWorker::new_with_vault(
        db_path.clone(),
        rx,
        Arc::new(AtomicUsize::new(0)),
        Some(vault.clone()),
        status_tx,
        Arc::new(Heartbeat::new()),
    );
    let handle = std::thread::spawn(move || worker.run());
    tx.send(PipelineJob::ingest(wiki_file.to_string_lossy().to_string()))
        .unwrap();
    drop(tx);
    handle.join().expect("pipeline worker panicked");

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "vault/wiki/*.md must not be indexed post-V7");
}

#[test]
fn ingest_markdown_indexes_document_with_chunks_and_embeddings() {
    let tmp = TempDir::new().unwrap();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();

    // Write a document with enough words for at least one chunk
    let doc_path = docs_dir.join("note.md");
    std::fs::write(
        &doc_path,
        "# Test Note\n\n".to_owned() + &"word ".repeat(20),
    )
    .unwrap();

    run_pipeline_job(
        &tmp,
        vec![PipelineJob::ingest(doc_path.to_string_lossy().to_string())],
    );

    let conn = rusqlite::Connection::open(tmp.path().join("brain.db")).unwrap();

    let status: String = conn
        .query_row(
            "SELECT status FROM documents WHERE path = ?1",
            [doc_path.to_string_lossy().to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "indexed");

    let chunk_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap();
    assert!(chunk_count > 0, "no chunks created");

    let embedding_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM embeddings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        embedding_count, chunk_count,
        "embedding count should match chunk count"
    );
}

#[test]
fn ingest_same_file_twice_unchanged_does_not_reindex() {
    let tmp = TempDir::new().unwrap();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();

    let doc_path = docs_dir.join("stable.md");
    std::fs::write(&doc_path, "stable content").unwrap();
    let path_str = doc_path.to_string_lossy().to_string();

    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path_str.clone())]);

    let conn = rusqlite::Connection::open(tmp.path().join("brain.db")).unwrap();
    let count_before: i64 = conn
        .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap();
    let max_id_before: i64 = conn
        .query_row("SELECT COALESCE(MAX(id), 0) FROM chunks", [], |r| r.get(0))
        .unwrap();

    // Ingest again without changing the file
    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path_str.clone())]);

    let count_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        count_before, count_after,
        "chunks changed despite file being unchanged"
    );

    run_pipeline_job(&tmp, vec![PipelineJob::rechunk(path_str)]);

    let count_force: i64 = conn
        .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        count_force, count_after,
        "strategy-stable rechunk preserves chunk count"
    );
    // Issue #271 §8(a) diff-swap: a LOSSLESS forced rechunk (same chunker,
    // unchanged bytes) keeps every chunk_id — the swap UPDATEs the embeddings
    // rows in place instead of delete-then-reinsert, so chunk identity (and
    // every evidence hash anchored to it) survives the pass. The old
    // "force rechunk should replace chunk rows" expectation pinned the
    // destructive pre-swap behavior.
    let max_id_after: i64 = conn
        .query_row("SELECT COALESCE(MAX(id), 0) FROM chunks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        max_id_after, max_id_before,
        "lossless force rechunk must keep chunk identity (diff-swap §8(a))"
    );
}

#[test]
fn ingest_changed_file_replaces_old_chunks() {
    let tmp = TempDir::new().unwrap();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();

    let doc_path = docs_dir.join("changing.md");
    std::fs::write(&doc_path, "original content").unwrap();
    let path_str = doc_path.to_string_lossy().to_string();

    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path_str.clone())]);

    // Change file content
    std::fs::write(
        &doc_path,
        "completely different new content for re-indexing",
    )
    .unwrap();
    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path_str.clone())]);

    let conn = rusqlite::Connection::open(tmp.path().join("brain.db")).unwrap();
    let hash: String = conn
        .query_row(
            "SELECT hash FROM documents WHERE path = ?1",
            [&path_str],
            |r| r.get(0),
        )
        .unwrap();

    // Hash should be the new file's hash, not the original
    use sha2::{Digest, Sha256};
    let new_content = std::fs::read(&doc_path).unwrap();
    let expected_hash = hex::encode(Sha256::digest(&new_content));
    assert_eq!(
        hash, expected_hash,
        "document hash not updated after re-ingest"
    );
}

#[test]
fn unsupported_extension_not_indexed() {
    let tmp = TempDir::new().unwrap();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();

    let img_path = docs_dir.join("photo.png");
    std::fs::write(&img_path, b"\x89PNG fake image data").unwrap();

    run_pipeline_job(
        &tmp,
        vec![PipelineJob::ingest(img_path.to_string_lossy().to_string())],
    );

    let conn = rusqlite::Connection::open(tmp.path().join("brain.db")).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "unsupported extension should not be indexed");
}

// ── pr283-review fix round (findings 9/10/11) ───────────────────────────────

fn chunk_count(conn: &rusqlite::Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap()
}

/// pr283-review finding 9: the zero-chunk branch only wrote
/// `last_indexed_hash`, leaving `documents.hash` stale — content that later
/// came back byte-identical hit the `doc.hash == hash` short-circuit and the
/// doc stayed chunkless. After the fix the branch writes the new hash, so
/// the restored content re-ingests through the diff-swap and the chunks come
/// back.
#[test]
fn zero_chunk_reingest_updates_documents_hash_for_short_circuit() {
    let tmp = TempDir::new().unwrap();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();
    let doc = docs_dir.join("zero.rs");
    let with_chunks = "fn alpha() { let a = 1; }\n";
    std::fs::write(&doc, with_chunks).unwrap();
    let path = doc.to_string_lossy().to_string();

    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path.clone())]);
    let db_path = tmp.path().join("brain.db");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        assert!(
            chunk_count(&conn) > 0,
            "fixture: the first ingest must produce chunks"
        );
    }

    // Content → zero chunks: the doc re-ingests through the zero-chunk
    // branch (chunks dropped, marked indexed).
    std::fs::write(&doc, "").unwrap();
    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path.clone())]);
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        assert_eq!(chunk_count(&conn), 0, "zero-chunk edit drops the chunks");
    }

    // The original content comes back: the short-circuit must NOT fire (the
    // stored hash now describes the empty file, not this content).
    std::fs::write(&doc, with_chunks).unwrap();
    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path.clone())]);
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    assert!(
        chunk_count(&conn) > 0,
        "restored content must re-ingest (documents.hash was updated by the zero-chunk branch)"
    );
}

/// pr283-review finding 10: an unforced edit that ONLY removes chunks leaves
/// `need_embed` empty — no embed round-trip may happen (an external profile
/// can error on the empty batch's key resolution), while the swap still
/// removes the dead chunks.
#[test]
fn unforced_edit_that_only_removes_chunks_skips_the_embed_round_trip() {
    let tmp = TempDir::new().unwrap();
    // pr283-review round 2: the count file lives in THIS test's unique
    // TempDir — a fixed shared temp path collides with parallel tests that
    // also embed between the n_seed and n_after reads.
    let counts = tmp.path().join("embed-counts.log");
    std::fs::remove_file(&counts).ok();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();
    let doc = docs_dir.join("shrink.rs");
    let two_fns = "fn alpha() { let a = 1; }\n\nfn beta() -> u32 { alpha() }\n";
    let one_fn = "fn alpha() { let a = 1; }\n";
    std::fs::write(&doc, two_fns).unwrap();
    let path = doc.to_string_lossy().to_string();

    // Task 11 review fix: the count-file env is set INSIDE the stub guard
    // (run_pipeline_job_with_count_file) — process-wide env set across the
    // whole test body let a parallel sibling's embed calls append extra
    // lines between the two legs (flake: n_after 4/5 vs n_seed 3).
    let counts_path = counts.clone();
    run_pipeline_job_with_count_file(
        &tmp,
        vec![PipelineJob::ingest(path.clone())],
        Some(&counts_path),
    );
    let n_seed = std::fs::read_to_string(&counts)
        .unwrap_or_default()
        .lines()
        .count();
    let db_path = tmp.path().join("brain.db");
    let seed_chunks = {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        chunk_count(&conn)
    };
    assert!(seed_chunks >= 2, "fixture: two fns + a ref chunk expected");

    // Remove beta (and its call-site ref chunk); alpha is byte-identical ⇒
    // every surviving chunk is KEPT ⇒ need_embed is empty.
    std::fs::write(&doc, one_fn).unwrap();
    run_pipeline_job_with_count_file(
        &tmp,
        vec![PipelineJob::ingest(path.clone())],
        Some(&counts_path),
    );

    let n_after = std::fs::read_to_string(&counts)
        .unwrap_or_default()
        .lines()
        .count();
    assert_eq!(
        n_after, n_seed,
        "an edit that only removes chunks must not call the embedder at all"
    );
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    assert!(
        chunk_count(&conn) < seed_chunks,
        "the swap must still remove the dead chunks"
    );
    std::fs::remove_file(&counts).ok();
}

/// pr283-review finding 11: compute_chunk_hash covers text/path/position
/// only — an unforced edit that adds lines shifts later chunks' line spans
/// while their hashes still match. KEPT chunks must get their metadata
/// (start_line/end_line, …) refreshed from the new chunk list.
#[test]
fn kept_chunks_get_fresh_line_spans_after_unforced_edit() {
    let tmp = TempDir::new().unwrap();
    let docs_dir = tmp.path().join("documents");
    std::fs::create_dir_all(&docs_dir).unwrap();
    let doc = docs_dir.join("spans.rs");
    let v1 = "fn alpha() { let a = 1; }\nfn beta() -> u32 { alpha() }\n";
    // v2 adds a LINE inside alpha (its text changes → re-embed) so beta's
    // span shifts by +1 while beta's text stays byte-identical (KEPT).
    let v2 = "fn alpha() { let a = 1;\n    let b = 2; }\nfn beta() -> u32 { alpha() }\n";
    std::fs::write(&doc, v1).unwrap();
    let path = doc.to_string_lossy().to_string();

    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path.clone())]);
    let db_path = tmp.path().join("brain.db");
    let (chunk_id, old_start, old_end, old_text): (i64, i64, i64, String) = {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.query_row(
            "SELECT id, start_line, end_line, chunk_text FROM chunks \
             WHERE symbol_name = 'beta' ORDER BY id LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    };
    assert!(
        old_start >= 2,
        "fixture: beta must start past line 1, got {old_start}"
    );

    // Unforced edit: alpha's text changes (re-embed), beta's text is
    // byte-identical (KEPT) — but its line span shifted by +1.
    std::fs::write(&doc, v2).unwrap();
    run_pipeline_job(&tmp, vec![PipelineJob::ingest(path.clone())]);

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let (new_start, new_end, new_text): (i64, i64, String) = conn
        .query_row(
            "SELECT start_line, end_line, chunk_text FROM chunks WHERE id = ?1",
            [chunk_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(new_text, old_text, "the chunk is KEPT (same hash)");
    assert_eq!(
        new_start,
        old_start + 1,
        "kept chunk's start_line must follow the edit (+1 line added above it)"
    );
    assert!(
        new_end >= new_start,
        "kept chunk's end_line must be a fresh, sane span"
    );
    assert_eq!(
        new_end,
        old_end + 1,
        "kept chunk's end_line must follow the edit too"
    );
}

// ── #396: watcher-lane success flip, worker-level wiring ────────────────────

/// One ingest job through a vault-rooted worker. The caller holds
/// `PIPELINE_STUB_GUARD` and owns the env.
fn run_vault_ingest(db_path: &std::path::Path, vault: &std::path::Path, doc: &str) {
    let (tx, rx) = mpsc::sync_channel::<PipelineJob>(1);
    let (status_tx, _status_rx) = mpsc::channel();
    let worker = PipelineWorker::new_with_vault(
        db_path.to_path_buf(),
        rx,
        Arc::new(AtomicUsize::new(0)),
        Some(vault.to_path_buf()),
        status_tx,
        Arc::new(Heartbeat::new()),
    );
    let handle = std::thread::spawn(move || worker.run());
    tx.send(PipelineJob::ingest(doc.to_string())).unwrap();
    drop(tx);
    handle.join().expect("pipeline worker panicked");
}

const WIRING_MODEL: &str = "ledger-wiring-model";

/// What the second worker pass left behind.
struct WiringOutcome {
    state: String,
    error: Option<String>,
    /// `accept()` on the provider listener: `Err(WouldBlock)` = never contacted.
    contact: Result<(), std::io::ErrorKind>,
    errors_log: String,
}

/// Ingest a deposit, seed a `queued_watcher` row, then run the worker again.
/// `synth_model` is the stamped watermark model (`None` leaves it unstamped);
/// `with_provider` configures the external provider at a local listener.
///
/// Differs from plan T5.1, which assumed no generation provider: the real
/// `run_synthesis` builds a completer BEFORE the watermark gate, so without a
/// provider it errors and never reaches the success arm. The second pass
/// therefore configures an external provider pointing at a local listener
/// that must never be contacted. Its `model_name` is also the model string
/// the worker resolves, which pins the watermark's `synth_model`.
fn run_wiring_case(synth_model: Option<&str>, with_provider: bool) -> WiringOutcome {
    run_wiring_case_with(synth_model, with_provider, None)
}

/// `run_wiring_case` with an LLM response body: when `llm_response` is
/// `Some`, a REAL responding provider (mockito, OpenAI chat-completions
/// shape) serves the body instead of the never-responding listener — the
/// vehicle for the §7.2 ledger end-to-end pair's watcher lane (D6, #331).
fn run_wiring_case_with(
    synth_model: Option<&str>,
    with_provider: bool,
    llm_response: Option<&str>,
) -> WiringOutcome {
    // The ledger keys deposits by the vault-relative handle.
    const REL: &str = "immutable-source-files/agents/wiring.md";

    let tmp = TempDir::new().unwrap();
    let vault = tmp.path().join("vault");
    let doc = vault.join(REL);
    std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
    std::fs::write(
        &doc,
        "---\nkind: decision\n---\n# Wiring\n\nThe exporter ships with retry budgets disabled.\n",
    )
    .unwrap();
    let doc_path = doc.to_string_lossy().to_string();
    let config_path = tmp.path().join("config.json");
    // `vault_path` must exist before the first open: the ledger migration is
    // gated on a resolvable vault root.
    let mut config = serde_json::json!({ "vault_path": vault.to_string_lossy() });
    std::fs::write(&config_path, config.to_string()).unwrap();

    // A failed sibling must not cascade into poison errors here.
    let _stub_lock = PIPELINE_STUB_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    std::env::set_var("CURATED_EMBED_STUB", "constant8");
    let _stub_cleanup = StubUnset;
    // The worker's model and provider resolution must read this brain only.
    struct BrainDirRestore(Option<std::ffi::OsString>);
    impl Drop for BrainDirRestore {
        fn drop(&mut self) {
            match self.0.take() {
                Some(v) => std::env::set_var("CURATED_BRAIN_DIR", v),
                None => std::env::remove_var("CURATED_BRAIN_DIR"),
            }
        }
    }
    // Captured BEFORE the override below, so Drop restores the prior value.
    let _brain_cleanup = BrainDirRestore(std::env::var_os("CURATED_BRAIN_DIR"));
    std::env::set_var("CURATED_BRAIN_DIR", tmp.path());
    // `brain_paths_for` honors CURATED_BRAIN_CONFIG and CURATED_BRAIN_DB over
    // the fixture's paths whenever either is exported, so an inherited value
    // would bypass this fixture's config.json/brain.db (wrong model/provider,
    // or a real external provider). Remove both; restore prior values on drop.
    struct BrainEnvOverrideRestore(Option<std::ffi::OsString>, Option<std::ffi::OsString>);
    impl Drop for BrainEnvOverrideRestore {
        fn drop(&mut self) {
            match self.0.take() {
                Some(v) => std::env::set_var("CURATED_BRAIN_CONFIG", v),
                None => std::env::remove_var("CURATED_BRAIN_CONFIG"),
            }
            match self.1.take() {
                Some(v) => std::env::set_var("CURATED_BRAIN_DB", v),
                None => std::env::remove_var("CURATED_BRAIN_DB"),
            }
        }
    }
    let _brain_env_restore = BrainEnvOverrideRestore(
        std::env::var_os("CURATED_BRAIN_CONFIG"),
        std::env::var_os("CURATED_BRAIN_DB"),
    );
    std::env::remove_var("CURATED_BRAIN_CONFIG");
    std::env::remove_var("CURATED_BRAIN_DB");

    drop(tauri_app_lib::make_test_app(tmp.path()));
    let db_path = tmp.path().join("brain.db");

    // First pass: real ingest, no provider yet, so no watermark is written.
    run_vault_ingest(&db_path, &vault, &doc_path);

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    if let Some(synth_model) = synth_model {
        let stamped = conn
            .execute(
                "UPDATE documents SET synth_hash = hash, synth_model = ?2 WHERE path = ?1",
                [doc_path.as_str(), synth_model],
            )
            .unwrap();
        assert_eq!(stamped, 1, "fixture: the first pass must index the deposit");
    }
    conn.execute(
        "INSERT INTO deposit_kick_state (path, state, error, updated_ms)
         VALUES (?1, 'queued_watcher', NULL, 0)",
        [REL],
    )
    .unwrap();

    let provider = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    provider.set_nonblocking(true).unwrap();
    // A REAL responding provider for cases that supply an LLM response
    // body (the §7.2 ledger end-to-end pair's watcher lane). The server
    // guard must outlive the second `run_vault_ingest` below.
    let mut _mock_server: Option<mockito::ServerGuard> = None;
    if let Some(body) = llm_response {
        let mut server = mockito::Server::new();
        server
            .mock("POST", "/v1/chat/completions")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(format!(
                "{{\"choices\":[{{\"message\":{{\"content\":{}}}}}]}}",
                serde_json::to_string(&body).unwrap()
            ))
            .create();
        config["generation"] = serde_json::json!({
            "provider": "external",
            "external_url": format!("{}/v1", server.url()),
            "model_name": WIRING_MODEL,
            "timeout_secs": 5,
        });
        config["privacy"] = serde_json::json!({ "mode": "connected", "chosen": true });
        std::fs::write(&config_path, config.to_string()).unwrap();
        _mock_server = Some(server);
    } else if with_provider {
        config["generation"] = serde_json::json!({
            "provider": "external",
            "external_url": format!("http://{}/v1", provider.local_addr().unwrap()),
            "model_name": WIRING_MODEL,
            "timeout_secs": 2,
        });
        config["privacy"] = serde_json::json!({ "mode": "connected", "chosen": true });
        std::fs::write(&config_path, config.to_string()).unwrap();
    }
    // Only the second pass's journal lines are evidence.
    let log_path = vault.join(".brain").join("errors.log");
    let _ = std::fs::remove_file(&log_path);

    run_vault_ingest(&db_path, &vault, &doc_path);

    let (state, error): (String, Option<String>) = conn
        .query_row(
            "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
            [REL],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    WiringOutcome {
        state,
        error,
        contact: provider.accept().map(|_| ()).map_err(|e| e.kind()),
        errors_log: std::fs::read_to_string(log_path).unwrap_or_default(),
    }
}

/// #396 (spec §7.6): the real worker flips a `queued_watcher` deposit row to
/// `ingested` when synthesis succeeds on a current watermark.
#[test]
fn deposit_watcher_lane_kick_advances_to_ingested_on_synthesis_success() {
    let out = run_wiring_case(Some(WIRING_MODEL), true);
    assert_eq!((out.state.as_str(), out.error), ("ingested", None));
    // A connection attempt would be waiting in the accept backlog.
    assert_eq!(
        out.contact,
        Err(std::io::ErrorKind::WouldBlock),
        "the watermark gate must short-circuit before any LLM call"
    );
}

/// #396 negative control (spec §7.6 errata): with a stale watermark model the
/// provider IS contacted and the transport failure flips the row to `failed`,
/// so the positive case above depends on the watermark gate.
#[test]
fn deposit_watcher_lane_kick_with_stale_watermark_calls_provider_and_fails() {
    let out = run_wiring_case(Some("stale-model"), true);
    assert_eq!(out.contact, Ok(()), "a stale watermark must reach the LLM");
    assert_eq!(out.state, "failed", "got: {:?}", out.error);
    assert!(out.error.is_some(), "the failure reason must ride along");
}

/// #396 (spec §7.1): an error that is not a `SynthesisFailure` (here: no
/// generation provider configured) writes nothing to the ledger.
#[test]
fn deposit_watcher_lane_non_synthesis_error_leaves_ledger_untouched() {
    let out = run_wiring_case(None, false);
    // Proof the worker really took the error arm. Match a stable marker,
    // not the full sentence (round-1 MINOR: wording changes must not
    // break this test).
    assert!(
        out.errors_log.contains("provider not configured"),
        "got: {}",
        out.errors_log
    );
    assert_eq!((out.state.as_str(), out.error), ("queued_watcher", None));
}

/// §7.2 ledger end-to-end pair, watcher lane (D6, #331): case a — the
/// provider returns an all-dropped output (the only proposal targets an
/// unknown non-hub `existing_id`) — the typed-failure arm records `failed`
/// with the D7 reason in `error`. Before D6 the librarian leg completed Ok,
/// stamped the watermark, and the row landed `ingested`.
#[test]
fn ledger442_worker_case_a_all_dropped_watcher_lane_ledger_failed() {
    let llm = serde_json::json!({
        "proposals": [{
            "target": { "existing_id": "ent-nowhere" },
            "reasoning": "Because",
            "facts": [{
                "op": "add",
                "body": "Never lands.",
                "tags": [],
                "evidence": ["C1"]
            }],
            "edges": [],
            "tasks": []
        }]
    })
    .to_string();
    // Stale watermark: the librarian leg runs and contacts the provider.
    let out = run_wiring_case_with(Some("stale-model"), false, Some(&llm));
    assert_eq!(
        out.state, "failed",
        "RED (#331): an all-dropped output must not land `ingested`, got: {:?}",
        out.error
    );
    let error = out.error.as_deref().unwrap_or_default();
    assert!(
        error.contains("unknown existing_id ent-nowhere: not a candidate entity"),
        "the D7 reason rides the ledger error, got: {error}"
    );
}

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

/// Same as [`run_vault_ingest`], but sends `PipelineJob::embed_recovery`
/// (#480, owner ruling (b) 2026-12-11): the job `requeue_unembedded_docs`
/// sends on the reconcile tick. Job-parameterized twin of [`run_vault_ingest`].
fn run_vault_embed_recovery_job(db_path: &std::path::Path, vault: &std::path::Path, doc: &str) {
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
    tx.send(PipelineJob::embed_recovery(doc.to_string()))
        .unwrap();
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
    run_wiring_case_with(synth_model, with_provider, None, None, false, false)
}

/// The LLM stimulus for [`run_wiring_case_with`]: a 200 JSON body, or a
/// bare status (500 = untyped transport-class provider error, §7.3.8).
enum MockLlm {
    Json(String),
    Status(usize),
}

/// `run_wiring_case` with an LLM stimulus and an optional deposit content
/// override: when `llm` is `Some`, a REAL responding provider (mockito,
/// OpenAI chat-completions shape) serves it instead of the never-responding
/// listener; when `doc_content` is `Some`, the deposit file carries that
/// content (e.g. a `wisdom: false` note, §7.3.4). The vehicle for the §7.2
/// ledger end-to-end pair's watcher lane (D6, #331) and the T4 worker tests.
/// `drop_kick_table` is the §7.3.8 companion fault injection — an EXPLICIT
/// child-arm argument (CodeRabbit ready-state fold): the shared fixture
/// never reads the fault env var, so an inherited variable in any other
/// process cannot silently drop the ledger table mid-fixture.
fn run_wiring_case_with(
    synth_model: Option<&str>,
    with_provider: bool,
    llm: Option<MockLlm>,
    doc_content: Option<&str>,
    drop_kick_table: bool,
    // #480 (owner ruling (b) 2026-12-11): when `true`, the SECOND worker pass
    // sends `PipelineJob::embed_recovery` instead of `PipelineJob::ingest` —
    // the job the reconcile tick's recovery queue sends. The first pass is
    // always a plain ingest so the deposit row exists.
    embed_recovery_job: bool,
) -> WiringOutcome {
    // The ledger keys deposits by the vault-relative handle.
    const REL: &str = "immutable-source-files/agents/wiring.md";

    let tmp = TempDir::new().unwrap();
    let vault = tmp.path().join("vault");
    let doc = vault.join(REL);
    std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
    std::fs::write(
        &doc,
        doc_content.unwrap_or(
            "---\nkind: decision\n---\n# Wiring\n\nThe exporter ships with retry budgets disabled.\n",
        ),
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

    // §7.3.8 companion fault injection (EXPLICIT test-only argument): the
    // ledger table is dropped BETWEEN the ingest pass and the worker pass,
    // so the outcome write itself faults and the best-effort stderr rule is
    // the only observable. Only the fault test's child arm passes `true`.
    if drop_kick_table {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute("DROP TABLE deposit_kick_state", []).unwrap();
    }

    let provider = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    provider.set_nonblocking(true).unwrap();
    // A REAL responding provider for cases that supply an LLM response
    // body (the §7.2 ledger end-to-end pair's watcher lane). The server
    // guard must outlive the second `run_vault_ingest` below.
    let mut _mock_server: Option<mockito::ServerGuard> = None;
    if let Some(llm) = llm {
        let mut server = mockito::Server::new();
        match llm {
            MockLlm::Json(body) => {
                server
                    .mock("POST", "/v1/chat/completions")
                    .with_status(200)
                    .with_header("content-type", "application/json")
                    .with_body(format!(
                        "{{\"choices\":[{{\"message\":{{\"content\":{}}}}}]}}",
                        serde_json::to_string(&body).unwrap()
                    ))
                    .create();
            }
            MockLlm::Status(status) => {
                server
                    .mock("POST", "/v1/chat/completions")
                    .with_status(status)
                    .create();
            }
        }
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

    if embed_recovery_job {
        run_vault_embed_recovery_job(&db_path, &vault, &doc_path);
    } else {
        run_vault_ingest(&db_path, &vault, &doc_path);
    }

    // With the fault injected the ledger table is gone: the outcome cannot
    // be read and none is asserted (the stderr line IS the evidence).
    let fault = drop_kick_table;
    let (state, error): (String, Option<String>) = if fault {
        ("fault-injected".to_string(), None)
    } else {
        conn.query_row(
            "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
            [REL],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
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

/// `run_wiring_case_with`'s fixture with the #480 embedding-recovery job as
/// the second pass's stimulus (owner ruling (b) 2026-12-11): the job the
/// reconcile tick's `requeue_unembedded_docs` sends.
fn run_vault_embed_recovery_case(synth_model: Option<&str>, with_provider: bool) -> WiringOutcome {
    run_wiring_case_with(synth_model, with_provider, None, None, false, true)
}

/// #480 (owner ruling (b) 2026-12-11; synthesis-ledger-honesty §7.5.6): the
/// embedding-recovery job must never start a synthesis attempt on a stale or
/// missing watermark — the worker guard short-circuits before any LLM call.
#[test]
fn embed_recovery_job_never_synthesizes_without_a_current_watermark() {
    // Stale watermark: the fixture stamps the document's watermark
    // `synth_model` to "stale-model" (the first argument is the stamped
    // watermark, not the config `model_name`, which stays WIRING_MODEL —
    // that is the model string the worker resolves). Same setup as the
    // #396 negative control (`tests/pipeline.rs:708`), but here the #480
    // guard must short-circuit BEFORE the provider call, so expect NO
    // provider contact and NO ledger state advance: the deposit row keeps
    // its pre-synthesis state.
    let out = run_vault_embed_recovery_case(Some("stale-model"), true);
    assert_eq!(
        out.contact,
        Err(std::io::ErrorKind::WouldBlock),
        "the #480 guard must short-circuit before any LLM call"
    );
    assert_eq!(out.state, "queued_watcher", "got: {:?}", out.error);
}

#[test]
fn embed_recovery_job_synthesizes_on_a_current_watermark() {
    // Current watermark (config model_name = WIRING_MODEL, the string the
    // worker resolves): the guard passes and the librarian leg runs to
    // `ingested` exactly like the ingest path (tests/pipeline.rs:693).
    let out = run_vault_embed_recovery_case(Some(WIRING_MODEL), true);
    assert_eq!((out.state.as_str(), out.error), ("ingested", None));
}

/// #396 §7.1 pin, FLIPPED by OQ-2 ruling A (T4): the no-provider librarian
/// error is UNTYPED, and under "zero exceptions" it now lands `failed` with
/// the error text — `queued_watcher` is strictly transient. The worker's
/// journal/stderr line ("provider not configured") is unchanged.
#[test]
fn deposit_watcher_lane_non_synthesis_error_lands_failed_under_oq2_a() {
    let out = run_wiring_case(None, false);
    // Proof the worker really took the error arm. Match a stable marker,
    // not the full sentence (round-1 MINOR: wording changes must not
    // break this test).
    assert!(
        out.errors_log.contains("provider not configured"),
        "got: {}",
        out.errors_log
    );
    assert_eq!(
        out.state, "failed",
        "OQ-2 A: an untyped error lands `failed` with the reason, got: {:?}",
        out.error
    );
    let error = out.error.as_deref().unwrap_or_default();
    assert!(
        error.contains("provider not configured") || error.contains("privacy"),
        "the error column carries the reason, got: {error}"
    );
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
    let out = run_wiring_case_with(
        Some("stale-model"),
        false,
        Some(MockLlm::Json(llm)),
        None,
        false,
        false,
    );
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

/// §7.3.4 (T4): a `wisdom: false` deposit on a `queued_watcher` row — the
/// librarian skips synthesis (no watermark stamps), the worker's Ok arm
/// calls the success helper, and the probe resolves the skip class to
/// `skipped`. RED (pre-D4): the helper writes nothing and the row stays
/// `queued_watcher`.
#[test]
fn ledger442_worker_wisdom_false_deposit_ends_skipped() {
    let out = run_wiring_case_with(
        None,
        false,
        None,
        Some("---\nwisdom: false\n---\n# Wiring\n\nThe exporter ships with retry budgets disabled.\n"),
        false,
        false,
    );
    assert_eq!(
        out.state, "skipped",
        "RED (D4): a wisdom:false skip class must end `skipped`, got: {:?}",
        out.error
    );
    assert_eq!(out.error, None, "the skip outcome carries a NULL error");
}

/// §7.3.8 (T4, OQ-2 ruling A): the librarian fails with an UNTYPED error —
/// no generation provider configured ("provider not configured" is an
/// anyhow error, not a `SynthesisFailure`; the completer itself never
/// builds). The worker's Err arm must call the failure helper for EVERY
/// error — `queued_watcher` is strictly transient with zero exceptions —
/// so the row ends `failed` with the error text. RED (pre-T4): the arm
/// gates on `SynthesisFailure` and the untyped error strands the row at
/// `queued_watcher`. NOTE: this stimulus flips the #396 §7.1 pin
/// (`deposit_watcher_lane_non_synthesis_error_leaves_ledger_untouched`)
/// — the flip is recorded in the LEDGER for the Errata.
#[test]
fn ledger442_worker_untyped_error_lands_failed_with_text() {
    let out = run_wiring_case_with(Some("stale-model"), false, None, None, false, false);
    assert_eq!(
        out.state, "failed",
        "RED (OQ-2 A): an untyped librarian error must land `failed`, got: {:?}",
        out.error
    );
    let error = out.error.as_deref().unwrap_or_default();
    assert!(
        error.contains("provider not configured") || error.contains("privacy"),
        "the error column carries the untyped error text (OQ-2 A), got: {error}"
    );
}

const T4_LEDGER_FAULT_CHILD: &str = "T4_LEDGER_FAULT_CHILD";

/// §7.3.8 companion (T4, best-effort rule): the LEDGER WRITE itself fails
/// (the `deposit_kick_state` table is dropped mid-flight). The worker prints
/// ONE stderr line ("kick ledger write failed"), does not crash or retry in
/// a loop, and continues. Observed through the child-re-exec harness (libtest
/// intercepts `eprintln!` in-process, so the parent re-execs with a pipe).
#[test]
fn ledger442_worker_ledger_fault_prints_one_stderr_line_and_continues() {
    let filter = "ledger442_worker_ledger_fault_prints_one_stderr_line_and_continues";
    if std::env::var(T4_LEDGER_FAULT_CHILD).as_deref() == Ok("1") {
        // ── child arm: real fd 2 ──
        // Stale watermark + provider 500: the librarian leg errors, the Err
        // arm calls the failure helper, and the ledger write faults (the
        // harness drops `deposit_kick_state` between the passes under the
        // env flag). The row cannot land; the stderr line is the evidence
        // and the clean exit is the no-crash-loop proof.
        let out = run_wiring_case_with(
            Some("stale-model"),
            false,
            Some(MockLlm::Status(500)),
            None,
            true,
            false,
        );
        let _ = out;
        return;
    }

    // ── parent arm: re-exec self, capture the child's stderr ──
    let exe = std::env::current_exe().expect("current_exe");
    let out = std::process::Command::new(&exe)
        .args(["--exact", filter, "--nocapture", "--test-threads=1"])
        .env(T4_LEDGER_FAULT_CHILD, "1")
        .env_remove("RUST_TEST_WORKERS")
        .output()
        .expect("re-exec test binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "child arm must pass (no crash loop), stderr: {stderr} stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let hits: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("kick ledger write failed"))
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "exactly one stderr line surfaces the fault: {hits:?}"
    );
    // CodeRabbit ready-state fold: the best-effort rule also forbids a
    // per-job panic — a worker that panics after logging the stderr line
    // used to pass this test (only exit code + line count were checked).
    let panics: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("panic processing"))
        .collect();
    assert!(
        panics.is_empty(),
        "the worker must survive the ledger fault without a per-job panic: {panics:?}"
    );
}

// ---------------------------------------------------------------------------
// T7 — retry-cadence pins (owner pin 2, spec §7.5.2–4). Prefix `cadence442_`
// for the §7.5.2/§7.5.3 pair; §7.5.4's two-lane test keeps the spec's name
// `two_lane_all_dropped_is_bounded_at_two`. D8: the two-attempt bound for
// each content version follows from existing triggers — these tests PIN the
// bound; no new code enforces it.
// ---------------------------------------------------------------------------

const CADENCE_REL: &str = "immutable-source-files/agents/cadence.md";
const CADENCE_BODY: &str =
    "---\nkind: decision\n---\n# Cadence\n\nThe exporter ships with retry budgets disabled.\n";

/// The all-dropped LLM output (the `ledger442_worker_case_a` stimulus): one
/// proposal whose only fact targets a non-candidate entity, so every item
/// drops and D6 fails the synthesis with the D7 reason.
fn all_dropped_body() -> String {
    serde_json::json!({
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
    .to_string()
}

/// The §7.5 cadence fixture: a deposit indexed with a real responding
/// provider whose "completer" is the COUNTING STUB — the mock's
/// `with_body_from_request` closure increments `count` on every synthesis
/// POST and returns the all-dropped body. `with_generation: false` builds
/// the first-pass shape (no provider configured: the ingest indexes the
/// document and stamps no watermark); the generation section is added
/// afterwards via [`CadenceFixture::add_generation`]. The TempDir is owned
/// by the CALLER (it must outlive the env scope that points
/// `CURATED_BRAIN_DIR` at it).
struct CadenceFixture {
    brain_dir: std::path::PathBuf,
    vault: std::path::PathBuf,
    db_path: std::path::PathBuf,
    doc_path: String,
    server: mockito::ServerGuard,
    count: Arc<AtomicUsize>,
}

impl CadenceFixture {
    fn start(tmp: &TempDir, with_generation: bool) -> Self {
        let vault = tmp.path().join("vault");
        let doc = vault.join(CADENCE_REL);
        std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
        std::fs::write(&doc, CADENCE_BODY).unwrap();
        let doc_path = doc.to_string_lossy().into_owned();
        let brain_dir = tmp.path().to_path_buf();
        let mut config = serde_json::json!({ "vault_path": vault.to_string_lossy() });
        let mut server = mockito::Server::new();
        let count = Arc::new(AtomicUsize::new(0));
        if with_generation {
            let body = all_dropped_body();
            let hits = Arc::clone(&count);
            server
                .mock("POST", "/v1/chat/completions")
                .with_status(200)
                .with_header("content-type", "application/json")
                .with_body_from_request(move |_req| {
                    // The counting stub: every synthesis POST is one
                    // completer call.
                    hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    format!(
                        "{{\"choices\":[{{\"message\":{{\"content\":{}}}}}]}}",
                        serde_json::to_string(&body).unwrap()
                    )
                    .into_bytes()
                })
                .create();
            config["generation"] = serde_json::json!({
                "provider": "external",
                "external_url": format!("{}/v1", server.url()),
                "model_name": WIRING_MODEL,
                "timeout_secs": 5,
            });
            config["privacy"] = serde_json::json!({ "mode": "connected", "chosen": true });
        }
        std::fs::write(tmp.path().join("config.json"), config.to_string()).unwrap();
        drop(tauri_app_lib::make_test_app(&brain_dir));
        Self {
            brain_dir,
            vault,
            db_path: tmp.path().join("brain.db"),
            doc_path,
            server,
            count,
        }
    }

    /// Add the generation section (the counting stub provider) after a
    /// provider-less first pass.
    fn add_generation(&mut self) {
        let mut config: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(self.brain_dir.join("config.json")).unwrap(),
        )
        .unwrap();
        let body = all_dropped_body();
        let hits = Arc::clone(&self.count);
        self.server
            .mock("POST", "/v1/chat/completions")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body_from_request(move |_req| {
                hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                format!(
                    "{{\"choices\":[{{\"message\":{{\"content\":{}}}}}]}}",
                    serde_json::to_string(&body).unwrap()
                )
                .into_bytes()
            })
            .create();
        config["generation"] = serde_json::json!({
            "provider": "external",
            "external_url": format!("{}/v1", self.server.url()),
            "model_name": WIRING_MODEL,
            "timeout_secs": 5,
        });
        config["privacy"] = serde_json::json!({ "mode": "connected", "chosen": true });
        std::fs::write(self.brain_dir.join("config.json"), config.to_string()).unwrap();
    }

    /// Send a Modify event through the real enqueue path (`notify` shape,
    /// the same event the watcher delivers).
    fn send_modify(&self, conn: &mut rusqlite::Connection) {
        use tauri_app_lib::db::queue::enqueue_vault_event;
        enqueue_vault_event(
            conn,
            notify::EventKind::Modify(notify::event::ModifyKind::Any),
            std::path::Path::new(&self.doc_path),
            Some(&self.vault),
        )
        .unwrap();
    }

    /// Drain the pending queue the production way: the watchdog pending
    /// sweep enqueues Ingest jobs, and the worker runs them.
    fn drain(&self, conn: &rusqlite::Connection) -> usize {
        use tauri_app_lib::{sweep, InFlightClaims};
        let (tx, rx) = mpsc::sync_channel::<PipelineJob>(64);
        let mut claims = InFlightClaims::new();
        let n = sweep(conn, &tx, &mut claims, 100).unwrap();
        drop(tx);
        let jobs: Vec<PipelineJob> = rx.into_iter().collect();
        if !jobs.is_empty() {
            let (job_tx, job_rx) = mpsc::sync_channel::<PipelineJob>(64);
            let (status_tx, _status_rx) = mpsc::channel();
            let worker = PipelineWorker::new_with_vault(
                self.db_path.clone(),
                job_rx,
                Arc::new(AtomicUsize::new(0)),
                Some(self.vault.clone()),
                status_tx,
                Arc::new(Heartbeat::new()),
            );
            let handle = std::thread::spawn(move || worker.run());
            for job in jobs {
                job_tx.send(job).unwrap();
            }
            drop(job_tx);
            handle.join().expect("pipeline worker panicked");
        }
        n
    }
}

/// §7.5.2 (same bytes): one watcher-lane attempt on an all-dropped output
/// ends the ledger `failed` with no watermark and counts ONE completer call;
/// a same-hash `Modify` event (the real enqueue path — the §7.5.1 no-op pin)
/// leaves nothing for the pending sweep to drain, and the count stays 1.
#[test]
fn cadence442_same_bytes_modify_event_adds_no_synthesis_attempt() {
    let _stub_lock = PIPELINE_STUB_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let brain = tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let mut fx = CadenceFixture::start(&tmp, false);
            // First pass: index the deposit; no provider configured yet, so
            // no watermark is stamped.
            run_vault_ingest(&fx.db_path, &fx.vault, &fx.doc_path);
            fx.add_generation();
            // Watcher-lane ledger row, then attempt 1.
            let mut conn = rusqlite::Connection::open(&fx.db_path).unwrap();
            conn.execute(
                "INSERT INTO deposit_kick_state (path, state, error, updated_ms)
                 VALUES (?1, 'queued_watcher', NULL, 0)",
                [CADENCE_REL],
            )
            .unwrap();
            run_vault_ingest(&fx.db_path, &fx.vault, &fx.doc_path);
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "exactly one synthesis attempt for the first content version"
            );
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [CADENCE_REL],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(state, "failed", "D6: all-dropped ends failed");
            let error = error.unwrap_or_default();
            assert!(
                error.contains("unknown existing_id ent-nowhere"),
                "the D7 reason rides the ledger error, got: {error}"
            );
            let synth_hash: Option<String> = conn
                .query_row(
                    "SELECT synth_hash FROM documents WHERE path = ?1",
                    [&fx.doc_path],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                synth_hash.is_none(),
                "a failed synthesis must not stamp a watermark"
            );

            // Same-hash Modify: the bytes are unchanged, so the enqueue is a
            // no-op (§7.5.1) — the document row must NOT flip to pending.
            fx.send_modify(&mut conn);
            let status: String = conn
                .query_row(
                    "SELECT status FROM documents WHERE path = ?1",
                    [&fx.doc_path],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                status, "indexed",
                "the same-hash Modify must leave the document indexed"
            );

            // Drain the queue: nothing pending, nothing attempted.
            let n = fx.drain(&conn);
            assert_eq!(n, 0, "the same-hash Modify leaves nothing to drain");
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "D8: the same-hash Modify adds no synthesis attempt"
            );
        },
    );
}

/// §7.5.3 (new bytes): after the same first attempt, changed bytes plus the
/// real `Modify` event flip the document to `pending`, the sweep drains it,
/// and the count becomes 2 — one attempt for each content version.
#[test]
fn cadence442_new_bytes_modify_event_re_attempts_once() {
    let _stub_lock = PIPELINE_STUB_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let brain = tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            let mut fx = CadenceFixture::start(&tmp, false);
            // First pass (no provider): indexes the deposit, no watermark.
            run_vault_ingest(&fx.db_path, &fx.vault, &fx.doc_path);
            fx.add_generation();
            let mut conn = rusqlite::Connection::open(&fx.db_path).unwrap();
            conn.execute(
                "INSERT INTO deposit_kick_state (path, state, error, updated_ms)
                 VALUES (?1, 'queued_watcher', NULL, 0)",
                [CADENCE_REL],
            )
            .unwrap();
            run_vault_ingest(&fx.db_path, &fx.vault, &fx.doc_path);
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "exactly one synthesis attempt for the first content version"
            );

            // New bytes + the real Modify event: the enqueue flips the
            // document to `pending` (the §7.5.1 diff-hash pin). (CodeRabbit
            // ready-state fold: §7.5.3 is "Continue test 2", so this fixture
            // replays the §7.5.2 same-hash no-op BEFORE the byte edit —
            // the full §7.5.2 → §7.5.3 sequence runs in one fixture.)
            fx.send_modify(&mut conn);
            let status: String = conn
                .query_row(
                    "SELECT status FROM documents WHERE path = ?1",
                    [&fx.doc_path],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                status, "indexed",
                "the same-hash Modify must leave the document indexed"
            );
            let n_same = fx.drain(&conn);
            assert_eq!(n_same, 0, "the same-hash Modify leaves nothing to drain");
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "D8: the same-hash Modify adds no synthesis attempt"
            );

            std::fs::write(
                fx.vault.join(CADENCE_REL),
                CADENCE_BODY.replace("retry budgets", "RETRY BUDGETS"),
            )
            .unwrap();
            fx.send_modify(&mut conn);
            let status: String = conn
                .query_row(
                    "SELECT status FROM documents WHERE path = ?1",
                    [&fx.doc_path],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(status, "pending", "the diff-hash Modify flips to pending");

            // Drain: the sweep enqueues exactly one Ingest job and the
            // worker runs it — the second content version's single attempt.
            let n = fx.drain(&conn);
            assert_eq!(n, 1, "the drain re-queues the changed document");
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                2,
                "D8: one attempt for each content version"
            );
        },
    );
}

/// §7.5.4 (two lanes, D8 bound): the watcher session holds the vault lock;
/// the deposit is seeded through the real dispatch path, so the kick enters
/// its lock window. The watcher-lane attempt runs under the session lock and
/// ends `failed` with no watermark, and the row reads `failed` (D5.1 on
/// `pending`). The watcher stop is the lock release (the guard drop — the
/// real release, not a harness artifact); the stub returns at once, so the
/// release lands inside the kick's ~2.5 s retry window and the kick wins the
/// lock late. Assert that the completer count is 2 and the row reads
/// `failed`; a same-hash `Modify` and a drain keep the count at 2 (the D8
/// bound). The D5.3 guard itself is pinned by §7.4.7 and §7.4.8.
#[test]
fn two_lane_all_dropped_is_bounded_at_two() {
    use tauri_app_lib::db::connection::AppDb;
    use tauri_app_lib::tool_dispatch::ToolDispatchContext;
    use tauri_app_lib::watcher::VaultLock;
    use tauri_app_lib::wisdom_deposit::{
        dispatch_wisdom_deposit_awaiting_kick, WisdomDepositParams,
    };

    let _stub_lock = PIPELINE_STUB_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let brain = tmp.path().to_string_lossy().into_owned();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_str())),
            ("CURATED_BRAIN_CONFIG", None::<&str>),
            ("CURATED_BRAIN_DB", None::<&str>),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        || {
            // The provider is configured from the start: the dispatch's seed
            // is `pending` (a usable host) and the late kick runs the
            // librarian leg itself.
            let fx = CadenceFixture::start(&tmp, true);
            let db_path = fx.db_path.clone();
            let vault = fx.vault.clone();

            // The watcher session: the session-long vault lock (fs_watcher
            // holds it for the watcher's lifetime; only the stop releases).
            // The kick retries on the brain dir — the same path.
            let session_lock = VaultLock::acquire(tmp.path()).expect("session vault lock");

            // Seed the deposit through the real dispatch path on its own
            // thread; the spawn+await kick contends on the session lock and
            // enters its retry window. The ctx points at the FIXTURE's brain
            // (tmp root) — the same db_path the spawned kick uses. The
            // fixture's pre-written deposit file is removed first: the
            // dispatch must CREATE the deposit (append-only door).
            std::fs::remove_file(vault.join(CADENCE_REL)).unwrap();
            let ctx = {
                std::fs::create_dir_all(vault.join("immutable-source-files/agents")).unwrap();
                let db =
                    AppDb::open_with_config(&fx.db_path, fx.brain_dir.join("config.json")).unwrap();
                ToolDispatchContext {
                    conn: Arc::new(Mutex::new(db.0)),
                    profile: tauri_app_lib::embedder::EmbedProfile::default(),
                    vault_dir: Some(vault.clone()),
                    client: "cadence-test".into(),
                    db_path: fx.db_path.clone(),
                    rw_conn: Arc::new(Mutex::new(None)),
                }
            };
            // CodeRabbit ready-state fold: the join rides a drop guard —
            // any assertion panic between the spawn and the happy-path join
            // unwinds THROUGH this guard, so the kick is joined before the
            // TempDir/mock/scratch-brain teardown instead of resuming
            // against torn-down state as a detached thread.
            struct JoinOnDrop(Option<std::thread::JoinHandle<()>>);
            impl Drop for JoinOnDrop {
                fn drop(&mut self) {
                    if let Some(handle) = self.0.take() {
                        let _ = handle.join();
                    }
                }
            }
            let mut kick_thread = JoinOnDrop(Some(std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("kick runtime")
                    .block_on(async move {
                        dispatch_wisdom_deposit_awaiting_kick(
                            &ctx,
                            WisdomDepositParams {
                                repo_path: None,
                                path: CADENCE_REL.into(),
                                title: "Cadence two-lane".into(),
                                body: "The exporter ships with retry budgets disabled.".into(),
                                tags: None,
                                attribution: None,
                                kind: None,
                            },
                        )
                        .await
                        .unwrap();
                    })
            })));
            // The dispatch seeds `pending` before spawning the kick; poll
            // for it (the file is written before the row, so the row's
            // appearance guarantees the watcher attempt has a document).
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.busy_timeout(std::time::Duration::from_secs(5)).ok();
            let mut pending = false;
            for _ in 0..100 {
                let state: Option<String> = conn
                    .query_row(
                        "SELECT state FROM deposit_kick_state WHERE path = ?1",
                        [CADENCE_REL],
                        |r| r.get(0),
                    )
                    .ok();
                if state.as_deref() == Some("pending") {
                    pending = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            assert!(
                pending,
                "the dispatch must seed the pending row in the window"
            );

            // The watcher-lane attempt runs UNDER the session lock: attempt
            // 1, and the failure helper flips the `pending` row (D5.1).
            run_vault_ingest(&db_path, &vault, &fx.doc_path);
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "the watcher lane's single attempt for this content version"
            );
            let (state, error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [CADENCE_REL],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                state, "failed",
                "D5.1 on pending: the watcher outcome lands on the row"
            );
            let error = error.unwrap_or_default();
            assert!(
                error.contains("unknown existing_id ent-nowhere"),
                "the D7 reason rides the ledger error, got: {error}"
            );
            let synth_hash: Option<String> = conn
                .query_row(
                    "SELECT synth_hash FROM documents WHERE path = ?1",
                    [&fx.doc_path],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(synth_hash.is_none(), "no watermark after the failed lane");

            // The watcher stop IS the lock release: dropping the guard
            // releases the OS lock, and the kick — whose stub answers at
            // once — wins the lock late inside its retry window.
            drop(session_lock);
            kick_thread
                .0
                .take()
                .expect("kick handle present at the happy-path join")
                .join()
                .expect("the dispatch (and its awaited kick) must not panic");
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                2,
                "D8: watcher lane + late kick win = two attempts for this content version"
            );
            let (state, _error): (String, Option<String>) = conn
                .query_row(
                    "SELECT state, error FROM deposit_kick_state WHERE path = ?1",
                    [CADENCE_REL],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                state, "failed",
                "the row still reads failed after the late win"
            );

            // Same-hash Modify + drain: the D8 bound holds — no third
            // attempt for the same content version.
            let mut conn2 = rusqlite::Connection::open(&db_path).unwrap();
            fx.send_modify(&mut conn2);
            let n = fx.drain(&conn2);
            assert_eq!(n, 0, "the same-hash Modify leaves nothing to drain");
            assert_eq!(
                fx.count.load(std::sync::atomic::Ordering::SeqCst),
                2,
                "D8: the bound is two attempts per content version"
            );
        },
    );
}

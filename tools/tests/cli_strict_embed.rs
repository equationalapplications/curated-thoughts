//! #393 W5 — query-time privacy-blocked outcomes on the `ct` CLI and the
//! standalone `curated-thoughts-mcp` binary (AC5.4, AC5.5, AC5.10).
//!
//! The brain is seeded with stub embeddings, then `config.json` is rewritten
//! to Strict + an External profile at a closed loopback port, and every child
//! runs with `CURATED_EMBED_STUB` REMOVED so the real gate answers.

mod common;

use common::{run_ct_with_env, seed_fact, with_seeded_brain};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Output, Stdio};

const REFUSAL: &str = "privacy-mode-strict: external embedding is disabled";
const HINT: &str = "hint: Strict privacy mode blocks non-loopback and external embedding endpoints; switch to a local (on-device) embed profile, point a local Ollama profile at a loopback host, or choose Ephemeral or Connected.";
const RECALL_BLOCKED: &str =
    "privacy-blocked: semantic chunk search skipped (strict privacy blocks non-loopback and external embedding)";

fn write_strict_external_config() {
    let dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    let config = r#"{"privacy":{"mode":"strict","chosen":true},"embed_profile":{"type":"external","model":"qwen/qwen3-embedding-4b","base_url":"http://127.0.0.1:9","api_key":"k"}}"#;
    std::fs::write(std::path::Path::new(&dir).join("config.json"), config).unwrap();
}

fn ct(args: &[&str]) -> Output {
    run_ct_with_env(args, [("CURATED_EMBED_STUB", ""), ("DATABASE_URL", "")])
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

/// AC5.4 — `ct search` and `ct code`: exit 1, constant + hint on stderr,
/// nothing on stdout.
#[test]
fn strict_search_and_code_exit_1_with_refusal_and_hint() {
    with_seeded_brain(|| {
        write_strict_external_config();
        for args in [["search", "q"], ["code", "q"]] {
            let out = ct(&args);
            let err = text(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{args:?}: {err}");
            let refusal_line = format!("error: {REFUSAL}");
            assert!(err.lines().any(|l| l == refusal_line), "{args:?}: {err}");
            assert!(err.lines().any(|l| l == HINT), "{args:?}: {err}");
            assert!(out.stdout.is_empty(), "{args:?}: {}", text(&out.stdout));
        }
    });
}

/// AC5.5 — `ct recall` with a matching wiki entry: exit 0, wiki hit,
/// privacy-blocked line; `--json` carries the marker.
#[test]
fn strict_recall_keeps_the_wiki_leg_and_marks_blocked() {
    with_seeded_brain(|| {
        seed_fact("fact_a");
        write_strict_external_config();

        let out = ct(&["recall", "fact_a"]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{err}");
        assert!(text(&out.stdout).contains("wiki: Title fact_a"));
        assert!(err.lines().any(|l| l == RECALL_BLOCKED), "{err}");

        let out = ct(&["recall", "--json", "fact_a"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["privacy_blocked"], true);
        assert_eq!(v["results"], serde_json::json!([]));
        assert!(!v["wiki"].as_array().unwrap().is_empty());
    });
}

/// AC5.5 — no wiki match on a blocked run: exit 1 with the bare refusal,
/// never 2.
#[test]
fn strict_recall_without_wiki_match_exits_1_never_2() {
    with_seeded_brain(|| {
        write_strict_external_config();
        let out = ct(&["recall", "--json", "zzznomatch"]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{err}");
        let refusal_line = format!("error: {REFUSAL}");
        assert!(err.lines().any(|l| l == refusal_line), "{err}");
        assert!(err.lines().any(|l| l == RECALL_BLOCKED), "{err}");
        assert!(out.stdout.is_empty());
    });
}

/// W5.3 item 3 — an unblocked `ct recall --json` carries no marker key.
#[test]
fn unblocked_recall_json_has_no_privacy_key() {
    with_seeded_brain(|| {
        seed_fact("fact_a");
        let out = common::run_ct(&["recall", "--json", "fact_a"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(v.get("privacy_blocked").is_none(), "{v}");
    });
}

/// Spawn the standalone MCP binary, run one `tools/call`, return the JSON-RPC
/// response for it.
fn mcp_call(tool: &str, arguments: serde_json::Value) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_curated-thoughts-mcp"))
        .env_remove("CURATED_EMBED_STUB")
        .env_remove("DATABASE_URL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn curated-thoughts-mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut send = |msg: serde_json::Value| writeln!(stdin, "{msg}").unwrap();
    let mut response = |id: u64| loop {
        let line = lines
            .next()
            .expect("server closed before responding")
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        if v["id"] == id {
            break v;
        }
    };
    send(
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2024-11-05","capabilities":{},
        "clientInfo":{"name":"test","version":"0"}}}),
    );
    response(1);
    send(serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    send(
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
        "params":{"name":tool,"arguments":arguments}}),
    );
    let out = response(2);
    let _ = child.kill();
    let _ = child.wait();
    out
}

fn mcp_payload(response: &serde_json::Value) -> serde_json::Value {
    let body = response["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text content: {response}"));
    serde_json::from_str(body).unwrap()
}

/// AC5.10 — the binary's `curated_recall_context` returns the MIXED shape.
#[test]
fn mcp_binary_recall_context_returns_the_mixed_shape() {
    with_seeded_brain(|| {
        seed_fact("fact_a");
        write_strict_external_config();
        let v = mcp_payload(&mcp_call(
            "curated_recall_context",
            serde_json::json!({"query":"fact_a"}),
        ));
        assert_eq!(v["privacy_blocked"], true, "{v}");
        assert_eq!(v["code_chunks"], serde_json::json!([]));
        assert!(!v["wiki_entries"].as_array().unwrap().is_empty(), "{v}");
    });
}

/// AC5.10 — the binary's `curated_search_code` is a tool error whose text
/// starts with the constant (routed through `mcp_error_hint`).
#[test]
fn mcp_binary_search_code_error_starts_with_the_constant() {
    with_seeded_brain(|| {
        write_strict_external_config();
        let r = mcp_call("curated_search_code", serde_json::json!({"query":"q"}));
        let msg = r["error"]["message"]
            .as_str()
            .unwrap_or_else(|| panic!("expected a tool error: {r}"));
        assert!(msg.starts_with(REFUSAL), "{msg}");
        assert!(msg.contains("Hint: Strict privacy mode"), "{msg}");
    });
}

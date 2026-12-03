//! #393 W8.2 item 10 — the standalone `curated-thoughts-mcp` binary started
//! with a Strict brain and `DATABASE_URL` serves its tools with the W5
//! refusals and never opens a Postgres connection. The rest of the battery is
//! `src-tauri/tests/strict_no_egress.rs`.

mod common;

use common::with_seeded_brain;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

const REFUSAL: &str = "privacy-mode-strict: external embedding is disabled";

fn write_config(mode: &str) {
    let dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    let config = serde_json::json!({
        "privacy": {"mode": mode, "chosen": true},
        "embed_profile": {"type": "external", "model": "qwen/qwen3-embedding-4b",
                          "base_url": "http://127.0.0.1:9", "api_key": "k"},
    });
    std::fs::write(
        std::path::Path::new(&dir).join("config.json"),
        config.to_string(),
    )
    .unwrap();
}

/// Run the binary against a trap "Postgres": handshake, optionally one search
/// call, then a quiet window. Returns (last response, accepted connections).
fn run_binary_against_trap(search: bool) -> (String, usize) {
    let trap = TcpListener::bind("127.0.0.1:0").unwrap();
    trap.set_nonblocking(true).unwrap();
    let db_url = format!(
        "postgres://u:p@127.0.0.1:{}/db",
        trap.local_addr().unwrap().port()
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_curated-thoughts-mcp"))
        .env_remove("CURATED_EMBED_STUB")
        .env("DATABASE_URL", db_url)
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
    let mut out = response(1).to_string();
    send(serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    if search {
        send(
            serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"curated_search_code","arguments":{"query":"q"}}}),
        );
        out = response(2).to_string();
    }
    std::thread::sleep(Duration::from_millis(1500));
    let accepted = std::iter::from_fn(|| trap.accept().ok()).count();
    let _ = child.kill();
    let _ = child.wait();
    (out, accepted)
}

#[test]
fn strict_mcp_binary_refuses_and_never_connects_to_postgres() {
    with_seeded_brain(|| {
        write_config("strict");
        let (response, accepted) = run_binary_against_trap(true);
        assert!(response.contains(REFUSAL), "{response}");
        assert_eq!(accepted, 0, "the outbox worker must not connect");
    });
}

/// Control: the same harness does see the worker outside Strict, so the zero
/// above is not vacuous.
#[test]
fn connected_mcp_binary_does_connect_to_postgres() {
    with_seeded_brain(|| {
        write_config("connected");
        let (_, accepted) = run_binary_against_trap(false);
        assert!(accepted > 0, "expected an outbox connection attempt");
    });
}

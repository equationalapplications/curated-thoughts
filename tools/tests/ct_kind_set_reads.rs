//! Lane 5 T5 gap pins (spec specs/2026-12-06-lane5-kind-tagging test plan
//! items 3/4): the READ surface end-to-end. The verb's write side is pinned
//! by `ct_kind_set.rs` (CLI) and `kind_retag.rs` (DB); the unit pins
//! (`wiki_recall_surfaces_kind_for_typed_fact`,
//! `typed_facts_enter_the_brief_at_their_kind_tier_slot`) cover the read
//! legs against hand-set columns. What nothing pinned until now is the
//! CHAIN: retag through the verb, then `ct recall` and `ct wisdom brief`
//! surface the new kind — item 3 places a retagged NULL row at tier 0 with
//! `kind: rule`; item 4 changes `lesson` → `trap` and the surface follows.

mod common;

use common::{run_ct, with_scoped_brain};
use serde_json::Value;
use std::process::Output;

fn json_of(out: &Output, what: &str) -> Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{what} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{what} stdout is not JSON ({e})"))
}

/// The retagged fact's row in `ct recall --json`'s wiki leg.
fn wiki_row(v: &Value, id: &str) -> Value {
    v["wiki"]
        .as_array()
        .expect("recall json has a wiki leg")
        .iter()
        .find(|r| r["id"] == *id)
        .unwrap_or_else(|| panic!("recall wiki leg misses {id}: {v}"))
        .clone()
}

fn retag(id: &str, kind: &str) {
    let out = run_ct(&["wisdom", "kind", "set", "--kind", kind, "--id", id, "--yes"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "retag failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn checkout_recall(_checkout: &std::path::Path, id: &str, kind: &str) {
    let out = run_ct(&["recall", "--json", id]);
    let v = json_of(&out, "ct recall --json");
    let row = wiki_row(&v, id);
    assert_eq!(
        row["kind"],
        serde_json::json!(kind),
        "recall surfaces the retagged kind: {row}"
    );
}

/// Test-plan item 3 (Q7): retag a NULL row to `rule`; `ct recall` returns
/// `kind: rule` and the brief places it at tier 0 — ahead of every untyped
/// statement, carrying the kind.
#[test]
fn retagged_null_row_surfaces_kind_rule_in_recall_and_brief_tier0() {
    with_scoped_brain(Some("org-1"), |checkout| {
        // A second UNTYPED repo-band fact, so tier-0 ordering is observable.
        common::seeded_fact_with_entity("fact_repo2", "hub-1", None);
        // F1 (ladder cycle 4): make the untyped peer WIN the tier tiebreak
        // before the retag. Brief ordering is tier asc, then `created_at`
        // DESC, then id — both rows stamp created_at = 100, so `fact_repo`
        // sorted ahead of `fact_repo2` by id even untyped and the ordering
        // assertion below held vacuously. A NEWER created_at for the peer
        // makes the pre-retag order discriminating.
        common::brain_db()
            .execute(
                "UPDATE llm_wiki_entries SET created_at = 200 WHERE id = 'fact_repo2'",
                [],
            )
            .unwrap();

        let p = checkout.to_str().unwrap();
        let brief_statements = |p: &str| -> Vec<Value> {
            json_of(
                &run_ct(&["wisdom", "brief", "--json", "--repo-path", p]),
                "ct wisdom brief --json",
            )["statements"]
                .as_array()
                .unwrap()
                .clone()
        };
        let pos_in = |statements: &[Value], id: &str| -> usize {
            statements
                .iter()
                .position(|s| s["id"] == *id)
                .unwrap_or_else(|| panic!("brief misses {id}"))
        };

        // Fixture-discrimination check: BEFORE the retag both facts are
        // untyped tier 4, and the newer peer must sort FIRST.
        let before = brief_statements(p);
        let pre_rule = pos_in(&before, "fact_repo");
        let pre_untyped = pos_in(&before, "fact_repo2");
        assert!(
            pre_untyped < pre_rule,
            "fixture discriminates: newer untyped peer must sort first before the retag (untyped at {pre_untyped}, fact_repo at {pre_rule})"
        );

        retag("fact_repo", "rule");

        checkout_recall(checkout, "fact_repo", "rule");

        let statements = brief_statements(p);
        let rule_pos = pos_in(&statements, "fact_repo");
        assert_eq!(
            statements[rule_pos]["kind"],
            serde_json::json!("rule"),
            "the brief statement carries the retagged kind"
        );
        // Tier 0: the retag FLIPS the order — the `rule` statement sorts
        // ahead of the newer untyped peer.
        let untyped_pos = pos_in(&statements, "fact_repo2");
        assert!(
            rule_pos < untyped_pos,
            "tier-0 placement flips the pre-retag order: rule statement at {rule_pos} must precede newer untyped peer at {untyped_pos}"
        );
    });
}

/// Test-plan item 4 (Q7): a wrongly typed row (`lesson`) retagged to `trap`
/// surfaces the new kind through both read legs.
#[test]
fn retagged_lesson_row_surfaces_trap_kind() {
    with_scoped_brain(Some("org-1"), |checkout| {
        // Seed the wrong kind directly; the verb then repairs it.
        let conn = common::brain_db();
        conn.execute(
            "UPDATE llm_wiki_entries SET okf_type = 'lesson' WHERE id = 'fact_repo'",
            [],
        )
        .unwrap();
        drop(conn);

        retag("fact_repo", "trap");

        checkout_recall(checkout, "fact_repo", "trap");

        let p = checkout.to_str().unwrap();
        let brief = json_of(
            &run_ct(&["wisdom", "brief", "--json", "--repo-path", p]),
            "ct wisdom brief --json",
        );
        let s = brief["statements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "fact_repo")
            .expect("brief carries the retagged fact");
        assert_eq!(s["kind"], serde_json::json!("trap"), "{s}");
    });
}

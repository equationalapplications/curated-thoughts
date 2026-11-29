//! Issue #378 ruling #1: the tools-crate read surfaces (MCP sidecar entry
//! lookup, `ct wiki list/get`, keyword entry search) honor the shared
//! forgotten arm. Seeds through the real migration path.

mod common;

use common::{brain_db, seed_fact, with_seeded_brain};
use curated_thoughts_tools::queries::{
    rank_wiki_entries, wiki_entry_sql_at, wiki_rows, WikiRowsMode,
};

fn event(id: &str, entry: &str, forgotten_at: Option<i64>) {
    brain_db()
        .execute(
            "INSERT INTO llm_wiki_events
               (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES (?1, 'ent_t', 'synthesized', 's', ?2, 100, ?3)",
            rusqlite::params![id, entry, forgotten_at],
        )
        .unwrap();
}

fn mcp_bodies(by_entity: bool, arg: &str) -> Vec<String> {
    let conn = brain_db();
    // Task 5 coordination (plan §Task 5): the shared temporal arms add `:now`
    // as parameter 2 after `?1`, so the body bind grows to `[arg, now]` —
    // bound by index only when `needs_now`. Task 6 landed the mode arg.
    let now = 1_000;
    let (sql, needs_now) = wiki_entry_sql_at(&conn, by_entity).unwrap();
    let mut stmt = conn.prepare(&sql).unwrap();
    let get = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
    let rows = if needs_now {
        stmt.query_map(rusqlite::params![arg, now], get).unwrap()
    } else {
        stmt.query_map([arg], get).unwrap()
    };
    rows.collect::<Result<Vec<_>, _>>().unwrap()
}

#[test]
fn tools_surfaces_hide_fully_forgotten_entry_and_keep_survivors() {
    with_seeded_brain(|| {
        seed_fact("gone"); // only backing event forgotten
        seed_fact("kept"); // two events, one forgotten
        seed_fact("plain"); // no events
        event("e-gone", "gone", Some(5));
        event("e-k1", "kept", Some(5));
        event("e-k2", "kept", None);

        let conn = brain_db();
        let ids = |rows: Vec<serde_json::Value>| -> Vec<String> {
            rows.iter()
                .map(|r| r["id"].as_str().unwrap().to_string())
                .collect()
        };

        let rows = ids(wiki_rows(&conn, WikiRowsMode::Live).unwrap());
        assert!(!rows.contains(&"gone".to_string()), "wiki_rows: {rows:?}");
        assert!(
            rows.contains(&"kept".to_string()),
            "wiki_rows survival: {rows:?}"
        );
        assert!(rows.contains(&"plain".to_string()));

        let ranked = ids(rank_wiki_entries(&conn, "Body", 10).unwrap());
        assert!(!ranked.contains(&"gone".to_string()), "rank: {ranked:?}");
        assert!(
            ranked.contains(&"kept".to_string()),
            "rank survival: {ranked:?}"
        );

        for (by_entity, arg) in [(true, "ent_t"), (false, "Body")] {
            let b = mcp_bodies(by_entity, arg);
            assert!(
                !b.contains(&"Body gone".to_string()),
                "mcp {by_entity}: {b:?}"
            );
            assert!(
                b.contains(&"Body kept".to_string()),
                "mcp survival {by_entity}: {b:?}"
            );
            assert!(b.contains(&"Body plain".to_string()));
        }
    });
}

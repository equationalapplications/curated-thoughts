//! Entity connections for Brain mode's right panel: outgoing edges + wikilink backlinks.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityEdgeView {
    pub id: String,
    pub edge_type: String,
    pub source_id: String,
    pub source_label: String,
    pub target_id: String,
    pub target_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityBacklink {
    pub entity_id: String,
    pub name: String,
    pub entity_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityConnections {
    pub outgoing: Vec<EntityEdgeView>,
    pub backlinks: Vec<EntityBacklink>,
}

/// Batch-load endpoint labels (facts + tasks) to avoid N+1 queries.
fn get_endpoint_labels_batch(
    conn: &Connection,
    cluster: &[String],
    record_ids: &[String],
) -> Result<HashMap<String, String>> {
    let mut labels = HashMap::new();

    if record_ids.is_empty() {
        return Ok(labels);
    }

    let cluster_ph = crate::db::entities::in_placeholders(cluster);

    // Load fact titles in one batch (cluster-closed: labels for the
    // survivor's redirected losers' rows resolve identically).
    let placeholders = record_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    // Forgotten-at gate (issue #378): a fully-forgotten fact must not supply
    // a label. Fail-closed — arm errors propagate.
    let forgotten_arm = crate::wisdom_match::entry_not_forgotten_arm_for(conn, "e")?;
    let query_str = format!(
        "SELECT e.id, e.title FROM llm_wiki_entries e \
         WHERE e.entity_id IN ({cluster_ph}) AND e.id IN ({placeholders}){forgotten_arm}"
    );

    let mut stmt = conn.prepare(&query_str)?;
    let mut params_vec: Vec<&dyn rusqlite::ToSql> =
        cluster.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
    for id in record_ids {
        params_vec.push(id);
    }

    let mut iter = stmt.query(rusqlite::params_from_iter(params_vec.iter().copied()))?;
    while let Some(row) = iter.next()? {
        let id: String = row.get(0)?;
        let title: String = row.get(1)?;
        labels.insert(id, title);
    }
    drop(iter);
    drop(stmt);

    // Load task descriptions for any remaining IDs
    let remaining_ids: Vec<&String> = record_ids
        .iter()
        .filter(|id| !labels.contains_key(id.as_str()))
        .collect();
    if !remaining_ids.is_empty() {
        let placeholders = remaining_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let query_str = format!(
            "SELECT id, description FROM llm_wiki_tasks WHERE entity_id IN ({cluster_ph}) AND id IN ({})",
            placeholders
        );

        let mut stmt = conn.prepare(&query_str)?;
        let mut params_vec: Vec<&dyn rusqlite::ToSql> =
            cluster.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        for id in &remaining_ids {
            params_vec.push(*id);
        }

        let mut iter = stmt.query(rusqlite::params_from_iter(params_vec.iter().copied()))?;
        while let Some(row) = iter.next()? {
            let id: String = row.get(0)?;
            let description: String = row.get(1)?;
            labels.insert(id, description);
        }
    }

    // For any IDs still missing, use the raw ID as fallback
    for id in record_ids {
        if !labels.contains_key(id) {
            labels.insert(id.clone(), id.clone());
        }
    }

    Ok(labels)
}

/// Endpoint ids that name a cluster entry the forgotten arm excludes
/// (entries in the cluster minus entries the arm keeps). Fail-closed.
fn forgotten_endpoint_ids(
    conn: &Connection,
    cluster: &[String],
    ids: &[String],
) -> Result<std::collections::HashSet<String>> {
    let mut excluded = std::collections::HashSet::new();
    if ids.is_empty() {
        return Ok(excluded);
    }
    let arm = crate::wisdom_match::entry_not_forgotten_arm_for(conn, "e")?;
    if arm.is_empty() {
        return Ok(excluded);
    }
    let cluster_ph = crate::db::entities::in_placeholders(cluster);
    let ph = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let base = format!(
        "SELECT e.id FROM llm_wiki_entries e \
         WHERE e.entity_id IN ({cluster_ph}) AND e.id IN ({ph})"
    );
    let params: Vec<&String> = cluster.iter().chain(ids.iter()).collect();
    let collect = |sql: String| -> Result<std::collections::HashSet<String>> {
        let mut stmt = conn.prepare(&sql)?;
        let set = stmt
            .query_map(rusqlite::params_from_iter(params.iter().copied()), |r| {
                r.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(set)
    };
    let all = collect(base.clone())?;
    let kept = collect(format!("{base}{arm}"))?;
    excluded.extend(all.difference(&kept).cloned());
    Ok(excluded)
}

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Outgoing edges (endpoint labels resolved) + name-based wikilink backlinks.
pub fn get_entity_connections(conn: &Connection, entity_id: &str) -> Result<EntityConnections> {
    // Fix round 1 (Important 2, spec R2.7.5 / r13-m3): the WHOLE lookup
    // resolves redirects and is cluster-closed — a stale loser link must
    // yield the survivor's edges, name, and backlinks consistently (never
    // the loser's edges under the survivor's name), and pre-merge edges
    // still anchored on a loser must surface under the survivor.
    let resolved = crate::db::entities::resolve_entity_id(conn, entity_id)?;
    let cluster = crate::db::entities::cluster_ids(conn, &resolved)?;

    // Read-side manifest filter (issue #158). Mirrors the gate
    // `wiki_graph::fetch_neighbors` applies on the traversal path: when the
    // entity has a strict ontology, off-manifest edges are grandfathered
    // pre-v1.42.0 rows the write-time gate never retroactively deletes, and
    // Brain Connections is exactly the surface a stale row is most visible.
    // Without a strict ontology, every edge is admitted (the gate is
    // closed, so the filter is a no-op).
    let vocab = crate::db::commit::resolve_strict_edge_vocabulary(conn, &resolved);

    let mut outgoing = Vec::new();
    {
        let placeholders = crate::db::entities::in_placeholders(&cluster);
        let mut stmt = conn.prepare(&format!(
            "SELECT id, source_id, target_id, edge_type FROM llm_wiki_edges
             WHERE entity_id IN ({placeholders})
             ORDER BY edge_type, created_at"
        ))?;
        let rows: Vec<(String, String, String, String)> = stmt
            .query_map(rusqlite::params_from_iter(cluster.iter()), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(
                |(_, _, _, edge_type): &(String, String, String, String)| match &vocab {
                    Some(v) => v.contains(edge_type),
                    None => true,
                },
            )
            .collect();

        // Forgotten-at gate (issue #378): drop edges whose source or target
        // entry is excluded by the forgotten arm (agrees with traversal).
        let rows = {
            let mut endpoints: Vec<String> = rows
                .iter()
                .flat_map(|(_, s, t, _)| [s.clone(), t.clone()])
                .collect();
            endpoints.sort();
            endpoints.dedup();
            let excluded = forgotten_endpoint_ids(conn, &cluster, &endpoints)?;
            if excluded.is_empty() {
                rows
            } else {
                rows.into_iter()
                    .filter(|(_, s, t, _)| !excluded.contains(s) && !excluded.contains(t))
                    .collect()
            }
        };

        // Collect all endpoint IDs for batch-loading (deduplicated)
        let mut dedup_ids = std::collections::HashSet::new();
        for (_, source_id, target_id, _) in &rows {
            dedup_ids.insert(source_id.clone());
            dedup_ids.insert(target_id.clone());
        }
        let all_record_ids: Vec<String> = dedup_ids.into_iter().collect();

        // Batch-load all labels in two queries (facts, then tasks) —
        // cluster-closed like the anchor lookup above.
        let labels = get_endpoint_labels_batch(conn, &cluster, &all_record_ids)?;

        // Build edges using pre-loaded labels
        for (id, source_id, target_id, edge_type) in rows {
            outgoing.push(EntityEdgeView {
                id,
                edge_type,
                source_label: labels.get(&source_id).cloned().unwrap_or(source_id.clone()),
                source_id,
                target_label: labels.get(&target_id).cloned().unwrap_or(target_id.clone()),
                target_id,
            });
        }
    }

    let name: Option<String> = conn
        .query_row(
            "SELECT name FROM live_entities WHERE id = ?1",
            [&resolved],
            |r| r.get(0),
        )
        .optional()?;
    let Some(name) = name else {
        return Ok(EntityConnections {
            outgoing,
            backlinks: Vec::new(),
        });
    };

    let pattern = format!("%[[{}]]%", escape_like(&name));
    // Forgotten-at gate (issue #378): a forgotten fact's body must not make
    // an entity appear as a backlink. Fail-closed.
    let forgotten_arm = crate::wisdom_match::entry_not_forgotten_arm_for(conn, "f")?;
    let mut stmt = conn.prepare(&format!(
        "SELECT e.id, e.name, e.entity_type FROM live_entities e
         WHERE e.id != ?1 AND e.deleted_at IS NULL
           AND (e.summary LIKE ?2 ESCAPE '\\'
                OR EXISTS (SELECT 1 FROM llm_wiki_entries f
                           WHERE f.entity_id = e.id AND f.deleted_at IS NULL
                             AND f.body LIKE ?2 ESCAPE '\\'{forgotten_arm}))
         ORDER BY e.name COLLATE NOCASE"
    ))?;
    let backlinks = stmt
        .query_map(params![resolved, pattern], |r| {
            Ok(EntityBacklink {
                entity_id: r.get(0)?,
                name: r.get(1)?,
                entity_type: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(EntityConnections {
        outgoing,
        backlinks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;
    use crate::db::entities::{create_entity, CreateEntityInput};

    fn make_entity(conn: &mut Connection, name: &str, summary: &str) -> String {
        create_entity(
            conn,
            &CreateEntityInput {
                name: name.into(),
                entity_type: None,
                summary: Some(summary.into()),
            },
        )
        .unwrap()
        .id
    }

    fn seed_fact(conn: &Connection, entity_id: &str, fact_id: &str, title: &str, body: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, '[]', 'inferred', 'user_confirmed', 100, 100)",
            params![fact_id, entity_id, title, body],
        )
        .unwrap();
    }

    #[test]
    fn outgoing_edges_resolve_endpoint_labels() {
        let mut conn = open_in_memory().unwrap();
        let entity_id = make_entity(&mut conn, "Alpha", "");
        seed_fact(&conn, &entity_id, "fact_a", "Fact A title", "Body A");
        conn.execute(
            "INSERT INTO llm_wiki_tasks (id, entity_id, description, status, priority, created_at, updated_at)
             VALUES ('task_b', ?1, 'Task B description', 'pending', 0, 100, 100)",
            [&entity_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_1', ?1, 'fact_a', 'task_b', 'blocks', 1757000000000)",
            [&entity_id],
        )
        .unwrap();

        let connections = get_entity_connections(&conn, &entity_id).unwrap();
        assert_eq!(connections.outgoing.len(), 1);
        let edge = &connections.outgoing[0];
        assert_eq!(edge.edge_type, "blocks");
        assert_eq!(edge.source_label, "Fact A title");
        assert_eq!(edge.target_label, "Task B description");
    }

    #[test]
    fn backlinks_found_in_fact_bodies_and_summaries() {
        let mut conn = open_in_memory().unwrap();
        let alpha = make_entity(&mut conn, "Alpha", "");
        let by_fact = make_entity(&mut conn, "Fact Referrer", "");
        seed_fact(
            &conn,
            &by_fact,
            "fact_1",
            "T",
            "Works with [[Alpha]] weekly.",
        );
        let by_summary = make_entity(&mut conn, "Summary Referrer", "Depends on [[Alpha]].");
        // Self-mention and unrelated entity must not appear.
        seed_fact(&conn, &alpha, "fact_self", "T", "I am [[Alpha]].");
        make_entity(&mut conn, "Bystander", "Nothing relevant.");

        let connections = get_entity_connections(&conn, &alpha).unwrap();
        let names: Vec<&str> = connections
            .backlinks
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert_eq!(names, vec!["Fact Referrer", "Summary Referrer"]);
        assert_eq!(connections.backlinks[0].entity_id, by_fact);
        assert_eq!(connections.backlinks[1].entity_id, by_summary);
    }

    #[test]
    fn like_wildcards_in_entity_name_are_escaped() {
        let mut conn = open_in_memory().unwrap();
        let pct = make_entity(&mut conn, "100% Done", "");
        let exact = make_entity(&mut conn, "Exact Referrer", "See [[100% Done]].");
        // Would match "100% Done" under an unescaped LIKE '%[[100% Done]]%'? No —
        // but an unescaped '%' means '[[100' + anything + ' Done]]' matches too:
        make_entity(&mut conn, "Loose Referrer", "See [[100 NOT Done]].");
        let _ = exact;

        let connections = get_entity_connections(&conn, &pct).unwrap();
        let names: Vec<&str> = connections
            .backlinks
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert_eq!(names, vec!["Exact Referrer"]);
    }

    /// Regression test for issue #158 on the Brain Connections read path.
    /// With a strict ontology, only in-manifest edges are surfaced; without
    /// one, every edge is admitted (the gate is closed, so the filter is a
    /// no-op).
    ///
    /// The off-manifest fixture row is anchored on `curated_entities` ids
    /// (`ce_src`/`ce_tgt`), the way the live corruption is anchored. An
    /// entry-only fixture would let this pass while real corruption
    /// survives.
    #[test]
    fn outgoing_edges_filter_off_manifest_types_when_ontology_is_strict() {
        let mut conn = open_in_memory().unwrap();
        let entity_id = make_entity(&mut conn, "Strict", "");
        // Endpoints anchored on curated entities (not entries) — the live
        // corruption shape.
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at, deleted_at)
             VALUES ('ce_src', 'src', 'concept', '', 1, 1, NULL),
                    ('ce_tgt', 'tgt', 'concept', '', 1, 1, NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entity_manifests (entity_id, mode, manifest_json, updated_at)
             VALUES (?1, 'strict',
                     '{\"node_types\":[{\"type\":\"concept\",\"description\":\"\"}],\
                      \"edge_types\":[{\"type\":\"depends_on\",\"source_type\":\"concept\",\
                      \"target_type\":\"concept\",\"description\":\"\"}]}', 0)",
            params![&entity_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_ok', ?1, 'ce_src', 'ce_tgt', 'depends_on', 1757000000000),
                    ('edge_off', ?1, 'ce_src', 'ce_tgt', 'fabricated_2026-09-09', 1757000000000)",
            params![&entity_id],
        )
        .unwrap();

        let connections = get_entity_connections(&conn, &entity_id).unwrap();
        let edge_types: Vec<&str> = connections
            .outgoing
            .iter()
            .map(|e| e.edge_type.as_str())
            .collect();
        assert_eq!(
            edge_types,
            vec!["depends_on"],
            "off-manifest edges must not reach the Brain Connections panel"
        );
    }

    /// Non-strict ontology: no filter. Every edge admitted.
    #[test]
    fn outgoing_edges_admit_every_edge_when_ontology_is_not_strict() {
        let mut conn = open_in_memory().unwrap();
        let entity_id = make_entity(&mut conn, "Open", "");
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at, deleted_at)
             VALUES ('ce_src', 'src', 'concept', '', 1, 1, NULL),
                    ('ce_tgt', 'tgt', 'concept', '', 1, 1, NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_a', ?1, 'ce_src', 'ce_tgt', 'depends_on', 1757000000000),
                    ('edge_b', ?1, 'ce_src', 'ce_tgt', 'fabricated', 1757000000000)",
            params![&entity_id],
        )
        .unwrap();

        let connections = get_entity_connections(&conn, &entity_id).unwrap();
        let mut edge_types: Vec<&str> = connections
            .outgoing
            .iter()
            .map(|e| e.edge_type.as_str())
            .collect();
        edge_types.sort();
        assert_eq!(
            edge_types,
            vec!["depends_on", "fabricated"],
            "non-strict brains must not be filtered"
        );
    }

    fn seed_backing_event(
        conn: &Connection,
        entity_id: &str,
        id: &str,
        fact: &str,
        forgotten: Option<i64>,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_events
               (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES (?1, ?2, 'synthesized', 's', ?3, 100, ?4)",
            params![id, entity_id, fact, forgotten],
        )
        .unwrap();
    }

    fn seed_self_edge(conn: &Connection, entity_id: &str, fact: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_f', ?1, ?2, ?2, 'related', 1)",
            params![entity_id, fact],
        )
        .unwrap();
    }

    /// Issue #378: a fully-forgotten fact supplies no backlink match; a fact
    /// with one live backing event survives. (The endpoint-label path is
    /// covered by `forgotten_fact_is_dropped_from_labels_and_backlinks` below
    /// — T3 re-review r3 m7 renamed this test so its name no longer claims
    /// both paths.)
    #[test]
    fn forgotten_fact_is_gated_from_endpoint_backlinks() {
        let mut conn = open_in_memory().unwrap();
        let alpha = make_entity(&mut conn, "Alpha", "");
        let referrer = make_entity(&mut conn, "Referrer", "");
        seed_fact(&conn, &referrer, "f_gone", "Gone title", "See [[Alpha]].");
        seed_backing_event(&conn, &referrer, "ev_gone", "f_gone", Some(5));

        let c = get_entity_connections(&conn, &alpha).unwrap();
        assert!(c.backlinks.is_empty(), "forgotten body must not backlink");
    }

    #[test]
    fn forgotten_fact_is_dropped_from_labels_and_backlinks() {
        let mut conn = open_in_memory().unwrap();
        let referrer = make_entity(&mut conn, "Referrer", "");
        seed_fact(&conn, &referrer, "f_gone2", "Gone2 title", "body");
        seed_backing_event(&conn, &referrer, "ev_gone2", "f_gone2", Some(5));
        seed_fact(&conn, &referrer, "f_gone", "Gone title", "body");
        seed_backing_event(&conn, &referrer, "ev_gone", "f_gone", Some(5));
        seed_self_edge(&conn, &referrer, "f_gone");
        seed_fact(&conn, &referrer, "f_live", "Live title", "body");
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_live', ?1, 'f_live', 'f_live', 'related', 2)",
            params![referrer],
        )
        .unwrap();
        // live source -> fully-forgotten target must be dropped; live -> live stays.
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_to_gone', ?1, 'f_live', 'f_gone2', 'related', 3)",
            params![referrer],
        )
        .unwrap();

        let c = get_entity_connections(&conn, &referrer).unwrap();
        let ids: Vec<&str> = c.outgoing.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["edge_live"],
            "edge to a forgotten endpoint must be dropped (agrees with traversal)"
        );
        assert_eq!(c.outgoing[0].source_label, "Live title");
    }

    #[test]
    fn partially_forgotten_fact_survives_in_labels_and_backlinks() {
        let mut conn = open_in_memory().unwrap();
        let alpha = make_entity(&mut conn, "Alpha", "");
        let referrer = make_entity(&mut conn, "Referrer", "");
        seed_fact(&conn, &referrer, "f_kept", "Kept title", "See [[Alpha]].");
        seed_backing_event(&conn, &referrer, "ev_1", "f_kept", Some(5));
        seed_backing_event(&conn, &referrer, "ev_2", "f_kept", None);
        seed_self_edge(&conn, &referrer, "f_kept");

        let c = get_entity_connections(&conn, &alpha).unwrap();
        assert_eq!(c.backlinks.len(), 1);
        let c = get_entity_connections(&conn, &referrer).unwrap();
        assert_eq!(c.outgoing[0].source_label, "Kept title");
    }

    /// Fix round 1 (Important 2, r13-m3): a stale loser link yields the
    /// SURVIVOR's connections consistently — loser-anchored pre-merge edges
    /// surface under the survivor, labels resolve for loser-keyed rows, and
    /// the name is the survivor's.
    #[test]
    fn get_entity_connections_via_loser_is_resolved_and_cluster_closed() {
        let mut conn = open_in_memory().unwrap();
        let surv = make_entity(&mut conn, "Adrian", "");
        let loser = make_entity(&mut conn, "Adrian", "");
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES (?1, ?2, 1)",
            params![loser, surv],
        )
        .unwrap();
        // One edge anchored on the SURVIVOR, one still anchored on the
        // LOSER (pre-merge), endpoints are each entity's own fact.
        seed_fact(&conn, &surv, "fact_s", "Survivor fact", "s body");
        seed_fact(&conn, &loser, "fact_l", "Loser fact", "l body");
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_surv', ?1, 'fact_s', 'fact_s', 'related', 1)",
            [&surv],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_lose', ?1, 'fact_l', 'fact_l', 'related', 2)",
            [&loser],
        )
        .unwrap();

        let connections = get_entity_connections(&conn, &loser).unwrap();
        let edge_ids: Vec<&str> = connections.outgoing.iter().map(|e| e.id.as_str()).collect();
        assert!(
            edge_ids.contains(&"edge_surv") && edge_ids.contains(&"edge_lose"),
            "both cluster-anchored edges surface under the survivor: {edge_ids:?}"
        );
        // Labels resolve for the loser-anchored row too.
        let loser_edge = connections
            .outgoing
            .iter()
            .find(|e| e.id == "edge_lose")
            .unwrap();
        assert_eq!(loser_edge.source_label, "Loser fact");
    }
}

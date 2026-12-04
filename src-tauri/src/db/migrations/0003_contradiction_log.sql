-- #346 W8.1: the contradiction log. CT-owned (not an engine table), local to
-- this machine, append-only, never expires. Idempotent DDL executed on every
-- open — no schema_version stamp (the 0001/0002 shape).
CREATE TABLE IF NOT EXISTS contradiction_log (
    id          TEXT PRIMARY KEY,
    created_at  INTEGER NOT NULL,
    verdict     TEXT NOT NULL CHECK(verdict IN
                  ('retire','keep_both','route','no_target',
                   'already_replaced','reversed')),
    reason      TEXT NOT NULL,
    detector    TEXT NOT NULL,
    target_id   TEXT NOT NULL,
    incoming_id TEXT,
    proposal_id TEXT,
    source_path TEXT,
    reverses_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_contradiction_log_created
    ON contradiction_log(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_contradiction_log_source
    ON contradiction_log(source_path);

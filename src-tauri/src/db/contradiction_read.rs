//! The read-only front door of the contradiction report (issue #440), shared
//! by the `ct` CLI and the MCP tool so both refuse the same way. Nothing here
//! writes or migrates.

use rusqlite::{params, Connection, OptionalExtension};

use super::contradiction::{self, ReportFilter, ReportRow};

/// Hint of the refusal on a brain that predates `contradiction_log`.
pub const CONTRADICTION_LOG_HINT: &str = "brain schema is too old: `contradiction_log` is \
     missing — run the desktop app once to migrate the brain; this read never migrates";

/// A read the agent surfaces decline to serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadRefusal {
    pub code: &'static str,
    pub hint: String,
}

impl ReadRefusal {
    fn new(code: &'static str, hint: impl Into<String>) -> Self {
        Self {
            code,
            hint: hint.into(),
        }
    }

    /// The error object both surfaces emit.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "error": self.code, "hint": self.hint })
    }
}

impl std::fmt::Display for ReadRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.hint)
    }
}

impl std::error::Error for ReadRefusal {}

/// Why a read returned no rows: a typed refusal, or a failure.
#[derive(Debug)]
pub enum ReadError {
    Refused(ReadRefusal),
    Failed(anyhow::Error),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(r) => r.fmt(f),
            Self::Failed(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<ReadRefusal> for ReadError {
    fn from(r: ReadRefusal) -> Self {
        Self::Refused(r)
    }
}

impl From<anyhow::Error> for ReadError {
    fn from(e: anyhow::Error) -> Self {
        Self::Failed(e)
    }
}

impl From<rusqlite::Error> for ReadError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Failed(e.into())
    }
}

/// The agent surfaces' parameter rules (spec DD6): the cursor fields travel
/// together, and `limit` is at least 1. Pure — no database access. The app
/// path through [`contradiction::report`] is deliberately wider.
pub fn validate_report_params(filter: &ReportFilter) -> Result<(), ReadRefusal> {
    if filter.before_ms.is_some() != filter.before_id.is_some() {
        return Err(ReadRefusal::new(
            "invalid_params",
            "`before_ms` and `before_id` must be given together",
        ));
    }
    if filter.limit.is_some_and(|limit| limit < 1) {
        return Err(ReadRefusal::new(
            "invalid_params",
            "`limit` must be at least 1",
        ));
    }
    Ok(())
}

/// Whether the brain has the `contradiction_log` table. A PRAGMA read.
pub fn contradiction_log_exists(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare("PRAGMA table_info('contradiction_log')")?
        .exists([])
}

/// The probe as a refusal.
pub fn require_contradiction_log(conn: &Connection) -> Result<(), ReadError> {
    if contradiction_log_exists(conn)? {
        return Ok(());
    }
    Err(ReadRefusal::new("schema_too_old", CONTRADICTION_LOG_HINT).into())
}

/// Whether a log row has exactly this `(id, created_at)`.
pub fn cursor_exists(conn: &Connection, before_id: &str, before_ms: i64) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM contradiction_log WHERE id = ?1 AND created_at = ?2",
            params![before_id, before_ms],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Validation, probe, cursor check, then [`contradiction::report`].
pub fn run_contradictions_read(
    conn: &Connection,
    filter: &ReportFilter,
) -> Result<Vec<ReportRow>, ReadError> {
    validate_report_params(filter)?;
    require_contradiction_log(conn)?;
    if let (Some(id), Some(ms)) = (filter.before_id.as_deref(), filter.before_ms) {
        if !cursor_exists(conn, id, ms)? {
            return Err(ReadRefusal::new(
                "unknown_cursor",
                "no contradiction log row has this `before_id` and `before_ms`; \
                 cursors are local to one brain — start again without them",
            )
            .into());
        }
    }
    Ok(contradiction::report(conn, filter)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;

    fn seeded() -> Connection {
        let conn = open_in_memory().unwrap();
        for (id, at) in [("clog_a", 10), ("clog_b", 20)] {
            conn.execute(
                "INSERT INTO contradiction_log
                    (id, created_at, verdict, reason, detector, target_id, incoming_id)
                 VALUES (?1, ?2, 'retire', 'r', 'synthesis', 't', 'i')",
                params![id, at],
            )
            .unwrap();
        }
        conn
    }

    fn cursor(id: Option<&str>, ms: Option<i64>) -> ReportFilter {
        ReportFilter {
            before_id: id.map(str::to_string),
            before_ms: ms,
            ..Default::default()
        }
    }

    /// T4 delta r2 m1, RED-first on the clamp: a negative `limit` must clamp
    /// to the EMPTY read — SQLite reads a negative LIMIT as UNBOUNDED, and
    /// `ReportFilter` is shared with the app's timeline command, which never
    /// runs the agent-path validation. `min(1000)` lifted the cap instead.
    #[test]
    fn report_clamps_a_negative_limit_to_the_empty_read() {
        let conn = seeded();
        let rows = crate::db::contradiction::report(
            &conn,
            &ReportFilter {
                limit: Some(-1),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            rows.len(),
            0,
            "a negative limit is the empty read, not an unbounded one"
        );
    }

    fn refusal(conn: &Connection, filter: &ReportFilter) -> ReadRefusal {
        match run_contradictions_read(conn, filter) {
            Err(ReadError::Refused(r)) => r,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn validation_refuses_lone_cursor_and_zero_limit() {
        for filter in [
            cursor(Some("clog_a"), None),
            cursor(None, Some(10)),
            ReportFilter {
                limit: Some(0),
                ..Default::default()
            },
            // T4 r1 m3: negative limits reach the shared validation (the
            // surfaces parse i64 precisely so this holds).
            ReportFilter {
                limit: Some(-1),
                ..Default::default()
            },
        ] {
            let err = validate_report_params(&filter).unwrap_err();
            assert_eq!(err.code, "invalid_params", "{filter:?}");
        }
        validate_report_params(&ReportFilter::default()).unwrap();
        validate_report_params(&cursor(Some("clog_a"), Some(10))).unwrap();
    }

    #[test]
    fn probe_refuses_a_brain_without_the_log() {
        let conn = seeded();
        assert!(contradiction_log_exists(&conn).unwrap());
        conn.execute_batch("DROP TABLE contradiction_log").unwrap();
        assert!(!contradiction_log_exists(&conn).unwrap());
        let got = refusal(&conn, &ReportFilter::default());
        assert_eq!(
            got.to_json(),
            serde_json::json!({ "error": "schema_too_old", "hint": CONTRADICTION_LOG_HINT })
        );
        assert!(
            !contradiction_log_exists(&conn).unwrap(),
            "the probe never writes"
        );
    }

    #[test]
    fn nonexistent_and_mismatched_cursors_are_refused() {
        let conn = seeded();
        for filter in [
            cursor(Some("clog_missing"), Some(10)),
            cursor(Some("clog_b"), Some(10)),
        ] {
            assert_eq!(refusal(&conn, &filter).code, "unknown_cursor");
        }
        let page = run_contradictions_read(&conn, &cursor(Some("clog_b"), Some(20))).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, "clog_a");
    }

    #[test]
    fn report_caps_the_page_at_1000_even_when_limit_is_higher() {
        let conn = open_in_memory().unwrap();
        for i in 0..1005 {
            conn.execute(
                "INSERT INTO contradiction_log
                    (id, created_at, verdict, reason, detector, target_id, incoming_id)
                 VALUES (?1, ?2, 'retire', 'r', 'synthesis', 't', 'i')",
                params![format!("clog_{i:05}"), 1_000 + i as i64],
            )
            .unwrap();
        }
        let page = run_contradictions_read(
            &conn,
            &ReportFilter {
                limit: Some(5000),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            page.len(),
            1000,
            "the 1000-row cap binds even when the caller asks for more"
        );
        assert_eq!(page[0].id, "clog_01004", "newest first");
    }
}

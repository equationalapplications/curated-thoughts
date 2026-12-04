//! The precedence judge (spec 2026-12-03-contradiction-precedence, W1) and
//! the source-date reader (W5).
//!
//! A detector writes a [`Candidate`]; [`judge`] decides it by fixed rules.
//! The judge is pure: no config, no connection, no clock, no model. Reading
//! the target row is [`load_target_snapshot`]'s job, outside the judge.

use crate::db::commit::normalize_fact_body;
use crate::okf::types::OkfFrontmatterValue;
use crate::prompt_drop::is_human_tier;
use anyhow::Result;
use rusqlite::{types::Value, Connection, OptionalExtension};

/// Which detector wrote the candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detector {
    SupersessionDeposit,
    Synthesis,
}

/// "This incoming fact may conflict with this target fact" (W1.1).
#[derive(Debug, Clone)]
pub struct Candidate {
    pub detector: Detector,
    pub target_id: String,
    pub incoming_title: String,
    pub incoming_body: String,
    /// The incoming statement date, epoch ms (W5).
    pub incoming_date_ms: i64,
    /// True when the incoming fact will land human tier.
    pub incoming_human: bool,
    /// True only for a supersession deposit.
    pub declared_whole: bool,
    /// Vault-relative path of the source file.
    pub source_path: String,
}

/// What the judge reads about the target fact (W1.1).
#[derive(Debug, Clone)]
pub struct TargetSnapshot {
    pub source_type: Option<String>,
    pub deleted_at: Option<i64>,
    pub forgotten: bool,
    pub superseded_by: Option<String>,
    pub superseded_at: Option<i64>,
    /// `superseded_by` is set and its date has come (or reads as none).
    pub superseded_in_effect: bool,
    pub valid_from: Option<i64>,
    pub created_at: i64,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Retire,
    KeepBoth,
    Route,
    NoTarget,
    AlreadyReplaced,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Retire => "retire",
            Self::KeepBoth => "keep_both",
            Self::Route => "route",
            Self::NoTarget => "no_target",
            Self::AlreadyReplaced => "already_replaced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    TargetGone,
    TargetReplaced,
    HumanTarget,
    HumanCorrection,
    PartialConflict,
    TargetNewer,
    NewerReplacesOlder,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TargetGone => "target_gone",
            Self::TargetReplaced => "target_replaced",
            Self::HumanTarget => "human_target",
            Self::HumanCorrection => "human_correction",
            Self::PartialConflict => "partial_conflict",
            Self::TargetNewer => "target_newer",
            Self::NewerReplacesOlder => "newer_replaces_older",
        }
    }
}

/// Outcome of the whole-conflict test (W1.3), with the two normalized
/// remainders so every recorded verdict can be re-run and audited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WholeConflict {
    pub whole: bool,
    pub target_remainder: String,
    pub incoming_remainder: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgment {
    pub verdict: Verdict,
    pub reason: Reason,
    /// `None` when there is no target to compare against.
    pub conflict: Option<WholeConflict>,
}

/// The whole-conflict test (W1.3): a pure function over the two bodies.
///
/// Identical normalized bodies are not a conflict, and an empty body states
/// nothing — both fail before `declared_whole` is read. Otherwise a deposit
/// is whole by declaration, and any other pair must be near-verbatim: after
/// stripping the common token prefix and suffix, both remainders hold 1–3
/// tokens and the shared tokens are at least 75% of the longer body.
pub fn whole_conflict(
    declared_whole: bool,
    target_body: &str,
    incoming_body: &str,
) -> WholeConflict {
    let target_norm = normalize_fact_body(target_body);
    let incoming_norm = normalize_fact_body(incoming_body);
    let a: Vec<&str> = target_norm.split_whitespace().collect();
    let b: Vec<&str> = incoming_norm.split_whitespace().collect();

    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    // Bounded by what the prefix left, so the two never overlap.
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let a_rest = &a[prefix..a.len() - suffix];
    let b_rest = &b[prefix..b.len() - suffix];

    let comparable = !a.is_empty() && !b.is_empty() && a != b;
    let near_verbatim = (1..=3).contains(&a_rest.len())
        && (1..=3).contains(&b_rest.len())
        // Integer form of `shared / longer >= 0.75`.
        && (prefix + suffix) * 4 >= a.len().max(b.len()) * 3;

    WholeConflict {
        whole: comparable && (declared_whole || near_verbatim),
        target_remainder: a_rest.join(" "),
        incoming_remainder: b_rest.join(" "),
    }
}

/// The precedence table (W1.2), rows P1–P7; the first matching row decides.
/// Dates compare as integers, and a tie goes to the later arrival (P7).
pub fn judge(candidate: &Candidate, target: Option<&TargetSnapshot>) -> Judgment {
    let decided = |verdict, reason, conflict| Judgment {
        verdict,
        reason,
        conflict,
    };
    // P1
    let Some(target) = target.filter(|t| t.deleted_at.is_none() && !t.forgotten) else {
        return decided(Verdict::NoTarget, Reason::TargetGone, None);
    };
    let conflict = whole_conflict(
        candidate.declared_whole,
        &target.body,
        &candidate.incoming_body,
    );
    let whole = conflict.whole;
    let target_date = target.valid_from.unwrap_or(target.created_at);
    let (verdict, reason) = if target.superseded_in_effect {
        // P2. A scheduled supersession is not one yet.
        (Verdict::AlreadyReplaced, Reason::TargetReplaced)
    } else if is_human_tier(target.source_type.as_deref()) {
        (Verdict::Route, Reason::HumanTarget) // P3
    } else if candidate.incoming_human {
        (Verdict::Retire, Reason::HumanCorrection) // P4
    } else if !whole {
        (Verdict::KeepBoth, Reason::PartialConflict) // P5
    } else if candidate.incoming_date_ms < target_date {
        (Verdict::KeepBoth, Reason::TargetNewer) // P6
    } else {
        (Verdict::Retire, Reason::NewerReplacesOlder) // P7
    };
    decided(verdict, reason, Some(conflict))
}

/// Read the judge's view of `target_id`; `None` when no row exists.
pub fn load_target_snapshot(conn: &Connection, target_id: &str) -> Result<Option<TargetSnapshot>> {
    // Temporal columns are read untyped: a malformed value must not fail the
    // read (issue #413).
    let int = |v: Value| match v {
        Value::Integer(i) => Some(i),
        _ => None,
    };
    let row = conn
        .query_row(
            "SELECT source_type, deleted_at, superseded_by, superseded_at, valid_from,
                    created_at, body
               FROM llm_wiki_entries WHERE id = ?1",
            [target_id],
            |r| {
                Ok(TargetSnapshot {
                    source_type: r.get(0)?,
                    deleted_at: r.get(1)?,
                    forgotten: false,
                    superseded_by: r.get(2)?,
                    superseded_at: int(r.get(3)?),
                    superseded_in_effect: false,
                    valid_from: int(r.get(4)?),
                    created_at: r.get(5)?,
                    body: r.get(6)?,
                })
            },
        )
        .optional()?;
    let Some(mut snapshot) = row else {
        return Ok(None);
    };
    let arm = crate::wisdom_match::entry_not_forgotten_arm(conn)?;
    let visible: bool = conn.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM llm_wiki_entries e WHERE e.id = ?1{arm})"),
        [target_id],
        |r| r.get(0),
    )?;
    snapshot.forgotten = !visible;
    if snapshot.superseded_by.is_some() {
        snapshot.superseded_in_effect = conn.query_row(
            &format!(
                "SELECT EXISTS(SELECT 1 FROM llm_wiki_entries e WHERE e.id = :id AND {})",
                crate::wisdom_match::superseded_in_effect_sql()
            ),
            rusqlite::named_params! { ":id": target_id, ":now": crate::wisdom_deposit::now_ms() },
            |r| r.get(0),
        )?;
    }
    Ok(Some(snapshot))
}

/// The date a source file gives for its statements, epoch ms (W5): the
/// supersession file's `deposited_at` bullet, then the `stated_at`
/// frontmatter key, then the OKF `created_at` key. RFC 3339 or `YYYY-MM-DD`
/// (00:00 UTC); anything else counts as absent. Never a file mtime.
pub fn source_date_ms(content: &str) -> Option<i64> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let (fm, body) = crate::okf::frontmatter::parse_frontmatter(content);
    deposited_at_bullet(&body)
        .and_then(parse_date_ms)
        .or_else(|| {
            ["stated_at", "created_at"]
                .iter()
                .find_map(|key| match fm.fields.get(*key) {
                    Some(OkfFrontmatterValue::String(s)) => parse_date_ms(s),
                    _ => None,
                })
        })
}

/// The `deposited_at` bullet of a supersession file's header block (between
/// its `# Supersession:` heading and the replacement title).
fn deposited_at_bullet(body: &str) -> Option<&str> {
    let mut lines = body.lines().skip_while(|l| l.trim().is_empty());
    lines.next()?.strip_prefix("# Supersession:")?;
    lines
        .take_while(|l| !l.starts_with("# "))
        .find_map(|l| l.strip_prefix("- deposited_at:"))
}

fn parse_date_ms(raw: &str) -> Option<i64> {
    let raw = raw.trim();
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(t.timestamp_millis());
    }
    if raw.len() != "YYYY-MM-DD".len() {
        return None;
    }
    let day = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?;
    Some(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "the deploy port is 8080";
    const NEW: &str = "the deploy port is 9090";

    fn candidate(date: i64, human: bool, declared: bool, body: &str) -> Candidate {
        Candidate {
            detector: Detector::Synthesis,
            target_id: "fact_t".into(),
            incoming_title: body.into(),
            incoming_body: body.into(),
            incoming_date_ms: date,
            incoming_human: human,
            declared_whole: declared,
            source_path: "notes/a.md".into(),
        }
    }

    fn target(source_type: &str, date: i64) -> TargetSnapshot {
        TargetSnapshot {
            source_type: Some(source_type.into()),
            deleted_at: None,
            forgotten: false,
            superseded_by: None,
            superseded_at: None,
            superseded_in_effect: false,
            valid_from: Some(date),
            created_at: 1,
            body: OLD.into(),
        }
    }

    fn decide(c: &Candidate, t: Option<&TargetSnapshot>) -> (Verdict, Reason) {
        let j = judge(c, t);
        (j.verdict, j.reason)
    }

    #[test]
    fn precedence_truth_table() {
        use Reason as R;
        use Verdict as V;
        let c = candidate(200, false, false, NEW);
        // P1: missing, archived, forgotten.
        assert_eq!(decide(&c, None), (V::NoTarget, R::TargetGone));
        let mut t = target("librarian_inferred", 100);
        t.deleted_at = Some(5);
        assert_eq!(decide(&c, Some(&t)), (V::NoTarget, R::TargetGone));
        let mut t = target("librarian_inferred", 100);
        t.forgotten = true;
        assert_eq!(decide(&c, Some(&t)), (V::NoTarget, R::TargetGone));
        // P2 (before P3: a replaced human fact is already replaced).
        let mut t = target("user_confirmed", 100);
        t.superseded_by = Some("fact_n".into());
        t.superseded_at = Some(150);
        t.superseded_in_effect = true;
        assert_eq!(
            decide(&c, Some(&t)),
            (V::AlreadyReplaced, R::TargetReplaced)
        );
        // P3.
        for human in ["user_stated", "user_confirmed"] {
            let t = target(human, 100);
            assert_eq!(decide(&c, Some(&t)), (V::Route, R::HumanTarget));
        }
        let agent = target("librarian_inferred", 100);
        // P4.
        let h = candidate(1, true, false, "totally different words here");
        assert_eq!(decide(&h, Some(&agent)), (V::Retire, R::HumanCorrection));
        // P5.
        let partial = candidate(200, false, false, "totally different words here");
        assert_eq!(
            decide(&partial, Some(&agent)),
            (V::KeepBoth, R::PartialConflict)
        );
        // P6.
        let older = candidate(50, false, false, NEW);
        assert_eq!(decide(&older, Some(&agent)), (V::KeepBoth, R::TargetNewer));
        // P7.
        assert_eq!(decide(&c, Some(&agent)), (V::Retire, R::NewerReplacesOlder));
        // A NULL valid_from reads created_at (W5.3).
        let mut t = target("librarian_inferred", 100);
        t.valid_from = None;
        t.created_at = 300;
        assert_eq!(decide(&c, Some(&t)), (V::KeepBoth, R::TargetNewer));
        // Guardrail 1: the verdict carries the two normalized remainders.
        let remainders = judge(&c, Some(&agent)).conflict.unwrap();
        assert_eq!(remainders.target_remainder, "8080");
        assert_eq!(remainders.incoming_remainder, "9090");
    }

    #[test]
    fn human_target_routes_at_every_date() {
        for source_type in ["user_stated", "user_confirmed"] {
            for incoming in [50, 100, 200] {
                for human in [false, true] {
                    for declared in [false, true] {
                        let c = candidate(incoming, human, declared, NEW);
                        assert_eq!(
                            decide(&c, Some(&target(source_type, 100))),
                            (Verdict::Route, Reason::HumanTarget)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn human_incoming_retires_at_every_date() {
        for incoming in [50, 100, 200] {
            let c = candidate(incoming, true, false, NEW);
            assert_eq!(
                decide(&c, Some(&target("librarian_inferred", 100))),
                (Verdict::Retire, Reason::HumanCorrection)
            );
        }
    }

    #[test]
    fn equal_dates_incoming_wins() {
        let c = candidate(100, false, false, NEW);
        assert_eq!(
            decide(&c, Some(&target("librarian_inferred", 100))),
            (Verdict::Retire, Reason::NewerReplacesOlder)
        );
    }

    #[test]
    fn whole_conflict_near_verbatim_cases() {
        // One-token swap: 4 of 5 shared.
        assert!(whole_conflict(false, OLD, NEW).whole);
        // Whitespace is normalized away before comparing.
        assert!(whole_conflict(false, "the  deploy port\nis 8080", NEW).whole);
        // Four changed tokens, even at 80% shared.
        let a = "a b c d e f g h i j k l m n o p q r s t";
        let b = "a b c d e f g h W X Y Z m n o p q r s t";
        assert!(!whole_conflict(false, a, b).whole);
        // 70% shared.
        assert!(!whole_conflict(false, "a b c d e f g h i j", "a b c d X Y Z h i j").whole);
        // A pure insertion leaves one remainder empty.
        assert!(!whole_conflict(false, "a b c d e", "a b c X d e").whole);
        // Identical is not a conflict, declared or not.
        assert!(!whole_conflict(false, OLD, OLD).whole);
        assert!(!whole_conflict(true, OLD, OLD).whole);
        // Empty body.
        assert!(!whole_conflict(false, OLD, "").whole);
        assert!(!whole_conflict(false, "", NEW).whole);
        assert!(!whole_conflict(true, OLD, "  ").whole);
        // A deposit is whole by declaration.
        assert!(whole_conflict(true, OLD, "totally different words here").whole);
    }

    #[test]
    fn source_date_key_order() {
        const JAN5: i64 = 1_767_571_200_000;
        let all = "---\nstated_at: 2026-01-06\ncreated_at: 2026-01-07\n---\n\
                   # Supersession: t\n\n- supersedes: `x`\n\
                   - deposited_at: 2026-01-05T00:00:00Z\n- reason: r\n\n# t\n\nbody\n";
        assert_eq!(source_date_ms(all), Some(JAN5));
        assert_eq!(
            source_date_ms("---\nstated_at: 2026-01-05\ncreated_at: 2026-01-07\n---\nx\n"),
            Some(JAN5)
        );
        assert_eq!(
            source_date_ms("---\ncreated_at: \"2026-01-05T01:00:00+01:00\"\n---\nx\n"),
            Some(JAN5)
        );
        // An unreadable first key falls through to the next one.
        assert_eq!(
            source_date_ms("---\nstated_at: last week\ncreated_at: 2026-01-05\n---\nx\n"),
            Some(JAN5)
        );
        // A BOM does not hide the frontmatter.
        assert_eq!(
            source_date_ms("\u{feff}---\nstated_at: 2026-01-05\n---\nx\n"),
            Some(JAN5)
        );
        // `deposited_at` is a supersession-file bullet only, and only from
        // the header block, never from the replacement body.
        assert_eq!(
            source_date_ms("# Notes\n\n- deposited_at: 2026-01-05T00:00:00Z\n"),
            None
        );
        assert_eq!(
            source_date_ms(
                "# Supersession: t\n\n- supersedes: `x`\n\n# t\n\n\
                 - deposited_at: 2026-01-05T00:00:00Z\n"
            ),
            None
        );
    }

    #[test]
    fn source_date_rejects_free_text() {
        for bad in ["yesterday", "5 January 2026", "2026-13-01", "1767571200000", ""] {
            let content = format!("---\nstated_at: {bad}\n---\nbody\n");
            assert_eq!(source_date_ms(&content), None, "{bad:?}");
        }
        assert_eq!(source_date_ms("no frontmatter at all"), None);
    }
}

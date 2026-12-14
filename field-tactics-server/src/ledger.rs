//! The accounts match ledger, staged in the game store's own transaction.
//!
//! The `game-accounts` crate owns the `accounts_ledger` table and delivers
//! its committed rows to the accounts service. Its staging calls take a sqlx
//! transaction, but this server logs actions through rusqlite, and the design
//! needs the action that ends a game and its result to commit together. So
//! the ledger items are written here, inside the action's own rusqlite
//! transaction, in exactly the row format (and with the same validation) the
//! crate uses; the crate then reads and delivers them.

use game_accounts::protocol::{
    HISTORY_SCHEMA, HistoryEnd, HistoryReport, HistorySeatKind, MatchRef, OpenMatch, OutcomeKind,
    SeatEnd, SeatOutcome, SeatResult, Terminal, TimeControl,
};
use game_accounts::store::{Acknowledged, LedgerEntry};
use rusqlite::{OptionalExtension, Transaction, params};
use std::collections::HashSet;
use uuid::Uuid;

use crate::store::{StoreError, StoreResult};

/// The ledger items to stage with one write. Empty means nothing to stage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LedgerOps {
    pub open: Option<OpenMatch>,
    pub outcomes: Vec<SeatOutcome>,
    pub terminal: Option<Terminal>,
    /// The game's history report (`accounts_history_outbox`). Independent of
    /// the match: a failure to stage it is logged and never fails the write.
    pub history: Option<HistoryReport>,
}

impl LedgerOps {
    pub fn is_empty(&self) -> bool {
        self.open.is_none()
            && self.outcomes.is_empty()
            && self.terminal.is_none()
            && self.history.is_none()
    }

    /// The match items only, without the history report.
    pub fn without_history(&self) -> LedgerOps {
        LedgerOps {
            history: None,
            ..self.clone()
        }
    }

    /// Only the history report.
    pub fn history_only(&self) -> LedgerOps {
        LedgerOps {
            history: self.history.clone(),
            ..LedgerOps::default()
        }
    }
}

/// The accounts `MatchRef` of a game's `local_ref` (32 hex digits).
pub fn match_ref(local_ref: &str) -> Option<MatchRef> {
    Uuid::try_parse(local_ref).ok()
}

/// The game `local_ref` of an accounts `MatchRef`.
pub fn local_ref_of(id: MatchRef) -> String {
    id.simple().to_string()
}

fn invalid(what: &str) -> StoreError {
    StoreError::new(format!("ledger: {what}"))
}

fn load(tx: &Transaction<'_>, id: MatchRef) -> StoreResult<Option<LedgerEntry>> {
    let body: Option<String> = tx
        .query_row(
            "SELECT body FROM accounts_ledger WHERE local_ref = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(body.map(|b| serde_json::from_str(&b)).transpose()?)
}

fn save(tx: &Transaction<'_>, id: MatchRef, entry: &LedgerEntry) -> StoreResult<()> {
    tx.execute(
        "UPDATE accounts_ledger SET body = ?1, deliverable = ?2 WHERE local_ref = ?3",
        params![
            serde_json::to_string(entry)?,
            i64::from(entry.next_item().is_some()),
            id.to_string()
        ],
    )?;
    Ok(())
}

fn stage_open(tx: &Transaction<'_>, open: &OpenMatch) -> StoreResult<()> {
    if open.seats.is_empty() || open.pool.is_empty() || open.rules_version.is_empty() {
        return Err(invalid("empty open fields"));
    }
    let seats: HashSet<_> = open.seats.iter().map(|s| s.seat).collect();
    let humans: Vec<_> = open
        .seats
        .iter()
        .filter(|s| !s.bot)
        .map(|s| s.account_id)
        .collect();
    let accounts: HashSet<_> = humans.iter().collect();
    if seats.len() != open.seats.len() || accounts.len() != humans.len() {
        return Err(invalid("duplicate seat or account"));
    }
    if matches!(open.time_control, TimeControl::Correspondence { days } if ![1, 3, 7].contains(&days))
    {
        return Err(invalid("correspondence days"));
    }
    if let Some(existing) = load(tx, open.local_ref)? {
        return if &existing.open.item == open {
            Ok(())
        } else {
            Err(invalid("conflicting open"))
        };
    }
    let entry = LedgerEntry {
        open: Acknowledged {
            item: open.clone(),
            acked: false,
        },
        outcomes: vec![],
        terminal: None,
        queued_waiting: false,
        opened: None,
    };
    tx.execute(
        "INSERT INTO accounts_ledger (local_ref, body) VALUES (?1, ?2)",
        params![open.local_ref.to_string(), serde_json::to_string(&entry)?],
    )?;
    Ok(())
}

fn stage_outcome(tx: &Transaction<'_>, id: MatchRef, outcome: &SeatOutcome) -> StoreResult<()> {
    let mut entry = load(tx, id)?.ok_or_else(|| invalid("match not staged"))?;
    if let Some(existing) = entry.outcomes.iter().find(|o| o.item.seat == outcome.seat) {
        return if &existing.item == outcome {
            Ok(())
        } else {
            Err(invalid("conflicting seat outcome"))
        };
    }
    if entry.terminal.is_some() {
        return Err(invalid("seat outcome after the terminal"));
    }
    if !entry.open.item.seats.iter().any(|s| s.seat == outcome.seat)
        || (outcome.kind == OutcomeKind::Finished) != outcome.place.is_some()
        || outcome
            .place
            .is_some_and(|p| p == 0 || usize::from(p) > entry.open.item.seats.len())
    {
        return Err(invalid("seat outcome"));
    }
    entry.outcomes.push(Acknowledged {
        item: outcome.clone(),
        acked: false,
    });
    save(tx, id, &entry)
}

fn stage_terminal(tx: &Transaction<'_>, id: MatchRef, terminal: &Terminal) -> StoreResult<()> {
    let mut entry = load(tx, id)?.ok_or_else(|| invalid("match not staged"))?;
    if let Some(existing) = &entry.terminal {
        return if &existing.item == terminal {
            Ok(())
        } else {
            Err(invalid("conflicting terminal"))
        };
    }
    entry.terminal = Some(Acknowledged {
        item: terminal.clone(),
        acked: false,
    });
    save(tx, id, &entry)
}

/// The crate's `StoreTx::report_history` validation, exactly.
fn valid_history(report: &HistoryReport) -> bool {
    let seats: HashSet<_> = report.seats.iter().map(|s| s.seat).collect();
    if report.schema != HISTORY_SCHEMA
        || report.seats.is_empty()
        || report.seats.len() > 8
        || seats.len() != report.seats.len()
        || report.rules_version.is_empty()
    {
        return false;
    }
    let abandoned = report.end == HistoryEnd::Abandoned;
    !report.seats.iter().any(|s| {
        (s.kind == HistorySeatKind::Bot) != s.bot.is_some()
            || (abandoned && (s.result != SeatResult::None || s.end == SeatEnd::Completed))
            || (!abandoned && s.end == SeatEnd::Abandoned)
    })
}

/// Stages a history report in `tx` with the semantics of the crate's
/// `StoreTx::report_history`: an identical restage is a no-op, a different
/// one conflicts. Delivery is the crate's (`PUT /internal/v1/history/{id}`).
pub fn stage_history(
    tx: &Transaction<'_>,
    id: MatchRef,
    report: &HistoryReport,
) -> StoreResult<()> {
    if !valid_history(report) {
        return Err(invalid("history report"));
    }
    let body = serde_json::to_string(report)?;
    let existing: Option<String> = tx
        .query_row(
            "SELECT body FROM accounts_history_outbox WHERE local_ref = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(stored) = existing {
        return if stored == body {
            Ok(())
        } else {
            Err(invalid("conflicting history report"))
        };
    }
    tx.execute(
        "INSERT INTO accounts_history_outbox (local_ref, body) VALUES (?1, ?2)",
        params![id.to_string(), body],
    )?;
    Ok(())
}

/// Stages `ops` for `local_ref` in `tx`. Nothing is delivered until `tx`
/// commits; an error means the caller must roll back.
pub fn stage(tx: &Transaction<'_>, local_ref: &str, ops: &LedgerOps) -> StoreResult<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let id = match_ref(local_ref).ok_or_else(|| invalid("local_ref is not a match ref"))?;
    if let Some(open) = &ops.open {
        if open.local_ref != id {
            return Err(invalid("open for another game"));
        }
        stage_open(tx, open)?;
    }
    for outcome in &ops.outcomes {
        stage_outcome(tx, id, outcome)?;
    }
    if let Some(terminal) = &ops.terminal {
        stage_terminal(tx, id, terminal)?;
    }
    if let Some(report) = &ops.history
        && let Err(error) = stage_history(tx, id, report)
    {
        // A single failed statement leaves the transaction usable in SQLite.
        tracing::error!(local_ref, %error, "could not stage the history report");
    }
    Ok(())
}

/// The committed ledger entry of a game, if it has one.
pub fn entry(tx: &Transaction<'_>, local_ref: &str) -> StoreResult<Option<LedgerEntry>> {
    match match_ref(local_ref) {
        Some(id) => load(tx, id),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_accounts::protocol::{HistorySeat, ReplayRef};
    use rusqlite::Connection;

    fn report(moves: u64) -> HistoryReport {
        HistoryReport {
            schema: HISTORY_SCHEMA,
            started_at: Some(1),
            ended_at: 2,
            duration_secs: 1,
            moves,
            end: HistoryEnd::Completed,
            rated: false,
            pool: "stratego:casual".into(),
            variant: "stratego".into(),
            rules_version: "2".into(),
            engine_build: "dev".into(),
            score_order: None,
            seats: vec![HistorySeat {
                seat: 0,
                account_id: Some(Uuid::from_u128(7)),
                kind: HistorySeatKind::Full,
                display_name: None,
                bot: None,
                result: SeatResult::Win,
                place: Some(1),
                end: SeatEnd::Completed,
                score: None,
                scores: Default::default(),
                side: None,
                facets: Default::default(),
            }],
            metadata: serde_json::json!({}),
            facets: Default::default(),
            replay: ReplayRef::unavailable(),
        }
    }

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE accounts_history_outbox (local_ref TEXT PRIMARY KEY, body TEXT NOT NULL, attempts BIGINT NOT NULL DEFAULT 0, next_attempt BIGINT NOT NULL DEFAULT 0, parked BIGINT NOT NULL DEFAULT 0)",
        )
        .unwrap();
        conn
    }

    fn count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM accounts_history_outbox", [], |r| {
            r.get(0)
        })
        .unwrap()
    }

    #[test]
    fn history_restages_identically_conflicts_otherwise_and_rolls_back() {
        let mut conn = conn();
        let id = Uuid::new_v4();
        let tx = conn.transaction().unwrap();
        stage_history(&tx, id, &report(3)).unwrap();
        drop(tx);
        assert_eq!(count(&conn), 0, "a rollback stages nothing");

        let tx = conn.transaction().unwrap();
        stage_history(&tx, id, &report(3)).unwrap();
        stage_history(&tx, id, &report(3)).unwrap();
        assert!(stage_history(&tx, id, &report(4)).is_err());
        tx.commit().unwrap();
        assert_eq!(count(&conn), 1);
        let body: String = conn
            .query_row("SELECT body FROM accounts_history_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(body, serde_json::to_string(&report(3)).unwrap());
    }

    #[test]
    fn invalid_history_is_refused_and_never_fails_the_write() {
        let mut bad = report(3);
        bad.end = HistoryEnd::Abandoned;
        assert!(!valid_history(&bad));
        let mut conn = conn();
        let tx = conn.transaction().unwrap();
        let ops = LedgerOps {
            history: Some(bad),
            ..LedgerOps::default()
        };
        stage(&tx, &Uuid::new_v4().simple().to_string(), &ops).unwrap();
        tx.commit().unwrap();
        assert_eq!(count(&conn), 0);
    }
}

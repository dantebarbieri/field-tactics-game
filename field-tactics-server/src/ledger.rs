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
    MatchRef, OpenMatch, OutcomeKind, SeatOutcome, Terminal, TimeControl,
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
}

impl LedgerOps {
    pub fn is_empty(&self) -> bool {
        self.open.is_none() && self.outcomes.is_empty() && self.terminal.is_none()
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
    Ok(())
}

/// The committed ledger entry of a game, if it has one.
pub fn entry(tx: &Transaction<'_>, local_ref: &str) -> StoreResult<Option<LedgerEntry>> {
    match match_ref(local_ref) {
        Some(id) => load(tx, id),
        None => Ok(None),
    }
}

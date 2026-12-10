//! Undoing an approval (SLI-224): [`undo_approval`] takes back what
//! approving a suggestion made, read from its approval record
//! (`applied_json`, [`Record`]), in one DB transaction (`BEGIN IMMEDIATE`):
//! all of it, or on any error nothing.
//!
//! The suggestion row is never written: it stays `approved` and out of the
//! Inbox's "to review" (a decided suggestion stays decided, V13). Only an
//! approval is undone; there is no Undo for Reject. A suggestion another
//! decision approved (a rule's apply to history, the pair decided in
//! Transactions) is refused: that decision is the one to undo.
//!
//! Each kind goes back through the path that already reverses it:
//!
//! - `categorization`: [`change::undo_in`] on its batch, which keeps any row
//!   changed since.
//! - `rule`: when the rule is as approved, [`change::undo_in`] on its apply
//!   to history first, then the rule is deleted. A rule the user edited or
//!   deleted since is kept, and so are the categories it set.
//! - `transfer_pair`: a pair the approval made is dissolved (both legs back
//!   in no group); detection's pair it confirmed goes back to suggested
//!   ([`transfer::undo_in`]), as does one from an approval recorded before
//!   SLI-224, which doesn't say which it was.
//! - `merchant_alias`: the alias is deleted and derived names recomputed;
//!   names the user set stay. An alias the user edited since is kept.
//! - `refund_link`: the link is deleted, the link rows the approval
//!   replaced are put back, and suggestions that no longer fit are dropped,
//!   the `links` change logged; an approval recorded before SLI-224 only
//!   deletes the link.
//!
//! A pair or link that changed since the approval is left as it is and
//! reported kept ([`Outcome::Kept`]), like a category changed since. A
//! second undo is refused ([`ApproveError::AlreadyUndone`]), told from what
//! is stored now: the batch undone, or what the approval made gone (or
//! back as it was). Nothing here logs transaction text.

use rusqlite::{Connection, TransactionBehavior};

use super::approve::{
    AliasRecord, CategorizedRecord, LinkRecord, LinkRow, Record, RuleRecord, TransferRecord,
    unlink_and_restore,
};
use super::payload::{RefundLink, TransferPair};
use super::{ApproveError, Error, Payload, SuggestionId, SuggestionKind, SuggestionStatus, get_in};
use crate::change::{self, BatchStatus};
use crate::change_log::Source;
use crate::db::Database;
use crate::id::ChangeBatchId;
use crate::link::LinkStatus;
use crate::merchant::{self, AliasDefinition};
use crate::rule::{self, RuleDefinition, StoreError};
use crate::transfer::{self, TransferStatus};

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;

/// What undoing an approval did, part by part, for the Undo bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoneApproval {
    pub id: SuggestionId,
    pub kind: SuggestionKind,
    /// Empty when the approval changed nothing (a categorisation whose
    /// rows already had those categories).
    pub parts: Vec<UndonePart>,
}

/// One part of an approval and what its undo did to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UndonePart {
    pub what: Part,
    pub outcome: Outcome,
}

/// A part of what an approval made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The categories a categorisation set, counted by row.
    Categories,
    /// The rule an approval stored.
    Rule,
    /// The categories the rule's apply to history set, counted by row.
    HistoryBatch,
    /// The confirmed transfer pair.
    TransferPair,
    /// The merchant name (alias).
    MerchantAlias,
    /// The confirmed refund or reimbursement link.
    Link,
    /// The link rows the approval changed or dropped, counted by row.
    ReplacedLinks,
}

/// What the undo did to a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Put back as it was before the approval.
    Reversed { count: usize },
    /// Left as it is now.
    Kept { count: usize, why: Kept },
}

/// Why a part was left as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It changed since the approval (a category set again, the pair
    /// unpaired, the link changed), or what the old value names is gone or
    /// no longer fits.
    ChangedSince,
    /// The user edited or deleted the rule or merchant name since: their
    /// version stays, with what it set.
    EditedByUser,
}

impl UndonePart {
    const fn reversed(what: Part, count: usize) -> Self {
        UndonePart {
            what,
            outcome: Outcome::Reversed { count },
        }
    }

    const fn kept(what: Part, count: usize, why: Kept) -> Self {
        UndonePart {
            what,
            outcome: Outcome::Kept { count, why },
        }
    }
}

/// Undoes approved suggestion `id` (module docs), in one DB transaction.
/// The suggestion stays approved. A pending or rejected suggestion is
/// [`ApproveError::NotApproved`]; one approved by another decision,
/// [`ApproveError::Settled`]; an approval undone already,
/// [`ApproveError::AlreadyUndone`]. On any error nothing is written.
pub fn undo_approval(db: &mut Database, id: SuggestionId) -> Result<UndoneApproval, ApproveError> {
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let undone = undo_approval_in(&tx, source, id)?;
    tx.commit()?;
    tracing::debug!(
        suggestion = %id,
        kind = undone.kind.as_str(),
        parts = undone.parts.len(),
        "undid an approval"
    );
    Ok(undone)
}

fn undo_approval_in(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
) -> Result<UndoneApproval, ApproveError> {
    let suggestion = get_in(conn, id)?;
    if suggestion.status != SuggestionStatus::Approved {
        return Err(ApproveError::NotApproved {
            id,
            status: suggestion.status,
        });
    }
    let applied = suggestion.applied.ok_or(Error::Corrupt(id))?;
    if applied.get("settled_by").is_some() {
        return Err(ApproveError::Settled(id));
    }
    let record = Record::parse(suggestion.kind, &applied).ok_or(Error::Corrupt(id))?;
    let parts = match (&suggestion.payload, record) {
        (Payload::Categorization(_), Record::Categorized(record)) => {
            categorization(conn, source, id, &record)?
        }
        (Payload::Rule(definition), Record::Rule(record)) => {
            rule(conn, source, id, definition, &record)?
        }
        (Payload::TransferPair(pair), Record::TransferPair(record)) => {
            transfer_pair(conn, id, pair, &record)?
        }
        (Payload::MerchantAlias(alias), Record::MerchantAlias(record)) => {
            merchant_alias(conn, id, alias, &record)?
        }
        (Payload::RefundLink(refund), Record::RefundLink(record)) => {
            refund_link(conn, source, id, refund, &record)?
        }
        _ => return Err(Error::Corrupt(id).into()),
    };
    Ok(UndoneApproval {
        id,
        kind: suggestion.kind,
        parts,
    })
}

/// Undoes `batch` ([`change::undo_in`]) as part `what`: the rows put back,
/// and those kept because they changed since.
fn undo_batch(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
    batch: ChangeBatchId,
    what: Part,
) -> Result<Vec<UndonePart>, ApproveError> {
    let summary = match change::undo_in(conn, source, batch) {
        Err(change::Error::AlreadyUndone(_)) => return Err(ApproveError::AlreadyUndone(id)),
        other => other?,
    };
    let mut parts = vec![UndonePart::reversed(what, summary.restored)];
    if summary.changed_since > 0 {
        parts.push(UndonePart::kept(
            what,
            summary.changed_since,
            Kept::ChangedSince,
        ));
    }
    Ok(parts)
}

fn categorization(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
    record: &CategorizedRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    match record.change_batch_id {
        Some(batch) => undo_batch(conn, source, id, batch, Part::Categories),
        // The approval changed nothing.
        None => Ok(Vec::new()),
    }
}

fn rule(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
    definition: &RuleDefinition,
    record: &RuleRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let history = match record.history_batch_id {
        Some(batch) => {
            let info = change::load_batch(conn, batch)?;
            if info.status == BatchStatus::Undone {
                return Err(ApproveError::AlreadyUndone(id));
            }
            Some(info)
        }
        None => None,
    };
    let as_approved = match rule::get_in(conn, record.rule_id) {
        Ok(stored) => stored.definition() == definition,
        // Without a history batch, the rule gone is the undo done.
        Err(StoreError::NotFound(_)) if history.is_none() => {
            return Err(ApproveError::AlreadyUndone(id));
        }
        Err(StoreError::NotFound(_)) => false,
        Err(error) => return Err(error.into()),
    };
    if !as_approved {
        let mut parts = vec![UndonePart::kept(Part::Rule, 1, Kept::EditedByUser)];
        if let Some(info) = history {
            parts.push(UndonePart::kept(
                Part::HistoryBatch,
                info.transactions,
                Kept::EditedByUser,
            ));
        }
        return Ok(parts);
    }
    let mut parts = match history {
        Some(info) => undo_batch(conn, source, id, info.id, Part::HistoryBatch)?,
        None => Vec::new(),
    };
    rule::delete_in(conn, record.rule_id)?;
    parts.push(UndonePart::reversed(Part::Rule, 1));
    Ok(parts)
}

fn transfer_pair(
    conn: &Connection,
    id: SuggestionId,
    pair: &TransferPair,
    record: &TransferRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let group = record.transfer_group_id;
    let mut legs = [pair.outflow, pair.inflow];
    legs.sort();
    let kept = || -> Result<Vec<UndonePart>, ApproveError> {
        Ok(vec![UndonePart::kept(
            Part::TransferPair,
            1,
            Kept::ChangedSince,
        )])
    };
    let reversed = || -> Result<Vec<UndonePart>, ApproveError> {
        Ok(vec![UndonePart::reversed(Part::TransferPair, 1)])
    };
    let Some(stored) = transfer::load_group(conn, group)? else {
        // Dissolving is how an approval that made the group is undone.
        return match record.created_group {
            Some(true) => Err(ApproveError::AlreadyUndone(id)),
            _ => kept(),
        };
    };
    let same_legs = stored.transactions == legs;
    if record.created_group == Some(true) {
        if stored.status != TransferStatus::Confirmed || !same_legs {
            return kept();
        }
        crate::removal::dissolve_transfer_group(conn, group)?;
        return reversed();
    }
    if stored.status == TransferStatus::Suggested && same_legs {
        return Err(ApproveError::AlreadyUndone(id));
    }
    let confirmed = transfer::Decision {
        group,
        action: transfer::Action::Confirm,
        transactions: legs,
    };
    match transfer::undo_in(conn, &confirmed) {
        Ok(()) => reversed(),
        Err(transfer::Error::Changed(_)) => kept(),
        Err(error) => Err(error.into()),
    }
}

fn merchant_alias(
    conn: &Connection,
    id: SuggestionId,
    alias: &AliasDefinition,
    record: &AliasRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let stored = match merchant::get_in(conn, record.merchant_alias_id) {
        Ok(stored) => stored,
        Err(merchant::Error::NotFound(_)) => return Err(ApproveError::AlreadyUndone(id)),
        Err(error) => return Err(error.into()),
    };
    if stored.definition() != alias {
        return Ok(vec![UndonePart::kept(
            Part::MerchantAlias,
            1,
            Kept::EditedByUser,
        )]);
    }
    merchant::delete_in(conn, record.merchant_alias_id)?;
    Ok(vec![UndonePart::reversed(Part::MerchantAlias, 1)])
}

fn refund_link(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
    refund: &RefundLink,
    record: &LinkRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let replaced = record.replaced.as_deref().unwrap_or_default();
    let Some(stored) = LinkRow::load(conn, record.link_id)? else {
        return Err(ApproveError::AlreadyUndone(id));
    };
    // A suggestion the approval confirmed in place is back as it was.
    if replaced.contains(&stored) {
        return Err(ApproveError::AlreadyUndone(id));
    }
    let as_approved = stored.status == LinkStatus::Confirmed.as_str()
        && stored.kind == refund.kind.as_str()
        && stored.inflow == refund.refund
        && stored.target == Some(refund.purchase)
        && stored.amount_minor == record.amount_minor;
    let mut parts = Vec::new();
    if !as_approved {
        parts.push(UndonePart::kept(Part::Link, 1, Kept::ChangedSince));
        if !replaced.is_empty() {
            parts.push(UndonePart::kept(
                Part::ReplacedLinks,
                replaced.len(),
                Kept::ChangedSince,
            ));
        }
        return Ok(parts);
    }
    let back = unlink_and_restore(
        conn,
        source,
        record.link_id,
        refund.refund,
        refund.purchase,
        replaced,
    )?;
    parts.push(UndonePart::reversed(Part::Link, 1));
    if !replaced.is_empty() {
        parts.push(UndonePart::reversed(Part::ReplacedLinks, back));
        if back < replaced.len() {
            parts.push(UndonePart::kept(
                Part::ReplacedLinks,
                replaced.len() - back,
                Kept::ChangedSince,
            ));
        }
    }
    Ok(parts)
}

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
//! - `rule`: [`change::undo_in`] on its apply to history first, then the
//!   rule is deleted when it is as approved. A rule the user edited is kept,
//!   and so are the categories it set; one the user deleted is gone, and
//!   its history is still reversed.
//! - `transfer_pair`: a pair the approval made is dissolved (both legs back
//!   in no group); detection's pair it confirmed goes back to suggested
//!   ([`transfer::undo_in`]), as does one from an approval recorded before
//!   SLI-224, which doesn't say which it was.
//! - `merchant_alias`: the alias is deleted and derived names recomputed;
//!   names the user set stay. An alias the user edited since is kept.
//! - `refund_link`: the link is deleted, the link rows the approval
//!   replaced are put back, and suggestions that no longer fit are dropped,
//!   the `links` change logged; an approval recorded before SLI-224 only
//!   deletes the link. A replaced settlement suggestion stays dropped (the
//!   record keeps no share label; `link::suggest` derives it again). A
//!   replaced row that touches neither side of the link makes the record
//!   corrupt.
//!
//! Whatever still belongs to the approval is reversed; every other part is
//! reported kept ([`Outcome::Kept`]) with why: changed since (a category
//! set again, the pair unpaired, the link changed), edited by the user (a
//! rule or merchant name), already reversed (a batch undone on its own, a
//! row back as it was) or gone (a row deleted). Told from what is stored
//! now. Only when no part has anything left to reverse, every part already
//! reversed or gone, is the undo refused ([`ApproveError::AlreadyUndone`]):
//! a second undo is. Nothing here logs transaction text.

use rusqlite::{Connection, TransactionBehavior};

use super::approve::{
    AliasRecord, CategorizedRecord, GroupOrigin, LinkRecord, LinkRow, Record, RuleRecord,
    TransferRecord, unlink_and_restore,
};
use super::payload::{RefundLink, TransferPair};
use super::{ApproveError, Error, Payload, SuggestionId, SuggestionKind, SuggestionStatus, get_in};
use crate::change::{self, BatchInfo, BatchStatus};
use crate::change_log::Source;
use crate::db::Database;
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
    /// Each with a count of at least one: a part of no rows is left out.
    /// Empty when the approval changed nothing (a categorisation whose rows
    /// already had those categories) or every row is already as it was.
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
    /// The user edited the rule or merchant name since: their version
    /// stays, with what it set.
    EditedByUser,
    /// Already as it was before the approval: its batch undone on its own,
    /// or the row back as it was (an undo done before).
    AlreadyReversed,
    /// The row is gone: deleted since, by the user or with a transaction.
    Gone,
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

    const fn count(&self) -> usize {
        match self.outcome {
            Outcome::Reversed { count } | Outcome::Kept { count, .. } => count,
        }
    }

    /// Whether the part has nothing left to reverse: already reversed, or
    /// gone.
    const fn nothing_left(&self) -> bool {
        matches!(
            self.outcome,
            Outcome::Kept {
                why: Kept::AlreadyReversed | Kept::Gone,
                ..
            }
        )
    }
}

/// Undoes approved suggestion `id` (module docs), in one DB transaction.
/// The suggestion stays approved. A pending or rejected suggestion is
/// [`ApproveError::NotApproved`]; one approved by another decision,
/// [`ApproveError::Settled`]; one with nothing left to reverse (undone
/// already), [`ApproveError::AlreadyUndone`]. On any error nothing is
/// written.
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
            categorization(conn, source, &record)?
        }
        (Payload::Rule(definition), Record::Rule(record)) => {
            rule(conn, source, definition, &record)?
        }
        (Payload::TransferPair(pair), Record::TransferPair(record)) => {
            transfer_pair(conn, pair, &record)?
        }
        (Payload::MerchantAlias(alias), Record::MerchantAlias(record)) => {
            merchant_alias(conn, alias, &record)?
        }
        (Payload::RefundLink(refund), Record::RefundLink(record)) => {
            // Only rows a link between these two can replace
            // (`LinkRow::touching`).
            let touches =
                |row: &LinkRow| row.inflow == refund.refund || row.target == Some(refund.purchase);
            if !record.replaced.iter().flatten().all(touches) {
                return Err(Error::Corrupt(id).into());
            }
            refund_link(conn, source, refund, &record)?
        }
        _ => return Err(Error::Corrupt(id).into()),
    };
    // Nothing reversed and nothing kept for a change: undone already. (A
    // categorisation that changed nothing has no parts and undoes as
    // nothing.) Whatever was written rolls back with the error.
    if !parts.is_empty() && parts.iter().all(UndonePart::nothing_left) {
        return Err(ApproveError::AlreadyUndone(id));
    }
    // A part of no rows says nothing (every row already as it was).
    let mut parts = parts;
    parts.retain(|part| part.count() > 0);
    Ok(UndoneApproval {
        id,
        kind: suggestion.kind,
        parts,
    })
}

/// Undoes `batch` ([`change::undo_in`]) as part `what`: the rows put back,
/// and those kept because they changed since. A batch undone on its own is
/// kept as already reversed.
fn undo_batch(
    conn: &Connection,
    source: Source,
    batch: &BatchInfo,
    what: Part,
) -> Result<Vec<UndonePart>, ApproveError> {
    if batch.status == BatchStatus::Undone {
        return Ok(vec![UndonePart::kept(
            what,
            batch.transactions,
            Kept::AlreadyReversed,
        )]);
    }
    let summary = change::undo_in(conn, source, batch.id)?;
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
    record: &CategorizedRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    match record.change_batch_id {
        Some(batch) => {
            let batch = change::load_batch(conn, batch)?;
            undo_batch(conn, source, &batch, Part::Categories)
        }
        // The approval changed nothing.
        None => Ok(Vec::new()),
    }
}

/// The rule is reversed (deleted) when it is as approved, kept when the
/// user edited it (R5: then its history is theirs too and stays), and gone
/// when deleted. The history batch still belongs to the approval when the
/// rule was deleted: deleting a rule keeps what it set, and
/// [`change::undo_in`] keeps any row changed since.
fn rule(
    conn: &Connection,
    source: Source,
    definition: &RuleDefinition,
    record: &RuleRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let history = record
        .history_batch_id
        .map(|batch| change::load_batch(conn, batch))
        .transpose()?;
    // Some(whether it is as approved), or None when it is gone.
    let as_approved = match rule::get_in(conn, record.rule_id) {
        Ok(stored) => Some(stored.definition() == definition),
        Err(StoreError::NotFound(_)) => None,
        Err(error) => return Err(error.into()),
    };
    let mut parts = match &history {
        Some(batch) if as_approved == Some(false) && batch.status != BatchStatus::Undone => {
            vec![UndonePart::kept(
                Part::HistoryBatch,
                batch.transactions,
                Kept::EditedByUser,
            )]
        }
        Some(batch) => undo_batch(conn, source, batch, Part::HistoryBatch)?,
        None => Vec::new(),
    };
    parts.push(match as_approved {
        Some(true) => {
            rule::delete_in(conn, record.rule_id)?;
            UndonePart::reversed(Part::Rule, 1)
        }
        Some(false) => UndonePart::kept(Part::Rule, 1, Kept::EditedByUser),
        None => UndonePart::kept(Part::Rule, 1, Kept::Gone),
    });
    Ok(parts)
}

fn transfer_pair(
    conn: &Connection,
    pair: &TransferPair,
    record: &TransferRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let group = record.transfer_group_id;
    let mut legs = [pair.outflow, pair.inflow];
    legs.sort();
    let part = |outcome| -> Result<Vec<UndonePart>, ApproveError> {
        Ok(vec![UndonePart {
            what: Part::TransferPair,
            outcome,
        }])
    };
    let kept = |why| part(Outcome::Kept { count: 1, why });
    let Some(stored) = transfer::load_group(conn, group)? else {
        return kept(Kept::Gone);
    };
    let same_legs = stored.transactions == legs;
    if record.created_group == GroupOrigin::Created {
        if stored.status != TransferStatus::Confirmed || !same_legs {
            return kept(Kept::ChangedSince);
        }
        crate::removal::dissolve_transfer_group(conn, group)?;
        return part(Outcome::Reversed { count: 1 });
    }
    if stored.status == TransferStatus::Suggested && same_legs {
        return kept(Kept::AlreadyReversed);
    }
    let confirmed = transfer::Decision {
        group,
        action: transfer::Action::Confirm,
        transactions: legs,
    };
    match transfer::undo_in(conn, &confirmed) {
        Ok(()) => part(Outcome::Reversed { count: 1 }),
        Err(transfer::Error::Changed(_)) => kept(Kept::ChangedSince),
        Err(error) => Err(error.into()),
    }
}

fn merchant_alias(
    conn: &Connection,
    alias: &AliasDefinition,
    record: &AliasRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let kept = |why| -> Result<Vec<UndonePart>, ApproveError> {
        Ok(vec![UndonePart::kept(Part::MerchantAlias, 1, why)])
    };
    let stored = match merchant::get_in(conn, record.merchant_alias_id) {
        Ok(stored) => stored,
        Err(merchant::Error::NotFound(_)) => return kept(Kept::Gone),
        Err(error) => return Err(error.into()),
    };
    if stored.definition() != alias {
        return kept(Kept::EditedByUser);
    }
    merchant::delete_in(conn, record.merchant_alias_id)?;
    Ok(vec![UndonePart::reversed(Part::MerchantAlias, 1)])
}

fn refund_link(
    conn: &Connection,
    source: Source,
    refund: &RefundLink,
    record: &LinkRecord,
) -> Result<Vec<UndonePart>, ApproveError> {
    let replaced = record.replaced.as_deref().unwrap_or_default();
    // Gone, or a suggestion the approval confirmed in place back as it was:
    // nothing is put back, and each replaced row is as it is.
    let stored = match LinkRow::load(conn, record.link_id)? {
        Some(stored) if !replaced.contains(&stored) => stored,
        other => {
            let why = match other {
                Some(_) => Kept::AlreadyReversed,
                None => Kept::Gone,
            };
            let mut parts = vec![UndonePart::kept(Part::Link, 1, why)];
            let mut back = 0;
            for row in replaced {
                if LinkRow::load(conn, row.id)?.as_ref() == Some(row) {
                    back += 1;
                }
            }
            for (count, why) in [
                (back, Kept::AlreadyReversed),
                (replaced.len() - back, Kept::Gone),
            ] {
                if count > 0 {
                    parts.push(UndonePart::kept(Part::ReplacedLinks, count, why));
                }
            }
            return Ok(parts);
        }
    };
    let as_approved = stored.status == LinkStatus::Confirmed
        && stored.kind == refund.kind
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

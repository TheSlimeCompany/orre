//! Approving and rejecting suggestions (ROADMAP M2.7).
//!
//! An approval applies the suggestion through the existing core APIs and
//! marks it `approved` in the same DB transaction (`BEGIN IMMEDIATE`), so
//! either both happen or neither does and the suggestion stays pending:
//!
//! - `categorization`: one `bulk_edit` change batch, undoable with
//!   [`change::undo`]. A transaction gets the category with
//!   `category_source = 'ai_approved'`, even over a category the user set
//!   (approving an explicit item is the user's choice; the impact preview
//!   counts those rows). A target already in that category is left as it
//!   is, whoever set it. A transaction that takes no category of its own
//!   now (a leg of a confirmed transfer, a linked refund's money in;
//!   [`crate::category::assign`]) is skipped, and the rest are set; the
//!   impact preview counts them. A split line's category is set by writing
//!   its transaction's lines back with that line changed (one write per
//!   transaction), which gives the lines new IDs.
//! - `rule`: the rule store, first in the list (decision record "rules",
//!   point 2), plus `rule::commit_apply` to history only when asked
//!   ([`ApproveOptions::apply_to_history`]), with nothing included: it never
//!   changes a category the user set (decision record "Inbox impact
//!   preview", point 1). Pending categorisations whose every item names a
//!   transaction the apply gave that same category are settled: marked
//!   approved under the apply's batch (point 4, [`Approved::settled`]).
//! - `transfer_pair`: detection's `suggested` group for exactly this pair is
//!   confirmed; otherwise a new confirmed group ([`transfer`]). A row on
//!   either side of a confirmed link is refused ([`ApproveError::Linked`]):
//!   links refuse transfer rows the same way.
//! - `merchant_alias`: [`merchant`]'s store, recomputing derived names.
//! - `refund_link`: a confirmed [`link`] to the purchase, of the payload's
//!   amount or, without one, as much as both sides can still take.
//!
//! Before anything is written the payload's references are checked again
//! against today's data ([`Payload::check`]): a target deleted or undone
//! since, or a split line whose transaction was split again, refuses the
//! approval ([`ApproveError::Invalid`]). Approving a decided suggestion is
//! [`ApproveError::NotPending`].
//!
//! **Locks.** `reconciled_through` guards balances only (decision record
//! "a lock guards balances only", 2026-11-19), and a suggestion can't
//! change a balance: categories, splits, names, tags, links and transfers
//! don't, and a suggestion can't exclude anything. So no suggestion kind
//! meets a lock today. Should
//! a write underneath refuse for a lock, the approval is refused as
//! [`ApproveError::Locked`].
//!
//! [`approve_all`] approves several in one DB transaction, all or none.
//!
//! The suggestion's `change_batch_id` is the batch the approval recorded (a
//! categorisation's, or a rule's apply to history), and `applied_json` what
//! else it made, by ID ([`Record`]): what [`undo_approval`](super::undo_approval)
//! reads to take it back. Nothing here logs transaction text or the payload.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::payload::{CategorizationItem, RefundLink, Target, TransferPair};
use super::{
    Error, Invalid, MAX_REASON_CHARS, Payload, SuggestionId, SuggestionKind, SuggestionStatus,
    get_in,
};
use crate::account::invalid;
use crate::category::assign::{self, NoOwnCategory};
use crate::change::{self, CategorySource, CategoryValue, ChangeKind, Field, Recorder, Value};
use crate::change_log::{self, Source};
use crate::db::Database;
use crate::edit;
use crate::id::{
    ChangeBatchId, LinkId, MerchantAliasId, RuleId, SplitId, TransactionId, TransferGroupId,
};
use crate::link::{self, LinkKind, LinkStatus, LinkTarget, NewLink};
use crate::merchant;
use crate::money::{Currency, Money};
use crate::reporting;
use crate::rule::{self, ApplyError, StoreError};
use crate::transfer::{self, TransferStatus};

#[cfg(test)]
#[path = "approve_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "refund_link_tests.rs"]
mod refund_link_tests;

/// What the user chose when approving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApproveOptions {
    /// For a `rule`: also apply it to past transactions (only those with
    /// no category or a rule's, never one the user set). Ignored for other
    /// kinds.
    pub apply_to_history: bool,
}

/// What an approval made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// The categories were set as one change batch.
    Categorized {
        batch: Option<ChangeBatchId>,
        transactions: usize,
    },
    /// The rule was stored, and applied to history when asked.
    Rule {
        rule: RuleId,
        history: Option<ChangeBatchId>,
    },
    /// The pair is a confirmed transfer.
    TransferPair { group: TransferGroupId },
    /// The alias was stored and names recomputed.
    MerchantAlias {
        alias: MerchantAliasId,
        renamed: usize,
    },
    /// The link was confirmed.
    RefundLink { link: LinkId },
}

/// An approved suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approved {
    pub id: SuggestionId,
    pub kind: SuggestionKind,
    pub applied: Applied,
    /// Pending categorisations a rule's approval settled (Inbox impact
    /// preview, point 4).
    pub settled: Vec<SuggestionId>,
}

/// Why approving, rejecting or undoing an approval failed. Nothing was
/// written: the suggestion stays pending, or for an undo, approved.
/// Messages name IDs, keys and amounts, never text.
#[derive(Debug, thiserror::Error)]
pub enum ApproveError {
    #[error(transparent)]
    Inbox(Error),

    /// [`approve_all`]: approving suggestion `id` failed, so none of the
    /// list was approved.
    #[error("couldn't approve suggestion {id}: {error}")]
    InList {
        id: SuggestionId,
        error: Box<ApproveError>,
    },

    /// [`approve_all`]: the list names suggestion `id` more than once.
    #[error("suggestion {0} is named more than once")]
    Repeated(SuggestionId),

    #[error("suggestion {id} is already {status}")]
    NotPending {
        id: SuggestionId,
        status: SuggestionStatus,
    },

    #[error("a rejection reason is at most {max} characters and not blank", max = MAX_REASON_CHARS)]
    Reason,

    /// [`undo_approval`](super::undo_approval) of a pending or rejected
    /// suggestion: only an approval can be undone.
    #[error("suggestion {id} is {status}, not approved: only an approval can be undone")]
    NotApproved {
        id: SuggestionId,
        status: SuggestionStatus,
    },

    /// [`undo_approval`](super::undo_approval): nothing is left to
    /// reverse, every part already reversed or gone (undone already).
    #[error("suggestion {0}'s approval is already undone")]
    AlreadyUndone(SuggestionId),

    /// [`undo_approval`](super::undo_approval) of a suggestion another
    /// decision approved: a rule's apply to history, or the pair decided in
    /// Transactions. That decision is the one to undo.
    #[error("suggestion {0} was approved by another decision; undo that one instead")]
    Settled(SuggestionId),

    /// What the suggestion names no longer fits today's data: a target
    /// deleted or undone since, a split line whose transaction was split
    /// again, a transaction split since, a category gone.
    #[error("the suggestion no longer fits: {0}")]
    Invalid(Invalid),

    /// A write would change these transactions on or before their
    /// account's locked date.
    #[error(
        "approving would change {} transaction(s) on or before their account's locked date; \
         unlock the account first",
        .0.len()
    )]
    Locked(Vec<TransactionId>),

    /// A transfer side that is on a side of a confirmed link.
    #[error("transaction {0} is linked as a refund, reimbursement or settlement; unlink it first")]
    Linked(TransactionId),

    /// A link with no amount, when one side has nothing left.
    #[error("transactions {refund} and {purchase} have nothing left to link")]
    NothingToLink {
        refund: TransactionId,
        purchase: TransactionId,
    },

    #[error("setting the categories: {0}")]
    Change(change::Error),

    #[error("storing the rule: {0}")]
    Rule(StoreError),

    #[error("applying the rule to past transactions: {0}")]
    Apply(ApplyError),

    #[error("recording the transfer: {0}")]
    Transfer(transfer::Error),

    #[error("storing the merchant name: {0}")]
    Merchant(merchant::Error),

    #[error("linking: {0}")]
    Link(link::Error),

    /// Reading the ledger for the preview of what approving would change
    /// ([`super::preview`]): a total overflowed.
    #[error("reading the ledger: {0}")]
    Reporting(reporting::Error),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
}

impl From<Error> for ApproveError {
    fn from(error: Error) -> Self {
        match error {
            Error::Invalid(invalid) => ApproveError::Invalid(invalid),
            other => ApproveError::Inbox(other),
        }
    }
}

impl From<reporting::Error> for ApproveError {
    fn from(error: reporting::Error) -> Self {
        match error {
            reporting::Error::Database(error) => ApproveError::Database(error),
            other => ApproveError::Reporting(other),
        }
    }
}

impl From<change::Error> for ApproveError {
    fn from(error: change::Error) -> Self {
        match error {
            change::Error::Locked { transaction, .. } => ApproveError::Locked(vec![transaction]),
            other => ApproveError::Change(other),
        }
    }
}

impl From<StoreError> for ApproveError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Change(change) => change.into(),
            other => ApproveError::Rule(other),
        }
    }
}

impl From<ApplyError> for ApproveError {
    fn from(error: ApplyError) -> Self {
        match error {
            ApplyError::Locked(transactions) => ApproveError::Locked(transactions),
            ApplyError::Rules(StoreError::Change(change::Error::Locked {
                transaction, ..
            })) => ApproveError::Locked(vec![transaction]),
            other => ApproveError::Apply(other),
        }
    }
}

impl From<transfer::Error> for ApproveError {
    fn from(error: transfer::Error) -> Self {
        ApproveError::Transfer(error)
    }
}

impl From<merchant::Error> for ApproveError {
    fn from(error: merchant::Error) -> Self {
        ApproveError::Merchant(error)
    }
}

impl From<link::Error> for ApproveError {
    fn from(error: link::Error) -> Self {
        ApproveError::Link(error)
    }
}

/// Approves suggestion `id`: applies it and marks it approved, in one DB
/// transaction (module docs). On an error nothing is written and the
/// suggestion stays pending.
pub fn approve(
    db: &mut Database,
    id: SuggestionId,
    options: ApproveOptions,
) -> Result<Approved, ApproveError> {
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let approved = approve_in(&tx, source, id, options)?;
    tx.commit()?;
    tracing::debug!(
        suggestion = %id,
        kind = approved.kind.as_str(),
        settled = approved.settled.len(),
        "approved a suggestion"
    );
    Ok(approved)
}

/// Approves every suggestion in `ids`, in order, in one DB transaction: all
/// of them or, on any error, none. The error is [`ApproveError::InList`],
/// naming the suggestion that failed, or [`ApproveError::Repeated`] when an
/// ID is listed twice; then nothing is written and every suggestion stays
/// pending.
///
/// A suggestion that an earlier one in the list settled (a categorisation
/// a rule's apply to history already made, [`Approved::settled`]) is
/// skipped, not refused: it is approved already, which is what the user
/// asked. It has no entry of its own in the result; it is in the settling
/// suggestion's `settled`. Listed before the rule, it is approved on its
/// own first and the rule doesn't settle it.
pub fn approve_all(
    db: &mut Database,
    ids: &[SuggestionId],
    options: ApproveOptions,
) -> Result<Vec<Approved>, ApproveError> {
    let mut seen = BTreeSet::new();
    if let Some(&repeated) = ids.iter().find(|id| !seen.insert(**id)) {
        return Err(ApproveError::Repeated(repeated));
    }
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut approved: Vec<Approved> = Vec::with_capacity(ids.len());
    let mut settled = BTreeSet::new();
    for &id in ids {
        if settled.contains(&id) {
            continue;
        }
        let one = approve_in(&tx, source, id, options).map_err(|error| ApproveError::InList {
            id,
            error: Box::new(error),
        })?;
        settled.extend(one.settled.iter().copied());
        approved.push(one);
    }
    tx.commit()?;
    tracing::debug!(
        approved = approved.len(),
        settled = settled.len(),
        "approved suggestions together"
    );
    Ok(approved)
}

/// [`approve`] inside the caller's DB transaction, its changes logged as
/// recorded by `source`: what [`impact`](super::impact) dry-runs.
pub(crate) fn approve_in(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
    options: ApproveOptions,
) -> Result<Approved, ApproveError> {
    approve_in_with(conn, source, id, options, None)
}

/// [`approve_in`], planning a rule's application to history from `planned`
/// (the ledger and the rows the suggestion's rule matches) instead of
/// reading every transaction again.
pub(crate) fn approve_in_with(
    conn: &Connection,
    source: Source,
    id: SuggestionId,
    options: ApproveOptions,
    planned: Option<rule::Planned<'_>>,
) -> Result<Approved, ApproveError> {
    let suggestion = get_in(conn, id)?;
    if suggestion.status != SuggestionStatus::Pending {
        return Err(ApproveError::NotPending {
            id,
            status: suggestion.status,
        });
    }
    suggestion.payload.check(conn)?;

    let mut settled = Vec::new();
    let (applied, batch, record) = match &suggestion.payload {
        Payload::Categorization(items) => {
            let (batch, transactions) = categorize(conn, source, items)?;
            let applied = Applied::Categorized {
                batch,
                transactions: transactions.len(),
            };
            let record = Record::Categorized(CategorizedRecord {
                change_batch_id: batch,
                transactions,
            });
            (applied, batch, record)
        }
        Payload::Rule(definition) => {
            let rule = rule::create_at_in(conn, definition, 0, rule::RuleOrigin::Inbox)?;
            let history = if options.apply_to_history {
                let preview = match planned {
                    Some(planned) => rule::preview_apply_planned(conn, rule, planned)?,
                    None => rule::preview_apply_in(conn, rule)?,
                };
                rule::commit_planned_in(conn, source, &preview, &BTreeSet::new())?.batch
            } else {
                None
            };
            if let Some(batch) = history {
                settled = settle(conn, id, batch)?;
            }
            let record = Record::Rule(RuleRecord {
                history_batch_id: history,
                rule_id: rule,
                settled: settled.clone(),
            });
            (Applied::Rule { rule, history }, history, record)
        }
        Payload::TransferPair(pair) => {
            let (group, created) = confirm_transfer(conn, pair)?;
            let record = Record::TransferPair(TransferRecord {
                created_group: if created {
                    GroupOrigin::Created
                } else {
                    GroupOrigin::Confirmed
                },
                transfer_group_id: group,
            });
            (Applied::TransferPair { group }, None, record)
        }
        Payload::MerchantAlias(alias) => {
            let (alias, renamed) = merchant::add_in(conn, alias)?;
            let record = Record::MerchantAlias(AliasRecord {
                merchant_alias_id: alias,
                renamed,
            });
            (Applied::MerchantAlias { alias, renamed }, None, record)
        }
        Payload::RefundLink(refund) => {
            let amount = link_amount(conn, refund)?;
            let new = new_link(refund, amount);
            let before = LinkRow::touching(conn, refund.refund, refund.purchase)?;
            let fields = edit::link_fields(conn, new.inflow, new.target.purchase())?;
            let link = change_log::track(conn, source, &fields, || {
                link::create_in(conn, &new).map_err(ApproveError::from)
            })?;
            let record = Record::RefundLink(LinkRecord {
                amount_minor: amount.minor(),
                link_id: link,
                replaced: Some(LinkRow::changed_since(conn, before)?),
            });
            (Applied::RefundLink { link }, None, record)
        }
    };
    decide(conn, id, batch, &record.to_json())?;
    Ok(Approved {
        id,
        kind: suggestion.kind,
        applied,
        settled,
    })
}

// The approval record ------------------------------------------------------------

/// What an approval recorded in `suggestion.applied_json`, one shape per
/// kind: written by [`approve`] and read back by
/// [`undo_approval`](super::undo_approval). A field added later is
/// optional, so a record written before it still reads. Holds IDs, counts
/// and, for a refund link, the link rows it replaced; no `Debug`, since a
/// link row can carry a share label.
pub(super) enum Record {
    Categorized(CategorizedRecord),
    Rule(RuleRecord),
    TransferPair(TransferRecord),
    MerchantAlias(AliasRecord),
    RefundLink(LinkRecord),
}

/// Fields in key order, so the stored JSON reads as it always has.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CategorizedRecord {
    /// `None` when nothing needed changing.
    pub change_batch_id: Option<ChangeBatchId>,
    pub transactions: Vec<TransactionId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RuleRecord {
    /// The apply to history, when asked for.
    pub history_batch_id: Option<ChangeBatchId>,
    pub rule_id: RuleId,
    /// The categorisations it settled.
    pub settled: Vec<SuggestionId>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransferRecord {
    /// How the group came about. Missing, for an approval recorded before
    /// SLI-224, reads as [`GroupOrigin::Unknown`].
    #[serde(default)]
    pub created_group: GroupOrigin,
    pub transfer_group_id: TransferGroupId,
}

/// How an approved pair's group came about (`created_group`), stored as
/// `"created"` or `"confirmed"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum GroupOrigin {
    /// The approval made it ([`transfer::record_confirmed_pair`]).
    Created,
    /// The approval confirmed detection's suggested group.
    Confirmed,
    /// Not recorded (an approval from before SLI-224).
    #[default]
    Unknown,
}

impl<'de> Deserialize<'de> for GroupOrigin {
    /// Also reads the `true` / `false` an earlier build of SLI-224 wrote.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Flag(bool),
            Named(Named),
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Named {
            Created,
            Confirmed,
            Unknown,
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Flag(true) | Stored::Named(Named::Created) => GroupOrigin::Created,
            Stored::Flag(false) | Stored::Named(Named::Confirmed) => GroupOrigin::Confirmed,
            Stored::Named(Named::Unknown) => GroupOrigin::Unknown,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AliasRecord {
    pub merchant_alias_id: MerchantAliasId,
    pub renamed: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LinkRecord {
    pub amount_minor: i64,
    pub link_id: LinkId,
    /// The link rows the approval changed or dropped, as they were (without
    /// a share label): a suggestion for the pair confirmed in place, one of
    /// another kind deleted, suggestions pruned. `None` for an approval
    /// recorded before SLI-224.
    #[serde(default)]
    pub replaced: Option<Vec<LinkRow>>,
}

impl Record {
    fn to_json(&self) -> serde_json::Value {
        match self {
            Record::Categorized(record) => serde_json::to_value(record),
            Record::Rule(record) => serde_json::to_value(record),
            Record::TransferPair(record) => serde_json::to_value(record),
            Record::MerchantAlias(record) => serde_json::to_value(record),
            Record::RefundLink(record) => serde_json::to_value(record),
        }
        .expect("a record of IDs, numbers and text serialises")
    }

    /// `json` read as the record of an approval of `kind`; `None` when it
    /// isn't one (a suggestion settled by another decision records
    /// `settled_by` instead).
    pub(super) fn parse(kind: SuggestionKind, json: &serde_json::Value) -> Option<Record> {
        let json = json.clone();
        match kind {
            SuggestionKind::Categorization => {
                serde_json::from_value(json).ok().map(Record::Categorized)
            }
            SuggestionKind::Rule => serde_json::from_value(json).ok().map(Record::Rule),
            SuggestionKind::TransferPair => {
                serde_json::from_value(json).ok().map(Record::TransferPair)
            }
            SuggestionKind::MerchantAlias => {
                serde_json::from_value(json).ok().map(Record::MerchantAlias)
            }
            SuggestionKind::RefundLink => serde_json::from_value(json).ok().map(Record::RefundLink),
        }
    }
}

/// Marks pending suggestion `id` approved, with what it recorded.
fn decide(
    conn: &Connection,
    id: SuggestionId,
    batch: Option<ChangeBatchId>,
    record: &serde_json::Value,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE suggestion SET status = 'approved', \
         decided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), change_batch_id = ?1, \
         applied_json = ?2 WHERE id = ?3 AND status = 'pending'",
        params![batch, record.to_string(), id],
    )?;
    Ok(())
}

// Categorisations ---------------------------------------------------------------

/// What setting a categorisation's items would do, item by item: the
/// writes for [`approve`] and the counts for the impact preview. Built by
/// the same code for both.
#[derive(Debug, Default)]
pub(super) struct CategorizationPlan {
    /// One value per transaction to write: a category, or the whole set of
    /// split lines with the named lines' categories changed.
    pub writes: Vec<(TransactionId, Value)>,
    /// Targets whose category would change.
    pub changes: usize,
    /// Of those, targets with a category the user set (`user` or
    /// `ai_approved`; any category on a split line, whose source isn't
    /// recorded), which approving overwrites.
    pub user_set: usize,
    /// Targets that already have that category.
    pub unchanged: usize,
    /// Targets gone since (deleted, undone, a line split again), a
    /// transaction split since, or a category gone.
    pub missing: usize,
    /// Transactions that take no category of their own now: a leg of a
    /// confirmed transfer or a linked refund's money in
    /// ([`crate::category::assign`]). Left as they are.
    pub skipped: usize,
}

/// Plans `items` against today's data. Reads only.
pub(super) fn plan_categorization(
    conn: &Connection,
    items: &[CategorizationItem],
) -> Result<CategorizationPlan, ApproveError> {
    let mut plan = CategorizationPlan::default();
    let mut categories: HashMap<&str, Option<i64>> = HashMap::new();
    let mut lines: BTreeMap<TransactionId, Vec<(SplitId, i64)>> = BTreeMap::new();
    for item in items {
        let key = item.category.as_str();
        let category = match categories.get(key) {
            Some(id) => *id,
            None => {
                let id = conn
                    .query_row("SELECT id FROM category WHERE key = ?1", [key], |row| {
                        row.get(0)
                    })
                    .optional()?;
                categories.insert(key, id);
                id
            }
        };
        let Some(category) = category else {
            plan.missing += 1;
            continue;
        };
        match item.target {
            Target::Transaction(transaction) => {
                let now = match change::read(conn, transaction, Field::Category) {
                    Ok(Value::Category(now)) => now,
                    Ok(_) => unreachable!("reading a category gives a category"),
                    Err(change::Error::TransactionNotFound(_)) => {
                        plan.missing += 1;
                        continue;
                    }
                    Err(error) => return Err(error.into()),
                };
                // The user's edit refuses these rows; an approval leaves
                // them out and sets the rest. A split row counts as gone,
                // as it always has (`Payload::check` refuses it first).
                match assign::no_own_category_in(conn, transaction)? {
                    Some(NoOwnCategory::Split) => {
                        plan.missing += 1;
                        continue;
                    }
                    Some(NoOwnCategory::Transfer | NoOwnCategory::Refund) => {
                        plan.skipped += 1;
                        continue;
                    }
                    None => {}
                }
                if now.category_id == Some(category) {
                    // Already there: it keeps who set it.
                    plan.unchanged += 1;
                    continue;
                }
                plan.changes += 1;
                plan.user_set += usize::from(matches!(
                    now.source,
                    Some(CategorySource::User | CategorySource::AiApproved)
                ));
                let target = CategoryValue {
                    category_id: Some(category),
                    source: Some(CategorySource::AiApproved),
                    rule_id: None,
                };
                plan.writes.push((transaction, Value::Category(target)));
            }
            Target::SplitLine(line) => {
                let parent: Option<TransactionId> = conn
                    .query_row(
                        "SELECT transaction_id FROM transaction_split WHERE id = ?1",
                        [line],
                        |row| row.get(0),
                    )
                    .optional()?;
                match parent {
                    Some(parent) => lines.entry(parent).or_default().push((line, category)),
                    None => plan.missing += 1,
                }
            }
        }
    }

    for (parent, wanted) in lines {
        let Value::Split(mut values) = change::read(conn, parent, Field::Split)? else {
            unreachable!("reading a split gives lines");
        };
        let ids: Vec<SplitId> = conn
            .prepare_cached(
                "SELECT id FROM transaction_split WHERE transaction_id = ?1 ORDER BY line_no",
            )?
            .query_map([parent], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let mut changed = false;
        for (line, category) in wanted {
            let Some(value) = ids
                .iter()
                .position(|id| *id == line)
                .and_then(|index| values.get_mut(index))
            else {
                plan.missing += 1;
                continue;
            };
            if value.category_id == Some(category) {
                plan.unchanged += 1;
                continue;
            }
            plan.changes += 1;
            plan.user_set += usize::from(value.category_id.is_some());
            value.category_id = Some(category);
            changed = true;
        }
        if changed {
            plan.writes.push((parent, Value::Split(values)));
        }
    }
    Ok(plan)
}

/// Sets `items` as one `bulk_edit` change batch. Returns the batch (none
/// when nothing changed) and the transactions it changed.
fn categorize(
    conn: &Connection,
    source: Source,
    items: &[CategorizationItem],
) -> Result<(Option<ChangeBatchId>, Vec<TransactionId>), ApproveError> {
    let plan = plan_categorization(conn, items)?;
    let mut recorder = Recorder::new(ChangeKind::BulkEdit);
    for (transaction, value) in plan.writes {
        recorder.set(conn, transaction, value)?;
    }
    let transactions: Vec<TransactionId> = recorder
        .changes()
        .map(|change| change.transaction)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let batch = recorder.finish(conn, source)?;
    Ok((batch, transactions))
}

/// Marks approved, under `batch` (a rule's apply to history), every pending
/// categorisation whose every item names a transaction the batch gave that
/// same category (Inbox impact preview, point 4). Returns them.
fn settle(
    conn: &Connection,
    rule_suggestion: SuggestionId,
    batch: ChangeBatchId,
) -> Result<Vec<SuggestionId>, ApproveError> {
    let mut set: HashMap<TransactionId, i64> = HashMap::new();
    {
        let mut statement = conn.prepare(
            "SELECT transaction_id, new_value FROM change_item \
             WHERE batch_id = ?1 AND field = 'category'",
        )?;
        let rows = statement.query_map([batch], |row| {
            Ok((row.get::<_, TransactionId>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (transaction, json) = row?;
            if let Some(Value::Category(CategoryValue {
                category_id: Some(category),
                ..
            })) = Value::from_json(Field::Category, &json)
            {
                set.insert(transaction, category);
            }
        }
    }
    if set.is_empty() {
        return Ok(Vec::new());
    }

    let pending: Vec<(SuggestionId, String)> = conn
        .prepare(
            "SELECT id, payload_json FROM suggestion \
             WHERE status = 'pending' AND kind = 'categorization' ORDER BY id",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut categories: HashMap<String, Option<i64>> = HashMap::new();
    let mut settled = Vec::new();
    for (id, json) in pending {
        let Ok(Payload::Categorization(items)) =
            Payload::from_stored(SuggestionKind::Categorization, &json)
        else {
            continue;
        };
        let mut covered = true;
        for item in &items {
            let Target::Transaction(transaction) = item.target else {
                covered = false;
                break;
            };
            let key = item.category.as_str();
            let category = match categories.get(key) {
                Some(id) => *id,
                None => {
                    let id = conn
                        .query_row("SELECT id FROM category WHERE key = ?1", [key], |row| {
                            row.get(0)
                        })
                        .optional()?;
                    categories.insert(key.to_owned(), id);
                    id
                }
            };
            if category.is_none() || set.get(&transaction) != category.as_ref() {
                covered = false;
                break;
            }
        }
        if covered {
            decide(
                conn,
                id,
                Some(batch),
                &json!({ "settled_by": rule_suggestion.get() }),
            )?;
            settled.push(id);
        }
    }
    Ok(settled)
}

// Transfers and links -------------------------------------------------------------

/// Confirms detection's suggested group for exactly this pair, or records a
/// new confirmed one. Says whether it made the group.
fn confirm_transfer(
    conn: &Connection,
    pair: &TransferPair,
) -> Result<(TransferGroupId, bool), ApproveError> {
    for side in [pair.outflow, pair.inflow] {
        if link::is_linked(conn, side)? {
            return Err(ApproveError::Linked(side));
        }
    }
    let group_of = |id: TransactionId| -> rusqlite::Result<Option<TransferGroupId>> {
        conn.query_row(
            "SELECT transfer_group_id FROM \"transaction\" WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
    };
    match (group_of(pair.outflow)?, group_of(pair.inflow)?) {
        (Some(a), Some(b)) if a == b => {
            // `Payload::check` let it through: detection's suggestion of
            // exactly this pair.
            conn.execute(
                "UPDATE transfer_group SET status = ?1 WHERE id = ?2 AND status = ?3",
                params![
                    TransferStatus::Confirmed.as_str(),
                    a,
                    TransferStatus::Suggested.as_str()
                ],
            )?;
            Ok((a, false))
        }
        _ => Ok((
            transfer::record_confirmed_pair(conn, pair.outflow, pair.inflow)?,
            true,
        )),
    }
}

/// A transfer pair the user decided in Transactions, with the Inbox
/// suggestions that decision settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferDecided {
    /// What changed, kept for [`transfer::undo`].
    pub decision: transfer::Decision,
    /// Pending `transfer_pair` suggestions for the same two rows: approved
    /// when the pair was confirmed, rejected when it was marked as not a
    /// transfer.
    pub settled: Vec<SuggestionId>,
}

/// The reason recorded on a suggestion rejected by a decision in
/// Transactions.
pub const DECIDED_IN_TRANSACTIONS: &str = "Decided in Transactions";

/// Confirms, rejects or unpairs transfer group `group` ([`transfer`]'s
/// decisions) and, in the same DB transaction, settles any pending agent
/// suggestion for exactly that pair, so the Inbox doesn't keep one the user
/// has already answered (decision record "transfer-pair confirmation
/// (built)"). Unpairing settles nothing: the pair was confirmed already.
/// Undoing the decision later leaves settled suggestions as they are.
pub fn decide_transfer(
    db: &mut Database,
    group: TransferGroupId,
    action: transfer::Action,
) -> Result<TransferDecided, ApproveError> {
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let decision = match action {
        transfer::Action::Confirm => transfer::confirm_in(&tx, group)?,
        transfer::Action::Reject => transfer::reject_in(&tx, group)?,
        transfer::Action::Unpair => transfer::unpair_in(&tx, group)?,
    };
    let settled = match action {
        transfer::Action::Unpair => Vec::new(),
        transfer::Action::Confirm | transfer::Action::Reject => {
            settle_transfer_pair(&tx, &decision)?
        }
    };
    tx.commit()?;
    Ok(TransferDecided { decision, settled })
}

/// Two rows the user marked as a transfer in Transactions, with the Inbox
/// suggestions that settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferMarked {
    /// What changed, kept for [`transfer::unmark`].
    pub marked: transfer::Marked,
    /// Pending `transfer_pair` suggestions for the same two rows, approved
    /// as the pair is confirmed.
    pub settled: Vec<SuggestionId>,
}

/// Marks `a` and `b` as one confirmed transfer ([`transfer::mark_in`]) and,
/// in the same DB transaction, settles any pending agent suggestion for
/// exactly that pair, as [`decide_transfer`]'s Confirm does. Undoing the
/// mark later leaves settled suggestions as they are.
pub fn mark_transfer(
    db: &mut Database,
    a: TransactionId,
    b: TransactionId,
) -> Result<TransferMarked, ApproveError> {
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let marked = transfer::mark_in(&tx, a, b)?;
    let confirmed = transfer::Decision {
        group: marked.group,
        action: transfer::Action::Confirm,
        transactions: marked.transactions,
    };
    let settled = settle_transfer_pair(&tx, &confirmed)?;
    tx.commit()?;
    Ok(TransferMarked { marked, settled })
}

/// A suggested pair linked as a refund: the pair rejected and a confirmed
/// refund made. What [`undo_refund_linked`] needs to reverse it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefundLinked {
    /// The pair's rejection.
    pub decision: transfer::Decision,
    /// The confirmed refund, from the money in to the money out.
    pub link: LinkId,
    pub inflow: TransactionId,
    pub purchase: TransactionId,
    pub amount: Money,
    /// The link rows the refund changed or dropped, as they were: a
    /// suggestion or decision for the same pair, and suggestions on either
    /// side that no longer fit. Undo puts them back.
    replaced: Vec<LinkRow>,
}

/// A `transaction_link` row, every column, as [`link_as_refund`] or an
/// approval found it. Serialised into a refund link's approval record
/// without its share label, a person's name that stays out of the record:
/// a settlement row read back from it can't be put back (the schema wants
/// its label), so it stays dropped, and `link::suggest` derives settlement
/// suggestions again. `Debug` doesn't show the label either.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LinkRow {
    pub(super) id: LinkId,
    pub(super) kind: LinkKind,
    pub(super) inflow: TransactionId,
    pub(super) target: Option<TransactionId>,
    #[serde(skip)]
    share_label: Option<String>,
    pub(super) amount_minor: i64,
    pub(super) status: LinkStatus,
    created_at: String,
}

impl fmt::Debug for LinkRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinkRow")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("inflow", &self.inflow)
            .field("target", &self.target)
            .field(
                "share_label",
                &self.share_label.as_ref().map(|_| "<redacted>"),
            )
            .field("amount_minor", &self.amount_minor)
            .field("status", &self.status)
            .field("created_at", &self.created_at)
            .finish()
    }
}

const LINK_ROW_COLUMNS: &str =
    "id, kind, inflow_id, target_id, share_label, amount_minor, status, created_at";

impl LinkRow {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let kind: String = row.get(1)?;
        let status: String = row.get(6)?;
        Ok(Self {
            id: row.get(0)?,
            kind: LinkKind::from_key(&kind).ok_or_else(|| invalid(row, "kind"))?,
            inflow: row.get(2)?,
            target: row.get(3)?,
            share_label: row.get(4)?,
            amount_minor: row.get(5)?,
            status: LinkStatus::from_key(&status).ok_or_else(|| invalid(row, "status"))?,
            created_at: row.get(7)?,
        })
    }

    /// The rows a link from `inflow` to `purchase` can change or drop
    /// ([`link::create_in`]: the pair's own row and the suggestions it
    /// prunes on either side).
    fn touching(
        conn: &Connection,
        inflow: TransactionId,
        purchase: TransactionId,
    ) -> rusqlite::Result<Vec<Self>> {
        conn.prepare(&format!(
            "SELECT {LINK_ROW_COLUMNS} FROM transaction_link \
             WHERE inflow_id = ?1 OR target_id = ?2 ORDER BY id"
        ))?
        .query_map(params![inflow, purchase], Self::read)?
        .collect()
    }

    /// Of `before` (read by [`LinkRow::touching`] before a link was made),
    /// the rows the link changed or dropped, as they were.
    fn changed_since(conn: &Connection, before: Vec<Self>) -> rusqlite::Result<Vec<Self>> {
        let mut replaced = Vec::new();
        for row in before {
            if Self::load(conn, row.id)?.as_ref() != Some(&row) {
                replaced.push(row);
            }
        }
        Ok(replaced)
    }

    pub(super) fn load(conn: &Connection, id: LinkId) -> rusqlite::Result<Option<Self>> {
        conn.query_row(
            &format!("SELECT {LINK_ROW_COLUMNS} FROM transaction_link WHERE id = ?1"),
            [id],
            Self::read,
        )
        .optional()
    }

    /// Puts the row back under its own ID, unless it no longer fits: its
    /// pair decided since (another row now holds it), or the schema's own
    /// checks refuse it as things are now (a payment split or shared since,
    /// a claim unmarked, a row gone). Such a row stays dropped, as linking
    /// drops a suggestion that no longer fits; a failed insert undoes only
    /// itself.
    fn restore(&self, conn: &Connection) -> rusqlite::Result<()> {
        let inserted = conn.execute(
            &format!(
                "INSERT INTO transaction_link ({LINK_ROW_COLUMNS}) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
            ),
            params![
                self.id,
                self.kind.as_str(),
                self.inflow,
                self.target,
                self.share_label,
                self.amount_minor,
                self.status.as_str(),
                self.created_at
            ],
        );
        match inserted {
            Ok(_) => Ok(()),
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

/// A suggested pair the user linked as a refund in Transactions, with the
/// Inbox suggestions that settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefundDecided {
    pub linked: RefundLinked,
    /// Pending `transfer_pair` suggestions for the same two rows, rejected
    /// as "Not a transfer" rejects them.
    pub settled: Vec<SuggestionId>,
}

/// Rejects suggested transfer group `group` ("Not a transfer", settling an
/// agent's pending suggestion for the pair as [`decide_transfer`] does) and
/// links its money in as a refund of its money out, for the money in's
/// whole amount, in one DB transaction (`BEGIN IMMEDIATE`). The link
/// follows [`link::create`]'s rules; if it is refused, the pair stays
/// suggested and nothing is written.
pub fn link_as_refund(
    db: &mut Database,
    group: TransferGroupId,
) -> Result<RefundDecided, ApproveError> {
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let decision = transfer::reject_in(&tx, group)?;
    let [a, b] = decision.transactions;
    let side = |id: TransactionId| -> Result<(i64, Currency), ApproveError> {
        Ok(tx.query_row(
            "SELECT amount_minor, currency FROM \"transaction\" WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    };
    let ((amount_a, currency), (amount_b, _)) = (side(a)?, side(b)?);
    let (inflow, purchase) = if amount_a > 0 && amount_b < 0 {
        (a, b)
    } else if amount_b > 0 && amount_a < 0 {
        (b, a)
    } else {
        // Not reachable for a pair, whose two sides have opposite amounts.
        return Err(if amount_a <= 0 && amount_b <= 0 {
            link::Error::NotMoneyIn(a)
        } else {
            link::Error::NotMoneyOut(if amount_a >= 0 { a } else { b })
        }
        .into());
    };
    let amount = Money::new(amount_a.max(amount_b), currency);
    let before = LinkRow::touching(&tx, inflow, purchase)?;
    let fields = edit::link_fields(&tx, inflow, Some(purchase))?;
    let link = change_log::track(&tx, source, &fields, || {
        link::create_in(
            &tx,
            &NewLink {
                kind: LinkKind::Refund,
                inflow,
                target: LinkTarget::Purchase(purchase),
                amount,
            },
        )
        .map_err(ApproveError::from)
    })?;
    let replaced = LinkRow::changed_since(&tx, before)?;
    let settled = settle_transfer_pair(&tx, &decision)?;
    tx.commit()?;
    Ok(RefundDecided {
        linked: RefundLinked {
            decision,
            link,
            inflow,
            purchase,
            amount,
            replaced,
        },
        settled,
    })
}

/// Reverses [`link_as_refund`]: deletes the refund, puts back the link rows
/// it changed or dropped (then drops suggestions that no longer fit, as
/// linking does), and sets the pair back to suggested, in one DB
/// transaction. Refused ([`transfer::Error::Changed`]) when the link or the
/// pair has changed since. Settled Inbox suggestions stay as they are.
pub fn undo_refund_linked(db: &mut Database, linked: &RefundLinked) -> Result<(), ApproveError> {
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed = || ApproveError::Transfer(transfer::Error::Changed(linked.decision.group));
    let stored = link::load_link(&tx, linked.link).map_err(|_| changed())?;
    if stored.status != LinkStatus::Confirmed
        || stored.inflow != linked.inflow
        || stored.target != LinkTarget::Purchase(linked.purchase)
        || stored.amount != linked.amount
    {
        return Err(changed());
    }
    unlink_and_restore(
        &tx,
        source,
        linked.link,
        linked.inflow,
        linked.purchase,
        &linked.replaced,
    )?;
    transfer::undo_in(&tx, &linked.decision)?;
    tx.commit()?;
    Ok(())
}

/// Deletes link `link` (from `inflow` to `purchase`), puts back the
/// `replaced` rows, then drops suggestions that no longer fit, as linking
/// does, logging the `links` of every money in it touches as recorded by
/// `source`, inside the caller's DB transaction. Returns how many of
/// `replaced` are back as they were: a row that no longer fits stays
/// dropped ([`LinkRow::restore`]).
pub(super) fn unlink_and_restore(
    conn: &Connection,
    source: Source,
    link: LinkId,
    inflow: TransactionId,
    purchase: TransactionId,
    replaced: &[LinkRow],
) -> Result<usize, ApproveError> {
    // The refund's, those linked to the purchase, and those of the rows it
    // puts back.
    let mut fields = edit::link_fields(conn, inflow, Some(purchase))?;
    for row in replaced {
        if !fields.contains(&(row.inflow, Field::Links)) {
            fields.push((row.inflow, Field::Links));
        }
    }
    change_log::track(conn, source, &fields, || -> Result<(), ApproveError> {
        conn.execute("DELETE FROM transaction_link WHERE id = ?1", [link])?;
        for row in replaced {
            row.restore(conn)?;
        }
        Ok(link::prune_suggestions(conn, inflow, Some(purchase))?)
    })?;
    let mut back = 0;
    for row in replaced {
        if LinkRow::load(conn, row.id)?.as_ref() == Some(row) {
            back += 1;
        }
    }
    Ok(back)
}

/// Settles the pending `transfer_pair` suggestions naming `decision`'s two
/// rows (kept lower ID first, so the payload's pair is sorted to compare).
fn settle_transfer_pair(
    conn: &Connection,
    decision: &transfer::Decision,
) -> Result<Vec<SuggestionId>, ApproveError> {
    let pending: Vec<(SuggestionId, String)> = conn
        .prepare(
            "SELECT id, payload_json FROM suggestion \
             WHERE status = 'pending' AND kind = 'transfer_pair' ORDER BY id",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut settled = Vec::new();
    for (id, json) in pending {
        let Ok(Payload::TransferPair(pair)) =
            Payload::from_stored(SuggestionKind::TransferPair, &json)
        else {
            continue;
        };
        let mut rows = [pair.outflow, pair.inflow];
        rows.sort();
        if rows != decision.transactions {
            continue;
        }
        match decision.action {
            transfer::Action::Confirm => decide(
                conn,
                id,
                None,
                &json!({
                    "transfer_group_id": decision.group.get(),
                    "settled_by": "transactions",
                }),
            )?,
            transfer::Action::Reject | transfer::Action::Unpair => {
                conn.execute(
                    "UPDATE suggestion SET status = 'rejected', decision_reason = ?1, \
                     decided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
                     WHERE id = ?2 AND status = 'pending'",
                    params![DECIDED_IN_TRANSACTIONS, id],
                )?;
            }
        }
        settled.push(id);
    }
    Ok(settled)
}

/// What a link approved now would be: the payload's amount, or as much as
/// both sides can still take.
pub(super) fn link_amount(conn: &Connection, refund: &RefundLink) -> Result<Money, ApproveError> {
    let inflow_left = link::inflow_left_of(conn, refund.refund)?;
    let purchase_left = link::purchase_left_of(conn, refund.purchase)?;
    let amount = match refund.amount_minor {
        Some(amount) => amount,
        None => inflow_left.minor().min(purchase_left.minor()),
    };
    if amount <= 0 {
        return Err(ApproveError::NothingToLink {
            refund: refund.refund,
            purchase: refund.purchase,
        });
    }
    Ok(Money::new(amount, inflow_left.currency()))
}

fn new_link(refund: &RefundLink, amount: Money) -> NewLink {
    NewLink {
        kind: refund.kind,
        inflow: refund.refund,
        target: LinkTarget::Purchase(refund.purchase),
        amount,
    }
}

// Rejecting -----------------------------------------------------------------------

/// Rejects pending suggestion `id`, with the user's optional reason. Changes
/// nothing else.
pub fn reject(
    db: &mut Database,
    id: SuggestionId,
    reason: Option<&str>,
) -> Result<(), ApproveError> {
    reject_all(db, &[id], reason).map_err(|error| match error {
        ApproveError::InList { error, .. } => *error,
        other => other,
    })
}

/// Rejects every suggestion in `ids` with the same optional `reason`, in
/// one DB transaction: all of them or, on any error, none (the Inbox's
/// "Reject all"). The error is [`ApproveError::InList`], naming the
/// suggestion that failed, or [`ApproveError::Repeated`].
pub fn reject_all(
    db: &mut Database,
    ids: &[SuggestionId],
    reason: Option<&str>,
) -> Result<(), ApproveError> {
    let reason = reason.map(str::trim);
    if reason.is_some_and(|text| text.is_empty() || text.chars().count() > MAX_REASON_CHARS) {
        return Err(ApproveError::Reason);
    }
    let mut seen = BTreeSet::new();
    if let Some(&repeated) = ids.iter().find(|id| !seen.insert(**id)) {
        return Err(ApproveError::Repeated(repeated));
    }
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    for &id in ids {
        reject_in(&tx, id, reason).map_err(|error| ApproveError::InList {
            id,
            error: Box::new(error),
        })?;
    }
    tx.commit()?;
    tracing::debug!(rejected = ids.len(), "rejected suggestions");
    Ok(())
}

fn reject_in(
    conn: &Connection,
    id: SuggestionId,
    reason: Option<&str>,
) -> Result<(), ApproveError> {
    let suggestion = get_in(conn, id)?;
    if suggestion.status != SuggestionStatus::Pending {
        return Err(ApproveError::NotPending {
            id,
            status: suggestion.status,
        });
    }
    conn.execute(
        "UPDATE suggestion SET status = 'rejected', decision_reason = ?1, \
         decided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
        rusqlite::params![reason, id],
    )?;
    Ok(())
}

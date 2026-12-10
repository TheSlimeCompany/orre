//! A transaction's change log (SLI-174, `migrations/V25__transaction_log.sql`):
//! every change to a user-facing field of one transaction, with the field's
//! value before and after, when it was made and which program recorded it.
//!
//! - **What is logged.** The nine fields [`change::Field`] names, plus a
//!   manual row's own fields as one [`LogField::Details`] value
//!   ([`DetailsValue`]). Imported source fields never change, so never
//!   appear. Derived recomputes (a merchant alias renaming rows), transfer
//!   pairing, a deleted tag or rule, link suggestions coming and going and
//!   rows an import inserts are not edits and are not logged.
//! - **Where it is written.** In the same DB transaction as the change, so
//!   a failed log write fails the change: [`crate::change::Recorder::finish`]
//!   (every edit, recategorisation, approval, rule apply to history and
//!   duplicate merge, with the batch's ID), [`crate::change::undo`] (each
//!   field it restores, with no batch: tell an undo's entries by
//!   `at >= change_batch.undone_at`), and the edits that make no change
//!   batch (excluding and including again, a manual row's edit, a refund
//!   link approved, linked from a transfer pair or undone). Rules run at
//!   import time never finish their recorder, so they write nothing here.
//! - **Who recorded it** ([`Source`]) comes from the [`Database`] handle:
//!   the CLI opens its database as [`Source::Cli`], everything else is
//!   [`Source::App`]. It is a label, not a check. `orre mcp` writes no
//!   transaction field, so it has no source.
//! - **Reads** are [`history`] and [`revert_plan`]; neither writes.
//!   Values are decoded with the canonical JSON of [`change::Value`]. An
//!   entry with a stored value over [`MAX_VALUE_BYTES`], or past
//!   [`READ_BUDGET_BYTES`] of the transaction's log, is skipped, never
//!   loaded, and reported as [`Oversized`] (its ID, field and time); one
//!   that doesn't decode is [`Error::Corrupt`].
//! - **Rows are never updated** (a trigger refuses it) and go with their
//!   transaction. They are kept until then, in backups too. Export and the
//!   MCP server never read them.
//!
//! Values are user text (notes, names, share labels, descriptions):
//! nothing here logs them at any level, `Debug` shows lengths and IDs only,
//! and errors never quote them.

#[cfg(test)]
mod cap_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod writer_tests;

use std::collections::BTreeMap;
use std::fmt;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::change::{self, Field, Value};
use crate::db::Database;
use crate::id::{AccountId, ChangeBatchId, LogEntryId, TransactionId};
use crate::money::Currency;

/// The longest stored `old_value` or `new_value` a read loads, in bytes:
/// 1 MiB. The largest single value an edit can write is about 13 KB (a
/// manual row's details, every text at its cap); a split, the tags and the
/// links are lists with no count cap, so a legitimate one can be longer,
/// but not near this. The cap bounds what a read loads from a file Orre
/// didn't write (a crafted backup restored, say): such an entry is skipped
/// and reported as [`Oversized`], never decoded.
pub const MAX_VALUE_BYTES: usize = 1_048_576;

/// The most stored value bytes one read of a transaction's log loads: 64
/// MiB, counted oldest first over every entry's `old_value` and
/// `new_value`, loaded or not. An entry that takes the running total past
/// it, and every later one, is skipped and reported as [`Oversized`],
/// like one over [`MAX_VALUE_BYTES`]. A legitimate log is far under it
/// (thousands of edits of the largest value an edit writes); it bounds
/// what a read loads from a file Orre didn't write, where each entry is
/// under the per-value cap but there are very many of them.
pub const READ_BUDGET_BYTES: usize = 64 * 1_048_576;

/// Which program recorded a change (`transaction_log.source`): a label,
/// not a check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Source {
    /// The desktop app, and anything else that opens the database without
    /// saying.
    #[default]
    App,
    /// A headless `orre` command.
    Cli,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::App, Source::Cli];

    /// The key `transaction_log.source` stores.
    pub const fn as_str(self) -> &'static str {
        match self {
            Source::App => "app",
            Source::Cli => "cli",
        }
    }

    pub fn from_key(key: &str) -> Option<Source> {
        Self::ALL.into_iter().find(|source| source.as_str() == key)
    }
}

/// A logged field: one of the nine a change batch can change, or a manual
/// row's own details.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LogField {
    Tracked(Field),
    /// A manual row's account, date, time, amount, currency, merchant and
    /// description ([`DetailsValue`]).
    Details,
}

impl LogField {
    pub const ALL: [LogField; 10] = [
        LogField::Tracked(Field::Category),
        LogField::Tracked(Field::Merchant),
        LogField::Tracked(Field::UserNote),
        LogField::Tracked(Field::Tags),
        LogField::Tracked(Field::Exclusion),
        LogField::Tracked(Field::Split),
        LogField::Tracked(Field::Share),
        LogField::Tracked(Field::Reimbursable),
        LogField::Tracked(Field::Links),
        LogField::Details,
    ];

    /// The key `transaction_log.field` stores.
    pub const fn as_str(self) -> &'static str {
        match self {
            LogField::Tracked(field) => field.as_str(),
            LogField::Details => "details",
        }
    }

    pub fn from_key(key: &str) -> Option<LogField> {
        Self::ALL.into_iter().find(|field| field.as_str() == key)
    }
}

impl fmt::Display for LogField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A manual row's own fields, as `manual::update` stored them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetailsValue {
    pub account_id: AccountId,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `HH:MM:SS`, when the row has a time.
    pub time: Option<String>,
    pub amount_minor: i64,
    pub currency: Currency,
    pub merchant: Option<String>,
    pub description: String,
}

impl fmt::Debug for DetailsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // User text and money: IDs and lengths only.
        f.debug_struct("DetailsValue")
            .field("account_id", &self.account_id)
            .field("merchant_len", &self.merchant.as_ref().map(String::len))
            .field("description_len", &self.description.len())
            .finish_non_exhaustive()
    }
}

/// A logged field's value. A [`LogField::Tracked`] field holds a
/// [`Value`] of that field, [`LogField::Details`] a [`DetailsValue`].
#[derive(Clone, PartialEq, Eq)]
pub enum LogValue {
    Tracked(Value),
    Details(DetailsValue),
}

impl LogValue {
    /// The field the value is for.
    pub const fn field(&self) -> LogField {
        match self {
            LogValue::Tracked(value) => LogField::Tracked(value.field()),
            LogValue::Details(_) => LogField::Details,
        }
    }

    /// The canonical JSON the log stores ([`Value::to_json`] for a tracked
    /// field).
    pub fn to_json(&self) -> String {
        match self {
            LogValue::Tracked(value) => value.to_json(),
            LogValue::Details(details) => {
                serde_json::to_string(details).expect("details always encode")
            }
        }
    }

    /// Decodes `json` as a value of `field`.
    pub fn from_json(field: LogField, json: &str) -> Option<LogValue> {
        match field {
            LogField::Tracked(field) => Value::from_json(field, json).map(LogValue::Tracked),
            LogField::Details => serde_json::from_str(json).ok().map(LogValue::Details),
        }
    }
}

impl fmt::Debug for LogValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // User text: the field and the encoded length only.
        write!(
            f,
            "LogValue({}, len {})",
            self.field(),
            self.to_json().len()
        )
    }
}

/// A UTC time as the log stores it, `YYYY-MM-DDTHH:MM:SS.SSSZ`. Ordered
/// as the times are.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(String);

impl Timestamp {
    const FORMAT: &'static str = "%Y-%m-%dT%H:%M:%S%.3fZ";

    /// Checks `text` is a time in exactly the stored form.
    pub fn parse(text: &str) -> Option<Timestamp> {
        let time = chrono::NaiveDateTime::parse_from_str(text, Self::FORMAT).ok()?;
        (time.format(Self::FORMAT).to_string() == text).then(|| Timestamp(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One change to one field of one transaction.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: LogEntryId,
    pub transaction: TransactionId,
    /// The field `old` and `new` are values of.
    pub field: LogField,
    pub old: LogValue,
    pub new: LogValue,
    pub at: Timestamp,
    pub source: Source,
    /// The change batch that made it; `None` for a change made without
    /// one, and for undo's restores.
    pub batch: Option<ChangeBatchId>,
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The values are user text: `LogValue`'s own Debug redacts them.
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("transaction", &self.transaction)
            .field("field", &self.field)
            .field("old", &self.old)
            .field("new", &self.new)
            .field("at", &self.at)
            .field("source", &self.source)
            .field("batch", &self.batch)
            .finish()
    }
}

/// Why reading the log failed. Messages never contain a value.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no transaction {0}")]
    TransactionNotFound(TransactionId),

    #[error("there is no change log entry {0}")]
    EntryNotFound(LogEntryId),

    #[error("change log entry {entry} is not of transaction {transaction}")]
    EntryOfOtherTransaction {
        entry: LogEntryId,
        transaction: TransactionId,
    },

    #[error("transaction {0} has no change after that point")]
    NothingAfter(TransactionId),

    #[error("change log entry {entry} can't be read")]
    Corrupt { entry: LogEntryId },

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
}

// Writing ---------------------------------------------------------------------

/// A change to log: one field of one transaction, before and after. Both
/// values are of the same field.
pub(crate) struct LogChange {
    transaction: TransactionId,
    old: LogValue,
    new: LogValue,
}

impl LogChange {
    /// A change to a tracked field. Panics when `old` and `new` are values
    /// of different fields: core reads both from the same field.
    pub(crate) fn tracked(transaction: TransactionId, old: Value, new: Value) -> LogChange {
        assert_eq!(old.field(), new.field(), "a change is to one field");
        LogChange {
            transaction,
            old: LogValue::Tracked(old),
            new: LogValue::Tracked(new),
        }
    }

    /// A change to a manual row's details.
    pub(crate) fn details(
        transaction: TransactionId,
        old: DetailsValue,
        new: DetailsValue,
    ) -> LogChange {
        LogChange {
            transaction,
            old: LogValue::Details(old),
            new: LogValue::Details(new),
        }
    }
}

/// Appends `changes` to the log, inside the caller's DB transaction, as
/// recorded by `source` under `batch`. A change whose value didn't change
/// is skipped. A failed insert is the caller's error: its whole change
/// rolls back with it.
pub(crate) fn append(
    conn: &Connection,
    source: Source,
    batch: Option<ChangeBatchId>,
    changes: impl IntoIterator<Item = LogChange>,
) -> rusqlite::Result<()> {
    for change in changes {
        insert(
            conn,
            source,
            batch,
            change.transaction,
            change.new.field(),
            &change.old.to_json(),
            &change.new.to_json(),
        )?;
    }
    Ok(())
}

/// Inserts one entry, already encoded. Skips one whose value didn't change
/// (the table refuses it). Private: every write goes through [`append`],
/// so the field logged is always the one its values belong to.
fn insert(
    conn: &Connection,
    source: Source,
    batch: Option<ChangeBatchId>,
    transaction: TransactionId,
    field: LogField,
    old: &str,
    new: &str,
) -> rusqlite::Result<()> {
    if old == new {
        return Ok(());
    }
    let mut statement = conn.prepare_cached(
        "INSERT INTO transaction_log (transaction_id, field, old_value, new_value, source, \
         batch_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    statement.execute(params![
        transaction,
        field.as_str(),
        old,
        new,
        source.as_str(),
        batch
    ])?;
    Ok(())
}

/// Logs what `change` does to `fields` (each a transaction and a tracked
/// field), for a change core makes without a change batch: reads them,
/// runs `change`, reads them again and appends each that changed, with no
/// batch. Inside the caller's DB transaction.
pub(crate) fn track<T, E>(
    conn: &Connection,
    source: Source,
    fields: &[(TransactionId, Field)],
    change: impl FnOnce() -> Result<T, E>,
) -> Result<T, E>
where
    E: From<rusqlite::Error>,
{
    let mut before = Vec::with_capacity(fields.len());
    for &(transaction, field) in fields {
        before.push(change::read_field(conn, transaction, field)?);
    }
    let result = change()?;
    let mut changes = Vec::new();
    for (&(transaction, field), old) in fields.iter().zip(before) {
        let new = change::read_field(conn, transaction, field)?;
        if new != old {
            changes.push(LogChange::tracked(transaction, old, new));
        }
    }
    append(conn, source, None, changes)?;
    Ok(result)
}

// Reading ---------------------------------------------------------------------

/// A transaction's log as [`history`] reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    /// The entries, oldest first (by ID), without the oversized ones.
    pub entries: Vec<Entry>,
    /// The entries skipped because a stored value is over
    /// [`MAX_VALUE_BYTES`], oldest first.
    pub oversized: Vec<Oversized>,
}

/// An entry with a stored value over [`MAX_VALUE_BYTES`]: skipped, its
/// values never loaded. Carries no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oversized {
    pub id: LogEntryId,
    pub field: LogField,
    pub at: Timestamp,
}

/// `transaction`'s log, oldest first (by ID). [`Error::TransactionNotFound`]
/// for a transaction that isn't there; one with no entries gives an empty
/// history. An entry with a value over [`MAX_VALUE_BYTES`] is in
/// [`History::oversized`], not [`History::entries`]; one that is otherwise
/// unreadable is [`Error::Corrupt`].
pub fn history(db: &Database, transaction: TransactionId) -> Result<History, Error> {
    let tx = Transaction::new_unchecked(db.conn(), TransactionBehavior::Deferred)?;
    let history = history_in(&tx, transaction, READ_BUDGET_BYTES)?;
    drop(tx);
    Ok(history)
}

/// [`history`] inside the caller's DB transaction, loading at most
/// `budget` value bytes ([`READ_BUDGET_BYTES`] outside tests).
fn history_in(
    conn: &Connection,
    transaction: TransactionId,
    budget: usize,
) -> Result<History, Error> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM \"transaction\" WHERE id = ?1)",
        [transaction],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(Error::TransactionNotFound(transaction));
    }
    // A value over the cap, or any value of an entry past the budget, is
    // read as NULL (the columns are NOT NULL), so it is never loaded, let
    // alone decoded: the entry is oversized. `octet_length` reads a value's
    // size without loading it (SQLite 3.43+). The running total is summed
    // in `spent`, over sizes only: a window over the outer query would
    // copy every row's values into its buffer, loading them all.
    let mut statement = conn.prepare_cached(
        "WITH spent AS (\
         SELECT id, sum(octet_length(old_value) + octet_length(new_value)) \
         OVER (ORDER BY id) AS total \
         FROM transaction_log WHERE transaction_id = ?1) \
         SELECT log.id, log.field, \
         CASE WHEN octet_length(log.old_value) > ?2 OR spent.total > ?3 \
         THEN NULL ELSE log.old_value END, \
         CASE WHEN octet_length(log.new_value) > ?2 OR spent.total > ?3 \
         THEN NULL ELSE log.new_value END, \
         log.at, log.source, log.batch_id \
         FROM transaction_log AS log JOIN spent ON spent.id = log.id \
         ORDER BY log.id",
    )?;
    let to_sql = |bytes: usize| i64::try_from(bytes).unwrap_or(i64::MAX);
    let rows = statement
        .query_map(
            params![transaction, to_sql(MAX_VALUE_BYTES), to_sql(budget)],
            |row| {
                Ok((
                    row.get::<_, LogEntryId>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<ChangeBatchId>>(6)?,
                ))
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    let mut history = History {
        entries: Vec::new(),
        oversized: Vec::new(),
    };
    for (id, field, old, new, at, source, batch) in rows {
        let corrupt = || Error::Corrupt { entry: id };
        let field = LogField::from_key(&field).ok_or_else(corrupt)?;
        let at = Timestamp::parse(&at).ok_or_else(corrupt)?;
        let (Some(old), Some(new)) = (old, new) else {
            history.oversized.push(Oversized { id, field, at });
            continue;
        };
        let decode = |json: &str| LogValue::from_json(field, json).ok_or_else(corrupt);
        history.entries.push(Entry {
            id,
            transaction,
            field,
            old: decode(&old)?,
            new: decode(&new)?,
            at,
            source: Source::from_key(&source).ok_or_else(corrupt)?,
            batch,
        });
    }
    Ok(history)
}

/// Where to put a transaction back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Point {
    /// Undo this entry and every one after it.
    Before(LogEntryId),
    /// As it was at this time: undo the entries made after it.
    At(Timestamp),
}

/// What putting a transaction back to a [`Point`] would do, field by
/// field ([`revert_plan`]). A field is in one list or the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevertPlan {
    pub transaction: TransactionId,
    /// The first entry that goes back: every entry from it on is after the
    /// point.
    pub cutoff: LogEntryId,
    /// One per field changed after the point that can go back.
    pub goes_back: Vec<GoesBack>,
    /// One per other field the log has an entry for, oversized ones
    /// included.
    pub stays: Vec<Stays>,
}

/// A field that goes back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoesBack {
    pub field: LogField,
    /// What it holds now.
    pub from: LogValue,
    /// What it held at the point: the old value of its first entry after
    /// it.
    pub to: LogValue,
    /// When its latest entry was made.
    pub changed_at: Timestamp,
    /// The entries it reverts, oldest first.
    pub entries: Vec<LogEntryId>,
}

/// A field that stays as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stays {
    pub field: LogField,
    /// When its latest entry was made, before the point or after.
    pub last_changed: Timestamp,
    pub why: StayReason,
}

/// Why a field stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StayReason {
    /// It has no entry after the point: nothing to undo.
    UnchangedSince,
    /// It changed after the point, but no longer holds its latest logged
    /// value: something outside the log changed it since. Left alone, as
    /// [`change::undo`] leaves a field changed since.
    ChangedOutsideLog,
    /// A manual row's details: logged, but core can't write them back yet.
    NotRevertible,
    /// An entry after the point is [`Oversized`]: what it changed can't be
    /// read, so the field is left as it is rather than guessed.
    Oversized,
}

/// What putting `transaction` back to `point` would do, field by field.
/// Reads only.
///
/// The point becomes a cutoff entry: [`Point::Before`] is that entry,
/// [`Point::At`] the first entry made after the time, so the plan depends
/// only on the entries' order. A field with entries from the cutoff on
/// goes back to the old value of the first of them while it still holds
/// the new value of the last ([`StayReason::ChangedOutsideLog`] otherwise;
/// a category compares only the category and who set it, and a derived
/// merchant only that it is derived, as undo does). A field with an
/// [`Oversized`] entry from the cutoff on stays ([`StayReason::Oversized`]).
/// [`Error::NothingAfter`] when no entry is after the point.
pub fn revert_plan(
    db: &Database,
    transaction: TransactionId,
    point: Point,
) -> Result<RevertPlan, Error> {
    let tx = Transaction::new_unchecked(db.conn(), TransactionBehavior::Deferred)?;
    let plan = plan_in(&tx, transaction, point)?;
    drop(tx);
    Ok(plan)
}

fn plan_in(
    conn: &Connection,
    transaction: TransactionId,
    point: Point,
) -> Result<RevertPlan, Error> {
    let History { entries, oversized } = history_in(conn, transaction, READ_BUDGET_BYTES)?;
    let cutoff = match point {
        Point::Before(entry) => {
            let owner: TransactionId = conn
                .query_row(
                    "SELECT transaction_id FROM transaction_log WHERE id = ?1",
                    [entry],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(Error::EntryNotFound(entry))?;
            if owner != transaction {
                return Err(Error::EntryOfOtherTransaction { entry, transaction });
            }
            entry
        }
        // The first entry after the time, oversized ones included.
        Point::At(time) => entries
            .iter()
            .map(|entry| (entry.id, &entry.at))
            .chain(oversized.iter().map(|entry| (entry.id, &entry.at)))
            .filter(|(_, at)| **at > time)
            .map(|(id, _)| id)
            .min()
            .ok_or(Error::NothingAfter(transaction))?,
    };

    let mut by_field: BTreeMap<LogField, (Vec<&Entry>, Vec<&Oversized>)> = BTreeMap::new();
    for entry in &entries {
        by_field.entry(entry.field).or_default().0.push(entry);
    }
    for entry in &oversized {
        by_field.entry(entry.field).or_default().1.push(entry);
    }
    let mut goes_back = Vec::new();
    let mut stays = Vec::new();
    for (field, (entries, oversized)) in by_field {
        // The time of the field's latest entry at or after `from`.
        let latest_from = |from: LogEntryId| {
            let decoded = entries.iter().map(|entry| (entry.id, &entry.at));
            let skipped = oversized.iter().map(|entry| (entry.id, &entry.at));
            decoded
                .chain(skipped)
                .filter(|(id, _)| *id >= from)
                .max_by_key(|(id, _)| *id)
                .map(|(_, at)| at.clone())
        };
        if oversized.iter().any(|entry| entry.id >= cutoff) {
            stays.push(Stays {
                field,
                last_changed: latest_from(cutoff).expect("an oversized entry is after"),
                why: StayReason::Oversized,
            });
            continue;
        }
        let after: Vec<&Entry> = entries
            .iter()
            .copied()
            .filter(|entry| entry.id >= cutoff)
            .collect();
        let (Some(first), Some(last)) = (after.first(), after.last()) else {
            stays.push(Stays {
                field,
                last_changed: latest_from(LogEntryId::new(0)).expect("a field listed has one"),
                why: StayReason::UnchangedSince,
            });
            continue;
        };
        let stay = |why| Stays {
            field,
            last_changed: last.at.clone(),
            why,
        };
        let LogField::Tracked(tracked) = field else {
            stays.push(stay(StayReason::NotRevertible));
            continue;
        };
        let now = change::read_field(conn, transaction, tracked)?;
        let holds = match &last.new {
            LogValue::Tracked(recorded) => now.still_holds(recorded),
            LogValue::Details(_) => false,
        };
        if !holds {
            stays.push(stay(StayReason::ChangedOutsideLog));
            continue;
        }
        goes_back.push(GoesBack {
            field,
            from: LogValue::Tracked(now),
            to: first.old.clone(),
            changed_at: last.at.clone(),
            entries: after.iter().map(|entry| entry.id).collect(),
        });
    }
    Ok(RevertPlan {
        transaction,
        cutoff,
        goes_back,
        stays,
    })
}

//! Manual transactions (M1.22): rows the user enters themselves, such as
//! cash spending, or a payment the bank's export doesn't have yet.
//!
//! A manual row has `origin = 'manual'`, no import batch, no source ID and
//! no fingerprint, so it is never deduplicated against an import. It is the
//! user's own data: every field can be edited and the row can be deleted
//! (`docs/ARCHITECTURE.md` → Decisions, "Manual entries and corrections").
//! Imported and mirrored rows are refused here: their source fields stay
//! read-only, and a wrong one is fixed by undoing its batch or excluding it
//! ([`crate::exclusion`]).
//!
//! Decisions:
//!
//! - **Accounts**: any account that holds transactions (current, savings,
//!   credit card, pot, cash). `asset` and `liability` accounts hold
//!   valuations only ([`Error::HoldsValuations`]). The amount is in the
//!   account's currency.
//! - **Locked periods**: a lock guards balances only
//!   ([`crate::reconciliation`]; decided by the user, 2026-11-19). Creating
//!   or deleting a row dated on or before its account's
//!   `reconciled_through`, or changing such a row's account, date, amount or
//!   currency, is refused ([`Error::Locked`]); for an edit both the old and
//!   the new date (on the old and the new account) count. The time within
//!   the day, the merchant, the description and the category move no
//!   balance, so they can be edited on a locked row.
//! - **Closed accounts**: a row can't be dated after its account's
//!   `closed_on` ([`Error::AfterClosing`]); one on or before the closing
//!   date (the last cash spend before closing a wallet) is fine. Deleting is
//!   always allowed outside a locked period.
//! - **Edits** replace every field [`ManualTransaction`] holds. The other
//!   user-facing fields (note, share, reimbursable, exclusion) are left as
//!   they are. A category that doesn't change keeps its source; a new one is
//!   the user's (`category_source = 'user'`).
//! - **Entry edits** (`update_in`, SLI-204) change only the Date, Amount
//!   and Account ([`EntryEdit`]), inside the caller's DB transaction, with
//!   every check [`update`] makes. The merchant, description, time and
//!   category always come from the stored row, so a stale draft can't write
//!   them back. One that leaves all three as stored writes nothing.
//! - **Transfer pairs** ([`crate::transfer`]): an edit that changes the
//!   account, amount or currency of a row in a suggested or confirmed pair
//!   is refused ([`Error::Transfer`]), so a pair the user sees is never
//!   undone behind their back: they unpair it, or mark it as not a
//!   transfer, first (an undoable decision, M3.8). A `rejected` group the
//!   row was kept in (so detection wouldn't suggest it again) is no longer
//!   about these amounts: it is dissolved, like [`crate::import::undo`]
//!   does, and [`Updated`] says so.
//! - **Deleting** a row dissolves its transfer group the same way, and
//!   removes its split lines, tag links and links ([`crate::link`]).
//! - **Linked rows** ([`crate::link`]): an edit that changes the amount or
//!   currency of a row on either side of a confirmed link is refused
//!   ([`Error::Linked`]); suggested links for the old amount are dropped.
//! - **Split rows** ([`crate::split`]): an edit that changes the amount or
//!   currency of a split row, or gives it a category, is refused
//!   ([`Error::Split`]); the split is removed or replaced first. Moving one
//!   to another account in the same currency, or changing its date or text,
//!   is fine.
//!
//! - **Text**: the description is at most [`MAX_DESCRIPTION_LEN`]
//!   characters, as given ([`Error::TooLong`]); a merchant that isn't
//!   blank is a valid [`merchant::DisplayName`] ([`Error::MerchantName`]).
//! - **The change log** ([`crate::change_log`]): an edit that changes the
//!   row's own fields is one `details` entry, and one that changes its
//!   category a `category` entry beside it.
//!
//! The display merchant (`merchant_display`) is derived like an imported
//! row's ([`crate::merchant`]): the merchant (or the description) cleaned,
//! then the merchant aliases. It is set on create and on every edit, unless
//! the user named the merchant themselves. Nothing here logs transaction
//! text, and error messages never quote it.

use chrono::{NaiveDate, NaiveTime};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::account::{self, Account, date_key};
use crate::category::CategoryKey;
use crate::change::{self, Field};
use crate::change_log::{self, DetailsValue, LogChange, Source};
use crate::db::Database;
use crate::id::{AccountId, TransactionId, TransferGroupId};
use crate::link;
use crate::merchant;
use crate::money::{Currency, Money};
use crate::note::UserNote;
use crate::removal::{self, Scope};
use crate::split;
use crate::statement::normalize_description;
use crate::transfer::TransferStatus;

/// The longest description of a manual row, in characters (Unicode scalar
/// values), as given: the same limit as a user note
/// ([`crate::note::MAX_USER_NOTE_LEN`]).
pub const MAX_DESCRIPTION_LEN: usize = crate::note::MAX_USER_NOTE_LEN;

/// A manual transaction to create, or what to store in place of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualTransaction {
    pub account: AccountId,
    pub date: NaiveDate,
    /// Whole seconds are stored; anything finer is dropped.
    pub time: Option<NaiveTime>,
    /// Negative for money out. In the account's currency.
    pub amount: Money,
    /// Who was paid or paid in, as the user writes it.
    pub merchant: Option<String>,
    /// Required: some text that isn't only whitespace.
    pub description: String,
    pub category: Option<CategoryKey>,
}

impl ManualTransaction {
    /// A transaction with no time, merchant or category.
    pub fn new(
        account: AccountId,
        date: NaiveDate,
        amount: Money,
        description: impl Into<String>,
    ) -> Self {
        ManualTransaction {
            account,
            date,
            time: None,
            amount,
            merchant: None,
            description: description.into(),
            category: None,
        }
    }
}

/// Where a transaction came from (`transaction.origin`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    Imported,
    /// The pot side of a sub-account transfer, created by an import.
    Mirrored,
    Manual,
}

impl Origin {
    pub const ALL: [Origin; 3] = [Origin::Imported, Origin::Mirrored, Origin::Manual];

    pub const fn as_str(self) -> &'static str {
        match self {
            Origin::Imported => "imported",
            Origin::Mirrored => "mirrored",
            Origin::Manual => "manual",
        }
    }

    pub fn from_key(key: &str) -> Option<Origin> {
        Self::ALL.into_iter().find(|origin| origin.as_str() == key)
    }
}

/// A change to a manual row's Entry fields, the ones that move money:
/// what `update_in` lays over the stored row. `None` keeps a field as
/// stored. It holds no text; its `Debug` shows the date, amount and account
/// ID, and a [`DetailsEdit`](crate::edit::DetailsEdit)'s shows only which
/// of them it sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryEdit {
    pub date: Option<NaiveDate>,
    /// In the account's currency (the new account's, when `account` is set).
    pub amount: Option<Money>,
    pub account: Option<AccountId>,
}

impl EntryEdit {
    /// `stored` with this edit's fields in place of its own.
    fn overlay(&self, stored: &ManualTransaction) -> ManualTransaction {
        ManualTransaction {
            account: self.account.unwrap_or(stored.account),
            date: self.date.unwrap_or(stored.date),
            amount: self.amount.unwrap_or(stored.amount),
            ..stored.clone()
        }
    }
}

/// What [`update`] changed besides the row itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Updated {
    /// The rejected transfer group the row was in, dissolved because its
    /// account or amount changed. Its other rows are ordinary transactions
    /// again. (A suggested or confirmed pair refuses the edit instead.)
    pub dissolved_transfer: Option<TransferGroupId>,
}

/// What [`delete`] removed besides the row itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deleted {
    /// The transfer pair the row was in, dissolved. Its other rows are
    /// ordinary transactions again.
    pub dissolved_transfer: Option<TransferGroupId>,
}

/// Why a manual transaction couldn't be stored, changed or deleted.
/// Messages never contain transaction text.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("there is no account {0}")]
    AccountNotFound(AccountId),

    #[error("{0} accounts hold valuations, not transactions; record a valuation instead")]
    HoldsValuations(&'static str),

    #[error("the amount is in {amount}, but the account is in {account}")]
    CurrencyMismatch { account: Currency, amount: Currency },

    #[error("a transaction needs a description")]
    BlankDescription,

    /// The description is longer than [`MAX_DESCRIPTION_LEN`].
    #[error("a transaction's {what} is at most {max} characters")]
    TooLong { what: &'static str, max: usize },

    /// The merchant isn't blank and [`merchant::DisplayName::new`] refuses
    /// it: too long, or a control character.
    #[error(transparent)]
    MerchantName(merchant::DisplayNameError),

    #[error("there is no category {0}")]
    UnknownCategory(CategoryKey),

    #[error("there is no transaction {0}")]
    TransactionNotFound(TransactionId),

    #[error(
        "transaction {id} is {origin}, not manual: its source fields are read-only; \
         undo its import or exclude it instead",
        origin = .origin.as_str()
    )]
    NotManual { id: TransactionId, origin: Origin },

    #[error("{date} is on or before {through}, which is locked; unlock the account first")]
    Locked { date: NaiveDate, through: NaiveDate },

    #[error("the account was closed on {closed_on}, so it takes no transactions dated after it")]
    AfterClosing { closed_on: NaiveDate },

    #[error(
        "the transaction has a share of its amount set, and the new amount doesn't contain it; \
         change the share first"
    )]
    ShareOutsideAmount,

    /// The row is split: its amount and currency stay as they are and it
    /// has no category of its own until the split is removed.
    #[error(
        "transaction {0} is split: remove or replace the split before changing its amount \
         or giving it a category"
    )]
    Split(TransactionId),

    /// The row is on a side of a confirmed refund, reimbursement or
    /// settlement, whose amount is capped by this row's.
    #[error("transaction {0} is linked: unlink it before changing its amount or currency")]
    Linked(TransactionId),

    /// The row is in a suggested or confirmed transfer pair, which a new
    /// account or amount would no longer be.
    #[error(
        "transaction {0} is in a transfer pair: unpair it, or mark it as not a transfer, before \
         changing its amount or account"
    )]
    Transfer(TransactionId),

    #[error("merchant names: {0}")]
    Merchant(#[from] merchant::Error),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
}

/// Stores a manual transaction and returns its ID.
pub fn create(db: &mut Database, entry: &ManualTransaction) -> Result<TransactionId, Error> {
    let tx = db.conn_mut().transaction()?;
    let id = create_in(&tx, entry)?;
    tx.commit()?;
    Ok(id)
}

/// [`create`] with the user's own note, in one DB transaction, so a
/// failure stores neither (the New-transaction dialog, M3.10).
pub fn create_with_note(
    db: &mut Database,
    entry: &ManualTransaction,
    note: Option<&UserNote>,
) -> Result<TransactionId, Error> {
    let tx = db.conn_mut().transaction()?;
    let id = create_in(&tx, entry)?;
    if let Some(note) = note {
        tx.execute(
            "UPDATE \"transaction\" SET user_note = ?1 WHERE id = ?2",
            params![note.as_str(), id],
        )?;
    }
    tx.commit()?;
    Ok(id)
}

/// [`create`]'s checks and insert, inside the caller's DB transaction: a
/// cash count writes its difference row with its balance
/// ([`crate::account::count`]).
pub(crate) fn create_in(
    tx: &Transaction<'_>,
    entry: &ManualTransaction,
) -> Result<TransactionId, Error> {
    let account = check_entry(tx, entry)?;
    check_open(&account, entry.date)?;
    check_lock(&account, entry.date)?;
    let category = category_id(tx, entry.category.as_ref())?;
    tx.execute(
        "INSERT INTO \"transaction\" (account_id, date, time, amount_minor, currency, merchant, \
         description_raw, description_normalized, origin, category_id, category_source) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'manual', ?9, ?10)",
        params![
            entry.account,
            date_key(entry.date),
            entry.time.map(time_key),
            entry.amount.minor(),
            entry.amount.currency(),
            entry.merchant,
            entry.description,
            normalize_description(&entry.description),
            category,
            category.map(|_| "user"),
        ],
    )?;
    let id = TransactionId::new(tx.last_insert_rowid());
    merchant::apply_to_transaction(tx, id)?;
    let account_id = entry.account;
    tracing::info!(transaction = %id, account = %account_id, "added a manual transaction");
    Ok(id)
}

/// The manual transaction with this ID, as [`update`] takes it.
pub fn get(db: &Database, id: TransactionId) -> Result<ManualTransaction, Error> {
    let stored = load(db.conn(), id)?;
    stored.manual(id)?;
    stored.entry(db.conn())
}

/// Replaces manual transaction `id`'s fields with `entry`'s. See the module
/// docs for what else changes.
pub fn update(
    db: &mut Database,
    id: TransactionId,
    entry: &ManualTransaction,
) -> Result<Updated, Error> {
    let source = db.source();
    let tx = db.conn_mut().transaction()?;
    let stored = load(&tx, id)?;
    stored.manual(id)?;
    let updated = replace(&tx, source, id, &stored, entry)?;
    tx.commit()?;
    let account_id = entry.account;
    tracing::info!(transaction = %id, account = %account_id, "edited a manual transaction");
    Ok(updated)
}

/// Lays `edit` over manual transaction `id` as stored, inside the caller's
/// DB transaction, with [`update`]'s checks, and logs the change as
/// recorded by `source` (under no batch, as [`update`] does). Only the
/// Date, Amount and Account can change: the other fields are the stored
/// row's. `None`, writing nothing, when `edit` leaves the three as stored.
/// A row that isn't manual is [`Error::NotManual`], before anything is
/// written. On an error the caller rolls its transaction back.
///
/// The caller must have opened that DB transaction: link suggestions are
/// deleted and a rejected transfer group dissolved before the row's
/// `UPDATE`, so a later refusal or failed write must roll them back. It
/// logs nothing at `info`: the caller does, once it commits.
pub(crate) fn update_in(
    conn: &Connection,
    source: Source,
    id: TransactionId,
    edit: &EntryEdit,
) -> Result<Option<Updated>, Error> {
    let stored = load(conn, id)?;
    stored.manual(id)?;
    let current = stored.entry(conn)?;
    let entry = edit.overlay(&current);
    if entry == current {
        return Ok(None);
    }
    Ok(Some(replace(conn, source, id, &stored, &entry)?))
}

/// [`update`]'s checks and writes, for `stored`, the manual row `id` as
/// loaded, inside the caller's DB transaction.
fn replace(
    tx: &Connection,
    source: Source,
    id: TransactionId,
    stored: &Stored,
    entry: &ManualTransaction,
) -> Result<Updated, Error> {
    let account = check_entry(tx, entry)?;

    let moves_money = entry.account != stored.account
        || entry.amount.minor() != stored.amount_minor
        || entry.amount.currency() != stored.currency;
    // What a lock guards (module docs): the account's balance on each day.
    let moves_balance = moves_money || entry.date != stored.date;
    if moves_balance {
        let old_account = if stored.account == account.id {
            account.clone()
        } else {
            account::find(tx, stored.account)?.ok_or(Error::AccountNotFound(stored.account))?
        };
        check_lock(&old_account, stored.date)?;
        check_lock(&account, entry.date)?;
    }
    if entry.date != stored.date || entry.account != stored.account {
        check_open(&account, entry.date)?;
    }

    if let Some(share) = stored.my_share_minor {
        let amount = entry.amount.minor();
        let inside = if amount >= 0 {
            (0..=amount).contains(&share)
        } else {
            (amount..=0).contains(&share)
        };
        if !inside {
            return Err(Error::ShareOutsideAmount);
        }
    }

    let new_category = category_id(tx, entry.category.as_ref())?;
    let category_changed = new_category != stored.category_id;
    // The schema refuses these too (`transaction_split_parent`); this says
    // why in words.
    let changes_amount =
        entry.amount.minor() != stored.amount_minor || entry.amount.currency() != stored.currency;
    if (changes_amount || new_category.is_some()) && split::is_split(tx, id)? {
        return Err(Error::Split(id));
    }
    // The schema refuses this too (`transaction_link_amount`). A suggestion
    // made for the old amount goes.
    if changes_amount {
        if link::is_linked(tx, id)? {
            return Err(Error::Linked(id));
        }
        link::clear_suggestions(tx, id)?;
    }
    let dissolved_transfer = match stored.transfer_group {
        Some(group) if moves_money => {
            if matches!(
                transfer_status(tx, group)?,
                Some(TransferStatus::Suggested | TransferStatus::Confirmed)
            ) {
                return Err(Error::Transfer(id));
            }
            removal::dissolve_transfer_group(tx, group)?;
            Some(group)
        }
        _ => None,
    };

    let old_details = stored.details();
    let category_before = change::read_field(tx, id, Field::Category)?;
    tx.execute(
        "UPDATE \"transaction\" SET account_id = ?1, date = ?2, time = ?3, amount_minor = ?4, \
         currency = ?5, merchant = ?6, description_raw = ?7, description_normalized = ?8 \
         WHERE id = ?9",
        params![
            entry.account,
            date_key(entry.date),
            entry.time.map(time_key),
            entry.amount.minor(),
            entry.amount.currency(),
            entry.merchant,
            entry.description,
            normalize_description(&entry.description),
            id,
        ],
    )?;
    if category_changed {
        tx.execute(
            "UPDATE \"transaction\" SET category_id = ?1, category_source = ?2, rule_id = NULL \
             WHERE id = ?3",
            params![new_category, new_category.map(|_| "user"), id],
        )?;
    }
    merchant::apply_to_transaction(tx, id)?;
    // The change log: the row's own fields as now stored, then its
    // category when that changed.
    let new_details = load(tx, id)?.details();
    let category_after = change::read_field(tx, id, Field::Category)?;
    change_log::append(
        tx,
        source,
        None,
        [
            LogChange::details(id, old_details, new_details),
            LogChange::tracked(id, category_before, category_after),
        ],
    )?;
    Ok(Updated { dissolved_transfer })
}

/// Deletes manual transaction `id`, with what refers to it: its transfer
/// pair is dissolved.
pub fn delete(db: &mut Database, id: TransactionId) -> Result<Deleted, Error> {
    let tx = db.conn_mut().transaction()?;
    let stored = load(&tx, id)?;
    stored.manual(id)?;
    let account =
        account::find(&tx, stored.account)?.ok_or(Error::AccountNotFound(stored.account))?;
    check_lock(&account, stored.date)?;

    let removed = removal::remove(&tx, Scope::Row(id))?;
    tx.commit()?;
    tracing::info!(transaction = %id, account = %stored.account, "deleted a manual transaction");
    Ok(Deleted {
        dissolved_transfer: removed.dissolved_groups.first().copied(),
    })
}

/// Transfer group `group`'s status; `None` for one the database doesn't
/// know (it holds nothing to keep).
fn transfer_status(
    conn: &Connection,
    group: TransferGroupId,
) -> Result<Option<TransferStatus>, Error> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM transfer_group WHERE id = ?1",
            [group],
            |row| row.get(0),
        )
        .optional()?;
    Ok(status.as_deref().and_then(TransferStatus::from_key))
}

/// Checks `entry` against its account and returns the account.
fn check_entry(conn: &Connection, entry: &ManualTransaction) -> Result<Account, Error> {
    let account =
        account::find(conn, entry.account)?.ok_or(Error::AccountNotFound(entry.account))?;
    if !account.kind.holds_transactions() {
        return Err(Error::HoldsValuations(account.kind.as_str()));
    }
    if entry.amount.currency() != account.currency {
        return Err(Error::CurrencyMismatch {
            account: account.currency,
            amount: entry.amount.currency(),
        });
    }
    if entry.description.trim().is_empty() {
        return Err(Error::BlankDescription);
    }
    if entry.description.chars().count() > MAX_DESCRIPTION_LEN {
        return Err(Error::TooLong {
            what: "description",
            max: MAX_DESCRIPTION_LEN,
        });
    }
    // A blank merchant stays allowed (the description names the row).
    if let Some(Err(error)) = entry.merchant.as_deref().map(merchant::DisplayName::new)
        && error != merchant::DisplayNameError::Blank
    {
        return Err(Error::MerchantName(error));
    }
    Ok(account)
}

/// Refuses `date` when it's after `account` was closed.
fn check_open(account: &Account, date: NaiveDate) -> Result<(), Error> {
    match account.closed_on {
        Some(closed_on) if date > closed_on => Err(Error::AfterClosing { closed_on }),
        _ => Ok(()),
    }
}

/// Refuses `date` when it's in `account`'s locked period.
fn check_lock(account: &Account, date: NaiveDate) -> Result<(), Error> {
    match account.reconciled_through {
        Some(through) if date <= through => Err(Error::Locked { date, through }),
        _ => Ok(()),
    }
}

fn category_id(conn: &Connection, key: Option<&CategoryKey>) -> Result<Option<i64>, Error> {
    let Some(key) = key else {
        return Ok(None);
    };
    conn.query_row(
        "SELECT id FROM category WHERE key = ?1",
        [key.as_str()],
        |row| row.get(0),
    )
    .optional()?
    .map(Some)
    .ok_or_else(|| Error::UnknownCategory(key.clone()))
}

/// The `HH:MM:SS` form `transaction.time` holds.
fn time_key(time: NaiveTime) -> String {
    time.format("%H:%M:%S").to_string()
}

/// What this module reads of a stored transaction.
struct Stored {
    origin: Origin,
    account: AccountId,
    date: NaiveDate,
    time: Option<NaiveTime>,
    amount_minor: i64,
    currency: Currency,
    merchant: Option<String>,
    description: String,
    category_id: Option<i64>,
    transfer_group: Option<TransferGroupId>,
    my_share_minor: Option<i64>,
}

impl Stored {
    /// The row's own fields, as the change log holds them.
    fn details(&self) -> DetailsValue {
        DetailsValue {
            account_id: self.account,
            date: date_key(self.date),
            time: self.time.map(time_key),
            amount_minor: self.amount_minor,
            currency: self.currency,
            merchant: self.merchant.clone(),
            description: self.description.clone(),
        }
    }

    /// The row as [`get`] gives it.
    fn entry(&self, conn: &Connection) -> Result<ManualTransaction, Error> {
        let category = self
            .category_id
            .map(|category| {
                conn.query_row(
                    "SELECT key FROM category WHERE id = ?1",
                    [category],
                    |row| {
                        let key: String = row.get("key")?;
                        CategoryKey::new(&key).map_err(|_| account::invalid(row, "key"))
                    },
                )
            })
            .transpose()?;
        Ok(ManualTransaction {
            account: self.account,
            date: self.date,
            time: self.time,
            amount: Money::new(self.amount_minor, self.currency),
            merchant: self.merchant.clone(),
            description: self.description.clone(),
            category,
        })
    }

    /// Refuses a row that isn't manual.
    fn manual(&self, id: TransactionId) -> Result<(), Error> {
        match self.origin {
            Origin::Manual => Ok(()),
            origin => Err(Error::NotManual { id, origin }),
        }
    }
}

fn load(conn: &Connection, id: TransactionId) -> Result<Stored, Error> {
    conn.query_row(
        "SELECT origin, account_id, date, time, amount_minor, currency, merchant, \
         description_raw, category_id, transfer_group_id, my_share_minor \
         FROM \"transaction\" WHERE id = ?1",
        [id],
        |row| {
            let origin: String = row.get("origin")?;
            let time: Option<String> = row.get("time")?;
            Ok(Stored {
                origin: Origin::from_key(&origin).ok_or_else(|| account::invalid(row, "origin"))?,
                account: row.get("account_id")?,
                date: account::date(row, "date")?,
                time: time
                    .map(|time| {
                        NaiveTime::parse_from_str(&time, "%H:%M:%S")
                            .map_err(|_| account::invalid(row, "time"))
                    })
                    .transpose()?,
                amount_minor: row.get("amount_minor")?,
                currency: row.get("currency")?,
                merchant: row.get("merchant")?,
                description: row.get("description_raw")?,
                category_id: row.get("category_id")?,
                transfer_group: row.get("transfer_group_id")?,
                my_share_minor: row.get("my_share_minor")?,
            })
        },
    )
    .optional()?
    .ok_or(Error::TransactionNotFound(id))
}

#[cfg(test)]
mod tests;

//! The user's edits to one transaction in the Transactions inspector
//! (ROADMAP M3.9; `docs/ARCHITECTURE.md` → "Decision record: splits, tags
//! and notes in the inspector").
//!
//! Each function is one edit: its split, its tags, its note or its display
//! merchant. Each runs in one DB transaction and is recorded as one
//! undoable change batch ([`change::Recorder`], kind
//! [`ChangeKind::BulkEdit`], as the table's category edits are through
//! `inbox::own::recategorize`), so [`change::undo`] reverts it and the
//! change history (M3.13) lists it. An edit that changes nothing records
//! nothing and returns `None`. The one exception is a details save that
//! changes a manual row's Entry ([`save_details`]): it is logged, but not
//! undoable.
//!
//! Only user-facing fields change here, never an imported source field
//! (a manual row's Entry is the user's own: `manual::update_in`).
//! Splits, tags, notes and names are user text or the user's choices:
//! nothing here logs them, and errors never quote them.
//!
//! - **Splits** go through the same checks as [`split::validate`] (not a
//!   transfer, not linked money in, lines in the amount's sign and currency
//!   summing to it exactly, the categories exist). Splitting clears the
//!   transaction's own category and share first, in the same batch, so
//!   undoing it puts them back after the lines go.
//! - **Tags**: [`add_tag`] and [`remove_tag`] link and unlink an existing
//!   tag; [`add_new_tag`] links the tag with that name (ignoring case),
//!   creating it first, public or private, when there is none. Undoing the
//!   batch unlinks it; the tag itself stays.
//! - **Notes** follow [`UserNote`]: trimmed, at most 2,000
//!   characters, blank clears. The bank's imported note is never written.
//! - **The display merchant**: a name the user types is theirs
//!   (`merchant_display_source = user`) and no recompute changes it; blank
//!   goes back to the name derived from the bank's text and the aliases.
//!   A name is a [`DisplayName`]: at most 200 characters once trimmed, no
//!   control character ([`Error::MerchantName`]).
//! - **Saving the details form**: [`save_details`] sets the display
//!   merchant, the note and the tags (a target set) in one change batch, so
//!   one undo reverts them together; a refused field saves none of them.
//!   On a manual row it can change the Entry (Date, Amount, Account) in the
//!   same DB transaction; a change batch can't hold that, so such a save
//!   records no batch at all, and only the change log keeps it.
//! - **Links and shares** (M3.11): [`link()`], [`confirm_links`],
//!   [`reject_links`] (unlink, "Not a refund"), [`set_sharing`] and
//!   [`rename_person`] run core's own `link` code, with its checks and
//!   caps, and record what it wrote ([`Recorder::track`]): the `links` of
//!   every money in it touched (a suggestion it drops on another payment
//!   too), and the share, claim and split lines of a purchase. Undo puts
//!   the links back where they still fit. Share labels are local names:
//!   never logged, never in errors.

#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fmt;

use rusqlite::{Connection, TransactionBehavior};

use crate::change::{
    self, CategoryValue, ChangeKind, Field, MerchantValue, NameSource, Record, Recorder,
    ShareValue, SplitLineValue, Value,
};
use crate::db::Database;
use crate::id::{ChangeBatchId, LinkId, TagId, TransactionId};
use crate::link::{self, NewLink, ShareLabel, Sharing};
use crate::manual;
use crate::merchant::{DisplayName, DisplayNameError};
use crate::note::{NoteError, UserNote};
use crate::split::{self, SplitLine};
use crate::tag::{self, TagName, TagNameError};

/// Why an edit wasn't saved. Messages never contain transaction text,
/// notes, tag names or merchant names.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Split(#[from] split::Error),

    #[error(transparent)]
    Note(#[from] NoteError),

    #[error(transparent)]
    TagName(#[from] TagNameError),

    #[error(transparent)]
    Tag(#[from] tag::Error),

    #[error(transparent)]
    Change(change::Error),

    #[error(transparent)]
    Link(#[from] link::Error),

    /// An Entry edit `manual::update_in` refuses: on a row that isn't
    /// manual ([`manual::Error::NotManual`]), or one its checks refuse.
    #[error(transparent)]
    Manual(#[from] manual::Error),

    /// A merchant name [`DisplayName::new`] refuses (not a blank one: that
    /// goes back to the derived name).
    #[error(transparent)]
    MerchantName(DisplayNameError),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
}

impl From<change::Error> for Error {
    fn from(error: change::Error) -> Error {
        match error {
            change::Error::Split(error) => Error::Split(error),
            change::Error::TransactionNotFound(id) => {
                Error::Split(split::Error::TransactionNotFound(id))
            }
            other => Error::Change(other),
        }
    }
}

/// Runs `edit` with a recorder in one immediate DB transaction and
/// commits the batch it records, if any.
fn record(
    db: &mut Database,
    edit: impl FnOnce(&Connection, &mut Recorder) -> Result<(), Error>,
) -> Result<Option<ChangeBatchId>, Error> {
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut recorder = Recorder::new(ChangeKind::BulkEdit);
    edit(&tx, &mut recorder)?;
    let batch = recorder.finish(&tx, source)?;
    tx.commit()?;
    Ok(batch)
}

/// Splits `transaction` into `lines`, replacing any split it has: one
/// undoable change batch (module docs). `None` when the split is already
/// exactly this.
pub fn set_split(
    db: &mut Database,
    transaction: TransactionId,
    lines: &[SplitLine],
) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        let categories = split::prepare(conn, transaction, lines)?;
        let values: Vec<SplitLineValue> = lines
            .iter()
            .zip(categories)
            .map(|(line, category_id)| SplitLineValue {
                amount_minor: line.amount.minor(),
                category_id,
                my_share_minor: line.my_share.map(|share| share.minor()),
                share_label: line.share_label.clone(),
                user_note: line.user_note.clone(),
            })
            .collect();
        let values = Value::Split(values);
        // Already exactly this: nothing changes, link suggestions included.
        if change::read(conn, transaction, Field::Split)? == values {
            return Ok(());
        }
        split::release_suggestions(conn, transaction)?;
        recorder.set(conn, transaction, Value::Category(CategoryValue::NONE))?;
        recorder.set(conn, transaction, Value::Share(ShareValue::WHOLE))?;
        recorder.set(conn, transaction, values)?;
        Ok(())
    })
}

/// Removes `transaction`'s split, leaving it uncategorised: one undoable
/// change batch. `None` when it isn't split.
pub fn remove_split(
    db: &mut Database,
    transaction: TransactionId,
) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        recorder.set(conn, transaction, Value::Split(Vec::new()))?;
        Ok(())
    })
}

/// `transaction`'s tags.
fn tags(conn: &Connection, transaction: TransactionId) -> Result<Vec<TagId>, Error> {
    match change::read(conn, transaction, Field::Tags)? {
        Value::Tags(tags) => Ok(tags),
        _ => unreachable!("reading tags gives tags"),
    }
}

fn tag_exists(conn: &Connection, tag: TagId) -> Result<(), Error> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM tag WHERE id = ?1)",
        [tag],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(tag::Error::NotFound(tag).into())
    }
}

fn link_tag(
    conn: &Connection,
    recorder: &mut Recorder,
    transaction: TransactionId,
    tag: TagId,
) -> Result<(), Error> {
    let mut tags = tags(conn, transaction)?;
    if !tags.contains(&tag) {
        tags.push(tag);
        recorder.set(conn, transaction, Value::Tags(tags))?;
    }
    Ok(())
}

/// Tags `transaction` with `tag`: one undoable change batch, `None` when
/// it already has it.
pub fn add_tag(
    db: &mut Database,
    transaction: TransactionId,
    tag: TagId,
) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        tag_exists(conn, tag)?;
        link_tag(conn, recorder, transaction, tag)
    })
}

/// Takes `tag` off `transaction` (the tag stays): one undoable change
/// batch, `None` when it didn't have it.
pub fn remove_tag(
    db: &mut Database,
    transaction: TransactionId,
    tag: TagId,
) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        let mut tags = tags(conn, transaction)?;
        let before = tags.len();
        tags.retain(|have| *have != tag);
        if tags.len() != before {
            recorder.set(conn, transaction, Value::Tags(tags))?;
        }
        Ok(())
    })
}

/// Tags `transaction` with the tag named `name`, ignoring case, creating it
/// (`private` or not) when there is none: one DB transaction and one
/// undoable change batch for the link. An existing tag keeps its own
/// privacy. Returns the tag and the batch (`None` when the transaction
/// already had it).
pub fn add_new_tag(
    db: &mut Database,
    transaction: TransactionId,
    name: &str,
    private: bool,
) -> Result<(TagId, Option<ChangeBatchId>), Error> {
    let name = TagName::new(name)?;
    let mut id = None;
    let batch = record(db, |conn, recorder| {
        // Checked first, so a missing row doesn't leave a new tag behind
        // (the transaction would roll back anyway).
        change::read(conn, transaction, Field::Tags)?;
        let (tag, _) = tag::find_or_create_in(conn, &name, private)?;
        id = Some(tag);
        link_tag(conn, recorder, transaction, tag)
    })?;
    Ok((id.expect("set by the edit"), batch))
}

/// Sets the user's note on `transaction` from what they typed (blank
/// clears it): one undoable change batch, `None` when unchanged.
pub fn set_note(
    db: &mut Database,
    transaction: TransactionId,
    text: &str,
) -> Result<Option<ChangeBatchId>, Error> {
    let note = note_value(text)?;
    record(db, |conn, recorder| {
        recorder.set(conn, transaction, note)?;
        Ok(())
    })
}

/// The note value for what the user typed ([`UserNote`]: blank clears).
fn note_value(text: &str) -> Result<Value, NoteError> {
    let note = UserNote::new(text)?;
    Ok(Value::UserNote(note.map(|note| note.as_str().to_owned())))
}

/// Names `transaction`'s merchant as the user typed it, or, when blank,
/// goes back to the name derived from the bank's text and the aliases:
/// one undoable change batch, `None` when unchanged.
pub fn set_merchant(
    db: &mut Database,
    transaction: TransactionId,
    text: &str,
) -> Result<Option<ChangeBatchId>, Error> {
    let value = merchant_value(text)?;
    record(db, |conn, recorder| {
        recorder.set(conn, transaction, value)?;
        Ok(())
    })
}

/// The display merchant value for what the user typed: theirs, or, when
/// blank, the derived name. Any other name [`DisplayName::new`] refuses
/// is [`Error::MerchantName`].
fn merchant_value(text: &str) -> Result<Value, Error> {
    Ok(Value::Merchant(match DisplayName::new(text) {
        Ok(name) => MerchantValue {
            name: Some(name.as_str().to_owned()),
            source: Some(NameSource::User),
        },
        Err(DisplayNameError::Blank) => MerchantValue {
            name: None,
            source: None,
        },
        Err(error) => return Err(Error::MerchantName(error)),
    }))
}

/// What the inspector's details form saves at once ([`save_details`]).
/// `None` leaves a field as it is, so the UI sends `None` for every field
/// the user didn't touch:
///
/// - `Some(name)` pins the name as the user's
///   (`merchant_display_source = user`), even when it is the derived name,
///   and no recompute changes it after.
/// - `tags` is the whole set the row ends up with, not a change to it: a
///   stale snapshot overwrites tags linked since it was taken.
/// - A tag in the set that no longer exists fails the whole save with
///   [`tag::Error::NotFound`] and nothing is written; the UI keeps what the
///   user typed.
/// - `entry` is a manual row's Date, Amount and Account
///   ([`manual::EntryEdit`]); any `Some` on a row that isn't manual fails
///   the whole save.
///
/// Its `Debug` shows the name and note as lengths only, never their text,
/// and of the Entry only which fields it sets, never their values.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DetailsEdit {
    /// The display merchant as typed, as [`set_merchant`] takes it: blank
    /// goes back to the derived name.
    pub name: Option<String>,
    /// The note as typed, as [`set_note`] takes it: blank clears it.
    pub note: Option<String>,
    /// The tags the row should have, each an existing tag: the ones it
    /// lacks are linked and the others unlinked. The current set is no
    /// change.
    pub tags: Option<BTreeSet<TagId>>,
    /// The Entry fields to change, on a manual row only: values equal to
    /// the stored ones are no change.
    pub entry: Option<manual::EntryEdit>,
}

impl fmt::Debug for DetailsEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // User text: lengths only, as `UserNote` and `DisplayName`.
        struct Len(usize);
        impl fmt::Debug for Len {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "len {}", self.0)
            }
        }
        f.debug_struct("DetailsEdit")
            .field("name", &self.name.as_ref().map(|name| Len(name.len())))
            .field("note", &self.note.as_ref().map(|note| Len(note.len())))
            .field("tags", &self.tags)
            .field("entry", &self.entry.as_ref().map(EntryFields))
            .finish()
    }
}

/// The names of the fields an Entry edit sets, for [`DetailsEdit`]'s
/// `Debug`: not their values.
struct EntryFields<'a>(&'a manual::EntryEdit);

impl fmt::Debug for EntryFields<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let manual::EntryEdit {
            date,
            amount,
            account,
        } = self.0;
        let set = [
            ("date", date.is_some()),
            ("amount", amount.is_some()),
            ("account", account.is_some()),
        ];
        f.debug_list()
            .entries(set.iter().filter(|(_, set)| *set).map(|(name, _)| name))
            .finish()
    }
}

/// Saves `edit` to `transaction` in one DB transaction: its Entry, then its
/// name, then its note, then its tags. A refused field (a name over the cap
/// or with a control character, a note over the limit, a tag that doesn't
/// exist, an Entry `manual::update_in` refuses) saves nothing, and so
/// does an edit of a row that isn't there, even an empty one. An Entry on
/// a row that isn't manual is [`manual::Error::NotManual`], before anything
/// is written.
///
/// What it records:
///
/// - No Entry change: the name, note and tags are one undoable change
///   batch, so [`change::undo`] reverts them together. `None` when nothing
///   changed.
/// - An Entry change: no change batch at all, and `None`. The Entry is
///   logged as `manual::update_in` logs it, and the name, note and tags
///   in the change log under no batch. Entry values equal to the stored
///   ones are no change.
///
/// The Entry goes first so that its refusals, `NotManual` included, come
/// before any other write. Otherwise the order changes nothing: the save
/// is one DB transaction, and the display merchant the Entry recomputes
/// skips a name the user set and comes from text an Entry never changes.
pub fn save_details(
    db: &mut Database,
    transaction: TransactionId,
    edit: &DetailsEdit,
) -> Result<Option<ChangeBatchId>, Error> {
    let name = edit.name.as_deref().map(merchant_value).transpose()?;
    let note = edit.note.as_deref().map(note_value).transpose()?;
    let source = db.source();
    let tx = db
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    // A missing row is refused even when no field would change.
    change::read(&tx, transaction, Field::Tags)?;
    let entry_changed = match &edit.entry {
        Some(entry) => manual::update_in(&tx, source, transaction, entry)?.is_some(),
        None => false,
    };
    let mut recorder = Recorder::new(ChangeKind::BulkEdit);
    if let Some(name) = name {
        recorder.set(&tx, transaction, name)?;
    }
    if let Some(note) = note {
        recorder.set(&tx, transaction, note)?;
    }
    if let Some(target) = &edit.tags {
        set_tags(&tx, &mut recorder, transaction, target)?;
    }
    let record = if entry_changed {
        Record::LogOnly
    } else {
        Record::Undoable
    };
    let batch = recorder.finish_as(&tx, source, record)?;
    tx.commit()?;
    if entry_changed {
        tracing::info!(transaction = %transaction, "edited a manual transaction");
    }
    Ok(batch)
}

/// Gives `transaction` exactly the tags in `target`. Each tag it doesn't
/// have yet must exist ([`tag::Error::NotFound`]). Records nothing when it
/// has these tags already.
fn set_tags(
    conn: &Connection,
    recorder: &mut Recorder,
    transaction: TransactionId,
    target: &BTreeSet<TagId>,
) -> Result<(), Error> {
    let have = tags(conn, transaction)?;
    for &tag in target {
        if !have.contains(&tag) {
            tag_exists(conn, tag)?;
        }
    }
    recorder.set(
        conn,
        transaction,
        Value::Tags(target.iter().copied().collect()),
    )?;
    Ok(())
}

// Links and shares (M3.11) ---------------------------------------------------

/// The `links` fields a link between `inflow` and `target` can change:
/// the inflow's, and those of every other payment with a link to the
/// purchase (a suggestion that no longer fits is dropped). The links paths
/// outside this module log the same set (`inbox::approve`).
pub(crate) fn link_fields(
    conn: &Connection,
    inflow: TransactionId,
    target: Option<TransactionId>,
) -> rusqlite::Result<Vec<(TransactionId, Field)>> {
    let mut inflows = vec![inflow];
    if let Some(target) = target {
        let mut statement = conn.prepare(
            "SELECT DISTINCT inflow_id FROM transaction_link WHERE target_id = ?1 ORDER BY 1",
        )?;
        for other in statement.query_map([target], |row| row.get::<_, TransactionId>(0))? {
            let other = other?;
            if !inflows.contains(&other) {
                inflows.push(other);
            }
        }
    }
    Ok(inflows
        .into_iter()
        .map(|inflow| (inflow, Field::Links))
        .collect())
}

/// Makes a confirmed link (core's [`link::create`]: its checks and caps; a
/// suggestion or rejection for the pair becomes this link): one undoable
/// change batch. Returns the link and the batch.
pub fn link(db: &mut Database, new: &NewLink) -> Result<(LinkId, Option<ChangeBatchId>), Error> {
    let mut id = None;
    let batch = record(db, |conn, recorder| {
        let target = match &new.target {
            link::LinkTarget::Purchase(target) => Some(*target),
            link::LinkTarget::Person(_) => None,
        };
        let fields = link_fields(conn, new.inflow, target)?;
        id = Some(recorder.track(conn, &fields, || {
            link::create_in(conn, new).map_err(Error::from)
        })?);
        Ok(())
    })?;
    Ok((id.expect("set by the edit"), batch))
}

/// Confirms suggested links, one or a set (a payment that repays several
/// claims): one undoable change batch, `None` when all were confirmed.
pub fn confirm_links(db: &mut Database, ids: &[LinkId]) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        for &id in ids {
            let link = link::get_in(conn, id)?;
            let fields = link_fields(conn, link.inflow, link.target.purchase())?;
            recorder.track(conn, &fields, || {
                link::confirm_in(conn, id).map_err(Error::from)
            })?;
        }
        Ok(())
    })
}

/// Rejects links: unlinking a confirmed one, or "Not a refund" / "Not
/// this" for suggestions. The pair is never suggested again. One undoable
/// change batch, `None` when all were rejected already.
pub fn reject_links(db: &mut Database, ids: &[LinkId]) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        for &id in ids {
            let link = link::get_in(conn, id)?;
            recorder.track(conn, &[(link.inflow, Field::Links)], || {
                link::reject_in(conn, id).map_err(Error::from)
            })?;
        }
        Ok(())
    })
}

/// Sets how `transaction` is shared (core's [`link::set_sharing`]): one
/// undoable change batch with its share, its claim and, when split, its
/// lines' shares. `None` when unchanged.
pub fn set_sharing(
    db: &mut Database,
    transaction: TransactionId,
    sharing: &Sharing,
) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        let fields = [
            (transaction, Field::Share),
            (transaction, Field::Reimbursable),
            (transaction, Field::Split),
        ];
        recorder.track(conn, &fields, || {
            link::set_sharing_in(conn, transaction, sharing).map_err(Error::from)
        })
    })
}

/// Renames person `from` to `to` everywhere (core's
/// [`link::rename_label`]; a name in use merges the two): one undoable
/// change batch over every share, split line and settlement with the name.
/// `None` when nothing has the name.
pub fn rename_person(
    db: &mut Database,
    from: &ShareLabel,
    to: &ShareLabel,
) -> Result<Option<ChangeBatchId>, Error> {
    record(db, |conn, recorder| {
        let mut fields = Vec::new();
        for (sql, field) in [
            (
                "SELECT id FROM \"transaction\" WHERE share_label = ?1 ORDER BY id",
                Field::Share,
            ),
            (
                "SELECT DISTINCT transaction_id FROM transaction_split WHERE share_label = ?1 \
                 ORDER BY 1",
                Field::Split,
            ),
            (
                "SELECT DISTINCT inflow_id FROM transaction_link WHERE share_label = ?1 \
                 ORDER BY 1",
                Field::Links,
            ),
        ] {
            let mut statement = conn.prepare(sql)?;
            for id in statement.query_map([from.as_str()], |row| row.get::<_, TransactionId>(0))? {
                fields.push((id?, field));
            }
        }
        recorder.track(conn, &fields, || {
            link::rename_label_in(conn, from, to).map_err(Error::from)
        })?;
        Ok(())
    })
}

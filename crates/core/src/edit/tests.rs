//! Tests for the inspector's edits: each is one undoable change batch.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use tempfile::TempDir;

use super::*;
use crate::account::{self, AccountKind, NewAccount};
use crate::category::CategoryKey;
use crate::id::AccountId;
use crate::manual::{self, EntryEdit, ManualTransaction};
use crate::money::{Currency, Money};
use crate::transfer::{self, TransferWindow};

struct Fixture {
    db: Database,
    account: AccountId,
    _dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let mut db = Database::open(&dir.path().join("orre.db")).unwrap();
        let account = account::create(
            &mut db,
            &NewAccount::new("Current", AccountKind::Current, Currency::GBP),
        )
        .unwrap();
        Fixture {
            db,
            account,
            _dir: dir,
        }
    }

    fn manual_on(
        &mut self,
        account: AccountId,
        minor: i64,
        category: Option<&str>,
    ) -> TransactionId {
        let mut entry = ManualTransaction::new(
            account,
            NaiveDate::from_ymd_opt(2026, 11, 7).unwrap(),
            gbp(minor),
            "WAITROSE 0716 CLAPHAM JCT GB",
        );
        entry.merchant = Some("Waitrose & Partners".into());
        entry.category = category.map(key);
        manual::create(&mut self.db, &entry).unwrap()
    }

    fn manual(&mut self, minor: i64, category: Option<&str>) -> TransactionId {
        self.manual_on(self.account, minor, category)
    }

    fn category_of(&self, id: TransactionId) -> Option<i64> {
        self.db
            .conn()
            .query_row(
                "SELECT category_id FROM \"transaction\" WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn display(&self, id: TransactionId) -> (Option<String>, Option<String>) {
        self.db
            .conn()
            .query_row(
                "SELECT merchant_display, merchant_display_source FROM \"transaction\" \
                 WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    fn tag_names(&self, id: TransactionId) -> Vec<String> {
        tag::tags_of(&self.db, id)
            .unwrap()
            .into_iter()
            .map(|tag| tag.name.as_str().to_owned())
            .collect()
    }
}

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

fn key(key: &str) -> CategoryKey {
    CategoryKey::new(key).unwrap()
}

fn line(minor: i64, category: Option<&str>) -> SplitLine {
    SplitLine::new(gbp(minor), category.map(key))
}

#[test]
fn a_split_is_one_batch_and_undo_brings_the_category_back() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, Some("food.groceries"));
    let groceries = fixture.category_of(id).unwrap();

    let lines = [
        line(-3866, Some("food.groceries")),
        line(-950, Some("shopping")),
        line(-400, None),
    ];
    let batch = set_split(&mut fixture.db, id, &lines).unwrap().unwrap();
    let stored = split::lines(&fixture.db, id).unwrap();
    assert_eq!(
        stored.iter().map(|line| line.amount).collect::<Vec<_>>(),
        [gbp(-3866), gbp(-950), gbp(-400)]
    );
    assert_eq!(fixture.category_of(id), None);
    // The same split again records nothing.
    assert_eq!(set_split(&mut fixture.db, id, &lines).unwrap(), None);

    change::undo(&mut fixture.db, batch).unwrap();
    assert!(split::lines(&fixture.db, id).unwrap().is_empty());
    assert_eq!(fixture.category_of(id), Some(groceries));
}

#[test]
fn editing_a_split_replaces_its_lines_and_undo_restores_them() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    set_split(
        &mut fixture.db,
        id,
        &[line(-3866, Some("food.groceries")), line(-1350, None)],
    )
    .unwrap();
    let edit = set_split(
        &mut fixture.db,
        id,
        &[
            line(-3866, Some("food.groceries")),
            line(-950, Some("shopping")),
            line(-400, Some("other")),
        ],
    )
    .unwrap()
    .unwrap();
    assert_eq!(split::lines(&fixture.db, id).unwrap().len(), 3);
    change::undo(&mut fixture.db, edit).unwrap();
    let back = split::lines(&fixture.db, id).unwrap();
    assert_eq!(
        back.iter().map(|line| line.amount).collect::<Vec<_>>(),
        [gbp(-3866), gbp(-1350)]
    );
}

#[test]
fn removing_a_split_leaves_the_row_uncategorised_and_is_undoable() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-1000, Some("food"));
    assert_eq!(remove_split(&mut fixture.db, id).unwrap(), None);
    set_split(
        &mut fixture.db,
        id,
        &[line(-600, Some("food")), line(-400, None)],
    )
    .unwrap();

    let batch = remove_split(&mut fixture.db, id).unwrap().unwrap();
    assert!(split::lines(&fixture.db, id).unwrap().is_empty());
    assert_eq!(fixture.category_of(id), None);
    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(split::lines(&fixture.db, id).unwrap().len(), 2);
}

#[test]
fn a_split_that_doesnt_add_up_or_a_transfer_is_refused_and_nothing_changes() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-1000, Some("food"));
    let food = fixture.category_of(id);
    assert!(matches!(
        set_split(&mut fixture.db, id, &[line(-600, None), line(-300, None)]),
        Err(Error::Split(split::Error::SumMismatch { .. }))
    ));
    assert!(matches!(
        set_split(
            &mut fixture.db,
            id,
            &[line(-600, Some("no.such")), line(-400, None)]
        ),
        Err(Error::Split(split::Error::UnknownCategory(1)))
    ));
    assert_eq!(fixture.category_of(id), food);
    assert!(change::list(&fixture.db).unwrap().is_empty());

    let savings = account::create(
        &mut fixture.db,
        &NewAccount::new("Savings", AccountKind::Savings, Currency::GBP),
    )
    .unwrap();
    let out = fixture.manual(-500, None);
    fixture.manual_on(savings, 500, None);
    let pairs = transfer::detect(fixture.db.conn(), &[out], TransferWindow::DEFAULT).unwrap();
    assert_eq!(pairs.len(), 1);
    assert!(matches!(
        set_split(&mut fixture.db, out, &[line(-300, None), line(-200, None)]),
        Err(Error::Split(split::Error::InTransfer(_)))
    ));
    assert!(matches!(
        set_split(
            &mut fixture.db,
            TransactionId::new(9999),
            &[line(-1, None), line(-1, None)]
        ),
        Err(Error::Split(split::Error::TransactionNotFound(_)))
    ));
}

#[test]
fn tags_are_added_created_and_removed_one_batch_each() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);

    let (birthday, created) = add_new_tag(&mut fixture.db, id, "  Mum's birthday ", true).unwrap();
    assert!(created.is_some());
    assert!(tag::get(&fixture.db, birthday).unwrap().private);
    assert_eq!(fixture.tag_names(id), ["Mum's birthday"]);

    // The same name in another case is the same tag, keeping its privacy.
    let (same, again) = add_new_tag(&mut fixture.db, id, "MUM'S BIRTHDAY", false).unwrap();
    assert_eq!(same, birthday);
    assert_eq!(again, None);
    assert!(tag::get(&fixture.db, birthday).unwrap().private);

    let weekly = tag::create(
        &mut fixture.db,
        &TagName::new("Weekly shop").unwrap(),
        false,
    )
    .unwrap();
    let added = add_tag(&mut fixture.db, id, weekly).unwrap().unwrap();
    assert_eq!(add_tag(&mut fixture.db, id, weekly).unwrap(), None);
    assert_eq!(fixture.tag_names(id), ["Mum's birthday", "Weekly shop"]);

    let removed = remove_tag(&mut fixture.db, id, birthday).unwrap().unwrap();
    assert_eq!(remove_tag(&mut fixture.db, id, birthday).unwrap(), None);
    assert_eq!(fixture.tag_names(id), ["Weekly shop"]);

    change::undo(&mut fixture.db, removed).unwrap();
    change::undo(&mut fixture.db, added).unwrap();
    assert_eq!(fixture.tag_names(id), ["Mum's birthday"]);
    // The tag outlives the undo of the batch that linked it.
    let first = created.unwrap();
    change::undo(&mut fixture.db, first).unwrap();
    assert!(fixture.tag_names(id).is_empty());
    assert!(tag::get(&fixture.db, birthday).is_ok());

    assert!(matches!(
        add_new_tag(&mut fixture.db, id, "   ", false),
        Err(Error::TagName(_))
    ));
    assert!(matches!(
        add_tag(&mut fixture.db, id, TagId::new(9999)),
        Err(Error::Tag(tag::Error::NotFound(_)))
    ));
    // No tag is left behind by an edit of a row that isn't there.
    assert!(add_new_tag(&mut fixture.db, TransactionId::new(9999), "Orphan", false).is_err());
    assert!(
        tag::find(&fixture.db, &TagName::new("Orphan").unwrap())
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_note_is_trimmed_cleared_when_blank_and_undoable() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let batch = set_note(&mut fixture.db, id, "  Card for Mum is in the bag too ")
        .unwrap()
        .unwrap();
    assert_eq!(
        crate::note::get(&fixture.db, id).unwrap().as_deref(),
        Some("Card for Mum is in the bag too")
    );
    assert_eq!(
        set_note(&mut fixture.db, id, "Card for Mum is in the bag too").unwrap(),
        None
    );
    assert!(matches!(
        set_note(&mut fixture.db, id, &"x".repeat(2001)),
        Err(Error::Note(_))
    ));
    let cleared = set_note(&mut fixture.db, id, " ").unwrap().unwrap();
    assert_eq!(crate::note::get(&fixture.db, id).unwrap(), None);
    change::undo(&mut fixture.db, cleared).unwrap();
    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(crate::note::get(&fixture.db, id).unwrap(), None);
}

#[test]
fn a_typed_merchant_is_the_users_and_blank_goes_back_to_the_derived_name() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let derived = fixture.display(id);
    assert_eq!(derived.1, None);
    // Blank on a derived name changes nothing.
    assert_eq!(set_merchant(&mut fixture.db, id, "").unwrap(), None);

    let batch = set_merchant(&mut fixture.db, id, " Waitrose ")
        .unwrap()
        .unwrap();
    assert_eq!(
        fixture.display(id),
        (Some("Waitrose".into()), Some("user".into()))
    );
    let reset = set_merchant(&mut fixture.db, id, "").unwrap().unwrap();
    assert_eq!(fixture.display(id), derived);
    change::undo(&mut fixture.db, reset).unwrap();
    assert_eq!(fixture.display(id).0.as_deref(), Some("Waitrose"));
    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.display(id), derived);
}

// Saving the inspector's details (SLI-153) ----------------------------------

impl Fixture {
    fn tag(&mut self, name: &str) -> TagId {
        tag::create(&mut self.db, &TagName::new(name).unwrap(), false).unwrap()
    }

    fn batches(&self) -> usize {
        change::list(&self.db).unwrap().len()
    }

    /// The row's name, note and tags, to compare before and after.
    fn details(&self, id: TransactionId) -> (DisplayState, Option<String>, Vec<String>) {
        (
            self.display(id),
            crate::note::get(&self.db, id).unwrap(),
            self.tag_names(id),
        )
    }
}

type DisplayState = (Option<String>, Option<String>);

fn tags(ids: &[TagId]) -> Option<BTreeSet<TagId>> {
    Some(ids.iter().copied().collect())
}

#[test]
fn two_fields_in_one_save_make_one_undo_step() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let weekly = fixture.tag("Weekly shop");
    let before = fixture.details(id);
    let batches = fixture.batches();

    let edit = DetailsEdit {
        name: Some(" Waitrose ".into()),
        note: Some(" Card for Mum ".into()),
        tags: tags(&[weekly]),
        entry: None,
    };
    let batch = save_details(&mut fixture.db, id, &edit)
        .unwrap()
        .expect("a change");
    assert_eq!(fixture.batches(), batches + 1);
    assert_eq!(change::items(&fixture.db, batch).unwrap().len(), 3);
    assert_eq!(
        fixture.details(id),
        (
            (Some("Waitrose".into()), Some("user".into())),
            Some("Card for Mum".into()),
            vec!["Weekly shop".to_owned()],
        )
    );

    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.details(id), before);
}

#[test]
fn a_failure_on_a_later_field_leaves_the_row_untouched() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let weekly = fixture.tag("Weekly shop");
    add_tag(&mut fixture.db, id, weekly).unwrap();
    let before = fixture.details(id);
    let batches = fixture.batches();
    let tag_count = tag::list(&fixture.db).unwrap().len();

    let missing = TagId::new(9999);
    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        note: Some("Card for Mum".into()),
        tags: tags(&[weekly, missing]),
        entry: None,
    };
    assert!(matches!(
        save_details(&mut fixture.db, id, &edit),
        Err(Error::Tag(tag::Error::NotFound(tag))) if tag == missing
    ));
    assert_eq!(fixture.details(id), before);
    assert_eq!(fixture.batches(), batches);
    assert_eq!(tag::list(&fixture.db).unwrap().len(), tag_count);

    // A note over the limit is refused too, and nothing is written. That
    // is an early refusal, before the DB transaction opens: only the
    // missing tag above, failing after the name and note were set inside
    // the transaction, proves the rollback.
    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        note: Some("x".repeat(2001)),
        tags: None,
        entry: None,
    };
    assert!(matches!(
        save_details(&mut fixture.db, id, &edit),
        Err(Error::Note(_))
    ));
    assert_eq!(fixture.details(id), before);
    assert_eq!(fixture.batches(), batches);
}

#[test]
fn a_no_op_writes_nothing() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let a = fixture.tag("A");
    let b = fixture.tag("B");
    set_merchant(&mut fixture.db, id, "Waitrose").unwrap();
    set_note(&mut fixture.db, id, "Card for Mum").unwrap();
    add_tag(&mut fixture.db, id, b).unwrap();
    add_tag(&mut fixture.db, id, a).unwrap();
    let before = fixture.details(id);
    let batches = fixture.batches();

    assert_eq!(
        save_details(&mut fixture.db, id, &DetailsEdit::default()).unwrap(),
        None
    );

    // The same values, as typed (padded) and with the tags in another order.
    let same = DetailsEdit {
        name: Some("  Waitrose ".into()),
        note: Some(" Card for Mum  ".into()),
        tags: tags(&[b, a]),
        entry: None,
    };
    assert_eq!(save_details(&mut fixture.db, id, &same).unwrap(), None);
    assert_eq!(fixture.details(id), before);
    assert_eq!(fixture.batches(), batches);
}

#[test]
fn tags_are_added_and_removed_from_the_target_set() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let a = fixture.tag("A");
    let b = fixture.tag("B");
    let c = fixture.tag("C");
    add_tag(&mut fixture.db, id, a).unwrap();
    add_tag(&mut fixture.db, id, b).unwrap();
    let batches = fixture.batches();

    let edit = DetailsEdit {
        tags: tags(&[c, b]),
        ..DetailsEdit::default()
    };
    let batch = save_details(&mut fixture.db, id, &edit).unwrap().unwrap();
    assert_eq!(fixture.batches(), batches + 1);
    assert_eq!(fixture.tag_names(id), ["B", "C"]);
    // Neither tag itself went anywhere.
    assert!(tag::get(&fixture.db, a).is_ok());

    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.tag_names(id), ["A", "B"]);
}

#[test]
fn changing_only_the_name_records_only_the_name() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let weekly = fixture.tag("Weekly shop");
    set_note(&mut fixture.db, id, "Card for Mum").unwrap();
    add_tag(&mut fixture.db, id, weekly).unwrap();
    let before = fixture.details(id);

    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        ..DetailsEdit::default()
    };
    let batch = save_details(&mut fixture.db, id, &edit).unwrap().unwrap();
    assert_eq!(change::items(&fixture.db, batch).unwrap().len(), 1);
    assert_eq!(
        fixture.details(id),
        (
            (Some("Waitrose".into()), Some("user".into())),
            before.1.clone(),
            before.2.clone(),
        )
    );

    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.details(id), before);
}

#[test]
fn a_blank_name_goes_back_to_the_derived_name_and_a_blank_note_clears() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let derived = fixture.display(id);
    let typed = DetailsEdit {
        name: Some("Waitrose".into()),
        note: Some("Card for Mum".into()),
        tags: None,
        entry: None,
    };
    save_details(&mut fixture.db, id, &typed).unwrap().unwrap();
    let set = fixture.details(id);

    let blank = DetailsEdit {
        name: Some(String::new()),
        note: Some(String::new()),
        tags: None,
        entry: None,
    };
    let batch = save_details(&mut fixture.db, id, &blank).unwrap().unwrap();
    assert_eq!(fixture.display(id), derived);
    assert_eq!(crate::note::get(&fixture.db, id).unwrap(), None);

    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.details(id), set);
}

#[test]
fn an_edit_of_a_row_that_isnt_there_is_refused_even_when_empty() {
    let mut fixture = Fixture::new();
    let missing = TransactionId::new(9999);
    assert!(matches!(
        save_details(&mut fixture.db, missing, &DetailsEdit::default()),
        Err(Error::Split(split::Error::TransactionNotFound(id))) if id == missing
    ));
    assert_eq!(fixture.batches(), 0);
}

#[test]
fn control_characters_are_treated_as_set_merchant_and_set_note_treat_them() {
    let mut fixture = Fixture::new();
    let one_by_one = fixture.manual(-5216, None);
    let at_once = fixture.manual(-5216, None);
    let name = "\tWait\u{7}rose\u{1b}[0m\r\n";
    let note = " Card\u{0}for\r\nMum\u{1b}\t";
    let refused = |result: Result<Option<ChangeBatchId>, Error>| {
        matches!(
            result,
            Err(Error::MerchantName(DisplayNameError::ControlCharacter))
        )
    };

    // A name with a control character is refused by both (SLI-228), and
    // the save writes nothing, its note included.
    assert!(refused(set_merchant(&mut fixture.db, one_by_one, name)));
    let mut edit = DetailsEdit {
        name: Some(name.into()),
        note: Some(note.into()),
        tags: None,
        entry: None,
    };
    assert!(refused(save_details(&mut fixture.db, at_once, &edit)));
    assert_eq!(fixture.details(at_once), fixture.details(one_by_one));
    // A note keeps them, the same either way.
    set_note(&mut fixture.db, one_by_one, note).unwrap();
    edit.name = None;
    save_details(&mut fixture.db, at_once, &edit)
        .unwrap()
        .unwrap();
    assert_eq!(fixture.details(at_once), fixture.details(one_by_one));
}

#[test]
fn a_details_edit_never_shows_its_text_when_debugged() {
    let edit = DetailsEdit {
        name: Some("Waitrose Clapham".into()),
        note: Some("Card for Mum".into()),
        tags: tags(&[TagId::new(7)]),
        entry: None,
    };
    let debug = format!("{edit:?}");
    assert!(!debug.contains("Waitrose"), "{debug}");
    assert!(!debug.contains("Mum"), "{debug}");
    assert!(debug.contains("16"), "{debug}");
    assert!(debug.contains('7'), "{debug}");
}

#[test]
fn a_details_edit_shows_only_which_entry_fields_it_sets_when_debugged() {
    let mut edit = DetailsEdit {
        entry: Some(EntryEdit {
            date: Some(NaiveDate::from_ymd_opt(2031, 4, 23).unwrap()),
            amount: Some(gbp(-98765)),
            account: Some(AccountId::new(4242)),
        }),
        ..DetailsEdit::default()
    };
    let debug = format!("{edit:?}");
    for value in ["2031", "23", "98765", "987", "GBP", "4242"] {
        assert!(!debug.contains(value), "{value} in {debug}");
    }
    for field in ["date", "amount", "account"] {
        assert!(debug.contains(field), "{debug}");
    }

    edit.entry = Some(EntryEdit {
        amount: Some(gbp(-98765)),
        ..EntryEdit::default()
    });
    let debug = format!("{edit:?}");
    assert!(debug.contains("amount"), "{debug}");
    assert!(!debug.contains("date"), "{debug}");
    assert!(!debug.contains("98765"), "{debug}");
}

// Entry in the details save (SLI-204) ---------------------------------------

/// A change log entry: its transaction, field and batch.
type LogRow = (TransactionId, String, Option<ChangeBatchId>);

impl Fixture {
    /// The undo history's rows: `change_batch` and `change_item` counts.
    fn undo_rows(&self) -> (i64, i64) {
        let count = |table: &str| {
            self.db
                .conn()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        (count("change_batch"), count("change_item"))
    }

    /// The change log: each entry's transaction, field and batch, in order.
    fn log(&self) -> Vec<LogRow> {
        let mut statement = self
            .db
            .conn()
            .prepare("SELECT transaction_id, field, batch_id FROM transaction_log ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// The entries logged since `before` was read.
    fn logged_since(&self, before: &[LogRow]) -> Vec<LogRow> {
        self.log()[before.len()..].to_vec()
    }

    fn entry(&self, id: TransactionId) -> ManualTransaction {
        manual::get(&self.db, id).unwrap()
    }

    fn other_account(&mut self, kind: AccountKind, currency: Currency) -> AccountId {
        account::create(&mut self.db, &NewAccount::new("Other", kind, currency)).unwrap()
    }

    /// Locks `account` through the day the fixture's rows are dated.
    fn lock(&self, account: AccountId) {
        self.db
            .conn()
            .execute(
                "UPDATE account SET reconciled_through = '2026-11-07' WHERE id = ?1",
                [account],
            )
            .unwrap();
    }

    /// The source fields of any row, manual or not.
    fn source_fields(&self, id: TransactionId) -> (AccountId, String, i64) {
        self.db
            .conn()
            .query_row(
                "SELECT account_id, date, amount_minor FROM \"transaction\" WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    }

    /// Imports one row into the fixture's account and returns its ID.
    fn imported(&mut self, minor: i64) -> TransactionId {
        use crate::import::{self, Committed};
        use crate::statement::{SourceFormat, SourceLocation, Statement, StatementLine};

        let mut statement = Statement::new(SourceFormat::Csv, Currency::GBP);
        statement.push(
            SourceLocation::Line(2),
            Ok(StatementLine::new(
                NaiveDate::from_ymd_opt(2026, 11, 7).unwrap(),
                gbp(minor),
                "Card payment",
            )),
        );
        let preview = import::preview(&self.db, self.account, "statement.csv", statement).unwrap();
        let confirm = preview.needs_confirmation();
        let Committed::Batch(summary) = import::commit(&mut self.db, &preview, confirm).unwrap()
        else {
            panic!("expected a batch");
        };
        self.db
            .conn()
            .query_row(
                "SELECT id FROM \"transaction\" WHERE batch_id = ?1",
                [summary.batch],
                |row| row.get(0),
            )
            .unwrap()
    }
}

fn amount(minor: i64) -> Option<EntryEdit> {
    Some(EntryEdit {
        amount: Some(gbp(minor)),
        ..EntryEdit::default()
    })
}

fn nov(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
}

#[test]
fn name_and_amount_in_one_save_is_atomic_and_adds_no_batch() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let undo_rows = fixture.undo_rows();
    let log = fixture.log();

    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        entry: amount(-6000),
        ..DetailsEdit::default()
    };
    assert_eq!(save_details(&mut fixture.db, id, &edit).unwrap(), None);

    assert_eq!(
        fixture.display(id),
        (Some("Waitrose".into()), Some("user".into()))
    );
    let stored = fixture.entry(id);
    assert_eq!(stored.amount, gbp(-6000));
    // The rest of the row is as it was.
    assert_eq!(stored.merchant.as_deref(), Some("Waitrose & Partners"));
    assert_eq!(stored.description, "WAITROSE 0716 CLAPHAM JCT GB");
    assert_eq!(fixture.undo_rows(), undo_rows);
    // Entry first, then the name: both logged, under no batch.
    assert_eq!(
        fixture.logged_since(&log),
        [
            (id, "details".to_owned(), None),
            (id, "merchant".to_owned(), None),
        ]
    );
}

#[test]
fn a_refused_tag_rolls_back_the_entry_in_the_same_save() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let before = (fixture.entry(id), fixture.details(id));
    let undo_rows = fixture.undo_rows();
    let log = fixture.log();

    let missing = TagId::new(9999);
    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        tags: tags(&[missing]),
        entry: amount(-6000),
        ..DetailsEdit::default()
    };
    assert!(matches!(
        save_details(&mut fixture.db, id, &edit),
        Err(Error::Tag(tag::Error::NotFound(tag))) if tag == missing
    ));
    assert_eq!((fixture.entry(id), fixture.details(id)), before);
    assert_eq!(fixture.undo_rows(), undo_rows);
    assert_eq!(fixture.log(), log);
}

#[test]
fn name_alone_is_still_one_undo_step() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let before = fixture.details(id);
    let (batches, _) = fixture.undo_rows();
    let log = fixture.log();

    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        ..DetailsEdit::default()
    };
    let batch = save_details(&mut fixture.db, id, &edit)
        .unwrap()
        .expect("a change");
    assert_eq!(fixture.undo_rows().0, batches + 1);
    assert_eq!(change::items(&fixture.db, batch).unwrap().len(), 1);
    assert_eq!(
        fixture.logged_since(&log),
        [(id, "merchant".to_owned(), Some(batch))]
    );

    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.details(id), before);
}

#[test]
fn an_entry_edit_on_an_imported_row_is_refused_before_anything_is_written() {
    let mut fixture = Fixture::new();
    let id = fixture.imported(-5216);
    let weekly = fixture.tag("Weekly shop");
    let before = (fixture.source_fields(id), fixture.details(id));
    let undo_rows = fixture.undo_rows();
    let log = fixture.log();

    let alone = DetailsEdit {
        entry: amount(-6000),
        ..DetailsEdit::default()
    };
    let with_details = DetailsEdit {
        name: Some("Waitrose".into()),
        note: Some("Card for Mum".into()),
        tags: tags(&[weekly]),
        entry: amount(-6000),
    };
    // Even an Entry that sets nothing: it is still an Entry edit.
    let empty = DetailsEdit {
        name: Some("Waitrose".into()),
        entry: Some(EntryEdit::default()),
        ..DetailsEdit::default()
    };
    for edit in [alone, with_details, empty] {
        assert!(
            matches!(
                save_details(&mut fixture.db, id, &edit),
                Err(Error::Manual(manual::Error::NotManual {
                    id: refused,
                    origin: manual::Origin::Imported,
                })) if refused == id
            ),
            "{edit:?}"
        );
        assert_eq!((fixture.source_fields(id), fixture.details(id)), before);
        assert_eq!(fixture.undo_rows(), undo_rows);
        assert_eq!(fixture.log(), log);
    }
}

/// Sets up a row whose Entry edit core refuses, and returns the row and
/// that edit.
type Refusal = fn(&mut Fixture) -> (TransactionId, EntryEdit);

/// Whether a refusal is the one expected.
type Expected = fn(&manual::Error) -> bool;

#[test]
fn a_refused_entry_rolls_back_name_note_and_tags() {
    let cases: [(&str, Refusal, Expected); 9] = [
        (
            "locked period",
            |fixture| {
                let id = fixture.manual(-5216, None);
                fixture
                    .db
                    .conn()
                    .execute(
                        "UPDATE account SET reconciled_through = '2026-11-07' WHERE id = ?1",
                        [fixture.account],
                    )
                    .unwrap();
                (id, amount(-6000).unwrap())
            },
            |error| matches!(error, manual::Error::Locked { .. }),
        ),
        (
            "closed account",
            |fixture| {
                let id = fixture.manual(-5216, None);
                fixture
                    .db
                    .conn()
                    .execute(
                        "UPDATE account SET closed_on = '2026-11-07' WHERE id = ?1",
                        [fixture.account],
                    )
                    .unwrap();
                let entry = EntryEdit {
                    date: Some(nov(8)),
                    ..EntryEdit::default()
                };
                (id, entry)
            },
            |error| matches!(error, manual::Error::AfterClosing { .. }),
        ),
        (
            "split amount",
            |fixture| {
                let id = fixture.manual(-5216, None);
                set_split(&mut fixture.db, id, &[line(-4000, None), line(-1216, None)]).unwrap();
                (id, amount(-6000).unwrap())
            },
            |error| matches!(error, manual::Error::Split(_)),
        ),
        (
            "linked amount",
            |fixture| {
                let purchase = fixture.manual(-5216, None);
                let mut refund =
                    ManualTransaction::new(fixture.account, nov(9), gbp(1000), "Refund");
                refund.merchant = Some("Waitrose & Partners".into());
                let refund = manual::create(&mut fixture.db, &refund).unwrap();
                link(
                    &mut fixture.db,
                    &NewLink {
                        kind: link::LinkKind::Refund,
                        inflow: refund,
                        target: link::LinkTarget::Purchase(purchase),
                        amount: gbp(1000),
                    },
                )
                .unwrap();
                (purchase, amount(-6000).unwrap())
            },
            |error| matches!(error, manual::Error::Linked(_)),
        ),
        (
            "transfer pair",
            |fixture| {
                let savings = account::create(
                    &mut fixture.db,
                    &NewAccount::new("Savings", AccountKind::Savings, Currency::GBP),
                )
                .unwrap();
                let out = fixture.manual(-2000, None);
                let into = fixture.manual_on(savings, 2000, None);
                transfer::record_confirmed_pair(fixture.db.conn(), out, into).unwrap();
                (out, amount(-2500).unwrap())
            },
            |error| matches!(error, manual::Error::Transfer(_)),
        ),
        (
            "into a locked account",
            |fixture| {
                let id = fixture.manual(-5216, None);
                let locked = fixture.other_account(AccountKind::Savings, Currency::GBP);
                fixture.lock(locked);
                let entry = EntryEdit {
                    account: Some(locked),
                    ..EntryEdit::default()
                };
                (id, entry)
            },
            |error| matches!(error, manual::Error::Locked { .. }),
        ),
        (
            "out of a locked account",
            |fixture| {
                let id = fixture.manual(-5216, None);
                fixture.lock(fixture.account);
                let open = fixture.other_account(AccountKind::Savings, Currency::GBP);
                let entry = EntryEdit {
                    account: Some(open),
                    ..EntryEdit::default()
                };
                (id, entry)
            },
            |error| matches!(error, manual::Error::Locked { .. }),
        ),
        (
            "account in another currency",
            |fixture| {
                let id = fixture.manual(-5216, None);
                let euros = fixture.other_account(AccountKind::Current, Currency::EUR);
                let entry = EntryEdit {
                    account: Some(euros),
                    ..EntryEdit::default()
                };
                (id, entry)
            },
            |error| matches!(error, manual::Error::CurrencyMismatch { .. }),
        ),
        (
            "account that holds valuations",
            |fixture| {
                let id = fixture.manual(-5216, None);
                let house = fixture.other_account(AccountKind::Asset, Currency::GBP);
                let entry = EntryEdit {
                    account: Some(house),
                    ..EntryEdit::default()
                };
                (id, entry)
            },
            |error| matches!(error, manual::Error::HoldsValuations(_)),
        ),
    ];
    for (case, refusal, expected) in cases {
        let mut fixture = Fixture::new();
        let (id, entry) = refusal(&mut fixture);
        let weekly = fixture.tag("Weekly shop");
        let before = (fixture.entry(id), fixture.details(id));
        let undo_rows = fixture.undo_rows();
        let log = fixture.log();

        let edit = DetailsEdit {
            name: Some("Waitrose".into()),
            note: Some("Card for Mum".into()),
            tags: tags(&[weekly]),
            entry: Some(entry),
        };
        match save_details(&mut fixture.db, id, &edit) {
            Err(Error::Manual(error)) if expected(&error) => {}
            other => panic!("{case}: {other:?}"),
        }
        assert_eq!((fixture.entry(id), fixture.details(id)), before, "{case}");
        assert_eq!(fixture.undo_rows(), undo_rows, "{case}");
        assert_eq!(fixture.log(), log, "{case}");
    }
}

#[test]
fn an_entry_equal_to_the_stored_values_is_no_change() {
    let mut fixture = Fixture::new();
    let id = fixture.manual(-5216, None);
    let stored = fixture.entry(id);
    let same = EntryEdit {
        date: Some(stored.date),
        amount: Some(stored.amount),
        account: Some(stored.account),
    };
    let before = fixture.details(id);
    let undo_rows = fixture.undo_rows();
    let log = fixture.log();

    // Alone: nothing written, no batch, no entry in the log.
    for entry in [same.clone(), EntryEdit::default()] {
        let edit = DetailsEdit {
            entry: Some(entry),
            ..DetailsEdit::default()
        };
        assert_eq!(save_details(&mut fixture.db, id, &edit).unwrap(), None);
        assert_eq!(
            (fixture.entry(id), fixture.details(id)),
            (stored.clone(), before.clone())
        );
        assert_eq!(fixture.undo_rows(), undo_rows);
        assert_eq!(fixture.log(), log);
    }

    // With a name: the save is the name's, one undo step as ever.
    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        entry: Some(same),
        ..DetailsEdit::default()
    };
    let batch = save_details(&mut fixture.db, id, &edit)
        .unwrap()
        .expect("a change");
    assert_eq!(fixture.undo_rows().0, undo_rows.0 + 1);
    assert_eq!(
        fixture.logged_since(&log),
        [(id, "merchant".to_owned(), Some(batch))]
    );
    change::undo(&mut fixture.db, batch).unwrap();
    assert_eq!(fixture.details(id), before);
}

/// `update_in` deletes the row's link suggestions before it finds the
/// transfer pair that refuses the new amount: the whole save rolls back,
/// the suggestion included.
#[test]
fn a_refusal_after_a_write_inside_the_entry_rolls_back_the_whole_save() {
    let mut fixture = Fixture::new();
    let purchase = fixture.manual(-5216, None);
    let refund = manual::create(
        &mut fixture.db,
        &ManualTransaction::new(fixture.account, nov(9), gbp(1000), "Refund"),
    )
    .unwrap();
    fixture
        .db
        .conn()
        .execute(
            "INSERT INTO transaction_link (kind, inflow_id, target_id, amount_minor, status) \
             VALUES ('refund', ?1, ?2, 1000, 'suggested')",
            [refund, purchase],
        )
        .unwrap();
    let savings = fixture.other_account(AccountKind::Savings, Currency::GBP);
    let into = fixture.manual_on(savings, 5216, None);
    transfer::record_confirmed_pair(fixture.db.conn(), purchase, into).unwrap();
    fn suggestions(fixture: &Fixture) -> i64 {
        fixture
            .db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM transaction_link WHERE status = 'suggested'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }
    assert_eq!(suggestions(&fixture), 1);
    let weekly = fixture.tag("Weekly shop");
    let before = (fixture.entry(purchase), fixture.details(purchase));
    let undo_rows = fixture.undo_rows();
    let log = fixture.log();

    let edit = DetailsEdit {
        name: Some("Waitrose".into()),
        note: Some("Card for Mum".into()),
        tags: tags(&[weekly]),
        entry: amount(-6000),
    };
    assert!(matches!(
        save_details(&mut fixture.db, purchase, &edit),
        Err(Error::Manual(manual::Error::Transfer(row))) if row == purchase
    ));
    assert_eq!(suggestions(&fixture), 1);
    assert_eq!((fixture.entry(purchase), fixture.details(purchase)), before);
    assert_eq!(fixture.undo_rows(), undo_rows);
    assert_eq!(fixture.log(), log);
}

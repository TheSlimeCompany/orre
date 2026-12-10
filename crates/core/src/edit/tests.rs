//! Tests for the inspector's edits: each is one undoable change batch.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use tempfile::TempDir;

use super::*;
use crate::account::{self, AccountKind, NewAccount};
use crate::category::CategoryKey;
use crate::id::AccountId;
use crate::manual::{self, ManualTransaction};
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
    };
    save_details(&mut fixture.db, id, &typed).unwrap().unwrap();
    let set = fixture.details(id);

    let blank = DetailsEdit {
        name: Some(String::new()),
        note: Some(String::new()),
        tags: None,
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
    };
    let debug = format!("{edit:?}");
    assert!(!debug.contains("Waitrose"), "{debug}");
    assert!(!debug.contains("Mum"), "{debug}");
    assert!(debug.contains("16"), "{debug}");
    assert!(debug.contains('7'), "{debug}");
}

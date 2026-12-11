//! Every path that changes a logged field writes exactly one entry per
//! field it changed, with the right source and batch (SLI-174 F1, F2).
//! Rule apply is in `rule::apply_tests`, the duplicate merge in
//! `duplicate::tests`.

use rusqlite::params;
use serde_json::json;

use super::tests::{last_entry, logged_since};
use super::*;
use crate::change;
use crate::edit;
use crate::exclusion::{self, ExclusionReason};
use crate::inbox::testing::{Fixture, day, key};
use crate::inbox::{
    self, Applied, ApproveOptions, SuggestionKind, approve, link_as_refund, undo_refund_linked,
};
use crate::link::{LinkKind, LinkTarget, NewLink, ShareLabel, Sharing};
use crate::manual::{self, ManualTransaction};
use crate::money::Money;
use crate::split::SplitLine;
use crate::tag::{self, TagName};
use crate::transfer;

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

/// What a call logged: field keys per transaction, in order, each with
/// its source and batch.
type Logged = Vec<(i64, String, String, Option<i64>)>;

/// Runs `edit` and returns what it logged.
fn logged<T>(f: &mut Fixture, edit: impl FnOnce(&mut Database) -> T) -> (T, Logged) {
    let since = last_entry(f.conn());
    let result = edit(&mut f.db);
    (result, logged_since(f.conn(), since))
}

fn entries(rows: &[(TransactionId, &str)], batch: Option<ChangeBatchId>) -> Logged {
    rows.iter()
        .map(|(row, field)| {
            (
                row.get(),
                (*field).to_owned(),
                "app".to_owned(),
                batch.map(|b| b.get()),
            )
        })
        .collect()
}

/// The log under `batch` is the batch's items, one for one: same
/// transaction, field and values, in the same order.
#[track_caller]
fn assert_mirrors_items(f: &Fixture, batch: ChangeBatchId) {
    let rows = |sql: &str| -> Vec<(i64, String, String, String)> {
        let mut statement = f.conn().prepare(sql).unwrap();
        statement
            .query_map([batch], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let items = rows(
        "SELECT transaction_id, field, old_value, new_value FROM change_item \
         WHERE batch_id = ?1 ORDER BY id",
    );
    assert!(!items.is_empty());
    assert_eq!(
        rows(
            "SELECT transaction_id, field, old_value, new_value FROM transaction_log \
             WHERE batch_id = ?1 ORDER BY id",
        ),
        items
    );
}

#[test]
fn each_inspector_edit_logs_the_fields_its_batch_changed() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", Some("shopping"));
    let tag = tag::create(&mut f.db, &TagName::new("Work").unwrap(), false).unwrap();

    let (batch, log) = logged(&mut f, |db| edit::set_note(db, row, "lunch").unwrap());
    assert_eq!(log, entries(&[(row, "user_note")], batch));
    assert_mirrors_items(&f, batch.unwrap());
    // No change, no batch, no entry.
    let (batch, log) = logged(&mut f, |db| edit::set_note(db, row, " lunch ").unwrap());
    assert_eq!((batch, log), (None, vec![]));

    let (batch, log) = logged(&mut f, |db| edit::set_merchant(db, row, "Mine").unwrap());
    assert_eq!(log, entries(&[(row, "merchant")], batch));
    let (batch, log) = logged(&mut f, |db| edit::add_tag(db, row, tag).unwrap());
    assert_eq!(log, entries(&[(row, "tags")], batch));
    let (batch, log) = logged(&mut f, |db| edit::remove_tag(db, row, tag).unwrap());
    assert_eq!(log, entries(&[(row, "tags")], batch));
    let ((_, batch), log) = logged(&mut f, |db| {
        edit::add_new_tag(db, row, "Trip", true).unwrap()
    });
    assert_eq!(log, entries(&[(row, "tags")], batch));

    // A split clears the row's own category first, in the same batch.
    let lines = [
        SplitLine::new(gbp(-600), Some(key("food.groceries"))),
        SplitLine::new(gbp(-400), None),
    ];
    let (batch, log) = logged(&mut f, |db| edit::set_split(db, row, &lines).unwrap());
    assert_eq!(log, entries(&[(row, "category"), (row, "split")], batch));
    assert_mirrors_items(&f, batch.unwrap());
    let (batch, log) = logged(&mut f, |db| edit::remove_split(db, row).unwrap());
    assert_eq!(log, entries(&[(row, "split")], batch));
}

#[test]
fn saving_the_details_logs_each_field_it_changed_under_its_batch() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let tag = tag::create(&mut f.db, &TagName::new("Work").unwrap(), false).unwrap();
    let mut details = edit::DetailsEdit {
        name: Some("Mine".into()),
        note: Some("lunch".into()),
        tags: Some([tag].into()),
        entry: None,
    };

    // Name, note and tags: one entry each, in that order, under the batch.
    let (batch, log) = logged(&mut f, |db| edit::save_details(db, row, &details).unwrap());
    assert_eq!(
        log,
        entries(
            &[(row, "merchant"), (row, "user_note"), (row, "tags")],
            batch
        )
    );
    assert_mirrors_items(&f, batch.unwrap());
    // Only the note changes: only the note is logged.
    details.note = Some("dinner".into());
    let (batch, log) = logged(&mut f, |db| edit::save_details(db, row, &details).unwrap());
    assert_eq!(log, entries(&[(row, "user_note")], batch));
    // Nothing changes, or nothing is sent: no batch, no entry.
    let (batch, log) = logged(&mut f, |db| edit::save_details(db, row, &details).unwrap());
    assert_eq!((batch, log), (None, vec![]));
    let (batch, log) = logged(&mut f, |db| {
        edit::save_details(db, row, &edit::DetailsEdit::default()).unwrap()
    });
    assert_eq!((batch, log), (None, vec![]));
}

#[test]
fn saving_the_details_with_a_name_over_the_cap_saves_nothing() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let tag = tag::create(&mut f.db, &TagName::new("Work").unwrap(), false).unwrap();
    let batches = change::list(&f.db).unwrap().len();
    let over = "q".repeat(crate::merchant::MAX_DISPLAY_NAME_LEN + 1);
    for name in [over, "qq\nqq".to_owned()] {
        let details = edit::DetailsEdit {
            name: Some(name),
            note: Some("lunch".into()),
            tags: Some([tag].into()),
            entry: None,
        };
        let (result, log) = logged(&mut f, |db| edit::save_details(db, row, &details));
        let err = result.unwrap_err();
        assert!(matches!(err, edit::Error::MerchantName(_)), "{err:?}");
        assert!(!err.to_string().contains("qq"), "{err}");
        assert_eq!(log, vec![]);
    }
    assert_eq!(change::list(&f.db).unwrap().len(), batches);
    assert_eq!(crate::note::get(&f.db, row).unwrap(), None);
    assert!(tag::tags_of(&f.db, row).unwrap().is_empty());
}

#[test]
fn each_share_and_link_edit_logs_the_fields_its_batch_changed() {
    let mut f = Fixture::new();
    let purchase = f.row(day(2), -6800, "ASOS", None);
    let refund = f.row(day(8), 3400, "ASOS", None);
    let dinner = f.row(day(3), -3000, "Dishoom", None);
    let sam = ShareLabel::new("Sam").unwrap();

    let ((_, batch), log) = logged(&mut f, |db| {
        edit::link(
            db,
            &NewLink {
                kind: LinkKind::Refund,
                inflow: refund,
                target: LinkTarget::Purchase(purchase),
                amount: gbp(3400),
            },
        )
        .unwrap()
    });
    assert_eq!(log, entries(&[(refund, "links")], batch));
    assert_mirrors_items(&f, batch.unwrap());
    let link = crate::link::links_of(&f.db, refund).unwrap()[0].id;
    let (batch, log) = logged(&mut f, |db| edit::reject_links(db, &[link]).unwrap());
    assert_eq!(log, entries(&[(refund, "links")], batch));
    let (batch, log) = logged(&mut f, |db| edit::confirm_links(db, &[link]).unwrap());
    assert_eq!(log, entries(&[(refund, "links")], batch));

    let shared = Sharing::Shared {
        my_share: gbp(-1500),
        label: sam.clone(),
    };
    let (batch, log) = logged(&mut f, |db| edit::set_sharing(db, dinner, &shared).unwrap());
    assert_eq!(log, entries(&[(dinner, "share")], batch));
    let renamed = ShareLabel::new("Sam K").unwrap();
    let (batch, log) = logged(&mut f, |db| {
        edit::rename_person(db, &sam, &renamed).unwrap()
    });
    assert_eq!(log, entries(&[(dinner, "share")], batch));
    let (batch, log) = logged(&mut f, |db| {
        edit::set_sharing(db, dinner, &Sharing::ClaimBack).unwrap()
    });
    assert_eq!(
        log,
        entries(&[(dinner, "share"), (dinner, "reimbursable")], batch)
    );
    assert_mirrors_items(&f, batch.unwrap());
}

#[test]
fn undo_logs_each_field_it_restores_with_no_batch() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let set = edit::set_note(&mut f.db, row, "lunch").unwrap().unwrap();

    // A preview of the undo writes nothing.
    let (_, log) = logged(&mut f, |db| change::undo_preview(db, set).unwrap());
    assert_eq!(log, []);
    let (_, log) = logged(&mut f, |db| change::undo(db, set).unwrap());
    assert_eq!(log, entries(&[(row, "user_note")], None));
    let undone = history(&f.db, row).unwrap().entries.pop().unwrap();
    assert_eq!(
        (undone.old, undone.new),
        (
            LogValue::Tracked(Value::UserNote(Some("lunch".into()))),
            LogValue::Tracked(Value::UserNote(None))
        )
    );

    // A field changed since stays, and so logs nothing.
    let set = edit::set_note(&mut f.db, row, "again").unwrap().unwrap();
    edit::set_note(&mut f.db, row, "later").unwrap();
    let (summary, log) = logged(&mut f, |db| change::undo(db, set).unwrap());
    assert_eq!((summary.restored, summary.changed_since), (0, 1));
    assert_eq!(log, []);
}

#[test]
fn recategorizing_logs_each_row_under_its_batch() {
    let mut f = Fixture::new();
    let coffee = f.row(day(2), -350, "Pret", None);
    let lunch = f.row(day(3), -800, "Leon", Some("food.eating_out"));
    let (batch, log) = logged(&mut f, |db| {
        inbox::own::recategorize(
            db,
            &[
                (coffee, key("food.eating_out")),
                (lunch, key("food.eating_out")),
            ],
        )
        .unwrap()
    });
    // `lunch` had the category already: one entry, for `coffee`.
    assert_eq!(log, entries(&[(coffee, "category")], batch));
}

#[test]
fn approving_a_categorization_and_a_refund_link_logs_them() {
    let mut f = Fixture::new();
    let coffee = f.row(day(2), -350, "Pret", None);
    let id = f.file(
        SuggestionKind::Categorization,
        json!({"items": [{"transaction_id": coffee.get(), "category": "food.eating_out"}]}),
    );
    let (approved, log) = logged(&mut f, |db| {
        approve(db, id, ApproveOptions::default()).unwrap()
    });
    let Applied::Categorized { batch, .. } = approved.applied else {
        panic!("expected a categorization");
    };
    assert_eq!(log, entries(&[(coffee, "category")], batch));

    // A refund link is made without a change batch (F1a).
    let shoes = f.row(day(3), -6000, "Shoes", None);
    let back = f.row(day(9), 4000, "Shoes", None);
    let id = f.file(
        SuggestionKind::RefundLink,
        json!({"refund_id": back.get(), "purchase_id": shoes.get(), "link_kind": "refund",
               "amount_minor": 2500}),
    );
    let (_, log) = logged(&mut f, |db| {
        approve(db, id, ApproveOptions::default()).unwrap()
    });
    assert_eq!(log, entries(&[(back, "links")], None));
}

#[test]
fn a_refund_link_suggestion_dropped_by_an_approval_is_logged_on_its_own_row() {
    let mut f = Fixture::new();
    let shoes = f.row(day(3), -6000, "Shoes", None);
    let back = f.row(day(9), 6000, "Shoes", None);
    let other = f.row(day(10), 6000, "Shoes", None);
    // Orre suggested `other` as the refund; approving `back` for all of it
    // leaves no room, so the suggestion goes.
    f.refund(other, shoes, 6000, false);
    let id = f.file(
        SuggestionKind::RefundLink,
        json!({"refund_id": back.get(), "purchase_id": shoes.get(), "link_kind": "refund"}),
    );
    let (_, log) = logged(&mut f, |db| {
        approve(db, id, ApproveOptions::default()).unwrap()
    });
    assert_eq!(log, entries(&[(back, "links"), (other, "links")], None));
}

#[test]
fn linking_a_pair_as_a_refund_and_undoing_it_logs_the_links() {
    let mut f = Fixture::new();
    let purchase = f.row(day(2), -1240, "Odeon", Some("shopping"));
    let refund = f.row_on(f.savings, day(4), 1240, "Cash", None);
    f.transfer(purchase, refund, false);
    let group = transfer::group_of(&f.db, purchase).unwrap().unwrap().id;

    let (decided, log) = logged(&mut f, |db| link_as_refund(db, group).unwrap());
    assert_eq!(log, entries(&[(refund, "links")], None));
    let (_, log) = logged(&mut f, |db| {
        undo_refund_linked(db, &decided.linked).unwrap()
    });
    assert_eq!(log, entries(&[(refund, "links")], None));
    let entries = history(&f.db, refund).unwrap().entries;
    assert_eq!(entries[0].old, entries[1].new);
}

#[test]
fn excluding_and_including_again_log_the_exclusion() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let ((_, batch), log) = logged(&mut f, |db| {
        exclusion::exclude_with_batch(db, row, ExclusionReason::Other, Some("paid twice")).unwrap()
    });
    assert_eq!(log, entries(&[(row, "exclusion")], Some(batch)));
    // Including again is its own call, with no batch.
    let (_, log) = logged(&mut f, |db| exclusion::include_again(db, row).unwrap());
    assert_eq!(log, entries(&[(row, "exclusion")], None));
    // Refused: nothing logged.
    let (result, log) = logged(&mut f, |db| exclusion::include_again(db, row));
    assert!(result.is_err());
    assert_eq!(log, []);
}

#[test]
fn a_manual_edit_logs_its_details_and_its_category_apart() {
    let mut f = Fixture::new();
    let mut entry = ManualTransaction::new(f.account, day(2), gbp(-450), "Market");
    let row = manual::create(&mut f.db, &entry).unwrap();

    entry.amount = gbp(-500);
    let (_, log) = logged(&mut f, |db| manual::update(db, row, &entry).unwrap());
    assert_eq!(log, entries(&[(row, "details")], None));
    entry.category = Some(key("food.groceries"));
    let (_, log) = logged(&mut f, |db| manual::update(db, row, &entry).unwrap());
    assert_eq!(log, entries(&[(row, "category")], None));
    entry.description = "Farmers' market".into();
    entry.category = None;
    let (_, log) = logged(&mut f, |db| manual::update(db, row, &entry).unwrap());
    assert_eq!(log, entries(&[(row, "details"), (row, "category")], None));
    // The same again changes nothing.
    let (_, log) = logged(&mut f, |db| manual::update(db, row, &entry).unwrap());
    assert_eq!(log, []);
    let details = history(&f.db, row).unwrap().entries;
    let LogValue::Details(first) = &details[0].new else {
        panic!("expected details");
    };
    assert_eq!((first.amount_minor, first.currency), (-500, Currency::GBP));
}

#[test]
fn the_source_is_the_handles() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    let mut cli = Database::open(f.db.path())
        .unwrap()
        .with_source(Source::Cli);
    assert_eq!(cli.source(), Source::Cli);
    let batch = edit::set_note(&mut cli, row, "from a terminal").unwrap();
    exclusion::with_batch(&mut cli, row, ExclusionReason::Duplicate, None).unwrap();
    drop(cli);
    edit::set_note(&mut f.db, row, "from the app").unwrap();
    assert_eq!(
        history(&f.db, row)
            .unwrap()
            .entries
            .iter()
            .map(|entry| (entry.source, entry.batch.is_some()))
            .collect::<Vec<_>>(),
        [
            (Source::Cli, true),
            (Source::Cli, true),
            (Source::App, true)
        ]
    );
    assert_eq!(history(&f.db, row).unwrap().entries[0].batch, batch);
}

#[test]
fn a_failed_log_write_fails_the_change() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    f.conn()
        .execute_batch(
            "CREATE TEMP TRIGGER refuse_log BEFORE INSERT ON transaction_log \
             BEGIN SELECT RAISE(ABORT, 'log refused'); END;",
        )
        .unwrap();
    let before = (f.count("change_batch"), f.count("change_item"));

    assert!(edit::set_note(&mut f.db, row, "lost").is_err());
    assert!(exclusion::with_batch(&mut f.db, row, ExclusionReason::Duplicate, None).is_err());
    let note: Option<String> = f
        .conn()
        .query_row(
            "SELECT user_note FROM \"transaction\" WHERE id = ?1 AND excluded_reason IS NULL",
            params![row],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(note, None);
    assert_eq!((f.count("change_batch"), f.count("change_item")), before);
    assert_eq!(f.count("transaction_log"), 0);
}

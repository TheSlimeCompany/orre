//! Reading the change log: keys, order, decoding, the size cap and every
//! case of [`revert_plan`]. The writers' tests are in `writer_tests`, the
//! log's life with its transaction in `lifecycle_tests`.

use rusqlite::{ErrorCode, params};

use super::*;
use crate::change::{ExclusionValue, ShareValue};
use crate::edit;
use crate::exclusion::ExclusionReason;
use crate::inbox::testing::{Fixture, day};
use crate::manual::{self, ManualTransaction};
use crate::money::Money;
use crate::tag::{self, TagName};

/// Every log row after entry `since`, oldest first: transaction, field,
/// source and batch.
pub(super) fn logged_since(
    conn: &Connection,
    since: i64,
) -> Vec<(i64, String, String, Option<i64>)> {
    let mut statement = conn
        .prepare(
            "SELECT transaction_id, field, source, batch_id FROM transaction_log \
             WHERE id > ?1 ORDER BY id",
        )
        .unwrap();
    statement
        .query_map([since], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The newest entry's ID, 0 with none.
pub(super) fn last_entry(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT coalesce(max(id), 0) FROM transaction_log",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

/// Logs a row directly, at `at`.
fn insert_at(conn: &Connection, transaction: TransactionId, old: &str, new: &str, at: &str) {
    conn.execute(
        "INSERT INTO transaction_log (transaction_id, field, old_value, new_value, at, source) \
         VALUES (?1, 'user_note', ?2, ?3, ?4, 'app')",
        params![transaction, old, new, at],
    )
    .unwrap();
}

fn note(text: Option<&str>) -> LogValue {
    LogValue::Tracked(Value::UserNote(text.map(str::to_owned)))
}

fn time(text: &str) -> Timestamp {
    Timestamp::parse(text).unwrap()
}

#[track_caller]
fn assert_refused<T: fmt::Debug>(result: rusqlite::Result<T>) {
    match result {
        Err(err) if err.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {}
        other => panic!("expected a constraint violation, got {other:?}"),
    }
}

// Keys and the table ------------------------------------------------------------

#[test]
fn field_and_source_keys_match_the_table_checks() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    let insert = |field: &str, source: &str| {
        f.conn().execute(
            "INSERT INTO transaction_log (transaction_id, field, old_value, new_value, source) \
             VALUES (?1, ?2, '1', '2', ?3)",
            params![row, field, source],
        )
    };
    // Every tracked field is a log field, and nothing else but details.
    assert_eq!(LogField::ALL.len(), Field::ALL.len() + 1);
    for field in Field::ALL {
        assert!(LogField::ALL.contains(&LogField::Tracked(field)));
    }
    for field in LogField::ALL {
        assert_eq!(LogField::from_key(field.as_str()), Some(field));
        insert(field.as_str(), "app").unwrap();
    }
    for source in Source::ALL {
        assert_eq!(Source::from_key(source.as_str()), Some(source));
        insert("user_note", source.as_str()).unwrap();
    }
    assert_refused(insert("amount", "app"));
    assert_refused(insert("user_note", "mcp"));
    assert_eq!(Source::default(), Source::App);
}

#[test]
fn an_entry_is_never_updated_and_never_records_no_change() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    insert_at(f.conn(), row, "null", "\"a\"", "2026-12-01T10:00:00.000Z");

    let update = f
        .conn()
        .execute("UPDATE transaction_log SET new_value = '\"b\"'", []);
    assert!(
        update
            .unwrap_err()
            .to_string()
            .contains("a transaction log entry is read-only")
    );
    // The same value both sides, a value that isn't JSON, a time in
    // another form: refused.
    for (old, new, at) in [
        ("\"a\"", "\"a\"", "2026-12-01T10:00:00.000Z"),
        ("null", "not json", "2026-12-01T10:00:00.000Z"),
        ("null", "\"a\"", "2026-12-01 10:00:00"),
    ] {
        assert_refused(f.conn().execute(
            "INSERT INTO transaction_log (transaction_id, field, old_value, new_value, at, \
             source) VALUES (?1, 'user_note', ?2, ?3, ?4, 'app')",
            params![row, old, new, at],
        ));
    }
    // `insert` skips an unchanged value rather than failing.
    insert(
        f.conn(),
        Source::App,
        None,
        row,
        LogField::Tracked(Field::UserNote),
        "1",
        "1",
    )
    .unwrap();
    assert_eq!(f.count("transaction_log"), 1);
}

#[test]
fn a_timestamp_is_exactly_the_stored_form() {
    assert_eq!(
        Timestamp::parse("2026-12-10T09:30:00.125Z")
            .unwrap()
            .as_str(),
        "2026-12-10T09:30:00.125Z"
    );
    for text in [
        "2026-12-10T09:30:00Z",
        "2026-12-10T09:30:00.1Z",
        "2026-12-10 09:30:00.125",
        "2026-12-10T09:30:00.125+00:00",
        "2026-13-10T09:30:00.125Z",
    ] {
        assert_eq!(Timestamp::parse(text), None, "{text}");
    }
}

// History -----------------------------------------------------------------------

#[test]
fn history_is_oldest_first_by_id_with_source_and_batch() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    let other = f.row(day(3), -900, "Boots", None);
    assert_eq!(history(&f.db, row).unwrap().entries, []);

    let first = edit::set_note(&mut f.db, row, "first").unwrap();
    edit::set_note(&mut f.db, other, "elsewhere").unwrap();
    let (_, excluded) =
        crate::exclusion::exclude_with_batch(&mut f.db, row, ExclusionReason::Duplicate, None)
            .unwrap();
    // An entry with an earlier time still comes after: the ID orders.
    insert_at(
        f.conn(),
        row,
        "\"first\"",
        "\"late\"",
        "2020-01-01T00:00:00.000Z",
    );

    let entries = history(&f.db, row).unwrap().entries;
    assert_eq!(
        entries
            .iter()
            .map(|entry| (entry.field, entry.source, entry.batch))
            .collect::<Vec<_>>(),
        [
            (LogField::Tracked(Field::UserNote), Source::App, first),
            (
                LogField::Tracked(Field::Exclusion),
                Source::App,
                Some(excluded)
            ),
            (LogField::Tracked(Field::UserNote), Source::App, None),
        ]
    );
    assert!(entries.windows(2).all(|pair| pair[0].id < pair[1].id));
    assert!(entries.iter().all(|entry| entry.transaction == row));
    assert_eq!(
        (&entries[0].old, &entries[0].new),
        (&note(None), &note(Some("first")))
    );
    let LogValue::Tracked(Value::Exclusion(Some(excluded))) = &entries[1].new else {
        panic!("expected an exclusion");
    };
    assert_eq!(excluded.reason, ExclusionReason::Duplicate);
    assert_eq!(entries[2].at, time("2020-01-01T00:00:00.000Z"));

    assert!(matches!(
        history(&f.db, TransactionId::new(999)),
        Err(Error::TransactionNotFound(id)) if id == TransactionId::new(999)
    ));
}

/// A JSON string `bytes` long, `fill` repeated (`fill` is ASCII).
fn json_string(bytes: usize, fill: char) -> String {
    format!("\"{}\"", fill.to_string().repeat(bytes - 2))
}

#[test]
fn an_oversized_entry_is_skipped_and_reported_and_the_rest_come_back() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    // A value exactly at the cap loads (a note value has no length check
    // of its own when read); one byte more, on either side, doesn't.
    let at_cap = json_string(MAX_VALUE_BYTES, 'a');
    let over = json_string(MAX_VALUE_BYTES + 1, 'b');
    insert_at(f.conn(), row, "null", "\"a\"", "2026-12-01T10:00:00.000Z");
    insert_at(f.conn(), row, "\"a\"", &at_cap, "2026-12-01T10:01:00.000Z");
    insert_at(f.conn(), row, &at_cap, &over, "2026-12-01T10:02:00.000Z");
    insert_at(f.conn(), row, &over, "\"c\"", "2026-12-01T10:03:00.000Z");
    insert_at(f.conn(), row, "\"c\"", "\"d\"", "2026-12-01T10:04:00.000Z");
    let ids: Vec<LogEntryId> = {
        let mut statement = f
            .conn()
            .prepare("SELECT id FROM transaction_log ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };

    let read = history(&f.db, row).unwrap();
    assert_eq!(
        read.entries
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        [ids[0], ids[1], ids[4]]
    );
    assert_eq!(
        read.entries[1].new,
        note(Some(&at_cap[1..at_cap.len() - 1]))
    );
    let field = LogField::Tracked(Field::UserNote);
    assert_eq!(
        read.oversized,
        [
            Oversized {
                id: ids[2],
                field,
                at: time("2026-12-01T10:02:00.000Z"),
            },
            Oversized {
                id: ids[3],
                field,
                at: time("2026-12-01T10:03:00.000Z"),
            },
        ]
    );
    // Its `Debug` is the ID, field and time: no value to show.
    assert!(!format!("{read:?}").contains("bbbb"));
}

#[test]
fn the_value_cap_counts_bytes_not_characters() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    // Two bytes a character: over the cap in bytes, half of it in
    // characters. It is oversized.
    let wide = format!("\"{}\"", "é".repeat(MAX_VALUE_BYTES / 2));
    assert!(wide.len() > MAX_VALUE_BYTES && wide.chars().count() < MAX_VALUE_BYTES);
    insert_at(f.conn(), row, "null", &wide, "2026-12-01T10:00:00.000Z");
    let read = history(&f.db, row).unwrap();
    assert!(read.entries.is_empty());
    assert_eq!(read.oversized.len(), 1);
}

#[test]
fn entries_past_the_read_budget_come_back_oversized_in_order() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    // Value bytes per entry: 7, then 6 each; running totals 7, 13, 19, 25.
    insert_at(f.conn(), row, "null", "\"a\"", "2026-12-01T10:00:00.000Z");
    insert_at(f.conn(), row, "\"a\"", "\"b\"", "2026-12-01T10:01:00.000Z");
    insert_at(f.conn(), row, "\"b\"", "\"c\"", "2026-12-01T10:02:00.000Z");
    insert_at(f.conn(), row, "\"c\"", "\"d\"", "2026-12-01T10:03:00.000Z");
    let all = history(&f.db, row).unwrap();
    assert_eq!(all.entries.len(), 4);
    assert!(all.oversized.is_empty());
    let ids: Vec<LogEntryId> = all.entries.iter().map(|entry| entry.id).collect();

    // A budget of 13 bytes: the first two fit exactly (13 is not past it),
    // the rest come back oversized, oldest first.
    let read = history_in(f.conn(), row, 13).unwrap();
    assert_eq!(read.entries, all.entries[..2]);
    let field = LogField::Tracked(Field::UserNote);
    assert_eq!(
        read.oversized,
        [
            Oversized {
                id: ids[2],
                field,
                at: time("2026-12-01T10:02:00.000Z"),
            },
            Oversized {
                id: ids[3],
                field,
                at: time("2026-12-01T10:03:00.000Z"),
            },
        ]
    );
    // One byte less and the second is past it too.
    let read = history_in(f.conn(), row, 12).unwrap();
    assert_eq!(read.entries, all.entries[..1]);
    assert_eq!(
        read.oversized.iter().map(|o| o.id).collect::<Vec<_>>(),
        ids[1..]
    );
}

#[test]
fn a_plan_over_an_oversized_entry_leaves_its_field_alone() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    edit::set_note(&mut f.db, row, "first").unwrap();
    let over = json_string(MAX_VALUE_BYTES + 1, 'b');
    insert_at(
        f.conn(),
        row,
        "\"first\"",
        &over,
        "2026-12-01T10:00:00.000Z",
    );
    let oversized = LogEntryId::new(last_entry(f.conn()));
    edit::set_note(&mut f.db, row, "third").unwrap();
    edit::set_merchant(&mut f.db, row, "Mine").unwrap();
    let read = history(&f.db, row).unwrap();
    let ids: Vec<LogEntryId> = read.entries.iter().map(|entry| entry.id).collect();
    let note_field = LogField::Tracked(Field::UserNote);
    let merchant_field = LogField::Tracked(Field::Merchant);

    // The oversized entry is in the range: the note stays, the merchant
    // still goes back.
    let plan = revert_plan(&f.db, row, Point::Before(ids[0])).unwrap();
    assert_eq!(
        plan.stays,
        [Stays {
            field: note_field,
            last_changed: read.entries[1].at.clone(),
            why: StayReason::Oversized,
        }]
    );
    assert_eq!(
        plan.goes_back
            .iter()
            .map(|back| back.field)
            .collect::<Vec<_>>(),
        [merchant_field]
    );
    let plan = revert_plan(&f.db, row, Point::Before(oversized)).unwrap();
    assert_eq!(plan.stays[0].why, StayReason::Oversized);

    // Before the range, it changes nothing: the note goes back to what the
    // entry after it says it was.
    let plan = revert_plan(&f.db, row, Point::Before(ids[1])).unwrap();
    assert_eq!(plan.stays, []);
    assert_eq!(
        plan.goes_back
            .iter()
            .map(|back| (back.field, back.to.clone()))
            .collect::<Vec<_>>(),
        [
            (merchant_field, read.entries[2].old.clone()),
            (note_field, note(Some("first"))),
        ]
    );
}

#[test]
fn a_plan_at_a_time_counts_an_oversized_entry_as_after_it() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    let over = json_string(MAX_VALUE_BYTES + 1, 'b');
    insert_at(f.conn(), row, "null", &over, "2026-12-02T10:00:00.000Z");
    let oversized = LogEntryId::new(last_entry(f.conn()));

    let plan = revert_plan(&f.db, row, Point::At(time("2026-12-01T00:00:00.000Z"))).unwrap();
    assert_eq!(plan.cutoff, oversized);
    assert_eq!(plan.goes_back, []);
    assert_eq!(plan.stays[0].why, StayReason::Oversized);
    assert!(matches!(
        revert_plan(&f.db, row, Point::At(time("2026-12-02T10:00:00.000Z"))),
        Err(Error::NothingAfter(_))
    ));
}

#[test]
fn a_value_that_is_not_its_fields_shape_is_corrupt() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    insert_at(
        f.conn(),
        row,
        "null",
        "{\"note\": \"x\"}",
        "2026-12-01T10:00:00.000Z",
    );
    let entry = LogEntryId::new(last_entry(f.conn()));
    let err = history(&f.db, row).unwrap_err();
    assert!(
        matches!(err, Error::Corrupt { entry: e } if e == entry),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        format!("change log entry {entry} can't be read")
    );
    assert!(matches!(
        revert_plan(&f.db, row, Point::Before(entry)),
        Err(Error::Corrupt { .. })
    ));
}

#[test]
fn debug_shows_lengths_and_ids_not_values() {
    const SECRET: &str = "CANARY-7781";
    let details = DetailsValue {
        account_id: AccountId::new(1),
        date: "2026-10-02".into(),
        time: None,
        amount_minor: -1234,
        currency: Currency::GBP,
        merchant: Some(SECRET.into()),
        description: SECRET.into(),
    };
    let exclusion = ExclusionValue {
        reason: ExclusionReason::Other,
        note: Some(SECRET.into()),
        at: None,
    };
    let entry = Entry {
        id: LogEntryId::new(1),
        transaction: TransactionId::new(1),
        field: LogField::Tracked(Field::Share),
        old: LogValue::Tracked(Value::Share(ShareValue {
            my_share_minor: Some(-500),
            share_label: Some(SECRET.into()),
        })),
        new: LogValue::Tracked(Value::UserNote(Some(SECRET.into()))),
        at: time("2026-12-01T10:00:00.000Z"),
        source: Source::Cli,
        batch: None,
    };
    for shown in [
        format!("{details:?}"),
        format!("{exclusion:?}"),
        format!("{entry:?}"),
        format!("{:?}", LogValue::Details(details.clone())),
    ] {
        assert!(!shown.contains(SECRET), "{shown}");
        assert!(!shown.contains("1234"), "{shown}");
    }
}

// Revert plans ------------------------------------------------------------------

#[test]
fn a_plan_before_an_entry_takes_each_field_back_to_its_value_then() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    edit::set_note(&mut f.db, row, "first").unwrap();
    let tag = tag::create(&mut f.db, &TagName::new("Work").unwrap(), false).unwrap();
    edit::add_tag(&mut f.db, row, tag).unwrap();
    edit::set_note(&mut f.db, row, "second").unwrap();
    edit::set_note(&mut f.db, row, "third").unwrap();
    let entries = history(&f.db, row).unwrap().entries;
    let ids: Vec<LogEntryId> = entries.iter().map(|entry| entry.id).collect();

    let plan = revert_plan(&f.db, row, Point::Before(ids[2])).unwrap();
    assert_eq!(
        plan,
        RevertPlan {
            transaction: row,
            cutoff: ids[2],
            goes_back: vec![GoesBack {
                field: LogField::Tracked(Field::UserNote),
                from: note(Some("third")),
                to: note(Some("first")),
                changed_at: entries[3].at.clone(),
                entries: vec![ids[2], ids[3]],
            }],
            stays: vec![Stays {
                field: LogField::Tracked(Field::Tags),
                last_changed: entries[1].at.clone(),
                why: StayReason::UnchangedSince,
            }],
        }
    );

    // From the first entry, everything goes back to before any edit.
    let plan = revert_plan(&f.db, row, Point::Before(ids[0])).unwrap();
    assert_eq!(
        plan.goes_back
            .iter()
            .map(|back| (back.field, back.to.clone(), back.entries.clone()))
            .collect::<Vec<_>>(),
        [
            (
                LogField::Tracked(Field::UserNote),
                note(None),
                vec![ids[0], ids[2], ids[3]]
            ),
            (
                LogField::Tracked(Field::Tags),
                LogValue::Tracked(Value::Tags(vec![])),
                vec![ids[1]]
            ),
        ]
    );
    assert_eq!(plan.stays, []);
    // A plan only reads.
    assert_eq!(history(&f.db, row).unwrap().entries, entries);
}

#[test]
fn a_field_changed_outside_the_log_stays() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    edit::set_note(&mut f.db, row, "mine").unwrap();
    f.conn()
        .execute(
            "UPDATE \"transaction\" SET user_note = 'changed elsewhere' WHERE id = ?1",
            [row],
        )
        .unwrap();
    let entries = history(&f.db, row).unwrap().entries;

    let plan = revert_plan(&f.db, row, Point::Before(entries[0].id)).unwrap();
    assert_eq!(plan.goes_back, []);
    assert_eq!(
        plan.stays,
        [Stays {
            field: LogField::Tracked(Field::UserNote),
            last_changed: entries[0].at.clone(),
            why: StayReason::ChangedOutsideLog,
        }]
    );
}

#[test]
fn a_manual_rows_details_are_logged_but_not_revertible() {
    let mut f = Fixture::new();
    let mut entry = ManualTransaction::new(
        f.account,
        day(2),
        Money::new(-450, Currency::GBP),
        "Cash for the market",
    );
    let row = manual::create(&mut f.db, &entry).unwrap();
    entry.description = "Cash for the fair".into();
    manual::update(&mut f.db, row, &entry).unwrap();
    let entries = history(&f.db, row).unwrap().entries;
    assert_eq!(entries.len(), 1);
    let (LogValue::Details(old), LogValue::Details(new)) = (&entries[0].old, &entries[0].new)
    else {
        panic!("expected details");
    };
    assert_eq!(
        (old.description.as_str(), new.description.as_str()),
        ("Cash for the market", "Cash for the fair")
    );

    let plan = revert_plan(&f.db, row, Point::Before(entries[0].id)).unwrap();
    assert_eq!(plan.goes_back, []);
    assert_eq!(
        plan.stays,
        [Stays {
            field: LogField::Details,
            last_changed: entries[0].at.clone(),
            why: StayReason::NotRevertible,
        }]
    );
}

#[test]
fn a_plan_at_a_time_undoes_the_entries_made_after_it() {
    let f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    insert_at(f.conn(), row, "null", "\"a\"", "2026-12-01T10:00:00.000Z");
    insert_at(f.conn(), row, "\"a\"", "\"b\"", "2026-12-02T10:00:00.000Z");
    f.conn()
        .execute(
            "UPDATE \"transaction\" SET user_note = 'b' WHERE id = ?1",
            [row],
        )
        .unwrap();
    let ids: Vec<LogEntryId> = history(&f.db, row)
        .unwrap()
        .entries
        .iter()
        .map(|entry| entry.id)
        .collect();

    // An entry made at the time is part of how it was then.
    for at in ["2026-12-01T10:00:00.000Z", "2026-12-01T23:59:59.999Z"] {
        let plan = revert_plan(&f.db, row, Point::At(time(at))).unwrap();
        assert_eq!(plan.cutoff, ids[1], "{at}");
        assert_eq!(plan.goes_back.len(), 1);
        assert_eq!(
            (&plan.goes_back[0].from, &plan.goes_back[0].to),
            (&note(Some("b")), &note(Some("a")))
        );
    }
    let plan = revert_plan(&f.db, row, Point::At(time("2026-11-30T00:00:00.000Z"))).unwrap();
    assert_eq!(plan.cutoff, ids[0]);
    assert_eq!(plan.goes_back[0].to, note(None));

    assert!(matches!(
        revert_plan(&f.db, row, Point::At(time("2026-12-02T10:00:00.000Z"))),
        Err(Error::NothingAfter(id)) if id == row
    ));
}

#[test]
fn a_plan_refuses_an_entry_it_cant_start_from() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -450, "Pret", None);
    let other = f.row(day(3), -900, "Boots", None);
    edit::set_note(&mut f.db, other, "theirs").unwrap();
    let theirs = LogEntryId::new(last_entry(f.conn()));

    assert!(matches!(
        revert_plan(&f.db, row, Point::Before(theirs)),
        Err(Error::EntryOfOtherTransaction { entry, transaction })
            if entry == theirs && transaction == row
    ));
    let missing = LogEntryId::new(999);
    assert!(matches!(
        revert_plan(&f.db, row, Point::Before(missing)),
        Err(Error::EntryNotFound(entry)) if entry == missing
    ));
    assert!(matches!(
        revert_plan(&f.db, TransactionId::new(999), Point::Before(theirs)),
        Err(Error::TransactionNotFound(_))
    ));
    assert!(matches!(
        revert_plan(&f.db, row, Point::At(time("2000-01-01T00:00:00.000Z"))),
        Err(Error::NothingAfter(_))
    ));
}

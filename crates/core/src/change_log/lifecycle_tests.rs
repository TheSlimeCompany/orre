//! The log's life with its transaction: it goes when the transaction goes,
//! whichever way; a batch it names stays; previews leave it alone; and an
//! older database (V24, as v0.1.0 shipped it) upgrades to an empty log.

use std::path::Path;

use rusqlite::params;
use tempfile::TempDir;

use super::tests::last_entry;
use super::*;
use crate::backup;
use crate::db;
use crate::edit;
use crate::exclusion::{self, ExclusionReason};
use crate::import::{self, Committed};
use crate::inbox::testing::{Fixture, day};
use crate::manual::{self, ManualTransaction};
use crate::money::Money;
use crate::statement::{SourceFormat, SourceLocation, Statement, StatementLine};

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

fn logged_for(conn: &Connection, transaction: TransactionId) -> i64 {
    conn.query_row(
        "SELECT count(*) FROM transaction_log WHERE transaction_id = ?1",
        [transaction],
        |row| row.get(0),
    )
    .unwrap()
}

/// Every row of `table`, as text, in a stable order.
fn dump(conn: &Connection, table: &str) -> Vec<String> {
    let mut statement = conn
        .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY 1, 2"))
        .unwrap();
    let columns = statement.column_count();
    statement
        .query_map([], |row| {
            (0..columns)
                .map(|i| Ok(format!("{:?}", row.get_ref(i)?)))
                .collect::<rusqlite::Result<Vec<_>>>()
                .map(|values| values.join("|"))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

// Deleting ----------------------------------------------------------------------

#[test]
fn deleting_a_manual_row_takes_its_log_and_no_other() {
    let mut f = Fixture::new();
    let mut entry = ManualTransaction::new(f.account, day(2), gbp(-450), "Market");
    let row = manual::create(&mut f.db, &entry).unwrap();
    entry.description = "Farmers' market".into();
    manual::update(&mut f.db, row, &entry).unwrap();
    edit::set_note(&mut f.db, row, "eggs").unwrap();
    let other = f.row(day(3), -900, "Boots", None);
    edit::set_note(&mut f.db, other, "plasters").unwrap();
    assert_eq!(logged_for(f.conn(), row), 2);

    manual::delete(&mut f.db, row).unwrap();
    assert_eq!(logged_for(f.conn(), row), 0);
    assert_eq!(logged_for(f.conn(), other), 1);
}

#[test]
fn undoing_an_import_takes_its_rows_logs() {
    let mut f = Fixture::new();
    let mut statement = Statement::new(SourceFormat::Csv, Currency::GBP);
    statement.push(
        SourceLocation::Line(2),
        Ok(StatementLine::new(day(2), gbp(-350), "PRET A MANGER")),
    );
    let preview = import::preview(&f.db, f.account, "s.csv", statement).unwrap();
    let Committed::Batch(summary) =
        import::commit(&mut f.db, &preview, preview.needs_confirmation()).unwrap()
    else {
        panic!("expected a batch");
    };
    let row: TransactionId = f
        .conn()
        .query_row(
            "SELECT id FROM \"transaction\" WHERE batch_id = ?1",
            [summary.batch],
            |row| row.get(0),
        )
        .unwrap();
    edit::set_note(&mut f.db, row, "coffee").unwrap();
    exclusion::with_batch(&mut f.db, row, ExclusionReason::Duplicate, None).unwrap();
    assert_eq!(logged_for(f.conn(), row), 2);

    import::undo(&mut f.db, summary.batch).unwrap();
    assert_eq!(f.count("transaction_log"), 0);
}

#[test]
fn a_raw_delete_cascades_to_the_log() {
    let mut f = Fixture::new();
    // Entries with no batch, so nothing else points at the row: a manual
    // row's edits (an exclude has a batch).
    let mut entry = ManualTransaction::new(f.account, day(2), gbp(-1000), "Pret");
    let row = manual::create(&mut f.db, &entry).unwrap();
    entry.description = "Pret A Manger".into();
    manual::update(&mut f.db, row, &entry).unwrap();
    entry.amount = gbp(-1100);
    manual::update(&mut f.db, row, &entry).unwrap();
    assert_eq!(logged_for(f.conn(), row), 2);
    let on: i64 = f
        .conn()
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(on, 1);

    f.conn()
        .execute("DELETE FROM \"transaction\" WHERE id = ?1", [row])
        .unwrap();
    assert_eq!(f.count("transaction_log"), 0);
}

#[test]
fn a_batch_the_log_names_cant_be_deleted() {
    let f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    f.conn()
        .execute("INSERT INTO change_batch (kind) VALUES ('bulk_edit')", [])
        .unwrap();
    let batch = f.conn().last_insert_rowid();
    f.conn()
        .execute(
            "INSERT INTO transaction_log (transaction_id, field, old_value, new_value, source, \
             batch_id) VALUES (?1, 'user_note', 'null', '\"a\"', 'app', ?2)",
            params![row, batch],
        )
        .unwrap();

    let delete = || {
        f.conn()
            .execute("DELETE FROM change_batch WHERE id = ?1", [batch])
    };
    let err = delete().unwrap_err();
    assert_eq!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::ConstraintViolation)
    );
    f.conn().execute("DELETE FROM transaction_log", []).unwrap();
    assert_eq!(delete().unwrap(), 1);
}

#[test]
fn a_dry_run_leaves_the_log_as_it_was() {
    let mut f = Fixture::new();
    let row = f.row(day(2), -1000, "Pret", None);
    edit::set_note(&mut f.db, row, "kept").unwrap();
    let before = last_entry(f.conn());

    let logged = change::dry_run(&f.db, |conn| {
        append(
            conn,
            Source::App,
            None,
            [LogChange::tracked(
                row,
                Value::UserNote(Some("kept".into())),
                Value::UserNote(Some("previewed".into())),
            )],
        )?;
        Ok::<_, rusqlite::Error>(last_entry(conn))
    })
    .unwrap();
    assert!(logged > before, "the dry run wrote, then rolled back");
    assert_eq!(last_entry(f.conn()), before);
    assert_eq!(f.count("transaction_log"), 1);
}

// Upgrading and restoring -------------------------------------------------------

/// Tables the upgrade must leave as they were.
const KEPT: [&str; 9] = [
    "account",
    "import_batch",
    "transaction",
    "transaction_split",
    "tag",
    "transaction_tag",
    "transaction_link",
    "change_batch",
    "change_item",
];

/// A V24 database (the schema v0.1.0 shipped: shipped migrations never
/// change) with a manual row, an imported one, a split, tags, a link and an
/// edit already recorded as a change batch.
fn v24_database(path: &Path) -> Vec<Vec<String>> {
    let db = db::open_at_version(path, 24).unwrap();
    let conn = db.conn();
    conn.execute_batch(
        "INSERT INTO account (name, kind, currency) VALUES ('Current', 'current', 'GBP');
         INSERT INTO import_batch (account_id, source_file, format) VALUES (1, 'a.csv', 'csv');
         INSERT INTO \"transaction\" (account_id, batch_id, date, amount_minor, currency,
             description_raw, description_normalized, external_id, fingerprint, origin,
             user_note)
         VALUES (1, 1, '2026-11-02', -4000, 'GBP', 'Shop', 'SHOP', 'tx_1', 'fp-1', 'imported',
             'mine');
         INSERT INTO \"transaction\" (account_id, batch_id, date, amount_minor, currency,
             description_raw, description_normalized, external_id, fingerprint, origin)
         VALUES (1, 1, '2026-11-03', 2500, 'GBP', 'Refund', 'REFUND', 'tx_2', 'fp-2', 'imported');
         INSERT INTO \"transaction\" (account_id, date, amount_minor, currency, description_raw,
             description_normalized, origin)
         VALUES (1, '2026-11-04', -3000, 'GBP', 'Market', 'MARKET', 'manual');
         INSERT INTO transaction_split (transaction_id, line_no, amount_minor)
         VALUES (3, 1, -1000), (3, 2, -2000);
         INSERT INTO tag (name) VALUES ('holiday');
         INSERT INTO transaction_tag (transaction_id, tag_id) VALUES (1, 1);
         INSERT INTO transaction_link (kind, inflow_id, target_id, amount_minor, status)
         VALUES ('refund', 2, 1, 2500, 'confirmed');
         INSERT INTO change_batch (kind) VALUES ('bulk_edit');
         INSERT INTO change_item (batch_id, transaction_id, field, old_value, new_value)
         VALUES (1, 1, 'user_note', 'null', '\"mine\"');",
    )
    .unwrap();
    KEPT.iter().map(|table| dump(conn, table)).collect()
}

#[track_caller]
fn assert_upgraded(path: &Path, kept: &[Vec<String>]) {
    let db = Database::open(path).unwrap();
    let conn = db.conn();
    assert_eq!(db.schema_version().unwrap(), 25);
    for (table, rows) in KEPT.iter().zip(kept) {
        assert_eq!(&dump(conn, table), rows, "{table}");
    }
    // History starts now: nothing is copied in, change_item included.
    let logged: i64 = conn
        .query_row("SELECT count(*) FROM transaction_log", [], |row| row.get(0))
        .unwrap();
    assert_eq!(logged, 0);
    assert!(dump(conn, "pragma_foreign_key_check").is_empty());
    for transaction in 1..=3 {
        assert_eq!(
            history(&db, TransactionId::new(transaction))
                .unwrap()
                .entries,
            []
        );
    }
}

#[test]
fn a_v24_database_upgrades_to_an_empty_log_and_keeps_every_row() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    let kept = v24_database(&path);

    assert_upgraded(&path, &kept);
    // The migration backed the V24 file up first.
    let backups = backup::list(&path).unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].reason, backup::Reason::Migration);

    // Logging works from the first edit after the upgrade.
    let mut db = Database::open(&path).unwrap();
    edit::set_note(&mut db, TransactionId::new(1), "after").unwrap();
    let entries = history(&db, TransactionId::new(1)).unwrap().entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].old,
        LogValue::Tracked(Value::UserNote(Some("mine".into())))
    );
}

#[test]
fn restoring_a_v24_backup_gives_an_empty_log_and_a_v25_one_keeps_its_trigger() {
    let dir = TempDir::new().unwrap();
    let old = dir.path().join("old.db");
    let kept = v24_database(&old);
    let path = dir.path().join("data").join("orre.db");

    let restored = backup::restore(&path, &old).unwrap();
    assert_eq!(restored.migrated_to, Some(25));
    assert_upgraded(&path, &kept);

    // A backup taken now carries the log, and its read-only trigger.
    let mut db = Database::open(&path).unwrap();
    edit::set_note(&mut db, TransactionId::new(1), "after").unwrap();
    let taken = backup::create(&db, backup::Reason::Manual).unwrap();
    drop(db);
    let again = dir.path().join("again").join("orre.db");
    backup::restore(&again, &taken.path).unwrap();
    let db = Database::open(&again).unwrap();
    assert_eq!(
        history(&db, TransactionId::new(1)).unwrap().entries.len(),
        1
    );
    let update = db
        .conn()
        .execute("UPDATE transaction_log SET source = 'cli'", []);
    assert!(
        update
            .unwrap_err()
            .to_string()
            .contains("a transaction log entry is read-only")
    );
}

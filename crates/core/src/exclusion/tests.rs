//! Tests for excluding and including transactions against a real database.

use chrono::NaiveDate;
use rusqlite::params;
use tempfile::TempDir;

use super::*;
use crate::account::{AccountKind, EnteredBalance, EnteredSource, NewAccount, date_key};
use crate::balance::CheckResult;
use crate::change;
use crate::id::{AccountId, ChangeBatchId};
use crate::import::{self, Committed, CorrectionBlocked, Flag, RowOutcome};
use crate::manual::{self, ManualTransaction};
use crate::money::{Currency, Money};
use crate::statement::{DatedBalance, SourceFormat, SourceLocation, Statement, StatementLine};

struct Fixture {
    db: Database,
    _dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("orre.db")).unwrap();
        Fixture { db, _dir: dir }
    }

    fn account(&mut self, kind: AccountKind) -> AccountId {
        account::create(
            &mut self.db,
            &NewAccount::new("Account", kind, Currency::GBP),
        )
        .unwrap()
    }

    fn manual(&mut self, account: AccountId, d: u32, minor: i64) -> TransactionId {
        manual::create(
            &mut self.db,
            &ManualTransaction::new(account, day(d), gbp(minor), "Market stall"),
        )
        .unwrap()
    }

    fn imported(&mut self, account: AccountId, d: u32, minor: i64) -> TransactionId {
        self.imported_as(account, d, minor, None)
    }

    /// An imported row with the bank's ID `external_id`, when given.
    fn imported_as(
        &mut self,
        account: AccountId,
        d: u32,
        minor: i64,
        external_id: Option<&str>,
    ) -> TransactionId {
        let mut line = StatementLine::new(day(d), gbp(minor), "Card payment");
        line.external_id = external_id.map(str::to_owned);
        let mut statement = Statement::new(SourceFormat::Csv, Currency::GBP);
        statement.push(SourceLocation::Line(2), Ok(line));
        let preview = import::preview(&self.db, account, "statement.csv", statement).unwrap();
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

    fn lock(&self, account: AccountId, d: u32) {
        self.db
            .conn()
            .execute(
                "UPDATE account SET reconciled_through = ?1 WHERE id = ?2",
                params![date_key(day(d)), account],
            )
            .unwrap();
    }

    fn unlock(&self, account: AccountId) {
        self.db
            .conn()
            .execute(
                "UPDATE account SET reconciled_through = NULL WHERE id = ?1",
                [account],
            )
            .unwrap();
    }

    /// What the account's transactions give for the end of `d`, counted
    /// from the entered balance on day 1: the result of checking a file
    /// balance of `stated` there, as the import preview does.
    fn check(&self, account: AccountId, d: u32, stated: i64) -> CheckResult {
        let mut statement = Statement::new(SourceFormat::Ofx, Currency::GBP);
        statement
            .push_balance(DatedBalance {
                date: day(d),
                balance: gbp(stated),
            })
            .unwrap();
        let preview = import::preview(&self.db, account, "statement.ofx", statement).unwrap();
        let checks = &preview.reconciliation().checks;
        assert_eq!(checks.len(), 1);
        checks[0].after
    }
}

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
}

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

#[test]
fn reason_keys_match_the_schema() {
    assert_eq!(
        ExclusionReason::ALL.map(ExclusionReason::as_str),
        ["duplicate", "bank_error", "disputed", "other", "superseded"]
    );
    assert_eq!(
        ExclusionReason::CHOOSABLE.map(ExclusionReason::as_str),
        ["duplicate", "bank_error", "disputed", "other"]
    );
    for reason in ExclusionReason::ALL {
        assert_eq!(ExclusionReason::from_key(reason.as_str()), Some(reason));
    }
    assert_eq!(ExclusionReason::from_key("fraud"), None);

    // The schema takes each key, and nothing else.
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Cash);
    let id = f.manual(account, 3, -100);
    for reason in ExclusionReason::CHOOSABLE {
        with_batch(&mut f.db, id, reason, Some("why")).unwrap();
        assert_eq!(get(&f.db, id).unwrap().unwrap().reason, reason);
    }
    let refused = f.db.conn().execute(
        "UPDATE \"transaction\" SET excluded_reason = 'fraud' WHERE id = ?1",
        [id],
    );
    assert!(refused.is_err());
}

#[test]
fn excludes_with_a_reason_and_includes_again() {
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Current);
    // Any origin: an imported row's source fields stay as they are.
    let id = f.imported(account, 3, -999);
    assert_eq!(get(&f.db, id).unwrap(), None);

    let excluded = with_batch(&mut f.db, id, ExclusionReason::BankError, None).unwrap();
    assert_eq!(excluded.reason, ExclusionReason::BankError);
    assert_eq!(excluded.note, None);
    // A UTC timestamp in the schema's form.
    assert_eq!(excluded.excluded_at.len(), "2026-11-12T09:00:00.000Z".len());
    assert!(excluded.excluded_at.ends_with('Z'));
    assert_eq!(get(&f.db, id).unwrap(), Some(excluded));

    // The reason can change; a blank note counts as none.
    let changed = with_batch(&mut f.db, id, ExclusionReason::Disputed, Some("   ")).unwrap();
    assert_eq!(
        (changed.reason, changed.note),
        (ExclusionReason::Disputed, None)
    );
    let changed = with_batch(
        &mut f.db,
        id,
        ExclusionReason::Duplicate,
        Some("Also in the OFX"),
    )
    .unwrap();
    assert_eq!(changed.note.as_deref(), Some("Also in the OFX"));

    include_again(&mut f.db, id).unwrap();
    assert_eq!(get(&f.db, id).unwrap(), None);
    let cleared: (Option<String>, Option<String>, Option<String>) =
        f.db.conn()
            .query_row(
                "SELECT excluded_reason, excluded_note, excluded_at FROM \"transaction\" \
             WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
    assert_eq!(cleared, (None, None, None));
    assert!(matches!(
        include_again(&mut f.db, id),
        Err(Error::NotExcluded(missing)) if missing == id
    ));

    let missing = TransactionId::new(99);
    assert!(matches!(
        with_batch(&mut f.db, missing, ExclusionReason::Duplicate, None),
        Err(Error::TransactionNotFound(_))
    ));
    assert!(matches!(
        include_again(&mut f.db, missing),
        Err(Error::TransactionNotFound(_))
    ));
    assert!(matches!(
        get(&f.db, missing),
        Err(Error::TransactionNotFound(_))
    ));
}

#[test]
fn other_needs_a_note_that_errors_never_quote() {
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Cash);
    let id = f.manual(account, 3, -100);
    for note in [None, Some(""), Some(" \n ")] {
        let error = with_batch(&mut f.db, id, ExclusionReason::Other, note).unwrap_err();
        assert!(matches!(error, Error::NoteRequired));
    }
    assert_eq!(get(&f.db, id).unwrap(), None);

    let note = "Paid back by Sam";
    let excluded = with_batch(&mut f.db, id, ExclusionReason::Other, Some(note)).unwrap();
    assert_eq!(excluded.note.as_deref(), Some(note));

    f.lock(account, 5);
    let error = with_batch(&mut f.db, id, ExclusionReason::Duplicate, Some(note)).unwrap_err();
    assert!(!error.to_string().contains("Sam"));
}

#[test]
fn only_duplicate_changes_meet_the_lock() {
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Current);
    let id = f.imported(account, 3, -999);
    let after = f.imported(account, 7, -999);
    f.lock(account, 3);

    let locked = |result: Result<(), Error>| {
        assert!(
            matches!(result, Err(Error::Locked { date, through, .. }) if date == day(3) && through == day(3)),
            "{result:?}"
        );
    };

    // Disputed money really moved, so excluding it in a locked window is
    // fine, and so is including it again.
    with_batch(&mut f.db, id, ExclusionReason::Disputed, None).unwrap();
    include_again(&mut f.db, id).unwrap();
    with_batch(&mut f.db, id, ExclusionReason::Disputed, None).unwrap();
    // Turning it into a duplicate would change the locked balance.
    locked(with_batch(&mut f.db, id, ExclusionReason::Duplicate, None).map(|_| ()));
    assert_eq!(
        get(&f.db, id).unwrap().unwrap().reason,
        ExclusionReason::Disputed
    );
    include_again(&mut f.db, id).unwrap();
    locked(with_batch(&mut f.db, id, ExclusionReason::Duplicate, None).map(|_| ()));
    assert_eq!(get(&f.db, id).unwrap(), None);

    // A duplicate excluded before the lock stays one: its note can change,
    // but including it again or giving it another reason can't.
    f.unlock(account);
    with_batch(&mut f.db, id, ExclusionReason::Duplicate, None).unwrap();
    f.lock(account, 3);
    with_batch(&mut f.db, id, ExclusionReason::Duplicate, Some("same as 7")).unwrap();
    locked(include_again(&mut f.db, id));
    locked(with_batch(&mut f.db, id, ExclusionReason::BankError, None).map(|_| ()));
    assert_eq!(
        get(&f.db, id).unwrap().unwrap().reason,
        ExclusionReason::Duplicate
    );

    // After the lock date nothing is refused.
    with_batch(&mut f.db, after, ExclusionReason::Duplicate, None).unwrap();
    include_again(&mut f.db, after).unwrap();
}

#[test]
fn a_manual_row_counts_in_the_balance_until_excluded_as_a_duplicate() {
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Cash);
    account::add_balance(
        &mut f.db,
        account,
        &EnteredBalance {
            date: day(1),
            balance: gbp(10_000),
            source: EnteredSource::Manual,
            note: None,
        },
    )
    .unwrap();
    let id = f.manual(account, 3, -2_500);
    let passed = CheckResult::Passed { since: day(1) };
    assert_eq!(f.check(account, 5, 7_500), passed);

    for reason in [
        ExclusionReason::BankError,
        ExclusionReason::Disputed,
        ExclusionReason::Other,
    ] {
        with_batch(&mut f.db, id, reason, Some("why")).unwrap();
        assert_eq!(f.check(account, 5, 7_500), passed, "{reason:?}");
    }

    with_batch(&mut f.db, id, ExclusionReason::Duplicate, None).unwrap();
    assert_eq!(f.check(account, 5, 10_000), passed);
    include_again(&mut f.db, id).unwrap();
    assert_eq!(f.check(account, 5, 7_500), passed);

    // Edits and deletes move the balance with them.
    manual::update(
        &mut f.db,
        id,
        &ManualTransaction::new(account, day(3), gbp(-1_000), "Market stall"),
    )
    .unwrap();
    assert_eq!(f.check(account, 5, 9_000), passed);
    manual::delete(&mut f.db, id).unwrap();
    assert_eq!(f.check(account, 5, 10_000), passed);
}

// Excluding with a change batch, and undoing it (SLI-231) --------------------

/// An imported row on day 3 of a current account, with the bank's ID.
fn one_row() -> (Fixture, AccountId, TransactionId) {
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Current);
    let id = f.imported_as(account, 3, -999, Some("tx_3"));
    (f, account, id)
}

/// What the row stores of its exclusion: reason, note and date.
fn stored(db: &Database, id: TransactionId) -> (Option<String>, Option<String>, Option<String>) {
    db.conn()
        .query_row(
            "SELECT excluded_reason, excluded_note, excluded_at FROM \"transaction\" \
             WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
}

/// Sets the row's stored `excluded_at` to SQL expression `at`.
fn store_excluded_at(db: &Database, id: TransactionId, at: &str) {
    db.conn()
        .execute(
            &format!("UPDATE \"transaction\" SET excluded_at = {at} WHERE id = ?1"),
            [id],
        )
        .unwrap();
}

/// Every change batch: ID, kind and status.
fn batches(db: &Database) -> Vec<(i64, String, String)> {
    let mut statement = db
        .conn()
        .prepare("SELECT id, kind, status FROM change_batch ORDER BY id")
        .unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// A batch's items: transaction and field.
fn items(db: &Database, batch: ChangeBatchId) -> Vec<(i64, String)> {
    let mut statement = db
        .conn()
        .prepare("SELECT transaction_id, field FROM change_item WHERE batch_id = ?1 ORDER BY id")
        .unwrap();
    statement
        .query_map([batch], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The change log: transaction, field and batch of each entry, oldest
/// first.
fn log(db: &Database) -> Vec<(i64, String, Option<i64>)> {
    let mut statement = db
        .conn()
        .prepare("SELECT transaction_id, field, batch_id FROM transaction_log ORDER BY id")
        .unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// How many batches, items and log entries there are.
fn written(db: &Database) -> (i64, i64, i64) {
    db.conn()
        .query_row(
            "SELECT (SELECT count(*) FROM change_batch), (SELECT count(*) FROM change_item), \
             (SELECT count(*) FROM transaction_log)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
}

#[test]
fn an_exclude_with_a_batch_is_undone_by_change_undo() {
    let (mut f, _, id) = one_row();
    let logged_before = log(&f.db).len();

    let (excluded, batch) = exclude_with_batch(
        &mut f.db,
        id,
        ExclusionReason::Other,
        Some("Paid back by Sam"),
    )
    .unwrap();
    assert_eq!(get(&f.db, id).unwrap(), Some(excluded));
    assert_eq!(
        batches(&f.db),
        [(batch.get(), "bulk_edit".to_owned(), "applied".to_owned())]
    );
    assert_eq!(items(&f.db, batch), [(id.get(), "exclusion".to_owned())]);

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!(
        (
            summary.restored,
            summary.changed_since,
            summary.transactions
        ),
        (1, 0, 1)
    );
    assert_eq!(stored(&f.db, id), (None, None, None));
    assert_eq!(batches(&f.db)[0].2, "undone");
    // The exclude is logged under its batch, the restore with none.
    assert_eq!(
        log(&f.db)[logged_before..],
        [
            (id.get(), "exclusion".to_owned(), Some(batch.get())),
            (id.get(), "exclusion".to_owned(), None),
        ]
    );
    assert!(matches!(
        change::undo(&mut f.db, batch),
        Err(change::Error::AlreadyUndone(undone)) if undone == batch
    ));
}

#[test]
fn including_again_after_an_exclude_with_a_batch_keeps_it_on_undo() {
    let (mut f, _, id) = one_row();
    let (_, batch) = exclude_with_batch(&mut f.db, id, ExclusionReason::BankError, None).unwrap();
    include_again(&mut f.db, id).unwrap();

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (0, 1));
    assert_eq!(stored(&f.db, id), (None, None, None));
}

#[test]
fn a_later_reason_is_kept_on_undo() {
    let (mut f, _, id) = one_row();
    let (_, batch) = exclude_with_batch(&mut f.db, id, ExclusionReason::BankError, None).unwrap();
    let later = with_batch(
        &mut f.db,
        id,
        ExclusionReason::Disputed,
        Some("card blocked"),
    )
    .unwrap();

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (0, 1));
    assert_eq!(get(&f.db, id).unwrap(), Some(later));
}

#[test]
fn a_later_exclude_for_the_same_reason_and_note_is_kept_on_undo() {
    let (mut f, _, id) = one_row();
    let (first, batch) =
        exclude_with_batch(&mut f.db, id, ExclusionReason::Other, Some("why")).unwrap();
    let (again, second) =
        exclude_with_batch(&mut f.db, id, ExclusionReason::Other, Some("why")).unwrap();
    assert!(again.excluded_at > first.excluded_at);
    assert_ne!(second, batch);

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (0, 1));
    assert_eq!(get(&f.db, id).unwrap(), Some(again));
    // Undoing the later one brings the first back.
    let summary = change::undo(&mut f.db, second).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (1, 0));
    assert_eq!(get(&f.db, id).unwrap(), Some(first));
}

#[test]
fn a_re_exclude_always_records_a_later_excluded_at() {
    let (mut f, _, id) = one_row();
    let same = |db: &mut Database| {
        exclude_with_batch(db, id, ExclusionReason::Disputed, Some("why")).unwrap()
    };
    same(&mut f.db);

    // Far ahead of the clock, as after it went back: one millisecond on,
    // carried into the next year.
    store_excluded_at(&f.db, id, "'2999-12-31T23:59:59.999Z'");
    assert_eq!(same(&mut f.db).0.excluded_at, "3000-01-01T00:00:00.000Z");
    // And on again from there.
    let excluded = with_batch(&mut f.db, id, ExclusionReason::Disputed, Some("why")).unwrap();
    assert_eq!(excluded.excluded_at, "3000-01-01T00:00:00.001Z");

    // A few milliseconds ahead of the clock.
    store_excluded_at(
        &f.db,
        id,
        "strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+0.005 seconds')",
    );
    let ahead = stored(&f.db, id).2.unwrap();
    assert!(same(&mut f.db).0.excluded_at > ahead);

    // From the clock: twenty in a row, each later than the last, each its
    // own batch.
    include_again(&mut f.db, id).unwrap();
    let (first, batch) = same(&mut f.db);
    assert!(first.excluded_at.starts_with("20"), "{}", first.excluded_at);
    let mut last = first.excluded_at;
    let mut seen = vec![batch];
    for _ in 0..20 {
        let (excluded, batch) = same(&mut f.db);
        assert!(
            excluded.excluded_at > last,
            "{} then {last}",
            excluded.excluded_at
        );
        assert!(!seen.contains(&batch));
        last = excluded.excluded_at;
        seen.push(batch);
    }
}

#[test]
fn undoing_an_exclude_with_a_batch_brings_the_previous_exclusion_back() {
    let (mut f, _, id) = one_row();
    let previous = with_batch(
        &mut f.db,
        id,
        ExclusionReason::Disputed,
        Some("card blocked"),
    )
    .unwrap();
    let (_, batch) =
        exclude_with_batch(&mut f.db, id, ExclusionReason::Other, Some("paid back")).unwrap();

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (1, 0));
    assert_eq!(get(&f.db, id).unwrap(), Some(previous));
}

/// A script of excludes on a new database: what each gave, the row's
/// reason, note and whether it has a date after it (`None` for a row that
/// isn't there), and how many change batches there are.
fn exclude_script() -> Vec<String> {
    let (mut f, account, id) = one_row();
    let long = "x".repeat(MAX_EXCLUSION_NOTE_LEN + 1);
    let mut seen = Vec::new();
    let mut call = |f: &mut Fixture, row: TransactionId, reason, note: Option<&str>| {
        let result = with_batch(&mut f.db, row, reason, note)
            .map(|exclusion| (exclusion.reason, exclusion.note, exclusion.superseded_by));
        let after: Option<(Option<String>, Option<String>, bool)> =
            f.db.conn()
                .query_row(
                    "SELECT excluded_reason, excluded_note, excluded_at IS NOT NULL \
                     FROM \"transaction\" WHERE id = ?1",
                    [row],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .unwrap();
        let batches = batches(&f.db).len();
        seen.push(format!("{result:?} -> {after:?}, {batches} batches"));
    };
    call(&mut f, id, ExclusionReason::BankError, None);
    call(&mut f, id, ExclusionReason::Other, None);
    call(&mut f, id, ExclusionReason::Other, Some("  "));
    call(&mut f, id, ExclusionReason::Superseded, None);
    call(&mut f, id, ExclusionReason::Disputed, Some(&long));
    call(&mut f, id, ExclusionReason::Other, Some("paid back"));
    call(
        &mut f,
        TransactionId::new(99),
        ExclusionReason::Duplicate,
        None,
    );
    f.lock(account, 3);
    call(&mut f, id, ExclusionReason::Duplicate, None);
    call(&mut f, id, ExclusionReason::Disputed, Some(" "));
    f.unlock(account);
    // The bank's correction of a row: the same source ID, another amount.
    let superseded = f.imported_as(account, 4, -500, Some("tx_4"));
    f.imported_as(account, 4, -501, Some("tx_4"));
    call(&mut f, superseded, ExclusionReason::Disputed, None);
    seen
}

/// What every exclude stores and refuses, pinned: before the plain exclude
/// was removed (SLI-231) this compared it with [`exclude_with_batch`]; the
/// lines are what both gave. Each refusal leaves the row and the batch
/// count as they were; each exclude adds one batch.
#[test]
fn an_exclude_stores_and_refuses_as_pinned() {
    let script = exclude_script();
    let row = |reason: &str, note: &str| format!("Some((Some(\"{reason}\"), {note}, true))");
    let (bank_error, paid_back) = (
        row("bank_error", "None"),
        row("other", "Some(\"paid back\")"),
    );
    assert_eq!(
        script,
        [
            format!("Ok((BankError, None, None)) -> {bank_error}, 1 batches"),
            format!("Err(NoteRequired) -> {bank_error}, 1 batches"),
            format!("Err(NoteRequired) -> {bank_error}, 1 batches"),
            format!("Err(NotChoosable) -> {bank_error}, 1 batches"),
            format!("Err(NoteTooLong {{ max: 2000 }}) -> {bank_error}, 1 batches"),
            format!("Ok((Other, Some(\"paid back\"), None)) -> {paid_back}, 2 batches"),
            "Err(TransactionNotFound(TransactionId(99))) -> None, 2 batches".to_owned(),
            format!(
                "Err(Locked {{ id: TransactionId(1), date: 2026-11-03, through: 2026-11-03 }}) \
                 -> {paid_back}, 2 batches"
            ),
            format!(
                "Ok((Disputed, None, None)) -> {}, 3 batches",
                row("disputed", "None")
            ),
            format!(
                "Err(Superseded {{ id: TransactionId(2), by: TransactionId(3) }}) -> {}, 3 batches",
                row("superseded", "None")
            ),
        ],
        "{script:#?}"
    );
    for refusal in [
        "NoteRequired",
        "NotChoosable",
        "NoteTooLong {",
        "TransactionNotFound(",
        "Locked {",
        "Superseded {",
    ] {
        assert!(
            script
                .iter()
                .any(|call| call.starts_with(&format!("Err({refusal}"))),
            "{refusal}: {script:#?}"
        );
    }

    // Every exclude logs its entry under its own batch.
    let (mut f, _, id) = one_row();
    for reason in [ExclusionReason::BankError, ExclusionReason::Disputed] {
        let (_, batch) = exclude_with_batch(&mut f.db, id, reason, None).unwrap();
        assert_eq!(log(&f.db).last().unwrap().2, Some(batch.get()));
    }
}

#[test]
fn a_refused_exclude_with_a_batch_writes_nothing() {
    let (mut f, account, id) = one_row();
    let superseded = f.imported_as(account, 5, -500, Some("tx_5"));
    f.imported_as(account, 5, -501, Some("tx_5"));
    assert_eq!(
        get(&f.db, superseded).unwrap().unwrap().reason,
        ExclusionReason::Superseded
    );
    f.lock(account, 3);
    let long = "x".repeat(MAX_EXCLUSION_NOTE_LEN + 1);
    let before = (written(&f.db), stored(&f.db, id), stored(&f.db, superseded));

    for (row, reason, note) in [
        (id, ExclusionReason::Other, None),
        (id, ExclusionReason::Superseded, None),
        (id, ExclusionReason::Disputed, Some(long.as_str())),
        (TransactionId::new(99), ExclusionReason::Duplicate, None),
        (id, ExclusionReason::Duplicate, None),
        (superseded, ExclusionReason::Disputed, None),
    ] {
        let refused = exclude_with_batch(&mut f.db, row, reason, note);
        assert!(refused.is_err(), "{reason:?}");
        assert_eq!(
            (written(&f.db), stored(&f.db, id), stored(&f.db, superseded)),
            before,
            "{reason:?}"
        );
    }
}

#[test]
fn a_duplicate_exclude_with_a_batch_and_its_undo_meet_the_lock() {
    let (mut f, account, id) = one_row();
    f.lock(account, 3);
    let before = written(&f.db);
    assert!(matches!(
        exclude_with_batch(&mut f.db, id, ExclusionReason::Duplicate, None),
        Err(Error::Locked { id: locked, date, through })
            if locked == id && date == day(3) && through == day(3)
    ));
    assert_eq!(written(&f.db), before);
    assert_eq!(get(&f.db, id).unwrap(), None);

    f.unlock(account);
    let (_, batch) = exclude_with_batch(&mut f.db, id, ExclusionReason::Duplicate, None).unwrap();
    f.lock(account, 3);
    assert!(matches!(
        change::undo(&mut f.db, batch),
        Err(change::Error::Locked { transaction, .. }) if transaction == id
    ));
    assert_eq!(
        get(&f.db, id).unwrap().unwrap().reason,
        ExclusionReason::Duplicate
    );
    assert_eq!(batches(&f.db)[0].2, "applied");

    f.unlock(account);
    change::undo(&mut f.db, batch).unwrap();
    assert_eq!(get(&f.db, id).unwrap(), None);
}

/// A file with the bank's correction of the [`one_row`] row: the same
/// source ID, another amount.
fn correction_of_one_row(f: &Fixture, account: AccountId) -> import::ImportPreview {
    let mut line = StatementLine::new(day(3), gbp(-998), "Card payment");
    line.external_id = Some("tx_3".to_owned());
    let mut statement = Statement::new(SourceFormat::Csv, Currency::GBP);
    statement.push(SourceLocation::Line(2), Ok(line));
    import::preview(&f.db, account, "statement.csv", statement).unwrap()
}

#[test]
fn a_correction_waits_until_an_exclude_with_a_batch_is_undone() {
    let (mut f, account, id) = one_row();
    let (excluded, batch) =
        exclude_with_batch(&mut f.db, id, ExclusionReason::BankError, None).unwrap();

    // An excluded row can't be superseded: the import flags its correction.
    let preview = correction_of_one_row(&f, account);
    assert_eq!(
        preview
            .rows()
            .map(|row| row.outcome.clone())
            .collect::<Vec<_>>(),
        [RowOutcome::Flagged(Flag::SourceIdConflict {
            existing: id,
            blocked: CorrectionBlocked::Excluded,
        })]
    );
    assert_eq!(get(&f.db, id).unwrap(), Some(excluded));

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (1, 0));
    // Included again, it takes the correction.
    let correction = f.imported_as(account, 3, -998, Some("tx_3"));
    let superseded = get(&f.db, id).unwrap().unwrap();
    assert_eq!(
        (superseded.reason, superseded.superseded_by),
        (ExclusionReason::Superseded, Some(correction))
    );
}

#[test]
fn a_row_superseded_since_is_kept_on_undo() {
    let (mut f, account, id) = one_row();
    let (_, batch) = exclude_with_batch(&mut f.db, id, ExclusionReason::BankError, None).unwrap();
    include_again(&mut f.db, id).unwrap();
    let correction = f.imported_as(account, 3, -998, Some("tx_3"));
    let superseded = get(&f.db, id).unwrap().unwrap();
    assert_eq!(
        (superseded.reason, superseded.superseded_by),
        (ExclusionReason::Superseded, Some(correction))
    );

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!((summary.restored, summary.changed_since), (0, 1));
    assert_eq!(summary.batch.status, change::BatchStatus::Undone);
    assert_eq!(get(&f.db, id).unwrap(), Some(superseded));
}

#[test]
fn undoing_the_exclude_of_a_deleted_row_restores_nothing() {
    let mut f = Fixture::new();
    let account = f.account(AccountKind::Cash);
    let id = f.manual(account, 3, -100);
    let (_, batch) = exclude_with_batch(&mut f.db, id, ExclusionReason::BankError, None).unwrap();
    manual::delete(&mut f.db, id).unwrap();
    // Removing the row takes its items; the batch stays.
    assert!(change::items(&f.db, batch).unwrap().is_empty());

    let summary = change::undo(&mut f.db, batch).unwrap();
    assert_eq!(
        (
            summary.restored,
            summary.changed_since,
            summary.transactions
        ),
        (0, 0, 0)
    );
    assert_eq!(
        batches(&f.db),
        [(batch.get(), "bulk_edit".to_owned(), "undone".to_owned())]
    );
    assert!(matches!(
        change::undo(&mut f.db, batch),
        Err(change::Error::AlreadyUndone(undone)) if undone == batch
    ));
}

#[test]
fn a_change_batch_error_maps_to_this_modules_own() {
    let id = TransactionId::new(7);
    assert!(matches!(
        from_change(change::Error::TransactionNotFound(id)),
        Error::TransactionNotFound(missing) if missing == id
    ));
    assert!(matches!(
        from_change(change::Error::Locked {
            transaction: id,
            date: day(3),
            through: day(5),
        }),
        Error::Locked { id: locked, date, through }
            if locked == id && date == day(3) && through == day(5)
    ));
    assert!(matches!(
        from_change(change::Error::Database(
            rusqlite::Error::QueryReturnedNoRows
        )),
        Error::Database(rusqlite::Error::QueryReturnedNoRows)
    ));

    // The rest keep their own error, named as the batch's.
    let batch = ChangeBatchId::new(4);
    let error = from_change(change::Error::AlreadyUndone(batch));
    assert!(matches!(
        &error,
        Error::Change(change::Error::AlreadyUndone(undone)) if *undone == batch
    ));
    assert!(
        error
            .to_string()
            .starts_with("recording the exclusion's change batch failed: "),
        "{error}"
    );
    assert!(matches!(
        from_change(change::Error::NoteRequired),
        Error::Change(change::Error::NoteRequired)
    ));
}

#[test]
fn an_exclusions_debug_shows_the_notes_length_only() {
    let exclusion = Exclusion {
        reason: ExclusionReason::Other,
        note: Some("Paid back by Sam".to_owned()),
        excluded_at: "2026-11-12T09:00:00.000Z".to_owned(),
        superseded_by: None,
    };
    let debug = format!("{exclusion:?}");
    assert!(!debug.contains("Sam"), "{debug}");
    assert!(debug.contains("note_len: Some(16)"), "{debug}");
}

#[test]
fn the_last_excluded_at_falls_back_to_now() {
    let (mut f, _, id) = one_row();
    with_batch(&mut f.db, id, ExclusionReason::Disputed, None).unwrap();
    store_excluded_at(&f.db, id, "'9999-12-31T23:59:59.999Z'");

    let (excluded, _) = exclude_with_batch(&mut f.db, id, ExclusionReason::Disputed, None).unwrap();
    assert!(
        excluded.excluded_at.starts_with("20"),
        "{}",
        excluded.excluded_at
    );
}

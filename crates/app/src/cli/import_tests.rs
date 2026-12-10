//! `orre import` and the bank's corrections (R.4): the preview lists them,
//! `--yes` accepts them like flagged rows and a mismatch, and the summary
//! says what each stored row kept back. Runs against a scratch database and
//! the synthetic `fixtures/ofx/corrections-*.ofx`.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};

use orre_core::account::{self, AccountKind, NewAccount};
use orre_core::db::Database;
use orre_core::id::TransactionId;
use orre_core::import::Confirmations;
use orre_core::money::{Currency, Money};
use orre_core::split::SplitLine;
use orre_import::preset::Presets;
use tempfile::TempDir;

use super::*;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/ofx")
        .join(name)
}

/// A scratch database with one GBP current account that has imported
/// `corrections-first.ofx` (transactions 1 to 4).
struct Scratch {
    _dir: TempDir,
    db: Database,
    presets: Presets,
}

impl Scratch {
    fn new() -> Scratch {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Database::open(&dir.path().join("orre.db")).unwrap();
        account::create(
            &mut db,
            &NewAccount::new("Current", AccountKind::Current, Currency::GBP),
        )
        .unwrap();
        let mut scratch = Scratch {
            _dir: dir,
            db,
            presets: Presets::bundled().unwrap(),
        };
        scratch
            .import("corrections-first.ofx", false, false)
            .unwrap();
        scratch
    }

    fn import(&mut self, file: &str, dry_run: bool, yes: bool) -> Result<String, String> {
        self.import_path(fixture(file), dry_run, yes)
    }

    fn import_path(&mut self, file: PathBuf, dry_run: bool, yes: bool) -> Result<String, String> {
        let args = ImportArgs {
            file,
            account: None,
            preset: None,
            statement: None,
            dry_run,
            yes,
        };
        let mut out = Vec::new();
        let result = run(&mut self.db, &self.presets, &args, &mut out);
        let out = String::from_utf8(out).unwrap();
        result.map(|()| out).map_err(|error| format!("{error:#}"))
    }
}

const NEXT: &str = "corrections-next.ofx";

/// `corrections-first.ofx` with every row moved two months on: the same
/// bank IDs on dates too far from the stored rows' to be the bank's
/// corrections, so each row is flagged as an ID conflict (SLI-68).
fn moved_on(dir: &Path) -> PathBuf {
    let first = std::fs::read_to_string(fixture("corrections-first.ofx")).unwrap();
    let moved = first.replace("<DTPOSTED>202611", "<DTPOSTED>202701");
    assert_ne!(moved, first);
    let path = dir.join("corrections-moved.ofx");
    std::fs::write(&path, moved).unwrap();
    path
}

#[test]
fn id_conflicts_are_not_called_already_imported() {
    let mut scratch = Scratch::new();
    let moved = moved_on(scratch._dir.path());

    let out = scratch.import_path(moved.clone(), true, false).unwrap();
    assert!(
        out.contains("Rows:      0 new, 0 already imported, 4 flagged\n"),
        "{out}"
    );
    assert!(!out.contains("already has every row"), "{out}");

    let out = scratch.import_path(moved, false, false).unwrap();
    assert!(!out.contains("already has every row"), "{out}");
    assert!(
        out.ends_with(
            "Nothing new to import: 4 rows have the same ID as existing transactions but a \
             different date or amount.\n"
        ),
        "{out}"
    );
}

#[test]
fn corrections_are_listed_and_need_yes() {
    let mut scratch = Scratch::new();

    let out = scratch.import(NEXT, true, false).unwrap();
    assert!(
        out.contains("Rows:      1 new, 1 already imported, 0 flagged, 3 corrections\n"),
        "{out}"
    );
    assert!(
        out.contains(
            "Corrections (the bank's new version of a stored row, which is excluded as \
             superseded):\n  \
             entry 1: replaces transaction 1 (2026-11-05, -40.00 GBP)\n  \
             entry 2: replaces transaction 2 (2026-11-06, -1.00 GBP)\n  \
             entry 3: replaces transaction 3 (2026-11-07, -12.50 GBP)\n"
        ),
        "{out}"
    );
    assert!(
        out.ends_with(
            "Importing it needs --yes to accept the bank's corrections of stored rows.\n"
        ),
        "{out}"
    );

    let error = scratch.import(NEXT, false, false).unwrap_err();
    assert!(
        error.starts_with(
            "not imported: the import has the bank's corrections of stored rows (listed above)"
        ),
        "{error}"
    );
    assert!(
        error.ends_with(
            "each correction replaces its stored row, which stays excluded as superseded until \
             the import is undone"
        ),
        "{error}"
    );

    let out = scratch.import(NEXT, false, true).unwrap();
    assert!(
        out.contains("as batch 2: 4 transactions, 1 balance, 0 flags.\n"),
        "{out}"
    );
    assert!(
        out.contains(
            "Corrections: 3 stored rows replaced by the bank's new version, excluded as \
             superseded.\n"
        ),
        "{out}"
    );
    // Accepted, the file is in: importing it again changes nothing.
    let out = scratch.import(NEXT, false, false).unwrap();
    assert!(out.contains("Nothing new to import"), "{out}");
}

#[test]
fn what_a_stored_row_keeps_back_is_said_before_and_after() {
    let mut scratch = Scratch::new();
    let gbp = |minor| Money::new(minor, Currency::GBP);
    let line = |minor| SplitLine {
        amount: gbp(minor),
        category: None,
        my_share: None,
        share_label: None,
        user_note: None,
    };
    orre_core::edit::set_split(
        &mut scratch.db,
        TransactionId::new(1),
        &[line(-2_500), line(-1_500)],
    )
    .unwrap();

    let out = scratch.import(NEXT, true, false).unwrap();
    assert!(
        out.contains(
            "  entry 1: replaces transaction 1 (2026-11-05, -40.00 GBP)\n    \
             its split stays on transaction 1: the new amount doesn't fit\n"
        ),
        "{out}"
    );
    let out = scratch.import(NEXT, false, true).unwrap();
    assert!(
        out.contains("  transaction 1 keeps its split, which transaction 5 couldn't take\n"),
        "{out}"
    );
}

#[test]
fn yes_names_everything_it_accepts() {
    let all = Confirmations {
        flagged_rows: true,
        balance_mismatch: true,
        corrections: true,
    };
    assert_eq!(
        accepting(all),
        "flagged rows, a balance mismatch and the bank's corrections of stored rows"
    );
    assert_eq!(
        accepting(Confirmations {
            corrections: false,
            ..all
        }),
        "flagged rows and a balance mismatch"
    );
    assert_eq!(
        accepting(Confirmations {
            flagged_rows: false,
            corrections: false,
            ..all
        }),
        "a balance mismatch"
    );
    assert_eq!(
        yes_explained(Confirmations {
            corrections: false,
            ..all
        }),
        "the flagged rows stay out and are recorded with the import, and the mismatch stays \
         flagged on the account"
    );
    assert_eq!(
        yes_explained(all),
        "the flagged rows stay out and are recorded with the import, the mismatch stays \
         flagged on the account, and each correction replaces its stored row, which stays \
         excluded as superseded until the import is undone"
    );
    assert!(needs_any(Confirmations {
        corrections: true,
        ..Confirmations::default()
    }));
}

/// A file for an account number the account hasn't had (R.13): the preview
/// and `--dry-run` warn, naming the account the number belongs to; importing
/// anyway is allowed and teaches the account the number. A file whose
/// number the account has had, or one with no history, doesn't warn.
#[test]
fn a_file_for_another_account_is_warned_about() {
    let mut scratch = Scratch::new();
    account::create(
        &mut scratch.db,
        &NewAccount::new("Savings", AccountKind::Savings, Currency::GBP),
    )
    .unwrap();
    // `multi-statement.ofx` statements 2 and 1: the second is Savings'.
    let mut import = |account: &str, statement: usize, dry_run: bool| {
        let args = ImportArgs {
            file: fixture("multi-statement.ofx"),
            account: Some(account.to_owned()),
            preset: None,
            statement: NonZeroUsize::new(statement),
            dry_run,
            yes: true,
        };
        let mut out = Vec::new();
        run(&mut scratch.db, &scratch.presets, &args, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    };
    // Savings has no history, and Current's own file isn't a stranger.
    assert!(!import("Savings", 2, true).contains("Warning:"));
    import("Savings", 2, false);

    let out = import("Current", 2, true);
    assert!(
        out.contains(
            "Warning:   This file looks like it's from Savings (account 2): its account number \
             isn't one Current has had before."
        ),
        "{out}"
    );
    assert!(out.contains("Dry run: nothing was written."), "{out}");
    // The number is never printed, in any spelling.
    assert!(!out.contains("2222"), "{out}");

    // Importing anyway is allowed; afterwards Current knows the number.
    let out = import("Current", 2, false);
    assert!(out.contains("Warning:"), "{out}");
    assert!(out.contains("Imported multi-statement.ofx"), "{out}");
    assert!(!import("Current", 2, true).contains("Warning:"));
}

/// `orre undo-import` says what happens to the rows a correction
/// replaced: undoing the correcting import brings them back, and undoing
/// the earlier one takes them with it while the corrections stay.
#[test]
fn undo_says_what_happens_to_corrected_rows() {
    let mut scratch = Scratch::new();
    scratch.import(NEXT, false, true).unwrap();
    let undo = |db: &mut Database, batch: i64| {
        let args = super::super::UndoImportArgs { batch, yes: false };
        let mut out = Vec::new();
        super::super::undo::run(db, &args, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    };

    let out = undo(&mut scratch.db, 2);
    assert!(
        out.contains(
            "3 earlier transactions replaced by this import's corrections come back as they \
             were.\n"
        ),
        "{out}"
    );
    let out = undo(&mut scratch.db, 1);
    assert!(
        out.contains(
            "3 rows a later import corrected go too; the corrections stay as ordinary \
             transactions.\n"
        ),
        "{out}"
    );
}

/// The books an import can change, read back for before-and-after
/// comparison: the schema version, every `setting` row, every table in
/// `sqlite_master` (its row count and a hash of every row, so an edit of an
/// existing row shows), and every file in the database's directory (its
/// size and a hash of its bytes, the WAL included). Hashed per table and
/// per file, so a failing comparison names what changed. Test-only:
/// SLI-168 extends it with the origin stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BooksSnapshot {
    schema_version: i64,
    settings: Vec<(String, String)>,
    tables: BTreeMap<String, Digest>,
    files: BTreeMap<String, Digest>,
}

/// A table's rows or a file's bytes: how many, and their hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Digest {
    len: u64,
    hash: u64,
}

impl BooksSnapshot {
    /// How many rows `table` has.
    fn rows(&self, table: &str) -> u64 {
        self.tables[table].len
    }
}

fn books_snapshot(db: &Database) -> BooksSnapshot {
    let conn = rusqlite::Connection::open(db.path()).unwrap();
    let settings = conn
        .prepare("SELECT key, value FROM setting ORDER BY key")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let schema: Vec<(String, String)> = conn
        .prepare("SELECT name, coalesce(sql, '') FROM sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut tables = BTreeMap::new();
    for (name, sql) in schema {
        let quoted = format!("\"{}\"", name.replace('"', "\"\""));
        let width = conn
            .prepare(&format!("SELECT * FROM {quoted}"))
            .unwrap()
            .column_count();
        // A WITHOUT ROWID table (`setting`) has no rowid: every column orders it.
        let order = if sql.to_ascii_uppercase().contains("WITHOUT ROWID") {
            (1..=width)
                .map(|column| column.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            "rowid".to_owned()
        };
        let mut statement = conn
            .prepare(&format!("SELECT * FROM {quoted} ORDER BY {order}"))
            .unwrap();
        let mut rows = statement.query([]).unwrap();
        let (mut len, mut hasher) = (0, DefaultHasher::new());
        while let Some(row) = rows.next().unwrap() {
            for column in 0..width {
                let value: rusqlite::types::Value = row.get(column).unwrap();
                format!("{value:?}").hash(&mut hasher);
            }
            len += 1;
        }
        let hash = hasher.finish();
        tables.insert(name, Digest { len, hash });
    }
    let mut files = BTreeMap::new();
    let dir = db.path().parent().unwrap();
    list_files(dir, dir, &mut files);
    BooksSnapshot {
        schema_version: db.schema_version().unwrap(),
        settings,
        tables,
        files,
    }
}

/// Every file under `dir`, by its path from `root`.
fn list_files(root: &Path, dir: &Path, out: &mut BTreeMap<String, Digest>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            list_files(root, &path, out);
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let name = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let len = bytes.len() as u64;
        out.insert(
            name,
            Digest {
                len,
                hash: hasher.finish(),
            },
        );
    }
}

impl Scratch {
    /// A scratch database with one GBP current account and nothing imported.
    fn bare() -> Scratch {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Database::open(&dir.path().join("orre.db")).unwrap();
        account::create(
            &mut db,
            &NewAccount::new("Current", AccountKind::Current, Currency::GBP),
        )
        .unwrap();
        Scratch {
            _dir: dir,
            db,
            presets: Presets::bundled().unwrap(),
        }
    }

    /// Writes `bytes` to `name` in the scratch directory.
    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self._dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

const MONZO_HEADER: &str = "Transaction ID,Date,Time,Type,Name,Emoji,Category,Amount,Currency,\
    Local amount,Local currency,Notes and #tags,Address,Receipt,Description,Category split,\
    Money Out,Money In\n";

/// SLI-93: a CSV with only its header row has no rows to import; it isn't
/// a file the account already has.
#[test]
fn a_header_only_csv_reports_no_rows() {
    let mut scratch = Scratch::new();
    let path = scratch.write("header-only.csv", MONZO_HEADER.as_bytes());
    let before = books_snapshot(&scratch.db);

    let out = scratch.import_path(path, false, false).unwrap();

    assert!(
        out.ends_with("\nThe file has no rows to import.\n"),
        "{out}"
    );
    assert!(!out.contains("already has every row"), "{out}");
    assert_eq!(books_snapshot(&scratch.db), before);
}

#[test]
fn a_header_only_csv_with_dry_run_writes_nothing_and_does_not_say_every_row() {
    let mut scratch = Scratch::new();
    let path = scratch.write("header-only.csv", MONZO_HEADER.as_bytes());
    let before = books_snapshot(&scratch.db);

    let out = scratch.import_path(path, true, false).unwrap();

    assert!(out.ends_with("Dry run: nothing was written.\n"), "{out}");
    assert!(!out.contains("already has every row"), "{out}");
    assert_eq!(books_snapshot(&scratch.db), before);
}

/// SLI-167: an image named as a CSV is an error and writes nothing.
#[test]
fn a_refused_binary_import_leaves_the_books_identical() {
    let mut scratch = Scratch::new();
    let path = scratch.write("statement.csv", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    let before = books_snapshot(&scratch.db);
    let args = ImportArgs {
        file: path,
        account: None,
        preset: Some("uk-monzo".to_owned()),
        statement: None,
        dry_run: false,
        yes: true,
    };

    let result = run(&mut scratch.db, &scratch.presets, &args, &mut Vec::new());

    assert!(result.is_err());
    assert_eq!(books_snapshot(&scratch.db), before);
}

/// A CSV states no account number, so a successful import adds rows and a
/// batch but leaves the schema and every setting as they were.
#[test]
fn a_successful_csv_import_keeps_the_books_stamp() {
    let mut scratch = Scratch::new();
    let before = books_snapshot(&scratch.db);
    let monzo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/presets/uk/monzo.csv");

    scratch.import_path(monzo, false, true).unwrap();

    let after = books_snapshot(&scratch.db);
    assert_eq!(after.schema_version, before.schema_version);
    assert_eq!(after.settings, before.settings);
    assert_eq!(after.rows("import_batch"), before.rows("import_batch") + 1);
    assert!(after.rows("transaction") > before.rows("transaction"));
}

/// An OFX file that states its account number adds the source-identity key
/// on its first import, and no other setting.
#[test]
fn a_successful_ofx_import_adds_only_the_account_key() {
    let mut scratch = Scratch::bare();
    let before = books_snapshot(&scratch.db);
    assert!(
        before
            .settings
            .iter()
            .all(|(key, _)| key != orre_core::setting::IMPORT_ACCOUNT_KEY)
    );

    scratch.import("bank-sgml.ofx", false, true).unwrap();

    let after = books_snapshot(&scratch.db);
    assert_eq!(after.schema_version, before.schema_version);
    let added: Vec<&str> = after
        .settings
        .iter()
        .filter(|row| !before.settings.contains(row))
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(added, [orre_core::setting::IMPORT_ACCOUNT_KEY]);
    assert!(
        before
            .settings
            .iter()
            .all(|row| after.settings.contains(row))
    );
    assert_eq!(after.rows("import_batch"), before.rows("import_batch") + 1);
}

/// A file with a balance and no rows has something to write, so it keeps
/// today's path: imported once, then nothing new.
#[test]
fn a_balance_only_file_keeps_todays_path() {
    let mut scratch = Scratch::bare();
    let ofx = std::fs::read(fixture("bank-sgml.ofx")).unwrap();
    let at = |tag: &[u8]| ofx.windows(tag.len()).position(|w| w == tag);
    let start = at(b"<STMTTRN>").unwrap();
    let end = ofx.windows(10).rposition(|w| w == b"</STMTTRN>").unwrap() + 10;
    let balance_only = [&ofx[..start], &ofx[end..]].concat();
    assert!(at(b"<LEDGERBAL>").is_some_and(|i| i > end));
    let path = scratch.write("balance-only.ofx", &balance_only);

    let out = scratch.import_path(path.clone(), false, true).unwrap();
    assert!(!out.contains("no rows to import"), "{out}");
    assert!(out.contains("0 transactions"), "{out}");

    let out = scratch.import_path(path, false, true).unwrap();
    assert!(!out.contains("no rows to import"), "{out}");
    assert!(
        out.ends_with(
            "Nothing new to import: the account already has every row and balance in this file.\n"
        ),
        "{out}"
    );
}

/// SLI-167: `orre import` refuses a file that can't be a statement as the
/// import dialog does, with or without a preset, and writes nothing.
#[test]
fn a_refused_binary_import_says_why_as_the_dialog_does() {
    let mut scratch = Scratch::new();
    let files: [&[u8]; 2] = [
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
        &[0x12, 0x00, 0x34, 0x00, 0x00, 0x56],
    ];
    for bytes in files {
        let path = scratch.write("statement.csv", bytes);
        let before = books_snapshot(&scratch.db);
        for preset in [None, Some("uk-monzo".to_owned())] {
            let args = ImportArgs {
                file: path.clone(),
                account: None,
                preset,
                statement: None,
                dry_run: false,
                yes: true,
            };
            let error = run(&mut scratch.db, &scratch.presets, &args, &mut Vec::new())
                .map_err(|error| format!("{error:#}"))
                .unwrap_err();
            assert_eq!(
                error,
                "Orre imports CSV, OFX and QFX files, and statement.csv isn't one it can read."
            );
            assert_eq!(books_snapshot(&scratch.db), before);
        }
    }
}

/// An OFX file with no transactions and no balance has no rows to import,
/// as a CSV of only its header has.
#[test]
fn an_empty_ofx_reports_no_rows() {
    let mut scratch = Scratch::new();
    let mut ofx = std::fs::read(fixture("bank-sgml.ofx")).unwrap();
    let cut = |ofx: &mut Vec<u8>, open: &[u8], close: &[u8]| {
        let at = |tag: &[u8], ofx: &[u8]| ofx.windows(tag.len()).position(|w| w == tag);
        let start = at(open, ofx).unwrap();
        let end = ofx.windows(close.len()).rposition(|w| w == close).unwrap() + close.len();
        ofx.drain(start..end);
        assert!(at(open, ofx).is_none());
    };
    cut(&mut ofx, b"<STMTTRN>", b"</STMTTRN>");
    cut(&mut ofx, b"<LEDGERBAL>", b"</LEDGERBAL>");
    cut(&mut ofx, b"<AVAILBAL>", b"</AVAILBAL>");
    let path = scratch.write("empty.ofx", &ofx);
    let before = books_snapshot(&scratch.db);

    let out = scratch.import_path(path, false, false).unwrap();

    assert!(out.contains("Balances:  none in the file\n"), "{out}");
    assert!(
        out.ends_with("\nThe file has no rows to import.\n"),
        "{out}"
    );
    assert!(!out.contains("already has every row"), "{out}");
    assert_eq!(books_snapshot(&scratch.db), before);
}

/// The books snapshot is stable when nothing is written, and notices an
/// edit of an existing row (which leaves every count and setting as it
/// was), a row in another table, and a stray file beside the database.
#[test]
fn the_books_snapshot_notices_a_write() {
    let scratch = Scratch::new();
    let first = books_snapshot(&scratch.db);
    assert_eq!(
        books_snapshot(&scratch.db),
        first,
        "a no-op changes nothing"
    );
    for table in [
        "transaction",
        "setting",
        "sqlite_sequence",
        "transaction_text",
    ] {
        assert!(first.tables.contains_key(table), "{table}");
    }
    for file in ["orre.db", "orre.db-wal", "orre.db-shm"] {
        assert!(first.files.contains_key(file), "{file}");
    }

    let conn = rusqlite::Connection::open(scratch.db.path()).unwrap();
    let edited = conn
        .execute(
            "UPDATE \"transaction\" SET merchant_display = 'EXAMPLE EDIT' \
             WHERE id = (SELECT min(id) FROM \"transaction\")",
            [],
        )
        .unwrap();
    assert_eq!(edited, 1);
    let after_edit = books_snapshot(&scratch.db);
    assert_ne!(after_edit, first, "an edit of an existing row");

    conn.execute(
        "INSERT INTO category (key, label) VALUES ('example_test', 'Example')",
        [],
    )
    .unwrap();
    let after_insert = books_snapshot(&scratch.db);
    assert_ne!(after_insert, after_edit, "a row in another table");

    scratch.write("stray.tmp", b"x");
    assert_ne!(books_snapshot(&scratch.db), after_insert, "a stray file");
}

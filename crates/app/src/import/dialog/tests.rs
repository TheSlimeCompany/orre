//! UI integration tests for the Import dialog: the shell and the dialog in
//! a headless window, against a scratch database through
//! [`ImportStore`], as `orre` runs them. Only synthetic fixtures.

use std::path::Path;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use orre_core::account::{self, AccountKind, NewAccount};
use orre_core::db::Database;
use orre_core::import::{self as core_import, BatchStatus};
use tempfile::TempDir;

use super::*;
use crate::accounts::Accounts;
use crate::import::ImportNotice;
use crate::shell::{ImportStatement, ShellView, View};

/// A scratch database with one current account using Monzo's preset.
struct Scratch {
    _dir: TempDir,
    path: PathBuf,
    account: AccountId,
}

impl Scratch {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("orre.db");
        let mut db = Database::open(&path).unwrap();
        let mut new = NewAccount::new("Current account", AccountKind::Current, Currency::GBP);
        new.preset = Some("uk-monzo".to_owned());
        let account = account::create(&mut db, &new).unwrap();
        Self {
            _dir: dir,
            path,
            account,
        }
    }

    fn batches(&self) -> Vec<core_import::BatchInfo> {
        core_import::batches(&Database::open(&self.path).unwrap(), self.account).unwrap()
    }
}

fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path)
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    scratch: &Scratch,
) -> (Entity<ShellView>, &'a mut VisualTestContext) {
    open_database(cx, &scratch.path)
}

/// The shell importing into the database at `path`.
fn open_database<'a>(
    cx: &'a mut TestAppContext,
    path: &Path,
) -> (Entity<ShellView>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        crate::shell::init(cx);
    });
    let store = ImportStore::new(path.to_owned());
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let accounts = cx.new(|_| Accounts::fixture(crate::accounts::fixture::accounts()));
        let mut shell = ShellView::with_accounts(View::Transactions, accounts, window, cx);
        shell.import_into(store, cx);
        shell
    });
    redraw(cx);
    (shell, cx)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn shows(id: &str, cx: &mut VisualTestContext) -> bool {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(move |window, _| window.try_find(id).is_some())
}

fn click(id: &str, cx: &mut VisualTestContext) {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(move |window, cx| window.click(id, cx));
    redraw(cx);
}

fn dialog_of(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> Entity<ImportDialog> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .dialog()
            .cloned()
            .expect("a dialog is open")
            .downcast::<ImportDialog>()
            .expect("the Import dialog")
    })
}

#[gpui_kit::test]
fn a_monzo_export_is_imported_and_undone(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, cx) = open(cx, &scratch);

    // ⌘I opens the dialog on its File step.
    cx.update(|window, cx| window.dispatch_action(Box::new(ImportStatement), cx));
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).step()), Step::File);
    assert!(shows("import-choose-file", cx));

    // A file, as dropped on the window: read in the background, then Map.
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("presets/uk/monzo.csv")), window, cx)
    });
    redraw(cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::Map);
        let session = dialog.session().unwrap();
        assert_eq!(session.preset_id(), Some("uk-monzo"));
        assert_eq!(session.account_id(), Some(scratch.account));
    });
    assert!(shows("import-review", cx));

    click("import-review", cx);
    let new = cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::Review);
        let review = dialog.review().unwrap();
        assert!(review.after.is_some(), "the rehearsal ran");
        review.preview.counts().new
    });
    assert!(new > 0);
    assert!(
        scratch.batches().is_empty(),
        "nothing written before Import"
    );

    click("import-commit", cx);
    assert!(
        cx.update(|_, cx| shell.read(cx).dialog().is_none()),
        "closed"
    );
    let batches = scratch.batches();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].status, BatchStatus::Committed);
    assert_eq!(batches[0].preset_id.as_deref(), Some("uk-monzo"));
    let imports = cx.update(|_, cx| shell.read(cx).imports().clone());
    assert!(matches!(
        cx.update(|_, cx| imports.read(cx).notice().cloned()),
        Some(ImportNotice::Imported { .. })
    ));

    // Every write announced to the shell, once: a double click on Undo
    // starts one undo (review of LU.5).
    let writes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _counting = cx.update(|_, cx| {
        let writes = writes.clone();
        cx.subscribe(&imports, move |_, write: &crate::import::ImportWrite, _| {
            writes.borrow_mut().push(*write)
        })
    });
    cx.update(|_, cx| {
        imports.update(cx, |imports, cx| {
            imports.undo(cx);
            imports.undo(cx);
        })
    });
    redraw(cx);
    assert_eq!(*writes.borrow(), [crate::import::ImportWrite::Started]);
    assert_eq!(scratch.batches()[0].status, BatchStatus::Undone);
    assert!(matches!(
        cx.update(|_, cx| imports.read(cx).notice().cloned()),
        Some(ImportNotice::Undone { .. })
    ));
}

#[gpui_kit::test]
fn a_new_layout_is_mapped_saved_as_a_preset_and_recognised_next_time(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, cx) = open(cx, &scratch);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("csv/signed-amount.csv")), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);

    // No preset recognises it, and its dates read both ways.
    let blocked = cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.session().unwrap().preset_id(), None);
        dialog.review_blocker()
    });
    assert_eq!(blocked.as_deref(), Some("Choose the date format."));
    dialog.update(cx, |dialog, cx| {
        dialog.choose(Pick::Format, &"%d/%m/%Y".into(), cx)
    });
    assert_eq!(cx.update(|_, cx| dialog.read(cx).review_blocker()), None);

    // Save as preset…: named, saved in the data dir, set on the account.
    click("import-save-as-preset", cx);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.set_preset_name("Example Bank", window, cx)
    });
    redraw(cx);
    click("import-save-preset", cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert!(!dialog.saving, "{:?}", dialog.save_problem);
        assert_eq!(
            dialog.session().unwrap().preset_id(),
            Some("uk-example-bank")
        );
    });
    let saved = orre_core::paths::presets_dir(&scratch.path).join("uk/example-bank.toml");
    assert!(saved.is_file());
    let account = account::list(&Database::open(&scratch.path).unwrap())
        .unwrap()
        .into_iter()
        .find(|a| a.id == scratch.account)
        .unwrap();
    assert_eq!(account.preset.as_deref(), Some("uk-example-bank"));

    // The next import of the same layout is recognised by its header.
    click("import-close", cx);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("csv/signed-amount.csv")), window, cx)
    });
    redraw(cx);
    let again = dialog_of(&shell, cx);
    cx.update(|_, cx| {
        let session = again.read(cx).session().unwrap().clone();
        assert_eq!(session.preset_id(), Some("uk-example-bank"));
        assert_eq!(
            session.csv().unwrap().chosen,
            crate::import::session::Chosen::Header
        );
    });
}

#[gpui_kit::test]
fn a_file_that_isnt_a_statement_stays_on_file(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, cx) = open(cx, &scratch);
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("notes.pdf");
    std::fs::write(&path, b"%PDF-1.7").unwrap();
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(path), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::File);
        assert_eq!(
            dialog.problem().map(|p| p.to_string()).as_deref(),
            Some("Orre imports CSV, OFX and QFX files, and notes.pdf isn't one it can read.")
        );
    });
}

/// SLI-167: an image saved with a CSV name stays on the File step too.
#[gpui_kit::test]
fn an_image_named_as_a_csv_stays_on_file(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, cx) = open(cx, &scratch);
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("statement.csv");
    std::fs::write(&path, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(path), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::File);
        assert_eq!(
            dialog.problem().map(|p| p.to_string()).as_deref(),
            Some("Orre imports CSV, OFX and QFX files, and statement.csv isn't one it can read.")
        );
    });
}

/// The File step's "Reading …" caption shows the file's name inert.
#[test]
fn the_reading_caption_shows_the_name_inert() {
    assert_eq!(reading_caption("statement.csv"), "Reading statement.csv…");
    assert_eq!(
        reading_caption("x\nEvil\u{202E}fdp.exe\x1b[31m.csv"),
        "Reading x Evil\\u{202e}fdp.exe\\u{1b}[31m.csv…"
    );
    assert_eq!(
        reading_caption(&"a".repeat(70)),
        format!("Reading {}……", "a".repeat(64))
    );
}

/// The bank's corrections (R.4): the Review step counts them and says what
/// importing does, its button names them, and pressing it accepts them.
#[gpui_kit::test]
fn the_banks_corrections_are_shown_and_accepted_by_import(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    {
        let mut db = Database::open(&scratch.path).unwrap();
        let file = orre_import::SourceFile::read(&fixture("ofx/corrections-first.ofx")).unwrap();
        let statement =
            orre_import::AnyImporter::import(&orre_import::ofx::OfxImporter::new(), &file).unwrap();
        let preview =
            core_import::preview(&db, scratch.account, "corrections-first.ofx", statement).unwrap();
        core_import::commit(&mut db, &preview, preview.needs_confirmation()).unwrap();
    }
    let (shell, cx) = open(cx, &scratch);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("ofx/corrections-next.ofx")), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    // The only GBP account takes it.
    assert_eq!(
        cx.update(|_, cx| dialog.read(cx).session().unwrap().account_id()),
        Some(scratch.account)
    );
    click("import-review", cx);

    let (counts, label, block) = cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::Review);
        let preview = &dialog.review().unwrap().preview;
        (
            preview.counts(),
            text::primary_label(preview),
            text::corrections(preview).map(|block| text::joined(&block.body)),
        )
    });
    assert_eq!(counts.corrections, 3);
    assert_eq!(label, "Import 1 transaction and 3 corrections");
    assert_eq!(
        block.as_deref(),
        Some(
            "The bank sent a new date or amount for transactions you already have. Importing \
             replaces each: the old ones stay under the Excluded filter as replaced, and what you \
             set (category, notes, tags) moves to the new ones where it fits."
        )
    );

    click("import-commit", cx);
    assert!(
        cx.update(|_, cx| shell.read(cx).dialog().is_none()),
        "closed"
    );
    let batches = scratch.batches();
    assert_eq!(batches.len(), 2);
    assert_eq!(batches[1].status, BatchStatus::Committed);
    let db = Database::open(&scratch.path).unwrap();
    let superseded = (1..=3)
        .filter(|id| {
            orre_core::exclusion::get(&db, orre_core::id::TransactionId::new(*id))
                .unwrap()
                .is_some_and(|exclusion| {
                    exclusion.reason == orre_core::exclusion::ExclusionReason::Superseded
                })
        })
        .count();
    assert_eq!(superseded, 3);
}

/// What the Review step says about a file's account number, for the file
/// opened in the dialog.
fn other_account_block(
    cx: &mut TestAppContext,
    scratch: &Scratch,
    file: &str,
) -> Option<(text::Tone, String, String)> {
    let (shell, cx) = open(cx, scratch);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture(file)), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    click("import-review", cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::Review);
        text::other_account(&dialog.review().unwrap().preview)
            .map(|block| (block.tone, block.title, text::joined(&block.body)))
    })
}

#[gpui_kit::test]
fn a_file_for_another_account_number_is_warned_about_in_review(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    // The account has no hash yet: nothing to compare with.
    assert_eq!(other_account_block(cx, &scratch, "ofx/bank-sgml.ofx"), None);

    // Current has had `multi-statement.ofx`'s first statement.
    {
        let mut db = Database::open(&scratch.path).unwrap();
        let file = orre_import::SourceFile::read(&fixture("ofx/multi-statement.ofx")).unwrap();
        let statement = orre_import::AnyImporter::import(
            &orre_import::ofx::OfxImporter::for_statement(0),
            &file,
        )
        .unwrap();
        let preview =
            core_import::preview(&db, scratch.account, "multi-statement.ofx", statement).unwrap();
        core_import::commit(&mut db, &preview, preview.needs_confirmation()).unwrap();
    }

    let (tone, title, body) = other_account_block(cx, &scratch, "ofx/bank-sgml.ofx")
        .expect("a warning: the file's account number is another");
    assert_eq!(tone, text::Tone::OtherAccount);
    assert_eq!(title, "This file looks like it’s from a different account");
    assert!(
        body.starts_with("Current account has only had files with other account numbers."),
        "{body}"
    );
    for shown in [&title, &body] {
        assert!(!shown.contains("0000"), "no part of the number: {shown}");
    }
}

#[test]
fn the_warning_names_the_account_the_file_belongs_to() {
    let scratch = Scratch::new();
    {
        let mut db = Database::open(&scratch.path).unwrap();
        let savings = account::create(
            &mut db,
            &NewAccount::new("Savings", AccountKind::Savings, Currency::GBP),
        )
        .unwrap();
        let file = orre_import::SourceFile::read(&fixture("ofx/multi-statement.ofx")).unwrap();
        for (account, index) in [(scratch.account, 0), (savings, 1)] {
            let statement = orre_import::AnyImporter::import(
                &orre_import::ofx::OfxImporter::for_statement(index),
                &file,
            )
            .unwrap();
            let preview =
                core_import::preview(&db, account, "multi-statement.ofx", statement).unwrap();
            core_import::commit(&mut db, &preview, preview.needs_confirmation()).unwrap();
        }
        // The savings statement into Current: the warning is the account's
        // name, as the dialog would show it.
        let statement = orre_import::AnyImporter::import(
            &orre_import::ofx::OfxImporter::for_statement(1),
            &file,
        )
        .unwrap();
        let preview =
            core_import::preview(&db, scratch.account, "multi-statement.ofx", statement).unwrap();
        let block = text::other_account(&preview).expect("a warning");
        assert_eq!(block.title, "This file looks like it’s from Savings");

        // An account that has had no file yet is warned only that another
        // account has had this number.
        let spare = account::create(
            &mut db,
            &NewAccount::new("Spare", AccountKind::Current, Currency::GBP),
        )
        .unwrap();
        let statement = orre_import::AnyImporter::import(
            &orre_import::ofx::OfxImporter::for_statement(1),
            &file,
        )
        .unwrap();
        let preview = core_import::preview(&db, spare, "multi-statement.ofx", statement).unwrap();
        let block = text::other_account(&preview).expect("a warning");
        assert_eq!(block.title, "This file looks like it’s from Savings");
        assert!(
            text::joined(&block.body)
                .starts_with("Files with this account number have gone into Savings."),
            "{}",
            text::joined(&block.body)
        );
    }
}

#[gpui_kit::test]
fn the_map_footer_says_why_review_is_disabled_until_it_isnt(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, cx) = open(cx, &scratch);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("csv/signed-amount.csv")), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    assert_eq!(
        cx.update(|_, cx| dialog.read(cx).map_footer()),
        "Choose the date format."
    );
    dialog.update(cx, |dialog, cx| {
        dialog.choose(Pick::Format, &"%d/%m/%Y".into(), cx)
    });
    assert_eq!(
        cx.update(|_, cx| dialog.read(cx).map_footer()),
        "Nothing is saved until you import. A backup is taken first."
    );
}

#[gpui_kit::test]
fn several_files_dropped_on_the_window_say_only_the_first_was_taken(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, cx) = open(cx, &scratch);
    let paths = [
        fixture("csv/signed-amount.csv"),
        fixture("csv/signed-amount.csv"),
        fixture("csv/signed-amount.csv"),
    ];
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import_dropped(&paths, window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    let note = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| dialog.read(cx).dropped_note().map(|note| note.to_string()))
    };
    assert_eq!(
        note(cx).as_deref(),
        Some("Only the first of 3 files was opened. Drop the others one at a time.")
    );

    // On the open dialog too; one file says nothing, and opening it clears
    // the note.
    dialog.update(cx, |dialog, cx| dialog.open_dropped(&paths[..2], cx));
    assert_eq!(
        note(cx).as_deref(),
        Some("Only the first of 2 files was opened. Drop the others one at a time.")
    );
    // A drop while that file is still being read is ignored, and so is
    // the note: it still holds.
    dialog.update(cx, |dialog, cx| dialog.open_dropped(&paths[..1], cx));
    assert_eq!(
        note(cx).as_deref(),
        Some("Only the first of 2 files was opened. Drop the others one at a time.")
    );
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| dialog.read(cx).step),
        Step::Map,
        "the first file was opened"
    );
    dialog.update(cx, |dialog, cx| dialog.open_dropped(&paths[..1], cx));
    assert_eq!(note(cx), None);
}

/// Opens a CSV no preset recognises on a database with the accounts `make`
/// adds, and checks that the Map footer, the statement the preview reads
/// and the Account menu's one row all say why nothing can be imported.
fn nowhere_to_import(
    cx: &mut TestAppContext,
    make: impl FnOnce(&mut Database),
    footer: &str,
    menu_row: &str,
) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    make(&mut Database::open(&path).unwrap());
    let (shell, cx) = open_database(cx, &path);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("csv/signed-amount.csv")), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).step), Step::Map);

    // The footer says it before the date format still to choose.
    assert_eq!(cx.update(|_, cx| dialog.read(cx).map_footer()), footer);
    // A mapping of your own has no account's currency to be read in, and
    // the statement the preview reads says the same.
    let statement = cx.update(|_, cx| {
        dialog
            .read(cx)
            .mapped
            .as_ref()
            .and_then(|mapped| mapped.statement.as_ref().err().cloned())
    });
    assert_eq!(statement.as_deref(), Some(footer));

    // The Account menu, opened, shows its owner's words in one row, not
    // the filter's "No matches", and "New account…" under it.
    click("import-account", cx);
    assert!(shows("option-new-account", cx));
    let row = cx.update(|window, _| window.try_find("menu-empty"));
    let row = row.expect("the Account menu is open and has no accounts");
    assert_eq!(row.label(), Some(menu_row));
    assert_eq!(row.bounds().size.height, size::CONTROL);
}

#[gpui_kit::test]
fn with_no_accounts_at_all_import_says_to_add_one(cx: &mut TestAppContext) {
    nowhere_to_import(
        cx,
        |_| {},
        "There are no accounts yet. Choose New account… in the Account menu.",
        "No accounts yet",
    );
}

#[gpui_kit::test]
fn with_only_accounts_that_cant_take_an_import_import_says_which_to_add(cx: &mut TestAppContext) {
    // A closed current account, its pot (closed with it) and a house.
    nowhere_to_import(
        cx,
        |db| {
            let current = account::create(
                db,
                &NewAccount::new("Old current account", AccountKind::Current, Currency::GBP),
            )
            .unwrap();
            let mut pot = NewAccount::new("Holiday", AccountKind::Pot, Currency::GBP);
            pot.parent = Some(current);
            account::create(db, &pot).unwrap();
            account::create(
                db,
                &NewAccount::new("House", AccountKind::Asset, Currency::GBP),
            )
            .unwrap();
            let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
            account::close::close(db, current, day).unwrap();
        },
        "No account can take an import. Choose New account… in the Account menu.",
        "No accounts to import into",
    );
}

/// The shell importing into the database at `path`, its Accounts panel
/// reading and writing the same database, so "New account…" can add one.
fn open_with_accounts<'a>(
    cx: &'a mut TestAppContext,
    path: &Path,
) -> (Entity<ShellView>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        crate::shell::init(cx);
    });
    let store = ImportStore::new(path.to_owned());
    let accounts_store = crate::accounts::store::AccountStore::new(path.to_owned());
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let accounts = cx.new(|_| Accounts::from_store(accounts_store));
        let mut shell = ShellView::with_accounts(View::Transactions, accounts, window, cx);
        shell.import_into(store, cx);
        shell
    });
    redraw(cx);
    (shell, cx)
}

/// The Import dialog on Map with Monzo's export, over the database at
/// `path`.
fn monzo_on_map<'a>(
    cx: &'a mut TestAppContext,
    path: &Path,
) -> (
    Entity<ShellView>,
    Entity<ImportDialog>,
    &'a mut VisualTestContext,
) {
    let (shell, cx) = open_with_accounts(cx, path);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_import(Some(fixture("presets/uk/monzo.csv")), window, cx)
    });
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).step()), Step::Map);
    (shell, dialog, cx)
}

fn empty_database() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    Database::open(&path).unwrap();
    (dir, path)
}

#[gpui_kit::test]
fn the_account_menu_ends_with_new_account_with_or_without_accounts(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_, _, cx) = monzo_on_map(cx, &scratch.path);
    click("import-account", cx);
    assert!(shows("option-new-account", cx));
    assert!(shows(&format!("option-{}", scratch.account), cx));
}

#[gpui_kit::test]
fn new_account_in_the_menu_opens_the_dialog_started_from_the_file(cx: &mut TestAppContext) {
    let (_dir, path) = empty_database();
    let (_, dialog, cx) = monzo_on_map(cx, &path);
    click("import-account", cx);
    assert!(shows("option-new-account", cx));
    click("option-new-account", cx);

    let inner = cx
        .update(|_, cx| dialog.read(cx).new_account().cloned())
        .expect("New account is open over Import");
    cx.update(|_, cx| {
        let inner = inner.read(cx);
        assert_eq!(inner.currency(), Currency::GBP);
        assert_eq!(inner.kind(), AccountKind::Current);
        let fields = inner.describe(cx).fields;
        assert!(fields.contains(&("Name".to_owned(), String::new())));
        assert!(fields.contains(&("Bank".to_owned(), "Monzo".to_owned())));
        assert_eq!(dialog.read(cx).step(), Step::Map);
    });
    assert!(shows("new-account-add", cx));
}

#[gpui_kit::test]
fn add_account_chooses_it_in_import_and_review_follows(cx: &mut TestAppContext) {
    let (_dir, path) = empty_database();
    let (_, dialog, cx) = monzo_on_map(cx, &path);
    cx.update(|_, cx| assert!(dialog.read(cx).review_blocker().is_some()));
    dialog.update_in(cx, |dialog, window, cx| dialog.open_new_account(window, cx));
    redraw(cx);
    let inner = cx
        .update(|_, cx| dialog.read(cx).new_account().cloned())
        .unwrap();
    inner.update_in(cx, |inner, window, cx| {
        inner.type_name("Monzo current", window, cx);
        inner.submit(window, cx);
    });
    redraw(cx);

    let created = account::list(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].institution.as_deref(), Some("Monzo"));
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert!(dialog.new_account().is_none());
        assert_eq!(dialog.step(), Step::Map);
        assert_eq!(dialog.session().unwrap().account_id(), Some(created[0].id));
        assert_eq!(dialog.review_blocker(), None);
    });
    click("import-review", cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).step()), Step::Review);
}

#[gpui_kit::test]
fn an_added_account_that_cant_take_an_import_is_not_chosen(cx: &mut TestAppContext) {
    let (_dir, path) = empty_database();
    let (_, dialog, cx) = monzo_on_map(cx, &path);
    dialog.update_in(cx, |dialog, window, cx| dialog.open_new_account(window, cx));
    redraw(cx);
    let inner = cx
        .update(|_, cx| dialog.read(cx).new_account().cloned())
        .unwrap();
    // Kind changed to Asset in the dialog: it holds valuations, not rows.
    inner.update_in(cx, |inner, window, cx| {
        let asset = crate::accounts::new_account::NewAccountPrefill {
            currency: None,
            bank: None,
            kind: AccountKind::Asset,
            caption: "".into(),
        };
        inner.prefill(asset, window, cx);
        inner.type_name("House", window, cx);
        inner.submit(window, cx);
    });
    redraw(cx);

    let created = account::list(&Database::open(&path).unwrap()).unwrap();
    assert_eq!(created.len(), 1, "the account is still added");
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert!(dialog.new_account().is_none());
        assert_eq!(dialog.session().unwrap().account_id(), None);
        assert!(dialog.review_blocker().is_some());
    });
}

#[gpui_kit::test]
fn new_account_waits_while_import_is_reviewing(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_, dialog, cx) = monzo_on_map(cx, &scratch.path);
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.set_account(scratch.account, cx);
        dialog.start_review(cx);
        // Reading the accounts again would drop the review.
        dialog.open_new_account(window, cx);
        assert!(dialog.new_account().is_none());
    });
    redraw(cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).step()), Step::Review);
}

#[gpui_kit::test]
fn cancel_leaves_import_as_it_was(cx: &mut TestAppContext) {
    let (_dir, path) = empty_database();
    let (_, dialog, cx) = monzo_on_map(cx, &path);
    dialog.update_in(cx, |dialog, window, cx| dialog.open_new_account(window, cx));
    redraw(cx);
    click("new-account-cancel", cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert!(dialog.new_account().is_none());
        assert_eq!(dialog.step(), Step::Map);
        assert_eq!(dialog.session().unwrap().account_id(), None);
    });
    assert!(
        account::list(&Database::open(&path).unwrap())
            .unwrap()
            .is_empty()
    );
}

#[gpui_kit::test]
fn escape_closes_only_new_account(cx: &mut TestAppContext) {
    let (_dir, path) = empty_database();
    let (shell, dialog, cx) = monzo_on_map(cx, &path);
    dialog.update_in(cx, |dialog, window, cx| dialog.open_new_account(window, cx));
    redraw(cx);
    cx.simulate_keystrokes("escape");
    redraw(cx);
    cx.update(|_, cx| {
        assert!(dialog.read(cx).new_account().is_none());
        assert!(shell.read(cx).dialog().is_some(), "Import is still open");
    });
    cx.simulate_keystrokes("escape");
    redraw(cx);
    cx.update(|_, cx| assert!(shell.read(cx).dialog().is_none()));
}

/// Import on its File step, with no file yet.
fn on_file<'a>(
    cx: &'a mut TestAppContext,
    scratch: &Scratch,
) -> (Entity<ImportDialog>, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx, scratch);
    shell.update_in(cx, |shell, window, cx| shell.open_import(None, window, cx));
    redraw(cx);
    let dialog = dialog_of(&shell, cx);
    (dialog, cx)
}

#[gpui_kit::test]
fn choose_file_opens_the_chosen_file(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (dialog, cx) = on_file(cx, &scratch);
    click("import-choose-file", cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![fixture("csv/signed-amount.csv")]));
    redraw(cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::Map);
        assert_eq!(dialog.problem(), None);
    });
}

#[gpui_kit::test]
fn cancelling_choose_file_says_nothing(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (dialog, cx) = on_file(cx, &scratch);
    click("import-choose-file", cx);
    cx.simulate_path_prompt_response(|_| None);
    redraw(cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::File);
        assert_eq!(dialog.problem(), None);
    });
}

/// On Linux with no file-chooser portal the dialog errors instead of
/// opening (the test platform can only answer or cancel, so the error is
/// handed in as the platform gives it).
#[gpui_kit::test]
fn a_file_dialog_that_cant_open_says_to_drop_the_file(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (dialog, cx) = on_file(cx, &scratch);
    dialog.update(cx, |dialog, cx| {
        dialog.paths_chosen(
            Err(anyhow::anyhow!(
                "Couldn't open file picker due to missing xdg-desktop-portal implementation."
            )),
            cx,
        )
    });
    redraw(cx);
    cx.update(|_, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.step(), Step::File);
        assert_eq!(
            dialog.problem().map(|p| p.to_string()).as_deref(),
            Some(NO_FILE_DIALOG)
        );
    });
}

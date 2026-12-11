//! SLI-199: the export dialog in the 0.2 design writes what it wrote
//! before. The dialog builds the export's options and Orre writes them
//! (`SettingsStore::export`, as Export… does after the save dialog), so the
//! files it makes on synthetic data are compared byte for byte with goldens
//! made before the restyle.
//!
//! The goldens live in `fixtures/export/` (`export-notes.*` with notes and
//! tags, `export-plain.*` without), made at da5fcbc before the restyle. To
//! make them again, run this test with `SLI_199_WRITE_GOLDENS=1`: it writes
//! them and then fails, so it never passes without comparing.
//!
//! Then AC 4 and 5: the tab order and Esc, where focus goes when the
//! dialog closes, and the caption for a date that doesn't read.

use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveTime};
use orre_core::account::{self, AccountKind, NewAccount};
use orre_core::category::CategoryKey;
use orre_core::exclusion::{self, ExclusionReason};
use orre_core::export::Format;
use orre_core::id::TransactionId;
use orre_core::manual::{self, ManualTransaction};
use orre_core::money::{Currency, Money};
use orre_core::split::SplitLine;
use orre_core::tag::{self, TagName};
use rusqlite::{Connection, params};

use super::super::export::ExportDialog;
use super::*;

/// Set to `1` to write the goldens instead of comparing with them.
const WRITE_GOLDENS: &str = "SLI_199_WRITE_GOLDENS";

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
}

fn gbp(minor: i64) -> Money {
    Money::new(minor, Currency::GBP)
}

fn key(key: &str) -> CategoryKey {
    CategoryKey::new(key).unwrap()
}

fn tag_name(name: &str) -> TagName {
    TagName::new(name).unwrap()
}

/// Synthetic transactions, after `orre_core`'s export tests: "Current" and
/// "Card"; LUNCH PLACE on the 2nd tagged Holiday and the private tag
/// Therapy, with a user note and a bank note; SUPERMARKET on the 3rd split
/// in two, one line with a note and a share; and SHOP, "THE" LTD on the 5th
/// on the card, excluded with a note. Nothing here is real bank data.
///
/// `created_at` and `excluded_at` are the database clock's, so they're
/// pinned to fixed times: the export carries both, and a golden can't.
fn seed(scratch: &Scratch) {
    let mut db = scratch.db();
    let current = account::create(
        &mut db,
        &NewAccount::new("Current", AccountKind::Current, Currency::GBP),
    )
    .unwrap();
    let card = account::create(
        &mut db,
        &NewAccount::new("Card", AccountKind::CreditCard, Currency::GBP),
    )
    .unwrap();

    let mut entry = ManualTransaction::new(current, day(2), gbp(-1_234), "LUNCH PLACE");
    entry.time = Some(NaiveTime::from_hms_opt(12, 30, 0).unwrap());
    entry.merchant = Some("Lunch Place".into());
    entry.category = Some(key("food.eating_out"));
    let lunch = manual::create(&mut db, &entry).unwrap();
    let holiday = tag::create(&mut db, &tag_name("Holiday"), false).unwrap();
    let private = tag::create(&mut db, &tag_name("Therapy"), true).unwrap();
    orre_core::edit::add_tag(&mut db, lunch, holiday).unwrap();
    orre_core::edit::add_tag(&mut db, lunch, private).unwrap();
    orre_core::edit::set_note(&mut db, lunch, "user note text").unwrap();

    let shop = manual::create(
        &mut db,
        &ManualTransaction::new(current, day(3), gbp(-5_000), "SUPERMARKET"),
    )
    .unwrap();
    let mut groceries = SplitLine::new(gbp(-3_000), Some(key("food.groceries")));
    groceries.user_note = Some("line note text".into());
    groceries.my_share = Some(gbp(-1_500));
    groceries.share_label = Some("Flatmate".into());
    orre_core::edit::set_split(
        &mut db,
        shop,
        &[
            groceries,
            SplitLine::new(gbp(-2_000), Some(key("home.household"))),
        ],
    )
    .unwrap();

    let refund = manual::create(
        &mut db,
        &ManualTransaction::new(card, day(5), gbp(-999), "SHOP, \"THE\" LTD"),
    )
    .unwrap();
    exclusion::exclude_with_batch(
        &mut db,
        refund,
        ExclusionReason::Other,
        Some("excluded note text"),
    )
    .map(|(e, _)| e)
    .unwrap();
    drop(db);

    pin(&scratch.path, &[lunch, shop, refund], refund);
}

/// Sets the bank note (a manual row's own column, as an import would fill
/// it) and pins the clock's timestamps. `created_at` is read-only by
/// trigger, so the trigger is lifted for the update and put back as it was.
fn pin(path: &Path, transactions: &[TransactionId], excluded: TransactionId) {
    let mut conn = Connection::open(path).unwrap();
    let tx = conn.transaction().unwrap();
    let guard: String = tx
        .query_row(
            "SELECT sql FROM sqlite_master \
             WHERE type = 'trigger' AND name = 'transaction_source_fields_read_only'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    tx.execute_batch("DROP TRIGGER transaction_source_fields_read_only")
        .unwrap();
    for (index, id) in transactions.iter().enumerate() {
        tx.execute(
            "UPDATE \"transaction\" SET created_at = ?1 WHERE id = ?2",
            params![format!("2026-11-0{}T09:00:00.000Z", index + 2), id.get()],
        )
        .unwrap();
    }
    tx.execute(
        "UPDATE \"transaction\" SET excluded_at = '2026-11-06T10:00:00.000Z' WHERE id = ?1",
        params![excluded.get()],
    )
    .unwrap();
    tx.execute(
        "UPDATE \"transaction\" SET note = 'bank note text' WHERE id = ?1",
        params![transactions[0].get()],
    )
    .unwrap();
    tx.execute_batch(&guard).unwrap();
    tx.commit().unwrap();
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/export")
}

/// The open export dialog.
fn export_dialog(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> Entity<ExportDialog> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .dialog()
            .cloned()
            .and_then(|dialog| dialog.downcast::<ExportDialog>().ok())
    })
    .expect("the export dialog is open")
}

/// Writes what the dialog describes now, as Export… does once the save
/// dialog has given a path, and returns the file's bytes.
fn exported(
    dialog: &Entity<ExportDialog>,
    settings: &Entity<SettingsView>,
    dir: &Path,
    name: &str,
    cx: &mut VisualTestContext,
) -> Vec<u8> {
    let path = dir.join(name);
    cx.update(|_, cx| {
        let options = dialog
            .update(cx, |dialog, cx| dialog.options(cx))
            .expect("the dialog's fields read");
        let format = dialog.read(cx).format();
        settings
            .read(cx)
            .store()
            .expect("a store")
            .export(format, &options, &path)
            .expect("the export is written");
    });
    std::fs::read(&path).unwrap()
}

/// Compares `bytes` with the golden `name`, or writes it when
/// [`WRITE_GOLDENS`] is set.
fn check_golden(name: &str, bytes: &[u8]) {
    let path = golden_dir().join(name);
    if std::env::var(WRITE_GOLDENS).is_ok_and(|value| value == "1") {
        std::fs::create_dir_all(golden_dir()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        return;
    }
    let golden = std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "no golden at {} ({error}); make it with {WRITE_GOLDENS}=1",
            path.display()
        )
    });
    if bytes != golden.as_slice() {
        // The text first, for a readable diff; then the bytes, in case the
        // difference isn't one text shows.
        assert_eq!(
            String::from_utf8_lossy(bytes),
            String::from_utf8_lossy(&golden),
            "{name} differs from its golden"
        );
        assert_eq!(bytes, golden.as_slice(), "{name} differs from its golden");
    }
}

/// AC 2: CSV and JSON, with notes and tags on (the default) and off, are
/// the files the dialog wrote before the restyle.
#[gpui_kit::test]
fn the_export_dialog_writes_the_files_it_wrote_before(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    seed(&scratch);
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-export", cx);
    let dialog = export_dialog(&shell, cx);
    let out = TempDir::new().unwrap();

    // The defaults: every day the ledger has, every account, category and
    // tag; excluded rows left out; notes and private tags in.
    let shown = describe(&shell, &settings, cx).dialog.expect("open");
    assert_eq!(shown.error, None);
    let counts = cx
        .update(|_, cx| dialog.read(cx).counts())
        .expect("counted");
    assert_eq!((counts.transactions, counts.rows), (2, 3));
    let options = cx.update(|_, cx| dialog.update(cx, |dialog, cx| dialog.options(cx)).unwrap());
    assert_eq!(options.filter.from, Some(day(2)));
    assert!(options.filter.to >= Some(day(5)));
    assert!(options.include_notes && options.include_private_tags);
    assert!(!options.include_excluded);

    let csv_notes = exported(&dialog, &settings, out.path(), "a.csv", cx);
    check_golden("export-notes.csv", &csv_notes);

    click("export-format-json", cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).format()), Format::Json);
    let json_notes = exported(&dialog, &settings, out.path(), "b.json", cx);
    check_golden("export-notes.json", &json_notes);

    click("export-notes", cx);
    let json_plain = exported(&dialog, &settings, out.path(), "c.json", cx);
    check_golden("export-plain.json", &json_plain);

    click("export-format-csv", cx);
    assert_eq!(cx.update(|_, cx| dialog.read(cx).format()), Format::Csv);
    let csv_plain = exported(&dialog, &settings, out.path(), "d.csv", cx);
    check_golden("export-plain.csv", &csv_plain);

    // The notes toggle is what changes the files: its columns come and go.
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text(&csv_notes).contains("user note text"));
    assert!(text(&csv_notes).contains("Therapy"));
    assert!(!text(&csv_plain).contains("user note text"));
    assert!(!text(&csv_plain).contains("Therapy"));
    assert!(!text(&json_plain).contains("bank note text"));

    if std::env::var(WRITE_GOLDENS).is_ok_and(|value| value == "1") {
        panic!("goldens rewritten, unset SLI_199_WRITE_GOLDENS and re-run");
    }
}

/// The stops whose focus handle the component keeps, found by element ID:
/// the format's segments, the two toggles and the two buttons.
const COMPONENT_STOPS: [&str; 6] = [
    "export-format-csv",
    "export-format-json",
    "export-excluded",
    "export-notes",
    "export-cancel",
    "export-confirm",
];

/// Which of the dialog's stops has keyboard focus, by name: one of
/// [`ExportDialog::focus_handles`] or [`COMPONENT_STOPS`].
fn focused_stop(dialog: &Entity<ExportDialog>, cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| {
        let focused = window.focused(cx);
        if let Some(focused) = &focused {
            for (name, handle) in dialog.read(cx).focus_handles(cx) {
                if &handle == focused {
                    return name.to_owned();
                }
            }
        }
        for id in COMPONENT_STOPS {
            if window
                .try_find(id)
                .is_some_and(|element| element.focused() == Some(true))
            {
                return id.to_owned();
            }
        }
        format!("somewhere else ({focused:?})")
    })
}

/// AC 4: Tab walks the dialog top to bottom, header to footer, and wraps
/// back to the first stop (the dialog traps focus); Esc closes it.
#[gpui_kit::test]
fn tab_walks_the_export_dialog_in_order_and_escape_closes_it(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    seed(&scratch);
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-export", cx);
    let dialog = export_dialog(&shell, cx);
    assert_eq!(focused_stop(&dialog, cx), "dialog", "it opens focused");

    // The dialog's own stops, in the order focus reaches them. It stops at
    // the first repeat, or when focus leaves the dialog.
    let mut stops: Vec<String> = Vec::new();
    for _ in 0..20 {
        cx.update(|window, cx| window.focus_next(cx));
        redraw(cx);
        let stop = focused_stop(&dialog, cx);
        if stops.contains(&stop) || stop.starts_with("somewhere else") {
            break;
        }
        stops.push(stop);
    }
    assert_eq!(
        stops,
        [
            "export-format-csv",
            "export-format-json",
            "export-from",
            "export-to",
            "export-accounts",
            "export-categories",
            "export-tags",
            "export-excluded",
            "export-notes",
            "export-cancel",
            "export-confirm",
        ],
        "every stop once, in order, then back to the first"
    );

    // Esc from inside the dialog closes it.
    cx.update(|window, cx| {
        let own = dialog.read(cx).focus_handles(cx)[0].1.clone();
        own.focus(window, cx);
    });
    redraw(cx);
    press("escape", cx);
    assert_eq!(describe(&shell, &settings, cx).dialog, None);
}

/// AC 4: closing the export dialog with Esc gives Settings back with
/// focus on its tab row, as every dialog that takes Settings' place does
/// (SLI-182), not on the open section's list. (Focus on the tab row is
/// focus off the window root: one handle holds focus.)
#[gpui_kit::test]
fn closing_the_export_dialog_with_escape_returns_focus_to_the_tab_row(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-export", cx);
    assert!(describe(&shell, &settings, cx).dialog.is_some(), "open");
    press("escape", cx);
    assert_eq!(describe(&shell, &settings, cx).dialog, None, "closed");
    let (tabs, list) = cx.update(|window, cx| {
        let view = settings.read(cx);
        (
            view.tabs_focus.is_focused(window),
            view.list_focus.is_focused(window),
        )
    });
    assert!(tabs, "focus is on Settings' tab row");
    assert!(!list, "not on the open section's list");
}

/// AC 5: a date that doesn't read is said under the form and turns
/// Export… off; a date that reads takes both back. (Only that the caption
/// is there: its look is the shared 0.1 one.)
#[gpui_kit::test]
fn an_unreadable_date_is_said_and_turns_export_off(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-export", cx);
    assert!(!shows("export-problem", cx), "no problem to begin with");

    let retype = |text: &str, cx: &mut VisualTestContext| {
        click("export-from", cx);
        press("secondary-a", cx);
        let text = text.to_owned();
        cx.update(move |window, cx| window.input(&text, cx));
        redraw(cx);
    };
    retype("31 Feb 2026", cx);
    let shown = describe(&shell, &settings, cx).dialog.expect("still open");
    assert_eq!(
        shown.error.as_deref(),
        Some("The start date isn't one Orre can read. Type it as 1 Jan 2026.")
    );
    assert_eq!(
        shown.actions,
        [button("Cancel", true), button("Export…", false)]
    );
    assert!(shows("export-problem", cx), "the caption is drawn");

    retype("2 Nov 2026", cx);
    let shown = describe(&shell, &settings, cx).dialog.expect("still open");
    assert_eq!(shown.error, None);
    assert_eq!(
        shown.actions,
        [button("Cancel", true), button("Export…", true)]
    );
    assert!(!shows("export-problem", cx));
}

//! The Ledger as a full-width register (SLI-153): the side pane only to
//! inspect an account, every row listed once, the 1120px breakpoint on the
//! register's own width, and the minimum windows.

use std::collections::BTreeSet;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Bounds, Pixels, SharedString, TestAppContext, VisualTestContext, WindowBounds, WindowOptions,
    point, px, size,
};
use orre_core::account::{self, AccountKind, NewAccount};
use orre_core::db::Database;
use orre_core::id::{AccountId, TransactionId};
use orre_core::manual::{self, ManualTransaction};
use orre_core::money::{Currency, Money};
use tempfile::TempDir;

use super::ledger::{FOOTER_ID, HEADER_ID};
use super::*;
use crate::accounts::Accounts;

fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
}

fn redraw(cx: &mut VisualTestContext) {
    // The register measures itself while drawn: a width that moves the
    // Account column draws again.
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

/// The view over `source` in a real `width`×`height` window.
fn open_sized(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    source: impl FnOnce() -> Source + 'static,
) -> (Entity<TransactionsView>, VisualTestContext) {
    setup(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(width), px(height)),
        ))),
        ..Default::default()
    };
    let (window, view) = cx
        .update(|cx| {
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| TransactionsView::new(source(), window, cx))
            })
        })
        .expect("open test window");
    let mut cx = VisualTestContext::from_window(window, cx);
    redraw(&mut cx);
    (view, cx)
}

fn fixture_sized(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (Entity<TransactionsView>, VisualTestContext) {
    open_sized(cx, width, height, || Source::Fixture)
}

fn shows(id: impl Into<SharedString>, cx: &mut VisualTestContext) -> bool {
    let id = id.into();
    cx.update(move |window, _| window.try_find(id).is_some())
}

fn bounds(id: impl Into<SharedString>, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let id = id.into();
    cx.update(move |window, _| window.find(id).bounds())
}

fn viewport(cx: &mut VisualTestContext) -> gpui_kit::Size<Pixels> {
    cx.update(|window, _| window.viewport_size())
}

/// Whether the side pane is drawn: the register then stops short of the
/// window's edge. Checked against what the view says it draws.
fn side_pane(view: &Entity<TransactionsView>, cx: &mut VisualTestContext) -> bool {
    let narrowed = bounds(HEADER_ID, cx).size.width < viewport(cx).width;
    let said = cx.update(|_, cx| view.read(cx).describe(cx).side_pane);
    assert_eq!(narrowed, said, "the view says what it draws");
    narrowed
}

fn update(
    view: &Entity<TransactionsView>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut TransactionsView, &mut Context<TransactionsView>),
) {
    cx.update(|_, cx| view.update(cx, f));
    redraw(cx);
}

fn listed(view: &Entity<TransactionsView>, cx: &mut VisualTestContext) -> Vec<TransactionId> {
    cx.update(|_, cx| view.read(cx).describe(cx).listed())
}

/// The register's ids: each once, the same set as `expected`.
fn assert_each_once(listed: &[TransactionId], expected: &BTreeSet<TransactionId>) {
    let unique: BTreeSet<TransactionId> = listed.iter().copied().collect();
    assert_eq!(unique.len(), listed.len(), "no row listed twice");
    assert_eq!(&unique, expected, "no row dropped or added");
}

// AC1 -------------------------------------------------------------------

#[gpui_kit::test]
fn with_a_row_in_hand_the_register_is_full_width(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    // The fixture opens with a row selected and focused.
    assert!(cx.update(|_, cx| view.read(cx).selection.current().is_some()));
    assert!(!side_pane(&view, cx), "no side pane with a focused row");
    let width = viewport(cx).width;
    assert_eq!(bounds(HEADER_ID, cx).size.width, width);
    assert_eq!(bounds(FOOTER_ID, cx).size.width, width);

    // Two rows selected: still full width.
    let order = cx.update(|_, cx| view.read(cx).order.clone());
    update(&view, cx, |view, cx| view.select(order[..2].to_vec(), cx));
    assert!(!side_pane(&view, cx), "no side pane with a selection");
    assert_eq!(bounds(HEADER_ID, cx).size.width, width);
}

#[gpui_kit::test]
fn the_side_pane_shows_only_to_inspect_an_account(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    let accounts =
        cx.update(|_, cx| cx.new(|_| Accounts::fixture(crate::accounts::fixture::accounts())));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.show_accounts(accounts.clone(), window, cx)
        })
    });
    redraw(cx);
    // Accounts → Inspect: the shell picks the account and puts the rows
    // down (`ShellView::show_account`). Nothing in hand: the account's pane.
    cx.update(|_, cx| {
        accounts.update(cx, |accounts, cx| {
            accounts.select(Some(AccountId::new(1)), cx)
        })
    });
    update(&view, cx, |view, cx| view.clear_selection(cx));
    assert!(
        side_pane(&view, cx),
        "Accounts → Inspect still shows the pane"
    );
    // A row in hand puts the register back to full width.
    let any = cx.update(|_, cx| view.read(cx).register.rows()[0].id);
    update(&view, cx, |view, cx| view.select([any], cx));
    assert!(!side_pane(&view, cx), "a selected row hides the pane");
    // Clearing the selection keeps the keyboard row: still no pane.
    update(&view, cx, |view, cx| view.clear_selected(cx));
    assert!(!side_pane(&view, cx), "a focused row hides the pane");
}

// AC5 -------------------------------------------------------------------

#[gpui_kit::test]
fn the_fixture_lists_every_row_once(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    let expected: BTreeSet<TransactionId> = cx.update(|_, cx| {
        view.read(cx)
            .register
            .rows()
            .iter()
            .filter(|row| row.excluded.is_none())
            .map(|row| row.id)
            .collect()
    });
    assert!(!expected.is_empty());
    assert_each_once(&listed(&view, cx), &expected);
    // Sorted by another column and back: the same rows, once each.
    update(&view, cx, |view, cx| {
        view.sort_by(TransactionColumn::Amount, cx)
    });
    assert_each_once(&listed(&view, cx), &expected);
    update(&view, cx, |view, cx| {
        view.sort_by(TransactionColumn::Date, cx)
    });
    assert_each_once(&listed(&view, cx), &expected);
}

/// A scratch database with `count` payments over two accounts; their ids.
fn scratch(path: &std::path::Path, count: i64) -> BTreeSet<TransactionId> {
    let mut db = Database::open(path).unwrap();
    let current = account::create(
        &mut db,
        &NewAccount::new("Current account", AccountKind::Current, Currency::GBP),
    )
    .unwrap();
    let card = account::create(
        &mut db,
        &NewAccount::new("Credit card", AccountKind::CreditCard, Currency::GBP),
    )
    .unwrap();
    (0..count)
        .map(|n| {
            let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 1 + (n % 28) as u32).unwrap();
            let entry = ManualTransaction::new(
                if n % 2 == 0 { current } else { card },
                day,
                Money::new(-100 - n, Currency::GBP),
                format!("SHOP {n}"),
            );
            manual::create(&mut db, &entry).unwrap()
        })
        .collect()
}

#[gpui_kit::test]
fn a_database_lists_every_row_once_and_again_after_reopening(cx: &mut TestAppContext) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    let expected = scratch(&path, 40);
    let store_path = path.clone();
    let (view, mut cx) = open_sized(cx, 1440., 900., move || {
        Source::Database(TransactionStore::new(store_path))
    });
    let cx = &mut cx;
    assert_each_once(&listed(&view, cx), &expected);
    let again = cx.update(|window, cx| {
        cx.new(|cx| {
            TransactionsView::new(Source::Database(TransactionStore::new(path)), window, cx)
        })
    });
    redraw(cx);
    assert_each_once(&listed(&again, cx), &expected);
}

// AC8 -------------------------------------------------------------------

/// What ships never names the Paper reference the design came from
/// (`DESIGN.md` → "The product is Orre everywhere"); the design docs may.
#[test]
fn nothing_that_ships_says_the_old_name() {
    let old = ["Mone", "tu"].concat();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut stack = vec![root.join("src"), root.join("examples")];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(text) = std::fs::read_to_string(&path)
                && text.contains(&old)
            {
                found.push(path);
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

// AC9 and the breakpoint --------------------------------------------------

#[gpui_kit::test]
fn at_1280_by_800_nothing_is_cut_and_the_footer_is_there(cx: &mut TestAppContext) {
    assert_fits(cx, 1280., 800.);
}

#[gpui_kit::test]
fn at_1280_by_640_nothing_is_cut_and_the_footer_is_there(cx: &mut TestAppContext) {
    assert_fits(cx, 1280., 640.);
}

fn assert_fits(cx: &mut TestAppContext, width: f32, height: f32) {
    let (view, mut cx) = fixture_sized(cx, width, height);
    let cx = &mut cx;
    let window = viewport(cx);
    let footer = bounds(FOOTER_ID, cx);
    assert_eq!(
        footer.size.height,
        crate::theme::tokens::v0_2::size::LEDGER_FOOTER
    );
    assert_eq!(
        footer.origin.y + footer.size.height,
        window.height,
        "the footer sits at the foot"
    );
    assert_eq!(footer.size.width, window.width);
    let header = bounds(HEADER_ID, cx);
    assert!(header.origin.y >= px(0.) && header.origin.y + header.size.height <= footer.origin.y);
    // Every drawn row's lanes sit inside the window, above the footer.
    let ids = listed(&view, cx);
    let mut drawn = 0;
    for id in ids {
        let row = format!("txn-{id}");
        if !shows(row.clone(), cx) {
            continue;
        }
        let amount = bounds(format!("{row}-amount"), cx);
        if amount.origin.y >= footer.origin.y {
            continue;
        }
        drawn += 1;
        assert!(
            amount.origin.x + amount.size.width <= window.width - px(24.),
            "{row}"
        );
        let description = bounds(format!("{row}-description"), cx);
        assert!(
            description.size.width > px(0.),
            "{row} keeps its description"
        );
    }
    assert!(drawn > 0, "rows are drawn above the footer");
    // 1280 of register keeps the Account column.
    assert!(shows(format!("{HEADER_ID}-account"), cx));
}

#[gpui_kit::test]
fn below_1120_of_register_the_account_column_drops(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1119., 800.);
    let cx = &mut cx;
    assert!(!shows(format!("{HEADER_ID}-account"), cx));
    assert!(!cx.update(|_, cx| view.read(cx).describe(cx).account_column));
    let first = listed(&view, cx)[0];
    assert!(!shows(format!("txn-{first}-account"), cx));
}

#[gpui_kit::test]
fn at_1120_of_register_the_account_column_stays(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1120., 800.);
    let cx = &mut cx;
    assert!(shows(format!("{HEADER_ID}-account"), cx));
    assert!(cx.update(|_, cx| view.read(cx).describe(cx).account_column));
}

#[gpui_kit::test]
fn the_breakpoint_is_the_registers_width_not_the_windows(cx: &mut TestAppContext) {
    // A 1400 window, whose register the side pane narrows below 1120.
    let (view, mut cx) = fixture_sized(cx, 1400., 900.);
    let cx = &mut cx;
    assert!(shows(format!("{HEADER_ID}-account"), cx));
    update(&view, cx, |view, cx| {
        view.inspector_pinned = true;
        cx.notify();
    });
    let register = bounds(HEADER_ID, cx).size.width;
    assert!(
        register < px(1120.),
        "the pane narrows the register: {register:?}"
    );
    assert!(!shows(format!("{HEADER_ID}-account"), cx));
}

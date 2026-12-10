//! The Ledger as a full-width register (SLI-153): the side pane only to
//! inspect an account, every row listed once, the 1120px breakpoint on the
//! register's own width, and the minimum windows.

use std::collections::BTreeSet;

use gpui_kit::Focusable as _;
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

// AC6: keys and focus ----------------------------------------------------

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    redraw(cx);
}

/// ⌘ on macOS, Ctrl elsewhere.
fn secondary(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("cmd-{key}")
    } else {
        format!("ctrl-{key}")
    }
}

/// Gives the rows the keys, as a click on the register does.
fn focus_rows(view: &Entity<TransactionsView>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let focus = view.read(cx).focus.clone();
        focus.focus(window, cx);
    });
    redraw(cx);
}

/// The focused row's place in the register's order.
fn focused_at(view: &Entity<TransactionsView>, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| {
        let view = view.read(cx);
        let current = view.selection.current().expect("a focused row");
        view.order.iter().position(|id| *id == current).unwrap()
    })
}

/// The selected rows in order, and whether they were picked.
fn picks(
    view: &Entity<TransactionsView>,
    cx: &mut VisualTestContext,
) -> (Vec<TransactionId>, bool) {
    cx.update(|_, cx| {
        let view = view.read(cx);
        (
            view.selection.in_order(&view.order).collect(),
            view.selection.is_picked(),
        )
    })
}

fn order(view: &Entity<TransactionsView>, cx: &mut VisualTestContext) -> Vec<TransactionId> {
    cx.update(|_, cx| view.read(cx).order.clone())
}

fn footer_says(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, _| {
        window
            .try_find(format!("{FOOTER_ID}-left"))
            .and_then(|left| left.label().map(str::to_owned))
    })
}

#[gpui_kit::test]
fn j_k_and_the_arrows_move_the_focus(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    let order = order(&view, cx);
    let start = focused_at(&view, cx);
    press("j", cx);
    assert_eq!(focused_at(&view, cx), start + 1);
    press("k", cx);
    assert_eq!(focused_at(&view, cx), start);
    press("down", cx);
    assert_eq!(focused_at(&view, cx), start + 1);
    press("up", cx);
    assert_eq!(focused_at(&view, cx), start);
    // Nothing picked: no row is checked, the footer has no selection bar.
    assert_eq!(picks(&view, cx), (vec![order[start]], false));
    assert!(!footer_says(cx).is_some_and(|said| said.contains("selected")));
}

#[gpui_kit::test]
fn x_picks_the_focused_row_and_then_the_focus_moves_alone(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    let order = order(&view, cx);
    let start = focused_at(&view, cx);
    press("x", cx);
    assert_eq!(picks(&view, cx), (vec![order[start]], true));
    assert!(footer_says(cx).is_some_and(|said| said.starts_with("1 selected")));
    press("j", cx);
    press("j", cx);
    assert_eq!(focused_at(&view, cx), start + 2);
    assert_eq!(
        picks(&view, cx).0,
        [order[start]],
        "J/K leave the picks alone"
    );
    press("x", cx);
    assert_eq!(picks(&view, cx).0, [order[start], order[start + 2]]);
    assert!(footer_says(cx).is_some_and(|said| said.starts_with("2 selected")));
    press("x", cx);
    assert_eq!(picks(&view, cx).0, [order[start]], "X again unpicks");
}

#[gpui_kit::test]
fn shift_j_and_shift_k_extend_the_picks(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    let order = order(&view, cx);
    let start = focused_at(&view, cx);
    press("shift-j", cx);
    press("shift-j", cx);
    assert_eq!(picks(&view, cx), (order[start..=start + 2].to_vec(), true));
    assert_eq!(focused_at(&view, cx), start + 2);
    press("shift-k", cx);
    assert_eq!(picks(&view, cx).0, order[start..=start + 1].to_vec());
}

#[gpui_kit::test]
fn the_focused_row_wears_the_accent_bar(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    press("j", cx);
    let order = order(&view, cx);
    let focused = order[focused_at(&view, cx)];
    let bar = cx
        .debug_bounds(crate::ui::ledger_row::BAR_SELECTOR)
        .expect("the focused row draws its bar");
    let row = bounds(format!("txn-{focused}"), cx);
    assert_eq!((bar.origin, bar.size.height), (row.origin, row.size.height));
    assert_eq!(bar.size.width, crate::theme::tokens::v0_2::spacing::S0_5);
}

#[gpui_kit::test]
fn slash_searches_and_x_and_space_there_type(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    let before = picks(&view, cx);
    press("/", cx);
    let in_search = cx.update(|window, cx| {
        view.read(cx)
            .search
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    });
    assert!(in_search, "/ puts the keys in the search");
    press("x space x", cx);
    let typed = cx.update(|_, cx| view.read(cx).search.read(cx).value().to_string());
    assert_eq!(typed, "x x");
    assert!(!picks(&view, cx).1, "X picked nothing");
    let _ = before;
}

#[gpui_kit::test]
fn x_and_space_in_a_rows_field_type(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    let before = picks(&view, cx);
    press("enter", cx);
    let open = cx.update(|_, cx| view.read(cx).menu);
    assert!(matches!(open, Some(Menu::Row(_))), "↵ edits the category");
    press("x space", cx);
    let typed = cx.update(|_, cx| view.read(cx).menu_filter.read(cx).value().to_string());
    assert_eq!(typed, "x ");
    assert_eq!(picks(&view, cx), before, "nothing picked or moved");
}

#[gpui_kit::test]
fn letters_never_open_an_editor(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    for key in ["a", "c", "n", "q", "z", "1"] {
        press(key, cx);
        assert_eq!(cx.update(|_, cx| view.read(cx).menu), None, "{key}");
    }
    let search = cx.update(|_, cx| view.read(cx).search.read(cx).value().to_string());
    assert_eq!(search, "");
}

#[gpui_kit::test]
fn the_footer_names_the_keys_at_rest(cx: &mut TestAppContext) {
    let (_, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    let hints = cx.update(|window, _| {
        window
            .find(format!("{FOOTER_ID}-hints"))
            .label()
            .map(str::to_owned)
    });
    let hints = hints.expect("the hints");
    for hint in ["J K move", "↵ category", "X select", "/ search", "⌘Z undo"] {
        assert!(hints.contains(hint), "{hint} in {hints}");
    }
}

#[gpui_kit::test]
fn secondary_z_undoes_the_last_change(cx: &mut TestAppContext) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    let ids: Vec<TransactionId> = scratch(&path, 3).into_iter().collect();
    let store_path = path.clone();
    let (view, mut cx) = open_sized(cx, 1440., 900., move || {
        Source::Database(TransactionStore::new(store_path))
    });
    let cx = &mut cx;
    let id = ids[0];
    update(&view, cx, |view, cx| view.select([id], cx));
    let excluded = cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.exclude(id, ExclusionReason::Duplicate, None, cx)
        })
    });
    assert!(excluded.is_ok());
    redraw(cx);
    let is_excluded = || {
        let db = Database::open(&path).unwrap();
        orre_core::exclusion::get(&db, id).unwrap().is_some()
    };
    assert!(is_excluded());
    focus_rows(&view, cx);
    press(&secondary("z"), cx);
    assert!(!is_excluded(), "⌘Z undid the exclusion");
}

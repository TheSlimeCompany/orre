//! The Ledger as a full-width register (SLI-153): the side pane only to
//! inspect an account, every row listed once, the Account column's
//! breakpoint (896px) on the register's own width, and the minimum windows.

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

/// The breakpoint as a window width for the view alone, which fills it.
fn breakpoint() -> f32 {
    f32::from(crate::theme::tokens::v0_2::size::BREAKPOINT_LEDGER_ACCOUNT)
}

#[test]
fn the_breakpoint_is_the_window_breakpoint_less_the_sidebar() {
    use crate::theme::tokens::v0_2::size;
    assert_eq!(
        size::BREAKPOINT_LEDGER_ACCOUNT,
        size::ACCOUNT_COL_WINDOW_BREAKPOINT - size::SIDEBAR
    );
    assert_eq!(size::BREAKPOINT_LEDGER_ACCOUNT, px(896.));
}

#[gpui_kit::test]
fn below_the_breakpoint_of_register_the_account_column_drops(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, breakpoint() - 1., 800.);
    let cx = &mut cx;
    assert!(!shows(format!("{HEADER_ID}-account"), cx));
    assert!(!cx.update(|_, cx| view.read(cx).describe(cx).account_column));
    let first = listed(&view, cx)[0];
    assert!(!shows(format!("txn-{first}-account"), cx));
}

#[gpui_kit::test]
fn at_the_breakpoint_of_register_the_account_column_stays(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, breakpoint(), 800.);
    let cx = &mut cx;
    assert!(shows(format!("{HEADER_ID}-account"), cx));
    assert!(cx.update(|_, cx| view.read(cx).describe(cx).account_column));
    let first = listed(&view, cx)[0];
    assert!(shows(format!("txn-{first}-account"), cx));
}

#[gpui_kit::test]
fn the_breakpoint_is_the_registers_width_not_the_windows(cx: &mut TestAppContext) {
    // A 1000 window, above the breakpoint, whose register the side pane
    // narrows below it.
    let (view, mut cx) = fixture_sized(cx, 1000., 900.);
    let cx = &mut cx;
    assert!(shows(format!("{HEADER_ID}-account"), cx));
    update(&view, cx, |view, cx| {
        view.inspector_pinned = true;
        cx.notify();
    });
    let register = bounds(HEADER_ID, cx).size.width;
    assert!(
        register < px(breakpoint()),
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

// The category in the cell: AC2, AC3, AC4 --------------------------------

/// The combobox's element id.
const COMBOBOX: &str = "category-combobox";

/// A scratch database with `count` uncategorised payments, in a view that
/// leaves its reads to the shell (so its writes say `Wrote`), the first
/// row focused and the keys on the rows.
struct Ledger {
    _dir: TempDir,
    path: std::path::PathBuf,
    view: Entity<TransactionsView>,
    cx: VisualTestContext,
}

impl Ledger {
    fn open(cx: &mut TestAppContext, count: i64) -> Self {
        Self::open_with(cx, |path| {
            scratch(path, count);
        })
    }

    /// A Ledger on a scratch database `setup` fills.
    fn open_with(cx: &mut TestAppContext, setup: impl FnOnce(&std::path::Path)) -> Self {
        Self::open_at(cx, 1440., 900., setup)
    }

    /// [`Ledger::open_with`] in a `width` × `height` window.
    fn open_at(
        cx: &mut TestAppContext,
        width: f32,
        height: f32,
        setup: impl FnOnce(&std::path::Path),
    ) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("orre.db");
        setup(&path);
        let store_path = path.clone();
        let (view, mut vcx) = open_sized(cx, width, height, move || {
            Source::Database(TransactionStore::new(store_path))
        });
        let first = order(&view, &mut vcx)[0];
        update(&view, &mut vcx, |view, cx| view.select([first], cx));
        focus_rows(&view, &mut vcx);
        Self {
            _dir: dir,
            path,
            view,
            cx: vcx,
        }
    }

    fn order(&mut self) -> Vec<TransactionId> {
        order(&self.view, &mut self.cx)
    }

    /// The stored category key of `id`, read afresh from the file.
    fn stored(&self, id: TransactionId) -> Option<String> {
        stored_category(&self.path, id)
    }

    fn batches(&self) -> usize {
        let db = Database::open(&self.path).unwrap();
        orre_core::change::list(&db).unwrap().len()
    }

    fn menu(&mut self) -> Option<Menu> {
        self.cx.update(|_, cx| self.view.read(cx).menu)
    }

    /// The combobox option labelled `label`.
    fn option(&mut self, label: &str) -> String {
        (0..64)
            .map(|index| format!("{COMBOBOX}-option-{index}"))
            .find(|id| {
                let id = SharedString::from(id.clone());
                self.cx.update(move |window, _| {
                    window
                        .try_find(id)
                        .is_some_and(|option| option.label() == Some(label))
                })
            })
            .unwrap_or_else(|| panic!("{label} is offered"))
    }

    fn click(&mut self, id: impl Into<SharedString>) {
        let id = id.into();
        self.cx.update(move |window, cx| window.click(id, cx));
        redraw(&mut self.cx);
    }

    fn press(&mut self, keys: &str) {
        press(keys, &mut self.cx);
    }

    fn typed(&mut self) -> String {
        self.cx
            .update(|_, cx| self.view.read(cx).menu_filter.read(cx).value().to_string())
    }
}

fn stored_category(path: &std::path::Path, id: TransactionId) -> Option<String> {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    let db = TransactionStore::new(path.to_path_buf()).open().unwrap();
    let register =
        orre_core::reporting::register::Register::load(&db.reader().unwrap(), today).unwrap();
    match register.row(id).unwrap().category {
        orre_core::reporting::register::RowCategory::Category(category) => {
            Some(register.category(category).unwrap().key.to_string())
        }
        _ => None,
    }
}

/// Every `Wrote` the view sends from now on.
fn wrote(
    view: &Entity<TransactionsView>,
    cx: &mut VisualTestContext,
) -> std::rc::Rc<std::cell::RefCell<Vec<crate::shell::live::Wrote>>> {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen.clone();
    cx.update(|_, cx| {
        view.update(cx, |view, _| view.reload_through_shell());
        cx.subscribe(view, move |_, event: &crate::shell::live::Wrote, _| {
            sink.borrow_mut().push(event.clone());
        })
        .detach();
    });
    seen
}

fn wrote_ledger(seen: &std::cell::RefCell<Vec<crate::shell::live::Wrote>>) -> bool {
    seen.borrow()
        .iter()
        .any(|wrote| wrote.0.contains(&orre_core::watch::Topic::Ledger))
}

#[gpui_kit::test]
fn enter_opens_the_cell_editor_and_a_click_on_a_choice_saves_it(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let seen = wrote(&ledger.view, &mut ledger.cx);
    let first = ledger.order()[0];
    ledger.press("enter");
    assert!(
        shows(format!("txn-{first}-editor"), &mut ledger.cx),
        "the cell editor"
    );
    assert!(shows(COMBOBOX, &mut ledger.cx), "the combobox under it");
    assert_eq!(ledger.stored(first), None, "nothing written yet");
    // Groceries is past the first 8 choices: typing brings it up.
    ledger.press("g r o c");
    let groceries = ledger.option("Groceries");
    ledger.click(groceries);
    assert_eq!(ledger.stored(first).as_deref(), Some("food.groceries"));
    assert!(wrote_ledger(&seen), "the shell is told the ledger changed");
    assert_eq!(ledger.menu(), None, "the editor closed");
    // A one-row change offers Undo in the footer (Ledger-only policy).
    assert!(shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));
    ledger.press(&secondary("z"));
    assert_eq!(ledger.stored(first), None, "Undo put it back");
}

#[gpui_kit::test]
fn typing_filters_and_enter_assigns_the_highlighted_choice(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    ledger.press("enter");
    ledger.press("g r o c");
    assert_eq!(ledger.typed(), "groc");
    assert_eq!(ledger.stored(first), None);
    ledger.press("enter");
    assert_eq!(ledger.stored(first).as_deref(), Some("food.groceries"));
}

#[gpui_kit::test]
fn tab_assigns_and_moves_to_the_next_uncategorised_row(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let order = ledger.order();
    ledger.press("enter");
    ledger.press("g r o c");
    ledger.press("tab");
    assert_eq!(ledger.stored(order[0]).as_deref(), Some("food.groceries"));
    assert_eq!(
        ledger.menu(),
        Some(Menu::Row(order[1])),
        "the next row's editor"
    );
    assert_eq!(
        ledger
            .cx
            .update(|_, cx| ledger.view.read(cx).selection.current()),
        Some(order[1])
    );
    assert_eq!(ledger.typed(), "", "a fresh field");
    assert_eq!(ledger.stored(order[1]), None);
}

#[gpui_kit::test]
fn every_way_of_leaving_the_cell_editor_writes_nothing(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let seen = wrote(&ledger.view, &mut ledger.cx);
    let order = ledger.order();
    let batches = ledger.batches();
    let unchanged = |ledger: &mut Ledger, how: &str| {
        for id in &order {
            assert_eq!(ledger.stored(*id), None, "{how}: nothing stored");
        }
        assert_eq!(ledger.batches(), batches, "{how}: no change batch");
        assert!(!wrote_ledger(&seen), "{how}: nothing written");
        assert!(
            !shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx),
            "{how}: nothing to undo"
        );
    };

    // esc, with a choice highlighted and letters typed.
    ledger.press("enter");
    ledger.press("g r o c");
    ledger.press("escape");
    assert_eq!(ledger.menu(), None);
    unchanged(&mut ledger, "esc");

    // A click on another row.
    ledger.press("enter");
    ledger.press("g r o c");
    ledger.click(format!("txn-{}", order[2]));
    assert_eq!(ledger.menu(), None);
    unchanged(&mut ledger, "a click on another row");

    // J and K are letters in the editor's field: they filter, never save.
    ledger.press("enter");
    ledger.press("j k");
    assert_eq!(ledger.typed(), "jk");
    unchanged(&mut ledger, "J/K in the field");
    ledger.press("escape");
    // With the editor closed, J/K move away.
    ledger.press("j");
    unchanged(&mut ledger, "J after esc");
}

#[gpui_kit::test]
fn the_category_persists_after_reopening_the_file(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    ledger.press("enter");
    ledger.press("g r o c");
    ledger.press("enter");
    let path = ledger.path.clone();
    let again = ledger.cx.update(|window, cx| {
        cx.new(|cx| {
            TransactionsView::new(Source::Database(TransactionStore::new(path)), window, cx)
        })
    });
    redraw(&mut ledger.cx);
    let category = ledger.cx.update(|_, cx| {
        again
            .read(cx)
            .describe(cx)
            .row(first)
            .map(|row| row.category.clone())
    });
    assert_eq!(category.as_deref(), Some("Groceries"));
    assert_eq!(ledger.stored(first).as_deref(), Some("food.groceries"));
}

#[gpui_kit::test]
fn picked_rows_take_one_category_through_the_same_combobox(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let order = ledger.order();
    ledger.press("x");
    ledger.press("j x");
    ledger.press("enter");
    assert_eq!(ledger.menu(), Some(Menu::Bulk));
    let top = ledger.cx.update(|window, _| {
        window
            .find(format!("{COMBOBOX}-top"))
            .label()
            .map(str::to_owned)
    });
    assert_eq!(top.as_deref(), Some("Set category for 2"));
    ledger.press("g r o c");
    let groceries = ledger.option("Groceries");
    ledger.click(groceries);
    assert_eq!(ledger.stored(order[0]).as_deref(), Some("food.groceries"));
    assert_eq!(ledger.stored(order[1]).as_deref(), Some("food.groceries"));
    assert_eq!(ledger.stored(order[2]), None);
    ledger.press(&secondary("z"));
    assert_eq!(ledger.stored(order[0]), None);
    assert_eq!(ledger.stored(order[1]), None);
}

/// Pablo, point 7: money in shows no "+".
#[gpui_kit::test]
fn money_in_has_no_plus(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    let rows = cx.update(|_, cx| view.read(cx).describe(cx).rows);
    let money_in: Vec<_> = rows
        .iter()
        .filter(|row| {
            cx.update(|_, cx| view.read(cx).register.row(row.id).unwrap().amount.minor() > 0)
        })
        .collect();
    assert!(!money_in.is_empty(), "the fixture has money in");
    for row in money_in {
        assert!(!row.amount.starts_with('+'), "{}", row.amount);
        assert!(row.amount.starts_with('£'), "{}", row.amount);
    }
}

/// Pablo, point 7: the combobox opens with a choice active: the row's
/// category, or with none, the first option, so ↵ assigns at once.
#[gpui_kit::test]
fn the_combobox_opens_on_the_first_choice_for_an_uncategorised_row(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    assert_eq!(ledger.stored(first), None);
    ledger.press("enter");
    let active = ledger
        .cx
        .update(|_, cx| ledger.view.read(cx).menu_state.highlighted().cloned());
    assert!(active.is_some(), "a choice is active");
    ledger.press("enter");
    assert!(ledger.stored(first).is_some(), "↵ assigned it");
}

/// Pablo, point 7: a disabled "Mark as transfer" says why on hover.
#[gpui_kit::test]
fn a_disabled_mark_as_transfer_says_pick_two_rows(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    let ids: Vec<TransactionId> = order(&view, cx).into_iter().take(3).collect();
    update(&view, cx, |view, cx| view.select(ids, cx));
    let button = bounds("bulk-transfer", cx);
    crate::ui::undo_bar::SHOWN_TIP.with(|tip| *tip.borrow_mut() = None);
    cx.simulate_mouse_move(button.center(), None, gpui_kit::Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    redraw(cx);
    let tip = crate::ui::undo_bar::SHOWN_TIP.with(|tip| tip.borrow().clone());
    assert_eq!(tip.as_deref(), Some("Pick two rows"));
}

/// Pablo, point 8: a row bought in another currency says what it cost
/// there, as the cell's second line; a suggested pair's legs say they are.
#[gpui_kit::test]
fn the_register_says_the_original_amount_and_a_suggested_pair(cx: &mut TestAppContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    // Le Comptoir on 8 Nov was paid in euros.
    let comptoir = fixture::id("txn-comptoir-08");
    let rows = cx.update(|_, cx| view.read(cx).describe(cx).rows);
    let original = |id| {
        rows.iter()
            .find(|row| row.id == id)
            .unwrap()
            .original
            .clone()
    };
    assert_eq!(original(comptoir).as_deref(), Some("€48.00"));
    let others = rows.iter().filter(|row| row.id != comptoir);
    assert!(others.clone().all(|row| row.original.is_none()));
    assert!(shows(format!("txn-{comptoir}-original"), cx));
    update(&view, cx, |view, cx| {
        view.show_fixture(
            fixture::transfer_register(orre_core::transfer::TransferStatus::Suggested),
            cx,
        )
    });
    let (out, _) = fixture::transfer_ids();
    assert!(shows(format!("txn-{out}-suggested"), cx));
}

#[gpui_kit::test]
fn a_failed_category_save_keeps_the_typing_and_says_so_in_the_footer(cx: &mut TestAppContext) {
    // The sample data refuses every write.
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    let cx = &mut cx;
    focus_rows(&view, cx);
    let focused = order(&view, cx)[focused_at(&view, cx)];
    let before = cx.update(|_, cx| {
        view.read(cx)
            .register
            .row(focused)
            .unwrap()
            .category
            .clone()
    });
    press("enter", cx);
    press("g r o c", cx);
    press("enter", cx);
    assert_eq!(
        footer_says(cx).as_deref(),
        Some("Couldn't save the category · nothing changed")
    );
    assert!(
        !shows(format!("{FOOTER_ID}-failed-action"), cx),
        "no Try again: ↵ is the retry"
    );
    assert_eq!(
        cx.update(|_, cx| view.read(cx).menu),
        Some(Menu::Row(focused)),
        "the editor stays open"
    );
    assert!(shows(COMBOBOX, cx), "the combobox stays open");
    // ↵ again tries the same save again (the sample data refuses it again).
    press("enter", cx);
    assert_eq!(
        footer_says(cx).as_deref(),
        Some("Couldn't save the category · nothing changed")
    );
    assert!(shows(COMBOBOX, cx), "still open to try again");
    let typed = cx.update(|_, cx| view.read(cx).menu_filter.read(cx).value().to_string());
    assert_eq!(typed, "groc", "the typing is kept");
    let after = cx.update(|_, cx| {
        view.read(cx)
            .register
            .row(focused)
            .unwrap()
            .category
            .clone()
    });
    assert_eq!(after, before, "the row is as it was");
}

// The opened row: AC2, AC3, AC4, AC6 ----------------------------------------

/// The stored row `id`, read afresh from the file.
fn stored_row(
    path: &std::path::Path,
    id: TransactionId,
) -> orre_core::reporting::register::RegisterRow {
    let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    let db = TransactionStore::new(path.to_path_buf()).open().unwrap();
    let register =
        orre_core::reporting::register::Register::load(&db.reader().unwrap(), today).unwrap();
    register.row(id).unwrap().clone()
}

/// A tag named `name`, made behind the view's back.
fn make_tag(path: &std::path::Path, name: &str) -> orre_core::id::TagId {
    let mut db = Database::open(path).unwrap();
    orre_core::tag::create(&mut db, &orre_core::tag::TagName::new(name).unwrap(), false).unwrap()
}

impl Ledger {
    /// The opened row's id, if a row is open.
    fn opened(&mut self) -> Option<TransactionId> {
        self.cx
            .update(|_, cx| self.view.read(cx).opened.as_ref().map(|opened| opened.row))
    }

    /// Sets the opened row's `field` ("name" or "note") to `text`, as typing
    /// would leave it.
    fn type_into(&mut self, field: &str, text: &str) {
        let field = field.to_owned();
        let text = text.to_owned();
        self.cx.update(|window, cx| {
            let opened = self.view.read(cx).opened.as_ref().unwrap();
            let state = if field == "name" {
                opened.name.clone()
            } else {
                opened.note.clone()
            };
            state.update(cx, |state, cx| {
                state.set_value(text.clone(), window, cx);
                state.focus(window, cx);
            });
        });
        redraw(&mut self.cx);
    }

    fn draft(&mut self, field: &str) -> String {
        let field = field.to_owned();
        self.cx.update(|_, cx| {
            let opened = self.view.read(cx).opened.as_ref().unwrap();
            let state = if field == "name" {
                &opened.name
            } else {
                &opened.note
            };
            state.read(cx).value().to_string()
        })
    }

    /// Adds `tag` to the opened row's draft through its "+ Tag" menu.
    fn pick_tag(&mut self, tag: orre_core::id::TagId) {
        self.click("opened-add-tag");
        self.click(format!("option-{}", present::tag_key(tag)));
    }

    fn reload(&mut self) {
        self.cx
            .update(|_, cx| self.view.update(cx, |view, cx| view.reload(cx)));
        redraw(&mut self.cx);
    }
}

#[gpui_kit::test]
fn space_opens_the_focused_row_full_width_and_esc_closes_it(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    ledger.press("space");
    assert_eq!(ledger.opened(), Some(first));
    assert!(shows(format!("txn-{first}-opened"), &mut ledger.cx));
    assert!(!side_pane(&ledger.view, &mut ledger.cx), "full width");
    let name = stored_row(&ledger.path, first).merchant;
    assert_eq!(ledger.draft("name"), name, "Name starts as the row's name");
    // The keys are in the Name field: esc steps back out of the row.
    ledger.press("escape");
    assert_eq!(ledger.opened(), None);
    assert!(!shows(format!("txn-{first}-opened"), &mut ledger.cx));
}

#[gpui_kit::test]
fn save_writes_only_the_changed_fields_as_one_change(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let seen = wrote(&ledger.view, &mut ledger.cx);
    let first = ledger.order()[0];
    let batches = ledger.batches();
    ledger.press("space");
    // Only the note: the name must stay derived (Some(name) would pin it).
    ledger.type_into("note", "Birthday present");
    ledger.press("enter");
    let row = stored_row(&ledger.path, first);
    assert_eq!(row.note.as_deref(), Some("Birthday present"));
    assert!(!row.merchant_set, "the untouched name isn't pinned");
    assert_eq!(ledger.batches(), batches + 1, "one change");
    assert!(wrote_ledger(&seen));
    assert_eq!(ledger.opened(), None, "the row closes once saved");
    assert!(shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));
    // Only the name, with the Save button.
    ledger.reload();
    ledger.press("space");
    ledger.type_into("name", "Corner shop");
    ledger.click(format!("txn-{first}-opened-save"));
    let row = stored_row(&ledger.path, first);
    assert_eq!(row.merchant, "Corner shop");
    assert!(row.merchant_set);
    assert_eq!(
        row.note.as_deref(),
        Some("Birthday present"),
        "the note stays"
    );
    assert_eq!(ledger.batches(), batches + 2);
    // ⌘Z undoes the last save.
    ledger.press(&secondary("z"));
    assert!(!stored_row(&ledger.path, first).merchant_set);
}

#[gpui_kit::test]
fn save_builds_the_tags_from_the_row_as_it_is_then(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    let work = make_tag(&ledger.path, "Work");
    let gift = make_tag(&ledger.path, "Gift");
    ledger.reload();
    ledger.press("space");
    ledger.pick_tag(work);
    assert_eq!(ledger.opened(), Some(first), "the menu leaves the row open");
    assert!(stored_row(&ledger.path, first).tags.is_empty(), "a draft");
    // Linked behind the view's back while the row is open.
    {
        let mut db = Database::open(&ledger.path).unwrap();
        orre_core::edit::add_tag(&mut db, first, gift).unwrap();
    }
    ledger.click(format!("txn-{first}-opened-save"));
    let tags: BTreeSet<_> = stored_row(&ledger.path, first).tags.into_iter().collect();
    assert_eq!(tags, BTreeSet::from([work, gift]), "no stale snapshot");
}

#[gpui_kit::test]
fn spaces_alone_change_nothing_and_a_name_saves_trimmed(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    let batches = ledger.batches();
    let name = stored_row(&ledger.path, first).merchant;
    ledger.press("space");
    // A trailing space on the name and spaces in the empty note.
    ledger.type_into("name", &format!("{name} "));
    ledger.type_into("note", "  ");
    ledger.press("enter");
    let row = stored_row(&ledger.path, first);
    assert!(!row.merchant_set, "a space doesn't pin the name");
    assert_eq!(row.note, None, "spaces aren't a note");
    assert_eq!(ledger.batches(), batches, "nothing written");
    // A real change goes in trimmed.
    ledger.press("space");
    ledger.type_into("name", " Corner shop ");
    ledger.type_into("note", " A note ");
    ledger.press("enter");
    let row = stored_row(&ledger.path, first);
    assert_eq!(
        (row.merchant.as_str(), row.merchant_set),
        ("Corner shop", true)
    );
    assert_eq!(row.note.as_deref(), Some("A note"));
    assert_eq!(ledger.batches(), batches + 1);
}

#[gpui_kit::test]
fn a_deleted_tag_fails_the_save_and_keeps_the_drafts(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    let work = make_tag(&ledger.path, "Work");
    ledger.reload();
    let batches = ledger.batches();
    ledger.press("space");
    ledger.type_into("name", "Corner shop");
    ledger.pick_tag(work);
    {
        let mut db = Database::open(&ledger.path).unwrap();
        orre_core::tag::delete(&mut db, work).unwrap();
    }
    ledger.click(format!("txn-{first}-opened-save"));
    assert_eq!(
        footer_says(&mut ledger.cx).as_deref(),
        Some("Couldn't save the tags · nothing changed")
    );
    assert!(!shows(format!("{FOOTER_ID}-failed-action"), &mut ledger.cx));
    assert!(
        shows(format!("txn-{first}-opened-tags-error"), &mut ledger.cx),
        "the refused field says why"
    );
    assert_eq!(ledger.opened(), Some(first), "the row stays open");
    assert_eq!(ledger.draft("name"), "Corner shop", "the typing is kept");
    let row = stored_row(&ledger.path, first);
    assert_ne!(row.merchant, "Corner shop");
    assert!(!row.merchant_set);
    assert!(row.tags.is_empty());
    assert_eq!(ledger.batches(), batches, "nothing written");
}

/// Aris's nit: a tag the user added, deleted (and gone from the register)
/// while the row is open, drops out of the draft, so Save still saves.
#[gpui_kit::test]
fn a_tag_deleted_while_the_row_is_open_drops_out_of_the_draft(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    let work = make_tag(&ledger.path, "Work");
    ledger.reload();
    ledger.press("space");
    ledger.type_into("name", "Corner shop");
    ledger.pick_tag(work);
    {
        let mut db = Database::open(&ledger.path).unwrap();
        orre_core::tag::delete(&mut db, work).unwrap();
    }
    ledger.reload();
    assert_eq!(ledger.opened(), Some(first), "the row stays open");
    ledger.click(format!("txn-{first}-opened-save"));
    assert_eq!(ledger.opened(), None, "saved");
    let row = stored_row(&ledger.path, first);
    assert_eq!(row.merchant, "Corner shop");
    assert!(row.tags.is_empty());
}

#[gpui_kit::test]
fn every_way_of_leaving_the_opened_row_writes_nothing(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let seen = wrote(&ledger.view, &mut ledger.cx);
    let order = ledger.order();
    let batches = ledger.batches();
    let name = stored_row(&ledger.path, order[0]).merchant;
    let unchanged = |ledger: &mut Ledger, how: &str| {
        assert_eq!(ledger.opened(), None, "{how}: the row closed");
        let row = stored_row(&ledger.path, order[0]);
        assert_eq!((&row.merchant, row.merchant_set), (&name, false), "{how}");
        assert_eq!(row.note, None, "{how}");
        assert_eq!(ledger.batches(), batches, "{how}: no change batch");
        assert!(!wrote_ledger(&seen), "{how}: nothing written");
    };
    let open = |ledger: &mut Ledger| {
        let first = ledger.order()[0];
        update(&ledger.view, &mut ledger.cx, |view, cx| {
            view.select([first], cx)
        });
        focus_rows(&ledger.view, &mut ledger.cx);
        ledger.press("space");
        ledger.type_into("name", "Corner shop");
        ledger.type_into("note", "A note");
    };

    open(&mut ledger);
    ledger.press("escape");
    unchanged(&mut ledger, "esc");

    open(&mut ledger);
    ledger.click(format!("txn-{}-opened-cancel", order[0]));
    unchanged(&mut ledger, "Cancel");

    open(&mut ledger);
    ledger.click(format!("txn-{}", order[2]));
    unchanged(&mut ledger, "a click on another row");

    // Out of the fields, J moves away and Space closes the row.
    open(&mut ledger);
    focus_rows(&ledger.view, &mut ledger.cx);
    ledger.press("j");
    unchanged(&mut ledger, "J");

    open(&mut ledger);
    focus_rows(&ledger.view, &mut ledger.cx);
    ledger.press("space");
    unchanged(&mut ledger, "Space again");
}

#[gpui_kit::test]
fn the_opened_rows_save_persists_after_reopening_the_file(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let first = ledger.order()[0];
    ledger.press("space");
    ledger.type_into("name", "Corner shop");
    ledger.press("enter");
    let path = ledger.path.clone();
    let again = ledger.cx.update(|window, cx| {
        cx.new(|cx| {
            TransactionsView::new(Source::Database(TransactionStore::new(path)), window, cx)
        })
    });
    redraw(&mut ledger.cx);
    let merchant = ledger.cx.update(|_, cx| {
        again
            .read(cx)
            .describe(cx)
            .row(first)
            .map(|row| row.merchant.clone())
    });
    assert_eq!(merchant.as_deref(), Some("Corner shop"));
}

#[gpui_kit::test]
fn x_and_space_in_the_opened_rows_fields_type(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    ledger.press("space");
    ledger.type_into("note", "");
    ledger.press("x space x");
    assert_eq!(ledger.draft("note"), "x x");
    assert_eq!(ledger.opened(), Some(first), "Space didn't close the row");
    assert!(!picks(&ledger.view, &mut ledger.cx).1, "X picked nothing");
}

#[gpui_kit::test]
fn tab_goes_name_tags_note_then_the_buttons(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    ledger.press("space");
    let focused = |ledger: &mut Ledger| {
        ledger.cx.update(|window, cx| {
            let opened = ledger.view.read(cx).opened.as_ref().unwrap();
            if opened.name.focus_handle(cx).is_focused(window) {
                "name"
            } else if opened.tag_focus.is_focused(window) {
                "tags"
            } else if opened.note.focus_handle(cx).is_focused(window) {
                "note"
            } else {
                "elsewhere"
            }
        })
    };
    assert_eq!(focused(&mut ledger), "name", "Space puts the keys in Name");
    ledger.press("tab");
    assert_eq!(focused(&mut ledger), "tags");
    ledger.press("tab");
    assert_eq!(focused(&mut ledger), "note");
    ledger.press("shift-tab");
    assert_eq!(focused(&mut ledger), "tags");
}

// E and T: AC2, AC3, AC6 --------------------------------------------------

/// The reason popover's element id.
const EXCLUDE_POPOVER: &str = "exclude-popover";

/// Two rows that can be a transfer: 50.00 out of Current, into Joint, on
/// one day; `suggest` has core's detection suggest them as a pair.
fn transfer_rows(path: &std::path::Path, suggest: bool) -> [TransactionId; 2] {
    let mut db = Database::open(path).unwrap();
    let current = account::create(
        &mut db,
        &NewAccount::new("Current account", AccountKind::Current, Currency::GBP),
    )
    .unwrap();
    let joint = account::create(
        &mut db,
        &NewAccount::new("Joint account", AccountKind::Current, Currency::GBP),
    )
    .unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
    let out = manual::create(
        &mut db,
        &ManualTransaction::new(current, day, Money::new(-5000, Currency::GBP), "TO JOINT"),
    )
    .unwrap();
    let into = manual::create(
        &mut db,
        &ManualTransaction::new(joint, day, Money::new(5000, Currency::GBP), "FROM CURRENT"),
    )
    .unwrap();
    drop(db);
    if suggest {
        // As core's test ledger suggests a pair, and detection writes one.
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute(
            "INSERT INTO transfer_group (status) VALUES ('suggested')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE \"transaction\" SET transfer_group_id = ?1 WHERE id IN (?2, ?3)",
            rusqlite::params![conn.last_insert_rowid(), out, into],
        )
        .unwrap();
    }
    [out, into]
}

fn exclusion(path: &std::path::Path, id: TransactionId) -> Option<ExclusionReason> {
    let db = Database::open(path).unwrap();
    orre_core::exclusion::get(&db, id)
        .unwrap()
        .map(|exclusion| exclusion.reason)
}

fn transfer_status(
    path: &std::path::Path,
    id: TransactionId,
) -> Option<orre_core::transfer::TransferStatus> {
    let db = Database::open(path).unwrap();
    orre_core::transfer::group_of(&db, id)
        .unwrap()
        .map(|group| group.status)
}

#[gpui_kit::test]
fn e_asks_for_a_reason_and_enter_excludes_the_focused_row(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    ledger.press("e");
    assert!(shows(EXCLUDE_POPOVER, &mut ledger.cx), "the reasons");
    assert_eq!(exclusion(&ledger.path, first), None, "nothing written yet");
    ledger.press("down");
    ledger.press("enter");
    assert_eq!(
        exclusion(&ledger.path, first),
        Some(ExclusionReason::Duplicate)
    );
    assert!(!shows(EXCLUDE_POPOVER, &mut ledger.cx));
    assert!(shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));
    ledger.press(&secondary("z"));
    assert_eq!(exclusion(&ledger.path, first), None, "⌘Z includes it again");
}

#[gpui_kit::test]
fn esc_leaves_the_reason_popover_writing_nothing(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let seen = wrote(&ledger.view, &mut ledger.cx);
    let first = ledger.order()[0];
    ledger.press("e");
    ledger.press("down");
    ledger.press("escape");
    assert!(!shows(EXCLUDE_POPOVER, &mut ledger.cx));
    assert_eq!(exclusion(&ledger.path, first), None);
    assert!(!wrote_ledger(&seen));
    // esc stepped back one level: the row keeps the focus.
    assert_eq!(
        ledger
            .cx
            .update(|_, cx| ledger.view.read(cx).selection.current()),
        Some(first)
    );
}

#[gpui_kit::test]
fn other_asks_for_details_in_the_exclude_dialog(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = events.clone();
    ledger.cx.update(|_, cx| {
        cx.subscribe(&ledger.view, move |_, event: &TransactionsEvent, _| {
            sink.borrow_mut().push(event.clone());
        })
        .detach();
    });
    ledger.press("e");
    ledger.click(format!(
        "option-{}",
        super::ledger_actions::reason_key(ExclusionReason::Other)
    ));
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event, TransactionsEvent::ExcludeRequested(id) if *id == first)),
        "the Exclude dialog asks for the details"
    );
    assert_eq!(exclusion(&ledger.path, first), None);
}

#[gpui_kit::test]
fn e_on_picked_rows_says_why_and_writes_nothing(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let order = ledger.order();
    ledger.press("x");
    ledger.press("j x");
    ledger.press("e");
    assert!(!shows(EXCLUDE_POPOVER, &mut ledger.cx));
    assert_eq!(
        footer_says(&mut ledger.cx).as_deref(),
        Some("Exclude one row at a time")
    );
    assert_eq!(exclusion(&ledger.path, order[0]), None);
    assert_eq!(exclusion(&ledger.path, order[1]), None);
}

#[gpui_kit::test]
fn t_confirms_the_focused_rows_suggested_pair(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open_with(cx, |path| {
        transfer_rows(path, true);
    });
    let focused = ledger.order()[0];
    assert_eq!(
        transfer_status(&ledger.path, focused),
        Some(orre_core::transfer::TransferStatus::Suggested)
    );
    ledger.press("t");
    assert_eq!(
        transfer_status(&ledger.path, focused),
        Some(orre_core::transfer::TransferStatus::Confirmed)
    );
    assert!(shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));
}

#[gpui_kit::test]
fn t_marks_two_picked_rows_as_a_transfer(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open_with(cx, |path| {
        transfer_rows(path, false);
    });
    let order = ledger.order();
    assert_eq!(transfer_status(&ledger.path, order[0]), None);
    ledger.press("x");
    ledger.press("j x");
    ledger.press("t");
    for id in &order {
        assert_eq!(
            transfer_status(&ledger.path, *id),
            Some(orre_core::transfer::TransferStatus::Confirmed)
        );
    }
}

/// The sample data, which refuses every write, with the fixture's
/// £250.00 pair in `status`, the keys on the rows.
fn refusing_pair(
    cx: &mut TestAppContext,
    status: orre_core::transfer::TransferStatus,
) -> (Entity<TransactionsView>, VisualTestContext) {
    let (view, mut cx) = fixture_sized(cx, 1440., 900.);
    update(&view, &mut cx, |view, cx| {
        view.show_fixture(fixture::transfer_register(status), cx)
    });
    focus_rows(&view, &mut cx);
    (view, cx)
}

/// The footer says `message` as a failure, with its broken icon.
fn assert_failed(message: &str, cx: &mut VisualTestContext) {
    assert_eq!(footer_says(cx).as_deref(), Some(message));
    assert!(shows(format!("{FOOTER_ID}-failed-text"), cx), "{message}");
}

#[gpui_kit::test]
fn a_refused_exclude_says_so_in_the_footer(cx: &mut TestAppContext) {
    let (view, mut cx) = refusing_pair(cx, orre_core::transfer::TransferStatus::Rejected);
    let cx = &mut cx;
    press("e", cx);
    press("down", cx);
    press("enter", cx);
    assert!(!shows(EXCLUDE_POPOVER, cx));
    assert_failed("Couldn't exclude the row · nothing changed", cx);
    let focused = order(&view, cx)[focused_at(&view, cx)];
    let row = cx.update(|_, cx| view.read(cx).register.row(focused).unwrap().clone());
    assert_eq!(row.excluded, None);
}

#[gpui_kit::test]
fn a_refused_transfer_confirm_says_so_in_the_footer(cx: &mut TestAppContext) {
    let (view, mut cx) = refusing_pair(cx, orre_core::transfer::TransferStatus::Suggested);
    let cx = &mut cx;
    let (out, _) = fixture::transfer_ids();
    update(&view, cx, |view, cx| view.select([out], cx));
    press("t", cx);
    assert_failed("Couldn't confirm the transfer · nothing changed", cx);
}

#[gpui_kit::test]
fn a_refused_transfer_mark_says_so_in_the_footer(cx: &mut TestAppContext) {
    let (view, mut cx) = refusing_pair(cx, orre_core::transfer::TransferStatus::Rejected);
    let cx = &mut cx;
    let (out, inn) = fixture::transfer_ids();
    update(&view, cx, |view, cx| view.select([out, inn], cx));
    assert!(
        cx.update(|_, cx| view.read(cx).markable_selection().is_some()),
        "the pair can be marked"
    );
    press("t", cx);
    assert_failed("Couldn't mark the transfer · nothing changed", cx);
}

#[gpui_kit::test]
fn t_with_no_pair_says_why_and_writes_nothing(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    let batches = ledger.batches();
    ledger.press("t");
    assert_eq!(
        footer_says(&mut ledger.cx).as_deref(),
        Some("Pick both sides of a transfer with X, then press T")
    );
    assert_eq!(transfer_status(&ledger.path, first), None);
    assert_eq!(ledger.batches(), batches);
    // Moving on puts the footer back.
    ledger.press("j");
    assert_ne!(
        footer_says(&mut ledger.cx).as_deref(),
        Some("Pick both sides of a transfer with X, then press T")
    );
}

#[gpui_kit::test]
fn e_and_t_in_a_field_type(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    ledger.press("space");
    ledger.type_into("name", "");
    ledger.press("e t");
    assert_eq!(ledger.draft("name"), "et");
    assert!(!shows(EXCLUDE_POPOVER, &mut ledger.cx));
    assert_eq!(exclusion(&ledger.path, first), None);
    assert_eq!(transfer_status(&ledger.path, first), None);
}

#[gpui_kit::test]
fn the_opened_rows_foot_and_the_combobox_reach_e_and_t(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    ledger.press("space");
    ledger.click(format!("txn-{first}-opened-exclude"));
    assert!(
        shows(EXCLUDE_POPOVER, &mut ledger.cx),
        "Exclude… asks for a reason"
    );
    ledger.press("escape");
    ledger.press("escape");
    assert_eq!(ledger.opened(), None);
    ledger.press("enter");
    ledger.click(format!("{COMBOBOX}-transfer"));
    assert_eq!(ledger.menu(), None, "the combobox closed");
    assert_eq!(
        footer_says(&mut ledger.cx).as_deref(),
        Some("Pick both sides of a transfer with X, then press T")
    );
}

#[gpui_kit::test]
fn the_combobox_keeps_its_active_choice_and_its_foot_in_view(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    ledger.press("enter");
    let view = viewport(&mut ledger.cx);
    let transfer = bounds(format!("{COMBOBOX}-transfer"), &mut ledger.cx);
    assert!(
        transfer.bottom() <= view.height,
        "Mark as a transfer… is on screen"
    );
    for _ in 0..12 {
        ledger.press("down");
    }
    let options = bounds(format!("{COMBOBOX}-options"), &mut ledger.cx);
    let active = bounds(format!("{COMBOBOX}-option-11"), &mut ledger.cx);
    assert!(
        active.top() >= options.top() && active.bottom() <= options.bottom(),
        "the 12th choice scrolled into view: {active:?} in {options:?}"
    );
}

#[gpui_kit::test]
fn a_refused_name_keeps_the_drafts_and_says_so(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 2);
    let seen = wrote(&ledger.view, &mut ledger.cx);
    let first = ledger.order()[0];
    let before = stored_row(&ledger.path, first);
    let batches = ledger.batches();
    // Core refuses a name over 200 characters (`DisplayName`).
    let long = "a".repeat(201);
    ledger.press("space");
    ledger.type_into("note", "Kept too");
    ledger.type_into("name", &long);
    ledger.press("enter");
    assert_eq!(
        footer_says(&mut ledger.cx).as_deref(),
        Some("Couldn't save the name · nothing changed")
    );
    assert!(!shows(format!("{FOOTER_ID}-failed-action"), &mut ledger.cx));
    assert!(
        shows(format!("txn-{first}-opened-name-error"), &mut ledger.cx),
        "the refused field says why"
    );
    assert!(!shows(
        format!("txn-{first}-opened-note-error"),
        &mut ledger.cx
    ));
    assert_eq!(ledger.opened(), Some(first), "the row stays open");
    assert_eq!(ledger.draft("name"), long, "the name as typed");
    assert_eq!(ledger.draft("note"), "Kept too", "and the note");
    let row = stored_row(&ledger.path, first);
    assert_eq!(
        (row.merchant, row.merchant_set, row.note),
        (before.merchant, before.merchant_set, before.note),
        "nothing saved, not even the note"
    );
    assert_eq!(ledger.batches(), batches, "no change batch");
    assert!(!wrote_ledger(&seen), "no Wrote");
}

// AC9: what opens near the bottom scrolls into view -------------------------

/// A 1280×640 Ledger of 30 rows with the last row that's wholly in view
/// above the footer focused; that row.
fn focus_the_last_visible_row(cx: &mut TestAppContext) -> (Ledger, TransactionId) {
    let mut ledger = Ledger::open_at(cx, 1280., 640., |path| {
        scratch(path, 30);
    });
    let footer = bounds(FOOTER_ID, &mut ledger.cx);
    let last = ledger
        .order()
        .into_iter()
        .take_while(|id| {
            let id = SharedString::from(format!("txn-{id}"));
            let row = ledger
                .cx
                .update(|window, _| window.try_find(id).map(|row| row.bounds()));
            row.is_some_and(|row| row.bottom() <= footer.top())
        })
        .last()
        .expect("a row in view");
    update(&ledger.view, &mut ledger.cx, |view, cx| {
        view.select([last], cx)
    });
    focus_rows(&ledger.view, &mut ledger.cx);
    (ledger, last)
}

/// Asserts `id`'s bounds sit inside the register, under its header and
/// above the footer.
fn assert_in_register(ledger: &mut Ledger, id: String) {
    redraw(&mut ledger.cx);
    let header = bounds(HEADER_ID, &mut ledger.cx);
    let footer = bounds(FOOTER_ID, &mut ledger.cx);
    let shown = bounds(id.clone(), &mut ledger.cx);
    assert!(
        shown.top() >= header.bottom() && shown.bottom() <= footer.top(),
        "{id} at {shown:?}, between {:?} and {:?}",
        header.bottom(),
        footer.top()
    );
}

#[gpui_kit::test]
fn a_row_opened_at_the_bottom_scrolls_through_its_save(cx: &mut TestAppContext) {
    let (mut ledger, last) = focus_the_last_visible_row(cx);
    ledger.press("space");
    assert_eq!(ledger.opened(), Some(last));
    assert_in_register(&mut ledger, format!("txn-{last}-opened-save"));
    assert_in_register(&mut ledger, format!("txn-{last}"));
}

#[gpui_kit::test]
fn a_category_editor_at_the_bottom_scrolls_its_combobox_into_view(cx: &mut TestAppContext) {
    let (mut ledger, last) = focus_the_last_visible_row(cx);
    ledger.press("enter");
    assert_eq!(ledger.menu(), Some(Menu::Row(last)));
    assert_in_register(&mut ledger, COMBOBOX.to_owned());
    assert_in_register(&mut ledger, format!("txn-{last}-editor"));
}

/// Pablo, point 2: the reason popover is the combobox's kind of popover,
/// anchored where the combobox opens (272 wide, 4px under the cell
/// editor's box in the Category lane), with "Other…" needing details and
/// its own hint strip.
#[gpui_kit::test]
fn the_reason_popover_opens_where_the_combobox_does(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    ledger.press("enter");
    let combobox = bounds(COMBOBOX, &mut ledger.cx);
    ledger.press("escape");
    ledger.press("e");
    let popover = bounds(EXCLUDE_POPOVER, &mut ledger.cx);
    assert_eq!(popover.origin, combobox.origin, "the combobox's anchor");
    assert_eq!(popover.size.width, px(272.));
    let label = |ledger: &mut Ledger, id: String| {
        ledger.cx.update(move |window, _| {
            window
                .find(SharedString::from(id))
                .label()
                .map(str::to_owned)
        })
    };
    assert_eq!(
        label(&mut ledger, format!("{EXCLUDE_POPOVER}-hints")).as_deref(),
        Some("↵ exclude · esc")
    );
    assert_eq!(
        label(&mut ledger, "option-other".to_owned()).as_deref(),
        Some("Other… · needs details")
    );
}

/// Pablo, point 2: on the last row in view the reason popover is brought
/// above the footer, as the combobox is.
#[gpui_kit::test]
fn a_reason_popover_at_the_bottom_stays_above_the_footer(cx: &mut TestAppContext) {
    let (mut ledger, _) = focus_the_last_visible_row(cx);
    ledger.press("e");
    assert_in_register(&mut ledger, EXCLUDE_POPOVER.to_owned());
}

/// The last row of the list, at 1280×640: nothing left to scroll, so the
/// combobox and the reason popover open above the cell instead (Aris's
/// ruling on Pablo's reshoot: "flips above near the bottom").
fn focus_the_last_row(cx: &mut TestAppContext) -> (Ledger, TransactionId) {
    let mut ledger = Ledger::open_at(cx, 1280., 640., |path| {
        scratch(path, 30);
    });
    let last = *ledger.order().last().expect("rows");
    update(&ledger.view, &mut ledger.cx, |view, cx| {
        view.select([last], cx);
        view.reveal_current();
    });
    focus_rows(&ledger.view, &mut ledger.cx);
    (ledger, last)
}

#[gpui_kit::test]
fn on_the_last_row_the_combobox_and_the_reasons_open_above(cx: &mut TestAppContext) {
    let (mut ledger, last) = focus_the_last_row(cx);
    ledger.press("enter");
    redraw(&mut ledger.cx);
    let row = bounds(format!("txn-{last}"), &mut ledger.cx);
    assert_in_register(&mut ledger, COMBOBOX.to_owned());
    let combobox = bounds(COMBOBOX, &mut ledger.cx);
    assert!(
        combobox.bottom() <= row.top(),
        "above the row: {combobox:?} {row:?}"
    );
    ledger.press("escape");
    ledger.press("e");
    redraw(&mut ledger.cx);
    assert_in_register(&mut ledger, EXCLUDE_POPOVER.to_owned());
    let popover = bounds(EXCLUDE_POPOVER, &mut ledger.cx);
    assert!(
        popover.bottom() <= row.top(),
        "above the row: {popover:?} {row:?}"
    );
}

// Quick exclude as a change batch (SLI-231) -------------------------------

/// What the footer says once `id` is excluded for `reason`: the row as the
/// table names it, then the reason.
fn excluded_footer(ledger: &mut Ledger, id: TransactionId, reason: &str) -> String {
    let merchant = ledger.cx.update(|_, cx| {
        ledger
            .view
            .read(cx)
            .register
            .row(id)
            .unwrap()
            .merchant
            .clone()
    });
    format!("Excluded {merchant} · {reason}")
}

/// Locks every account through the end of November, so each scratch row is
/// in a locked period; `false` unlocks them.
fn lock_all(path: &std::path::Path, locked: bool) {
    let through = locked.then_some("2026-11-30");
    rusqlite::Connection::open(path)
        .unwrap()
        .execute("UPDATE account SET reconciled_through = ?1", [through])
        .unwrap();
}

#[gpui_kit::test]
fn a_quick_exclude_records_a_batch_that_undo_and_secondary_z_revert(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open(cx, 3);
    let first = ledger.order()[0];
    let batches = ledger.batches();
    let said = excluded_footer(&mut ledger, first, "Duplicate");

    // E, Duplicate, ↵: excluded at once, as one change batch.
    ledger.press("e");
    ledger.press("down");
    ledger.press("enter");
    assert_eq!(
        exclusion(&ledger.path, first),
        Some(ExclusionReason::Duplicate)
    );
    assert_eq!(ledger.batches(), batches + 1, "one change batch");
    assert_eq!(footer_says(&mut ledger.cx), Some(said));
    assert!(shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));
    assert!(!ledger.order().contains(&first), "the chip is off");

    // The footer's Undo reverts the batch: the row is back.
    ledger.click(format!("{FOOTER_ID}-undo"));
    assert_eq!(exclusion(&ledger.path, first), None);
    assert!(ledger.order().contains(&first));
    assert!(!shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));

    // Bank error, then ⌘Z.
    let said = excluded_footer(&mut ledger, first, "Bank error");
    update(&ledger.view, &mut ledger.cx, |view, cx| {
        view.select([first], cx)
    });
    ledger.press("e");
    ledger.press("down down");
    ledger.press("enter");
    assert_eq!(
        exclusion(&ledger.path, first),
        Some(ExclusionReason::BankError)
    );
    assert_eq!(footer_says(&mut ledger.cx), Some(said));
    ledger.press(&secondary("z"));
    assert_eq!(exclusion(&ledger.path, first), None, "⌘Z reverts it too");
    assert_eq!(ledger.batches(), batches + 2, "each exclude its own batch");
    let db = Database::open(&ledger.path).unwrap();
    let undone = orre_core::change::list(&db)
        .unwrap()
        .into_iter()
        .filter(|batch| batch.status == orre_core::change::BatchStatus::Undone)
        .count();
    assert_eq!(undone, 2, "both undone through their batch");
}

#[gpui_kit::test]
fn a_quick_duplicate_in_a_locked_period_is_refused_as_before(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open_with(cx, |path| {
        scratch(path, 3);
        lock_all(path, true);
    });
    let first = ledger.order()[0];
    let batches = ledger.batches();
    // A duplicate leaves the balance: the lock refuses it, nothing written.
    ledger.press("e");
    ledger.press("down");
    ledger.press("enter");
    assert_failed(super::ledger_actions::EXCLUDE_FAILED, &mut ledger.cx);
    assert_eq!(exclusion(&ledger.path, first), None);
    assert_eq!(ledger.batches(), batches, "no change batch");
    assert!(!shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));

    // Excluded before the lock, its undo meets the lock as including again
    // did: refused, the row stays excluded.
    lock_all(&ledger.path, false);
    ledger.press("e");
    ledger.press("down");
    ledger.press("enter");
    assert_eq!(
        exclusion(&ledger.path, first),
        Some(ExclusionReason::Duplicate)
    );
    lock_all(&ledger.path, true);
    ledger.press(&secondary("z"));
    assert_eq!(
        exclusion(&ledger.path, first),
        Some(ExclusionReason::Duplicate),
        "the undo is refused in the locked period"
    );
}

#[gpui_kit::test]
fn a_quick_exclude_whose_batch_cant_be_recorded_changes_nothing(cx: &mut TestAppContext) {
    let mut ledger = Ledger::open_with(cx, |path| {
        scratch(path, 3);
        // Recording the batch fails after the row was written.
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER refuse_item BEFORE INSERT ON change_item \
                 BEGIN SELECT RAISE(ABORT, 'secret reason'); END;",
            )
            .unwrap();
    });
    let first = ledger.order()[0];
    let batches = ledger.batches();
    ledger.press("e");
    ledger.press("down");
    ledger.press("enter");
    assert_failed(super::ledger_actions::EXCLUDE_FAILED, &mut ledger.cx);
    let said = footer_says(&mut ledger.cx).unwrap();
    assert!(!said.contains("secret"), "never the error's text: {said}");
    assert_eq!(exclusion(&ledger.path, first), None, "nothing excluded");
    assert_eq!(ledger.batches(), batches);
    assert!(ledger.order().contains(&first));
}

#[gpui_kit::test]
fn a_refused_quick_exclude_then_an_allowed_reason_clears_the_failed_footer(
    cx: &mut TestAppContext,
) {
    let mut ledger = Ledger::open_with(cx, |path| {
        scratch(path, 3);
        lock_all(path, true);
    });
    let first = ledger.order()[0];
    ledger.press("e");
    ledger.press("down");
    ledger.press("enter");
    assert_failed(super::ledger_actions::EXCLUDE_FAILED, &mut ledger.cx);

    // Disputed leaves the balance alone, so the lock allows it.
    let said = excluded_footer(&mut ledger, first, "Disputed");
    ledger.press("e");
    ledger.press("down down down");
    ledger.press("enter");
    assert_eq!(
        exclusion(&ledger.path, first),
        Some(ExclusionReason::Disputed)
    );
    assert_eq!(footer_says(&mut ledger.cx), Some(said));
    assert!(!shows(format!("{FOOTER_ID}-failed-text"), &mut ledger.cx));
    assert!(shows(format!("{FOOTER_ID}-undo"), &mut ledger.cx));
}

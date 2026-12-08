use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{TestAppContext, VisualTestContext};
use orre_core::setting::WindowMode;
use tempfile::TempDir;

use super::*;

/// A transaction row on the Transactions screen, present only while it
/// shows.
/// The fixture's Amazon payment, the row the window opens on.
fn a_row() -> String {
    format!("txn-{}", crate::transactions::fixture::id("txn-amazon-09"))
}

/// The accounts panel's "Add account" button, present only while the panel
/// shows.
const ACCOUNTS_PANEL: &str = "add-account";

fn open_shell(cx: &mut TestAppContext, view: View) -> (Entity<ShellView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let (shell, cx) = cx.add_window_view(|window, cx| ShellView::new(view, window, cx));
    redraw(cx);
    (shell, cx)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn view(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> View {
    cx.update(|_, cx| shell.read(cx).view())
}

fn shows(id: &str, cx: &mut VisualTestContext) -> bool {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(move |window, _| window.try_find(id).is_some())
}

/// A shortcut with the platform's command key: ⌘ on macOS, Ctrl elsewhere,
/// as `secondary-` binds it.
fn secondary(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("cmd-{key}")
    } else {
        format!("ctrl-{key}")
    }
}

/// The nav's three places, in order, with ⌘1–⌘3 (`DESIGN.md` → "Nav").
/// Inbox and Rules aren't places, and Settings is a dialog, not a view.
#[test]
fn the_nav_is_exactly_home_ledger_and_accounts() {
    let labels: Vec<_> = View::PLACES.into_iter().map(View::label).collect();
    assert_eq!(labels, ["Home", "Ledger", "Accounts"]);
    assert_eq!(
        place_shortcuts(&View::PLACES),
        [
            ("secondary-1".to_owned(), View::Home),
            ("secondary-2".to_owned(), View::Ledger),
            ("secondary-3".to_owned(), View::Accounts),
        ]
    );
    for gone in [
        "Overview",
        "Transactions",
        "Trends",
        "Budgets",
        "Net worth",
        "Reviews",
        "Inbox",
        "Rules",
        "Settings",
    ] {
        assert!(!labels.contains(&gone), "{gone} is a place");
    }
    for view in [View::Inbox, View::Rules] {
        assert!(!view.is_place(), "{view:?}");
    }
    assert_eq!(View::default(), View::Home);
}

#[gpui_kit::test]
fn the_nav_items_open_their_places_and_mark_the_current_one(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    assert!(shows(&a_row(), cx), "the Ledger shows its table");
    assert_eq!(current_places(cx), [View::Ledger]);

    cx.update(|window, cx| window.click("nav-home", cx));
    assert_eq!(view(&shell, cx), View::Home);
    redraw(cx);
    assert!(!shows(&a_row(), cx), "Home isn't the table");
    assert_eq!(current_places(cx), [View::Home]);

    cx.update(|window, cx| window.click("nav-accounts", cx));
    assert_eq!(view(&shell, cx), View::Accounts);
    redraw(cx);
    assert_eq!(current_places(cx), [View::Accounts]);

    cx.update(|window, cx| window.click("nav-ledger", cx));
    redraw(cx);
    assert!(shows(&a_row(), cx));
}

/// The places the sidebar draws as current, as assistive technology reads
/// them.
fn current_places(cx: &mut VisualTestContext) -> Vec<View> {
    cx.update(|window, _| {
        View::PLACES
            .into_iter()
            .filter(|view| {
                let item = window.find(view.element_id().expect("a place has an item"));
                item.selected() == Some(true)
            })
            .collect()
    })
}

#[gpui_kit::test]
fn the_tab_row_is_gone(cx: &mut TestAppContext) {
    let (_shell, cx) = open_shell(cx, View::Ledger);
    if cfg!(target_os = "linux") {
        assert!(shows("window-close", cx), "the title bar's controls stay");
    }
    assert!(!shows("view-tabs", cx), "no tab row");
    assert!(
        !shows("open-settings", cx),
        "no Settings button in the title bar"
    );
    let tabs = cx.update(|window, _| window.find_all_by_role(gpui_kit::Role::Tab).len());
    assert_eq!(tabs, 0, "nothing reads as a tab");
    for old in [
        "view-overview",
        "view-transactions",
        "view-trends",
        "view-budgets",
        "view-net-worth",
        "view-inbox",
        "view-reviews",
        "view-rules",
    ] {
        assert!(!shows(old, cx), "{old}");
    }
}

#[test]
fn every_view_round_trips_through_its_key() {
    for view in View::ALL {
        assert_eq!(View::from_key(view.key()), Some(view), "{view:?}");
        // Keys must pass core's check on the saved state.
        let state =
            window_state::snapshot(gpui_kit::WindowBounds::Windowed(Bounds::default()), view);
        assert_eq!(state.view.as_deref(), Some(view.key()));
        assert!(
            view.key()
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
        );
    }
    let keys: Vec<_> = View::ALL.into_iter().map(View::key).collect();
    assert_eq!(keys, ["home", "ledger", "accounts", "inbox", "rules"]);
    assert_eq!(View::from_key("forecast"), None);
}

#[test]
fn old_saved_keys_overview_and_transactions_map_to_home_and_ledger() {
    assert_eq!(View::from_key("overview"), Some(View::Home));
    assert_eq!(View::from_key("transactions"), Some(View::Ledger));
    for gone in ["trends", "budgets", "net_worth", "reviews"] {
        assert_eq!(View::from_key(gone), None, "{gone}");
    }
    // Saved again under the new key.
    let state = window_state::snapshot(
        gpui_kit::WindowBounds::Windowed(Bounds::default()),
        View::from_key("transactions").unwrap(),
    );
    assert_eq!(state.view.as_deref(), Some("ledger"));
}

#[test]
fn the_accounts_panel_is_on_home_only() {
    let with_panel: Vec<_> = View::ALL
        .into_iter()
        .filter(|view| view.has_accounts_panel())
        .collect();
    assert_eq!(with_panel, [View::Home]);
}

#[gpui_kit::test]
fn the_accounts_panel_shows_on_home_only(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Home);
    assert!(shows(ACCOUNTS_PANEL, cx), "Home has the panel");
    for view in [View::Ledger, View::Inbox, View::Rules] {
        cx.update(|window, cx| shell.update(cx, |shell, cx| shell.show(view, window, cx)));
        redraw(cx);
        assert!(!shows(ACCOUNTS_PANEL, cx), "{view:?} has the panel");
    }
}

/// Accounts draws today's accounts content (net worth, the accounts,
/// categories) as its own canvas, not in the panel slot.
#[gpui_kit::test]
fn the_accounts_view_shows_the_accounts_content(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Accounts);
    assert!(!View::Accounts.has_accounts_panel());
    assert!(shows(ACCOUNTS_PANEL, cx), "the accounts' Add account");
    let current = crate::accounts::fixture::CURRENT;
    assert!(shows(&format!("account-{current}"), cx), "an account row");
    assert!(shows(accounts::panel::UNCATEGORISED_ROW, cx), "categories");
    assert!(!shows(&a_row(), cx), "not the Ledger");
    let screen = cx.update(|window, cx| shell.read(cx).describe(window, cx).screen);
    assert!(
        matches!(screen, describe::Screen::Accounts(_)),
        "{screen:?}"
    );
}

#[gpui_kit::test]
fn settings_opens_from_the_sidebar_foot_and_cmd_comma(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Inbox);
    cx.update(|window, cx| window.click("nav-settings", cx));
    assert!(settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Inbox, "the view stays under it");
    redraw(cx);
    assert!(shows("settings-done", cx));
    assert_eq!(
        cx.update(|window, cx| shell.read(cx).describe(window, cx).view),
        "Settings"
    );
    cx.update(|window, cx| window.click("settings-done", cx));
    assert!(!settings_open(&shell, cx));

    // ⌘, opens the same dialog over the view; Esc closes it.
    cx.simulate_keystrokes(&secondary(","));
    assert!(settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Inbox, "the view stays under it");
    redraw(cx);
    cx.simulate_keystrokes("escape");
    assert!(!settings_open(&shell, cx), "esc closes it");
    assert_eq!(view(&shell, cx), View::Inbox);
}

fn settings_open(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| shell.read(cx).settings_open())
}

#[gpui_kit::test]
fn done_and_esc_close_settings_and_cmd_comma_only_opens_it(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    cx.update(|window, cx| window.click("nav-settings", cx));
    redraw(cx);
    cx.update(|window, cx| window.click("settings-done", cx));
    assert!(!settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Ledger, "where it was opened");
    redraw(cx);

    cx.update(|window, cx| window.click("nav-settings", cx));
    redraw(cx);
    cx.simulate_keystrokes("escape");
    assert!(!settings_open(&shell, cx), "esc closes it");

    // ⌘, only opens it: pressed again while it's open, it stays open.
    cx.simulate_keystrokes(&secondary(","));
    redraw(cx);
    cx.simulate_keystrokes(&secondary(","));
    assert!(settings_open(&shell, cx));
}

#[gpui_kit::test]
fn import_opens_from_the_sidebar_foot(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Home);
    cx.update(|window, cx| window.click("nav-import", cx));
    redraw(cx);
    let open = cx.update(|_, cx| {
        shell
            .read(cx)
            .import_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some()
    });
    assert!(open, "the Import dialog");
    assert_eq!(view(&shell, cx), View::Home, "Import isn't a place");

    // ⌘I opens the same dialog.
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.close_dialog(window, cx)));
    redraw(cx);
    cx.simulate_keystrokes(&secondary("i"));
    redraw(cx);
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_some()));
}

#[gpui_kit::test]
fn a_first_launch_opens_home(cx: &mut TestAppContext) {
    // A new database: no window state saved yet.
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    orre_core::db::Database::open(&path).unwrap();
    let saved = window_state::WindowStore::new(path.clone()).load();
    assert_eq!(saved, None);
    let launched = window_state::restored_view(saved.as_ref());
    assert_eq!(launched, View::Home);

    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let (shell, cx) = cx.add_window_view(move |window, cx| {
        ShellView::from_database(launched, Ok(path), window, cx)
    });
    cx.run_until_parked();
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Home);
    // The Overview's own empty state, read from the database, not a
    // placeholder or the sample data.
    let shown = cx.update(|_, cx| shell.read(cx).overview().read(cx).describe(cx).shown);
    assert!(
        matches!(
            shown,
            crate::overview::describe::Shown::Empty {
                title: "No transactions yet",
                ..
            }
        ),
        "{shown:?}"
    );
}

/// Settings isn't a view: a window saved on it before (key "settings")
/// opens on Home, with no dialog over it.
#[gpui_kit::test]
fn the_old_settings_key_opens_home(cx: &mut TestAppContext) {
    assert_eq!(View::from_key("settings"), Some(View::Home));
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    orre_core::db::Database::open(&path).unwrap();
    let store = window_state::WindowStore::new(path.clone());
    store.save(&orre_core::setting::WindowState {
        mode: WindowMode::Windowed,
        x: 0,
        y: 0,
        width: 1440,
        height: 900,
        view: Some("settings".to_owned()),
    });
    let launched = window_state::restored_view(store.load().as_ref());
    assert_eq!(launched, View::Home);

    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let (shell, cx) = cx.add_window_view(move |window, cx| {
        ShellView::from_database(launched, Ok(path), window, cx)
    });
    cx.run_until_parked();
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Home);
    assert!(!settings_open(&shell, cx), "no dialog over it");
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_none()));
}

#[gpui_kit::test]
fn shortcuts_open_the_places(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Rules);
    for (key, expected) in View::PLACES.into_iter().enumerate() {
        cx.simulate_keystrokes(&secondary(&(key + 1).to_string()));
        assert_eq!(
            view(&shell, cx),
            expected,
            "{}",
            secondary(&(key + 1).to_string())
        );
    }
    cx.simulate_keystrokes(&secondary(","));
    assert!(settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Accounts, "the view stays under it");
    // No fourth place, so no ⌘4.
    cx.simulate_keystrokes(&secondary("4"));
    assert_eq!(view(&shell, cx), View::Accounts);
}

#[gpui_kit::test]
fn shortcuts_work_from_inside_the_table(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    // A click focuses the table; its keys still reach the shell.
    cx.update(|window, cx| window.click(a_row(), cx));
    cx.simulate_keystrokes(&secondary("3"));
    assert_eq!(view(&shell, cx), View::Accounts);
    // The focused table has left the window; the next shortcut still lands.
    redraw(cx);
    cx.simulate_keystrokes(&secondary("2"));
    assert_eq!(view(&shell, cx), View::Ledger);
}

#[gpui_kit::test]
fn command_n_opens_new_transaction_on_the_ledger_only(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Rules);
    cx.simulate_keystrokes(&secondary("n"));
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_none()));

    cx.simulate_keystrokes(&secondary("2"));
    // From inside the table, as from the shell.
    cx.update(|window, cx| window.click(a_row(), cx));
    cx.simulate_keystrokes(&secondary("n"));
    redraw(cx);
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_some()));
    assert!(shows("new-transaction-add", cx));
}

/// ⌘N in the accounts panel adds what the selected account takes: on a bank
/// account, a transaction (a valuation account's is the accounts' own test).
#[gpui_kit::test]
fn command_n_in_the_accounts_panel_opens_new_transaction(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Home);
    let current = crate::accounts::fixture::CURRENT;
    cx.update(|window, cx| window.click(format!("account-{current}"), cx));
    redraw(cx);
    cx.simulate_keystrokes(&secondary("n"));
    redraw(cx);
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_some()));
    assert!(shows("new-transaction-add", cx));
}

#[gpui_kit::test]
fn the_ledgers_selection_survives_a_switch(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    let pret = crate::transactions::fixture::id("txn-pret-09");
    cx.update(|window, cx| window.click(format!("txn-{pret}"), cx));
    cx.update(|window, cx| window.click("nav-home", cx));
    redraw(cx);
    cx.update(|window, cx| window.click("nav-ledger", cx));
    let selected = cx.update(|_, cx| {
        let transactions = shell.read(cx).transactions().read(cx);
        transactions
            .selected()
            .iter()
            .map(|transaction| transaction.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(selected, [pret]);
}

/// A shell that saves its window state to a database in a scratch dir.
fn open_kept(
    cx: &mut TestAppContext,
) -> (
    TempDir,
    WindowStore,
    Entity<ShellView>,
    &mut VisualTestContext,
) {
    let dir = TempDir::new().unwrap();
    let store = WindowStore::new(dir.path().join("orre.db"));
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let kept = store.clone();
    let (shell, cx) = cx.add_window_view(move |window, cx| {
        let mut shell = ShellView::new(View::Ledger, window, cx);
        shell.keep_window_state(kept, window, cx);
        shell
    });
    redraw(cx);
    (dir, store, shell, cx)
}

#[gpui_kit::test]
fn a_view_change_is_saved_after_a_pause(cx: &mut TestAppContext) {
    let (_dir, store, shell, cx) = open_kept(cx);
    cx.update(|window, cx| window.click("nav-accounts", cx));
    assert_eq!(view(&shell, cx), View::Accounts);

    cx.run_until_parked();
    assert_eq!(store.load(), None, "nothing is written straight away");

    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();
    let saved = store.load().expect("saved after the delay");
    assert_eq!(saved.view.as_deref(), Some("accounts"));
    assert_eq!(saved.mode, WindowMode::Windowed);
}

#[gpui_kit::test]
fn changes_in_quick_succession_save_once_with_the_last(cx: &mut TestAppContext) {
    let (_dir, store, _shell, cx) = open_kept(cx);
    cx.update(|window, cx| window.click("nav-home", cx));
    cx.executor().advance_clock(SAVE_DELAY / 2);
    cx.update(|window, cx| window.click("nav-accounts", cx));
    cx.executor().advance_clock(SAVE_DELAY / 2);
    cx.run_until_parked();
    assert_eq!(store.load(), None, "the first save was put off");

    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();
    assert_eq!(store.load().unwrap().view.as_deref(), Some("accounts"));
}

#[gpui_kit::test]
fn closing_the_window_saves_at_once(cx: &mut TestAppContext) {
    let (_dir, store, shell, cx) = open_kept(cx);
    cx.update(|window, cx| window.click("nav-home", cx));
    // The window holds the last handle, as in the app.
    drop(shell);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(store.load().unwrap().view.as_deref(), Some("home"));
}

/// The panel's CATEGORIES, as the shell last read them from Transactions.
fn panel_categories(
    shell: &Entity<ShellView>,
    cx: &mut VisualTestContext,
) -> accounts::panel::PanelCategories {
    cx.update(|_, cx| shell.read(cx).panel_categories.clone())
}

#[gpui_kit::test]
fn the_panel_lists_the_registers_categories(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Home);
    let categories = panel_categories(&shell, cx);
    let counts = cx.update(|_, cx| {
        let transactions = shell.read(cx).transactions().read(cx);
        transactions.register().category_counts()
    });
    assert!(
        !counts.groups.is_empty(),
        "the fixture has categorised rows"
    );
    let listed: Vec<(i64, usize)> = categories
        .groups
        .iter()
        .map(|group| (group.id, group.rows))
        .collect();
    let counted: Vec<(i64, usize)> = counts
        .groups
        .iter()
        .map(|count| (count.category, count.rows))
        .collect();
    assert_eq!(listed, counted);
    assert_eq!(categories.uncategorised, counts.uncategorised);
    assert_eq!(categories.picked, None);
    for group in &categories.groups {
        assert!(shows(&accounts::panel::category_row_id(group.id), cx));
    }
    assert!(shows(accounts::panel::UNCATEGORISED_ROW, cx));
}

#[gpui_kit::test]
fn clicking_a_category_shows_its_transactions(cx: &mut TestAppContext) {
    use accounts::CategoryPick;
    let (shell, cx) = open_shell(cx, View::Home);
    let group = panel_categories(&shell, cx).groups[0].clone();
    let row = accounts::panel::category_row_id(group.id);
    let filtered = |shell: &Entity<ShellView>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let transactions = shell.read(cx).transactions().read(cx);
            (
                transactions.filter().category,
                transactions.filter().uncategorised,
                transactions.listing().len(),
            )
        })
    };

    cx.update(|window, cx| window.click(row.clone(), cx));
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Ledger);
    assert_eq!(filtered(&shell, cx), (Some(group.id), false, group.rows));
    assert_eq!(
        panel_categories(&shell, cx).picked,
        Some(CategoryPick::Category(group.id))
    );

    // Uncategorised replaces the category, from Accounts' list too.
    let uncategorised = panel_categories(&shell, cx).uncategorised;
    cx.update(|window, cx| window.click("nav-accounts", cx));
    redraw(cx);
    cx.update(|window, cx| window.click(accounts::panel::UNCATEGORISED_ROW, cx));
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Ledger);
    assert_eq!(filtered(&shell, cx), (None, true, uncategorised));
}

#[gpui_kit::test]
fn the_categories_plus_opens_a_new_category_in_rules(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Home);
    cx.update(|window, cx| window.click(accounts::panel::ADD_CATEGORY, cx));
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Rules);
    let (section, selection) = cx.update(|_, cx| {
        let rules = shell.read(cx).rules().read(cx);
        (rules.section(), rules.selected_category())
    });
    assert_eq!(section, crate::rules::Section::Categories);
    assert_eq!(selection, Some(crate::rules::CategorySelection::New));
}

// W1-3: what a release build ships ------------------------------------------------

/// The shortcuts are ⌘1–⌘3, with no holes (`tests/release_gating.rs`
/// checks the release build has the same).
#[test]
fn place_shortcuts_are_numbered_without_holes() {
    let shortcuts = place_shortcuts(&View::PLACES);
    let keys: Vec<_> = shortcuts.iter().map(|(keys, _)| keys.as_str()).collect();
    assert_eq!(keys, ["secondary-1", "secondary-2", "secondary-3"]);
}

/// No data folder: every view says so. Transactions and the Overview show
/// no sample rows, and the Import dialog no sample accounts (W1-3).
#[gpui_kit::test]
fn without_a_data_folder_no_view_shows_sample_data(cx: &mut TestAppContext) {
    const WHY: &str = "Orre has no data folder: no home directory";
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let (shell, cx) = cx.add_window_view(|window, cx| {
        ShellView::from_database(
            View::Ledger,
            Err("no home directory".to_owned()),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    redraw(cx);

    let (transactions, counts, overview) = cx.update(|_, cx| {
        let shell = shell.read(cx);
        let transactions = shell.transactions().read(cx);
        (
            transactions.describe(cx),
            transactions.counts(),
            shell.overview().read(cx).describe(cx).shown,
        )
    });
    assert!(transactions.days.is_empty() && transactions.flat.is_empty());
    assert_eq!(
        transactions.empty.and_then(|empty| empty.body).as_deref(),
        Some(WHY)
    );
    assert_eq!(counts, crate::transactions::Counts::default(), "not sample");
    assert_eq!(
        overview,
        crate::overview::describe::Shown::Failed {
            title: "Couldn't read the overview".into(),
            body: WHY.into(),
        }
    );
    assert!(!shows(&a_row(), cx), "no fixture row");

    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.open_import(None, window, cx)));
    cx.run_until_parked();
    let (problem, session) = cx.update(|_, cx| {
        let dialog = shell
            .read(cx)
            .import_dialog
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .expect("the Import dialog");
        let dialog = dialog.read(cx);
        (
            dialog.problem().map(ToString::to_string),
            dialog.session().is_some(),
        )
    });
    assert_eq!(problem.as_deref(), Some(WHY));
    assert!(!session);

    // The other views say why too.
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(shell.settings().read(cx).store().is_err());
        assert!(!shell.transactions().read(cx).is_sample());
    });
}

/// A saved window opens on a place; one saved on Settings (a dialog), on
/// the Inbox or Rules, which aren't places, or on a view this build
/// doesn't have, opens on Home.
#[test]
fn a_saved_window_on_a_removed_or_unlisted_view_opens_on_home() {
    let saved = |key: &str| orre_core::setting::WindowState {
        mode: WindowMode::Windowed,
        x: 0,
        y: 0,
        width: 1440,
        height: 900,
        view: Some(key.to_owned()),
    };
    let restored = |key: &str| window_state::restored_view(Some(&saved(key)));
    assert_eq!(restored("home"), View::Home);
    assert_eq!(restored("ledger"), View::Ledger);
    assert_eq!(restored("accounts"), View::Accounts);
    assert_eq!(restored("settings"), View::Home);
    assert_eq!(restored("overview"), View::Home);
    assert_eq!(restored("transactions"), View::Ledger);
    for key in [
        "inbox",
        "rules",
        "trends",
        "budgets",
        "net_worth",
        "reviews",
        "forecast",
    ] {
        assert_eq!(restored(key), View::Home, "{key}");
    }
}

/// The Inbox and Rules aren't places but stay views: the status bar's
/// failing checks open the Inbox, and the dev driver's `show inbox` and
/// `show rules` reach both.
#[gpui_kit::test]
fn inbox_and_rules_open_from_the_status_bar_and_dev_driver(cx: &mut TestAppContext) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    crate::checks::fixture::seed(&mut orre_core::db::Database::open(&path).unwrap());
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let (shell, cx) = cx.add_window_view(move |window, cx| {
        ShellView::from_database(View::Home, Ok(path), window, cx)
    });
    cx.run_until_parked();
    redraw(cx);
    assert!(
        shows("status-balance-checks", cx),
        "the fixture has a failing check"
    );
    cx.update(|window, cx| window.click("status-balance-checks", cx));
    cx.run_until_parked();
    assert_eq!(view(&shell, cx), View::Inbox);

    for (key, expected) in [("rules", View::Rules), ("inbox", View::Inbox)] {
        cx.update(|window, cx| shell.update(cx, |shell, cx| shell.show(View::Home, window, cx)));
        redraw(cx);
        let shown = View::from_key(key).expect("a view");
        cx.update(|window, cx| shell.update(cx, |shell, cx| shell.show(shown, window, cx)));
        assert_eq!(view(&shell, cx), expected, "show {key}");
    }
}

/// The status bar keeps its items: with AI access off, its "AI access
/// off" item is still there, beside the sidebar's row.
#[gpui_kit::test]
fn the_status_bar_is_unchanged(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        init(cx);
    });
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let accounts = cx.new(|_| Accounts::fixture(accounts::fixture::accounts()));
        let settings = cx.new(SettingsView::fixture_off);
        ShellView::with_settings(View::Home, accounts, settings, window, cx)
    });
    redraw(cx);
    assert_eq!(cx.update(|_, cx| shell.read(cx).status(cx).ai), Ai::Off);
    assert!(shows("status-ai-access", cx));
    cx.update(|window, cx| window.click("status-ai-access", cx));
    assert!(settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Home, "the view stays under it");
    let section = cx.update(|_, cx| shell.read(cx).settings().read(cx).section());
    assert_eq!(section, Section::Clients);
}

/// A dialog that only closes: for the dialog slot's tests.
struct Probe;

impl gpui_kit::EventEmitter<DialogClosed> for Probe {}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::div()
    }
}

fn top_is(
    shell: &Entity<ShellView>,
    entity: gpui_kit::EntityId,
    cx: &mut VisualTestContext,
) -> bool {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .dialog()
            .is_some_and(|dialog| dialog.entity_id() == entity)
    })
}

#[gpui_kit::test]
fn a_stacked_dialog_needs_a_base(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let probe = cx.new(|_| Probe);
            shell.stack_dialog(probe, window, cx);
        })
    });
    assert!(
        cx.update(|_, cx| shell.read(cx).dialog().is_none()),
        "nothing to stack over: nothing opens"
    );
}

#[gpui_kit::test]
fn closing_a_stacked_dialog_goes_back_to_its_base(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.open_settings(None, window, cx)));
    let settings = cx.update(|_, cx| shell.read(cx).settings.entity_id());
    assert!(top_is(&shell, settings, cx), "Settings alone");

    let probe = cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let probe = cx.new(|_| Probe);
            shell.stack_dialog(probe.clone(), window, cx);
            probe
        })
    });
    redraw(cx);
    assert!(top_is(&shell, probe.entity_id(), cx), "stacked on top");
    assert!(settings_open(&shell, cx), "Settings still under it");

    cx.update(|_, cx| probe.update(cx, |_, cx| cx.emit(DialogClosed)));
    cx.run_until_parked();
    assert!(top_is(&shell, settings, cx), "back to Settings");
}

#[gpui_kit::test]
fn a_dialog_that_replaces_settings_gives_it_back(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.open_settings(None, window, cx)));
    let probe = cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let probe = cx.new(|_| Probe);
            shell.replace_settings(probe.clone(), window, cx);
            probe
        })
    });
    assert!(top_is(&shell, probe.entity_id(), cx));
    assert!(!settings_open(&shell, cx), "one scrim, one dialog");

    cx.update(|_, cx| probe.update(cx, |_, cx| cx.emit(DialogClosed)));
    cx.run_until_parked();
    assert!(settings_open(&shell, cx), "Settings is back");
}

/// `close_dialog` closes as the dialog on top's own Cancel would: a stacked
/// one goes back to its base, one in Settings' place gives Settings back.
#[gpui_kit::test]
fn close_dialog_closes_the_top_one_as_its_cancel_would(cx: &mut TestAppContext) {
    let (shell, cx) = open_shell(cx, View::Ledger);
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.open_settings(None, window, cx)));
    let close = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| shell.update(cx, |shell, cx| shell.close_dialog(window, cx)));
        cx.run_until_parked();
    };
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let probe = cx.new(|_| Probe);
            shell.stack_dialog(probe, window, cx)
        })
    });
    close(cx);
    assert!(
        settings_open(&shell, cx),
        "the stacked one closed, Settings stays"
    );

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let probe = cx.new(|_| Probe);
            shell.replace_settings(probe, window, cx)
        })
    });
    assert!(!settings_open(&shell, cx));
    close(cx);
    assert!(settings_open(&shell, cx), "Settings is back");

    close(cx);
    assert!(!settings_open(&shell, cx), "then Settings itself closes");
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_none()));
}

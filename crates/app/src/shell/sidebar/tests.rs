use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput, Role,
    TestAppContext, VisualTestContext, WindowOptions,
};
use orre_core::access_log::{self, NewEntry, Outcome};
use orre_core::db::Database;
use orre_core::inbox as core_inbox;
use orre_core::mcp_client::{self, AccessLevel, ClientName, Enabling};
use orre_core::setting;
use tempfile::TempDir;

use super::*;
use crate::accounts::{self, Accounts};
use crate::settings::{Section, SettingsView};
use crate::shell::describe::SidebarDescription;
use crate::shell::window_state::WindowStore;
use crate::shell::{SAVE_DELAY, ShellView, View};
use crate::theme::tokens::v0_2::{color, size, spacing, typography};
use crate::ui::nav_item::NAV_COUNT_COLOR;
use crate::ui::tests::contrast;

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        crate::shell::init(cx);
    });
}

/// The shell on `view` in a real window with `Root`, which binds Tab, with
/// Settings from `settings`.
fn open(
    cx: &mut TestAppContext,
    view: View,
    settings: fn(&mut gpui_kit::Context<SettingsView>) -> SettingsView,
) -> (Entity<ShellView>, VisualTestContext) {
    init(cx);
    let (window, shell) = cx
        .update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| {
                    let accounts = cx.new(|_| Accounts::fixture(accounts::fixture::accounts()));
                    let settings = cx.new(settings);
                    ShellView::with_settings(view, accounts, settings, window, cx)
                })
            })
        })
        .expect("open test window");
    let mut cx = VisualTestContext::from_window(window, cx);
    redraw(&mut cx);
    (shell, cx)
}

/// The shell on Home over the database at `path`, in a real window,
/// keeping its window state there as `orre` does.
fn open_database(
    cx: &mut TestAppContext,
    path: std::path::PathBuf,
) -> (Entity<ShellView>, VisualTestContext) {
    init(cx);
    let (window, shell) = cx
        .update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| {
                    let store = WindowStore::new(path.clone());
                    let mut shell = ShellView::from_database(View::Home, Ok(path), window, cx);
                    shell.keep_window_state(store, window, cx);
                    shell
                })
            })
        })
        .expect("open test window");
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.run_until_parked();
    redraw(&mut cx);
    (shell, cx)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    redraw(cx);
}

fn shows(id: &str, cx: &mut VisualTestContext) -> bool {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(move |window, _| window.try_find(id).is_some())
}

fn focused(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> Option<Item> {
    cx.update(|window, cx| shell.read(cx).sidebar.focused(window))
}

fn sidebar(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> SidebarDescription {
    cx.update(|window, cx| shell.read(cx).describe(window, cx).sidebar)
}

fn view(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> View {
    cx.update(|_, cx| shell.read(cx).view())
}

fn settings_open(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| shell.read(cx).settings_open())
}

/// Puts keyboard focus on `item`, as Tab or ↓ would.
fn focus(item: Item, shell: &Entity<ShellView>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let handle = shell.read(cx).sidebar.handle(item).clone();
        handle.focus(window, cx);
    });
    redraw(cx);
}

/// Whether focus is in the dialog: on Settings' list, where opening it on
/// Clients, Access log or Backups puts it (every caller opens it on
/// Clients; MonthStart would put it on the tabs instead), so not on a
/// sidebar item or the shell.
fn focus_in_the_dialog(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let shell = shell.read(cx);
        shell.sidebar.focused(window).is_none() && shell.settings().read(cx).list_is_focused(window)
    })
}

/// Whether focus is on MCP's footer kill switch, where the AI row and the
/// status bar's AI item open Settings, so not on a sidebar item or the shell.
fn focus_on_the_kill_switch(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let shell = shell.read(cx);
        shell.sidebar.focused(window).is_none()
            && shell.settings().read(cx).kill_switch_is_focused(window)
    })
}

#[test]
fn the_brand_is_the_ink_mark_and_the_capitalised_wordmark() {
    // SLI-185: the mark is `ink`, no longer the accent (SLI-108's `iris`).
    // SLI-108, moved here from the title bar: the mark isn't the logo's
    // orange, and the wordmark reads "ORRE" in its own type.
    assert_eq!(BRAND.mark, color::INK);
    assert_ne!(BRAND.mark, color::ACCENT, "not the accent");
    assert_ne!(BRAND.mark, gpui_kit::rgb(0xFF6B1A), "not the logo's orange");
    assert_eq!(BRAND.wordmark, "ORRE");
    assert_eq!(WORDMARK, typography::WORDMARK);
}

#[test]
fn the_places_are_the_views_that_are_places() {
    assert_eq!(Place::ALL.map(Place::view), View::PLACES);
    for place in Place::ALL {
        assert!(place.view().is_place(), "{place:?}");
        assert_eq!(place.label(), place.view().label());
    }
    assert_eq!(
        Place::ALL.map(Place::element_id),
        ["nav-home", "nav-ledger", "nav-accounts"]
    );
    assert_eq!(
        Place::ALL.map(Place::glyph),
        [Glyph::Home, Glyph::Ledger, Glyph::Account]
    );
    assert_eq!(Place::ALL.map(Place::index), [0, 1, 2]);
    assert_eq!(SETTINGS_ID, "nav-settings");
}

#[test]
fn the_sidebar_is_drawn_with_the_layout_tokens() {
    assert_eq!(size::SIDEBAR, gpui_kit::px(224.));
    assert_eq!(BLOCK_PADDING, spacing::S4);
    assert_eq!(INLINE_PADDING, spacing::S3);
    assert_eq!(GROUP_GAP, spacing::S6);
}

#[gpui_kit::test]
fn the_sidebar_has_the_wordmark_places_foot_and_storage_line(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Ledger, SettingsView::fixture);
    let cx = &mut cx;
    for id in [
        WORDMARK_ID,
        "nav-home",
        "nav-ledger",
        "nav-accounts",
        IMPORT_ID,
        SETTINGS_ID,
        STORAGE_ID,
    ] {
        assert!(shows(id, cx), "{id}");
    }
    assert!(!shows(AI_OFF_ID, cx), "AI access is on");
    assert_eq!(
        sidebar(&shell, cx),
        SidebarDescription {
            places: vec![("Home", false), ("Ledger", true), ("Accounts", false)],
            foot: vec![("Import a file", false), ("Settings", false)],
            ai_access_off: None,
            storage: "Stored on this computer",
        }
    );
    // Top to bottom.
    let top = |id: &str, cx: &mut VisualTestContext| {
        let id = gpui_kit::SharedString::from(id.to_owned());
        cx.update(move |window, _| window.find(id).bounds().origin.y)
    };
    let order = [
        WORDMARK_ID,
        "nav-home",
        "nav-ledger",
        "nav-accounts",
        IMPORT_ID,
        SETTINGS_ID,
        STORAGE_ID,
    ];
    let tops: Vec<_> = order.iter().map(|id| top(id, cx)).collect();
    assert!(tops.is_sorted(), "{tops:?}");
    // The sidebar is 224 wide, at the window's left edge.
    let bounds = cx.update(|window, _| window.find(SIDEBAR_ID).bounds());
    assert_eq!(bounds.size.width, size::SIDEBAR);
    assert_eq!(bounds.origin.x, gpui_kit::px(0.));
}

/// Places are links (they go somewhere, and the current one is selected);
/// the foot's items are buttons (they act: a dialog, Settings).
#[gpui_kit::test]
fn the_nav_items_have_a_role_and_their_label_as_name(cx: &mut TestAppContext) {
    let (_shell, mut cx) = open(cx, View::Home, SettingsView::fixture);
    let cx = &mut cx;
    let read = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(move |window, _| {
            let item = window.find(id);
            (
                item.role(),
                item.label().map(str::to_owned),
                item.selected(),
            )
        })
    };
    assert_eq!(
        read("nav-home", cx),
        (Some(Role::Link), Some("Home".into()), Some(true))
    );
    assert_eq!(
        read("nav-ledger", cx),
        (Some(Role::Link), Some("Ledger".into()), Some(false))
    );
    assert_eq!(
        read("nav-accounts", cx),
        (Some(Role::Link), Some("Accounts".into()), Some(false))
    );
    assert_eq!(read(IMPORT_ID, cx).0, Some(Role::Button));
    assert_eq!(read(IMPORT_ID, cx).1.as_deref(), Some("Import a file"));
    assert_eq!(read("nav-settings", cx).0, Some(Role::Button));
    assert_eq!(read("nav-settings", cx).1.as_deref(), Some("Settings"));
    let nav = cx.update(|window, _| window.find(SIDEBAR_ID).role());
    assert_eq!(nav, Some(Role::Navigation));
}

#[gpui_kit::test]
fn up_and_down_move_focus_through_the_sidebar(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Ledger, SettingsView::fixture);
    let cx = &mut cx;
    assert_eq!(focused(&shell, cx), None);
    press("tab", cx);
    assert_eq!(
        focused(&shell, cx),
        Some(Item::Place(Place::Home)),
        "Tab reaches the nav"
    );
    let mut seen = Vec::new();
    for _ in 0..5 {
        press("down", cx);
        seen.push(focused(&shell, cx));
    }
    assert_eq!(
        seen,
        [
            Some(Item::Place(Place::Ledger)),
            Some(Item::Place(Place::Accounts)),
            Some(Item::Import),
            Some(Item::Settings),
            Some(Item::Settings),
        ],
        "↓ stops at the last item while AI access is on"
    );
    press("up up", cx);
    assert_eq!(focused(&shell, cx), Some(Item::Place(Place::Accounts)));
    assert_eq!(view(&shell, cx), View::Ledger, "moving doesn't open");
    let described = cx.update(|window, cx| shell.read(cx).describe(window, cx).focus);
    assert_eq!(described.as_deref(), Some("Accounts"));
}

#[gpui_kit::test]
fn enter_opens_the_focused_place(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture);
    let cx = &mut cx;
    press("tab down enter", cx);
    assert_eq!(view(&shell, cx), View::Ledger);
    assert_eq!(
        focused(&shell, cx),
        Some(Item::Place(Place::Ledger)),
        "focus stays on the item"
    );
    press("down enter", cx);
    assert_eq!(view(&shell, cx), View::Accounts);
    // ↵ on Settings opens its dialog over the view, with focus in it.
    press("down down enter", cx);
    assert!(settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Accounts, "the view stays under it");
    assert_eq!(
        on_clients(&shell, cx),
        (true, View::Accounts, Section::Clients)
    );
    assert!(focus_in_the_dialog(&shell, cx));
    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    // ↵ on "Import a file" opens Import.
    focus(Item::Import, &shell, cx);
    press("enter", cx);
    assert!(
        cx.update(|_, cx| shell.read(cx).dialog().is_some()),
        "Import a file"
    );
    assert_eq!(view(&shell, cx), View::Accounts);
}

/// The foot's Settings item opens Settings as a dialog over the open view,
/// and focus goes into it, not back onto the item; Done closes it.
#[gpui_kit::test]
fn the_settings_row_opens_the_dialog_over_the_view(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Ledger, SettingsView::fixture);
    let cx = &mut cx;
    cx.update(|window, cx| window.click(SETTINGS_ID, cx));
    redraw(cx);
    assert!(settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Ledger, "the view stays under it");
    assert_eq!(
        on_clients(&shell, cx),
        (true, View::Ledger, Section::Clients)
    );
    assert!(focus_in_the_dialog(&shell, cx), "not on {SETTINGS_ID}");
    cx.update(|window, cx| window.click("settings-done", cx));
    redraw(cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(view(&shell, cx), View::Ledger);
}

/// ↵ on a focused item runs it once, with the shell's keys (and every
/// button's, which `shell::init` binds) in place: a place opens with no
/// dialog, and the AI row opens Settings on MCP over the view.
#[gpui_kit::test]
fn enter_on_a_focused_nav_item_and_the_ai_row_activates_them_once(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture_off);
    let cx = &mut cx;
    press("tab down", cx);
    assert_eq!(focused(&shell, cx), Some(Item::Place(Place::Ledger)));
    press("enter", cx);
    assert_eq!(view(&shell, cx), View::Ledger);
    assert!(cx.update(|_, cx| shell.read(cx).dialog().is_none()));
    assert!(!settings_open(&shell, cx));

    focus(Item::AiAccessOff, &shell, cx);
    assert_eq!(focused(&shell, cx), Some(Item::AiAccessOff));
    press("enter", cx);
    assert_eq!(
        on_clients(&shell, cx),
        (true, View::Ledger, Section::Clients)
    );
    assert!(focus_on_the_kill_switch(&shell, cx));
    let shown = cx.update(|window, cx| shell.read(cx).describe(window, cx));
    assert_eq!(shown.view, "Settings");
    assert_eq!(shown.dialog, None, "Settings alone, nothing over it");
}

// AI access off (SLI-175) --------------------------------------------------------

#[gpui_kit::test]
fn the_ai_access_row_shows_only_while_access_is_off(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture_off);
    let cx = &mut cx;
    assert!(shows(AI_OFF_ID, cx));
    assert_eq!(sidebar(&shell, cx).ai_access_off, Some(AI_OFF_NAME));
    let label = cx.update(|window, _| window.find(AI_OFF_ID).label().map(str::to_owned));
    assert_eq!(label.as_deref(), Some(AI_OFF_NAME));
    // Between Settings and the storage line.
    let top = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(move |window, _| window.find(id).bounds().origin.y)
    };
    assert!(top("nav-settings", cx) < top(AI_OFF_ID, cx));
    assert!(top(AI_OFF_ID, cx) < top(STORAGE_ID, cx));
    let height = cx.update(|window, _| window.find(AI_OFF_ID).bounds().size.height);
    assert_eq!(height, spacing::S6, "a 24px row");
}

#[gpui_kit::test]
fn the_ai_access_row_is_absent_while_access_is_on(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture);
    let cx = &mut cx;
    assert!(!shows(AI_OFF_ID, cx));
    assert_eq!(sidebar(&shell, cx).ai_access_off, None);
}

#[gpui_kit::test]
fn its_accessible_name(cx: &mut TestAppContext) {
    assert_eq!(AI_OFF_NAME, "AI access is off. Open Settings, MCP");
    assert_eq!(AI_OFF_LABEL, "AI access is off");
    let (_shell, mut cx) = open(cx, View::Home, SettingsView::fixture_off);
    let cx = &mut cx;
    let (role, name) = cx.update(|window, _| {
        let row = window.find(AI_OFF_ID);
        (row.role(), row.label().map(str::to_owned))
    });
    assert_eq!(role, Some(Role::Button));
    assert_eq!(
        name.as_deref(),
        Some("AI access is off. Open Settings, MCP")
    );
}

#[gpui_kit::test]
fn it_comes_after_settings_in_tab_order(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture_off);
    let cx = &mut cx;
    press("tab tab tab tab tab", cx);
    assert_eq!(focused(&shell, cx), Some(Item::Settings));
    press("tab", cx);
    assert_eq!(focused(&shell, cx), Some(Item::AiAccessOff), "Tab");
    press("up", cx);
    assert_eq!(focused(&shell, cx), Some(Item::Settings));
    press("down", cx);
    assert_eq!(focused(&shell, cx), Some(Item::AiAccessOff), "↓");
    press("down", cx);
    assert_eq!(
        focused(&shell, cx),
        Some(Item::AiAccessOff),
        "the last item"
    );
}

/// Every row of the `setting` table, as stored.
fn setting_rows(path: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let connection = rusqlite::Connection::open(path).unwrap();
    let mut statement = connection
        .prepare("SELECT key, CAST(value AS BLOB) FROM setting ORDER BY key")
        .unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The kill switch's row, as stored.
fn switch_row(rows: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    rows.iter()
        .find(|(key, _)| key == setting::MCP_ENABLED)
        .map(|(_, value)| value.clone())
}

/// The `app.window` row (the window's view and size), as stored.
fn window_row(rows: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    rows.iter()
        .find(|(key, _)| key == setting::WINDOW_STATE)
        .map(|(_, value)| value.clone())
}

/// Every row of `table`, every column sqlite lists for it (`PRAGMA
/// table_info`), in primary-key order: text as its bytes, anything else as
/// stored.
fn table_rows(path: &std::path::Path, table: &str) -> Vec<Vec<rusqlite::types::Value>> {
    let connection = rusqlite::Connection::open(path).unwrap();
    let mut columns: Vec<(i64, String)> = connection
        .prepare(&format!("PRAGMA table_info(\"{table}\")"))
        .unwrap()
        .query_map([], |row| Ok((row.get("pk")?, row.get("name")?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(!columns.is_empty(), "{table} exists");
    let select = columns
        .iter()
        .map(|(_, name)| {
            let column = format!("\"{name}\"");
            format!(
                "CASE WHEN typeof({column}) = 'text' THEN CAST({column} AS BLOB) ELSE {column} END"
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    columns.retain(|(pk, _)| *pk > 0);
    columns.sort();
    let order = if columns.is_empty() {
        "rowid".to_owned()
    } else {
        columns
            .iter()
            .map(|(_, name)| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut statement = connection
        .prepare(&format!(
            "SELECT {select} FROM \"{table}\" ORDER BY {order}"
        ))
        .unwrap();
    let width = statement.column_count();
    statement
        .query_map([], |row| {
            (0..width)
                .map(|i| row.get::<_, rusqlite::types::Value>(i))
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// Every call in `mcp_access_log`: client, tool and outcome, in order.
fn logged_calls(path: &std::path::Path) -> Vec<(String, String, String)> {
    let connection = rusqlite::Connection::open(path).unwrap();
    let mut statement = connection
        .prepare("SELECT client, tool, outcome FROM mcp_access_log ORDER BY id")
        .unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// Text as [`table_rows`] reads it: a BLOB of its bytes.
fn text(value: &str) -> rusqlite::types::Value {
    rusqlite::types::Value::Blob(value.as_bytes().to_vec())
}

/// `row`, as [`table_rows`] read it from `table`, by column name.
fn by_column(
    path: &std::path::Path,
    table: &str,
    row: &[rusqlite::types::Value],
) -> std::collections::BTreeMap<String, rusqlite::types::Value> {
    let connection = rusqlite::Connection::open(path).unwrap();
    let names: Vec<String> = connection
        .prepare(&format!("PRAGMA table_info(\"{table}\")"))
        .unwrap()
        .query_map([], |column| column.get("name"))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(names.len(), row.len(), "{table}: a whole row");
    names.into_iter().zip(row.iter().cloned()).collect()
}

/// The time now as the log stores it (`YYYY-MM-DDTHH:MM:SS.SSSZ`), so it
/// compares with `at` as text.
fn stored_now(path: &std::path::Path) -> String {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", [], |row| {
            row.get(0)
        })
        .unwrap()
}

/// The one call waiting in the pending file: its id and its time.
fn pending_call(path: &std::path::Path) -> (String, String) {
    let file = std::fs::read_to_string(access_log::pending::path(path)).unwrap();
    let lines: Vec<&str> = file.lines().collect();
    assert_eq!(lines.len(), 1, "one pending call: {file}");
    let line: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    (
        line["id"].as_str().unwrap().to_owned(),
        line["at"].as_str().unwrap().to_owned(),
    )
}

/// What [`seed_ai_history`] stored: an enabled client, and one call of
/// its logged an hour ago. No flow in these tests may change either.
struct AiHistory {
    call_id: i64,
    call_at: String,
}

/// The client the history is from. Not the pending call's (`codex`).
const HISTORY_CLIENT: &str = "claude-code";

/// Seeds the database at `path` with an enabled client and one earlier,
/// successful call of its, with every column the log takes from a call
/// set, so the byte-for-byte comparisons compare real rows.
fn seed_ai_history(path: &std::path::Path) -> AiHistory {
    let mut db = Database::open(path).unwrap();
    let client = ClientName::new(HISTORY_CLIENT).unwrap();
    mcp_client::enable_at(&mut db, &client, AccessLevel::Pseudonymous, Enabling::Added).unwrap();
    drop(db);
    // A raw insert: `access_log::append` times a call now, and the log is
    // append-only (no UPDATE), so this is how a call gets an earlier `at`.
    // An hour before now: strictly earlier than anything the flows log.
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .execute(
            "INSERT INTO mcp_access_log (at, client, tool, access_level, outcome, purpose, \
             args_redacted_json, row_count, result_hash, withheld_count) \
             VALUES (strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-1 hour'), ?1, \
             'spending_by_category', 'pseudonymous', 'ok', 'Monthly review', \
             '{\"month\":\"2026-11\"}', 3, 'seeded-hash', 1)",
            [HISTORY_CLIENT],
        )
        .unwrap();
    let call_id = connection.last_insert_rowid();
    let call_at = connection
        .query_row(
            "SELECT at FROM mcp_access_log WHERE id = ?1",
            [call_id],
            |row| row.get(0),
        )
        .unwrap();
    AiHistory { call_id, call_at }
}

/// Asserts the baseline holds exactly the seeded client and call, so a
/// later comparison is never empty against empty.
fn assert_seeded(
    history: &AiHistory,
    log: &[Vec<rusqlite::types::Value>],
    clients: &[Vec<rusqlite::types::Value>],
) {
    assert_eq!(log.len(), 1, "the seeded call is in the baseline");
    assert_eq!(
        log[0][0],
        rusqlite::types::Value::Integer(history.call_id),
        "{log:?}"
    );
    assert_eq!(clients.len(), 1, "the seeded client is in the baseline");
    assert_eq!(clients[0][0], text(HISTORY_CLIENT), "{clients:?}");
}

/// A scratch database with AI access off.
fn switched_off() -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    let mut db = Database::open(&path).unwrap();
    setting::set_mcp_enabled(&mut db, false).unwrap();
    (dir, path)
}

/// Lets a window-state save that's due land: [`SAVE_DELAY`] passes.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(SAVE_DELAY);
    cx.run_until_parked();
}

/// Saves a known window state into the database at `path`, as a window
/// closed earlier would have, and returns its row as stored. The test
/// window doesn't restore it (`open_database` opens with the default
/// options) and only saves when its own state changes, on release or on
/// quit, so the row must stay exactly this.
fn seed_window(path: &std::path::Path) -> Vec<u8> {
    WindowStore::new(path.to_owned()).save(&setting::WindowState {
        mode: setting::WindowMode::Windowed,
        x: 37,
        y: 41,
        width: 1234,
        height: 876,
        view: Some(View::Home.key().to_owned()),
    });
    window_row(&setting_rows(path)).expect("the window state is stored")
}

/// Whether Settings is open, the view under it, and Settings' section.
fn on_clients(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> (bool, View, Section) {
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        (
            shell.settings_open(),
            shell.view(),
            shell.settings().read(cx).section(),
        )
    })
}

/// Opening Settings writes: it reloads the clients, which flushes refused
/// calls into the access log. The view under it doesn't change, so the
/// window state isn't saved again, and closing it with Done doesn't save it
/// either. Nothing changes the switch, and nothing else is written.
#[gpui_kit::test]
fn clicking_or_entering_it_opens_settings_on_mcp_and_never_changes_the_switch(
    cx: &mut TestAppContext,
) {
    let (_dir, path) = switched_off();
    let history = seed_ai_history(&path);
    assert!(
        switch_row(&setting_rows(&path)).is_some(),
        "the switch is stored"
    );
    let seeded = seed_window(&path);
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    assert!(shows(AI_OFF_ID, cx), "read from the database");
    // The baseline is the database right before the first click: the
    // window has opened and settled, and any save its opening scheduled
    // has had SAVE_DELAY to land. Every `setting` row (`app.window`
    // included), the access log and the clients must stay as they are,
    // byte for byte, after each step below. The window state is the one
    // seeded before the window opened, so the checks compare a real row.
    settle(cx);
    let settings = setting_rows(&path);
    assert_eq!(
        window_row(&settings),
        Some(seeded),
        "opening the window didn't rewrite the seeded window state"
    );
    let log = table_rows(&path, "mcp_access_log");
    let clients = table_rows(&path, "mcp_client");
    assert_seeded(&history, &log, &clients);
    let unchanged = |step: &str, cx: &mut VisualTestContext| {
        settle(cx);
        assert!(
            !setting::mcp_enabled(&Database::open(&path).unwrap().reader().unwrap()).unwrap(),
            "{step}: the kill switch is still off"
        );
        let after = setting_rows(&path);
        assert_eq!(
            switch_row(&after),
            switch_row(&settings),
            "{step}: the switch's row, byte for byte"
        );
        assert_eq!(
            window_row(&after),
            window_row(&settings),
            "{step}: the window state, byte for byte"
        );
        assert_eq!(after, settings, "{step}: no setting changed");
        assert_eq!(
            table_rows(&path, "mcp_access_log"),
            log,
            "{step}: no call was pending, so none is logged, and the earlier one is as it was"
        );
        assert_eq!(
            table_rows(&path, "mcp_client"),
            clients,
            "{step}: the seeded client is as it was"
        );
    };

    cx.update(|window, cx| window.click(AI_OFF_ID, cx));
    cx.run_until_parked();
    assert_eq!(on_clients(&shell, cx), (true, View::Home, Section::Clients));
    unchanged("click", cx);

    // Closed with Done, Settings left on another section; then ↵ on the row.
    cx.update(|window, cx| window.click("settings-done", cx));
    redraw(cx);
    assert!(!settings_open(&shell, cx));
    unchanged("Done", cx);
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| {
            shell
                .settings()
                .update(cx, |settings, cx| settings.show(Section::Backups, cx));
        })
    });
    redraw(cx);
    // Closing Settings put focus back on the row that opened it.
    assert_eq!(focused(&shell, cx), Some(Item::AiAccessOff));
    press("enter", cx);
    assert_eq!(on_clients(&shell, cx), (true, View::Home, Section::Clients));
    unchanged("↵", cx);
    // Asked again while Settings is open (the scrim covers the row, so
    // through the shell): back on Clients, still off.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell
                .settings()
                .update(cx, |settings, cx| settings.show(Section::Backups, cx));
            shell.show_ai_clients(window, cx);
        })
    });
    redraw(cx);
    assert_eq!(on_clients(&shell, cx), (true, View::Home, Section::Clients));
    unchanged("asked again", cx);
    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    unchanged("esc", cx);
}

/// A call refused while the database couldn't be opened waits in the
/// pending file; opening Settings from the row (`activate`) moves exactly
/// it into the access log, no earlier row of the log changes, and the
/// switch, the other settings and the clients stay as they were.
fn opening_settings_logs_the_pending_call(
    cx: &mut TestAppContext,
    activate: impl FnOnce(&Entity<ShellView>, &mut VisualTestContext),
) {
    let (_dir, path) = switched_off();
    let started = stored_now(&path);
    let history = seed_ai_history(&path);
    let seeded = seed_window(&path);
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    // The baseline: the database once the window has opened and settled,
    // with the window state seeded before it opened.
    settle(cx);
    let settings = setting_rows(&path);
    assert_eq!(
        window_row(&settings),
        Some(seeded),
        "opening the window didn't rewrite the seeded window state"
    );
    let log = table_rows(&path, "mcp_access_log");
    let clients = table_rows(&path, "mcp_client");
    assert_seeded(&history, &log, &clients);
    access_log::pending::record(
        &path,
        &NewEntry {
            client: ClientName::new("codex").unwrap(),
            tool: "monthly_summary".to_owned(),
            access_level: None,
            outcome: Outcome::RefusedUnavailable,
            purpose: Some("Budget check".to_owned()),
            args_redacted_json: r#"{"months":3}"#.to_owned(),
            row_count: 0,
            result_hash: None,
            withheld_count: 0,
        },
    )
    .unwrap();
    let (pending_id, pending_at) = pending_call(&path);

    activate(&shell, cx);
    settle(cx);
    assert_eq!(on_clients(&shell, cx), (true, View::Home, Section::Clients));
    assert_eq!(
        logged_calls(&path),
        [
            (
                HISTORY_CLIENT.to_owned(),
                "spending_by_category".to_owned(),
                "ok".to_owned()
            ),
            (
                "codex".to_owned(),
                "monthly_summary".to_owned(),
                "refused_unavailable".to_owned()
            )
        ],
        "the flush logged exactly the pending call, after the earlier one"
    );
    let logged = table_rows(&path, "mcp_access_log");
    assert_eq!(logged.len(), log.len() + 1, "one call more");
    assert_eq!(logged[..log.len()], log[..], "no earlier call changed");
    // The flushed call, on every column of the log.
    use rusqlite::types::Value::{Integer, Null};
    let flushed = by_column(&path, "mcp_access_log", &logged[log.len()]);
    let expected: std::collections::BTreeMap<String, rusqlite::types::Value> = [
        ("id", Integer(history.call_id + 1)),
        ("at", text(&pending_at)),
        ("client", text("codex")),
        ("tool", text("monthly_summary")),
        ("access_level", Null),
        ("outcome", text("refused_unavailable")),
        ("purpose", text("Budget check")),
        ("args_redacted_json", text(r#"{"months":3}"#)),
        ("row_count", Integer(0)),
        ("result_hash", Null),
        ("withheld_count", Integer(0)),
        ("pending_id", text(&pending_id)),
        ("summarised_calls", Null),
    ]
    .into_iter()
    .map(|(column, value)| (column.to_owned(), value))
    .collect();
    assert_eq!(flushed, expected, "the flushed call, column by column");
    // Its time is when the call was refused: after the earlier call, and
    // not before this test started.
    assert!(
        pending_at > history.call_at,
        "{pending_at} > {}",
        history.call_at
    );
    assert!(pending_at >= started, "{pending_at} >= {started}");
    assert!(!setting::mcp_enabled(&Database::open(&path).unwrap().reader().unwrap()).unwrap());
    let after = setting_rows(&path);
    assert_eq!(
        switch_row(&after),
        switch_row(&settings),
        "nothing wrote the switch"
    );
    assert_eq!(after, settings, "no setting changed");
    assert_eq!(
        table_rows(&path, "mcp_client"),
        clients,
        "the seeded client is as it was"
    );
}

#[gpui_kit::test]
fn opening_settings_from_it_logs_a_pending_call_and_leaves_the_switch_off(cx: &mut TestAppContext) {
    opening_settings_logs_the_pending_call(cx, |_, cx| {
        cx.update(|window, cx| window.click(AI_OFF_ID, cx));
    });
}

#[gpui_kit::test]
fn entering_it_logs_a_pending_call_and_leaves_the_switch_off(cx: &mut TestAppContext) {
    opening_settings_logs_the_pending_call(cx, |shell, cx| {
        focus(Item::AiAccessOff, shell, cx);
        assert_eq!(focused(shell, cx), Some(Item::AiAccessOff));
        press("enter", cx);
    });
}

/// `key` down on the focused element, `is_held` as the platform says.
fn key_down(key: &'static str, is_held: bool, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(key).expect("a keystroke");
    cx.update(move |window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke,
                is_held,
                prefer_character_input: false,
            }),
            cx,
        );
    });
    cx.run_until_parked();
}

/// `key` released on the focused element.
fn key_up(key: &'static str, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(key).expect("a keystroke");
    cx.update(move |window, cx| {
        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
    });
    cx.run_until_parked();
}

/// Whether AI access is on, as stored and as Settings' switch shows it.
fn ai_access(
    shell: &Entity<ShellView>,
    path: &std::path::Path,
    cx: &mut VisualTestContext,
) -> (bool, bool) {
    let stored = setting::mcp_enabled(&Database::open(path).unwrap().reader().unwrap()).unwrap();
    let shown = cx.update(|_, cx| shell.read(cx).settings().read(cx).ai_on());
    (stored, shown)
}

/// F1 (SLI-157): ↵ held on the row opens Settings with focus on the kill
/// switch, and neither its repeats (with `is_held` or without, as X11
/// sends them) nor its release switch AI access on. A fresh press does:
/// Space, as the Settings dialog binds ↵ to its own Confirm.
#[gpui_kit::test]
fn a_held_enter_on_the_row_never_turns_ai_access_on(cx: &mut TestAppContext) {
    let (_dir, path) = switched_off();
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    focus(Item::AiAccessOff, &shell, cx);

    key_down("enter", false, cx);
    redraw(cx);
    assert_eq!(on_clients(&shell, cx), (true, View::Home, Section::Clients));
    assert!(focus_on_the_kill_switch(&shell, cx));
    for is_held in [true, true, false, false] {
        key_down("enter", is_held, cx);
        redraw(cx);
    }
    key_up("enter", cx);
    redraw(cx);
    assert_eq!(ai_access(&shell, &path, cx), (false, false), "still off");

    key_down("space", false, cx);
    key_up("space", cx);
    redraw(cx);
    assert_eq!(
        ai_access(&shell, &path, cx),
        (true, true),
        "a fresh press turns it on"
    );
}

/// The status bar's AI item takes no keyboard focus, so focus comes to
/// the kill switch with the pointer: the next press isn't held back, and
/// a held one switches it once (Space: the dialog binds ↵).
#[gpui_kit::test]
fn a_press_after_the_status_items_click_switches_once(cx: &mut TestAppContext) {
    let (_dir, path) = switched_off();
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    assert!(shows("status-ai-access", cx));
    cx.update(|window, cx| window.click("status-ai-access", cx));
    cx.run_until_parked();
    redraw(cx);
    assert_eq!(on_clients(&shell, cx), (true, View::Home, Section::Clients));
    assert_eq!(ai_access(&shell, &path, cx), (false, false));

    key_down("space", false, cx);
    redraw(cx);
    for is_held in [true, false] {
        key_down("space", is_held, cx);
        redraw(cx);
    }
    key_up("space", cx);
    redraw(cx);
    assert_eq!(ai_access(&shell, &path, cx), (true, true), "switched once");
}

#[test]
fn the_sidebar_reads_on_its_ground() {
    // Nav labels (text) and icons on the sidebar and on the hover fill.
    for ground in [color::SIDEBAR, color::SURFACE] {
        for (label, icon) in [(color::INK_2, color::MUTED), (color::INK, color::INK)] {
            if ground == color::SIDEBAR || label == color::INK {
                assert!(
                    contrast(label, ground) >= 4.5,
                    "label {label:?} on {ground:?}"
                );
                assert!(contrast(icon, ground) >= 3., "icon {icon:?} on {ground:?}");
            }
        }
    }
    // The storage line is text the user reads; its icon is faint too.
    assert!(contrast(STORAGE_COLOR, color::SIDEBAR) >= 4.5);
    // The mark beside the wordmark is a non-text graphic.
    let mark = contrast(BRAND.mark, color::SIDEBAR);
    assert!(mark >= 3., "the mark: {mark:.2}:1");
    assert!(contrast(color::INK, color::SIDEBAR) >= 4.5, "the wordmark");
}

// The Inbox count on Home (SLI-184) ---------------------------------------------

/// Files `n` rule suggestions from an AI client into the database at
/// `path`, as the MCP server would, and returns their ids.
fn file_suggestions(path: &std::path::Path, n: usize) -> Vec<core_inbox::SuggestionId> {
    let mut db = Database::open(path).unwrap();
    let client = ClientName::new("claude-code").unwrap();
    (0..n)
        .map(|i| {
            core_inbox::file_suggestion(
                &mut db,
                &client,
                &core_inbox::NewSuggestion {
                    kind: core_inbox::SuggestionKind::Rule,
                    payload: serde_json::json!({"match_field": "description",
                        "match_kind": "contains", "pattern": format!("SHOP {i}"),
                        "actions": [{"kind": "set_category", "value": "bills"}]}),
                    rationale: None,
                },
            )
            .unwrap()
            .id
        })
        .collect()
}

/// A database with `n` pending suggestions from an AI client.
fn with_suggestions(n: usize) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    file_suggestions(&path, n);
    (dir, path)
}

/// The shell on `view` over the database at `path`, watching it for
/// another process's writes as `orre` does, everything read.
fn open_watched(
    cx: &mut TestAppContext,
    path: std::path::PathBuf,
    view: View,
) -> (Entity<ShellView>, VisualTestContext) {
    init(cx);
    let watched = crate::shell::live::baseline(&path);
    let (window, shell) = cx
        .update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| {
                    let mut shell = ShellView::from_database(view, Ok(path), window, cx);
                    shell.watch(watched, cx);
                    shell
                })
            })
        })
        .expect("open test window");
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.run_until_parked();
    redraw(&mut cx);
    (shell, cx)
}

/// One live check, as the timer runs it, then a frame.
fn check_changes(shell: &Entity<ShellView>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| shell.update(cx, |shell, cx| shell.check_changes(cx)));
    cx.run_until_parked();
    redraw(cx);
}

/// The count drawn at the end of the Home row, if one is.
fn home_count(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, _| {
        window
            .try_find(HOME_COUNT_ID)
            .map(|count| count.label().unwrap_or_default().to_owned())
    })
}

#[gpui_kit::test]
fn the_home_row_ends_with_the_inbox_count(cx: &mut TestAppContext) {
    let (_dir, path) = with_suggestions(3);
    let (shell, mut cx) = open_watched(cx, path, View::Ledger);
    let cx = &mut cx;
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).inbox().read(cx).badge()),
        3
    );
    assert_eq!(home_count(cx).as_deref(), Some("3"));
    // It is the rightmost thing on the row, after the ⌘1 lane, inside the
    // row's 8px padding.
    let (row, count) = cx.update(|window, _| {
        (
            window.find("nav-home").bounds(),
            window.find(HOME_COUNT_ID).bounds(),
        )
    });
    assert_eq!(
        count.right(),
        row.right() - spacing::S2,
        "{row:?} {count:?}"
    );
    assert!(
        count.left() > row.right() - spacing::S2 - spacing::S6,
        "after the shortcut lane: {row:?} {count:?}"
    );
    // The row is still Home, by name: the count doesn't rename it.
    let label = cx.update(|window, _| window.find("nav-home").label().map(str::to_owned));
    assert_eq!(label.as_deref(), Some("Home"));
    // No other place counts anything.
    assert_eq!(
        cx.update(|window, _| window.find_all(HOME_COUNT_ID).len()),
        1
    );
}

#[gpui_kit::test]
fn the_home_row_shows_no_count_at_zero(cx: &mut TestAppContext) {
    let (_dir, path) = with_suggestions(0);
    let (shell, mut cx) = open_watched(cx, path, View::Ledger);
    let cx = &mut cx;
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).inbox().read(cx).badge()),
        0
    );
    assert_eq!(home_count(cx), None, "no element, never a 0");
    assert!(shows("nav-home", cx));
}

#[gpui_kit::test]
fn the_count_follows_suggestions_arriving_and_clearing_live(cx: &mut TestAppContext) {
    let (_dir, path) = with_suggestions(0);
    let (shell, mut cx) = open_watched(cx, path.clone(), View::Ledger);
    let cx = &mut cx;
    assert_eq!(home_count(cx), None);

    // Another process files two: the next check shows them, no reload.
    let filed = file_suggestions(&path, 2);
    check_changes(&shell, cx);
    assert_eq!(home_count(cx).as_deref(), Some("2"));

    // One is rejected in a terminal: the count drops.
    let mut db = Database::open(&path).unwrap();
    core_inbox::reject(&mut db, filed[0], None).unwrap();
    check_changes(&shell, cx);
    assert_eq!(home_count(cx).as_deref(), Some("1"));

    // The last one goes: the count goes with it.
    core_inbox::reject(&mut db, filed[1], None).unwrap();
    check_changes(&shell, cx);
    assert_eq!(home_count(cx), None);
    assert_eq!(view(&shell, cx), View::Ledger, "nothing navigated");
}

/// The row with a count still opens Home, from its label or its count.
#[gpui_kit::test]
fn the_home_row_with_a_count_still_opens_home(cx: &mut TestAppContext) {
    let (_dir, path) = with_suggestions(3);
    let (shell, mut cx) = open_watched(cx, path, View::Ledger);
    let cx = &mut cx;
    cx.update(|window, cx| window.click("nav-home", cx));
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Home);

    cx.update(|window, cx| window.click("nav-ledger", cx));
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Ledger);
    cx.update(|window, cx| window.click(HOME_COUNT_ID, cx));
    redraw(cx);
    assert_eq!(view(&shell, cx), View::Home, "clicking the count");
    assert_eq!(
        home_count(cx).as_deref(),
        Some("3"),
        "opening Home clears nothing"
    );

    // ↵ on the focused row opens it too.
    cx.update(|window, cx| window.click("nav-ledger", cx));
    focus(Item::Place(Place::Home), &shell, cx);
    press("enter", cx);
    assert_eq!(view(&shell, cx), View::Home);
}

#[test]
fn the_count_reads_on_the_sidebar() {
    // A plain number in `ink-2`: text, so 4.5:1 on the `sidebar` ground.
    assert_eq!(NAV_COUNT_COLOR, color::INK_2);
    let ratio = contrast(NAV_COUNT_COLOR, color::SIDEBAR);
    assert!(ratio >= 4.5, "count on sidebar: {ratio:.2}:1");
    // Home is usually current, and the row fills on hover: the count
    // reads on those fills too.
    for fill in [color::SURFACE, color::SURFACE_HOVER] {
        let ratio = contrast(NAV_COUNT_COLOR, fill);
        assert!(ratio >= 4.5, "count on {fill:?}: {ratio:.2}:1");
    }
}

// SLI-181: macOS draws the window's traffic lights at the top left, over
// the sidebar. There the sidebar keeps a strip clear for them, which drags
// the window; elsewhere it is drawn as before.

/// The window sizes the inset tests are checked at.
const WINDOW_SIZES: [(f32, f32); 2] = [(1440., 900.), (1280., 800.)];

/// The sidebar rows, top to bottom; none may sit under the traffic lights.
const ROWS: [&str; 5] = [
    "nav-home",
    "nav-ledger",
    "nav-accounts",
    IMPORT_ID,
    SETTINGS_ID,
];

fn drawn(id: &str, cx: &mut VisualTestContext) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    let id = gpui_kit::SharedString::from(id.to_owned());
    cx.update(move |window, _| window.find(id).bounds())
}

fn resize(width: f32, height: f32, cx: &mut VisualTestContext) {
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height)));
    redraw(cx);
}

/// Off macOS nothing moves: the wordmark 16px under the sidebar's top, the
/// places where they were before SLI-181 (measured at da5fcbc), and no strip.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
fn off_macos_the_sidebar_top_is_unchanged_and_has_no_inset(cx: &mut TestAppContext) {
    let (_shell, mut cx) = open(cx, View::Ledger, SettingsView::fixture);
    let cx = &mut cx;
    for (width, height) in WINDOW_SIZES {
        resize(width, height, cx);
        let sidebar = drawn(SIDEBAR_ID, cx);
        assert_eq!(sidebar.size.width, size::SIDEBAR, "{width}x{height}");
        assert_eq!(sidebar.origin.x, gpui_kit::px(0.), "{width}x{height}");
        let wordmark = drawn(WORDMARK_ID, cx);
        assert_eq!(
            wordmark.top() - sidebar.top(),
            gpui_kit::px(16.),
            "{width}x{height}"
        );
        let tops: Vec<f32> = [WORDMARK_ID, "nav-home", "nav-ledger", "nav-accounts"]
            .iter()
            .map(|id| f32::from(drawn(id, cx).top() - sidebar.top()))
            .collect();
        assert_eq!(tops, PINNED_TOPS, "{width}x{height}");
        let rows: Vec<_> = ROWS.iter().map(|id| drawn(id, cx).top()).collect();
        assert!(rows.is_sorted(), "{width}x{height}: {rows:?}");
        assert!(!shows(TOP_INSET_ID, cx), "{width}x{height}: no strip");
    }
}

/// The wordmark and places' tops under the sidebar's top off macOS, as
/// measured at da5fcbc (the same at both window sizes).
#[cfg(not(target_os = "macos"))]
const PINNED_TOPS: [f32; 4] = [16.0, 70.0, 104.0, 138.0];

/// Runs everywhere: the macOS branch of the layout, and where the inset
/// comes from.
#[test]
fn the_macos_inset_clears_the_traffic_lights() {
    // The lights' bottom edge in the default 28px title band: 7px + 14px.
    let lights_bottom = gpui_kit::px(21.);
    let clearance = gpui_kit::px(7.);
    assert_eq!(MACOS_TRAFFIC_LIGHT_INSET, gpui_kit::px(28.));
    assert_eq!(top_padding(true), MACOS_TRAFFIC_LIGHT_INSET);
    assert!(top_padding(true) >= lights_bottom + clearance);
    assert_eq!(top_padding(false), BLOCK_PADDING);
}

/// On macOS the strip covers the sidebar's top, as tall as the inset, and
/// the wordmark and every row start below it. Compiled everywhere, run on
/// macOS only (`on_macos_the_rows_start_below_the_traffic_lights`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn assert_the_rows_start_below_the_inset(cx: &mut VisualTestContext) {
    for (width, height) in WINDOW_SIZES {
        resize(width, height, cx);
        let sidebar = drawn(SIDEBAR_ID, cx);
        let strip = drawn(TOP_INSET_ID, cx);
        assert_eq!(strip.top(), sidebar.top(), "{width}x{height}");
        assert_eq!(strip.left(), sidebar.left(), "{width}x{height}");
        assert_eq!(
            strip.size.height, MACOS_TRAFFIC_LIGHT_INSET,
            "{width}x{height}"
        );
        let wordmark = drawn(WORDMARK_ID, cx);
        assert!(
            wordmark.top() >= sidebar.top() + MACOS_TRAFFIC_LIGHT_INSET,
            "{width}x{height}: wordmark at {:?}",
            wordmark.top()
        );
        assert!(!strip.intersects(&wordmark), "{width}x{height}: wordmark");
        for id in ROWS {
            let row = drawn(id, cx);
            assert!(
                row.top() >= sidebar.top() + MACOS_TRAFFIC_LIGHT_INSET,
                "{width}x{height}: {id} at {:?}",
                row.top()
            );
            assert!(!strip.intersects(&row), "{width}x{height}: {id}");
        }
    }
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn on_macos_the_rows_start_below_the_traffic_lights(cx: &mut TestAppContext) {
    let (_shell, mut cx) = open(cx, View::Ledger, SettingsView::fixture);
    assert_the_rows_start_below_the_inset(&mut cx);
}

/// A window holding only the strip, at the top of a 224px column.
struct InsetHost;

impl gpui_kit::Render for InsetHost {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl IntoElement {
        div().relative().w(size::SIDEBAR).h_full().child(TopInset)
    }
}

fn open_inset(cx: &mut TestAppContext) -> VisualTestContext {
    init(cx);
    let (window, _host) = cx
        .update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| InsetHost))
        })
        .expect("open test window");
    let mut cx = VisualTestContext::from_window(window, cx);
    redraw(&mut cx);
    cx
}

/// The test platform's `zoom` is `unimplemented!()`, so a double click that
/// reaches `window.zoom_window()` panics with "not implemented". A double
/// click without a move reaches no other platform call.
#[gpui_kit::test]
#[should_panic(expected = "not implemented")]
fn double_clicking_the_inset_zooms_the_window(cx: &mut TestAppContext) {
    let mut cx = open_inset(cx);
    let at = drawn(TOP_INSET_ID, &mut cx).center();
    for click_count in [1, 2] {
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position: at,
            modifiers: gpui_kit::Modifiers::none(),
            button: gpui_kit::MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui_kit::MouseUpEvent {
            position: at,
            modifiers: gpui_kit::Modifiers::none(),
            button: gpui_kit::MouseButton::Left,
            click_count,
        });
    }
}

/// As above, for `start_window_move`: pressing on the strip and moving
/// moves the window.
#[gpui_kit::test]
#[should_panic(expected = "not implemented")]
fn dragging_the_inset_moves_the_window(cx: &mut TestAppContext) {
    let mut cx = open_inset(cx);
    let at = drawn(TOP_INSET_ID, &mut cx).center();
    let modifiers = gpui_kit::Modifiers::none();
    cx.simulate_mouse_down(at, gpui_kit::MouseButton::Left, modifiers);
    let to = gpui_kit::point(at.x + gpui_kit::px(10.), at.y);
    cx.simulate_mouse_move(to, gpui_kit::MouseButton::Left, modifiers);
}

// Focus back on Settings' opener (SLI-182) ---------------------------------------------

/// Whether the window root has focus.
fn on_the_root(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| shell.read(cx).focus.is_focused(window))
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click(id, cx));
    cx.run_until_parked();
    redraw(cx);
}

/// The three ways Settings closes: Esc, the close button and Done.
const CLOSERS: [fn(&mut VisualTestContext); 3] = [
    |cx| press("escape", cx),
    |cx| click(crate::ui::dialog::CLOSE_ID, cx),
    |cx| click("settings-done", cx),
];

/// Opens Settings from `row`, closes it with `close`, and checks focus is
/// back on `row`, never on the window root.
fn settings_from_a_row_closed_returns_focus_to_it(
    cx: &mut TestAppContext,
    row: Item,
    close: fn(&mut VisualTestContext),
) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture_off);
    let cx = &mut cx;
    focus(row, &shell, cx);
    press("enter", cx);
    assert!(settings_open(&shell, cx));
    assert_eq!(focused(&shell, cx), None, "focus went into Settings");
    close(cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(focused(&shell, cx), Some(row));
    assert!(!on_the_root(&shell, cx));
}

#[gpui_kit::test]
fn settings_from_the_sidebar_row_closed_by_escape_returns_focus_to_it(cx: &mut TestAppContext) {
    settings_from_a_row_closed_returns_focus_to_it(cx, Item::Settings, CLOSERS[0]);
}

#[gpui_kit::test]
fn settings_from_the_sidebar_row_closed_by_the_close_button_returns_focus_to_it(
    cx: &mut TestAppContext,
) {
    settings_from_a_row_closed_returns_focus_to_it(cx, Item::Settings, CLOSERS[1]);
}

#[gpui_kit::test]
fn settings_from_the_sidebar_row_closed_by_done_returns_focus_to_it(cx: &mut TestAppContext) {
    settings_from_a_row_closed_returns_focus_to_it(cx, Item::Settings, CLOSERS[2]);
}

#[gpui_kit::test]
fn settings_from_the_status_row_closed_by_escape_returns_focus_to_it(cx: &mut TestAppContext) {
    settings_from_a_row_closed_returns_focus_to_it(cx, Item::AiAccessOff, CLOSERS[0]);
}

#[gpui_kit::test]
fn settings_from_the_status_row_closed_by_the_close_button_returns_focus_to_it(
    cx: &mut TestAppContext,
) {
    settings_from_a_row_closed_returns_focus_to_it(cx, Item::AiAccessOff, CLOSERS[1]);
}

#[gpui_kit::test]
fn settings_from_the_status_row_closed_by_done_returns_focus_to_it(cx: &mut TestAppContext) {
    settings_from_a_row_closed_returns_focus_to_it(cx, Item::AiAccessOff, CLOSERS[2]);
}

/// A click on a row opens Settings with that row as its opener too.
#[gpui_kit::test]
fn settings_from_a_clicked_row_returns_focus_to_it(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture_off);
    let cx = &mut cx;
    for (id, row) in [
        (SETTINGS_ID, Item::Settings),
        (AI_OFF_ID, Item::AiAccessOff),
    ] {
        click(id, cx);
        assert!(settings_open(&shell, cx));
        press("escape", cx);
        assert_eq!(focused(&shell, cx), Some(row), "{id}");
    }
}

#[gpui_kit::test]
fn settings_closed_after_the_status_row_went_away_returns_focus_to_the_sidebar_settings_row(
    cx: &mut TestAppContext,
) {
    let (_dir, path) = switched_off();
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    focus(Item::AiAccessOff, &shell, cx);
    press("enter", cx);
    assert!(focus_on_the_kill_switch(&shell, cx));
    key_down("space", false, cx);
    key_up("space", cx);
    redraw(cx);
    assert_eq!(ai_access(&shell, &path, cx), (true, true), "turned on");
    assert!(!shows(AI_OFF_ID, cx), "the row is gone");
    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(focused(&shell, cx), Some(Item::Settings));
    assert!(!on_the_root(&shell, cx));
}

/// ⌘, from the AI-off row makes that row's handle the opener (not the
/// row itself); once AI is on the row is gone, so focus goes to Settings.
#[gpui_kit::test]
fn cmd_comma_from_the_status_row_that_went_away_returns_focus_to_the_sidebar_settings_row(
    cx: &mut TestAppContext,
) {
    let (_dir, path) = switched_off();
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    focus(Item::AiAccessOff, &shell, cx);
    press("secondary-,", cx);
    assert!(settings_open(&shell, cx));
    assert!(
        !focus_on_the_kill_switch(&shell, cx),
        "opened by ⌘, not by the row"
    );
    cx.update(|window, cx| {
        let settings = shell.read(cx).settings().clone();
        settings.update(cx, |view, cx| view.focus_kill_switch(window, cx));
    });
    redraw(cx);
    key_down("space", false, cx);
    key_up("space", cx);
    redraw(cx);
    assert_eq!(ai_access(&shell, &path, cx), (true, true), "turned on");
    assert!(!shows(AI_OFF_ID, cx), "the row is gone");
    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(focused(&shell, cx), Some(Item::Settings));
    assert!(!on_the_root(&shell, cx));
    let ai_off = cx.update(|_, cx| shell.read(cx).sidebar.handle(Item::AiAccessOff).clone());
    assert_ne!(cx.update(|window, cx| window.focused(cx)), Some(ai_off));
}

#[gpui_kit::test]
fn escape_on_an_opened_backup_closes_only_the_backup_and_keeps_the_opener(cx: &mut TestAppContext) {
    let (_dir, path) = switched_off();
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    focus(Item::Settings, &shell, cx);
    press("enter", cx);
    click("settings-backups", cx);
    click("back-up-now", cx);
    let settings = cx.update(|_, cx| shell.read(cx).settings().clone());
    cx.update(|_, cx| settings.update(cx, |view, cx| view.open_selected_backup(cx)));
    redraw(cx);
    assert!(cx.update(|_, cx| settings.read(cx).opened_backup().is_some()));

    press("escape", cx);
    assert!(cx.update(|_, cx| settings.read(cx).opened_backup().is_none()));
    assert!(settings_open(&shell, cx), "only the backup closed");
    assert_eq!(focused(&shell, cx), None, "focus is still in Settings");

    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(focused(&shell, cx), Some(Item::Settings));
}

/// A dialog that took Settings' place and gave it back keeps Settings'
/// opener: closing Settings afterwards goes back to the row.
#[gpui_kit::test]
fn settings_closed_after_a_replacing_dialog_returns_focus_to_the_settings_opener(
    cx: &mut TestAppContext,
) {
    let (_dir, path) = switched_off();
    let (shell, mut cx) = open_database(cx, path);
    let cx = &mut cx;
    for row in [Item::Settings, Item::AiAccessOff] {
        focus(row, &shell, cx);
        press("enter", cx);
        click("settings-export", cx);
        assert!(!settings_open(&shell, cx), "Export took Settings' place");
        press("escape", cx);
        assert!(settings_open(&shell, cx), "Settings is back");
        assert_eq!(focused(&shell, cx), None, "focus is in Settings");
        press("escape", cx);
        assert!(!settings_open(&shell, cx));
        assert_eq!(focused(&shell, cx), Some(row), "{row:?}");
    }
}

/// ⌘, opens Settings over a focused Ledger row; closing it puts focus
/// back on that row's list.
#[gpui_kit::test]
fn cmd_comma_from_a_ledger_row_returns_focus_to_that_row(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Ledger, SettingsView::fixture);
    let cx = &mut cx;
    let row = crate::transactions::fixture::id("txn-amazon-09");
    cx.update(|window, cx| window.click(format!("txn-{row}"), cx));
    redraw(cx);
    press("down", cx);
    let list = cx
        .update(|window, cx| window.focused(cx))
        .expect("the row's list has focus");
    assert!(!on_the_root(&shell, cx));
    assert_eq!(focused(&shell, cx), None);

    press("secondary-,", cx);
    assert!(settings_open(&shell, cx));
    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(cx.update(|window, cx| window.focused(cx)), Some(list));
    assert!(!on_the_root(&shell, cx));
}

#[gpui_kit::test]
fn cmd_comma_with_nothing_focused_returns_to_the_sidebar_settings_row(cx: &mut TestAppContext) {
    let (shell, mut cx) = open(cx, View::Home, SettingsView::fixture);
    let cx = &mut cx;
    assert_eq!(focused(&shell, cx), None);
    press("secondary-,", cx);
    assert!(settings_open(&shell, cx));
    press("escape", cx);
    assert!(!settings_open(&shell, cx));
    assert_eq!(focused(&shell, cx), Some(Item::Settings));
    assert!(!on_the_root(&shell, cx));
}

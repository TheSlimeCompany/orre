use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, Role, TestAppContext, VisualTestContext, WindowOptions};
use orre_core::db::Database;
use orre_core::setting;
use tempfile::TempDir;

use super::*;
use crate::accounts::{self, Accounts};
use crate::settings::{Section, SettingsView};
use crate::shell::describe::SidebarDescription;
use crate::shell::{ShellView, View};
use crate::theme::tokens::v0_2::{color, size, spacing, typography};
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

/// The shell on Home over the database at `path`, in a real window.
fn open_database(
    cx: &mut TestAppContext,
    path: std::path::PathBuf,
) -> (Entity<ShellView>, VisualTestContext) {
    init(cx);
    let (window, shell) = cx
        .update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                cx.new(|cx| ShellView::from_database(View::Home, Ok(path), window, cx))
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

#[test]
fn the_brand_is_the_accent_mark_and_the_capitalised_wordmark() {
    // SLI-108, moved here from the title bar: the mark isn't the logo's
    // orange, and the wordmark reads "ORRE" in its own type.
    assert_eq!(BRAND.mark, color::ACCENT);
    assert_ne!(BRAND.mark, gpui_kit::rgb(0xFF6B1A), "not the logo's orange");
    assert_eq!(BRAND.wordmark, "ORRE");
    assert_eq!(WORDMARK, typography::WORDMARK);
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
        "nav-settings",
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
        "nav-settings",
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
        Some(Item::Place(View::Home)),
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
            Some(Item::Place(View::Ledger)),
            Some(Item::Place(View::Accounts)),
            Some(Item::Import),
            Some(Item::Settings),
            Some(Item::Settings),
        ],
        "↓ stops at the last item while AI access is on"
    );
    press("up up", cx);
    assert_eq!(focused(&shell, cx), Some(Item::Place(View::Accounts)));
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
        Some(Item::Place(View::Ledger)),
        "focus stays on the item"
    );
    press("down enter", cx);
    assert_eq!(view(&shell, cx), View::Accounts);
    press("down down enter", cx);
    assert_eq!(view(&shell, cx), View::Settings);
    press("up enter", cx);
    assert!(
        cx.update(|_, cx| shell.read(cx).dialog().is_some()),
        "Import a file"
    );
    assert_eq!(view(&shell, cx), View::Settings);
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

#[gpui_kit::test]
fn clicking_or_entering_it_opens_settings_on_mcp_and_never_writes_the_switch(
    cx: &mut TestAppContext,
) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("orre.db");
    {
        let mut db = Database::open(&path).unwrap();
        setting::set_mcp_enabled(&mut db, false).unwrap();
    }
    let before = setting_rows(&path);
    assert!(!before.is_empty(), "the switch is stored");
    let (shell, mut cx) = open_database(cx, path.clone());
    let cx = &mut cx;
    let unchanged = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        assert!(!setting::mcp_enabled(&Database::open(&path).unwrap().reader().unwrap()).unwrap());
        assert_eq!(
            setting_rows(&path),
            before,
            "the setting table is untouched"
        );
        let _ = cx;
    };
    let on_clients = |shell: &Entity<ShellView>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let shell = shell.read(cx);
            (shell.view(), shell.settings().read(cx).section())
        })
    };
    assert!(shows(AI_OFF_ID, cx), "read from the database");

    cx.update(|window, cx| window.click(AI_OFF_ID, cx));
    cx.run_until_parked();
    assert_eq!(on_clients(&shell, cx), (View::Settings, Section::Clients));
    unchanged(cx);

    // Back to Home on another section; then ↵ on the row.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell
                .settings()
                .update(cx, |settings, cx| settings.show(Section::Backups, cx));
            shell.show(View::Home, window, cx);
        })
    });
    redraw(cx);
    press("tab tab tab tab tab tab", cx);
    assert_eq!(focused(&shell, cx), Some(Item::AiAccessOff));
    press("enter", cx);
    assert_eq!(on_clients(&shell, cx), (View::Settings, Section::Clients));
    unchanged(cx);
    // Pressed again while Settings is open: still Settings, still off.
    press("enter", cx);
    assert_eq!(on_clients(&shell, cx), (View::Settings, Section::Clients));
    unchanged(cx);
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
    assert!(contrast(BRAND.mark, color::SIDEBAR) >= 3.);
    assert!(contrast(color::INK, color::SIDEBAR) >= 4.5, "the wordmark");
}

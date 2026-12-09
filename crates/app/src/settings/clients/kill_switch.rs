//! Settings · MCP against a scratch database (SLI-157): the kill switch
//! refuses every client's next call and leaves each client's own switch
//! alone, with no confirm, and is the last Tab stop before Done; the Enable
//! and Remove confirmations are as they were; Add a client stacks over
//! Settings and its chips only fill in a name; a row's level select and …
//! menu act on that client; and the state the shell's AI indicator reads
//! flips with the switch and with an outside `orre ai-access off|on`.
//! Fixture clients only.

use std::collections::BTreeSet;

use gpui_kit::test::TestQueryExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, ParentElement as _,
    PlatformInput, Styled as _, TestAppContext, VisualTestContext,
};
use orre_core::access_log::{self, NewEntry, Outcome};
use orre_core::db::Database;
use orre_core::mcp_client::{self, AccessLevel, ClientAccess, ClientName, Enabling};
use orre_core::setting;
use orre_core::watch::Topic;
use orre_mcp::access::{self, Gate};
use orre_mcp::registry::{ToolSpec, Writes};
use tempfile::TempDir;

use super::{
    CHIPS, FOOTER_LANE, KILL_SWITCH, LEVEL_LANE, PI, level_cell, level_menu_width, off_body,
};
use crate::accounts::Accounts;
use crate::settings::describe::{Action, Body, ClientsDescription, Dialog};
use crate::settings::enable::EnableDialog;
use crate::settings::store::SettingsStore;
use crate::settings::{SettingsEvent, SettingsView};
use crate::shell::{ShellView, View, live};

/// A tool every enabled client may call.
const TOTALS: ToolSpec = ToolSpec {
    name: "get_totals",
    description: "Totals.",
    level: AccessLevel::Aggregate,
    writes: Writes::Nothing,
};

fn name(name: &str) -> ClientName {
    ClientName::new(name).unwrap()
}

/// claude-code on at standard, codex turned off at pseudonymous, my-agent
/// asking to connect.
struct Scratch {
    _dir: TempDir,
    path: std::path::PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("orre.db");
        let mut db = Database::open(&path).unwrap();
        mcp_client::enable_at(
            &mut db,
            &name("claude-code"),
            AccessLevel::Standard,
            Enabling::Added,
        )
        .unwrap();
        mcp_client::enable_at(
            &mut db,
            &name("codex"),
            AccessLevel::Pseudonymous,
            Enabling::Added,
        )
        .unwrap();
        mcp_client::turn_off(&mut db, &name("codex")).unwrap();
        mcp_client::record_requested(&mut db, &name("my-agent")).unwrap();
        Self { _dir: dir, path }
    }

    fn db(&self) -> Database {
        Database::open(&self.path).unwrap()
    }

    fn access(&self, client: &str) -> ClientAccess {
        mcp_client::access(&self.db().reader().unwrap(), &name(client)).unwrap()
    }

    /// What the MCP server's gate answers `client`'s next call.
    fn next_call(&self, client: &str) -> Gate {
        let access = access::current(&self.db().reader().unwrap(), &name(client)).unwrap();
        access::gate(access, &TOTALS)
    }

    /// Each client's own state, as the page's row switches show it.
    fn own_switches(&self) -> [ClientAccess; 3] {
        [
            self.access("claude-code"),
            self.access("codex"),
            self.access("my-agent"),
        ]
    }
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    scratch: &Scratch,
) -> (
    Entity<ShellView>,
    Entity<SettingsView>,
    &'a mut VisualTestContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        crate::shell::init(cx);
    });
    let store = SettingsStore::new(scratch.path.clone());
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let accounts = cx.new(|_| Accounts::fixture(crate::accounts::fixture::accounts()));
        let settings = cx.new(|cx| SettingsView::from_store(store, cx));
        let mut shell = ShellView::with_settings(View::Home, accounts, settings, window, cx);
        shell.open_settings(None, window, cx);
        shell
    });
    let settings = cx.update(|_, cx| shell.read(cx).settings().clone());
    redraw(cx);
    (shell, settings, cx)
}

/// [`open`] in a window wrapped in the Base `Root`, as the app opens it
/// (`gpui_kit::open_window`): the Root binds Tab and Shift-Tab.
fn open_rooted(
    cx: &mut TestAppContext,
    scratch: &Scratch,
) -> (Entity<ShellView>, Entity<SettingsView>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
        crate::shell::init(cx);
    });
    let store = SettingsStore::new(scratch.path.clone());
    let (window, shell) = cx
        .update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    let accounts =
                        cx.new(|_| Accounts::fixture(crate::accounts::fixture::accounts()));
                    let settings = cx.new(|cx| SettingsView::from_store(store, cx));
                    let mut shell =
                        ShellView::with_settings(View::Home, accounts, settings, window, cx);
                    shell.open_settings(None, window, cx);
                    shell
                })
            })
        })
        .expect("open test window");
    let mut cx = VisualTestContext::from_window(window, cx);
    let settings = cx.update(|_, cx| shell.read(cx).settings().clone());
    redraw(&mut cx);
    (shell, settings, cx)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn element_id(id: &str) -> gpui_kit::ElementId {
    gpui_kit::ElementId::from(gpui_kit::SharedString::from(id.to_owned()))
}

/// Clicks `id`, scrolling the page's list until all of it shows (half in
/// view, a click could land on what's beside it).
fn click(id: &str, cx: &mut VisualTestContext) {
    let target = element_id(id);
    for _ in 0..20 {
        let scroller = cx.update(|window, _| {
            let elements = window.elements();
            let found = elements
                .iter()
                .find(|element| element.path().last() == Some(&target))?;
            let bottom = found.bounds().bottom();
            let scroller = element_id("clients-body");
            (found.path().contains(&scroller)
                && elements.iter().any(|element| {
                    element.path().last() == Some(&scroller) && element.bounds().bottom() < bottom
                }))
            .then_some(scroller)
        });
        let Some(scroller) = scroller else { break };
        cx.update(|window, cx| {
            window.scroll(
                scroller,
                gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                    gpui_kit::px(0.),
                    gpui_kit::px(-60.),
                )),
                cx,
            )
        });
        redraw(cx);
    }
    cx.update(move |window, cx| window.click(target, cx));
    redraw(cx);
}

fn press(key: &str, cx: &mut VisualTestContext) {
    let key = key.to_owned();
    cx.update(move |window, cx| window.press(&key, cx));
    redraw(cx);
}

/// The dialog the shell shows, described.
fn dialog(
    shell: &Entity<ShellView>,
    settings: &Entity<SettingsView>,
    cx: &mut VisualTestContext,
) -> Option<Dialog> {
    cx.update(|_, cx| {
        settings
            .read(cx)
            .describe()
            .with_dialog(shell.read(cx).dialog(), cx)
            .dialog
    })
}

/// The dialog on top, if it's a `T`.
fn top<T: 'static>(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> Option<Entity<T>> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .dialog()
            .and_then(|dialog| dialog.clone().downcast::<T>().ok())
    })
}

fn settings_open(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| shell.read(cx).settings_open())
}

fn typed(add: &Entity<EnableDialog>, cx: &mut VisualTestContext) -> Option<String> {
    add.read_with(cx, |add, _| add.typed().map(str::to_owned))
}

fn ai_on(settings: &Entity<SettingsView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| settings.read(cx).ai_on())
}

fn button(label: &str) -> Action {
    Action::button(label, true)
}

/// The MCP page, described.
fn described(settings: &Entity<SettingsView>, cx: &mut VisualTestContext) -> ClientsDescription {
    cx.update(|_, cx| match settings.read(cx).describe().body {
        Body::Clients(body) => body,
        body => panic!("not AI clients: {body:?}"),
    })
}

/// Each client row's name, level and switch, and the count the Clients
/// group's title shows.
fn client_rows(
    settings: &Entity<SettingsView>,
    cx: &mut VisualTestContext,
) -> (Vec<(String, String, bool)>, usize) {
    let rows = described(settings, cx)
        .clients
        .into_iter()
        .map(|client| (client.name, client.level, client.on))
        .collect();
    (
        rows,
        cx.update(|_, cx| settings.read(cx).ai().clients.len()),
    )
}

/// Where the element `id` was drawn.
fn drawn(id: &str, cx: &mut VisualTestContext) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    let target = element_id(id);
    cx.update(|window, _| {
        window
            .elements()
            .into_iter()
            .find(|element| element.path().last() == Some(&target))
            .unwrap_or_else(|| panic!("{id} is drawn"))
            .bounds()
    })
}

/// The width `text` takes in the BODY role, unclipped, as this window's
/// text system lays it out.
fn natural_body_width(text: &str, cx: &mut VisualTestContext) -> gpui_kit::Pixels {
    natural_width(text, crate::theme::tokens::typography::BODY, cx)
}

/// The width `text` takes in the CAPTION role (the footer lane's).
fn natural_caption_width(text: &str, cx: &mut VisualTestContext) -> gpui_kit::Pixels {
    natural_width(text, crate::theme::tokens::typography::CAPTION, cx)
}

fn natural_width(
    text: &str,
    role: crate::theme::tokens::typography::TextRole,
    cx: &mut VisualTestContext,
) -> gpui_kit::Pixels {
    use gpui_kit::{Font, SharedString, TextRun};
    let text = SharedString::from(text.to_owned());
    cx.update(move |window, _| {
        let font = Font {
            family: role.family.into(),
            weight: role.weight,
            ..window.text_style().font()
        };
        let run = TextRun {
            len: text.len(),
            font,
            color: window.text_style().color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, role.size, &[run], None)
            .width
    })
}

#[gpui_kit::test]
fn the_kill_switch_refuses_every_clients_next_call_and_keeps_their_switches(
    cx: &mut TestAppContext,
) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    let before = scratch.own_switches();
    assert_eq!(
        before,
        [
            ClientAccess::Enabled(AccessLevel::Standard),
            ClientAccess::Revoked,
            ClientAccess::Requested,
        ]
    );
    assert_eq!(
        scratch.next_call("claude-code"),
        Gate::Allow(AccessLevel::Standard)
    );

    click(KILL_SWITCH, cx);
    assert!(!setting::mcp_enabled(&scratch.db().reader().unwrap()).unwrap());
    assert!(
        dialog(&shell, &settings, cx).is_none(),
        "a switch acts at once, never with a confirm"
    );
    for client in ["claude-code", "codex", "my-agent", "never-seen"] {
        assert_eq!(
            scratch.next_call(client),
            Gate::Refuse(orre_core::access_log::Outcome::RefusedOff),
            "{client}'s next call is refused"
        );
    }
    assert_eq!(scratch.own_switches(), before, "no client's switch changed");

    click(KILL_SWITCH, cx);
    assert!(setting::mcp_enabled(&scratch.db().reader().unwrap()).unwrap());
    assert_eq!(scratch.own_switches(), before);
    assert_eq!(
        scratch.next_call("claude-code"),
        Gate::Allow(AccessLevel::Standard),
        "back at its level"
    );
    assert_eq!(
        scratch.next_call("codex"),
        Gate::Refuse(orre_core::access_log::Outcome::RefusedNotEnabled),
        "still off by its own switch"
    );
}

#[gpui_kit::test]
fn the_kill_switch_and_the_row_switches_are_the_0_2_switch(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, _settings, cx) = open(cx, &scratch);
    for (id, on) in [
        (KILL_SWITCH, true),
        ("client-on-claude-code", true),
        ("client-on-codex", false),
    ] {
        let switch = cx.update(|window, _| {
            window
                .elements()
                .into_iter()
                .find(|element| element.path().last() == Some(&element_id(id)))
                .expect("the switch is drawn")
        });
        let bounds = switch.bounds();
        assert_eq!(
            (bounds.size.width, bounds.size.height),
            (gpui_kit::px(32.), gpui_kit::px(18.)),
            "{id} is 32×18"
        );
        assert_eq!(switch.checked(), Some(on), "{id}");
    }
}

#[gpui_kit::test]
fn the_confirmations_are_as_they_were_with_ai_access_off(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click(KILL_SWITCH, cx);

    click("enable-my-agent", cx);
    assert_eq!(
        dialog(&shell, &settings, cx),
        Some(Dialog {
            title: "Enable my-agent?".to_owned(),
            fields: vec![("Level".to_owned(), "Aggregate · totals only".to_owned())],
            error: None,
            actions: vec![button("Cancel"), button("Enable")],
        })
    );
    press("escape", cx);
    assert_eq!(scratch.access("my-agent"), ClientAccess::Requested);

    cx.update(|_, cx| settings.update(cx, |view, cx| view.select_client(name("claude-code"), cx)));
    cx.update(|_, cx| settings.update(cx, |view, cx| view.request_remove(name("claude-code"), cx)));
    redraw(cx);
    let remove = dialog(&shell, &settings, cx).expect("the Remove client confirm");
    assert_eq!(remove.title, "Remove claude-code?");
    press("escape", cx);
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Enabled(AccessLevel::Standard)
    );
    assert!(!ai_on(&settings, cx), "neither confirm touched the switch");
}

#[gpui_kit::test]
fn add_a_client_opens_empty_over_settings_and_cancel_returns_to_it(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("add-client", cx);
    let add = top::<EnableDialog>(&shell, cx).expect("Add a client on top");
    assert!(
        settings_open(&shell, cx),
        "stacked: Settings stays under it"
    );
    assert!(add.read_with(cx, |add, _| add.is_adding()));
    assert_eq!(
        dialog(&shell, &settings, cx),
        Some(Dialog {
            title: "Add a client".to_owned(),
            fields: vec![
                ("Client".to_owned(), String::new()),
                ("Name".to_owned(), String::new()),
                ("Level".to_owned(), "Totals only · aggregate".to_owned()),
                (
                    "footer".to_owned(),
                    "Next, Orre shows what to paste into the client.".to_owned()
                ),
            ],
            error: None,
            actions: vec![button("Cancel"), button("Add")],
        }),
        "no name and no chip"
    );

    // Cancel: back to Settings, focus on "Add a client…", nothing added.
    click("enable-cancel", cx);
    assert!(top::<EnableDialog>(&shell, cx).is_none());
    assert!(settings_open(&shell, cx));
    assert!(cx.update(|window, cx| settings.read(cx).add_client_focus.is_focused(window)));
    assert_eq!(scratch.access(PI), ClientAccess::Unknown);

    // The note's link picks Pi.
    click("add-pi", cx);
    let add = top::<EnableDialog>(&shell, cx).expect("Add a client on top");
    assert_eq!(typed(&add, cx), Some(PI.to_owned()));
    assert_eq!(
        dialog(&shell, &settings, cx).unwrap().fields[0],
        ("Client".to_owned(), "Pi".to_owned())
    );
    press("escape", cx);
    assert!(settings_open(&shell, cx));

    // A request's Enable… is as it was: it takes Settings' place.
    click("enable-my-agent", cx);
    let enable = top::<EnableDialog>(&shell, cx).expect("Enable on top");
    assert!(!enable.read_with(cx, |enable, _| enable.is_adding()));
    assert!(!settings_open(&shell, cx), "it replaces Settings");
}

/// SLI-157 I2: Add a client names the client in its button and footer
/// only once the typed text is a valid name; until then they read as for
/// an empty field, so text that can't be added is never echoed as a name.
#[gpui_kit::test]
fn add_a_client_names_only_a_valid_name(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("add-client", cx);
    let add = top::<EnableDialog>(&shell, cx).expect("Add a client on top");
    let shown = |typed: &str, cx: &mut VisualTestContext| {
        let typed = typed.to_owned();
        cx.update(|window, cx| {
            add.update(cx, |add, cx| add.fill_in(&typed, window, cx));
        });
        redraw(cx);
        let shown = dialog(&shell, &settings, cx).expect("Add a client");
        let footer = shown
            .fields
            .iter()
            .find(|(label, _)| label == "footer")
            .map(|(_, line)| line.clone());
        (shown.actions[1].clone(), footer)
    };
    let neutral = (
        button("Add"),
        Some("Next, Orre shows what to paste into the client.".to_owned()),
    );
    for invalid in ["my agent!", "my agent", "agent!", &"a".repeat(70)] {
        assert_eq!(shown(invalid, cx), neutral, "{invalid:?}");
    }
    assert_eq!(
        shown("pi", cx),
        (
            button("Add pi"),
            Some("Next, Orre shows what to paste into pi.".to_owned())
        )
    );
}

#[gpui_kit::test]
fn add_a_clients_chips_only_fill_in_a_name_and_a_client_is_never_added_twice(
    cx: &mut TestAppContext,
) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    assert_eq!(
        CHIPS,
        [
            ("Claude Code", "claude-code"),
            ("Claude Desktop", "claude-desktop"),
            ("Codex", "codex"),
            ("Pi", "pi"),
        ]
    );
    click("add-client", cx);
    let add = top::<EnableDialog>(&shell, cx).expect("Add a client on top");
    // Typed, into the name field, which has focus: a name the user already
    // has is refused, and left as it was.
    cx.update(|window, cx| window.input("claude-code", cx));
    redraw(cx);
    assert_eq!(typed(&add, cx).as_deref(), Some("claude-code"));
    click("enable-confirm", cx);
    assert_eq!(
        dialog(&shell, &settings, cx).and_then(|shown| shown.error),
        Some("claude-code is already a client. Change it from its row.".to_owned())
    );
    for (label, name) in CHIPS {
        click(&format!("add-chip-{name}"), cx);
        assert_eq!(typed(&add, cx).as_deref(), Some(name));
        let shown = dialog(&shell, &settings, cx).unwrap();
        assert_eq!(shown.fields[0], ("Client".to_owned(), label.to_owned()));
        assert_eq!(shown.actions[1], button(&format!("Add {name}")));
    }

    // By a chip: codex, turned off, stays off at its level.
    click("add-chip-codex", cx);
    click("enable-confirm", cx);
    assert_eq!(
        dialog(&shell, &settings, cx).and_then(|shown| shown.error),
        Some("codex is already a client. Change it from its row.".to_owned())
    );
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Enabled(AccessLevel::Standard)
    );
    assert_eq!(scratch.access("codex"), ClientAccess::Revoked);

    // Pi: added at Totals only, then what to paste into it.
    click("add-chip-pi", cx);
    click("enable-confirm", cx);
    assert_eq!(
        scratch.access(PI),
        ClientAccess::Enabled(AccessLevel::Aggregate)
    );
    assert!(settings_open(&shell, cx));
    let setup = dialog(&shell, &settings, cx).expect("Connect pi on top");
    assert_eq!(setup.title, "Connect pi");
    assert_eq!(
        setup.fields,
        [
            ("Command".to_owned(), "orre mcp --client pi".to_owned()),
            (
                "footer".to_owned(),
                "pi is on, and may read totals only.".to_owned()
            ),
        ]
    );
    click("setup-done", cx);
    assert!(dialog(&shell, &settings, cx).is_none());
    assert!(settings_open(&shell, cx));
    let rows = format!(
        "{:?}",
        cx.update(|_, cx| settings.read(cx).ai().clients.clone())
    );
    assert!(
        !rows.to_lowercase().contains("local"),
        "no row says local: {rows}"
    );
}

/// Connect's footer tells the truth about the kill switch: while AI access
/// is off an enabled client can't read anything, so it says that rather
/// than its level; turning AI access on brings the level line back.
#[gpui_kit::test]
fn connect_says_ai_access_is_off_while_the_kill_switch_is_off(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("add-client", cx);
    click("add-chip-pi", cx);
    click("enable-confirm", cx);
    click("setup-done", cx);
    click(KILL_SWITCH, cx);
    assert!(!ai_on(&settings, cx));

    let footer = |cx: &mut VisualTestContext| {
        dialog(&shell, &settings, cx)
            .expect("Connect pi on top")
            .fields
            .into_iter()
            .find(|(label, _)| label == "footer")
            .map(|(_, line)| line)
    };
    click("client-menu-pi", cx);
    click("option-show-setup", cx);
    assert_eq!(
        footer(cx).as_deref(),
        Some("pi is enabled, but AI access is off, so it can't read Orre.")
    );

    cx.update(|_, cx| settings.update(cx, |settings, cx| settings.set_ai_on(true, cx)));
    redraw(cx);
    assert!(ai_on(&settings, cx));
    assert_eq!(
        footer(cx).as_deref(),
        Some("pi is on, and may read totals only."),
        "the open dialog follows the switch"
    );
}

/// SLI-157 F2/F3: Add a client asks core, not only the list as last read.
/// A request that arrived since (no reload) and an ignored client (never
/// listed) are refused, the error is shown, and their rows are unchanged.
#[gpui_kit::test]
fn add_a_client_refuses_a_name_the_list_doesnt_show(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    mcp_client::record_requested(&mut scratch.db(), &name("hidden-agent")).unwrap();
    mcp_client::ignore(&mut scratch.db(), &name("hidden-agent")).unwrap();
    let (shell, settings, cx) = open(cx, &scratch);
    mcp_client::record_requested(&mut scratch.db(), &name("late-agent")).unwrap();
    let row = |client: &str| {
        mcp_client::get(&scratch.db().reader().unwrap(), &name(client))
            .unwrap()
            .expect("the client has a row")
    };

    for (client, access) in [
        ("late-agent", ClientAccess::Requested),
        ("hidden-agent", ClientAccess::Ignored),
    ] {
        assert!(
            cx.update(|_, cx| {
                let ai = settings.read(cx).ai();
                ai.client(&name(client)).is_none() && ai.request(&name(client)).is_none()
            }),
            "{client} isn't in the list as read"
        );
        let before = row(client);
        click("add-client", cx);
        let add = top::<EnableDialog>(&shell, cx).expect("Add a client on top");
        cx.update(|window, cx| window.input(client, cx));
        redraw(cx);
        assert_eq!(typed(&add, cx).as_deref(), Some(client));
        click("enable-confirm", cx);
        assert_eq!(
            dialog(&shell, &settings, cx).and_then(|shown| shown.error),
            Some(format!(
                "The AI client `{client}` already exists, even if it isn't listed; \
                 choose another name."
            ))
        );
        assert!(top::<EnableDialog>(&shell, cx).is_some(), "still open");
        assert_eq!(scratch.access(client), access);
        assert_eq!(row(client), before, "{client}'s row is unchanged");
        press("escape", cx);
        assert!(settings_open(&shell, cx));
    }
}

#[gpui_kit::test]
fn a_rows_level_select_and_menu_act_on_that_client(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("client-level-claude-code", cx);
    click("option-aggregate", cx);
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Enabled(AccessLevel::Aggregate)
    );
    assert!(
        !cx.update(|window, _| window
            .elements()
            .iter()
            .any(|element| { element.path().last() == Some(&element_id("client-level-codex")) })),
        "a client turned off has no select"
    );

    click("client-menu-claude-code", cx);
    click("option-show-setup", cx);
    assert_eq!(
        dialog(&shell, &settings, cx).map(|shown| shown.title),
        Some("Connect claude-code".to_owned())
    );
    assert!(settings_open(&shell, cx), "stacked over Settings");
    press("escape", cx);
    assert!(dialog(&shell, &settings, cx).is_none());

    click("client-menu-claude-code", cx);
    click("option-remove-client", cx);
    assert_eq!(
        dialog(&shell, &settings, cx).map(|shown| shown.title),
        Some("Remove claude-code?".to_owned())
    );
    press("escape", cx);
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Enabled(AccessLevel::Aggregate)
    );
}

/// Every level reads whole in a row's closed select and in its open menu,
/// the tick beside it (SLI-157: at 240 the select cut "Rows without names
/// · pseudonymous" short, and the menu's "Pseudonymous · merchant tokens,
/// not anonymous" ran over the tick). Measured by the test window's text
/// system, which sets every character 0.6em wide: wider than Inter's.
#[gpui_kit::test]
fn a_rows_level_reads_whole_in_its_select_and_its_menu(cx: &mut TestAppContext) {
    use crate::theme::tokens::{size, spacing};
    let scratch = Scratch::new();
    let (_shell, _settings, cx) = open(cx, &scratch);
    // The closed select: 10px before the value, a 6px gap, the 8px
    // chevron, 8px after (`SelectField`).
    let field = drawn("client-level-claude-code", cx).size.width;
    assert_eq!(field, LEVEL_LANE, "the select fills the Level lane");
    let field_chrome = spacing::S2_5 + spacing::S1_5 + size::MARKER + spacing::S2;
    // An open option: 8px padding each side, the 16px icon slot, two 8px
    // gaps and the 12px tick slot (`MenuList::render_option`).
    let option_chrome = spacing::S2 * 2. + size::ICON_LG + spacing::S2 * 2. + size::ICON_SM;

    click("client-level-claude-code", cx);
    for level in AccessLevel::ALL {
        let label = level_cell(*level);
        let natural = natural_body_width(&label, cx);
        assert!(
            natural + field_chrome <= field,
            "{label} ({natural:?}) fits the closed select ({field:?})"
        );
        let option = drawn(&format!("option-{}", level.as_str()), cx).size.width;
        assert_eq!(
            option,
            level_menu_width() - size::HAIRLINE * 2. - spacing::S1 * 2.,
            "the option spans the menu inside its border and padding"
        );
        assert!(
            natural + option_chrome <= option,
            "{label} ({natural:?}) and the tick fit the option ({option:?})"
        );
    }
}

/// SLI-157 (d): Add a client's Level reads words first, as the rows do,
/// and every level reads whole in its closed select and its open menu,
/// the tick beside it. Measured as for a row's select (above). The words
/// are read from what the dialog draws, not from its `describe`: the
/// closed select's value and each open option's label, as the window
/// exposes them (plain text isn't recorded by the test window).
#[gpui_kit::test]
fn add_a_clients_level_reads_words_first_and_whole(cx: &mut TestAppContext) {
    use crate::theme::tokens::{size, spacing};
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("add-client", cx);
    let add = top::<EnableDialog>(&shell, cx).expect("Add a client on top");
    let level = |cx: &mut VisualTestContext| {
        dialog(&shell, &settings, cx)
            .expect("Add a client")
            .fields
            .into_iter()
            .find(|(label, _)| label == "Level")
            .map(|(_, level)| level)
    };
    assert_eq!(level(cx).as_deref(), Some("Totals only · aggregate"));
    // What the window exposes for an element: the closed select's value,
    // an option's label.
    let exposed = |id: &str, cx: &mut VisualTestContext| {
        let target = element_id(id);
        cx.update(|window, _| {
            let element = window
                .elements()
                .into_iter()
                .find(|element| element.path().last() == Some(&target))
                .unwrap_or_else(|| panic!("{id} is drawn"));
            (
                element.value().map(str::to_owned),
                element.label().map(str::to_owned),
            )
        })
    };
    assert_eq!(
        exposed("enable-level", cx).0.as_deref(),
        Some("Totals only · aggregate"),
        "the closed select shows the level words first"
    );

    let field = drawn("enable-level", cx).size.width;
    let field_chrome = spacing::S2_5 + spacing::S1_5 + size::MARKER + spacing::S2;
    let option_chrome = spacing::S2 * 2. + size::ICON_LG + spacing::S2 * 2. + size::ICON_SM;
    let menu_width = add.read_with(cx, |add, _| add.level_menu_width());
    click("enable-level", cx);
    for level in AccessLevel::ALL {
        let label = level_cell(*level);
        let natural = natural_body_width(&label, cx);
        assert!(
            natural + field_chrome <= field,
            "{label} ({natural:?}) fits the closed select ({field:?})"
        );
        let id = format!("option-{}", level.as_str());
        assert_eq!(
            exposed(&id, cx).1.as_deref(),
            Some(label.as_str()),
            "the open option reads words first"
        );
        let option = drawn(&id, cx).size.width;
        assert_eq!(
            option,
            menu_width - size::HAIRLINE * 2. - spacing::S1 * 2.,
            "the option spans the menu inside its border and padding"
        );
        assert!(
            natural + option_chrome <= option,
            "{label} ({natural:?}) and the tick fit the option ({option:?})"
        );
    }
    click("option-pseudonymous", cx);
    assert_eq!(
        level(cx).as_deref(),
        Some("Rows without names · pseudonymous")
    );
    assert_eq!(
        exposed("enable-level", cx).0.as_deref(),
        Some("Rows without names · pseudonymous"),
        "the closed select shows the chosen level words first"
    );
}

/// SLI-157 (c): one … menu is open at a time, held in one place; a
/// client that has gone (removed elsewhere, then read again) takes its
/// row's controls and its open menu with it.
#[gpui_kit::test]
fn one_client_menu_opens_at_a_time_and_a_gone_client_leaves_no_controls(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    let open_menu = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            settings
                .read(cx)
                .client_menu
                .as_ref()
                .map(|open| open.name.to_string())
        })
    };
    let menus_drawn = |cx: &mut VisualTestContext| {
        let option = element_id("option-show-setup");
        cx.update(|window, _| {
            window
                .elements()
                .iter()
                .filter(|element| element.path().last() == Some(&option))
                .count()
        })
    };
    let has_controls = |client: &str, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            settings
                .read(cx)
                .client_controls
                .contains_key(&name(client))
        })
    };

    click("client-menu-claude-code", cx);
    assert_eq!(open_menu(cx).as_deref(), Some("claude-code"));
    assert_eq!(menus_drawn(cx), 1);
    // Codex's … button is under claude-code's open menu (it opens
    // leftwards over the row below), so its toggle is called directly.
    cx.update(|window, cx| {
        settings.update(cx, |view, cx| {
            view.toggle_client_menu(name("codex"), window, cx)
        })
    });
    redraw(cx);
    assert_eq!(
        open_menu(cx).as_deref(),
        Some("codex"),
        "opening codex's menu closed claude-code's"
    );
    assert_eq!(menus_drawn(cx), 1);

    assert!(has_controls("codex", cx) && has_controls("claude-code", cx));
    mcp_client::remove(&mut scratch.db(), &name("codex")).unwrap();
    cx.update(|_, cx| settings.update(cx, |view, cx| view.reload_clients(cx)));
    redraw(cx);
    assert!(!has_controls("codex", cx), "codex's controls went with it");
    assert!(has_controls("claude-code", cx));
    assert_eq!(open_menu(cx), None, "and its open menu");
    assert_eq!(menus_drawn(cx), 0);
}

/// SLI-157 (i), SLI-193: a row's … menu opens leftwards from its button,
/// so it stays inside the Settings dialog's right edge; below its button
/// while there's room for it in the dialog, and above it on the lowest row
/// in view when there isn't (18 clients, at 1024×700 and 1440×900): on
/// HEAD 518eb78 that menu ran 32px and 42px past the dialog's foot. It
/// flips, never moves along, so it never covers its own row.
#[gpui_kit::test]
fn a_rows_menu_stays_inside_the_dialog(cx: &mut TestAppContext) {
    use crate::theme::tokens::{size, spacing};
    use gpui_kit::{Bounds, Pixels, point, px};

    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    {
        let mut db = scratch.db();
        for n in 1..=16 {
            mcp_client::enable_at(
                &mut db,
                &name(&format!("client-{n:02}")),
                AccessLevel::Aggregate,
                Enabling::Added,
            )
            .unwrap();
        }
    }
    cx.update(|_, cx| settings.update(cx, |view, cx| view.reload_clients(cx)));
    redraw(cx);
    let clients: Vec<String> = cx.update(|_, cx| {
        let clients = &settings.read(cx).ai().clients;
        assert_eq!(clients.len(), 18);
        clients
            .iter()
            .map(|client| client.name.to_string())
            .collect()
    });

    // The open menu, from its first and last items: its padding and border
    // around them.
    let menu = |cx: &mut VisualTestContext| -> Bounds<Pixels> {
        let (first, last) = (
            drawn("option-show-setup", cx),
            drawn("option-remove-client", cx),
        );
        let inset = spacing::S1 + size::HAIRLINE;
        Bounds::from_corners(
            point(first.left() - inset, first.top() - inset),
            point(first.right() + inset, last.bottom() + inset),
        )
    };
    let upward = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            settings
                .read(cx)
                .client_menu
                .as_ref()
                .map(|open| open.upward)
        })
    };
    let close = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| settings.update(cx, |view, cx| view.close_client_menu(window, cx)));
        redraw(cx);
    };
    // Opens `client`'s menu and checks what holds either way: all four of
    // its edges inside the dialog, its right edge on the button's, its
    // height the one it's opened by. Gives back the menu, the button and
    // the row.
    let open_menu = |client: &str, cx: &mut VisualTestContext| {
        let id = format!("client-menu-{client}");
        click(&id, cx);
        let (menu, button) = (menu(cx), drawn(&id, cx));
        let (dialog, row) = (
            drawn(crate::ui::dialog::SURFACE_ID, cx),
            drawn(&format!("client-{client}"), cx),
        );
        assert!(
            menu.top() >= dialog.top()
                && menu.bottom() <= dialog.bottom()
                && menu.left() >= dialog.left()
                && menu.right() <= dialog.right(),
            "{client}: the menu ({menu:?}) is inside the dialog ({dialog:?})"
        );
        assert_eq!(
            menu.right(),
            button.right(),
            "its right edge is the button's"
        );
        assert_eq!(
            menu.size.height,
            crate::ui::menu::context_height(&super::client_menu_groups()),
            "drawn at the height its side is chosen by"
        );
        (menu, button, row)
    };

    // The first row: below its button, as before.
    let (first, button, row) = open_menu(clients[0].as_str(), cx);
    assert_eq!(upward(cx), Some(false));
    assert!(first.top() >= button.bottom(), "below the button");
    assert!(first.top() >= row.bottom(), "clear of its row");
    close(cx);

    for (width, height) in [(1024., 700.), (1440., 900.)] {
        cx.simulate_resize(gpui_kit::size(px(width), px(height)));
        redraw(cx);
        // The lowest row whose … button the list shows whole.
        let list = drawn("clients-body", cx);
        let mut lowest: Option<(Pixels, &String)> = None;
        for client in &clients {
            let bottom = drawn(&format!("client-menu-{client}"), cx).bottom();
            if bottom <= list.bottom() && lowest.is_none_or(|(low, _)| bottom > low) {
                lowest = Some((bottom, client));
            }
        }
        let (_, lowest) = lowest.expect("a row in view");
        let (menu, button, row) = open_menu(lowest.as_str(), cx);
        assert_eq!(
            upward(cx),
            Some(true),
            "{width}×{height}: {lowest} opens up"
        );
        assert!(
            menu.bottom() <= button.top(),
            "{width}×{height}: above the button ({menu:?}, {button:?})"
        );
        assert!(menu.bottom() <= row.top(), "clear of its row");
        close(cx);
    }
}

/// SLI-157 (m): with 17 clients enabled the footer's line of names stays
/// one line beside the kill switch, longer than its lane, so it ends in
/// "…" (`lane_text`) rather than wrapping or running under the switch.
#[gpui_kit::test]
fn a_long_footer_line_stays_one_line_in_its_lane(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    let one_line = drawn(FOOTER_LANE, cx).size.height;
    {
        let mut db = scratch.db();
        for n in 1..=16 {
            mcp_client::enable_at(
                &mut db,
                &name(&format!("client-{n:02}")),
                AccessLevel::Aggregate,
                Enabling::Added,
            )
            .unwrap();
        }
    }
    cx.update(|_, cx| settings.update(cx, |view, cx| view.reload_clients(cx)));
    redraw(cx);
    let line = cx.update(|_, cx| {
        let ai = settings.read(cx).ai();
        assert_eq!(ai.enabled(), 17);
        super::kill_switch_line(ai.on, &ai.clients)
    });
    let lane = drawn(FOOTER_LANE, cx);
    let switch = drawn(KILL_SWITCH, cx);
    assert!(
        natural_caption_width(&line, cx) > lane.size.width,
        "the line is longer than its lane, so it's cut"
    );
    assert_eq!(lane.size.height, one_line, "one line, not wrapped");
    // DESIGN.md → "Dialog": the footer's 12px gap, not the row's 8.
    let gap = switch.left() - lane.right();
    assert!(
        gap >= crate::theme::tokens::spacing::S3,
        "12px between the lane ({:?}) and the switch ({:?}), not {gap:?}",
        lane.right(),
        switch.left()
    );
    // The lane's bounds don't say where its text is painted: lay the same
    // line out at the lane's width and read the painted line, "…" and all.
    let width = lane.size.width;
    let (element, layout) = crate::settings::table::lane_text_with_layout(line);
    cx.draw(
        gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
        gpui_kit::size(width * 2., one_line * 4.),
        move |_, _| gpui_kit::div().w(width).min_w_0().child(element),
    );
    let lines = layout.line_layouts();
    assert_eq!(lines.len(), 1, "one line");
    assert!(layout.text().ends_with('…'), "cut: {:?}", layout.text());
    assert!(
        lines[0].width() <= width,
        "the painted line ({:?}), its \"…\" included, ends inside the lane ({width:?})",
        lines[0].width()
    );
}

/// A client added with Add a client (pi), one on at standard and one
/// turned off at pseudonymous by its own switch: the kill switch neither
/// hides nor recounts any of them, off or back on.
#[gpui_kit::test]
fn the_kill_switch_keeps_every_client_listed_and_counted(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    click("add-client", cx);
    click("add-chip-pi", cx);
    click("enable-confirm", cx);
    click("setup-done", cx);
    let row = |name: &str, level, on| (name.to_owned(), level_cell(level), on);
    let listed = client_rows(&settings, cx);
    assert_eq!(
        listed.0,
        vec![
            row("claude-code", AccessLevel::Standard, true),
            row("codex", AccessLevel::Pseudonymous, false),
            row(PI, AccessLevel::Aggregate, true),
        ]
    );
    assert_eq!(listed.1, 3, "the Clients title counts all three");

    click(KILL_SWITCH, cx);
    assert!(!ai_on(&settings, cx));
    assert_eq!(client_rows(&settings, cx), listed, "off: the same rows");

    click(KILL_SWITCH, cx);
    assert!(ai_on(&settings, cx));
    assert_eq!(client_rows(&settings, cx), listed, "back on: the same rows");
}

/// While AI access is off the banner counts the calls refused today, as
/// the log records them; while it's on there's no banner.
#[gpui_kit::test]
fn the_off_banner_counts_todays_refusals(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    let shown = described(&settings, cx);
    assert_eq!((shown.off_banner, shown.off_body), (None, None));

    click(KILL_SWITCH, cx);
    let shown = described(&settings, cx);
    assert_eq!(shown.off_banner, Some("AI access is off"));
    assert_eq!(shown.off_body, Some(off_body(0)));

    access_log::append(
        &mut scratch.db(),
        &NewEntry {
            client: name("claude-code"),
            tool: TOTALS.name.into(),
            access_level: Some(AccessLevel::Standard),
            outcome: Outcome::RefusedOff,
            purpose: None,
            args_redacted_json: "{}".into(),
            row_count: 0,
            result_hash: None,
            withheld_count: 0,
        },
    )
    .unwrap();
    cx.update(|_, cx| settings.update(cx, |view, cx| view.reload_clients(cx)));
    redraw(cx);
    assert_eq!(described(&settings, cx).off_body, Some(off_body(1)));

    click(KILL_SWITCH, cx);
    let shown = described(&settings, cx);
    assert_eq!((shown.off_banner, shown.off_body), (None, None));
}

/// With AI access off the off banner says so, and a row's level select
/// and switch still save (SLI-179).
#[gpui_kit::test]
fn with_ai_access_off_the_rows_still_save(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    click(KILL_SWITCH, cx);
    assert!(!ai_on(&settings, cx));
    let shown = described(&settings, cx);
    assert_eq!(
        shown.off_banner,
        Some("AI access is off"),
        "the banner says so"
    );

    click("client-level-claude-code", cx);
    click("option-aggregate", cx);
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Enabled(AccessLevel::Aggregate),
        "the level select saves while off"
    );

    click("client-on-claude-code", cx);
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Revoked,
        "the row's switch saves while off"
    );
    click("client-on-claude-code", cx);
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Enabled(AccessLevel::Aggregate),
        "and back on, at the level it had"
    );
    assert!(!ai_on(&settings, cx), "the rows left the kill switch alone");
}

/// DESIGN's Tab order ends on the footer switch, then Done.
#[gpui_kit::test]
fn the_kill_switch_is_the_last_tab_stop_before_done(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, mut cx) = open_rooted(cx, &scratch);
    let cx = &mut cx;
    cx.update(|window, cx| settings.update(cx, |view, cx| view.focus_kill_switch(window, cx)));
    redraw(cx);
    press("shift-tab", cx);
    assert!(!cx.update(|window, cx| settings.read(cx).kill_switch_focus.is_focused(window)));
    press("tab", cx);
    assert!(
        cx.update(|window, cx| settings.read(cx).kill_switch_focus.is_focused(window)),
        "the stop before it leads to it"
    );
    let before = ai_on(&settings, cx);
    press("tab", cx);
    press("space", cx);
    assert!(!settings_open(&shell, cx), "the next stop is Done");
    assert_eq!(ai_on(&settings, cx), before);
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

/// F1 (SLI-157): focus that lands on the kill switch while a key is down
/// (the AI row's ↵ moves it there) waits for that key's release: its
/// repeats, with `is_held` or without as X11 sends them, and its key-up
/// never switch it. The next press does, once.
#[gpui_kit::test]
fn a_key_held_as_focus_arrives_never_switches_the_kill_switch(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    let on = |cx: &mut VisualTestContext| {
        let stored = setting::mcp_enabled(&scratch.db().reader().unwrap()).unwrap();
        (stored, ai_on(&settings, cx))
    };
    assert_eq!(on(cx), (true, true));
    cx.update(|window, cx| window.blur(cx));
    redraw(cx);

    key_down("space", false, cx);
    cx.update(|window, cx| settings.update(cx, |view, cx| view.focus_kill_switch(window, cx)));
    redraw(cx);
    assert!(cx.update(|window, cx| settings.read(cx).kill_switch_focus.is_focused(window)));
    for is_held in [true, true, false, false] {
        key_down("space", is_held, cx);
        redraw(cx);
    }
    key_up("space", cx);
    redraw(cx);
    assert_eq!(on(cx), (true, true), "the held key's release doesn't count");

    key_down("space", false, cx);
    key_up("space", cx);
    redraw(cx);
    assert_eq!(on(cx), (false, false), "a fresh press switches it once");
}

#[test]
fn the_off_banner_says_how_many_calls_were_refused_today() {
    assert_eq!(
        off_body(0),
        "No client can read Orre. No calls refused so far today. Every switch and level is kept."
    );
    assert_eq!(
        off_body(1),
        "No client can read Orre. 1 call refused so far today. Every switch and level is kept."
    );
    assert_eq!(
        off_body(12),
        "No client can read Orre. 12 calls refused so far today. Every switch and level is kept."
    );
}

#[test]
fn the_footer_line_says_which_clients_can_read() {
    use super::{ClientRow, kill_switch_line};
    let row = |client: &str, enabled| ClientRow {
        name: name(client),
        enabled,
        level: AccessLevel::Aggregate,
        last_seen: None,
    };
    let none = [row("codex", false)];
    let one = [row("pi", true), row("codex", false)];
    let two = [row("a", true), row("b", true)];
    let three = [row("a", true), row("b", true), row("pi", true)];
    for on in [true, false] {
        assert_eq!(
            kill_switch_line(on, &none),
            "No client is enabled, so nothing can call Orre yet."
        );
    }
    assert_eq!(
        kill_switch_line(true, &one),
        "pi can read Orre, each at its own level."
    );
    assert_eq!(
        kill_switch_line(true, &two),
        "a and b can read Orre, each at its own level."
    );
    assert_eq!(
        kill_switch_line(true, &three),
        "a, b and pi can read Orre, each at its own level."
    );
    assert_eq!(
        kill_switch_line(false, &one),
        "Turn it on and pi can call Orre again, at their levels."
    );
    assert_eq!(
        kill_switch_line(false, &two),
        "Turn it on and a and b can call Orre again, at their levels."
    );
    assert_eq!(
        kill_switch_line(false, &three),
        "Turn it on and a, b and pi can call Orre again, at their levels."
    );
}

/// The shell's status item and SLI-160's sidebar line read
/// `SettingsView::ai_on`; the page's switch flips it and tells the shell.
#[gpui_kit::test]
fn the_indicators_state_flips_with_the_page_switch(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    let changed = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = changed.clone();
    let _watching = cx.update(|_, cx| {
        cx.subscribe(&settings, move |_, event: &SettingsEvent, _| {
            if matches!(event, SettingsEvent::AiAccessChanged) {
                counted.set(counted.get() + 1);
            }
        })
    });
    assert!(ai_on(&settings, cx));

    click(KILL_SWITCH, cx);
    assert!(!ai_on(&settings, cx));
    assert_eq!(changed.get(), 1, "the shell is told at once");

    click(KILL_SWITCH, cx);
    assert!(ai_on(&settings, cx));
    assert_eq!(changed.get(), 2);
}

/// `orre ai-access off|on` writes the same setting; the watcher reports it
/// as Settings, and the shell reads the clients again.
#[gpui_kit::test]
fn the_indicators_state_flips_after_an_outside_ai_access_write(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, settings, cx) = open(cx, &scratch);
    let reload = live::views(&BTreeSet::from([Topic::Settings]), false);
    assert!(reload.settings, "a Settings write reloads Settings");

    for on in [false, true] {
        setting::set_mcp_enabled(&mut scratch.db(), on).unwrap();
        cx.update(|_, cx| settings.update(cx, |view, cx| view.reload_clients(cx)));
        redraw(cx);
        assert_eq!(ai_on(&settings, cx), on);
    }
}

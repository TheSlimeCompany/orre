//! Settings · MCP (ROADMAP M3.15; `docs/DESIGN.md` → "Settings: a dialog",
//! SLI-147, SLI-157; v0.1's Paper `AQ2-0`, the off state `GR9-0`).
//!
//! The page: Add a client…, the clients the user enabled (level in words
//! with its select, last call, a switch that keeps the level, and a … menu:
//! Show setup…, Open its log, Remove client…), the clients that asked to
//! connect (Ignore, Enable…), and the where-reads-go note with the way to
//! add Pi with a local model. The kill switch is Settings' footer element
//! on MCP (`SettingsView::footer_switch`), and the footer's lane says which
//! clients can call ([`kill_switch_line`]).
//!
//! The local-model path is a recipe, not a kind of client: the chips in
//! Add a client ([`super::enable`], [`CHIPS`]) only fill in a name; nothing
//! about where a model runs is stored or shown.
//!
//! Composed for M3.15 (decided with the user; not drawn):
//! - clients have no display name: the `--client` name is the name
//!   everywhere;
//! - nothing records whether a client is connected right now, so Last call
//!   is always the last call's time and there's no status dot;
//! - with no clients, the Clients group says how one gets here; a read
//!   that failed says why in `danger`;
//! - a client turned off shows its kept level as text, not a select: turn
//!   it on to change it;
//! - while AI access is off the clients stay usable at full contrast:
//!   the off banner and the footer line are the only signal (SLI-179).

use std::cell::Cell;
use std::rc::Rc;

use chrono::NaiveDateTime;
use gpui_kit::base::{ElementExt as _, TestSupportExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Bounds, Context, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};
use orre_core::mcp_client::{AccessLevel, ClientName};

use crate::theme::tokens::{color, radius, size, spacing, typography, v0_2};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::field::SelectField;
use crate::ui::icon::Glyph;
use crate::ui::list::{ListKeysExt as _, Move};
use crate::ui::menu::{self, MenuGroup, MenuList, MenuOption, Select, SelectState};
use crate::ui::muted_for;
use crate::ui::text::TextRoleExt as _;
use crate::ui::toggle::Toggle;

use super::SettingsView;
use super::data::{ClientRow, RequestRow};
use super::table::{
    self, LEAD, caption, cell, column_label, count, group, group_title, mono, on_lane, plain, rich,
    row, selectable_row, toolbar,
};

/// What a level is called.
pub fn level_label(level: AccessLevel) -> &'static str {
    match level {
        AccessLevel::Aggregate => "Aggregate",
        AccessLevel::Pseudonymous => "Pseudonymous",
        AccessLevel::Standard => "Standard",
    }
}

/// A level in a few words, after its name in the Level select ("Aggregate ·
/// totals only", Paper `GZI-0`).
pub fn level_hint(level: AccessLevel) -> &'static str {
    match level {
        AccessLevel::Aggregate => "totals only",
        AccessLevel::Pseudonymous => "merchant tokens, not anonymous",
        AccessLevel::Standard => "merchant names",
    }
}

/// A level in words, before its id ("Totals only · aggregate", `DESIGN.md`
/// → "Settings": levels read as words first, id second).
pub fn level_words(level: AccessLevel) -> &'static str {
    match level {
        AccessLevel::Aggregate => "Totals only",
        AccessLevel::Pseudonymous => "Rows without names",
        AccessLevel::Standard => "Rows with names",
    }
}

/// The Level lane: 280, 0.2's `container-field`. The closed select draws
/// its value between 10px and 6px + an 8px chevron + 8px of padding
/// ([`SelectField`]), so 280 − 32 = 248 is left for the value; "Rows
/// without names · pseudonymous" needs more than 240 − 32 = 208, so 0.2's
/// `container-field-short` clips it.
const LEVEL_LANE: Pixels = v0_2::size::FIELD;

/// The Level menu's width: the lane and 0.2's `spacing-12`, 280 + 48 =
/// 328, opening from the lane's left edge over Last call. An option draws
/// 70 around its label (the menu's 1px border and 4px padding each side,
/// the option's 8px padding each side, the 16px icon slot, two 8px gaps
/// and the 12px tick slot: 2 + 8 + 16 + 16 + 16 + 12), which leaves 258
/// for a label, 10 more than the closed select's 248, so any label the
/// select shows whole shows whole in the menu, its tick beside it.
fn level_menu_width() -> Pixels {
    LEVEL_LANE + v0_2::spacing::S12
}

/// A client's level in its row: words, then the id.
pub fn level_cell(level: AccessLevel) -> String {
    format!("{} · {}", level_words(level), level.as_str())
}

/// What a level lets a client read (Paper `D8F-0`, `GZM-0`).
pub fn level_reads(level: AccessLevel) -> &'static str {
    match level {
        AccessLevel::Aggregate => {
            "Totals by month and category, budgets and net worth. No transactions, so no merchants."
        }
        AccessLevel::Pseudonymous => {
            "Transactions, with each merchant a token such as M-7f3a and each account a label. Amounts, dates and categories stay exact, so a merchant can still be guessed."
        }
        AccessLevel::Standard => "Transactions with merchant names and public tags.",
    }
}

/// What a level lets a client write.
pub fn level_writes(level: AccessLevel) -> &'static str {
    match level {
        AccessLevel::Aggregate => "It can save reviews but not suggest changes.",
        AccessLevel::Pseudonymous | AccessLevel::Standard => {
            "It can suggest changes in the Inbox and save reviews."
        }
    }
}

/// The Level options words first, as a row reads: "Totals only ·
/// aggregate" ([`level_cell`]). A row's select and Add a client's.
pub fn level_word_groups() -> Vec<MenuGroup> {
    vec![MenuGroup::new(
        None,
        AccessLevel::ALL
            .iter()
            .map(|level| MenuOption::new(level.as_str(), level_cell(*level)))
            .collect(),
    )]
}

/// The Enable dialog's Level options (0.1, Paper `GZI-0`): "Aggregate ·
/// totals only".
pub fn level_groups() -> Vec<MenuGroup> {
    vec![MenuGroup::new(
        None,
        AccessLevel::ALL
            .iter()
            .map(|level| {
                MenuOption::new(level.as_str(), level_label(*level)).hint(level_hint(*level))
            })
            .collect(),
    )]
}

/// When something last happened: `Today, 10:41`, `3 Nov, 21:40`, or with
/// the year when it isn't this one.
pub fn when(time: NaiveDateTime, today: chrono::NaiveDate) -> String {
    use chrono::Datelike as _;
    if time.date() == today {
        time.format("Today, %H:%M").to_string()
    } else if time.year() == today.year() {
        time.format("%-d %b, %H:%M").to_string()
    } else {
        time.format("%-d %b %Y, %H:%M").to_string()
    }
}

/// The command a client's configuration runs.
pub fn command(name: &ClientName) -> String {
    format!("orre mcp --client {name}")
}

/// The toolbar's title and caption.
pub const TITLE: &str = "AI clients";
pub const CAPTION: &str = "Each client sees only what its access level allows · nothing is shared until you enable a client";

/// The off banner's title.
pub const OFF_TITLE: &str = "AI access is off";

/// The off banner's body: no client can read, and the calls refused since
/// local midnight (`DESIGN.md` → "Settings", AI access off). Turning it
/// back on is the footer line's to say.
pub(super) fn off_body(refused_today: u64) -> String {
    let refused = match refused_today {
        0 => "No calls refused so far today.".to_owned(),
        1 => "1 call refused so far today.".to_owned(),
        n => format!("{n} calls refused so far today."),
    };
    format!("No client can read Orre. {refused} Every switch and level is kept.")
}

/// The kill switch's id and accessible name.
pub const KILL_SWITCH: &str = "ai-access";
pub const KILL_SWITCH_NAME: &str = "AI access";

/// The kill switch's own label; the sidebar foot says the same while it's
/// off (`DESIGN.md` → "Nav", SLI-175).
pub fn kill_switch_label(on: bool) -> &'static str {
    if on { "AI access is on" } else { OFF_TITLE }
}

/// The footer lane's id on MCP.
pub const FOOTER_LANE: &str = "settings-footer-lane";

/// The footer lane's line on MCP with no client enabled (`DESIGN.md` →
/// "Settings", No clients).
pub const NO_CLIENT_ENABLED: &str = "No client is enabled, so nothing can call Orre yet.";

/// The footer lane's line on MCP: which clients can read Orre, by the
/// names of the enabled ones ("a", "a and b", "a, b and c").
pub fn kill_switch_line(on: bool, clients: &[ClientRow]) -> String {
    let names: Vec<&str> = clients
        .iter()
        .filter(|client| client.enabled)
        .map(|client| client.name.as_str())
        .collect();
    let names = match names.as_slice() {
        [] => return NO_CLIENT_ENABLED.to_owned(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    if on {
        format!("{names} can read Orre, each at its own level.")
    } else {
        format!("Turn it on and {names} can call Orre again, at their levels.")
    }
}

/// "Add a client…" and the note's way to add Pi (`DESIGN.md` → "Settings").
pub const ADD_CLIENT: &str = "Add a client…";
pub const ADD_PI: &str = "Add Pi with a local model…";

/// The name the Pi chip fills in: Pi's `--client` name. A recipe, not a
/// kind of client.
pub const PI: &str = "pi";

/// Add a client's chips, in order: the label, and the `--client` name it
/// fills in (`docs/mcp-setup.md`). Nothing about a chip is stored.
pub const CHIPS: [(&str, &str); 4] = [
    ("Claude Code", "claude-code"),
    ("Claude Desktop", "claude-desktop"),
    ("Codex", "codex"),
    ("Pi", PI),
];

/// The where-reads-go note.
pub const WHERE_READS_GO: &str =
    "Orre answers only on this computer. The model decides where it goes next.";

/// What no level shares, under the note (v0.1's "What each level shares").
pub const NEVER_SHARED: &str = "Never shared at any level: account numbers, sort codes, names \
                                and addresses, your notes, share labels and private tags.";

/// A client row's … menu: its accessible name and options.
pub const CLIENT_MENU: &str = "Client actions";
pub const SHOW_SETUP: &str = "Show setup…";
pub const OPEN_LOG: &str = "Open its log";
pub const REMOVE_CLIENT: &str = "Remove client…";

fn client_menu_groups() -> Vec<MenuGroup> {
    vec![
        MenuGroup::new(
            None,
            vec![
                MenuOption::new("show-setup", SHOW_SETUP),
                MenuOption::new("open-log", OPEN_LOG),
            ],
        ),
        MenuGroup::new(None, vec![MenuOption::new("remove-client", REMOVE_CLIENT)]),
    ]
}

/// The lane of a row's … button.
const MENU_LANE: Pixels = size::CONTROL;

/// Between a row's … button and its menu, below it or above.
const MENU_GAP: Pixels = spacing::S1;

/// An element's bounds as last laid out (`ElementExt::on_prepaint`), read
/// when the user acts on it: `None` until it's drawn.
pub type Measured = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Whether a row's … menu opens upward (SLI-193): only when, opened
/// below `trigger`, it would run past the foot of `dialog`, and above it,
/// it stays inside the dialog's top. It flips, it's never moved along, so
/// it never covers its own row.
fn menu_opens_upward(trigger: Bounds<Pixels>, dialog: Bounds<Pixels>) -> bool {
    let height = menu::context_height(&client_menu_groups());
    trigger.bottom() + MENU_GAP + height > dialog.bottom()
        && trigger.top() - MENU_GAP - height >= dialog.top()
}

/// A client row's level select, and its … button's focus (where focus
/// goes back to when its menu closes). Kept for the clients listed now:
/// a reload drops the rest (`SettingsView::land_clients`).
pub struct RowControls {
    level: SelectState,
    menu_trigger: FocusHandle,
    /// Where the … button was last laid out.
    menu_bounds: Measured,
}

/// The one open … menu: whose row it belongs to, and its state. Opening
/// another row's menu replaces it, so at most one is ever open.
pub struct ClientMenu {
    name: ClientName,
    state: SelectState,
    /// Opened above the … button: there was no room below it.
    upward: bool,
}

/// LAST CONNECTED for a client that never called.
pub const NEVER: &str = "Never";

/// ACCESS for a client that asked to connect.
pub const NOT_ENABLED: &str = "Not enabled";

/// What the Clients group says while it's empty.
pub fn no_clients() -> Vec<table::Run> {
    vec![
        plain("No client is enabled yet. A client asks to connect the first time it runs "),
        mono("orre mcp --client <name>").color(color::TEXT_SECONDARY),
        plain(", and is listed below until you enable or ignore it."),
    ]
}

/// The line under a request, before its buttons.
pub fn request_line(request: &RequestRow) -> Vec<table::Run> {
    vec![
        plain("Its configuration runs "),
        mono(command(&request.name)).color(color::TEXT_SECONDARY),
        plain(
            ". It was refused before any tool ran, and stays refused until you \
             enable it.",
        ),
    ]
}

/// The neutral banner while AI access is off (Paper `GS7-0`).
fn off_banner(refused_today: u64) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap(spacing::S2_5)
        .p(spacing::S3)
        .rounded(radius::SURFACE)
        .border(size::HAIRLINE)
        .border_color(color::HAIRLINE)
        .child(
            Glyph::Refused
                .render_at(size::ICON_MD)
                .text_color(color::TEXT_SECONDARY),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(spacing::S1)
                .child(
                    div()
                        .text_role(typography::SECTION_TITLE)
                        .text_color(color::TEXT_STRONG)
                        .child(OFF_TITLE),
                )
                .child(caption(off_body(refused_today))),
        )
}

impl SettingsView {
    /// `name`'s row controls, made the first time its row is drawn.
    fn row_controls(&mut self, name: &ClientName, cx: &mut Context<Self>) -> &mut RowControls {
        self.client_controls
            .entry(name.clone())
            .or_insert_with(|| RowControls {
                level: SelectState::new(cx),
                menu_trigger: cx.focus_handle(),
                menu_bounds: Measured::default(),
            })
    }

    fn client_row(&mut self, client: &ClientRow, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected_client.as_ref() == Some(&client.name);
        let on = client.enabled;
        let name = client.name.clone();
        let toggled = client.name.clone();
        let level = if on {
            self.level_select(client, cx).into_any_element()
        } else {
            div()
                .text_role(typography::BODY)
                .text_color(muted_for(selected))
                .child(level_cell(client.level))
                .into_any_element()
        };
        selectable_row(format!("client-{}", client.name), selected)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.list_focus.focus(window, cx);
                this.select_client(name.clone(), cx)
            }))
            .child(
                cell(None)
                    .gap(spacing::S2)
                    .child(div().flex_none().w(LEAD))
                    .child(
                        div()
                            .min_w_0()
                            .text_ellipsis()
                            .text_role(typography::BODY)
                            .text_color(if on {
                                color::TEXT
                            } else {
                                color::TEXT_SECONDARY
                            })
                            .child(client.name.to_string()),
                    ),
            )
            .child(cell(Some(LEVEL_LANE)).child(level))
            .child(
                cell(Some(size::COLUMN_ACCOUNT)).child(match client.last_seen {
                    Some(time) => div()
                        .text_role(typography::BODY)
                        .text_color(if on {
                            color::TEXT_SECONDARY
                        } else {
                            muted_for(selected)
                        })
                        .child(when(time, self.clock.today)),
                    None => div()
                        .text_role(typography::BODY)
                        .text_color(muted_for(selected))
                        .child(NEVER),
                }),
            )
            .child(
                cell(Some(on_lane())).justify_end().child(
                    Toggle::new(
                        format!("client-on-{}", client.name),
                        on,
                        format!("{} can call Orre", client.name),
                    )
                    .accent()
                    .on_change(cx.listener(move |this, next: &bool, _, cx| {
                        this.turn_client(toggled.clone(), *next, cx)
                    })),
                ),
            )
            .child(
                cell(Some(MENU_LANE))
                    .justify_end()
                    .child(self.client_menu(&client.name, cx)),
            )
            .test_support()
            .into_any_element()
    }

    /// A row's level select: Totals only · aggregate, and so on.
    fn level_select(&mut self, client: &ClientRow, cx: &mut Context<Self>) -> Select {
        let view = cx.entity().downgrade();
        let (choose, step) = (view.clone(), view.clone());
        let chosen: SharedString = client.level.as_str().into();
        let open_chosen = chosen.clone();
        let (name, toggled, moved_name) = (
            client.name.clone(),
            client.name.clone(),
            client.name.clone(),
        );
        let groups = level_word_groups();
        let moved = groups.clone();
        let state = &self.row_controls(&client.name, cx).level;
        Select::new(
            format!("client-level-{}", client.name),
            format!("{}'s level", client.name),
            SelectField::new(
                format!("client-level-field-{}", client.name),
                level_cell(client.level),
            ),
            groups,
            Some(chosen),
            state,
        )
        .menu_width(level_menu_width())
        .on_toggle(move |open, window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.row_controls(&toggled, cx).level.set_open(
                    open,
                    Some(&open_chosen),
                    window,
                    cx,
                );
                cx.notify();
            });
        })
        .on_choose(move |key, window, cx| {
            let _ = choose.update(cx, |this, cx| {
                this.row_controls(&name, cx)
                    .level
                    .set_open(false, None, window, cx);
                if let Ok(level) = key.parse::<AccessLevel>() {
                    this.set_level(name.clone(), level, cx);
                }
                cx.notify();
            });
        })
        .on_move(move |delta, _, cx| {
            let _ = step.update(cx, |this, cx| {
                this.row_controls(&moved_name, cx)
                    .level
                    .move_highlight(&moved, delta);
                cx.notify();
            });
        })
    }

    /// A row's … button, and its menu while open: Show setup…, Open its
    /// log, Remove client… (a confirm).
    fn client_menu(&mut self, name: &ClientName, cx: &mut Context<Self>) -> AnyElement {
        let toggled = name.clone();
        let controls = self.row_controls(name, cx);
        let (trigger, measured) = (controls.menu_trigger.clone(), controls.menu_bounds.clone());
        let button = Button::new(format!("client-menu-{name}"), "…")
            .with_variant(ButtonVariant::Ghost)
            .track_focus(&trigger)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_client_menu(toggled.clone(), window, cx)
            }));
        let open = self.client_menu.as_ref().filter(|menu| &menu.name == name);
        let upward = open.is_some_and(|open| open.upward);
        let menu = open.map(|open| {
            let (chosen, moved, dismissed) = (
                cx.entity().downgrade(),
                cx.entity().downgrade(),
                cx.entity().downgrade(),
            );
            let chosen_name = name.clone();
            MenuList::new(CLIENT_MENU, client_menu_groups(), None, &open.state)
                .context()
                .own_keys()
                .width(size::COLUMN_ACCOUNT + size::CONTROL)
                .on_move(move |delta, _, cx| {
                    let _ = moved.update(cx, |this, cx| {
                        if let Some(open) = &mut this.client_menu {
                            open.state.move_highlight(&client_menu_groups(), delta);
                            cx.notify();
                        }
                    });
                })
                .on_choose(move |key, window, cx| {
                    let _ = chosen.update(cx, |this, cx| {
                        this.choose_client_action(chosen_name.clone(), key, window, cx)
                    });
                })
                .on_dismiss(move |window, cx| {
                    let _ = dismissed.update(cx, |this, cx| this.close_client_menu(window, cx));
                })
        });
        div()
            .relative()
            .flex_none()
            .child(button)
            .on_prepaint(move |bounds, _, _| measured.set(Some(bounds)))
            .when_some(menu, |this, menu| {
                this.child(if upward {
                    menu::above_end(MENU_GAP, menu)
                } else {
                    menu::below_end(size::CONTROL + MENU_GAP, menu)
                })
            })
            .into_any_element()
    }

    fn toggle_client_menu(
        &mut self,
        name: ClientName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .client_menu
            .as_ref()
            .is_some_and(|open| open.name == name)
        {
            self.close_client_menu(window, cx);
            return;
        }
        self.close_client_menu(window, cx);
        let controls = self.row_controls(&name, cx);
        let (trigger, measured) = (controls.menu_trigger.clone(), controls.menu_bounds.get());
        // Decided now, from the last frame's layout, so the menu is never
        // drawn the wrong way first.
        let upward = measured
            .zip(self.dialog_bounds.get())
            .is_some_and(|(trigger, dialog)| menu_opens_upward(trigger, dialog));
        let mut state = SelectState::with_trigger(trigger, cx);
        state.set_open(true, None, window, cx);
        state.highlight_first(&client_menu_groups());
        self.client_menu = Some(ClientMenu {
            name,
            state,
            upward,
        });
        cx.notify();
    }

    fn close_client_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut open) = self.client_menu.take() {
            open.state.set_open(false, None, window, cx);
            cx.notify();
        }
    }

    /// After the clients were read again: forgets the row controls of
    /// clients no longer listed, and their … menu if it was open.
    pub(super) fn prune_client_controls(&mut self) {
        let ai = &self.ai;
        self.client_controls
            .retain(|name, _| ai.client(name).is_some());
        if self
            .client_menu
            .as_ref()
            .is_some_and(|open| ai.client(&open.name).is_none())
        {
            self.client_menu = None;
        }
    }

    fn choose_client_action(
        &mut self,
        name: ClientName,
        key: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_client_menu(window, cx);
        match key.as_ref() {
            "show-setup" => self.request_setup(name, cx),
            "open-log" => self.open_log_for(Some(name.to_string()), cx),
            "remove-client" => self.request_remove(name, cx),
            _ => {}
        }
    }

    fn request_rows(&self, request: &RequestRow, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let (ignore, enable) = (request.name.clone(), request.name.clone());
        let line = row()
            .child(
                cell(None)
                    .gap(spacing::S2)
                    .child(div().flex_none().w(LEAD))
                    .child(
                        div()
                            .text_role(typography::BODY)
                            .text_color(color::TEXT)
                            .child(request.name.to_string()),
                    ),
            )
            .child(
                cell(Some(LEVEL_LANE))
                    .text_role(typography::BODY)
                    .text_color(color::TEXT_MUTED)
                    .child(NOT_ENABLED),
            )
            .child(
                cell(Some(size::COLUMN_ACCOUNT))
                    .text_role(typography::BODY)
                    .text_color(color::TEXT_SECONDARY)
                    .child(
                        request
                            .last_tried
                            .map_or_else(|| "—".to_owned(), |time| when(time, self.clock.today)),
                    ),
            )
            .child(
                cell(Some(size::COLUMN_AMOUNT))
                    .justify_end()
                    .text_role(typography::BODY)
                    .text_color(color::TEXT)
                    .child(count(request.refused)),
            )
            .child(div().flex_none().w(on_lane() + MENU_LANE));
        let foot = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .pt(spacing::S1)
            .pr(spacing::S2)
            .pl(spacing::S2 + LEAD + spacing::S2)
            .child(
                rich(
                    typography::CAPTION,
                    color::TEXT_MUTED,
                    request_line(request),
                )
                .flex_1()
                .min_w_0(),
            )
            .child(
                Button::new(format!("ignore-{}", request.name), "Ignore")
                    .on_click(cx.listener(move |this, _, _, cx| this.ignore(ignore.clone(), cx))),
            )
            .child(
                Button::new(format!("enable-{}", request.name), "Enable…").on_click(
                    cx.listener(move |this, _, _, cx| this.request_enable(enable.clone(), cx)),
                ),
            );
        [line.into_any_element(), foot.into_any_element()]
    }

    /// The kill switch and its label: Settings' footer element on MCP.
    /// It acts at once, with no confirm, and leaves every client's own
    /// switch as it was.
    pub(crate) fn footer_switch(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.ai.on;
        div()
            .flex()
            .items_center()
            .gap(spacing::S2)
            .child(
                Toggle::new(KILL_SWITCH, on, KILL_SWITCH_NAME)
                    .accent()
                    .track_focus(&self.kill_switch_focus)
                    .on_change(cx.listener(|this, next: &bool, _, cx| this.set_ai_on(*next, cx))),
            )
            .child(
                div()
                    .text_role(typography::BODY)
                    .text_color(color::TEXT_SECONDARY)
                    .child(kill_switch_label(on)),
            )
            .into_any_element()
    }

    pub(super) fn render_clients(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let on = self.ai.on;
        let add_client = Button::new("add-client", ADD_CLIENT)
            .track_focus(&self.add_client_focus)
            .on_click(cx.listener(|this, _, _, cx| this.request_add_client(false, cx)));

        let clients_header = row()
            .child(group_title(
                "Clients",
                Some(self.ai.clients.len().to_string()),
                None,
            ))
            .child(column_label("Level", Some(LEVEL_LANE), false))
            .child(column_label("Last call", Some(size::COLUMN_ACCOUNT), false))
            .child(column_label("On", Some(on_lane()), true))
            .child(div().flex_none().w(MENU_LANE));
        let rows: Vec<AnyElement> = self
            .ai
            .clients
            .clone()
            .iter()
            .map(|client| self.client_row(client, cx))
            .collect();
        let clients = group(false).child(clients_header).children(rows).when(
            self.ai.clients.is_empty() && self.ai_error.is_none(),
            |this| {
                this.child(
                    div()
                        .px(spacing::S2)
                        .pl(spacing::S2 + LEAD + spacing::S2)
                        .py(spacing::S1)
                        .child(rich(typography::CAPTION, color::TEXT_MUTED, no_clients())),
                )
            },
        );

        let requests = (!self.ai.requests.is_empty()).then(|| {
            let header = row()
                .child(group_title(
                    "Asked to connect",
                    Some(self.ai.requests.len().to_string()),
                    None,
                ))
                .child(column_label("Access", Some(LEVEL_LANE), false))
                .child(column_label(
                    "Last tried",
                    Some(size::COLUMN_ACCOUNT),
                    false,
                ))
                .child(column_label("Refused", Some(size::COLUMN_AMOUNT), true))
                .child(div().flex_none().w(on_lane() + MENU_LANE));
            let rows: Vec<AnyElement> = self
                .ai
                .requests
                .clone()
                .iter()
                .flat_map(|request| self.request_rows(request, cx))
                .collect();
            group(true).child(header).children(rows)
        });

        // Where reads go, and the local-model path (a link, not a kind of
        // client); then what no level shares.
        let note = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(spacing::S1)
            .pt(spacing::S3)
            .pr(spacing::S2)
            .pl(spacing::S2 + LEAD + spacing::S2)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(spacing::S2)
                    .child(caption(WHERE_READS_GO).flex_1().min_w_0())
                    .child(
                        Button::new("add-pi", ADD_PI)
                            .with_variant(ButtonVariant::Ghost)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.request_add_client(true, cx)),
                            ),
                    ),
            )
            .child(caption(NEVER_SHARED));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(toolbar(TITLE, CAPTION, add_client))
            .child(
                table::body("clients-body")
                    .key_context(table::LIST_CONTEXT)
                    .track_focus(&self.list_focus.clone().tab_stop(true))
                    .on_list_move(
                        &table::LIST_KEYS,
                        cx.listener(|this, to: &Move, _, cx| this.select_next(*to, cx)),
                    )
                    .when(!on, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .pt(spacing::S3)
                                .child(off_banner(self.ai.refused_today)),
                        )
                    })
                    .when_some(self.ai_error.clone(), |this, error| {
                        this.child(
                            div()
                                .pt(spacing::S3)
                                .px(spacing::S2)
                                .text_role(typography::CAPTION)
                                .text_color(color::DANGER)
                                .child(error),
                        )
                    })
                    .child(clients)
                    .children(requests)
                    .child(note)
                    .test_support(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod kill_switch;

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn times_read_relative_to_today() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 10).unwrap();
        let at = |date: &str| NaiveDateTime::parse_from_str(date, "%Y-%m-%d %H:%M").unwrap();
        assert_eq!(when(at("2026-11-10 10:41"), today), "Today, 10:41");
        assert_eq!(when(at("2026-11-03 21:40"), today), "3 Nov, 21:40");
        assert_eq!(when(at("2025-12-31 08:15"), today), "31 Dec 2025, 08:15");
    }

    #[test]
    fn every_level_says_what_it_shares() {
        for level in AccessLevel::ALL {
            assert!(level_reads(*level).ends_with('.'));
            assert!(level_writes(*level).ends_with('.'));
        }
        assert_eq!(
            command(&ClientName::new("my-agent").unwrap()),
            "orre mcp --client my-agent"
        );
    }
}

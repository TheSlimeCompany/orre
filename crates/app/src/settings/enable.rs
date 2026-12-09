//! The Enable dialog (`docs/DESIGN.md` → "Settings" → **Enable dialog**;
//! Paper `GYO-0`), opened by "Enable…" on a client that asked to connect.
//!
//! "Enable `my-agent`?", when it asked, and Level, starting at Aggregate,
//! the least shared, with what that level shares under it. Cancel /
//! "Enable" (neutral primary). The only way a client gets enabled in the
//! app: MCP stays off until the user approves one here.
//!
//! Composed for M3.15 (decided with the user): no Name field, since clients
//! have no display name; a refusal from core is said in `danger` under the
//! level's caption.
//!
//! Opened with [`EnableDialog::add`] ("Add a client…", "Add Pi with a local
//! model…" on Settings · MCP; `docs/DESIGN.md` → "Settings", SLI-157), it is
//! Add a client, stacked over Settings: the client chips ([`CHIPS`]), the
//! `--client` name (empty, or filled in by a chip; editable; it isn't a
//! password), and the same Level. "Add {name}" enables it, then Connect
//! ([`super::setup`]) shows what to paste. The button and the footer name
//! the client only once the typed text is a valid name (`shown_name`);
//! until then they read "Add" and "…into the client." A chip only fills in
//! a name: Orre stores nothing about the chip, or where a client's model
//! runs. A name that is already a client is refused, so adding never
//! changes one: core refuses any name with a row ([`Enabling::Added`]),
//! including a request that arrived since the list was read and an ignored
//! one, which isn't listed; a client listed here is refused before core is
//! asked.

use chrono::NaiveDateTime;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use orre_core::mcp_client::{AccessLevel, ClientName, Enabling};

use crate::accounts::DialogClosed;
use crate::theme::tokens::{color, size, spacing, typography};
use crate::ui::button::{Button, ButtonVariant, Chip};
use crate::ui::dialog::Dialog;
use crate::ui::field::{FieldRow, SelectField, error_caption, text_input};
use crate::ui::menu::{Select, SelectState};

use super::SettingsView;
use super::clients::{
    CHIPS, PI, level_cell, level_groups, level_hint, level_label, level_reads, level_word_groups,
    level_writes,
};
use super::table::{caption, mono, plain, rich};

/// The Enable dialog.
pub struct EnableDialog {
    settings: Entity<SettingsView>,
    mode: Mode,
    today: chrono::NaiveDate,
    level: AccessLevel,
    level_select: SelectState,
    focus: FocusHandle,
    error: Option<SharedString>,
}

/// Which dialog it is: Enable, for a client that asked, or Add a client.
enum Mode {
    Enable {
        name: ClientName,
        /// When it asked, local time.
        asked: Option<NaiveDateTime>,
    },
    Add(Adding),
}

/// Add a client's name field, and the name as typed.
struct Adding {
    input: Entity<InputState>,
    typed: String,
    _typing: Subscription,
}

impl EventEmitter<DialogClosed> for EnableDialog {}

impl EnableDialog {
    /// Enable, for `name`, a client that asked to connect.
    pub fn new(
        settings: Entity<SettingsView>,
        name: ClientName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (asked, today) = {
            let view = settings.read(cx);
            (
                view.ai()
                    .request(&name)
                    .and_then(|request| request.last_tried),
                view.clock().today,
            )
        };
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            settings,
            mode: Mode::Enable { name, asked },
            today,
            level: AccessLevel::Aggregate,
            level_select: SelectState::new(cx),
            focus,
            error: None,
        }
    }

    /// Add a client: no name and no chip, or Pi's with `pi`. Focus is in
    /// the name field.
    pub fn add(
        settings: Entity<SettingsView>,
        pi: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typed = if pi { PI } else { "" }.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(typed.clone()));
        input.read(cx).focus_handle(cx).focus(window, cx);
        let _typing = cx.subscribe(&input, |this: &mut Self, input, event, cx| {
            if let (InputEvent::Change, Mode::Add(adding)) = (event, &mut this.mode) {
                adding.typed = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        let today = settings.read(cx).clock().today;
        Self {
            settings,
            mode: Mode::Add(Adding {
                input,
                typed,
                _typing,
            }),
            today,
            level: AccessLevel::Aggregate,
            level_select: SelectState::new(cx),
            focus: cx.focus_handle(),
            error: None,
        }
    }

    /// Whether this is Add a client, for a name that didn't ask.
    pub fn is_adding(&self) -> bool {
        matches!(self.mode, Mode::Add(_))
    }

    /// The name Add a client would add, as typed.
    pub fn typed(&self) -> Option<&str> {
        match &self.mode {
            Mode::Add(adding) => Some(adding.typed.as_str()),
            Mode::Enable { .. } => None,
        }
    }

    /// Puts `name` in Add a client's name field: what a chip does.
    pub fn fill_in(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Mode::Add(adding) = &mut self.mode {
            // Setting the value doesn't report a change, so keep `typed` too.
            adding.typed = name.to_owned();
            let name = SharedString::from(name.to_owned());
            adding
                .input
                .update(cx, |input, cx| input.set_value(name, window, cx));
            cx.notify();
        }
    }

    pub fn level(&self) -> AccessLevel {
        self.level
    }

    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    /// Chooses the level to enable at.
    pub fn choose(&mut self, level: AccessLevel, cx: &mut Context<Self>) {
        self.level = level;
        cx.notify();
    }

    /// Enables the client, or says why it can't.
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        let level = self.level;
        let (name, how) = match &self.mode {
            Mode::Enable { name, .. } => (Ok(name.clone()), Enabling::Asked),
            Mode::Add(adding) => (self.added_name(adding.typed.trim(), cx), Enabling::Added),
        };
        let result = name.and_then(|name| {
            self.settings
                .update(cx, |settings, cx| settings.enable(&name, level, how, cx))
                .map(|()| name)
        });
        match result {
            Ok(name) => {
                cx.emit(DialogClosed);
                if self.is_adding() {
                    // Next, what to paste (`DESIGN.md` → "Connect pi").
                    self.settings
                        .update(cx, |settings, cx| settings.request_setup(name, cx));
                }
            }
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    /// The name Add a client adds: a valid name that isn't listed yet, so
    /// adding never changes a client the user already has. Only the list
    /// as last read: it says so in the row's terms, and core's check
    /// ([`Enabling::Added`]) catches the names the list doesn't show.
    fn added_name(&self, typed: &str, cx: &Context<Self>) -> Result<ClientName, SharedString> {
        let name = ClientName::new(typed).map_err(|error| super::sentence(&error.to_string()))?;
        if self.settings.read(cx).ai().client(&name).is_some() {
            return Err(format!("{name} is already a client. Change it from its row.").into());
        }
        Ok(name)
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(DialogClosed);
    }

    fn select(&self, cx: &mut Context<Self>) -> Select {
        let view = cx.entity().downgrade();
        let (choose, step) = (view.clone(), view.clone());
        let chosen: SharedString = self.level.as_str().into();
        let open_chosen = chosen.clone();
        // Add a client reads words first, as the rows do (`DESIGN.md` →
        // "Settings"); Enable keeps 0.1's name and hint.
        let (groups, field) = if self.is_adding() {
            (
                level_word_groups(),
                SelectField::new("enable-level-field", level_cell(self.level)),
            )
        } else {
            (
                level_groups(),
                SelectField::new("enable-level-field", level_label(self.level))
                    .hint(level_hint(self.level)),
            )
        };
        let moved = groups.clone();
        Select::new(
            "enable-level",
            "Level",
            field,
            groups,
            Some(chosen),
            &self.level_select,
        )
        .menu_width(self.level_menu_width())
        .on_toggle(move |open, window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.level_select
                    .set_open(open, Some(&open_chosen), window, cx);
                cx.notify();
            });
        })
        .on_choose(move |key, window, cx| {
            let _ = choose.update(cx, |this, cx| {
                this.level_select.set_open(false, None, window, cx);
                if let Ok(level) = key.parse() {
                    this.choose(level, cx);
                }
            });
        })
        .on_move(move |delta, _, cx| {
            let _ = step.update(cx, |this, cx| {
                this.level_select.move_highlight(&moved, delta);
                cx.notify();
            });
        })
    }
}

impl EnableDialog {
    /// "Enable `my-agent`?"
    fn title(&self) -> Vec<super::table::Run> {
        match &self.mode {
            Mode::Add(_) => vec![plain("Add a client")],
            Mode::Enable { name, .. } => vec![plain("Enable "), mono(name.to_string()), plain("?")],
        }
    }

    /// Enable is 0.1's dialog; Add a client stacks over Settings, wider.
    fn width(&self) -> gpui_kit::Pixels {
        match self.mode {
            Mode::Add(_) => super::NARROW_DIALOG_WIDTH,
            Mode::Enable { .. } => size::DIALOG,
        }
    }

    /// The Level menu's width: the field's, the dialog inside its padding
    /// less the label lane.
    pub(super) fn level_menu_width(&self) -> gpui_kit::Pixels {
        self.width() - spacing::S4 * 2. - size::FIELD_LABEL - spacing::S2
    }

    /// The chip whose name is typed, if any.
    fn chip(typed: &str) -> Option<&'static str> {
        CHIPS
            .iter()
            .find(|(_, name)| *name == typed.trim())
            .map(|(label, _)| *label)
    }

    /// Add a client's primary: "Add pi", or "Add" until the typed text is
    /// a valid name.
    fn add_label(typed: &str) -> String {
        match shown_name(typed) {
            Some(name) => format!("Add {name}"),
            None => "Add".to_owned(),
        }
    }

    /// Add a client's footer: what comes next, for the name it would add.
    fn next_step(typed: &str) -> String {
        match shown_name(typed) {
            Some(name) => format!("Next, Orre shows what to paste into {name}."),
            None => "Next, Orre shows what to paste into the client.".to_owned(),
        }
    }

    /// What the dialog shows, as plain data (test-only, ROADMAP U.3).
    #[cfg(any(test, feature = "dev-driver"))]
    pub fn describe(&self) -> crate::ui::describe::Dialog {
        use crate::ui::describe::{Action, Dialog};
        if let Mode::Add(adding) = &self.mode {
            return Dialog {
                title: super::table::Run::joined(&self.title()),
                fields: vec![
                    (
                        "Client".to_owned(),
                        Self::chip(&adding.typed).unwrap_or_default().to_owned(),
                    ),
                    ("Name".to_owned(), adding.typed.clone()),
                    ("Level".to_owned(), level_cell(self.level)),
                    ("footer".to_owned(), Self::next_step(&adding.typed)),
                ],
                error: self.error.as_ref().map(ToString::to_string),
                actions: vec![
                    Action::button("Cancel", true),
                    Action::button(Self::add_label(&adding.typed), true),
                ],
            };
        }
        Dialog {
            title: super::table::Run::joined(&self.title()),
            fields: vec![(
                "Level".to_owned(),
                format!("{} · {}", level_label(self.level), level_hint(self.level)),
            )],
            error: self.error.as_ref().map(ToString::to_string),
            actions: vec![
                Action::button("Cancel", true),
                Action::button("Enable", true),
            ],
        }
    }
}

impl Render for EnableDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = rich(typography::TITLE, color::TEXT, self.title()).whitespace_nowrap();
        let asked = match &self.mode {
            Mode::Enable { asked, .. } => *asked,
            Mode::Add(_) => None,
        };
        let asked = match asked {
            Some(time) if time.date() == self.today => vec![
                plain("It asked to connect today at "),
                mono(time.format("%H:%M").to_string()),
                plain(". "),
            ],
            Some(time) => vec![
                plain(format!(
                    "It asked to connect on {} at ",
                    time.format("%-d %b")
                )),
                mono(time.format("%H:%M").to_string()),
                plain(". "),
            ],
            None => Vec::new(),
        };
        let mut intro = asked;
        intro.push(plain(
            "Choose what it can see. You can change the level or turn the client off at any time.",
        ));
        let fields = div()
            .flex()
            .flex_col()
            .gap(spacing::S2)
            .child(FieldRow::new("Level", self.select(cx)))
            .child(
                div()
                    .pl(size::FIELD_LABEL + spacing::S2)
                    .child(caption(format!(
                        "{} {}",
                        level_reads(self.level),
                        level_writes(self.level)
                    ))),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(error_caption(error))
            });
        let on_cancel = cx.entity().downgrade();
        let (intro, fields, confirm, lead) = match &self.mode {
            Mode::Enable { .. } => (
                rich(typography::CAPTION, color::TEXT_MUTED, intro),
                fields,
                "Enable".to_owned(),
                None,
            ),
            Mode::Add(adding) => {
                let chosen = Self::chip(&adding.typed);
                let chips = div()
                    .flex()
                    .flex_wrap()
                    .gap(spacing::S2)
                    .children(CHIPS.iter().map(|(label, name)| {
                        Chip::new(format!("add-chip-{name}"), *label)
                            .active(chosen == Some(*label))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.fill_in(name, window, cx)
                            }))
                    }));
                let name = FieldRow::new("Name", text_input(&adding.input));
                (
                    rich(
                        typography::CAPTION,
                        color::TEXT_MUTED,
                        vec![plain(
                            "Choose the client, then what it can see. A new client starts at \
                             totals only.",
                        )],
                    ),
                    div()
                        .flex()
                        .flex_col()
                        .gap(spacing::S2)
                        .child(chips)
                        .child(name)
                        .child(div().pl(size::FIELD_LABEL + spacing::S2).child(caption(
                            "The name after --client in its configuration. It isn't a password.",
                        )))
                        .child(fields),
                    Self::add_label(&adding.typed),
                    Some(Self::next_step(&adding.typed)),
                )
            }
        };
        Dialog::with_title(title, &self.focus)
            .width(self.width())
            .when(self.is_adding(), |dialog| dialog.layer(1))
            .body(intro)
            .body(fields)
            .when_some(lead, |dialog, lead| dialog.footer_lead(caption(lead)))
            .action(
                Button::new("enable-cancel", "Cancel")
                    .with_variant(ButtonVariant::Secondary)
                    .with_surface(color::FLOAT)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
            )
            .action(
                Button::new("enable-confirm", confirm)
                    .with_variant(ButtonVariant::Primary)
                    .with_surface(color::FLOAT)
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
            )
            .on_cancel(move |_, cx| {
                let _ = on_cancel.update(cx, |this, cx| this.cancel(cx));
            })
    }
}

/// The name Add a client's button and footer show: the typed text, trimmed,
/// only when it is a valid client name, so text that can't be added (a
/// space, a disallowed character, too long) is never echoed back as one.
/// Submitting still says why it's refused.
fn shown_name(typed: &str) -> Option<ClientName> {
    ClientName::new(typed.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::{EnableDialog, shown_name};

    #[test]
    fn only_a_valid_name_is_shown() {
        for typed in [
            "",
            "   ",
            "my agent!",
            "my agent",
            "agent!",
            "orre",
            &"a".repeat(65),
        ] {
            assert_eq!(shown_name(typed), None, "{typed:?}");
            assert_eq!(EnableDialog::add_label(typed), "Add");
            assert_eq!(
                EnableDialog::next_step(typed),
                "Next, Orre shows what to paste into the client."
            );
        }
        for typed in ["pi", " pi ", &"a".repeat(64)] {
            let name = typed.trim();
            assert_eq!(
                shown_name(typed).map(|n| n.to_string()).as_deref(),
                Some(name)
            );
            assert_eq!(EnableDialog::add_label(typed), format!("Add {name}"));
            assert_eq!(
                EnableDialog::next_step(typed),
                format!("Next, Orre shows what to paste into {name}.")
            );
        }
    }
}

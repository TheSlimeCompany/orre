//! The opened row (`docs/DESIGN.md` → "Ledger: a register edited in the
//! row" → "The opened row"; SLI-144, SLI-153): a `surface` panel under a
//! Ledger row, with the row's accent bar, holding the user's fields in the
//! Description lane and the bank's facts, read only, in the lanes from
//! Category to Amount.
//!
//! Presentation only, built from slots the view fills: the user's fields
//! (Name, Tags, Note), a details slot under them (SLI-204's collapsible
//! "Details" goes there), the bank's facts, and an optional history under
//! them (SLI-174's History block). Its foot: quiet "Exclude…" E and "Mark
//! as a transfer…" T on the left; the status text, Cancel esc and primary
//! Save ↵ on the right. Nothing here writes: the view decides what each
//! button does, and that nothing is written until Save.

use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};

use crate::theme::tokens::v0_2::{color, size, spacing, typography};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// "From the bank · not editable".
pub(crate) const TITLE_COLOR: Rgba = color::FAINT;
/// A bank fact's label ("Text").
pub(crate) const FACT_LABEL_COLOR: Rgba = color::FAINT;
/// A bank fact's value.
pub(crate) const FACT_VALUE_COLOR: Rgba = color::INK_2;
/// The foot's status text.
pub(crate) const STATUS_COLOR: Rgba = color::MUTED;

/// The bank lane's title.
pub const FROM_THE_BANK: &str = "From the bank · not editable";

/// The Note field's width (`DESIGN.md` → "The opened row": Note 496).
pub const NOTE_WIDTH: Pixels = px(496.);

/// Where the Description lane starts in a Ledger row, and so the opened
/// row's fields: 24px padding, the 16px select box, the 52px date and two
/// 16px gaps (124px).
pub fn description_inset() -> Pixels {
    spacing::S6 + size::ICON + spacing::S4 + size::COLUMN_DATE + spacing::S4
}

/// The bank lane's width: Category to Amount, with or without the Account
/// lane between them.
pub fn bank_width(account_column: bool) -> Pixels {
    let account = if account_column {
        size::COLUMN_ACCOUNT + spacing::S4
    } else {
        px(0.)
    };
    size::COLUMN_CATEGORY + spacing::S4 + account + size::COLUMN_AMOUNT
}

/// One of the bank's facts: a 24px line, the label ("Text", "Posted",
/// "Import") faint in the date lane's width, the value in `ink-2`.
#[derive(IntoElement)]
pub struct BankFact {
    label: SharedString,
    value: SharedString,
}

impl BankFact {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

impl RenderOnce for BankFact {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(spacing::S4)
            .h(spacing::S6)
            .text_role(typography::META)
            .child(
                div()
                    .flex_none()
                    .w(size::COLUMN_DATE)
                    .text_color(FACT_LABEL_COLOR)
                    .child(self.label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .overflow_hidden()
                    .text_color(FACT_VALUE_COLOR)
                    .child(self.value),
            )
    }
}

/// The opened row. Elements: `{id}`, `{id}-fields`, `{id}-details`,
/// `{id}-bank` (titled `{id}-bank-title`), `{id}-history`, and the foot's
/// `{id}-exclude`, `{id}-transfer`, `{id}-status`, `{id}-cancel`,
/// `{id}-save`.
///
/// ```
/// use gpui_kit::{IntoElement as _, div};
/// use orre_app::ui::ledger_row::{BankFact, OpenedRow};
///
/// let _opened = OpenedRow::new("opened-42")
///     .user_fields(div())
///     .bank_facts(BankFact::new("Text", "BLUE BOTTLE 0042"))
///     .history(None)
///     .status("Note changed, not saved");
/// ```
#[derive(IntoElement)]
pub struct OpenedRow {
    id: SharedString,
    account_column: bool,
    fields: Option<AnyElement>,
    details: Option<AnyElement>,
    bank_facts: Vec<AnyElement>,
    history: Option<AnyElement>,
    status: Option<SharedString>,
    can_save: bool,
    on_exclude: Option<ClickHandler>,
    on_transfer: Option<ClickHandler>,
    on_cancel: Option<ClickHandler>,
    on_save: Option<ClickHandler>,
}

impl OpenedRow {
    /// An empty opened row, with the Account column, Save enabled.
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            account_column: true,
            fields: None,
            details: None,
            bank_facts: Vec::new(),
            history: None,
            status: None,
            can_save: true,
            on_exclude: None,
            on_transfer: None,
            on_cancel: None,
            on_save: None,
        }
    }

    /// Lines the lanes up with rows drawn with or without the Account
    /// column ([`super::LedgerRow::account_column`]).
    pub fn account_column(mut self, shown: bool) -> Self {
        self.account_column = shown;
        self
    }

    /// The user's fields (Name, Tags, Note), in the Description lane.
    pub fn user_fields(mut self, fields: impl IntoElement) -> Self {
        self.fields = Some(fields.into_any_element());
        self
    }

    /// What goes under the user's fields (SLI-204's "Details").
    pub fn details(mut self, details: impl IntoElement) -> Self {
        self.details = Some(details.into_any_element());
        self
    }

    /// Adds one of the bank's facts under "From the bank · not editable".
    pub fn bank_facts(mut self, fact: impl IntoElement) -> Self {
        self.bank_facts.push(fact.into_any_element());
        self
    }

    /// The row's history, under the bank's facts, or nothing.
    pub fn history(mut self, history: Option<AnyElement>) -> Self {
        self.history = history;
        self
    }

    /// The foot's status text ("Note changed, not saved").
    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// Whether Save can be pressed.
    pub fn can_save(mut self, can_save: bool) -> Self {
        self.can_save = can_save;
        self
    }

    /// Runs `handler` on "Exclude…".
    pub fn on_exclude(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_exclude = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on "Mark as a transfer…".
    pub fn on_transfer(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_transfer = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on Cancel.
    pub fn on_cancel(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_cancel = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on Save.
    pub fn on_save(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_save = Some(Box::new(handler));
        self
    }
}

/// A foot button: `variant`, `label`, its key, and the owner's handler.
fn foot_button(
    id: SharedString,
    label: &'static str,
    keys: &'static str,
    variant: ButtonVariant,
    handler: Option<ClickHandler>,
) -> Button {
    Button::new(id, label)
        .with_variant(variant)
        .with_surface(color::SURFACE)
        .shortcut(keys)
        .when_some(handler, |this, handler| {
            this.on_click(move |event, window, cx| handler(event, window, cx))
        })
}

impl RenderOnce for OpenedRow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = self.id;
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));
        let inset = description_inset();

        let user = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(spacing::S3)
            .child(
                div()
                    .id(part("fields"))
                    .test_support()
                    .flex()
                    .flex_col()
                    .gap(spacing::S2)
                    .children(self.fields),
            )
            .when_some(self.details, |this, details| {
                this.child(div().id(part("details")).test_support().child(details))
            });

        let bank = div()
            .id(part("bank"))
            .test_support()
            .flex()
            .flex_col()
            .flex_none()
            .w(bank_width(self.account_column))
            .child(
                div()
                    .id(part("bank-title"))
                    .test_support()
                    .aria_label(FROM_THE_BANK)
                    .flex()
                    .items_center()
                    .h(spacing::S6)
                    .text_role(typography::META)
                    .text_color(TITLE_COLOR)
                    .child(FROM_THE_BANK),
            )
            .children(self.bank_facts)
            .when_some(self.history, |this, history| {
                this.child(
                    div()
                        .id(part("history"))
                        .test_support()
                        .mt(spacing::S2)
                        .child(history),
                )
            });

        let foot = div()
            .flex()
            .items_center()
            .gap(spacing::S2)
            .pl(inset)
            .pr(spacing::S6)
            .py(spacing::S2)
            .child(foot_button(
                part("exclude"),
                "Exclude…",
                "E",
                ButtonVariant::V0_2Quiet,
                self.on_exclude,
            ))
            .child(foot_button(
                part("transfer"),
                "Mark as a transfer…",
                "T",
                ButtonVariant::V0_2Quiet,
                self.on_transfer,
            ))
            .child(div().flex_1())
            .when_some(self.status, |this, status| {
                this.child(
                    div()
                        .id(part("status"))
                        .test_support()
                        .aria_label(status.clone())
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .text_color(STATUS_COLOR)
                        .child(status),
                )
            })
            .child(foot_button(
                part("cancel"),
                "Cancel",
                "esc",
                ButtonVariant::V0_2Quiet,
                self.on_cancel,
            ))
            .child(
                foot_button(
                    part("save"),
                    "Save",
                    "↵",
                    ButtonVariant::V0_2Primary,
                    self.on_save,
                )
                .disabled(!self.can_save),
            );

        div()
            .id(id.clone())
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .bg(color::SURFACE)
            .child(
                div()
                    .flex()
                    .gap(spacing::S4)
                    .pl(inset)
                    .pr(spacing::S6)
                    .pt(spacing::S3)
                    .child(user)
                    .child(bank),
            )
            .child(foot)
            .child(
                div()
                    .when(cfg!(test), |this| {
                        this.debug_selector(|| OPENED_BAR_SELECTOR.into())
                    })
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(spacing::S0_5)
                    .bg(color::ACCENT),
            )
    }
}

/// The debug selector on the opened row's accent bar, for tests.
pub(crate) const OPENED_BAR_SELECTOR: &str = "orre-opened-row-bar";

#[cfg(test)]
mod tests;

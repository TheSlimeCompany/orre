//! The undo notification (`docs/DESIGN.md` → "Transactions additions" →
//! "Undo notification"; Paper `53O-0`): after a change to many existing
//! rows, a floating bar in the bulk-action bar's place says what changed and
//! offers to undo it.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::theme::tokens::{color, radius, shadow, size, spacing, typography};
use crate::ui::bulk_action_bar::ACTIONS_LANE;
use crate::ui::button::{Button, ButtonVariant, IconButton, IconButtonSize};
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The undo bar's button, also what views' `describe()` report.
pub const UNDO: &str = "Undo";

/// The bar: `float`, 1px `border`, `radius-lg`, the Toolbar shadow; 8px
/// block, 12px left and 8px right padding, 12px gaps. A 14px `check` in
/// `text`, the change in body text, outline "Undo", and a 24px dismiss
/// button.
///
/// The owner positions it where the bulk-action bar sits, and keeps it until
/// it's dismissed or the next change replaces it.
///
/// With [`two_lanes`](Self::two_lanes) it spans its slot instead, as two
/// lanes: what changed and "Undo" in a pill at the left, and at the right
/// a clear slot as wide as the bulk-action bar's actions with the dismiss
/// button in a pill at its end. There a message split by its owner
/// ([`message_split`](Self::message_split)) cuts only its tail short, and
/// the whole message shows on hover.
#[derive(IntoElement)]
pub struct UndoBar {
    message: AnyElement,
    /// The message as plain text, when it was given as such ([`new`]), for
    /// the two-lane bar to show on hover.
    ///
    /// [`new`]: Self::new
    text: Option<SharedString>,
    /// The message in two parts, a head that always shows and a tail that
    /// may be cut short, as its owner splits it ([`message_split`]).
    ///
    /// [`message_split`]: Self::message_split
    split: Option<(SharedString, SharedString)>,
    /// Whether it shows "Undo"; a bar for a change that can't be undone
    /// here says it alone.
    undo: bool,
    on_undo: Option<ClickHandler>,
    on_dismiss: Option<ClickHandler>,
    two_lanes: bool,
}

impl UndoBar {
    /// A bar saying `message` ("12 set to Groceries").
    pub fn new(message: impl Into<SharedString>) -> Self {
        let text = message.into();
        Self {
            text: Some(text.clone()),
            ..Self::rich(text)
        }
    }

    /// A bar saying `message`, a line that mixes fonts (a rule with its
    /// pattern in mono). It's set in body text, `text`, unless its runs say
    /// otherwise.
    pub fn rich(message: impl IntoElement) -> Self {
        Self {
            message: message.into_any_element(),
            text: None,
            split: None,
            undo: true,
            on_undo: None,
            on_dismiss: None,
            two_lanes: false,
        }
    }

    /// Spans the slot's width as two lanes (SLI-145): the check, the message
    /// and "Undo" in a pill at the left end; at the right end a clear slot
    /// [`ACTIONS_LANE`] wide, the dismiss button in a pill at its end. The
    /// message is cut short with an ellipsis rather than let the left lane
    /// into that slot, so "Undo" never takes the place of an action the
    /// bulk-action bar's right lane has just lost.
    pub fn two_lanes(mut self) -> Self {
        self.two_lanes = true;
        self
    }

    /// In two-lane mode, sets the message as `head` then `tail` ("12 set to
    /// " and "Repairs and maintenance"): the head never shrinks, and only the
    /// tail is ellipsized when the lane is short of room. The two parts
    /// should make up the message. Without it, or out of two-lane mode, the
    /// message is one run.
    pub fn message_split(
        mut self,
        head: impl Into<SharedString>,
        tail: impl Into<SharedString>,
    ) -> Self {
        self.split = Some((head.into(), tail.into()));
        self
    }

    /// Runs `handler` on "Undo": revert the change.
    pub fn on_undo(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_undo = Some(Box::new(handler));
        self
    }

    /// Leaves "Undo" out: the bar only says what changed.
    pub fn without_undo(mut self) -> Self {
        self.undo = false;
        self
    }

    /// Runs `handler` on the ✕: close the bar. A change batch stays
    /// undoable from the change history.
    pub fn on_dismiss(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for UndoBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut undo = Button::new("undo-change", UNDO).with_variant(ButtonVariant::Outline);
        if let Some(handler) = self.on_undo {
            undo = undo.on_click(handler);
        }
        let mut dismiss = IconButton::new("undo-dismiss", Glyph::Close, "Dismiss")
            .with_size(IconButtonSize::Small);
        if let Some(handler) = self.on_dismiss {
            dismiss = dismiss.on_click(handler);
        }
        let check = Glyph::Check
            .render_at(size::ICON_MD)
            .flex_none()
            .text_color(color::TEXT);
        if self.two_lanes {
            // The left lane keeps its natural width while it fits, and gives
            // way (the message ellipsized) before it would reach the right
            // lane. The right lane is a clear slot as wide as the bulk-action
            // bar's actions, the ✕ at its end: "Undo" can't land where an
            // action was. The space outside the pills is no element's: a
            // click there reaches the row beneath.
            return div()
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(spacing::S4)
                .child(
                    pill()
                        .flex_shrink(1.)
                        .min_w_0()
                        .gap(spacing::S3)
                        .pl(spacing::S3)
                        .pr(spacing::S2)
                        .child(check)
                        .child(two_lane_message(self.message, self.text, self.split))
                        .when(self.undo, |this| this.child(undo)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .justify_end()
                        .min_w(ACTIONS_LANE)
                        .when(cfg!(test), |this| {
                            this.debug_selector(|| "undo-right-lane".into())
                        })
                        .child(pill().px(spacing::S2).child(dismiss)),
                );
        }
        let message = div()
            .whitespace_nowrap()
            .text_role(typography::BODY)
            .text_color(color::TEXT)
            .child(self.message);
        pill()
            .gap(spacing::S3)
            .pl(spacing::S3)
            .pr(spacing::S2)
            .child(check)
            .child(message)
            .when(self.undo, |this| this.child(undo))
            .child(dismiss)
    }
}

/// The two-lane bar's message. It takes the room the left lane has left,
/// with no minimum. Split ("12 set to " and "Repairs and maintenance"), the
/// head stays whole and only the tail is ellipsized; otherwise it's one
/// ellipsized run. A plain-text message shows in full on hover.
fn two_lane_message(
    message: AnyElement,
    text: Option<SharedString>,
    split: Option<(SharedString, SharedString)>,
) -> impl IntoElement {
    let row = div()
        .id("undo-message")
        .when(cfg!(test), |this| {
            this.debug_selector(|| "undo-message".into())
        })
        .flex_shrink(1.)
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_role(typography::BODY)
        .text_color(color::TEXT)
        .when_some(text, |this, text| this.tooltip(full_text_tip(text)));
    match split {
        Some((prefix, category)) => row
            .flex()
            .child(
                div()
                    .when(cfg!(test), |this| {
                        this.debug_selector(|| "undo-message-prefix".into())
                    })
                    .flex_none()
                    .whitespace_nowrap()
                    .child(prefix),
            )
            .child(
                div()
                    .when(cfg!(test), |this| {
                        this.debug_selector(|| "undo-message-category".into())
                    })
                    .flex_shrink(1.)
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(category),
            ),
        None => row.text_ellipsis().child(message),
    }
}

/// The two-lane message's tooltip: the whole message, in the tooltip look
/// the table's suggested-transfer mark uses.
/// The tooltip builder that shows `text` in full on hover, as the undo
/// bar's message and the 0.2 footer error caption do (SLI-166, SLI-200).
pub(crate) fn full_text_tip(
    text: SharedString,
) -> impl Fn(&mut Window, &mut App) -> gpui_kit::AnyView + 'static {
    move |_, cx| cx.new(|_| MessageTip(text.clone())).into()
}

pub(crate) struct MessageTip(SharedString);

#[cfg(test)]
thread_local! {
    /// The text the last [`MessageTip`] drew, for tests: they can't read
    /// rendered text back.
    pub(crate) static SHOWN_TIP: std::cell::RefCell<Option<SharedString>> =
        const { std::cell::RefCell::new(None) };
}

impl Render for MessageTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        SHOWN_TIP.with(|shown| *shown.borrow_mut() = Some(self.0.clone()));
        div()
            .m(spacing::S2)
            .px(spacing::S2_5)
            .py(spacing::S2)
            .bg(color::HOVER)
            .border_1()
            .border_color(color::TOOLTIP_BORDER)
            .rounded(radius::SURFACE)
            .shadow(vec![shadow::TOOLTIP.box_shadow()])
            .text_role(typography::CAPTION)
            .text_color(color::TEXT_SECONDARY)
            .child(self.0.clone())
    }
}

/// One floating pill: `float`, 1px `border`, `radius-lg`, the Toolbar
/// shadow, 8px block padding. The caller sets its inline padding and gaps.
fn pill() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .py(spacing::S2)
        .rounded(radius::LG)
        .bg(color::FLOAT)
        .border(size::HAIRLINE)
        .border_color(color::BORDER)
        .shadow(vec![shadow::TOOLBAR.box_shadow()])
        // It floats over the rows: a click on it mustn't reach the row
        // beneath too. The wheel still scrolls the table.
        .block_mouse_except_scroll()
}

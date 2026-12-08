//! The bulk-action bar (`docs/DESIGN.md` → "Data table (Transactions)";
//! Paper `112-0`, on the multi-select artboard `21X-0`): the actions for a
//! multi-selection, floating over the table.

use gpui_kit::{
    AnyElement, App, ClickEvent, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, SharedString, Styled as _, Window, div, px,
};

use crate::theme::tokens::{color, radius, shadow, size, spacing, typography, weight};
use crate::ui::button::IconButton;
use crate::ui::icon::Glyph;
use crate::ui::separator;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The width of the Transactions bulk-action bar's right lane in two-lane
/// mode: its pill around Categorise, Mark as transfer, Create rule, a rule
/// and the ✕. The undo bar keeps this much of its slot clear at the right
/// ([`UndoBar::two_lanes`]), so "Undo" ends before those actions begin.
///
/// The lane measures 375px in the test platform's font (1px border and
/// 4px padding each side, three toolbar buttons of 92, 136 and 100px, a
/// 1px rule, a 28px ✕ and 2px gaps); the rest is headroom for other fonts.
/// `transactions::tests` checks the lane fits.
///
/// [`UndoBar::two_lanes`]: crate::ui::undo_bar::UndoBar::two_lanes
pub const ACTIONS_LANE: Pixels = px(392.);

/// The bar: `float`, 1px `border`, radius 10, the toolbar shadow, 36px
/// tall with 4px inline padding and 2px gaps. The selection count, a rule,
/// the actions, a rule, and a ✕ that clears the selection.
///
/// The owner positions it: centred 24px above the bottom of the table,
/// over the rows. Draw it on a layer that doesn't clip its shadow.
///
/// With [`two_lanes`](Self::two_lanes) it spans its slot instead, as two
/// pills: the count in the left lane, the actions and ✕ in the right.
#[derive(IntoElement)]
pub struct BulkActionBar {
    count: SharedString,
    actions: Vec<AnyElement>,
    on_clear: Option<ClickHandler>,
    two_lanes: bool,
}

impl BulkActionBar {
    /// A bar for `count` selected records ("3", formatted for the locale).
    pub fn new(count: impl Into<SharedString>) -> Self {
        Self {
            count: count.into(),
            actions: Vec::new(),
            on_clear: None,
            two_lanes: false,
        }
    }

    /// Spans the slot's width as two lanes (SLI-145): the count in a pill at
    /// the left end, the actions and ✕ in a pill at the right end, nothing
    /// between them. The undo bar's own [`two_lanes`] keeps "Undo" in the
    /// left lane, so it never lands where an action was.
    ///
    /// [`two_lanes`]: crate::ui::undo_bar::UndoBar::two_lanes
    pub fn two_lanes(mut self) -> Self {
        self.two_lanes = true;
        self
    }

    /// Adds an action after the others: a [`ButtonVariant::Toolbar`]
    /// button, or one wrapped by its owner (to open a menu from it).
    ///
    /// [`ButtonVariant::Toolbar`]: crate::ui::button::ButtonVariant::Toolbar
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Runs `handler` when the ✕ is clicked: clear the selection.
    pub fn on_clear(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_clear = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for BulkActionBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let count = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S1_5)
            .px(spacing::S2_5)
            .child(
                div()
                    .text_role(typography::MONO_AMOUNT)
                    .text_color(color::TEXT)
                    .child(self.count),
            )
            .child(
                div()
                    .text_role(typography::BODY)
                    .font_weight(weight::MEDIUM)
                    .text_color(color::TEXT_SECONDARY)
                    .child("selected"),
            );
        let mut clear = IconButton::new("bulk-clear", Glyph::Close, "Clear selection");
        if let Some(handler) = self.on_clear {
            clear = clear.on_click(handler);
        }
        let rule = || separator(spacing::S4, color::BORDER_STRONG);

        if self.two_lanes {
            // The space between the lanes is no element's: a click there
            // reaches the row beneath.
            return div()
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(pill().child(count))
                .child(pill().children(self.actions).child(rule()).child(clear));
        }
        pill()
            .child(count)
            .child(rule())
            .children(self.actions)
            .child(rule())
            .child(clear)
    }
}

/// One floating pill: `float`, 1px `border`, radius 10, the toolbar shadow,
/// 36px tall with 4px inline padding and 2px gaps.
fn pill() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(spacing::S0_5)
        .h(size::CONTROL_XL)
        .px(spacing::S1)
        .rounded(radius::LG)
        .bg(color::FLOAT)
        .border(size::HAIRLINE)
        .border_color(color::BORDER)
        .shadow(vec![shadow::TOOLBAR.box_shadow()])
        // It floats over the rows: a click on it mustn't reach the row
        // beneath too. The wheel still scrolls the table.
        .block_mouse_except_scroll()
}

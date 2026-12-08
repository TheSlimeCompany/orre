//! A status row in the 0.2 sidebar's foot (`docs/DESIGN.md` → "Components"
//! → **Nav**, "AI access off"; SLI-175): a small icon and a line of meta
//! text that says a state and opens where it's changed.
//!
//! A [`Role::Button`] named by its accessible name, which can say more than
//! the text ("AI access is off. Open Settings, MCP"). Muted, never
//! `attention` or `broken`: what it reports is a safe state.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Rgba, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

use crate::theme::tokens::v0_2::{color, radius, shadow, spacing, typography};
use crate::ui::PreviewState;
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The `group` name on a status row, which its icon and label follow on
/// hover.
const GROUP: &str = "orre-status-row";

/// The row's height: 24px (`DESIGN.md` → "Nav", "A 24px row").
pub const HEIGHT: Pixels = spacing::S6;

/// The icon's side: 13px, as `DESIGN.md` → "Nav" draws the foot's icons
/// (no size token has that value).
pub const ICON: Pixels = px(13.);

/// How a status row is coloured at rest or hovered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StatusColors {
    /// `None`: no fill, the `sidebar` shows through.
    pub fill: Option<Rgba>,
    pub label: Rgba,
    pub icon: Rgba,
}

impl StatusColors {
    /// At rest: `ink-2` label and icon, no fill. Hovered: `surface` fill,
    /// `ink`, as a nav item's hover.
    pub(crate) fn of(hovered: bool) -> Self {
        if hovered {
            Self {
                fill: Some(color::SURFACE),
                label: color::INK,
                icon: color::INK,
            }
        } else {
            Self {
                fill: None,
                label: color::INK_2,
                icon: color::INK_2,
            }
        }
    }
}

/// A 24px row, `radius-md`, 8px inline padding and an 8px gap between a
/// 13px icon and the text in `text-meta`. Keyboard focus draws the nav's
/// inset ring (`inset 0 0 0 2px accent-text`).
///
/// ```
/// use orre_app::ui::icon::Glyph;
/// use orre_app::ui::status_row::StatusRow;
///
/// let _off = StatusRow::new("ai-off", Glyph::Refused, "AI access is off")
///     .accessible_name("AI access is off. Open Settings, MCP");
/// ```
#[derive(IntoElement)]
pub struct StatusRow {
    id: ElementId,
    icon: Glyph,
    text: SharedString,
    name: Option<SharedString>,
    focus: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
    preview: Option<PreviewState>,
}

impl StatusRow {
    /// A row that says `text` after `icon`, named by its text.
    pub fn new(id: impl Into<ElementId>, icon: Glyph, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            text: text.into(),
            name: None,
            focus: None,
            on_click: None,
            preview: None,
        }
    }

    /// Names the row for assistive technology by `name` instead of its
    /// text: what it says and where it goes.
    pub fn accessible_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Uses a caller-owned focus handle, so the sidebar can move focus to
    /// it. The ring shows on keyboard focus only.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Runs `handler` when the row is clicked.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Draws `state` without the input that causes it; see [`PreviewState`].
    /// `Pressed` draws as hovered.
    pub fn preview(mut self, state: PreviewState) -> Self {
        self.preview = Some(state);
        self
    }
}

impl RenderOnce for StatusRow {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let previewed_hover = matches!(
            self.preview,
            Some(PreviewState::Hovered | PreviewState::Pressed)
        );
        let focus_visible = self.preview == Some(PreviewState::FocusVisible)
            || self
                .focus
                .as_ref()
                .is_some_and(|focus| focus.is_focused(window) && window.last_input_was_keyboard());
        let look = StatusColors::of(previewed_hover);
        let hover = StatusColors::of(true);
        let name = self.name.unwrap_or_else(|| self.text.clone());

        div()
            .id(self.id)
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .role(Role::Button)
            .aria_label(name)
            .group(GROUP)
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .w_full()
            .h(HEIGHT)
            .px(spacing::S2)
            .rounded(radius::MD)
            .when_some(look.fill, |this, fill| this.bg(fill))
            .hover(|style| style.bg(hover.fill.unwrap_or(color::SURFACE)))
            .when(focus_visible, |this| {
                this.shadow(vec![shadow::FOCUS_INSET.box_shadow()])
            })
            .when_some(self.focus, |this, focus| this.track_focus(&focus))
            .child(
                self.icon
                    .render_at(ICON)
                    .text_color(look.icon)
                    .group_hover(GROUP, |style| style.text_color(hover.icon)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(typography::META)
                    .text_color(look.label)
                    .group_hover(GROUP, |style| style.text_color(hover.label))
                    .child(self.text),
            )
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

#[cfg(test)]
mod tests;

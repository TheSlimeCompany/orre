//! The 0.2 sidebar nav item (`docs/DESIGN.md` → "Components" → **Nav**,
//! "Items"; Paper board "Nav · three items").
//!
//! One place in the sidebar (Home ⌘1, Ledger ⌘2, Accounts ⌘3), or a foot item
//! with the same anatomy ("Import a file" ⌘I, "Settings" ⌘,). Drawn with
//! [`tokens::v0_2`](crate::theme::tokens::v0_2) only. The shell's sidebar
//! draws them (`crate::shell::sidebar`).
//!
//! Accessibility: a place is a [`Role::Link`] (it goes somewhere, like a
//! link in a site's navigation) and reports itself selected while current;
//! a foot item that acts rather than goes ([`NavItem::action`]: "Import a
//! file" opens a dialog, Settings toggles) is a [`Role::Button`]. Either is
//! named by its label. A tab role would promise a tab list with roving
//! focus, which the sidebar isn't.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Rgba, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div,
};

use crate::theme::tokens::typography::TextRole;
use crate::theme::tokens::v0_2::{color, radius, shadow, size, spacing, typography, weight};
use crate::ui::PreviewState;
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The `group` name on a nav item, which its icon and label follow on hover.
const GROUP: &str = "orre-nav-item";

/// The trailing count's colour ([`NavItem::count`]): plain `ink-2` text,
/// with no fill, border or shape around it.
pub(crate) const NAV_COUNT_COLOR: Rgba = color::INK_2;

/// How a nav item is coloured in one state (`DESIGN.md` → "Nav", the state
/// table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NavColors {
    /// `None`: no fill, the `sidebar` shows through.
    pub fill: Option<Rgba>,
    pub label: Rgba,
    pub icon: Rgba,
    /// The label's weight: 500 when current, else 400.
    pub weight: gpui_kit::FontWeight,
}

impl NavColors {
    /// Default (`ink-2` label, `muted` icon, no fill), hovered (`surface`,
    /// `ink`) or current (`surface-hover`, `ink` 500). Current wins over
    /// hover: the current item doesn't change under the pointer.
    pub(crate) fn of(current: bool, hovered: bool) -> Self {
        if current {
            Self {
                fill: Some(color::SURFACE_HOVER),
                label: color::INK,
                icon: color::INK,
                weight: weight::MEDIUM,
            }
        } else if hovered {
            Self {
                fill: Some(color::SURFACE),
                label: color::INK,
                icon: color::INK,
                weight: weight::REGULAR,
            }
        } else {
            Self {
                fill: None,
                label: color::INK_2,
                icon: color::MUTED,
                weight: weight::REGULAR,
            }
        }
    }
}

/// A sidebar nav item: `spacing-row` (32) tall, `radius-md`, 8px inline
/// padding and a 10px gap between a 16px icon, the label in `text-body`,
/// and the shortcut as plain `faint` meta text in a 24px right-aligned lane.
/// A [count](NavItem::count), when there is one, ends the row after the lane.
///
/// | State | Fill | Label | Icon |
/// |---|---|---|---|
/// | Default | none | `ink-2`, 400 | `muted` |
/// | Hover | `surface` | `ink` | `ink` |
/// | Current | `surface-hover` + top highlight | `ink`, 500 | `ink` |
/// | Keyboard focus | `inset 0 0 0 2px accent-text` | as its state | |
/// | Current + focus | `surface-hover`; the ring replaces the highlight | `ink`, 500 | `ink` |
///
/// Stateless; the caller owns what a click does. The 2px between stacked
/// items is the container's gap (`spacing-0_5`), not the item's. Keyboard
/// movement (↑ ↓ ↵) belongs to the sidebar that owns the items.
///
/// ```
/// use orre_app::ui::icon::Glyph;
/// use orre_app::ui::nav_item::NavItem;
///
/// let _home = NavItem::new("home", Glyph::Inbox, "Home")
///     .shortcut("⌘1")
///     .current(true);
/// ```
#[derive(IntoElement)]
pub struct NavItem {
    id: ElementId,
    icon: Glyph,
    label: SharedString,
    shortcut: Option<SharedString>,
    count: Option<(ElementId, usize)>,
    current: bool,
    action: bool,
    focus: Option<FocusHandle>,
    on_click: Option<ClickHandler>,
    preview: Option<PreviewState>,
}

impl NavItem {
    /// A nav item that isn't current and has no shortcut. `icon` is drawn at
    /// 16px.
    pub fn new(id: impl Into<ElementId>, icon: Glyph, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            shortcut: None,
            count: None,
            current: false,
            action: false,
            focus: None,
            on_click: None,
            preview: None,
        }
    }

    /// Shows `keys` in the trailing lane, as the platform writes them ("⌘1";
    /// "Ctrl+1" on Windows and Linux). The binding lives in the keymap.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// Ends the row with `count` as a plain number in `ink-2` meta text, no
    /// badge: the element `id`, named by the number. Nothing is drawn at
    /// zero. Clicking it is clicking the row.
    pub fn count(mut self, id: impl Into<ElementId>, count: usize) -> Self {
        self.count = (count > 0).then(|| (id.into(), count));
        self
    }

    /// Marks the item as the place the user is in.
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    /// Marks the item as one that acts rather than goes somewhere: a
    /// button to assistive technology, not a link.
    pub fn action(mut self) -> Self {
        self.action = true;
        self
    }

    /// Uses a caller-owned focus handle, so the sidebar can move focus
    /// between items. The ring shows on keyboard focus only.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Runs `handler` when the item is clicked.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Draws `state` without the input that causes it; see [`PreviewState`].
    /// `Pressed` draws as hovered: the nav has no pressed state.
    pub fn preview(mut self, state: PreviewState) -> Self {
        self.preview = Some(state);
        self
    }
}

impl RenderOnce for NavItem {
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
        let look = NavColors::of(self.current, previewed_hover);
        let hover = NavColors::of(self.current, true);
        // The ring replaces the highlight.
        let edge = if focus_visible {
            Some(shadow::FOCUS_INSET)
        } else if self.current {
            Some(shadow::HIGHLIGHT)
        } else {
            None
        };
        let label_role = TextRole {
            weight: look.weight,
            ..typography::BODY
        };

        let role = if self.action {
            Role::Button
        } else {
            Role::Link
        };

        div()
            .id(self.id)
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .role(role)
            .aria_label(self.label.clone())
            .aria_selected(self.current)
            .group(GROUP)
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2_5)
            .w_full()
            .h(size::ROW)
            .px(spacing::S2)
            .rounded(radius::MD)
            .when_some(look.fill, |this, fill| this.bg(fill))
            .when(!self.current, |this| {
                this.hover(|style| style.bg(color::SURFACE))
            })
            .when_some(edge, |this, edge| this.shadow(vec![edge.box_shadow()]))
            .when_some(self.focus, |this, focus| this.track_focus(&focus))
            .child(
                self.icon
                    .render_at(size::ICON)
                    .text_color(look.icon)
                    .group_hover(GROUP, |style| style.text_color(hover.icon)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(label_role)
                    .text_color(look.label)
                    .group_hover(GROUP, |style| style.text_color(hover.label))
                    .child(self.label),
            )
            .when_some(self.shortcut, |this, keys| {
                this.child(
                    div()
                        .flex()
                        .flex_none()
                        .justify_end()
                        .w(spacing::S6)
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .text_color(color::FAINT)
                        .child(keys),
                )
            })
            .when_some(self.count, |this, (id, count)| {
                let count = SharedString::from(count.to_string());
                this.child(
                    div()
                        .id(id)
                        // Lets UI tests find it; a no-op outside them.
                        .test_support()
                        .aria_label(count.clone())
                        .flex_none()
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .text_color(NAV_COUNT_COLOR)
                        .child(count),
                )
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::contrast;

    #[test]
    fn states_follow_the_nav_table() {
        let default = NavColors::of(false, false);
        assert_eq!(default.fill, None);
        assert_eq!((default.label, default.icon), (color::INK_2, color::MUTED));
        assert_eq!(default.weight, weight::REGULAR);

        let hover = NavColors::of(false, true);
        assert_eq!(hover.fill, Some(color::SURFACE));
        assert_eq!((hover.label, hover.icon), (color::INK, color::INK));
        assert_eq!(hover.weight, weight::REGULAR);

        let current = NavColors::of(true, false);
        assert_eq!(current.fill, Some(color::SURFACE_HOVER));
        assert_eq!((current.label, current.icon), (color::INK, color::INK));
        assert_eq!(current.weight, weight::MEDIUM);
        assert_eq!(NavColors::of(true, true), current, "current ignores hover");
    }

    #[test]
    fn geometry_uses_the_0_2_tokens() {
        assert_eq!(size::ROW, gpui_kit::px(32.));
        assert_eq!(size::ICON, gpui_kit::px(16.));
        assert_eq!(spacing::S2_5, gpui_kit::px(10.));
        assert_eq!(spacing::S6, gpui_kit::px(24.));
        assert_eq!(radius::MD, gpui_kit::px(6.));
    }

    #[test]
    fn every_state_reads_on_its_fill() {
        // Each state's fill, or the `sidebar` under an unfilled item.
        for (current, hovered) in [(false, false), (false, true), (true, false)] {
            let look = NavColors::of(current, hovered);
            let fill = look.fill.unwrap_or(color::SIDEBAR);
            let label = contrast(look.label, fill);
            assert!(label >= 4.5, "label {current}/{hovered}: {label:.2}:1");
            let icon = contrast(look.icon, fill);
            assert!(icon >= 3., "icon {current}/{hovered}: {icon:.2}:1");
            // The shortcut is text the user reads.
            let keys = contrast(color::FAINT, fill);
            assert!(keys >= 4.5, "shortcut {current}/{hovered}: {keys:.2}:1");
            // The focus ring is a non-text indicator against the fill.
            let ring = contrast(color::ACCENT_TEXT, fill);
            assert!(ring >= 3., "focus ring {current}/{hovered}: {ring:.2}:1");
        }
    }
}

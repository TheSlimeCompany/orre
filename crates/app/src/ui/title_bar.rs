//! The title bar (`docs/DESIGN.md` → "Components" → **Title bar**, Paper
//! `OU-0`; on the Rules artboard `B8Y-0`, with the Settings button on
//! Settings · AI clients `B08-0`): Orre's mark and wordmark, the view
//! tabs, the command bar, the Settings button and the window controls.
//! The command bar is optional and Shell leaves it out until the command
//! palette exists (v0.2): a bar and ⌘K hint that do nothing read as broken.
//!
//! Custom rather than the stock `TitleBar`, which is a fixed 34px (Orre's
//! is 40) and draws its own window controls. The window behaviour is the
//! stock title bar's: the bar is the window's drag area, a press-and-move
//! starts a window move, a double click maximises, and on Linux a right
//! click opens the window menu. The window must be opened with
//! [`window_options`], which hands the title bar to the app.
//!
//! The window controls are drawn on Linux only, where the window is
//! client-decorated. macOS draws its own traffic lights into the bar
//! (not yet laid out: the mark and wordmark would need to move clear of them).

use gpui_kit::base::{InteractiveElementExt as _, Tab, Tabs};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, TitlebarOptions, Window, WindowControlArea, WindowDecorations, WindowOptions, div,
};

use crate::theme::tokens::typography::TextRole;
use crate::theme::tokens::{color, radius, size, spacing, typography, weight};
use crate::ui::badge::{Badge, BadgeKind};
use crate::ui::button::IconButton;
use crate::ui::icon::Glyph;
use crate::ui::kbd::Kbd;
use crate::ui::separator;
use crate::ui::text::TextRoleExt as _;
use crate::ui::tracked::Tracked;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The brand group at the left of the title bar: the mark and the wordmark.
struct Brand {
    /// The mark's colour: `iris` (SLI-108). In the title bar only; the app
    /// icon and `assets/brand/` keep the logo's orange (SLI-89).
    mark: Rgba,
    /// The wordmark's text, in capitals (SLI-108).
    wordmark: &'static str,
}

/// What the title bar draws in its brand group.
const BRAND: Brand = Brand {
    mark: color::IRIS,
    wordmark: "ORRE",
};

/// The wordmark: title type in `text`, after the mark (`DESIGN.md` → "Logo").
const WORDMARK: TextRole = typography::TITLE;

/// A view tab's label: body type at medium weight.
const TAB_LABEL: TextRole = TextRole {
    weight: weight::MEDIUM,
    ..typography::BODY
};

/// Window options for a window whose title bar is a [`TitleBar`]: the app
/// draws the title bar, moves the window itself, and on Linux draws the
/// window's decorations.
pub fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Orre".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        app_owns_titlebar_drag: true,
        window_decorations: Some(WindowDecorations::Client),
        ..WindowOptions::default()
    }
}

/// One of Orre's views, as a tab in the title bar.
///
/// Built on the unstyled `gpui-base` [`Tab`]: it owns the click, the
/// accessible tab role with its selected state and position, and stops the
/// press from reaching the title bar, so pressing a tab never starts a
/// window move. Tabs aren't Tab stops; the views have shortcuts instead
/// (`crate::shell`). Rendered by the [`TitleBar`] it's added to, which
/// numbers the tabs.
pub struct ViewTab {
    id: ElementId,
    label: SharedString,
    active: bool,
    badge: Option<SharedString>,
    /// Whether the badge is [`BadgeKind::Unseen`]: its count went up while
    /// the view wasn't on show (LU.5).
    badge_unseen: bool,
    on_click: Option<ClickHandler>,
}

impl ViewTab {
    /// An inactive tab with no badge.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            active: false,
            badge: None,
            badge_unseen: false,
            on_click: None,
        }
    }

    /// Marks the current view: `hover` fill and a `text` label.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Shows an agent badge after the label: the Inbox's pending
    /// suggestions.
    pub fn badge(mut self, count: impl Into<SharedString>) -> Self {
        self.badge = Some(count.into());
        self
    }

    /// Draws the badge unseen: `moldavite` fill, `on-moldavite` text
    /// (`DESIGN.md` → **Badge**, LU.5).
    pub fn badge_unseen(mut self, unseen: bool) -> Self {
        self.badge_unseen = unseen;
        self
    }

    /// Runs `handler` when the tab is clicked.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The tab as drawn, `position` of `count` in its list (one-based).
    fn into_tab(self, position: usize, count: usize) -> Tab {
        Tab::new(self.id)
            .selected(self.active)
            .set_position(position, count)
            .accessibility_label(self.label.clone())
            .flex_none()
            .gap(spacing::S1_5)
            .h(size::CONTROL)
            .px(spacing::S2_5)
            .rounded(radius::MD)
            .when(self.active, |this| this.bg(color::HOVER))
            .when(!self.active, |this| {
                this.hover(|style| style.bg(color::HOVER))
            })
            .child(
                div()
                    .whitespace_nowrap()
                    .text_role(TAB_LABEL)
                    .text_color(if self.active {
                        color::TEXT
                    } else {
                        color::TEXT_MUTED
                    })
                    .child(self.label),
            )
            .when_some(self.badge, |this, count| {
                let kind = if self.badge_unseen {
                    BadgeKind::Unseen
                } else {
                    BadgeKind::Agent
                };
                this.child(Badge::new(count).with_kind(kind))
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

/// The command bar: a 340px field that opens search and commands (⌘K).
#[derive(IntoElement)]
pub struct CommandBar {
    placeholder: SharedString,
    on_click: Option<ClickHandler>,
}

impl CommandBar {
    pub fn new(placeholder: impl Into<SharedString>) -> Self {
        Self {
            placeholder: placeholder.into(),
            on_click: None,
        }
    }

    /// Runs `handler` when the bar is clicked: open the command palette.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for CommandBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .id("command-bar")
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .w(size::COMMAND_BAR)
            .h(size::CONTROL)
            .pl(spacing::S2_5)
            .pr(spacing::S1_5)
            .rounded(radius::BUTTON)
            .bg(color::FIELD)
            .border(size::HAIRLINE)
            .border_color(color::HAIRLINE)
            .child(Glyph::Search.render().text_color(color::TEXT_MUTED))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(typography::BODY)
                    .text_color(color::TEXT_MUTED)
                    .child(self.placeholder),
            )
            .child(Kbd::new("⌘K"))
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

/// Whether a press on the bar may still become a window move.
struct DragState {
    pressed: bool,
}

/// The title bar: 40px, `chrome`, bottom `hairline`.
///
/// Takes the brand-and-tabs group (mark, wordmark, view tabs), an optional
/// command bar, the Settings button and the window controls. The tabs group
/// and the controls share the width either side of the command bar, which is
/// centred when the tabs leave room. Without a command bar the two groups
/// meet in the middle.
#[derive(Default, IntoElement)]
pub struct TitleBar {
    tabs: Vec<ViewTab>,
    command_bar: Option<CommandBar>,
    settings: Option<IconButton>,
}

impl TitleBar {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            command_bar: None,
            settings: None,
        }
    }

    /// Puts `bar` between the tabs and the controls. Only for when it has a
    /// palette to open: Shell leaves it out for v0.1 (SLI-53).
    pub fn command_bar(mut self, bar: CommandBar) -> Self {
        self.command_bar = Some(bar);
        self
    }

    /// Puts `button` at the right, before the window controls and a 1×14
    /// `hairline` (`DESIGN.md` → "Settings"): the Settings button, active
    /// while Settings is open.
    pub fn settings(mut self, button: IconButton) -> Self {
        self.settings = Some(button);
        self
    }

    /// Adds a view tab after the others; tabs are separated by a 1×14
    /// `hairline`.
    pub fn tab(mut self, tab: ViewTab) -> Self {
        self.tabs.push(tab);
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drag = window.use_keyed_state("orre-title-bar-drag", cx, |_, _| DragState {
            pressed: false,
        });
        let linux = cfg!(target_os = "linux");

        let mut views = div()
            .flex()
            .flex_1()
            .items_center()
            .gap(spacing::S1)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(spacing::S1_5)
                    .child(Glyph::Mark.render().text_color(BRAND.mark))
                    .child(
                        div()
                            .text_color(color::TEXT)
                            .child(Tracked::new(WORDMARK, BRAND.wordmark)),
                    ),
            )
            .child(div().flex_none().w(spacing::S3));
        let count = self.tabs.len();
        let mut tabs = Tabs::new("view-tabs")
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S1);
        for (index, tab) in self.tabs.into_iter().enumerate() {
            if index > 0 {
                tabs = tabs.child(separator(spacing::S3_5, color::HAIRLINE));
            }
            tabs = tabs.child(tab.into_tab(index + 1, count));
        }
        views = views.child(tabs);

        // Paper spaces the rule by a 4px spacer on each side, inside the
        // controls' own 2px gap.
        let spacer = || div().flex_none().w(spacing::S1);
        let controls = div()
            .flex()
            .flex_1()
            .items_center()
            .justify_end()
            .gap(spacing::S0_5)
            .when_some(self.settings, |this, settings| {
                this.child(settings).when(linux, |this| {
                    this.child(spacer())
                        .child(separator(spacing::S3_5, color::HAIRLINE))
                        .child(spacer())
                })
            })
            .when(linux, |this| {
                this.child(
                    IconButton::new("window-minimize", Glyph::Minimize, "Minimise")
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    IconButton::new("window-maximize", Glyph::Maximize, "Maximise")
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    IconButton::new("window-close", Glyph::Close, "Close")
                        .on_click(|_, window, _| window.remove_window()),
                )
            });

        div()
            .id("title-bar")
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S1)
            .w_full()
            .h(size::TITLE_BAR)
            .pl(spacing::S3)
            .pr(spacing::S2)
            .bg(color::CHROME)
            .border_b(size::HAIRLINE)
            .border_color(color::HAIRLINE)
            .window_control_area(WindowControlArea::Drag)
            .on_double_click(|_, window, _| window.zoom_window())
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(&drag, |state, _, _, _| state.pressed = true),
            )
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(&drag, |state, _, _, _| state.pressed = false),
            )
            .on_mouse_down_out(window.listener_for(&drag, |state, _, _, _| state.pressed = false))
            .on_mouse_move(window.listener_for(&drag, |state, _, window, _| {
                if state.pressed {
                    state.pressed = false;
                    window.start_window_move();
                }
            }))
            .when(linux, |this| {
                this.on_mouse_down(MouseButton::Right, |event, window, _| {
                    window.show_window_menu(event.position)
                })
            })
            .child(views)
            .children(self.command_bar)
            .child(controls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brand_group_is_the_iris_mark_and_the_capitalised_wordmark() {
        // SLI-108: the title bar's mark moves from the logo's orange to
        // `iris`, and the wordmark reads "ORRE" in title type.
        assert_eq!(BRAND.mark, color::IRIS);
        assert_ne!(BRAND.mark, gpui_kit::rgb(0xFF6B1A), "not the logo's orange");
        assert_eq!(BRAND.wordmark, "ORRE");
        assert_eq!(WORDMARK, typography::TITLE);
    }
}

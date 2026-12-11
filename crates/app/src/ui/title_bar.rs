//! The title bar (`docs/DESIGN.md` → "Components" → **Title bar**, Paper
//! `OU-0`): the window's drag area, the command bar and the window
//! controls, over the view. Orre's mark and wordmark, the places and
//! Settings are in the sidebar (`crate::shell::sidebar`).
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
//! client-decorated. macOS draws its own traffic lights at the window's
//! top left, over the sidebar, which keeps a strip clear for them at its
//! top on macOS (`MACOS_TRAFFIC_LIGHT_INSET` in `crate::shell::sidebar`;
//! SLI-181).

use gpui_kit::base::InteractiveElementExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, TitlebarOptions,
    Window, WindowControlArea, WindowDecorations, WindowOptions, div,
};

use crate::theme::tokens::{color, radius, size, spacing, typography};
use crate::ui::button::IconButton;
use crate::ui::icon::Glyph;
use crate::ui::kbd::Kbd;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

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
/// Takes an optional command bar, centred, and the window controls at the
/// right; the rest is the window's drag area.
#[derive(Default, IntoElement)]
pub struct TitleBar {
    command_bar: Option<CommandBar>,
}

impl TitleBar {
    pub fn new() -> Self {
        Self { command_bar: None }
    }

    /// Puts `bar` before the controls. Only for when it has a palette to
    /// open: Shell leaves it out for v0.1 (SLI-53).
    pub fn command_bar(mut self, bar: CommandBar) -> Self {
        self.command_bar = Some(bar);
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drag = window.use_keyed_state("orre-title-bar-drag", cx, |_, _| DragState {
            pressed: false,
        });
        let linux = cfg!(target_os = "linux");

        let controls = div()
            .flex()
            .flex_1()
            .items_center()
            .justify_end()
            .gap(spacing::S0_5)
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
            .child(div().flex_1())
            .children(self.command_bar)
            .child(controls)
    }
}

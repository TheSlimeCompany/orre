//! Dialogs (`docs/DESIGN.md` → "Transactions additions" → **Dialogs**; Paper
//! `51L-0`, and D6.1 New account `8IR-0`): a focused decision or short form.
//!
//! `--container-dialog` (440px) wide, `float` fill, 1px `border`,
//! `radius-lg`, the Dock shadow; 16px padding and 16px between the title
//! (title type), the body and the footer, whose actions sit right-aligned
//! with 8px between them. The backdrop is `chrome` at `opacity-muted`, still
//! provisional ("Implementing in GPUI").
//!
//! The wide dialog (`--container-dialog-wide`, 760px: Import, Paper
//! `6DY-0`) pairs a form with a preview: its title has a caption under it
//! (4px apart), the title row's parts sit 12px apart and align at the top,
//! and the footer sits above a `hairline` with 16px between them.
//!
//! Behaviour is the unstyled `gpui-base` dialog host: it traps focus inside,
//! and Escape asks to cancel. The owner keeps whether the dialog is open
//! (it renders it only then), so cancelling just calls back; the owner
//! closes it and puts focus back where it was.
//!
//! Options for the 0.2 dialogs (SLI-162; `docs/DESIGN.md` → "Dialog"), each
//! off unless asked for, so a dialog that doesn't ask draws as before: a
//! width other than the two above ([`Dialog::width`]), a fixed height whose
//! body parts can fill it ([`Dialog::height`]), the header's close control
//! ([`Dialog::close`]; DESIGN's dialogs have one, a confirm over another
//! dialog doesn't), and a layer above another open dialog
//! ([`Dialog::layer`]: a second scrim, its own focus trap, drawn on top).

use std::rc::Rc;

use gpui_kit::base::{ElementExt as _, TestSupportExt as _};
use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, RenderOnce, Rgba, SharedString, Styled as _, Window, div,
};

use crate::theme::tokens::{color, opacity, radius, shadow, size, spacing, typography};
use crate::ui::button::IconButton;
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;
use crate::ui::tracked::Tracked;

type Cancel = Rc<dyn Fn(&mut Window, &mut App)>;

type OnBounds = Box<dyn FnOnce(Bounds<Pixels>, &mut Window, &mut App)>;

/// The close control's element id.
pub const CLOSE_ID: &str = "dialog-close";

/// The dialog's surface: its panel, inside the scrim.
pub const SURFACE_ID: &str = "dialog-surface";

/// The header's close control: what it does, and whether it's off.
struct Close {
    on_click: Cancel,
    disabled: bool,
}

/// The backdrop behind a dialog: `chrome` at `opacity-muted`.
fn backdrop_color() -> Rgba {
    Rgba {
        a: opacity::MUTED,
        ..color::CHROME
    }
}

/// A modal dialog with a title, a body and footer actions.
#[derive(IntoElement)]
pub struct Dialog {
    title: AnyElement,
    /// Under the title, in caption type (the wide dialog's "CSV · UTF-8 ·
    /// 312 rows").
    subtitle: Option<AnyElement>,
    wide: bool,
    /// Shown after the title, on its row (the export dialog's CSV / JSON).
    title_trailing: Option<AnyElement>,
    focus: FocusHandle,
    body: Vec<AnyElement>,
    footer: Vec<AnyElement>,
    /// Before the actions, taking the footer's free width (Paper `HDF-0`).
    footer_lead: Option<AnyElement>,
    on_cancel: Option<Cancel>,
    /// Replaces the width `wide` picks.
    width: Option<Pixels>,
    /// A fixed height; the body's parts can fill what's left.
    height: Option<Pixels>,
    close: Option<Close>,
    /// 0 for a dialog over the window, 1 for one over another dialog.
    layer: usize,
    on_bounds: Option<OnBounds>,
}

impl Dialog {
    /// A dialog titled `title`. `focus` is the dialog's own handle: focus
    /// stays inside while it's open.
    pub fn new(title: impl Into<SharedString>, focus: &FocusHandle) -> Self {
        Self::with_title(
            div()
                .flex()
                .text_color(color::TEXT)
                .child(Tracked::new(typography::TITLE, title.into())),
            focus,
        )
    }

    /// A dialog with `title` drawn by the caller in title type, for a title
    /// with a part in mono ("Enable `my-agent`?", Paper `GYP-0`).
    pub fn with_title(title: impl IntoElement, focus: &FocusHandle) -> Self {
        Self {
            title: title.into_any_element(),
            subtitle: None,
            wide: false,
            title_trailing: None,
            focus: focus.clone(),
            body: Vec::new(),
            footer: Vec::new(),
            footer_lead: None,
            on_cancel: None,
            width: None,
            height: None,
            close: None,
            layer: 0,
            on_bounds: None,
        }
    }

    /// Draws the dialog `width` wide, in place of the 440 or 760 that
    /// [`Self::wide`] picks between.
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// Draws the dialog `height` tall, whatever its body holds: a body part
    /// that is `flex_1` takes the height left, and scrolls inside it.
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = Some(height);
        self
    }

    /// Adds the header's close control (28, `Close`, accessible name
    /// "Close"), which runs `handler`. Without it the dialog has none.
    pub fn close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Close {
            on_click: Rc::new(handler),
            disabled: false,
        });
        self
    }

    /// Turns the close control off (while a restore runs). No effect
    /// without [`Self::close`].
    pub fn close_disabled(mut self, disabled: bool) -> Self {
        if let Some(close) = self.close.as_mut() {
            close.disabled = disabled;
        }
        self
    }

    /// Draws the dialog over another open one: 1 for a confirm over
    /// Settings. It gets its own scrim and focus trap, and paints on top.
    pub fn layer(mut self, layer: usize) -> Self {
        self.layer = layer;
        self
    }

    /// The wide dialog (Import): 760px, its footer above a hairline.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Puts `element` (a caption) under the title.
    pub fn subtitle(mut self, element: impl IntoElement) -> Self {
        self.subtitle = Some(element.into_any_element());
        self
    }

    /// Puts `element` at the end of the title's row, the title taking the
    /// rest (Paper `HAH-0`).
    pub fn title_trailing(mut self, element: impl IntoElement) -> Self {
        self.title_trailing = Some(element.into_any_element());
        self
    }

    /// Adds `element` to the body, below the title: field rows, a caption.
    pub fn body(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    /// Puts `element` (a caption) at the start of the footer, before the
    /// actions (the export dialog's "Saved where you choose.").
    pub fn footer_lead(mut self, element: impl IntoElement) -> Self {
        self.footer_lead = Some(element.into_any_element());
        self
    }

    /// Adds an action to the footer, after those already there.
    pub fn action(mut self, button: impl IntoElement) -> Self {
        self.footer.push(button.into_any_element());
        self
    }

    /// Calls `handler` with the surface's bounds (inside its border) each
    /// time it's laid out, before it's painted: for a menu inside the
    /// dialog that opens upward when it would run past the dialog's foot.
    pub fn on_bounds(
        mut self,
        handler: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_bounds = Some(Box::new(handler));
        self
    }

    /// Runs `handler` when the user cancels with Escape.
    pub fn on_cancel(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Dialog {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_cancel = self.on_cancel;
        let wide = self.wide;
        let width = self.width.unwrap_or(if wide {
            size::DIALOG_WIDE
        } else {
            size::DIALOG
        });
        let close = self.close.map(|close| {
            let handler = close.on_click;
            IconButton::new(CLOSE_ID, Glyph::Close, "Close")
                .disabled(close.disabled)
                .on_click(move |_, window, cx| handler(window, cx))
        });
        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(spacing::S1)
            .child(self.title)
            .when_some(self.subtitle, |this, subtitle| {
                this.child(
                    div()
                        .text_role(typography::CAPTION)
                        .text_color(color::TEXT_MUTED)
                        .child(subtitle),
                )
            });
        let surface = div()
            .flex()
            .flex_col()
            .gap(spacing::S4)
            .w(width)
            .when_some(self.height, |this, height| this.h(height))
            .p(spacing::S4)
            .bg(color::FLOAT)
            .border(size::HAIRLINE)
            .border_color(color::BORDER)
            .rounded(radius::LG)
            .shadow(vec![shadow::DOCK.box_shadow()])
            .text_role(typography::BODY)
            .text_color(color::TEXT)
            .child(
                div()
                    .flex()
                    .map(|this| {
                        if wide {
                            this.items_start().gap(spacing::S3)
                        } else {
                            this.items_center().gap(spacing::S2)
                        }
                    })
                    .child(title)
                    .children(self.title_trailing)
                    .children(close),
            )
            .children(self.body)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(spacing::S2)
                    .when(wide, |this| {
                        this.pt(spacing::S4)
                            .border_t(size::HAIRLINE)
                            .border_color(color::HAIRLINE)
                    })
                    .when_some(self.footer_lead, |this, lead| {
                        this.child(div().flex_1().min_w_0().child(lead))
                    })
                    .children(self.footer),
            )
            .when_some(self.on_bounds, |this, handler| this.on_prepaint(handler))
            .id(SURFACE_ID)
            .test_support();
        gpui_kit::base::Dialog::new(cx)
            .layer(self.layer, true)
            .focus_handle(self.focus)
            .close_on_escape(true)
            // A short form: a stray click outside shouldn't lose it.
            .close_on_backdrop_press(false)
            .backdrop(div().size_full().bg(backdrop_color()))
            .on_cancel(move |_, window, cx| {
                if let Some(handler) = &on_cancel {
                    handler(window, cx);
                }
                true
            })
            // Enter on a focused button: see `button::init`.
            .on_ok(|_, _, _| false)
            .popup(surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backdrop_is_chrome_at_muted_opacity() {
        let backdrop = backdrop_color();
        assert_eq!(
            (backdrop.r, backdrop.g, backdrop.b),
            (color::CHROME.r, color::CHROME.g, color::CHROME.b)
        );
        assert_eq!(backdrop.a, opacity::MUTED);
    }

    /// A dialog with or without the close control, counting its closes.
    struct Probe {
        focus: gpui_kit::FocusHandle,
        close: Option<bool>,
        closed: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl gpui_kit::Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            let dialog = Dialog::new("Probe", &self.focus);
            match self.close {
                None => dialog,
                Some(disabled) => {
                    let closed = self.closed.clone();
                    dialog
                        .close(move |_, _| closed.set(closed.get() + 1))
                        .close_disabled(disabled)
                }
            }
        }
    }

    fn open(
        close: Option<bool>,
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        std::rc::Rc<std::cell::Cell<usize>>,
        &mut gpui_kit::VisualTestContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::component::install(cx);
        });
        let closed = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = closed.clone();
        let (_, cx) = cx.add_window_view(move |_, cx| Probe {
            focus: cx.focus_handle(),
            close,
            closed: counter,
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (closed, cx)
    }

    fn has_close(cx: &mut gpui_kit::VisualTestContext) -> bool {
        use gpui_kit::test::TestQueryExt as _;
        let wanted = gpui_kit::ElementId::from(gpui_kit::SharedString::from(CLOSE_ID));
        cx.update(|window, _| {
            window
                .elements()
                .into_iter()
                .any(|element| element.visible() && element.path().last() == Some(&wanted))
        })
    }

    #[gpui_kit::test]
    fn a_dialog_has_no_close_control_unless_asked(cx: &mut gpui_kit::TestAppContext) {
        let (_, cx) = open(None, cx);
        assert!(!has_close(cx), "today's dialogs are unchanged");
    }

    #[gpui_kit::test]
    fn the_close_control_closes(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let (closed, cx) = open(Some(false), cx);
        assert!(has_close(cx));
        cx.update(|window, cx| window.click(CLOSE_ID, cx));
        assert_eq!(closed.get(), 1);
    }

    /// A dialog with two buttons in its footer, counting each one's presses.
    struct Footer {
        focus: gpui_kit::FocusHandle,
        buttons: [(gpui_kit::FocusHandle, std::rc::Rc<std::cell::Cell<usize>>); 2],
    }

    impl gpui_kit::Render for Footer {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            self.buttons.iter().zip(["footer-one", "footer-two"]).fold(
                Dialog::new("Footer", &self.focus),
                |dialog, ((focus, pressed), id)| {
                    let pressed = pressed.clone();
                    dialog.action(
                        crate::ui::button::Button::new(id, "Press")
                            .track_focus(focus)
                            .on_click(move |_, _, _| pressed.set(pressed.get() + 1)),
                    )
                },
            )
        }
    }

    /// Enter on the focused button in a dialog presses it, once, as Space
    /// does; the stock host's Enter binding doesn't take the key first
    /// (`button::init`).
    #[gpui_kit::test]
    fn enter_presses_the_focused_button_once(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::component::install(cx);
            crate::ui::button::init(cx);
        });
        let pressed = [
            std::rc::Rc::new(std::cell::Cell::new(0)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
        ];
        let counters = pressed.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| Footer {
            focus: cx.focus_handle(),
            buttons: counters.map(|counter| (cx.focus_handle(), counter)),
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let second = view.read(cx).buttons[1].0.clone();
            second.focus(window, cx);
        });
        let counts = || pressed.each_ref().map(|pressed| pressed.get());

        cx.update(|window, cx| window.press("enter", cx));
        assert_eq!(counts(), [0, 1], "Enter presses the focused button, once");
        cx.update(|window, cx| window.press("space", cx));
        assert_eq!(counts(), [0, 2], "Space too");
    }

    #[gpui_kit::test]
    fn a_disabled_close_control_does_nothing(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::test::TestWindowExt as _;
        let (closed, cx) = open(Some(true), cx);
        assert!(has_close(cx));
        cx.update(|window, cx| window.click(CLOSE_ID, cx));
        assert_eq!(closed.get(), 0);
    }
}

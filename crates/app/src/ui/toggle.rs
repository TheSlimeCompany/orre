//! The toggle (`docs/DESIGN.md` → "Components" → **Toggle**; Paper `MA-0`,
//! `MG-0`): a 28×16 track, radius 8, 2px padding, with a 12px knob.
//!
//! Off: track `control-active`, knob `text-muted`, at the start. On: track
//! `text`, knob `chrome`, at the end. Neutral, never an accent. Custom, on
//! the unstyled `gpui-base` switch, which owns the switch role, the checked
//! state for assistive tech, Tab focus and Space/Enter activation
//! (`DESIGN.md` → "Implementing in GPUI": the stock switch has one knob
//! colour for both states).
//!
//! Not built: the `motion-base` slide (the knob moves at once).
//!
//! [`Toggle::accent`] opts one toggle into 0.2's switch (`docs/DESIGN.md` →
//! "Switch", SLI-157): a 32×18 track with a 14px knob and 2px inset. On:
//! an `accent` track, `on-accent` knob at the end; hover `accent-hover`.
//! Off: a `well` track with a `hairline-strong` ring, `muted` knob at the
//! start; hover `track`. Only Settings · MCP uses it.
//!
//! A keyboard click switches it only after a fresh press (F1, SLI-157):
//! focus that arrives with a key down disarms it, its repeats and release
//! don't count, and only an Enter or Space down after a key-up arms it.
//! Blur disarms it; focus that came with the pointer, or a mouse press,
//! doesn't wait. Mouse clicks always switch (`KeyGuard`).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Subscription, Window, div,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::{color, opacity, radius, size, spacing, v0_2};

type Change = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// Whether a keyboard click may switch the toggle. GPUI clicks a focused
/// switch on the key-up of an Enter or Space it saw go down, so a key held
/// on whatever moved focus here (the AI row's ↵, which focuses Settings'
/// kill switch) would switch it on release: `is_held` can't tell, as X11
/// reports repeats without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyGuard {
    /// Focus came with a key that may still be down: wait for a key-up.
    Opening,
    /// Waiting for a fresh Enter or Space.
    Idle,
    /// Enter or Space went down on the focused toggle: its click counts.
    Armed,
}

/// What [`KeyGuard`] hears.
#[derive(Clone, Copy, Debug)]
enum KeyInput {
    /// Enter or Space, unmodified, down (or repeating) on the toggle.
    ActivationDown,
    /// Any key released on the toggle.
    KeyUp,
    /// A mouse press on the toggle.
    PointerDown,
    /// Focus arrived while the last input was the pointer's.
    PointerFocus,
    /// GPUI's click from the keyboard.
    KeyboardClick,
    /// Focus left.
    Blur,
}

impl KeyGuard {
    /// The state after `input`, and whether the toggle switches.
    fn next(self, input: KeyInput) -> (Self, bool) {
        match (self, input) {
            (_, KeyInput::Blur) => (Self::Opening, false),
            (Self::Opening, KeyInput::KeyUp | KeyInput::PointerDown | KeyInput::PointerFocus) => {
                (Self::Idle, false)
            }
            (Self::Idle | Self::Armed, KeyInput::ActivationDown) => (Self::Armed, false),
            (Self::Armed, KeyInput::KeyboardClick) => (Self::Idle, true),
            (state, _) => (state, false),
        }
    }
}

/// A toggle's own state, kept across frames under its id: its focus
/// handle (unless the owner's) and its [`KeyGuard`].
struct ToggleState {
    focus: FocusHandle,
    guard: KeyGuard,
    _focus_in: Subscription,
    _blur: Subscription,
}

impl ToggleState {
    fn new(focus: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Focus listeners run when a frame is drawn, after a key-up that may
        // already have come, so focus-in never disarms: only blur does, and
        // a toggle starts disarmed unless the pointer already focused it.
        let guard = if focus.is_focused(window) && !window.last_input_was_keyboard() {
            KeyGuard::Idle
        } else {
            KeyGuard::Opening
        };
        let focus_in = cx.on_focus_in(&focus, window, |this, window, _| {
            if !window.last_input_was_keyboard() {
                this.step(KeyInput::PointerFocus);
            }
        });
        let blur = cx.on_blur(&focus, window, |this, _, _| {
            this.step(KeyInput::Blur);
        });
        Self {
            focus,
            guard,
            _focus_in: focus_in,
            _blur: blur,
        }
    }

    /// Moves the guard on `input`; whether the toggle switches.
    fn step(&mut self, input: KeyInput) -> bool {
        let (next, switches) = self.guard.next(input);
        self.guard = next;
        switches
    }
}

/// A toggle: on or off, controlled by its owner.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    on: bool,
    label: SharedString,
    disabled: bool,
    accent: bool,
    focus: Option<FocusHandle>,
    on_change: Option<Change>,
}

impl Toggle {
    /// A toggle named `label` (its accessible name: it has no visible text)
    /// showing `on`.
    pub fn new(id: impl Into<ElementId>, on: bool, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            on,
            label: label.into(),
            disabled: false,
            accent: false,
            focus: None,
            on_change: None,
        }
    }

    /// Runs `handler` with the new value when the toggle is switched (a
    /// `cx.listener` fits). The owner shows it by passing it back.
    pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Shows the toggle faded to `opacity-disabled`, ignoring input.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Draws it as 0.2's switch (see the module docs).
    pub fn accent(mut self) -> Self {
        self.accent = true;
        self
    }

    /// Takes focus through `focus`, the owner's, so the owner can focus
    /// it (Settings' kill switch, from the AI item).
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn is_on(&self) -> bool {
        self.on
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on = self.on;
        let accent = self.accent;
        let owner = self.focus.clone();
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            ToggleState::new(owner.unwrap_or_else(|| cx.focus_handle()), window, cx)
        });
        let focus = self.focus.unwrap_or_else(|| state.read(cx).focus.clone());
        // 0.2: an 18px track, a 14px knob, and 14px of travel (32 wide).
        let (knob_size, width, height) = if accent {
            (v0_2::spacing::S3_5, v0_2::spacing::S8, v0_2::size::KEY_CAP)
        } else {
            (size::TOGGLE_KNOB, size::TOGGLE_WIDTH, size::CONTROL_XS)
        };
        let (track, knob_fill) = match (accent, on) {
            (true, true) => (v0_2::color::ACCENT, v0_2::color::ON_ACCENT),
            (true, false) => (v0_2::color::WELL, v0_2::color::MUTED),
            (false, true) => (color::TEXT, color::CHROME),
            (false, false) => (color::CONTROL_ACTIVE, color::TEXT_MUTED),
        };
        let track_hover = if on {
            v0_2::color::ACCENT_HOVER
        } else {
            v0_2::color::TRACK
        };
        let knob = div()
            .flex_none()
            .size(knob_size)
            .rounded(if accent { knob_size } else { radius::MD })
            .bg(knob_fill);
        let switch = gpui_kit::base::Switch::new(self.id)
            .checked(on)
            .disabled(self.disabled)
            .accessibility_label(self.label)
            .track_focus(&focus)
            .flex()
            .flex_none()
            .items_center()
            .when(on, |this| this.justify_end())
            .w(width)
            .h(height)
            .p(spacing::S0_5)
            .rounded(if accent { height } else { radius::SURFACE })
            .bg(track)
            // The ring sits inside the 2px inset, so the knob doesn't move.
            .when(accent && !on, |this| {
                this.p(spacing::S0_5 - size::HAIRLINE)
                    .border(size::HAIRLINE)
                    .border_color(v0_2::color::HAIRLINE_STRONG)
            })
            .when(accent && !self.disabled, |this| {
                this.hover(move |style| style.bg(track_hover))
            })
            .when(self.disabled, |this| this.opacity(opacity::DISABLED))
            .when_some(self.on_change, |this, handler| {
                let state = state.clone();
                this.on_change(move |next, event, window, cx| {
                    if event.is_keyboard()
                        && !state.update(cx, |state, _| state.step(KeyInput::KeyboardClick))
                    {
                        return;
                    }
                    handler(&next, window, cx)
                })
            })
            .child(knob);
        // The switch's key events bubble here after its own listeners, so
        // its click on a key-up has run before that key-up moves the guard.
        let on_key_down = {
            let state = state.clone();
            move |event: &gpui_kit::KeyDownEvent, _: &mut Window, cx: &mut App| {
                let stroke = &event.keystroke;
                if matches!(stroke.key.as_str(), "enter" | "space") && !stroke.modifiers.modified()
                {
                    state.update(cx, |state, _| state.step(KeyInput::ActivationDown));
                }
            }
        };
        let on_key_up = {
            let state = state.clone();
            move |_: &gpui_kit::KeyUpEvent, _: &mut Window, cx: &mut App| {
                state.update(cx, |state, _| state.step(KeyInput::KeyUp));
            }
        };
        // The ring's corners follow the wrapper's, concentric with the track.
        div()
            .flex()
            .flex_none()
            .rounded(if accent { height } else { radius::SURFACE })
            .on_key_down(on_key_down)
            .on_key_up(on_key_up)
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                state.update(cx, |state, _| state.step(KeyInput::PointerDown));
            })
            .child(switch)
            .focus_visible_ring(&focus, FocusRingPlacement::Outside, window)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        AppContext as _, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput, Render,
        TestAppContext, VisualTestContext, WindowOptions,
    };

    use super::*;

    #[test]
    fn a_keyboard_click_switches_only_after_a_fresh_press() {
        use KeyGuard::{Armed, Idle, Opening};
        use KeyInput::*;
        let run = |inputs: &[KeyInput]| {
            inputs
                .iter()
                .fold((Opening, 0), |(state, switches), input| {
                    let (next, switched) = state.next(*input);
                    (next, switches + usize::from(switched))
                })
        };
        // A held key's repeats and release, then a fresh press: one switch.
        let held = [
            ActivationDown,
            KeyboardClick,
            KeyUp,
            ActivationDown,
            KeyboardClick,
        ];
        assert_eq!(run(&held), (Idle, 1));
        // A key-up never disarms; blur does.
        assert_eq!(run(&[KeyUp, ActivationDown, KeyUp]), (Armed, 0));
        assert_eq!(
            run(&[KeyUp, ActivationDown, Blur, KeyboardClick]),
            (Opening, 0)
        );
        // The pointer doesn't wait for a key-up.
        assert_eq!(
            run(&[PointerFocus, ActivationDown, KeyboardClick]),
            (Idle, 1)
        );
        assert_eq!(
            run(&[PointerDown, ActivationDown, KeyboardClick]),
            (Idle, 1)
        );
    }

    /// A focusable stop, then a plain and an accent toggle.
    struct Pair {
        start: FocusHandle,
        on: [bool; 2],
    }

    impl Render for Pair {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let wired = |toggle: Toggle, index: usize| {
                toggle.on_change(cx.listener(move |this: &mut Self, on: &bool, _, cx| {
                    this.on[index] = *on;
                    cx.notify();
                }))
            };
            div()
                .child(div().track_focus(&self.start).size(spacing::S2))
                .child(wired(Toggle::new("plain", self.on[0], "Plain"), 0))
                .child(wired(
                    Toggle::new("accent", self.on[1], "Accent").accent(),
                    1,
                ))
        }
    }

    fn redraw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn key_down(key: &'static str, is_held: bool, cx: &mut VisualTestContext) {
        let keystroke = Keystroke::parse(key).expect("a keystroke");
        cx.update(move |window, cx| {
            window.dispatch_event(
                PlatformInput::KeyDown(KeyDownEvent {
                    keystroke,
                    is_held,
                    prefer_character_input: false,
                }),
                cx,
            );
        });
        cx.run_until_parked();
    }

    fn key_up(key: &'static str, cx: &mut VisualTestContext) {
        let keystroke = Keystroke::parse(key).expect("a keystroke");
        cx.update(move |window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        });
        cx.run_until_parked();
    }

    /// `key` down and up with no frame between, then a frame.
    fn tap(key: &'static str, cx: &mut VisualTestContext) {
        key_down(key, false, cx);
        key_up(key, cx);
        redraw(cx);
    }

    /// Tab onto a toggle, as Export's and Rules' are reached: its key-up
    /// lands on the toggle, so Space and Enter each switch it once.
    #[gpui_kit::test]
    fn a_fresh_press_switches_a_tabbed_to_toggle_once(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::component::install(cx);
        });
        let (window, pair) = cx
            .update(|cx| {
                gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
                    cx.new(|cx| Pair {
                        start: cx.focus_handle().tab_stop(true),
                        on: [false; 2],
                    })
                })
            })
            .expect("open test window");
        let mut cx = VisualTestContext::from_window(window, cx);
        let cx = &mut cx;
        redraw(cx);
        cx.update(|window, cx| {
            let start = pair.read(cx).start.clone();
            start.focus(window, cx);
        });
        redraw(cx);
        let on = |cx: &mut VisualTestContext| cx.update(|_, cx| pair.read(cx).on);

        tap("tab", cx);
        tap("space", cx);
        assert_eq!(on(cx), [true, false], "Space switches the plain toggle");
        tap("enter", cx);
        assert_eq!(on(cx), [false, false], "and so does Enter");
        tap("tab", cx);
        tap("space", cx);
        assert_eq!(on(cx), [false, true], "Space switches the accent toggle");
        tap("enter", cx);
        assert_eq!(on(cx), [false, false], "and so does Enter");
    }
}

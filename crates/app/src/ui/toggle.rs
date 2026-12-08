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
//! focus that arrives while a key is down (`PressedKeys`) waits for that
//! key's release, and that key's repeats, its release and any other key
//! don't count; only an Enter or Space down after it arms the toggle.
//! Focus with no key down and blur leave it waiting for a fresh press. So
//! does the held key's release wherever it is heard: one rule, leave the
//! wait once its key isn't in `PressedKeys`, runs on every change of the
//! window's activation (losing it first forgets every key down, as their
//! key-ups go to another app) and at every frame, as the key can come up
//! while focus is away and focus come back with no frame between, so the
//! toggle sees neither the key-up nor a focus change. A mouse click always
//! switches it, and leaves it waiting for a fresh press, after the release
//! of any key still down: GPUI's pending click from an Enter or Space that
//! went down before the click would otherwise switch it back on that key's
//! release, one gesture switching it twice (`KeyGuard`).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, ElementId, FocusHandle, Global, InteractiveElement as _, IntoElement, KeyUpEvent,
    Keystroke, ParentElement as _, RenderOnce, SharedString, Styled as _, Subscription, Window,
    div,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::{color, opacity, radius, size, spacing, v0_2};

type Change = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// The keys down now, app-wide, oldest press first. GPUI can't say which
/// keys are down, and the key that moves focus to a toggle went down on
/// another element, so the toggle never saw it: the app's keystroke
/// interceptor ([`track_pressed_keys`]) records key-downs, which it sees
/// wherever focus is, and a capture-phase key-up listener on each window's
/// root element ([`release_key`]) records key-ups, which interceptors never
/// see. Modifiers aren't kept: one is never the key that opens a toggle.
/// Nor is any key pressed with ⌘ (`platform`) held: macOS never sends the
/// key-up of such a key, so it would stay down for good (⌘, leaving `,`)
/// and the next toggle focused would wait for a release that never comes.
#[derive(Default)]
struct PressedKeys {
    down: Vec<Keystroke>,
}

impl Global for PressedKeys {}

impl PressedKeys {
    /// `stroke` went down; a repeat of a key already down, a modifier, or
    /// a key pressed with ⌘ held changes nothing.
    fn press(&mut self, stroke: &Keystroke) {
        if stroke.modifiers.platform || is_modifier(&stroke.key) {
            return;
        }
        if !self.down.iter().any(|down| same_key(down, stroke)) {
            self.down.push(stroke.clone());
        }
    }

    /// `stroke`'s key came up (with whatever modifiers are down now).
    fn release(&mut self, stroke: &Keystroke) {
        self.down.retain(|down| !same_key(down, stroke));
    }

    /// The key pressed last of those still down.
    fn latest(cx: &App) -> Option<Keystroke> {
        cx.try_global::<Self>()?.down.last().cloned()
    }

    /// Whether `stroke`'s key is down now.
    fn is_down(stroke: &Keystroke, cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|keys| keys.down.iter().any(|down| same_key(down, stroke)))
    }
}

/// Whether `a` and `b` are the same key, whatever modifiers each carried
/// (GPUI names keys in lower case, but not every platform's are).
fn same_key(a: &Keystroke, b: &Keystroke) -> bool {
    a.key.eq_ignore_ascii_case(&b.key)
}

/// GPUI's names for the modifier keys, as a key-down of one alone (or the
/// interceptor's keystroke for a lone modifier tap) names it.
fn is_modifier(key: &str) -> bool {
    matches!(key, "shift" | "control" | "alt" | "platform" | "function")
}

/// Starts recording key-downs in `PressedKeys`, once per app. The shell's
/// `init` calls it, so keys pressed before any toggle is drawn count; a
/// toggle calls it too, for windows without the shell.
pub fn track_pressed_keys(cx: &mut App) {
    if cx.has_global::<PressedKeys>() {
        return;
    }
    cx.set_global(PressedKeys::default());
    // `press` is all it calls, so `press`'s rules (no modifiers, nothing
    // pressed with ⌘ held) hold for every key-down recorded.
    cx.intercept_keystrokes(|event, _, cx| {
        cx.global_mut::<PressedKeys>().press(&event.keystroke);
    })
    .detach();
}

/// Records a key-up in `PressedKeys`. Install it with `capture_key_up` on
/// a window's root element, which is on every focused element's dispatch
/// path, so it hears every key-up (the shell's root does).
pub fn release_key(event: &KeyUpEvent, _: &mut Window, cx: &mut App) {
    if cx.has_global::<PressedKeys>() {
        cx.global_mut::<PressedKeys>().release(&event.keystroke);
    }
}

/// Whether a keyboard click may switch the toggle. GPUI clicks a focused
/// switch on the key-up of an Enter or Space it saw go down, so a key held
/// on whatever moved focus here (the AI row's ↵, which focuses Settings'
/// kill switch) would switch it on release: `is_held` can't tell, as X11
/// reports repeats without it. A mouse click always switches it, and
/// resets the guard as focus does: to wait for a fresh press, or, with a
/// key still down, for that key's release first, as an Enter or Space
/// armed before the click still owes GPUI's click on its release.
#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyGuard {
    /// Focus came while this key was down: wait for its release.
    Opening(Keystroke),
    /// Waiting for a fresh Enter or Space.
    Idle,
    /// Enter or Space went down on the focused toggle: its click counts.
    Armed,
}

/// What [`KeyGuard`] hears.
#[derive(Clone, Debug)]
enum KeyInput {
    /// Focus arrived, with the key pressed last still down, if any.
    Focus(Option<Keystroke>),
    /// A mouse click switched the toggle, with the key pressed last still
    /// down, if any. The click itself is never filtered.
    PointerClick(Option<Keystroke>),
    /// Enter or Space, unmodified, down (or repeating) on the toggle.
    ActivationDown,
    /// A key released on the toggle, or, read off `PressedKeys` at a
    /// frame, anywhere.
    KeyUp(Keystroke),
    /// GPUI's click from the keyboard.
    KeyboardClick,
    /// Focus left.
    Blur,
}

impl KeyGuard {
    /// The state after `input`, and whether the toggle switches.
    fn next(self, input: KeyInput) -> (Self, bool) {
        match (self, input) {
            (_, KeyInput::Blur | KeyInput::Focus(None) | KeyInput::PointerClick(None)) => {
                (Self::Idle, false)
            }
            (_, KeyInput::Focus(Some(held)) | KeyInput::PointerClick(Some(held))) => {
                (Self::Opening(held), false)
            }
            (Self::Opening(held), KeyInput::KeyUp(up)) if same_key(&held, &up) => {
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
    /// Whether the toggle was focused when last drawn: focus arriving and
    /// leaving are read off this, not GPUI's focus listeners, which skip
    /// a window that isn't active (as in tests).
    was_focused: bool,
    _activation: Subscription,
}

impl ToggleState {
    fn new(focus: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // On any change of activation, leave the wait if its key isn't
        // down, before any frame. A window that loses activation never
        // hears the release of a key held as it went, so it forgets them
        // first. An armed press is left armed.
        let activation = cx.observe_window_activation(window, |state, window, cx| {
            if !window.is_window_active() && cx.has_global::<PressedKeys>() {
                cx.global_mut::<PressedKeys>().down.clear();
            }
            state.end_wait_if_released(cx);
        });
        Self {
            focus,
            guard: KeyGuard::Idle,
            was_focused: false,
            _activation: activation,
        }
    }

    /// Steps the guard at a frame: on focus arriving or leaving since the
    /// last one, then on the awaited key's release if `PressedKeys` heard
    /// it where the toggle didn't (focus was away, and came back with no
    /// frame between). Key events come between frames, so a key down as
    /// focus moved here is still in `PressedKeys` unless its key-up came
    /// before this frame: the focus step's wait survives the check. The
    /// check stands in for an edge on GPUI's `focus_generation`, which is
    /// crate-private.
    fn on_frame(&mut self, focused: bool, cx: &App) {
        if focused != self.was_focused {
            self.was_focused = focused;
            self.step(if focused {
                KeyInput::Focus(PressedKeys::latest(cx))
            } else {
                KeyInput::Blur
            });
        }
        self.end_wait_if_released(cx);
    }

    /// Leaves `Opening` if its key isn't in `PressedKeys`, as if the toggle
    /// had heard its release: at each frame and each change of activation.
    fn end_wait_if_released(&mut self, cx: &App) {
        if let KeyGuard::Opening(held) = &self.guard
            && !PressedKeys::is_down(held, cx)
        {
            let up = held.clone();
            self.step(KeyInput::KeyUp(up));
        }
    }

    /// Moves the guard on `input`; whether the toggle switches.
    fn step(&mut self, input: KeyInput) -> bool {
        let (next, switches) = std::mem::replace(&mut self.guard, KeyGuard::Idle).next(input);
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
        track_pressed_keys(cx);
        let owner = self.focus.clone();
        let state = window.use_keyed_state(self.id.clone(), cx, |window, cx| {
            ToggleState::new(owner.unwrap_or_else(|| cx.focus_handle()), window, cx)
        });
        let focus = self.focus.unwrap_or_else(|| state.read(cx).focus.clone());
        let focused = focus.is_focused(window);
        state.update(cx, |state, cx| state.on_frame(focused, cx));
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
                    let input = if event.is_keyboard() {
                        KeyInput::KeyboardClick
                    } else {
                        KeyInput::PointerClick(PressedKeys::latest(cx))
                    };
                    // A mouse click switches whatever the guard says.
                    let switches = state.update(cx, |state, _| state.step(input));
                    if event.is_keyboard() && !switches {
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
        let on_key_up = move |event: &KeyUpEvent, _: &mut Window, cx: &mut App| {
            let up = event.keystroke.clone();
            state.update(cx, |state, _| state.step(KeyInput::KeyUp(up)));
        };
        // The ring's corners follow the wrapper's, concentric with the track.
        div()
            .flex()
            .flex_none()
            .rounded(if accent { height } else { radius::SURFACE })
            .on_key_down(on_key_down)
            .on_key_up(on_key_up)
            .child(switch)
            .focus_visible_ring(&focus, FocusRingPlacement::Outside, window)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Entity, KeyDownEvent, PlatformInput, Render, TestAppContext,
        VisualTestContext, WindowOptions,
    };

    use super::*;

    fn stroke(key: &'static str) -> Keystroke {
        Keystroke::parse(key).expect("a keystroke")
    }

    #[test]
    fn a_keyboard_click_switches_only_after_a_fresh_press() {
        use KeyGuard::{Armed, Idle, Opening};
        use KeyInput::{ActivationDown, Blur, Focus, KeyUp, KeyboardClick};
        let run = |inputs: &[KeyInput]| {
            inputs.iter().fold((Idle, 0), |(state, switches), input| {
                let (next, switched) = state.next(input.clone());
                (next, switches + usize::from(switched))
            })
        };
        let enter = || stroke("enter");
        let opened = Focus(Some(enter()));
        // A held key's repeats and release, then a fresh press: one switch.
        let held = [
            opened.clone(),
            ActivationDown,
            KeyboardClick,
            KeyUp(enter()),
            ActivationDown,
            KeyboardClick,
        ];
        assert_eq!(run(&held), (Idle, 1));
        // Only the held key's release opens it: not another key's, nor a
        // modifier's, nor one with other modifiers than it went down with.
        let others = [
            opened.clone(),
            KeyUp(stroke("a")),
            KeyUp(stroke("shift")),
            ActivationDown,
            KeyboardClick,
        ];
        assert_eq!(run(&others), (Opening(enter()), 0));
        assert_eq!(
            run(&[opened.clone(), KeyUp(stroke("shift-enter"))]),
            (Idle, 0)
        );
        // Focus with no key down doesn't wait.
        assert_eq!(
            run(&[Focus(None), ActivationDown, KeyboardClick]),
            (Idle, 1)
        );
        // A key-up never disarms; blur does, and doesn't wait either.
        assert_eq!(
            run(&[ActivationDown, KeyUp(stroke("a")), ActivationDown]),
            (Armed, 0)
        );
        assert_eq!(run(&[ActivationDown, Blur, KeyboardClick]), (Idle, 0));
        assert_eq!(
            run(&[opened, Blur, ActivationDown, KeyboardClick]),
            (Idle, 1)
        );
    }

    /// A mouse click resets an armed guard: with the armed key still down,
    /// to wait for its release, so GPUI's click on that release doesn't
    /// switch the toggle back; with no key down, to wait for a fresh press.
    #[test]
    fn a_pointer_click_resets_the_guard() {
        use KeyGuard::{Armed, Idle, Opening};
        use KeyInput::{KeyUp, KeyboardClick, PointerClick};
        let space = || stroke("space");
        let (state, switched) = Armed.next(PointerClick(Some(space())));
        assert_eq!((state.clone(), switched), (Opening(space()), false));
        let (state, switched) = state.next(KeyboardClick);
        assert_eq!((state.clone(), switched), (Opening(space()), false));
        assert_eq!(state.next(KeyUp(space())), (Idle, false));
        assert_eq!(Armed.next(PointerClick(None)), (Idle, false));
    }

    #[test]
    fn pressed_keys_hold_each_key_once_until_its_release() {
        let mut keys = PressedKeys::default();
        keys.press(&stroke("a"));
        keys.press(&stroke("shift-enter"));
        keys.press(&stroke("enter"));
        keys.press(&stroke("shift"));
        assert_eq!(keys.down, [stroke("a"), stroke("shift-enter")]);
        keys.release(&stroke("enter"));
        assert_eq!(keys.down, [stroke("a")]);
        keys.release(&stroke("A"));
        assert!(keys.down.is_empty());
    }

    /// macOS drops the key-up of a key pressed with ⌘ held, so such a key
    /// is never recorded as down.
    #[test]
    fn pressed_keys_skip_keys_pressed_with_cmd() {
        let mut keys = PressedKeys::default();
        let cmd_comma = stroke("cmd-,");
        assert!(cmd_comma.modifiers.platform);
        keys.press(&cmd_comma);
        keys.press(&stroke("cmd-shift-enter"));
        assert!(keys.down.is_empty());
        keys.press(&stroke(","));
        assert_eq!(keys.down, [stroke(",")]);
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
            // As the shell's root does, so `PressedKeys` hears every key-up.
            div()
                .capture_key_up(release_key)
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

    /// [`Pair`] in a window with the Base `Root`, which binds Tab, focus on
    /// its first stop.
    fn open_pair(cx: &mut TestAppContext) -> (Entity<Pair>, VisualTestContext) {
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
        redraw(&mut cx);
        cx.update(|window, cx| {
            let start = pair.read(cx).start.clone();
            start.focus(window, cx);
        });
        redraw(&mut cx);
        (pair, cx)
    }

    fn on(pair: &Entity<Pair>, cx: &mut VisualTestContext) -> [bool; 2] {
        cx.update(|_, cx| pair.read(cx).on)
    }

    /// Focus moves on to the plain toggle with no key of its own, as the
    /// AI row's ↵ moves it to Settings' kill switch.
    fn focus_next(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.focus_next(cx));
        redraw(cx);
    }

    /// Enter goes down on the first stop and, held, moves focus on to the
    /// plain toggle: it waits for Enter's release.
    fn arrive_with_enter_held(cx: &mut VisualTestContext) {
        key_down("enter", false, cx);
        redraw(cx);
        focus_next(cx);
    }

    /// Tab onto a toggle, as Export's and Rules' are reached: its key-up
    /// lands on the toggle, so Space and Enter each switch it once.
    #[gpui_kit::test]
    fn a_fresh_press_switches_a_tabbed_to_toggle_once(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;

        tap("tab", cx);
        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "Space switches the plain toggle"
        );
        tap("enter", cx);
        assert_eq!(on(&pair, cx), [false, false], "and so does Enter");
        tap("tab", cx);
        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [false, true],
            "Space switches the accent toggle"
        );
        tap("enter", cx);
        assert_eq!(on(&pair, cx), [false, false], "and so does Enter");
    }

    /// Only the held key's release ends the wait: another key, or a
    /// modifier, pressed and released meanwhile doesn't let the held key's
    /// repeats and release switch it. The next fresh press does, once.
    #[gpui_kit::test]
    fn only_the_held_keys_release_ends_the_wait(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        arrive_with_enter_held(cx);

        for key in ["a", "shift"] {
            key_down(key, false, cx);
            key_up(key, cx);
            redraw(cx);
        }
        for is_held in [true, false] {
            key_down("enter", is_held, cx);
            redraw(cx);
        }
        key_up("enter", cx);
        redraw(cx);
        assert_eq!(on(&pair, cx), [false, false], "the held Enter never counts");

        tap("enter", cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "a fresh press switches it once"
        );
    }

    /// Focus that arrives with no key down, from Tab (released before the
    /// press) or from the program, doesn't swallow the first press.
    #[gpui_kit::test]
    fn the_first_press_after_focus_with_no_key_down_switches(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;

        key_down("tab", false, cx);
        redraw(cx);
        key_up("tab", cx);
        redraw(cx);
        tap("space", cx);
        assert_eq!(on(&pair, cx), [true, false], "after Tab");

        cx.update(|window, cx| {
            let start = pair.read(cx).start.clone();
            start.focus(window, cx);
        });
        redraw(cx);
        focus_next(cx);
        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [false, false],
            "after focus from the program"
        );
    }

    /// ⌘, goes down and its key-up never comes, as on macOS: focus that
    /// arrives after doesn't wait for it, so the first Space switches.
    #[gpui_kit::test]
    fn a_key_pressed_with_cmd_never_holds_the_next_focus(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;

        key_down("cmd-,", false, cx);
        redraw(cx);
        focus_next(cx);
        tap("space", cx);
        assert_eq!(on(&pair, cx), [true, false], "the first Space switches it");
    }

    /// A mouse click while the held key is still down switches the toggle,
    /// and keeps it waiting for that key: the held key's repeats and release
    /// don't switch it back.
    #[gpui_kit::test]
    fn a_click_while_a_key_is_held_switches_once(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        arrive_with_enter_held(cx);

        cx.update(|window, cx| window.click("plain", cx));
        redraw(cx);
        assert_eq!(on(&pair, cx), [true, false], "the click switches it");
        for is_held in [true, false] {
            key_down("enter", is_held, cx);
            redraw(cx);
        }
        key_up("enter", cx);
        redraw(cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "and the held Enter doesn't undo it"
        );
    }

    /// Space goes down on the focused toggle (arming it), a mouse click
    /// switches it, then Space comes up: GPUI's pending click from that
    /// Space mustn't switch it back. A fresh Space then switches it again.
    #[gpui_kit::test]
    fn a_click_during_an_armed_press_switches_once(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        tap("tab", cx);

        key_down("space", false, cx);
        redraw(cx);
        cx.update(|window, cx| window.click("plain", cx));
        redraw(cx);
        key_up("space", cx);
        redraw(cx);
        assert_eq!(on(&pair, cx), [true, false], "one gesture, one switch");

        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [false, false],
            "a fresh Space switches it back"
        );
    }

    fn activate(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
    }

    /// Enter goes down and, held, moves focus to the toggle; the window
    /// loses activation; Enter comes up in another app, so no key-up
    /// arrives; the window becomes active again. Losing activation forgets
    /// the keys down, which ends the wait (`Opening`), so the first Space
    /// after coming back switches the toggle, once. The guard lives in
    /// keyed element state the test can't read, so leaving `Opening` is
    /// shown by the cleared `PressedKeys` and that Space. (A test window
    /// draws as its activation changes, so the frame's check would end the
    /// wait too, given the cleared `PressedKeys`.)
    #[gpui_kit::test]
    fn a_held_key_released_in_another_app_ends_the_wait(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_enter_held(cx);

        cx.deactivate_window();
        assert!(
            cx.update(|_, cx| cx.global::<PressedKeys>().down.is_empty()),
            "deactivation forgets the keys down"
        );
        activate(cx);
        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "the first Space switches it once"
        );
    }

    /// The window is inactive as Enter goes down and, held, moves focus to
    /// the toggle; the window then becomes active with Enter still down: the
    /// toggle keeps waiting, so Enter's repeats and release don't switch it.
    /// A fresh Space then does, once.
    #[gpui_kit::test]
    fn reactivation_with_the_held_key_still_down_keeps_the_wait(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        cx.deactivate_window();
        arrive_with_enter_held(cx);

        activate(cx);
        for is_held in [true, false] {
            key_down("enter", is_held, cx);
            redraw(cx);
        }
        key_up("enter", cx);
        redraw(cx);
        assert_eq!(on(&pair, cx), [false, false], "the held Enter never counts");

        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "a fresh Space switches it once"
        );
    }

    /// Focus leaves the waiting toggle and comes back with no frame between,
    /// so it sees no focus change, and the held Enter came up meanwhile on
    /// the first stop, where only the root heard it: the next frame ends
    /// the wait, and the first fresh Space switches it once.
    #[gpui_kit::test]
    fn a_held_key_released_while_focus_was_away_ends_the_wait(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        arrive_with_enter_held(cx);

        // One update: a test window draws when an update that dirtied it
        // ends, and moving focus does.
        cx.update(|window, cx| {
            let start = pair.read(cx).start.clone();
            start.focus(window, cx);
            let enter = Keystroke::parse("enter").expect("a keystroke");
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: enter }), cx);
            window.focus_next(cx);
        });
        redraw(cx);
        assert_eq!(on(&pair, cx), [false, false], "nothing switches it yet");

        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "the first fresh Space switches it once"
        );
    }
}

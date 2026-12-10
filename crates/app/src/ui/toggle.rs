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
//! key (`KeyGuard::Opening`). Its repeats don't count, and its release
//! ends the wait without switching it. A fresh press of any key but a
//! modifier, the awaited key included, ends the wait too, and acts as it
//! would on a toggle that wasn't waiting: a fresh, unmodified Enter or
//! Space arms it, so its release switches it. Both are heard wherever focus
//! is, by the window's root ([`release_key`], [`press_key`]), so a key that
//! comes up or goes down while focus is away, and back with no frame
//! between, still ends the wait. Focus with no key down and blur leave it
//! waiting for a fresh press.
//!
//! A window losing activation forgets every key down, app-wide, toggle
//! drawn or not ([`watch_window_activation`]): their key-ups go to another
//! app, and a key left recorded would hold the next toggle focused for
//! good. It leaves a waiting toggle waiting: a key held across the switch
//! to another app and back repeats with `is_held` set, and its release is
//! the awaited key-up, so it never switches the toggle (except on X11,
//! which sends repeats with `is_held` unset: once the key is forgotten,
//! its next repeat reads as a fresh press).
//!
//! A mouse click always switches it, and leaves it waiting for a fresh
//! press, after the release of any key still down: GPUI's pending click
//! from an Enter or Space that went down before the click would otherwise
//! switch it back on that key's release, one gesture switching it twice
//! (`KeyGuard`).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, FocusHandle, Global, InteractiveElement as _,
    IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Subscription, WeakEntity, Window, WindowId, div,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::{color, opacity, radius, size, spacing, v0_2};

type Change = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// The keys down now, app-wide, oldest press first. GPUI can't say which
/// keys are down, and the key that moves focus to a toggle went down on
/// another element, so the toggle never saw it: the app's keystroke
/// interceptor ([`track_pressed_keys`]) records key-downs, which it sees
/// wherever focus is and before any binding can take them, and a
/// capture-phase key-up listener on each window's root element
/// ([`release_key`]) records key-ups, which interceptors never see.
/// Modifiers aren't kept: one is never the key that opens a toggle. Nor is
/// any key pressed with ⌘ (`platform`) held: macOS never sends the key-up
/// of such a key, so it would stay down for good (⌘, leaving `,`) and the
/// next toggle focused would wait for a release that never comes.
///
/// It also holds what reaches every toggle app-wide: each toggle's state,
/// so the root's key listeners can step every guard, and the watch on each
/// window's activation.
#[derive(Default)]
struct PressedKeys {
    down: Vec<Keystroke>,
    /// The key the interceptor heard go down last, if it wasn't down
    /// already: [`press_key`] reads it to tell a fresh press, as X11 sends
    /// a key's repeats with `is_held` unset.
    newly_down: Option<Keystroke>,
    /// Every toggle's state, while it lives.
    toggles: Vec<WeakEntity<ToggleState>>,
    watch: Option<Entity<ActivationWatch>>,
}

impl Global for PressedKeys {}

impl PressedKeys {
    /// `stroke` went down; a repeat of a key already down, a modifier, or
    /// a key pressed with ⌘ held changes nothing. Whether it was recorded.
    fn press(&mut self, stroke: &Keystroke) -> bool {
        if stroke.modifiers.platform || is_modifier(&stroke.key) {
            return false;
        }
        if self.down.iter().any(|down| same_key(down, stroke)) {
            return false;
        }
        self.down.push(stroke.clone());
        true
    }

    /// `stroke`'s key came up (with whatever modifiers are down now).
    fn release(&mut self, stroke: &Keystroke) {
        self.down.retain(|down| !same_key(down, stroke));
    }

    /// The key pressed last of those still down.
    fn latest(cx: &App) -> Option<Keystroke> {
        cx.try_global::<Self>()?.down.last().cloned()
    }
}

/// The app's watch on each window's activation, which keeps the observers
/// alive: one per window, attached as a root that hears keys first draws.
#[derive(Default)]
struct ActivationWatch {
    windows: Vec<(WindowId, Subscription)>,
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

/// Whether `stroke` is an unmodified Enter or Space, which a switch clicks
/// on.
fn is_activation(stroke: &Keystroke) -> bool {
    matches!(stroke.key.as_str(), "enter" | "space") && !stroke.modifiers.modified()
}

/// Starts recording key-downs in `PressedKeys`, once per app. The shell's
/// `init` calls it, so keys pressed before any toggle is drawn count; a
/// toggle calls it too, for windows without the shell.
pub fn track_pressed_keys(cx: &mut App) {
    if cx.has_global::<PressedKeys>() {
        return;
    }
    let watch = cx.new(|_| ActivationWatch::default());
    cx.set_global(PressedKeys {
        watch: Some(watch),
        ..PressedKeys::default()
    });
    // `press` is all that records, so `press`'s rules (no modifiers,
    // nothing pressed with ⌘ held) hold for every key-down recorded. The
    // interceptor runs before the window's key listeners, so [`press_key`]
    // reads `newly_down` for the same key-down.
    cx.intercept_keystrokes(|event, _, cx| {
        let keys = cx.global_mut::<PressedKeys>();
        let recorded = keys.press(&event.keystroke);
        keys.newly_down = recorded.then(|| event.keystroke.clone());
    })
    .detach();
}

/// Makes `window` forget every key down, app-wide, when it loses
/// activation: their key-ups go to another app. GPUI has no hook for a
/// window opening, so a root that hears keys calls it as it draws (the
/// shell's, and every toggle's); after the first call for a window it does
/// nothing. A waiting toggle stays waiting (see the module docs).
pub fn watch_window_activation(window: &mut Window, cx: &mut App) {
    track_pressed_keys(cx);
    let Some(watch) = cx.global::<PressedKeys>().watch.clone() else {
        return;
    };
    let id = window.window_handle().window_id();
    watch.update(cx, |watch, cx| {
        if watch.windows.iter().any(|(watched, _)| *watched == id) {
            return;
        }
        // Tied to the watch, which the global keeps for the app's life.
        let forget = cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                cx.global_mut::<PressedKeys>().down.clear();
            }
        });
        watch.windows.push((id, forget));
    });
}

/// Moves every live toggle's guard on `input`, dropping the dead.
fn step_every_toggle(input: &KeyInput, cx: &mut App) {
    let toggles = std::mem::take(&mut cx.global_mut::<PressedKeys>().toggles);
    let mut live: Vec<_> = toggles
        .into_iter()
        .filter(|toggle| {
            toggle
                .update(cx, |state, _| state.step(input.clone()))
                .is_ok()
        })
        .collect();
    let keys = cx.global_mut::<PressedKeys>();
    live.append(&mut keys.toggles);
    keys.toggles = live;
}

/// Records a key-up in `PressedKeys`, and steps every toggle's guard on
/// it, so the awaited key's release ends the wait wherever focus is.
/// Install it with `capture_key_up` on a window's root element, which is
/// on every focused element's dispatch path, so it hears every key-up (the
/// shell's root does). In the capture phase it runs before a switch's
/// click on that key-up, which then finds the guard already moved.
pub fn release_key(event: &KeyUpEvent, _: &mut Window, cx: &mut App) {
    if !cx.has_global::<PressedKeys>() {
        return;
    }
    cx.global_mut::<PressedKeys>().release(&event.keystroke);
    step_every_toggle(&KeyInput::KeyUp(event.keystroke.clone()), cx);
}

/// Steps every toggle's guard on a fresh key-down: `is_held` unset, and
/// not down already by `PressedKeys` (X11 sends repeats with `is_held`
/// unset), nor a modifier or a key pressed with ⌘ held, which `PressedKeys`
/// never records. Install it with `capture_key_down` on a window's root
/// element, beside [`release_key`]. A key a binding takes never reaches it
/// (GPUI stops a handled key-down before the key listeners), and the
/// interceptor that does hear those can't tell a repeat: such a key leaves
/// a waiting toggle waiting.
pub fn press_key(event: &KeyDownEvent, _: &mut Window, cx: &mut App) {
    if !cx.has_global::<PressedKeys>() {
        return;
    }
    let stroke = &event.keystroke;
    let newly_down = cx.global_mut::<PressedKeys>().newly_down.take();
    if event.is_held || !newly_down.is_some_and(|down| same_key(&down, stroke)) {
        return;
    }
    let activates = is_activation(stroke);
    step_every_toggle(&KeyInput::FreshKeyDown { activates }, cx);
}

/// Whether a keyboard click may switch the toggle. GPUI clicks a focused
/// switch on the key-up of an Enter or Space it saw go down, repeats
/// included, so a key held on whatever moved focus here (the AI row's ↵,
/// which focuses Settings' kill switch) would switch it on release. A
/// mouse click always switches it, and resets the guard as focus does: to
/// wait for a fresh press, or, with a key still down, for that key first,
/// as an Enter or Space armed before the click still owes GPUI's click on
/// its release.
#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyGuard {
    /// Focus came while this key was down: wait for its release or a fresh
    /// press. Losing the window's activation doesn't end it.
    Opening(Keystroke),
    /// Waiting for a fresh Enter or Space.
    Idle,
    /// Enter or Space went down on the focused toggle, or freshly ended a
    /// wait: its click counts.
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
    /// A fresh press of a key, not a modifier, anywhere in a window whose
    /// root has [`press_key`]; `activates` if it's an unmodified Enter or
    /// Space. Only a waiting guard hears it.
    FreshKeyDown { activates: bool },
    /// A key released anywhere in a window whose root has
    /// [`release_key`], or on the toggle.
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
            (Self::Opening(_), KeyInput::FreshKeyDown { activates: true }) => (Self::Armed, false),
            (Self::Opening(_), KeyInput::FreshKeyDown { activates: false }) => (Self::Idle, false),
            (Self::Idle | Self::Armed, KeyInput::ActivationDown) => (Self::Armed, false),
            (Self::Armed, KeyInput::KeyboardClick) => (Self::Idle, true),
            (state, _) => (state, false),
        }
    }
}

/// A toggle's own state, kept across frames under its id: its focus
/// handle (unless the owner's) and its [`KeyGuard`]. It registers itself in
/// `PressedKeys`, so the root's key listeners reach it.
struct ToggleState {
    focus: FocusHandle,
    guard: KeyGuard,
    /// Whether the toggle was focused when last drawn: focus arriving and
    /// leaving are read off this, not GPUI's focus listeners, which skip
    /// a window that isn't active (as in tests).
    was_focused: bool,
}

impl ToggleState {
    fn new(focus: FocusHandle, cx: &mut Context<Self>) -> Self {
        track_pressed_keys(cx);
        let this = cx.weak_entity();
        cx.global_mut::<PressedKeys>().toggles.push(this);
        Self {
            focus,
            guard: KeyGuard::Idle,
            was_focused: false,
        }
    }

    /// Steps the guard on focus arriving or leaving since the last frame:
    /// an edge on GPUI's `focus_generation`, which is crate-private. Key
    /// events come between frames, so a key down as focus moved here is
    /// still in `PressedKeys` unless its key-up came before this frame.
    fn track_focus(&mut self, focused: bool, cx: &App) {
        if focused != self.was_focused {
            self.was_focused = focused;
            self.step(if focused {
                KeyInput::Focus(PressedKeys::latest(cx))
            } else {
                KeyInput::Blur
            });
        }
    }

    /// Moves the guard on `input`; whether the toggle switches.
    fn step(&mut self, input: KeyInput) -> bool {
        let (next, switches) = std::mem::replace(&mut self.guard, KeyGuard::Idle).next(input);
        self.guard = next;
        switches
    }
}

/// A keyboard-clicked control's [`KeyGuard`], wired as a toggle's: the
/// [`Toggle`] and 0.2's checkbox (`ui::checkbox`, SLI-200) share it, so
/// both switch only after a fresh press. Made each frame by the control's
/// `render`.
#[derive(Clone)]
pub(crate) struct GuardedKeys {
    state: Entity<ToggleState>,
    /// The focus handle the control tracks: the owner's, or its own.
    pub(crate) focus: FocusHandle,
}

impl GuardedKeys {
    /// The guard kept under `id`, with `owner`'s focus handle if given,
    /// stepped on focus arriving or leaving since the last frame. It also
    /// starts the app's key tracking and the window's activation watch, for
    /// a window without the shell, which does both.
    pub(crate) fn new(
        id: &ElementId,
        owner: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        track_pressed_keys(cx);
        watch_window_activation(window, cx);
        let state = window.use_keyed_state(id.clone(), cx, |_, cx| {
            ToggleState::new(owner.clone().unwrap_or_else(|| cx.focus_handle()), cx)
        });
        let focus = owner.unwrap_or_else(|| state.read(cx).focus.clone());
        let focused = focus.is_focused(window);
        state.update(cx, |state, cx| state.track_focus(focused, cx));
        Self { state, focus }
    }

    /// Steps the guard on a click; whether the control acts on it. A mouse
    /// click always acts; a keyboard click only if the guard says so.
    pub(crate) fn clicked(&self, keyboard: bool, cx: &mut App) -> bool {
        let input = if keyboard {
            KeyInput::KeyboardClick
        } else {
            KeyInput::PointerClick(PressedKeys::latest(cx))
        };
        let switches = self.state.update(cx, |state, _| state.step(input));
        !keyboard || switches
    }

    /// The key-down listener for an ancestor of the control: Enter or Space
    /// down on it arms the guard. The root's `press_key` and `release_key`
    /// (capture phase) have stepped every guard before it: a fresh Enter or
    /// Space that ended a wait arms it there, and `ActivationDown` here
    /// leaves it armed, so stepping twice changes nothing.
    pub(crate) fn on_key_down(&self) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
            if is_activation(&event.keystroke) {
                state.update(cx, |state, _| state.step(KeyInput::ActivationDown));
            }
        }
    }

    /// The key-up listener beside [`on_key_down`](Self::on_key_down): for a
    /// window whose root lacks `release_key`; with it, it's a no-op.
    pub(crate) fn on_key_up(&self) -> impl Fn(&KeyUpEvent, &mut Window, &mut App) + 'static {
        let state = self.state.clone();
        move |event: &KeyUpEvent, _: &mut Window, cx: &mut App| {
            let up = event.keystroke.clone();
            state.update(cx, |state, _| state.step(KeyInput::KeyUp(up)));
        }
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
        let keys = GuardedKeys::new(&self.id, self.focus, window, cx);
        let focus = keys.focus.clone();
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
                let keys = keys.clone();
                this.on_change(move |next, event, window, cx| {
                    // A mouse click switches whatever the guard says.
                    if keys.clicked(event.is_keyboard(), cx) {
                        handler(&next, window, cx)
                    }
                })
            })
            .child(knob);
        // The ring's corners follow the wrapper's, concentric with the track.
        div()
            .flex()
            .flex_none()
            .rounded(if accent { height } else { radius::SURFACE })
            .on_key_down(keys.on_key_down())
            .on_key_up(keys.on_key_up())
            .child(switch)
            .focus_visible_ring(&focus, FocusRingPlacement::Outside, window)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        Entity, PlatformInput, Render, TestAppContext, VisualTestContext, WindowOptions,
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

    /// A fresh press ends the wait as it would act on a guard not waiting:
    /// Enter or Space arms it, so its click switches, and any other key
    /// leaves it waiting for a fresh press. A guard not waiting ignores one.
    #[test]
    fn a_fresh_press_ends_the_wait() {
        use KeyGuard::{Armed, Idle, Opening};
        use KeyInput::{ActivationDown, FreshKeyDown, KeyUp, KeyboardClick};
        let space = || stroke("space");
        let fresh = |activates| FreshKeyDown { activates };
        assert_eq!(Opening(space()).next(fresh(true)), (Armed, false));
        assert_eq!(Opening(space()).next(fresh(false)), (Idle, false));
        // The toggle's own `ActivationDown` for the same press, then the
        // awaited key's release, leave it armed for the click.
        let (state, _) = Opening(space()).next(fresh(true));
        let (state, _) = state.next(ActivationDown);
        let (state, _) = state.next(KeyUp(space()));
        assert_eq!(state.next(KeyboardClick), (Idle, true));
        assert_eq!(Idle.next(fresh(true)), (Idle, false));
        assert_eq!(Armed.next(fresh(false)), (Armed, false));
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

    /// A focusable stop, then a plain and an accent toggle, unless
    /// `toggles` is off.
    struct Pair {
        start: FocusHandle,
        on: [bool; 2],
        toggles: bool,
    }

    impl Render for Pair {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            // As the shell's root does, toggles drawn or not.
            watch_window_activation(window, cx);
            let wired = |toggle: Toggle, index: usize| {
                toggle.on_change(cx.listener(move |this: &mut Self, on: &bool, _, cx| {
                    this.on[index] = *on;
                    cx.notify();
                }))
            };
            // As the shell's root does, so `PressedKeys` and every guard
            // hear every key-up and fresh key-down.
            div()
                .capture_key_down(press_key)
                .capture_key_up(release_key)
                .child(div().track_focus(&self.start).size(spacing::S2))
                .when(self.toggles, |this| {
                    this.child(wired(Toggle::new("plain", self.on[0], "Plain"), 0))
                        .child(wired(
                            Toggle::new("accent", self.on[1], "Accent").accent(),
                            1,
                        ))
                })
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
        open_pair_with(true, cx)
    }

    /// [`open_pair`], with its toggles drawn only if `toggles`.
    fn open_pair_with(toggles: bool, cx: &mut TestAppContext) -> (Entity<Pair>, VisualTestContext) {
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
                        toggles,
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
        arrive_with_held("enter", cx);
    }

    /// `key` goes down on the first stop and, held, focus moves on to the
    /// plain toggle: it waits for `key`.
    fn arrive_with_held(key: &'static str, cx: &mut VisualTestContext) {
        key_down(key, false, cx);
        redraw(cx);
        focus_next(cx);
    }

    /// The guard of the toggle focused when last drawn, read off the
    /// toggles registered in `PressedKeys`.
    fn focused_guard(cx: &mut VisualTestContext) -> Option<KeyGuard> {
        cx.update(|_, cx| {
            let toggles = cx.global::<PressedKeys>().toggles.clone();
            toggles
                .iter()
                .filter_map(WeakEntity::upgrade)
                .find_map(|toggle| {
                    let state = toggle.read(cx);
                    state.was_focused.then(|| state.guard.clone())
                })
        })
    }

    fn keys_down(cx: &mut VisualTestContext) -> Vec<Keystroke> {
        cx.update(|_, cx| cx.global::<PressedKeys>().down.clone())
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

    /// Neither another key's release nor a modifier's press ends the wait,
    /// so the held key's repeats and release don't switch it; the next
    /// fresh press does, once. (`a` and Enter both go down on the first
    /// stop; Enter, pressed last, is the one awaited.)
    #[gpui_kit::test]
    fn neither_another_keys_release_nor_a_modifier_ends_the_wait(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        key_down("a", false, cx);
        arrive_with_enter_held(cx);

        key_up("a", cx);
        redraw(cx);
        key_down("shift", false, cx);
        key_up("shift", cx);
        redraw(cx);
        assert_eq!(focused_guard(cx), Some(KeyGuard::Opening(stroke("enter"))));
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
    /// loses activation, which forgets the keys down; Enter comes up in
    /// another app, so no key-up arrives; the window becomes active again.
    /// The toggle still waits: deactivation doesn't end it. The first fresh
    /// press does, and a fresh Space switches the toggle, once.
    #[gpui_kit::test]
    fn a_fresh_press_after_the_held_key_came_up_in_another_app_switches_once(
        cx: &mut TestAppContext,
    ) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_enter_held(cx);

        cx.deactivate_window();
        assert!(
            keys_down(cx).is_empty(),
            "deactivation forgets the keys down"
        );
        activate(cx);
        assert_eq!(
            focused_guard(cx),
            Some(KeyGuard::Opening(stroke("enter"))),
            "and leaves the wait"
        );
        tap("space", cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "the first Space switches it once"
        );
    }

    /// David's N1-a: Enter goes down and, held, moves focus to the toggle;
    /// the window loses activation, forgetting the keys down, and comes back
    /// with Enter still down. Its repeats (`is_held`) aren't fresh, and its
    /// release is the awaited key-up, so neither switches the toggle. A
    /// fresh Space then does, once.
    #[gpui_kit::test]
    fn a_key_held_across_deactivation_stays_waited_for(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_enter_held(cx);

        cx.deactivate_window();
        assert!(
            keys_down(cx).is_empty(),
            "deactivation forgets the keys down"
        );
        activate(cx);
        for _ in 0..2 {
            key_down("enter", true, cx);
            redraw(cx);
        }
        assert_eq!(
            focused_guard(cx),
            Some(KeyGuard::Opening(stroke("enter"))),
            "repeats don't end the wait"
        );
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

    /// SLI-189 (David's T2): as above, but the held Enter's repeats arrive
    /// with `is_held` unset, as X11 sends them. They still aren't a fresh
    /// press, so neither they nor Enter's release switch the toggle. Today
    /// deactivation forgets the keys down, so the first such repeat is new
    /// to `PressedKeys` and reads as a fresh Enter: it arms the guard, and
    /// the release switches the toggle.
    #[gpui_kit::test]
    #[ignore = "SLI-189: on X11 a repeat arrives with is_held false; after deactivation forgets the keys down it reads as a fresh press"]
    fn a_key_held_across_deactivation_with_unheld_repeats_stays_waited_for(
        cx: &mut TestAppContext,
    ) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_enter_held(cx);

        cx.deactivate_window();
        assert!(
            keys_down(cx).is_empty(),
            "deactivation forgets the keys down"
        );
        activate(cx);
        for _ in 0..2 {
            key_down("enter", false, cx);
            redraw(cx);
        }
        assert_eq!(
            focused_guard(cx),
            Some(KeyGuard::Opening(stroke("enter"))),
            "repeats don't end the wait"
        );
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

    /// Space goes down on the focused toggle, arming it; the window loses
    /// activation and gets it back with Space still held (a repeat comes
    /// meanwhile); then Space comes up in Orre. That switches the toggle
    /// exactly once. Intended (Aris's ruling): a press held across losing
    /// activation is still one deliberate press on that toggle, begun while
    /// it had focus. This is the `Armed` path: deactivation forgets the keys
    /// down but leaves the guard armed. It isn't `Opening`, which only focus
    /// arriving with a key already down starts.
    #[gpui_kit::test]
    fn a_press_held_across_losing_activation_switches_once(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        tap("tab", cx);
        assert_eq!(focused_guard(cx), Some(KeyGuard::Idle));

        key_down("space", false, cx);
        redraw(cx);
        assert_eq!(focused_guard(cx), Some(KeyGuard::Armed), "Space arms it");

        cx.deactivate_window();
        assert!(
            keys_down(cx).is_empty(),
            "deactivation forgets the keys down"
        );
        activate(cx);
        assert_eq!(
            focused_guard(cx),
            Some(KeyGuard::Armed),
            "and leaves it armed"
        );
        key_down("space", true, cx);
        redraw(cx);
        assert_eq!(on(&pair, cx), [false, false], "nothing switches it yet");

        key_up("space", cx);
        redraw(cx);
        assert_eq!(
            on(&pair, cx),
            [true, false],
            "Space's release switches it once"
        );
    }

    /// Space goes down and, held, moves focus to the toggle; the window
    /// loses activation, Space comes up in another app, and the window comes
    /// back. One fresh Space, down and up, switches the toggle exactly once:
    /// the fresh press of the awaited key ends the wait and arms it.
    #[gpui_kit::test]
    fn a_fresh_press_of_the_awaited_key_switches_once(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_held("space", cx);
        assert_eq!(focused_guard(cx), Some(KeyGuard::Opening(stroke("space"))));

        cx.deactivate_window();
        activate(cx);
        tap("space", cx);
        assert_eq!(on(&pair, cx), [true, false], "one fresh Space, one switch");
    }

    /// As above, but the fresh press is another key: `a` ends the wait
    /// without switching, and the next Space tap switches it, once.
    #[gpui_kit::test]
    fn a_fresh_press_of_another_key_ends_the_wait(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_held("space", cx);
        cx.deactivate_window();
        activate(cx);

        tap("a", cx);
        assert_eq!(on(&pair, cx), [false, false], "`a` doesn't switch it");
        assert_eq!(focused_guard(cx), Some(KeyGuard::Idle), "it ends the wait");
        tap("space", cx);
        assert_eq!(on(&pair, cx), [true, false], "a Space then switches it");
    }

    /// As above, but the other key is Enter: a fresh Enter ends the wait and
    /// arms the toggle, so it switches it, once.
    #[gpui_kit::test]
    fn a_fresh_enter_ends_a_wait_for_space_and_switches_once(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair(cx);
        let cx = &mut cx;
        activate(cx);
        arrive_with_held("space", cx);
        cx.deactivate_window();
        activate(cx);

        tap("enter", cx);
        assert_eq!(on(&pair, cx), [true, false], "one fresh Enter, one switch");
    }

    /// David's N1-b: a key goes down in a window with no toggle drawn, and
    /// the window loses activation before its key-up. Deactivation forgets
    /// it all the same, app-wide, so a toggle drawn and focused after
    /// doesn't wait for it: the first fresh Space switches it.
    #[gpui_kit::test]
    fn deactivation_forgets_keys_down_with_no_toggle_drawn(cx: &mut TestAppContext) {
        let (pair, mut cx) = open_pair_with(false, cx);
        let cx = &mut cx;
        activate(cx);
        key_down("a", false, cx);
        redraw(cx);
        assert_eq!(keys_down(cx), [stroke("a")]);

        cx.deactivate_window();
        assert!(
            keys_down(cx).is_empty(),
            "deactivation forgets the keys down with no toggle drawn"
        );
        activate(cx);
        cx.update(|_, cx| {
            pair.update(cx, |pair, cx| {
                pair.toggles = true;
                cx.notify();
            });
        });
        redraw(cx);
        focus_next(cx);
        assert_eq!(focused_guard(cx), Some(KeyGuard::Idle), "no stale wait");
        tap("space", cx);
        assert_eq!(on(&pair, cx), [true, false], "the first Space switches it");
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
    /// the first stop: the root's `release_key` steps every toggle's guard
    /// on it, which ends the wait, and the first fresh Space switches it
    /// once.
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

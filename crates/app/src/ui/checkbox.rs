//! 0.2's checkbox (SLI-200, Pablo's ruling on the issue): the Ledger and
//! review "select box", for a choice a dialog's primary will apply
//! (`docs/DESIGN.md` → "Choices").
//!
//! A 16×16 box, `radius-sm`, 8px before its label. Unchecked: transparent
//! with an inset 1.5px `indicator` edge; hovered `surface-hover`. Checked:
//! `accent`, no edge, with a 12px `on-accent` check at stroke 2; hovered
//! `accent-hover`, pressed `accent-pressed`. Keyboard focus draws the
//! `accent-text` ring outside the box: 2px, 2px out. Disabled fades the row
//! to `opacity-disabled` and drops the hover. The row is 30px: the box, then
//! the label in `ink` 13/16, and a hint after " · " in `muted`. The whole
//! row (box and label) is the hit area.
//!
//! Custom, on the unstyled `gpui-base` checkbox, which owns the checkbox
//! role, the checked state for assistive tech, Tab focus and Space/Enter
//! activation. A keyboard click switches it only after a fresh press, as a
//! [`Toggle`](super::toggle::Toggle) does: it shares the toggle's guard
//! (`GuardedKeys`), so focus that arrives while a key is down waits for
//! that key's release or a fresh press.
//!
//! Not drawn by Pablo, so not built: a pressed unchecked box (it keeps its
//! hover fill), and an indeterminate state.

use std::ops::Range;

use gpui_kit::base::CheckboxState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, FocusHandle, HighlightStyle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, Window, div, px, svg,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::shadow::Shadow;
use crate::theme::tokens::v0_2;
use crate::ui::text::TextRoleExt as _;
use crate::ui::toggle::GuardedKeys;

type Change = Box<dyn Fn(&bool, &mut Window, &mut App)>;

/// The group a row's box reads hover and press from: the row is the hit
/// area, so hovering the label lights the box.
const GROUP: &str = "orre-checkbox-v0-2";

/// The box's side, 16px.
const BOX: Pixels = v0_2::size::ICON;
/// The box's corners, `radius-sm`.
const BOX_RADIUS: Pixels = v0_2::radius::SM;
/// The box to its label, 8px.
const GAP: Pixels = v0_2::spacing::S2;
/// The row's height, 30px.
const ROW: Pixels = v0_2::size::CONTROL;
/// The check mark's side, 12px.
const MARK: Pixels = v0_2::spacing::S3;
/// The keyboard focus ring: `accent-text`, outside the box (2px, 2px out:
/// `0 0 0 2px surface, 0 0 0 4px accent-text`).
const RING: (Rgba, FocusRingPlacement) = (v0_2::color::ACCENT_TEXT, FocusRingPlacement::Outside);

/// `inset 0 0 0 1.5px indicator`: an unchecked box's edge.
const EDGE: Shadow = Shadow {
    offset_y: px(0.),
    blur: px(0.),
    spread: px(1.5),
    color: v0_2::color::INDICATOR,
    inset: true,
};

/// The check mark: [`Glyph::Check`](super::icon::Glyph::Check)'s path at
/// Pablo's stroke 2 (the glyph's is 1.3).
const MARK_SVG: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
    r#"<path d="M2.5 6.25L5 8.75L9.5 3.75"/></svg>"#
);

/// Debug selector of the box, for `debug_bounds` in tests.
const BOX_SELECTOR: &str = "orre-checkbox-box";

/// What the box draws, checked or not.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    /// The resting fill; `None` is transparent.
    fill: Option<Rgba>,
    /// The fill while the row is hovered.
    hover: Rgba,
    /// The fill while the row is pressed, if it changes.
    pressed: Option<Rgba>,
    /// The inset edge.
    edge: Option<Shadow>,
    /// The check mark's colour, if it's drawn.
    mark: Option<Rgba>,
}

/// The box's look, `checked` or not (see the module docs).
fn look(checked: bool) -> Look {
    if checked {
        Look {
            fill: Some(v0_2::color::ACCENT),
            hover: v0_2::color::ACCENT_HOVER,
            pressed: Some(v0_2::color::ACCENT_PRESSED),
            edge: None,
            mark: Some(v0_2::color::ON_ACCENT),
        }
    } else {
        Look {
            fill: None,
            hover: v0_2::color::SURFACE_HOVER,
            pressed: None,
            edge: Some(EDGE),
            mark: None,
        }
    }
}

/// A checkbox row: checked or not, controlled by its owner.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    checked: bool,
    label: SharedString,
    hint: Option<SharedString>,
    disabled: bool,
    focus: Option<FocusHandle>,
    on_change: Option<Change>,
}

impl Checkbox {
    /// A row with the element id `id`, showing `checked`, named `label`
    /// (drawn after the box, and its accessible name).
    pub fn new(id: impl Into<ElementId>, checked: bool, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            checked,
            label: label.into(),
            hint: None,
            disabled: false,
            focus: None,
            on_change: None,
        }
    }

    /// Adds `hint` after the label, after " · ", in `muted`.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Shows the row faded to `opacity-disabled`, ignoring input.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs `handler` with the new value when the box is switched (a
    /// `cx.listener` fits). The owner shows it by passing it back.
    pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Takes focus through `focus`, the owner's, so the owner can focus it.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

/// The row's text: the label, then " · " and the hint; and the part drawn
/// in `muted` (the " · " and the hint).
fn label_text(label: &str, hint: Option<&str>) -> (String, Option<Range<usize>>) {
    match hint {
        Some(hint) => {
            let text = format!("{label} · {hint}");
            let muted = label.len()..text.len();
            (text, Some(muted))
        }
        None => (label.to_owned(), None),
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let keys = GuardedKeys::new(&self.id, self.focus, window, cx);
        let focus = keys.focus.clone();
        let look = look(self.checked);
        let enabled = !self.disabled;
        let mark = look.mark.map(|color| {
            svg()
                .data(MARK_SVG.as_bytes())
                .flex_none()
                .size(MARK)
                .text_color(color)
        });
        let (ring, placement) = RING;
        let (text, muted) = label_text(&self.label, self.hint.as_deref());
        let muted = muted.map(|range| {
            let style = HighlightStyle {
                color: Some(v0_2::color::MUTED.into()),
                ..HighlightStyle::default()
            };
            (range, style)
        });
        let indicator = div()
            .id(ElementId::Name(format!("{}-box", self.id).into()))
            .when(cfg!(test), |this| {
                this.debug_selector(|| BOX_SELECTOR.into())
            })
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(BOX)
            .rounded(BOX_RADIUS)
            .when_some(look.fill, |this, fill| this.bg(fill))
            .when_some(look.edge, |this, edge| this.shadow(vec![edge.box_shadow()]))
            .when(enabled, |this| {
                this.group_hover(GROUP, move |style| style.bg(look.hover))
                    .when_some(look.pressed, |this, pressed| {
                        this.group_active(GROUP, move |style| style.bg(pressed))
                    })
            })
            .children(mark)
            .focus_visible_ring_in(&focus, ring, placement, window);
        let row = gpui_kit::base::Checkbox::new(self.id)
            .checked(self.checked)
            .disabled(self.disabled)
            .accessibility_label(self.label.clone())
            .track_focus(&focus)
            .group(GROUP)
            .flex()
            .flex_none()
            .items_center()
            .gap(GAP)
            .h(ROW)
            .when(self.disabled, |this| this.opacity(v0_2::opacity::DISABLED))
            .when_some(self.on_change, |this, handler| {
                let keys = keys.clone();
                this.on_change(move |next, event, window, cx| {
                    // A mouse click switches whatever the guard says.
                    if keys.clicked(event.is_keyboard(), cx) {
                        handler(&(next == CheckboxState::Checked), window, cx)
                    }
                })
            })
            .child(indicator)
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_role(v0_2::typography::LABEL)
                    .text_color(v0_2::color::INK)
                    .child(StyledText::new(text).with_highlights(muted)),
            );
        // The guard's key listeners sit on an ancestor of the focused row,
        // as on a toggle.
        div()
            .flex()
            .on_key_down(keys.on_key_down())
            .on_key_up(keys.on_key_up())
            .child(row)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Bounds, Context, Entity, KeyDownEvent, KeyUpEvent, Keystroke,
        PlatformInput, Render, TestAppContext, VisualTestContext, WindowOptions, point,
    };

    use super::*;
    use crate::theme::focus::RING_SELECTOR;
    use crate::ui::toggle::{press_key, release_key, watch_window_activation};

    #[test]
    fn the_box_follows_pablos_spec() {
        assert_eq!(BOX, px(16.));
        assert_eq!(BOX_RADIUS, px(4.));
        assert_eq!(GAP, px(8.));
        assert_eq!(ROW, px(30.));
        assert_eq!(MARK, px(12.));
        assert!(MARK_SVG.contains(r#"stroke-width="2""#));

        // Unchecked: transparent, an inset 1.5px `indicator` edge, hover
        // `surface-hover`, nothing else on press, no mark.
        let unchecked = look(false);
        assert_eq!(unchecked.fill, None);
        assert_eq!(
            unchecked.edge,
            Some(Shadow {
                offset_y: px(0.),
                blur: px(0.),
                spread: px(1.5),
                color: v0_2::color::INDICATOR,
                inset: true,
            })
        );
        assert_eq!(unchecked.hover, v0_2::color::SURFACE_HOVER);
        assert_eq!(unchecked.pressed, None);
        assert_eq!(unchecked.mark, None);

        // Checked: `accent`, no edge, hover `accent-hover`, pressed
        // `accent-pressed`, an `on-accent` mark.
        let checked = look(true);
        assert_eq!(checked.fill, Some(v0_2::color::ACCENT));
        assert_eq!(checked.edge, None);
        assert_eq!(checked.hover, v0_2::color::ACCENT_HOVER);
        assert_eq!(checked.pressed, Some(v0_2::color::ACCENT_PRESSED));
        assert_eq!(checked.mark, Some(v0_2::color::ON_ACCENT));

        // Focused: `accent-text`, outside. Disabled: 40%.
        assert_eq!(
            RING,
            (v0_2::color::ACCENT_TEXT, FocusRingPlacement::Outside)
        );
        assert_eq!(v0_2::opacity::DISABLED, 0.4);
    }

    #[test]
    fn the_hint_follows_the_label_in_muted() {
        let (text, muted) = label_text("Excluded transactions", Some("with their reason"));
        assert_eq!(text, "Excluded transactions · with their reason");
        assert_eq!(&text[muted.expect("a muted hint")], " · with their reason");
        assert_eq!(label_text("Notes", None), ("Notes".to_owned(), None));
    }

    /// A focusable stop, then an enabled checkbox ("first") and a disabled
    /// one ("second").
    struct Boxes {
        start: FocusHandle,
        checked: [bool; 2],
    }

    impl Render for Boxes {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            // As the shell's root does.
            watch_window_activation(window, cx);
            let wired = |checkbox: Checkbox, index: usize| {
                checkbox.on_change(cx.listener(move |this: &mut Self, on: &bool, _, cx| {
                    this.checked[index] = *on;
                    cx.notify();
                }))
            };
            div()
                .capture_key_down(press_key)
                .capture_key_up(release_key)
                .p(px(8.))
                .flex()
                .flex_col()
                .child(div().track_focus(&self.start).size(px(8.)))
                .child(wired(
                    Checkbox::new("first", self.checked[0], "Excluded transactions")
                        .hint("with their reason"),
                    0,
                ))
                .child(wired(
                    Checkbox::new("second", self.checked[1], "Notes and tags").disabled(true),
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

    /// [`Boxes`] in a window with the Base `Root`, which binds Tab, focus on
    /// its first stop.
    fn open(cx: &mut TestAppContext) -> (Entity<Boxes>, VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::component::install(cx);
        });
        let (window, boxes) = cx
            .update(|cx| {
                gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
                    cx.new(|cx| Boxes {
                        start: cx.focus_handle().tab_stop(true),
                        checked: [false; 2],
                    })
                })
            })
            .expect("open test window");
        let mut cx = VisualTestContext::from_window(window, cx);
        redraw(&mut cx);
        cx.update(|window, cx| {
            let start = boxes.read(cx).start.clone();
            start.focus(window, cx);
        });
        redraw(&mut cx);
        (boxes, cx)
    }

    fn checked(boxes: &Entity<Boxes>, cx: &mut VisualTestContext) -> [bool; 2] {
        cx.update(|_, cx| boxes.read(cx).checked)
    }

    /// Tabbed to, Space and Enter each switch it once.
    #[gpui_kit::test]
    fn space_and_enter_each_switch_it_once(cx: &mut TestAppContext) {
        let (boxes, mut cx) = open(cx);
        let cx = &mut cx;

        tap("tab", cx);
        tap("space", cx);
        assert_eq!(checked(&boxes, cx), [true, false], "Space checks it");
        tap("enter", cx);
        assert_eq!(checked(&boxes, cx), [false, false], "Enter unchecks it");
        tap("space", cx);
        assert_eq!(checked(&boxes, cx), [true, false], "once per press");
    }

    /// SLI-157's guard: Enter goes down on the first stop and, held, focus
    /// moves on to the checkbox. Its repeats and release don't switch it;
    /// the next fresh press does, once.
    #[gpui_kit::test]
    fn focus_arriving_with_a_key_held_waits_for_a_fresh_press(cx: &mut TestAppContext) {
        let (boxes, mut cx) = open(cx);
        let cx = &mut cx;

        key_down("enter", false, cx);
        redraw(cx);
        cx.update(|window, cx| window.focus_next(cx));
        redraw(cx);
        for is_held in [true, false] {
            key_down("enter", is_held, cx);
            redraw(cx);
        }
        key_up("enter", cx);
        redraw(cx);
        assert_eq!(
            checked(&boxes, cx),
            [false, false],
            "the held Enter never counts"
        );

        tap("enter", cx);
        assert_eq!(
            checked(&boxes, cx),
            [true, false],
            "a fresh press switches it once"
        );
    }

    /// The whole row is the hit area: its middle and the end of its label
    /// switch it, as the box does.
    #[gpui_kit::test]
    fn a_click_anywhere_on_the_row_switches_it(cx: &mut TestAppContext) {
        let (boxes, mut cx) = open(cx);
        let cx = &mut cx;

        cx.update(|window, cx| window.click("first", cx));
        redraw(cx);
        assert_eq!(checked(&boxes, cx), [true, false], "the row's middle");

        let row = cx.update(|window, _| window.find("first").bounds());
        let end = point(row.size.width - px(2.), row.size.height / 2.);
        cx.update(|window, cx| window.click_at("first", end, cx));
        redraw(cx);
        assert_eq!(checked(&boxes, cx), [false, false], "the label's end");

        let mark = point(BOX / 2., row.size.height / 2.);
        cx.update(|window, cx| window.click_at("first", mark, cx));
        redraw(cx);
        assert_eq!(checked(&boxes, cx), [true, false], "the box");
    }

    /// A disabled checkbox ignores clicks and isn't a Tab stop. (Space and
    /// Enter then each switch the enabled one, an even number of times.)
    #[gpui_kit::test]
    fn a_disabled_checkbox_is_inert(cx: &mut TestAppContext) {
        let (boxes, mut cx) = open(cx);
        let cx = &mut cx;

        cx.update(|window, cx| window.click("second", cx));
        redraw(cx);
        assert_eq!(checked(&boxes, cx), [false, false], "a click");

        // Tab passes it by, so Space and Enter never reach it.
        for _ in 0..3 {
            tap("tab", cx);
            tap("space", cx);
            tap("enter", cx);
        }
        assert!(!checked(&boxes, cx)[1], "Space and Enter");
    }

    /// Keyboard focus rings the box, 2px out and 2px wide; pointer focus
    /// doesn't.
    #[gpui_kit::test]
    fn keyboard_focus_rings_the_box_and_pointer_focus_doesnt(cx: &mut TestAppContext) {
        let (_, mut cx) = open(cx);
        let cx = &mut cx;
        cx.simulate_scale_factor_change(1.);
        redraw(cx);

        tap("tab", cx);
        let ring = cx
            .debug_bounds(RING_SELECTOR)
            .expect("keyboard focus draws the ring");
        // Both checkboxes draw a box under the same selector, so the first
        // one's is found from its row: vertically centred, at the start.
        let row = cx.update(|window, _| window.find("first").bounds());
        let out = px(4.);
        let side = BOX + out * 2.;
        assert_eq!(
            ring,
            Bounds::new(
                point(
                    row.left() - out,
                    row.top() + (row.size.height - BOX) / 2. - out
                ),
                gpui_kit::size(side, side),
            )
        );
        assert!(cx.debug_bounds(BOX_SELECTOR).is_some(), "the box is drawn");

        cx.update(|window, cx| window.click("first", cx));
        redraw(cx);
        assert!(cx.debug_bounds(RING_SELECTOR).is_none(), "a click: no ring");
    }
}

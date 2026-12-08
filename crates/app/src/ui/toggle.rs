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

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::{color, opacity, radius, size, spacing, v0_2};

type Change = Box<dyn Fn(&bool, &mut Window, &mut App)>;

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
        let focus = self.focus.unwrap_or_else(|| {
            window
                .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone()
        });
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
                this.on_change(move |next, _, window, cx| handler(&next, window, cx))
            })
            .child(knob);
        // The ring's corners follow the wrapper's, concentric with the track.
        div()
            .flex()
            .flex_none()
            .rounded(if accent { height } else { radius::SURFACE })
            .child(switch)
            .focus_visible_ring(&focus, FocusRingPlacement::Outside, window)
    }
}

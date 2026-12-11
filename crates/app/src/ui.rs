//! Orre's own controls: stock `gpui-component` elements wrapped, or built
//! from `div`, with every visible value taken from [`crate::theme::tokens`].
//!
//! [`crate::theme`] holds the values (tokens, the stock theme map, the focus
//! ring); this module holds the elements that use them. `docs/DESIGN.md` →
//! "Implementing in GPUI" → "Stock components" lists which components are
//! wrapped here and which are custom. Lives in the root crate until the M1
//! workspace split, then moves to `crates/app` with the theme.

pub mod agent_card;
pub mod agent_suggestion;
pub mod badge;
pub mod bulk_action_bar;
pub mod button;
pub mod chart;
pub mod checkbox;
#[cfg(any(test, feature = "dev-driver"))]
pub mod describe;
pub mod dialog;
pub mod empty_state;
pub mod field;
pub mod icon;
pub mod income_chart;
pub mod inspector;
pub mod kbd;
pub mod keys;
pub mod ledger_row;
pub mod list;
pub mod list_row;
pub mod marker;
pub mod menu;
pub mod nav_item;
pub mod notification;
pub mod panel_cursor;
pub mod ranked_bars;
pub mod section_label;
pub mod segmented;
pub mod status_bar;
pub mod status_row;
pub mod tag;
pub mod text;
pub mod title_bar;
pub mod toggle;
pub mod tracked;
pub mod transaction_row;
pub mod undo_bar;

use gpui_kit::{Div, Pixels, Rgba, Styled as _, div};

use crate::theme::tokens::{color, opacity, size};

/// An interaction state drawn without the input that causes it.
///
/// For the showcase's state matrices (`orre --showcase`), which put every
/// state of a control side by side to compare with the Paper Components
/// artboard. Product UI never sets one: there the pointer and keyboard decide.
/// A previewed control still reacts to real input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewState {
    /// As if the pointer were over it.
    Hovered,
    /// As if it were being pressed.
    Pressed,
    /// As if it had keyboard focus: the focus ring shows.
    FocusVisible,
}

/// A vertical 1px rule `height` tall in `line`: between view tabs
/// (`hairline`, 14px), status bar items (`border-strong`, 12px) and the
/// bulk-action bar's groups (`border-strong`, 16px).
///
/// A filled box, not a border: GPUI paints nothing for a div whose only
/// extent is its own border.
pub fn separator(height: Pixels, line: Rgba) -> Div {
    div().flex_none().w(size::HAIRLINE).h(height).bg(line)
}

/// A row's muted text: `text-muted`, or `text-secondary` on a selected row,
/// where `text-muted` on the `iris-soft` fill falls under 4.5:1.
pub fn muted_for(selected: bool) -> Rgba {
    if selected {
        color::TEXT_SECONDARY
    } else {
        color::TEXT_MUTED
    }
}

/// `color` as it shows on a disabled control, faded to [`opacity::DISABLED`]
/// as one group over the opaque `surface` it sits on: what CSS, and so
/// Paper, paints for a disabled control.
///
/// GPUI's `opacity` isn't group opacity: it multiplies into each thing the
/// element draws, so a label drawn over the control's own fill blends with
/// the already-faded fill and loses contrast (`DESIGN.md` → "Rendering
/// findings (D2.6)"). A disabled control with content on a fill paints every
/// colour with this instead and draws opaque. The blend works on
/// sRGB-encoded values, as GPUI's renderer and a browser blend, so the
/// result is the pixel Paper shows.
pub fn faded(color: Rgba, surface: Rgba) -> Rgba {
    debug_assert!(
        surface.a >= 1.,
        "a disabled control fades over an opaque surface"
    );
    let alpha = color.a * opacity::DISABLED;
    let mix = |channel: f32, under: f32| channel * alpha + under * (1. - alpha);
    Rgba {
        r: mix(color.r, surface.r),
        g: mix(color.g, surface.g),
        b: mix(color.b, surface.b),
        a: 1.,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `color` as an 8-bit `#RRGGBB`, as a screen shows it.
    fn hex(color: Rgba) -> String {
        let byte = |channel: f32| (channel * 255.).round() as u8;
        format!(
            "#{:02X}{:02X}{:02X}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        )
    }

    #[test]
    fn faded_colours_are_the_css_group_composite() {
        // Paper's disabled neutral primary on `canvas` (button matrix `D4-0`,
        // colour-managed from its Display P3 export): `#6D6D70` fill,
        // `#141416` label. The fill's blue differs by one from P3 rounding.
        assert_eq!(hex(faded(color::TEXT, color::CANVAS)), "#6D6D6F");
        assert_eq!(hex(faded(color::ON_LIGHT, color::CANVAS)), "#141416");
        // A translucent colour fades by its own alpha times the group's:
        // `moldavite-soft` (12% moldavite) at 40% is 4.9% moldavite.
        assert_eq!(hex(faded(color::MOLDAVITE_SOFT, color::CANVAS)), "#1D201F");
        // Fading the surface over itself changes nothing.
        assert_eq!(hex(faded(color::CANVAS, color::CANVAS)), "#18181A");
    }

    /// `color` over the opaque `surface`, by its own alpha, blended on
    /// sRGB-encoded values as [`faded`] blends (without its group fade).
    pub(crate) fn over(color: Rgba, surface: Rgba) -> Rgba {
        let mix = |channel: f32, under: f32| channel * color.a + under * (1. - color.a);
        Rgba {
            r: mix(color.r, surface.r),
            g: mix(color.g, surface.g),
            b: mix(color.b, surface.b),
            a: 1.,
        }
    }

    /// WCAG 2 contrast ratio between two opaque colours.
    pub(crate) fn contrast(a: Rgba, b: Rgba) -> f32 {
        let luminance = |color: Rgba| {
            let linear = |channel: f32| {
                if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
        };
        let (light, dark) = (
            luminance(a).max(luminance(b)),
            luminance(a).min(luminance(b)),
        );
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn muted_text_reads_on_every_row_fill() {
        // Unselected rows rest on canvas (tables), chrome (side panels) or
        // float (dialogs, menus), or take the hover fill.
        for (surface, name) in [
            (color::CANVAS, "canvas"),
            (color::CHROME, "chrome"),
            (color::FLOAT, "float"),
            (color::HOVER, "hover"),
        ] {
            let rest = contrast(muted_for(false), surface);
            assert!(rest >= 4.5, "unselected on {name}: {rest:.2}:1");
        }

        // Selected: `iris-soft` over the surface the row sits on (over a
        // hovered row only in theory: no row draws both), or a menu's chosen
        // option, `hover` over the menu's `float`.
        let iris = |surface: Rgba| over(color::IRIS_SOFT, surface);
        let selected_hover = iris(color::HOVER);
        let dialog = iris(color::FLOAT);
        let menu = over(color::HOVER, color::FLOAT);
        assert_eq!(hex(selected_hover), "#333141");
        assert_eq!(hex(dialog), "#22212F");
        assert_eq!(hex(menu), "#26262A");
        for (fill, name) in [
            (iris(color::CANVAS), "iris-soft over canvas"),
            (iris(color::CHROME), "iris-soft over chrome"),
            (selected_hover, "iris-soft over hover"),
            (dialog, "iris-soft over float"),
            (menu, "hover over float"),
        ] {
            let selected = contrast(muted_for(true), fill);
            assert!(selected >= 4.5, "selected on {name}: {selected:.2}:1");
        }
    }

    #[test]
    fn the_switch_track_reads_on_a_selected_row() {
        // SLI-187: a selected client row's switch draws its on-track in
        // `accent` over `iris-soft` composited on `canvas`.
        let selected = over(color::IRIS_SOFT, color::CANVAS);
        assert_eq!(hex(selected), "#262533");
        let track = contrast(crate::theme::tokens::v0_2::color::ACCENT, selected);
        assert!(track >= 3.0, "accent track on a selected row: {track:.2}:1");
    }

    #[test]
    fn an_undone_change_reads_in_every_state() {
        // SLI-96: an undone history row's text is `muted_for(selected)`, and
        // its "Undone" tag `text-secondary` in every state, on canvas, the
        // selected fill, and in theory the selected fill over a hovered row.
        let selected_hover = over(color::IRIS_SOFT, color::HOVER);
        assert_eq!(hex(selected_hover), "#333141");
        for (selected, fill, name) in [
            (false, color::CANVAS, "canvas"),
            (
                true,
                over(color::IRIS_SOFT, color::CANVAS),
                "iris-soft over canvas",
            ),
            (true, selected_hover, "iris-soft over hover"),
        ] {
            let text = contrast(muted_for(selected), fill);
            assert!(text >= 4.5, "undone text on {name}: {text:.2}:1");
            let tag = contrast(color::TEXT_SECONDARY, fill);
            assert!(tag >= 4.5, "the tag on {name}: {tag:.2}:1");
        }
    }
}

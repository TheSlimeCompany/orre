//! Design tokens from `docs/DESIGN.md` as typed GPUI values.
//!
//! This is the only place in the app where colour, size, and duration literals
//! may appear. Everything else references these constants by name.
//!
//! Two kinds of values live here:
//!
//! - **Exported tokens**: the tokens in `design/tokens.json` /
//!   `design/tokens.css`, exported from the Orre Paper file. Each constant's
//!   docs start with its CSS custom property (`--color-text-muted` →
//!   [`color::TEXT_MUTED`], `--spacing-2` → [`spacing::S2`]). A test checks every
//!   exported token against its constant, so a re-export that adds, removes or
//!   changes a token fails the build until this module follows.
//! - **Code-only values**: things Paper has no token type for (motion, shadows,
//!   border and ring widths, the minimum window size) and values derived from
//!   tokens ([`color::CHART`]). `DESIGN.md` is their source.
//!
//! The 0.2 system sits beside these in [`v0_2`], pinned to `design/0.2/` the
//! same way, until the cleanup ticket removes 0.1.

use std::time::Duration;

use gpui_kit::{BoxShadow, FontWeight, Pixels, Rgba, point, px};

/// `#RRGGBB` as an opaque colour.
const fn opaque(rgb: u32) -> Rgba {
    translucent((rgb << 8) | 0xFF)
}

/// `#RRGGBBAA` as a colour with alpha.
const fn translucent(rgba: u32) -> Rgba {
    let [r, g, b, a] = rgba.to_be_bytes();
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

/// Colour tokens.
///
/// Two accents carry one meaning each: [`IRIS`](color::IRIS) is selection, focus, and
/// "you are here"; [`MOLDAVITE`](color::MOLDAVITE) is the AI agent. Everything else is
/// greyscale. Colour never carries the sign of an amount.
pub mod color {
    use super::{Rgba, opaque, translucent};

    // Surfaces, text and the two accents.
    /// `--color-chrome`: title bar, side panels, inspector (the app frame).
    pub const CHROME: Rgba = opaque(0x0F0F10);
    /// `--color-canvas`: main content area (the "work" surface).
    pub const CANVAS: Rgba = opaque(0x18181A);
    /// `--color-raised`: raised surface on canvas.
    pub const RAISED: Rgba = opaque(0x1A1A1C);
    /// `--color-field`: inputs, selects, segmented-control tracks, command bar,
    /// loading skeletons.
    pub const FIELD: Rgba = opaque(0x1F1F22);
    /// `--color-hover`: hovered/current row or tab; kbd background; tooltip fill.
    pub const HOVER: Rgba = opaque(0x26262A);
    /// `--color-hairline`: 1px dividers and panel borders; chart gridlines.
    pub const HAIRLINE: Rgba = opaque(0x232326);
    /// `--color-text`: primary text and icons; amounts.
    pub const TEXT: Rgba = opaque(0xEDEDEF);
    /// `--color-text-muted`: secondary text, labels, inactive tabs, default
    /// icons, chart axis labels.
    pub const TEXT_MUTED: Rgba = opaque(0x8E8E93);
    /// `--color-text-faint`: tertiary text, counts, field prefixes.
    ///
    /// 2.7:1 on canvas, which fails WCAG for text: use it only for decorative
    /// or redundant information, never for something the user needs to read.
    pub const TEXT_FAINT: Rgba = opaque(0x5C5C61);
    /// `--color-iris`: selection outline, selected-row bar, focus ring,
    /// unread dot (7.5:1 on canvas).
    pub const IRIS: Rgba = opaque(0xA5A0F0);
    /// `--color-iris-soft`: selected row background.
    ///
    /// Composited over `canvas` #18181A it is #262533, so the accent switch
    /// track on a selected row is 3.13:1 (SLI-187).
    pub const IRIS_SOFT: Rgba = translucent(0x988EFE1C);
    /// `--color-iris-hover`: iris hover tint.
    pub const IRIS_HOVER: Rgba = translucent(0x988EFE12);
    /// `--color-selection`: the text selection highlight (Pablo's ruling,
    /// SLI-157).
    pub const SELECTION: Rgba = translucent(0xA5A0F029);
    /// `--color-moldavite`: AI agent: primary agent buttons, agent name, live
    /// dots, agent progress.
    pub const MOLDAVITE: Rgba = opaque(0x7CC48A);
    /// `--color-moldavite-soft`: agent count badges.
    pub const MOLDAVITE_SOFT: Rgba = translucent(0x7CC48A1F);

    // Neutrals.

    /// `--color-text-secondary`: text one step below primary: list labels,
    /// chips, kbd glyphs, tooltip body, secondary icons.
    pub const TEXT_SECONDARY: Rgba = opaque(0xB4B4B9);
    /// `--color-text-strong`: text on outline buttons, empty-state titles,
    /// emphasized values; pressed neutral primary button; spending bars on
    /// the income chart.
    pub const TEXT_STRONG: Rgba = opaque(0xD6D6DA);
    /// `--color-icon-faint`: chevrons, sort indicators.
    pub const ICON_FAINT: Rgba = opaque(0x6E6E73);
    /// `--color-icon-disabled`: disabled icons.
    pub const ICON_DISABLED: Rgba = opaque(0x4A4A4F);
    /// `--color-float`: floating surfaces (toolbar, cards, popovers), status bar.
    pub const FLOAT: Rgba = opaque(0x141416);
    /// `--color-control-active`: active segment, active icon button, toggle
    /// track (off), pressed state.
    pub const CONTROL_ACTIVE: Rgba = opaque(0x2C2C30);
    /// `--color-border`: borders on floating surfaces and chips; neutral
    /// progress track.
    pub const BORDER: Rgba = opaque(0x2A2A2E);
    /// `--color-border-strong`: outline-button borders, dashed empty states,
    /// inline separators, chart baseline.
    pub const BORDER_STRONG: Rgba = opaque(0x2E2E33);
    /// `--color-tooltip-border`: tooltip border, kbd inside tooltips.
    pub const TOOLTIP_BORDER: Rgba = opaque(0x333338);
    /// `--color-avatar`: neutral avatar fill.
    pub const AVATAR: Rgba = opaque(0x3A3A3F);
    /// `--color-on-light` (an alias of `--color-chrome`): text on the neutral
    /// primary button.
    pub const ON_LIGHT: Rgba = CHROME;
    /// `--color-white`: selected-row labels, hovered neutral primary
    /// button.
    pub const WHITE: Rgba = opaque(0xFFFFFF);

    // Agent (moldavite) family.

    /// `--color-on-moldavite`: text on solid moldavite buttons.
    pub const ON_MOLDAVITE: Rgba = opaque(0x0E1710);
    /// `--color-moldavite-hover`: hovered agent primary button (text contrast
    /// 10.2:1).
    pub const MOLDAVITE_HOVER: Rgba = opaque(0x8FD09C);
    /// `--color-moldavite-pressed`: pressed agent primary button (text contrast
    /// 7.2:1).
    pub const MOLDAVITE_PRESSED: Rgba = opaque(0x6DB27B);
    /// `--color-moldavite-text`: agent text on dark ("Approve all", agent
    /// labels, AI-suggested categories).
    pub const MOLDAVITE_TEXT: Rgba = opaque(0xA9D9B2);
    /// `--color-moldavite-text-muted`: secondary text inside agent surfaces.
    pub const MOLDAVITE_TEXT_MUTED: Rgba = opaque(0x7E8A81);
    /// `--color-moldavite-text-faint`: timestamps inside agent surfaces.
    /// Non-essential text only (3.2:1).
    pub const MOLDAVITE_TEXT_FAINT: Rgba = opaque(0x5C6B60);
    /// `--color-moldavite-surface`: agent card fill.
    pub const MOLDAVITE_SURFACE: Rgba = opaque(0x111813);
    /// `--color-moldavite-surface-raised`: agent ghost button, hover on agent
    /// card rows, hovered agent outline button.
    pub const MOLDAVITE_SURFACE_RAISED: Rgba = opaque(0x162019);
    /// `--color-moldavite-well`: icon wells and agent avatar fill.
    pub const MOLDAVITE_WELL: Rgba = opaque(0x1B241D);
    /// `--color-moldavite-border`: agent card border.
    pub const MOLDAVITE_BORDER: Rgba = opaque(0x24352A);
    /// `--color-moldavite-border-strong`: agent outline button border.
    pub const MOLDAVITE_BORDER_STRONG: Rgba = opaque(0x2E4535);
    /// `--color-moldavite-track`: agent progress-bar track.
    pub const MOLDAVITE_TRACK: Rgba = opaque(0x22332A);

    // Status colours.

    /// `--color-danger`: danger text, icons, 6px dots, chart overage,
    /// destructive outline buttons (5.2:1 on canvas).
    pub const DANGER: Rgba = opaque(0xE5598E);
    /// `--color-danger-soft`: danger banner / row background.
    pub const DANGER_SOFT: Rgba = translucent(0xE5598E1F);
    /// `--color-on-danger`: text on a solid danger button (5.6:1 on danger).
    pub const ON_DANGER: Rgba = opaque(0x1A0B11);
    /// `--color-danger-hover`: hovered solid danger button ([`ON_DANGER`] text
    /// on it 6.7:1).
    pub const DANGER_HOVER: Rgba = opaque(0xED6F9B);
    /// `--color-danger-pressed`: pressed solid danger button ([`ON_DANGER`]
    /// text on it 4.5:1).
    pub const DANGER_PRESSED: Rgba = opaque(0xD04A7E);
    /// `--color-warning`: warning text, icons, dots, budget bars at 85% or more
    /// (10.3:1 on canvas).
    pub const WARNING: Rgba = opaque(0xE7C24A);
    /// `--color-warning-soft`: warning banner background.
    pub const WARNING_SOFT: Rgba = translucent(0xE7C24A1F);
    /// `--color-on-warning`: text on solid warning (rare; 10.7:1 on warning).
    pub const ON_WARNING: Rgba = opaque(0x1A1405);

    // Categorical chart palette.

    /// `--color-chart-1`: chart series 1 (13.2:1 on canvas).
    pub const CHART_1: Rgba = opaque(0xC1E3FC);
    /// `--color-chart-2`: chart series 2 (9.3:1 on canvas).
    pub const CHART_2: Rgba = opaque(0xFBA0CC);
    /// `--color-chart-3`: chart series 3, ochre (5.23:1 on canvas).
    pub const CHART_3: Rgba = opaque(0xAA8722);
    /// `--color-chart-4`: chart series 4 (5.7:1 on canvas).
    pub const CHART_4: Rgba = opaque(0x1AA0B9);
    /// `--color-chart-5`: chart series 5 (5.11:1 on canvas).
    pub const CHART_5: Rgba = opaque(0x6B88D0);
    /// `--color-chart-6`: chart series 6 (5.22:1 on canvas).
    pub const CHART_6: Rgba = opaque(0xBA74AC);
    /// The six categorical series in rank order. "Other" is not a seventh
    /// colour: draw it as a 1px [`TEXT_MUTED`] outline on [`FIELD`].
    pub const CHART: [Rgba; 6] = [CHART_1, CHART_2, CHART_3, CHART_4, CHART_5, CHART_6];
    /// `--color-chart-income-fill`: income bar fill on the monthly overview
    /// chart ([`TEXT_MUTED`] at 24% alpha, `#8E8E933D`).
    pub const CHART_INCOME_FILL: Rgba = translucent(0x8E8E933D);
    /// Code-only, showcase only: the 1px inset ring round a colour swatch
    /// (Paper Foundations `9-0`), so swatches as dark as `canvas` keep an
    /// edge. White at 12%.
    pub const SWATCH_RING: Rgba = translucent(0xFFFFFF1F);
}

/// Font families. Both are bundled with the app (SIL OFL 1.1).
pub mod font {
    /// `--font-ui`: Inter, for words.
    pub const UI: &str = "Inter";
    /// `--font-mono`: Geist Mono, for every amount, date, percentage, count,
    /// and shortcut.
    pub const MONO: &str = "Geist Mono";
}

/// Font sizes.
pub mod text {
    use super::{Pixels, px};

    /// `--text-2xs`: mono micro and badges: kbd glyphs, chart axis labels,
    /// selection labels.
    pub const MICRO: Pixels = px(10.);
    /// `--text-xs`: captions, section labels, mono values.
    pub const XS: Pixels = px(11.);
    /// `--text-sm`: body, buttons, mono amounts.
    pub const SM: Pixels = px(12.);
    /// `--text-md`: titles, reading body.
    pub const MD: Pixels = px(13.);
    /// `--text-lg`: reading headings.
    pub const LG: Pixels = px(15.);
    /// `--text-xl`: Overview "Income" and "Net" figures.
    pub const FIGURE: Pixels = px(20.);
    /// `--text-2xl`: display headings and the display figure.
    pub const DISPLAY: Pixels = px(32.);
}

/// Line heights. They snap to a 2px grid.
pub mod leading {
    use super::{Pixels, px};

    /// `--leading-micro`: paired with [`super::text::MICRO`].
    pub const MICRO: Pixels = px(12.);
    /// `--leading-caption`: paired with [`super::text::XS`].
    pub const CAPTION: Pixels = px(14.);
    /// `--leading-ui`: paired with [`super::text::SM`] and [`super::text::MD`].
    pub const UI: Pixels = px(16.);
    /// `--leading-reading`: reading type, 13/20 body and 15/20 headings.
    pub const READING: Pixels = px(20.);
    /// `--leading-figure`: paired with [`super::text::FIGURE`].
    pub const FIGURE: Pixels = px(24.);
    /// `--leading-display`: paired with [`super::text::DISPLAY`].
    pub const DISPLAY: Pixels = px(38.);
}

/// Font weights. All four exist as static Inter instances. Artboard specs from
/// the reference file that quote 550 mean [`MEDIUM`](weight::MEDIUM) and 650
/// mean [`STRONG`](weight::STRONG).
pub mod weight {
    use super::FontWeight;

    /// `--font-weight-regular`: body, captions, mono values and amounts.
    pub const REGULAR: FontWeight = FontWeight(400.);
    /// `--font-weight-medium`: emphasised body, outline buttons.
    pub const MEDIUM: FontWeight = FontWeight(500.);
    /// `--font-weight-strong`: titles, section labels, neutral primary button,
    /// display.
    pub const STRONG: FontWeight = FontWeight(600.);
    /// `--font-weight-bold`: badges, agent primary button.
    pub const BOLD: FontWeight = FontWeight(700.);
}

/// Letter spacing, in em.
///
/// GPUI's text style has no letter-spacing property, so these cannot be
/// applied yet. They are kept so the type roles stay complete.
pub mod tracking {
    /// `--tracking-tight`: titles, figures, the wordmark.
    pub const TIGHT: f32 = -0.01;
    /// `--tracking-caps`: uppercase section labels.
    pub const CAPS: f32 = 0.06;
    /// `--tracking-display`: display headings and the display figure.
    pub const DISPLAY: f32 = -0.025;
}

/// Spacing on the 4px grid. `Sn` is `--spacing-n` (`n × 4px`); half steps write
/// the `.` as `_` (`S1_5` is `--spacing-1_5`, 6px). Component geometry that Paper
/// also stores as `spacing` tokens lives in [`size`].
pub mod spacing {
    use super::{Pixels, px};

    /// `--spacing-0_5`: separator and toolbar gaps.
    pub const S0_5: Pixels = px(2.);
    /// `--spacing-1`.
    pub const S1: Pixels = px(4.);
    /// `--spacing-1_5`: tight icon + label pairs; list-section inline padding.
    pub const S1_5: Pixels = px(6.);
    /// `--spacing-2`.
    pub const S2: Pixels = px(8.);
    /// `--spacing-2_5`: tight icon + label pairs; list-section bottom padding.
    pub const S2_5: Pixels = px(10.);
    /// `--spacing-3`.
    pub const S3: Pixels = px(12.);
    /// `--spacing-3_5`: inspector section padding.
    pub const S3_5: Pixels = px(14.);
    /// `--spacing-4`.
    pub const S4: Pixels = px(16.);
    /// `--spacing-5`: nesting indent for pots under their parent account.
    pub const S5: Pixels = px(20.);
    /// `--spacing-6`: floating bulk-action bar offset above the bottom edge.
    pub const S6: Pixels = px(24.);
}

/// Corner radii.
pub mod radius {
    use super::{Pixels, px};

    /// `--radius-marker`: colour swatches and markers, chart bars, progress
    /// bars.
    pub const MARKER: Pixels = px(2.);
    /// `--radius-label`: iris measurement labels.
    pub const LABEL: Pixels = px(3.);
    /// `--radius-sm`: kbd, inner segments, tab close button, skeletons.
    pub const SM: Pixels = px(4.);
    /// `--radius-md`: rows, fields, tabs, icon buttons, outline buttons.
    pub const MD: Pixels = px(6.);
    /// `--radius-button`: primary buttons and the command bar.
    pub const BUTTON: Pixels = px(7.);
    /// `--radius-surface`: segmented track, tooltip, cards in panels, empty
    /// state, badges, toggle track.
    pub const SURFACE: Pixels = px(8.);
    /// `--radius-lg`: floating toolbar, agent card.
    pub const LG: Pixels = px(10.);
    /// `--radius-card`: cards.
    pub const CARD: Pixels = px(12.);
    /// `--radius-pill`: chips (28px pill).
    pub const PILL: Pixels = px(14.);
}

/// Fixed sizes: control heights, the app frame, and small component geometry.
///
/// Paper stores heights and geometry as `spacing` tokens and layout widths as
/// `container` tokens. Border and ring widths and the minimum window size have
/// no token type and are code-only.
pub mod size {
    use super::{Pixels, px};

    // Control heights.

    /// `--spacing-control-xs`: toggle, badges, kbd inside tooltips, agent-card
    /// icon wells.
    pub const CONTROL_XS: Pixels = px(16.);
    /// `--spacing-kbd`: kbd; tab close button.
    pub const KBD: Pixels = px(18.);
    /// `--spacing-control-sm`: small (outline) buttons.
    pub const CONTROL_SM: Pixels = px(24.);
    /// `--spacing-control-compact`: compact buttons, avatar.
    pub const CONTROL_COMPACT: Pixels = px(26.);
    /// `--spacing-control`: the default: rows, tabs, fields, icon buttons,
    /// chips.
    pub const CONTROL: Pixels = px(28.);
    /// `--spacing-control-lg`: primary buttons, segmented control.
    pub const CONTROL_LG: Pixels = px(30.);
    /// `--spacing-control-xl`: floating toolbar, agent ghost button.
    pub const CONTROL_XL: Pixels = px(36.);

    // App frame.

    /// `--spacing-title-bar`: title bar height.
    pub const TITLE_BAR: Pixels = px(40.);
    /// `--container-panel`: left panel width.
    pub const PANEL: Pixels = px(272.);
    /// `--container-inspector`: right inspector width.
    pub const INSPECTOR: Pixels = px(296.);
    /// `--spacing-status-bar`: status bar height.
    pub const STATUS_BAR: Pixels = px(28.);
    /// `--container-command-bar`: command bar width.
    pub const COMMAND_BAR: Pixels = px(340.);
    /// `--container-search-field`: transactions toolbar search field width.
    pub const SEARCH_FIELD: Pixels = px(240.);
    /// `--container-dialog`: short dialogs (a confirmation or a form of a few
    /// fields).
    pub const DIALOG: Pixels = px(440.);
    /// `--container-dialog-wide`: wide dialogs that pair a form with a preview
    /// (the Import dialog).
    pub const DIALOG_WIDE: Pixels = px(760.);
    /// `--container-reading`: the measure of reading text (a saved review).
    pub const READING_MEASURE: Pixels = px(560.);
    /// `--container-field-label`: inspector field-row label column.
    pub const FIELD_LABEL: Pixels = px(64.);
    /// `--container-field-date`: a typed date field (`17 Nov 2026`), wide
    /// enough for a two-digit day with room for the caret.
    pub const FIELD_DATE: Pixels = px(112.);
    /// `--container-column-category`: transactions table category column.
    pub const COLUMN_CATEGORY: Pixels = px(180.);
    /// `--container-column-account`: transactions table account column.
    pub const COLUMN_ACCOUNT: Pixels = px(140.);
    /// `--container-column-amount`: transactions table amount column (minimum).
    pub const COLUMN_AMOUNT: Pixels = px(96.);
    /// `--breakpoint-desktop`.
    pub const BREAKPOINT_DESKTOP: Pixels = px(1920.);
    /// Minimum window width.
    pub const WINDOW_MIN_WIDTH: Pixels = px(1280.);
    /// Minimum window height.
    pub const WINDOW_MIN_HEIGHT: Pixels = px(800.);

    // Component geometry.

    /// Dividers and borders.
    pub const HAIRLINE: Pixels = px(1.);
    /// Selection outline, underline-tab indicator, chart lines.
    pub const STROKE: Pixels = px(1.5);
    /// Focus ring width (focus-visible only).
    pub const FOCUS_RING: Pixels = px(2.);
    /// Focus ring gap outside the element; its radius is the element's + 2.
    pub const FOCUS_RING_OFFSET: Pixels = px(2.);
    /// `--spacing-progress`: progress bars and ranked-bar-list bars.
    pub const PROGRESS: Pixels = px(3.);
    /// `--spacing-dot`: status dots and chart hover points.
    pub const DOT: Pixels = px(6.);
    /// `--spacing-marker`: colour markers (tabs, category squares, chart
    /// legends); select chevron.
    pub const MARKER: Pixels = px(8.);
    /// `--spacing-toggle-knob`: toggle knob.
    pub const TOGGLE_KNOB: Pixels = px(12.);
    /// `--spacing-toggle-width`: toggle track width (its height is
    /// [`CONTROL_XS`]).
    pub const TOGGLE_WIDTH: Pixels = px(28.);
    /// `--spacing-icon-xs`: icon size.
    pub const ICON_XS: Pixels = px(10.);
    /// `--spacing-icon-sm`: icon size.
    pub const ICON_SM: Pixels = px(12.);
    /// `--spacing-icon-md`: icon size.
    pub const ICON_MD: Pixels = px(14.);
    /// `--spacing-icon-lg`: icon size.
    pub const ICON_LG: Pixels = px(16.);
}

/// Opacity.
pub mod opacity {
    /// `--opacity-muted`: muted elements; the low end of the skeleton pulse.
    pub const MUTED: f32 = 0.6;
    /// `--opacity-disabled`: disabled controls.
    pub const DISABLED: f32 = 0.4;
    /// `--opacity-area-fill`: chart area fill under a series line.
    pub const AREA_FILL: f32 = 0.08;
}

/// Motion. Paper has no motion token type, so these are code-only and
/// `DESIGN.md` is their source. With the OS reduced-motion setting, every
/// animation, opacity fades included, goes to zero: `gpui_kit::init` reads
/// the setting into `App::reduce_motion`, and GPUI and Base animations then
/// jump to their end state (repeating ones hold still).
pub mod motion {
    use super::Duration;

    /// `--motion-fast`: hover and pressed colour changes.
    pub const FAST: Duration = Duration::from_millis(90);
    /// `--motion-base`: toggles, segmented control, tooltip and popover in.
    pub const BASE: Duration = Duration::from_millis(150);
    /// `--motion-slow`: panels, inspector, sheets, the import dialog.
    pub const SLOW: Duration = Duration::from_millis(220);
    /// `--motion-chart`: chart data changes.
    pub const CHART: Duration = Duration::from_millis(320);
    /// Hover delay before a tooltip appears.
    pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
    /// One full skeleton pulse ([`super::opacity::MUTED`] ↔ 100%).
    pub const SKELETON_PULSE: Duration = Duration::from_millis(1200);

    /// A CSS `cubic-bezier(x1, y1, x2, y2)` timing curve.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct CubicBezier {
        pub x1: f32,
        pub y1: f32,
        pub x2: f32,
        pub y2: f32,
    }

    /// Entering and moving.
    pub const EASE_ENTER: CubicBezier = CubicBezier {
        x1: 0.2,
        y1: 0.,
        x2: 0.,
        y2: 1.,
    };
    /// Exits; run them for [`exit`] of the entering duration.
    pub const EASE_EXIT: CubicBezier = CubicBezier {
        x1: 0.4,
        y1: 0.,
        x2: 1.,
        y2: 1.,
    };

    /// The exit duration for an entering `duration`: two-thirds of it.
    pub const fn exit(duration: Duration) -> Duration {
        Duration::from_micros(duration.as_micros() as u64 * 2 / 3)
    }
}

/// Elevation. Flat by default; only floating things get shadow.
pub mod shadow {
    use super::{BoxShadow, Pixels, Rgba, point, px, translucent};

    /// One shadow layer, as CSS `box-shadow` would write it.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Shadow {
        pub offset_y: Pixels,
        /// The CSS blur radius. [`box_shadow`](Self::box_shadow) halves it
        /// for GPUI.
        pub blur: Pixels,
        pub spread: Pixels,
        pub color: Rgba,
        pub inset: bool,
    }

    impl Shadow {
        /// The layer as a GPUI shadow, for `Styled::shadow`.
        ///
        /// CSS draws a blur radius `b` as a Gaussian with σ = `b`/2; GPUI's
        /// shader takes `blur_radius` as σ itself. Passing the CSS value
        /// through would draw the shadow twice as soft, so it's halved here.
        pub fn box_shadow(self) -> BoxShadow {
            BoxShadow {
                color: self.color.into(),
                offset: point(px(0.), self.offset_y),
                blur_radius: self.blur / 2.,
                spread_radius: self.spread,
                inset: self.inset,
            }
        }
    }

    /// `inset 0 1px 0 #FFFFFF0A`: active segment in a segmented control.
    pub const INSET_HIGHLIGHT: Shadow = Shadow {
        offset_y: px(1.),
        blur: px(0.),
        spread: px(0.),
        color: translucent(0xFFFFFF0A),
        inset: true,
    };
    /// `inset 0 0 0 1px #FFFFFF1F`: colour swatches.
    pub const SWATCH_RING: Shadow = Shadow {
        offset_y: px(0.),
        blur: px(0.),
        spread: px(1.),
        color: translucent(0xFFFFFF1F),
        inset: true,
    };
    /// `0 6px 18px #00000066`: tooltips.
    pub const TOOLTIP: Shadow = Shadow {
        offset_y: px(6.),
        blur: px(18.),
        spread: px(0.),
        color: translucent(0x00000066),
        inset: false,
    };
    /// `0 8px 24px #00000073`: the floating bulk-action bar and popovers.
    pub const TOOLBAR: Shadow = Shadow {
        offset_y: px(8.),
        blur: px(24.),
        spread: px(0.),
        color: translucent(0x00000073),
        inset: false,
    };
    /// `0 10px 30px #00000080`: dialogs (D6.3) and the bottom tool dock.
    pub const DOCK: Shadow = Shadow {
        offset_y: px(10.),
        blur: px(30.),
        spread: px(0.),
        color: translucent(0x00000080),
        inset: false,
    };
}

/// Text roles from the type scale in `DESIGN.md`. Colour is not part of a role:
/// it depends on where the text sits.
pub mod typography {
    use super::{FontWeight, Pixels, font, leading, text, tracking, weight};

    /// One row of the type scale.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct TextRole {
        pub family: &'static str,
        pub size: Pixels,
        pub line_height: Pixels,
        pub weight: FontWeight,
        /// Letter spacing in em; see [`super::tracking`].
        pub tracking: f32,
        pub uppercase: bool,
    }

    const fn role(
        family: &'static str,
        size: Pixels,
        line_height: Pixels,
        weight: FontWeight,
        tracking: f32,
    ) -> TextRole {
        TextRole {
            family,
            size,
            line_height,
            weight,
            tracking,
            uppercase: false,
        }
    }

    /// 32/38 600: hero heading.
    pub const DISPLAY: TextRole = role(
        font::UI,
        text::DISPLAY,
        leading::DISPLAY,
        weight::STRONG,
        tracking::DISPLAY,
    );
    /// 32/38 mono 600: Overview "Spent" total; transaction amount in the
    /// inspector.
    pub const DISPLAY_FIGURE: TextRole = role(
        font::MONO,
        text::DISPLAY,
        leading::DISPLAY,
        weight::STRONG,
        tracking::DISPLAY,
    );
    /// 20/24 mono 600: Overview "Income" and "Net".
    pub const FIGURE: TextRole = role(
        font::MONO,
        text::FIGURE,
        leading::FIGURE,
        weight::STRONG,
        tracking::TIGHT,
    );
    /// 15/20 600: headings in saved AI reviews.
    pub const READING_HEADING: TextRole = role(
        font::UI,
        text::LG,
        leading::READING,
        weight::STRONG,
        tracking::TIGHT,
    );
    /// 13/20 400: body of saved AI reviews.
    pub const READING_BODY: TextRole =
        role(font::UI, text::MD, leading::READING, weight::REGULAR, 0.);
    /// 13/16 600: panel header, inspector title, wordmark.
    pub const TITLE: TextRole = role(
        font::UI,
        text::MD,
        leading::UI,
        weight::STRONG,
        tracking::TIGHT,
    );
    /// 13/16 600: card titles.
    pub const CARD_TITLE: TextRole = role(font::UI, text::MD, leading::UI, weight::STRONG, 0.);
    /// 12/16 600: inspector sections.
    pub const SECTION_TITLE: TextRole = role(font::UI, text::SM, leading::UI, weight::STRONG, 0.);
    /// 12/16 400: rows, tabs, labels. Active tabs and emphasis use
    /// [`weight::MEDIUM`].
    pub const BODY: TextRole = role(font::UI, text::SM, leading::UI, weight::REGULAR, 0.);
    /// 12/16 600: neutral primary button. Agent primary uses
    /// [`weight::BOLD`], outline buttons [`weight::MEDIUM`].
    pub const BUTTON: TextRole = role(font::UI, text::SM, leading::UI, weight::STRONG, 0.);
    /// 11/14 400: subtitles, status bar, small buttons.
    pub const CAPTION: TextRole = role(font::UI, text::XS, leading::CAPTION, weight::REGULAR, 0.);
    /// 11/14 600 +0.06em uppercase: "ACCOUNTS", table headers.
    pub const SECTION_LABEL: TextRole = TextRole {
        uppercase: true,
        ..role(
            font::UI,
            text::XS,
            leading::CAPTION,
            weight::STRONG,
            tracking::CAPS,
        )
    };
    /// 11/14 mono 400: dates, counts, balances in lists.
    pub const MONO_VALUE: TextRole =
        role(font::MONO, text::XS, leading::CAPTION, weight::REGULAR, 0.);
    /// 12/16 mono 400: amounts in tables.
    pub const MONO_AMOUNT: TextRole = role(font::MONO, text::SM, leading::UI, weight::REGULAR, 0.);
    /// 10/12 mono 400: kbd glyphs, chart axis labels. Selection labels use
    /// [`weight::STRONG`].
    pub const MONO_MICRO: TextRole =
        role(font::MONO, text::MICRO, leading::MICRO, weight::REGULAR, 0.);
    /// 10/12 600 +0.06em uppercase: a menu's group labels ("IMPORTED FROM
    /// YOUR BANK", Paper `FHZ-0`).
    pub const MENU_LABEL: TextRole = TextRole {
        uppercase: true,
        ..role(
            font::UI,
            text::MICRO,
            leading::MICRO,
            weight::STRONG,
            tracking::CAPS,
        )
    };
    /// 10/12 700: count badges.
    pub const BADGE: TextRole = role(font::UI, text::MICRO, leading::MICRO, weight::BOLD, 0.);
}

/// The Orre 0.2 system (`docs/DESIGN.md`, Paper file "Orre 0.2"), beside 0.1.
///
/// Every exported token in `design/0.2/tokens.json` / `design/0.2/tokens.css`
/// has a constant here, named and placed the way the 0.1 modules above name
/// and place theirs: the CSS name minus its group prefix, in upper snake
/// case, and spacing-typed component heights and container widths in
/// [`size`](v0_2::size). Each constant's docs start with its CSS custom
/// property. A test pins the whole module to the export in both directions.
///
/// Nothing on screen uses it yet except the opt-in 0.2 components and the
/// showcase. It sits beside 0.1 until the cleanup ticket removes 0.1 and
/// moves the 0.2 export up to `design/`.
pub mod v0_2 {
    /// 0.2 colour tokens: one blue accent, `attention` and `broken` for
    /// status, eight category swatches; everything else is a neutral.
    pub mod color {
        use super::super::{Rgba, opaque, translucent};

        // Grounds, surfaces and lines.

        /// `--color-ground`: window ground behind every view; also the fill
        /// of text fields so they read as wells.
        pub const GROUND: Rgba = opaque(0x020203);
        /// `--color-sidebar`: the sidebar.
        pub const SIDEBAR: Rgba = opaque(0x080A0C);
        /// `--color-surface`: raised surfaces: cards, sheets, popovers,
        /// secondary buttons; the hover fill of rows and nav items.
        pub const SURFACE: Rgba = opaque(0x121519);
        /// `--color-surface-hover`: hovered row or item, current nav item,
        /// the focused row in a list.
        pub const SURFACE_HOVER: Rgba = opaque(0x181B20);
        /// `--color-sheet-footer`: footer band at the bottom of a sheet.
        pub const SHEET_FOOTER: Rgba = opaque(0x111418);
        /// `--color-well`: filled well behind a done check and other small
        /// solid markers.
        pub const WELL: Rgba = opaque(0x262A31);
        /// `--color-hairline`: borders of controls and cards, section rules,
        /// the sidebar edge.
        pub const HAIRLINE: Rgba = opaque(0x1E2227);
        /// `--color-hairline-soft`: row dividers inside tables and lists.
        pub const HAIRLINE_SOFT: Rgba = opaque(0x17191E);
        /// `--color-hairline-strong`: border of floating layers (sheets,
        /// popovers, menus, dialogs) and of controls inside them.
        pub const HAIRLINE_STRONG: Rgba = opaque(0x2A2E35);
        /// `--color-highlight` (`rgb(255 255 255 / 6%)`): the 1px top inset
        /// highlight on raised surfaces.
        pub const HIGHLIGHT: Rgba = Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.06,
        };
        /// `--color-scrim`: scrim behind a sheet or dialog.
        pub const SCRIM: Rgba = translucent(0x020203A8);
        /// `--color-track`: empty part of a meter; the empty-state well.
        /// Decorative only.
        pub const TRACK: Rgba = opaque(0x22262C);
        /// `--color-window-control`: unfocused window controls.
        pub const WINDOW_CONTROL: Rgba = opaque(0x33373E);

        // Text and indicators.

        /// `--color-ink`: primary text and figures (15.0:1 on
        /// `surface-hover`).
        pub const INK: Rgba = opaque(0xECEFF3);
        /// `--color-ink-2`: secondary text: nav labels, unselected values,
        /// icons in their active state.
        pub const INK_2: Rgba = opaque(0xC3C9D1);
        /// `--color-muted`: supporting text and idle icons (5.5:1 on
        /// `surface-hover`).
        pub const MUTED: Rgba = opaque(0x8A939D);
        /// `--color-faint`: least text: column heads, key hints, meta (4.62:1
        /// on `surface-hover`).
        pub const FAINT: Rgba = opaque(0x7C8590);
        /// `--color-shortcut-pressed`: a plain shortcut on a pressed
        /// secondary or quiet button, where [`FAINT`] on the secondary's
        /// `hairline` fill is 4.28:1 (4.51:1 there).
        pub const SHORTCUT_PRESSED: Rgba = opaque(0x808994);
        /// `--color-indicator`: non-text idle indicators (3.35:1 on
        /// `surface-hover`).
        pub const INDICATOR: Rgba = opaque(0x666E79);

        // Accent and status.

        /// `--color-accent`: primary button fill, focused field border,
        /// selected-row bar.
        pub const ACCENT: Rgba = opaque(0x2F6BE6);
        /// `--color-accent-hover`: hovered primary button.
        pub const ACCENT_HOVER: Rgba = opaque(0x2862DA);
        /// `--color-accent-pressed`: pressed primary button.
        pub const ACCENT_PRESSED: Rgba = opaque(0x2357C4);
        /// `--color-accent-text`: accent as text and as the focus ring.
        pub const ACCENT_TEXT: Rgba = opaque(0x6EA2FF);
        /// `--color-accent-soft`: glow around a focused text field.
        pub const ACCENT_SOFT: Rgba = translucent(0x2F6BE638);
        /// `--color-accent-tint`: badge fill behind `accent-text`; selected
        /// rows.
        pub const ACCENT_TINT: Rgba = translucent(0x2F6BE61F);
        /// `--color-on-accent`: text and icons on a solid accent fill.
        pub const ON_ACCENT: Rgba = opaque(0xFFFFFF);
        /// `--color-on-accent-key`: the primary button's 1px top inset
        /// highlight.
        pub const ON_ACCENT_KEY: Rgba = translucent(0xFFFFFF29);
        /// `--color-accent-key`: key-cap fill inside a primary button, the
        /// next step darker than `accent-hover`, so the cap reads darker than
        /// the button at rest and hovered ([`ON_ACCENT`] on it 6.5:1).
        pub const ACCENT_KEY: Rgba = opaque(0x2357C4);
        /// `--color-attention`: needs the user. Always paired with a shape or
        /// words.
        pub const ATTENTION: Rgba = opaque(0xF2B04A);
        /// `--color-broken`: something failed or will be destroyed.
        pub const BROKEN: Rgba = opaque(0xF2645A);
        /// `--color-broken-tint`: fill behind broken text; the error well.
        pub const BROKEN_TINT: Rgba = translucent(0xF2645A1F);
        /// `--color-on-broken`: text on a solid broken fill (6.7:1).
        pub const ON_BROKEN: Rgba = opaque(0x020203);
        /// `--color-broken-hover`: hovered destructive button.
        pub const BROKEN_HOVER: Rgba = opaque(0xE5594F);
        /// `--color-broken-pressed`: pressed destructive button.
        pub const BROKEN_PRESSED: Rgba = opaque(0xD24F46);
        /// `--color-broken-edge`: 1px edge of an error notice.
        pub const BROKEN_EDGE: Rgba = translucent(0xF2645A59);

        // Category swatches.

        /// `--color-cat-1`: slate blue.
        pub const CAT_1: Rgba = opaque(0x8FA7C9);
        /// `--color-cat-2`: sage.
        pub const CAT_2: Rgba = opaque(0x9DBF9E);
        /// `--color-cat-3`: sand.
        pub const CAT_3: Rgba = opaque(0xC9A98F);
        /// `--color-cat-4`: rose.
        pub const CAT_4: Rgba = opaque(0xC98FA4);
        /// `--color-cat-5`: straw.
        pub const CAT_5: Rgba = opaque(0xC9C08F);
        /// `--color-cat-6`: clay.
        pub const CAT_6: Rgba = opaque(0xC2867A);
        /// `--color-cat-7`: teal.
        pub const CAT_7: Rgba = opaque(0x8FC4C4);
        /// `--color-cat-8`: pewter.
        pub const CAT_8: Rgba = opaque(0xB5BBC2);
        /// `--color-pence`: pence in the hero number. Large text only.
        pub const PENCE: Rgba = opaque(0x5C646E);
    }

    /// 0.2 font families. Both are bundled (SIL OFL 1.1).
    pub mod font {
        /// `--font-sans`: Inter, the only face for UI.
        pub const SANS: &str = "Inter";
        /// `--font-mono`: JetBrains Mono, for code a user copies and the
        /// wordmark. 400 only.
        pub const MONO: &str = "JetBrains Mono";
    }

    /// 0.2 font sizes.
    pub mod text {
        use super::super::{Pixels, px};

        /// `--text-key-cap`: glyph inside a key cap.
        pub const KEY_CAP: Pixels = px(11.);
        /// `--text-meta`: shortcut hints, footers, timestamps.
        pub const META: Pixels = px(12.);
        /// `--text-label`: labels, controls and table cells.
        pub const LABEL: Pixels = px(13.);
        /// `--text-body`: nav items, category names, figures in lists.
        pub const BODY: Pixels = px(14.);
        /// `--text-title`: titles: empty-state headline, section titles.
        pub const TITLE: Pixels = px(16.);
        /// `--text-wordmark`: the ORRE wordmark.
        pub const WORDMARK: Pixels = px(18.);
        /// `--text-figure`: section figures, sheet and dialog titles.
        pub const FIGURE: Pixels = px(20.);
        /// `--text-key`: key figures beside the hero.
        pub const KEY: Pixels = px(24.);
        /// `--text-display`: display.
        pub const DISPLAY: Pixels = px(36.);
        /// `--text-display-lg`: large display.
        pub const DISPLAY_LG: Pixels = px(44.);
        /// `--text-hero`: the one hero number on Home.
        pub const HERO: Pixels = px(84.);
        /// `--text-code`: JetBrains Mono beside Inter 13.
        pub const CODE: Pixels = px(12.);
    }

    /// 0.2 line heights.
    pub mod leading {
        use super::super::{Pixels, px};

        /// `--leading-key-cap`: with [`super::text::KEY_CAP`].
        pub const KEY_CAP: Pixels = px(14.);
        /// `--leading-label`: with [`super::text::META`] and
        /// [`super::text::LABEL`].
        pub const LABEL: Pixels = px(16.);
        /// `--leading-body`: with [`super::text::BODY`]; also running label
        /// text.
        pub const BODY: Pixels = px(18.);
        /// `--leading-title`: with [`super::text::TITLE`].
        pub const TITLE: Pixels = px(20.);
        /// `--leading-wordmark`: with [`super::text::WORDMARK`].
        pub const WORDMARK: Pixels = px(22.);
        /// `--leading-figure`: with [`super::text::FIGURE`].
        pub const FIGURE: Pixels = px(24.);
        /// `--leading-key`: with [`super::text::KEY`].
        pub const KEY: Pixels = px(30.);
        /// `--leading-hero`: with [`super::text::HERO`].
        pub const HERO: Pixels = px(84.);
        /// `--leading-code`: with [`super::text::CODE`].
        pub const CODE: Pixels = px(18.);
        /// `--leading-display`: with [`super::text::DISPLAY`].
        pub const DISPLAY: Pixels = px(44.);
        /// `--leading-display-lg`: with [`super::text::DISPLAY_LG`].
        pub const DISPLAY_LG: Pixels = px(52.);
    }

    /// 0.2 font weights: two, no heavier weight in the system.
    pub mod weight {
        use super::super::FontWeight;

        /// `--font-weight-regular`: everything by default.
        pub const REGULAR: FontWeight = FontWeight(400.);
        /// `--font-weight-medium`: figures, titles, the current nav item,
        /// button labels.
        pub const MEDIUM: FontWeight = FontWeight(500.);
    }

    /// 0.2 letter spacing, in em. Not applied yet: GPUI's text style has no
    /// letter spacing (see the 0.1 [`crate::theme::tokens::tracking`]).
    pub mod tracking {
        /// `--tracking-hero`: the hero number.
        pub const HERO: f32 = -0.045;
        /// `--tracking-display`: display sizes.
        pub const DISPLAY: f32 = -0.025;
        /// `--tracking-wordmark`: the ORRE wordmark, in capitals.
        pub const WORDMARK: f32 = 0.08;
        /// `--tracking-title`: titles and figures at 16–24px.
        pub const TITLE: f32 = -0.01;
        /// `--tracking-key`: month initials under the 12-month chart (cut
        /// in 0.2; unused).
        pub const KEY: f32 = 0.04;
    }

    /// 0.2 spacing on the 4px grid: `Sn` is `--spacing-n`; half steps write
    /// the `.` as `_`. Component heights that Paper stores as spacing tokens
    /// live in [`crate::theme::tokens::v0_2::size`].
    pub mod spacing {
        use super::super::{Pixels, px};

        /// `--spacing-0_5`: gap between stacked nav items.
        pub const S0_5: Pixels = px(2.);
        /// `--spacing-1`: popover inner padding; tight pairs.
        pub const S1: Pixels = px(4.);
        /// `--spacing-1_5`: label to value inside a filter; label above a
        /// field.
        pub const S1_5: Pixels = px(6.);
        /// `--spacing-2`: icon to label; default small gap.
        pub const S2: Pixels = px(8.);
        /// `--spacing-2_5`: nav icon to label; field inner padding.
        pub const S2_5: Pixels = px(10.);
        /// `--spacing-3`: category-row column gap; sidebar inset.
        pub const S3: Pixels = px(12.);
        /// `--spacing-3_5`: primary button left padding.
        pub const S3_5: Pixels = px(14.);
        /// `--spacing-4`: ledger column gap; sidebar block padding.
        pub const S4: Pixels = px(16.);
        /// `--spacing-5`: card inner padding.
        pub const S5: Pixels = px(20.);
        /// `--spacing-6`: register side padding; sidebar group gap.
        pub const S6: Pixels = px(24.);
        /// `--spacing-8`: sheet and dialog side padding.
        pub const S8: Pixels = px(32.);
        /// `--spacing-12`: gap above major sections.
        pub const S12: Pixels = px(48.);
        /// `--spacing-16`: largest gap.
        pub const S16: Pixels = px(64.);
    }

    /// 0.2 corner radii.
    pub mod radius {
        use super::super::{Pixels, px};

        /// `--radius-swatch`: category swatch, attention square.
        pub const SWATCH: Pixels = px(2.);
        /// `--radius-sm`: key caps, menu options, in-row editor.
        pub const SM: Pixels = px(4.);
        /// `--radius-md`: buttons, fields, nav items, badges.
        pub const MD: Pixels = px(6.);
        /// `--radius-lg`: cards, popovers, notices.
        pub const LG: Pixels = px(8.);
        /// `--radius-window`: window corners, sheet tops, dialogs.
        pub const WINDOW: Pixels = px(12.);
        /// `--radius-full`: rings, wells and dots.
        pub const FULL: Pixels = px(999.);
    }

    /// 0.2 fixed sizes: component heights (Paper `spacing` tokens), layout
    /// widths (`container` tokens) and breakpoints.
    pub mod size {
        use super::super::{Pixels, px};

        // Component sizes.

        /// `--spacing-swatch`: category swatch (8×8).
        pub const SWATCH: Pixels = px(8.);
        /// `--spacing-meter`: meter height.
        pub const METER: Pixels = px(12.);
        /// `--spacing-icon`: icon box; checklist ring.
        pub const ICON: Pixels = px(16.);
        /// `--spacing-key-cap`: key cap height and min width.
        pub const KEY_CAP: Pixels = px(18.);
        /// Code-only: a key cap's inline padding, 5px (`DESIGN.md` → "Key
        /// cap"; Paper has no 5px token).
        pub const KEY_CAP_PADDING: Pixels = px(5.);
        /// `--spacing-tick`: budget target tick height.
        pub const TICK: Pixels = px(20.);
        /// `--spacing-cell-editor`: in-row editor; ghost button.
        pub const CELL_EDITOR: Pixels = px(26.);
        /// `--spacing-icon-button`: square icon button.
        pub const ICON_BUTTON: Pixels = px(28.);
        /// `--spacing-control`: default control height: buttons, fields,
        /// filters.
        pub const CONTROL: Pixels = px(30.);
        /// `--spacing-row`: ledger row, nav item, list row.
        pub const ROW: Pixels = px(32.);
        /// `--spacing-row-category`: category row on Home.
        pub const ROW_CATEGORY: Pixels = px(36.);
        /// `--spacing-control-lg`: the one primary action of an empty state
        /// or sheet.
        pub const CONTROL_LG: Pixels = px(36.);
        /// `--spacing-row-checklist`: closing checklist item.
        pub const ROW_CHECKLIST: Pixels = px(44.);
        /// `--spacing-title-area`: title area at the top of the main column.
        pub const TITLE_AREA: Pixels = px(52.);
        /// `--spacing-review-row`: two-line row in the review sheet.
        pub const REVIEW_ROW: Pixels = px(52.);

        // Layout widths.

        /// `--container-column-date`: ledger date column.
        pub const COLUMN_DATE: Pixels = px(52.);
        /// `--container-column-delta`: category row: vs last month.
        pub const COLUMN_DELTA: Pixels = px(64.);
        /// `--container-column-figure`: category row: figures.
        pub const COLUMN_FIGURE: Pixels = px(80.);
        /// `--container-column-amount`: ledger amount column.
        pub const COLUMN_AMOUNT: Pixels = px(110.);
        /// `--container-column-name`: category row: name.
        pub const COLUMN_NAME: Pixels = px(112.);
        /// `--container-column-account`: ledger account column.
        pub const COLUMN_ACCOUNT: Pixels = px(140.);
        /// `--container-column-category`: ledger category column; the meter
        /// width.
        pub const COLUMN_CATEGORY: Pixels = px(200.);
        /// `--container-sidebar`: the sidebar.
        pub const SIDEBAR: Pixels = px(SIDEBAR_WIDTH);
        /// [`SIDEBAR`] as a number, for the widths worked out from it.
        const SIDEBAR_WIDTH: f32 = 224.;
        /// `--container-popover`: combobox and menus.
        pub const POPOVER: Pixels = px(272.);
        /// `--container-field`: search field in a toolbar.
        pub const FIELD: Pixels = px(280.);
        /// `--container-sheet`: review sheet and other sheets.
        pub const SHEET: Pixels = px(860.);
        /// `--container-column`: Home's and Accounts' reading column.
        pub const COLUMN: Pixels = px(880.);
        /// `--container-field-short`: a short field.
        pub const FIELD_SHORT: Pixels = px(240.);
        /// `--container-list`: a list or panel beside a narrower one.
        pub const LIST: Pixels = px(576.);
        /// `--container-dialog-narrow`: a dialog over another dialog.
        pub const DIALOG_NARROW: Pixels = px(600.);
        /// `--container-dialog`: dialogs: Settings, Import, Restore.
        pub const DIALOG: Pixels = px(760.);

        // Breakpoints.

        /// `--breakpoint-min-window`: minimum window width (960×640).
        pub const BREAKPOINT_MIN_WINDOW: Pixels = px(960.);
        /// `--breakpoint-desktop`: default artboard width.
        pub const BREAKPOINT_DESKTOP: Pixels = px(1440.);

        // Code-only: sizes `DESIGN.md` gives that Paper has no token for.

        /// The empty and error block's icon well, 40px (`DESIGN.md` →
        /// "Empty and error block").
        pub const EMPTY_WELL: Pixels = px(40.);
        /// The icon in that well, 18px.
        pub const EMPTY_ICON: Pixels = px(18.);
        /// The measure of the empty and error block's sentence, "about 440
        /// wide".
        pub const EMPTY_MEASURE: Pixels = px(440.);
        /// The Ledger's footer, 40px (`DESIGN.md` → "Ledger: a register
        /// edited in the row").
        pub const LEDGER_FOOTER: Pixels = px(40.);
        /// Below this window width the Ledger drops its Account column,
        /// 1120px (`DESIGN.md` → "Ledger row").
        pub const ACCOUNT_COL_WINDOW_BREAKPOINT: Pixels = px(ACCOUNT_COL_WINDOW_WIDTH);
        /// [`ACCOUNT_COL_WINDOW_BREAKPOINT`] as a number.
        const ACCOUNT_COL_WINDOW_WIDTH: f32 = 1120.;
        /// Below this width of register the Ledger drops its Account column:
        /// the window breakpoint less the sidebar, 896px. SLI-153 measures
        /// the register, not the window, so a side pane that narrows it
        /// counts too.
        pub const BREAKPOINT_LEDGER_ACCOUNT: Pixels = px(ACCOUNT_COL_WINDOW_WIDTH - SIDEBAR_WIDTH);
    }

    /// 0.2 opacity.
    pub mod opacity {
        /// `--opacity-disabled`: disabled controls.
        pub const DISABLED: f32 = 0.4;
    }

    /// 0.2 elevation and edges, as inset or outer shadows. Code-only: Paper
    /// has no shadow token type, so `DESIGN.md` → "Elevation", "Interaction
    /// states" and "Fields" are their source. Borders are inset shadows, so
    /// they never change a box's size.
    pub mod shadow {
        use super::super::shadow::Shadow;
        use super::super::{px, translucent};
        use super::color;

        /// An inset ring `width` wide in `color`.
        const fn ring(width: f32, color: gpui_kit::Rgba) -> Shadow {
            Shadow {
                offset_y: px(0.),
                blur: px(0.),
                spread: px(width),
                color,
                inset: true,
            }
        }

        /// An inset 1px top line in `color`.
        const fn top(color: gpui_kit::Rgba) -> Shadow {
            Shadow {
                offset_y: px(1.),
                blur: px(0.),
                spread: px(0.),
                color,
                inset: true,
            }
        }

        /// `inset 0 1px 0 highlight`: the top highlight of raised surfaces
        /// and the current nav item.
        pub const HIGHLIGHT: Shadow = top(color::HIGHLIGHT);
        /// `inset 0 1px 0 on-accent-key`: the primary button's top
        /// highlight.
        pub const ACCENT_HIGHLIGHT: Shadow = top(color::ON_ACCENT_KEY);
        /// `inset 0 0 0 1px hairline`: control and card edge.
        pub const HAIRLINE: Shadow = ring(1., color::HAIRLINE);
        /// `inset 0 0 0 1px hairline-strong`: the edge of a control inside a
        /// dialog or on a surface, and of key caps.
        pub const HAIRLINE_STRONG: Shadow = ring(1., color::HAIRLINE_STRONG);
        /// `inset 0 0 0 1px accent`: a focused text field's edge.
        pub const FIELD_FOCUS: Shadow = ring(1., color::ACCENT);
        /// `0 0 0 3px accent-soft`: the glow round a focused text field.
        pub const FIELD_GLOW: Shadow = Shadow {
            inset: false,
            ..ring(3., color::ACCENT_SOFT)
        };
        /// `inset 0 0 0 1px broken`: a text field in error.
        pub const FIELD_ERROR: Shadow = ring(1., color::BROKEN);
        /// `inset 0 0 0 2px accent-text`: the keyboard focus ring inside
        /// borderless controls and nav items.
        pub const FOCUS_INSET: Shadow = ring(2., color::ACCENT_TEXT);
        /// `0 24px 64px #0000008C`: a dialog's elevation.
        pub const DIALOG: Shadow = Shadow {
            offset_y: px(24.),
            blur: px(64.),
            spread: px(0.),
            color: translucent(0x0000008C),
            inset: false,
        };
        /// `0 16px 48px #0000008C`: a popover's or menu's elevation.
        pub const POPOVER: Shadow = Shadow {
            offset_y: px(16.),
            blur: px(48.),
            spread: px(0.),
            color: translucent(0x0000008C),
            inset: false,
        };
    }

    /// 0.2 text roles from `DESIGN.md` → "Typography": each size with its
    /// leading and tracking. Weight is regular unless the table gives one;
    /// components set 500 where their spec says (titles, button labels, the
    /// current nav item). Colour is not part of a role.
    pub mod typography {
        use super::super::typography::TextRole;
        use super::super::{FontWeight, Pixels};
        use super::{font, leading, text, tracking, weight};

        const fn role(
            family: &'static str,
            size: Pixels,
            line_height: Pixels,
            weight: FontWeight,
            tracking: f32,
        ) -> TextRole {
            TextRole {
                family,
                size,
                line_height,
                weight,
                tracking,
                uppercase: false,
            }
        }

        /// 11/14 500: the glyph in a key cap (400 in a large button).
        pub const KEY_CAP: TextRole = role(
            font::SANS,
            text::KEY_CAP,
            leading::KEY_CAP,
            weight::MEDIUM,
            0.,
        );
        /// 12/16: meta: shortcut hints, footers, timestamps, captions.
        pub const META: TextRole =
            role(font::SANS, text::META, leading::LABEL, weight::REGULAR, 0.);
        /// 12/18 JetBrains Mono: code a user copies.
        pub const CODE: TextRole = role(font::MONO, text::CODE, leading::CODE, weight::REGULAR, 0.);
        /// 13/16: labels, controls and table cells.
        pub const LABEL: TextRole =
            role(font::SANS, text::LABEL, leading::LABEL, weight::REGULAR, 0.);
        /// 13/18: running label text (an empty state's sentence).
        pub const LABEL_RUNNING: TextRole =
            role(font::SANS, text::LABEL, leading::BODY, weight::REGULAR, 0.);
        /// 14/18: body: nav items, category names, figures in lists.
        pub const BODY: TextRole = role(font::SANS, text::BODY, leading::BODY, weight::REGULAR, 0.);
        /// 16/20 −0.01em: titles.
        pub const TITLE: TextRole = role(
            font::SANS,
            text::TITLE,
            leading::TITLE,
            weight::REGULAR,
            tracking::TITLE,
        );
        /// 18/22 JetBrains Mono 400 +0.08em, in capitals: the ORRE wordmark.
        pub const WORDMARK: TextRole = TextRole {
            uppercase: true,
            ..role(
                font::MONO,
                text::WORDMARK,
                leading::WORDMARK,
                weight::REGULAR,
                tracking::WORDMARK,
            )
        };
        /// 20/24 −0.01em: section figures, sheet and dialog titles.
        pub const FIGURE: TextRole = role(
            font::SANS,
            text::FIGURE,
            leading::FIGURE,
            weight::REGULAR,
            tracking::TITLE,
        );
        /// 24/30 −0.01em: key figures beside the hero.
        pub const KEY: TextRole = role(
            font::SANS,
            text::KEY,
            leading::KEY,
            weight::REGULAR,
            tracking::TITLE,
        );
        /// 36/44 −0.025em: display.
        pub const DISPLAY: TextRole = role(
            font::SANS,
            text::DISPLAY,
            leading::DISPLAY,
            weight::REGULAR,
            tracking::DISPLAY,
        );
        /// 44/52 −0.025em: large display.
        pub const DISPLAY_LG: TextRole = role(
            font::SANS,
            text::DISPLAY_LG,
            leading::DISPLAY_LG,
            weight::REGULAR,
            tracking::DISPLAY,
        );
        /// 84/84 −0.045em: the hero number.
        pub const HERO: TextRole = role(
            font::SANS,
            text::HERO,
            leading::HERO,
            weight::REGULAR,
            tracking::HERO,
        );

        /// Every 0.2 role, for tests that check each has a bundled face.
        pub const ALL: [TextRole; 13] = [
            KEY_CAP,
            META,
            CODE,
            LABEL,
            LABEL_RUNNING,
            BODY,
            TITLE,
            WORDMARK,
            FIGURE,
            KEY,
            DISPLAY,
            DISPLAY_LG,
            HERO,
        ];
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const TOKENS_JSON: &str = include_str!("../../../../design/tokens.json");
    const TOKENS_CSS: &str = include_str!("../../../../design/tokens.css");

    fn export() -> serde_json::Value {
        serde_json::from_str(TOKENS_JSON).expect("design/tokens.json is valid JSON")
    }

    fn hex(color: Rgba) -> String {
        let byte = |channel: f32| (channel * 255.).round() as u8;
        let rgb = format!(
            "#{:02X}{:02X}{:02X}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        );
        if color.a < 1. {
            format!("{rgb}{:02X}", byte(color.a))
        } else {
            rgb
        }
    }

    fn pixels(value: Pixels) -> String {
        format!("{}px", f32::from(value))
    }

    fn opacity_percent(value: f32) -> String {
        format!("{}%", (value * 100.).round())
    }

    /// Every exported token, formatted the way the export writes it.
    pub(crate) fn code_tokens() -> BTreeMap<&'static str, String> {
        BTreeMap::from([
            // Colour.
            ("--color-chrome", hex(color::CHROME)),
            ("--color-float", hex(color::FLOAT)),
            ("--color-canvas", hex(color::CANVAS)),
            ("--color-raised", hex(color::RAISED)),
            ("--color-field", hex(color::FIELD)),
            ("--color-hover", hex(color::HOVER)),
            ("--color-control-active", hex(color::CONTROL_ACTIVE)),
            ("--color-hairline", hex(color::HAIRLINE)),
            ("--color-border", hex(color::BORDER)),
            ("--color-border-strong", hex(color::BORDER_STRONG)),
            ("--color-tooltip-border", hex(color::TOOLTIP_BORDER)),
            ("--color-avatar", hex(color::AVATAR)),
            ("--color-white", hex(color::WHITE)),
            ("--color-text", hex(color::TEXT)),
            ("--color-text-strong", hex(color::TEXT_STRONG)),
            ("--color-text-secondary", hex(color::TEXT_SECONDARY)),
            ("--color-text-muted", hex(color::TEXT_MUTED)),
            ("--color-icon-faint", hex(color::ICON_FAINT)),
            ("--color-text-faint", hex(color::TEXT_FAINT)),
            ("--color-icon-disabled", hex(color::ICON_DISABLED)),
            ("--color-on-light", hex(color::ON_LIGHT)),
            ("--color-iris", hex(color::IRIS)),
            ("--color-iris-soft", hex(color::IRIS_SOFT)),
            ("--color-iris-hover", hex(color::IRIS_HOVER)),
            ("--color-selection", hex(color::SELECTION)),
            ("--color-moldavite", hex(color::MOLDAVITE)),
            ("--color-moldavite-hover", hex(color::MOLDAVITE_HOVER)),
            ("--color-moldavite-pressed", hex(color::MOLDAVITE_PRESSED)),
            ("--color-moldavite-soft", hex(color::MOLDAVITE_SOFT)),
            ("--color-on-moldavite", hex(color::ON_MOLDAVITE)),
            ("--color-moldavite-text", hex(color::MOLDAVITE_TEXT)),
            (
                "--color-moldavite-text-muted",
                hex(color::MOLDAVITE_TEXT_MUTED),
            ),
            (
                "--color-moldavite-text-faint",
                hex(color::MOLDAVITE_TEXT_FAINT),
            ),
            ("--color-moldavite-surface", hex(color::MOLDAVITE_SURFACE)),
            (
                "--color-moldavite-surface-raised",
                hex(color::MOLDAVITE_SURFACE_RAISED),
            ),
            ("--color-moldavite-well", hex(color::MOLDAVITE_WELL)),
            ("--color-moldavite-border", hex(color::MOLDAVITE_BORDER)),
            (
                "--color-moldavite-border-strong",
                hex(color::MOLDAVITE_BORDER_STRONG),
            ),
            ("--color-moldavite-track", hex(color::MOLDAVITE_TRACK)),
            ("--color-danger", hex(color::DANGER)),
            ("--color-danger-soft", hex(color::DANGER_SOFT)),
            ("--color-danger-hover", hex(color::DANGER_HOVER)),
            ("--color-danger-pressed", hex(color::DANGER_PRESSED)),
            ("--color-on-danger", hex(color::ON_DANGER)),
            ("--color-warning", hex(color::WARNING)),
            ("--color-warning-soft", hex(color::WARNING_SOFT)),
            ("--color-on-warning", hex(color::ON_WARNING)),
            ("--color-chart-1", hex(color::CHART_1)),
            ("--color-chart-2", hex(color::CHART_2)),
            ("--color-chart-3", hex(color::CHART_3)),
            ("--color-chart-4", hex(color::CHART_4)),
            ("--color-chart-5", hex(color::CHART_5)),
            ("--color-chart-6", hex(color::CHART_6)),
            ("--color-chart-income-fill", hex(color::CHART_INCOME_FILL)),
            // Typography.
            ("--font-ui", format!("\"{}\"", font::UI)),
            ("--font-mono", format!("\"{}\"", font::MONO)),
            ("--text-2xs", pixels(text::MICRO)),
            ("--text-xs", pixels(text::XS)),
            ("--text-sm", pixels(text::SM)),
            ("--text-md", pixels(text::MD)),
            ("--text-lg", pixels(text::LG)),
            ("--text-xl", pixels(text::FIGURE)),
            ("--text-2xl", pixels(text::DISPLAY)),
            ("--font-weight-regular", weight::REGULAR.0.to_string()),
            ("--font-weight-medium", weight::MEDIUM.0.to_string()),
            ("--font-weight-strong", weight::STRONG.0.to_string()),
            ("--font-weight-bold", weight::BOLD.0.to_string()),
            ("--tracking-display", format!("{}em", tracking::DISPLAY)),
            ("--tracking-tight", format!("{}em", tracking::TIGHT)),
            ("--tracking-caps", format!("{}em", tracking::CAPS)),
            ("--leading-micro", pixels(leading::MICRO)),
            ("--leading-caption", pixels(leading::CAPTION)),
            ("--leading-ui", pixels(leading::UI)),
            ("--leading-reading", pixels(leading::READING)),
            ("--leading-figure", pixels(leading::FIGURE)),
            ("--leading-display", pixels(leading::DISPLAY)),
            // Opacity.
            ("--opacity-area-fill", opacity_percent(opacity::AREA_FILL)),
            ("--opacity-disabled", opacity_percent(opacity::DISABLED)),
            ("--opacity-muted", opacity_percent(opacity::MUTED)),
            // Layout widths.
            ("--breakpoint-desktop", pixels(size::BREAKPOINT_DESKTOP)),
            ("--container-panel", pixels(size::PANEL)),
            ("--container-inspector", pixels(size::INSPECTOR)),
            ("--container-field-label", pixels(size::FIELD_LABEL)),
            ("--container-column-amount", pixels(size::COLUMN_AMOUNT)),
            ("--container-column-account", pixels(size::COLUMN_ACCOUNT)),
            ("--container-column-category", pixels(size::COLUMN_CATEGORY)),
            ("--container-command-bar", pixels(size::COMMAND_BAR)),
            ("--container-search-field", pixels(size::SEARCH_FIELD)),
            ("--container-dialog", pixels(size::DIALOG)),
            ("--container-dialog-wide", pixels(size::DIALOG_WIDE)),
            ("--container-reading", pixels(size::READING_MEASURE)),
            ("--container-field-date", pixels(size::FIELD_DATE)),
            // Spacing.
            ("--spacing-0_5", pixels(spacing::S0_5)),
            ("--spacing-1", pixels(spacing::S1)),
            ("--spacing-1_5", pixels(spacing::S1_5)),
            ("--spacing-2", pixels(spacing::S2)),
            ("--spacing-2_5", pixels(spacing::S2_5)),
            ("--spacing-3", pixels(spacing::S3)),
            ("--spacing-3_5", pixels(spacing::S3_5)),
            ("--spacing-4", pixels(spacing::S4)),
            ("--spacing-5", pixels(spacing::S5)),
            ("--spacing-6", pixels(spacing::S6)),
            // Sizes stored as spacing tokens.
            ("--spacing-progress", pixels(size::PROGRESS)),
            ("--spacing-dot", pixels(size::DOT)),
            ("--spacing-marker", pixels(size::MARKER)),
            ("--spacing-icon-xs", pixels(size::ICON_XS)),
            ("--spacing-icon-sm", pixels(size::ICON_SM)),
            ("--spacing-toggle-knob", pixels(size::TOGGLE_KNOB)),
            ("--spacing-icon-md", pixels(size::ICON_MD)),
            ("--spacing-icon-lg", pixels(size::ICON_LG)),
            ("--spacing-control-xs", pixels(size::CONTROL_XS)),
            ("--spacing-kbd", pixels(size::KBD)),
            ("--spacing-control-sm", pixels(size::CONTROL_SM)),
            ("--spacing-control-compact", pixels(size::CONTROL_COMPACT)),
            ("--spacing-control", pixels(size::CONTROL)),
            ("--spacing-status-bar", pixels(size::STATUS_BAR)),
            ("--spacing-toggle-width", pixels(size::TOGGLE_WIDTH)),
            ("--spacing-control-lg", pixels(size::CONTROL_LG)),
            ("--spacing-control-xl", pixels(size::CONTROL_XL)),
            ("--spacing-title-bar", pixels(size::TITLE_BAR)),
            // Radius.
            ("--radius-marker", pixels(radius::MARKER)),
            ("--radius-label", pixels(radius::LABEL)),
            ("--radius-sm", pixels(radius::SM)),
            ("--radius-md", pixels(radius::MD)),
            ("--radius-button", pixels(radius::BUTTON)),
            ("--radius-surface", pixels(radius::SURFACE)),
            ("--radius-lg", pixels(radius::LG)),
            ("--radius-card", pixels(radius::CARD)),
            ("--radius-pill", pixels(radius::PILL)),
        ])
    }

    /// Exported values as written, aliases (`var(--other)`) included.
    fn json_tokens() -> BTreeMap<String, String> {
        export()["tokens"]
            .as_array()
            .expect("design/tokens.json has a tokens array")
            .iter()
            .map(|token| {
                let field = |key: &str| {
                    token[key]
                        .as_str()
                        .unwrap_or_else(|| panic!("token {token} has no string {key:?}"))
                        .to_owned()
                };
                (field("name"), field("value"))
            })
            .collect()
    }

    /// Follows `var(--other)` aliases to a literal value.
    fn resolve<'a>(tokens: &'a BTreeMap<String, String>, name: &str) -> &'a str {
        let mut value = tokens[name].as_str();
        for _ in 0..tokens.len() {
            match value.strip_prefix("var(").and_then(|v| v.strip_suffix(')')) {
                Some(target) => {
                    value = tokens
                        .get(target)
                        .unwrap_or_else(|| panic!("{name} aliases unknown token {target}"))
                }
                None => return value,
            }
        }
        panic!("{name} is part of an alias cycle")
    }

    fn css_tokens() -> BTreeMap<String, String> {
        TOKENS_CSS
            .lines()
            .filter_map(|line| line.trim().strip_suffix(';')?.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect()
    }

    #[test]
    fn code_matches_token_export() {
        let exported = json_tokens();
        let code = code_tokens();
        assert_eq!(exported.len(), 129, "design/tokens.json token count");

        for name in exported.keys() {
            let code_value = code
                .get(name.as_str())
                .unwrap_or_else(|| panic!("Exported token {name} has no constant in tokens.rs"));
            assert_eq!(
                code_value,
                resolve(&exported, name),
                "{name} drifted from design/tokens.json"
            );
        }
        for name in code.keys() {
            assert!(
                exported.contains_key(*name),
                "{name} is mapped in tokens.rs but missing from design/tokens.json"
            );
        }
    }

    #[test]
    fn export_comes_from_the_orre_file() {
        let source = &export()["source"];
        assert_eq!(source["fileName"], "Orre");
        assert_eq!(source["fileId"], "01M6YH440YAX6H5H322ZX4JYC9");
    }

    #[test]
    fn css_and_json_exports_agree() {
        assert_eq!(css_tokens(), json_tokens());
    }

    #[test]
    fn colors_round_trip_through_hex() {
        assert_eq!(hex(color::IRIS_SOFT), "#988EFE1C");
        assert_eq!(hex(color::IRIS_HOVER), "#988EFE12");
        assert_eq!(hex(color::SELECTION), "#A5A0F029");
        assert_eq!(hex(color::CHROME), "#0F0F10");
        assert_eq!(color::ON_LIGHT, color::CHROME);
    }

    #[test]
    fn exit_motion_is_two_thirds_of_enter() {
        assert_eq!(motion::exit(motion::BASE), Duration::from_millis(100));
        assert_eq!(motion::exit(motion::SLOW), Duration::from_micros(146_666));
    }

    #[test]
    fn shadows_convert_the_css_blur_to_gpui_sigma() {
        // `0 6px 18px`: CSS σ is 9px, which GPUI takes as `blur_radius`.
        let tooltip = shadow::TOOLTIP.box_shadow();
        assert_eq!(tooltip.blur_radius, px(9.));
        assert_eq!(tooltip.offset, point(px(0.), px(6.)));
        assert!(!tooltip.inset);

        // `inset 0 0 0 1px`: no blur, and spread passes through unchanged.
        let ring = shadow::SWATCH_RING.box_shadow();
        assert_eq!(ring.blur_radius, px(0.));
        assert_eq!(ring.spread_radius, px(1.));
        assert!(ring.inset);
    }

    /// SLI-200: the 0.2 dialog and popover shadows, `DESIGN.md` →
    /// "Elevation".
    #[test]
    fn the_0_2_dialog_and_popover_shadows_follow_the_elevation_table() {
        for (layer, offset, sigma) in [
            (v0_2::shadow::DIALOG, 24., 32.),
            (v0_2::shadow::POPOVER, 16., 24.),
        ] {
            assert_eq!(layer.color, translucent(0x0000008C));
            assert_eq!(layer.spread, px(0.));
            let gpui = layer.box_shadow();
            assert_eq!(gpui.offset, point(px(0.), px(offset)));
            assert_eq!(gpui.blur_radius, px(sigma));
            assert!(!gpui.inset);
        }
    }

    const V0_2_JSON: &str = include_str!("../../../../design/0.2/tokens.json");
    const V0_2_CSS: &str = include_str!("../../../../design/0.2/tokens.css");

    /// A translucent white as the 0.2 export writes `--color-highlight`.
    fn css_rgb(color: Rgba) -> String {
        let byte = |channel: f32| (channel * 255.).round() as u8;
        format!(
            "rgb({} {} {} / {}%)",
            byte(color.r),
            byte(color.g),
            byte(color.b),
            (color.a * 100.).round()
        )
    }

    /// Every token of the 0.2 export, from its [`v0_2`] constant, formatted
    /// the way the export writes it.
    fn v0_2_code_tokens() -> BTreeMap<&'static str, String> {
        use v0_2::{color, font, leading, opacity, radius, size, spacing, text, tracking, weight};
        BTreeMap::from([
            // Colour.
            ("--color-ground", hex(color::GROUND)),
            ("--color-sidebar", hex(color::SIDEBAR)),
            ("--color-surface", hex(color::SURFACE)),
            ("--color-surface-hover", hex(color::SURFACE_HOVER)),
            ("--color-sheet-footer", hex(color::SHEET_FOOTER)),
            ("--color-well", hex(color::WELL)),
            ("--color-hairline", hex(color::HAIRLINE)),
            ("--color-hairline-soft", hex(color::HAIRLINE_SOFT)),
            ("--color-hairline-strong", hex(color::HAIRLINE_STRONG)),
            ("--color-highlight", css_rgb(color::HIGHLIGHT)),
            ("--color-scrim", hex(color::SCRIM)),
            ("--color-track", hex(color::TRACK)),
            ("--color-window-control", hex(color::WINDOW_CONTROL)),
            ("--color-ink", hex(color::INK)),
            ("--color-ink-2", hex(color::INK_2)),
            ("--color-muted", hex(color::MUTED)),
            ("--color-faint", hex(color::FAINT)),
            ("--color-shortcut-pressed", hex(color::SHORTCUT_PRESSED)),
            ("--color-indicator", hex(color::INDICATOR)),
            ("--color-accent", hex(color::ACCENT)),
            ("--color-accent-hover", hex(color::ACCENT_HOVER)),
            ("--color-accent-pressed", hex(color::ACCENT_PRESSED)),
            ("--color-accent-text", hex(color::ACCENT_TEXT)),
            ("--color-accent-soft", hex(color::ACCENT_SOFT)),
            ("--color-accent-tint", hex(color::ACCENT_TINT)),
            ("--color-on-accent", hex(color::ON_ACCENT)),
            ("--color-on-accent-key", hex(color::ON_ACCENT_KEY)),
            ("--color-accent-key", hex(color::ACCENT_KEY)),
            ("--color-attention", hex(color::ATTENTION)),
            ("--color-broken", hex(color::BROKEN)),
            ("--color-broken-tint", hex(color::BROKEN_TINT)),
            ("--color-on-broken", hex(color::ON_BROKEN)),
            ("--color-cat-1", hex(color::CAT_1)),
            ("--color-cat-2", hex(color::CAT_2)),
            ("--color-cat-3", hex(color::CAT_3)),
            ("--color-cat-4", hex(color::CAT_4)),
            ("--color-cat-5", hex(color::CAT_5)),
            ("--color-cat-6", hex(color::CAT_6)),
            ("--color-cat-7", hex(color::CAT_7)),
            ("--color-cat-8", hex(color::CAT_8)),
            ("--color-pence", hex(color::PENCE)),
            ("--color-broken-hover", hex(color::BROKEN_HOVER)),
            ("--color-broken-pressed", hex(color::BROKEN_PRESSED)),
            ("--color-broken-edge", hex(color::BROKEN_EDGE)),
            // Typography.
            ("--font-sans", format!("\"{}\"", font::SANS)),
            ("--font-mono", format!("\"{}\"", font::MONO)),
            ("--text-key-cap", pixels(text::KEY_CAP)),
            ("--text-meta", pixels(text::META)),
            ("--text-label", pixels(text::LABEL)),
            ("--text-body", pixels(text::BODY)),
            ("--text-title", pixels(text::TITLE)),
            ("--text-wordmark", pixels(text::WORDMARK)),
            ("--text-figure", pixels(text::FIGURE)),
            ("--text-key", pixels(text::KEY)),
            ("--text-display", pixels(text::DISPLAY)),
            ("--text-display-lg", pixels(text::DISPLAY_LG)),
            ("--text-hero", pixels(text::HERO)),
            ("--text-code", pixels(text::CODE)),
            ("--font-weight-regular", weight::REGULAR.0.to_string()),
            ("--font-weight-medium", weight::MEDIUM.0.to_string()),
            ("--tracking-hero", format!("{}em", tracking::HERO)),
            ("--tracking-display", format!("{}em", tracking::DISPLAY)),
            ("--tracking-wordmark", format!("{}em", tracking::WORDMARK)),
            ("--tracking-title", format!("{}em", tracking::TITLE)),
            ("--tracking-key", format!("{}em", tracking::KEY)),
            ("--leading-key-cap", pixels(leading::KEY_CAP)),
            ("--leading-label", pixels(leading::LABEL)),
            ("--leading-body", pixels(leading::BODY)),
            ("--leading-title", pixels(leading::TITLE)),
            ("--leading-wordmark", pixels(leading::WORDMARK)),
            ("--leading-figure", pixels(leading::FIGURE)),
            ("--leading-key", pixels(leading::KEY)),
            ("--leading-hero", pixels(leading::HERO)),
            ("--leading-code", pixels(leading::CODE)),
            ("--leading-display", pixels(leading::DISPLAY)),
            ("--leading-display-lg", pixels(leading::DISPLAY_LG)),
            // Opacity.
            ("--opacity-disabled", opacity_percent(opacity::DISABLED)),
            // Breakpoints and layout widths.
            (
                "--breakpoint-min-window",
                pixels(size::BREAKPOINT_MIN_WINDOW),
            ),
            ("--breakpoint-desktop", pixels(size::BREAKPOINT_DESKTOP)),
            ("--container-column-date", pixels(size::COLUMN_DATE)),
            ("--container-column-delta", pixels(size::COLUMN_DELTA)),
            ("--container-column-figure", pixels(size::COLUMN_FIGURE)),
            ("--container-column-amount", pixels(size::COLUMN_AMOUNT)),
            ("--container-column-name", pixels(size::COLUMN_NAME)),
            ("--container-column-account", pixels(size::COLUMN_ACCOUNT)),
            ("--container-column-category", pixels(size::COLUMN_CATEGORY)),
            ("--container-sidebar", pixels(size::SIDEBAR)),
            ("--container-popover", pixels(size::POPOVER)),
            ("--container-field", pixels(size::FIELD)),
            ("--container-sheet", pixels(size::SHEET)),
            ("--container-column", pixels(size::COLUMN)),
            ("--container-field-short", pixels(size::FIELD_SHORT)),
            ("--container-list", pixels(size::LIST)),
            ("--container-dialog-narrow", pixels(size::DIALOG_NARROW)),
            ("--container-dialog", pixels(size::DIALOG)),
            // Spacing.
            ("--spacing-0_5", pixels(spacing::S0_5)),
            ("--spacing-1", pixels(spacing::S1)),
            ("--spacing-1_5", pixels(spacing::S1_5)),
            ("--spacing-2", pixels(spacing::S2)),
            ("--spacing-2_5", pixels(spacing::S2_5)),
            ("--spacing-3", pixels(spacing::S3)),
            ("--spacing-3_5", pixels(spacing::S3_5)),
            ("--spacing-4", pixels(spacing::S4)),
            ("--spacing-5", pixels(spacing::S5)),
            ("--spacing-6", pixels(spacing::S6)),
            ("--spacing-8", pixels(spacing::S8)),
            ("--spacing-12", pixels(spacing::S12)),
            ("--spacing-16", pixels(spacing::S16)),
            // Sizes stored as spacing tokens.
            ("--spacing-swatch", pixels(size::SWATCH)),
            ("--spacing-meter", pixels(size::METER)),
            ("--spacing-icon", pixels(size::ICON)),
            ("--spacing-key-cap", pixels(size::KEY_CAP)),
            ("--spacing-tick", pixels(size::TICK)),
            ("--spacing-cell-editor", pixels(size::CELL_EDITOR)),
            ("--spacing-icon-button", pixels(size::ICON_BUTTON)),
            ("--spacing-control", pixels(size::CONTROL)),
            ("--spacing-row", pixels(size::ROW)),
            ("--spacing-row-category", pixels(size::ROW_CATEGORY)),
            ("--spacing-control-lg", pixels(size::CONTROL_LG)),
            ("--spacing-row-checklist", pixels(size::ROW_CHECKLIST)),
            ("--spacing-title-area", pixels(size::TITLE_AREA)),
            ("--spacing-review-row", pixels(size::REVIEW_ROW)),
            // Radius.
            ("--radius-swatch", pixels(radius::SWATCH)),
            ("--radius-sm", pixels(radius::SM)),
            ("--radius-md", pixels(radius::MD)),
            ("--radius-lg", pixels(radius::LG)),
            ("--radius-window", pixels(radius::WINDOW)),
            ("--radius-full", pixels(radius::FULL)),
        ])
    }

    /// The 0.2 export's tokens, as written.
    fn v0_2_json_tokens() -> BTreeMap<String, String> {
        let export: serde_json::Value =
            serde_json::from_str(V0_2_JSON).expect("design/0.2/tokens.json is valid JSON");
        assert_eq!(export["source"]["fileName"], "Orre 0.2");
        assert_eq!(export["source"]["fileId"], "01M96BW4NX5DV7265JGQA72AN6");
        export["tokens"]
            .as_array()
            .expect("design/0.2/tokens.json has a tokens array")
            .iter()
            .map(|token| {
                let field = |key: &str| {
                    token[key]
                        .as_str()
                        .unwrap_or_else(|| panic!("token {token} has no string {key:?}"))
                        .to_owned()
                };
                (field("name"), field("value"))
            })
            .collect()
    }

    fn v0_2_css_tokens() -> BTreeMap<String, String> {
        V0_2_CSS
            .lines()
            .filter_map(|line| line.trim().strip_suffix(';')?.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect()
    }

    #[test]
    fn v0_2_matches_the_0_2_token_export() {
        let exported = v0_2_json_tokens();
        let code = v0_2_code_tokens();
        assert_eq!(exported.len(), 128, "design/0.2/tokens.json token count");
        assert_eq!(code.len(), 128, "v0_2 constants mapped to the export");
        assert_eq!(
            v0_2_css_tokens(),
            exported,
            "design/0.2/tokens.css and tokens.json disagree"
        );

        for name in exported.keys() {
            let code_value = code
                .get(name.as_str())
                .unwrap_or_else(|| panic!("0.2 token {name} has no constant in tokens::v0_2"));
            assert_eq!(
                code_value,
                resolve(&exported, name),
                "{name} drifted from design/0.2/tokens.json"
            );
        }
        for name in code.keys() {
            assert!(
                exported.contains_key(*name),
                "{name} is mapped in tokens::v0_2 but missing from design/0.2/tokens.json"
            );
        }
    }

    #[test]
    fn v0_2_dialogs_are_760_and_600_and_0_1_is_untouched() {
        assert_eq!(v0_2::size::DIALOG, px(760.));
        assert_eq!(v0_2::size::DIALOG_NARROW, px(600.));
        assert_eq!(size::DIALOG, px(440.));
        assert_eq!(size::DIALOG_WIDE, px(760.));
    }
}

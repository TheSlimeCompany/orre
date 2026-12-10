//! The segmented control, inspector size (`docs/DESIGN.md` → "Components" →
//! **Segmented control**; Paper `NR-0`, and the export dialog's CSV / JSON,
//! `HAJ-0`): a 28px `field` track, radius 6, 2px padding; segments radius
//! 4 with 12px inline padding, labels 12/16 500. The chosen segment has the
//! `control-active` fill and a `text` label; the others `text-muted`.
//!
//! Custom (`DESIGN.md` → "Implementing in GPUI": the stock segmented tabs
//! are 24 or 32px). Each segment is the unstyled `gpui-base` toggle: a Tab
//! stop, pressed when chosen, activated with Space or Enter.
//!
//! The panel size (the Import dialog's File / Map / Review, Paper `6E4-0`,
//! built for M3.4): a 30px track, radius 8, as wide as the caller says,
//! segments sharing it equally (radius 6, centred labels); the chosen one
//! adds the inset highlight. A segment that can't be chosen yet (a step
//! not reachable) is at `opacity-disabled` and isn't a Tab stop.
//!
//! The inspector size can fill its row ([`Segmented::fill`]): the segments
//! share the track equally with centred labels, the rest as above (D6.5's
//! Share and the link dialog's Kind, Paper `C3E-0`, `EX7-0`; M3.11).
//!
//! [`Segmented::v0_2`] opts the inspector size, unfilled, into 0.2's
//! segmented control (SLI-200, Pablo's ruling on the issue; `DESIGN.md` →
//! "Choices"): a 30px `ground` track (2 + 26 + 2), `radius-md`, an inset
//! 1px `hairline` edge (`hairline-strong` in a dialog,
//! [`Segmented::in_dialog`]), 2px between segments. Labels 13/16 with 10px
//! inline padding; the segments share the widest label's width. The chosen
//! one: a `surface-hover` fill, `radius-sm`, the top highlight, its label
//! `ink` 500; the others `muted` 400, hovered `surface` with an `ink-2`
//! label. Keyboard focus: the inset 2px `accent-text` ring. A segment that
//! can't be chosen is at `opacity-disabled`, without hover. Only Export's
//! CSV / JSON uses it; the panel and filled sizes stay 0.1.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Rgba,
    SharedString, Styled as _, Window, div,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::shadow::Shadow;
use crate::theme::tokens::typography::TextRole;
use crate::theme::tokens::{
    color, opacity, radius, shadow, size, spacing, typography, v0_2, weight,
};
use crate::ui::text::TextRoleExt as _;
use gpui_kit::Pixels;

type Choose = std::rc::Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// A segment's label: 12/16 500.
const LABEL: TextRole = TextRole {
    weight: weight::MEDIUM,
    ..typography::BODY
};

/// Which segmented control is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// 0.1's inspector size; `fill` shares its row.
    Inspector { fill: bool },
    /// 0.1's panel size, this wide.
    Panel(Pixels),
    /// 0.2's control; `in_dialog` takes the stronger edge.
    V0_2 { in_dialog: bool },
}

/// What the track draws.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    height: Pixels,
    radius: Pixels,
    fill: Rgba,
    /// The inset edge, if any.
    edge: Option<Shadow>,
    padding: Pixels,
    /// Between segments.
    gap: Pixels,
}

/// What a segment draws, chosen or not.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Segment {
    radius: Pixels,
    padding_x: Pixels,
    fill: Option<Rgba>,
    /// The chosen segment's inset highlight, if any.
    highlight: Option<Shadow>,
    label: TextRole,
    text: Rgba,
    /// The fill and label colour while hovered: unchosen, enabled segments
    /// only. `None` leaves that part as it is.
    hover_fill: Option<Rgba>,
    hover_text: Option<Rgba>,
    /// The keyboard focus ring, inset.
    ring: Rgba,
    /// A segment that can't be chosen.
    disabled_opacity: f32,
}

impl Kind {
    fn track(self) -> Track {
        match self {
            Self::Inspector { .. } => Track {
                height: size::CONTROL,
                radius: radius::MD,
                fill: color::FIELD,
                edge: None,
                padding: spacing::S0_5,
                gap: Pixels::ZERO,
            },
            Self::Panel(_) => Track {
                height: size::CONTROL_LG,
                radius: radius::SURFACE,
                ..Self::Inspector { fill: false }.track()
            },
            Self::V0_2 { in_dialog } => Track {
                height: v0_2::size::CONTROL,
                radius: v0_2::radius::MD,
                fill: v0_2::color::GROUND,
                edge: Some(if in_dialog {
                    v0_2::shadow::HAIRLINE_STRONG
                } else {
                    v0_2::shadow::HAIRLINE
                }),
                padding: v0_2::spacing::S0_5,
                gap: v0_2::spacing::S0_5,
            },
        }
    }

    fn segment(self, chosen: bool) -> Segment {
        match self {
            Self::Inspector { .. } | Self::Panel(_) => {
                let panel = matches!(self, Self::Panel(_));
                Segment {
                    radius: if panel { radius::MD } else { radius::SM },
                    padding_x: spacing::S3,
                    fill: chosen.then_some(color::CONTROL_ACTIVE),
                    highlight: (chosen && panel).then_some(shadow::INSET_HIGHLIGHT),
                    label: LABEL,
                    text: if chosen {
                        color::TEXT
                    } else {
                        color::TEXT_MUTED
                    },
                    // Tabs hover to `hover` ("Interaction states").
                    hover_fill: (!chosen).then_some(color::HOVER),
                    hover_text: None,
                    ring: color::IRIS,
                    disabled_opacity: opacity::DISABLED,
                }
            }
            Self::V0_2 { .. } => Segment {
                radius: v0_2::radius::SM,
                padding_x: v0_2::spacing::S2_5,
                fill: chosen.then_some(v0_2::color::SURFACE_HOVER),
                highlight: chosen.then_some(v0_2::shadow::HIGHLIGHT),
                label: TextRole {
                    weight: if chosen {
                        v0_2::weight::MEDIUM
                    } else {
                        v0_2::weight::REGULAR
                    },
                    ..v0_2::typography::LABEL
                },
                text: if chosen {
                    v0_2::color::INK
                } else {
                    v0_2::color::MUTED
                },
                hover_fill: (!chosen).then_some(v0_2::color::SURFACE),
                hover_text: (!chosen).then_some(v0_2::color::INK_2),
                ring: v0_2::color::ACCENT_TEXT,
                disabled_opacity: v0_2::opacity::DISABLED,
            },
        }
    }

    /// Whether the segments share the track's width: equally (0.1's panel
    /// and filled sizes), or each as wide as the widest label (0.2).
    fn shared(self) -> bool {
        !matches!(self, Self::Inspector { fill: false })
    }
}

/// A segmented control choosing one of its segments.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    segments: Vec<(SharedString, SharedString)>,
    chosen: SharedString,
    /// The panel size's width; `None` is the inspector size.
    panel: Option<Pixels>,
    /// The inspector size, as wide as its row.
    fill: bool,
    /// 0.2's control, for the unfilled inspector size.
    v0_2: bool,
    /// Inside a dialog: 0.2's stronger edge.
    in_dialog: bool,
    disabled: Vec<SharedString>,
    on_choose: Option<Choose>,
}

impl Segmented {
    /// A control with `chosen` (a segment's key) chosen.
    pub fn new(id: impl Into<ElementId>, chosen: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            segments: Vec::new(),
            chosen: chosen.into(),
            panel: None,
            fill: false,
            v0_2: false,
            in_dialog: false,
            disabled: Vec::new(),
            on_choose: None,
        }
    }

    /// Draws the panel size, `width` wide (Paper `6E4-0`).
    pub fn panel(mut self, width: Pixels) -> Self {
        self.panel = Some(width);
        self
    }

    /// Draws the inspector size as wide as its row, the segments sharing it
    /// equally (Paper `C3E-0`).
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Draws 0.2's control (see the module docs). Only for the inspector
    /// size, unfilled: the panel and filled sizes keep the 0.1 look.
    pub fn v0_2(mut self) -> Self {
        self.v0_2 = true;
        self
    }

    /// Gives 0.2's control the `hairline-strong` edge of a control inside a
    /// dialog.
    pub fn in_dialog(mut self) -> Self {
        self.in_dialog = true;
        self
    }

    /// Marks the segment `key` as one that can't be chosen yet.
    pub fn disabled(mut self, key: impl Into<SharedString>, disabled: bool) -> Self {
        if disabled {
            self.disabled.push(key.into());
        }
        self
    }

    /// Adds a segment after the others.
    pub fn segment(mut self, key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.segments.push((key.into(), label.into()));
        self
    }

    /// Runs `handler` with a segment's key when it's chosen.
    pub fn on_choose(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_choose = Some(std::rc::Rc::new(handler));
        self
    }

    fn kind(&self) -> Kind {
        match self.panel {
            Some(width) => Kind::Panel(width),
            None if self.v0_2 && !self.fill => Kind::V0_2 {
                in_dialog: self.in_dialog,
            },
            None => Kind::Inspector { fill: self.fill },
        }
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let kind = self.kind();
        let v0_2 = matches!(kind, Kind::V0_2 { .. });
        // Segments share the track: the panel size, or a filled inspector
        // size. 0.2's take equal grid columns instead.
        let shared = kind.shared() && !v0_2;
        let track = kind.track();
        let count = self.segments.len();
        let segments = self.segments.into_iter().map(|(key, label)| {
            let chosen = key == self.chosen;
            let disabled = self.disabled.contains(&key);
            let look = kind.segment(chosen);
            let id = ElementId::Name(format!("{}-{key}", self.id).into());
            let focus = window
                .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone();
            let on_choose = self.on_choose.clone();
            let hover = (!disabled)
                .then_some((look.hover_fill, look.hover_text))
                .filter(|hover| *hover != (None, None));
            let toggle = gpui_kit::base::Toggle::new(id)
                .pressed(chosen)
                .disabled(disabled)
                .accessibility_label(label.clone())
                .when(!disabled, |this| this.track_focus(&focus))
                .h_full()
                .px(look.padding_x)
                .when(shared, |this| {
                    this.flex().flex_1().items_center().justify_center()
                })
                .when(v0_2, |this| {
                    this.flex().flex_1().items_center().justify_center()
                })
                .rounded(look.radius)
                .when_some(look.fill, |this, fill| this.bg(fill))
                .when_some(look.highlight, |this, highlight| {
                    this.shadow(vec![highlight.box_shadow()])
                })
                .text_role(look.label)
                .text_color(look.text)
                .when_some(hover, |this, (fill, text)| {
                    this.hover(move |style| {
                        let style = match fill {
                            Some(fill) => style.bg(fill),
                            None => style,
                        };
                        match text {
                            Some(text) => style.text_color(text),
                            None => style,
                        }
                    })
                })
                .when_some(on_choose.filter(|_| !disabled), |this, handler| {
                    this.on_change(move |_, _, window, cx| handler(&key, window, cx))
                })
                .child(label);
            div()
                .flex()
                .h_full()
                .when(shared, |this| this.flex_1())
                .when(disabled, |this| this.opacity(look.disabled_opacity))
                .rounded(look.radius)
                .child(toggle)
                .focus_visible_ring_in(&focus, look.ring, FocusRingPlacement::Inset, window)
        });
        div()
            .id(self.id.clone())
            .flex()
            .flex_none()
            .p(track.padding)
            .bg(track.fill)
            .h(track.height)
            .rounded(track.radius)
            .when_some(track.edge, |this, edge| {
                this.shadow(vec![edge.box_shadow()])
            })
            .map(|this| match kind {
                Kind::Panel(width) => this.w(width),
                Kind::Inspector { fill } => this.when(fill, |this| this.w_full()),
                // Equal columns as wide as the widest label: a grid of
                // `minmax(min-content, 1fr)` columns sized to its content.
                Kind::V0_2 { .. } => this
                    .grid()
                    .grid_cols_min_content(count as u16)
                    .grid_rows(1)
                    .gap(track.gap),
            })
            .children(segments)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, FocusHandle, Render, TestAppContext, VisualTestContext,
        WindowOptions, px,
    };

    use super::*;

    /// `#RRGGBB` as an opaque colour, as the tokens write it.
    fn rgb(hex: u32) -> Rgba {
        let [_, r, g, b] = hex.to_be_bytes();
        Rgba {
            r: f32::from(r) / 255.,
            g: f32::from(g) / 255.,
            b: f32::from(b) / 255.,
            a: 1.,
        }
    }

    #[test]
    fn the_0_2_control_follows_pablos_spec() {
        let plain = Kind::V0_2 { in_dialog: false };
        let dialog = Kind::V0_2 { in_dialog: true };
        let track = plain.track();
        assert_eq!(track.height, px(30.));
        assert_eq!(track.radius, px(6.));
        assert_eq!(track.fill, v0_2::color::GROUND);
        assert_eq!(track.edge, Some(v0_2::shadow::HAIRLINE));
        assert_eq!(track.padding, px(2.));
        assert_eq!(track.gap, px(2.));
        assert_eq!(dialog.track().edge, Some(v0_2::shadow::HAIRLINE_STRONG));

        // Selected: `surface-hover`, `radius-sm`, the top highlight, `ink`
        // 500, no hover.
        let chosen = plain.segment(true);
        assert_eq!(chosen.radius, px(4.));
        assert_eq!(chosen.padding_x, px(10.));
        assert_eq!(chosen.fill, Some(v0_2::color::SURFACE_HOVER));
        assert_eq!(chosen.highlight, Some(v0_2::shadow::HIGHLIGHT));
        assert_eq!(chosen.text, v0_2::color::INK);
        assert_eq!(chosen.label.weight, v0_2::weight::MEDIUM);
        assert_eq!(
            (chosen.label.size, chosen.label.line_height),
            (px(13.), px(16.))
        );
        assert_eq!((chosen.hover_fill, chosen.hover_text), (None, None));

        // Default: `muted` 400; hovered `surface` with an `ink-2` label.
        let other = plain.segment(false);
        assert_eq!(other.fill, None);
        assert_eq!(other.highlight, None);
        assert_eq!(other.text, v0_2::color::MUTED);
        assert_eq!(other.label.weight, v0_2::weight::REGULAR);
        assert_eq!(other.hover_fill, Some(v0_2::color::SURFACE));
        assert_eq!(other.hover_text, Some(v0_2::color::INK_2));

        // Focused: inset `accent-text`. Disabled: 40%.
        for segment in [chosen, other] {
            assert_eq!(segment.ring, v0_2::color::ACCENT_TEXT);
            assert_eq!(segment.disabled_opacity, 0.4);
        }
    }

    /// SLI-200 is opt-in: only the unfilled inspector size takes 0.2, and
    /// every 0.1 size keeps 0.1's values, so a change to one fails here.
    #[test]
    fn the_0_1_control_is_unchanged() {
        let kind = |control: Segmented| control.kind();
        assert_eq!(
            kind(Segmented::new("s", "a")),
            Kind::Inspector { fill: false }
        );
        assert_eq!(
            kind(Segmented::new("s", "a").v0_2().in_dialog()),
            Kind::V0_2 { in_dialog: true }
        );
        assert_eq!(
            kind(Segmented::new("s", "a").fill().v0_2()),
            Kind::Inspector { fill: true }
        );
        assert_eq!(
            kind(Segmented::new("s", "a").panel(px(300.)).v0_2()),
            Kind::Panel(px(300.))
        );

        let inspector = Kind::Inspector { fill: false };
        let filled = Kind::Inspector { fill: true };
        let panel = Kind::Panel(px(300.));
        for kind in [inspector, filled] {
            assert_eq!(
                kind.track(),
                Track {
                    height: px(28.),
                    radius: px(6.),
                    fill: rgb(0x1F1F22),
                    edge: None,
                    padding: px(2.),
                    gap: px(0.),
                }
            );
        }
        assert_eq!(
            panel.track(),
            Track {
                height: px(30.),
                radius: px(8.),
                ..inspector.track()
            }
        );
        assert!(!inspector.shared() && filled.shared() && panel.shared());

        // 12/16 500 labels, `text` chosen and `text-muted` not; `hover` on
        // the others; an `iris` ring; `opacity-disabled`.
        let label = TextRole {
            weight: weight::MEDIUM,
            ..typography::BODY
        };
        assert_eq!((label.size, label.line_height), (px(12.), px(16.)));
        let highlight = Shadow {
            offset_y: px(1.),
            blur: px(0.),
            spread: px(0.),
            color: Rgba {
                a: f32::from(0x0A_u8) / 255.,
                ..rgb(0xFFFFFF)
            },
            inset: true,
        };
        for (kind, radius, chosen_highlight) in [
            (inspector, px(4.), None),
            (filled, px(4.), None),
            (panel, px(6.), Some(highlight)),
        ] {
            let base = Segment {
                radius,
                padding_x: px(12.),
                fill: None,
                highlight: None,
                label,
                text: rgb(0x8E8E93),
                hover_fill: Some(rgb(0x26262A)),
                hover_text: None,
                ring: rgb(0xA5A0F0),
                disabled_opacity: 0.4,
            };
            assert_eq!(kind.segment(false), base);
            assert_eq!(
                kind.segment(true),
                Segment {
                    fill: Some(rgb(0x2C2C30)),
                    highlight: chosen_highlight,
                    text: rgb(0xEDEDEF),
                    hover_fill: None,
                    ..base
                }
            );
        }
    }

    /// A focusable stop, then Export's format control in 0.2, with a third
    /// segment that can't be chosen.
    struct Format {
        start: FocusHandle,
        chosen: SharedString,
    }

    impl Render for Format {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .p(px(8.))
                .flex()
                .flex_col()
                .child(div().track_focus(&self.start).size(px(8.)))
                .child(
                    Segmented::new("format", self.chosen.clone())
                        .v0_2()
                        .in_dialog()
                        .segment("csv", "CSV")
                        .segment("json", "JSON")
                        .segment("later", "Spreadsheet")
                        .disabled("later", true)
                        .on_choose(cx.listener(|this: &mut Self, key: &SharedString, _, cx| {
                            this.chosen = key.clone();
                            cx.notify();
                        })),
                )
        }
    }

    fn redraw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn press(key: &str, cx: &mut VisualTestContext) {
        let key = key.to_owned();
        cx.update(move |window, cx| window.press(&key, cx));
        redraw(cx);
    }

    fn open(cx: &mut TestAppContext) -> (Entity<Format>, VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::component::install(cx);
        });
        let (window, format) = cx
            .update(|cx| {
                gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
                    cx.new(|cx| Format {
                        start: cx.focus_handle().tab_stop(true),
                        chosen: "csv".into(),
                    })
                })
            })
            .expect("open test window");
        let mut cx = VisualTestContext::from_window(window, cx);
        redraw(&mut cx);
        cx.update(|window, cx| {
            let start = format.read(cx).start.clone();
            start.focus(window, cx);
        });
        redraw(&mut cx);
        (format, cx)
    }

    fn chosen(format: &Entity<Format>, cx: &mut VisualTestContext) -> SharedString {
        cx.update(|_, cx| format.read(cx).chosen.clone())
    }

    /// The 0.2 control keeps the segments' mechanics: each is a Tab stop
    /// chosen with Space, Enter or a click; one that can't be chosen
    /// ignores all three.
    #[gpui_kit::test]
    fn the_0_2_control_chooses_as_before(cx: &mut TestAppContext) {
        let (format, mut cx) = open(cx);
        let cx = &mut cx;

        press("tab", cx);
        press("tab", cx);
        press("space", cx);
        assert_eq!(chosen(&format, cx), "json", "Space");
        press("shift-tab", cx);
        press("enter", cx);
        assert_eq!(chosen(&format, cx), "csv", "Enter");
        cx.update(|window, cx| window.click("format-json", cx));
        redraw(cx);
        assert_eq!(chosen(&format, cx), "json", "a click");
        cx.update(|window, cx| window.click("format-later", cx));
        redraw(cx);
        assert_eq!(chosen(&format, cx), "json", "not the disabled segment");
    }

    /// The segments share the widest label's width ("Spreadsheet").
    #[gpui_kit::test]
    fn the_0_2_segments_share_the_widest_labels_width(cx: &mut TestAppContext) {
        let (_, mut cx) = open(cx);
        let cx = &mut cx;
        let width = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, _| window.find(id).bounds().size.width)
        };
        let csv = width("format-csv", cx);
        let json = width("format-json", cx);
        let later = width("format-later", cx);
        assert_eq!(csv, json);
        assert_eq!(json, later);
        assert!(csv > px(20.), "wider than its padding: {csv:?}");
    }
}

//! Fields (`docs/DESIGN.md` → "Components" → **Inspector field row**,
//! **Select**; Paper `JY-0`, `KA-0`, `KK-0`): the label-and-control rows of
//! the inspector, and the search field of the table's toolbar.
//!
//! Text entry is the stock `Input`, styled per instance ([`text_input`]):
//! its dark-mode fill is the border colour at 30%, so no theme value gives
//! `field` with a `hairline` border. [`Field`] shows a value that isn't
//! typed in place (a date), and [`SelectField`] is a select's closed
//! state, the trigger for its menu.
//!
//! [`text_input_v0_2`] is the opt-in 0.2 well (`DESIGN.md` → "Fields"); the
//! functions above it keep the 0.1 look.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, BoxShadow, ClickEvent, ElementId, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gpui_kit::{Div, Pixels};

use crate::theme::tokens::shadow::Shadow;
use crate::theme::tokens::{color, font, leading, radius, size, spacing, text, typography, v0_2};
use crate::ui::icon::Glyph;
use crate::ui::marker::Marker;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A label and its control: 28px, the label in a 64px `text-muted` column,
/// the control filling the rest.
#[derive(IntoElement)]
pub struct FieldRow {
    label: SharedString,
    control: AnyElement,
}

impl FieldRow {
    pub fn new(label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            label: label.into(),
            control: control.into_any_element(),
        }
    }
}

impl RenderOnce for FieldRow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .w_full()
            .h(size::CONTROL)
            .child(
                div()
                    .flex_none()
                    .w(size::FIELD_LABEL)
                    .whitespace_nowrap()
                    .text_role(typography::BODY)
                    .text_color(color::TEXT_MUTED)
                    .child(self.label),
            )
            .child(div().flex().flex_1().min_w_0().child(self.control))
    }
}

/// The field surface: `field` fill, radius 6, 28px, filling its row.
fn surface() -> gpui_kit::Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .h(size::CONTROL)
        .rounded(radius::MD)
        .bg(color::FIELD)
}

/// A value shown in a field and edited elsewhere (the date picker): 8px
/// inline padding, the value in `text`, in Geist Mono for dates and figures.
#[derive(IntoElement)]
pub struct Field {
    value: SharedString,
    mono: bool,
}

impl Field {
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            mono: false,
        }
    }

    /// Sets the value in Geist Mono: a date, an amount or a count.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        surface().gap(spacing::S1_5).px(spacing::S2).child(
            div()
                .min_w_0()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_role(if self.mono {
                    typography::MONO_AMOUNT
                } else {
                    typography::BODY
                })
                .text_color(color::TEXT)
                .child(self.value),
        )
    }
}

/// What leads a select's value.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SelectLead {
    Marker(Marker),
    /// A value that never leaves the app (a person, D6.5's Owed by): the
    /// 10px lock in `text-muted`.
    Private,
    /// The agent's suggestion: a 10px sparkle.
    Suggested,
}

/// A select, closed: the value and an 8px chevron in `text-muted`, 10px
/// left and 8px right padding.
///
/// A category's value leads with its marker; a value the agent suggested
/// leads with the sparkle and is in `moldavite-text`; a placeholder
/// ("Choose a category") is in `text-muted`. Clicking it opens the menu,
/// which the owner draws.
#[derive(IntoElement)]
pub struct SelectField {
    id: ElementId,
    value: SharedString,
    lead: Option<SelectLead>,
    hint: Option<SharedString>,
    /// Words that finish the value, in `text-muted` ("25th of the month").
    tail: Option<SharedString>,
    /// A mono figure before the chevron, in `text-secondary`.
    amount: Option<SharedString>,
    placeholder: bool,
    mono: bool,
    on_click: Option<ClickHandler>,
}

impl SelectField {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
            lead: None,
            hint: None,
            tail: None,
            amount: None,
            placeholder: false,
            mono: false,
            on_click: None,
        }
    }

    /// Sets the value in Geist Mono, the hint staying in UI type: a date
    /// format (`DD/MM/YYYY`, the Import dialog's Format, Paper `5ZQ-0`) or a
    /// date ("31 Oct 2026 · latest passing check", the lock dialog, Paper
    /// `9MQ-0`).
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// Leads the value with a category marker.
    pub fn marker(mut self, marker: Marker) -> Self {
        self.lead = Some(SelectLead::Marker(marker));
        self
    }

    /// Leads the value with the 10px lock: a local name that never leaves
    /// the app (D6.5's Owed by, Paper `CBI-0`).
    pub fn private(mut self) -> Self {
        self.lead = Some(SelectLead::Private);
        self
    }

    /// Ends the value with `amount` in mono `text-secondary`, before the
    /// chevron (D6.5's Owed by: the person's part, Paper `CBL-0`).
    pub fn amount(mut self, amount: impl Into<SharedString>) -> Self {
        self.amount = Some(amount.into());
        self
    }

    /// Marks the value as the agent's suggestion, not yet approved.
    pub fn suggested(mut self) -> Self {
        self.lead = Some(SelectLead::Suggested);
        self
    }

    /// Follows the value with `hint` after a `·`, in `text-muted`
    /// ("Aggregate · totals only", Paper `GZI-0`).
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Finishes the value with `tail` in `text-muted`, after a space: "25th
    /// *of the month*" (Settings' start day, Paper `K57-0`).
    pub fn tail(mut self, tail: impl Into<SharedString>) -> Self {
        self.tail = Some(tail.into());
        self
    }

    /// Shows the value as a placeholder: nothing is chosen yet.
    pub fn placeholder(mut self, placeholder: bool) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Runs `handler` when the select is clicked: open its menu.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    fn value_color(&self) -> Rgba {
        if self.placeholder {
            color::TEXT_MUTED
        } else if self.lead == Some(SelectLead::Suggested) {
            color::MOLDAVITE_TEXT
        } else {
            color::TEXT
        }
    }
}

impl RenderOnce for SelectField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let value_color = self.value_color();
        // The sparkle is 2px wider than a marker, so a 2px tighter gap keeps
        // the value in the marker's lane, as in the table.
        let gap = if matches!(self.lead, Some(SelectLead::Suggested | SelectLead::Private)) {
            spacing::S1_5
        } else {
            spacing::S2
        };
        let value = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(gap)
            .when_some(self.lead, |this, lead| {
                this.child(match lead {
                    SelectLead::Marker(marker) => marker.render().into_any_element(),
                    SelectLead::Suggested => Glyph::Sparkle
                        .render_at(size::ICON_XS)
                        .text_color(color::MOLDAVITE)
                        .into_any_element(),
                    SelectLead::Private => Glyph::Lock
                        .render()
                        .text_color(color::TEXT_MUTED)
                        .into_any_element(),
                })
            })
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(typography::BODY)
                    .text_color(value_color)
                    .map(|this| {
                        if self.mono {
                            this.flex()
                                .child(div().text_role(typography::MONO_AMOUNT).child(self.value))
                        } else {
                            this.child(self.value)
                        }
                    })
                    .when_some(self.hint, |this, hint| {
                        this.flex().child(
                            div()
                                .text_color(color::TEXT_MUTED)
                                .child(format!("\u{a0}· {hint}")),
                        )
                    })
                    .when_some(self.tail, |this, tail| {
                        this.flex().child(
                            div()
                                .text_color(color::TEXT_MUTED)
                                .child(format!("\u{a0}{tail}")),
                        )
                    }),
            );
        surface()
            .id(self.id)
            .gap(spacing::S1_5)
            .pl(spacing::S2_5)
            .pr(spacing::S2)
            .child(value)
            .when_some(self.amount, |this, amount| {
                this.child(
                    div()
                        .flex_none()
                        .text_role(typography::MONO_AMOUNT)
                        .text_color(color::TEXT_SECONDARY)
                        .child(amount),
                )
            })
            .child(Glyph::ChevronDown.render().text_color(color::TEXT_MUTED))
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

/// The stock text input styled as an Orre field: `field` fill, radius 6,
/// 28px, 8px inline padding, body type; placeholder in `text-muted`.
///
/// Chain more styles on the result: a `hairline` border and a leading icon
/// for the toolbar's search field ([`search_input`]).
pub fn text_input(state: &Entity<InputState>) -> Input {
    Input::new(state)
        .h(size::CONTROL)
        .px(spacing::S2)
        .gap(spacing::S1_5)
        .rounded(radius::MD)
        .bg(color::FIELD)
        .border_0()
        .font_family(font::UI)
        .text_size(text::SM)
        .line_height(leading::UI)
}

/// Where a 0.2 field well sits and whether it's in error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldWell {
    /// Inside a dialog: the edge is `hairline-strong` instead of
    /// `hairline`.
    pub in_dialog: bool,
    /// The value is wrong: an inset 1px `broken` edge. Pair it with the
    /// sentence under the field that says what to do; never colour alone.
    pub error: bool,
}

/// `edges` as GPUI shadows, for `Styled::shadow`, which takes a `Vec`.
pub(crate) fn box_shadows(edges: [Option<Shadow>; 2]) -> Vec<BoxShadow> {
    edges
        .into_iter()
        .flatten()
        .map(Shadow::box_shadow)
        .collect()
}

impl FieldWell {
    /// The well's edges while `focused`: an inset 1px `hairline` (or
    /// `hairline-strong` in a dialog); focused, an inset 1px `accent` and a
    /// 3px `accent-soft` glow; in error, the inset 1px `broken`, which wins
    /// over focus.
    ///
    /// Index 0 is the inset edge, always `Some`; index 1 the glow, `Some`
    /// only while focused and not in error.
    pub fn edges(self, focused: bool) -> [Option<Shadow>; 2] {
        if self.error {
            [Some(v0_2::shadow::FIELD_ERROR), None]
        } else if focused {
            [
                Some(v0_2::shadow::FIELD_FOCUS),
                Some(v0_2::shadow::FIELD_GLOW),
            ]
        } else if self.in_dialog {
            [Some(v0_2::shadow::HAIRLINE_STRONG), None]
        } else {
            [Some(v0_2::shadow::HAIRLINE), None]
        }
    }
}

/// The stock text input as a 0.2 field well (`DESIGN.md` → "Fields"):
/// `ground` fill, `radius-md`, 30px (`spacing-control`), 10px inline
/// padding, the value in `text-label` `ink`, and the edges [`FieldWell`]
/// gives. Edges are inset shadows, so focus and error don't move the text;
/// the stock border and focus border are off.
///
/// Opt-in: [`text_input`] and the fields built on it keep the 0.1 look.
pub fn text_input_v0_2(
    state: &Entity<InputState>,
    well: FieldWell,
    window: &Window,
    cx: &App,
) -> Input {
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    Input::new(state)
        .bordered(false)
        .h(v0_2::size::CONTROL)
        .px(v0_2::spacing::S2_5)
        .gap(v0_2::spacing::S2)
        .rounded(v0_2::radius::MD)
        .bg(v0_2::color::GROUND)
        .text_color(v0_2::color::INK)
        .font_family(v0_2::font::SANS)
        .text_size(v0_2::text::LABEL)
        .line_height(v0_2::leading::LABEL)
        .shadow(box_shadows(well.edges(focused)))
}

/// The table's search field: a [`text_input`] with a `hairline` border,
/// 10px inline padding and a search icon, `--container-search-field` wide.
pub fn search_input(state: &Entity<InputState>) -> Input {
    text_input(state)
        .prefix(Glyph::Search.render().text_color(color::TEXT_MUTED))
        .w(size::SEARCH_FIELD)
        .flex_none()
        .px(spacing::S2_5)
        .gap(spacing::S2)
        .border(size::HAIRLINE)
        .border_color(color::HAIRLINE)
}

/// An amount field (Paper `8JE-0`, New account → Balance): the currency's
/// symbol in mono `text-faint`, then the amount in Geist Mono. The
/// placeholder ("Optional") is in UI type, so the font follows the value.
pub fn amount_input(
    state: &Entity<InputState>,
    prefix: impl Into<SharedString>,
    cx: &App,
) -> Input {
    let typed = !state.read(cx).value().is_empty();
    text_input(state)
        .prefix(
            div()
                .text_role(typography::MONO_AMOUNT)
                .text_color(color::TEXT_FAINT)
                .child(prefix.into()),
        )
        .when(typed, |this| this.font_family(font::MONO))
}

/// A date field typed as text, `17 Nov 2026`: 112px
/// (`--container-field-date`, M3.P5: wide enough for a two-digit day and the
/// caret), Geist Mono. No picker is drawn yet (`DESIGN.md` → "Accounts
/// management").
pub fn date_input(state: &Entity<InputState>) -> Input {
    text_input(state)
        .flex_none()
        .w(size::FIELD_DATE)
        .font_family(font::MONO)
}

/// A value that can't be changed here, followed by a 10px `icon-faint`
/// lock (Paper `8GJ-0`, the inspector's Currency once the account holds
/// money): no field fill, 8px inline padding, the value in `text`.
#[derive(IntoElement)]
pub struct LockedValue {
    value: SharedString,
    mono: bool,
}

impl LockedValue {
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            mono: false,
        }
    }

    /// Sets the value in Geist Mono: a currency code.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }
}

impl RenderOnce for LockedValue {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(spacing::S1_5)
            .px(spacing::S2)
            .child(
                // A long value (the bank's note, M3.9) truncates before the
                // lock rather than pushing it out.
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(if self.mono {
                        typography::MONO_AMOUNT
                    } else {
                        typography::BODY
                    })
                    .text_color(color::TEXT)
                    .child(self.value),
            )
            .child(Glyph::Lock.render().text_color(color::ICON_FAINT))
    }
}

/// A caption under a form saying what's wrong with it, in `danger`
/// (composed for M3.2: no field error state is drawn).
pub fn error_caption(text: impl Into<SharedString>) -> Div {
    div()
        .text_role(typography::CAPTION)
        .text_color(color::DANGER)
        .child(text.into())
}

/// A caption: 11/14 `text-muted`, wrapping.
pub fn caption(text: impl Into<SharedString>) -> Div {
    div()
        .text_role(typography::CAPTION)
        .text_color(color::TEXT_MUTED)
        .child(text.into())
}

/// The width of a date lane in a list of dated rows: 48px for `9 Nov`
/// (Paper `8GJ-0`), 56px when a row shows a year, `2 Oct 25` (D6.9).
pub fn date_lane(with_year: bool) -> Pixels {
    if with_year {
        spacing::S6 * 2. + spacing::S2
    } else {
        spacing::S6 * 2.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{contrast, over};

    #[test]
    fn the_0_2_well_follows_the_fields_spec() {
        let only = |edge| [Some(edge), None];
        let plain = FieldWell::default();
        assert_eq!(plain.edges(false), only(v0_2::shadow::HAIRLINE));
        let dialog = FieldWell {
            in_dialog: true,
            ..plain
        };
        assert_eq!(dialog.edges(false), only(v0_2::shadow::HAIRLINE_STRONG));
        for well in [plain, dialog] {
            let focused = well.edges(true);
            assert_eq!(
                focused,
                [
                    Some(v0_2::shadow::FIELD_FOCUS),
                    Some(v0_2::shadow::FIELD_GLOW),
                ]
            );
            assert_eq!(box_shadows(focused).len(), 2);
        }
        let error = FieldWell {
            error: true,
            ..plain
        };
        assert_eq!(error.edges(false), only(v0_2::shadow::FIELD_ERROR));
        assert_eq!(error.edges(true), only(v0_2::shadow::FIELD_ERROR));
        assert_eq!(box_shadows(error.edges(true)).len(), 1);

        // Edges are inset 1px, the glow an outer 3px.
        let glow = v0_2::shadow::FIELD_GLOW;
        assert!(!glow.inset);
        assert_eq!(glow.spread, gpui_kit::px(3.));
        for edge in [
            v0_2::shadow::HAIRLINE,
            v0_2::shadow::HAIRLINE_STRONG,
            v0_2::shadow::FIELD_FOCUS,
            v0_2::shadow::FIELD_ERROR,
        ] {
            assert!(edge.inset);
            assert_eq!(edge.spread, gpui_kit::px(1.));
        }
    }

    #[test]
    fn the_0_2_well_reads() {
        // The value on the `ground` well.
        let value = contrast(v0_2::color::INK, v0_2::color::GROUND);
        assert!(value >= 4.5, "value: {value:.2}:1");
        // The focus edge and the error edge are indicators on the well; the
        // glow is `accent-soft` over whatever is behind the field.
        for (edge, name) in [
            (v0_2::color::ACCENT, "accent"),
            (v0_2::color::BROKEN, "broken"),
        ] {
            let ratio = contrast(edge, v0_2::color::GROUND);
            assert!(ratio >= 3., "{name} edge: {ratio:.2}:1");
        }
        let glow = over(v0_2::color::ACCENT_SOFT, v0_2::color::GROUND);
        assert!(contrast(glow, v0_2::color::GROUND) > 1.);
    }
}

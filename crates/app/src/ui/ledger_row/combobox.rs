//! The category cell editor and the category combobox (`docs/DESIGN.md` →
//! "Cell editor and category combobox"; SLI-144, SLI-153): the Ledger
//! row's category cell while it is edited, and the same control in the
//! review sheet's row (SLI-165).
//!
//! Presentation only. The view owns the text field's state, which option
//! is active, what was typed, and what a pick, ↵, ⇥ or esc does; these draw
//! what it says.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, HighlightStyle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Rgba, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TestSupportExt as _, Window, div,
};

use super::{CategoryLook, category_marker, cell_box};
use crate::theme::tokens::size::HAIRLINE;
use crate::theme::tokens::v0_2::{color, radius, shadow, size, spacing, typography, weight};
use crate::ui::icon::Glyph;
use crate::ui::menu;
use crate::ui::text::TextRoleExt as _;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type PickHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// An option's name.
pub(crate) const NAME_COLOR: Rgba = color::INK_2;
/// The typed letters in each option's name (at 500).
pub(crate) const TYPED_COLOR: Rgba = color::INK;
/// Trailing hints, the T key and the hint strip.
pub(crate) const HINT_COLOR: Rgba = color::FAINT;
/// The top line ("3 rows to Shopping").
pub(crate) const TOP_LINE_COLOR: Rgba = color::MUTED;
/// The + and ⇄ icons.
pub(crate) const ICON_COLOR: Rgba = color::MUTED;

/// The hint strip that closes the combobox.
pub const HINTS: &str = "↵ assign · ⇥ next uncategorised · esc";

/// How many options show before the rest scroll: as many as the app's
/// menus show (`transactions`' `MENU_ROWS`). "New category", "Mark as a
/// transfer…" and the hint strip stay under the scroll, always in reach.
pub const MAX_OPTIONS: f32 = 8.;

/// "Mark as a transfer…", the combobox's last item.
pub const MARK_AS_TRANSFER: &str = "Mark as a transfer…";

/// The category cell while it is edited: the cell's box (26 tall,
/// `radius-sm`, reaching 9px left of the lane so the text stays put) as a
/// `ground` well with the field focus ring, holding the view's text field,
/// and the [`CategoryCombobox`] 4px under it.
#[derive(IntoElement)]
pub struct CategoryCellEditor {
    id: SharedString,
    field: AnyElement,
    combobox: Option<CategoryCombobox>,
    above: bool,
}

impl CategoryCellEditor {
    /// The editor `id` around `field` (the view's text input).
    pub fn new(id: impl Into<SharedString>, field: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            field: field.into_any_element(),
            combobox: None,
            above: false,
        }
    }

    /// Opens the combobox 4px above the editor instead: there's no room
    /// under it (the owner decides, after trying to scroll it into view).
    pub fn above(mut self, above: bool) -> Self {
        self.above = above;
        self
    }

    /// Opens `combobox` 4px under the editor, drawn over the rows below.
    pub fn combobox(mut self, combobox: CategoryCombobox) -> Self {
        self.combobox = Some(combobox);
        self
    }
}

impl RenderOnce for CategoryCellEditor {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        cell_box()
            .id(self.id)
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .relative()
            .bg(color::GROUND)
            .shadow(vec![
                shadow::FIELD_FOCUS.box_shadow(),
                shadow::FIELD_GLOW.box_shadow(),
            ])
            .child(div().flex_1().min_w_0().child(self.field))
            .when_some(self.combobox, |this, combobox| {
                this.child(at_cell(combobox, self.above))
            })
    }
}

/// Anchors `popover` where the combobox opens: 4px under the category
/// cell's box (26 tall), at its left, drawn over the rows below and kept
/// inside the window. The cell's box (or the editor) must be `relative`.
/// The E reason popover opens here too.
pub(crate) fn under_cell(popover: impl IntoElement) -> gpui_kit::Div {
    menu::below(size::CELL_EDITOR + spacing::S1, popover)
}

/// [`under_cell`], or flipped 4px above the cell's box when `above`: on the
/// last rows, where the list can't scroll it into view.
pub(crate) fn at_cell(popover: impl IntoElement, above: bool) -> gpui_kit::Div {
    if above {
        menu::above(spacing::S1, popover)
    } else {
        under_cell(popover)
    }
}

/// One category the combobox offers.
#[derive(Clone, Debug, PartialEq)]
pub struct ComboOption {
    pub name: SharedString,
    pub look: CategoryLook,
    /// Trailing faint text ("this month 12").
    pub hint: Option<SharedString>,
}

impl ComboOption {
    /// An option with no hint.
    pub fn new(name: impl Into<SharedString>, look: CategoryLook) -> Self {
        Self {
            name: name.into(),
            look,
            hint: None,
        }
    }

    /// Ends the option with `hint` in faint.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// Which item of the combobox the keys act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboItem {
    /// The option at this index.
    Option(usize),
    /// "New category “…”…".
    New,
    /// "Mark as a transfer…".
    Transfer,
}

/// The category combobox: a popover (`container-popover` 272, `surface`,
/// `radius-lg`, 4px padding, popover shadow). An optional top line ("3
/// rows to Shopping"), the options (30 tall: swatch, name with the typed
/// letters in 500 `ink`, a trailing hint; the active one `surface-hover`),
/// "New category “eat”…", a separator, "Mark as a transfer…" T, and the
/// hint strip.
///
/// Elements: `{id}`, `{id}-top`, `{id}-options` (scrolling past
/// [`MAX_OPTIONS`]), `{id}-option-{index}`, `{id}-new`, `{id}-transfer`,
/// `{id}-hints`.
#[derive(IntoElement)]
pub struct CategoryCombobox {
    id: SharedString,
    top_line: Option<SharedString>,
    options: Vec<ComboOption>,
    active: Option<ComboItem>,
    typed: SharedString,
    new_category: Option<SharedString>,
    mark_transfer: bool,
    on_pick: Option<PickHandler>,
    on_new: Option<ClickHandler>,
    on_transfer: Option<ClickHandler>,
    scroll: Option<ScrollHandle>,
}

impl CategoryCombobox {
    /// A combobox with no options, no top line and nothing typed, offering
    /// "Mark as a transfer…".
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            top_line: None,
            options: Vec::new(),
            active: None,
            typed: SharedString::default(),
            new_category: None,
            mark_transfer: true,
            on_pick: None,
            on_new: None,
            on_transfer: None,
            scroll: None,
        }
    }

    /// Its height as drawn, for the owner to keep it in view: the padding,
    /// up to [`MAX_OPTIONS`] options, the top line, "New category", "Mark
    /// as a transfer…" and the hint strip, each with its separator.
    pub fn height(&self) -> Pixels {
        let separator = HAIRLINE + spacing::S1 * 2.;
        let options = (self.options.len() as f32).min(MAX_OPTIONS);
        let mut height = spacing::S1 * 2. + size::CONTROL * options + spacing::S1 + size::CONTROL;
        if self.top_line.is_some() {
            height += size::CONTROL + separator;
        }
        if self.new_category.is_some() {
            height += size::CONTROL;
        }
        if self.mark_transfer {
            height += separator + size::CONTROL;
        }
        height
    }

    /// Scrolls the options through `handle`, so the owner can bring the
    /// active one into view.
    pub fn scroll(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// Opens with `line` ("3 rows to Shopping"), for a selection.
    pub fn top_line(mut self, line: impl Into<SharedString>) -> Self {
        self.top_line = Some(line.into());
        self
    }

    /// The categories offered, in order.
    pub fn options(mut self, options: Vec<ComboOption>) -> Self {
        self.options = options;
        self
    }

    /// The item the keys act on, drawn `surface-hover`.
    pub fn active(mut self, item: Option<ComboItem>) -> Self {
        self.active = item;
        self
    }

    /// What was typed: its letters are drawn 500 `ink` in each option.
    pub fn typed(mut self, typed: impl Into<SharedString>) -> Self {
        self.typed = typed.into();
        self
    }

    /// Offers "New category “`name`”…" after the options.
    pub fn new_category(mut self, name: impl Into<SharedString>) -> Self {
        self.new_category = Some(name.into());
        self
    }

    /// Offers "Mark as a transfer…", or not (the default is to).
    pub fn mark_transfer(mut self, offered: bool) -> Self {
        self.mark_transfer = offered;
        self
    }

    /// Runs `handler` with an option's index when it is clicked.
    pub fn on_pick(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(handler));
        self
    }

    /// Runs `handler` when "New category …" is clicked.
    pub fn on_new(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_new = Some(Box::new(handler));
        self
    }

    /// Runs `handler` when "Mark as a transfer…" is clicked.
    pub fn on_transfer(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_transfer = Some(Box::new(handler));
        self
    }
}

/// Where `typed` first occurs in `name`, ignoring case, as a byte range
/// of `name`; `None` when nothing is typed or it isn't there.
pub(crate) fn typed_range(name: &str, typed: &str) -> Option<Range<usize>> {
    let typed: Vec<char> = typed.chars().collect();
    if typed.is_empty() {
        return None;
    }
    let chars: Vec<(usize, char)> = name.char_indices().collect();
    (0..chars.len()).find_map(|start| {
        let window = chars.get(start..start + typed.len())?;
        let matches = window
            .iter()
            .zip(&typed)
            .all(|((_, a), b)| a.to_lowercase().eq(b.to_lowercase()));
        matches.then(|| {
            let end = chars
                .get(start + typed.len())
                .map_or(name.len(), |(index, _)| *index);
            chars[start].0..end
        })
    })
}

/// An option's fill: `surface-hover` when active, else none.
pub(crate) fn item_fill(active: bool) -> Option<Rgba> {
    active.then_some(color::SURFACE_HOVER)
}

/// An option's name, the typed letters in 500 `ink`.
fn name_text(name: &SharedString, typed: &str) -> StyledText {
    let text = StyledText::new(name.clone());
    match typed_range(name, typed) {
        Some(range) => text.with_highlights([(
            range,
            HighlightStyle {
                color: Some(TYPED_COLOR.into()),
                font_weight: Some(weight::MEDIUM),
                ..HighlightStyle::default()
            },
        )]),
        None => text,
    }
}

/// A 30px item of the combobox: 8px inline padding and gap, `radius-sm`.
/// Callers add `.test_support()`.
pub(crate) fn item(id: SharedString, active: bool) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(spacing::S2)
        .w_full()
        .h(size::CONTROL)
        .px(spacing::S2)
        .rounded(radius::SM)
        .cursor_pointer()
        .text_role(typography::BODY)
        .text_color(NAME_COLOR)
        .when_some(item_fill(active), |this, fill| this.bg(fill))
        .hover(|style| style.bg(color::SURFACE_HOVER))
}

/// The 1px hairline between groups, 4px above and below.
fn separator() -> gpui_kit::Div {
    div()
        .flex_none()
        .w_full()
        .h(HAIRLINE)
        .my(spacing::S1)
        .bg(color::HAIRLINE)
}

impl RenderOnce for CategoryCombobox {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = self.id;
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));
        let typed = self.typed;
        let active = self.active;
        let on_pick = self.on_pick;

        let options = self.options.into_iter().enumerate().map(|(index, option)| {
            let on_pick = on_pick.clone();
            item(
                part(&format!("option-{index}")),
                active == Some(ComboItem::Option(index)),
            )
            .test_support()
            .aria_label(option.name.clone())
            .child(category_marker(option.look, 1.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .overflow_hidden()
                    .child(name_text(&option.name, &typed)),
            )
            .when_some(option.hint, |this, hint| {
                this.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .text_color(HINT_COLOR)
                        .child(hint),
                )
            })
            .when_some(on_pick, |this, handler| {
                this.on_click(move |_, window, cx| handler(index, window, cx))
            })
        });

        popover_frame(id.clone())
            .test_support()
            .when_some(self.top_line, |this, line| {
                this.child(
                    div()
                        .id(part("top"))
                        .test_support()
                        .flex()
                        .items_center()
                        .h(size::CONTROL)
                        .px(spacing::S2)
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .text_color(TOP_LINE_COLOR)
                        .aria_label(line.clone())
                        .child(line),
                )
                .child(separator())
            })
            .child(
                div()
                    .id(part("options"))
                    .test_support()
                    .flex()
                    .flex_col()
                    .max_h(size::CONTROL * MAX_OPTIONS)
                    .overflow_y_scroll()
                    .when_some(self.scroll, |this, scroll| this.track_scroll(&scroll))
                    .children(options),
            )
            .when_some(self.new_category, |this, name| {
                let label = SharedString::from(format!("New category “{name}”…"));
                this.child(
                    item(part("new"), active == Some(ComboItem::New))
                        .test_support()
                        .aria_label(label.clone())
                        .child(Glyph::Plus.render_at(spacing::S3).text_color(ICON_COLOR))
                        .child(label)
                        .when_some(self.on_new, |this, handler| {
                            this.on_click(move |event, window, cx| handler(event, window, cx))
                        }),
                )
            })
            .when(self.mark_transfer, |this| {
                this.child(separator()).child(
                    item(part("transfer"), active == Some(ComboItem::Transfer))
                        .test_support()
                        .aria_label(MARK_AS_TRANSFER)
                        .child(
                            Glyph::Transfer
                                .render_at(spacing::S3)
                                .text_color(ICON_COLOR),
                        )
                        .child(div().flex_1().child(MARK_AS_TRANSFER))
                        .child(
                            div()
                                .flex_none()
                                .text_role(typography::META)
                                .text_color(HINT_COLOR)
                                .child("T"),
                        )
                        .when_some(self.on_transfer, |this, handler| {
                            this.on_click(move |event, window, cx| handler(event, window, cx))
                        }),
                )
            })
            .child(hint_strip(part("hints"), HINTS).test_support())
    }
}

/// The combobox's popover: `container-popover` 272, `surface`,
/// `radius-lg`, 4px padding, the hairline-strong ring and popover shadow.
/// It occludes: a click on it is its own, not the rows' below.
/// Callers add `.test_support()`.
pub(crate) fn popover_frame(id: SharedString) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .occlude()
        .flex()
        .flex_col()
        .w(size::POPOVER)
        .p(spacing::S1)
        .rounded(radius::LG)
        .bg(color::SURFACE)
        .shadow(vec![
            shadow::HIGHLIGHT.box_shadow(),
            shadow::HAIRLINE_STRONG.box_shadow(),
            shadow::POPOVER.box_shadow(),
        ])
}

/// The faint meta strip that closes a popover, hairline above: `text`.
/// Callers add `.test_support()`.
pub(crate) fn hint_strip(
    id: SharedString,
    text: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .aria_label(text)
        .flex()
        .items_center()
        .mt(spacing::S1)
        .pt(spacing::S1)
        .px(spacing::S2)
        .h(size::CONTROL)
        .border_t_1()
        .border_color(color::HAIRLINE)
        .whitespace_nowrap()
        .text_role(typography::META)
        .text_color(HINT_COLOR)
        .child(text)
}

#[cfg(test)]
mod tests;

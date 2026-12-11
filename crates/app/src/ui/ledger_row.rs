//! The 0.2 Ledger row (`docs/DESIGN.md` → "Ledger row" and "Ledger: a
//! register edited in the row"; SLI-144, SLI-153).
//!
//! One transaction per 32px line, full width, in fixed lanes: select 16 ·
//! date 52 · description fills · category 200 · account 140 · amount 110,
//! with 16px gaps and 24px side padding. Drawn with
//! [`tokens::v0_2`](crate::theme::tokens::v0_2) only.
//!
//! Presentation only: [`LedgerRow`] takes its lanes preformatted
//! ([`LedgerCells`]) and its [`RowState`] from the view, and holds no edit
//! state and no write logic. The view owns what a click does, which row is
//! focused or selected, and when the category cell is an editor.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};

use crate::theme::tokens::shadow::Shadow;
use crate::theme::tokens::v0_2::{color, radius, shadow, size, spacing, typography, weight};
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;

pub(crate) mod combobox;
mod frame;
mod opened;

pub use combobox::{
    CategoryCellEditor, CategoryCombobox, ComboItem, ComboOption, HINTS, MARK_AS_TRANSFER,
    MAX_OPTIONS,
};
pub use frame::{FooterLeft, LedgerFooter, LedgerHeader};
pub use opened::{BankFact, FROM_THE_BANK, NOTE_WIDTH, OpenedRow, bank_width, description_inset};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The `group` name on a row, which its select box and category cell
/// follow on hover.
const GROUP: &str = "orre-ledger-row";

/// The debug selector on a focused row's accent bar, for tests.
pub(crate) const BAR_SELECTOR: &str = "orre-ledger-row-bar";

/// How far the category cell's box (its hover box and the cell editor)
/// reaches left of the lane, so the text stays in its lane (`DESIGN.md` →
/// "Cell editor and category combobox": offset 9px left, 8px padding).
pub(crate) const CELL_OFFSET: Pixels = px(9.);

/// The width of the hollow swatch's ring, the empty select box's ring
/// (`DESIGN.md` → "Elevation": 1.5px for hollow swatches, rings and the
/// empty select box).
pub(crate) const RING: f32 = 1.5;

/// What the row is doing (`DESIGN.md` → "Ledger row", the state table).
/// Editing and Opened are focused too: they draw the focused fill and bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowState {
    /// No fill; the pointer's hover still draws [`RowState::Hover`]'s look.
    #[default]
    Rest,
    /// `surface`, the empty select box, the editable cell's hairline box.
    Hover,
    /// The list cursor: `surface-hover` and the 2px `accent` bar.
    Focused,
    /// `iris-soft` and the filled select box.
    Selected,
    /// Focused, the category cell an editor
    /// ([`LedgerRow::category_editor`]).
    Editing,
    /// Focused, with the opened row drawn under it by the view.
    Opened,
}

impl RowState {
    /// Whether the row is the list cursor: focused, editing or opened.
    pub fn is_focused(self) -> bool {
        matches!(self, Self::Focused | Self::Editing | Self::Opened)
    }
}

/// How the category lane marks its category.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CategoryLook {
    /// An 8px swatch in the category's colour, the name in `ink-2`.
    Swatch(Rgba),
    /// The hollow `attention` swatch and the name in `attention`: the only
    /// colour in a calm register.
    #[default]
    Uncategorised,
    /// A 10px ⇄ in place of the swatch; the name and amount in `muted`.
    Transfer,
}

/// A row's lanes, formatted by the caller: dates, money (or the privacy
/// mask) and names arrive as the text to draw.
#[derive(Clone, Debug, Default)]
pub struct LedgerCells {
    /// "17 Nov".
    pub date: SharedString,
    /// The user's name for the row, else the bank's text.
    pub description: SharedString,
    /// The note, drawn faint after the description on the same line.
    pub note: Option<SharedString>,
    /// The category's name ("Uncategorised", "Transfer to Savings").
    pub category: SharedString,
    pub category_look: CategoryLook,
    /// The account's name; drawn only with [`LedgerRow::account_column`].
    pub account: SharedString,
    /// "−£12.40", or "£3,180.00" for money in (no sign).
    pub amount: SharedString,
    /// Money in: the amount at 500.
    pub money_in: bool,
    /// The amount in the currency spent ("€48.00"), when it differs: a
    /// second line under the amount, display only.
    pub original: Option<SharedString>,
    /// A leg of a suggested transfer pair: a ⇄ after the description, until
    /// the pair is confirmed (T) and the row counts as a transfer.
    pub suggested_transfer: bool,
    /// Excluded, with the reason tag's text ("Excluded · duplicate of 17
    /// Nov"): dates and account `faint`, text `muted`, the swatch at half
    /// opacity, the amount muted and struck through.
    pub excluded: Option<SharedString>,
}

/// How a row's select box shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectBox {
    /// Not drawn (its lane stays).
    Hidden,
    /// `inset 0 0 0 1.5px indicator`.
    Empty,
    /// Filled `accent` with an `on-accent` check.
    Checked,
}

/// The ⇄ after a suggested pair's description: `attention`, as the pair
/// waits on the user (T confirms it).
pub(crate) const SUGGESTED_COLOR: Rgba = color::ATTENTION;

/// What the suggested-transfer marker says, on hover and to a reader.
pub const SUGGESTED_TRANSFER: &str =
    "Suggested transfer: counted as income or spending until you confirm it (T)";

/// The original-currency line under the amount.
pub(crate) const ORIGINAL_COLOR: Rgba = color::MUTED;

/// A selected row's fill: `iris-soft` #988EFE1C (Pablo, point 3, ruled by
/// Aris), under the `accent` select box and focus bar.
pub(crate) const SELECTED_FILL: Rgba = crate::theme::tokens::color::IRIS_SOFT;

/// What a row's state does to the row (`DESIGN.md` → "Ledger row").
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowLook {
    /// `None`: the register's `ground` shows through.
    pub fill: Option<Rgba>,
    /// The 2px `accent` bar on the left edge.
    pub bar: bool,
    pub select_box: SelectBox,
    /// The editable category cell's hairline box.
    pub cell_box: bool,
}

impl RowLook {
    /// The look of `state`, `selected` from the select box. Selected and
    /// focused combine: the `accent-tint` fill with the bar.
    pub(crate) fn of(state: RowState, selected: bool) -> Self {
        let selected = selected || state == RowState::Selected;
        let hovered = state == RowState::Hover;
        let fill = if selected {
            Some(SELECTED_FILL)
        } else if state.is_focused() {
            Some(color::SURFACE_HOVER)
        } else if hovered {
            Some(color::SURFACE)
        } else {
            None
        };
        let select_box = if selected {
            SelectBox::Checked
        } else if hovered {
            SelectBox::Empty
        } else {
            SelectBox::Hidden
        };
        Self {
            fill,
            bar: state.is_focused(),
            select_box,
            cell_box: hovered,
        }
    }
}

/// What a row's content does to its cells' colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellLook {
    pub date: Rgba,
    pub description: Rgba,
    pub note: Rgba,
    pub category: Rgba,
    pub account: Rgba,
    pub amount: Rgba,
    pub amount_weight: FontWeight,
    pub swatch_opacity: f32,
    pub struck: bool,
}

impl CellLook {
    pub(crate) fn of(cells: &LedgerCells) -> Self {
        let excluded = cells.excluded.is_some();
        let transfer = cells.category_look == CategoryLook::Transfer;
        Self {
            date: if excluded { color::FAINT } else { color::MUTED },
            description: if excluded { color::MUTED } else { color::INK },
            note: color::FAINT,
            category: match cells.category_look {
                CategoryLook::Uncategorised => color::ATTENTION,
                CategoryLook::Transfer => color::MUTED,
                CategoryLook::Swatch(_) if excluded => color::MUTED,
                CategoryLook::Swatch(_) => color::INK_2,
            },
            account: if excluded { color::FAINT } else { color::MUTED },
            amount: if excluded || transfer {
                color::MUTED
            } else {
                color::INK
            },
            amount_weight: if cells.money_in {
                weight::MEDIUM
            } else {
                weight::REGULAR
            },
            swatch_opacity: if excluded { 0.5 } else { 1. },
            struck: excluded,
        }
    }
}

impl CellLook {
    /// The look on a selected row's iris fill: its meta text (date, note,
    /// account) `muted`, never `faint` (Pablo, point 3).
    pub(crate) fn selected(self) -> Self {
        let lift = |text: Rgba| {
            if text == color::FAINT {
                color::MUTED
            } else {
                text
            }
        };
        Self {
            date: lift(self.date),
            note: lift(self.note),
            account: lift(self.account),
            ..self
        }
    }
}

/// An inset ring `width` wide in `color`, as `DESIGN.md` → "Elevation"
/// draws borders (never changing a box's size).
pub(crate) fn ring(width: f32, color: Rgba) -> Shadow {
    Shadow {
        offset_y: px(0.),
        blur: px(0.),
        spread: px(width),
        color,
        inset: true,
    }
}

/// The category cell's box: `spacing-cell-editor` (26) tall, `radius-sm`,
/// reaching [`CELL_OFFSET`] left of the category lane and ending 8px past
/// its text, so the box's content starts where the lane does.
pub(crate) fn cell_box() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(spacing::S2)
        .h(size::CELL_EDITOR)
        .w(size::COLUMN_CATEGORY + CELL_OFFSET)
        .ml(-CELL_OFFSET)
        .pl(CELL_OFFSET)
        .pr(spacing::S2)
        .rounded(radius::SM)
}

/// The category's mark: its 8px swatch (at `opacity`), the hollow
/// `attention` swatch, or a 10px ⇄ for a transfer.
pub(crate) fn category_marker(look: CategoryLook, opacity: f32) -> AnyElement {
    match look {
        CategoryLook::Swatch(fill) => div()
            .flex_none()
            .size(size::SWATCH)
            .rounded(radius::SWATCH)
            .bg(fill)
            .opacity(opacity)
            .into_any_element(),
        CategoryLook::Uncategorised => div()
            .flex_none()
            .size(size::SWATCH)
            .rounded(radius::SWATCH)
            .shadow(vec![ring(RING, color::ATTENTION).box_shadow()])
            .into_any_element(),
        CategoryLook::Transfer => Glyph::Transfer
            .render_at(spacing::S2_5)
            .text_color(color::MUTED)
            .into_any_element(),
    }
}

/// A 1px line in `color` under an element, inset so it takes no room: the
/// `hairline-soft` under each row, the `hairline` under the header.
fn divider(color: Rgba) -> Shadow {
    Shadow {
        offset_y: px(-1.),
        blur: px(0.),
        spread: px(0.),
        color,
        inset: true,
    }
}

/// One Ledger row.
///
/// ```
/// use orre_app::ui::ledger_row::{LedgerCells, LedgerRow, RowState};
///
/// let _row = LedgerRow::new(
///     "txn-42",
///     LedgerCells {
///         date: "17 Nov".into(),
///         description: "Blue Bottle".into(),
///         category: "Uncategorised".into(),
///         account: "Current account".into(),
///         amount: "−£4.50".into(),
///         ..Default::default()
///     },
/// )
/// .state(RowState::Focused)
/// .account_column(false);
/// ```
#[derive(IntoElement)]
pub struct LedgerRow {
    id: SharedString,
    cells: LedgerCells,
    state: RowState,
    selected: bool,
    account_column: bool,
    category_editor: Option<AnyElement>,
    cell_popover: Option<AnyElement>,
    popover_above: bool,
    on_click: Option<ClickHandler>,
    on_select: Option<ClickHandler>,
    on_category_click: Option<ClickHandler>,
}

impl LedgerRow {
    /// A row at rest, not selected, with the Account column. `id` names
    /// the row's element; its lanes are `{id}-select`, `{id}-date`,
    /// `{id}-description`, `{id}-category` (with the cell's box
    /// `{id}-cell` in it, unless an editor replaces it), `{id}-account` and
    /// `{id}-amount`.
    pub fn new(id: impl Into<SharedString>, cells: LedgerCells) -> Self {
        Self {
            id: id.into(),
            cells,
            state: RowState::Rest,
            selected: false,
            account_column: true,
            category_editor: None,
            cell_popover: None,
            popover_above: false,
            on_click: None,
            on_select: None,
            on_category_click: None,
        }
    }

    /// Sets what the row is doing.
    pub fn state(mut self, state: RowState) -> Self {
        self.state = state;
        self
    }

    /// Fills the select box (the row is in the selection), whatever its
    /// state.
    pub fn select_box(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Draws the Account lane, or leaves it out (below 896px of register
    /// the view drops it; the description takes its room).
    pub fn account_column(mut self, shown: bool) -> Self {
        self.account_column = shown;
        self
    }

    /// Draws `editor` in place of the category cell (the cell editor while
    /// [`RowState::Editing`]).
    pub fn category_editor(mut self, editor: impl IntoElement) -> Self {
        self.category_editor = Some(editor.into_any_element());
        self
    }

    /// Opens `popover` under the category cell, where the combobox opens
    /// (the E reason popover).
    pub fn cell_popover(mut self, popover: impl IntoElement) -> Self {
        self.cell_popover = Some(popover.into_any_element());
        self
    }

    /// Opens the [`Self::cell_popover`] above the cell instead of under it.
    pub fn popover_above(mut self, above: bool) -> Self {
        self.popover_above = above;
        self
    }

    /// Runs `handler` on a click on the row (`click_count` 2 for a double
    /// click), except on the select box and the category cell when they
    /// have their own handlers.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on a click on the select box, instead of the row's.
    pub fn on_select(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on a click on the category cell, instead of the
    /// row's.
    pub fn on_category_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_category_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for LedgerRow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let look = RowLook::of(self.state, self.selected);
        let cells = CellLook::of(&self.cells);
        let cells = if look.select_box == SelectBox::Checked {
            cells.selected()
        } else {
            cells
        };
        let id = self.id;
        let lane = |name: &str| SharedString::from(format!("{id}-{name}"));
        let LedgerCells {
            date,
            description,
            note,
            category,
            category_look,
            account,
            amount,
            excluded,
            original,
            suggested_transfer,
            ..
        } = self.cells;

        let select = div()
            .id(lane("select"))
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(size::ICON)
            .rounded(radius::SM)
            .map(|this| match look.select_box {
                SelectBox::Checked => this.bg(color::ACCENT).child(
                    Glyph::Check
                        .render_at(spacing::S3)
                        .text_color(color::ON_ACCENT),
                ),
                SelectBox::Empty => this.shadow(vec![ring(RING, color::INDICATOR).box_shadow()]),
                SelectBox::Hidden => this.group_hover(GROUP, |style| {
                    style.shadow(vec![ring(RING, color::INDICATOR).box_shadow()])
                }),
            })
            .when_some(self.on_select, |this, handler| {
                this.cursor_pointer().on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx)
                })
            });

        let text = |content: SharedString, color: Rgba| {
            div()
                .min_w_0()
                .whitespace_nowrap()
                .text_ellipsis()
                .overflow_hidden()
                .text_role(typography::BODY)
                .text_color(color)
                .child(content)
        };

        let date = div()
            .id(lane("date"))
            .test_support()
            .flex()
            .flex_none()
            .w(size::COLUMN_DATE)
            .child(text(date, cells.date));

        let description = div()
            .id(lane("description"))
            .test_support()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(spacing::S2_5)
            .child(text(description, cells.description).flex_shrink(1.))
            .when(suggested_transfer, |this| {
                this.child(
                    div()
                        .id(lane("suggested"))
                        .test_support()
                        .flex()
                        .flex_none()
                        .aria_label(SUGGESTED_TRANSFER)
                        .child(
                            Glyph::Transfer
                                .render_at(spacing::S2_5)
                                .text_color(SUGGESTED_COLOR),
                        )
                        .tooltip(crate::ui::undo_bar::full_text_tip(
                            SUGGESTED_TRANSFER.into(),
                        )),
                )
            })
            .when_some(note, |this, note| {
                this.child(text(note, cells.note).flex_shrink(1.))
            })
            .when_some(excluded, |this, reason| {
                this.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(size::KEY_CAP)
                        .px(spacing::S1_5)
                        .rounded(radius::SM)
                        .shadow(vec![shadow::HAIRLINE_STRONG.box_shadow()])
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .text_color(color::MUTED)
                        .child(reason),
                )
            });

        let category = div()
            .id(lane("category"))
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .w(size::COLUMN_CATEGORY)
            .h(size::ROW)
            .map(|this| match self.category_editor {
                Some(editor) => this.child(editor),
                None => this.child(
                    cell_box()
                        .id(lane("cell"))
                        .test_support()
                        .relative()
                        .when_some(self.cell_popover, |this, popover| {
                            this.child(combobox::at_cell(popover, self.popover_above))
                        })
                        .when(look.cell_box, |this| {
                            this.shadow(vec![shadow::HAIRLINE.box_shadow()])
                        })
                        .group_hover(GROUP, |style| {
                            style.shadow(vec![shadow::HAIRLINE.box_shadow()])
                        })
                        .child(category_marker(category_look, cells.swatch_opacity))
                        .child(text(category, cells.category)),
                ),
            })
            .when_some(self.on_category_click, |this, handler| {
                this.cursor_pointer().on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    handler(event, window, cx)
                })
            });

        let amount = div()
            .id(lane("amount"))
            .test_support()
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .w(size::COLUMN_AMOUNT)
            .child(
                text(amount, cells.amount)
                    .font_weight(cells.amount_weight)
                    .when(cells.struck, |this| this.line_through()),
            )
            .when_some(original, |this, original| {
                // 18 + 14: both lines inside the 32px row.
                this.child(
                    div()
                        .id(lane("original"))
                        .test_support()
                        .whitespace_nowrap()
                        .text_role(typography::META)
                        .line_height(spacing::S3_5)
                        .text_color(ORIGINAL_COLOR)
                        .child(original),
                )
            });

        div()
            .id(id.clone())
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .group(GROUP)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S4)
            .w_full()
            .h(size::ROW)
            .px(spacing::S6)
            .shadow(vec![divider(color::HAIRLINE_SOFT).box_shadow()])
            .map(|this| match look.fill {
                Some(fill) => this.bg(fill),
                None => this.hover(|style| style.bg(color::SURFACE)),
            })
            .child(select)
            .child(date)
            .child(description)
            .child(category)
            .when(self.account_column, |this| {
                this.child(
                    div()
                        .id(lane("account"))
                        .test_support()
                        .flex()
                        .flex_none()
                        .w(size::COLUMN_ACCOUNT)
                        .child(text(account, cells.account)),
                )
            })
            .child(amount)
            .when(look.bar, |this| {
                this.child(
                    div()
                        .when(cfg!(test), |this| {
                            this.debug_selector(|| BAR_SELECTOR.into())
                        })
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(spacing::S0_5)
                        .bg(color::ACCENT),
                )
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

#[cfg(test)]
mod tests;

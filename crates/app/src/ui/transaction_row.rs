//! The transactions table's parts (`docs/DESIGN.md` → "Data table
//! (Transactions)"; Paper `XJ-0`): [`TransactionHeader`], [`DayHeader`] and
//! [`TransactionRow`].
//!
//! The table sits directly on `canvas` and uses the list-row language: 28px
//! rows, radius 6, 8px inline padding, 12px between columns, no row
//! dividers. Columns: merchant (flexible, truncates), category (180px),
//! account (140px; hidden when the view is filtered to one account) and
//! amount (at least 96px, right-aligned, Geist Mono). The date lives in the
//! day header.
//!
//! These are presentation only. Virtualisation, sorting, keyboard movement
//! and the in-place category select belong to the table that owns the rows
//! (`crate::transactions`): the header reports clicks on its titles, and a
//! row reports a double-click on its category and shows the menu its owner
//! gives it there. Like [`ListRow`], a row wraps the stock `ListItem` and
//! draws the focus ring when its owner says it's the keyboard target.
//!
//! Amounts arrive formatted: sign, currency symbol and locale are the money
//! formatter's job (M1.5). `DESIGN.md` → "Money": a true minus (U+2212) for
//! outflows, a plus for inflows, and colour never carries the sign.
//!
//! [`ListRow`]: crate::ui::list_row::ListRow

use std::rc::Rc;

use gpui_kit::base::actions::Confirm;
use gpui_kit::component::list::ListItem;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, ClickEvent, Context, Div,
    ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _, Transformation,
    Window, div, radians,
};

use gpui_kit::base::TestSupportExt as _;

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::{color, motion, radius, shadow, size, spacing, typography};
use crate::ui::icon::Glyph;
use crate::ui::list_row::selection_bar;
use crate::ui::marker::Marker;
use crate::ui::text::TextRoleExt as _;
use crate::ui::tracked::Tracked;
use crate::ui::{PreviewState, muted_for};

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type SortHandler = Rc<dyn Fn(TransactionColumn, SortedBy, &mut Window, &mut App)>;

/// How a column title was asked to sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortedBy {
    /// A click. A title never takes focus from the mouse (its mouse-down is
    /// stopped), so the view puts focus where a click on the header always
    /// put it: on the table.
    Click,
    /// Enter or Space on the focused title, which keeps focus.
    Key,
}

/// A table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionColumn {
    Merchant,
    Category,
    Account,
    Amount,
    /// The first column while the table is one flat list (sorted by
    /// another column, M3.P13): clicking its title goes back to days. Not
    /// in [`Self::ALL`], the sortable titles.
    Date,
}

impl TransactionColumn {
    pub const ALL: [TransactionColumn; 4] = [
        TransactionColumn::Merchant,
        TransactionColumn::Category,
        TransactionColumn::Account,
        TransactionColumn::Amount,
    ];

    /// The element id of its header title.
    pub fn element_id(self) -> &'static str {
        match self {
            Self::Merchant => "sort-merchant",
            Self::Category => "sort-category",
            Self::Account => "sort-account",
            Self::Amount => "sort-amount",
            Self::Date => "sort-date",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Merchant => "Merchant",
            Self::Category => "Category",
            Self::Account => "Account",
            Self::Amount => "Amount",
            Self::Date => "Date",
        }
    }
}

/// One row's cells laid out in the table's columns. Header and rows share
/// it, so their columns line up. A row's cells clip what they hold, so long
/// text truncates; the header's titles fit, and theirs don't, so a focused
/// title's ring (drawn outside it) isn't cut off at the cell's edge.
fn columns(
    row: Div,
    clip: bool,
    date: Option<AnyElement>,
    merchant: impl IntoElement,
    category: impl IntoElement,
    account: Option<impl IntoElement>,
    amount: impl IntoElement,
) -> Div {
    let cell = |width| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .w(width)
            .min_w_0()
            .when(clip, |this| this.overflow_hidden())
    };
    row.flex()
        .items_center()
        .gap(spacing::S3)
        .when_some(date, |this, date| {
            this.child(cell(size::COLUMN_AMOUNT).child(date))
        })
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(spacing::S2)
                .min_w_0()
                .when(clip, |this| this.overflow_hidden())
                .child(merchant),
        )
        .child(cell(size::COLUMN_CATEGORY).child(category))
        .when_some(account, |this, account| {
            this.child(cell(size::COLUMN_ACCOUNT).child(account))
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_end()
                .gap(spacing::S1_5)
                .min_w(size::COLUMN_AMOUNT)
                .child(amount),
        )
}

/// Test selector on the category name, so layout tests can find its lane.
const CATEGORY_LABEL: &str = "orre-category-label";

/// One line of text that truncates with an ellipsis.
fn truncating(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.into())
}

/// The key context of a focused column title, where Enter and Space sort
/// (`DESIGN.md` → "Keyboard paths"). Its owner binds them to [`Confirm`]
/// here: deeper than the table's own context, so Enter sorts rather than
/// opening a row's category menu.
pub const TITLE_CONTEXT: &str = "OrreColumnTitle";

/// The table's column header: 28px, `canvas` fill (it stays put while the
/// rows scroll under it), bottom `hairline`, section-label type.
///
/// The column the table is sorted by has a `text` label and a chevron in
/// `icon-faint`, pointing down for Z–A or largest first and up otherwise;
/// the others are `text-muted`. With [`TransactionHeader::on_sort`], every
/// title is clickable and shows the chevron on hover. With
/// [`TransactionHeader::focus`] as well, each title is a Tab stop: focused
/// from the keyboard, it shows its chevron as on hover and the focus ring
/// 2px out (radius `radius-sm` + 2), and Enter or Space (bound in
/// [`TITLE_CONTEXT`]) sorts as a click does.
#[derive(IntoElement)]
pub struct TransactionHeader {
    sorted_by: Option<TransactionColumn>,
    descending: bool,
    show_account: bool,
    full_bleed: bool,
    /// The flat list's Date column first (M3.P13).
    date_column: bool,
    on_sort: Option<SortHandler>,
    /// Each title's focus handle, in [`TransactionColumn::ALL`]'s order.
    focus: Option<[FocusHandle; 4]>,
}

impl TransactionHeader {
    /// A header with every column and no sort column.
    pub fn new() -> Self {
        Self {
            sorted_by: None,
            descending: true,
            show_account: true,
            full_bleed: false,
            date_column: false,
            on_sort: None,
            focus: None,
        }
    }

    /// Marks the column the table is sorted by, largest or Z–A first.
    pub fn sorted_by(mut self, column: TransactionColumn) -> Self {
        self.sorted_by = Some(column);
        self.descending = true;
        self
    }

    /// Marks the column the table is sorted by, and which way.
    pub fn sorted(mut self, column: TransactionColumn, descending: bool) -> Self {
        self.sorted_by = Some(column);
        self.descending = descending;
        self
    }

    /// Runs `handler` with the column whose title was clicked, or sorted
    /// from the keyboard, and which of the two it was.
    pub fn on_sort(
        mut self,
        handler: impl Fn(TransactionColumn, SortedBy, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_sort = Some(Rc::new(handler));
        self
    }

    /// Makes each sortable title focusable with its handle (in
    /// [`TransactionColumn::ALL`]'s order; make them Tab stops), so the
    /// keyboard can sort. Needs [`Self::on_sort`].
    pub fn focus(mut self, handles: [FocusHandle; 4]) -> Self {
        self.focus = Some(handles);
        self
    }

    /// Spans the canvas edge to edge over a table body inset 8px
    /// (`DESIGN.md` → "Transactions"): 16px inline padding instead of 8, so
    /// the titles still line up with the rows' text.
    pub fn full_bleed(mut self, full_bleed: bool) -> Self {
        self.full_bleed = full_bleed;
        self
    }

    /// Shows the account column. Hide it, on the header and every row, when
    /// the table is filtered to one account.
    pub fn show_account(mut self, show: bool) -> Self {
        self.show_account = show;
        self
    }

    /// Puts the Date column first, as the rows of a flat list have it
    /// ([`TransactionRow::date`]). Its title has no chevron: clicking it
    /// goes back to days, newest first ([`TransactionColumn::Date`]).
    pub fn date_column(mut self, show: bool) -> Self {
        self.date_column = show;
        self
    }
}

impl Default for TransactionHeader {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for TransactionHeader {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let role = typography::SECTION_LABEL;
        let on_sort = self.on_sort.clone();
        let descending = self.descending;
        let title = |column: TransactionColumn| {
            let sorted = self.sorted_by == Some(column);
            let sortable = on_sort.is_some();
            let focus = self
                .focus
                .as_ref()
                .filter(|_| sortable)
                .and_then(|handles| {
                    TransactionColumn::ALL
                        .iter()
                        .position(|other| *other == column)
                        .map(|index| handles[index].clone())
                });
            // Focused from the keyboard: the chevron shows as on hover.
            let focused = focus
                .as_ref()
                .is_some_and(|focus| focus.is_focused(window) && window.last_input_was_keyboard());
            let group = column.element_id();
            let chevron = || {
                Glyph::ChevronDown
                    .render()
                    .text_color(color::ICON_FAINT)
                    .when(sorted && !descending, |this| {
                        this.with_transformation(Transformation::rotate(radians(
                            std::f32::consts::PI,
                        )))
                    })
            };
            let handler = on_sort.clone();
            // The chevron sits on the column's inner side, so no title moves:
            // before the right-aligned Amount (as Paper `XL-0` draws it),
            // after the others. Date has none: it isn't a sort.
            let lead = column == TransactionColumn::Amount;
            let dated = column == TransactionColumn::Date;
            let marker = || {
                (!dated && (sorted || sortable)).then(|| {
                    div()
                        .flex()
                        .flex_none()
                        .when(!sorted && !focused, |this| {
                            this.opacity(0.)
                                .group_hover(group, |style| style.opacity(1.))
                        })
                        .child(chevron())
                })
            };
            let title = div()
                .id(column.element_id())
                .group(group)
                .flex()
                .items_center()
                .gap(spacing::S1)
                .rounded(radius::SM)
                .when(lead, |this| this.children(marker()))
                .when_some(handler, |this, handler| {
                    let keyed = handler.clone();
                    this.cursor_pointer()
                        .on_click(move |_, window, cx| handler(column, SortedBy::Click, window, cx))
                        .when_some(focus.clone(), |this, focus| {
                            this.track_focus(&focus)
                                // Only Tab focuses a title: a press of any
                                // button (a right-click, a drag off it) would
                                // otherwise leave the keys with it.
                                .on_any_mouse_down(|_, window, _| window.prevent_default())
                                .key_context(TITLE_CONTEXT)
                                .on_action(move |_: &Confirm, window, cx| {
                                    cx.stop_propagation();
                                    keyed(column, SortedBy::Key, window, cx)
                                })
                        })
                })
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .overflow_hidden()
                        .text_color(if sorted {
                            color::TEXT
                        } else {
                            color::TEXT_MUTED
                        })
                        .child(Tracked::new(role, column.title())),
                )
                .when(!lead, |this| this.children(marker()))
                .test_support();
            match &focus {
                Some(focus) => title.focus_visible_ring(focus, FocusRingPlacement::Outside, window),
                None => title,
            }
        };
        columns(
            div()
                .flex_none()
                .h(size::CONTROL)
                .px(if self.full_bleed {
                    spacing::S4
                } else {
                    spacing::S2
                })
                .bg(color::CANVAS)
                .border_b(size::HAIRLINE)
                .border_color(color::HAIRLINE),
            false,
            self.date_column
                .then(|| title(TransactionColumn::Date).into_any_element()),
            title(TransactionColumn::Merchant),
            title(TransactionColumn::Category),
            self.show_account.then(|| title(TransactionColumn::Account)),
            title(TransactionColumn::Amount),
        )
    }
}

/// The header of one day's transactions: the date in 11/14 600
/// `text-secondary` and the day's net in mono 11/14 `text-muted`, on no
/// fill, 28px with 8px above.
///
/// Days are separated by a `hairline`, the table's only divider; the first
/// day has none.
#[derive(IntoElement)]
pub struct DayHeader {
    date: SharedString,
    net: SharedString,
    divided: bool,
}

impl DayHeader {
    /// A header with no divider above it. `date` and `net` arrive formatted
    /// ("Tue 14 Oct", "−£69.01").
    pub fn new(date: impl Into<SharedString>, net: impl Into<SharedString>) -> Self {
        Self {
            date: date.into(),
            net: net.into(),
            divided: false,
        }
    }

    /// Draws the `hairline` above the header that separates it from the day
    /// before. Every day but the first has one.
    pub fn divided(mut self, divided: bool) -> Self {
        self.divided = divided;
        self
    }
}

impl RenderOnce for DayHeader {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(size::CONTROL)
            .px(spacing::S2)
            .pt(spacing::S2)
            .when(self.divided, |this| {
                this.border_t(size::HAIRLINE).border_color(color::HAIRLINE)
            })
            .child(
                div()
                    .text_role(typography::CAPTION)
                    .font_weight(crate::theme::tokens::weight::STRONG)
                    .text_color(color::TEXT_SECONDARY)
                    .child(self.date),
            )
            .child(
                div()
                    .text_role(typography::MONO_VALUE)
                    .text_color(color::TEXT_MUTED)
                    .child(self.net),
            );
        // The 4px above the divider is padding on an outer box, not a
        // margin: a virtual list measures an item by its border box, so a
        // margin would overlap the next row.
        div()
            .flex()
            .flex_col()
            .flex_none()
            .when(self.divided, |this| this.pt(spacing::S1))
            .child(header)
    }
}

/// What a row shows in the category column.
#[derive(Clone, Debug, PartialEq)]
pub struct CategoryCell(CategoryKind, Option<SharedString>);

#[derive(Clone, Debug, PartialEq)]
enum CategoryKind {
    Assigned {
        name: SharedString,
        marker: Marker,
    },
    /// Money in that repays someone, with no category of its own (D6.5,
    /// Paper `FW1-0`): the marker lane left empty, the words in
    /// `text-secondary`.
    Repays {
        words: SharedString,
    },
    Uncategorised,
    Suggested {
        name: SharedString,
    },
    Transfer {
        label: SharedString,
    },
    /// Left out of totals (D6.3, Paper `3FE-0`): the 12px `excluded` icon
    /// in the marker lane and "Excluded · {reason}".
    Excluded {
        reason: SharedString,
    },
}

impl CategoryCell {
    /// A category: its 8×8 colour marker (radius 2) and its name in
    /// `text-secondary`. `marker` is the category's chart colour
    /// ([`color::CHART`]).
    pub fn assigned(name: impl Into<SharedString>, marker: Rgba) -> Self {
        Self::marked(name, Marker::Colour(marker))
    }

    /// A category with any marker: [`Marker::Other`] for "Other", which
    /// has no palette colour.
    pub fn marked(name: impl Into<SharedString>, marker: Marker) -> Self {
        Self(
            CategoryKind::Assigned {
                name: name.into(),
                marker,
            },
            None,
        )
    }

    /// Money in that repays claims or a person, with no category of its
    /// own: "Repays 2 claims", "Repays Sam" (D6.5).
    pub fn repays(words: impl Into<SharedString>) -> Self {
        Self(
            CategoryKind::Repays {
                words: words.into(),
            },
            None,
        )
    }

    /// Follows the name with how the row counts, in `text-muted`: " ·
    /// refund", " · shared", " · to claim" (D6.5, Paper `FQW-0`).
    pub fn suffix(mut self, words: impl Into<SharedString>) -> Self {
        self.1 = Some(words.into());
        self
    }

    /// No category yet: a dashed `text-muted` marker and "Uncategorised" in
    /// `text-muted`.
    pub fn uncategorised() -> Self {
        Self(CategoryKind::Uncategorised, None)
    }

    /// A category the agent proposed and the user hasn't approved: a 10px
    /// sparkle and the name in `moldavite-text`.
    pub fn suggested(name: impl Into<SharedString>) -> Self {
        Self(CategoryKind::Suggested { name: name.into() }, None)
    }

    /// A transfer between the user's own accounts ("Transfer · Holiday
    /// pot"). The whole row dims to `text-muted`, because transfers are
    /// left out of totals, and the merchant gets the ⇄ icon.
    pub fn transfer(label: impl Into<SharedString>) -> Self {
        Self(
            CategoryKind::Transfer {
                label: label.into(),
            },
            None,
        )
    }

    /// An excluded row (D6.3, Paper `3FE-0`): "Excluded · Bank error" after
    /// the 12px `excluded` icon. The merchant, account and amount go
    /// `text-muted` and the amount is struck through; selected, the muted
    /// text lifts to `text-secondary`, not `text`, so the row still reads as
    /// excluded.
    pub fn excluded(reason: impl Into<SharedString>) -> Self {
        Self(
            CategoryKind::Excluded {
                reason: reason.into(),
            },
            None,
        )
    }

    pub fn is_transfer(&self) -> bool {
        matches!(self.0, CategoryKind::Transfer { .. })
    }

    pub fn is_excluded(&self) -> bool {
        matches!(self.0, CategoryKind::Excluded { .. })
    }

    /// The category's name as a screen reader hears it.
    fn spoken(&self) -> SharedString {
        let name = match &self.0 {
            CategoryKind::Assigned { name, .. } => name.clone(),
            CategoryKind::Repays { words } => words.clone(),
            CategoryKind::Uncategorised => "Uncategorised".into(),
            CategoryKind::Suggested { name } => format!("{name}, suggested").into(),
            CategoryKind::Transfer { label } => label.clone(),
            CategoryKind::Excluded { reason } => format!("Excluded, {reason}").into(),
        };
        match &self.1 {
            Some(suffix) => format!("{name}, {suffix}").into(),
            None => name,
        }
    }
}

/// The text colours of a row's cells.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowColors {
    merchant: Rgba,
    category: Rgba,
    account: Rgba,
    amount: Rgba,
}

impl RowColors {
    /// Selection lifts every grey label to `text` (`DESIGN.md`: "iris-soft
    /// fill with text labels"); hover changes only the fill. The agent's
    /// colour keeps its meaning in every state.
    fn new(category: &CategoryCell, selected: bool) -> Self {
        if category.is_excluded() {
            let muted = muted_for(selected);
            return Self {
                merchant: muted,
                category: muted,
                account: muted,
                amount: muted,
            };
        }
        let lift = |rest: Rgba| if selected { color::TEXT } else { rest };
        let transfer = category.is_transfer();
        let dimmed = |rest: Rgba| lift(if transfer { color::TEXT_MUTED } else { rest });
        Self {
            merchant: dimmed(color::TEXT),
            category: match category.0 {
                CategoryKind::Assigned { .. } | CategoryKind::Repays { .. } => {
                    lift(color::TEXT_SECONDARY)
                }
                CategoryKind::Uncategorised
                | CategoryKind::Transfer { .. }
                | CategoryKind::Excluded { .. } => lift(color::TEXT_MUTED),
                CategoryKind::Suggested { .. } => color::MOLDAVITE_TEXT,
            },
            account: lift(color::TEXT_MUTED),
            amount: dimmed(color::TEXT),
        }
    }
}

/// One transaction in the table.
///
/// Stateless; the owning table decides which rows are selected (one or
/// many) and which is the keyboard target, and what a click does. The
/// accessible name reads the merchant, category and amount.
///
/// ```
/// use orre_app::theme::tokens::color;
/// use orre_app::ui::transaction_row::{CategoryCell, TransactionRow};
///
/// let row = TransactionRow::new(
///     "txn-01",
///     "Pret A Manger",
///     CategoryCell::assigned("Eating out", color::CHART_2),
///     "−£4.85",
/// )
/// .account("Current account");
/// assert!(!row.is_selected());
/// ```
#[derive(IntoElement)]
pub struct TransactionRow {
    id: ElementId,
    /// The flat list's Date cell (M3.P13).
    date: Option<SharedString>,
    merchant: SharedString,
    category: CategoryCell,
    account: Option<SharedString>,
    amount: SharedString,
    original_amount: Option<SharedString>,
    flagged: bool,
    suggested_transfer: bool,
    selected: bool,
    focus_visible: bool,
    preview: Option<PreviewState>,
    on_click: Option<ClickHandler>,
    on_edit_category: Option<ClickHandler>,
    category_menu: Option<AnyElement>,
}

impl TransactionRow {
    /// A row with no account column. `amount` arrives formatted, with its
    /// sign and currency symbol.
    pub fn new(
        id: impl Into<ElementId>,
        merchant: impl Into<SharedString>,
        category: CategoryCell,
        amount: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            date: None,
            merchant: merchant.into(),
            category,
            account: None,
            amount: amount.into(),
            original_amount: None,
            flagged: false,
            suggested_transfer: false,
            selected: false,
            focus_visible: false,
            preview: None,
            on_click: None,
            on_edit_category: None,
            category_menu: None,
        }
    }

    /// Puts the row's date first, in mono 11/14 `text-muted` (`14 Oct`), as
    /// a flat list sorted by another column shows it (M3.P13). Give it to
    /// every row, with [`TransactionHeader::date_column`].
    pub fn date(mut self, date: impl Into<SharedString>) -> Self {
        self.date = Some(date.into());
        self
    }

    /// Fills the account column. Leave it out on every row, and hide it on
    /// the header, when the table is filtered to one account.
    pub fn account(mut self, account: impl Into<SharedString>) -> Self {
        self.account = Some(account.into());
        self
    }

    /// Shows the amount in the original currency below the converted one, in
    /// mono 10/12 `text-muted` ("€14.50").
    pub fn original_amount(mut self, amount: impl Into<SharedString>) -> Self {
        self.original_amount = Some(amount.into());
        self
    }

    /// Marks a leg of a suggested transfer pair: the ⇄ glyph in `warning`
    /// beside the merchant, with a tooltip. The row isn't dimmed, because it
    /// counts as income or spending until the pair is confirmed.
    pub fn suggested_transfer(mut self, suggested: bool) -> Self {
        self.suggested_transfer = suggested;
        self
    }

    /// Marks a reconciliation problem: a 6px `danger` dot before the amount.
    /// The table explains it in a tooltip.
    pub fn flagged(mut self, flagged: bool) -> Self {
        self.flagged = flagged;
        self
    }

    /// Marks the row selected: `iris-soft` fill and the [`selection_bar`],
    /// labels in `text`.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Draws the inset focus ring. The owning table sets it on its current
    /// row while the table has keyboard focus.
    pub fn focus_visible(mut self, focus_visible: bool) -> Self {
        self.focus_visible = focus_visible;
        self
    }

    /// Runs `handler` when the row is clicked. The event carries the
    /// modifiers, for ⇧/⌘ multi-selection.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on a double-click on the category: open the in-place
    /// select (`DESIGN.md` → "Inline edit").
    pub fn on_edit_category(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_edit_category = Some(Box::new(handler));
        self
    }

    /// Shows `menu` below the category cell: the open in-place select.
    pub fn category_menu(mut self, menu: impl IntoElement) -> Self {
        self.category_menu = Some(menu.into_any_element());
        self
    }

    /// Draws `state` without the input that causes it; see [`PreviewState`].
    /// Rows have no pressed look, so [`PreviewState::Pressed`] draws the
    /// resting row.
    pub fn preview(mut self, state: PreviewState) -> Self {
        self.preview = Some(state);
        self
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }

    pub fn is_flagged(&self) -> bool {
        self.flagged
    }

    fn spoken(&self) -> SharedString {
        let suggested = if self.suggested_transfer {
            ", suggested transfer"
        } else {
            ""
        };
        format!(
            "{}{suggested}, {}, {}",
            self.merchant,
            self.category.spoken(),
            self.amount
        )
        .into()
    }

    fn render_category(&mut self, text: Rgba) -> AnyElement {
        let role = typography::BODY;
        let label = |name: SharedString| {
            truncating(name)
                .when(cfg!(test), |this| {
                    this.debug_selector(|| CATEGORY_LABEL.into())
                })
                .text_role(role)
                .text_color(text)
        };
        let suffix = self.category.1.clone();
        let muted = muted_for(self.selected);
        let label = |name: SharedString| {
            label(name).when_some(suffix.clone(), |this, suffix| {
                this.flex()
                    .child(div().text_color(muted).child(format!("\u{a0}· {suffix}")))
            })
        };
        let cell = div().flex().items_center().gap(spacing::S2).min_w_0();
        let cell = match &self.category.0 {
            CategoryKind::Assigned { name, marker } => {
                cell.child(marker.render()).child(label(name.clone()))
            }
            CategoryKind::Repays { words } => cell
                .child(div().flex_none().size(size::MARKER))
                .child(label(words.clone())),
            CategoryKind::Uncategorised => cell
                .child(Marker::None.render())
                .child(label("Uncategorised".into())),
            // The sparkle is 2px wider than a marker, so a 2px tighter gap
            // keeps every category name in one lane (10 + 6 = 8 + 8).
            CategoryKind::Suggested { name } => cell
                .gap(spacing::S1_5)
                .child(
                    Glyph::Sparkle
                        .render_at(size::ICON_XS)
                        .text_color(color::MOLDAVITE),
                )
                .child(label(name.clone())),
            CategoryKind::Transfer { label: name } => cell.child(label(name.clone())),
            // The 12px icon is 4px wider than a marker: a 4px tighter gap
            // keeps the name in the markers' lane (12 + 4 = 8 + 8).
            CategoryKind::Excluded { reason } => cell
                .gap(spacing::S1)
                .child(Glyph::Excluded.render().text_color(text))
                .child(label(format!("Excluded · {reason}").into())),
        };
        let on_edit = self.on_edit_category.take();
        let menu = self.category_menu.take();
        cell.id("category")
            .flex_1()
            .when_some(on_edit, |this, handler| {
                this.on_click(move |event, window, cx| {
                    if event.click_count() >= 2 {
                        handler(event, window, cx);
                    }
                })
            })
            .when_some(menu, |this, menu| {
                // The cell is 16px tall, centred in the 28px row: 26px down
                // puts the menu 4px below the row.
                this.relative()
                    .child(crate::ui::menu::below(size::CONTROL - spacing::S0_5, menu))
            })
            .into_any_element()
    }
}

/// The words under the ⇄ of a suggested pair's leg, drawn as the tooltip
/// component (`docs/DESIGN.md` → "Tooltip"): `hover` fill, 1px
/// `tooltip-border`, radius `surface`, 8×10 padding, the tooltip shadow,
/// body 11/14 `text-secondary`.
struct SuggestedTransferTip;

impl SuggestedTransferTip {
    const WORDS: &'static str =
        "Suggested transfer: counted as income or spending until you confirm it";
}

impl Render for SuggestedTransferTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .m(spacing::S2)
            .px(spacing::S2_5)
            .py(spacing::S2)
            .bg(color::HOVER)
            .border_1()
            .border_color(color::TOOLTIP_BORDER)
            .rounded(radius::SURFACE)
            .shadow(vec![shadow::TOOLTIP.box_shadow()])
            .text_role(typography::CAPTION)
            .text_color(color::TEXT_SECONDARY)
            .child(Self::WORDS)
    }
}

impl RenderOnce for TransactionRow {
    fn render(mut self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let colors = RowColors::new(&self.category, self.selected);
        let hovered = !self.selected && self.preview == Some(PreviewState::Hovered);
        let ring = self.focus_visible || self.preview == Some(PreviewState::FocusVisible);
        let body = typography::BODY;

        let merchant = div()
            .flex()
            .items_center()
            .gap(spacing::S2)
            .min_w_0()
            .when(self.category.is_transfer(), |this| {
                this.child(Glyph::Transfer.render().text_color(colors.merchant))
            })
            .when(self.suggested_transfer, |this| {
                this.child(
                    div()
                        .id("suggested-transfer")
                        .flex_none()
                        .child(Glyph::Transfer.render().text_color(color::WARNING))
                        .tooltip(|_, cx| cx.new(|_| SuggestedTransferTip).into())
                        .test_support(),
                )
            })
            .child(
                truncating(self.merchant.clone())
                    .text_role(body)
                    .text_color(colors.merchant),
            );
        let category = self.render_category(colors.category);
        let account = self.account.clone().map(|account| {
            truncating(account)
                .text_role(body)
                .text_color(colors.account)
        });
        let amount = div()
            .flex()
            .items_center()
            .gap(spacing::S1_5)
            .when(self.flagged, |this| {
                this.child(
                    div()
                        .flex_none()
                        .size(size::DOT)
                        .rounded(radius::LABEL)
                        .bg(color::DANGER),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_role(typography::MONO_AMOUNT)
                            .text_color(colors.amount)
                            .when(self.category.is_excluded(), |this| this.line_through())
                            .child(self.amount.clone()),
                    )
                    .when_some(self.original_amount.clone(), |this, original| {
                        this.child(
                            div()
                                .whitespace_nowrap()
                                .text_role(typography::MONO_MICRO)
                                .text_color(muted_for(self.selected))
                                .child(original),
                        )
                    }),
            );

        let item = ListItem::new(self.id.clone())
            .accessibility_label(self.spoken())
            .selected(self.selected)
            .h(size::CONTROL)
            .py_0()
            .px(spacing::S2)
            .gap_0()
            .rounded(radius::MD)
            .when(hovered, |this| this.bg(color::HOVER))
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(columns(
                div().w_full().min_w_0(),
                true,
                self.date.clone().map(|date| {
                    truncating(date)
                        .text_role(typography::MONO_VALUE)
                        .text_color(muted_for(self.selected))
                        .into_any_element()
                }),
                merchant,
                category,
                account,
                amount,
            ));

        div()
            .flex()
            .rounded(radius::MD)
            .child(item.flex_1().min_w_0())
            .when(self.selected, |this| this.child(selection_bar()))
            .when(ring, |this| {
                this.show_focus_ring(FocusRingPlacement::Inset, window)
            })
    }
}

/// The mark's clearance from the panel's edge, and from the row (8px inset
/// less the 6px dot, shared by both sides).
const MARK_CLEARANCE: gpui_kit::Pixels = gpui_kit::px(1.);

/// How a [`row_mark`] is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkFade {
    /// Fading in over `--motion-base`: it just arrived.
    In,
    /// Drawn, not animating.
    Steady,
    /// Fading out over `--motion-base`'s exit (100ms), then invisible.
    Out,
}

/// The row mark (`docs/DESIGN.md` → "Live updates: showing what arrived"):
/// a 6px `iris` dot, radius `radius-label`, in the 8px inset to the left
/// of a row, 1px from the panel's edge and from the row, centred on it.
/// Absolutely positioned and with no mouse handlers: the owner puts it in
/// the row's `relative` wrapper and it never moves text, changes the row's
/// fill or takes a click. `animation` identifies the fade: an animation
/// runs once for each id, so a new id is a new fade. Under
/// `App::reduce_motion` a fade jumps to its end.
pub fn row_mark(animation: impl Into<ElementId>, fade: MarkFade) -> AnyElement {
    let mark = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(MARK_CLEARANCE)
        .flex()
        .items_center()
        .child(div().size(size::DOT).rounded(radius::LABEL).bg(color::IRIS));
    match fade {
        MarkFade::Steady => mark.into_any_element(),
        MarkFade::In => mark
            .with_animation(animation, Animation::new(motion::BASE), |mark, delta| {
                mark.opacity(delta)
            })
            .into_any_element(),
        MarkFade::Out => mark
            .with_animation(
                animation,
                Animation::new(motion::exit(motion::BASE)),
                |mark, delta| mark.opacity(1. - delta),
            )
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Bounds, Context, Pixels, Render, TestAppContext, VisualTestContext};

    use super::*;
    use crate::theme;

    #[test]
    fn colour_never_carries_the_sign() {
        // Outflow and inflow rows look the same: the sign is in the text.
        let category = CategoryCell::assigned("Shopping", color::CHART_3);
        assert_eq!(
            RowColors::new(&category, false).amount,
            color::TEXT,
            "amounts are `text`, never green or red"
        );
    }

    #[test]
    fn transfers_dim_the_whole_row() {
        let transfer = RowColors::new(&CategoryCell::transfer("Transfer · Holiday pot"), false);
        assert_eq!(
            transfer,
            RowColors {
                merchant: color::TEXT_MUTED,
                category: color::TEXT_MUTED,
                account: color::TEXT_MUTED,
                amount: color::TEXT_MUTED,
            }
        );
    }

    #[test]
    fn selection_lifts_grey_labels_but_keeps_the_agent_colour() {
        // Paper `XJ-0`, selected rows: category and account turn `text`.
        for category in [
            CategoryCell::assigned("Transport", color::CHART_4),
            CategoryCell::uncategorised(),
            CategoryCell::transfer("Transfer · Holiday pot"),
        ] {
            let colors = RowColors::new(&category, true);
            assert_eq!(
                colors,
                RowColors {
                    merchant: color::TEXT,
                    category: color::TEXT,
                    account: color::TEXT,
                    amount: color::TEXT,
                },
                "{category:?}"
            );
        }

        let suggested = CategoryCell::suggested("Shopping");
        for selected in [false, true] {
            assert_eq!(
                RowColors::new(&suggested, selected).category,
                color::MOLDAVITE_TEXT
            );
        }
    }

    #[test]
    fn resting_colours_match_the_table() {
        let assigned = RowColors::new(&CategoryCell::assigned("Groceries", color::CHART_1), false);
        assert_eq!(
            assigned,
            RowColors {
                merchant: color::TEXT,
                category: color::TEXT_SECONDARY,
                account: color::TEXT_MUTED,
                amount: color::TEXT,
            }
        );
        assert_eq!(
            RowColors::new(&CategoryCell::uncategorised(), false).category,
            color::TEXT_MUTED
        );
    }

    const HEADER: &str = "transaction-header";

    struct Harness {
        show_account: bool,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let row = |id: &'static str, category, amount: &'static str| {
                let row = TransactionRow::new(
                    id,
                    "Sainsbury's Local, Clapham High Street, a very long merchant name",
                    category,
                    amount,
                );
                if self.show_account {
                    row.account("Current account")
                } else {
                    row
                }
            };
            div()
                .flex()
                .flex_col()
                .w(gpui_kit::px(1280.))
                .child(
                    div()
                        .debug_selector(|| HEADER.into())
                        .child(TransactionHeader::new().show_account(self.show_account)),
                )
                .child(DayHeader::new("Tue 14 Oct", "−£69.01"))
                .child(row(
                    "groceries",
                    CategoryCell::assigned("Groceries", color::CHART_1),
                    "−£23.17",
                ))
                .child(
                    row("cafe", CategoryCell::suggested("Eating out"), "−£12.66")
                        .original_amount("€14.50")
                        .flagged(true),
                )
        }
    }

    fn open(cx: &mut TestAppContext, show_account: bool) -> &mut VisualTestContext {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::component::install(cx);
        });
        let (_, cx) = cx.add_window_view(move |_, _| Harness { show_account });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx
    }

    fn bounds(cx: &mut VisualTestContext, id: &'static str) -> Bounds<Pixels> {
        cx.update(|window, _| window.find(id).bounds())
    }

    fn header(cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.debug_bounds(HEADER).expect("the header is drawn")
    }

    #[gpui_kit::test]
    fn rows_keep_28px_whatever_they_show(cx: &mut TestAppContext) {
        let cx = open(cx, true);
        assert_eq!(header(cx).size.height, size::CONTROL);
        // A long merchant truncates rather than wrapping; an original amount
        // fits inside the row (16 + 12).
        assert_eq!(bounds(cx, "groceries").size.height, size::CONTROL);
        assert_eq!(bounds(cx, "cafe").size.height, size::CONTROL);
        assert_eq!(
            cx.update(|window, _| window.find("cafe").label().map(str::to_owned)),
            Some("Sainsbury's Local, Clapham High Street, a very long merchant name, Eating out, suggested, −£12.66".to_owned())
        );
    }

    #[gpui_kit::test]
    fn hiding_the_account_column_keeps_rows_full_width(cx: &mut TestAppContext) {
        let cx = open(cx, false);
        let header = header(cx);
        let row = bounds(cx, "groceries");
        assert_eq!((row.left(), row.right()), (header.left(), header.right()));
    }

    /// A resting row above a selected one.
    struct Selected;

    impl Render for Selected {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let row = |id: &'static str| {
                TransactionRow::new(id, "Merchant", CategoryCell::uncategorised(), "−£1.00")
            };
            div()
                .flex()
                .flex_col()
                .w(gpui_kit::px(1280.))
                .child(row("rest"))
                .child(row("chosen").selected(true))
        }
    }

    #[gpui_kit::test]
    fn a_selected_row_draws_the_bar_over_its_edge(cx: &mut TestAppContext) {
        // The stock item paints `list_active` (`iris-soft`), too faint
        // alone: the bar carries the selection.
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::component::install(cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| Selected);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let bar = cx
            .debug_bounds(crate::ui::list_row::BAR_SELECTOR)
            .expect("the selected row draws the bar");
        let (rest, chosen) = (bounds(cx, "rest"), bounds(cx, "chosen"));
        assert_eq!(bar, chosen, "an overlay on the row: it takes no room");
        assert_eq!(chosen.size, rest.size);
    }

    /// A table holding one row, so the row's category label is the only one.
    struct OneRow(fn() -> CategoryCell);

    impl Render for OneRow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(gpui_kit::px(1280.)).child(TransactionRow::new(
                "row",
                "Merchant",
                (self.0)(),
                "−£1.00",
            ))
        }
    }

    fn category_label_left(cx: &mut TestAppContext, category: fn() -> CategoryCell) -> Pixels {
        let (_, cx) = cx.add_window_view(move |_, _| OneRow(category));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds(CATEGORY_LABEL)
            .expect("the category label is drawn")
            .left()
    }

    #[gpui_kit::test]
    fn category_names_share_one_lane(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::component::install(cx);
        });
        let assigned =
            category_label_left(cx, || CategoryCell::assigned("Groceries", color::CHART_1));
        assert_eq!(
            category_label_left(cx, CategoryCell::uncategorised),
            assigned
        );
        assert_eq!(
            category_label_left(cx, || CategoryCell::suggested("Shopping")),
            assigned
        );
    }
}

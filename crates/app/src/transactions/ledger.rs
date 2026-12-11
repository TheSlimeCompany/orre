//! The Ledger as a full-width register (SLI-153, `DESIGN.md` → "Ledger: a
//! register edited in the row"): rows drawn with [`LedgerRow`] under a
//! [`LedgerHeader`], the 40px [`LedgerFooter`] as the only bar, and the
//! rule for when the old side pane is still drawn.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{self, Input};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, list,
};
use orre_core::id::TransactionId;
use orre_core::reporting::register::{RegisterRow, RowCategory, Sort};

use super::present::{self, CellKind};
use super::{
    BarText, CREATE_RULE, MARK_AS_TRANSFER, Menu, RowText, SHOW, TableItem, TransactionsView,
    linking, source, table_column,
};
use crate::format;
use crate::theme::tokens::color as color_v0_1;
use crate::theme::tokens::v0_2::{color, size, spacing, typography};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::ledger_row::{
    CategoryCellEditor, CategoryCombobox, CategoryLook, ComboItem, ComboOption, FooterLeft,
    LedgerCells, LedgerFooter, LedgerHeader, LedgerRow, RowState,
};
use crate::ui::list::Reveal as _;
use crate::ui::marker::Marker;
use crate::ui::text::TextRoleExt as _;
use crate::ui::transaction_row::{SortedBy, TransactionColumn};

/// The footer's element id.
pub(super) const FOOTER_ID: &str = "ledger-footer";
/// The header's element id.
pub(super) const HEADER_ID: &str = "ledger-header";
/// The category combobox, drawn under the cell being edited.
pub(super) const COMBOBOX_ID: &str = "category-combobox";

/// What the footer says when the cell editor couldn't save.
pub(super) const CELL_FAILED: &str = "Couldn't save the category · nothing changed";

/// An edit the Ledger couldn't save. The footer says so with no action:
/// the edit is still open, and its own confirm is the retry (Pablo, point
/// 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Unsaved {
    /// The cell editor's category: the combobox stays open, ↵ tries again.
    Category,
    /// The opened row's drafts, which it still holds; Save tries again.
    Opened(super::opened::Refused),
}

/// What the footer's left lane says until the focus moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FooterNote {
    /// Why a key did nothing ("Exclude one row at a time").
    Said(SharedString),
    /// A write E, T or the selection bar asked for was refused: nothing
    /// changed.
    Failed(SharedString),
}

/// What a disabled "Mark as transfer" says on hover.
const PICK_TWO_ROWS: &str = "Pick two rows";

/// The selection bar's "Clear selection".
pub(super) const CLEAR_SELECTION: &str = "Clear selection";

/// The keys the footer names at rest (`DESIGN.md` → "Ledger: a register
/// edited in the row", Keys).
const HINTS: [(&str, &str); 5] = [
    ("J K", "move"),
    ("↵", "category"),
    ("X", "select"),
    ("/", "search"),
    ("⌘Z", "undo"),
];

/// The 0.2 swatch for a row's 0.1 marker: a palette colour by its slot
/// (chart slot n is `cat-n`), `cat-8` (pewter, the neutral swatch) for a
/// category outside the palette, the hollow swatch for none. A split shows
/// its largest line's colour.
pub(super) fn category_look(marker: &Marker) -> CategoryLook {
    let slot = |fill: gpui_kit::Rgba| {
        color_v0_1::CHART
            .iter()
            .position(|chart| *chart == fill)
            .and_then(|index| CATEGORY_SWATCHES.get(index).copied())
            .unwrap_or(color::CAT_8)
    };
    match marker {
        Marker::Colour(fill) | Marker::Split(fill, _) => CategoryLook::Swatch(slot(*fill)),
        Marker::Other => CategoryLook::Swatch(color::CAT_8),
        Marker::None => CategoryLook::Uncategorised,
    }
}

/// The 0.2 category swatches, in palette order (`DESIGN.md` → "Colour:
/// category swatches").
const CATEGORY_SWATCHES: [gpui_kit::Rgba; 8] = [
    color::CAT_1,
    color::CAT_2,
    color::CAT_3,
    color::CAT_4,
    color::CAT_5,
    color::CAT_6,
    color::CAT_7,
    color::CAT_8,
];

/// A row's category cell: the name, how the row counts after it
/// ("refund", "shared"), and its swatch.
pub(super) struct CategoryText {
    pub(super) name: String,
    pub(super) suffix: Option<String>,
    pub(super) look: CategoryLook,
}

impl CategoryText {
    /// An excluded row keeps its category in its cell, the swatch at half
    /// opacity; the reason follows the text as a tag ([`cells`]).
    pub(super) fn of(view: &TransactionsView, row: &RegisterRow) -> Self {
        let cell = linking::cell(&view.register, row);
        let (name, look) = match cell.kind {
            CellKind::Category { name, marker } => (name, category_look(&marker)),
            CellKind::Repays(text) => (text, CategoryLook::Swatch(color::CAT_8)),
            CellKind::Uncategorised => ("Uncategorised".to_owned(), CategoryLook::Uncategorised),
            CellKind::Transfer(text) => (text, CategoryLook::Transfer),
            CellKind::Excluded(reason) => (reason.to_owned(), CategoryLook::Swatch(color::CAT_8)),
        };
        Self {
            name,
            suffix: cell.suffix,
            look,
        }
    }

    /// The cell's words: "Eating out · refund".
    pub(super) fn label(&self) -> String {
        match &self.suffix {
            Some(suffix) => format!("{} · {suffix}", self.name),
            None => self.name.clone(),
        }
    }
}

/// An excluded row's tag: "Excluded · Bank error".
fn excluded_tag(row: &RegisterRow) -> Option<String> {
    row.excluded
        .map(|reason| format!("Excluded · {}", source::reason_label(reason)))
}

/// The selection bar's category action: "Set category for 3".
pub(super) fn set_category_for(count: usize) -> String {
    format!("Set category for {count}")
}

/// What a row's lanes say.
pub(super) fn cells(view: &TransactionsView, row: &RegisterRow) -> LedgerCells {
    let RowText {
        merchant, amount, ..
    } = RowText::of(view, row);
    let category = CategoryText::of(view, row);
    LedgerCells {
        date: format::list_date(row.date, view.today).into(),
        description: merchant.into(),
        note: row.note.clone().map(SharedString::from),
        category: category.label().into(),
        category_look: category.look,
        account: view
            .register
            .account(row.account)
            .map_or(String::new(), |account| account.name.clone())
            .into(),
        amount: amount.into(),
        money_in: row.amount.minor() > 0,
        // What it cost in the currency spent, unsigned: the line under
        // the amount says the same money (Pablo, point 8).
        original: row.original.map(|money| {
            let unsigned = orre_core::money::Money::new(money.minor().abs(), money.currency());
            format::money(unsigned, format::Sign::Negative).into()
        }),
        // A suggested pair's leg that counts: an excluded leg doesn't.
        suggested_transfer: !row.is_transfer()
            && row.excluded.is_none()
            && row
                .pair
                .as_ref()
                .is_some_and(|pair| pair.status == orre_core::transfer::TransferStatus::Suggested),
        excluded: excluded_tag(row).map(SharedString::from),
    }
}

impl TransactionsView {
    /// Whether the old side pane is drawn on the Ledger: only to inspect an
    /// account (Accounts → Inspect…) or to say the selected rows went, with
    /// no row focused or selected. With a row in hand the register is full
    /// width (SLI-153, option A).
    pub(super) fn draws_inspector(&self, cx: &App) -> bool {
        #[cfg(test)]
        if self.inspector_pinned {
            return true;
        }
        self.selection.is_empty()
            && self.selection.current().is_none()
            && (self.removed.is_some() || self.account_inspector(cx).is_some())
    }

    /// Draws the side pane whatever the Ledger's state: for tests of its
    /// sections, which the Ledger no longer reaches with a row in hand.
    #[cfg(test)]
    pub(super) fn pin_inspector(&mut self, cx: &mut Context<Self>) {
        self.inspector_pinned = true;
        cx.notify();
    }

    /// The view with the side pane pinned ([`Self::pin_inspector`]).
    #[cfg(test)]
    pub(super) fn pinned(mut self) -> Self {
        self.inspector_pinned = true;
        self
    }

    /// Whether the register has room for its Account column: not while
    /// filtered to one account, nor below 896px of register.
    pub(super) fn account_column(&self) -> bool {
        self.filter.account.is_none()
            && self
                .register_width
                .is_none_or(|width| width >= size::BREAKPOINT_LEDGER_ACCOUNT)
    }

    /// Notes the register's width as laid out, drawing again when it
    /// crosses what [`Self::account_column`] asks.
    fn measured(&mut self, width: Pixels, cx: &mut Context<Self>) {
        if self.register_width != Some(width) {
            self.register_width = Some(width);
            cx.notify();
        }
    }

    /// The register's width, measured where it's laid out: a `canvas` that
    /// fills it and paints nothing.
    fn measure(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        canvas(
            move |bounds, _, cx| {
                view.update(cx, |this, cx| this.measured(bounds.size.width, cx))
                    .ok();
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    pub(super) fn render_ledger_row(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = &self.register.rows()[index];
        let id = row.id;
        let editable = RowText::of(self, row).editable;
        let cells = cells(self, row);
        let state = if self.selection.current() == Some(id) {
            RowState::Focused
        } else {
            RowState::Rest
        };
        let selected = self.selection.is_picked() && self.selection.contains(id);
        let editor = (self.editing_row() == Some(id)).then(|| self.render_category_editor(id, cx));
        let opened = self.opened.as_ref().is_some_and(|opened| opened.row == id);
        let state = if opened { RowState::Opened } else { state };
        let row_element = LedgerRow::new(format!("txn-{id}"), cells)
            .state(state)
            .select_box(selected)
            .account_column(self.account_column())
            .when_some(editor, |this, editor| this.category_editor(editor))
            .when_some(self.render_exclude_popover(id, cx), |this, popover| {
                this.cell_popover(popover).popover_above(self.popover_above)
            })
            .on_click(
                cx.listener(move |this, event, window, cx| this.click_row(id, event, window, cx)),
            )
            .when(editable, |this| {
                this.on_category_click(cx.listener(move |this, _, window, cx| {
                    this.selection.set([id]);
                    this.drop_opened_unless_current(cx);
                    this.open(Menu::Row(id), window, cx);
                }))
            })
            .into_any_element();
        if !opened {
            return row_element;
        }
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(row_element)
            .child(self.render_opened(row, window, cx))
            .into_any_element()
    }

    // The category in the cell (SLI-153) -------------------------------

    /// The row the category editor is drawn in: the one whose editor is
    /// open, or for picked rows, the focused row if it's picked, else the
    /// first picked.
    pub(super) fn editing_row(&self) -> Option<TransactionId> {
        match self.menu? {
            Menu::Row(id) => Some(id),
            Menu::Bulk => self
                .selection
                .current()
                .filter(|id| self.selection.contains(*id))
                .or_else(|| self.selection.in_order(&self.order).next()),
            _ => None,
        }
    }

    /// The cell editor in row `id`: the view's filter field, its keys
    /// caught on the way down (↑↓ move, ↵ assigns, ⇥ assigns and goes on,
    /// esc leaves), and the combobox under it.
    fn render_category_editor(&self, id: TransactionId, cx: &mut Context<Self>) -> AnyElement {
        let combobox = self.category_combobox(cx);
        self.category_editor_around(id, combobox, cx)
    }

    /// The combobox as the open editor offers it.
    fn category_combobox(&self, cx: &mut Context<Self>) -> CategoryCombobox {
        let choices: Vec<_> = self
            .visible_groups(cx)
            .into_iter()
            .flat_map(|group| group.options)
            .filter(|option| !option.disabled)
            .collect();
        let active = self
            .menu_state
            .highlighted()
            .and_then(|key| choices.iter().position(|option| &option.key == key))
            .map(ComboItem::Option);
        let options = choices
            .iter()
            .map(|option| {
                let look = option
                    .marker
                    .as_ref()
                    .map_or(CategoryLook::Uncategorised, category_look);
                ComboOption::new(option.label.clone(), look)
            })
            .collect();
        let keys: Vec<SharedString> = choices.into_iter().map(|option| option.key).collect();
        let view = cx.entity().downgrade();
        CategoryCombobox::new(COMBOBOX_ID)
            .options(options)
            .active(active)
            .typed(self.menu_filter.read(cx).value().to_string())
            .scroll(&self.combo_scroll)
            .mark_transfer(true)
            .on_transfer(cx.listener(|this, _, window, cx| this.transfer_key(window, cx)))
            .when(self.menu == Some(Menu::Bulk), |this| {
                this.top_line(set_category_for(self.selection.len()))
            })
            .on_pick(move |index, window, cx| {
                if let Some(key) = keys.get(index) {
                    view.update(cx, |this, cx| this.choose(key, window, cx))
                        .ok();
                }
            })
    }

    fn category_editor_around(
        &self,
        id: TransactionId,
        combobox: CategoryCombobox,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let field = div()
            .flex()
            .items_center()
            .size_full()
            .capture_action(cx.listener(|this, _: &input::MoveUp, _, cx| {
                cx.stop_propagation();
                this.move_highlight(-1, cx);
            }))
            .capture_action(cx.listener(|this, _: &input::MoveDown, _, cx| {
                cx.stop_propagation();
                this.move_highlight(1, cx);
            }))
            .capture_action(cx.listener(|this, _: &input::Enter, window, cx| {
                cx.stop_propagation();
                if let Some(key) = this.menu_state.highlighted().cloned() {
                    this.choose(&key, window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &input::IndentInline, window, cx| {
                cx.stop_propagation();
                this.assign_and_next(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &input::Escape, window, cx| {
                cx.stop_propagation();
                this.close(window, cx);
            }))
            .child(
                Input::new(&self.menu_filter)
                    .appearance(false)
                    .w_full()
                    .text_role(typography::BODY)
                    .text_color(color::INK),
            );
        CategoryCellEditor::new(format!("txn-{id}-editor"), field)
            .above(self.popover_above)
            .combobox(combobox)
            .into_any_element()
    }

    /// Scrolls the combobox to its active option.
    pub(super) fn reveal_combo_option(&self, cx: &App) {
        let Some(key) = self.menu_state.highlighted() else {
            return;
        };
        let index = self
            .visible_groups(cx)
            .into_iter()
            .flat_map(|group| group.options)
            .filter(|option| !option.disabled)
            .position(|option| &option.key == key);
        if let Some(index) = index {
            self.combo_scroll.scroll_to_item(index);
        }
    }

    /// Saves `key`'s category on what `menu` edits, through
    /// `own::recategorize`. Saved, the editor closes; refused, it stays as
    /// typed and the footer says so.
    pub(super) fn assign_category(
        &mut self,
        menu: Menu,
        key: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Ok(category) = key.parse::<i64>() else {
            return false;
        };
        let rows: Vec<TransactionId> = match menu {
            Menu::Row(id) => vec![id],
            _ => self.selection.in_order(&self.order).collect(),
        };
        self.save_category(rows, category, window, cx)
    }

    fn save_category(
        &mut self,
        rows: Vec<TransactionId>,
        category: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.categorise(rows.clone(), category, true, cx) {
            self.close(window, cx);
            true
        } else {
            self.unsaved = Some(Unsaved::Category);
            cx.notify();
            false
        }
    }

    /// ⇥: assigns the highlighted category, then edits the next
    /// uncategorised row.
    fn assign_and_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(menu), Some(key)) = (self.menu, self.menu_state.highlighted().cloned()) else {
            return;
        };
        if !self.assign_category(menu, &key, window, cx) {
            return;
        }
        let Menu::Row(id) = menu else {
            return;
        };
        if let Some(next) = self.next_uncategorised(id) {
            self.selection.set([next]);
            self.reveal_current();
            self.open(Menu::Row(next), window, cx);
        }
    }

    /// The first row after `after` that takes a category and has none.
    fn next_uncategorised(&self, after: TransactionId) -> Option<TransactionId> {
        let start = self.order.iter().position(|id| *id == after)? + 1;
        self.order[start..].iter().copied().find(|id| {
            self.register.row(*id).is_some_and(|row| {
                row.takes_category()
                    && row.excluded.is_none()
                    && row.category == RowCategory::Uncategorised
            })
        })
    }

    pub(super) fn render_ledger_header(&self, cx: &mut Context<Self>) -> LedgerHeader {
        let view = cx.entity().downgrade();
        let header = LedgerHeader::new(HEADER_ID)
            .account_column(self.account_column())
            .on_sort(move |column, by, window, cx| {
                view.update(cx, |this, cx| {
                    this.sort_by(column, cx);
                    if by == SortedBy::Click {
                        this.focus.clone().focus(window, cx);
                    }
                })
                .ok();
            })
            .focus(self.column_focus.clone());
        match self.sort {
            // The register's own order: newest first.
            Sort::Default => header.sorted(TransactionColumn::Date, true),
            Sort::Ascending(column) => header.sorted(table_column(column), false),
            Sort::Descending(column) => header.sorted(table_column(column), true),
        }
    }

    /// The register: its header and rows, full width, with the measure
    /// that decides the Account column.
    pub(super) fn render_register(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.render_empty() {
            Some(empty) => empty,
            None => list(self.list.clone(), cx.processor(Self::render_item))
                .flex_1()
                .into_any_element(),
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.measure(cx))
            .child(self.render_ledger_header(cx))
            .child(body)
            .child(self.keep_in_view(cx))
    }

    /// After the list is laid out (a `canvas` after it, which paints
    /// nothing): scrolls the row that just opened, or whose category
    /// editor just opened, until all of it is above the footer.
    fn keep_in_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        canvas(
            move |_, _, cx| {
                view.update(cx, |this, cx| this.reveal_whole(cx)).ok();
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// Scrolls `self.keep_whole`'s row so its item (with an opened row's panel)
    /// and an open combobox under it end above the list's bottom, keeping
    /// the row's top in view.
    fn reveal_whole(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.keep_whole.take() else {
            return;
        };
        let Some(index) = self.items.iter().position(|item| match item {
            TableItem::Row(row) => self.register.rows()[*row].id == id,
        }) else {
            return;
        };
        let Some(item) = self.list.bounds_for_item(index) else {
            // Not laid out yet: bring it in, then measure again.
            self.list.reveal(index);
            self.keep_whole = Some(id);
            cx.notify();
            return;
        };
        let popover = if self.editing_row() == Some(id) {
            Some(self.category_combobox(cx).height())
        } else {
            self.exclude_popover
                .as_ref()
                .filter(|popover| popover.row == id)
                .map(|_| Self::exclude_popover_height())
        };
        let mut bottom = item.bottom();
        if let Some(height) = popover.filter(|_| !self.popover_above) {
            // The cell's box is centred in the row; the combobox, or the
            // reason popover, opens 4px under it.
            let editor_top = item.top() + (size::ROW - size::CELL_EDITOR) / 2.;
            bottom = bottom.max(editor_top + size::CELL_EDITOR + spacing::S1 + height);
        }
        let viewport = self.list.viewport_bounds();
        let by = (bottom - viewport.bottom()).min(item.top() - viewport.top());
        if by <= Pixels::ZERO {
            self.reveal_again = false;
            return;
        }
        if !self.reveal_again {
            // Scroll, then look again once laid out: the list may not have
            // had that much left to scroll.
            self.list.scroll_by(by);
            self.reveal_again = true;
            self.keep_whole = Some(id);
        } else {
            // On the last rows: the popover opens above the cell instead.
            self.reveal_again = false;
            if popover.is_some() {
                self.popover_above = true;
            }
        }
        cx.notify();
    }

    /// "Newest rows: Current account 16 Nov · Credit card 14 Nov": each
    /// account's newest row, in the register's account order.
    pub(super) fn newest_rows(&self) -> Option<String> {
        let newest: Vec<String> = self
            .register
            .accounts()
            .iter()
            .filter_map(|account| {
                let date = self
                    .register
                    .rows()
                    .iter()
                    .filter(|row| row.account == account.id)
                    .map(|row| row.date)
                    .max()?;
                Some(format!(
                    "{} {}",
                    account.name,
                    format::list_date(date, self.today)
                ))
            })
            .collect();
        (!newest.is_empty()).then(|| format!("Newest rows: {}", newest.join(" · ")))
    }

    /// The footer's left lane: a failed edit, else what just changed with
    /// Undo, else the selection's count and total, else the newest rows.
    fn footer_left(&self) -> Option<FooterLeft> {
        if let Some(unsaved) = &self.unsaved {
            let message = match unsaved {
                Unsaved::Category => CELL_FAILED,
                Unsaved::Opened(refused) => refused.message(),
            };
            return Some(FooterLeft::Failed {
                message: message.into(),
                action: None,
            });
        }
        match &self.footer_note {
            Some(FooterNote::Said(note)) => return Some(FooterLeft::Said(note.clone())),
            Some(FooterNote::Failed(message)) => {
                return Some(FooterLeft::Failed {
                    message: message.clone(),
                    action: None,
                });
            }
            None => {}
        }
        match self.bar_text() {
            Some(BarText::Failed(message)) => Some(FooterLeft::Failed {
                message,
                action: Some(SHOW.into()),
            }),
            Some(BarText::Undo(message)) => Some(FooterLeft::Undo(message)),
            Some(BarText::Bulk(count)) => Some(self.selected_left(count)),
            None => self.newest_rows().map(|said| FooterLeft::Said(said.into())),
        }
    }

    fn selected_left(&self, count: String) -> FooterLeft {
        let rows: Vec<&RegisterRow> = self
            .selection
            .in_order(&self.order)
            .filter_map(|id| self.register.row(id))
            .collect();
        FooterLeft::Selected {
            count: format!("{count} selected").into(),
            total: present::net(&present::total(&rows)).into(),
        }
    }

    pub(super) fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.selection.len();
        let footer = LedgerFooter::new(FOOTER_ID)
            .on_undo(cx.listener(|this, _, _, cx| this.undo_change(cx)))
            .on_failed_action(cx.listener(|this, _, _, cx| this.show_failed_edit(cx)));
        let footer = match self.footer_left() {
            Some(left) => footer.left(left),
            None => footer,
        };
        if !self.selection.is_picked() {
            return HINTS
                .iter()
                .fold(footer, |footer, (keys, label)| footer.hint(*keys, *label));
        }
        // The picked rows' category is set in the cell editor, on the
        // focused row (or the first picked).
        let categorise = self.menu_trigger(
            Menu::Bulk,
            Button::new("bulk-categorise", set_category_for(count))
                .with_variant(ButtonVariant::V0_2Quiet)
                .with_surface(color::SHEET_FOOTER)
                .on_click(cx.listener(|this, event, window, cx| {
                    // The press opened it (`menu_trigger`); show its row.
                    this.reveal_current();
                    Self::keyboard_toggle(Menu::Bulk)(this, event, window, cx);
                })),
            cx,
        );
        let unmarkable = self.markable_selection().is_none();
        footer
            .action(categorise)
            .action(
                // Disabled, it says why on hover (Pablo, point 7).
                div()
                    .id("bulk-transfer-tip")
                    .when(unmarkable, |this| {
                        this.tooltip(crate::ui::undo_bar::full_text_tip(PICK_TWO_ROWS.into()))
                    })
                    .child(
                        Button::new("bulk-transfer", MARK_AS_TRANSFER)
                            .with_variant(ButtonVariant::V0_2Quiet)
                            .with_surface(color::SHEET_FOOTER)
                            .disabled(unmarkable)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.mark_picked_as_transfer(cx)),
                            ),
                    ),
            )
            .action(
                Button::new("bulk-rule", CREATE_RULE)
                    .with_variant(ButtonVariant::V0_2Quiet)
                    .with_surface(color::SHEET_FOOTER)
                    .on_click(cx.listener(|this, _, _, cx| this.create_rule_from_selection(cx))),
            )
            .action(
                Button::new("bulk-clear", CLEAR_SELECTION)
                    .with_variant(ButtonVariant::V0_2Ghost)
                    .with_surface(color::SHEET_FOOTER)
                    .on_click(cx.listener(|this, _, _, cx| this.clear_selected(cx))),
            )
    }
}

/// What the snapshots drive, as the keys would (never in a release build).
#[cfg(any(test, feature = "dev-samples"))]
impl TransactionsView {
    /// E on row `id`, with the first reason highlighted.
    pub fn show_exclude_reasons(
        &mut self,
        id: TransactionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection.set([id]);
        self.exclude_key(window, cx);
        self.move_reason(1, cx);
    }

    /// ↵ on row `id`, `text` typed in its category cell, then ↵ again.
    pub fn assign_typed_category(
        &mut self,
        id: TransactionId,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection.set([id]);
        self.open(Menu::Row(id), window, cx);
        let text = SharedString::from(text.to_owned());
        self.menu_filter
            .update(cx, |filter, cx| filter.set_value(text, window, cx));
        let groups = self.visible_groups(cx);
        self.menu_state.highlight_first(&groups);
        if let Some(key) = self.menu_state.highlighted().cloned() {
            self.choose(&key, window, cx);
        }
    }

    /// Space on row `id`.
    pub fn show_opened(&mut self, id: TransactionId, window: &mut Window, cx: &mut Context<Self>) {
        self.selection.set([id]);
        self.open_row(id, window, cx);
    }

    /// Space on row `id`, `name` typed in its Name field, not saved.
    pub fn type_opened_name(
        &mut self,
        id: TransactionId,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection.set([id]);
        self.open_row(id, window, cx);
        if let Some(opened) = &self.opened {
            let name = SharedString::from(name.to_owned());
            opened
                .name
                .update(cx, |field, cx| field.set_value(name, window, cx));
        }
        cx.notify();
    }

    /// Space on row `id`, `name` typed in its Name field, then Save.
    pub fn save_opened_name(
        &mut self,
        id: TransactionId,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection.set([id]);
        self.open_row(id, window, cx);
        if let Some(opened) = &self.opened {
            let name = SharedString::from(name.to_owned());
            opened
                .name
                .update(cx, |field, cx| field.set_value(name, window, cx));
        }
        self.save_opened(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_takes_the_swatch_of_its_slot() {
        assert_eq!(
            category_look(&Marker::Colour(color_v0_1::CHART_1)),
            CategoryLook::Swatch(color::CAT_1)
        );
        assert_eq!(
            category_look(&Marker::Colour(color_v0_1::CHART_6)),
            CategoryLook::Swatch(color::CAT_6)
        );
        assert_eq!(
            category_look(&Marker::Split(color_v0_1::CHART_2, color_v0_1::CHART_3)),
            CategoryLook::Swatch(color::CAT_2)
        );
        assert_eq!(
            category_look(&Marker::Other),
            CategoryLook::Swatch(color::CAT_8)
        );
        assert_eq!(category_look(&Marker::None), CategoryLook::Uncategorised);
    }
}

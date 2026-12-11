//! The Transactions screen (ROADMAP M3.3; `docs/DESIGN.md` → "Transactions"
//! and "Data table (Transactions)"; Paper `18E-0`, `1NP-0`; `ARCHITECTURE.md`
//! → "Decision record: the Transactions view").
//!
//! The view draws the canvas (toolbar, column header, the day-grouped table,
//! and the bulk-action bar or the undo bar) and the inspector. The app shell
//! ([`crate::shell`]) puts the title bar, the accounts panel and the status
//! bar around it.
//!
//! - **Data.** The [`Register`] (core's read model: every transaction, with
//!   its accounts and categories) is read from the database on a background
//!   thread ([`store::TransactionStore`]), at start and after each change.
//!   Filtering, sorting and grouping are core's [`Register::select`], pure
//!   and in memory, so a keystroke in the search field never reads the
//!   database. Without a database (snapshots, tests) the view shows the
//!   Paper fixture (`fixture::register`), which can't change.
//! - **Filters.** The accounts panel's selection is the account filter (the
//!   Account chip mirrors it), and hides the Account column. The Category
//!   and Date chips open menus; Uncategorised toggles. Search matches the
//!   merchant, the bank's merchant and the raw description.
//! - **Sort.** Clicking a column title lists every row in that order, with
//!   no day headers (P13), then reverses, then goes back to the days,
//!   newest first. Each title is a Tab stop after the toolbar, where Enter
//!   or Space sorts as a click does (`DESIGN.md` → "Keyboard paths").
//! - **Selection.** A click selects a row, ⇧-click a range and ⌘-click
//!   (Ctrl on Linux and Windows) adds or removes one. From the keyboard, ↑↓
//!   move the selection and ⇧↑⇧↓ extend it; ⌘↑/⌘↓ move the keyboard row
//!   without changing the selection and Space adds or removes it, as
//!   ⌘-click does.
//! - **Category edits.** Enter or a double-click on a row's category opens
//!   the category menu in place; the inspector's Category select and the
//!   bulk-action bar's Categorise set it for every selected row. Each goes
//!   through core as one undoable change batch; after a change to several
//!   rows the undo bar offers to revert it. The bar's Mark as transfer and
//!   Create rule are `transactions::bulk`'s.
//! - **Splits, tags, notes and names** (M3.9) are edited in the inspector
//!   (`transactions::editor`): each change is one undoable change batch too, and the
//!   register is read again so the table shows it.
//! - **Excluded rows, the Source section and manual rows** (M3.10): the
//!   Excluded chip shows excluded rows in their days (they never count in
//!   a day's net); the inspector's Source section ([`source`]) excludes,
//!   undoes the import or deletes a manual row through dialogs the shell
//!   opens ([`exclude_dialog`], [`confirm`]); ⌘N and a cash account's "New
//!   transaction" open [`new_transaction`]; a manual row's Date, Amount and
//!   Account are fields (`transactions::manual_edit`). After excluding, the
//!   undo bar offers to include the row again.
//! - **Every change** goes through the edit pipeline (`transactions::write`):
//!   sample data refused, the error said where the change was made, the
//!   undo bar, the register read again and the shell told, in one place.
//!
//! The table is a GPUI `list`: virtualised, with rows of their own heights
//! (day headers carry 4px more than a row when they draw a divider). The
//! view owns the selection (by transaction id, so it survives filtering)
//! and the list's scroll state; rows only present (`ui::transaction_row`).

pub mod arrived;
mod bulk;
pub mod confirm;
#[cfg(any(test, feature = "dev-driver"))]
pub(crate) mod describe;
mod editor;
pub mod exclude_dialog;
#[cfg(any(test, feature = "dev-samples"))]
pub mod fixture;
mod inspector;
mod ledger;
mod ledger_actions;
pub mod link_dialog;
#[cfg(any(test, feature = "dev-samples"))]
pub mod link_fixture;
pub mod linking;
pub mod links;
mod manual_edit;
pub mod new_transaction;
mod opened;
pub mod present;
pub mod rule_prompt;
pub mod selection;
pub mod source;
pub mod store;
pub mod transfer;
mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Instant;

use chrono::NaiveDate;
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, KeyBindingContextPredicate, ListAlignment,
    ListOffset, ListState, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, Subscription, Task, Window, div,
};
use orre_core::account::AccountKind;
use orre_core::change;
use orre_core::exclusion::{self, ExclusionReason};
use orre_core::id::{AccountId, BatchId, ChangeBatchId, TransactionId};
use orre_core::import::{self, UndoPreview};
use orre_core::inbox::own;
use orre_core::manual::{self, ManualTransaction};
use orre_core::note::UserNote;
use orre_core::reporting::period::MonthStart;
use orre_core::reporting::register::{
    CategoryCounts, DatePreset, Filter, Listing, Register, RegisterRow, Sort, SortColumn,
};
use orre_core::setting;
use orre_core::transfer as core_transfer;

use crate::accounts::CategoryPick;
use crate::accounts::inspector::AccountInspector;
use crate::accounts::panel::{PanelCategories, PanelCategory};
use crate::accounts::store::StoreError;
use crate::accounts::{Accounts, AccountsEvent};
use crate::format::{self, Sign};
use crate::shell::live::{Reloads, Wrote};
use crate::theme::tokens::{motion, size as token_size, spacing};
use crate::ui::button::{Button, ButtonVariant, Chip};
use crate::ui::empty_state::EmptyState;
use crate::ui::field::search_input;
use crate::ui::list::{Keys, ListKeysExt as _, Move, Reveal as _};
use crate::ui::menu::{self, MenuGroup, MenuList, SelectState, filter_groups};
use crate::ui::transaction_row::{MarkFade, TITLE_CONTEXT, TransactionColumn};

use arrived::{RegisterChange, RemovedNote};
use selection::{ClickKind, Selection};
use store::TransactionStore;
use write::{Offer, Policy, Said};

/// The key context of the canvas, where the arrow keys move the selection.
const TABLE_CONTEXT: &str = "OrreTransactionsTable";

/// The table's movement keys: ↑↓, ⇧↑⇧↓ to extend the selection, Home and
/// End.
const TABLE_KEYS: Keys = Keys::new(TABLE_CONTEXT).with_extend().with_ends();

/// The key context of the table itself (column header and rows, not the
/// toolbar or the bar over its foot), where ⌘↑/⌘↓ move the keyboard row and
/// Space adds or removes it (`DESIGN.md` → "Keyboard paths").
const ROWS_CONTEXT: &str = "OrreTransactionsRows";

/// Where the cursor keys are bound: the table, unless a text field in it
/// has focus (a row's category menu's filter), which keeps Space for
/// typing and ⌘↑/⌘↓ for its own.
const CURSOR_KEYS_CONTEXT: &str = "OrreTransactionsRows && !Input";

/// ⌘↑/⌘↓ (Ctrl on Linux and Windows) with what they do, as bound
/// (`secondary-`) and as a test-only `describe()` lists them.
const CURSOR_MOVES: [(&str, Move, &str); 2] = [
    ("secondary-up", Move::UP, "Move the keyboard row up"),
    ("secondary-down", Move::DOWN, "Move the keyboard row down"),
];

/// X: what it does to the focused row.
#[cfg(any(test, feature = "dev-driver"))]
const TOGGLE_ROW: &str = "Select or deselect the focused row";

/// Where the Ledger's own keys are bound: anywhere in it but a text field,
/// which keeps its letters and ⌘Z for itself (SLI-153).
const LEDGER_KEYS_CONTEXT: &str = "OrreTransactionsTable && !Input";

/// What Enter or Space does on a focused column title.
#[cfg(any(test, feature = "dev-driver"))]
const SORT_BY_TITLE: &str = "Sort by the focused column";

/// The labels of the canvas's own buttons (`describe()` lists them).
const SHOW: &str = "Show";
const MARK_AS_TRANSFER: &str = "Mark as transfer";
const CREATE_RULE: &str = "Create rule";

/// Menus taller than eight options scroll (`DESIGN.md` → "Accounts panel" →
/// "Menus").
const MENU_ROWS: f32 = 8.;

gpui_kit::actions!(
    orre_transactions,
    [
        /// Enter: open the category menu on the keyboard row.
        EditCategory,
        /// ⌘↑: move the keyboard row up, the selection unchanged.
        CursorUp,
        /// ⌘↓: move the keyboard row down, the selection unchanged.
        CursorDown,
        /// X: pick the focused row, or unpick it (SLI-153; Space before).
        ToggleRow,
        /// J: move the focus down.
        FocusDown,
        /// K: move the focus up.
        FocusUp,
        /// ⇧J: extend the picks down.
        ExtendDown,
        /// ⇧K: extend the picks up.
        ExtendUp,
        /// /: put the keys in the search.
        FocusSearch,
        /// ⌘Z: undo the last change the footer offers.
        UndoLast,
        /// Space: open the focused row, or close the open one.
        OpenRow,
        /// E: ask for a reason and exclude the row.
        ExcludeRow,
        /// T: mark a transfer.
        MarkTransfer,
    ]
);

/// Binds the table's and the menus' keys. Call once, before the first view
/// is created.
pub fn init(cx: &mut App) {
    TABLE_KEYS.bind(cx);
    cx.bind_keys([
        // In the rows only: Enter on a focused toolbar chip clicks the chip.
        KeyBinding::new("enter", EditCategory, Some(ROWS_CONTEXT)),
        KeyBinding::new("escape", Cancel, Some(TABLE_CONTEXT)),
        // Letters are commands, never typing (SLI-153), and only outside a
        // text field: the search and a row's fields keep them.
        KeyBinding::new("x", ToggleRow, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("space", OpenRow, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("e", ExcludeRow, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("t", MarkTransfer, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("j", FocusDown, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("k", FocusUp, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("shift-j", ExtendDown, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("shift-k", ExtendUp, Some(CURSOR_KEYS_CONTEXT)),
        KeyBinding::new("/", FocusSearch, Some(LEDGER_KEYS_CONTEXT)),
        KeyBinding::new("enter", Confirm { secondary: false }, Some(TITLE_CONTEXT)),
        KeyBinding::new("space", Confirm { secondary: false }, Some(TITLE_CONTEXT)),
    ]);
    // ⌘↑/⌘↓: `KeyBinding::new` can't resolve `secondary-` (⌘ on macOS, Ctrl
    // elsewhere), so `load` asks the platform, as the shell's shortcuts do.
    let context = Rc::new(
        KeyBindingContextPredicate::parse(CURSOR_KEYS_CONTEXT).expect("the key context parses"),
    );
    let bindings = CURSOR_MOVES.map(|(key, to, _)| {
        let action: Box<dyn gpui_kit::Action> = if to == Move::UP {
            Box::new(CursorUp)
        } else {
            Box::new(CursorDown)
        };
        KeyBinding::load(key, action, Some(context.clone()), false, None, cx)
            .expect("⌘↑ and ⌘↓ parse")
    });
    cx.bind_keys(bindings);
    let ledger = Rc::new(
        KeyBindingContextPredicate::parse(LEDGER_KEYS_CONTEXT).expect("the key context parses"),
    );
    cx.bind_keys([KeyBinding::load(
        "secondary-z",
        Box::new(UndoLast),
        Some(ledger),
        false,
        None,
        cx,
    )
    .expect("⌘Z parses")]);
    menu::init(cx);
}

/// Where the transactions come from.
pub enum Source {
    /// The database: what `orre` opens.
    Database(TransactionStore),
    /// The Paper fixture, which can't change (tests, `dev-samples`).
    #[cfg(any(test, feature = "dev-samples"))]
    Fixture,
    /// Nothing to read, and why: no data folder. The table says so, with
    /// no rows; never the sample data (W1-3).
    Unavailable(SharedString),
}

/// What the Transactions screen asks its owner (the shell) to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransactionsEvent {
    /// "Create rule…": open Rules on the preview with this rule, not saved
    /// (M3.13).
    CreateRule(orre_core::rule::RuleDefinition, orre_core::rule::RuleOrigin),
    /// "Open rule": show this rule in Rules (M3.13).
    OpenRule(orre_core::id::RuleId),
    /// "Link…" or "Link a payment…": open the link dialog.
    LinkRequested(links::LinkFrom),
    /// Links or shares changed: Owed to you reads them again.
    Changed,
    /// "Exclude…" or "Edit reason…": open the Exclude dialog (M3.10).
    ExcludeRequested(TransactionId),
    /// "Undo import…": open the undo confirmation for the batch (M3.10).
    UndoImportRequested(BatchId),
    /// Import `batch` was undone here, after the `LedgerChanged` that came
    /// with it: the import notice offering to undo it goes (SLI-63).
    ImportUndone(BatchId),
    /// "Delete transaction…" on a manual row: open its confirmation
    /// (M3.10).
    DeleteRequested(TransactionId),
    /// Rows were added, removed or moved, or left or rejoined a balance
    /// (M3.10): the accounts panel and the checks read again.
    LedgerChanged,
}

impl gpui_kit::EventEmitter<TransactionsEvent> for TransactionsView {}
impl gpui_kit::EventEmitter<Wrote> for TransactionsView {}
impl gpui_kit::EventEmitter<RegisterChanged> for TransactionsView {}

/// What a read changed in a register that was already loaded (LU.5): sent
/// after every such read that added, changed or removed a row, and never
/// for the first read, a failed read or a read that found nothing different.
///
/// The view only reports. Whether a read was asked for (the app's own write)
/// or came from another process is the shell's to judge, from the read it
/// started; `after_own_write` says only that this view's own write came
/// before the read, which is what the inspector's "removed" note uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterChanged {
    pub change: RegisterChange,
    pub after_own_write: bool,
}

/// What the row marks are doing ([`TransactionsView::set_marks`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkPhase {
    /// Drawn; a mark new to the set fades in over `--motion-base`.
    Shown,
    /// Fading out over 100ms and then invisible: the shell clears the set
    /// once the fade is over.
    FadingOut,
}

/// Which menu is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// The Account chip's.
    Account,
    /// The Category chip's.
    Category,
    /// The Date chip's.
    Date,
    /// The category select in place on a row.
    Row(TransactionId),
    /// The inspector's Category select.
    Inspector,
    /// The bulk-action bar's Categorise.
    Bulk,
    /// The inspector's tag menu, from "+ Tag".
    Tags,
    /// A split line's category select, by the line's key.
    SplitLine(u64),
    /// The Share section's Owed by select (M3.11).
    Person,
    /// A manual row's Account select (M3.10).
    ManualAccount,
}

impl Menu {
    /// Whether it has the filter field: the category and tag menus.
    fn has_filter(self) -> bool {
        !matches!(self, Menu::Account | Menu::Date | Menu::ManualAccount)
    }

    /// Whether it's a select field's menu, with a state of its own.
    fn is_field_select(self) -> bool {
        matches!(
            self,
            Menu::Inspector | Menu::SplitLine(_) | Menu::Person | Menu::ManualAccount
        )
    }
}

/// Where the list was scrolled to before a read, by what is at the top
/// rather than by position, so rows added above it don't move the view.
#[derive(Clone, Copy, Debug)]
struct ScrollAnchor {
    item: ScrolledTo,
    /// The item's position before the read, for when it has gone.
    index: usize,
    offset_in_item: gpui_kit::Pixels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrolledTo {
    Row(TransactionId),
}

/// One entry of the register's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TableItem {
    /// A transaction, by index into [`Register::rows`].
    Row(usize),
}

/// The list's entries: one line per row, each with its date (SLI-153: the
/// register has no day headers).
fn table_items(listing: &Listing) -> Vec<TableItem> {
    listing
        .rows
        .iter()
        .map(|&row| TableItem::Row(row))
        .collect()
}

/// The register's sort column for a title; `None` for Date, which isn't a
/// sort but the way back to days (M3.P13).
fn sort_column(column: TransactionColumn) -> Option<SortColumn> {
    match column {
        TransactionColumn::Merchant => Some(SortColumn::Merchant),
        TransactionColumn::Category => Some(SortColumn::Category),
        TransactionColumn::Account => Some(SortColumn::Account),
        TransactionColumn::Amount => Some(SortColumn::Amount),
        TransactionColumn::Date => None,
    }
}

fn table_column(column: SortColumn) -> TransactionColumn {
    match column {
        SortColumn::Merchant => TransactionColumn::Merchant,
        SortColumn::Category => TransactionColumn::Category,
        SortColumn::Account => TransactionColumn::Account,
        SortColumn::Amount => TransactionColumn::Amount,
    }
}

// What the canvas says ------------------------------------------------------
//
// The text the canvas draws, worked out apart from the elements, so the
// tests' `describe()` reads the same strings the view draws.

/// What a table row shows.
struct RowText {
    /// The merchant, made plain: it may be the bank's text.
    merchant: String,
    amount: String,
    /// Whether the category can be set in place (Enter, a click on the
    /// cell).
    editable: bool,
}

impl RowText {
    fn of(_: &TransactionsView, row: &RegisterRow) -> Self {
        Self {
            merchant: linking::name(&row.merchant),
            // No "+" on money in: the 500 weight says it (Pablo, point 7).
            amount: format::money(row.amount, Sign::Negative),
            editable: row.takes_category() && row.excluded.is_none(),
        }
    }
}

/// A toolbar chip: its label (the filter's value, or its name) and whether
/// it filters.
struct ChipText {
    label: String,
    active: bool,
    count: Option<String>,
}

impl ChipText {
    fn new(value: Option<String>, name: &str) -> Self {
        Self {
            active: value.is_some(),
            label: value.unwrap_or_else(|| name.to_owned()),
            count: None,
        }
    }
}

/// What the toolbar shows besides the search field.
struct ToolbarText {
    account: ChipText,
    category: ChipText,
    date: ChipText,
    uncategorised: ChipText,
    excluded: ChipText,
    /// A cash account is selected: "New transaction" in place of Import.
    manual: bool,
    /// The button's label and the shortcut on it.
    button: (&'static str, &'static str),
}

impl ToolbarText {
    fn of(view: &TransactionsView) -> Self {
        let account = view
            .filter
            .account
            .and_then(|id| view.register.account(id))
            .map(|account| account.name.clone());
        let category = view
            .filter
            .category
            .and_then(|id| view.register.category(id))
            .map(|category| category.label.clone());
        let date = present::date_chip(view.date, view.today, view.month_start);
        Self {
            account: ChipText::new(account, "Account"),
            category: ChipText::new(category, "Category"),
            date: ChipText::new(date, "Date"),
            uncategorised: ChipText {
                label: "Uncategorised".to_owned(),
                active: view.filter.uncategorised,
                count: Some(view.listing.uncategorised.to_string()),
            },
            excluded: ChipText {
                label: "Excluded".to_owned(),
                active: view.filter.include_excluded,
                count: None,
            },
            manual: view.on_manual_account(),
            button: if view.on_manual_account() {
                ("New transaction", "⌘N")
            } else {
                ("Import", "⌘I")
            },
        }
    }
}

/// What the table area says when it has no rows.
struct EmptyText {
    title: &'static str,
    body: Option<SharedString>,
    /// The key cap and what it does.
    shortcut: Option<(&'static str, &'static str)>,
}

/// The bar floating over the table's foot.
enum BarText {
    /// An edit on a row already left didn't save: the failure bar.
    Failed(SharedString),
    /// The undo bar.
    Undo(SharedString),
    /// The bulk-action bar, with the count selected.
    Bulk(String),
}

/// What the undo bar's Undo does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum UndoAction {
    /// Reverts a change batch: an edit to several rows, a link, an
    /// exclude (SLI-231).
    Batch(ChangeBatchId),
    /// Reverses a transfer-pair decision: a status change, not a change
    /// batch (M3.8).
    Transfer(core_transfer::Decision),
    /// Unmarks a pair "Mark as transfer" recorded: not a change batch
    /// either.
    Marked(core_transfer::Marked),
    /// Deletes the refund a suggested pair was linked as and suggests the
    /// pair again: not a change batch either.
    RefundLinked(orre_core::inbox::RefundLinked),
}

/// A change the undo bar can revert.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Undo {
    action: UndoAction,
    message: SharedString,
    /// The row Undo brings back selected, where the user left it: an
    /// excluded row, which left the table with the Excluded chip off.
    reveal: Option<TransactionId>,
}

/// An edit that didn't save on a row the user had already left (its
/// fields were saved as the selection moved): the inspector no longer shows
/// that row, so the failure bar says so, and its Show goes back to the row
/// with the reason said where the inspector says it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EditFailure {
    row: TransactionId,
    place: editor::EditPlace,
    reason: SharedString,
}

/// The day the screen starts on: the fixture's for the fixture, else the
/// computer's ([`crate::today`]).
fn starting_day(source: &Source) -> chrono::NaiveDate {
    #[cfg(any(test, feature = "dev-samples"))]
    if matches!(source, Source::Fixture) {
        return crate::accounts::fixture::today();
    }
    #[cfg(not(any(test, feature = "dev-samples")))]
    let _ = source;
    crate::today()
}

/// What the status bar counts (M3.10): "328 transactions · 2 excluded".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Transactions that count: every row but the excluded ones.
    pub transactions: usize,
    pub excluded: usize,
    /// The sample data: the status bar keeps the artboard's figure.
    pub sample: bool,
}

/// The Transactions screen.
pub struct TransactionsView {
    source: Source,
    register: Register,
    /// What each category group holds, counted when the register is read:
    /// the accounts panel's CATEGORIES.
    category_counts: CategoryCounts,
    /// Whether the register has been read once: until then the table is
    /// blank rather than "No transactions yet".
    loaded: bool,
    load_error: Option<SharedString>,
    /// The read in flight; replacing it drops a stale one.
    loading: Option<Task<()>>,
    /// Who reads the register again after the view's own write.
    reloads: Reloads,
    /// How many times the register has been read: the editor refreshes
    /// its fields when it moves.
    generation: u64,
    today: NaiveDate,
    /// The user's month start as of the last read (calendar months until
    /// one lands): what the month presets of the Date chip cut by.
    month_start: MonthStart,
    filter: Filter,
    date: DatePreset,
    sort: Sort,
    listing: Listing,
    items: Vec<TableItem>,
    /// Transaction ids in display order, for ranges and keyboard moves.
    order: Vec<TransactionId>,
    list: ListState,
    selection: Selection<TransactionId>,
    focus: FocusHandle,
    search: Entity<InputState>,
    menu: Option<Menu>,
    /// The popup menus' state (chips, the row, the bulk-action bar).
    menu_state: SelectState,
    /// The inspector's Category select.
    inspector_select: SelectState,
    menu_filter: Entity<InputState>,
    chip_focus: [FocusHandle; 3],
    /// The column titles' focus handles, in [`TransactionColumn::ALL`]'s
    /// order: Tab stops after the toolbar's.
    column_focus: [FocusHandle; 4],
    /// The column title that had focus when the view was last drawn, for
    /// the test-only `describe()`.
    #[cfg(any(test, feature = "dev-driver"))]
    focused_column: Option<TransactionColumn>,
    /// Why the last change wasn't saved, said under the inspector's Category.
    edit_error: Option<SharedString>,
    /// The inspector's fields for the selected transaction (M3.9).
    editor: editor::Editor,
    undo: Option<Undo>,
    /// The accounts panel's state and the account inspector, shown while an
    /// account is selected and no transaction is. Set by the shell.
    accounts: Option<(Entity<Accounts>, Entity<AccountInspector>)>,
    /// A row just added: selected and scrolled into view once the register
    /// has it, the filters that hide it cleared.
    reveal: Option<TransactionId>,
    /// The filters were changed without a window to set the search field
    /// with: it's set from `filter.text` at the next render.
    search_stale: bool,
    /// An edit typed on a row the user then left, which didn't save: the
    /// failure bar says so until it's dismissed or the selection moves.
    edit_failure: Option<EditFailure>,
    /// An edit the Ledger couldn't save: the footer says so while the
    /// editor keeps the typing, its own confirm the retry.
    unsaved: Option<ledger::Unsaved>,
    /// The opened row and its drafts (SLI-153).
    opened: Option<opened::Opened>,
    /// A row to scroll wholly into view once the list is laid out: one
    /// just opened, or whose category editor just opened (AC9).
    keep_whole: Option<TransactionId>,
    /// [`ledger`]'s keep-in-view pass scrolled, and looks once more.
    reveal_again: bool,
    /// The combobox or the reason popover opens above its cell: the list
    /// couldn't scroll it into view (the last rows).
    popover_above: bool,
    /// The category combobox's options, scrolled to the active one.
    combo_scroll: gpui_kit::ScrollHandle,
    /// E's reason popover, on its row.
    exclude_popover: Option<ledger_actions::ExcludePopover>,
    /// Why E or T did nothing, or that their write was refused, in the
    /// footer until the focus moves.
    footer_note: Option<ledger::FooterNote>,
    /// Whether a register has been read without error: the next one is
    /// compared with it ([`RegisterChange`]).
    has_register: bool,
    /// The view's own write came before the read now in flight: the rows
    /// that go in it went by the user's own hand.
    read_follows_own_write: bool,
    /// Every selected row went in a read from another process: the
    /// inspector says so until the next selection.
    removed: Option<RemovedNote>,
    /// The rows that wear the row mark, each with the moment it joined the
    /// set and a number for its fade's animation.
    marks: BTreeMap<TransactionId, (Instant, u64)>,
    mark_phase: MarkPhase,
    /// Counts the marks set, so a fade is a new animation.
    marks_set: u64,
    /// The register's width as last laid out: below 896px it drops the
    /// Account column.
    register_width: Option<Pixels>,
    /// Draws the old side pane whatever the Ledger's state, so tests of its
    /// sections can still reach them (SLI-153 draws it only to inspect an
    /// account).
    #[cfg(test)]
    inspector_pinned: bool,
    _subscriptions: Vec<Subscription>,
}

impl TransactionsView {
    /// The screen over `source`. The fixture opens with the Paper
    /// artboard's selection, the Amazon payment; the database is read in
    /// the background.
    pub fn new(source: Source, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search transactions"));
        let menu_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Find a category"));
        let (editor, editor_subscriptions) = editor::Editor::new(window, cx);
        let mut subscriptions = vec![
            cx.subscribe_in(&search, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.filter.text = input.read(cx).value().to_string();
                    this.refilter(cx);
                }
            }),
            cx.subscribe_in(&menu_filter, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let groups = this.visible_groups(cx);
                    if let Some(menu) = this.menu
                        && let Some(state) = this.select_state(menu)
                    {
                        state.highlight_first(&groups);
                    }
                    cx.notify();
                }
            }),
        ];
        subscriptions.extend(editor_subscriptions);
        let today = starting_day(&source);
        let mut view = Self {
            source,
            register: Register::default(),
            category_counts: CategoryCounts::default(),
            loaded: false,
            load_error: None,
            loading: None,
            reloads: Reloads::Itself,
            generation: 0,
            today,
            month_start: MonthStart::CALENDAR,
            filter: Filter::default(),
            date: DatePreset::AllTime,
            sort: Sort::Default,
            listing: Listing::default(),
            items: Vec::new(),
            order: Vec::new(),
            // Ten rows past each edge, so a fast scroll doesn't show blanks.
            list: ListState::new(0, ListAlignment::Top, token_size::CONTROL * 10.),
            selection: Selection::default(),
            menu_state: SelectState::with_trigger(focus.clone(), cx),
            inspector_select: SelectState::new(cx),
            chip_focus: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()],
            column_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            #[cfg(any(test, feature = "dev-driver"))]
            focused_column: None,
            focus,
            search,
            menu: None,
            menu_filter,
            edit_error: None,
            editor,
            undo: None,
            accounts: None,
            reveal: None,
            search_stale: false,
            edit_failure: None,
            unsaved: None,
            opened: None,
            keep_whole: None,
            combo_scroll: gpui_kit::ScrollHandle::new(),
            exclude_popover: None,
            reveal_again: false,
            popover_above: false,
            footer_note: None,
            has_register: false,
            read_follows_own_write: false,
            removed: None,
            marks: BTreeMap::new(),
            mark_phase: MarkPhase::Shown,
            marks_set: 0,
            register_width: None,
            #[cfg(test)]
            inspector_pinned: false,
            _subscriptions: subscriptions,
        };
        match &view.source {
            Source::Database(_) => view.reload(cx),
            Source::Unavailable(reason) => {
                let reason = reason.clone();
                view.loaded = true;
                view.load_error = Some(reason);
            }
            #[cfg(any(test, feature = "dev-samples"))]
            Source::Fixture => {
                view.apply(Ok((fixture::register(), MonthStart::CALENDAR)), cx);
                view.selection.set([fixture::id("txn-amazon-09")]);
            }
        }
        view
    }

    /// Filters by `accounts`' selection, and shows its selected account in
    /// the inspector while no transaction is selected (`DESIGN.md` →
    /// "Account inspector").
    pub fn show_accounts(
        &mut self,
        accounts: Entity<Accounts>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inspector = cx.new(|cx| AccountInspector::new(accounts.clone(), window, cx));
        self._subscriptions
            .push(cx.subscribe(&accounts, |this, _, event, cx| {
                if let AccountsEvent::Selected(account) = event {
                    this.set_account(*account, cx);
                }
            }));
        self.filter.account = accounts.read(cx).selected();
        self.accounts = Some((accounts, inspector));
        self.refilter(cx);
    }

    /// The account inspector to show instead of an empty one: set when an
    /// account is selected.
    pub fn account_inspector(&self, cx: &App) -> Option<Entity<AccountInspector>> {
        let (accounts, inspector) = self.accounts.as_ref()?;
        accounts.read(cx).selected().map(|_| inspector.clone())
    }

    /// The valuations canvas to show instead of the table: set while an
    /// asset or liability account is selected, which holds values, not
    /// transactions (M3.17, `DESIGN.md` → "Accounts you keep yourself").
    fn valuations_canvas(&self, cx: &App) -> Option<AnyElement> {
        let (_, inspector) = self.accounts.as_ref()?;
        let canvas = inspector.read(cx).valuations(cx)?;
        Some(canvas.into_any_element())
    }

    /// Puts the rows down, the keyboard row too, so the side pane shows
    /// the selected account (Accounts → Inspect…; SLI-153 draws the pane
    /// only with no row in hand).
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selection.release();
        self.after_clearing(cx);
    }

    /// Clears the selection and keeps the keyboard row: esc, and the
    /// selection bar's "Clear selection".
    fn clear_selected(&mut self, cx: &mut Context<Self>) {
        self.selection.clear();
        self.after_clearing(cx);
    }

    fn after_clearing(&mut self, cx: &mut Context<Self>) {
        // Selecting an account shows it in the inspector, over a removed
        // row's note.
        self.removed = None;
        self.undo = None;
        self.edit_failure = None;
        cx.notify();
    }

    /// Selects exactly `ids`, as if clicked in turn with ⌘ held.
    pub fn select(&mut self, ids: impl IntoIterator<Item = TransactionId>, cx: &mut Context<Self>) {
        self.selection.set(ids);
        if !self.selection.is_empty() {
            self.removed = None;
        }
        cx.notify();
    }

    /// Puts the row mark on `ids` (LU.5: rows that arrived or changed in a
    /// read from another process), replacing the set. A mark new to the set
    /// fades in over `--motion-base`; under `App::reduce_motion` fades jump
    /// to their end. With `phase` [`MarkPhase::FadingOut`] the marks fade
    /// out over 100ms and stay invisible: the shell sets an empty set after
    /// that, so the view runs no timer. Only listed rows draw a mark, so a
    /// row a filter hides has none (and the view's `describe()` lists only
    /// the listed marked rows); the set itself keeps the id for when it's
    /// listed again. Nothing here selects, scrolls or reloads.
    pub fn set_marks(
        &mut self,
        ids: BTreeSet<TransactionId>,
        phase: MarkPhase,
        cx: &mut Context<Self>,
    ) {
        self.marks_set += 1;
        let generation = self.marks_set;
        let now = Instant::now();
        let kept = std::mem::take(&mut self.marks);
        self.marks = ids
            .into_iter()
            .map(|id| (id, kept.get(&id).copied().unwrap_or((now, generation))))
            .collect();
        // A fade-out is a new animation for every mark, kept or not.
        if phase == MarkPhase::FadingOut && self.mark_phase != MarkPhase::FadingOut {
            for mark in self.marks.values_mut() {
                mark.1 = generation;
            }
        }
        self.mark_phase = phase;
        cx.notify();
    }

    /// Marks `ids` as already drawn, with no fade-in: Paper's sample on
    /// `JJY-0`, for the snapshot, which draws one frame.
    pub fn show_marks_drawn(&mut self, ids: BTreeSet<TransactionId>, cx: &mut Context<Self>) {
        self.set_marks(ids, MarkPhase::Shown, cx);
        if let Some(drawn) = Instant::now().checked_sub(motion::BASE) {
            for mark in self.marks.values_mut() {
                mark.0 = drawn;
            }
        }
    }

    /// The rows wearing the row mark.
    pub fn marked(&self) -> BTreeSet<TransactionId> {
        self.marks.keys().copied().collect()
    }

    /// Whether the row marks are shown or fading out.
    pub fn mark_phase(&self) -> MarkPhase {
        self.mark_phase
    }

    /// What the inspector says of the selected rows that went in a read from
    /// another process, until the next selection.
    pub fn removed_note(&self) -> Option<&RemovedNote> {
        self.removed.as_ref()
    }

    /// Whether row `id` is no longer in the register read: a dialog about it
    /// can't be confirmed (its primary is disabled, with
    /// [`arrived::DIALOG_CAPTION`] above the footer).
    pub fn row_removed(&self, id: TransactionId) -> bool {
        self.has_register && self.register.row(id).is_none()
    }

    /// The next read follows a write the app made, in another view (the
    /// shell's, say Accounts' undo import), not this one's: rows that go in
    /// it went by the user's own hand, so the inspector doesn't say they were
    /// removed outside the window.
    pub fn read_follows_own_write(&mut self) {
        self.read_follows_own_write = true;
    }

    /// Whether a read of the register is in flight.
    pub fn reading(&self) -> bool {
        self.loading.is_some()
    }

    /// The register the table shows.
    /// Today, as the screen dates things.
    pub fn today(&self) -> NaiveDate {
        self.today
    }

    /// Dates the view as of `today`, so a test reads a fixed day whatever
    /// the real date is; a date preset on show is cut again for it.
    #[cfg(test)]
    pub(crate) fn hold_day(&mut self, today: NaiveDate) {
        self.today = today;
        self.filter.dates = self.date.range(today, self.month_start);
    }

    pub fn register(&self) -> &Register {
        &self.register
    }

    /// What the filters and sort pick, as the table shows it.
    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// The selected rows, in display order.
    pub fn selected(&self) -> Vec<&RegisterRow> {
        self.selection
            .in_order(&self.order)
            .filter_map(|id| self.register.row(id))
            .collect()
    }

    /// After the view's own write, the shell reads the register again,
    /// with every other view of the ledger ([`crate::shell::live`]).
    pub fn reload_through_shell(&mut self) {
        self.reloads = Reloads::ByShell;
    }

    /// The view's own write changed the ledger: it reads the register again
    /// itself, or inside a shell drops the read in flight (it started
    /// before the write) and leaves the read to the shell.
    fn wrote_ledger(&mut self, cx: &mut Context<Self>) {
        self.read_follows_own_write = true;
        match self.reloads {
            Reloads::Itself => self.reload(cx),
            Reloads::ByShell => {
                self.loading = None;
                cx.emit(Wrote::of([orre_core::watch::Topic::Ledger]));
            }
        }
    }

    /// Reads the register again, in the background.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Source::Database(store) = &self.source else {
            return;
        };
        let store = store.clone();
        let today = self.today;
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let db = store.open()?;
                    let reader = db.reader()?;
                    let register = Register::load(&reader, today)?;
                    Ok::<_, crate::accounts::store::StoreError>((
                        register,
                        setting::month_start(&reader)?,
                    ))
                })
                .await
                .map_err(|error| SharedString::from(error.to_string()));
            this.update(cx, |this, cx| this.apply(result, cx)).ok();
        }));
    }

    fn apply(
        &mut self,
        result: Result<(Register, MonthStart), SharedString>,
        cx: &mut Context<Self>,
    ) {
        // Before the new register replaces the one the list's items index.
        let scrolled = self.scroll_anchor();
        let after_own_write = std::mem::take(&mut self.read_follows_own_write);
        let selected: Vec<TransactionId> = self.selection.in_order(&self.order).collect();
        let mut change = RegisterChange::default();
        self.loading = None;
        self.loaded = true;
        self.generation += 1;
        match result {
            Ok((register, month_start)) => {
                if month_start != self.month_start {
                    // A month preset still on show follows the new rule.
                    self.month_start = month_start;
                    self.filter.dates = self.date.range(self.today, month_start);
                }
                change = RegisterChange::of_read(
                    self.has_register.then(|| self.register.rows()),
                    register.rows(),
                );
                self.has_register = true;
                self.category_counts = register.category_counts();
                self.register = register;
                self.load_error = None;
            }
            Err(error) => {
                tracing::warn!(%error, "couldn't read the transactions");
                self.load_error = Some(error);
            }
        }
        // A read the app didn't ask for (another process wrote the database)
        // lands here too, and must leave the user where they were: the
        // filters, search text, sort and menus aren't touched, the selection
        // keeps the rows still listed (a selected row that has gone, say
        // its import was undone elsewhere, is dropped: nothing is selected
        // then, rather than another row the user didn't pick), and the
        // scroll stays on the same item, whatever came in above it.
        self.refilter(cx);
        self.restore_scroll(scrolled);
        if let Some(id) = self.reveal.take() {
            self.show_row(id, cx);
        }
        if !change.is_empty() {
            if !after_own_write {
                self.note_removed_selection(&selected, &change);
            }
            cx.emit(RegisterChanged {
                change,
                after_own_write,
            });
        }
    }

    /// When every row that was selected went in a read the view didn't ask
    /// for, the inspector says so, from the rows as they were.
    fn note_removed_selection(&mut self, selected: &[TransactionId], change: &RegisterChange) {
        if selected.is_empty() || !self.selection.is_empty() {
            return;
        }
        let gone: Vec<_> = selected
            .iter()
            .filter_map(|id| change.removed.iter().find(|row| row.id == *id).cloned())
            .collect();
        if gone.len() == selected.len() {
            self.removed = arrived::removed_note(&gone, self.today);
        }
    }

    /// Closes a menu whose row went in a read from another process: an
    /// inline category edit on it, or one of the inspector's, which has no
    /// row left to change.
    fn close_orphaned_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let orphaned = match self.menu {
            Some(Menu::Row(id)) => self.row_removed(id),
            Some(
                Menu::Inspector
                | Menu::Bulk
                | Menu::Tags
                | Menu::SplitLine(_)
                | Menu::Person
                | Menu::ManualAccount,
            ) => self.removed.is_some() && self.selection.is_empty(),
            _ => false,
        };
        if orphaned {
            self.close(window, cx);
        }
    }

    /// The item at the top of the list, and how far into it the list is
    /// scrolled; `None` while the list is at its very top, which stays there.
    fn scroll_anchor(&self) -> Option<ScrollAnchor> {
        let top = self.list.logical_scroll_top();
        if top.item_ix == 0 && top.offset_in_item <= gpui_kit::px(0.) {
            return None;
        }
        let item = match *self.items.get(top.item_ix)? {
            TableItem::Row(row) => ScrolledTo::Row(self.register.rows()[row].id),
        };
        Some(ScrollAnchor {
            item,
            index: top.item_ix,
            offset_in_item: top.offset_in_item,
        })
    }

    /// Scrolls to the item [`Self::scroll_anchor`] found, at its new place
    /// in the list; where it was by position if it has gone (the list then
    /// ends at its last item at most).
    fn restore_scroll(&self, anchor: Option<ScrollAnchor>) {
        let Some(anchor) = anchor else {
            return;
        };
        let found = self
            .items
            .iter()
            .position(|item| match (*item, anchor.item) {
                (TableItem::Row(row), ScrolledTo::Row(id)) => self.register.rows()[row].id == id,
            });
        self.list.scroll_to(match found {
            Some(item_ix) => ListOffset {
                item_ix,
                offset_in_item: anchor.offset_in_item,
            },
            None => ListOffset {
                item_ix: anchor.index.min(self.items.len().saturating_sub(1)),
                offset_in_item: gpui_kit::px(0.),
            },
        });
    }

    /// Selects row `id` and scrolls it into view, first clearing the
    /// filters that hide it (core's `Register::filter_showing`), so a row
    /// the user just added or asked to see is never left out of sight. The
    /// others stay as they were.
    fn show_row(&mut self, id: TransactionId, cx: &mut Context<Self>) {
        let Some(shown) = self.register.filter_showing(&self.filter, id) else {
            return;
        };
        if shown != self.filter {
            if shown.text != self.filter.text {
                self.search_stale = true;
            }
            if shown.dates.is_none() {
                self.date = DatePreset::AllTime;
            }
            if shown.account.is_none()
                && self.filter.account.is_some()
                && let Some((accounts, _)) = &self.accounts
            {
                accounts.update(cx, |accounts, cx| accounts.select(None, cx));
            }
            self.filter = shown;
            self.refilter(cx);
        }
        if self.order.contains(&id) {
            self.selection.set([id]);
            self.reveal_current();
        }
        cx.notify();
    }

    /// Sets the search field to `filter.text` after [`Self::show_row`]
    /// cleared it.
    fn sync_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.search_stale) {
            return;
        }
        let text = self.filter.text.clone();
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
    }

    /// The failure bar's message, while it shows.
    pub fn edit_failure_message(&self) -> Option<SharedString> {
        let failure = self.edit_failure.as_ref()?;
        let merchant = self
            .register
            .row(failure.row)
            .map(|row| linking::name(&row.merchant));
        Some(present::unsaved_message(merchant.as_deref()).into())
    }

    /// What the table area says when it has no rows, once it's been read.
    fn empty_text(&self) -> Option<EmptyText> {
        if !self.loaded || !self.listing.is_empty() {
            return None;
        }
        Some(if let Some(error) = &self.load_error {
            EmptyText {
                title: "Couldn't read the transactions",
                body: Some(error.clone()),
                shortcut: None,
            }
        } else if self.register.rows().is_empty() {
            EmptyText {
                title: "No transactions yet",
                body: None,
                shortcut: Some(("⌘I", "Import a statement")),
            }
        } else {
            EmptyText {
                title: "No transactions match",
                body: Some("Nothing matches the search and filters.".into()),
                shortcut: Some(("Esc", "Clear filters")),
            }
        })
    }

    /// The bar over the table's foot: the failure bar, else the undo bar,
    /// else the bulk-action bar while several rows are selected.
    fn bar_text(&self) -> Option<BarText> {
        if let Some(message) = self.edit_failure_message() {
            Some(BarText::Failed(message))
        } else if let Some(undo) = &self.undo {
            Some(BarText::Undo(undo.message.clone()))
        } else if self.selection.is_picked() {
            Some(BarText::Bulk(self.selection.len().to_string()))
        } else {
            None
        }
    }

    /// The failure bar's Show: back to the row, with why the edit didn't
    /// save said where the inspector says it.
    fn show_failed_edit(&mut self, cx: &mut Context<Self>) {
        let Some(failure) = self.edit_failure.take() else {
            return;
        };
        if self.register.row(failure.row).is_none() {
            cx.notify();
            return;
        }
        self.show_row(failure.row, cx);
        self.editor.restore_error = Some((failure.row, failure.place, failure.reason));
        cx.notify();
    }

    /// Picks the rows again from the register: after a filter, sort or
    /// data change. Selected rows the filters now hide are deselected.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.listing = self.register.select(&self.filter, self.sort);
        self.items = table_items(&self.listing);
        self.order = self
            .listing
            .rows
            .iter()
            .map(|&index| self.register.rows()[index].id)
            .collect();
        let kept: Vec<TransactionId> = self.selection.in_order(&self.order).collect();
        if kept.len() != self.selection.len() {
            self.selection.set(kept);
        }
        self.list.reset(self.items.len());
        cx.notify();
    }

    fn set_account(&mut self, account: Option<AccountId>, cx: &mut Context<Self>) {
        if self.filter.account != account {
            self.filter.account = account;
            self.refilter(cx);
        }
    }

    /// Clears the search and every filter, the panel's account included.
    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.filter.text.clear();
        self.filter.category = None;
        self.filter.uncategorised = false;
        self.filter.dates = None;
        self.filter.include_excluded = false;
        self.date = DatePreset::AllTime;
        match &self.accounts {
            Some((accounts, _)) => accounts.update(cx, |accounts, cx| accounts.select(None, cx)),
            None => self.filter.account = None,
        }
        self.refilter(cx);
    }

    fn has_filters(&self) -> bool {
        self.filter.account.is_some()
            || self.filter.category.is_some()
            || self.filter.dates.is_some()
            || self.filter.uncategorised
            || self.filter.include_excluded
            || !self.filter.text.trim().is_empty()
    }

    fn toggle_uncategorised(&mut self, cx: &mut Context<Self>) {
        self.set_uncategorised(!self.filter.uncategorised, cx);
    }

    /// Shows excluded rows in their days, or hides them (the Excluded chip,
    /// off by default).
    pub fn set_excluded(&mut self, on: bool, cx: &mut Context<Self>) {
        self.filter.include_excluded = on;
        self.refilter(cx);
    }

    /// What the status bar counts.
    pub fn counts(&self) -> Counts {
        let excluded = self
            .register
            .rows()
            .iter()
            .filter(|row| row.excluded.is_some())
            .count();
        Counts {
            transactions: self.register.rows().len() - excluded,
            excluded,
            sample: self.is_sample(),
        }
    }

    /// What the accounts panel lists under CATEGORIES, and which row the
    /// table is filtered to.
    pub fn panel_categories(&self) -> PanelCategories {
        let groups = self
            .category_counts
            .groups
            .iter()
            .filter_map(|count| {
                let category = self.register.category(count.category)?;
                Some(PanelCategory {
                    id: category.id,
                    label: category.label.clone().into(),
                    marker: present::marker(category.colour),
                    rows: count.rows,
                })
            })
            .collect();
        PanelCategories {
            groups,
            uncategorised: self.category_counts.uncategorised,
            picked: self.picked_category(),
        }
    }

    /// The panel row the table is filtered to: Uncategorised wins, as it
    /// narrows any category further.
    fn picked_category(&self) -> Option<CategoryPick> {
        if self.filter.uncategorised {
            Some(CategoryPick::Uncategorised)
        } else {
            self.filter.category.map(CategoryPick::Category)
        }
    }

    /// Filters by a row of the panel's CATEGORIES: a group, its
    /// subcategories included, or the rows that need a category; the two
    /// replace each other. With `toggle`, picking the row the table is
    /// already filtered to clears it, as clicking a selected account does.
    pub fn pick_category(&mut self, pick: CategoryPick, toggle: bool, cx: &mut Context<Self>) {
        if toggle && self.picked_category() == Some(pick) {
            self.filter.category = None;
            self.filter.uncategorised = false;
        } else {
            match pick {
                CategoryPick::Category(id) => {
                    self.filter.category = Some(id);
                    self.filter.uncategorised = false;
                }
                CategoryPick::Uncategorised => {
                    self.filter.category = None;
                    self.filter.uncategorised = true;
                }
            }
        }
        self.refilter(cx);
    }

    /// The account the accounts panel filters by, if any.
    pub fn selected_account(&self) -> Option<AccountId> {
        self.filter.account
    }

    /// Whether the selected account is one the user keeps by hand (cash):
    /// the toolbar offers "New transaction" in place of Import.
    fn on_manual_account(&self) -> bool {
        self.filter
            .account
            .and_then(|id| self.register.account(id))
            .is_some_and(|account| account.kind == AccountKind::Cash)
    }

    fn sort_by(&mut self, column: TransactionColumn, cx: &mut Context<Self>) {
        self.sort = match sort_column(column) {
            Some(column) => self.sort.next(column),
            None => Sort::Default,
        };
        self.refilter(cx);
    }

    // Menus ---------------------------------------------------------------

    /// The open menu's options before the filter field narrows them.
    fn menu_groups(&self, menu: Menu, cx: &App) -> Vec<MenuGroup> {
        match menu {
            Menu::Account => present::account_groups(&self.account_choices(cx)),
            Menu::Category => present::category_filter_groups(&self.register),
            Menu::Date => present::date_groups(self.today, self.month_start),
            Menu::Row(_) | Menu::Inspector | Menu::Bulk | Menu::SplitLine(_) => {
                present::category_groups(&self.register)
            }
            Menu::Tags => self.tag_menu(""),
            Menu::Person => links::person_groups(self, ""),
            Menu::ManualAccount => manual_edit::account_groups(&self.register),
        }
    }

    /// The tags of the inspector's transaction.
    /// The tags the tag menu ticks: the opened row's draft, or the
    /// selected row's.
    fn row_tags(&self) -> Vec<orre_core::id::TagId> {
        match &self.opened {
            Some(opened) => opened.tags(),
            None => self.single_row().map_or(Vec::new(), |row| row.tags.clone()),
        }
    }

    /// The tag menu's groups for `query`; the opened row's offers no new
    /// tag, since Save is its only write.
    fn tag_menu(&self, query: &str) -> Vec<MenuGroup> {
        let mut groups = present::tag_groups(&self.register, &self.row_tags(), query);
        if self.opened.is_some() {
            for group in &mut groups {
                group.options.retain(|option| {
                    option.key != present::NEW_TAG && option.key != present::NEW_PRIVATE_TAG
                });
            }
            groups.retain(|group| !group.options.is_empty());
        }
        groups
    }

    /// The state of `menu`: its select field's, or the popup menus'.
    fn select_state(&mut self, menu: Menu) -> Option<&mut SelectState> {
        match menu {
            Menu::Inspector => Some(&mut self.inspector_select),
            Menu::SplitLine(key) => self.editor.line_select(key),
            Menu::Person => Some(&mut self.editor.person_select),
            Menu::ManualAccount => Some(&mut self.editor.account_select),
            _ => Some(&mut self.menu_state),
        }
    }

    /// The open menu's options as shown.
    fn visible_groups(&self, cx: &App) -> Vec<MenuGroup> {
        let Some(menu) = self.menu else {
            return Vec::new();
        };
        if menu == Menu::Tags {
            let query = self.menu_filter.read(cx).value();
            return self.tag_menu(&query);
        }
        if menu == Menu::Person {
            let query = self.menu_filter.read(cx).value();
            return links::person_groups(self, &query);
        }
        let groups = self.menu_groups(menu, cx);
        if menu.has_filter() {
            filter_groups(&groups, &self.menu_filter.read(cx).value())
        } else {
            groups
        }
    }

    /// The accounts the Account menu offers: the panel's (each pot after its
    /// parent), or the register's without a panel.
    fn account_choices(&self, cx: &App) -> Vec<(AccountId, String)> {
        match &self.accounts {
            Some((accounts, _)) => accounts
                .read(cx)
                .data()
                .tree
                .rows()
                .map(|node| (node.account.id, node.account.name.clone()))
                .collect(),
            None => self
                .register
                .accounts()
                .iter()
                .map(|account| (account.id, account.name.clone()))
                .collect(),
        }
    }

    /// The key of the option the menu ticks.
    fn chosen_key(&self, menu: Menu) -> Option<SharedString> {
        let category = |id: Option<i64>| id.map(|id| SharedString::from(id.to_string()));
        match menu {
            Menu::Account => Some(
                self.filter
                    .account
                    .map_or(present::ALL.into(), |id| id.to_string().into()),
            ),
            Menu::Category => Some(category(self.filter.category).unwrap_or(present::ALL.into())),
            Menu::Date => Some(present::date_key(self.date).into()),
            Menu::Row(id) => self.register.row(id).and_then(|row| match row.category {
                orre_core::reporting::register::RowCategory::Category(id) => category(Some(id)),
                _ => None,
            }),
            Menu::Inspector | Menu::Bulk => {
                let selected = self.selected();
                let mut categories = selected.iter().map(|row| match row.category {
                    orre_core::reporting::register::RowCategory::Category(id) => Some(id),
                    _ => None,
                });
                let first = categories.next().flatten();
                categories
                    .all(|other| other == first)
                    .then(|| category(first))
                    .flatten()
            }
            Menu::SplitLine(key) => category(self.line_category(key)),
            Menu::Tags => None,
            Menu::Person => self
                .chosen_person()
                .map(|label| format!("person-{label}").into()),
            Menu::ManualAccount => self.single_row().map(|row| row.account.to_string().into()),
        }
    }

    /// Opens `menu`, as its chip, row or button would (snapshots).
    pub fn show_menu(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        // The inspector's fields follow a selection made just before.
        self.sync_editor(window, cx);
        if self.menu != Some(menu) {
            self.open(menu, window, cx);
        }
    }

    /// Whether it shows the Paper fixture (never in a release build).
    pub fn is_sample(&self) -> bool {
        !matches!(self.source, Source::Database(_) | Source::Unavailable(_))
    }

    /// Shows `register` instead of the Paper fixture: another artboard's
    /// rows (snapshots). Does nothing over the database.
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn show_fixture(&mut self, register: Register, cx: &mut Context<Self>) {
        if matches!(self.source, Source::Fixture) {
            self.apply(Ok((register, MonthStart::CALENDAR)), cx);
        }
    }

    /// Splits the selected row as its Split button does (snapshots).
    pub fn split_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_editor(window, cx);
        self.start_split(window, cx);
    }

    /// Types `text` into split line `line`'s amount field, as the user
    /// would (snapshots).
    pub fn type_split_amount(
        &mut self,
        line: usize,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_editor(window, cx);
        let Some(fields) = self
            .editor
            .split
            .as_ref()
            .and_then(|split| split.lines.get(line))
        else {
            return;
        };
        let (key, input) = (fields.key, fields.amount.clone());
        input.update(cx, |input, cx| {
            input.set_value(SharedString::from(text.to_owned()), window, cx);
            input.focus(window, cx);
        });
        self.line_amount_event(key, &input, &InputEvent::Change, window, cx);
    }

    /// Types `text` into the selected row's Merchant field, as the user
    /// would, without leaving it (snapshots).
    pub fn type_merchant(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_editor(window, cx);
        let text = SharedString::from(text.to_owned());
        self.editor
            .merchant
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    /// Removes split line `line` as its ✕ does (snapshots).
    pub fn remove_split_line_at(
        &mut self,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_editor(window, cx);
        let key = self
            .editor
            .split
            .as_ref()
            .and_then(|split| split.lines.get(line))
            .map(|fields| fields.key);
        if let Some(key) = key {
            self.remove_split_line(key, cx);
        }
    }

    /// Types `text` into the open menu's filter field (snapshots).
    pub fn type_in_menu(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_filter.update(cx, |filter, cx| {
            filter.set_value(SharedString::from(text.to_owned()), window, cx)
        });
        let groups = self.visible_groups(cx);
        if let Some(menu) = self.menu
            && let Some(state) = self.select_state(menu)
        {
            state.highlight_first(&groups);
        }
        cx.notify();
    }

    /// Sorts each day's rows (snapshots; the header's clicks in the app).
    pub fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.sort = sort;
        self.refilter(cx);
    }

    /// Shows only the rows that need a category, or every row.
    pub fn set_uncategorised(&mut self, on: bool, cx: &mut Context<Self>) {
        self.filter.uncategorised = on;
        self.refilter(cx);
    }

    /// Types `text` into the search field (snapshots; the field itself in
    /// the app).
    pub fn set_search(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
        self.filter.text = text.to_owned();
        self.refilter(cx);
    }

    fn open(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Some(menu) {
            self.close(window, cx);
            return;
        }
        if self.menu.is_some() {
            self.close(window, cx);
        }
        self.menu = Some(menu);
        let placeholder = match menu {
            // The opened row adds existing tags only: Save is its one write.
            Menu::Tags if self.opened.is_some() => "Find a tag",
            Menu::Tags => "Find or create a tag",
            Menu::Person => "Find or add a person",
            _ => "Find a category",
        };
        self.menu_filter.update(cx, |filter, cx| {
            filter.set_placeholder(placeholder, window, cx);
            filter.set_value("", window, cx);
        });
        let chosen = self.chosen_key(menu);
        let Some(state) = self.select_state(menu) else {
            self.menu = None;
            return;
        };
        state.set_open(true, chosen.as_ref(), window, cx);
        // The combobox opens with a choice active: the row's category, or
        // the first (Pablo, point 7), so ↵ assigns at once.
        if chosen.is_none() && matches!(menu, Menu::Row(_) | Menu::Bulk) {
            let groups = self.visible_groups(cx);
            self.menu_state.highlight_first(&groups);
        }
        if menu.has_filter() {
            self.menu_filter
                .update(cx, |filter, cx| filter.focus(window, cx));
        }
        if matches!(menu, Menu::Row(_) | Menu::Bulk) {
            self.popover_above = false;
            self.keep_whole = self.editing_row();
        }
        cx.notify();
    }

    /// Closes the open menu and puts focus back on what opened it.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        // The cell editor's typing goes with it, and so does its failure.
        if self.unsaved == Some(ledger::Unsaved::Category) {
            self.unsaved = None;
        }
        if menu.is_field_select() {
            if let Some(state) = self.select_state(menu) {
                state.set_open(false, None, window, cx);
            }
        } else {
            self.menu_state.dismiss();
            let back = match menu {
                Menu::Account => &self.chip_focus[0],
                Menu::Category => &self.chip_focus[1],
                Menu::Date => &self.chip_focus[2],
                Menu::Tags => self
                    .opened
                    .as_ref()
                    .map_or(&self.editor.tag_focus, |opened| &opened.tag_focus),
                _ => &self.focus,
            };
            back.focus(window, cx);
        }
        cx.notify();
    }

    fn move_highlight(&mut self, step: isize, cx: &mut Context<Self>) {
        let groups = self.visible_groups(cx);
        let Some(menu) = self.menu else {
            return;
        };
        if let Some(state) = self.select_state(menu) {
            state.move_highlight(&groups, step);
        }
        if matches!(menu, Menu::Row(_) | Menu::Bulk) {
            self.reveal_combo_option(cx);
        }
        cx.notify();
    }

    fn choose(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu else {
            return;
        };
        if matches!(menu, Menu::Row(_) | Menu::Bulk) {
            self.assign_category(menu, key, window, cx);
            return;
        }
        // What was typed into the tag menu names a new tag.
        let typed = self.menu_filter.read(cx).value().to_string();
        self.close(window, cx);
        match menu {
            Menu::Account => {
                let account = key.parse::<i64>().ok().map(AccountId::new);
                match &self.accounts {
                    Some((accounts, _)) => {
                        let accounts = accounts.clone();
                        accounts.update(cx, |accounts, cx| accounts.select(account, cx));
                    }
                    None => self.set_account(account, cx),
                }
            }
            Menu::Category => {
                self.filter.category = key.parse::<i64>().ok();
                self.refilter(cx);
            }
            Menu::Date => {
                if let Some(preset) = present::date_preset(key) {
                    self.date = preset;
                    self.filter.dates = preset.range(self.today, self.month_start);
                    self.refilter(cx);
                }
            }
            // The Ledger's cell editor, above.
            Menu::Row(_) | Menu::Bulk => {}
            Menu::Inspector => {
                if let Ok(category) = key.parse() {
                    let ids = self.selection.in_order(&self.order).collect();
                    self.categorise(ids, category, false, cx);
                }
            }
            Menu::SplitLine(line) => {
                if let Ok(category) = key.parse() {
                    self.set_line_category(line, category, cx);
                }
            }
            Menu::Person => match key.as_ref() {
                links::NEW_PERSON => self.choose_person(&typed, cx),
                key => {
                    if let Some(person) = links::person_from_key(key) {
                        let person = person.to_owned();
                        self.choose_person(&person, cx);
                    }
                }
            },
            Menu::ManualAccount => {
                if let Ok(id) = key.parse::<i64>() {
                    self.set_manual_account(AccountId::new(id), cx);
                }
            }
            Menu::Tags if self.opened.is_some() => {
                if let (Some(tag), Some(opened)) = (present::tag_from_key(key), &mut self.opened) {
                    opened.toggle(tag);
                    cx.notify();
                }
            }
            Menu::Tags => match key.as_ref() {
                present::NEW_TAG => self.create_tag(&typed, false, cx),
                present::NEW_PRIVATE_TAG => self.create_tag(&typed, true, cx),
                key => {
                    if let Some(tag) = present::tag_from_key(key) {
                        self.toggle_tag(tag, cx);
                    }
                }
            },
        }
    }

    /// The menu list for `menu`, wired to this view.
    fn menu_list(&self, menu: Menu, cx: &mut Context<Self>) -> MenuList {
        let groups = self.visible_groups(cx);
        let state = if menu == Menu::Inspector {
            &self.inspector_select
        } else {
            &self.menu_state
        };
        let label = match menu {
            Menu::Account | Menu::ManualAccount => "Account",
            Menu::Date => "Date",
            Menu::Tags => "Tags",
            _ => "Category",
        };
        let rows = groups
            .iter()
            .map(|group| group.options.len() + usize::from(group.label.is_some()))
            .sum::<usize>();
        let (moved, chosen, dismissed) = (
            cx.entity().downgrade(),
            cx.entity().downgrade(),
            cx.entity().downgrade(),
        );
        let mut list = MenuList::new(label, groups, self.chosen_key(menu), state)
            .own_keys()
            .on_move(move |step, _, cx| {
                moved
                    .update(cx, |this, cx| this.move_highlight(step, cx))
                    .ok();
            })
            .on_choose(move |key, window, cx| {
                chosen
                    .update(cx, |this, cx| this.choose(key, window, cx))
                    .ok();
            })
            .on_dismiss(move |window, cx| {
                dismissed.update(cx, |this, cx| this.close(window, cx)).ok();
            });
        if menu.has_filter() {
            list = list.filter(&self.menu_filter);
        }
        if menu.has_filter() || rows as f32 > MENU_ROWS {
            list = list.max_height(token_size::CONTROL * MENU_ROWS);
        }
        list
    }

    // Changes -------------------------------------------------------------

    /// Sets `category` on each of `ids` that can take it, through core: one
    /// undoable change batch. After a change to several rows, or to one
    /// when `undo_one` (the Ledger's policy, SLI-153), Undo is offered.
    /// Whether it saved: nothing to change is no failure.
    fn categorise(
        &mut self,
        ids: Vec<TransactionId>,
        category: i64,
        undo_one: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(target) = self.register.category(category) else {
            return false;
        };
        let (key, label) = (target.key.clone(), target.label.clone());
        let items: Vec<_> = ids
            .into_iter()
            .filter(|id| {
                self.register
                    .row(*id)
                    .is_some_and(RegisterRow::takes_category)
            })
            .map(|id| (id, key.clone()))
            .collect();
        if items.is_empty() {
            return true;
        }
        let count = items.len();
        let message = present::categorised_message(count, &label);
        let least = if undo_one { 1 } else { 2 };
        let policy = Policy::new(Said::Category)
            .log("couldn't change the category")
            .undo(
                move |batch: &Option<ChangeBatchId>| match batch.filter(|_| count >= least) {
                    Some(batch) => Offer::Show(UndoAction::Batch(batch), message),
                    None => Offer::Clear,
                },
            );
        let saved = self
            .write(policy, cx, |db| own::recategorize(db, &items))
            .is_ok();
        // One row's category set by hand may become a rule (D6.3).
        if saved && let [(id, _)] = items.as_slice() {
            self.propose_rule(*id, cx);
        }
        saved
    }

    fn undo_change(&mut self, cx: &mut Context<Self>) {
        let Some(undo) = self.undo.take() else {
            return;
        };
        match undo.action {
            UndoAction::Batch(batch) => {
                let policy = Policy::new(Said::Category)
                    .log("couldn't undo the change")
                    .emit(TransactionsEvent::Changed)
                    .always();
                if self.write(policy, cx, |db| change::undo(db, batch)).is_ok() {
                    // The read the write started shows the row again.
                    self.reveal = undo.reveal.or(self.reveal);
                }
            }
            UndoAction::Transfer(decision) => self.undo_transfer(decision, cx),
            UndoAction::Marked(marked) => self.unmark_transfer(marked, cx),
            UndoAction::RefundLinked(linked) => self.undo_refund_linked(linked, cx),
        }
        cx.notify();
    }

    // Exclusions, imports and manual rows (M3.10) --------------------------

    /// Excludes `id` for `reason` (or changes the reason and details of an
    /// excluded row) through core, as one change batch
    /// ([`exclusion::exclude_with_batch`]): a refusal writes nothing. The
    /// undo bar (the Ledger's footer) says "Excluded Pret · Duplicate" and
    /// its Undo (⌘Z) reverts the batch ([`change::undo`]), which brings the
    /// row back selected: with the Excluded chip off, an excluded row leaves
    /// the table. Including again is its own call ([`Self::include_again`]).
    pub fn exclude(
        &mut self,
        id: TransactionId,
        reason: ExclusionReason,
        note: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let name = self
            .register
            .row(id)
            .map(|row| linking::name(&row.merchant));
        let message = present::excluded_message(name.as_deref(), reason);
        let policy = Policy::ledger()
            .undo(move |batch: &ChangeBatchId| Offer::Show(UndoAction::Batch(*batch), message));
        self.write(policy, cx, |db| {
            exclusion::exclude_with_batch(db, id, reason, note).map(|(_, batch)| batch)
        })?;
        if let Some(undo) = &mut self.undo {
            undo.reveal = Some(id);
        }
        Ok(())
    }

    /// "Include again", the exclusion card's own button: its own call
    /// ([`exclusion::include_again`]), not a change batch. An undo bar still
    /// offering the row's exclude goes: there is nothing left to undo. A
    /// refusal (a lock) is said in the exclusion card.
    pub fn include_again(&mut self, id: TransactionId, cx: &mut Context<Self>) {
        let policy = Policy::new(Said::Inspector(editor::EditPlace::Exclusion))
            .sentence()
            .log("couldn't include a transaction again")
            .emit(TransactionsEvent::LedgerChanged);
        let included = self
            .write(policy, cx, |db| exclusion::include_again(db, id))
            .is_ok();
        if included
            && self
                .undo
                .as_ref()
                .is_some_and(|undo| undo.reveal == Some(id))
        {
            self.undo = None;
        }
    }

    /// What undoing import `batch` would remove.
    pub fn undo_import_preview(&self, batch: BatchId) -> Result<UndoPreview, SharedString> {
        self.query(|db| import::undo_preview(db, batch))
    }

    /// Undoes import `batch`; the table and the accounts panel read again.
    pub fn undo_import(
        &mut self,
        batch: BatchId,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let policy = Policy::ledger().undo(|_| Offer::Clear);
        self.write(policy, cx, |db| import::undo(db, batch))?;
        cx.emit(TransactionsEvent::ImportUndone(batch));
        Ok(())
    }

    /// Adds a manual transaction with the user's `note`; once the register
    /// has it, the new row is selected and scrolled into view.
    pub fn create_manual(
        &mut self,
        entry: &ManualTransaction,
        note: &str,
        cx: &mut Context<Self>,
    ) -> Result<TransactionId, SharedString> {
        let policy = Policy::ledger().undo(|_| Offer::Clear);
        let id = self.write(policy, cx, |db| -> Result<_, StoreError> {
            // Checked before the row is added: stored with it in one DB
            // transaction, so a failure adds nothing (and trying again can't
            // add the row twice).
            let note = UserNote::new(note)?;
            Ok(manual::create_with_note(db, entry, note.as_ref())?)
        })?;
        // Selected once the register, read again in the background, has it.
        self.reveal = Some(id);
        Ok(id)
    }

    /// Deletes manual transaction `id`.
    pub fn delete_manual(
        &mut self,
        id: TransactionId,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let policy = Policy::ledger().undo(|_| Offer::Clear);
        self.write(policy, cx, |db| manual::delete(db, id).map(drop))
    }

    // Selection -----------------------------------------------------------

    fn click_row(
        &mut self,
        id: TransactionId,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        let kind = if modifiers.shift {
            ClickKind::Extend
        } else if modifiers.secondary(cx) {
            ClickKind::Toggle
        } else {
            ClickKind::Replace
        };
        // A click elsewhere leaves the cell editor, writing nothing.
        if matches!(self.menu, Some(Menu::Row(_) | Menu::Bulk)) {
            self.close(window, cx);
        }
        self.selection.click(id, kind, &self.order);
        self.footer_note = None;
        self.exclude_popover = None;
        // So does a click on another row for the opened one; a double-click
        // opens the row.
        self.drop_opened_unless_current(cx);
        if kind == ClickKind::Replace && event.click_count() >= 2 {
            self.open_row(id, window, cx);
            return;
        }
        self.undo = None;
        self.edit_failure = None;
        self.focus.clone().focus(window, cx);
        cx.notify();
    }

    /// ↑↓, J/K, Home and End move the focus; ⇧ extends the picks.
    fn move_selection(&mut self, to: Move, cx: &mut Context<Self>) {
        match to {
            Move::Extend(step) => self.selection.extend_focus(step, &self.order),
            to => self.selection.move_focus(to, &self.order),
        }
        self.footer_note = None;
        self.exclude_popover = None;
        self.drop_opened_unless_current(cx);
        self.undo = None;
        self.edit_failure = None;
        self.reveal_current();
        cx.notify();
    }

    /// ⌘↑/⌘↓: moves the keyboard row, the selection as it was.
    fn move_cursor(&mut self, to: Move, cx: &mut Context<Self>) {
        self.selection.move_cursor(to, &self.order);
        self.reveal_current();
        cx.notify();
    }

    /// X: picks the focused row, or unpicks it.
    fn toggle_row(&mut self, cx: &mut Context<Self>) {
        self.footer_note = None;
        self.exclude_popover = None;
        if self.selection.pick_current(&self.order) {
            self.undo = None;
            self.edit_failure = None;
            cx.notify();
        }
    }

    /// The keyboard row, if Enter can open its category menu.
    fn editable_current(&self) -> Option<TransactionId> {
        self.selection.current().filter(|id| {
            self.register
                .row(*id)
                .is_some_and(|row| row.takes_category() && row.excluded.is_none())
        })
    }

    /// Enter: opens the category editor on the focused row, if it can
    /// take one, or with rows picked, on them all.
    fn edit_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_picked() {
            self.open(Menu::Bulk, window, cx);
        } else if let Some(id) = self.editable_current() {
            self.open(Menu::Row(id), window, cx);
        }
    }

    /// Escape: steps back one level: closes the opened row, else clears
    /// the selection, or with nothing selected, the filters.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.exclude_popover.is_some() {
            self.dismiss_exclude(window, cx);
        } else if self.opened.is_some() {
            self.close_opened(window, cx);
        } else if self.selection.is_empty() {
            if self.has_filters() {
                self.clear_filters(window, cx);
            }
        } else {
            self.clear_selected(cx);
        }
    }

    /// Scrolls the keyboard row into view.
    fn reveal_current(&self) {
        let Some(current) = self.selection.current() else {
            return;
        };
        let index = self.items.iter().position(|item| match item {
            TableItem::Row(row) => self.register.rows()[*row].id == current,
        });
        if let Some(index) = index {
            self.list.reveal(index);
        }
    }

    // Rendering -----------------------------------------------------------

    fn render_item(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // A list item is laid out on its own, at the list's width; the row
        // carries its own 24px side padding.
        let TableItem::Row(row) = self.items[index];
        let mark = self.row_mark(self.register.rows()[row].id);
        div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .child(self.render_ledger_row(row, window, cx))
            .children(mark)
            .into_any_element()
    }

    /// The row mark for row `id`, if it wears one.
    fn row_mark(&self, id: TransactionId) -> Option<AnyElement> {
        let (since, generation) = *self.marks.get(&id)?;
        let fade = match self.mark_phase {
            MarkPhase::FadingOut => MarkFade::Out,
            MarkPhase::Shown if since.elapsed() < motion::BASE => MarkFade::In,
            MarkPhase::Shown => MarkFade::Steady,
        };
        let animation = SharedString::from(format!("row-mark-{id}-{generation}"));
        Some(crate::ui::transaction_row::row_mark(animation, fade))
    }

    /// `trigger` as the opener of `menu`: a press toggles it, judged by
    /// whether it was open when drawn, as the field select does. The press
    /// outside the menu that closes it is the same press, so it mustn't
    /// open it again. A keyboard click on the trigger toggles it too.
    fn menu_trigger(&self, menu: Menu, trigger: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let was_open = self.menu == Some(menu);
        div()
            .flex()
            .flex_none()
            .capture_any_mouse_down(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if event.button != MouseButton::Left {
                        return;
                    }
                    if was_open {
                        this.close(window, cx);
                    } else if this.menu != Some(menu) {
                        this.open(menu, window, cx);
                        // The "+ Tag" pill is a focusable div: its own mouse
                        // down would take focus back from the menu's filter.
                        if menu == Menu::Tags {
                            window.prevent_default();
                        }
                    }
                }),
            )
            .child(trigger)
    }

    /// What a keyboard activation of a menu's trigger does; a mouse press
    /// is [`Self::menu_trigger`]'s.
    fn keyboard_toggle(
        menu: Menu,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static {
        move |this, event, window, cx| {
            if matches!(event, ClickEvent::Keyboard(_)) {
                this.open(menu, window, cx);
            }
        }
    }

    /// A filter chip that opens `menu`, with the menu below it while open.
    fn menu_chip(&self, menu: Menu, chip: Chip, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = match menu {
            Menu::Account => &self.chip_focus[0],
            Menu::Category => &self.chip_focus[1],
            _ => &self.chip_focus[2],
        };
        let chip = chip
            .menu(true)
            .track_focus(focus)
            .on_click(cx.listener(Self::keyboard_toggle(menu)));
        div()
            .relative()
            .flex_none()
            .child(self.menu_trigger(menu, chip, cx))
            .when(self.menu == Some(menu), |this| {
                this.child(menu::below(
                    token_size::CONTROL + spacing::S1,
                    self.menu_list(menu, cx),
                ))
            })
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ToolbarText {
            account,
            category,
            date,
            uncategorised,
            excluded,
            manual,
            button: (label, shortcut),
        } = ToolbarText::of(self);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .py(spacing::S3)
            .px(spacing::S4)
            // With "New transaction" (wider than Import) the toolbar
            // overflows 1440 by a few pixels: the search field gives them up.
            .child(
                search_input(&self.search)
                    .id("search")
                    .flex_shrink(1.)
                    .min_w_0(),
            )
            .child(self.menu_chip(
                Menu::Account,
                Chip::new("filter-account", account.label).active(account.active),
                cx,
            ))
            .child(self.menu_chip(
                Menu::Category,
                Chip::new("filter-category", category.label).active(category.active),
                cx,
            ))
            .child(self.menu_chip(
                Menu::Date,
                Chip::new("filter-date", date.label).active(date.active),
                cx,
            ))
            .child(
                Chip::new("filter-uncategorised", uncategorised.label)
                    .count(uncategorised.count.unwrap_or_default())
                    .active(uncategorised.active)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_uncategorised(cx))),
            )
            // No count: with one it overflowed the toolbar at 1440 (D6.3);
            // the status bar counts the excluded rows.
            .child(
                Chip::new("filter-excluded", excluded.label)
                    .active(excluded.active)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let on = !this.filter.include_excluded;
                        this.set_excluded(on, cx)
                    })),
            )
            .child(div().flex_1())
            .map(|this| {
                if manual {
                    // A cash account takes rows by hand (D6.3, `4D7-0`).
                    this.child(
                        Button::new("new-transaction", label)
                            .with_variant(ButtonVariant::Outline)
                            .shortcut(shortcut)
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(crate::shell::NewTransaction), cx)
                            }),
                    )
                } else {
                    this.child(
                        Button::new("import", label)
                            .with_variant(ButtonVariant::Outline)
                            .shortcut(shortcut)
                            // The shell opens the Import dialog (M3.4).
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(crate::shell::ImportStatement), cx)
                            }),
                    )
                }
            })
    }

    /// What the table area shows when it has no rows.
    fn render_empty(&self) -> Option<AnyElement> {
        let EmptyText {
            title,
            body,
            shortcut,
        } = self.empty_text()?;
        let state = EmptyState::new(title);
        let state = match body {
            Some(body) => state.body(body),
            None => state,
        };
        let state = match shortcut {
            Some((keys, label)) => state.shortcut(keys, label),
            None => state,
        };
        Some(
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(state)
                .into_any_element(),
        )
    }

    /// The register with the rows' keys and focus.
    fn render_rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(ROWS_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &CursorUp, _, cx| this.move_cursor(Move::UP, cx)))
            .on_action(cx.listener(|this, _: &CursorDown, _, cx| this.move_cursor(Move::DOWN, cx)))
            .on_action(cx.listener(|this, _: &ToggleRow, _, cx| this.toggle_row(cx)))
            .on_action(cx.listener(|this, _: &OpenRow, window, cx| this.toggle_opened(window, cx)))
            .on_action(cx.listener(|this, _: &ExcludeRow, window, cx| this.exclude_key(window, cx)))
            .on_action(
                cx.listener(|this, _: &MarkTransfer, window, cx| this.transfer_key(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FocusDown, _, cx| this.move_selection(Move::DOWN, cx)),
            )
            .on_action(cx.listener(|this, _: &FocusUp, _, cx| this.move_selection(Move::UP, cx)))
            .on_action(
                cx.listener(|this, _: &ExtendDown, _, cx| this.move_selection(Move::Extend(1), cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendUp, _, cx| this.move_selection(Move::Extend(-1), cx)),
            )
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.render_register(cx))
    }

    fn render_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(TABLE_CONTEXT)
            .on_list_move(
                &TABLE_KEYS,
                cx.listener(|this, to: &Move, _, cx| this.move_selection(*to, cx)),
            )
            .on_action(
                cx.listener(|this, _: &EditCategory, window, cx| this.edit_current(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search
                    .update(cx, |search, cx| search.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &UndoLast, _, cx| this.undo_change(cx)))
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .bg(crate::theme::tokens::v0_2::color::GROUND)
            .child(self.render_toolbar(cx))
            .child(self.render_rows(cx))
            .child(self.render_footer(cx))
    }
}

impl Render for TransactionsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.selection.is_empty() {
            self.removed = None;
        }
        self.close_orphaned_menu(window, cx);
        self.sync_search(window, cx);
        self.sync_editor(window, cx);
        #[cfg(any(test, feature = "dev-driver"))]
        {
            self.focused_column = TransactionColumn::ALL
                .into_iter()
                .zip(&self.column_focus)
                .find(|(_, focus)| focus.is_focused(window))
                .map(|(column, _)| column);
        }
        div()
            .flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .map(|this| match self.valuations_canvas(cx) {
                Some(canvas) => this.child(canvas),
                None => this.child(self.render_canvas(cx)),
            })
            .when(self.draws_inspector(cx), |this| {
                this.child(inspector::render(self, window, cx))
            })
    }
}

#[cfg(test)]
mod arrival_tests;
#[cfg(test)]
mod bulk_tests;
#[cfg(test)]
mod ledger_tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod reload_tests;
#[cfg(test)]
mod source_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transfer_tests;
#[cfg(test)]
mod write_tests;

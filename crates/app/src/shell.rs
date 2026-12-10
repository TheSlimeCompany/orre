//! The app shell (ROADMAP M3.1; `docs/DESIGN.md` → "Finance screens"): the
//! one window `orre` opens, and the frame every view sits in.
//!
//! Navigation is three places in a sidebar (`DESIGN.md` → "Layout" and
//! "Nav"; [`sidebar`]): Home, the Ledger and Accounts, with
//! "Import a file" and Settings at its foot. Beside it, top to bottom: the
//! title bar (the drag area and window controls), and the body, with the
//! view's left panel and its canvas (and inspector); the status bar runs
//! under both, and dialogs open over everything. Home has the accounts panel ([`crate::accounts::panel`]);
//! Accounts draws the same content as its canvas. The Inbox and Rules
//! aren't places: the status bar, Home and the views open them, with their
//! own lists.
//!
//! Settings is a dialog over the open view, not a view: the sidebar's
//! Settings item, ⌘, and the "AI access is off" row open it
//! ([`ShellView::open_settings`]), and Done or Esc closes it.
//!
//! Keyboard: ⌘1–⌘3 open the places and ⌘, opens Settings (Ctrl on Linux
//! and Windows); in the sidebar ↑ ↓ move and ↵ opens.
//!
//! The shell owns which view is open and the window's saved state
//! ([`window_state`]): [`open`] restores the bounds and the view from the
//! database, and the shell saves them again shortly after they change and
//! when the window closes.
//!
//! Importing (M3.4): ⌘I, the sidebar's "Import a file", the Transactions
//! toolbar's Import, or a file dropped anywhere on the window opens the
//! Import dialog
//! ([`crate::import::dialog`]); after an import the accounts panel and
//! Transactions read the database again, and the notification offers Undo.
//!
//! Excluding and manual rows (M3.10): ⌘N on Transactions, or a cash
//! account's "New transaction", opens the New-transaction dialog with the
//! selected account preset; the Transactions inspector's Source section
//! asks for the Exclude dialog, the undo-import confirmation and Delete
//! transaction, which the shell opens like the others. The status bar
//! counts the transactions and, when there are some, the excluded ones.
//!
//! It also owns the accounts ([`Accounts`], M3.2), which the panel, the
//! Transactions inspector and the account dialogs share, and opens those
//! dialogs over everything when the panel or inspector asks; and Settings
//! ([`SettingsView`], M3.15, M3.16), whose dialogs it opens the same way,
//! and whose kill switch the status bar shows.
//!
//! Live updates (LU.3, [`live`]): the views read again when another process
//! changes the database, and after the app's own writes, which the views
//! name to the shell rather than reloading themselves.

pub mod arrivals;
#[cfg(any(test, feature = "dev-driver"))]
pub mod describe;
pub mod live;
pub mod sidebar;
mod status;
pub mod window_state;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use gpui_kit::AnyView;
use gpui_kit::component::window_border;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Action, App, AppContext as _, Bounds, Context, Entity, ExternalPaths, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, KeyBindingContextPredicate,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, WeakEntity, Window,
    WindowOptions, div, px, size,
};
use orre_core::setting::WindowState;
use orre_core::watch::Topic;
use orre_core::{clock, paths};

use crate::accounts::add_balance::AddBalanceDialog;
use crate::accounts::close::CloseAccountDialog;
use crate::accounts::delete::DeleteAccountDialog;
use crate::accounts::new_account::NewAccountDialog;
use crate::accounts::panel::PanelCategories;
use crate::accounts::store::AccountStore;
use crate::accounts::{self, Accounts, AccountsEvent, DialogClosed};
use crate::checks::lock::{LockDialog, UnlockDialog};
use crate::checks::store::ChecksStore;
use crate::checks::view::ChecksView;
use crate::checks::{self, Checks, ChecksEvent, Queue};
use crate::import::dialog::ImportDialog;
use crate::import::store::ImportStore;
use crate::import::{self, ImportWrite, Imports, ImportsChanged};
use crate::inbox::arrival::Arrived;
use crate::inbox::store::InboxStore;
use crate::inbox::view::InboxView;
use crate::inbox::{self, Inbox};
use crate::overview::store::OverviewStore;
use crate::overview::{OverviewEvent, OverviewView};
use crate::rules::dialogs::{DeleteNameDialog, DeleteRuleDialog, UndoChangeDialog};
use crate::rules::store::RulesStore;
use crate::rules::view::RulesView;
use crate::rules::{self, Rules, RulesEvent};
use crate::settings::delete::DeleteBackupDialog;
use crate::settings::enable::EnableDialog;
use crate::settings::export::ExportDialog;
use crate::settings::remove::RemoveDialog;
use crate::settings::restore::{RestoreDialog, Stage};
use crate::settings::store::SettingsStore;
use crate::settings::{self, Section, SettingsEvent, SettingsView};
use crate::theme::tokens::{color, size as token_size, typography};
use crate::transactions::confirm::{DeleteTransactionDialog, UndoImportDialog};
use crate::transactions::exclude_dialog::ExcludeDialog;
use crate::transactions::link_dialog::LinkDialog;
use crate::transactions::new_transaction::NewTransactionDialog;
use crate::transactions::store::TransactionStore;
use crate::transactions::{self, TransactionsView};
use crate::transactions::{Counts, RegisterChanged, TransactionsEvent};
use crate::ui::icon::Glyph;
use crate::ui::status_bar::{StatusBar, StatusItem};
use crate::ui::text::TextRoleExt as _;
use crate::ui::title_bar::{self, TitleBar};

use arrivals::{ArrivalLine, Phase};
use live::{Live, Shown, Wrote};
use sidebar::{Item, Sidebar};
use status::{Ai, ChecksStatus, Status};
use window_state::WindowStore;

/// The key context of the whole window, where the view shortcuts work.
const SHELL_CONTEXT: &str = "OrreShell";

/// How long the window must stay put before its state is saved, so a drag
/// or a resize writes once, after it ends.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// How often the status bar's clock is read.
const CLOCK_TICK: Duration = Duration::from_secs(30);

gpui_kit::actions!(
    orre_shell,
    [
        /// ⌘ and its place's number ([`View::PLACES`]; ⌘1): open Home.
        ShowHome,
        /// ⌘2: open the Ledger.
        ShowLedger,
        /// ⌘3: open Accounts.
        ShowAccounts,
        /// ⌘,: open Settings.
        OpenSettings,
        /// ⌘I: import a statement (M3.4).
        ImportStatement,
        /// ⌘N on the Ledger: add a transaction by hand (M3.10).
        NewTransaction,
    ]
);

/// One of Orre's views: a place in the sidebar, or the Inbox or Rules
/// (opened from the status bar and the views). Settings isn't a view: it's
/// a dialog over the open one ([`ShellView::open_settings`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    /// The view a first launch opens, the first place: how the month is
    /// going.
    #[default]
    Home,
    Ledger,
    /// The accounts, net worth and categories, as the view's own canvas.
    Accounts,
    /// Not a place: the status bar, Home's review line and the checks open
    /// it.
    Inbox,
    /// Not a place: the Ledger's rule prompts and the categories open it.
    Rules,
}

/// Settings' name: on the sidebar's item, and as the window's title while
/// its dialog is open.
pub const SETTINGS_LABEL: &str = "Settings";

impl View {
    /// The sidebar's places, in order, each opened by ⌘ and its number
    /// (`DESIGN.md` → "Nav").
    pub const PLACES: [View; 3] = [View::Home, View::Ledger, View::Accounts];

    /// Every view: the places, the Inbox, then Rules.
    pub const ALL: [View; 5] = [
        View::Home,
        View::Ledger,
        View::Accounts,
        View::Inbox,
        View::Rules,
    ];

    /// The key the window state saves the view under. Stable: changing one
    /// reopens saved windows on the default view.
    pub fn key(self) -> &'static str {
        match self {
            View::Home => "home",
            View::Ledger => "ledger",
            View::Accounts => "accounts",
            View::Inbox => "inbox",
            View::Rules => "rules",
        }
    }

    /// The view saved under `key`, if this build has it. Windows saved
    /// under the old keys `overview` and `transactions` open on Home and
    /// the Ledger, and one saved on `settings`, now a dialog, on Home.
    pub fn from_key(key: &str) -> Option<View> {
        match key {
            "overview" | "settings" => Some(View::Home),
            "transactions" => Some(View::Ledger),
            key => View::ALL.into_iter().find(|view| view.key() == key),
        }
    }

    /// The name on its nav item and in its title.
    pub fn label(self) -> &'static str {
        match self {
            View::Home => "Home",
            View::Ledger => "Ledger",
            View::Accounts => "Accounts",
            View::Inbox => "Inbox",
            View::Rules => "Rules",
        }
    }

    /// The element id of its sidebar item: a place's. The others have
    /// none.
    pub fn element_id(self) -> Option<&'static str> {
        match self {
            View::Home => Some("nav-home"),
            View::Ledger => Some("nav-ledger"),
            View::Accounts => Some("nav-accounts"),
            View::Inbox | View::Rules => None,
        }
    }

    /// Whether it's one of the sidebar's [`View::PLACES`].
    pub fn is_place(self) -> bool {
        View::PLACES.contains(&self)
    }

    /// Whether a saved window reopens on it: a place.
    pub fn is_restored(self) -> bool {
        self.is_place()
    }

    /// Whether the view filters by account, and so has the accounts panel
    /// on its left (`DESIGN.md` → "Accounts panel"): Home only. Accounts
    /// draws the same content as its canvas instead.
    pub fn has_accounts_panel(self) -> bool {
        self == View::Home
    }

    /// The action its shortcut dispatches: places only.
    fn show_action(self) -> Option<Box<dyn Action>> {
        match self {
            View::Home => Some(Box::new(ShowHome)),
            View::Ledger => Some(Box::new(ShowLedger)),
            View::Accounts => Some(Box::new(ShowAccounts)),
            View::Inbox | View::Rules => None,
        }
    }
}

/// Each of `places` with its shortcut: ⌘ and its number from 1, in order,
/// so the numbers have no holes.
pub fn place_shortcuts<P: Copy>(places: &[P]) -> Vec<(String, P)> {
    places
        .iter()
        .enumerate()
        .map(|(index, place)| (format!("secondary-{}", index + 1), *place))
        .collect()
}

/// The keys that open Import, in GPUI's syntax: bound by [`init`] and
/// shown in hints through [`crate::ui::kbd::shortcut_label`].
pub const IMPORT_KEYS: &str = "secondary-i";

/// Binds the shell's shortcuts and the Transactions table's keys, and
/// starts recording which keys are down (for the toggles' guard). Call
/// once, before [`open`] or the first [`ShellView`].
pub fn init(cx: &mut App) {
    // Before any toggle is drawn: a key held as focus reaches one counts.
    crate::ui::toggle::track_pressed_keys(cx);
    let places = place_shortcuts(&View::PLACES)
        .into_iter()
        .filter_map(|(keys, view)| Some((keys, view.show_action()?)));
    let others: [(String, Box<dyn Action>); 3] = [
        ("secondary-,".to_owned(), Box::new(OpenSettings)),
        (IMPORT_KEYS.to_owned(), Box::new(ImportStatement)),
        ("secondary-n".to_owned(), Box::new(NewTransaction)),
    ];
    let bindings: Vec<_> = places.chain(others).collect();
    let context = Rc::new(
        KeyBindingContextPredicate::parse(SHELL_CONTEXT).expect("the shell's key context parses"),
    );
    // `KeyBinding::new` can't resolve `secondary-` (⌘ on macOS, Ctrl
    // elsewhere); `load` asks the platform.
    let bindings: Vec<_> = bindings
        .into_iter()
        .map(|(keys, action)| {
            KeyBinding::load(&keys, action, Some(context.clone()), false, None, cx)
                .expect("the shell's shortcuts parse")
        })
        .collect();
    cx.bind_keys(bindings);
    sidebar::init(cx);
    crate::ui::button::init(cx);
    transactions::init(cx);
    accounts::init(cx);
    inbox::init(cx);
    checks::init(cx);
    rules::init(cx);
    settings::init(cx);
}

/// The status `orre` exits with when its window can't open, so launchers
/// and scripts see the failure.
pub const WINDOW_FAILED_EXIT_CODE: i32 = 1;

/// Opens Orre's window as it was last left: the saved bounds and view
/// from the database in the data dir, or 1440×900 (the size it's designed
/// at, where the screen allows) on Home.
///
/// The window opens once the live-updates baseline is taken, on a
/// background thread, so it comes before any view's first read ([`live`]).
/// A window that can't open is logged and the process exits with
/// [`WINDOW_FAILED_EXIT_CODE`].
pub fn open(cx: &mut App) {
    let database = paths::database_path();
    let store = match &database {
        Ok(database) => Some(WindowStore::new(database.clone())),
        Err(error) => {
            tracing::warn!(%error, "no data dir; the window state won't be kept");
            None
        }
    };
    let saved = store.as_ref().and_then(WindowStore::load);
    let fallback = Bounds::centered(None, size(px(1440.), px(900.)), cx);
    let displays: Vec<_> = cx
        .displays()
        .iter()
        .map(|display| display.bounds())
        .collect();
    let options = WindowOptions {
        window_bounds: Some(window_state::restored_bounds(
            saved.as_ref(),
            &displays,
            fallback,
        )),
        window_min_size: Some(size(
            token_size::WINDOW_MIN_WIDTH,
            token_size::WINDOW_MIN_HEIGHT,
        )),
        ..title_bar::window_options()
    };
    let view = window_state::restored_view(saved.as_ref());
    let watched_path = database.as_ref().ok().cloned();
    cx.spawn(async move |cx| {
        let watched = match watched_path {
            Some(path) => Some(
                cx.background_spawn(async move { live::baseline(&path) })
                    .await,
            ),
            None => None,
        };
        let opened = cx.update(|cx| {
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    let database = database.map_err(|error| error.to_string());
                    let mut shell = ShellView::from_database(view, database, window, cx);
                    if let Some(store) = store {
                        shell.keep_window_state(store, window, cx);
                    }
                    shell.keep_time(cx);
                    if let Some(watched) = watched {
                        shell.watch(watched, cx);
                        shell.keep_watching(window, cx);
                    }
                    shell
                })
            })
        });
        match opened {
            // A dev build drives this window over a local socket (ROADMAP
            // U.5), against a scratch data dir only.
            #[cfg(feature = "dev-driver")]
            Ok((window, shell)) => cx.update(|cx| crate::dev_driver::start(window, shell, cx)),
            #[cfg(not(feature = "dev-driver"))]
            Ok(_) => {}
            Err(error) => {
                tracing::error!(%error, "couldn't open the window");
                // Exit directly rather than `cx.quit()`: on macOS GPUI's quit
                // terminates the process with status 0 and `run` never
                // returns. Logging writes to stderr synchronously and nothing
                // is open yet, so there is nothing to flush.
                std::process::exit(WINDOW_FAILED_EXIT_CODE);
            }
        }
    })
    .detach();
}

/// Saving the window state: the latest state, the one last written, and the
/// pending delayed save.
struct Persistence {
    store: WindowStore,
    latest: WindowState,
    saved: Option<WindowState>,
    pending: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// What the shell does when a dialog closes, by its own Cancel or by
/// [`ShellView::close_dialog`].
type OnClosed = fn(&mut ShellView, &mut Window, &mut Context<ShellView>);

/// A dialog open over the window, what its closing does, and its
/// subscription to its closing.
struct OpenDialog {
    view: AnyView,
    on_closed: OnClosed,
    _closed: Subscription,
}

/// The dialogs open over the window: a base one, and at most one stacked
/// over it on a second scrim (the Delete backup confirm over Settings). A
/// stacked dialog can't be there without a base.
struct Dialogs {
    base: OpenDialog,
    stacked: Option<OpenDialog>,
    /// What opened Settings, while Settings or a dialog standing in its
    /// place is the base: focus goes back to it when Settings closes.
    settings_opener: Option<SettingsOpener>,
}

/// The control that opened Settings, where focus goes when it closes.
#[derive(Clone, Debug)]
enum SettingsOpener {
    /// The sidebar's Settings row.
    SettingsRow,
    /// The sidebar's "AI access is off" row.
    StatusRow,
    /// Anything else (⌘, the status bar, the dev driver): what had focus
    /// when Settings opened.
    Previous(Option<FocusHandle>),
}

impl Dialogs {
    /// The one on top, which takes the clicks and the keys.
    fn top(&self) -> &OpenDialog {
        self.stacked.as_ref().unwrap_or(&self.base)
    }
}

/// The window's root view: the shell around the open view.
pub struct ShellView {
    /// The open view, under the Settings dialog while that's open.
    view: View,
    transactions: Entity<TransactionsView>,
    /// The Overview (M4.1): the month's figures, the chart, categories and
    /// recurring payments, filtered by the accounts panel's selection.
    overview: Entity<OverviewView>,
    overview_subscriptions: Vec<Subscription>,
    accounts: Entity<Accounts>,
    /// The suggestions (M3.6), which the Inbox's panel, canvas and the
    /// tab's badge share.
    inbox: Entity<Inbox>,
    inbox_view: Entity<InboxView>,
    /// The review queues (M3.12), under CHECKS in the Inbox's panel, and
    /// the status bar's failing balance checks.
    checks: Entity<Checks>,
    checks_view: Entity<ChecksView>,
    checks_subscriptions: Vec<Subscription>,
    /// The Rules view (M3.13): rules, merchant names and change history.
    rules: Entity<Rules>,
    rules_view: Entity<RulesView>,
    rules_subscriptions: Vec<Subscription>,
    settings: Entity<SettingsView>,
    /// The dialogs open over the window.
    dialog: Option<Dialogs>,
    /// What the status bar counts, as Transactions last said.
    counts: Counts,
    /// What the accounts panel's CATEGORIES shows, as Transactions last
    /// said.
    panel_categories: PanelCategories,
    /// Where imports go, and the notification after one (M3.4).
    imports: Entity<Imports>,
    /// The Import dialog while it's the one open, for a file dropped on
    /// the window.
    import_dialog: Option<WeakEntity<ImportDialog>>,
    /// The accounts panel's focus: a Tab stop where the arrow keys move the
    /// selected account.
    panel_focus: FocusHandle,
    /// The sidebar's items' focus, for ↑ ↓ and ↵ ([`sidebar`]).
    sidebar: Sidebar,
    focus: FocusHandle,
    persistence: Option<Persistence>,
    /// The time the status bar's "Imported 2 min ago" counts from, and
    /// the task that keeps it current ([`Self::keep_time`]).
    now: DateTime<Utc>,
    clock: Option<Task<()>>,
    /// Live updates ([`live`]): `None` until [`Self::watch`], and in tests
    /// that don't watch, where the app's own writes reload the views at
    /// once.
    live: Option<Live>,
    /// What arrived from other processes (LU.5).
    arrived: Shown,
    _subscriptions: Vec<Subscription>,
}

/// What a shell is built from: each view's data, before the shell
/// subscribes to it.
struct Parts {
    accounts: Entity<Accounts>,
    source: transactions::Source,
    inbox: Entity<Inbox>,
    settings: Entity<SettingsView>,
    imports: Imports,
    overview: OverviewView,
}

impl ShellView {
    /// The shell showing `view` over the database at `database`, as `orre`
    /// opens it; with `Err` (no data folder, and why), every view says so,
    /// Transactions and the Overview included: no sample data (W1-3).
    pub fn from_database(
        view: View,
        database: Result<PathBuf, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let no_folder = |error: &String| format!("Orre has no data folder: {error}");
        let (accounts, source, inbox, checks, rules, imports, overview) = match &database {
            Ok(database) => (
                Accounts::unloaded(AccountStore::new(database.clone())),
                transactions::Source::Database(TransactionStore::new(database.clone())),
                Inbox::unloaded(InboxStore::new(database.clone())),
                Checks::unloaded(ChecksStore::new(database.clone())),
                Rules::unloaded(RulesStore::new(database.clone())),
                Imports::from_store(ImportStore::new(database.clone())),
                // Read in the background, as of today.
                OverviewView::unloaded(OverviewStore::new(database.clone()), crate::today()),
            ),
            // Without a data folder there's nothing to read: each view says
            // why.
            Err(error) => (
                Accounts::unavailable(no_folder(error)),
                transactions::Source::Unavailable(no_folder(error).into()),
                Inbox::unavailable(no_folder(error)),
                Checks::unavailable(no_folder(error)),
                Rules::unavailable(no_folder(error)),
                Imports::unavailable(no_folder(error)),
                OverviewView::unavailable(no_folder(error)),
            ),
        };
        let accounts = cx.new(|_| accounts);
        let inbox = cx.new(|_| inbox);
        let settings = cx.new(|cx| match &database {
            Ok(database) => SettingsView::from_store(SettingsStore::new(database.clone()), cx),
            Err(error) => SettingsView::unavailable(no_folder(error), cx),
        });
        let parts = Parts {
            accounts,
            source,
            inbox,
            settings,
            imports,
            overview,
        };
        let mut shell = ShellView::with_parts(view, parts, window, cx);
        let checks = cx.new(|_| checks);
        checks.update(cx, |checks, cx| checks.start_loading(cx));
        shell.install_checks(checks, window, cx);
        let rules = cx.new(|_| rules);
        shell.install_rules(rules, window, cx);
        let overview = shell.overview.clone();
        shell.install_overview(overview.clone(), window, cx);
        if database.is_ok() {
            overview.update(cx, |overview, cx| overview.reload(cx));
        }
        shell
    }

    /// The shell showing `view` with the sample accounts, keeping no window
    /// state (tests, snapshots).
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn new(view: View, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let accounts = cx.new(|_| Accounts::fixture(accounts::fixture::accounts()));
        Self::with_accounts(view, accounts, window, cx)
    }

    /// The shell showing `view` with `accounts` in its panel, the sample
    /// transactions, an empty Inbox and Settings on sample data.
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn with_accounts(
        view: View,
        accounts: Entity<Accounts>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_sources(view, accounts, transactions::Source::Fixture, window, cx)
    }

    /// The shell showing `view` with `accounts` in its panel, the
    /// transactions from `source`, an empty Inbox and Settings on sample
    /// data.
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn with_sources(
        view: View,
        accounts: Entity<Accounts>,
        source: transactions::Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inbox = cx.new(|_| Inbox::empty());
        let settings = cx.new(SettingsView::fixture);
        Self::with_all(view, accounts, source, inbox, settings, window, cx)
    }

    /// The shell showing `view` with `accounts`, the sample transactions,
    /// `inbox` and Settings on sample data.
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn with_data(
        view: View,
        accounts: Entity<Accounts>,
        inbox: Entity<Inbox>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx.new(SettingsView::fixture);
        let source = transactions::Source::Fixture;
        Self::with_all(view, accounts, source, inbox, settings, window, cx)
    }

    /// The shell showing `view` with `accounts`, the sample transactions, an
    /// empty Inbox and `settings` as Settings.
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn with_settings(
        view: View,
        accounts: Entity<Accounts>,
        settings: Entity<SettingsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inbox = cx.new(|_| Inbox::empty());
        let source = transactions::Source::Fixture;
        Self::with_all(view, accounts, source, inbox, settings, window, cx)
    }

    /// The shell showing `view` with `accounts`, the transactions from
    /// `source`, `inbox` and `settings`; the Overview and the Import dialog
    /// on sample data until the shell is given the database's (tests,
    /// snapshots).
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn with_all(
        view: View,
        accounts: Entity<Accounts>,
        source: transactions::Source,
        inbox: Entity<Inbox>,
        settings: Entity<SettingsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let parts = Parts {
            accounts,
            source,
            inbox,
            settings,
            imports: Imports::sample(),
            overview: OverviewView::fixture(),
        };
        Self::with_parts(view, parts, window, cx)
    }

    fn with_parts(view: View, parts: Parts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Parts {
            accounts,
            source,
            inbox,
            settings,
            imports,
            overview,
        } = parts;
        let focus = cx.focus_handle();
        // Focused from the start, so the shortcuts work before any click.
        focus.focus(window, cx);
        let transactions = cx.new(|cx| {
            let mut transactions = TransactionsView::new(source, window, cx);
            transactions.show_accounts(accounts.clone(), window, cx);
            transactions.reload_through_shell();
            transactions
        });
        let panel_categories = transactions.read(cx).panel_categories();
        accounts.update(cx, |accounts, cx| {
            accounts.reload_through_shell();
            accounts.start_loading(cx);
        });
        inbox.update(cx, |inbox, _| inbox.reload_through_shell());
        // The app's own writes reload the views through the shell ([`live`]).
        let subscriptions = vec![
            cx.subscribe(&transactions, |this, _, wrote: &Wrote, cx| {
                this.refresh(wrote.0.clone(), cx)
            }),
            cx.subscribe(&accounts, |this, _, wrote: &Wrote, cx| {
                this.refresh(wrote.0.clone(), cx)
            }),
            cx.subscribe(&inbox, |this, _, wrote: &Wrote, cx| {
                this.refresh(wrote.0.clone(), cx)
            }),
            cx.subscribe(&settings, |this, _, wrote: &Wrote, cx| {
                this.refresh(wrote.0.clone(), cx)
            }),
            // What another process changed, shown where it lands (LU.5).
            cx.subscribe(&transactions, |this, _, event: &RegisterChanged, cx| {
                this.register_changed(event, cx)
            }),
            cx.subscribe(&inbox, |this, _, event: &Arrived, cx| {
                this.suggestions_arrived(event, cx)
            }),
            cx.subscribe_in(
                &accounts,
                window,
                |this, _, event: &AccountsEvent, window, cx| {
                    this.on_accounts_event(*event, window, cx)
                },
            ),
            cx.observe(&accounts, |_, _, cx| cx.notify()),
            cx.observe(&inbox, |_, _, cx| cx.notify()),
            // The status bar counts the enabled AI clients.
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &settings,
                window,
                |this, _, event: &SettingsEvent, window, cx| {
                    this.on_settings_event(event.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &transactions,
                window,
                |this, _, event: &TransactionsEvent, window, cx| {
                    this.on_transactions_event(event.clone(), window, cx)
                },
            ),
            // The status bar's counts and the panel's categories follow
            // the register and the table's filter.
            cx.observe(&transactions, |this, transactions, cx| {
                let counts = transactions.read(cx).counts();
                let categories = transactions.read(cx).panel_categories();
                if counts != this.counts || categories != this.panel_categories {
                    this.counts = counts;
                    this.panel_categories = categories;
                    cx.notify();
                }
            }),
        ];
        let imports = cx.new(|_| imports);
        let mut subscriptions = subscriptions;
        subscriptions.push(Self::watch_imports(&imports, cx));
        subscriptions.push(Self::watch_import_writes(&imports, cx));
        let inbox_view = cx.new(|cx| InboxView::new(inbox.clone(), cx));
        if view == View::Inbox {
            inbox_view.read(cx).focus_handle().clone().focus(window, cx);
        }
        let checks = cx.new(|_| Checks::empty());
        let checks_view = cx.new(|cx| ChecksView::new(checks.clone(), cx));
        let rules = cx.new(|_| Rules::empty());
        let rules_view = cx.new(|cx| RulesView::new(rules.clone(), window, cx));
        let overview = cx.new(|_| overview);
        let mut shell = Self {
            view,
            transactions,
            overview: overview.clone(),
            overview_subscriptions: Vec::new(),
            accounts,
            inbox,
            inbox_view,
            checks,
            checks_view,
            checks_subscriptions: Vec::new(),
            rules,
            rules_view,
            rules_subscriptions: Vec::new(),
            settings,
            dialog: None,
            counts: Counts::default(),
            panel_categories,
            imports,
            import_dialog: None,
            panel_focus: cx.focus_handle(),
            sidebar: Sidebar::new(cx),
            focus,
            persistence: None,
            now: clock::now().unwrap_or_default(),
            clock: None,
            live: None,
            arrived: Shown::default(),
            _subscriptions: subscriptions,
        };
        shell.install_overview(overview, window, cx);
        shell
    }

    /// Imports go into the database `store` opens from now on (without
    /// one, the Import dialog shows the sample export and can't import).
    pub fn import_into(&mut self, store: ImportStore, cx: &mut Context<Self>) {
        self.imports = cx.new(|_| Imports::from_store(store));
        let subscription = Self::watch_imports(&self.imports, cx);
        self._subscriptions.push(subscription);
        let subscription = Self::watch_import_writes(&self.imports, cx);
        self._subscriptions.push(subscription);
    }

    /// After an import or its undo, the views of the ledger read the
    /// database again: the panel, Transactions, and the checks (possible
    /// duplicates added or cleared, the balance checks changed).
    fn watch_imports(imports: &Entity<Imports>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(imports, |this, _, _: &ImportsChanged, cx| {
            this.own_write_done(BTreeSet::from([Topic::Ledger]), cx);
            // "Imported just now", not the time last read.
            if let Ok(now) = clock::now() {
                this.now = now;
            }
            cx.notify();
        })
    }

    /// The checks wait while the app's own import or undo writes
    /// ([`ImportWrite`]).
    fn watch_import_writes(imports: &Entity<Imports>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(imports, |this, _, write: &ImportWrite, cx| match write {
            ImportWrite::Started => this.own_write_started(cx),
            ImportWrite::Failed => this.own_write_failed(cx),
        })
    }

    /// Reads the time every half minute from now on, so the status bar's
    /// "Imported 2 min ago" keeps up (tests and snapshots keep the time
    /// the shell opened at).
    pub fn keep_time(&mut self, cx: &mut Context<Self>) {
        self.clock = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CLOCK_TICK).await;
                let Ok(now) = clock::now() else { continue };
                if this.update(cx, |this, cx| this.set_now(now, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Sets the time, redrawing only when the status bar could change: on
    /// a new minute. Each new minute also tells the accounts today's date,
    /// so on a new local day they read again and an account whose closing
    /// day has come leaves the panel (SLI-77).
    fn set_now(&mut self, now: DateTime<Utc>, cx: &mut Context<Self>) {
        let minute = |time: DateTime<Utc>| time.timestamp().div_euclid(60);
        let changed = minute(now) != minute(self.now);
        self.now = now;
        if changed {
            let today = crate::today();
            self.accounts
                .update(cx, |accounts, cx| accounts.follow_day(today, cx));
            cx.notify();
        }
    }

    /// What the status bar says now.
    fn status(&self, cx: &App) -> Status {
        let settings = self.settings.read(cx);
        let checks = self.checks.read(cx);
        Status::read(&status::Inputs {
            ai_on: settings.ai_on(),
            enabled_clients: settings.ai().enabled(),
            failing: checks.failing(),
            has_checks: checks.has_checks(),
            accounts: self.accounts.read(cx).data(),
            counts: self.transactions.read(cx).counts(),
            now: self.now,
            arrival: self.arrived.arrivals().line(),
        })
    }

    /// Where imports go, and the notification after one.
    pub fn imports(&self) -> &Entity<Imports> {
        &self.imports
    }

    /// Opens the Import dialog, reading `path` at once when given (a file
    /// dropped on the window). A file dropped while it's open goes to it.
    pub fn open_import(
        &mut self,
        path: Option<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = self.import_dialog.as_ref().and_then(WeakEntity::upgrade) {
            if let Some(path) = path {
                open.update(cx, |dialog, cx| dialog.open_dropped(&[path], cx));
            }
            return;
        }
        if self.dialog.is_some() {
            return;
        }
        let imports = self.imports.clone();
        let selected = self.accounts.read(cx).selected();
        let accounts = self.accounts.clone();
        let dialog = cx.new(|cx| {
            ImportDialog::new(imports, selected, path, window, cx).with_accounts(accounts)
        });
        self.import_dialog = Some(dialog.downgrade());
        self.open_dialog(dialog, window, cx);
    }

    /// Opens the Import dialog on the first of `paths`, dropped together on
    /// the window; the dialog says so when it left others.
    pub fn open_import_dropped(
        &mut self,
        paths: &[std::path::PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(open) = self.import_dialog.as_ref().and_then(WeakEntity::upgrade) {
            open.update(cx, |dialog, cx| dialog.open_dropped(paths, cx));
            return;
        }
        let Some(first) = paths.first().cloned() else {
            return;
        };
        self.open_import(Some(first), window, cx);
        // A new dialog reads the first once its setup has loaded.
        if paths.len() > 1
            && let Some(open) = self.import_dialog.as_ref().and_then(WeakEntity::upgrade)
        {
            open.update(cx, |dialog, cx| dialog.note_dropped(paths.len(), cx));
        }
    }

    /// Shows the sample Import dialog (snapshots): the sample export on
    /// its Map step.
    #[cfg(any(test, feature = "dev-samples"))]
    pub fn open_sample_import(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ImportDialog> {
        let imports = self.imports.clone();
        let dialog = cx.new(|cx| ImportDialog::sample(imports, window, cx));
        self.import_dialog = Some(dialog.downgrade());
        self.open_dialog(dialog.clone(), window, cx);
        dialog
    }

    /// Closes the dialog on top, as its own Cancel would: one stacked over
    /// another goes back to it, one that took Settings' place gives
    /// Settings back, and any other leaves the window. A restore that is
    /// running isn't closed, as its Cancel refuses too: dropping it would
    /// drop its task, and the reload and watching that wait on its end.
    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.dialog.as_ref().map(Dialogs::top) else {
            return;
        };
        let on_closed = top.on_closed;
        let restoring = top
            .view
            .clone()
            .downcast::<RestoreDialog>()
            .is_ok_and(|restore| restore.read(cx).stage() == &Stage::Restoring);
        if !restoring {
            on_closed(self, window, cx);
        }
    }

    /// Takes every dialog off the window and puts focus back on the shell,
    /// or, when Settings closes, on what opened it.
    fn clear_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opener = if self.settings_open() {
            self.dialog
                .as_mut()
                .and_then(|dialogs| dialogs.settings_opener.take())
        } else {
            None
        };
        self.dialog = None;
        self.import_dialog = None;
        let settings_row = self.sidebar.handle(Item::Settings).clone();
        let focus = match opener {
            None => self.focus.clone(),
            Some(SettingsOpener::SettingsRow) => settings_row,
            Some(SettingsOpener::StatusRow) if self.ai_access_off(cx) => {
                self.sidebar.handle(Item::AiAccessOff).clone()
            }
            Some(SettingsOpener::StatusRow) => settings_row,
            // GPUI can't say whether a handle is still drawn, and focusing one
            // that isn't succeeds anyway; the AI-off row is the only sidebar
            // item that comes and goes, so check it by hand.
            Some(SettingsOpener::Previous(Some(handle)))
                if handle != self.focus
                    && (self.ai_access_off(cx)
                        || &handle != self.sidebar.handle(Item::AiAccessOff)) =>
            {
                handle
            }
            Some(SettingsOpener::Previous(_)) => settings_row,
        };
        focus.focus(window, cx);
        cx.notify();
    }

    /// A dialog that took Settings' place has closed: Settings comes back,
    /// with the same opener and focus on its tab row.
    fn give_settings_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opener = self
            .dialog
            .take()
            .and_then(|dialogs| dialogs.settings_opener)
            .unwrap_or(SettingsOpener::Previous(None));
        self.open_settings_as(None, opener, window, cx);
        if self.settings_open() {
            self.settings
                .update(cx, |settings, cx| settings.focus_tabs(window, cx));
        }
    }

    /// The stacked dialog has closed: focus goes back to the one under it.
    fn unstack_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialogs) = self.dialog.as_mut() {
            dialogs.stacked = None;
        }
        if self.settings_open() {
            self.settings
                .update(cx, |settings, cx| settings.opened(window, cx));
        }
        cx.notify();
    }

    /// The accounts the panel shows.
    pub fn accounts(&self) -> &Entity<Accounts> {
        &self.accounts
    }

    /// The suggestions the Inbox shows.
    pub fn inbox(&self) -> &Entity<Inbox> {
        &self.inbox
    }

    /// Uses `checks` for the review queues (the shell starts with empty
    /// ones that read nothing).
    pub fn install_checks(
        &mut self,
        checks: Entity<Checks>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        checks.update(cx, |checks, _| checks.reload_through_shell());
        self.checks_subscriptions = vec![
            cx.subscribe_in(
                &checks,
                window,
                |this, _, event: &ChecksEvent, window, cx| {
                    this.on_checks_event(event.clone(), window, cx)
                },
            ),
            cx.subscribe(&checks, |this, _, wrote: &Wrote, cx| {
                this.refresh(wrote.0.clone(), cx)
            }),
            cx.observe(&checks, |_, _, cx| cx.notify()),
        ];
        self.checks_view = cx.new(|cx| ChecksView::new(checks.clone(), cx));
        self.checks = checks;
        cx.notify();
    }

    /// Shows `overview` as the Overview: filtered by the accounts panel's
    /// selection, counting the Inbox's pending suggestions, its Review
    /// opening the Inbox (the shell starts with the sample data).
    pub fn install_overview(
        &mut self,
        overview: Entity<OverviewView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (accounts, inbox) = (self.accounts.clone(), self.inbox.clone());
        overview.update(cx, |overview, cx| {
            overview.show_accounts(accounts, cx);
            overview.show_inbox(inbox, cx);
        });
        self.overview_subscriptions = vec![
            cx.subscribe_in(
                &overview,
                window,
                |this, _, event: &OverviewEvent, window, cx| match event {
                    OverviewEvent::ReviewRequested => this.show(View::Inbox, window, cx),
                },
            ),
            cx.observe(&overview, |_, _, cx| cx.notify()),
        ];
        self.overview = overview;
        cx.notify();
    }

    /// The Overview's state.
    pub fn overview(&self) -> &Entity<OverviewView> {
        &self.overview
    }

    /// Uses `rules` for the Rules view (the shell starts with an empty one
    /// that reads nothing).
    pub fn install_rules(
        &mut self,
        rules: Entity<Rules>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        rules.update(cx, |rules, _| rules.reload_through_shell());
        self.rules_subscriptions = vec![
            cx.subscribe_in(&rules, window, |this, _, event: &RulesEvent, window, cx| {
                this.on_rules_event(*event, window, cx)
            }),
            cx.subscribe(&rules, |this, _, wrote: &Wrote, cx| {
                this.refresh(wrote.0.clone(), cx)
            }),
            cx.observe(&rules, |_, _, cx| cx.notify()),
        ];
        self.rules_view = cx.new(|cx| RulesView::new(rules.clone(), window, cx));
        self.rules = rules;
        cx.notify();
    }

    /// The Rules view's state.
    pub fn rules(&self) -> &Entity<Rules> {
        &self.rules
    }

    /// The Rules view.
    pub fn rules_view(&self) -> &Entity<RulesView> {
        &self.rules_view
    }

    fn on_rules_event(&mut self, event: RulesEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rules = self.rules.clone();
        match event {
            RulesEvent::DeleteRuleRequested(rule) => {
                let dialog = cx.new(|cx| DeleteRuleDialog::new(rules, rule, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            RulesEvent::DeleteNameRequested(name) => {
                let dialog = cx.new(|cx| DeleteNameDialog::new(rules, name, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            RulesEvent::UndoRequested(batch) => {
                let dialog = cx.new(|cx| UndoChangeDialog::new(rules, batch, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            RulesEvent::ReviewSuggestion(id) => {
                self.show(View::Inbox, window, cx);
                self.checks.update(cx, |checks, cx| checks.hide(cx));
                self.inbox.update(cx, |inbox, cx| {
                    inbox.show_status(orre_core::inbox::SuggestionStatus::Pending, cx);
                    inbox.select(Some(id), cx);
                });
            }
            // What the other views read changed: the `Wrote` that came with
            // it names the ledger, and the shell's round reloads them.
            RulesEvent::Changed => {}
        }
    }

    /// The review queues.
    pub fn checks(&self) -> &Entity<Checks> {
        &self.checks
    }

    fn on_checks_event(&mut self, event: ChecksEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ChecksEvent::Shown(queue) => {
                if self.view != View::Inbox {
                    self.show(View::Inbox, window, cx);
                }
                let focus = match queue {
                    Some(_) => self.checks_view.read(cx).focus_handle().clone(),
                    None => self.inbox_view.read(cx).focus_handle().clone(),
                };
                focus.focus(window, cx);
                cx.notify();
            }
            ChecksEvent::LockRequested(account) => {
                let checks = self.checks.clone();
                let dialog = cx.new(|cx| LockDialog::new(checks, account, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            ChecksEvent::UnlockRequested(account) => {
                let checks = self.checks.clone();
                let dialog = cx.new(|cx| UnlockDialog::new(checks, account, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            ChecksEvent::LinkPaymentRequested(label, currency) => {
                self.open_link_dialog(
                    crate::transactions::links::LinkFrom::Person(label, currency),
                    window,
                    cx,
                );
            }
            ChecksEvent::AddBalanceRequested(account) => {
                self.on_accounts_event(AccountsEvent::AddBalanceRequested(account), window, cx)
            }
            // A merge, an undo or a lock: the `Wrote` that came with it
            // reloads the accounts panel and Transactions.
            ChecksEvent::Changed => {}
        }
    }

    /// What the Transactions screen asks for: Rules on a rule to create or
    /// open (M3.13), the link dialog, and Owed to you reading again after a
    /// link or share changed (M3.11).
    fn on_transactions_event(
        &mut self,
        event: TransactionsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TransactionsEvent::CreateRule(rule, origin) => {
                self.show(View::Rules, window, cx);
                self.rules
                    .update(cx, |rules, cx| rules.new_rule_from(&rule, origin, cx));
            }
            TransactionsEvent::OpenRule(rule) => {
                self.show(View::Rules, window, cx);
                self.rules
                    .update(cx, |rules, cx| rules.select_rule(Some(rule), cx));
            }
            TransactionsEvent::LinkRequested(from) => {
                self.open_link_dialog(from, window, cx);
            }
            // Links, shares or the ledger changed: the `Wrote` that came
            // with it reloads Owed to you, the accounts and the checks.
            TransactionsEvent::Changed | TransactionsEvent::LedgerChanged => {}
            TransactionsEvent::ExcludeRequested(transaction) => {
                self.open_exclude_dialog(transaction, window, cx);
            }
            TransactionsEvent::UndoImportRequested(batch) => {
                let transactions = self.transactions.clone();
                let dialog = cx.new(|cx| UndoImportDialog::new(transactions, batch, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            TransactionsEvent::ImportUndone(batch) => {
                self.imports
                    .update(cx, |imports, cx| imports.batch_undone(batch, cx));
            }
            TransactionsEvent::DeleteRequested(transaction) => {
                let transactions = self.transactions.clone();
                let dialog = cx
                    .new(|cx| DeleteTransactionDialog::new(transactions, transaction, window, cx));
                self.open_dialog(dialog, window, cx);
            }
        }
    }

    /// Opens the Exclude dialog on `transaction` ("Exclude…", or "Edit
    /// reason…" on an excluded row).
    pub fn open_exclude_dialog(
        &mut self,
        transaction: orre_core::id::TransactionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ExcludeDialog> {
        let transactions = self.transactions.clone();
        let dialog = cx.new(|cx| ExcludeDialog::new(transactions, transaction, window, cx));
        self.open_dialog(dialog.clone(), window, cx);
        dialog
    }

    /// ⌘N: opens the New-transaction dialog with the selected account
    /// preset, on the Ledger; from the accounts panel or Accounts, it goes
    /// to the Ledger first, as the panel's "New transaction…" does. Another
    /// dialog keeps the window.
    pub fn open_new_transaction(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<NewTransactionDialog>> {
        if self.view != View::Ledger && self.dialog.is_none() && self.panel_focus.is_focused(window)
        {
            self.show(View::Ledger, window, cx);
        }
        if self.view != View::Ledger || self.dialog.is_some() {
            return None;
        }
        let transactions = self.transactions.clone();
        let account = transactions.read(cx).selected_account();
        let dialog = cx.new(|cx| NewTransactionDialog::new(transactions, account, window, cx));
        self.open_dialog(dialog.clone(), window, cx);
        Some(dialog)
    }

    /// Shows `dialog` over the window (snapshots: a dialog built over
    /// sample data).
    pub fn show_dialog<D>(&mut self, dialog: Entity<D>, window: &mut Window, cx: &mut Context<Self>)
    where
        D: Render + gpui_kit::EventEmitter<DialogClosed>,
    {
        self.open_dialog(dialog, window, cx);
    }

    /// Opens the link dialog from `from` (a transaction's "Link…", a
    /// person's "Link a payment…").
    pub fn open_link_dialog(
        &mut self,
        from: crate::transactions::links::LinkFrom,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<LinkDialog> {
        let transactions = self.transactions.clone();
        let dialog = cx.new(|cx| LinkDialog::new(transactions, from, window, cx));
        self.open_dialog(dialog.clone(), window, cx);
        dialog
    }

    /// Opens Balance checks on `account`'s failing check: the flagged dot
    /// in the Accounts panel, and the status bar's failing checks.
    pub fn show_balance_checks(
        &mut self,
        account: Option<orre_core::id::AccountId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show(View::Inbox, window, cx);
        self.checks.update(cx, |checks, cx| match account {
            Some(account) => checks.show_account(account, cx),
            None => checks.show(Queue::Balances, cx),
        });
    }

    /// Settings: AI access, backups and export.
    pub fn settings(&self) -> &Entity<SettingsView> {
        &self.settings
    }

    /// The dialog on top, if any: the stacked one over the base.
    pub fn dialog(&self) -> Option<&AnyView> {
        self.dialog.as_ref().map(|dialogs| &dialogs.top().view)
    }

    /// Whether Settings is open: the base dialog.
    pub fn settings_open(&self) -> bool {
        self.dialog
            .as_ref()
            .is_some_and(|dialogs| dialogs.base.view.entity_id() == self.settings.entity_id())
    }

    fn on_accounts_event(
        &mut self,
        event: AccountsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // Selecting an account shows it in the inspector, which a
            // selected transaction would cover.
            AccountsEvent::Selected(Some(_)) => self
                .transactions
                .update(cx, |transactions, cx| transactions.clear_selection(cx)),
            AccountsEvent::Selected(None) => self.transactions.update(cx, |_, cx| cx.notify()),
            AccountsEvent::NewAccountRequested => {
                let accounts = self.accounts.clone();
                let dialog = cx.new(|cx| NewAccountDialog::new(accounts, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            AccountsEvent::NewValuedAccountRequested => {
                let accounts = self.accounts.clone();
                let dialog = cx.new(|cx| {
                    NewAccountDialog::with_kind(
                        accounts,
                        orre_core::account::AccountKind::Asset,
                        window,
                        cx,
                    )
                });
                self.open_dialog(dialog, window, cx);
            }
            AccountsEvent::AddBalanceRequested(account) => {
                let accounts = self.accounts.clone();
                let dialog = cx.new(|cx| AddBalanceDialog::new(accounts, account, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            AccountsEvent::EditBalanceRequested(account, balance) => {
                let accounts = self.accounts.clone();
                let dialog =
                    cx.new(|cx| AddBalanceDialog::edit(accounts, account, balance, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            // The accounts panel's context menus (M3.P10).
            AccountsEvent::ShowTransactionsRequested(account)
            | AccountsEvent::InspectRequested(account) => self.show_account(account, window, cx),
            AccountsEvent::NewTransactionRequested(account) => {
                self.show_account(account, window, cx);
                if self.dialog.is_none() {
                    let transactions = self.transactions.clone();
                    let dialog = cx.new(|cx| {
                        NewTransactionDialog::new(transactions, Some(account), window, cx)
                    });
                    self.open_dialog(dialog, window, cx);
                }
            }
            // `open_import` reads the selected account.
            AccountsEvent::ImportRequested(account) => {
                self.accounts
                    .update(cx, |accounts, cx| accounts.select(Some(account), cx));
                self.open_import(None, window, cx);
            }
            AccountsEvent::CategoryShowRequested(pick) => {
                self.show(View::Ledger, window, cx);
                self.transactions.update(cx, |transactions, cx| {
                    transactions.pick_category(pick, false, cx)
                });
            }
            AccountsEvent::CategoryRulesRequested(category) => {
                self.show(View::Rules, window, cx);
                self.rules.update(cx, |rules, cx| {
                    rules.select_category(
                        Some(crate::rules::CategorySelection::Stored(category)),
                        cx,
                    )
                });
            }
            AccountsEvent::CloseRequested(account) => {
                let accounts = self.accounts.clone();
                let dialog = cx.new(|cx| CloseAccountDialog::new(accounts, account, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            AccountsEvent::DeleteRequested(account) => {
                let accounts = self.accounts.clone();
                let dialog = cx.new(|cx| DeleteAccountDialog::new(accounts, account, window, cx));
                self.open_dialog(dialog, window, cx);
            }
            AccountsEvent::ChecksRequested(account) => {
                self.show_balance_checks(Some(account), window, cx)
            }
            // From another view a row shows its transactions; on
            // Transactions, the picked row again clears the filter.
            AccountsEvent::CategoryPicked(pick) => {
                let toggle = self.view == View::Ledger;
                self.show(View::Ledger, window, cx);
                self.transactions.update(cx, |transactions, cx| {
                    transactions.pick_category(pick, toggle, cx)
                });
            }
            AccountsEvent::NewCategoryRequested => {
                self.show(View::Rules, window, cx);
                self.rules.update(cx, |rules, cx| rules.new_category(cx));
            }
            // The balance written came with a `Wrote`, which reloads the
            // checks.
            AccountsEvent::BalancesChanged => {}
        }
    }

    /// Selects `account` and shows Transactions, where its inspector is
    /// (no transaction stays selected over it).
    fn show_account(
        &mut self,
        account: orre_core::id::AccountId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.accounts
            .update(cx, |accounts, cx| accounts.select(Some(account), cx));
        self.show(View::Ledger, window, cx);
        self.transactions
            .update(cx, |transactions, cx| transactions.clear_selection(cx));
    }

    fn on_settings_event(
        &mut self,
        event: SettingsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.settings.clone();
        match event {
            // A dialog opened from Settings takes its place in the scrim and
            // gives it back when it closes; the Delete confirm, Add a client
            // and its setup stack over it (`DESIGN.md` → "Dialog").
            SettingsEvent::EnableRequested(name) => {
                let dialog = cx.new(|cx| EnableDialog::new(settings, name, window, cx));
                self.replace_settings(dialog, window, cx);
            }
            SettingsEvent::AddClientRequested { pi } => {
                let dialog = cx.new(|cx| EnableDialog::add(settings, pi, window, cx));
                self.stack_dialog(dialog, window, cx);
            }
            SettingsEvent::SetupRequested(name) => {
                let dialog = cx
                    .new(|cx| crate::settings::setup::SetupDialog::new(settings, name, window, cx));
                self.stack_dialog(dialog, window, cx);
            }
            SettingsEvent::RemoveRequested(name) => {
                let dialog = cx.new(|cx| RemoveDialog::new(settings, name, window, cx));
                self.replace_settings(dialog, window, cx);
            }
            SettingsEvent::RestoreRequested(target) => {
                let dialog = cx.new(|cx| RestoreDialog::new(settings, target, window, cx));
                self.replace_settings(dialog, window, cx);
            }
            SettingsEvent::DeleteRequested(target) => {
                let dialog = cx.new(|cx| DeleteBackupDialog::new(settings, target, window, cx));
                self.stack_dialog(dialog, window, cx);
            }
            SettingsEvent::ExportRequested => {
                let dialog = cx.new(|cx| ExportDialog::new(settings, window, cx));
                self.replace_settings(dialog, window, cx);
            }
            // No checks while the app's own restore runs ([`live`]).
            SettingsEvent::RestoreStarted => self.pause_watching(),
            // The database was replaced: every view reads it again.
            SettingsEvent::Restored => self.restored(cx),
            SettingsEvent::RestoreFailed => self.restore_failed(cx),
            SettingsEvent::AiAccessChanged => cx.notify(),
        }
    }

    /// Opens Settings on AI clients, with focus on the footer's kill
    /// switch: the status bar's AI item and the sidebar's "AI access is off" row.
    pub fn show_ai_clients(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opener = SettingsOpener::Previous(window.focused(cx));
        self.show_ai_clients_as(opener, window, cx);
    }

    /// [`Self::show_ai_clients`], opened by `opener`.
    fn show_ai_clients_as(
        &mut self,
        opener: SettingsOpener,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings_as(Some(Section::Clients), opener, window, cx);
        if self.settings_open() {
            self.settings
                .update(cx, |settings, cx| settings.focus_kill_switch(window, cx));
        }
    }

    /// Opens the Settings dialog over the open view, on `section` or the
    /// one it was last on. With Settings open it only moves to `section`;
    /// another dialog keeps the window.
    pub fn open_settings(
        &mut self,
        section: Option<Section>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opener = SettingsOpener::Previous(window.focused(cx));
        self.open_settings_as(section, opener, window, cx);
    }

    /// [`Self::open_settings`], opened by `opener`, where focus goes back
    /// when Settings closes.
    fn open_settings_as(
        &mut self,
        section: Option<Section>,
        opener: SettingsOpener,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.settings_open();
        if self.dialog.is_some() && !open {
            return;
        }
        if !open {
            // What clients did and which backups exist change while it's
            // closed.
            self.settings.update(cx, |settings, cx| settings.reload(cx));
            let settings = self.settings.clone();
            self.open_dialog(settings, window, cx);
            if let Some(dialogs) = self.dialog.as_mut() {
                dialogs.settings_opener = Some(opener);
            }
        }
        // The section first, so focus lands on the one asked for.
        self.settings.update(cx, |settings, cx| {
            if let Some(section) = section {
                settings.show(section, cx);
            }
            if !open {
                settings.opened(window, cx);
            }
        });
    }

    /// `dialog`, open, doing `on_closed` when it closes.
    fn watch_dialog<D>(
        dialog: Entity<D>,
        on_closed: OnClosed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> OpenDialog
    where
        D: Render + gpui_kit::EventEmitter<DialogClosed>,
    {
        let closed = cx.subscribe_in(
            &dialog,
            window,
            move |this, _, _: &DialogClosed, window, cx| on_closed(this, window, cx),
        );
        OpenDialog {
            view: dialog.into(),
            on_closed,
            _closed: closed,
        }
    }

    /// Shows `dialog` over the window until it closes, then puts focus back
    /// on the shell. It replaces any dialog open. What a dialog wrote
    /// reloads the views through the view it wrote with ([`live`]), not here.
    fn open_dialog<D>(&mut self, dialog: Entity<D>, window: &mut Window, cx: &mut Context<Self>)
    where
        D: Render + gpui_kit::EventEmitter<DialogClosed>,
    {
        self.open_base(dialog, Self::clear_dialogs, window, cx);
    }

    /// Puts `dialog` in Settings' place in the scrim; when it closes,
    /// Settings comes back as it was, with focus. Without Settings open it's
    /// an ordinary dialog.
    fn replace_settings<D>(
        &mut self,
        dialog: Entity<D>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        D: Render + gpui_kit::EventEmitter<DialogClosed>,
    {
        let (on_closed, opener): (OnClosed, _) = if self.settings_open() {
            let opener = self
                .dialog
                .as_mut()
                .and_then(|dialogs| dialogs.settings_opener.take());
            (Self::give_settings_back, opener)
        } else {
            (Self::clear_dialogs, None)
        };
        self.open_base(dialog, on_closed, window, cx);
        // Settings comes back with the same opener.
        if let Some(dialogs) = self.dialog.as_mut() {
            dialogs.settings_opener = opener;
        }
    }

    /// `dialog` as the only dialog over the window.
    fn open_base<D>(
        &mut self,
        dialog: Entity<D>,
        on_closed: OnClosed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        D: Render + gpui_kit::EventEmitter<DialogClosed>,
    {
        let base = Self::watch_dialog(dialog, on_closed, window, cx);
        self.dialog = Some(Dialogs {
            base,
            stacked: None,
            settings_opener: None,
        });
        cx.notify();
    }

    /// Stacks `dialog` over the open one, on a second scrim; when it
    /// closes, focus goes back to the one under it. With no dialog open
    /// there's nothing to stack over, and it isn't shown.
    fn stack_dialog<D>(&mut self, dialog: Entity<D>, window: &mut Window, cx: &mut Context<Self>)
    where
        D: Render + gpui_kit::EventEmitter<DialogClosed>,
    {
        if self.dialog.is_none() {
            return;
        }
        let stacked = Self::watch_dialog(dialog, Self::unstack_dialog, window, cx);
        if let Some(dialogs) = self.dialog.as_mut() {
            dialogs.stacked = Some(stacked);
        }
        cx.notify();
    }

    /// The open view.
    pub fn view(&self) -> View {
        self.view
    }

    /// The Transactions screen, which stays alive while other views are
    /// open, so its selection and scroll position survive a switch.
    pub fn transactions(&self) -> &Entity<TransactionsView> {
        &self.transactions
    }

    /// Opens `view`, and takes focus back to the shell: whatever had it (the
    /// Transactions table) may have left the window, and a focus outside the
    /// window would leave the shortcuts nowhere to go.
    pub fn show(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        if view == View::Inbox {
            // What approving would change is computed when shown (decision
            // record "Inbox impact preview", point 6), and A, R and ↑↓ work
            // at once.
            self.inbox.update(cx, |inbox, cx| inbox.reload(cx));
            // The CHECKS counts, and the open queue, are read again too.
            self.checks.update(cx, |checks, cx| checks.reload(cx));
            let focus = if self.checks.read(cx).queue().is_some() {
                self.checks_view.read(cx).focus_handle().clone()
            } else {
                self.inbox_view.read(cx).focus_handle().clone()
            };
            focus.focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        if view == View::Home {
            // The day may have moved on since the last read (a new month).
            self.overview.update(cx, |overview, cx| overview.reload(cx));
        }
        if view == View::Rules {
            // What each rule decides and the history change while it's
            // closed.
            self.rules.update(cx, |rules, cx| rules.reload(cx));
            self.rules_view
                .read(cx)
                .focus_handle()
                .clone()
                .focus(window, cx);
        }
        self.view = view;
        self.see_on_show(cx);
        self.remember(window, cx);
        cx.notify();
    }

    /// Saves the window state to `store` from now on: shortly after the
    /// window moves, resizes or changes view, and when it closes or the app
    /// quits.
    pub fn keep_window_state(
        &mut self,
        store: WindowStore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscriptions = vec![
            cx.observe_window_bounds(window, |this, window, cx| this.remember(window, cx)),
            cx.on_release(|this, _| this.save_now()),
            cx.on_app_quit(|this, _| {
                this.save_now();
                async {}
            }),
        ];
        self.persistence = Some(Persistence {
            store,
            latest: window_state::snapshot(window.window_bounds(), self.view),
            saved: None,
            pending: None,
            _subscriptions: subscriptions,
        });
    }

    /// Notes the window's current state and saves it after [`SAVE_DELAY`],
    /// unless it changes again first.
    fn remember(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(persistence) = self.persistence.as_mut() else {
            return;
        };
        let state = window_state::snapshot(window.window_bounds(), self.view);
        if state == persistence.latest {
            return;
        }
        persistence.latest = state;
        let store = persistence.store.clone();
        // Replacing the task cancels the save it was waiting to make.
        persistence.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let Ok(Some(state)) = this.update(cx, |this, _| this.take_unsaved()) else {
                return;
            };
            cx.background_executor()
                .spawn(async move { store.save(&state) })
                .await;
        }));
    }

    /// The latest state if it hasn't been saved, marked as saved.
    fn take_unsaved(&mut self) -> Option<WindowState> {
        let persistence = self.persistence.as_mut()?;
        if persistence.saved.as_ref() == Some(&persistence.latest) {
            return None;
        }
        persistence.saved = Some(persistence.latest.clone());
        persistence.saved.clone()
    }

    /// Saves the latest state now, on this thread: the window is closing or
    /// the app is quitting, and a background save might not finish.
    fn save_now(&mut self) {
        if let Some(persistence) = self.persistence.as_mut() {
            persistence.pending = None;
        }
        if let Some(state) = self.take_unsaved()
            && let Some(persistence) = &self.persistence
        {
            persistence.store.save(&state);
        }
    }
}

/// The status bar (`status`): from the database, items with nothing to
/// say left out; the sample data keeps Paper's. The AI item ("N agents
/// connected" or "AI access off") opens Settings → AI clients, and failing
/// balance checks open Balance checks.
fn status_bar(status: &Status, generation: u64, cx: &mut Context<ShellView>) -> StatusBar {
    let mut bar = StatusBar::new();
    let ai = match status.ai {
        Ai::Off => Some(StatusItem::text("AI access off").muted_icon(Glyph::Refused)),
        Ai::Connected(count) => Some(StatusItem::text(status::agents_text(count)).agent_dot()),
        Ai::None => None,
    };
    if let Some(ai) = ai {
        let shell = cx.entity().downgrade();
        bar = bar.start(ai.on_click(
            "status-ai-access",
            move |window: &mut Window, cx: &mut gpui_kit::App| {
                let _ = shell.update(cx, |shell, cx| shell.show_ai_clients(window, cx));
            },
        ));
    }
    // A failing balance check replaces "Reconciled" (`DESIGN.md` → "Review
    // queues"), and opens Balance checks.
    match status.checks {
        ChecksStatus::Failing(failing) => {
            let shell = cx.entity().downgrade();
            bar = bar.start(
                StatusItem::text(status::failing_text(failing))
                    .danger_dot()
                    .on_click("status-balance-checks", move |window, cx| {
                        let _ = shell
                            .update(cx, |shell, cx| shell.show_balance_checks(None, window, cx));
                    }),
            );
        }
        ChecksStatus::Reconciled => {
            bar = bar.start(StatusItem::text("Reconciled").icon(Glyph::Check));
        }
        ChecksStatus::None => {}
    }
    if let Some(import) = &status.import {
        bar = bar.start(StatusItem::text(SharedString::from(import.clone())));
    }
    bar = bar.start(StatusItem::mono(SharedString::from(
        status.transactions.clone(),
    )));
    if let Some(line) = &status.arrival {
        bar = bar.end(arrival_item(line, generation, cx));
    }
    if let Some(currency) = &status.currency {
        bar = bar.end(StatusItem::mono(SharedString::from(currency.clone())));
    }
    bar
}

/// The arrival line (LU.5, `DESIGN.md` → "Live updates: showing what
/// arrived"): its lead, the copy with a client's name in `moldavite-text`,
/// and a click that opens its view, except for removed rows.
fn arrival_item(line: &ArrivalLine, generation: u64, cx: &mut Context<ShellView>) -> StatusItem {
    let mut item = line
        .spans
        .iter()
        .fold(StatusItem::text(""), |item, span| {
            item.span(SharedString::from(span.text.clone()), span.emphasis)
        })
        .secondary();
    item = match line.lead {
        arrivals::Lead::Sparkle => item.sparkle(),
        arrivals::Lead::Dot => item.new_dot(),
        arrivals::Lead::None => item,
    };
    // Generation 0 is the sample's line, which was always there.
    item = match line.phase {
        Phase::Shown if generation == 0 => item,
        Phase::Shown => item.fade(format!("status-arrival-in-{generation}"), false),
        Phase::Fading { .. } => item.fade(format!("status-arrival-out-{generation}"), true),
    };
    if line.opens.is_some() {
        let shell = cx.entity().downgrade();
        item = item.on_click("status-arrival", move |window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.arrival_clicked(window, cx));
        });
    }
    item
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // GPUI has no hook for a window opening: the toggles' record of
        // which keys are down starts watching this one's activation here.
        crate::ui::toggle::watch_window_activation(window, cx);
        let view = self.view;
        let notice = import::notice_layer(&self.imports, cx);
        // After closing an account: its undo bar (M3.17), wherever the
        // accounts are drawn.
        let closed = (view.has_accounts_panel() || view == View::Accounts)
            .then(|| accounts::notice_layer(&self.accounts, cx))
            .flatten();
        let body = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .when(view.has_accounts_panel(), |this| {
                this.child(accounts::panel::render(
                    &self.accounts,
                    &self.panel_categories,
                    &self.panel_focus,
                    window,
                    cx,
                ))
            })
            .when(view == View::Inbox, |this| {
                this.child(inbox::panel::render(&self.inbox, &self.checks, cx))
            })
            .when(view == View::Rules, |this| {
                this.child(rules::panel::render(&self.rules, cx))
            })
            .map(|this| match view {
                View::Home => this.child(self.overview.clone()),
                View::Ledger => this.child(self.transactions.clone()),
                // Today's accounts content, as the view's canvas.
                View::Accounts => {
                    this.child(div().flex().flex_1().min_w_0().bg(color::CANVAS).child(
                        accounts::panel::render(
                            &self.accounts,
                            &self.panel_categories,
                            &self.panel_focus,
                            window,
                            cx,
                        ),
                    ))
                }
                View::Inbox if self.checks.read(cx).queue().is_some() => {
                    this.child(self.checks_view.clone())
                }
                View::Inbox => this.child(self.inbox_view.clone()),
                View::Rules => this.child(self.rules_view.clone()),
            })
            .children(notice)
            .children(closed);
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(TitleBar::new())
            .child(body);
        window_border().child(
            div()
                .key_context(SHELL_CONTEXT)
                .track_focus(&self.focus)
                // On every focused element's path, so the toggles' record
                // of which keys are down hears every key-up, and every
                // toggle's guard every key-up and fresh key-down.
                .capture_key_down(crate::ui::toggle::press_key)
                .capture_key_up(crate::ui::toggle::release_key)
                .on_action(
                    cx.listener(|this, _: &ShowHome, window, cx| this.show(View::Home, window, cx)),
                )
                .on_action(cx.listener(|this, _: &ShowLedger, window, cx| {
                    this.show(View::Ledger, window, cx)
                }))
                .on_action(cx.listener(|this, _: &ShowAccounts, window, cx| {
                    this.show(View::Accounts, window, cx)
                }))
                .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                    this.open_settings(None, window, cx)
                }))
                .on_action(cx.listener(|this, _: &ImportStatement, window, cx| {
                    this.open_import(None, window, cx)
                }))
                .on_action(cx.listener(|this, _: &NewTransaction, window, cx| {
                    this.open_new_transaction(window, cx);
                }))
                // A statement dropped anywhere on the window (`6J4-0`).
                .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                    this.open_import_dropped(paths.paths(), window, cx);
                }))
                .size_full()
                .flex()
                .flex_col()
                .bg(color::CHROME)
                .text_role(typography::BODY)
                .text_color(color::TEXT)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .child(self.render_sidebar(cx))
                        .child(main),
                )
                .child(status_bar(
                    &self.status(cx),
                    self.arrived.line_generation(),
                    cx,
                ))
                .when_some(self.dialog.as_ref(), |this, dialogs| {
                    this.child(dialogs.base.view.clone())
                        .children(dialogs.stacked.as_ref().map(|stacked| stacked.view.clone()))
                }),
        )
    }
}

#[cfg(test)]
mod tests;

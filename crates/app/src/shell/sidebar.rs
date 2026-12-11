//! The sidebar (`docs/DESIGN.md` → "Layout" and "Components" → **Nav**):
//! 224 wide on `sidebar`, with a hairline right edge. Top to bottom: the
//! wordmark, the three places ([`Place::ALL`]), Home ending with the Inbox
//! count (plain `ink-2`, hidden at zero; SLI-184), and at the
//! foot "Import a file" and Settings, then under a hairline the "AI access
//! is off" row (SLI-175) while the kill switch is off, and the storage
//! line. On macOS the top keeps a strip clear for the window's traffic
//! lights, which drags the window (SLI-181). Settings and the AI row open
//! the Settings dialog over the open view ([`ShellView::open_settings`]),
//! and focus goes into it.
//!
//! Keys: every item is a Tab stop, in the order drawn; ↑ and ↓ move focus
//! between them and stop at the ends; ↵ opens the focused one, as a click
//! does. The places keep ⌘1–⌘3 and Settings ⌘, ([`super::init`]).
//!
//! The "AI access is off" row reads the switch only through
//! [`SettingsView::ai_on`](crate::settings::SettingsView::ai_on), which the
//! shell already redraws on, and Settings reads again when another process
//! flips it ([`super::live`]). Reading it opens no write path. Clicking it
//! opens Settings on AI clients ([`ShellView::show_ai_clients`]). Opening
//! Settings doesn't change the view under it; its one write is that it
//! reloads the clients, which flushes refused calls into the access log.
//! Nothing touches the switch.

use gpui_kit::base::InteractiveElementExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyBinding, MouseButton,
    ParentElement as _, Pixels, RenderOnce, Rgba, Role, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, WindowControlArea, div,
};

use crate::theme::tokens::size::HAIRLINE;
use crate::theme::tokens::typography::TextRole;
use crate::theme::tokens::v0_2::{color, size, spacing, typography};
use crate::ui::icon::Glyph;
use crate::ui::kbd::shortcut_label;
use crate::ui::nav_item::NavItem;
use crate::ui::status_row::{self, StatusRow};
use crate::ui::text::TextRoleExt as _;
use crate::ui::tracked::Tracked;

use super::{IMPORT_KEYS, SETTINGS_LABEL, SettingsOpener, ShellView, View, place_shortcuts};

gpui_kit::actions!(
    orre_sidebar,
    [
        /// ↑: focus the item above.
        Previous,
        /// ↓: focus the item below.
        Next,
        /// ↵: open the focused item.
        Open,
    ]
);

/// The sidebar's key context, where ↑ ↓ ↵ move and open.
const CONTEXT: &str = "OrreSidebar";

/// The sidebar's element id; it's the window's navigation landmark.
pub const SIDEBAR_ID: &str = "sidebar";
/// The wordmark's element id.
pub const WORDMARK_ID: &str = "sidebar-wordmark";
/// The Inbox count at the end of the Home row (SLI-184).
pub const HOME_COUNT_ID: &str = "nav-home-count";
/// "Import a file"'s element id.
pub const IMPORT_ID: &str = "nav-import";
/// The foot's Settings item's element id.
pub const SETTINGS_ID: &str = "nav-settings";
/// The "AI access is off" row's element id.
pub const AI_OFF_ID: &str = "nav-ai-access-off";
/// The storage line's element id.
pub const STORAGE_ID: &str = "sidebar-storage";

/// The foot's import item.
pub const IMPORT_LABEL: &str = "Import a file";
/// The AI row's words: the switch's own label (`DESIGN.md` → "Nav").
pub const AI_OFF_LABEL: &str = "AI access is off";
/// The AI row's accessible name: what it says, and where it goes.
pub const AI_OFF_NAME: &str = "AI access is off. Open Settings, MCP";
/// The storage line. It may say "Encrypted" only once database encryption
/// ships (roadmap L.6).
pub const STORAGE: &str = "Stored on this computer";

/// 16px block padding.
pub(crate) const BLOCK_PADDING: Pixels = spacing::S4;
/// 12px inline padding.
pub(crate) const INLINE_PADDING: Pixels = spacing::S3;
/// 24px between the wordmark, the places and the foot.
pub(crate) const GROUP_GAP: Pixels = spacing::S6;
/// The strip over the window's traffic lights (macOS only).
pub const TOP_INSET_ID: &str = "sidebar-top-inset";
/// The height kept clear at the sidebar's top on macOS, where the system
/// draws the window's traffic lights (`traffic_light_position` is `None`,
/// so they sit at the default position). The default title band is 28px
/// and AppKit centres the 14px lights in it, 7px above and 7px below, so
/// their bottom edge is at about 21px: 28px is the lights' frame plus 7px
/// of clearance. No spacing token is 28px. Pablo or Argus to confirm on a
/// Mac.
pub(crate) const MACOS_TRAFFIC_LIGHT_INSET: Pixels = gpui_kit::px(28.);

/// The sidebar's top padding: the traffic lights' inset on macOS, the
/// block padding elsewhere.
fn top_padding(mac: bool) -> Pixels {
    if mac {
        MACOS_TRAFFIC_LIGHT_INSET
    } else {
        BLOCK_PADDING
    }
}

/// Whether a press on the strip may still become a window move.
struct DragState {
    pressed: bool,
}

/// The strip over the traffic lights, across the sidebar's top: the
/// window's drag area there, as the title bar is
/// ([`TitleBar`](crate::ui::title_bar::TitleBar)): a press-and-move moves
/// the window and a double click zooms it. It holds nothing focusable.
#[derive(IntoElement)]
struct TopInset;

impl RenderOnce for TopInset {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let drag = window.use_keyed_state("orre-sidebar-top-inset-drag", cx, |_, _| DragState {
            pressed: false,
        });
        div()
            .id(TOP_INSET_ID)
            // Before `test_support`, whose wrapper doesn't have it.
            .on_double_click(|_, window, _| window.zoom_window())
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(MACOS_TRAFFIC_LIGHT_INSET)
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(&drag, |state, _, _, _| state.pressed = true),
            )
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(&drag, |state, _, _, _| state.pressed = false),
            )
            .on_mouse_down_out(window.listener_for(&drag, |state, _, _, _| state.pressed = false))
            .on_mouse_move(window.listener_for(&drag, |state, _, window, _| {
                if state.pressed {
                    state.pressed = false;
                    window.start_window_move();
                }
            }))
    }
}

/// The mark's side (`DESIGN.md` → "Nav", "Wordmark": 18px; no size token
/// has that value).
const MARK: Pixels = gpui_kit::px(18.);
/// The storage line's text and icon: faint meta.
pub(crate) const STORAGE_COLOR: Rgba = color::FAINT;

/// The brand at the top of the sidebar: the mark and the wordmark.
pub(crate) struct Brand {
    /// The mark's colour: `ink` (SLI-185), as the wordmark beside it;
    /// before that the accent (SLI-108's `iris`). In the app only; the app
    /// icon and `assets/brand/` keep the logo's orange (SLI-89).
    pub mark: Rgba,
    /// The wordmark's text, in capitals (SLI-108).
    pub wordmark: &'static str,
}

/// What the sidebar draws as its brand.
pub(crate) const BRAND: Brand = Brand {
    mark: color::INK,
    wordmark: "ORRE",
};

/// The wordmark's type: `font-mono` at `text-wordmark`, tracked.
pub(crate) const WORDMARK: TextRole = typography::WORDMARK;

/// One of the sidebar's three places: the views ⌘1–⌘3 open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    Ledger,
    Accounts,
}

impl Place {
    /// The places, in order: [`View::PLACES`] as places.
    pub const ALL: [Place; 3] = [Place::Home, Place::Ledger, Place::Accounts];

    /// The view it opens.
    pub fn view(self) -> View {
        match self {
            Place::Home => View::Home,
            Place::Ledger => View::Ledger,
            Place::Accounts => View::Accounts,
        }
    }

    /// The name on its item: its view's.
    pub fn label(self) -> &'static str {
        self.view().label()
    }

    /// Its item's element id.
    pub fn element_id(self) -> &'static str {
        match self {
            Place::Home => "nav-home",
            Place::Ledger => "nav-ledger",
            Place::Accounts => "nav-accounts",
        }
    }

    /// Its item's icon.
    pub fn glyph(self) -> Glyph {
        match self {
            Place::Home => Glyph::Home,
            Place::Ledger => Glyph::Ledger,
            Place::Accounts => Glyph::Account,
        }
    }

    /// Its position in [`Place::ALL`].
    pub fn index(self) -> usize {
        match self {
            Place::Home => 0,
            Place::Ledger => 1,
            Place::Accounts => 2,
        }
    }
}

/// One of the sidebar's items, in the order Tab and ↓ reach them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Place(Place),
    Import,
    Settings,
    /// Only while AI access is off.
    AiAccessOff,
}

/// The sidebar's items' focus handles, kept by the shell so ↑ ↓ can move
/// between them.
pub struct Sidebar {
    places: [FocusHandle; 3],
    import: FocusHandle,
    settings: FocusHandle,
    ai_off: FocusHandle,
}

impl Sidebar {
    pub fn new(cx: &mut App) -> Self {
        let handle = || cx.focus_handle().tab_stop(true);
        Self {
            places: [handle(), handle(), handle()],
            import: handle(),
            settings: handle(),
            ai_off: handle(),
        }
    }

    pub(super) fn handle(&self, item: Item) -> &FocusHandle {
        match item {
            Item::Place(place) => &self.places[place.index()],
            Item::Import => &self.import,
            Item::Settings => &self.settings,
            Item::AiAccessOff => &self.ai_off,
        }
    }

    /// The item with keyboard focus, if one has it.
    pub fn focused(&self, window: &Window) -> Option<Item> {
        Place::ALL
            .map(Item::Place)
            .into_iter()
            .chain([Item::Import, Item::Settings, Item::AiAccessOff])
            .find(|item| self.handle(*item).is_focused(window))
    }
}

/// Binds ↑ ↓ ↵ in the sidebar. Called by [`super::init`].
pub(super) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", Previous, Some(CONTEXT)),
        KeyBinding::new("down", Next, Some(CONTEXT)),
        KeyBinding::new("enter", Open, Some(CONTEXT)),
    ]);
}

/// What the sidebar shows, for the shell's description.
#[cfg(any(test, feature = "dev-driver"))]
pub(super) struct Shown {
    pub places: Vec<(&'static str, bool)>,
    pub foot: Vec<(&'static str, bool)>,
    pub ai_access_off: Option<&'static str>,
}

impl ShellView {
    /// Whether the kill switch is off, as Settings last read it.
    pub(super) fn ai_access_off(&self, cx: &App) -> bool {
        !self.settings.read(cx).ai_on()
    }

    /// The items drawn now, top to bottom.
    fn sidebar_items(&self, cx: &App) -> Vec<Item> {
        let mut items: Vec<_> = Place::ALL.map(Item::Place).into();
        items.extend([Item::Import, Item::Settings]);
        if self.ai_access_off(cx) {
            items.push(Item::AiAccessOff);
        }
        items
    }

    /// What the sidebar shows (labels, and whether each is current).
    #[cfg(any(test, feature = "dev-driver"))]
    pub(super) fn sidebar_shown(&self, cx: &App) -> Shown {
        Shown {
            places: Place::ALL
                .map(|place| (place.label(), self.view == place.view()))
                .into(),
            foot: vec![
                (IMPORT_LABEL, false),
                (SETTINGS_LABEL, self.settings_open()),
            ],
            ai_access_off: self.ai_access_off(cx).then_some(AI_OFF_NAME),
        }
    }

    /// ↑ or ↓: focuses the item before or after the focused one, stopping
    /// at the ends.
    fn step_sidebar(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.sidebar_items(cx);
        let Some(at) = self
            .sidebar
            .focused(window)
            .and_then(|item| items.iter().position(|shown| *shown == item))
        else {
            return;
        };
        let to = if forward {
            (at + 1).min(items.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.sidebar.handle(items[to]).clone().focus(window, cx);
        cx.notify();
    }

    /// Opens `item`, as a click or ↵ does. A place keeps focus on its
    /// item, so ↑ ↓ go on from there; a dialog takes focus.
    fn open_sidebar_item(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        match item {
            Item::Place(place) => self.show(place.view(), window, cx),
            Item::Import => {
                self.open_import(None, window, cx);
                return;
            }
            Item::Settings => {
                self.open_settings_as(None, SettingsOpener::SettingsRow, window, cx);
                return;
            }
            Item::AiAccessOff => {
                self.show_ai_clients_as(SettingsOpener::StatusRow, window, cx);
                return;
            }
        }
        self.sidebar.handle(item).clone().focus(window, cx);
    }

    /// The sidebar, drawn with the 0.2 tokens.
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // macOS draws the traffic lights over the sidebar's top (SLI-181).
        let mac = cfg!(target_os = "macos");
        let os = cx.platform_info().os;
        let keys = |binding: &str| shortcut_label(binding, os).unwrap_or_default();
        let item = |nav: NavItem, item: Item, cx: &mut Context<Self>| {
            nav.track_focus(self.sidebar.handle(item)).on_click(
                cx.listener(move |this, _, window, cx| this.open_sidebar_item(item, window, cx)),
            )
        };

        let wordmark = div()
            .id(WORDMARK_ID)
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S1)
            .px(spacing::S2)
            .pt(spacing::S2)
            .child(Glyph::Mark.render_at(MARK).text_color(BRAND.mark))
            .child(
                div()
                    .text_color(color::INK)
                    .child(Tracked::new(WORDMARK, BRAND.wordmark)),
            );

        // Home ends with the Inbox count; the shell redraws as it changes.
        let inbox = self.inbox.read(cx).badge();
        let places = place_shortcuts(&Place::ALL)
            .into_iter()
            .map(|(binding, place)| {
                let nav = NavItem::new(place.element_id(), place.glyph(), place.label())
                    .shortcut(keys(&binding))
                    .current(self.view == place.view());
                let nav = match place {
                    Place::Home => nav.count(HOME_COUNT_ID, inbox),
                    Place::Ledger | Place::Accounts => nav,
                };
                item(nav, Item::Place(place), cx)
            });
        let places: Vec<_> = places.collect();

        let import = item(
            NavItem::new(IMPORT_ID, Glyph::Download, IMPORT_LABEL)
                .shortcut(keys(IMPORT_KEYS))
                .action(),
            Item::Import,
            cx,
        );
        let settings = item(
            NavItem::new(SETTINGS_ID, Glyph::Settings, SETTINGS_LABEL)
                .shortcut(keys("secondary-,"))
                .action(),
            Item::Settings,
            cx,
        );

        let ai_off = self.ai_access_off(cx).then(|| {
            StatusRow::new(AI_OFF_ID, Glyph::Refused, AI_OFF_LABEL)
                .accessible_name(AI_OFF_NAME)
                .track_focus(self.sidebar.handle(Item::AiAccessOff))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_sidebar_item(Item::AiAccessOff, window, cx)
                }))
        });
        let storage = div()
            .id(STORAGE_ID)
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .flex()
            .items_center()
            .gap(spacing::S2)
            .h(status_row::HEIGHT)
            .px(spacing::S2)
            .text_color(STORAGE_COLOR)
            .child(
                Glyph::Drive
                    .render_at(status_row::ICON)
                    .text_color(STORAGE_COLOR),
            )
            .child(div().text_role(typography::META).child(STORAGE));
        // With the AI row, the block keeps its label 16px under the
        // hairline: 12px padding and a 4px gap (`DESIGN.md` → "Nav").
        let status = div()
            .flex()
            .flex_col()
            .border_t(HAIRLINE)
            .border_color(color::HAIRLINE)
            .when(ai_off.is_some(), |this| {
                this.pt(spacing::S3).gap(spacing::S1)
            })
            .when(ai_off.is_none(), |this| this.pt(spacing::S4))
            .children(ai_off)
            .child(storage);

        div()
            .id(SIDEBAR_ID)
            // Lets UI tests find it; a no-op outside them.
            .test_support()
            .role(Role::Navigation)
            .key_context(CONTEXT)
            .on_action(
                cx.listener(|this, _: &Previous, window, cx| this.step_sidebar(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &Next, window, cx| this.step_sidebar(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Open, window, cx| {
                if let Some(item) = this.sidebar.focused(window) {
                    this.open_sidebar_item(item, window, cx);
                }
            }))
            .flex()
            .flex_col()
            .flex_none()
            .gap(GROUP_GAP)
            .w(size::SIDEBAR)
            .h_full()
            .pt(top_padding(mac))
            .pb(BLOCK_PADDING)
            .px(INLINE_PADDING)
            .bg(color::SIDEBAR)
            .border_r(HAIRLINE)
            .border_color(color::HAIRLINE)
            .child(wordmark)
            .child(div().flex().flex_col().gap(spacing::S0_5).children(places))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(GROUP_GAP)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(spacing::S0_5)
                            .child(import)
                            .child(settings),
                    )
                    .child(status),
            )
            // Last, so it is drawn over the padding it sits in.
            .when(mac, |this| this.child(TopInset))
    }
}

#[cfg(test)]
mod tests;

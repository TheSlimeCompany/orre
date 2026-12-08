//! The Settings dialog's tabs (SLI-162; `docs/DESIGN.md` → "Settings: a
//! dialog", "Choices" → **Tabs**), under its title: MCP · Backups · Export ·
//! Month start. Categories and Merchant names come first once they're built
//! (SLI-176): each is one more [`Tab`] with its page, nothing else changes.
//!
//! Each tab is the unstyled `gpui-base` [`Tab`] (the tab role, its selected
//! state and position); the row is one Tab stop where ← → move between the
//! tabs that hold a page, as DESIGN asks. Export isn't drawn in 0.2 yet and
//! is still v0.1's dialog, so its tab opens that dialog and is never the
//! current one, and the arrows pass over it.

use gpui_kit::base::{Tab as TabElement, Tabs};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, InteractiveElement as _, KeyBinding, ParentElement as _, SharedString,
    Styled as _, Window, div,
};

use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::{color, size, spacing, typography};
use crate::ui::text::TextRoleExt as _;

use super::{Section, SettingsView, backups, month_start};

/// The tab row's key context.
pub const CONTEXT: &str = "OrreSettingsTabs";

gpui_kit::actions!(
    orre_settings_tabs,
    [
        /// ←: the tab before.
        PreviousTab,
        /// →: the tab after.
        NextTab,
    ]
);

/// Binds ← → in the tab row. Call once.
pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("left", PreviousTab, Some(CONTEXT)),
        KeyBinding::new("right", NextTab, Some(CONTEXT)),
    ]);
}

/// A tab of the Settings dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    /// AI clients and the access log.
    Mcp,
    Backups,
    /// Opens v0.1's export dialog.
    Export,
    MonthStart,
}

impl Tab {
    /// In order.
    pub const ALL: [Tab; 4] = [Tab::Mcp, Tab::Backups, Tab::Export, Tab::MonthStart];

    pub const fn label(self) -> &'static str {
        match self {
            Tab::Mcp => "MCP",
            Tab::Backups => backups::TITLE,
            Tab::Export => "Export",
            Tab::MonthStart => month_start::TITLE,
        }
    }

    /// Its element id. MCP's two pages keep their own ids on its switch
    /// (`settings-clients`, `settings-log`).
    pub const fn id(self) -> &'static str {
        match self {
            Tab::Mcp => "settings-mcp",
            Tab::Backups => "settings-backups",
            Tab::Export => "settings-export",
            Tab::MonthStart => "settings-month-start",
        }
    }

    /// The page it opens; none for Export, which opens a dialog.
    pub const fn section(self) -> Option<Section> {
        match self {
            Tab::Mcp => Some(Section::Clients),
            Tab::Backups => Some(Section::Backups),
            Tab::Export => None,
            Tab::MonthStart => Some(Section::MonthStart),
        }
    }

    /// The tab that holds `section`.
    pub const fn of(section: Section) -> Tab {
        match section {
            Section::Clients | Section::Log => Tab::Mcp,
            Section::Backups => Tab::Backups,
            Section::MonthStart => Tab::MonthStart,
        }
    }
}

impl SettingsView {
    /// The open tab.
    pub fn tab(&self) -> Tab {
        Tab::of(self.section)
    }

    /// ← →: the tab before or after that holds a page.
    fn step_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let pages: Vec<Tab> = Tab::ALL
            .into_iter()
            .filter(|tab| tab.section().is_some())
            .collect();
        let Some(at) = pages.iter().position(|tab| *tab == self.tab()) else {
            return;
        };
        let to = if forward { at + 1 } else { at.wrapping_sub(1) };
        if let Some(section) = pages.get(to).and_then(|tab| tab.section()) {
            self.show(section, cx);
        }
    }

    fn choose_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        match tab.section() {
            Some(section) if Tab::of(section) != self.tab() => self.show(section, cx),
            Some(_) => {}
            None => self.request_export(cx),
        }
    }

    /// The tab row: `text-label`, 24px apart, 10px under the labels; the
    /// current tab `ink` 500 with its underline, the others muted.
    pub(super) fn render_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Tabs {
        let current = self.tab();
        let count = Tab::ALL.len();
        let tabs = Tab::ALL.into_iter().enumerate().map(|(position, tab)| {
            let selected = tab == current;
            TabElement::new(tab.id())
                .selected(selected)
                .set_position(position + 1, count)
                .accessibility_label(SharedString::from(tab.label()))
                .flex_none()
                .pb(spacing::S2_5)
                .when(selected, |this| {
                    this.border_b(size::STROKE).border_color(color::TEXT)
                })
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_role(typography::BODY)
                        .text_color(if selected {
                            color::TEXT
                        } else {
                            color::TEXT_MUTED
                        })
                        .when(!selected, |this| {
                            this.hover(|style| style.text_color(color::TEXT_SECONDARY))
                        })
                        .child(tab.label()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.choose_tab(tab, cx)))
        });
        Tabs::new("settings-tabs")
            .key_context(CONTEXT)
            .track_focus(&self.tabs_focus.clone().tab_stop(true))
            .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.step_tab(false, cx)))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_tab(true, cx)))
            .flex()
            .flex_none()
            .gap(spacing::S6)
            .rounded(crate::theme::tokens::radius::SM)
            .children(tabs)
            .focus_visible_ring(&self.tabs_focus, FocusRingPlacement::Outside, window)
    }
}

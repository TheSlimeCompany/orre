//! Connect a client (`docs/DESIGN.md` → "Settings", the Connect pi state):
//! what to paste into its configuration, stacked over Settings. Opened
//! right after Add a client, or by "Show setup…" in a client's … menu.
//!
//! The command that connects it, with Copy, and what the name after
//! `--client` is. The footer says what it may read. Done closes it.
//!
//! Not built yet: the real path to this `orre`, Pi's extra steps, the model
//! note and "No calls from pi yet".

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    ClipboardItem, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use orre_core::mcp_client::ClientName;

use crate::accounts::DialogClosed;
use crate::theme::tokens::{color, radius, size, spacing, typography};
use crate::ui::button::{Button, ButtonVariant, IconButton, IconButtonSize};
use crate::ui::dialog::Dialog;
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;

use super::SettingsView;
use super::clients::{command, level_words};
use super::table::{caption, mono, plain, rich};

/// The Connect dialog.
pub struct SetupDialog {
    settings: Entity<SettingsView>,
    name: ClientName,
    focus: FocusHandle,
}

impl EventEmitter<DialogClosed> for SetupDialog {}

impl SetupDialog {
    pub fn new(
        settings: Entity<SettingsView>,
        name: ClientName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            settings,
            name,
            focus,
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(DialogClosed);
    }

    /// "pi is on, and may read totals only.", while it's on; while AI access
    /// (the kill switch) is off every call is refused, so it says that
    /// instead. Nothing while the client is off.
    fn status(&self, cx: &gpui_kit::App) -> Option<String> {
        let ai = self.settings.read(cx).ai();
        let client = ai.client(&self.name)?;
        client.enabled.then(|| {
            if ai.on {
                format!(
                    "{} is on, and may read {}.",
                    self.name,
                    level_words(client.level).to_lowercase()
                )
            } else {
                format!(
                    "{} is enabled, but AI access is off, so it can't read Orre.",
                    self.name
                )
            }
        })
    }

    /// What the dialog shows, as plain data (test-only, ROADMAP U.3).
    #[cfg(any(test, feature = "dev-driver"))]
    pub fn describe(&self, cx: &gpui_kit::App) -> crate::ui::describe::Dialog {
        use crate::ui::describe::{Action, Dialog};
        let status = self.status(cx);
        Dialog {
            title: format!("Connect {}", self.name),
            fields: vec![("Command".to_owned(), command(&self.name))]
                .into_iter()
                .chain(status.map(|status| ("footer".to_owned(), status)))
                .collect(),
            error: None,
            actions: vec![
                Action::button("Copy the command", true),
                Action::button("Done", true),
            ],
        }
    }
}

impl Render for SetupDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = rich(
            typography::TITLE,
            color::TEXT,
            vec![plain("Connect "), mono(self.name.to_string())],
        )
        .whitespace_nowrap();
        let command_text = command(&self.name);
        let copied = command_text.clone();
        let field = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .h(size::CONTROL)
            .pl(spacing::S2)
            .pr(spacing::S0_5)
            .rounded(radius::MD)
            .bg(color::FIELD)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_role(typography::MONO_VALUE)
                    .text_color(color::TEXT)
                    .child(command_text),
            )
            .child(
                IconButton::new("copy-command", Glyph::Copy, "Copy the command")
                    .with_size(IconButtonSize::Small)
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                    }),
            );
        let about = rich(
            typography::CAPTION,
            color::TEXT_MUTED,
            vec![
                plain("The command in the client's MCP configuration. The name after "),
                mono("--client"),
                plain(
                    " is how Orre tells clients apart. It isn't a password: any program on this \
                     computer can use it.",
                ),
            ],
        );
        let on_cancel = cx.entity().downgrade();
        Dialog::with_title(title, &self.focus)
            .width(super::NARROW_DIALOG_WIDTH)
            .layer(1)
            .body(field)
            .body(about)
            .when_some(self.status(cx), |dialog, status| {
                dialog.footer_lead(caption(status))
            })
            .action(
                Button::new("setup-done", "Done")
                    .with_variant(ButtonVariant::Primary)
                    .with_surface(color::FLOAT)
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
            .on_cancel(move |_, cx| {
                let _ = on_cancel.update(cx, |this, cx| this.close(cx));
            })
    }
}

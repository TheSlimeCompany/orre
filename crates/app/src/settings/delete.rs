//! The Delete backup confirm, opened by "Delete backup…" on an opened
//! backup (R.12; SLI-162, `docs/DESIGN.md` → "Backups and restore").
//!
//! Composed, not drawn: the narrow dialog over Settings, on a second scrim.
//! The question is the title ("Delete the backup from 28 Nov 2026,
//! 16:35?", with the year, as every dialog says it), the explanation its muted subtitle (a backup the user
//! took first says Orre would keep it), and no close control. The footer:
//! Cancel (ghost, esc), focused, then "Delete backup" (destructive, no key
//! cap). A deletion that fails says why under the subtitle and deletes
//! nothing (unchanged; SLI-169 reshapes it).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Entity, EventEmitter, FocusHandle, IntoElement, Render, SharedString, Window,
};

use crate::accounts::DialogClosed;
use crate::theme::tokens::color;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::dialog::Dialog;
use crate::ui::field::error_caption;

use super::{DeleteTarget, NARROW_DIALOG_WIDTH, SettingsView, backups};

/// The Delete backup dialog.
pub struct DeleteBackupDialog {
    settings: Entity<SettingsView>,
    target: DeleteTarget,
    focus: FocusHandle,
    /// Cancel's focus: it has focus when the dialog opens.
    cancel_focus: FocusHandle,
    /// Why the file couldn't be deleted.
    error: Option<SharedString>,
}

impl EventEmitter<DialogClosed> for DeleteBackupDialog {}

impl DeleteBackupDialog {
    pub fn new(
        settings: Entity<SettingsView>,
        target: DeleteTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cancel_focus = cx.focus_handle();
        cancel_focus.focus(window, cx);
        Self {
            settings,
            target,
            focus: cx.focus_handle(),
            cancel_focus,
            error: None,
        }
    }

    /// Deletes the backup, or says why it can't.
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        let path = self.target.path.clone();
        match self
            .settings
            .update(cx, |settings, cx| settings.delete_backup(&path, cx))
        {
            Ok(()) => cx.emit(DialogClosed),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(DialogClosed);
    }

    /// Whether Cancel has focus (tests).
    #[cfg(test)]
    pub(crate) fn cancel_focused(&self, window: &Window) -> bool {
        self.cancel_focus.is_focused(window)
    }

    /// What the dialog shows, as plain data (test-only, ROADMAP U.3).
    #[cfg(any(test, feature = "dev-driver"))]
    pub fn describe(&self) -> crate::ui::describe::Dialog {
        use crate::ui::describe::{Action, Dialog};
        Dialog {
            title: backups::delete_title(&self.target.taken),
            fields: vec![(
                "subtitle".to_owned(),
                backups::delete_note(self.target.reason).to_owned(),
            )],
            error: self.error.as_ref().map(ToString::to_string),
            actions: vec![
                Action::button("Cancel", true),
                Action::button("Delete backup", true),
            ],
        }
    }
}

impl Render for DeleteBackupDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_cancel = cx.entity().downgrade();
        Dialog::new(backups::delete_title(&self.target.taken), &self.focus)
            .width(NARROW_DIALOG_WIDTH)
            .layer(1)
            .subtitle(backups::delete_note(self.target.reason))
            .when_some(self.error.clone(), |this, error| {
                this.body(error_caption(error))
            })
            .action(
                Button::new("delete-backup-cancel", "Cancel")
                    .with_variant(ButtonVariant::Ghost)
                    .shortcut("esc")
                    .with_surface(color::FLOAT)
                    .track_focus(&self.cancel_focus)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
            )
            .action(
                Button::new("delete-backup-confirm", "Delete backup")
                    .with_variant(ButtonVariant::DestructiveSolid)
                    .with_surface(color::FLOAT)
                    .on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
            )
            .on_cancel(move |_, cx| {
                let _ = on_cancel.update(cx, |this, cx| this.cancel(cx));
            })
    }
}

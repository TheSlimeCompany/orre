//! The Restore dialog (`docs/DESIGN.md` → "Settings" → **Restore dialog**,
//! **A check fails**; Paper `H6D-0`, `H73-0`), opened by "Restore…" on a
//! backup or "Restore from a file…".
//!
//! The M1.28 checks run first, on a copy, changing nothing
//! (`backup::detail::assess`): the file is intact (SQLite's integrity
//! check), and this version of Orre can read it (migration history, a
//! schema no newer). Each is a 24px row with a `check`, or a `danger` row
//! with `alert` when it fails; then what restoring undoes, that the
//! current state is backed up first, and that AI clients are switched off
//! afterwards. Cancel / "Restore" (neutral primary: restoring is undone by
//! restoring that backup). Restore stays disabled unless the checks pass.
//! The checklist and its refusals (SLI-71) are in [`refusal`].
//! Restoring runs `backup::restore`, which checks again, backs up, swaps
//! the files under the restore lock and migrates.
//!
//! Composed for M3.16 (not drawn): "Checking the file…" while the checks
//! run, and "Restoring…" (buttons disabled, Escape ignored) while it
//! restores; a damaged file fails the first row and doesn't show the
//! second; a current database that can't be read, or a restore that was
//! refused, is said in `danger` with what to do; an earlier restore that
//! stopped part-way is mentioned, as `orre restore` does. R.12 adds a
//! caption that user presets aren't in backups ([`PRESETS_NOT_IN_BACKUPS`]),
//! and SLI-48 one that AI clients are off afterwards, since SLI-71
//! [`refusal::AI_OFF_PARAGRAPH`] (`orre restore` prints
//! [`AI_OFF_AFTER_RESTORE`]).
//!
//! SLI-162 draws its happy path in 0.2 (`docs/DESIGN.md` → "Backups and
//! restore"): it takes Settings' place in the scrim, 760 wide with a close
//! control. While the checks run, their rows are there already, the first
//! "checking…", the others "not checked yet", and the footer says
//! "Checking the file… Nothing changes until you restore." with Cancel
//! focused and Restore off. Once they pass, Restore takes focus. While it
//! restores, a fourth row says Orre opens the restored books, the footer
//! says to keep Orre open, and Cancel, Restore and the close control are
//! off. Restore can't report its steps (backing up, swapping, opening) one
//! by one without a hook in core's restore, so the row says none of them.
//! The refusals are drawn as before.

pub mod refusal;

use gpui_kit::{
    AnyElement, AnyWindowHandle, Context, Entity, EventEmitter, FocusHandle, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Task, Window, div,
};
use orre_core::backup::detail::{Assessment, Since};

use crate::accounts::DialogClosed;
use crate::theme::tokens::{color, size, spacing, typography};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::dialog::Dialog;
use crate::ui::field::error_caption;
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;
use gpui_kit::component::Disableable as _;

use super::store::SettingsStore;
use super::table::{Run, caption, count, mono, plain, plural, rich};
use super::{RestoreTarget, SETTINGS_DIALOG_WIDTH, SettingsView, backups};

/// The footer while the checks run.
pub const CHECKING: &str = "Checking the file… Nothing changes until you restore.";
/// The footer once they've passed.
pub const NOTHING_CHANGES: &str = "Nothing changes until you restore.";
/// The footer while it restores.
pub const RESTORING: &str = "Restoring… Keep Orre open until it's done.";

/// The checks' rows before they've run, in order: the labels of
/// [`refusal::rows`] for a file that passes (a test keeps them the same).
pub const PENDING_CHECKS: [&str; 3] = [
    "The file is intact",
    "This version of Orre can read it",
    "AI access can be switched off",
];
/// What the first row says while the checks run, and the others.
pub const CHECKING_ROW: &str = "checking…";
pub const NOT_CHECKED: &str = "not checked yet";
/// The fourth row, while it restores.
pub const OPENS_THE_BOOKS: &str = "Orre opens the restored books";

/// Under the checks (composed, R.12): user presets live outside the
/// database, so a backup neither holds them nor changes them.
pub const PRESETS_NOT_IN_BACKUPS: &str = "Your own bank presets aren't in backups, so restoring \
     doesn't change them. An account whose preset isn't on this computer asks for its columns \
     again at the next import.";

/// Printed by `orre restore`: a restore switches every AI client off
/// (`backup::restore`). The dialog says [`refusal::AI_OFF_PARAGRAPH`]
/// instead; keep the two in step.
pub const AI_OFF_AFTER_RESTORE: &str =
    "AI clients are switched off after a restore; turn them back on in Settings.";

/// Where the dialog is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The checks are running.
    Checking,
    /// The checks are done.
    Checked(Assessment),
    /// The checks couldn't run (the file can't be read).
    Unreadable(SharedString),
    /// Restoring.
    Restoring,
}

/// The Restore dialog.
pub struct RestoreDialog {
    settings: Entity<SettingsView>,
    target: RestoreTarget,
    stage: Stage,
    /// What restoring undoes, when the backup's time is known and the
    /// count, read in the background, has landed.
    since: Option<Since>,
    /// Why the last restore was refused.
    error: Option<SharedString>,
    /// Row ③, the Details block and "Choose another file…" (SLI-71).
    refusal: refusal::RefusalState,
    focus: FocusHandle,
    /// Cancel's and Restore's focus: Cancel has it while the checks run,
    /// Restore once they pass.
    cancel_focus: FocusHandle,
    restore_focus: FocusHandle,
    /// The window it's in, to move focus to Restore when the checks pass.
    window: Option<AnyWindowHandle>,
    _task: Option<Task<()>>,
    /// Reading `since` in the background: it reads the backup, which may be
    /// large or hostile, so the dialog doesn't wait for it.
    _since_read: Option<Task<()>>,
}

impl EventEmitter<DialogClosed> for RestoreDialog {}

impl RestoreDialog {
    pub fn new(
        settings: Entity<SettingsView>,
        target: RestoreTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = settings.read(cx).store().ok().cloned();
        let mut dialog = Self {
            settings,
            target,
            stage: Stage::Checking,
            since: None,
            error: None,
            refusal: refusal::RefusalState::new(cx),
            focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle(),
            restore_focus: cx.focus_handle(),
            window: Some(window.window_handle()),
            _task: None,
            _since_read: None,
        };
        if dialog.target.from_file {
            dialog.refusal.choose.focus(window, cx);
        } else {
            dialog.cancel_focus.focus(window, cx);
        }
        match store {
            Some(store) => {
                dialog.read_since(store.clone(), cx);
                dialog.check(store, cx);
            }
            None => {
                dialog.stage =
                    Stage::Unreadable("This is sample data, which can't be changed.".into())
            }
        }
        dialog
    }

    /// A dialog showing `stage` without running anything (snapshots).
    pub fn preview(
        settings: Entity<SettingsView>,
        target: RestoreTarget,
        stage: Stage,
        since: Option<Since>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            settings,
            target,
            stage,
            since,
            error: None,
            refusal: refusal::RefusalState::new(cx),
            focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle(),
            restore_focus: cx.focus_handle(),
            window: None,
            _task: None,
            _since_read: None,
        }
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// What restoring undoes, once its background read has landed.
    #[cfg(test)]
    pub(crate) fn since(&self) -> Option<&Since> {
        self.since.as_ref()
    }

    /// Reads what restoring undoes on a background thread, beside the
    /// checks; the sentence shows once it lands (and the checks passed). A
    /// dialog closed before then drops the read with it.
    fn read_since(&mut self, store: SettingsStore, cx: &mut Context<Self>) {
        let Some(taken_at) = self.target.taken_at else {
            return;
        };
        let path = self.target.path.clone();
        let work = cx
            .background_executor()
            .spawn(async move { store.since(&path, taken_at).ok() });
        self._since_read = Some(cx.spawn(async move |this, cx| {
            let since = work.await;
            let _ = this.update(cx, |this, cx| {
                this.since = since;
                cx.notify();
            });
        }));
    }

    fn check(&mut self, store: SettingsStore, cx: &mut Context<Self>) {
        let path = self.target.path.clone();
        let work = cx.background_executor().spawn(async move {
            store
                .assess(&path)
                .map_err(|error| refusal::error_text(&*error))
        });
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let passed = this.update(cx, |this, cx| {
                this.stage = match result {
                    Ok(assessment) => Stage::Checked(assessment),
                    Err(error) => Stage::Unreadable(error),
                };
                cx.notify();
                this.can_restore()
                    .then(|| {
                        this.window.map(|window| {
                            (
                                window,
                                this.cancel_focus.clone(),
                                this.restore_focus.clone(),
                            )
                        })
                    })
                    .flatten()
            });
            // The checks passed: Restore is the next step, so it takes focus
            // from Cancel. Focus the user moved meanwhile stays where it is.
            if let Ok(Some((window, cancel, restore))) = passed {
                let _ = gpui_kit::AppContext::update_window(cx, window, |_, window, cx| {
                    if cancel.is_focused(window) {
                        restore.focus(window, cx)
                    }
                });
            }
        }));
    }

    /// Whether Restore can be pressed.
    pub fn can_restore(&self) -> bool {
        self.passed() && !self.current_unreadable()
    }

    /// Restores on a background thread, then closes and tells Settings.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        if !self.can_restore() {
            return;
        }
        let Ok(store) = self.settings.read(cx).store().cloned() else {
            return;
        };
        let previous = std::mem::replace(&mut self.stage, Stage::Restoring);
        self.error = None;
        self.settings
            .update(cx, |settings, cx| settings.restoring(cx));
        cx.notify();
        let path = self.target.path.clone();
        let work = cx
            .background_executor()
            .spawn(async move { store.restore(&path).map_err(refusal::failure) });
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(restored) => {
                    let taken = this.target.local;
                    this.settings
                        .update(cx, |settings, cx| settings.restored(&restored, taken, cx));
                    cx.emit(DialogClosed);
                }
                Err(failure) => {
                    this.refused(failure, previous);
                    this.settings
                        .update(cx, |settings, cx| settings.restore_failed(cx));
                    cx.notify();
                }
            });
        }));
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.stage == Stage::Restoring {
            return;
        }
        cx.emit(DialogClosed);
    }

    /// "Restore the backup from 10 Nov 2026, 14:02?" (a dialog always
    /// says the year, SLI-71), or the file's name
    /// ([`refusal::file_title`]: escaped and capped).
    fn title_runs(&self) -> Vec<Run> {
        match self.target.local {
            Some(local) => vec![
                plain("Restore the backup from "),
                mono(refusal::when(local)),
                plain("?"),
            ],
            None => vec![
                plain("Restore "),
                mono(refusal::file_title(
                    &self
                        .target
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                )),
                plain("?"),
            ],
        }
    }

    fn title(&self) -> impl IntoElement {
        rich(typography::TITLE, color::TEXT, self.title_runs()).whitespace_nowrap()
    }

    /// What the footer says before Cancel and Restore: while the checks
    /// run, once they've passed, and while it restores; nothing for a
    /// refusal.
    pub fn footer_caption(&self) -> Option<&'static str> {
        match &self.stage {
            Stage::Checking => Some(CHECKING),
            Stage::Restoring => Some(RESTORING),
            Stage::Checked(_) if self.can_restore() => Some(NOTHING_CHANGES),
            Stage::Checked(_) | Stage::Unreadable(_) => None,
        }
    }

    /// The rows a stage has before (or besides) the checks' result: the
    /// three checks while they run, the fourth while it restores. Each is
    /// its label and what it says.
    pub fn pending_rows(&self) -> Vec<(&'static str, &'static str)> {
        match &self.stage {
            Stage::Checking => PENDING_CHECKS
                .iter()
                .enumerate()
                .map(|(index, label)| {
                    (
                        *label,
                        if index == 0 {
                            CHECKING_ROW
                        } else {
                            NOT_CHECKED
                        },
                    )
                })
                .collect(),
            Stage::Restoring => vec![(OPENS_THE_BOOKS, "")],
            Stage::Checked(_) | Stage::Unreadable(_) => Vec::new(),
        }
    }

    /// Whether Cancel and Restore have focus (tests).
    #[cfg(test)]
    pub(crate) fn focused(&self, window: &Window) -> (bool, bool) {
        (
            self.cancel_focus.is_focused(window),
            self.restore_focus.is_focused(window),
        )
    }

    /// What the dialog shows, as plain data (test-only, ROADMAP U.3): its
    /// title, the checklist's rows, body and open Details as fields
    /// (`describe_checks`), the paragraphs of a backup that can be
    /// restored as `caption` fields, the error, and Cancel and Restore (off
    /// while it restores, Restore until the checks pass), then the rest
    /// (`describe_actions`).
    #[cfg(any(test, feature = "dev-driver"))]
    pub fn describe(&self) -> crate::ui::describe::Dialog {
        use crate::ui::describe::{Action, Dialog};
        let restoring = self.stage == Stage::Restoring;
        // The checks' result, then the rows still waiting: a stage has one
        // or the other, but for the fourth row while it restores.
        let mut fields = self.describe_checks();
        fields.extend(
            self.pending_rows()
                .into_iter()
                .map(|(label, says)| (format!("pending: {label}"), says.to_owned())),
        );
        fields.extend(
            self.ready_captions()
                .into_iter()
                .map(|text| ("caption".to_owned(), text.to_owned())),
        );
        let mut actions = vec![
            Action::button("Cancel", !restoring),
            Action::button("Restore", self.can_restore() && !restoring),
        ];
        actions.extend(self.describe_actions());
        Dialog {
            title: Run::joined(&self.title_runs()),
            fields,
            error: self.error.as_ref().map(ToString::to_string),
            actions,
        }
    }

    /// The fixed paragraphs under the checks of a backup that can be
    /// restored (and while it restores): it's backed up first, AI clients
    /// are switched off after, presets aren't in backups.
    fn ready_captions(&self) -> Vec<&'static str> {
        if !(self.passed() || self.stage == Stage::Restoring) {
            return Vec::new();
        }
        vec![
            backups::BACKED_UP_FIRST,
            refusal::AI_OFF_PARAGRAPH,
            PRESETS_NOT_IN_BACKUPS,
        ]
    }
}

/// A check's row: 24px, the icon, what it found, and the check's name on
/// the right in caption type (Paper `H6G-0`, `H7E-0`).
fn check_row(passed: bool, finding: &str, name: Vec<Run>) -> AnyElement {
    let tone = if passed { color::TEXT } else { color::DANGER };
    let glyph = if passed { Glyph::Check } else { Glyph::Alert };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(spacing::S2)
        .h(size::CONTROL_SM)
        .child(glyph.render().text_color(tone))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(typography::BODY)
                .text_color(tone)
                .child(finding.to_owned()),
        )
        .child(
            rich(
                typography::CAPTION,
                if passed {
                    color::TEXT_MUTED
                } else {
                    color::DANGER
                },
                name,
            )
            .whitespace_nowrap(),
        )
        .into_any_element()
}

/// A row that hasn't a result yet: a check not run, or the restore's
/// fourth row. `muted` throughout, with what it says on the right.
fn pending_row(label: &str, says: &str) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(spacing::S2)
        .h(size::CONTROL_SM)
        .child(Glyph::Minimize.render().text_color(color::TEXT_MUTED))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(typography::BODY)
                .text_color(color::TEXT_SECONDARY)
                .child(label.to_owned()),
        )
        .child(
            div()
                .whitespace_nowrap()
                .text_role(typography::CAPTION)
                .text_color(color::TEXT_MUTED)
                .child(says.to_owned()),
        )
        .into_any_element()
}

/// "the import of `monzo-november.csv` (296 rows), 4 edits and 12 Inbox
/// suggestions" (Paper `H6T-0`); `orre restore` prints it too.
pub(crate) fn undoes(since: &Since) -> Vec<Run> {
    let mut parts: Vec<Vec<Run>> = Vec::new();
    for import in &since.imports {
        parts.push(vec![
            plain("the import of "),
            mono(import.file.clone()),
            plain(" ("),
            mono(count(import.rows)),
            plain(format!(" {})", plural(import.rows, "row"))),
        ]);
    }
    if since.edits > 0 {
        parts.push(vec![
            mono(count(since.edits)),
            plain(format!(" {}", plural(since.edits, "edit"))),
        ]);
    }
    if since.manual > 0 {
        parts.push(vec![
            mono(count(since.manual)),
            plain(format!(
                " {} added by you",
                plural(since.manual, "transaction")
            )),
        ]);
    }
    if since.deleted_unknown {
        parts.push(vec![plain(
            "the deletion of an unknown number of transactions",
        )]);
    } else if since.deleted > 0 {
        parts.push(vec![
            plain(format!(
                "the deletion of {}",
                super::backups::at_least(since)
            )),
            mono(count(since.deleted)),
            plain(format!(" {}", plural(since.deleted, "transaction"))),
        ]);
    }
    if since.suggestions > 0 {
        parts.push(vec![
            mono(count(since.suggestions)),
            plain(format!(
                " Inbox {}",
                plural(since.suggestions, "suggestion")
            )),
        ]);
    }
    let mut runs = Vec::new();
    let total = parts.len();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            runs.push(plain(if index + 1 == total { " and " } else { ", " }));
        }
        runs.extend(part);
    }
    runs.push(plain("."));
    runs
}

impl Render for RestoreDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body: Vec<AnyElement> = Vec::new();
        let mut note: Option<SharedString> = None;
        let mut pending: Vec<AnyElement> = self
            .pending_rows()
            .into_iter()
            .map(|(label, says)| pending_row(label, says))
            .collect();
        if let Stage::Unreadable(error) = &self.stage {
            body.push(error_caption(error.clone()).into_any_element());
        }
        if self.stage == Stage::Checking {
            body.push(div().flex().flex_col().children(pending).into_any_element());
            pending = Vec::new();
        }
        let assessment = match &self.stage {
            Stage::Checked(assessment) => Some(assessment.clone()),
            _ => None,
        };
        if self.current_unreadable() {
            note = Some(
                "The current database can't be read, so it can't be backed up first. \
                 Move it (and any -wal and -shm files beside it) aside to restore over \
                 it."
                .into(),
            );
        }
        body.extend(self.render_checks(cx));

        let ready = self.passed() || self.stage == Stage::Restoring;
        if ready {
            if let Some(since) = self.since.as_ref().filter(|since| !since.is_empty()) {
                body.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(spacing::S1)
                        .child(caption("Restoring undoes everything since then:"))
                        .child(rich(typography::BODY, color::TEXT, undoes(since)))
                        .into_any_element(),
                );
            }
            for text in self.ready_captions() {
                body.push(caption(text).into_any_element());
            }
            if let Some(Assessment::Ready(check)) = &assessment
                && check.interrupted.is_some()
            {
                body.push(
                    caption(
                        "An earlier restore stopped before it finished. The current database is \
                         complete, and it's backed up first, as always.",
                    )
                    .into_any_element(),
                );
            }
        }
        if let Some(note) = note {
            body.push(error_caption(note).into_any_element());
        }
        if let Some(error) = self.error.clone() {
            body.push(error_caption(error).into_any_element());
        }

        // While it restores, the fourth row follows the checks.
        body.extend(pending);

        let restoring = self.stage == Stage::Restoring;
        let on_cancel = cx.entity().downgrade();
        let on_close = on_cancel.clone();
        let lead = div()
            .flex()
            .items_center()
            .gap(spacing::S3)
            .children(self.footer_caption().map(caption))
            .children(self.render_choose(cx));
        let dialog = Dialog::with_title(self.title(), &self.focus)
            .width(SETTINGS_DIALOG_WIDTH)
            .close(move |_, cx| {
                let _ = on_close.update(cx, |this, cx| this.cancel(cx));
            })
            .close_disabled(restoring)
            .footer_lead(lead);
        body.into_iter()
            .fold(dialog, |dialog, part| dialog.body(part))
            .action(
                Button::new("restore-cancel", "Cancel")
                    .with_variant(ButtonVariant::Ghost)
                    .shortcut("esc")
                    .with_surface(color::FLOAT)
                    .track_focus(&self.cancel_focus)
                    .disabled(restoring)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
            )
            .action(
                Button::new("restore-confirm", "Restore")
                    .with_variant(ButtonVariant::Primary)
                    .shortcut("↵")
                    .with_surface(color::FLOAT)
                    .track_focus(&self.restore_focus)
                    .disabled(!self.can_restore() || restoring)
                    .on_click(cx.listener(|this, _, _, cx| this.restore(cx))),
            )
            .on_cancel(move |_, cx| {
                let _ = on_cancel.update(cx, |this, cx| this.cancel(cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use orre_core::backup::detail::ImportSince;

    use super::*;

    fn text(runs: Vec<Run>) -> String {
        format!("{runs:?}")
    }

    #[test]
    fn says_what_restoring_undoes() {
        let since = Since {
            imports: vec![ImportSince {
                file: "monzo-november.csv".into(),
                rows: 296,
            }],
            edits: 4,
            manual: 2,
            deleted: 1,
            deleted_at_least: false,
            deleted_unknown: false,
            suggestions: 12,
        };
        let text = text(undoes(&since));
        for part in [
            "the import of ",
            "monzo-november.csv",
            "296",
            " rows)",
            " transactions added by you",
            "the deletion of ",
            " transaction",
            " and ",
            " Inbox suggestions",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(
            Run::joined(&undoes(&since)),
            "the import of monzo-november.csv (296 rows), 4 edits, 2 transactions added by \
             you, the deletion of 1 transaction and 12 Inbox suggestions."
        );
    }

    /// SLI-57: a count that ran out of its budget says it's unknown, never
    /// 0 or the cap.
    #[test]
    fn says_when_the_deletions_are_unknown() {
        let since = Since {
            deleted_unknown: true,
            ..Since::default()
        };
        assert!(!since.is_empty());
        assert_eq!(
            Run::joined(&undoes(&since)),
            "the deletion of an unknown number of transactions."
        );
        let lines: Vec<(String, String)> = super::super::backups::since_lines(&since)
            .into_iter()
            .map(|(label, value)| (Run::joined(&label), value))
            .collect();
        assert_eq!(lines, [("Deleted".to_owned(), "couldn't count".to_owned())]);
        let with_edits = Since {
            edits: 2,
            deleted_unknown: true,
            ..Since::default()
        };
        assert_eq!(
            Run::joined(&undoes(&with_edits)),
            "2 edits and the deletion of an unknown number of transactions."
        );
    }

    /// SLI-57: past the cap, the count says "at least".
    #[test]
    fn says_at_least_when_counting_deletions_stopped() {
        use orre_core::backup::detail::DELETED_CAP;

        let since = Since {
            deleted: DELETED_CAP,
            deleted_at_least: true,
            ..Since::default()
        };
        assert_eq!(
            Run::joined(&undoes(&since)),
            "the deletion of at least 10,000 transactions."
        );
        let lines: Vec<(String, String)> = super::super::backups::since_lines(&since)
            .into_iter()
            .map(|(label, value)| (Run::joined(&label), value))
            .collect();
        assert_eq!(
            lines,
            [(
                "Deleted".to_owned(),
                "at least 10,000 transactions".to_owned()
            )]
        );
        let exact = Since {
            deleted: DELETED_CAP,
            ..Since::default()
        };
        assert_eq!(
            Run::joined(&undoes(&exact)),
            "the deletion of 10,000 transactions."
        );
    }
}

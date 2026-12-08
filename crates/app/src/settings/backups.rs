//! Settings · Backups (SLI-162; `docs/DESIGN.md` → "Backups and restore",
//! SLI-161, page "Backups").
//!
//! The toolbar: the retention caption, quiet "Restore from a file…" ⌘O and
//! "Back up now" B. Then two groups, Recent (the automatic backups rotation
//! keeps as recent, and every one the user took) and One a month (automatic
//! backups kept as their month's newest), newest first, each row's lanes
//! Taken, why, transactions and size. A backup opens in its row, one at a
//! time (↵ or a click; esc or another row closes it): on the left what
//! restoring it undoes, that the books are backed up first, and Restore
//! this backup… R; on the right what it holds, its schema and its file,
//! with Show in folder and Save a copy…; under both the deletion caption and
//! Delete backup…. A backup newer than this version says so on its Schema
//! line and can't be restored. The totals sit in the dialog's footer lane
//! until something happens there.
//!
//! Kept from M3.16 and R.12, not redrawn here: reasons name the import's
//! file only where the current database still records it; a backup that
//! can't be read shows "—"; with no backups the page says how one is taken
//! (the first-run state is SLI-169's); while "Back up now" runs its button
//! is disabled.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, KeyBinding,
    KeyBindingContextPredicate, ParentElement as _, Rgba, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use orre_core::backup::detail::{Detail, Since};
use orre_core::backup::{Kept, Reason};
use orre_core::db::SchemaVersion;

use crate::theme::tokens::{color, radius, size, spacing, typography};
use crate::ui::button::Button;
use crate::ui::list::{ListKeysExt as _, Move};
use crate::ui::list_row::selection_bar;
use crate::ui::muted_for;
use crate::ui::text::TextRoleExt as _;
use gpui_kit::component::Disableable as _;

use super::SettingsView;
use super::data::BackupRow;
use super::display_path;
use super::table::{
    self, caption, cell, column_label, count, file_size, group, group_title, mono, plain, plural,
    rich, row, selectable_row, value_row,
};

/// The Backups page's key context, around the tabs and the page: B, R and
/// ⌘O anywhere on it.
pub const CONTEXT: &str = "OrreSettingsBackups";

gpui_kit::actions!(
    orre_settings_backups,
    [
        /// ↵ in the list: open the selected backup in its row.
        OpenBackup,
        /// B: Back up now.
        BackUpNow,
        /// R: Restore this backup… on the opened one.
        RestoreBackup,
        /// ⌘O: Restore from a file….
        RestoreFromFile,
    ]
);

/// The keys ⌘O is bound to, in GPUI's syntax.
pub const RESTORE_FROM_FILE_KEYS: &str = "secondary-o";

/// Binds the Backups page's keys. Call once.
pub fn bind(cx: &mut App) {
    // ↵ only where the list has focus: on a focused button it presses it.
    let list = format!("{CONTEXT} > {}", table::LIST_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("enter", OpenBackup, Some(&list)),
        KeyBinding::new("b", BackUpNow, Some(CONTEXT)),
        KeyBinding::new("r", RestoreBackup, Some(CONTEXT)),
    ]);
    // `KeyBinding::new` can't resolve `secondary-` (⌘ on macOS, Ctrl
    // elsewhere); `load` asks the platform, as the shell's shortcuts do.
    let context = std::rc::Rc::new(
        KeyBindingContextPredicate::parse(CONTEXT).expect("the key context parses"),
    );
    let open = KeyBinding::load(
        RESTORE_FROM_FILE_KEYS,
        Box::new(RestoreFromFile),
        Some(context),
        false,
        None,
        cx,
    )
    .expect("⌘O parses");
    cx.bind_keys([open]);
}

/// When a backup was taken, in a row: `10 Nov, 14:02`, with the year when
/// it isn't this one.
pub fn taken(row: &BackupRow, today: chrono::NaiveDate) -> String {
    use chrono::Datelike as _;
    if row.local.year() == today.year() {
        row.local.format("%-d %b, %H:%M").to_string()
    } else {
        row.local.format("%-d %b %Y, %H:%M").to_string()
    }
}

/// Why a backup was taken, as runs: "Before importing `monzo.csv`".
pub fn reason(detail: &Detail, muted: Rgba) -> Vec<table::Run> {
    match detail {
        Detail::Import { file: Some(file) } => vec![plain("Before importing "), mono(file.clone())],
        Detail::Import { file: None } => vec![plain("Before an import")],
        Detail::Manual => vec![plain("Backed up by you")],
        Detail::Migration {
            from: Some(from),
            to: Some(to),
        } if from != to => vec![
            plain("Before updating Orre"),
            plain(format!(" · schema {from} → {to}")).color(muted),
        ],
        Detail::Migration { .. } => vec![plain("Before updating Orre")],
        Detail::Restore => vec![plain("Before restoring a backup")],
    }
}

/// The tab's name, and the retention caption in the toolbar.
pub const TITLE: &str = "Backups";
pub const CAPTION: &str =
    "Orre keeps the last 10, one a month for a year, and every one you take until you delete it.";

/// The footer lane's line while nothing has happened: "14 backups, 61.9 MB
/// in all. They stay on this computer and are full copies of your books."
/// `None` with no backups.
///
/// It counts the rows the groups show, Recent and One a month: a backup
/// rotation deletes next ([`Kept::Not`]) is left out, as it is from the
/// list (Aris, Argus round on PR #76). Counting every file on disk instead
/// is this one filter.
pub fn total(rows: &[BackupRow]) -> Option<String> {
    let rows: Vec<&BackupRow> = rows.iter().filter(|row| row.kept != Kept::Not).collect();
    if rows.is_empty() {
        return None;
    }
    let size: u64 = rows.iter().map(|row| row.backup.size).sum();
    Some(format!(
        "{} {}, {} in all. They stay on this computer and are full copies of your books.",
        count(rows.len() as u64),
        plural(rows.len() as u64, "backup"),
        file_size(size)
    ))
}

/// The Delete backup confirm's title: "Delete the backup from 28 Nov
/// 2026, 16:35?", the year always, as the Restore title says it.
pub fn delete_title(taken: &str) -> String {
    format!("Delete the backup from {taken}?")
}

/// What the confirmation says (composed, R.12): the deletion is for good.
pub fn delete_note(reason: Reason) -> &'static str {
    if reason.is_automatic() {
        "The file is deleted for good, not moved to the trash, and can't be undone."
    } else {
        "You took this backup yourself, so Orre would keep it. The file is deleted for good, \
         not moved to the trash, and can't be undone."
    }
}

/// Under both sides of an opened backup, above Delete backup….
pub const DELETE_CAPTION: &str = "Everything in a backup stays on disk until it's deleted, \
                                  including what you've since deleted from Orre.";

/// The groups' titles.
pub const RECENT: &str = "Recent";
pub const MONTHLY: &str = "One a month";

/// `rows` in their groups, Recent then One a month, by rotation's own rule
/// (`DESIGN.md` → "Backups and restore": "Recent holds the last 10
/// automatic backups and every one the user took; One a month the newest
/// automatic backup of each earlier month, for a year"). A backup rotation
/// deletes next ([`Kept::Not`]) is in neither.
pub fn groups(rows: &[BackupRow]) -> [(&'static str, Vec<&BackupRow>); 2] {
    let of = |kept: Kept| {
        rows.iter()
            .filter(move |row| row.kept == kept)
            .collect::<Vec<_>>()
    };
    [(RECENT, of(Kept::Recent)), (MONTHLY, of(Kept::Monthly))]
}

/// What the canvas says with no backups.
pub const NO_BACKUPS: &str = "No backups yet. Orre takes one before every import and update; \
                              Back up now takes one at any time.";

/// The heading of what restoring an opened backup would undo, and its
/// muted end: "Since this backup · restoring it undoes".
pub const SINCE: &str = "Since this backup";
pub const SINCE_UNDOES: &str = " · restoring it undoes";

/// What it says when nothing would be undone.
pub const NOTHING_SINCE: &str = "Nothing has been imported, changed in bulk or suggested since.";

/// The opened backup's caption above Restore this backup…, as the
/// Restore dialog's confirm says it.
pub const BACKED_UP_FIRST: &str = "Your books as they are now are backed up first.";

/// The line above Restore this backup…: that the books are backed up
/// first when it can be restored, that a newer Orre made it when it's from
/// one, nothing when it couldn't be read.
pub fn restore_note(row: &BackupRow, supported: SchemaVersion) -> Option<String> {
    let contents = row.contents?;
    Some(if contents.schema_version > supported {
        format!(
            "Made by a newer Orre (schema {}). Update Orre to restore it.",
            contents.schema_version
        )
    } else {
        BACKED_UP_FIRST.to_owned()
    })
}

/// Its buttons.
pub const RESTORE_THIS: &str = "Restore this backup…";
pub const SHOW_IN_FOLDER: &str = "Show in folder";
pub const SAVE_A_COPY: &str = "Save a copy…";
pub const DELETE: &str = "Delete backup…";
pub const RESTORE_FROM_FILE: &str = "Restore from a file…";
pub const BACK_UP_NOW: &str = "Back up now";

/// What an opened backup says when Orre couldn't read it (M3.16).
pub const UNREADABLE: &str = "Orre couldn't read this backup";

/// What it holds, its schema against this version's, and when it was
/// taken, when it could be read.
pub fn backup_rows(
    row: &BackupRow,
    supported: SchemaVersion,
) -> Vec<(&'static str, Vec<table::Run>)> {
    let muted = |text: String| plain(text).color(color::TEXT_MUTED);
    let mut rows = vec![(
        "Taken",
        vec![
            mono(row.local.format("%-d %b %Y, %H:%M").to_string()),
            muted(if row.backup.reason == Reason::Manual {
                " · by you".into()
            } else {
                " · automatic".into()
            }),
        ],
    )];
    if let Some(contents) = row.contents {
        rows.push((
            "Holds",
            vec![
                mono(count(contents.accounts)),
                plain(format!(" {} ", plural(contents.accounts, "account"))),
                muted("·".into()),
                plain(" "),
                mono(count(contents.rules)),
                plain(format!(" {} ", plural(contents.rules, "rule"))),
                muted("·".into()),
                plain(" settings"),
            ],
        ));
        rows.push((
            "Schema",
            vec![
                mono(contents.schema_version.to_string()),
                muted(match contents.schema_version.cmp(&supported) {
                    std::cmp::Ordering::Equal => " · same as this version".into(),
                    std::cmp::Ordering::Less => {
                        format!(" · updated to {supported} after restoring")
                    }
                    std::cmp::Ordering::Greater => {
                        format!(" · newer than this version's {supported}")
                    }
                }),
            ],
        ));
    }
    rows
}

/// What restoring would undo, line by line: its label and its count.
pub fn since_lines(since: &Since) -> Vec<(Vec<table::Run>, String)> {
    let mut lines: Vec<(Vec<table::Run>, String)> = since
        .imports
        .iter()
        .map(|import| {
            (
                vec![plain("Import of "), mono(import.file.clone())],
                format!("{} {}", count(import.rows), plural(import.rows, "row")),
            )
        })
        .collect();
    if since.edits > 0 {
        lines.push((vec![plain("Your edits")], count(since.edits)));
    }
    if since.manual > 0 {
        lines.push((
            vec![plain("Added")],
            format!(
                "{} {}",
                count(since.manual),
                plural(since.manual, "transaction")
            ),
        ));
    }
    if since.deleted_unknown {
        lines.push((vec![plain("Deleted")], "couldn't count".to_owned()));
    } else if since.deleted > 0 {
        lines.push((
            vec![plain("Deleted")],
            format!(
                "{}{} {}",
                at_least(since),
                count(since.deleted),
                plural(since.deleted, "transaction")
            ),
        ));
    }
    if since.suggestions > 0 {
        lines.push((vec![plain("Inbox suggestions")], count(since.suggestions)));
    }
    lines
}

/// The lines a restore adds under "Since this backup" on the backup it took
/// first (Rowling, SLI-71): "Upgraded · to this version of Orre" when the
/// backup was migrated, then "Access log · kept 1,234 newer entries" when
/// it kept any (none for 0, or when carrying them failed).
pub fn restore_lines(last: &super::LastRestore) -> Vec<(Vec<table::Run>, String)> {
    let mut lines = Vec::new();
    if last.migrated {
        lines.push((
            vec![plain("Upgraded")],
            "to this version of Orre".to_owned(),
        ));
    }
    if let Some(kept @ 1..) = last.log_kept {
        let entries = if kept == 1 { "entry" } else { "entries" };
        lines.push((
            vec![plain(super::log::TITLE)],
            format!("kept {} newer {entries}", count(kept as u64)),
        ));
    }
    lines
}

/// One line under "Since this backup": what, then how many in mono.
fn since_row(label: Vec<table::Run>, value: String) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(spacing::S2)
        .h(size::CONTROL_SM)
        .child(
            rich(typography::BODY, color::TEXT, label)
                .flex_1()
                .min_w_0(),
        )
        .child(
            div()
                .text_role(typography::MONO_VALUE)
                .text_color(color::TEXT_SECONDARY)
                .child(value),
        )
        .into_any_element()
}

/// "at least " when counting deletions stopped at its cap.
pub(super) fn at_least(since: &Since) -> &'static str {
    if since.deleted_at_least {
        "at least "
    } else {
        ""
    }
}

/// Whether this version can restore the backup.
pub fn readable(row: &BackupRow, supported: SchemaVersion) -> bool {
    row.contents
        .is_some_and(|contents| contents.schema_version <= supported)
}

/// The backup's file as the inspector shows it: its folder, then its name.
pub fn file_lines(row: &BackupRow) -> (String, String) {
    let shown = display_path(&row.backup.path);
    match shown.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name.to_owned()),
        None => (String::new(), shown.clone()),
    }
}

impl SettingsView {
    /// What the last restore did, on the backup it took first (SLI-71: the
    /// notification says only that it restored): [`restore_lines`]. Known
    /// for this session only.
    pub(super) fn restore_lines(&self, row: &BackupRow) -> Vec<(Vec<table::Run>, String)> {
        self.last_restore
            .as_ref()
            .filter(|last| last.pre_restore == row.backup.path)
            .map(restore_lines)
            .unwrap_or_default()
    }

    /// What restoring the selected backup would undo, once it's been read.
    pub(super) fn since_for(&self, row: &BackupRow) -> Option<&Since> {
        self.since
            .as_ref()
            .filter(|(path, _)| *path == row.backup.path)
            .map(|(_, since)| since)
    }

    fn backup_row(&self, row: &BackupRow, cx: &mut Context<Self>) -> AnyElement {
        let path = row.backup.path.clone();
        let opened = self.opened_backup.as_ref() == Some(&path);
        let selected = opened || self.selected_backup.as_ref() == Some(&path);
        let line = selectable_row(
            format!("backup-{}", row.backup.taken_at.timestamp_millis()),
            selected && !opened,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.list_focus.focus(window, cx);
            this.open_backup(path.clone(), cx)
        }))
        .child(
            cell(Some(size::COLUMN_ACCOUNT))
                .text_role(typography::MONO_VALUE)
                .text_color(color::TEXT_SECONDARY)
                .child(taken(row, self.clock.today)),
        )
        .child(cell(None).child(rich(
            typography::BODY,
            color::TEXT,
            reason(&row.detail, muted_for(selected)),
        )))
        .child(
            cell(Some(size::COLUMN_AMOUNT))
                .justify_end()
                .text_role(typography::MONO_AMOUNT)
                .text_color(color::TEXT)
                .child(
                    row.contents
                        .map_or_else(|| "—".to_owned(), |contents| count(contents.transactions)),
                ),
        )
        .child(
            cell(Some(size::COLUMN_AMOUNT))
                .justify_end()
                .text_role(typography::MONO_AMOUNT)
                .text_color(color::TEXT_SECONDARY)
                .child(file_size(row.backup.size)),
        )
        .test_support();
        if !opened {
            return line.into_any_element();
        }
        // Opened, as a Ledger row: the hover fill and the bar, around the
        // row and what it opens.
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(radius::MD)
            .bg(color::HOVER)
            .child(selection_bar())
            .child(line)
            .child(self.render_opened(row, cx))
            .into_any_element()
    }

    /// What an opened backup shows under its row.
    fn render_opened(&self, row: &BackupRow, cx: &mut Context<Self>) -> AnyElement {
        let supported = self.backups.supported;
        let mut since_rows: Vec<AnyElement> = match self.since_for(row) {
            Some(since) if since.is_empty() => vec![caption(NOTHING_SINCE).into_any_element()],
            Some(since) => since_lines(since)
                .into_iter()
                .map(|(label, value)| since_row(label, value))
                .collect(),
            None => Vec::new(),
        };
        since_rows.extend(
            self.restore_lines(row)
                .into_iter()
                .map(|(label, value)| since_row(label, value)),
        );
        let left = column()
            .child(rich(
                typography::SECTION_TITLE,
                color::TEXT,
                vec![plain(SINCE), plain(SINCE_UNDOES).color(color::TEXT_MUTED)],
            ))
            .children(since_rows)
            .children(restore_note(row, supported).map(|note| {
                div()
                    .text_role(typography::CAPTION)
                    .text_color(color::TEXT_SECONDARY)
                    .child(note)
            }))
            .child(
                div().flex().pt(spacing::S1).child(
                    Button::new("restore-backup", RESTORE_THIS)
                        .shortcut("R")
                        .with_surface(color::HOVER)
                        .disabled(!readable(row, supported))
                        .on_click(cx.listener(|this, _, _, cx| this.request_restore_selected(cx))),
                ),
            );

        let (dir, name) = file_lines(row);
        let reveal = row.backup.path.clone();
        let right = column()
            .when(row.contents.is_none(), |this| {
                this.child(caption(UNREADABLE))
            })
            .children(
                backup_rows(row, supported)
                    .into_iter()
                    .filter(|(label, _)| *label != "Taken")
                    .map(|(label, runs)| {
                        value_row(label, rich(typography::BODY, color::TEXT, runs))
                    }),
            )
            .child(value_row(
                "File",
                div()
                    .flex()
                    .flex_col()
                    .text_role(typography::MONO_VALUE)
                    .text_color(color::TEXT_SECONDARY)
                    .child(dir)
                    .child(name),
            ))
            .child(
                div()
                    .flex()
                    .gap(spacing::S2)
                    .child(
                        Button::new("backup-show-in-folder", SHOW_IN_FOLDER)
                            .with_surface(color::HOVER)
                            .on_click(cx.listener(move |this, _, _, cx| this.reveal(&reveal, cx))),
                    )
                    .child(
                        Button::new("backup-save-copy", SAVE_A_COPY)
                            .with_surface(color::HOVER)
                            .on_click(cx.listener(|this, _, _, cx| this.save_copy(cx))),
                    ),
            );

        div()
            .id("backup-opened")
            .flex()
            .flex_col()
            .gap(spacing::S3)
            .px(spacing::S2)
            .pt(spacing::S2)
            .pb(spacing::S3)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(spacing::S6)
                    .child(left)
                    .child(right),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(spacing::S3)
                    .pt(spacing::S3)
                    .border_t(size::HAIRLINE)
                    .border_color(color::HAIRLINE)
                    .child(caption(DELETE_CAPTION).flex_1().min_w_0())
                    .child(
                        Button::new("delete-backup", DELETE)
                            .with_surface(color::HOVER)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.request_delete_selected(cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_backups(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .py(spacing::S3)
            .px(spacing::S4)
            .border_b(size::HAIRLINE)
            .border_color(color::HAIRLINE)
            .child(caption(CAPTION).flex_1().min_w_0())
            .child(
                Button::new("restore-from-file", RESTORE_FROM_FILE)
                    .shortcut(
                        crate::ui::kbd::shortcut_label(
                            RESTORE_FROM_FILE_KEYS,
                            cx.platform_info().os,
                        )
                        .unwrap_or_default(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.restore_from_file(cx))),
            )
            .child(
                Button::new("back-up-now", BACK_UP_NOW)
                    .shortcut("B")
                    .disabled(self.backing_up)
                    .on_click(cx.listener(|this, _, _, cx| this.back_up_now(cx))),
            );

        let rows = self.backups.rows.clone();
        let mut groups: Vec<AnyElement> = Vec::new();
        for (index, (title, members)) in self::groups(&rows)
            .into_iter()
            .filter(|(_, members)| !members.is_empty())
            .enumerate()
        {
            let header = row().child(group_title(
                title,
                Some(members.len().to_string()),
                Some(size::COLUMN_ACCOUNT),
            ));
            let header = if index == 0 {
                header
                    .child(column_label("Reason", None, false))
                    .child(column_label(
                        "Transactions",
                        Some(size::COLUMN_AMOUNT),
                        true,
                    ))
                    .child(column_label("Size", Some(size::COLUMN_AMOUNT), true))
            } else {
                header
            };
            let lines: Vec<AnyElement> = members
                .into_iter()
                .map(|row| self.backup_row(row, cx))
                .collect();
            groups.push(
                group(index > 0)
                    .child(header)
                    .children(lines)
                    .into_any_element(),
            );
        }
        let empty = rows.is_empty() && self.backups_error.is_none();

        // B, R and ⌘O are bound around the tabs and this page
        // (`SettingsView::render`).
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(toolbar)
            .child(
                table::body("backups-body")
                    .track_scroll(&self.backups_scroll)
                    .key_context(table::LIST_CONTEXT)
                    .track_focus(&self.list_focus.clone().tab_stop(true))
                    .on_list_move(
                        &table::LIST_KEYS,
                        cx.listener(|this, to: &Move, _, cx| this.select_next(*to, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &OpenBackup, _, cx| this.open_selected_backup(cx)),
                    )
                    .when_some(self.backups_error.clone(), |this, error| {
                        this.child(
                            div()
                                .pt(spacing::S3)
                                .px(spacing::S2)
                                .text_role(typography::CAPTION)
                                .text_color(color::DANGER)
                                .child(error),
                        )
                    })
                    .when(empty, |this| {
                        this.child(
                            div()
                                .pt(spacing::S3)
                                .px(spacing::S2)
                                .child(caption(NO_BACKUPS)),
                        )
                    })
                    .children(groups),
            )
            .into_any_element()
    }
}

/// A side of an opened backup: its parts 8px apart, sharing the width.
fn column() -> gpui_kit::Div {
    div().flex().flex_col().flex_1().min_w_0().gap(spacing::S2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(runs: Vec<table::Run>) -> String {
        runs.iter().map(|run| format!("{run:?}")).collect()
    }

    /// Aris (Argus round on PR #76): the footer counts the rows the groups
    /// show; a backup rotation deletes next is in neither, nor the total.
    #[test]
    fn the_total_counts_only_the_rows_shown() {
        let mut rows = super::super::fixture::backups().rows;
        let shown = total(&rows);
        rows[12].kept = Kept::Not;
        let file_size_of =
            |rows: &[BackupRow]| file_size(rows.iter().map(|row| row.backup.size).sum::<u64>());
        let line = total(&rows).unwrap();
        assert_ne!(Some(&line), shown.as_ref());
        assert!(
            line.starts_with(&format!(
                "12 backups, {} in all.",
                file_size_of(&rows[..12])
            )),
            "{line}"
        );
        assert_eq!(groups(&rows).map(|(_, members)| members.len()), [10, 2]);
    }

    #[test]
    fn reasons_name_what_they_can() {
        assert!(
            text(reason(
                &Detail::Import {
                    file: Some("monzo-november.csv".into())
                },
                color::TEXT_MUTED
            ))
            .contains("monzo-november.csv")
        );
        assert!(
            text(reason(
                &Detail::Migration {
                    from: Some(6),
                    to: Some(7)
                },
                color::TEXT_MUTED
            ))
            .contains("schema 6 → 7")
        );
        assert!(
            !text(reason(
                &Detail::Migration {
                    from: Some(7),
                    to: Some(7)
                },
                color::TEXT_MUTED
            ))
            .contains("schema")
        );
        assert!(text(reason(&Detail::Manual, color::TEXT_MUTED)).contains("Backed up by you"));
    }

    /// The lines a restore adds on the backup it took first, as drawn and
    /// described (label, value).
    fn lines(migrated: bool, log_kept: Option<usize>) -> Vec<(String, String)> {
        restore_lines(&super::super::LastRestore {
            pre_restore: std::path::PathBuf::from("orre-20261128T173902.528Z-restore.db"),
            migrated,
            log_kept,
        })
        .into_iter()
        .map(|(label, value)| (table::Run::joined(&label), value))
        .collect()
    }

    fn line(label: &str, value: &str) -> (String, String) {
        (label.to_owned(), value.to_owned())
    }

    #[test]
    fn a_restore_says_what_the_access_log_kept() {
        for (kept, value) in [
            (1, "kept 1 newer entry"),
            (2, "kept 2 newer entries"),
            (999, "kept 999 newer entries"),
            (1_000, "kept 1,000 newer entries"),
            (1_234, "kept 1,234 newer entries"),
        ] {
            assert_eq!(lines(false, Some(kept)), [line("Access log", value)]);
        }
        assert_eq!(lines(false, Some(0)), [], "nothing kept, no line");
        assert_eq!(lines(false, None), [], "carrying failed, no line");
    }

    #[test]
    fn a_restore_says_it_upgraded_first() {
        let upgraded = line("Upgraded", "to this version of Orre");
        assert_eq!(lines(true, Some(0)), std::slice::from_ref(&upgraded));
        assert_eq!(
            lines(true, Some(3)),
            [upgraded, line("Access log", "kept 3 newer entries")]
        );
    }
}

//! SLI-162: Settings as a dialog. The opened backup, the footer and its
//! slot, the Delete confirm stacked over Settings, and Restore taking
//! Settings' place and giving it back on Backups.

use std::path::PathBuf;

use rusqlite::Connection;

use super::super::delete::DeleteBackupDialog;
use super::super::restore::{self, RestoreDialog, Stage};
use super::*;

/// Settings on Backups, with one backup taken by the user (opened) and one
/// automatic one a day older.
fn two_backups<'a>(
    cx: &'a mut TestAppContext,
    scratch: &Scratch,
) -> (
    Entity<ShellView>,
    Entity<SettingsView>,
    &'a mut VisualTestContext,
    backup::Backup,
    PathBuf,
) {
    let (shell, settings, cx) = open(cx, scratch);
    click("settings-backups", cx);
    click("back-up-now", cx);
    let manual = backup::list(&scratch.path).unwrap().remove(0);
    let automatic = backup::backups_dir(&scratch.path).join(backup::file_name(
        backup::Reason::Import,
        manual.taken_at - chrono::TimeDelta::days(1),
    ));
    std::fs::write(&automatic, "x").unwrap();
    // A tab change reads the backups again.
    click("settings-mcp", cx);
    click("settings-backups", cx);
    open_selected(&settings, cx);
    (shell, settings, cx, manual, automatic)
}

fn backups_body(shown: &SettingsDescription) -> &super::super::describe::BackupsDescription {
    match &shown.body {
        Body::Backups(body) => body,
        body => panic!("not Backups: {body:?}"),
    }
}

fn top<T: 'static>(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> Option<Entity<T>> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .dialog()
            .cloned()
            .and_then(|dialog| dialog.downcast::<T>().ok())
    })
}

fn settings_open(shell: &Entity<ShellView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| shell.read(cx).settings_open())
}

fn files(scratch: &Scratch) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = backup::list(&scratch.path)
        .unwrap()
        .into_iter()
        .map(|backup| backup.path)
        .collect();
    files.sort();
    files
}

fn taken(settings: &Entity<SettingsView>, path: &PathBuf, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        let view = settings.read(cx);
        backups::taken(view.backups().row(path).unwrap(), view.clock().today)
    })
}

// The opened backup -----------------------------------------------------------------

#[gpui_kit::test]
fn a_backup_opens_in_its_row_and_esc_closes_it_then_settings(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, manual, automatic) = two_backups(cx, &scratch);
    let opened =
        |cx: &mut VisualTestContext| cx.update(|_, cx| settings.read(cx).opened_backup().cloned());
    assert_eq!(opened(cx), Some(manual.path.clone()));

    // A click on another row opens that one instead.
    let row = cx.update(|_, cx| {
        let row = settings.read(cx).backups().row(&automatic).unwrap();
        format!("backup-{}", row.backup.taken_at.timestamp_millis())
    });
    click(&row, cx);
    assert_eq!(opened(cx), Some(automatic.clone()));
    let shown = describe(&shell, &settings, cx);
    let detail = shown.inspector.clone().expect("its detail");
    assert_eq!(detail.header.title, taken(&settings, &automatic, cx));
    assert_eq!(
        detail.sections.last().unwrap().actions,
        [button("Delete backup…", true)]
    );
    let opened_rows: Vec<bool> = backups_body(&shown)
        .groups
        .iter()
        .flat_map(|(_, rows)| rows.iter().map(|row| row.opened))
        .collect();
    assert_eq!(opened_rows.iter().filter(|opened| **opened).count(), 1);

    // Esc closes the row first, then Settings.
    press("escape", cx);
    assert_eq!(opened(cx), None);
    assert!(settings_open(&shell, cx));
    assert_eq!(describe(&shell, &settings, cx).inspector, None);
    // ↵ opens the selected one again; ↑ moves and closes it.
    press("enter", cx);
    assert_eq!(opened(cx), Some(automatic.clone()));
    press("up", cx);
    assert_eq!(opened(cx), None);
    assert_eq!(
        cx.update(|_, cx| settings.read(cx).selected_backup().cloned()),
        Some(manual.path.clone())
    );
    press("escape", cx);
    assert!(!settings_open(&shell, cx), "the second esc closes Settings");
}

#[gpui_kit::test]
fn b_backs_up_now_and_the_footer_says_so(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-backups", cx);
    let shown = describe(&shell, &settings, cx);
    assert_eq!(shown.notice, None);
    press("b", cx);
    cx.run_until_parked();
    redraw(cx);
    assert_eq!(backup::list(&scratch.path).unwrap().len(), 1);
    let shown = describe(&shell, &settings, cx);
    let notice = shown.notice.clone().expect("the footer's lane");
    assert!(
        notice.message.starts_with("Backed up 0 transactions · "),
        "{notice:?}"
    );
    let first = &backups_body(&shown).groups[0];
    assert_eq!(first.0, "Recent");
    let new = &first.1[0];
    assert_eq!(new.reason, "Backed up by you");
    assert!(new.selected && !new.opened, "selected, not opened");
    assert_eq!(shown.inspector, None, "nothing opened");
    // The lane goes with Settings.
    click("settings-done", cx);
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.open_settings(None, window, cx)));
    redraw(cx);
    assert_eq!(describe(&shell, &settings, cx).notice, None);
}

#[gpui_kit::test]
fn a_backup_from_a_newer_orre_cannot_be_restored(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-backups", cx);
    click("back-up-now", cx);
    let taken = backup::list(&scratch.path).unwrap().remove(0);
    let supported = Database::supported_schema_version();
    Connection::open(&taken.path)
        .unwrap()
        .execute(
            "INSERT INTO refinery_schema_history (version, name, applied_on, checksum) \
             VALUES (?1, 'from_the_future', '', '0')",
            [supported + 1],
        )
        .unwrap();
    click("settings-mcp", cx);
    click("settings-backups", cx);
    cx.update(|_, cx| settings.update(cx, |view, cx| view.open_backup(taken.path.clone(), cx)));
    redraw(cx);
    let detail = describe(&shell, &settings, cx).inspector.expect("opened");
    let restore = detail
        .sections
        .iter()
        .flat_map(|section| section.actions.iter())
        .find(|action| action.label == "Restore this backup…")
        .expect("the button");
    assert!(!restore.enabled);
    // Where a restorable one says its books are backed up first.
    let lines: Vec<&str> = detail.sections[0]
        .rows
        .iter()
        .map(|(_, value)| value.as_str())
        .collect();
    let newer = format!(
        "Made by a newer Orre (schema {}). Update Orre to restore it.",
        supported + 1
    );
    assert!(lines.contains(&newer.as_str()), "{lines:?}");
    assert!(!lines.contains(&backups::BACKED_UP_FIRST), "{lines:?}");
    press("r", cx);
    assert!(top::<RestoreDialog>(&shell, cx).is_none(), "R does nothing");
}

// The footer slot --------------------------------------------------------------------

/// A window drawing the footer's right side with or without an element.
struct Footer(bool);

impl Render for Footer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let element = self.0.then(|| {
            gpui_kit::div()
                .id("page-element")
                .child("Element")
                .test_support()
                .into_any_element()
        });
        super::super::footer_actions(element, crate::ui::button::Button::new("done", "Done"))
    }
}

#[gpui_kit::test]
fn the_footer_slot_holds_a_pages_one_element_or_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::component::install(cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Footer(false));
    redraw(cx);
    assert!(!shows(FOOTER_SLOT, cx), "no element: no slot");
    assert!(shows("done", cx));

    let (_, cx) = cx.add_window_view(|_, _| Footer(true));
    redraw(cx);
    assert!(shows(FOOTER_SLOT, cx));
    assert!(shows("page-element", cx));
}

#[gpui_kit::test]
fn only_mcp_fills_the_footer_slot_with_the_kill_switch(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_shell, _settings, cx) = open(cx, &scratch);
    for (tab, mcp) in [
        ("settings-mcp", true),
        ("settings-log", true),
        ("settings-backups", false),
        ("settings-month-start", false),
    ] {
        click(tab, cx);
        assert_eq!(shows(FOOTER_SLOT, cx), mcp, "{tab}");
        assert_eq!(shows(clients::KILL_SWITCH, cx), mcp, "{tab}");
        assert!(shows("settings-done", cx), "{tab}");
    }
}

// Delete backup ----------------------------------------------------------------------

#[gpui_kit::test]
fn the_delete_confirm_stacks_over_settings_and_cancel_deletes_nothing(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, manual, _) = two_backups(cx, &scratch);
    let before = files(&scratch);

    click("delete-backup", cx);
    let delete = top::<DeleteBackupDialog>(&shell, cx).expect("the confirm on top");
    assert!(settings_open(&shell, cx), "Settings stays under it");
    assert!(cx.update(|window, cx| delete.read(cx).cancel_focused(window)));
    let dialog = describe(&shell, &settings, cx).dialog.expect("described");
    // With the year, as every dialog says it, though the row leaves it out.
    let local = cx.update(|_, cx| settings.read(cx).backups().row(&manual.path).unwrap().local);
    assert_eq!(
        dialog.title,
        format!(
            "Delete the backup from {}?",
            local.format("%-d %b %Y, %H:%M")
        )
    );
    assert!(!taken(&settings, &manual.path, cx).contains(&local.format("%Y").to_string()));
    assert_eq!(
        dialog.fields,
        [(
            "subtitle".to_owned(),
            "You took this backup yourself, so Orre would keep it. The file is deleted for \
             good, not moved to the trash, and can't be undone."
                .to_owned()
        )]
    );
    assert_eq!(
        dialog.actions,
        [button("Cancel", true), button("Delete backup", true)]
    );

    // Esc closes the confirm only.
    press("escape", cx);
    assert!(top::<DeleteBackupDialog>(&shell, cx).is_none());
    assert!(settings_open(&shell, cx));
    assert_eq!(files(&scratch), before);

    click("delete-backup", cx);
    click("delete-backup-cancel", cx);
    assert!(top::<DeleteBackupDialog>(&shell, cx).is_none());
    assert!(settings_open(&shell, cx));
    assert_eq!(files(&scratch), before);
}

#[gpui_kit::test]
fn deleting_removes_exactly_that_file(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, _manual, automatic) = two_backups(cx, &scratch);
    cx.update(|_, cx| settings.update(cx, |view, cx| view.open_backup(automatic.clone(), cx)));
    redraw(cx);
    click("delete-backup", cx);
    let dialog = describe(&shell, &settings, cx).dialog.expect("the confirm");
    assert_eq!(
        dialog.fields,
        [(
            "subtitle".to_owned(),
            "The file is deleted for good, not moved to the trash, and can't be undone.".to_owned()
        )],
        "an automatic backup's subtitle"
    );
    let mut expected = files(&scratch);
    expected.retain(|path| path != &automatic);
    click("delete-backup-confirm", cx);
    assert_eq!(files(&scratch), expected);
    assert!(settings_open(&shell, cx), "back on Settings");
    let shown = describe(&shell, &settings, cx);
    assert!(
        shown
            .notice
            .is_some_and(|notice| notice.message.starts_with("Deleted the backup · ")),
    );
}

#[gpui_kit::test]
fn a_deletion_that_fails_says_why_and_stays_open(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, _manual, automatic) = two_backups(cx, &scratch);
    cx.update(|_, cx| settings.update(cx, |view, cx| view.open_backup(automatic.clone(), cx)));
    redraw(cx);
    click("delete-backup", cx);
    // Gone before the confirm: deleting it fails.
    std::fs::remove_file(&automatic).unwrap();
    click("delete-backup-confirm", cx);
    let dialog = describe(&shell, &settings, cx).dialog.expect("still open");
    assert!(dialog.error.is_some(), "{dialog:?}");
    assert!(top::<DeleteBackupDialog>(&shell, cx).is_some());
}

// Restore ----------------------------------------------------------------------------

#[gpui_kit::test]
fn restore_takes_settings_place_and_gives_it_back_on_backups(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-backups", cx);
    click("back-up-now", cx);
    open_selected(&settings, cx);
    // A change after the backup, which restoring takes back.
    mcp_client::remove(&mut scratch.db(), &name("claude-code")).unwrap();

    // Asked for without letting the checks run, to see them waiting.
    cx.update(|_, cx| settings.update(cx, |view, cx| view.request_restore_selected(cx)));
    let dialog = top::<RestoreDialog>(&shell, cx).expect("Restore on top");
    assert!(!settings_open(&shell, cx), "it took Settings' place");
    // Checking: the three rows are there, Cancel has focus.
    cx.update(|window, cx| {
        let dialog = dialog.read(cx);
        assert_eq!(dialog.stage(), &Stage::Checking);
        assert_eq!(dialog.footer_caption(), Some(restore::CHECKING));
        assert_eq!(
            dialog.pending_rows(),
            [
                (restore::PENDING_CHECKS[0], restore::CHECKING_ROW),
                (restore::PENDING_CHECKS[1], restore::NOT_CHECKED),
                (restore::PENDING_CHECKS[2], restore::NOT_CHECKED),
            ]
        );
        assert_eq!(dialog.focused(window), (true, false));
    });
    cx.run_until_parked();
    redraw(cx);
    // Checked: Restore has focus.
    cx.update(|window, cx| {
        let dialog = dialog.read(cx);
        assert!(dialog.can_restore());
        assert_eq!(dialog.footer_caption(), Some(restore::NOTHING_CHANGES));
        assert_eq!(dialog.focused(window), (false, true));
    });
    let checks: Vec<String> = describe(&shell, &settings, cx)
        .dialog
        .unwrap()
        .fields
        .into_iter()
        .filter_map(|(label, _)| label.strip_prefix("check: ").map(str::to_owned))
        .collect();
    assert_eq!(checks, restore::PENDING_CHECKS, "the rows it waited with");

    click("restore-confirm", cx);
    cx.run_until_parked();
    redraw(cx);
    assert!(settings_open(&shell, cx), "Settings is back");
    assert_eq!(
        cx.update(|_, cx| settings.read(cx).section()),
        super::super::Section::Backups
    );
    let shown = describe(&shell, &settings, cx);
    let notice = shown.notice.clone().expect("the report in the footer");
    assert!(
        notice.message.starts_with("Restored the backup"),
        "{notice:?}"
    );
    assert!(notice.message.ends_with("AI clients are off"), "{notice:?}");
    assert_eq!(
        notice.actions,
        [button("Open MCP", true), button("Show in folder", true)]
    );
    assert_eq!(
        backups_body(&shown).groups[0].1[0].reason,
        "Before restoring a backup",
        "first in Recent"
    );
    assert_eq!(scratch.access("claude-code"), ClientAccess::Revoked);
    assert!(
        cx.update(|_, cx| settings.read(cx).ai().enabled()) == 0,
        "every client is off"
    );
}

#[gpui_kit::test]
fn cancelling_a_restore_while_checking_or_at_confirm_writes_nothing(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-backups", cx);
    click("back-up-now", cx);
    open_selected(&settings, cx);
    mcp_client::remove(&mut scratch.db(), &name("claude-code")).unwrap();
    let before = files(&scratch);

    // While checking.
    click("restore-backup", cx);
    click("restore-cancel", cx);
    cx.run_until_parked();
    assert!(settings_open(&shell, cx));
    // At the confirm, with esc.
    click("restore-backup", cx);
    cx.run_until_parked();
    redraw(cx);
    assert!(
        top::<RestoreDialog>(&shell, cx)
            .is_some_and(|dialog| cx.update(|_, cx| dialog.read(cx).can_restore()))
    );
    press("escape", cx);
    cx.run_until_parked();
    assert!(settings_open(&shell, cx));

    assert_eq!(files(&scratch), before, "no backup taken");
    assert_eq!(
        scratch.access("claude-code"),
        ClientAccess::Unknown,
        "nothing restored"
    );
    assert!(
        describe(&shell, &settings, cx)
            .notice
            .is_some_and(|notice| notice.message.starts_with("Backed up")),
        "the footer still says what Back up now did"
    );
}

// The line above Restore this backup… -----------------------------------------------

#[gpui_kit::test]
fn the_line_above_restore_says_its_books_are_backed_up_only_when_it_can_restore(
    cx: &mut TestAppContext,
) {
    let scratch = Scratch::new();
    let (shell, settings, cx, _manual, automatic) = two_backups(cx, &scratch);
    let lines = |cx: &mut VisualTestContext| -> Vec<String> {
        let detail = describe(&shell, &settings, cx).inspector.expect("opened");
        detail.sections[0]
            .rows
            .iter()
            .map(|(_, value)| value.clone())
            .collect()
    };
    assert!(
        lines(cx).contains(&backups::BACKED_UP_FIRST.to_owned()),
        "restorable"
    );

    // One Orre couldn't read: no line.
    cx.update(|_, cx| settings.update(cx, |view, cx| view.open_backup(automatic.clone(), cx)));
    redraw(cx);
    let unreadable = lines(cx);
    assert!(
        !unreadable.iter().any(
            |line| line == backups::BACKED_UP_FIRST || line.starts_with("Made by a newer Orre")
        ),
        "{unreadable:?}"
    );
}

// Opening Settings on a section ------------------------------------------------------

#[gpui_kit::test]
fn opening_settings_on_clients_lands_there_with_focus_and_writes_nothing(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    // Last on Month start, whose focus is the tabs, then closed.
    click("settings-month-start", cx);
    click("settings-done", cx);
    // The switch off: unset reads as on, so a write of "on" would show.
    setting::set_mcp_enabled(&mut scratch.db(), false).unwrap();
    let rows = || {
        let db = Connection::open(&scratch.path).unwrap();
        let settings: Vec<(String, String)> = db
            .prepare("SELECT key, value FROM setting ORDER BY key")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let clients: Vec<(String, i64, String)> = db
            .prepare("SELECT name, enabled, access_level FROM mcp_client ORDER BY name")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        (settings, clients)
    };
    let before = rows();
    assert!(
        !setting::mcp_enabled(&scratch.db().reader().unwrap()).unwrap(),
        "seeded off"
    );

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_settings(Some(super::super::Section::Clients), window, cx)
        })
    });
    redraw(cx);
    assert!(settings_open(&shell, cx));
    assert_eq!(
        cx.update(|_, cx| settings.read(cx).section()),
        super::super::Section::Clients
    );
    assert_eq!(selected_tab(&describe(&shell, &settings, cx)), "MCP");
    assert!(
        cx.update(|window, cx| settings.read(cx).list_focus.is_focused(window)),
        "focus on the requested page's list, not the last page's"
    );
    assert_eq!(rows(), before, "no setting or client is written");
}

/// The AI item (and SLI-160's sidebar line) opens Settings on MCP with
/// focus on the footer switch, never flipping it; ⌘, keeps the list's.
#[gpui_kit::test]
fn the_ai_item_opens_mcp_with_focus_on_the_footer_switch(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    let ai_on = || setting::mcp_enabled(&scratch.db().reader().unwrap()).unwrap();
    // Off, so the status bar shows "AI access off".
    click(clients::KILL_SWITCH, cx);
    click("settings-backups", cx);
    click("settings-done", cx);
    assert!(!settings_open(&shell, cx));
    let before = ai_on();
    assert!(!before);

    click("status-ai-access", cx);
    assert!(settings_open(&shell, cx));
    assert_eq!(
        cx.update(|_, cx| settings.read(cx).section()),
        super::super::Section::Clients
    );
    assert!(
        cx.update(|window, cx| settings.read(cx).kill_switch_focus.is_focused(window)),
        "focus on the footer switch"
    );
    assert_eq!(ai_on(), before, "opening never flips the switch");
    press("space", cx);
    assert_ne!(ai_on(), before, "Space flips the focused switch");
}

// Restore's states --------------------------------------------------------------------

/// Settings on Backups with a backup opened and the Restore dialog on top,
/// its checks passed.
fn restore_checked<'a>(
    cx: &'a mut TestAppContext,
    scratch: &Scratch,
) -> (
    Entity<ShellView>,
    Entity<SettingsView>,
    &'a mut VisualTestContext,
    Entity<RestoreDialog>,
) {
    let (shell, settings, cx) = open(cx, scratch);
    click("settings-backups", cx);
    click("back-up-now", cx);
    open_selected(&settings, cx);
    click("restore-backup", cx);
    cx.run_until_parked();
    redraw(cx);
    let dialog = top::<RestoreDialog>(&shell, cx).expect("Restore on top");
    assert!(cx.update(|_, cx| dialog.read(cx).can_restore()));
    (shell, settings, cx, dialog)
}

#[gpui_kit::test]
fn while_restoring_nothing_closes_it_and_settings_cannot_open(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, dialog) = restore_checked(cx, &scratch);
    // Restoring, without letting the restore run yet.
    cx.update(|_, cx| dialog.update(cx, |dialog, cx| dialog.restore(cx)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let restoring = |cx: &mut VisualTestContext| {
        top::<RestoreDialog>(&shell, cx)
            .is_some_and(|top| cx.update(|_, cx| top.read(cx).stage() == &Stage::Restoring))
    };
    assert!(restoring(cx));

    // Without parking, so the restore doesn't run meanwhile.
    let now = |action: &dyn Fn(&mut gpui_kit::Window, &mut gpui_kit::App),
               cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            action(window, cx);
            window.draw(cx).clear(cx);
        })
    };
    let id = |id: &str| gpui_kit::ElementId::from(gpui_kit::SharedString::from(id.to_owned()));
    now(&|window, cx| window.press("escape", cx), cx);
    assert!(restoring(cx), "esc is ignored");
    now(
        &|window, cx| window.click(id(crate::ui::dialog::CLOSE_ID), cx),
        cx,
    );
    assert!(restoring(cx), "× is ignored");
    now(&|window, cx| window.click(id("restore-cancel"), cx), cx);
    assert!(restoring(cx), "Cancel is ignored");
    // Nor does the shell's own close_dialog take it down mid-restore.
    now(
        &|window, cx| shell.update(cx, |shell, cx| shell.close_dialog(window, cx)),
        cx,
    );
    assert!(restoring(cx), "close_dialog is ignored");

    // Settings can't open over it: not by ⌘, or the sidebar's item, nor
    // on a section, as the AI row asks.
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_settings(Some(super::super::Section::Clients), window, cx);
            shell.open_settings(None, window, cx);
        })
    });
    assert!(restoring(cx), "Settings stays closed");
    assert!(!settings_open(&shell, cx));

    // Then it finishes, and Settings comes back.
    cx.run_until_parked();
    redraw(cx);
    assert!(settings_open(&shell, cx));
    assert!(
        describe(&shell, &settings, cx)
            .notice
            .is_some_and(|notice| notice.message.starts_with("Restored the backup"))
    );
}

#[gpui_kit::test]
fn a_failed_restore_stays_open_then_closes_back_to_settings(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, dialog) = restore_checked(cx, &scratch);
    // The file goes after its checks passed: restoring it fails.
    let path = cx.update(|_, cx| settings.read(cx).opened_backup().cloned().unwrap());
    std::fs::remove_file(&path).unwrap();
    click("restore-confirm", cx);
    cx.run_until_parked();
    redraw(cx);
    assert!(
        top::<RestoreDialog>(&shell, cx).is_some(),
        "the failure stays in the dialog"
    );
    assert_ne!(
        cx.update(|_, cx| dialog.read(cx).stage().clone()),
        Stage::Restoring
    );
    assert!(!settings_open(&shell, cx));

    click("restore-cancel", cx);
    assert!(settings_open(&shell, cx), "back to Settings");
}

/// Focus the user moved while the checks ran stays where they put it: only
/// Cancel's focus passes to Restore (a held ↵ can't land on Restore).
#[gpui_kit::test]
fn when_the_checks_pass_focus_moved_away_from_cancel_stays_put(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    click("settings-backups", cx);
    click("back-up-now", cx);
    open_selected(&settings, cx);
    // Checking, without letting the checks run.
    cx.update(|_, cx| settings.update(cx, |view, cx| view.request_restore_selected(cx)));
    let dialog = top::<RestoreDialog>(&shell, cx).expect("Restore on top");
    let elsewhere = cx.update(|window, cx| {
        assert_eq!(dialog.read(cx).focused(window), (true, false));
        let elsewhere = cx.focus_handle();
        elsewhere.focus(window, cx);
        elsewhere
    });

    cx.run_until_parked();
    cx.update(|window, cx| {
        let dialog = dialog.read(cx);
        assert!(dialog.can_restore(), "the checks passed");
        assert_eq!(
            dialog.focused(window),
            (false, false),
            "Restore didn't take it"
        );
        assert!(elsewhere.is_focused(window));
    });
}

// File names the user typed -------------------------------------------------------------

/// The name of a file the user saved to reaches the lane escaped and
/// capped, as a chosen file's does: a bidi override or a control character
/// can't reorder or hide the line (Save a copy and Export share this).
#[gpui_kit::test]
fn a_saved_files_name_is_escaped_in_the_footer(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    let name = "books\u{202E}vsc.exe\u{7}.csv";
    let path = scratch.path.with_file_name(name);
    cx.update(|_, cx| settings.update(cx, |view, cx| view.exported(3, path, cx)));
    redraw(cx);
    let message = describe(&shell, &settings, cx)
        .notice
        .expect("the lane says it")
        .message;
    assert!(
        message.contains(&restore::refusal::file_title(name)),
        "{message:?}"
    );
    assert!(message.contains("\\u{"), "escaped: {message:?}");
    assert!(
        !message.contains('\u{202E}') && !message.contains('\u{7}'),
        "{message:?}"
    );
}

// Enter on a dialog's focused button ------------------------------------------------

/// When the checks pass Restore has focus, and Enter presses it, as Space
/// and a click do: the restore runs and Settings comes back on Backups with
/// the report.
#[gpui_kit::test]
fn enter_on_the_focused_restore_button_restores(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, dialog) = restore_checked(cx, &scratch);
    assert_eq!(
        cx.update(|window, cx| dialog.read(cx).focused(window)),
        (false, true),
        "Restore has focus"
    );

    press("enter", cx);
    assert!(
        top::<RestoreDialog>(&shell, cx).is_none(),
        "Enter pressed Restore"
    );
    assert!(settings_open(&shell, cx));
    assert!(
        describe(&shell, &settings, cx)
            .notice
            .is_some_and(|notice| notice.message.starts_with("Restored the backup"))
    );
}

/// Enter on the Delete confirm's focused Cancel cancels, once: the confirm
/// closes, Settings stays, and no file goes.
#[gpui_kit::test]
fn enter_on_the_delete_confirms_cancel_cancels_once(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, _settings, cx, _, _) = two_backups(cx, &scratch);
    let before = files(&scratch);
    click("delete-backup", cx);
    let delete = top::<DeleteBackupDialog>(&shell, cx).expect("the confirm on top");
    assert!(cx.update(|window, cx| delete.read(cx).cancel_focused(window)));

    press("enter", cx);
    assert!(
        top::<DeleteBackupDialog>(&shell, cx).is_none(),
        "Enter pressed Cancel"
    );
    assert!(settings_open(&shell, cx), "only the confirm closed");
    assert_eq!(files(&scratch), before, "nothing deleted");
}

// Recent and One a month ------------------------------------------------------------

/// Settings lists the last ten automatic backups under Recent and only the
/// newest automatic backup of each earlier month under One a month. Of two
/// from last month only the newer is listed, and one from 2024 isn't; the
/// footer's total counts the rows shown, so neither of those is in it.
#[gpui_kit::test]
fn one_a_month_lists_only_each_earlier_months_newest_backup(cx: &mut TestAppContext) {
    use chrono::{TimeZone as _, Utc};
    // Mid-month, so the groups don't hang on the date the test runs.
    let now = Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap();
    super::super::store::FIXED_NOW.with(|fixed| {
        fixed.set(Some(super::super::data::Clock {
            now,
            today: now.date_naive(),
        }))
    });
    // Puts the real clock back when the test ends, even on a failed assert,
    // so it doesn't leak into the next test on this thread.
    struct RealClock;
    impl Drop for RealClock {
        fn drop(&mut self) {
            super::super::store::FIXED_NOW.with(|fixed| fixed.set(None));
        }
    }
    let _real_clock = RealClock;
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    let dir = backup::backups_dir(&scratch.path);
    std::fs::create_dir_all(&dir).unwrap();
    let plant = |reason: backup::Reason, at: chrono::DateTime<Utc>| {
        let path = dir.join(backup::file_name(reason, at));
        std::fs::write(&path, "x").unwrap();
        path
    };
    for second in 1..=10 {
        plant(
            backup::Reason::Import,
            now - chrono::TimeDelta::seconds(second),
        );
    }
    let last_month = |day| Utc.with_ymd_and_hms(2026, 11, day, 9, 0, 0).unwrap();
    let newer = plant(backup::Reason::Import, last_month(15));
    plant(backup::Reason::Import, last_month(2));
    plant(
        backup::Reason::Import,
        Utc.with_ymd_and_hms(2024, 1, 15, 9, 0, 0).unwrap(),
    );
    // A tab change reads the backups again.
    click("settings-mcp", cx);
    click("settings-backups", cx);

    let shown = describe(&shell, &settings, cx);
    let body = backups_body(&shown);
    let sizes: Vec<(&str, usize)> = body
        .groups
        .iter()
        .map(|(title, rows)| (*title, rows.len()))
        .collect();
    assert_eq!(sizes, [("Recent", 10), ("One a month", 1)]);
    assert_eq!(body.groups[1].1[0].taken, taken(&settings, &newer, cx));
    assert!(
        body.total
            .as_deref()
            .is_some_and(|total| total.starts_with("11 backups, ")),
        "the footer counts the 11 rows shown, not the 13 files: {:?}",
        body.total
    );
}

// Focus when a dialog over Settings closes (SLI-182) -----------------------------------

/// Settings reopened from the sidebar's Settings row, so that row is what
/// its closing gives focus back to.
fn from_the_settings_row(shell: &Entity<ShellView>, cx: &mut VisualTestContext) {
    click("settings-done", cx);
    assert!(!settings_open(shell, cx));
    click("nav-settings", cx);
    assert!(settings_open(shell, cx));
}

/// Whether focus is on the sidebar's Settings row.
fn on_the_settings_row(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find("nav-settings").focused()) == Some(true)
}

/// Settings is open with focus on its tab row: not its list, not the
/// window root, not the sidebar.
fn assert_on_the_tab_row(
    shell: &Entity<ShellView>,
    settings: &Entity<SettingsView>,
    cx: &mut VisualTestContext,
) {
    assert!(settings_open(shell, cx), "Settings is back");
    cx.update(|window, cx| {
        let view = settings.read(cx);
        assert!(view.tabs_are_focused(window), "focus on the tab row");
        assert!(!view.list_is_focused(window), "not the section's list");
    });
    assert!(!on_the_settings_row(cx));
}

#[gpui_kit::test]
fn closing_the_stacked_delete_confirm_keeps_settings_and_its_focus(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx, _manual, _automatic) = two_backups(cx, &scratch);
    click("delete-backup", cx);
    assert!(top::<DeleteBackupDialog>(&shell, cx).is_some());
    press("escape", cx);
    assert!(top::<DeleteBackupDialog>(&shell, cx).is_none());
    assert!(settings_open(&shell, cx));
    assert!(cx.update(|window, cx| settings.read(cx).list_is_focused(window)));
    assert!(!on_the_settings_row(cx));
}

#[gpui_kit::test]
fn closing_the_stacked_add_a_client_returns_focus_to_add_a_client(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("add-client", cx);
    assert!(top::<super::super::enable::EnableDialog>(&shell, cx).is_some());
    press("escape", cx);
    assert!(top::<super::super::enable::EnableDialog>(&shell, cx).is_none());
    assert!(settings_open(&shell, cx));
    assert!(cx.update(|window, cx| settings.read(cx).add_client_focus.is_focused(window)));
    assert!(!on_the_settings_row(cx));
}

#[gpui_kit::test]
fn closing_the_stacked_setup_dialog_keeps_settings_and_its_focus(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("client-menu-claude-code", cx);
    click("option-show-setup", cx);
    assert!(top::<super::super::setup::SetupDialog>(&shell, cx).is_some());
    press("escape", cx);
    assert!(top::<super::super::setup::SetupDialog>(&shell, cx).is_none());
    assert!(settings_open(&shell, cx));
    assert!(cx.update(|window, cx| settings.read(cx).list_is_focused(window)));
    assert!(!on_the_settings_row(cx));
}

/// Export has no page, so the section stays the one Settings was on.
#[gpui_kit::test]
fn closing_export_returns_focus_to_the_tab_row(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("settings-export", cx);
    assert!(top::<super::super::export::ExportDialog>(&shell, cx).is_some());
    assert!(!settings_open(&shell, cx), "it took Settings' place");
    press("escape", cx);
    assert_on_the_tab_row(&shell, &settings, cx);
    assert_eq!(
        cx.update(|_, cx| settings.read(cx).section()),
        super::super::Section::Clients,
        "the section Settings was on"
    );
}

#[gpui_kit::test]
fn closing_restore_returns_focus_to_the_tab_row(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("settings-backups", cx);
    click("back-up-now", cx);
    open_selected(&settings, cx);
    click("restore-backup", cx);
    cx.run_until_parked();
    redraw(cx);
    assert!(top::<RestoreDialog>(&shell, cx).is_some());
    press("escape", cx);
    cx.run_until_parked();
    assert_on_the_tab_row(&shell, &settings, cx);
    assert_eq!(selected_tab(&describe(&shell, &settings, cx)), "Backups");
}

#[gpui_kit::test]
fn closing_restore_from_file_returns_focus_to_the_tab_row(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("settings-backups", cx);
    click("back-up-now", cx);
    let file = backup::list(&scratch.path).unwrap().remove(0).path;
    // As the system's open dialog would answer "Restore from a file…".
    cx.update(|_, cx| {
        settings.update(cx, |_, cx| {
            cx.emit(super::super::SettingsEvent::RestoreRequested(
                super::super::RestoreTarget::chosen(file),
            ))
        })
    });
    redraw(cx);
    assert!(top::<RestoreDialog>(&shell, cx).is_some());
    click("restore-cancel", cx);
    cx.run_until_parked();
    assert_on_the_tab_row(&shell, &settings, cx);
    assert_eq!(selected_tab(&describe(&shell, &settings, cx)), "Backups");
}

#[gpui_kit::test]
fn closing_enable_returns_focus_to_the_tab_row(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("enable-my-agent", cx);
    assert!(top::<super::super::enable::EnableDialog>(&shell, cx).is_some());
    assert!(!settings_open(&shell, cx), "it took Settings' place");
    press("escape", cx);
    assert_on_the_tab_row(&shell, &settings, cx);
    assert_eq!(selected_tab(&describe(&shell, &settings, cx)), "MCP");
}

#[gpui_kit::test]
fn closing_remove_returns_focus_to_the_tab_row(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, cx) = open(cx, &scratch);
    from_the_settings_row(&shell, cx);
    click("client-menu-claude-code", cx);
    click("option-remove-client", cx);
    assert!(top::<super::super::remove::RemoveDialog>(&shell, cx).is_some());
    click("remove-cancel", cx);
    assert_on_the_tab_row(&shell, &settings, cx);
    assert_eq!(selected_tab(&describe(&shell, &settings, cx)), "MCP");
}

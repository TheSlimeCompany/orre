//! SLI-200: Export's two options are 0.2 checkboxes, keeping their ids and
//! what they set, and a problem shows in the footer's caption lane in place
//! of "Saved where you choose.", never in the body.

use gpui_kit::Role;

use super::*;

/// Export open from Settings, with its dialog.
fn open_export<'a>(
    cx: &'a mut TestAppContext,
    scratch: &Scratch,
) -> (
    Entity<ShellView>,
    Entity<SettingsView>,
    Entity<export::ExportDialog>,
    &'a mut VisualTestContext,
) {
    let (shell, settings, cx) = open(cx, scratch);
    click("settings-export", cx);
    let dialog = cx
        .update(|_, cx| {
            shell
                .read(cx)
                .dialog()
                .cloned()
                .and_then(|dialog| dialog.downcast::<export::ExportDialog>().ok())
        })
        .expect("the export dialog is open");
    (shell, settings, dialog, cx)
}

/// `id`'s role and checked state, as assistive tech reads them.
fn checkbox(id: &'static str, cx: &mut VisualTestContext) -> (Option<Role>, Option<bool>) {
    cx.update(|window, _| {
        let element = window.find(id);
        (element.role(), element.checked())
    })
}

fn includes(dialog: &Entity<export::ExportDialog>, cx: &mut VisualTestContext) -> (bool, bool) {
    let options = cx.update(|_, cx| dialog.update(cx, |dialog, cx| dialog.options(cx)).unwrap());
    assert_eq!(options.include_notes, options.include_private_tags);
    (options.include_excluded, options.include_notes)
}

#[gpui_kit::test]
fn the_export_options_are_checkboxes_that_set_the_options(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_, _, dialog, cx) = open_export(cx, &scratch);
    let checkbox_role = Some(Role::CheckBox);

    assert_eq!(
        checkbox("export-excluded", cx),
        (checkbox_role, Some(false))
    );
    assert_eq!(checkbox("export-notes", cx), (checkbox_role, Some(true)));
    assert_eq!(includes(&dialog, cx), (false, true));

    click("export-excluded", cx);
    click("export-notes", cx);
    assert_eq!(checkbox("export-excluded", cx), (checkbox_role, Some(true)));
    assert_eq!(checkbox("export-notes", cx), (checkbox_role, Some(false)));
    assert_eq!(includes(&dialog, cx), (true, false));
}

/// Tabbed to, Space switches an option once.
#[gpui_kit::test]
fn space_switches_a_focused_export_option(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (_, _, dialog, cx) = open_export(cx, &scratch);
    let focused = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.find("export-excluded").focused() == Some(true))
    };
    for _ in 0..40 {
        if focused(cx) {
            break;
        }
        cx.update(|window, cx| window.focus_next(cx));
        redraw(cx);
    }
    assert!(focused(cx), "Tab reaches the excluded option");

    press("space", cx);
    assert_eq!(includes(&dialog, cx), (true, true), "Space checks it");
    press("space", cx);
    assert_eq!(includes(&dialog, cx), (false, true), "and unchecks it");
}

/// A date that doesn't read is said in the footer's caption lane, level
/// with Export…, in place of the normal caption; not in the body.
#[gpui_kit::test]
fn a_problem_takes_the_footer_caption_lane(cx: &mut TestAppContext) {
    let scratch = Scratch::new();
    let (shell, settings, _, cx) = open_export(cx, &scratch);
    let shows = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, _| window.try_find(id).is_some())
    };
    assert!(shows("export-saved", cx), "the normal caption");
    assert!(!shows("export-problem", cx), "no problem yet");

    click("export-from", cx);
    cx.update(|window, cx| window.input("zz", cx));
    redraw(cx);
    let error = describe(&shell, &settings, cx)
        .dialog
        .and_then(|dialog| dialog.error);
    assert!(error.is_some(), "the date doesn't read");
    assert!(shows("export-problem", cx), "the problem shows");
    assert!(!shows("export-saved", cx), "in place of the normal caption");

    let (problem, notes, confirm) = cx.update(|window, _| {
        (
            window.find("export-problem").bounds(),
            window.find("export-notes").bounds(),
            window.find("export-confirm").bounds(),
        )
    });
    assert!(
        problem.top() >= notes.bottom(),
        "below the body: {problem:?}, options end {notes:?}"
    );
    let middle = problem.center().y;
    assert!(
        confirm.top() <= middle && middle <= confirm.bottom(),
        "level with Export…: {problem:?}, {confirm:?}"
    );
    assert!(
        problem.right() <= confirm.left(),
        "before the actions: {problem:?}, {confirm:?}"
    );
}

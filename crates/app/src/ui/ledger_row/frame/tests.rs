use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, Bounds, Context, IntoElement, Pixels, Render, TestAppContext, VisualTestContext,
    Window, div, px,
};

use super::super::{LedgerCells, LedgerRow};
use gpui_kit::test::TestWindowExt as _;

use super::*;
use crate::theme;
use crate::ui::tests::contrast;

fn cells() -> LedgerCells {
    LedgerCells {
        date: "17 Nov".into(),
        description: "Blue Bottle".into(),
        category: "Eating out".into(),
        account: "Current account".into(),
        amount: "−£4.50".into(),
        ..Default::default()
    }
}

struct Harness {
    content: Box<dyn Fn() -> Vec<AnyElement>>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(1200.))
            .bg(color::GROUND)
            .children((self.content)())
    }
}

fn open(
    cx: &mut TestAppContext,
    content: impl Fn() -> Vec<AnyElement> + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::component::install(cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Harness {
        content: Box::new(content),
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

fn bounds(cx: &mut VisualTestContext, id: &str) -> Bounds<Pixels> {
    let id = SharedString::from(id.to_owned());
    cx.update(move |window, _| window.find(id).bounds())
}

fn exists(cx: &mut VisualTestContext, id: &str) -> bool {
    let id = SharedString::from(id.to_owned());
    cx.update(move |window, _| window.try_find(id).is_some())
}

fn label(cx: &mut VisualTestContext, id: &str) -> Option<SharedString> {
    let id = SharedString::from(id.to_owned());
    cx.update(move |window, _| {
        window
            .find(id)
            .label()
            .map(|l| SharedString::from(l.to_owned()))
    })
}

#[gpui_kit::test]
fn header_lanes_line_up_with_the_rows_lanes(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerHeader::new("head").into_any_element(),
            LedgerRow::new("r", cells()).into_any_element(),
        ]
    });
    for lane in ["date", "description", "category", "account", "amount"] {
        let title = bounds(cx, &format!("head-{lane}"));
        let cell = bounds(cx, &format!("r-{lane}"));
        assert_eq!(
            (title.origin.x, title.size.width),
            (cell.origin.x, cell.size.width),
            "{lane}"
        );
    }
    assert_eq!(bounds(cx, "head").size.height, size::ROW);
}

#[gpui_kit::test]
fn header_without_the_account_column_lines_up_too(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerHeader::new("head")
                .account_column(false)
                .into_any_element(),
            LedgerRow::new("r", cells())
                .account_column(false)
                .into_any_element(),
        ]
    });
    assert!(!exists(cx, "head-account"));
    assert!(!exists(cx, TransactionColumn::Account.element_id()));
    for lane in ["description", "amount"] {
        let title = bounds(cx, &format!("head-{lane}"));
        let cell = bounds(cx, &format!("r-{lane}"));
        assert_eq!(
            (title.origin.x, title.size.width),
            (cell.origin.x, cell.size.width)
        );
    }
}

#[gpui_kit::test]
fn the_sorted_title_wears_the_arrow_and_names_its_direction(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerHeader::new("head")
                .sorted(TransactionColumn::Amount, false)
                .into_any_element(),
        ]
    });
    assert!(exists(cx, "head-amount-arrow"));
    assert!(!exists(cx, "head-date-arrow"));
    assert_eq!(
        label(cx, TransactionColumn::Amount.element_id()).as_deref(),
        Some("Amount, sorted ascending")
    );
    assert_eq!(
        label(cx, TransactionColumn::Date.element_id()).as_deref(),
        Some("Date")
    );
    assert_eq!(
        label(cx, TransactionColumn::Merchant.element_id()).as_deref(),
        Some("Description")
    );
}

#[gpui_kit::test]
fn a_click_on_a_title_sorts_by_its_column(cx: &mut TestAppContext) {
    let sorted = Rc::new(RefCell::new(Vec::new()));
    let seen = sorted.clone();
    let cx = open(cx, move || {
        let seen = seen.clone();
        vec![
            LedgerHeader::new("head")
                .on_sort(move |column, by, _, _| seen.borrow_mut().push((column, by)))
                .into_any_element(),
        ]
    });
    cx.update(|window, cx| window.click(TransactionColumn::Category.element_id(), cx));
    cx.update(|window, cx| window.click(TransactionColumn::Date.element_id(), cx));
    assert_eq!(
        *sorted.borrow(),
        [
            (TransactionColumn::Category, SortedBy::Click),
            (TransactionColumn::Date, SortedBy::Click)
        ]
    );
}

#[gpui_kit::test]
fn the_footer_is_40_tall_and_keeps_its_lanes_in_place(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerFooter::new("rest")
                .left(FooterLeft::Said(
                    "Newest rows: Current account 16 Nov".into(),
                ))
                .hint("J K", "move")
                .into_any_element(),
            LedgerFooter::new("busy")
                .left(FooterLeft::Undo("3 rows set to Eating out".into()))
                .action(div().id("busy-act").w(px(120.)).h(px(24.)))
                .into_any_element(),
        ]
    });
    let rest = bounds(cx, "rest");
    assert_eq!(rest.size.height, size::LEDGER_FOOTER);
    assert_eq!(rest.size.width, px(1200.));
    // The left lane starts at the same place whatever the right holds, and
    // the right lane ends at the same place.
    let (rest_left, busy_left) = (bounds(cx, "rest-left"), bounds(cx, "busy-left"));
    assert_eq!(rest_left.origin.x, rest.origin.x + spacing::S6);
    assert_eq!(busy_left.origin.x, rest_left.origin.x);
    let (rest_right, busy_right) = (bounds(cx, "rest-right"), bounds(cx, "busy-right"));
    assert_eq!(
        rest_right.origin.x + rest_right.size.width,
        busy_right.origin.x + busy_right.size.width
    );
    assert_eq!(
        rest_right.origin.x + rest_right.size.width,
        rest.origin.x + rest.size.width - spacing::S6
    );
}

#[gpui_kit::test]
fn undo_lives_in_the_left_lane_and_runs_its_handler(cx: &mut TestAppContext) {
    let undone = Rc::new(RefCell::new(0));
    let seen = undone.clone();
    let cx = open(cx, move || {
        let seen = seen.clone();
        vec![
            LedgerFooter::new("foot")
                .left(FooterLeft::Undo("1 row set to Eating out".into()))
                .on_undo(move |_, _, _| *seen.borrow_mut() += 1)
                .hint("J K", "move")
                .into_any_element(),
        ]
    });
    assert_eq!(
        label(cx, "foot-left").as_deref(),
        Some("1 row set to Eating out")
    );
    let undo = bounds(cx, "foot-undo");
    assert_eq!(undo.size.height, spacing::S6, "a 24px button");
    let left = bounds(cx, "foot-left");
    assert!(undo.origin.x < left.origin.x + left.size.width);
    cx.update(|window, cx| window.click("foot-undo", cx));
    assert_eq!(*undone.borrow(), 1);
}

#[gpui_kit::test]
fn a_failed_save_says_so_with_its_action(cx: &mut TestAppContext) {
    let tried = Rc::new(RefCell::new(0));
    let seen = tried.clone();
    let cx = open(cx, move || {
        let seen = seen.clone();
        vec![
            LedgerFooter::new("foot")
                .left(FooterLeft::Failed {
                    message: "Couldn't save the category · nothing changed".into(),
                    action: Some("Try again".into()),
                })
                .on_failed_action(move |_, _, _| *seen.borrow_mut() += 1)
                .into_any_element(),
        ]
    });
    assert_eq!(
        label(cx, "foot-left").as_deref(),
        Some("Couldn't save the category · nothing changed")
    );
    assert!(exists(cx, "foot-failed-text"));
    assert!(!exists(cx, "foot-undo"));
    cx.update(|window, cx| window.click("foot-failed-action", cx));
    assert_eq!(*tried.borrow(), 1);
}

/// Pablo, point 4: the failure is the 0.2 footer error caption: the 12px
/// alert 6px before `broken` text, at most two lines ending in "…", the
/// whole text on hover.
#[gpui_kit::test]
fn a_long_failure_is_cut_at_two_lines_and_shown_whole_on_hover(cx: &mut TestAppContext) {
    const LONG: &str = "Couldn't save the category · nothing changed. The database is \
        locked by a restore that is still running, so nothing can be written \
        until it finishes; try again once the restore is done, or check \
        Settings · Backups to see where it stands.";
    let cx = open(cx, || {
        vec![
            div()
                .w(px(420.))
                .child(LedgerFooter::new("foot").left(FooterLeft::Failed {
                    message: LONG.into(),
                    action: None,
                }))
                .into_any_element(),
        ]
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let text = cx
        .debug_bounds("footer-error-caption-text")
        .expect("the failure is the footer error caption");
    assert!(text.size.height <= px(16. * 2. + 1.), "two lines at most");
    let alert = bounds(cx, "foot-failed-text");
    assert!(alert.origin.x < text.origin.x, "the alert leads");
    crate::ui::undo_bar::SHOWN_TIP.with(|tip| *tip.borrow_mut() = None);
    cx.simulate_mouse_move(text.center(), None, gpui_kit::Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let tip = crate::ui::undo_bar::SHOWN_TIP.with(|tip| tip.borrow().clone());
    assert_eq!(tip.as_deref(), Some(LONG), "the whole text on hover");
}

#[gpui_kit::test]
fn the_selection_bar_counts_left_and_acts_right(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerFooter::new("foot")
                .left(FooterLeft::Selected {
                    count: "3 selected".into(),
                    total: "−£11.66".into(),
                })
                .hint("J K", "move")
                .action(div().id("foot-act").test_support().w(px(120.)).h(px(24.)))
                .into_any_element(),
        ]
    });
    assert_eq!(
        label(cx, "foot-left").as_deref(),
        Some("3 selected −£11.66")
    );
    // Actions take the right lane; the hints give way to them.
    assert!(exists(cx, "foot-act"));
    assert!(!exists(cx, "foot-hints"));
}

#[gpui_kit::test]
fn at_rest_the_right_lane_holds_the_hints(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerFooter::new("foot")
                .hint("J K", "move")
                .hint("Space", "open")
                .into_any_element(),
        ]
    });
    assert_eq!(
        label(cx, "foot-hints").as_deref(),
        Some("J K move · Space open")
    );
    assert!(!exists(cx, "foot-left-text"));
}

#[test]
fn frame_text_reads_on_its_fill() {
    for (role, text, fill) in [
        ("header titles", TITLE_COLOR, color::GROUND),
        ("the sorted title", SORTED_COLOR, color::GROUND),
        ("footer text", FOOTER_TEXT_COLOR, color::SHEET_FOOTER),
        ("footer quiet text", FOOTER_QUIET_COLOR, color::SHEET_FOOTER),
        ("hints", HINT_COLOR, color::SHEET_FOOTER),
        (
            "the broken failure text",
            color::BROKEN,
            color::SHEET_FOOTER,
        ),
    ] {
        let ratio = contrast(text, fill);
        assert!(ratio >= 4.5, "{role}: {ratio:.2}:1");
    }
    let ring = contrast(color::HAIRLINE_STRONG, color::SHEET_FOOTER);
    assert!(ring > 1., "the Undo button's ring shows");
}

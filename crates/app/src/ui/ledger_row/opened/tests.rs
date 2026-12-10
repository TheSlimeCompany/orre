use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, Bounds, Context, IntoElement, Pixels, Render, TestAppContext, VisualTestContext,
    Window, div, px,
};

use super::super::{LedgerCells, LedgerRow, RowState};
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

fn shows(cx: &mut VisualTestContext, id: &str) -> bool {
    let id = SharedString::from(id.to_owned());
    cx.update(move |window, _| window.try_find(id).is_some())
}

fn label(cx: &mut VisualTestContext, id: &str) -> Option<String> {
    let id = SharedString::from(id.to_owned());
    cx.update(move |window, _| window.find(id).label().map(str::to_owned))
}

/// A focused row with its opened row under it, `account` lanes or not.
fn row_and_opened(account: bool) -> Vec<AnyElement> {
    vec![
        LedgerRow::new("r", cells())
            .state(RowState::Opened)
            .account_column(account)
            .into_any_element(),
        OpenedRow::new("o")
            .account_column(account)
            .user_fields(div().id("name").test_support().h(px(30.)).w(px(240.)))
            .bank_facts(BankFact::new("Text", "BLUE BOTTLE 0042"))
            .bank_facts(BankFact::new("Posted", "17 Nov 2026"))
            .status("Note changed, not saved")
            .into_any_element(),
    ]
}

#[test]
fn the_description_inset_is_124px() {
    assert_eq!(description_inset(), px(124.));
    assert_eq!(bank_width(true), px(482.));
    assert_eq!(bank_width(false), px(326.));
}

fn lanes_line_up(account: bool, cx: &mut TestAppContext) {
    let cx = open(cx, move || row_and_opened(account));
    let fields = bounds(cx, "o-fields");
    assert_eq!(fields.left(), bounds(cx, "r-description").left());
    let bank = bounds(cx, "o-bank");
    assert_eq!(bank.left(), bounds(cx, "r-category").left());
    assert_eq!(bank.right(), bounds(cx, "r-amount").right());
    assert!(
        bounds(cx, "o").top() >= bounds(cx, "r").bottom(),
        "under the row"
    );
}

#[gpui_kit::test]
fn the_lanes_line_up_with_the_row_above(cx: &mut TestAppContext) {
    lanes_line_up(true, cx);
}

#[gpui_kit::test]
fn without_the_account_column_the_lanes_still_line_up(cx: &mut TestAppContext) {
    lanes_line_up(false, cx);
}

#[gpui_kit::test]
fn the_bank_lane_says_it_is_not_editable(cx: &mut TestAppContext) {
    let cx = open(cx, || row_and_opened(true));
    assert_eq!(
        label(cx, "o-bank-title").as_deref(),
        Some("From the bank · not editable")
    );
    assert!(bounds(cx, "o-bank-title").top() <= bounds(cx, "o-bank").top() + px(1.));
}

#[gpui_kit::test]
fn history_and_details_show_only_when_given(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            OpenedRow::new("bare").into_any_element(),
            OpenedRow::new("full")
                .user_fields(div().id("fields-child").test_support().h(px(30.)))
                .details(div().id("details-child").test_support().h(px(20.)))
                .bank_facts(BankFact::new("Text", "BLUE BOTTLE"))
                .history(Some(
                    div()
                        .id("history-child")
                        .test_support()
                        .h(px(24.))
                        .into_any_element(),
                ))
                .into_any_element(),
        ]
    });
    assert!(!shows(cx, "bare-details"));
    assert!(!shows(cx, "bare-history"));
    assert!(shows(cx, "details-child"));
    assert!(shows(cx, "history-child"));
    assert!(
        bounds(cx, "full-details").top() >= bounds(cx, "full-fields").bottom(),
        "details under the fields"
    );
    assert!(
        bounds(cx, "full-details").left() == bounds(cx, "full-fields").left(),
        "in the Description lane"
    );
    let bank = bounds(cx, "full-bank");
    let history = bounds(cx, "full-history");
    assert!(history.left() >= bank.left() && history.right() <= bank.right());
    assert!(
        history.bottom() <= bank.bottom(),
        "in the bank lane, under the facts"
    );
}

#[gpui_kit::test]
fn the_foot_has_its_actions_left_and_the_decision_right(cx: &mut TestAppContext) {
    let cx = open(cx, || row_and_opened(true));
    let order =
        ["o-exclude", "o-transfer", "o-status", "o-cancel", "o-save"].map(|id| bounds(cx, id));
    for pair in order.windows(2) {
        assert!(
            pair[0].right() <= pair[1].left(),
            "left to right: {order:?}"
        );
    }
    assert_eq!(order[0].left(), bounds(cx, "r-description").left());
    assert_eq!(bounds(cx, "o").right() - order[4].right(), spacing::S6);
    assert_eq!(
        label(cx, "o-status").as_deref(),
        Some("Note changed, not saved")
    );
}

#[gpui_kit::test]
fn the_foot_buttons_reach_the_owner(cx: &mut TestAppContext) {
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let cx = open(cx, {
        let pressed = pressed.clone();
        move || {
            let p = pressed.clone();
            let (exclude, transfer, cancel, save) = (p.clone(), p.clone(), p.clone(), p);
            vec![
                OpenedRow::new("o")
                    .on_exclude(move |_, _, _| exclude.borrow_mut().push("exclude"))
                    .on_transfer(move |_, _, _| transfer.borrow_mut().push("transfer"))
                    .on_cancel(move |_, _, _| cancel.borrow_mut().push("cancel"))
                    .on_save(move |_, _, _| save.borrow_mut().push("save"))
                    .into_any_element(),
            ]
        }
    });
    for id in ["o-exclude", "o-transfer", "o-cancel", "o-save"] {
        cx.update(|window, cx| window.click(id, cx));
    }
    assert_eq!(*pressed.borrow(), ["exclude", "transfer", "cancel", "save"]);
}

#[gpui_kit::test]
fn save_can_be_held_back(cx: &mut TestAppContext) {
    let saved = Rc::new(RefCell::new(0));
    let cx = open(cx, {
        let saved = saved.clone();
        move || {
            let saved = saved.clone();
            vec![
                OpenedRow::new("o")
                    .can_save(false)
                    .on_save(move |_, _, _| *saved.borrow_mut() += 1)
                    .into_any_element(),
            ]
        }
    });
    cx.update(|window, cx| window.click("o-save", cx));
    assert_eq!(*saved.borrow(), 0);
}

#[gpui_kit::test]
fn the_opened_row_carries_the_accent_bar(cx: &mut TestAppContext) {
    let cx = open(cx, || row_and_opened(true));
    let bar = cx
        .debug_bounds(OPENED_BAR_SELECTOR)
        .expect("the bar is drawn");
    let panel = bounds(cx, "o");
    assert_eq!(bar.left(), panel.left());
    assert_eq!(bar.size.width, spacing::S0_5);
    assert_eq!(bar.size.height, panel.size.height);
}

/// AC7: the opened row's text and indicators on `surface`.
#[test]
fn the_opened_row_reads_on_surface() {
    for (text, role) in [
        (TITLE_COLOR, "bank title"),
        (FACT_LABEL_COLOR, "fact labels"),
        (FACT_VALUE_COLOR, "fact values"),
        (STATUS_COLOR, "status"),
    ] {
        let ratio = contrast(text, color::SURFACE);
        assert!(ratio >= 4.5, "{role}: {ratio:.2}:1");
    }
    let bar = contrast(color::ACCENT, color::SURFACE);
    assert!(bar >= 3., "accent bar: {bar:.2}:1");
}

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    Bounds, Context, IntoElement, Pixels, Render, TestAppContext, VisualTestContext, Window, div,
    px,
};

use super::super::{LedgerCells, LedgerRow, RowState};
use gpui_kit::test::TestWindowExt as _;

use super::*;
use crate::theme;
use crate::ui::tests::contrast;

fn options() -> Vec<ComboOption> {
    vec![
        ComboOption::new("Eating out", CategoryLook::Swatch(color::CAT_1)).hint("12"),
        ComboOption::new("Groceries", CategoryLook::Swatch(color::CAT_2)),
    ]
}

#[test]
fn typed_letters_are_found_in_each_match_ignoring_case() {
    assert_eq!(typed_range("Eating out", "eat"), Some(0..3));
    assert_eq!(typed_range("Eating out", "OUT"), Some(7..10));
    assert_eq!(typed_range("Café", "fé"), Some(2..5));
    assert_eq!(typed_range("Groceries", "eat"), None);
    assert_eq!(typed_range("Groceries", ""), None);
}

#[test]
fn only_the_active_item_fills() {
    assert_eq!(item_fill(true), Some(color::SURFACE_HOVER));
    assert_eq!(item_fill(false), None);
}

/// AC7: the combobox's and editor's text and edges on their fills.
#[test]
fn the_combobox_reads_on_its_fills() {
    for (fill, name) in [
        (color::SURFACE, "surface"),
        (color::SURFACE_HOVER, "active"),
    ] {
        for (text, role) in [
            (NAME_COLOR, "name"),
            (TYPED_COLOR, "typed letters"),
            (HINT_COLOR, "hint"),
            (TOP_LINE_COLOR, "top line"),
        ] {
            let ratio = contrast(text, fill);
            assert!(ratio >= 4.5, "{role} on {name}: {ratio:.2}:1");
        }
        let icon = contrast(ICON_COLOR, fill);
        assert!(icon >= 3., "icons on {name}: {icon:.2}:1");
    }
    let typed = contrast(color::INK, color::GROUND);
    assert!(typed >= 4.5, "the editor's text: {typed:.2}:1");
    let edge = contrast(color::ACCENT, color::GROUND);
    assert!(edge >= 3., "the editor's focus edge: {edge:.2}:1");
}

struct Harness {
    content: Box<dyn Fn() -> Vec<gpui_kit::AnyElement>>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(1000.))
            .bg(color::GROUND)
            .children((self.content)())
    }
}

fn open(
    cx: &mut TestAppContext,
    content: impl Fn() -> Vec<gpui_kit::AnyElement> + 'static,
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

#[gpui_kit::test]
fn the_combobox_lists_options_then_new_then_transfer_then_hints(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            CategoryCombobox::new("cb")
                .options(options())
                .typed("eat")
                .new_category("eat")
                .active(Some(ComboItem::Option(0)))
                .into_any_element(),
        ]
    });

    let combobox = bounds(cx, "cb");
    assert_eq!(combobox.size.width, size::POPOVER);
    let order = [
        "cb-option-0",
        "cb-option-1",
        "cb-new",
        "cb-transfer",
        "cb-hints",
    ]
    .map(|id| bounds(cx, id));
    for pair in order.windows(2) {
        assert!(pair[0].bottom() <= pair[1].top(), "in order: {order:?}");
    }
    for option in &order[..4] {
        assert_eq!(option.size.height, size::CONTROL);
        assert_eq!(option.left() - combobox.left(), spacing::S1, "4px padding");
    }
    assert!(!shows(cx, "cb-top"), "no top line for one row");
    assert_eq!(
        cx.update(|window, _| window.find("cb-new").label().map(str::to_owned)),
        Some("New category “eat”…".to_owned())
    );
}

#[gpui_kit::test]
fn a_selection_opens_with_its_top_line(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            CategoryCombobox::new("cb")
                .top_line("3 rows to Shopping")
                .options(options())
                .mark_transfer(false)
                .into_any_element(),
        ]
    });

    assert_eq!(
        cx.update(|window, _| window.find("cb-top").label().map(str::to_owned)),
        Some("3 rows to Shopping".to_owned())
    );
    assert!(bounds(cx, "cb-top").bottom() <= bounds(cx, "cb-option-0").top());
    assert!(!shows(cx, "cb-transfer"));
    assert!(!shows(cx, "cb-new"), "nothing typed, no new category");
}

#[gpui_kit::test]
fn clicks_reach_the_owner_with_what_was_picked(cx: &mut TestAppContext) {
    let picked = Rc::new(RefCell::new(Vec::new()));
    let cx = open(cx, {
        let picked = picked.clone();
        move || {
            let (pick, new, transfer) = (picked.clone(), picked.clone(), picked.clone());
            vec![
                CategoryCombobox::new("cb")
                    .options(options())
                    .new_category("Pets")
                    .on_pick(move |index, _, _| pick.borrow_mut().push(format!("pick {index}")))
                    .on_new(move |_, _, _| new.borrow_mut().push("new".into()))
                    .on_transfer(move |_, _, _| transfer.borrow_mut().push("transfer".into()))
                    .into_any_element(),
            ]
        }
    });

    for id in ["cb-option-1", "cb-new", "cb-transfer", "cb-option-0"] {
        cx.update(|window, cx| window.click(id, cx));
    }
    assert_eq!(*picked.borrow(), ["pick 1", "new", "transfer", "pick 0"]);
}

#[gpui_kit::test]
fn the_editor_takes_the_cell_and_the_combobox_opens_4px_under_it(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        let cells = LedgerCells {
            date: "17 Nov".into(),
            description: "Blue Bottle".into(),
            category: "Uncategorised".into(),
            account: "Current account".into(),
            amount: "−£4.50".into(),
            ..Default::default()
        };
        let editor =
            CategoryCellEditor::new("ed", div().id("field").test_support().h(px(16.)).w_full())
                .combobox(CategoryCombobox::new("cb").options(options()));
        vec![
            LedgerRow::new("r", cells)
                .state(RowState::Editing)
                .category_editor(editor)
                .into_any_element(),
        ]
    });

    let lane = bounds(cx, "r-category");
    let editor = bounds(cx, "ed");
    assert_eq!(editor.size.height, size::CELL_EDITOR);
    assert_eq!(lane.left() - editor.left(), px(9.), "offset 9px left");
    assert_eq!(editor.right(), lane.right(), "the cell's width");
    let field = bounds(cx, "field");
    assert_eq!(field.left(), lane.left(), "the text stays in its lane");
    let combobox = bounds(cx, "cb");
    assert_eq!(
        combobox.top() - editor.bottom(),
        spacing::S1,
        "4px under it"
    );
    assert_eq!(combobox.left(), editor.left());
}

#[gpui_kit::test]
fn a_long_list_scrolls_in_eight_rows_and_keeps_its_foot(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        let many = (0..20)
            .map(|n| ComboOption::new(format!("Category {n}"), CategoryLook::Uncategorised))
            .collect();
        vec![CategoryCombobox::new("cb").options(many).into_any_element()]
    });
    let options = bounds(cx, "cb-options");
    assert_eq!(options.size.height, size::CONTROL * MAX_OPTIONS, "8 rows");
    let transfer = bounds(cx, "cb-transfer");
    assert!(
        transfer.top() >= options.bottom(),
        "the foot is under the scroll"
    );
    let hints = bounds(cx, "cb-hints");
    assert!(hints.bottom() <= bounds(cx, "cb").bottom());
}

#[gpui_kit::test]
fn its_height_is_what_it_draws(cx: &mut TestAppContext) {
    fn shapes() -> [CategoryCombobox; 3] {
        let many = (0..20)
            .map(|n| ComboOption::new(format!("Category {n}"), CategoryLook::Uncategorised))
            .collect();
        [
            CategoryCombobox::new("plain").options(options()),
            CategoryCombobox::new("full")
                .options(options())
                .top_line("2 rows to Groceries")
                .new_category("gro")
                .mark_transfer(false),
            CategoryCombobox::new("long").options(many),
        ]
    }
    let cx = open(cx, || {
        shapes()
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect()
    });
    for (id, shape) in ["plain", "full", "long"].into_iter().zip(shapes()) {
        assert_eq!(bounds(cx, id).size.height, shape.height(), "{id}");
    }
}

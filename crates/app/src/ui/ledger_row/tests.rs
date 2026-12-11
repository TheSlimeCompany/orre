use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    Bounds, Context, IntoElement, Pixels, Render, TestAppContext, VisualTestContext, Window, div,
    px,
};

use gpui_kit::test::TestWindowExt as _;

use super::*;
use crate::theme;
use crate::ui::tests::{contrast, over};

fn cells() -> LedgerCells {
    LedgerCells {
        date: "17 Nov".into(),
        description: "Blue Bottle".into(),
        note: Some("with Sam".into()),
        category: "Eating out".into(),
        category_look: CategoryLook::Swatch(color::CAT_1),
        account: "Current account".into(),
        amount: "−£4.50".into(),
        ..Default::default()
    }
}

/// Every fill a row's text sits on: the register's `ground` at rest, and
/// each state's fill over it.
fn fills() -> [(Rgba, &'static str); 4] {
    [
        (color::GROUND, "rest"),
        (color::SURFACE, "hover"),
        (color::SURFACE_HOVER, "focused"),
        (
            over(crate::theme::tokens::color::IRIS_SOFT, color::GROUND),
            "selected",
        ),
    ]
}

#[test]
fn states_follow_the_ledger_row_table() {
    let rest = RowLook::of(RowState::Rest, false);
    assert_eq!(rest.fill, None);
    assert!(!rest.bar);
    assert_eq!(rest.select_box, SelectBox::Hidden);
    assert!(!rest.cell_box);

    let hover = RowLook::of(RowState::Hover, false);
    assert_eq!(hover.fill, Some(color::SURFACE));
    assert_eq!(hover.select_box, SelectBox::Empty);
    assert!(hover.cell_box, "hover shows the editable cell's box");
    assert!(!hover.bar);

    for state in [RowState::Focused, RowState::Editing, RowState::Opened] {
        let look = RowLook::of(state, false);
        assert_eq!(look.fill, Some(color::SURFACE_HOVER), "{state:?}");
        assert!(look.bar, "{state:?} draws the accent bar");
        assert_eq!(look.select_box, SelectBox::Hidden, "{state:?}");
    }

    let selected = RowLook::of(RowState::Selected, false);
    assert_eq!(selected.fill, Some(crate::theme::tokens::color::IRIS_SOFT));
    assert_eq!(selected.select_box, SelectBox::Checked);
    assert!(!selected.bar);
}

#[test]
fn selected_and_focused_combine() {
    let look = RowLook::of(RowState::Focused, true);
    assert_eq!(look.fill, Some(crate::theme::tokens::color::IRIS_SOFT));
    assert!(look.bar);
    assert_eq!(look.select_box, SelectBox::Checked);
    // A selected row under the pointer keeps its fill and filled box.
    let hovered = RowLook::of(RowState::Hover, true);
    assert_eq!(hovered.fill, Some(crate::theme::tokens::color::IRIS_SOFT));
    assert_eq!(hovered.select_box, SelectBox::Checked);
}

/// Pablo, point 3: a selected row's meta text (date, note, account) is
/// `muted`, never `faint`, on its iris fill.
#[test]
fn a_selected_rows_meta_text_is_muted_never_faint() {
    let excluded = LedgerCells {
        note: Some("For Sam".into()),
        excluded: Some("Excluded · Duplicate".into()),
        ..cells()
    };
    for cells in [cells(), excluded] {
        let look = CellLook::of(&cells).selected();
        for (lane, text) in [
            ("date", look.date),
            ("note", look.note),
            ("account", look.account),
        ] {
            assert_eq!(text, color::MUTED, "{lane}");
        }
        assert_eq!(look.description, CellLook::of(&cells).description);
    }
}

#[test]
fn cells_follow_the_state_table() {
    let plain = CellLook::of(&cells());
    assert_eq!(
        (plain.date, plain.description, plain.note),
        (color::MUTED, color::INK, color::FAINT)
    );
    assert_eq!(
        (plain.category, plain.account),
        (color::INK_2, color::MUTED)
    );
    assert_eq!(
        (plain.amount, plain.amount_weight),
        (color::INK, weight::REGULAR)
    );
    assert!(!plain.struck);
    assert_eq!(plain.swatch_opacity, 1.);

    let uncategorised = CellLook::of(&LedgerCells {
        category_look: CategoryLook::Uncategorised,
        ..cells()
    });
    assert_eq!(uncategorised.category, color::ATTENTION);

    let transfer = CellLook::of(&LedgerCells {
        category_look: CategoryLook::Transfer,
        ..cells()
    });
    assert_eq!(
        (transfer.category, transfer.amount),
        (color::MUTED, color::MUTED)
    );

    let money_in = CellLook::of(&LedgerCells {
        money_in: true,
        ..cells()
    });
    assert_eq!(money_in.amount_weight, weight::MEDIUM);

    let excluded = CellLook::of(&LedgerCells {
        excluded: Some("Excluded · duplicate of 17 Nov".into()),
        ..cells()
    });
    assert_eq!(
        (excluded.date, excluded.account),
        (color::FAINT, color::FAINT)
    );
    assert_eq!(excluded.description, color::MUTED);
    assert_eq!(excluded.amount, color::MUTED);
    assert!(excluded.struck);
    assert_eq!(excluded.swatch_opacity, 0.5);
}

/// AC7: text at least 4.5:1 and indicators at least 3:1 on every fill a
/// row can have, for each kind of row.
#[test]
fn every_state_reads_on_its_fill() {
    let kinds = [
        ("plain", cells()),
        (
            "uncategorised",
            LedgerCells {
                category_look: CategoryLook::Uncategorised,
                ..cells()
            },
        ),
        (
            "transfer",
            LedgerCells {
                category_look: CategoryLook::Transfer,
                ..cells()
            },
        ),
        (
            "excluded",
            LedgerCells {
                excluded: Some("Excluded · bank error".into()),
                ..cells()
            },
        ),
    ];
    for (fill, state) in fills() {
        for (kind, cells) in &kinds {
            let look = CellLook::of(cells);
            for (lane, text) in [
                ("date", look.date),
                ("description", look.description),
                ("note", look.note),
                ("category", look.category),
                ("account", look.account),
                ("amount", look.amount),
            ] {
                let ratio = contrast(text, fill);
                assert!(ratio >= 4.5, "{kind} {lane} on {state}: {ratio:.2}:1");
            }
        }
        // The excluded reason tag's text, and the hollow swatch's ring.
        let tag = contrast(color::MUTED, fill);
        assert!(tag >= 4.5, "reason tag on {state}: {tag:.2}:1");
        let hollow = contrast(color::ATTENTION, fill);
        assert!(hollow >= 3., "hollow swatch on {state}: {hollow:.2}:1");
    }
    // Indicators against the fill they are drawn on.
    let bar = contrast(color::ACCENT, color::SURFACE_HOVER);
    assert!(bar >= 3., "accent bar on focused: {bar:.2}:1");
    let bar = contrast(
        color::ACCENT,
        over(crate::theme::tokens::color::IRIS_SOFT, color::GROUND),
    );
    assert!(bar >= 3., "accent bar on selected: {bar:.2}:1");
    let empty = contrast(color::INDICATOR, color::SURFACE);
    assert!(empty >= 3., "empty select box on hover: {empty:.2}:1");
    let checked = contrast(
        color::ACCENT,
        over(crate::theme::tokens::color::IRIS_SOFT, color::GROUND),
    );
    assert!(
        checked >= 3.,
        "filled select box on selected: {checked:.2}:1"
    );
    let check = contrast(color::ON_ACCENT, color::ACCENT);
    assert!(check >= 3., "check on the filled box: {check:.2}:1");
}

/// A register of rows `WIDTH` wide.
struct Harness {
    rows: Box<dyn Fn() -> Vec<LedgerRow>>,
}

const WIDTH: Pixels = px(1000.);

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(WIDTH)
            .bg(color::GROUND)
            .children((self.rows)())
    }
}

fn open(
    cx: &mut TestAppContext,
    rows: impl Fn() -> Vec<LedgerRow> + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::component::install(cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Harness {
        rows: Box::new(rows),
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
fn lanes_take_their_widths(cx: &mut TestAppContext) {
    let cx = open(cx, || vec![LedgerRow::new("r", cells())]);

    let row = bounds(cx, "r");
    assert_eq!(row.size.height, size::ROW);
    assert_eq!(row.size.width, WIDTH, "full width");
    let select = bounds(cx, "r-select");
    assert_eq!(select.size.width, size::ICON);
    assert_eq!(select.left() - row.left(), spacing::S6, "24px side padding");
    let date = bounds(cx, "r-date");
    assert_eq!(date.size.width, size::COLUMN_DATE);
    assert_eq!(date.left() - select.right(), spacing::S4, "16px gaps");
    assert_eq!(bounds(cx, "r-category").size.width, size::COLUMN_CATEGORY);
    assert_eq!(bounds(cx, "r-account").size.width, size::COLUMN_ACCOUNT);
    let amount = bounds(cx, "r-amount");
    assert_eq!(amount.size.width, size::COLUMN_AMOUNT);
    assert_eq!(row.right() - amount.right(), spacing::S6);
    // The description fills what the fixed lanes leave.
    let fixed = size::ICON
        + size::COLUMN_DATE
        + size::COLUMN_CATEGORY
        + size::COLUMN_ACCOUNT
        + size::COLUMN_AMOUNT;
    let gaps = spacing::S4 * 5.;
    let padding = spacing::S6 * 2.;
    assert_eq!(
        bounds(cx, "r-description").size.width,
        WIDTH - fixed - gaps - padding
    );
}

#[gpui_kit::test]
fn without_the_account_column_the_description_takes_its_room(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerRow::new("wide", cells()),
            LedgerRow::new("narrow", cells()).account_column(false),
        ]
    });

    assert!(shows(cx, "wide-account"));
    assert!(!shows(cx, "narrow-account"), "the Account lane drops");
    let wide = bounds(cx, "wide-description").size.width;
    let narrow = bounds(cx, "narrow-description").size.width;
    assert_eq!(narrow - wide, size::COLUMN_ACCOUNT + spacing::S4);
    assert_eq!(
        bounds(cx, "narrow-amount").right(),
        bounds(cx, "wide-amount").right(),
        "the amount stays at the right edge"
    );
}

#[gpui_kit::test]
fn a_row_at_rest_draws_no_bar(cx: &mut TestAppContext) {
    let cx = open(cx, || vec![LedgerRow::new("r", cells()).select_box(true)]);
    assert!(cx.debug_bounds(BAR_SELECTOR).is_none());
}

#[gpui_kit::test]
fn a_focused_row_draws_the_accent_bar_over_its_left_edge(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![LedgerRow::new("r", cells()).state(RowState::Focused)]
    });
    let bar = cx.debug_bounds(BAR_SELECTOR).expect("the bar is drawn");
    let row = bounds(cx, "r");
    assert_eq!(bar.size.width, spacing::S0_5, "2px");
    assert_eq!(bar.left(), row.left(), "on the left edge");
    assert_eq!(bar.size.height, row.size.height, "over the row's height");
    assert_eq!(
        bounds(cx, "r-select").left() - row.left(),
        spacing::S6,
        "the bar moves no content"
    );
}

#[gpui_kit::test]
fn the_editor_replaces_the_category_cell(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerRow::new("r", cells())
                .state(RowState::Editing)
                .category_editor(div().id("editor").test_support().size(px(10.))),
        ]
    });
    assert!(shows(cx, "editor"));
    let editor = bounds(cx, "editor");
    let cell = bounds(cx, "r-category");
    assert!(cell.contains(&editor.center()), "the editor is in the cell");
}

#[gpui_kit::test]
fn clicks_reach_the_handler_for_where_they_land(cx: &mut TestAppContext) {
    let rows = Rc::new(Cell::new(0));
    let selects = Rc::new(Cell::new(0));
    let categories = Rc::new(Cell::new(0));
    let cx = open(cx, {
        let (rows, selects, categories) = (rows.clone(), selects.clone(), categories.clone());
        move || {
            let (rows, selects, categories) = (rows.clone(), selects.clone(), categories.clone());
            vec![
                LedgerRow::new("r", cells())
                    .on_click(move |_, _, _| rows.set(rows.get() + 1))
                    .on_select(move |_, _, _| selects.set(selects.get() + 1))
                    .on_category_click(move |_, _, _| categories.set(categories.get() + 1)),
            ]
        }
    });

    cx.update(|window, cx| window.click("r-date", cx));
    assert_eq!((rows.get(), selects.get(), categories.get()), (1, 0, 0));
    cx.update(|window, cx| window.click("r-select", cx));
    assert_eq!((rows.get(), selects.get(), categories.get()), (1, 1, 0));
    cx.update(|window, cx| window.click("r-category", cx));
    assert_eq!((rows.get(), selects.get(), categories.get()), (1, 1, 1));
}

#[gpui_kit::test]
fn the_category_cell_box_reaches_9px_left_so_its_text_stays_in_the_lane(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![LedgerRow::new("r", cells()).state(RowState::Hover)]
    });
    let lane = bounds(cx, "r-category");
    let cell = bounds(cx, "r-cell");
    assert_eq!(lane.left() - cell.left(), px(9.));
    assert_eq!(cell.right(), lane.right());
    assert_eq!(cell.size.height, size::CELL_EDITOR);
}

/// Pablo, point 8: a foreign amount draws its original-currency line under
/// the amount, inside the 32px row.
#[gpui_kit::test]
fn a_foreign_amount_draws_its_original_under_it(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerRow::new(
                "abroad",
                LedgerCells {
                    original: Some("€48.00".into()),
                    ..cells()
                },
            ),
            LedgerRow::new("home", cells()),
        ]
    });
    let row = bounds(cx, "abroad");
    assert_eq!(row.size.height, size::ROW, "still one 32px line");
    let amount = bounds(cx, "abroad-amount");
    let original = bounds(cx, "abroad-original");
    assert!(original.top() >= amount.top(), "under the amount");
    assert!(original.bottom() <= row.bottom(), "inside the row");
    assert_eq!(original.right(), amount.right(), "right-aligned with it");
    assert!(!shows(cx, "home-original"));
}

/// Pablo, point 8: a suggested pair's leg wears the ⇄ marker after its
/// description; a confirmed transfer doesn't (its ⇄ is the swatch).
#[gpui_kit::test]
fn a_suggested_pairs_leg_wears_the_marker(cx: &mut TestAppContext) {
    let cx = open(cx, || {
        vec![
            LedgerRow::new(
                "leg",
                LedgerCells {
                    suggested_transfer: true,
                    ..cells()
                },
            ),
            LedgerRow::new("plain", cells()),
        ]
    });
    let marker = bounds(cx, "leg-suggested");
    let description = bounds(cx, "leg-description");
    assert!(marker.left() >= description.left() && marker.right() <= description.right());
    assert!(!shows(cx, "plain-suggested"));
}

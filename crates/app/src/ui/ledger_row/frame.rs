//! The Ledger register's frame: the column header over its rows and the
//! 40px footer under them (`DESIGN.md` → "Ledger row", "Ledger: a register
//! edited in the row", and "Sheet" for the footer's lanes and Undo).

use std::rc::Rc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::base::actions::Confirm;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Rgba, SharedString, StatefulInteractiveElement as _,
    Styled as _, Transformation, Window, div, px, radians,
};

use super::{ClickHandler, divider};
use crate::theme::focus::{FocusRingExt as _, FocusRingPlacement};
use crate::theme::tokens::shadow::Shadow;
use crate::theme::tokens::v0_2::{color, radius, shadow, size, spacing, typography, weight};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::icon::Glyph;
use crate::ui::text::TextRoleExt as _;
use crate::ui::transaction_row::{SortedBy, TITLE_CONTEXT, TransactionColumn};

/// Header titles: faint meta.
pub(crate) const TITLE_COLOR: Rgba = color::FAINT;
/// The sorted column's title.
pub(crate) const SORTED_COLOR: Rgba = color::INK_2;
/// The footer's message: what changed, the selection's count.
pub(crate) const FOOTER_TEXT_COLOR: Rgba = color::INK_2;
/// The footer's quieter text: the total, the newest rows.
pub(crate) const FOOTER_QUIET_COLOR: Rgba = color::MUTED;
/// The key hints.
pub(crate) const HINT_COLOR: Rgba = color::FAINT;
/// A failed save's icon.
pub(crate) const FAILED_COLOR: Rgba = color::BROKEN;

type SortHandler = Rc<dyn Fn(TransactionColumn, SortedBy, &mut Window, &mut App)>;

/// The register's column titles in a 32px header.
#[derive(IntoElement)]
pub struct LedgerHeader {
    id: SharedString,
    account_column: bool,
    sorted: Option<(TransactionColumn, bool)>,
    on_sort: Option<SortHandler>,
    focus: Option<[FocusHandle; 4]>,
}

impl LedgerHeader {
    /// A header with the Account column and no sorted title.
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            account_column: true,
            sorted: None,
            on_sort: None,
            focus: None,
        }
    }

    /// Draws the Account title, or leaves it out, as the rows do.
    pub fn account_column(mut self, shown: bool) -> Self {
        self.account_column = shown;
        self
    }

    /// Marks `column` as the sort, descending or not.
    pub fn sorted(mut self, column: TransactionColumn, descending: bool) -> Self {
        self.sorted = Some((column, descending));
        self
    }

    /// Runs `handler` when a title is clicked, or confirmed from the keys.
    pub fn on_sort(
        mut self,
        handler: impl Fn(TransactionColumn, SortedBy, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_sort = Some(Rc::new(handler));
        self
    }

    /// The sortable titles' focus handles, in [`TransactionColumn::ALL`]'s
    /// order.
    pub fn focus(mut self, handles: [FocusHandle; 4]) -> Self {
        self.focus = Some(handles);
        self
    }
}

/// A title's name: the merchant lane is the Description.
fn title_name(column: TransactionColumn) -> &'static str {
    match column {
        TransactionColumn::Date => "Date",
        TransactionColumn::Merchant => "Description",
        TransactionColumn::Category => "Category",
        TransactionColumn::Account => "Account",
        TransactionColumn::Amount => "Amount",
    }
}

impl LedgerHeader {
    /// One title, in its lane's box: faint meta, or `ink-2` with the 10px
    /// arrow while it's the sort. The arrow sits on the lane's inner side,
    /// so no title moves: before the right-aligned Amount, after the rest.
    fn title(&self, column: TransactionColumn, window: &Window) -> AnyElement {
        let name = title_name(column);
        let direction = self
            .sorted
            .filter(|(sorted, _)| *sorted == column)
            .map(|(_, descending)| descending);
        let label = match direction {
            Some(true) => format!("{name}, sorted descending"),
            Some(false) => format!("{name}, sorted ascending"),
            None => name.to_owned(),
        };
        let focus = self.focus.as_ref().and_then(|handles| {
            TransactionColumn::ALL
                .iter()
                .position(|other| *other == column)
                .map(|index| handles[index].clone())
        });
        let lead = column == TransactionColumn::Amount;
        let arrow = || {
            direction.map(|descending| {
                div()
                    .id(SharedString::from(format!(
                        "{}-{}-arrow",
                        self.id,
                        lane_name(column)
                    )))
                    .test_support()
                    .flex()
                    .flex_none()
                    .child(
                        Glyph::ChevronDown
                            .render_at(spacing::S2_5)
                            .text_color(SORTED_COLOR)
                            .when(!descending, |this| {
                                this.with_transformation(Transformation::rotate(radians(
                                    std::f32::consts::PI,
                                )))
                            }),
                    )
            })
        };
        let title = div()
            .id(column.element_id())
            .test_support()
            .aria_label(SharedString::from(label))
            .flex()
            .min_w_0()
            .items_center()
            .gap(spacing::S1)
            .rounded(radius::SM)
            .text_role(typography::META)
            .text_color(if direction.is_some() {
                SORTED_COLOR
            } else {
                TITLE_COLOR
            })
            .when(lead, |this| this.children(arrow()))
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(name),
            )
            .when(!lead, |this| this.children(arrow()))
            .when_some(self.on_sort.clone(), |this, handler| {
                let keyed = handler.clone();
                this.cursor_pointer()
                    .on_click(move |_, window, cx| handler(column, SortedBy::Click, window, cx))
                    .when_some(focus.clone(), |this, focus| {
                        this.track_focus(&focus)
                            // Only Tab focuses a title, as in the 0.1 table.
                            .on_any_mouse_down(|_, window, _| window.prevent_default())
                            .key_context(TITLE_CONTEXT)
                            .on_action(move |_: &Confirm, window, cx| {
                                cx.stop_propagation();
                                keyed(column, SortedBy::Key, window, cx)
                            })
                    })
            });
        match &focus {
            Some(focus) if self.on_sort.is_some() => title
                .focus_visible_ring(focus, FocusRingPlacement::Outside, window)
                .into_any_element(),
            _ => title.into_any_element(),
        }
    }
}

/// A lane's name in element ids, as [`super::LedgerRow`] names its lanes.
fn lane_name(column: TransactionColumn) -> &'static str {
    match column {
        TransactionColumn::Date => "date",
        TransactionColumn::Merchant => "description",
        TransactionColumn::Category => "category",
        TransactionColumn::Account => "account",
        TransactionColumn::Amount => "amount",
    }
}

impl RenderOnce for LedgerHeader {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let lane = |column: TransactionColumn| {
            div()
                .id(SharedString::from(format!(
                    "{}-{}",
                    self.id,
                    lane_name(column)
                )))
                .test_support()
                .flex()
                .items_center()
                .child(self.title(column, window))
        };
        div()
            .id(self.id.clone())
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S4)
            .w_full()
            .h(size::ROW)
            .px(spacing::S6)
            .shadow(vec![divider(color::HAIRLINE).box_shadow()])
            // The select box's lane, empty in the header.
            .child(div().flex_none().w(size::ICON))
            .child(
                lane(TransactionColumn::Date)
                    .flex_none()
                    .w(size::COLUMN_DATE),
            )
            .child(lane(TransactionColumn::Merchant).flex_1().min_w_0())
            .child(
                lane(TransactionColumn::Category)
                    .flex_none()
                    .w(size::COLUMN_CATEGORY),
            )
            .when(self.account_column, |this| {
                this.child(
                    lane(TransactionColumn::Account)
                        .flex_none()
                        .w(size::COLUMN_ACCOUNT),
                )
            })
            .child(
                lane(TransactionColumn::Amount)
                    .flex_none()
                    .justify_end()
                    .w(size::COLUMN_AMOUNT),
            )
    }
}

/// What the footer's left lane says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FooterLeft {
    /// A sentence at rest: "Newest rows: Current account 16 Nov".
    Said(SharedString),
    /// What just changed, with Undo (⌘Z).
    Undo(SharedString),
    /// A write that failed, with at most one action.
    Failed {
        message: SharedString,
        action: Option<SharedString>,
    },
    /// The selection bar's count and total.
    Selected {
        count: SharedString,
        total: SharedString,
    },
}

/// The Ledger's 40px `sheet-footer` footer, in two lanes that never swap.
#[derive(IntoElement)]
pub struct LedgerFooter {
    id: SharedString,
    left: Option<FooterLeft>,
    on_undo: Option<ClickHandler>,
    on_failed_action: Option<ClickHandler>,
    hints: Vec<(SharedString, SharedString)>,
    actions: Vec<AnyElement>,
}

impl LedgerFooter {
    /// An empty footer.
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            left: None,
            on_undo: None,
            on_failed_action: None,
            hints: Vec::new(),
            actions: Vec::new(),
        }
    }

    /// What the left lane says.
    pub fn left(mut self, left: FooterLeft) -> Self {
        self.left = Some(left);
        self
    }

    /// Runs `handler` on Undo.
    pub fn on_undo(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_undo = Some(Box::new(handler));
        self
    }

    /// Runs `handler` on a failure's action.
    pub fn on_failed_action(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_failed_action = Some(Box::new(handler));
        self
    }

    /// Adds a key hint to the right lane ("J K" "move").
    pub fn hint(mut self, keys: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.hints.push((keys.into(), label.into()));
        self
    }

    /// Adds an action to the right lane; any action hides the hints.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

/// The footer's `hairline` above it, inset so it takes no room.
fn hairline_above() -> Shadow {
    Shadow {
        offset_y: px(1.),
        ..divider(color::HAIRLINE)
    }
}

/// Meta text in `color`, cut short with an ellipsis.
fn meta(text: impl Into<SharedString>, color: Rgba) -> gpui_kit::Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .text_ellipsis()
        .overflow_hidden()
        .text_role(typography::META)
        .text_color(color)
        .child(text.into())
}

impl RenderOnce for LedgerFooter {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = self.id;
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));
        let label = self.left.as_ref().map(|left| match left {
            FooterLeft::Said(text) | FooterLeft::Undo(text) => text.clone(),
            FooterLeft::Failed { message, .. } => message.clone(),
            FooterLeft::Selected { count, total } => format!("{count} {total}").into(),
        });
        let mut left = div()
            .id(part("left"))
            .test_support()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(spacing::S2)
            .when_some(label, |this, label| this.aria_label(label));
        match self.left {
            None => {}
            Some(FooterLeft::Said(text)) => {
                left = left.child(
                    meta(text, FOOTER_QUIET_COLOR)
                        .id(part("left-text"))
                        .test_support(),
                );
            }
            Some(FooterLeft::Undo(message)) => {
                left = left
                    .child(
                        Glyph::Check
                            .render_at(spacing::S3_5)
                            .flex_none()
                            .text_color(FOOTER_QUIET_COLOR),
                    )
                    .child(meta(message, FOOTER_TEXT_COLOR).flex_shrink(1.))
                    .child(
                        div()
                            .id(part("undo"))
                            .test_support()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(spacing::S1_5)
                            .h(spacing::S6)
                            .px(spacing::S2)
                            .rounded(radius::SM)
                            .shadow(vec![shadow::HAIRLINE_STRONG.box_shadow()])
                            .cursor_pointer()
                            .hover(|style| style.bg(color::SURFACE_HOVER))
                            .text_role(typography::META)
                            .child(
                                div()
                                    .text_color(color::INK)
                                    .font_weight(weight::MEDIUM)
                                    .child("Undo"),
                            )
                            .child(div().text_color(HINT_COLOR).child("⌘Z"))
                            .when_some(self.on_undo, |this, handler| {
                                this.on_click(move |event, window, cx| handler(event, window, cx))
                            }),
                    );
            }
            Some(FooterLeft::Failed { message, action }) => {
                left = left
                    .child(
                        div()
                            .id(part("failed-icon"))
                            .test_support()
                            .flex()
                            .flex_none()
                            .child(
                                Glyph::Alert
                                    .render_at(spacing::S3_5)
                                    .text_color(FAILED_COLOR),
                            ),
                    )
                    .child(meta(message, FOOTER_TEXT_COLOR).flex_shrink(1.))
                    .when_some(action, |this, action| {
                        this.child(
                            Button::new(part("failed-action"), action)
                                .with_variant(ButtonVariant::V0_2Quiet)
                                .with_surface(color::SHEET_FOOTER)
                                .when_some(self.on_failed_action, |this, handler| {
                                    this.on_click(move |event, window, cx| {
                                        handler(event, window, cx)
                                    })
                                }),
                        )
                    });
            }
            Some(FooterLeft::Selected { count, total }) => {
                left = left
                    .child(meta(count, FOOTER_TEXT_COLOR).flex_none())
                    .child(meta(total, FOOTER_QUIET_COLOR).flex_none());
            }
        }
        let hints = (self.actions.is_empty() && !self.hints.is_empty()).then(|| {
            let line = self
                .hints
                .iter()
                .map(|(keys, label)| format!("{keys} {label}"))
                .collect::<Vec<_>>()
                .join(" · ");
            meta(line.clone(), HINT_COLOR)
                .id(part("hints"))
                .test_support()
                .aria_label(SharedString::from(line))
        });
        let right = div()
            .id(part("right"))
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S2)
            .children(hints)
            .children(self.actions);
        div()
            .id(id.clone())
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .gap(spacing::S5)
            .w_full()
            .h(size::LEDGER_FOOTER)
            .px(spacing::S6)
            .bg(color::SHEET_FOOTER)
            .shadow(vec![hairline_above().box_shadow()])
            .child(left)
            .child(right)
    }
}

#[cfg(test)]
mod tests;

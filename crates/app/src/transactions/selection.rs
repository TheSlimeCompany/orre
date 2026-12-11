//! The table's selection: which transactions are selected, which row the
//! keyboard is on (the focused row), and where a ⇧ range starts. Held by
//! id, not by row position, so it survives the list changing around it.
//!
//! Rows are *picked* (SLI-153) by X, ⌘-click, ⇧ or setting several at
//! once: they're checked and the footer becomes the selection bar, and the
//! focus then moves alone. With nothing picked, one row is selected under
//! the focus and goes where it goes: the row a click or J/K lands on.

use std::collections::BTreeSet;

use crate::ui::list::{self, Move};

/// What a click on a row does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickKind {
    /// A plain click: select only this row.
    Replace,
    /// ⌘-click (Ctrl on Linux and Windows): add or remove this row.
    Toggle,
    /// ⇧-click: select from the anchor to this row.
    Extend,
}

/// The selected rows, the keyboard row and the range anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection<Id: Copy + Ord> {
    selected: BTreeSet<Id>,
    current: Option<Id>,
    anchor: Option<Id>,
    picked: bool,
}

impl<Id: Copy + Ord> Default for Selection<Id> {
    fn default() -> Self {
        Self {
            selected: BTreeSet::new(),
            current: None,
            anchor: None,
            picked: false,
        }
    }
}

impl<Id: Copy + Ord> Selection<Id> {
    /// Selects exactly `ids`; the last one becomes the keyboard row and the
    /// anchor. Several are picked; one is the row under the focus.
    pub fn set(&mut self, ids: impl IntoIterator<Item = Id>) {
        self.selected = BTreeSet::new();
        for id in ids {
            self.selected.insert(id);
            self.current = Some(id);
        }
        self.anchor = self.current;
        self.picked = self.selected.len() > 1;
    }

    /// A click on `id`. `order` is the rows' display order, for ranges.
    pub fn click(&mut self, id: Id, kind: ClickKind, order: &[Id]) {
        match kind {
            ClickKind::Replace => self.set([id]),
            ClickKind::Toggle => {
                if !self.selected.remove(&id) {
                    self.selected.insert(id);
                }
                self.current = Some(id);
                self.anchor = Some(id);
                self.picked = true;
            }
            ClickKind::Extend => {
                let anchor = self.anchor.unwrap_or(id);
                self.selected = range(order, anchor, id).into_iter().collect();
                self.current = Some(id);
                self.anchor = Some(anchor);
                self.picked = true;
            }
        }
    }

    /// Moves the keyboard row through `order` ([`list::step`]: stopping at
    /// the ends; with no keyboard row yet, down and Home start at the first
    /// row and up and End at the last) and selects it; a [`Move::Extend`]
    /// selects the range from the anchor to it (⇧↑/⇧↓).
    pub fn move_by(&mut self, to: Move, order: &[Id]) {
        let Some(target) = list::step(order, self.current.as_ref(), to) else {
            return;
        };
        let kind = if to.extends() {
            ClickKind::Extend
        } else {
            ClickKind::Replace
        };
        self.click(target, kind, order);
    }

    /// Moves the keyboard row through `order` as [`Self::move_by`] does,
    /// but leaves the selection and the anchor as they are (⌘↑/⌘↓): the
    /// keyboard's way to reach a row that ⌘-click would add. A selection
    /// the focus leaves behind is picked.
    pub fn move_cursor(&mut self, to: Move, order: &[Id]) {
        if let Some(target) = list::step(order, self.current.as_ref(), to) {
            self.current = Some(target);
            self.picked |= !self.selected.is_empty();
        }
    }

    /// Adds the keyboard row to the selection, or removes it, as ⌘-click on
    /// it does (Space). Does nothing, and says so, when there's no keyboard
    /// row in `order`.
    pub fn toggle_current(&mut self, order: &[Id]) -> bool {
        let Some(id) = self.current.filter(|id| order.contains(id)) else {
            return false;
        };
        self.click(id, ClickKind::Toggle, order);
        true
    }

    /// Selects nothing; the keyboard row stays where it was.
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = self.current;
        self.picked = false;
    }

    /// Selects nothing and puts the keyboard row down: no row in hand.
    pub fn release(&mut self) {
        self.selected.clear();
        self.current = None;
        self.anchor = None;
        self.picked = false;
    }

    /// Whether rows are picked (X, ⌘-click, ⇧, or several set), rather
    /// than one row selected under the focus.
    pub fn is_picked(&self) -> bool {
        self.picked && !self.selected.is_empty()
    }

    /// J/K, ↑↓, Home and End: moves the focus through `order`. Picked rows
    /// stay as they are; with none, the selected row goes with the focus.
    pub fn move_focus(&mut self, to: Move, order: &[Id]) {
        if self.is_picked() {
            self.move_cursor(to, order);
        } else if let Some(target) = list::step(order, self.current.as_ref(), to) {
            self.set([target]);
        }
    }

    /// X: picks the focused row, or unpicks it once rows are picked. Does
    /// nothing, and says so, when there's no focused row in `order`.
    pub fn pick_current(&mut self, order: &[Id]) -> bool {
        let Some(id) = self.current.filter(|id| order.contains(id)) else {
            return false;
        };
        if self.is_picked() {
            self.click(id, ClickKind::Toggle, order);
        } else {
            self.selected = BTreeSet::from([id]);
            self.anchor = Some(id);
            self.picked = true;
        }
        true
    }

    /// ⇧J/⇧K, ⇧↑⇧↓: picks the range from the anchor (the focused row when
    /// nothing is picked) to the row `step` rows from the focus.
    pub fn extend_focus(&mut self, step: isize, order: &[Id]) {
        if !self.is_picked() {
            self.anchor = self.current;
        }
        self.move_by(Move::Extend(step), order);
    }

    pub fn contains(&self, id: Id) -> bool {
        self.selected.contains(&id)
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// The row the keyboard is on.
    pub fn current(&self) -> Option<Id> {
        self.current
    }

    /// The selected ids in display `order`.
    pub fn in_order<'a>(&'a self, order: &'a [Id]) -> impl Iterator<Item = Id> + 'a {
        order
            .iter()
            .copied()
            .filter(|id| self.selected.contains(id))
    }
}

fn position<Id: Copy + Ord>(order: &[Id], id: Id) -> Option<usize> {
    order.iter().position(|candidate| *candidate == id)
}

/// The ids from `from` to `to` in `order`, whichever comes first; just `to`
/// when `from` isn't in `order`, and nothing when `to` isn't.
fn range<Id: Copy + Ord>(order: &[Id], from: Id, to: Id) -> Vec<Id> {
    match (position(order, from), position(order, to)) {
        (Some(a), Some(b)) => order[a.min(b)..=a.max(b)].to_vec(),
        (None, Some(_)) => vec![to],
        (_, None) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: [u8; 5] = [10, 20, 30, 40, 50];

    fn selected(selection: &Selection<u8>) -> Vec<u8> {
        selection.in_order(&ORDER).collect()
    }

    // Picked rows (SLI-153): X, ⌘-click, ⇧ and a set of several pick rows;
    // a plain click, or a focus move with nothing picked, keeps one row
    // selected under the focus without picking it.

    #[test]
    fn a_click_or_a_set_of_one_selects_without_picking() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        assert!(!selection.is_picked());
        selection.set([30]);
        assert!(!selection.is_picked());
        selection.set([30, 40]);
        assert!(selection.is_picked(), "several rows set are picked");
    }

    #[test]
    fn toggle_and_extend_clicks_pick() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Toggle, &ORDER);
        assert!(selection.is_picked());
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        selection.click(30, ClickKind::Extend, &ORDER);
        assert!(selection.is_picked());
        assert_eq!(selected(&selection), [20, 30]);
    }

    #[test]
    fn with_nothing_picked_the_focus_takes_the_selection_along() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        selection.move_focus(Move::DOWN, &ORDER);
        assert_eq!(selection.current(), Some(30));
        assert_eq!(selected(&selection), [30]);
        assert!(!selection.is_picked());
    }

    #[test]
    fn with_rows_picked_the_focus_moves_alone() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        assert!(selection.pick_current(&ORDER));
        selection.move_focus(Move::DOWN, &ORDER);
        selection.move_focus(Move::DOWN, &ORDER);
        assert_eq!(selection.current(), Some(40));
        assert_eq!(selected(&selection), [20], "the pick stays");
        selection.move_focus(Move::Last, &ORDER);
        assert_eq!(selection.current(), Some(50));
        assert_eq!(selected(&selection), [20]);
    }

    #[test]
    fn x_picks_the_focused_row_then_unpicks_it() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        assert!(selection.pick_current(&ORDER));
        assert_eq!(
            selected(&selection),
            [20],
            "the focused row is picked, not dropped"
        );
        assert!(selection.is_picked());
        selection.move_focus(Move::DOWN, &ORDER);
        assert!(selection.pick_current(&ORDER));
        assert_eq!(selected(&selection), [20, 30]);
        assert!(selection.pick_current(&ORDER));
        assert_eq!(selected(&selection), [20]);
        selection.move_focus(Move::UP, &ORDER);
        assert!(selection.pick_current(&ORDER));
        assert!(selection.is_empty() && !selection.is_picked());
        assert_eq!(selection.current(), Some(20), "the focus stays");
    }

    #[test]
    fn a_selection_the_command_arrows_leave_behind_is_picked() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        selection.move_cursor(Move::DOWN, &ORDER);
        assert!(selection.is_picked());
        assert!(selection.pick_current(&ORDER));
        assert_eq!(selected(&selection), [20, 30]);
    }

    #[test]
    fn x_with_no_focus_does_nothing() {
        let mut selection = Selection::<u8>::default();
        assert!(!selection.pick_current(&ORDER));
        assert!(selection.is_empty());
    }

    #[test]
    fn extending_from_the_focus_picks_the_range() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        selection.move_focus(Move::DOWN, &ORDER);
        selection.extend_focus(1, &ORDER);
        assert_eq!(selected(&selection), [30, 40], "from the focused row");
        assert!(selection.is_picked());
        selection.extend_focus(1, &ORDER);
        assert_eq!(selected(&selection), [30, 40, 50]);
        selection.extend_focus(-1, &ORDER);
        assert_eq!(selected(&selection), [30, 40]);
    }

    #[test]
    fn clearing_unpicks() {
        let mut selection = Selection::default();
        selection.set([20, 30]);
        selection.clear();
        assert!(!selection.is_picked());
        selection.set([20, 30]);
        selection.release();
        assert!(!selection.is_picked());
    }

    #[test]
    fn a_plain_click_replaces_the_selection() {
        let mut selection = Selection::default();
        selection.set([10, 20]);
        selection.click(40, ClickKind::Replace, &ORDER);
        assert_eq!(selected(&selection), [40]);
        assert_eq!(selection.current(), Some(40));
    }

    #[test]
    fn toggle_adds_and_removes() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        selection.click(40, ClickKind::Toggle, &ORDER);
        assert_eq!(selected(&selection), [20, 40]);
        selection.click(20, ClickKind::Toggle, &ORDER);
        assert_eq!(selected(&selection), [40]);
    }

    #[test]
    fn extend_selects_from_the_anchor_either_way() {
        let mut selection = Selection::default();
        selection.click(30, ClickKind::Replace, &ORDER);
        selection.click(50, ClickKind::Extend, &ORDER);
        assert_eq!(selected(&selection), [30, 40, 50]);
        // The anchor stays put, so the range can flip direction.
        selection.click(10, ClickKind::Extend, &ORDER);
        assert_eq!(selected(&selection), [10, 20, 30]);
    }

    #[test]
    fn extend_without_an_anchor_selects_the_row() {
        let mut selection = Selection::default();
        selection.click(40, ClickKind::Extend, &ORDER);
        assert_eq!(selected(&selection), [40]);
    }

    #[test]
    fn keyboard_moves_stop_at_the_ends() {
        let mut selection = Selection::default();
        selection.move_by(Move::DOWN, &ORDER);
        assert_eq!(
            selected(&selection),
            [10],
            "down with nothing selected starts at the top"
        );
        selection.move_by(Move::UP, &ORDER);
        assert_eq!(selected(&selection), [10]);
        selection.move_by(Move::By(10), &ORDER);
        assert_eq!(selected(&selection), [50]);
        selection.move_by(Move::Extend(-1), &ORDER);
        assert_eq!(selected(&selection), [40, 50]);
    }

    #[test]
    fn home_and_end_go_to_the_ends_and_select_only_that_row() {
        let mut selection = Selection::default();
        // Home with no keyboard row yet starts at the top, as ↓ does.
        selection.move_by(Move::First, &ORDER);
        assert_eq!(selected(&selection), [10]);
        selection.move_by(Move::Extend(1), &ORDER);
        assert_eq!(selected(&selection), [10, 20]);
        selection.move_by(Move::Last, &ORDER);
        assert_eq!(selected(&selection), [50]);
    }

    #[test]
    fn up_with_nothing_selected_starts_at_the_bottom() {
        let mut selection = Selection::default();
        selection.move_by(Move::UP, &ORDER);
        assert_eq!(selected(&selection), [50]);
    }

    #[test]
    fn clear_keeps_the_keyboard_row() {
        let mut selection = Selection::default();
        selection.set([20, 30]);
        selection.clear();
        assert!(selection.is_empty());
        assert_eq!(selection.current(), Some(30));
        selection.move_by(Move::DOWN, &ORDER);
        assert_eq!(selected(&selection), [40]);
    }

    #[test]
    fn release_puts_the_keyboard_row_down_too() {
        let mut selection = Selection::default();
        selection.set([20, 30]);
        selection.release();
        assert!(selection.is_empty());
        assert_eq!(selection.current(), None);
        selection.move_by(Move::DOWN, &ORDER);
        assert_eq!(
            selected(&selection),
            [10],
            "the keys start again at the top"
        );
    }

    #[test]
    fn the_cursor_moves_without_the_selection_and_toggle_adds_its_row() {
        let mut selection = Selection::default();
        selection.click(20, ClickKind::Replace, &ORDER);
        selection.move_cursor(Move::DOWN, &ORDER);
        selection.move_cursor(Move::DOWN, &ORDER);
        assert_eq!(selected(&selection), [20], "⌘↓ leaves the selection");
        assert_eq!(selection.current(), Some(40));
        assert!(selection.toggle_current(&ORDER));
        assert_eq!(selected(&selection), [20, 40], "not 30 between them");
        selection.move_cursor(Move::UP, &ORDER);
        selection.move_cursor(Move::UP, &ORDER);
        assert!(selection.toggle_current(&ORDER));
        assert_eq!(
            selected(&selection),
            [40],
            "Space on a selected row removes it"
        );
        // Stopping at the ends, as every list does.
        selection.move_cursor(Move::By(-10), &ORDER);
        assert_eq!(selection.current(), Some(10));
    }

    #[test]
    fn toggle_without_a_listed_cursor_row_does_nothing() {
        let mut selection = Selection::default();
        assert!(!selection.toggle_current(&ORDER));
        selection.set([20]);
        // The row has gone from the list.
        assert!(!selection.toggle_current(&[10, 30]));
        assert_eq!(selection.len(), 1);
    }

    #[test]
    fn empty_order_is_a_no_op() {
        let mut selection = Selection::<u8>::default();
        selection.move_by(Move::DOWN, &[]);
        assert!(selection.is_empty());
    }
}

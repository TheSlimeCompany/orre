//! E and T on the Ledger (SLI-153), each through its existing write.
//!
//! E asks for a reason in a popover under the row (the opened row, else
//! the focused one), composed from the menu list and the reasons the
//! Exclude dialog names; ↵ with a reason calls [`TransactionsView::exclude`].
//! "Other…" needs details, so it hands over to the Exclude dialog
//! (`TransactionsEvent::ExcludeRequested`). With several rows picked, E
//! writes nothing and the footer says to exclude one row at a time: core
//! excludes one row per change.
//!
//! T marks two picked rows as a transfer (`mark_selected_as_transfer`), or
//! confirms the suggested pair the row is in (`decide_transfer`); anything
//! else writes nothing and the footer says why.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, TestSupportExt as _, Window, div,
};
use orre_core::exclusion::ExclusionReason;
use orre_core::id::TransactionId;
use orre_core::reporting::pairing;
use orre_core::transfer::{Action, TransferStatus};

use super::ledger::FooterNote;
use super::source::reason_label;
use super::{TransactionsEvent, TransactionsView, transfer};
use crate::ui::menu::{MenuGroup, MenuList, MenuOption, SelectState};

/// The reason popover's element id.
pub(super) const EXCLUDE_POPOVER: &str = "exclude-popover";

/// What the footer says to E with rows picked.
pub(super) const EXCLUDE_ONE: &str = "Exclude one row at a time";

/// What the footer says to T with no pair to mark.
pub(super) const PICK_TWO: &str = "Pick both sides of a transfer with X, then press T";

/// What the footer says to T on two picked rows that can't pair.
pub(super) const NOT_A_PAIR: &str = "These two rows can't be a transfer";

/// What the footer says to T on a confirmed pair.
pub(super) const ALREADY_A_TRANSFER: &str = "Already a confirmed transfer";

/// What the footer says when the exclusion was refused.
pub(super) const EXCLUDE_FAILED: &str = "Couldn't exclude the row · nothing changed";

/// What the footer says when marking two rows as a transfer was refused.
pub(super) const MARK_FAILED: &str = "Couldn't mark the transfer · nothing changed";

/// What the footer says when confirming a suggested pair was refused.
pub(super) const CONFIRM_FAILED: &str = "Couldn't confirm the transfer · nothing changed";

/// The reasons the popover offers, as the Exclude dialog does.
const REASONS: [ExclusionReason; 4] = [
    ExclusionReason::Duplicate,
    ExclusionReason::BankError,
    ExclusionReason::Disputed,
    ExclusionReason::Other,
];

/// A reason's key in the popover.
pub(super) fn reason_key(reason: ExclusionReason) -> &'static str {
    match reason {
        ExclusionReason::Duplicate => "duplicate",
        ExclusionReason::BankError => "bank_error",
        ExclusionReason::Disputed => "disputed",
        ExclusionReason::Other => "other",
        ExclusionReason::Superseded => "superseded",
    }
}

fn reason_groups() -> Vec<MenuGroup> {
    let options = REASONS
        .into_iter()
        .map(|reason| {
            let option = MenuOption::new(reason_key(reason), reason_label(reason));
            if reason == ExclusionReason::Other {
                option.hint("needs details")
            } else {
                option
            }
        })
        .collect();
    vec![MenuGroup::new(None, options)]
}

/// The reason popover: which row it excludes, and its highlight.
pub(super) struct ExcludePopover {
    pub(super) row: TransactionId,
    state: SelectState,
}

impl TransactionsView {
    /// The row E and T act on with nothing picked: the opened row, else
    /// the focused one.
    fn row_in_hand(&self) -> Option<TransactionId> {
        self.opened
            .as_ref()
            .map(|opened| opened.row)
            .or_else(|| self.selection.current())
    }

    /// Says `note` in the footer's left lane until the focus moves.
    fn say(&mut self, note: &'static str, cx: &mut Context<Self>) {
        self.footer_note = Some(FooterNote::Said(note.into()));
        cx.notify();
    }

    /// Says in the footer that a write was refused: the write said its
    /// error only where the hidden side pane would show it.
    fn say_failed(&mut self, message: &'static str, cx: &mut Context<Self>) {
        self.footer_note = Some(FooterNote::Failed(message.into()));
        cx.notify();
    }

    /// T, or the selection bar's "Mark as transfer": marks the picked
    /// pair, saying a refusal in the footer.
    pub(super) fn mark_picked_as_transfer(&mut self, cx: &mut Context<Self>) {
        self.footer_note = None;
        if !self.mark_selected_as_transfer(cx) {
            self.say_failed(MARK_FAILED, cx);
        }
    }

    /// E: asks for a reason under the row in hand.
    pub(super) fn exclude_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.footer_note = None;
        if self.selection.is_picked() && self.selection.len() > 1 {
            self.say(EXCLUDE_ONE, cx);
            return;
        }
        let Some(row) = self.row_in_hand() else {
            return;
        };
        if self.menu.is_some() {
            self.close(window, cx);
        }
        let mut state = SelectState::new(cx);
        state.set_open(true, None, window, cx);
        self.exclude_popover = Some(ExcludePopover { row, state });
        cx.notify();
    }

    /// Lets the reason popover go, writing nothing.
    pub(super) fn dismiss_exclude(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.exclude_popover.take().is_some() {
            self.focus.clone().focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn move_reason(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(popover) = &mut self.exclude_popover {
            popover.state.move_highlight(&reason_groups(), step);
            cx.notify();
        }
    }

    /// ↵ or a click on a reason: excludes the row with it, through
    /// [`TransactionsView::exclude`]; "Other…" opens the Exclude dialog.
    fn choose_reason(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reason) = REASONS
            .into_iter()
            .find(|reason| reason_key(*reason) == key.as_ref())
        else {
            return;
        };
        let Some(popover) = self.exclude_popover.take() else {
            return;
        };
        self.focus.clone().focus(window, cx);
        if reason == ExclusionReason::Other {
            cx.emit(TransactionsEvent::ExcludeRequested(popover.row));
        } else if self.exclude(popover.row, reason, None, cx).is_err() {
            self.say_failed(EXCLUDE_FAILED, cx);
        } else if self.opened.as_ref().map(|opened| opened.row) == Some(popover.row) {
            self.drop_opened(cx);
        }
        cx.notify();
    }

    /// The reason popover, if it's on row `id`.
    pub(super) fn render_exclude_popover(
        &self,
        id: TransactionId,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let popover = self
            .exclude_popover
            .as_ref()
            .filter(|popover| popover.row == id)?;
        let (moved, chosen, dismissed) = (
            cx.entity().downgrade(),
            cx.entity().downgrade(),
            cx.entity().downgrade(),
        );
        let list = MenuList::new("Reason", reason_groups(), None, &popover.state)
            .own_keys()
            .on_move(move |step, _, cx| {
                moved.update(cx, |this, cx| this.move_reason(step, cx)).ok();
            })
            .on_choose(move |key, window, cx| {
                chosen
                    .update(cx, |this, cx| this.choose_reason(key, window, cx))
                    .ok();
            })
            .on_dismiss(move |window, cx| {
                dismissed
                    .update(cx, |this, cx| this.dismiss_exclude(window, cx))
                    .ok();
            });
        Some(
            div()
                .id(EXCLUDE_POPOVER)
                .test_support()
                .child(list)
                .into_any_element(),
        )
    }

    /// T: marks two picked rows as a transfer, or confirms the suggested
    /// pair the row in hand is in; else the footer says why.
    pub(super) fn transfer_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.footer_note = None;
        if self.menu.is_some() {
            self.close(window, cx);
        }
        if self.selection.is_picked() {
            if self.markable_selection().is_some() {
                self.mark_picked_as_transfer(cx);
            } else if self.selection.len() == 2 {
                self.say(NOT_A_PAIR, cx);
            } else {
                self.say(PICK_TWO, cx);
            }
            return;
        }
        let Some(row) = self
            .row_in_hand()
            .and_then(|id| self.register.row(id))
            .cloned()
        else {
            return;
        };
        let decision = pairing::pair(&self.register, &row).map(|pair| {
            (
                pair.status,
                pair.partner.is_some(),
                pair.group,
                pair.confirm,
            )
        });
        match decision {
            Some((TransferStatus::Confirmed, ..)) => self.say(ALREADY_A_TRANSFER, cx),
            Some((TransferStatus::Suggested, true, group, Ok(()))) => {
                if self
                    .try_decide_transfer(&row, group, Action::Confirm, cx)
                    .is_err()
                {
                    self.say_failed(CONFIRM_FAILED, cx);
                }
            }
            Some((TransferStatus::Suggested, true, _, Err(blocked))) => {
                self.footer_note = Some(FooterNote::Said(transfer::blocked_text(blocked).into()));
                cx.notify();
            }
            _ => self.say(PICK_TWO, cx),
        }
    }

    /// Wraps row `id`'s element with the reason popover under it, when
    /// the popover is on it.
    pub(super) fn with_exclude_popover(
        &self,
        id: TransactionId,
        row: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.render_exclude_popover(id, cx) {
            Some(popover) => div()
                .relative()
                .w_full()
                .child(row)
                .child(crate::ui::menu::below(
                    crate::theme::tokens::v0_2::size::ROW,
                    popover,
                ))
                .into_any_element(),
            None => row,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_the_popover_offers_has_its_own_key() {
        let keys: std::collections::BTreeSet<_> = REASONS.into_iter().map(reason_key).collect();
        assert_eq!(keys.len(), REASONS.len());
    }
}

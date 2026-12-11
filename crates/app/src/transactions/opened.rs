//! The opened row (SLI-153): Space (or a double-click) opens a row's own
//! fields under it (Name, Tags, Note) as drafts in their own text fields,
//! which save nothing on blur. Save writes the changed ones at once, as
//! one change, through `edit::save_details` and nothing else; Cancel, esc,
//! closing the row or moving away write nothing, and a refused save keeps
//! the drafts with the footer saying so.
//!
//! What Save sends: `Some` only for a field the user changed (`Some(name)`
//! pins the name as the user's), and the tags as a whole set built at Save
//! time from the row's tags as they are then, with the user's additions and
//! removals applied, never the set the row had when it opened.

use std::collections::BTreeSet;

use gpui_kit::component::input::{self, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, TestSupportExt as _, Window, div,
};
use orre_core::edit::{self, DetailsEdit};
use orre_core::id::{ChangeBatchId, TagId, TransactionId};
use orre_core::reporting::register::RegisterRow;
use orre_core::tag;

use super::write::{Offer, Policy, Said};
use super::{Menu, TransactionsView, UndoAction};
use crate::accounts::new_account::sentence;
use crate::format;
use crate::theme::tokens::size as size_v0_1;
use crate::theme::tokens::v0_2::{color, size, spacing, typography};
use crate::ui::field::{FieldWell, box_shadows, error_caption_v0_2, text_input_v0_2};
use crate::ui::ledger_row::{BankFact, NOTE_WIDTH, OpenedRow, ring};
use crate::ui::menu;
use crate::ui::tag::{AddTagPill, TagPill};
use crate::ui::text::TextRoleExt as _;

/// The "+ Tag" pill's element id.
pub(super) const ADD_TAG: &str = "opened-add-tag";

/// Which field of the opened row core refused, from its error: the
/// footer names it and the field says why under itself (Pablo, point 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The name, with core's reason as a sentence.
    Name(SharedString),
    /// The note, with core's reason as a sentence.
    Note(SharedString),
    /// A tag (one deleted while the row was open).
    Tags,
    /// No one field: the database refused the save.
    Row,
}

/// What the Tags field says when a tag was refused.
const TAGS_REFUSED: &str = "A tag here no longer exists. Take it off, then save again.";

impl Refused {
    fn of(error: &edit::Error) -> Self {
        match error {
            edit::Error::MerchantName(reason) => Self::Name(sentence(&reason.to_string())),
            edit::Error::Note(reason) => Self::Note(sentence(&reason.to_string())),
            edit::Error::Tag(_) | edit::Error::TagName(_) => Self::Tags,
            _ => Self::Row,
        }
    }

    /// What the footer says.
    pub(super) fn message(&self) -> &'static str {
        match self {
            Self::Name(_) => "Couldn't save the name · nothing changed",
            Self::Note(_) => "Couldn't save the note · nothing changed",
            Self::Tags => "Couldn't save the tags · nothing changed",
            Self::Row => "Couldn't save the row · nothing changed",
        }
    }

    /// What the refused field says under itself, if one was.
    fn caption(&self, field: Field) -> Option<SharedString> {
        match (self, field) {
            (Self::Name(reason), Field::Name) | (Self::Note(reason), Field::Note) => {
                Some(reason.clone())
            }
            (Self::Tags, Field::Tags) => Some(TAGS_REFUSED.into()),
            _ => None,
        }
    }
}

/// The opened row's fields, as their errors name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Tags,
    Note,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Tags => "tags",
            Self::Note => "note",
        }
    }
}

/// The Note field's placeholder (`DESIGN.md`, the opened row).
const NOTE_PLACEHOLDER: &str = "AI clients never see notes, at any access level.";

/// The opened row: which row, its drafts, and what they started as.
pub(super) struct Opened {
    pub(super) row: TransactionId,
    pub(super) name: Entity<InputState>,
    pub(super) note: Entity<InputState>,
    pub(super) tag_focus: FocusHandle,
    name_was: String,
    note_was: String,
    tags_was: Vec<TagId>,
    added: BTreeSet<TagId>,
    removed: BTreeSet<TagId>,
}

/// The fields a draft changes, as Save sends them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Changed {
    name: Option<String>,
    note: Option<String>,
    tags: bool,
}

impl Changed {
    fn any(&self) -> bool {
        self.name.is_some() || self.note.is_some() || self.tags
    }

    /// "Name and note changed": what the foot and the undo offer say.
    fn said(&self) -> Option<String> {
        let fields = [
            self.name.is_some().then_some("name"),
            self.tags.then_some("tags"),
            self.note.is_some().then_some("note"),
        ];
        let list = match fields {
            [None, None, None] => return None,
            [Some(one), None, None] | [None, Some(one), None] | [None, None, Some(one)] => {
                one.to_owned()
            }
            [Some(first), Some(last), None]
            | [Some(first), None, Some(last)]
            | [None, Some(first), Some(last)] => format!("{first} and {last}"),
            [Some(first), Some(second), Some(last)] => format!("{first}, {second} and {last}"),
        };
        let mut said = format!("{list} changed");
        said[..1].make_ascii_uppercase();
        Some(said)
    }
}

impl Opened {
    fn new(row: &RegisterRow, window: &mut Window, cx: &mut App) -> Self {
        let name_was = row.merchant.clone();
        let note_was = row.note.clone().unwrap_or_default();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name_was.clone()));
        let note = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(NOTE_PLACEHOLDER)
                .default_value(note_was.clone())
        });
        Self {
            row: row.id,
            name,
            note,
            // Between Name and Note in the tab order.
            tag_focus: cx.focus_handle().tab_stop(true),
            name_was,
            note_was,
            tags_was: row.tags.clone(),
            added: BTreeSet::new(),
            removed: BTreeSet::new(),
        }
    }

    /// The tags the draft shows: the row's as it opened, less the ones
    /// taken off, then the ones added.
    pub(super) fn tags(&self) -> Vec<TagId> {
        self.tags_was
            .iter()
            .filter(|tag| !self.removed.contains(tag))
            .chain(self.added.iter())
            .copied()
            .collect()
    }

    /// Adds `tag` to the draft, or takes it off.
    pub(super) fn toggle(&mut self, tag: TagId) {
        let on = self.tags().contains(&tag);
        match (on, self.tags_was.contains(&tag)) {
            (true, true) => {
                self.removed.insert(tag);
            }
            (true, false) => {
                self.added.remove(&tag);
            }
            (false, true) => {
                self.removed.remove(&tag);
            }
            (false, false) => {
                self.added.insert(tag);
            }
        }
    }

    /// What the drafts change, trimmed: spaces alone change nothing (a
    /// `Some(name)` with a trailing space would pin the name as the user's).
    fn changed(&self, cx: &App) -> Changed {
        let draft = |field: &Entity<InputState>, was: &str| {
            let text = field.read(cx).value().trim().to_owned();
            (text != was.trim()).then_some(text)
        };
        Changed {
            name: draft(&self.name, &self.name_was),
            note: draft(&self.note, &self.note_was),
            tags: !self.added.is_empty() || !self.removed.is_empty(),
        }
    }

    /// The whole tag set to save: the row's tags as they are now in `db`,
    /// with the draft's additions and removals.
    fn tags_now(
        db: &orre_core::db::Database,
        row: TransactionId,
        added: &BTreeSet<TagId>,
        removed: &BTreeSet<TagId>,
    ) -> Result<BTreeSet<TagId>, tag::Error> {
        let mut tags: BTreeSet<TagId> = tag::tags_of(db, row)?
            .into_iter()
            .map(|tag| tag.id)
            .filter(|id| !removed.contains(id))
            .collect();
        tags.extend(added.iter().copied());
        Ok(tags)
    }
}

impl TransactionsView {
    /// Space: opens the focused row, or closes the open one.
    pub(super) fn toggle_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opened.is_some() {
            self.close_opened(window, cx);
        } else if let Some(id) = self.selection.current() {
            self.open_row(id, window, cx);
        }
    }

    /// Opens row `id` under itself, the keys in its Name field.
    pub(super) fn open_row(
        &mut self,
        id: TransactionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.register.row(id).cloned() else {
            return;
        };
        if self.menu.is_some() {
            self.close(window, cx);
        }
        if self.selection.current() != Some(id) {
            self.selection.set([id]);
        }
        self.unsaved = None;
        let opened = Opened::new(&row, window, cx);
        opened.name.update(cx, |name, cx| name.focus(window, cx));
        self.opened = Some(opened);
        self.keep_whole = Some(id);
        self.list.remeasure();
        cx.notify();
    }

    /// Closes the opened row, writing nothing, the keys back on the rows.
    pub(super) fn close_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drop_opened(cx) {
            self.focus.clone().focus(window, cx);
        }
    }

    /// Lets the opened row go, writing nothing: the user moved away.
    pub(super) fn drop_opened(&mut self, cx: &mut Context<Self>) -> bool {
        if self.opened.take().is_none() {
            return false;
        }
        if matches!(self.menu, Some(Menu::Tags)) {
            self.menu = None;
            self.menu_state.dismiss();
        }
        if matches!(self.unsaved, Some(super::ledger::Unsaved::Opened(_))) {
            self.unsaved = None;
        }
        self.list.remeasure();
        cx.notify();
        true
    }

    /// Moving the focus off the opened row lets it go.
    pub(super) fn drop_opened_unless_current(&mut self, cx: &mut Context<Self>) {
        if self
            .opened
            .as_ref()
            .is_some_and(|opened| Some(opened.row) != self.selection.current())
        {
            self.drop_opened(cx);
        }
    }

    /// ↵ or Save: writes the changed fields as one change through
    /// `edit::save_details`. Saved, the row closes and the footer offers
    /// Undo; refused, the drafts stay and the footer says so.
    pub(super) fn save_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A tag added here and since deleted (gone from the register, its
        // pill with it) drops out, so it can't refuse every Save.
        let register = &self.register;
        if let Some(opened) = &mut self.opened {
            opened.added.retain(|tag| register.tag(*tag).is_some());
        }
        let Some(opened) = &self.opened else {
            return;
        };
        let changed = opened.changed(cx);
        if !changed.any() {
            self.close_opened(window, cx);
            return;
        }
        let row = opened.row;
        let (added, removed) = (opened.added.clone(), opened.removed.clone());
        let message: SharedString = changed.said().unwrap_or_default().into();
        let Changed { name, note, tags } = changed;
        let policy = Policy::new(Said::Logged)
            .log("couldn't save the opened row")
            .undo(move |batch: &Option<ChangeBatchId>| match batch {
                Some(batch) => Offer::Show(UndoAction::Batch(*batch), message),
                None => Offer::Keep,
            });
        let mut refused = Refused::Row;
        let which = &mut refused;
        let saved = self.write(policy, cx, move |db| {
            let saved = (|| {
                let tags = if tags {
                    Some(Opened::tags_now(db, row, &added, &removed)?)
                } else {
                    None
                };
                // The opened row changes no Entry field (SLI-204's Details).
                let edit = DetailsEdit {
                    name,
                    note,
                    tags,
                    entry: None,
                };
                edit::save_details(db, row, &edit)
            })();
            if let Err(error) = &saved {
                *which = Refused::of(error);
            }
            saved
        });
        if saved.is_ok() {
            self.close_opened(window, cx);
        } else {
            self.unsaved = Some(super::ledger::Unsaved::Opened(refused));
            cx.notify();
        }
    }

    /// The opened row under row `id`.
    pub(super) fn render_opened(
        &self,
        row: &RegisterRow,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(opened) = self.opened.as_ref().filter(|opened| opened.row == row.id) else {
            return div().into_any_element();
        };
        let id = row.id;
        let changed = opened.changed(cx);
        let refused = match &self.unsaved {
            Some(super::ledger::Unsaved::Opened(refused)) => Some(refused),
            _ => None,
        };
        let caption = |field: Field| refused.and_then(|refused| refused.caption(field));
        let with_caption = |field: Field, element: AnyElement| {
            let caption = caption(field).map(|text| {
                error_caption_v0_2(text)
                    .id(SharedString::from(format!(
                        "txn-{id}-opened-{}-error",
                        field.key()
                    )))
                    .test_support()
            });
            div()
                .flex()
                .flex_col()
                .gap(spacing::S1_5)
                .child(element)
                .children(caption)
        };
        let refused = |field: Field| caption(field).is_some();
        let fields = div()
            .flex()
            .flex_col()
            .gap(spacing::S3)
            // The fields' own keys, caught on the way down to them; an open
            // tag menu keeps its own.
            .capture_action(cx.listener(|this, _: &input::Enter, window, cx| {
                if this.menu.is_none() {
                    cx.stop_propagation();
                    this.save_opened(window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &input::Escape, window, cx| {
                if this.menu.is_none() {
                    cx.stop_propagation();
                    this.close_opened(window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &input::IndentInline, window, cx| {
                if this.menu.is_none() {
                    cx.stop_propagation();
                    window.focus_next(cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &input::OutdentInline, window, cx| {
                if this.menu.is_none() {
                    cx.stop_propagation();
                    window.focus_prev(cx);
                }
            }))
            .child(labelled(
                "Name",
                with_caption(
                    Field::Name,
                    div()
                        .w(size::FIELD_SHORT)
                        .child(field(&opened.name, refused(Field::Name), window, cx))
                        .into_any_element(),
                ),
            ))
            .child(labelled(
                "Tags",
                with_caption(Field::Tags, self.render_tags(opened, cx)),
            ))
            .child(labelled(
                "Note",
                with_caption(
                    Field::Note,
                    div()
                        .w(NOTE_WIDTH)
                        .child(field(&opened.note, refused(Field::Note), window, cx))
                        .into_any_element(),
                ),
            ));
        let text = row.description.clone();
        OpenedRow::new(format!("txn-{id}-opened"))
            .account_column(self.account_column())
            .user_fields(fields)
            .bank_facts(BankFact::new("Text", text))
            .bank_facts(BankFact::new(
                "Posted",
                format::list_date(row.date, self.today),
            ))
            .history(None)
            .when_some(changed.said(), |this, said| {
                this.status(format!("{said}, not saved"))
            })
            .can_save(changed.any())
            .on_exclude(cx.listener(|this, _, window, cx| this.exclude_key(window, cx)))
            .on_transfer(cx.listener(|this, _, window, cx| this.transfer_key(window, cx)))
            .on_cancel(cx.listener(|this, _, window, cx| this.close_opened(window, cx)))
            .on_save(cx.listener(|this, _, window, cx| this.save_opened(window, cx)))
            .into_any_element()
    }

    /// The draft's tags as pills, then "+ Tag" with its menu.
    fn render_tags(&self, opened: &Opened, cx: &mut Context<Self>) -> AnyElement {
        let pills: Vec<AnyElement> = opened
            .tags()
            .into_iter()
            .filter_map(|id| {
                let tag = self.register.tag(id)?;
                Some(
                    TagPill::new(
                        SharedString::from(format!("opened-tag-{id}")),
                        tag.name.clone(),
                    )
                    .private(tag.private)
                    .on_remove(cx.listener(move |this, _, _, cx| {
                        if let Some(opened) = &mut this.opened {
                            opened.toggle(id);
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                )
            })
            .collect();
        let open = self.menu == Some(Menu::Tags);
        let add = AddTagPill::new(ADD_TAG, &opened.tag_focus)
            .ring(color::INDICATOR)
            .open(open)
            .on_click(cx.listener(TransactionsView::keyboard_toggle(Menu::Tags)));
        let add = div()
            .relative()
            .flex_none()
            .child(self.menu_trigger(Menu::Tags, add, cx))
            .when(open, |this| {
                this.child(menu::below(
                    // Under the "+ Tag" pill, a 0.1 part like its menu.
                    size_v0_1::CONTROL_SM + spacing::S1,
                    self.menu_list(Menu::Tags, cx),
                ))
            });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(spacing::S1)
            .w(size::FIELD_SHORT)
            .children(pills)
            .child(add)
            .into_any_element()
    }
}

/// A field's edges: the well's own while focused or in error, else a 1px
/// `indicator` edge, so the fields read as fields on the `surface` panel
/// (Pablo, point 6).
fn field_edges(focused: bool, error: bool) -> [Option<crate::theme::tokens::shadow::Shadow>; 2] {
    if focused || error {
        FieldWell {
            error,
            ..FieldWell::default()
        }
        .edges(focused)
    } else {
        [Some(ring(1., color::INDICATOR)), None]
    }
}

/// `state` as an opened-row field: a 0.2 well with [`field_edges`].
fn field(
    state: &Entity<InputState>,
    error: bool,
    window: &Window,
    cx: &App,
) -> gpui_kit::component::input::Input {
    let focused = gpui_kit::Focusable::focus_handle(state.read(cx), cx).is_focused(window);
    text_input_v0_2(state, FieldWell::default(), window, cx)
        .shadow(box_shadows(field_edges(focused, error)))
}

/// `field` under its label, in `text-meta` `muted`.
fn labelled(label: &'static str, field: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(spacing::S1)
        .child(
            div()
                .text_role(typography::META)
                .text_color(color::MUTED)
                .child(label),
        )
        .child(field)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::v0_2::shadow;

    /// Pablo, point 6: at rest the opened row's fields wear a 1px
    /// `indicator` edge; focus and error keep the field's own edges.
    #[test]
    fn the_fields_wear_an_indicator_edge_at_rest() {
        let rest = crate::ui::ledger_row::ring(1., color::INDICATOR);
        assert_eq!(field_edges(false, false), [Some(rest), None]);
        let well = FieldWell::default();
        assert_eq!(field_edges(true, false), well.edges(true));
        assert_eq!(field_edges(false, true), [Some(shadow::FIELD_ERROR), None]);
        assert_eq!(field_edges(true, true), [Some(shadow::FIELD_ERROR), None]);
    }
}

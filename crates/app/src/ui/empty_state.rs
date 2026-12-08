//! The empty state (`docs/DESIGN.md` → "Components" → **Empty state**,
//! Paper `13L-0`): what a place shows when it has nothing in it yet, and the
//! shortcuts that get something there.
//!
//! [`EmptyState::v0_2`] opts into the 0.2 look (`DESIGN.md` → "Empty and
//! error block"); [`EmptyState::new`] keeps the 0.1 box.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, Rgba, SharedString, Styled as _,
    Window, div,
};

use crate::theme::tokens::typography::TextRole;
use crate::theme::tokens::{color, radius, size, spacing, typography, v0_2, weight};
use crate::ui::icon::Glyph;
use crate::ui::kbd::Kbd;
use crate::ui::text::TextRoleExt as _;

/// The title: body type at medium weight, in `text-strong`.
const TITLE: TextRole = TextRole {
    weight: weight::MEDIUM,
    ..typography::BODY
};

/// A dashed 1px `border-strong` box, radius 8, 16px block and 14px inline
/// padding, 10px between its parts: the title (12/16 500 `text-strong`), the
/// body (caption type, `text-muted`, wrapping) and a list of shortcuts, each
/// a key cap and what it does, 6px apart.
///
/// [`size::PANEL`] wide, as drawn. Presentation only: the shortcuts are hints,
/// and their bindings live in the keymap.
#[derive(IntoElement)]
pub struct EmptyState {
    title: SharedString,
    body: Option<SharedString>,
    shortcuts: Vec<(SharedString, SharedString)>,
    /// `Some`: the 0.2 block.
    v0_2: Option<Block02>,
}

/// What the 0.2 block adds: its icon, whether it reports an error, the
/// system message and the actions.
struct Block02 {
    icon: Glyph,
    error: bool,
    detail: Option<SharedString>,
    actions: Vec<AnyElement>,
}

/// The 0.2 block's gap from the icon well to the title.
const WELL_TO_TITLE: gpui_kit::Pixels = v0_2::spacing::S2;

/// The 0.2 well's fill and icon colour (`DESIGN.md` → "Empty and error
/// block"): `track` and `ink-2` when empty, `broken-tint` and `broken` for
/// an error.
pub(crate) fn well_v0_2(error: bool) -> (Rgba, Rgba) {
    if error {
        (v0_2::color::BROKEN_TINT, v0_2::color::BROKEN)
    } else {
        (v0_2::color::TRACK, v0_2::color::INK_2)
    }
}

impl EmptyState {
    /// An empty state with a title only.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            body: None,
            shortcuts: Vec::new(),
            v0_2: None,
        }
    }

    /// The 0.2 empty block (`DESIGN.md` → "Empty and error block"),
    /// centred where the content would be: a 40px `radius-full` well with
    /// `icon` at 18px, the title in `text-title` 500 `ink`, the
    /// [`body`](Self::body) sentence in `text-label` / `leading-body`
    /// `muted`, centred and about 440 wide, and the
    /// [`action`](Self::action)s 8px below. Shortcut lists are 0.1 only; in
    /// 0.2 a key sits on its button.
    pub fn v0_2(icon: Glyph, title: impl Into<SharedString>) -> Self {
        Self {
            v0_2: Some(Block02 {
                icon,
                error: false,
                detail: None,
                actions: Vec::new(),
            }),
            ..Self::new(title)
        }
    }

    /// Makes a 0.2 block an error: the well turns `broken-tint` with a
    /// `broken` icon. Only for [`v0_2`](Self::v0_2) blocks: debug builds
    /// panic on a 0.1 box, which has no well.
    pub fn error(mut self, error: bool) -> Self {
        debug_assert!(
            self.v0_2.is_some(),
            "error() only applies to an EmptyState::v0_2 block"
        );
        if let Some(block) = self.v0_2.as_mut() {
            block.error = error;
        }
        self
    }

    /// The system message under a 0.2 error's sentence, in mono. Only for
    /// [`v0_2`](Self::v0_2) blocks: debug builds panic on a 0.1 box.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        debug_assert!(
            self.v0_2.is_some(),
            "detail() only applies to an EmptyState::v0_2 block"
        );
        if let Some(block) = self.v0_2.as_mut() {
            block.detail = Some(detail.into());
        }
        self
    }

    /// Adds a button after the 0.2 block's others: the large primary, quiet
    /// buttons, or a secondary "Try again". Only for [`v0_2`](Self::v0_2)
    /// blocks: debug builds panic on a 0.1 box, which lists shortcuts
    /// instead.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        debug_assert!(
            self.v0_2.is_some(),
            "action() only applies to an EmptyState::v0_2 block"
        );
        if let Some(block) = self.v0_2.as_mut() {
            block.actions.push(action.into_any_element());
        }
        self
    }

    /// One or two sentences under the title: why it's empty, or what fills it.
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Adds a shortcut after the others: `keys` as written on the key cap
    /// ("⌘I") and what it does ("Import a statement").
    pub fn shortcut(
        mut self,
        keys: impl Into<SharedString>,
        action: impl Into<SharedString>,
    ) -> Self {
        self.shortcuts.push((keys.into(), action.into()));
        self
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }
}

impl RenderOnce for EmptyState {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        if let Some(block) = self.v0_2.take() {
            return render_v0_2(block, self.title, self.body).into_any_element();
        }
        let mut state = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(spacing::S2_5)
            .w(size::PANEL)
            .py(spacing::S4)
            .px(spacing::S3_5)
            .rounded(radius::SURFACE)
            .border(size::HAIRLINE)
            .border_dashed()
            .border_color(color::BORDER_STRONG)
            .child(
                div()
                    .text_role(TITLE)
                    .text_color(color::TEXT_STRONG)
                    .child(self.title),
            );
        if let Some(body) = self.body {
            state = state.child(
                div()
                    .text_role(typography::CAPTION)
                    .text_color(color::TEXT_MUTED)
                    .child(body),
            );
        }
        if !self.shortcuts.is_empty() {
            state = state.child(div().flex().flex_col().gap(spacing::S1_5).children(
                self.shortcuts.into_iter().map(|(keys, action)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(spacing::S2)
                        .child(Kbd::new(keys))
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_role(typography::CAPTION)
                                .text_color(color::TEXT_MUTED)
                                .child(action),
                        )
                }),
            ));
        }
        state.into_any_element()
    }
}

/// The 0.2 block: 8px from the well to the title (design answer, SLI-171
/// fix 1), 4px from the title to the sentence (not in `DESIGN.md`; the
/// spacing table's tight pair), the actions 8px below.
fn render_v0_2(block: Block02, title: SharedString, body: Option<SharedString>) -> gpui_kit::Div {
    let (well, icon) = well_v0_2(block.error);
    let title_role = TextRole {
        weight: v0_2::weight::MEDIUM,
        ..v0_2::typography::TITLE
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(v0_2::size::EMPTY_WELL)
                .rounded(v0_2::radius::FULL)
                .bg(well)
                .child(
                    block
                        .icon
                        .render_at(v0_2::size::EMPTY_ICON)
                        .text_color(icon),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(v0_2::spacing::S1)
                .pt(WELL_TO_TITLE)
                .max_w(v0_2::size::EMPTY_MEASURE)
                .child(
                    div()
                        .text_role(title_role)
                        .text_color(v0_2::color::INK)
                        .text_center()
                        .child(title),
                )
                .when_some(body, |this, body| {
                    this.child(
                        div()
                            .text_role(v0_2::typography::LABEL_RUNNING)
                            .text_color(v0_2::color::MUTED)
                            .text_center()
                            .child(body),
                    )
                })
                .when_some(block.detail, |this, detail| {
                    this.child(
                        div()
                            .text_role(v0_2::typography::CODE)
                            .text_color(v0_2::color::MUTED)
                            .text_center()
                            .child(detail),
                    )
                }),
        )
        .when(!block.actions.is_empty(), |this| {
            this.child(
                div()
                    .flex()
                    .items_center()
                    .gap(v0_2::spacing::S2)
                    .pt(v0_2::spacing::S2)
                    .children(block.actions),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{contrast, over};

    #[test]
    fn the_0_2_title_sits_8px_under_the_well() {
        assert_eq!(WELL_TO_TITLE, gpui_kit::px(8.));
    }

    #[test]
    fn the_0_2_block_is_opt_in() {
        assert!(EmptyState::new("Nothing yet").v0_2.is_none());
        let block = EmptyState::v0_2(Glyph::Inbox, "Nothing to review")
            .body("Every row in November has a category.")
            .error(true)
            .detail("x")
            .action(gpui_kit::div());
        let block = block.v0_2.expect("a 0.2 block");
        assert!(block.error);
        assert_eq!(block.detail.as_deref(), Some("x"));
        assert_eq!(block.actions.len(), 1);
    }

    #[test]
    #[should_panic(expected = "only applies to an EmptyState::v0_2 block")]
    fn error_on_a_0_1_box_is_caught() {
        let _ = EmptyState::new("Nothing yet").error(true);
    }

    #[test]
    #[should_panic(expected = "only applies to an EmptyState::v0_2 block")]
    fn detail_on_a_0_1_box_is_caught() {
        let _ = EmptyState::new("Nothing yet").detail("x");
    }

    #[test]
    #[should_panic(expected = "only applies to an EmptyState::v0_2 block")]
    fn action_on_a_0_1_box_is_caught() {
        let _ = EmptyState::new("Nothing yet").action(gpui_kit::div());
    }

    #[test]
    fn the_0_2_block_reads_on_ground_and_surface() {
        // "Nothing yet" sits on `ground`, "All done" on `surface`.
        for (surface, name) in [
            (v0_2::color::GROUND, "ground"),
            (v0_2::color::SURFACE, "surface"),
        ] {
            let title = contrast(v0_2::color::INK, surface);
            assert!(title >= 4.5, "title on {name}: {title:.2}:1");
            let sentence = contrast(v0_2::color::MUTED, surface);
            assert!(sentence >= 4.5, "sentence on {name}: {sentence:.2}:1");
            for error in [false, true] {
                let (well, icon) = well_v0_2(error);
                let ratio = contrast(icon, over(well, surface));
                assert!(ratio >= 3., "icon (error {error}) on {name}: {ratio:.2}:1");
            }
        }
    }
}

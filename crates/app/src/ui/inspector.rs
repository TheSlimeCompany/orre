//! The inspector's building blocks (`docs/DESIGN.md` → "Transactions";
//! Paper `1A0-0`, and the account inspector `8GJ-0`): 14px sections divided
//! by hairlines, a header with a display figure, and section titles.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use crate::theme::tokens::{color, size, spacing, typography};
use crate::ui::text::TextRoleExt as _;
use crate::ui::tracked::Tracked;

/// A section: 14px padding; below the first, a `hairline` above it.
pub fn section(divided: bool) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .p(spacing::S3_5)
        .when(divided, |this| {
            this.border_t(size::HAIRLINE).border_color(color::HAIRLINE)
        })
}

/// A section's title: section-title type in `text`.
pub fn section_title(title: impl Into<SharedString>) -> gpui_kit::Div {
    div()
        .text_role(typography::SECTION_TITLE)
        .text_color(color::TEXT)
        .child(title.into())
}

/// A section's title row, 24px, with `trailing` (an outline button, a
/// total) at its end (Paper `8GJ-0`: Balances, Pots).
pub fn section_title_row(
    title: impl Into<SharedString>,
    trailing: Option<AnyElement>,
) -> gpui_kit::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(size::CONTROL_SM)
        .child(section_title(title).flex_1().min_w_0())
        .children(trailing)
}

/// The header: the title (13/16 600), a display figure and a caption.
///
/// The title and figure are [`Tracked`] for their roles' tracking, so a
/// title too long for the inspector is clipped rather than wrapped (D5
/// finding; `docs/DESIGN.md` → "Letter spacing").
pub fn header(
    title: impl Into<SharedString>,
    figure: Option<String>,
    caption: Option<AnyElement>,
) -> gpui_kit::Div {
    header_with(title, figure, false, caption)
}

/// [`header`] with the figure struck through in `text-muted`: an excluded
/// transaction's (D6.3, Paper `3FE-0`).
pub fn struck_header(
    title: impl Into<SharedString>,
    figure: String,
    caption: Option<AnyElement>,
) -> gpui_kit::Div {
    header_with(title, Some(figure), true, caption)
}

fn header_with(
    title: impl Into<SharedString>,
    figure: Option<String>,
    struck: bool,
    caption: Option<AnyElement>,
) -> gpui_kit::Div {
    section(false)
        .gap(spacing::S1)
        .child(
            div()
                .flex()
                .min_w_0()
                .overflow_hidden()
                .text_color(color::TEXT)
                .child(Tracked::new(typography::TITLE, title)),
        )
        .when_some(figure, |this, figure| {
            this.child(
                div()
                    .flex()
                    .text_color(if struck {
                        color::TEXT_MUTED
                    } else {
                        color::TEXT
                    })
                    .child(Tracked::new(typography::DISPLAY_FIGURE, figure).struck(struck)),
            )
        })
        .children(caption)
}

/// A caption: 11/14 `text-muted`, wrapping (B9).
pub fn caption(text: impl IntoElement) -> gpui_kit::Div {
    div()
        .text_role(typography::CAPTION)
        .text_color(color::TEXT_MUTED)
        .child(text)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Context, InteractiveElement as _, IntoElement, Render, TestAppContext, Window};

    use super::*;

    const CAPTION: &str = "caption";

    /// An inspector holding a header whose caption is too long for one line.
    struct Harness;

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().flex_col().w(size::INSPECTOR).child(header(
                "Everyday account",
                None,
                Some(
                    caption("No balance yet: add one below, or import a file that has balances.")
                        .debug_selector(|| CAPTION.into())
                        .into_any_element(),
                ),
            ))
        }
    }

    /// A caption wraps within the inspector rather than running past its
    /// edge (B9; SLI-88).
    #[gpui_kit::test]
    fn a_long_caption_wraps_within_the_inspector(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Harness);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds(CAPTION).expect("caption is drawn");

        assert!(bounds.right() <= size::INSPECTOR, "{bounds:?}");
        assert!(
            bounds.size.height > typography::CAPTION.line_height,
            "{bounds:?}"
        );
    }
}

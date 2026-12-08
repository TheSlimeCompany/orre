//! The 0.2 board: the 0.2 tokens (`design/0.2/`) and the opt-in 0.2
//! primitives (`docs/DESIGN.md`, Paper file "Orre 0.2", page "Design
//! system"): the nav item, the button variants, the field well and the empty
//! and error block. Drawn on `ground`, as 0.2 screens are, below the 0.1
//! boards, which it leaves as they were.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Pixels,
    Rgba, SharedString, Styled as _, Window, div,
};

use super::{Showcase, caption, group, groups, section};
use crate::theme::tokens::typography::TextRole;
use crate::theme::tokens::v0_2::{color, radius, size, spacing, typography};
use crate::ui::PreviewState;
use crate::ui::button::{Button, ButtonVariant, IconButton, IconButtonSize};
use crate::ui::empty_state::EmptyState;
use crate::ui::field::{FieldWell, box_shadows, text_input_v0_2};
use crate::ui::icon::Glyph;
use crate::ui::nav_item::NavItem;
use crate::ui::text::{CasedText as _, TextRoleExt as _};

/// The 0.2 fields' state.
pub(super) struct State {
    plain: Entity<InputState>,
    error: Entity<InputState>,
    dialog: Entity<InputState>,
}

impl State {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Showcase>) -> Self {
        Self {
            plain: cx.new(|cx| InputState::new(window, cx).placeholder("Search words or amounts")),
            error: cx.new(|cx| InputState::new(window, cx).default_value("2,184.36")),
            dialog: cx.new(|cx| InputState::new(window, cx).default_value("Joint account")),
        }
    }
}

pub(super) fn board(view: &mut Showcase, window: &mut Window, cx: &mut Context<Showcase>) -> Div {
    super::board(
        "Orre 0.2 · Design system",
        "0.2 tokens and primitives",
        "The 0.2 system beside 0.1: tokens from design/0.2 and the opt-in 0.2 nav item, buttons, field and empty block. Nothing in the app uses them yet.",
        [
            section("0.2 colour", colours()),
            section("0.2 type", type_roles()),
            section("0.2 sizes", sizes()),
            section("0.2 nav item", nav()),
            section("0.2 buttons", buttons()),
            section("0.2 field", fields(&view.v0_2, window, cx)),
            section("0.2 empty and error", empty_states()),
        ],
    )
    .bg(color::GROUND)
}

// Tokens.

const COLOURS: [(&str, Rgba); 42] = [
    ("ground", color::GROUND),
    ("sidebar", color::SIDEBAR),
    ("surface", color::SURFACE),
    ("surface-hover", color::SURFACE_HOVER),
    ("sheet-footer", color::SHEET_FOOTER),
    ("well", color::WELL),
    ("hairline", color::HAIRLINE),
    ("hairline-soft", color::HAIRLINE_SOFT),
    ("hairline-strong", color::HAIRLINE_STRONG),
    ("highlight", color::HIGHLIGHT),
    ("scrim", color::SCRIM),
    ("track", color::TRACK),
    ("window-control", color::WINDOW_CONTROL),
    ("ink", color::INK),
    ("ink-2", color::INK_2),
    ("muted", color::MUTED),
    ("faint", color::FAINT),
    ("indicator", color::INDICATOR),
    ("accent", color::ACCENT),
    ("accent-hover", color::ACCENT_HOVER),
    ("accent-pressed", color::ACCENT_PRESSED),
    ("accent-text", color::ACCENT_TEXT),
    ("accent-soft", color::ACCENT_SOFT),
    ("accent-tint", color::ACCENT_TINT),
    ("on-accent", color::ON_ACCENT),
    ("on-accent-key", color::ON_ACCENT_KEY),
    ("attention", color::ATTENTION),
    ("broken", color::BROKEN),
    ("broken-tint", color::BROKEN_TINT),
    ("on-broken", color::ON_BROKEN),
    ("broken-hover", color::BROKEN_HOVER),
    ("broken-pressed", color::BROKEN_PRESSED),
    ("broken-edge", color::BROKEN_EDGE),
    ("cat-1", color::CAT_1),
    ("cat-2", color::CAT_2),
    ("cat-3", color::CAT_3),
    ("cat-4", color::CAT_4),
    ("cat-5", color::CAT_5),
    ("cat-6", color::CAT_6),
    ("cat-7", color::CAT_7),
    ("cat-8", color::CAT_8),
    ("pence", color::PENCE),
];

/// `color` as `#RRGGBB`, or `#RRGGBBAA` when translucent.
fn hex(color: Rgba) -> String {
    let byte = |channel: f32| (channel * 255.).round() as u8;
    let rgb = format!(
        "#{:02X}{:02X}{:02X}",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    );
    if color.a < 1. {
        format!("{rgb}{:02X}", byte(color.a))
    } else {
        rgb
    }
}

/// A token's name and value: the name in `ink-2` label type, the value in
/// `muted` meta.
fn token_row(name: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(spacing::S2)
        .child(
            div()
                .flex_1()
                .text_role(typography::LABEL)
                .text_color(color::INK_2)
                .child(name.into()),
        )
        .child(
            div()
                .text_role(typography::META)
                .text_color(color::MUTED)
                .child(value.into()),
        )
}

fn colours() -> impl IntoElement {
    groups().children(COLOURS.chunks(11).map(|column| {
        div()
            .flex()
            .flex_col()
            .gap(spacing::S2)
            .w(size::SIDEBAR)
            .children(column.iter().map(|(name, value)| {
                div()
                    .flex()
                    .items_center()
                    .gap(spacing::S2)
                    .child(
                        div()
                            .flex_none()
                            .size(spacing::S6)
                            .rounded(radius::SM)
                            .bg(*value)
                            .shadow(vec![
                                crate::theme::tokens::v0_2::shadow::HAIRLINE_STRONG.box_shadow(),
                            ]),
                    )
                    .child(token_row(*name, hex(*value)).flex_1())
            }))
    }))
}

const ROLES: [(&str, TextRole, &str); 13] = [
    ("key-cap", typography::KEY_CAP, "⌘K"),
    ("meta", typography::META, "Closes 30 Nov"),
    ("code", typography::CODE, "orre mcp --client pi"),
    ("label", typography::LABEL, "Pret A Manger"),
    (
        "label · running",
        typography::LABEL_RUNNING,
        "Every row in November has a category.",
    ),
    ("body", typography::BODY, "Home"),
    ("title", typography::TITLE, "Nothing to review"),
    ("wordmark", typography::WORDMARK, "Orre"),
    ("figure", typography::FIGURE, "£2,840.00"),
    ("key", typography::KEY, "−£1,204.10"),
    ("display", typography::DISPLAY, "£18,402"),
    ("display-lg", typography::DISPLAY_LG, "€3,120"),
    ("hero", typography::HERO, "£412.25"),
];

fn type_roles() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(spacing::S3)
        .children(ROLES.iter().map(|(name, role, sample)| {
            div()
                .flex()
                .items_baseline()
                .gap(spacing::S6)
                .child(div().flex_none().w(size::SIDEBAR).child(token_row(
                    *name,
                    format!(
                        "{}/{} {}",
                        f32::from(role.size),
                        f32::from(role.line_height),
                        role.family
                    ),
                )))
                .child(
                    div()
                        .text_role(*role)
                        .text_color(color::INK)
                        .child(role.cased(*sample)),
                )
        }))
}

fn sizes() -> impl IntoElement {
    let rows: [(&str, Pixels); 16] = [
        ("control", size::CONTROL),
        ("control-lg", size::CONTROL_LG),
        ("row", size::ROW),
        ("icon-button", size::ICON_BUTTON),
        ("cell-editor", size::CELL_EDITOR),
        ("key-cap", size::KEY_CAP),
        ("icon", size::ICON),
        ("sidebar", size::SIDEBAR),
        ("dialog", size::DIALOG),
        ("dialog-narrow", size::DIALOG_NARROW),
        ("sheet", size::SHEET),
        ("column", size::COLUMN),
        ("radius-sm", radius::SM),
        ("radius-md", radius::MD),
        ("radius-lg", radius::LG),
        ("radius-window", radius::WINDOW),
    ];
    groups().children(rows.chunks(8).map(|column| {
        div()
            .flex()
            .flex_col()
            .gap(spacing::S2)
            .w(size::SIDEBAR)
            .children(
                column
                    .iter()
                    .map(|(name, value)| token_row(*name, format!("{}px", f32::from(*value)))),
            )
    }))
}

// Primitives.

/// A `sidebar` panel holding nav items, 2px apart, as the sidebar stacks
/// them.
fn sidebar(items: impl IntoIterator<Item = NavItem>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(spacing::S0_5)
        .w(size::SIDEBAR)
        .p(spacing::S3)
        .bg(color::SIDEBAR)
        .rounded(radius::LG)
        .children(items)
}

fn nav() -> impl IntoElement {
    let item = |id: &'static str| NavItem::new(id, Glyph::Inbox, "Ledger").shortcut("⌘2");
    let states: [(&str, NavItem); 5] = [
        ("Default", item("nav-default")),
        ("Hover", item("nav-hover").preview(PreviewState::Hovered)),
        ("Current", item("nav-current").current(true)),
        (
            "Keyboard focus",
            item("nav-focus").preview(PreviewState::FocusVisible),
        ),
        (
            "Current + focus",
            item("nav-current-focus")
                .current(true)
                .preview(PreviewState::FocusVisible),
        ),
    ];
    groups()
        .children(
            states
                .into_iter()
                .map(|(title, item)| group(title, sidebar([item]))),
        )
        .child(group(
            "Live: places and foot",
            sidebar([
                NavItem::new("nav-home", Glyph::Inbox, "Home")
                    .shortcut("⌘1")
                    .current(true),
                NavItem::new("nav-ledger", Glyph::Lines, "Ledger").shortcut("⌘2"),
                NavItem::new("nav-accounts", Glyph::Account, "Accounts").shortcut("⌘3"),
                NavItem::new("nav-import", Glyph::Download, "Import a file").shortcut("⌘I"),
                NavItem::new("nav-settings", Glyph::Settings, "Settings").shortcut("⌘,"),
            ]),
        ))
}

/// The button matrix's columns.
const STATES: [(&str, Option<PreviewState>, bool); 5] = [
    ("Default", None, false),
    ("Hover", Some(PreviewState::Hovered), false),
    ("Pressed", Some(PreviewState::Pressed), false),
    ("Focus", Some(PreviewState::FocusVisible), false),
    ("Disabled", None, true),
];

fn buttons() -> impl IntoElement {
    let rows: [(&str, ButtonVariant, &str, Option<&str>); 5] = [
        (
            "Primary",
            ButtonVariant::V0_2Primary,
            "Import a file",
            Some("⌘I"),
        ),
        (
            "Secondary",
            ButtonVariant::V0_2Secondary,
            "Try again",
            Some("↵"),
        ),
        (
            "Quiet",
            ButtonVariant::V0_2Quiet,
            "Search all months",
            Some("A"),
        ),
        (
            "Ghost",
            ButtonVariant::V0_2Ghost,
            "Clear selection",
            Some("esc"),
        ),
        (
            "Destructive",
            ButtonVariant::V0_2Destructive,
            "Delete 312 rows",
            None,
        ),
    ];
    let header = div()
        .flex()
        .gap(spacing::S6)
        .child(div().w(size::POPOVER))
        .children(STATES.iter().map(|(title, ..)| {
            div()
                .flex_1()
                .text_role(typography::META)
                .text_color(color::FAINT)
                .child(*title)
        }));
    let row = |name: &'static str, cells: Vec<AnyElement>| {
        div()
            .flex()
            .items_center()
            .gap(spacing::S6)
            .child(
                div()
                    .flex_none()
                    .w(size::POPOVER)
                    .text_role(typography::LABEL)
                    .text_color(color::INK_2)
                    .child(name),
            )
            .children(
                cells
                    .into_iter()
                    .map(|cell| div().flex().flex_1().child(cell)),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(spacing::S4)
        .child(header)
        .children(rows.into_iter().map(|(name, variant, label, keys)| {
            row(
                name,
                STATES
                    .iter()
                    .map(|(state, preview, disabled)| {
                        Button::new(SharedString::from(format!("v02-{name}-{state}")), label)
                            .with_variant(variant)
                            .when_some(keys, |this, keys| this.shortcut(keys))
                            .when_some(*preview, |this, state| this.preview(state))
                            .disabled(*disabled)
                            .into_any_element()
                    })
                    .collect(),
            )
        }))
        .child(row(
            "Icon",
            STATES
                .iter()
                .map(|(state, preview, disabled)| {
                    IconButton::new(
                        SharedString::from(format!("v02-icon-{state}")),
                        Glyph::Settings,
                        "Settings",
                    )
                    .with_size(IconButtonSize::V0_2)
                    .when_some(*preview, |this, state| this.preview(state))
                    .disabled(*disabled)
                    .into_any_element()
                })
                .collect(),
        ))
        .child(row(
            "Quiet on surface",
            vec![
                div()
                    .p(spacing::S3)
                    .rounded(radius::LG)
                    .bg(color::SURFACE)
                    .child(
                        Button::new("v02-quiet-surface", "Reconcile")
                            .with_variant(ButtonVariant::V0_2Quiet)
                            .with_surface(color::SURFACE),
                    )
                    .into_any_element(),
            ],
        ))
        .child(caption(
            "Live: hover, press and Tab reach every button above that isn't previewed or disabled.",
        ))
}

/// The space between a field's title and its well.
const FIELD_TITLE_GAP: Pixels = spacing::S2;

/// A field with its title above it in `muted` meta, 8px over the well
/// (design answer, SLI-171 fix 1). Field groups sit 24px apart (`groups`).
fn field_group(title: &'static str, field: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(FIELD_TITLE_GAP)
        .child(
            div()
                .text_role(typography::META)
                .text_color(color::MUTED)
                .child(title),
        )
        .child(field)
}

/// A static well drawn with the focused edges, for the state comparison:
/// the live fields show focus only while focused.
fn focused_well(value: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .w(size::FIELD)
        .h(size::CONTROL)
        .px(spacing::S2_5)
        .rounded(radius::MD)
        .bg(color::GROUND)
        .shadow(box_shadows(FieldWell::default().edges(true)))
        .text_role(typography::LABEL)
        .text_color(color::INK)
        .child(value)
}

fn fields(state: &State, window: &Window, cx: &mut Context<Showcase>) -> impl IntoElement {
    let in_dialog = FieldWell {
        in_dialog: true,
        ..FieldWell::default()
    };
    let error = FieldWell {
        error: true,
        ..FieldWell::default()
    };
    groups()
        .child(field_group(
            "Default (live)",
            text_input_v0_2(&state.plain, FieldWell::default(), window, cx).w(size::FIELD),
        ))
        .child(field_group("Focus (static)", focused_well("Pret A Manger")))
        .child(field_group(
            "Error (live)",
            div()
                .flex()
                .flex_col()
                .gap(spacing::S1_5)
                .child(text_input_v0_2(&state.error, error, window, cx).w(size::FIELD))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(spacing::S1_5)
                        .child(Glyph::Alert.render().text_color(color::BROKEN))
                        .child(
                            div()
                                .text_role(typography::META)
                                .text_color(color::BROKEN)
                                .child("£36.00 more than Orre has. Check the figure."),
                        ),
                ),
        ))
        .child(field_group(
            "In a dialog (live)",
            div()
                .p(spacing::S3)
                .rounded(radius::WINDOW)
                .bg(color::SURFACE)
                .child(text_input_v0_2(&state.dialog, in_dialog, window, cx).w(size::FIELD)),
        ))
}

fn empty_states() -> impl IntoElement {
    groups()
        .child(group(
            "Nothing yet, on ground",
            div()
                .flex()
                .justify_center()
                .w(size::LIST)
                .py(spacing::S8)
                .child(
                    EmptyState::v0_2(Glyph::Download, "No rows in November yet")
                        .body("Import a statement to see where the month went.")
                        .action(
                            Button::new("v02-empty-import", "Import a file")
                                .with_variant(ButtonVariant::V0_2Primary)
                                .shortcut("⌘I"),
                        ),
                ),
        ))
        .child(group(
            "Error, on surface",
            div()
                .flex()
                .justify_center()
                .w(size::LIST)
                .py(spacing::S8)
                .rounded(radius::LG)
                .bg(color::SURFACE)
                .child(
                    EmptyState::v0_2(Glyph::Refused, "The backup couldn’t be read")
                        .error(true)
                        .body("Nothing was restored. Your data is as it was.")
                        .detail("unexpected end of file at byte 40 960")
                        .action(
                            Button::new("v02-empty-retry", "Try again")
                                .with_variant(ButtonVariant::V0_2Secondary)
                                .with_surface(color::SURFACE),
                        ),
                ),
        ))
}

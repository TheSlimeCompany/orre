use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Context, IntoElement, Render, Role, TestAppContext, Window, div};

use super::*;
use crate::ui::tests::contrast;

#[test]
fn states_are_muted_never_an_error() {
    let rest = StatusColors::of(false);
    assert_eq!(rest.fill, None);
    assert_eq!((rest.label, rest.icon), (color::INK_2, color::INK_2));
    let hover = StatusColors::of(true);
    assert_eq!(hover.fill, Some(color::SURFACE));
    assert_eq!((hover.label, hover.icon), (color::INK, color::INK));
    for look in [rest, hover] {
        for colour in [look.label, look.icon] {
            assert_ne!(colour, color::ATTENTION);
            assert_ne!(colour, color::BROKEN);
        }
    }
}

#[test]
fn every_state_reads_on_its_fill() {
    for hovered in [false, true] {
        let look = StatusColors::of(hovered);
        let fill = look.fill.unwrap_or(color::SIDEBAR);
        let label = contrast(look.label, fill);
        assert!(label >= 4.5, "label {hovered}: {label:.2}:1");
        let icon = contrast(look.icon, fill);
        assert!(icon >= 3., "icon {hovered}: {icon:.2}:1");
        let ring = contrast(color::ACCENT_TEXT, fill);
        assert!(ring >= 3., "focus ring {hovered}: {ring:.2}:1");
    }
}

#[test]
fn geometry_uses_the_0_2_tokens() {
    assert_eq!(HEIGHT, gpui_kit::px(24.));
    assert_eq!(ICON, gpui_kit::px(13.));
    assert_eq!(spacing::S2, gpui_kit::px(8.));
    assert_eq!(radius::MD, gpui_kit::px(6.));
}

struct Host {
    clicks: Rc<Cell<usize>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let clicks = self.clicks.clone();
        div().size_full().child(
            StatusRow::new("row", Glyph::Refused, "Off")
                .accessible_name("Off. Open the switch")
                .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
        )
    }
}

#[gpui_kit::test]
fn it_is_a_button_named_by_its_accessible_name(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let clicks = Rc::new(Cell::new(0));
    let host = clicks.clone();
    let (_view, cx) = cx.add_window_view(move |_, _| Host { clicks: host });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (role, label) = cx.update(|window, _| {
        let row = window.find("row");
        (row.role(), row.label().map(str::to_owned))
    });
    assert_eq!(role, Some(Role::Button));
    assert_eq!(label.as_deref(), Some("Off. Open the switch"));
    cx.update(|window, cx| window.click("row", cx));
    assert_eq!(clicks.get(), 1);
}

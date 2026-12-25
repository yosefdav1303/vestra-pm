//! Which Home widgets show: the "Customize widgets" menu and its saved choice.

use rune::{El, col, el, row, spacer, text};
use rune_kit::Kit;

use super::parts::face;
use crate::App;
use crate::i18n::t;

const SETTING: &str = "home_widgets_hidden";
pub const MENU: &str = "home-widgets";
/// Ids match the React app's `vestra-home-widgets` list.
const WIDGETS: [(&str, &str); 6] = [
    ("today", "Today"),
    ("sprint", "Sprint"),
    ("recent", "Recently opened"),
    ("focus", "Focus"),
    ("agenda", "Agenda"),
    ("assistant", "Vestra Bot"),
];

pub fn parse(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

/// The hidden list after one widget is switched.
pub fn switched(mut hidden: Vec<String>, id: &str) -> Vec<String> {
    match hidden.iter().position(|item| item == id) {
        Some(at) => {
            hidden.remove(at);
        }
        None => hidden.push(id.to_owned()),
    }
    hidden
}

pub fn hidden(s: &App) -> Vec<String> {
    s.store
        .setting(SETTING)
        .map(|raw| parse(&raw))
        .unwrap_or_default()
}

fn toggle(s: &mut App, id: &str) {
    let next = switched(hidden(s), id);
    if let Ok(raw) = serde_json::to_string(&next) {
        s.store
            .write(|connection| vestra_core::write_setting(connection, SETTING, &raw));
    }
}

/// The menu under the button, laid over the page's top right.
pub fn menu(s: &App, k: &Kit) -> Option<El> {
    if s.open.as_deref() != Some(MENU) {
        return None;
    }
    let c = &k.c;
    let off = hidden(s);
    let mut list = col()
        .key("home-widgets-menu")
        .w(200.0)
        .padding(4.0)
        .radius(10.0)
        .fill(c.layer_02)
        .border(1.0, c.border_muted);
    for (id, name) in WIDGETS {
        let shown = !off.iter().any(|item| item == id);
        let mut check = el()
            .size(14.0, 14.0)
            .radius(4.0)
            .border(1.0, c.border_strong);
        if shown {
            check = check.fill(c.text_base);
        }
        list = list.child(
            row()
                .key(format!("home-widget-{id}"))
                .w_full()
                .h(28.0)
                .px(8.0)
                .gap(9.0)
                .center_y()
                .radius(7.0)
                .hover_fill(c.hover)
                .role("checkbox")
                .label(t(name).to_owned())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| toggle(s, id))
                .child(check)
                .child(text(t(name)).font(face(13.0, 500.0)).color(c.text_base)),
        );
    }
    Some(
        row()
            .absolute(0.0, 60.0)
            .w_full()
            .pr(31.0)
            .child(spacer())
            .child(list),
    )
}

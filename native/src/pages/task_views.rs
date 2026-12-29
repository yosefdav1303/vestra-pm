//! The Tasks toolbar's menus: saved views, naming a view, and which columns show.

use rune::{El, Tx, el, icon, row, text};
use rune_kit::{Kit, Popover, TextInput};
use serde::{Deserialize, Serialize};

use super::parts::face;
use crate::App;
use crate::i18n::t;
use crate::ui;

const SETTING: &str = "tasks.saved_views";
pub const VIEWS: &str = "task-views";
pub const NAMING: &str = "task-view-name";
pub const COLUMNS_MENU: &str = "task-columns";
const FIELD: &str = "task-view-name-field";
/// Ids match the React Tasks page's `COLUMNS`.
pub const COLUMNS: [(&str, &str); 8] = [
    ("id", "ID"),
    ("status", "Status"),
    ("priority", "Priority"),
    ("due", "Due"),
    ("owner", "Owner"),
    ("estimate", "Points"),
    ("duration", "Duration"),
    ("sprint", "Sprint"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub filter: u8,
    pub sort: u8,
    pub group: u8,
    pub compact: bool,
}

pub fn parse(raw: &str) -> Vec<Saved> {
    serde_json::from_str(raw).unwrap_or_default()
}

/// The list with `view` added; a view of the same name is replaced.
pub fn with(mut list: Vec<Saved>, view: Saved) -> Vec<Saved> {
    list.retain(|item| item.name != view.name);
    list.push(view);
    list
}

pub(super) fn saved(s: &App) -> Vec<Saved> {
    s.store
        .setting(SETTING)
        .map(|raw| parse(&raw))
        .unwrap_or_default()
}

pub(super) fn store(s: &mut App, list: &[Saved]) {
    if let Ok(raw) = serde_json::to_string(list) {
        s.store
            .write(|connection| vestra_core::write_setting(connection, SETTING, &raw));
    }
}

fn save(s: &mut App, _: &mut Tx) {
    let name = s.tasks.naming.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    let view = Saved {
        name,
        filter: s.tasks.filter,
        sort: s.tasks.sort,
        group: s.tasks.group,
        compact: s.tasks.compact,
    };
    let list = with(saved(s), view);
    store(s, &list);
    s.tasks.naming = rune::TextEdit::new("");
    s.open = None;
}

fn toggle(key: &'static str) -> impl Fn(&mut App, &mut Tx) + Clone {
    move |s: &mut App, tx: &mut Tx| {
        tx.focus(FIELD, false);
        s.open = if s.open.as_deref() == Some(key) {
            None
        } else {
            Some(key.to_owned())
        }
    }
}

fn line(k: &Kit) -> El {
    row()
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(9.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .focusable(true)
        .press_on_return()
}

fn pop(key: &'static str, s: &App, trigger: El) -> Popover {
    Popover::new(key)
        .trigger(trigger)
        .open(s.open.as_deref() == Some(key))
        .padding(4.0)
        .on_close(|s: &mut App| s.open = None)
}

/// The saved views under `trigger`; choosing one applies it.
pub fn views(s: &App, k: &Kit, layer: &mut Vec<El>, trigger: El) -> El {
    let c = &k.c;
    let mut menu = pop(VIEWS, s, trigger.on_press_tx(toggle(VIEWS)))
        .label(t("Saved views"))
        .width(220.0);
    let list = saved(s);
    if list.is_empty() {
        menu = menu.child(
            el().px(8.0).py(6.0).child(
                text(t("No saved views yet"))
                    .font(face(13.0, 400.0))
                    .color(c.text_muted),
            ),
        );
    }
    for view in list {
        let (name, gone) = (view.name.clone(), view.name.clone());
        let remove = el()
            .key("remove")
            .size(20.0, 20.0)
            .radius(6.0)
            .center()
            .hover_fill(c.hover)
            .role("button")
            .label(format!("{} {name}", t("Delete")))
            .focusable(true)
            .press_on_return()
            .child(icon(&ui::CLOSE, 12.0).color(c.text_muted))
            .on_press(move |s: &mut App| {
                super::notes_tools::ask_delete(
                    s,
                    super::notes_tools::PendingDelete::View(gone.clone()),
                );
            });
        menu = menu.child(
            row()
                .key(format!("view-{name}"))
                .w_full()
                .gap(2.0)
                .center_y()
                .child(
                    line(k)
                        .grow(1.0)
                        .min_w(0.0)
                        .role("menuitem")
                        .label(name.clone())
                        .child(
                            text(name)
                                .font(face(13.0, 500.0))
                                .color(c.text_base)
                                .truncate(),
                        )
                        .on_press(move |s: &mut App| {
                            s.tasks.filter = view.filter;
                            s.tasks.sort = view.sort;
                            s.tasks.group = view.group;
                            s.tasks.compact = view.compact;
                            s.open = None;
                        }),
                )
                .child(remove),
        );
    }
    menu.build(k, layer)
}

/// The name field under "Save view".
pub fn naming(s: &App, k: &Kit, layer: &mut Vec<El>, trigger: El) -> El {
    pop(NAMING, s, trigger.on_press_tx(toggle(NAMING)))
        .label(t("Name this saved view"))
        .width(240.0)
        .padding(8.0)
        .child(
            TextInput::new(&s.tasks.naming)
                .placeholder(t("Name this saved view"))
                .width(None)
                .autofocus()
                .on_edit(|s: &mut App| &mut s.tasks.naming)
                .on_submit(save)
                .build(k)
                .key(FIELD),
        )
        .build(k, layer)
}

/// The column checklist under "Properties".
pub fn columns(s: &App, k: &Kit, layer: &mut Vec<El>, trigger: El) -> El {
    let c = &k.c;
    let mut menu = pop(COLUMNS_MENU, s, trigger.on_press_tx(toggle(COLUMNS_MENU)))
        .label(t("Properties"))
        .width(180.0);
    for (id, name) in COLUMNS {
        let shown = !s.tasks.hidden.contains(id);
        let mut check = el()
            .size(14.0, 14.0)
            .radius(4.0)
            .border(1.0, c.border_strong);
        if shown {
            check = check.fill(c.text_base);
        }
        menu = menu.child(
            line(k)
                .key(format!("column-{id}"))
                .role("checkbox")
                .label(t(name).to_owned())
                .on_press(move |s: &mut App| {
                    if !s.tasks.hidden.remove(id) {
                        s.tasks.hidden.insert(id);
                    }
                })
                .child(check)
                .child(text(t(name)).font(face(13.0, 500.0)).color(c.text_base)),
        );
    }
    menu.build(k, layer)
}

#[cfg(test)]
#[path = "task_views_tests.rs"]
mod tests;

//! The user's own page templates, saved from a page and kept in the workspace settings.

use rune::{El, row};
use rune_kit::{Kit, SelectOption};
use serde::{Deserialize, Serialize};

use super::parts::{Look, btn};
use crate::i18n::t;
use crate::{App, select, ui};

const SETTING: &str = "custom_templates";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub id: String,
    pub name: String,
    pub about: String,
    pub folder: String,
    pub tags: String,
    pub body: String,
}

pub fn parse(raw: &str) -> Vec<Mine> {
    serde_json::from_str(raw).unwrap_or_default()
}

pub fn load(s: &App) -> Vec<Mine> {
    s.store
        .setting(SETTING)
        .map(|raw| parse(&raw))
        .unwrap_or_default()
}

fn save(s: &mut App, list: &[Mine]) -> bool {
    let Ok(raw) = serde_json::to_string(list) else {
        return false;
    };
    s.store
        .write(|connection| vestra_core::write_setting(connection, SETTING, &raw))
        .is_some()
}

/// The template a page becomes. `stamp` keeps ids apart.
pub fn from_page(title: &str, folder: &str, tags: &str, body: &str, stamp: i64) -> Mine {
    Mine {
        id: format!("custom-{stamp}"),
        name: title.to_owned(),
        about: format!("{} \"{title}\"", t("From note")),
        folder: if folder.is_empty() { "Work" } else { folder }.to_owned(),
        tags: tags.to_owned(),
        body: body.to_owned(),
    }
}

fn add(s: &mut App) {
    let Some(note) = s
        .lib
        .source
        .and_then(|id| s.store.notes.iter().find(|note| note.id == id))
    else {
        return;
    };
    let stamp = chrono::Utc::now().timestamp_millis();
    let made = from_page(&note.title, &note.folder, &note.tags, &note.body, stamp);
    let mut list = load(s);
    list.push(made);
    if save(s, &list) {
        s.lib.source = None;
        s.lib.adding = false;
        s.lib.tpl_tab = 2;
    }
}

pub fn remove(s: &mut App, id: &str) {
    let mut list = load(s);
    list.retain(|item| item.id != id);
    save(s, &list);
}

/// The right side of the page head: the button, or the page picker it opens.
pub fn head(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    if !s.lib.adding {
        return btn(
            Some(&ui::PLUS),
            t("Save page as template"),
            Look::Outline,
            false,
            k,
        )
        .key("tpl-add")
        .on_press(|s: &mut App| s.lib.adding = true);
    }
    let mut pages = vec![SelectOption::new("", t("Choose a page…"))];
    pages.extend(
        s.store
            .notes
            .iter()
            .filter(|note| note.folder != "Archive")
            .map(|note| SelectOption::new(note.id.to_string(), note.title.clone())),
    );
    let picked = s.lib.source.map(|id| id.to_string());
    let mut keep = btn(None, t("Save template"), Look::Primary, false, k).key("tpl-save");
    keep = if s.lib.source.is_some() {
        keep.on_press(add)
    } else {
        keep.opacity(0.5)
    };
    row()
        .gap(8.0)
        .center_y()
        .child(
            select(
                s,
                "tpl-source",
                pages,
                Some(picked.as_deref().unwrap_or("")),
                |s, value| s.lib.source = value.parse().ok(),
            )
            .build(k, layer),
        )
        .child(keep)
        .child(
            btn(Some(&ui::CLOSE), "", Look::Ghost, false, k)
                .key("tpl-cancel")
                .label(t("Cancel"))
                .on_press(|s: &mut App| {
                    s.lib.adding = false;
                    s.lib.source = None;
                }),
        )
}

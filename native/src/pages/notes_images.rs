//! Pictures in a note: a pasted image is saved to Files and the note keeps a
//! `![name](vestra-file:id)` line that points at it.

use std::collections::HashMap;
use std::sync::OnceLock;

use rune::{El, Image, ImageCache, col, el, text};
use rune_kit::Kit;

use super::notes_page::{edit_block, face, lines, set_body};
use crate::App;
use crate::i18n::t;

static CACHE: OnceLock<ImageCache> = OnceLock::new();

pub(super) fn cache() -> &'static ImageCache {
    CACHE.get_or_init(|| ImageCache::new(std::sync::Arc::new(super::focus::wake_windows)))
}

/// Decoded pictures of the open note, by file id.
#[derive(Default)]
pub struct Pictures(HashMap<i64, Image>);

impl Pictures {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn get(&self, id: i64) -> Option<&Image> {
        self.0.get(&id)
    }
}

/// The name and file id an image line points at.
pub fn reference(line: &str) -> Option<(&str, i64)> {
    let rest = line.trim().strip_prefix("![")?;
    let (name, rest) = rest.split_once("](vestra-file:")?;
    let id = rest.strip_suffix(')')?.parse().ok()?;
    Some((name, id))
}

/// The line a note keeps for the picture `name` stored as file `id`.
pub fn image_line(name: &str, id: i64) -> String {
    let name: String = name
        .chars()
        .map(|c| {
            if matches!(c, '[' | ']' | '\n') {
                ' '
            } else {
                c
            }
        })
        .collect();
    format!("![{name}](vestra-file:{id})")
}

/// Starts decoding every picture the open note points at and has not loaded yet.
pub fn load(s: &mut App) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    for line in lines(s) {
        let Some((_, id)) = reference(&line) else {
            continue;
        };
        if s.nv.tools.pictures.0.contains_key(&id) {
            continue;
        }
        let Some(file) = s.store.files.iter().find(|file| file.id == id) else {
            continue;
        };
        let Ok(path) = vestra_core::file_asset_path(&root, &file.relative_path) else {
            continue;
        };
        if let Ok(bytes) = std::fs::read(path) {
            s.nv.tools.pictures.0.insert(id, cache().load(bytes));
        }
    }
}

/// Saves a pasted PNG to Files and puts its picture at the block being edited.
/// Saves image bytes of any common type to Files, returning the stored name and id.
pub fn import(s: &mut App, bytes: &[u8], mime: &str, ext: &str) -> Option<(String, i64)> {
    let root = s.store.root.clone()?;
    let name = format!(
        "pasted-{}.{ext}",
        chrono::Local::now().format("%Y-%m-%d-%H-%M-%S")
    );
    let file = s.store.write(|connection| {
        vestra_core::import_file_bytes(&root, connection, &name, mime, bytes, "Notes")
    })?;
    Some((file.name, file.id))
}

pub fn paste(s: &mut App, png: &[u8]) -> bool {
    let Some((name, id)) = import(s, png, "image/png", "png") else {
        return false;
    };
    insert(s, &name, id);
    true
}

/// Drops the note line that points at file `id`; false when the note does not hold it.
pub fn remove(s: &mut App, id: i64) -> bool {
    let mut all = lines(s);
    let Some(at) = all.iter().position(|line| reference(line).is_some_and(|(_, got)| got == id)) else {
        return false;
    };
    all.remove(at);
    set_body(s, &all);
    edit_block(s, at.min(all.len().saturating_sub(1)));
    true
}

/// Puts the stored picture's line at the block being edited, or at the note's end.
pub fn insert(s: &mut App, name: &str, id: i64) {
    let mut all = lines(s);
    let at =
        s.nv.block
            .unwrap_or(all.len().saturating_sub(1))
            .min(all.len().saturating_sub(1));
    let made = image_line(name, id);
    // An empty block being edited becomes the picture.
    let slot = if all.get(at).is_some_and(|line| line.trim().is_empty()) {
        all[at] = made;
        at
    } else {
        all.insert(at + 1, made);
        at + 1
    };
    if all
        .get(slot + 1)
        .is_none_or(|line| reference(line).is_some())
    {
        all.insert(slot + 1, String::new());
    }
    set_body(s, &all);
    load(s);
    edit_block(s, slot + 1);
}

/// The picture block for an image line.
pub fn picture(s: &App, line: &str, k: &Kit) -> El {
    let Some((name, id)) = reference(line) else {
        return el();
    };
    match s.nv.tools.pictures.0.get(&id) {
        Some(image) => col().w_full().py(4.0).child(
            el().w_full()
                .max_w(560.0)
                .radius(8.0)
                .label(name.to_owned())
                .pixels(image.pixels()),
        ),
        None => el().w_full().py(6.0).child(
            text(format!("{} {name}", t("Image not found:")))
                .font(face(12.5, 400.0))
                .color(k.c.text_faint),
        ),
    }
}

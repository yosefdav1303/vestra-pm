//! Linked document blocks in a note: the file stays where it is and the note keeps
//! a `[name](vestra-file:id)` line that points at its Files record.

use std::path::PathBuf;

use super::notes_page::{edit_block, face, lines, set_body};
use crate::i18n::t;
use crate::{App, ui};
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

/// The name and file id a document line points at.
pub fn reference(line: &str) -> Option<(&str, i64)> {
    let rest = line.trim().strip_prefix('[')?;
    let (name, rest) = rest.rsplit_once("](vestra-file:")?;
    let id = rest.strip_suffix(')')?.parse().ok()?;
    Some((name, id))
}

pub fn file_line(name: &str, id: i64) -> String {
    format!("[{name}](vestra-file:{id})")
}

fn insert_lines(s: &mut App, made: Vec<String>) {
    if made.is_empty() {
        return;
    }
    let mut all = lines(s);
    if all.is_empty() {
        all.push(String::new());
    }
    let at =
        s.nv.block
            .unwrap_or(all.len().saturating_sub(1))
            .min(all.len().saturating_sub(1));
    let mut slot = at;
    if all.get(at).is_some_and(|line| line.trim().is_empty()) {
        all.remove(at);
    } else {
        slot = at + 1;
    }
    let count = made.len();
    for (offset, line) in made.into_iter().enumerate() {
        all.insert(slot + offset, line);
    }
    let after = slot + count;
    if all.get(after).is_none_or(|line| {
        reference(line).is_some() || super::notes_images::reference(line).is_some()
    }) {
        all.insert(after, String::new());
    }
    set_body(s, &all);
    edit_block(s, after.min(all.len().saturating_sub(1)));
}

/// Links picked files without copying them, then inserts one neat document block per file.
pub fn attach_paths(s: &mut App, paths: &[PathBuf]) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    super::notes::flush_note(s);
    let project = s
        .note
        .and_then(|id| s.store.note(id))
        .and_then(|note| note.project_id);
    let Some(files) = s.store.write(|connection| {
        vestra_core::link_file_paths(&root, connection, paths, "Files", project)
    }) else {
        return;
    };
    insert_lines(
        s,
        files
            .iter()
            .map(|file| file_line(&file.name, file.id))
            .collect(),
    );
}

/// `VESTRA_PICK_PATHS` (split on `|`) stands in for the dialog in automated tests.
fn preset() -> Option<Vec<PathBuf>> {
    let preset = std::env::var("VESTRA_PICK_PATHS").ok()?;
    Some(
        preset
            .split('|')
            .map(|item| PathBuf::from(item.trim()))
            .filter(|path| path.is_file())
            .collect(),
    )
}

pub fn pick(s: &mut App, tx: &mut Tx) {
    if let Some(paths) = preset() {
        attach_paths(s, &paths);
        return;
    }
    tx.open_files(
        rune::FileDialogOptions::new(),
        |s: &mut App, picked: rune::FileDialogFilesResult, _: &mut Tx| match picked {
            Ok(Some(paths)) => attach_paths(s, &paths),
            Ok(None) => {}
            Err(error) => s.store.error = Some(error.0),
        },
    );
}

/// Adds Attach document to the editor's native Cut/Copy/Paste menu.
pub fn extend_menu(
    _: &mut App,
    _: &rune::FieldMenuContext,
    menu: rune::PopupMenu,
) -> rune::PopupMenu {
    menu.separator().item(rune::PopupItem::new(
        "attach-document",
        t("Attach document"),
    ))
}

pub fn menu_pick(s: &mut App, id: &str, _: &rune::FieldMenuContext, tx: &mut Tx) {
    if id == "attach-document" {
        pick(s, tx);
    }
}

/// Removes only the note's reference to a file; the Files record and original file stay.
fn remove_reference(s: &mut App, id: i64) {
    let mut all = lines(s);
    let Some(at) = all
        .iter()
        .position(|line| reference(line).is_some_and(|(_, file)| file == id))
    else {
        return;
    };
    all.remove(at);
    if all.is_empty() {
        all.push(String::new());
    }
    set_body(s, &all);
    edit_block(s, at.min(all.len().saturating_sub(1)));
}

fn ext(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_uppercase())
        .unwrap_or_default()
}

fn action(glyph: &'static rune::Icon, label: String, key: String, k: &Kit) -> El {
    el().size(26.0, 26.0)
        .center()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 13.0).color(k.c.text_muted))
}

/// The neat linked-document card drawn for a document line.
pub fn card(s: &App, line: &str, k: &Kit) -> El {
    let Some((fallback, id)) = reference(line) else {
        return el();
    };
    let file = s.store.files.iter().find(|file| file.id == id);
    let name = file.map(|file| file.name.as_str()).unwrap_or(fallback);
    let location = file.map(|file| file.location.clone()).unwrap_or_default();
    let relative = file
        .map(|file| file.relative_path.clone())
        .unwrap_or_default();
    let missing = file.is_none_or(|file| file.availability != "available");
    let open_relative = relative.clone();
    let reveal_relative = relative.clone();
    let mut actions = row().gap(4.0).center_y();
    if !relative.is_empty() {
        actions = actions
            .child(
                action(
                    &ui::FOLDER_SEARCH,
                    t("Show in folder").to_owned(),
                    format!("note-doc-reveal-{id}"),
                    k,
                )
                .on_press(move |s: &mut App| super::files::open_file(s, &reveal_relative, true)),
            )
            .child(
                action(
                    &ui::EXTERNAL,
                    t("Open").to_owned(),
                    format!("note-doc-open-{id}"),
                    k,
                )
                .on_press(move |s: &mut App| super::files::open_file(s, &open_relative, false)),
            );
    }
    actions = actions.child(
        action(
            &ui::TRASH,
            t("Remove from note").to_owned(),
            format!("note-doc-remove-{id}"),
            k,
        )
        .on_press(move |s: &mut App| remove_reference(s, id)),
    );
    row()
        .w_full()
        .max_w(560.0)
        .min_h(52.0)
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .radius(9.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .hover_fill(k.c.hover)
        .child(
            el().size(30.0, 30.0)
                .center()
                .radius(7.0)
                .fill(k.c.layer_01)
                .child(icon(&ui::PAPERCLIP, 15.0).color(k.c.text_muted)),
        )
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(2.0)
                .key(format!("note-doc-body-{id}"))
                .role("link")
                .label(name.to_owned())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    if !relative.is_empty() {
                        super::files::open_file(s, &relative, false);
                    }
                })
                .child(
                    row()
                        .gap(7.0)
                        .center_y()
                        .child(
                            text(name.to_owned())
                                .font(face(13.0, 500.0))
                                .color(if missing {
                                    k.c.text_faint
                                } else {
                                    k.c.text_base
                                })
                                .truncate(),
                        )
                        .children((!ext(name).is_empty()).then(|| {
                            text(ext(name))
                                .font(face(11.0, 500.0))
                                .color(k.c.text_faint)
                        })),
                )
                .child(
                    text(if missing {
                        t("Linked file not found").to_owned()
                    } else {
                        location
                    })
                    .font(face(12.0, 400.0))
                    .color(k.c.text_faint)
                    .truncate(),
                ),
        )
        .child(actions)
}

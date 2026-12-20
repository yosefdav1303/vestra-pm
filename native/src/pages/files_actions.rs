//! Files page actions that change the disk: add, new folder, rename, delete, copy location.

use std::path::PathBuf;

use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::FileAsset;

use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::{App, ui};

/// What the page is in the middle of. One thing at a time.
#[derive(Default)]
pub enum Edit {
    #[default]
    Idle,
    Folder(TextEdit),
    /// Renaming a folder: the name it had, and the field with the new one.
    FolderRename(String, TextEdit),
    Rename(i64, TextEdit),
    /// Delete was pressed once; a second press deletes.
    Delete(i64),
}

/// The workspace folder new files go to.
pub fn target(s: &App) -> String {
    s.fv.folder.clone().unwrap_or_else(|| "Files".to_owned())
}

fn run<T>(
    s: &mut App,
    action: impl FnOnce(&std::path::Path, &rusqlite::Connection) -> Result<T, String>,
) -> Option<T> {
    let root = s.store.root.clone()?;
    s.store.error = None;
    s.fv.said = None;
    s.store.write(|connection| action(&root, connection))
}

fn added(s: &mut App, files: Option<Vec<FileAsset>>) {
    if let Some(first) = files.as_ref().and_then(|files| files.first()) {
        s.fv.picked = Some(first.id);
    }
}

pub fn add_paths(s: &mut App, paths: &[PathBuf]) {
    let folder = target(s);
    let files = run(s, |root, connection| {
        vestra_core::add_file_paths(root, connection, paths, &folder, None)
    });
    added(s, files);
}

pub fn link_paths(s: &mut App, paths: &[PathBuf], project_id: Option<i64>) {
    let files = run(s, |root, connection| {
        vestra_core::link_file_paths(root, connection, paths, "Files", project_id)
    });
    added(s, files);
}

fn add_dir(s: &mut App, source: &std::path::Path) {
    let folder = target(s);
    let files = run(s, |root, connection| {
        vestra_core::add_file_folder(root, connection, source, &folder, None)
    });
    added(s, files);
}

/// `VESTRA_PICK_PATHS` (split on `|`) stands in for the dialog in automated tests.
fn preset(folder: bool) -> Option<Vec<PathBuf>> {
    let preset = std::env::var("VESTRA_PICK_PATHS").ok()?;
    Some(
        preset
            .split('|')
            .map(|item| PathBuf::from(item.trim()))
            .filter(|path| path.exists() && path.is_dir() == folder)
            .collect(),
    )
}

pub fn add_files(s: &mut App, tx: &mut Tx) {
    if let Some(paths) = preset(false) {
        return add_paths(s, &paths);
    }
    tx.open_files(
        rune::FileDialogOptions::new(),
        |s: &mut App, picked: rune::FileDialogFilesResult, _: &mut Tx| match picked {
            Ok(Some(paths)) => add_paths(s, &paths),
            Ok(None) => {}
            Err(error) => s.store.error = Some(error.0),
        },
    );
}

/// Picks files as links to their original locations. Nothing is copied or moved.
pub fn link_files(s: &mut App, tx: &mut Tx, project_id: Option<i64>) {
    if let Some(paths) = preset(false) {
        return link_paths(s, &paths, project_id);
    }
    tx.open_files(
        rune::FileDialogOptions::new(),
        move |s: &mut App, picked: rune::FileDialogFilesResult, _: &mut Tx| match picked {
            Ok(Some(paths)) => link_paths(s, &paths, project_id),
            Ok(None) => {}
            Err(error) => s.store.error = Some(error.0),
        },
    );
}

pub fn add_folder(s: &mut App, tx: &mut Tx) {
    if let Some(paths) = preset(true) {
        if let Some(source) = paths.first() {
            add_dir(s, source);
        }
        return;
    }
    tx.open_folder(
        rune::FileDialogOptions::new(),
        |s: &mut App, picked: rune::FileDialogResult, _: &mut Tx| match picked {
            Ok(Some(source)) => add_dir(s, &source),
            Ok(None) => {}
            Err(error) => s.store.error = Some(error.0),
        },
    );
}

fn make_folder(s: &mut App, _: &mut Tx) {
    let Edit::Folder(name) = std::mem::take(&mut s.fv.edit) else {
        return;
    };
    let name = name.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    let path = format!("{}/{name}", target(s));
    let Some(root) = s.store.root.clone() else {
        return;
    };
    match vestra_core::create_file_folder(&root, &path) {
        Ok(created) => {
            s.fv.folder = Some(created);
            s.store.folders = vestra_core::list_file_folders(&root);
        }
        Err(error) => s.store.error = Some(error),
    }
}

fn rename(s: &mut App, _: &mut Tx) {
    let Edit::Rename(id, name) = std::mem::take(&mut s.fv.edit) else {
        return;
    };
    let name = name.text.trim().to_owned();
    let Some(file) = s.store.files.iter().find(|file| file.id == id) else {
        return;
    };
    if name.is_empty() || name == file.name {
        return;
    }
    let folder = file.folder.clone();
    run(s, |root, connection| {
        vestra_core::move_file_asset(root, connection, id, &name, &folder)
    });
}

fn rename_folder(s: &mut App, _: &mut Tx) {
    let Edit::FolderRename(old, name) = std::mem::take(&mut s.fv.edit) else {
        return;
    };
    let typed = name.text.trim().to_owned();
    if typed.is_empty() || typed == old {
        return;
    }
    // Folders are workspace paths like "Files/RenameProbe", but renaming one means
    // naming IT — a leaf without slashes keeps the parent it already sits in.
    let name = if typed.contains('/') {
        typed
    } else {
        match old.rsplit_once('/') {
            Some((parent, _)) => format!("{parent}/{typed}"),
            None => typed,
        }
    };
    let old_name = old.clone();
    if let Some(renamed) = run(s, |root, connection| {
        vestra_core::rename_file_folder(root, connection, &old, &name)
    }) {
        if s.fv.folder.as_deref() == Some(old_name.as_str()) {
            s.fv.folder = Some(renamed);
        }
    }
}

fn delete(s: &mut App, id: i64) {
    if !matches!(s.fv.edit, Edit::Delete(asked) if asked == id) {
        s.fv.edit = Edit::Delete(id);
        return;
    }
    s.fv.edit = Edit::Idle;
    if run(s, |root, connection| {
        vestra_core::delete_file_asset(root, connection, id)
    })
    .is_some()
    {
        s.fv.picked = None;
    }
}

/// The "New folder" line at the foot of the folder list, or its name field.
pub fn new_folder(s: &App, k: &Kit) -> El {
    match &s.fv.edit {
        Edit::Folder(name) => el().w_full().pt(4.0).child(
            TextInput::new(name)
                .placeholder(t("Folder name, then Enter"))
                .width(None)
                .on_edit(|s: &mut App| match &mut s.fv.edit {
                    Edit::Folder(name) => name,
                    _ => &mut s.fv.term,
                })
                .on_submit(make_folder)
                .build(k)
                .key("files-folder-name"),
        ),
        _ => el().w_full().pt(4.0).child(
            btn(Some(&ui::PLUS), t("New folder"), Look::Ghost, true, k)
                .key("files-new-folder")
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    s.fv.edit = Edit::Folder(TextEdit::default());
                    tx.focus("files-folder-name", false);
                }),
        ),
    }
}

/// A folder row in the sidebar: the name field while renaming it.
pub fn folder_rename_field(s: &App, folder: &str, k: &Kit) -> Option<El> {
    let Edit::FolderRename(old, name) = &s.fv.edit else {
        return None;
    };
    if old != folder {
        return None;
    }
    Some(
        el().w_full().py(2.0).child(
            TextInput::new(name)
                .placeholder(t("Folder name, then Enter"))
                .width(None)
                .on_edit(|s: &mut App| match &mut s.fv.edit {
                    Edit::FolderRename(_, name) => name,
                    _ => &mut s.fv.term,
                })
                .on_submit(rename_folder)
                .build(k)
                .key("files-folder-rename"),
        ),
    )
}

/// The file's name in the details panel, or the field that renames it.
pub fn name(s: &App, file: &FileAsset, k: &Kit) -> El {
    match &s.fv.edit {
        Edit::Rename(id, name) if *id == file.id => col()
            .w_full()
            .pt(12.0)
            .gap(4.0)
            .child(
                TextInput::new(name)
                    .placeholder(t("File name"))
                    .width(None)
                    .on_edit(|s: &mut App| match &mut s.fv.edit {
                        Edit::Rename(_, name) => name,
                        _ => &mut s.fv.term,
                    })
                    .on_submit(rename)
                    .build(k)
                    .key("files-rename"),
            )
            .child(
                text(t("Enter to save"))
                    .font(face(11.5, 400.0))
                    .color(k.c.text_faint),
            ),
        _ => el().w_full().pt(12.0).child(
            text(file.name.clone())
                .font(ui::display(14.0, 800.0))
                .color(k.c.text_base)
                .w_full()
                .wrap(),
        ),
    }
}

/// Rename and Delete under the open buttons.
pub fn actions(s: &App, file: &FileAsset, k: &Kit) -> El {
    let id = file.id;
    let renaming = matches!(s.fv.edit, Edit::Rename(asked, _) if asked == id);
    let asked = matches!(s.fv.edit, Edit::Delete(asked) if asked == id);
    let name = file.name.clone();
    let mut change = btn(
        None,
        if renaming { t("Cancel") } else { t("Rename") },
        Look::Outline,
        true,
        k,
    )
    .key("file-rename")
    .grow(1.0)
    .w(0.0);
    change = if file.availability == "available" && !file.is_linked() {
        change.on_press_tx(move |s: &mut App, tx: &mut Tx| {
            s.fv.edit = if renaming {
                Edit::Idle
            } else {
                tx.focus("files-rename", false);
                Edit::Rename(id, TextEdit::new(name.clone()))
            };
        })
    } else {
        change.opacity(0.5)
    };
    let remove = btn(
        Some(&ui::TRASH),
        if file.is_linked() {
            if asked {
                t("Detach linked file?")
            } else {
                t("Detach")
            }
        } else if asked {
            t("Delete from disk?")
        } else {
            t("Delete")
        },
        if asked { Look::Danger } else { Look::Outline },
        true,
        k,
    )
    .key("file-delete")
    .grow(1.0)
    .w(0.0)
    .on_press(move |s: &mut App| delete(s, id));
    row().w_full().gap(8.0).pt(8.0).child(change).child(remove)
}

pub fn copy_location(s: &mut App, tx: &mut Tx, place: String) {
    tx.copy(place);
    s.fv.said = Some(t("Location copied").to_owned());
}

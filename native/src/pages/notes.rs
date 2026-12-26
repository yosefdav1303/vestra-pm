//! Notes: the list, the Markdown block editor and the reading view.

use std::time::{Duration, Instant};

use rune::TextEdit;

use crate::App;

/// How long an edit waits before it is written.
pub const NOTE_SAVE_DELAY: Duration = Duration::from_millis(800);

/// Folder the Tauri app uses for archived notes.
pub const ARCHIVE_FOLDER: &str = "Archive";

/// Writes the open note if it has unsaved edits. An empty title keeps the saved one.
/// Only the fields edited here are written, on top of what the database holds now, so an
/// edit the Tauri app saved meanwhile stays. A failed write keeps the edit for another try.
pub fn flush_note(s: &mut App) {
    if s.note_dirty.take().is_none() {
        return;
    }
    let Some(note) = s.note.and_then(|id| s.store.note(id)) else {
        return;
    };
    let typed = s.note_title.text.trim();
    let title = (!typed.is_empty() && typed != note.title).then(|| typed.to_owned());
    let body = (s.note_body.text != note.body).then(|| s.note_body.text.clone());
    if title.is_none() && body.is_none() {
        return;
    }
    s.blank_note = None;
    let (id, edited_title, edited_body) = (note.id, title.is_some(), body.is_some());
    let saved = s.store.write(|connection| {
        let now = vestra_core::get_note(connection, id)?;
        vestra_core::update_note(
            connection,
            id,
            title.unwrap_or(now.title),
            now.folder,
            now.tags,
            body.unwrap_or(now.body),
        )
    });
    let Some(saved) = saved else {
        s.note_dirty = Some(Instant::now());
        return;
    };
    // A field left alone here follows the database, so it is not taken for an edit next time.
    if !edited_title && s.note_title.text != saved.title {
        s.note_title = TextEdit::new(saved.title);
    }
    if !edited_body && s.note_body.text != saved.body {
        s.note_body = TextEdit::new(saved.body);
    }
}

fn untitled(title: &str) -> bool {
    matches!(title.trim(), "" | "Untitled")
}

fn untouched(saved_title: &str, saved_body: &str, title: &str, body: &str) -> bool {
    untitled(saved_title)
        && untitled(title)
        && saved_body.trim().is_empty()
        && body.trim().is_empty()
}

/// Removes a newly created page that still has no title or body when the user leaves it.
/// The row is purged rather than sent to Trash: there is no content worth recovering.
pub fn discard_untouched_note(s: &mut App) -> bool {
    let Some(id) = s.note else { return false };
    if s.blank_note != Some(id) {
        return false;
    }
    let Some(note) = s.store.note(id) else { return false };
    let untouched = untouched(
        &note.title,
        &note.body,
        &s.note_title.text,
        &s.note_body.text,
    );
    let has_subpage = s
        .store
        .notes
        .iter()
        .any(|page| page.parent_id == Some(id) && page.deleted_at.is_none());
    if !untouched || has_subpage {
        return false;
    }
    let removed = s
        .store
        .write(|connection| {
            vestra_core::delete_note(connection, id)?;
            vestra_core::purge_note_row(connection, id)
        })
        .is_some();
    if removed {
        close_note(s);
    }
    removed
}

pub fn open_note(s: &mut App, id: i64) {
    flush_note(s);
    if s.note != Some(id) {
        discard_untouched_note(s);
    }
    let Some(note) = s.store.note(id) else { return };
    s.note_title = TextEdit::new(note.title.clone());
    s.note_body = TextEdit::new(note.body.clone());
    s.nv.meeting = None;
    s.nv.source = None;
    s.nv.extract = None;
    s.note = Some(id);
    (s.nv.block, s.nv.cell, s.nv.titling) = (None, None, false);
    s.nv.font = super::notes_page::Font::saved(s);
    s.nv.tools.history = None;
    s.nv.tools.tagging = false;
    s.nv.live.clear();
    s.nv.tools.pictures.clear();
    super::notes_images::load(s);
}

pub(super) fn close_note(s: &mut App) {
    s.nv.meeting = None;
    s.nv.source = None;
    s.nv.extract = None;
    s.nv.tools.history = None;
    s.nv.tools.pictures.clear();
    s.nv.live.clear();
    s.nv.zoom = None;
    s.note_body = TextEdit::new("");
    s.note_title = TextEdit::new("");
    s.blank_note = None;
    s.note = None;
    s.note_dirty = None;
}

pub(super) fn edited(s: &mut App) {
    s.note_dirty = Some(Instant::now());
}

#[cfg(test)]
mod tests {
    use super::untouched;

    #[test]
    fn clearing_a_saved_page_preserves_its_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(dir.path());
        crate::pages::new_note(&mut s, "Untitled", "", "", "");
        assert!(super::discard_untouched_note(&mut s));
        crate::pages::new_note(&mut s, "Untitled", "", "", "");
        let id = s.note.unwrap();
        for body in ["First draft", ""] {
            s.note_body = rune::TextEdit::new(body);
            super::edited(&mut s);
            super::flush_note(&mut s);
        }
        assert!(!super::discard_untouched_note(&mut s));
        assert!(s.store.note(id).is_some());
    }

    #[test]
    fn only_an_untitled_note_without_text_is_untouched() {
        assert!(untouched("Untitled", "", "Untitled", ""));
        assert!(untouched("Untitled", " \n", " ", "\t"));
        assert!(!untouched("Untitled", "", "Untitled", "first thought"));
        assert!(!untouched("Untitled", "saved", "Untitled", ""));
        assert!(!untouched("Untitled", "", "Named placeholder", ""));
        assert!(!untouched("Named placeholder", "", "Named placeholder", ""));
    }
}

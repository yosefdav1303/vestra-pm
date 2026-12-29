//! Notes: the list, the Markdown block editor and the reading view.

use std::time::{Duration, Instant};

use rune::TextEdit;

use crate::App;

/// How long an edit waits before it is written.
pub const NOTE_SAVE_DELAY: Duration = Duration::from_millis(800);

/// Folder the Tauri app uses for archived notes.
pub const ARCHIVE_FOLDER: &str = "Archive";

/// The open note as the editor last read or saved it, to tell what was edited here from what
/// another window or a bot saved meanwhile.
#[derive(Default)]
pub struct Read {
    title: String,
    body: String,
}

/// Where `new` differs from `old`: how many bytes they share at the start and at the end.
fn shared(old: &str, new: &str) -> (usize, usize) {
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let end = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    (start, end)
}

/// Both changes to `base`, when they touch different places. `None` when they clash.
fn joined(base: &str, mine: &str, theirs: &str) -> Option<String> {
    let ((my_start, my_end), (their_start, their_end)) = (shared(base, mine), shared(base, theirs));
    let (my_stop, their_stop) = (base.len() - my_end, base.len() - their_end);
    let (mine, theirs) = (
        &mine[my_start..mine.len() - my_end],
        &theirs[their_start..theirs.len() - their_end],
    );
    // Both only added words at the same spot: keep both, this page's first.
    if my_start == my_stop && (their_start, their_stop) == (my_start, my_stop) {
        return Some(format!("{}{mine}{theirs}{}", &base[..my_start], &base[my_stop..]));
    }
    let (first, second) = if my_stop <= their_start {
        ((my_start, my_stop, mine), (their_start, their_stop, theirs))
    } else if their_stop <= my_start {
        ((their_start, their_stop, theirs), (my_start, my_stop, mine))
    } else {
        return None;
    };
    Some(format!(
        "{}{}{}{}{}",
        &base[..first.0],
        first.2,
        &base[first.1..second.0],
        second.2,
        &base[second.1..]
    ))
}

/// Puts `text` in a field without moving the caret off the words it stands on.
fn follow(field: &mut TextEdit, text: &str) {
    if field.text == text {
        return;
    }
    let (start, end) = shared(&field.text, text);
    let caret = if field.focus <= start {
        field.focus
    } else {
        let from_end = (field.text.len() - field.focus).min(end);
        text.len() - from_end
    };
    let focused = field.focused;
    *field = TextEdit::new(text);
    field.set_caret(caret);
    field.focused = focused;
}

/// Shows what another window or a bot saved to the open note. An edit still waiting here is
/// left alone: `flush_note` puts the two together.
pub fn follow_saved(s: &mut App) -> bool {
    if s.note_dirty.is_some() {
        return false;
    }
    let Some(note) = s.note.and_then(|id| s.store.note(id)) else {
        return false;
    };
    if note.title == s.nv.read.title && note.body == s.nv.read.body {
        return false;
    }
    let (title, body) = (note.title.clone(), note.body.clone());
    follow(&mut s.note_title, &title);
    follow(&mut s.note_body, &body);
    s.nv.live.clear();
    s.nv.read = Read { title, body };
    true
}

/// Writes the open note if it has unsaved edits. An empty title keeps the saved one.
/// Only the fields edited here are written, on top of what the database holds now, so an
/// edit saved elsewhere meanwhile stays. A failed write keeps the edit for another try.
pub fn flush_note(s: &mut App) {
    if s.note_dirty.take().is_none() {
        return;
    }
    let Some(id) = s.note else { return };
    let Read { title: read_title, body: read_body } = &s.nv.read;
    let typed = s.note_title.text.trim();
    let title = (!typed.is_empty() && typed != read_title).then(|| typed.to_owned());
    let body = (s.note_body.text != *read_body).then(|| s.note_body.text.clone());
    if title.is_none() && body.is_none() {
        return;
    }
    s.blank_note = None;
    let base = read_body.clone();
    let edited_title = title.is_some();
    let named = title.clone().unwrap_or_else(|| read_title.clone());
    let saved = s.store.write(|connection| {
        let gone = !connection
            .prepare("SELECT 1 FROM notes WHERE id = ?1")
            .and_then(|mut found| found.exists([id]))
            .map_err(|error| error.to_string())?;
        if gone {
            // Deleted for good elsewhere: the words typed here become a page of their own.
            let (folder, body) = ("Inbox".to_owned(), body.unwrap_or(base));
            return vestra_core::create_note(connection, named, folder, String::new(), body, None, None);
        }
        let now = vestra_core::get_note(connection, id)?;
        let body = match body {
            Some(mine) if now.body != base && now.body != mine => {
                joined(&base, &mine, &now.body).map_or_else(
                    || {
                        // The same words changed twice: this page wins, the other text stays
                        // in the version history.
                        vestra_core::record_note_version(connection, id, true).map(|()| mine)
                    },
                    Ok,
                )?
            }
            Some(mine) => mine,
            None => now.body,
        };
        vestra_core::update_note(
            connection,
            id,
            title.unwrap_or(now.title),
            now.folder,
            now.tags,
            body,
        )
    });
    let Some(saved) = saved else {
        s.note_dirty = Some(Instant::now());
        return;
    };
    // A field left alone here follows the database, so it is not taken for an edit next time.
    if !edited_title && s.note_title.text != saved.title {
        follow(&mut s.note_title, &saved.title);
    }
    follow(&mut s.note_body, &saved.body);
    s.note = Some(saved.id);
    s.nv.read = Read {
        title: saved.title,
        body: saved.body,
    };
}

/// Saves the open note before the page moves on. False when it could not be saved: the page
/// then stays on the note, which holds the only copy of the edit.
pub fn leave_note(s: &mut App) -> bool {
    flush_note(s);
    s.note_dirty.is_none()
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
    if !leave_note(s) {
        return;
    }
    if s.note != Some(id) {
        discard_untouched_note(s);
    }
    let Some(note) = s.store.note(id) else { return };
    s.note_title = TextEdit::new(note.title.clone());
    s.note_body = TextEdit::new(note.body.clone());
    s.nv.read = Read {
        title: note.title.clone(),
        body: note.body.clone(),
    };
    s.nv.meeting = None;
    s.nv.source = None;
    s.nv.extract = None;
    s.note = Some(id);
    super::notes_table::load(s, id);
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
    s.nv.read = Read::default();
    s.blank_note = None;
    s.note = None;
    s.note_dirty = None;
}

pub(super) fn edited(s: &mut App) {
    super::notes_table::prune(s);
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

    fn two_notes(dir: &std::path::Path) -> (crate::App, i64, i64) {
        let mut s = crate::test_app(dir);
        crate::pages::new_note(&mut s, "First", "", "", "one");
        let first = s.note.unwrap();
        crate::pages::new_note(&mut s, "Second", "", "", "two");
        let second = s.note.unwrap();
        super::open_note(&mut s, first);
        (s, first, second)
    }

    fn write_elsewhere(dir: &std::path::Path, sql: &str) {
        rusqlite::Connection::open(vestra_core::database_path(dir))
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }

    const REFUSE: &str = "CREATE TRIGGER refuse BEFORE UPDATE ON notes BEGIN SELECT RAISE(ABORT, 'disk is full'); END;";

    #[test]
    fn an_edit_that_could_not_be_saved_stays_open_instead_of_being_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, first, second) = two_notes(dir.path());
        write_elsewhere(dir.path(), REFUSE);
        s.note_body = rune::TextEdit::new("one and a long new paragraph");
        super::edited(&mut s);
        super::open_note(&mut s, second);
        assert_eq!(s.note, Some(first), "the note with the unsaved edit stays open");
        assert_eq!(s.note_body.text, "one and a long new paragraph");
        assert!(s.store.error.is_some(), "the page says why");
        write_elsewhere(dir.path(), "DROP TRIGGER refuse;");
        super::open_note(&mut s, second);
        assert_eq!(s.note, Some(second));
        assert_eq!(s.store.note(first).unwrap().body, "one and a long new paragraph");
        assert_eq!(s.store.note(second).unwrap().body, "two");
    }

    #[test]
    fn text_added_elsewhere_is_shown_and_survives_the_next_edit() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, first, _) = two_notes(dir.path());
        write_elsewhere(
            dir.path(),
            &format!("UPDATE notes SET body = 'one' || char(10) || 'from the Notch' WHERE id = {first};"),
        );
        s.store.reload();
        super::follow_saved(&mut s);
        assert_eq!(s.note_body.text, "one\nfrom the Notch");
        s.note_body = rune::TextEdit::new("one, edited\nfrom the Notch");
        super::edited(&mut s);
        super::flush_note(&mut s);
        assert_eq!(s.store.note(first).unwrap().body, "one, edited\nfrom the Notch");
    }

    #[test]
    fn an_edit_and_text_added_elsewhere_are_both_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, first, _) = two_notes(dir.path());
        s.note_body = rune::TextEdit::new("my own line\none");
        super::edited(&mut s);
        write_elsewhere(
            dir.path(),
            &format!("UPDATE notes SET body = 'one' || char(10) || 'from the Notch' WHERE id = {first};"),
        );
        super::flush_note(&mut s);
        let kept = "my own line\none\nfrom the Notch";
        assert_eq!(s.store.note(first).unwrap().body, kept);
        assert_eq!(s.note_body.text, kept);
    }

    #[test]
    fn words_added_at_the_same_spot_are_both_kept() {
        let joined = super::joined("one", "one and mine", "one\nand theirs");
        assert_eq!(joined.as_deref(), Some("one and mine\nand theirs"));
        assert_eq!(super::joined("abc", "aXc", "aYc"), None);
        assert_eq!(super::joined("abcd", "Abcd", "abcD").as_deref(), Some("AbcD"));
    }

    #[test]
    fn an_edit_to_a_note_deleted_for_good_becomes_a_new_note() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, first, second) = two_notes(dir.path());
        s.note_body = rune::TextEdit::new("one, with more");
        super::edited(&mut s);
        write_elsewhere(dir.path(), &format!("DELETE FROM notes WHERE id = {first};"));
        super::open_note(&mut s, second);
        assert_eq!(s.note, Some(second));
        assert!(s.store.notes.iter().any(|note| note.title == "First" && note.body == "one, with more"));
    }

    #[test]
    fn a_clash_over_the_same_words_keeps_the_other_text_in_the_history() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, first, _) = two_notes(dir.path());
        s.note_body = rune::TextEdit::new("mine");
        super::edited(&mut s);
        write_elsewhere(dir.path(), &format!("UPDATE notes SET body = 'theirs' WHERE id = {first};"));
        super::flush_note(&mut s);
        assert_eq!(s.store.note(first).unwrap().body, "mine");
        let bodies: i64 = s
            .store
            .read(|db| {
                db.query_row(
                    "SELECT COUNT(*) FROM note_versions WHERE note_id = ?1 AND body = 'theirs'",
                    [first],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())
            })
            .unwrap();
        assert_eq!(bodies, 1);
    }

    #[test]
    fn an_edit_to_a_note_deleted_elsewhere_is_not_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, first, _) = two_notes(dir.path());
        s.note_body = rune::TextEdit::new("one, with more");
        super::edited(&mut s);
        write_elsewhere(dir.path(), &format!("UPDATE notes SET deleted_at = 1 WHERE id = {first};"));
        s.store.reload();
        super::flush_note(&mut s);
        let body = |s: &crate::App, id: i64| {
            s.store
                .read(|db| vestra_core::get_note(db, id))
                .map(|note| note.body)
        };
        assert_eq!(body(&s, first).unwrap(), "one, with more", "it waits in Trash with the edit");
        assert!(s.note_dirty.is_none());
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

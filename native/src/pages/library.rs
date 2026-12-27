//! Search across notes and tasks, and the built-in note templates.

use crate::{App, Page};

/// Name, description, folder, tags, body: the same six the desktop app ships.
pub(super) const TEMPLATES: [(&str, &str, &str, &str, &str); 6] = [
    (
        "Meeting notes",
        "Agenda, decisions, and follow-ups.",
        "Work",
        "rapat",
        "## Agenda\n- \n\n## Decisions\n- \n\n## Follow-ups\n- [ ] ",
    ),
    (
        "Daily journal",
        "Three priorities, notes, and reflection.",
        "Personal",
        "jurnal",
        "## Today's priorities\n- [ ] \n- [ ] \n- [ ] \n\n## Notes\n\n\n## Reflection\n",
    ),
    (
        "Feature spec",
        "Problem, goals, scope, and done criteria.",
        "Work",
        "spec",
        "## Problem\n\n\n## Goals\n- \n\n## Out of scope\n- \n\n## Done criteria\n- [ ] ",
    ),
    (
        "Sprint retrospective",
        "What went well, what didn't, and actions.",
        "Work",
        "retro",
        "## Went well\n- \n\n## Needs improvement\n- \n\n## Next sprint actions\n- [ ] ",
    ),
    (
        "Research notes",
        "Questions, sources, findings, and conclusions.",
        "Research",
        "riset",
        "## Questions\n\n\n## Sources\n- \n\n## Findings\n- \n\n## Conclusions\n",
    ),
    (
        "Release checklist",
        "Steps before and after a release.",
        "Work",
        "rilis",
        "## Before release\n- [ ] Tests pass\n- [ ] Changelog written\n- [ ] Workspace backed up\n\n## After release\n- [ ] Watch for errors\n- [ ] Announce",
    ),
];

/// Creates a note and opens it in the editor. False when it could not be made.
pub fn new_note(s: &mut App, title: &str, folder: &str, tags: &str, body: &str) -> bool {
    if !super::leave_note(s) {
        return false;
    }
    let (title, folder, tags, body) = (
        title.to_owned(),
        folder.to_owned(),
        tags.to_owned(),
        body.to_owned(),
    );
    let made = s.store.write(|connection| {
        vestra_core::create_note(connection, title, folder, tags, body, None, None)
    });
    let done = made.is_some();
    if let Some(note) = made {
        super::open_note(s, note.id);
        s.blank_note = (note.title == "Untitled" && note.body.is_empty()).then_some(note.id);
        s.note_reading = false;
        s.page = Page::Notes;
    }
    done
}

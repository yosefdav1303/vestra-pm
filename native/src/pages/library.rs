//! Search across notes and tasks, and the built-in note templates.

use rune::{El, col, row, spacer, text};
use rune_kit::{Button, ButtonVariant, Kit, TextInput};

use crate::i18n::t;
use crate::ui;
use crate::{App, Page};

const HITS: usize = 20;

/// Name, description, folder, tags, body: the same six the desktop app ships.
const TEMPLATES: [(&str, &str, &str, &str, &str); 6] = [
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

/// Creates a note and opens it in the editor.
pub fn new_note(s: &mut App, title: &str, folder: &str, tags: &str, body: &str) {
    super::flush_note(s);
    let (title, folder, tags, body) = (
        title.to_owned(),
        folder.to_owned(),
        tags.to_owned(),
        body.to_owned(),
    );
    let made = s.store.write(|connection| {
        vestra_core::create_note(connection, title, folder, tags, body, None, None)
    });
    if let Some(note) = made {
        super::open_note(s, note.id);
        s.note_reading = false;
        s.page = Page::Notes;
    }
}

pub fn templates(k: &Kit, body: El) -> El {
    let mut grid = col().w_full().gap(12.0);
    let mut line = row().w_full().gap(12.0);
    for (index, (name, about, folder, tags, text_body)) in TEMPLATES.into_iter().enumerate() {
        if index > 0 && index % 3 == 0 {
            grid = grid.child(std::mem::replace(&mut line, row().w_full().gap(12.0)));
        }
        line = line.child(
            ui::card(k)
                .key(name)
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .padding(14.0)
                .gap(8.0)
                .child(
                    text(t(name))
                        .font(ui::display(14.0, 800.0))
                        .color(k.c.text_base),
                )
                .child(ui::muted(t(about), k).wrap())
                .child(
                    row()
                        .w_full()
                        .pt(4.0)
                        .center_y()
                        .child(ui::muted(folder, k))
                        .child(spacer())
                        .child(
                            Button::new(t("Use template"))
                                .variant(ButtonVariant::Outline)
                                .on_press(move |s: &mut App| {
                                    new_note(s, t(name), folder, tags, text_body)
                                })
                                .build(k)
                                .key(format!("use-{name}")),
                        ),
                ),
        );
    }
    body.child(ui::muted(t("Start a note from a ready-made structure."), k))
        .child(grid.child(line))
}

fn hit(key: String, glyph: &'static rune::Icon, title: String, about: String, k: &Kit) -> El {
    row()
        .key(key)
        .w_full()
        .h(34.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(title.clone())
        .focusable(true)
        .child(rune::icon(glyph, 14.0).color(k.c.text_muted))
        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base))
        .child(spacer())
        .child(ui::muted(about, k))
}

pub fn search(s: &App, k: &Kit, body: El) -> El {
    let bar = row()
        .w_full()
        .h(40.0)
        .px(6.0)
        .center_y()
        .radius(12.0)
        .fill(ui::rgb("#171a21"))
        .border(1.0, k.c.border_muted)
        .child(
            TextInput::new(&s.query)
                .placeholder(t("Search notes and tasks"))
                .width(None)
                .on_edit(|s: &mut App| &mut s.query)
                .build(k),
        );
    let body = body.child(bar);
    let needle = s.query.text.trim().to_lowercase();
    if needle.is_empty() {
        return body.child(ui::muted(
            t("Type to search titles, note text, and tags."),
            k,
        ));
    }
    let has = |words: &str| words.to_lowercase().contains(&needle);
    let mut list = col().w_full().gap(1.0);
    let mut found = 0;
    for note in s
        .store
        .notes
        .iter()
        .filter(|note| has(&note.title) || has(&note.body) || has(&note.tags))
        .take(HITS)
    {
        let id = note.id;
        found += 1;
        list = list.child(
            hit(
                format!("hit-note-{id}"),
                &ui::NOTES,
                note.title.clone(),
                t("Note").into(),
                k,
            )
            .on_press(move |s: &mut App| {
                super::open_note(s, id);
                s.page = Page::Notes;
            }),
        );
    }
    let live = |status: &str| matches!(status, "todo" | "in_progress" | "blocked" | "done");
    for task in s
        .store
        .tasks
        .iter()
        .filter(|task| live(&task.status) && (has(&task.title) || has(&task.description)))
        .take(HITS)
    {
        let id = task.id;
        found += 1;
        list = list.child(
            hit(
                format!("hit-task-{id}"),
                &ui::TASKS,
                task.title.clone(),
                t(ui::status_label(&task.status)).into(),
                k,
            )
            .on_press(move |s: &mut App| s.edit_task(id)),
        );
    }
    if found == 0 {
        return body.child(ui::muted(t("No results"), k));
    }
    body.child(ui::card(k).w_full().padding(6.0).child(list))
}

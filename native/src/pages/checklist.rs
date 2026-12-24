//! Turn individual checklist items into linked tasks without editing the Markdown.
use super::date_picker::{self, Style};
use super::{
    notes_page::{Kind, kind},
    parts::{Look, btn, face},
};
use crate::{App, i18n::t, ui};
use rune::{El, col, el, row, text};
use rune_kit::{DateFieldState, Kit};
use rusqlite::{Connection, params};
use std::collections::HashMap;

pub(super) struct Extract {
    note: i64,
    project: Option<i64>,
    items: Vec<Item>,
}

struct Item {
    title: String,
    occurrence: i64,
    total: i64,
    chosen: bool,
    linked: Option<i64>,
    due: DateFieldState,
}

pub(super) fn non_code_lines(body: &str) -> impl Iterator<Item = &str> {
    let mut lines = body.lines();
    std::iter::from_fn(move || {
        loop {
            let line = lines.next()?.trim_start();
            let Some(&marker @ (b'`' | b'~')) = line.as_bytes().first() else {
                return Some(line);
            };
            let width = line.bytes().take_while(|&c| c == marker).count();
            if width >= 3 {
                // Native code blocks carry their code on the marker line.
                if marker == b'~' || !line[width..].trim().contains(char::is_whitespace) {
                    let mut ahead = lines.clone();
                    if ahead.any(|raw| {
                        let close = raw.trim();
                        close.len() >= width && close.bytes().all(|c| c == marker)
                    }) {
                        lines = ahead;
                    }
                }
                continue;
            }
            return Some(line);
        }
    })
}

fn parse(body: &str) -> Vec<Item> {
    let mut counts = HashMap::new();
    let mut items = Vec::new();
    for line in non_code_lines(body) {
        let (Kind::Todo(done), marker) = kind(line) else {
            continue;
        };
        let title = line[marker..].trim();
        if title.is_empty() {
            continue;
        }
        let count = counts.entry(title).or_insert(0);
        *count += 1;
        if !done {
            items.push(Item {
                title: title.to_owned(),
                occurrence: *count,
                total: 0,
                chosen: false,
                linked: None,
                due: Default::default(),
            });
        }
    }
    for item in &mut items {
        item.total = counts[item.title.as_str()];
    }
    items
}

fn linked_items(db: &Connection, note: i64, body: &str) -> Result<Vec<Item>, String> {
    let mut items = parse(body);
    let mut stmt = db
        .prepare(
            "SELECT item, occurrence, task_id FROM checklist_tasks
        WHERE note_id=?1 ORDER BY occurrence",
        )
        .map_err(|e| e.to_string())?;
    let links = stmt
        .query_map([note], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    // Match exact occurrences first. A deleted duplicate can leave a link past
    // the end of its group. Keep that task visible and account for it once.
    for link in links {
        let (title, occurrence, id) = link.map_err(|e| e.to_string())?;
        let Some(total) = items.iter().find(|i| i.title == title).map(|i| i.total) else {
            continue;
        };
        let available = items.iter_mut().find(|i| {
            i.title == title
                && i.linked.is_none()
                && (i.occurrence == occurrence || occurrence > total)
        });
        if let Some(item) = available {
            item.linked = Some(id);
            item.chosen = false;
        } else if occurrence > total {
            items.push(Item {
                title,
                occurrence,
                total,
                linked: Some(id),
                chosen: false,
                due: Default::default(),
            });
        }
    }
    let mut stmt = db
        .prepare("SELECT item,task_id FROM meeting_tasks WHERE note_id=?1")
        .map_err(|e| e.to_string())?;
    let links = stmt
        .query_map([note], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|e| e.to_string())?;
    for item in items.iter_mut().filter(|item| item.linked.is_none()) {
        item.linked = links.get(&super::meeting_data::key(&item.title)).copied();
    }
    Ok(items)
}

pub(super) fn open(s: &mut App, id: i64) {
    super::flush_note(s);
    if s.note_dirty.is_some() {
        return;
    }
    let Some(note) = s.store.note(id) else { return };
    let Some(db) = s.store.reader() else { return };
    let items = match linked_items(db, id, &note.body) {
        Ok(items) => items,
        Err(e) => {
            s.store.error = Some(e);
            return;
        }
    };
    s.nv.meeting = None;
    s.nv.extract = Some(Extract {
        note: id,
        project: note.project_id,
        items,
    });
}

fn create(db: &mut Connection, draft: &Extract) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let note = vestra_core::get_note(&tx, draft.note)?;
    let current = linked_items(&tx, note.id, &note.body)?;
    for item in draft
        .items
        .iter()
        .filter(|v| v.chosen && v.linked.is_none())
    {
        let found = current
            .iter()
            .find(|v| v.title == item.title && v.occurrence == item.occurrence);
        if note.deleted_at.is_some() || found.is_none_or(|v| v.total != item.total) {
            return Err(t("Checklist changed. Reopen the task list.").to_owned());
        }
        if found.is_some_and(|v| v.linked.is_some()) {
            continue;
        }
        let due = date_picker::selected(&item.due).and_then(ui::noon);
        let id = super::planning::insert_task(&tx, &item.title, draft.project, due)?;
        tx.execute(
            "INSERT INTO checklist_tasks(note_id,item,occurrence,task_id) VALUES(?1,?2,?3,?4)",
            params![note.id, item.title, item.occurrence, id],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

fn submit(s: &mut App) {
    super::flush_note(s);
    if s.note_dirty.is_some() {
        return;
    }
    let Some(draft) = &s.nv.extract else { return };
    if s.note == Some(draft.note) && s.store.write(|db| create(db, draft)).is_some() {
        open(s, draft.note);
    }
}

pub(super) fn source(s: &App, id: i64, k: &Kit) -> Option<El> {
    let mut query = s
        .store
        .reader()?
        .prepare(
            "SELECT note_id FROM checklist_tasks WHERE task_id=?1
         UNION SELECT source_note_id FROM tasks WHERE id=?1 AND source_note_id IS NOT NULL
         UNION SELECT note_id FROM meeting_tasks WHERE task_id=?1",
        )
        .ok()?;
    let mut links = col().w_full().gap(5.);
    let mut any = false;
    for note_id in query
        .query_map([id], |r| r.get::<_, i64>(0))
        .ok()?
        .flatten()
    {
        let Some(note) = s.store.note(note_id) else {
            continue;
        };
        links = links.child(
            row()
                .w_full()
                .py(5.)
                .gap(6.)
                .center_y()
                .hover_fill(k.c.hover)
                .child(rune::icon(&ui::NOTES, 14.).color(k.c.text_muted))
                .child(
                    text(note.title.clone())
                        .font(face(13.0, 500.0))
                        .color(k.c.text_base)
                        .grow(1.)
                        .w(0.)
                        .wrap(),
                )
                .role("button")
                .label(note.title.clone())
                .focusable(true)
                .press_on_return()
                .key(if any {
                    format!("detail-note-{note_id}")
                } else {
                    "detail-note".into()
                })
                .on_press(move |s: &mut App| {
                    super::flush_note(s);
                    if s.note_dirty.is_none() && super::task_detail::save(s) {
                        super::task_detail::dismiss(s);
                        super::open_note(s, note_id);
                        s.page = crate::Page::Notes;
                    }
                }),
        );
        any = true;
    }
    any.then_some(links)
}

pub(super) fn panel(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let draft = s.nv.extract.as_ref().filter(|d| Some(d.note) == s.note)?;
    let count = draft.items.iter().filter(|item| item.chosen).count();
    let saved = draft
        .items
        .iter()
        .any(|item| item.linked.is_some_and(|id| s.store.task(id).is_some()));
    let mut panel = col()
        .w(354.)
        .h_full()
        .padding(20.)
        .gap(16.)
        .fill(k.c.layer_01)
        .border_sides([0., 0., 0., 1.], k.c.border_muted)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(t("Tasks from checklist"))
                        .font(face(17.0, 500.0))
                        .color(k.c.text_base),
                )
                .child(el().grow(1.))
                .child(
                    btn(None, t("Close"), Look::Ghost, true, k)
                        .key("extract-close")
                        .on_press(|s: &mut App| s.nv.extract = None),
                ),
        )
        .child(
            ui::muted(
                if saved && count == 0 {
                    t("Saved in Tasks on this device.")
                } else {
                    t("Select items to save as tasks on this device.")
                },
                k,
            )
            .w_full()
            .wrap(),
        );
    if count > 0 {
        panel = panel.child(
            crate::select(
                s,
                "extract-project",
                super::project_options(s, t("No project")),
                Some(&draft.project.map(|v| v.to_string()).unwrap_or_default()),
                |s, v| {
                    if let Some(d) = &mut s.nv.extract {
                        d.project = v.parse().ok()
                    }
                },
            )
            .label(t("Project"))
            .build(k, layer),
        );
    }
    let mut list = col()
        .w_full()
        .gap(12.)
        .grow(1.)
        .min_h(0.)
        .scroll(rune::ScrollSpec::default());
    for (index, item) in draft.items.iter().enumerate() {
        let mut line = row().w_full().gap(8.).center_y();
        if let Some(id) = item.linked {
            line = line.child(if s.store.task(id).is_some() {
                btn(
                    None,
                    &format!("{} · TSK-{id:03}", t("Open")),
                    Look::Outline,
                    true,
                    k,
                )
                .key(format!("extract-link-{index}"))
                .on_press(move |s: &mut App| s.edit_task(id))
            } else {
                ui::muted(t("In trash"), k)
            });
        } else {
            let mut check = el()
                .size(17., 17.)
                .radius(4.)
                .center()
                .border(1., k.c.text_muted);
            if item.chosen {
                check = check
                    .fill(k.c.text_base)
                    .child(rune::icon(&ui::CHECK, 12.).color(k.c.page));
            }
            line = line
                .child(check)
                .role("checkbox")
                .focusable(true)
                .press_on_return()
                .label(item.title.clone())
                .key(format!("extract-pick-{index}"))
                .on_press(move |s: &mut App| {
                    if let Some(v) = s.nv.extract.as_mut().and_then(|d| d.items.get_mut(index)) {
                        v.chosen = !v.chosen;
                    }
                });
        }
        list = list.child(
            line.child(
                text(item.title.clone())
                    .font(face(13.0, 500.0))
                    .color(k.c.text_base)
                    .grow(1.)
                    .w(0.)
                    .wrap(),
            ),
        );
        if item.chosen {
            list = list.child(date_picker::field(
                &item.due,
                format!("extract-date-{index}"),
                t("Add due date"),
                Style::Optional,
                move |s| &mut s.nv.extract.as_mut().unwrap().items[index].due,
                k,
                layer,
            ));
        }
        list = list.child(el().h(1.).w_full().fill(k.c.border_muted));
    }
    if draft.items.is_empty() {
        list = list.child(ui::muted(t("No open checklist items."), k));
    }
    panel = panel.child(list).children(
        s.store
            .error
            .as_ref()
            .map(|e| text(e.clone()).color(k.c.danger.fg).wrap().w_full()),
    );
    if count > 0 {
        let caption = format!(
            "{} {count} {}",
            t("Create"),
            if count == 1 {
                t("task")
            } else {
                t("selected tasks")
            }
        );
        panel = panel.child(
            btn(Some(&ui::PLUS), &caption, Look::Primary, false, k)
                .key("extract-create")
                .on_press(submit),
        );
    }
    let id = draft.note;
    panel = panel.child(
        btn(
            Some(&ui::NOTES),
            t("Create one task from the whole note"),
            Look::Ghost,
            false,
            k,
        )
        .key("note-to-task")
        .on_press(move |s: &mut App| super::notes_tools::to_task(s, id)),
    );
    Some(panel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_paired_fences_hide_checklist_examples() {
        assert!(parse("~~~example md\n- [ ] Demo\n~~~~").is_empty());
        assert!(parse("```md\n- [ ] Demo\n````").is_empty());
        let items = parse("```sql SELECT 1\n- [ ] First\n```md\n- [ ] Sample\n```\n- [ ] Last");
        assert_eq!(
            items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
            ["First", "Last"]
        );
    }

    #[test]
    fn deleting_an_earlier_duplicate_keeps_the_link() {
        let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let body = "- [ ] Pay\n- [ ] Pay";
        let note = vestra_core::create_note(
            &db,
            "Test".into(),
            "".into(),
            "".into(),
            body.into(),
            None,
            None,
        )
        .unwrap();
        let mut draft = Extract {
            note: note.id,
            project: None,
            items: parse(body),
        };
        draft.items[1].chosen = true;
        create(&mut db, &draft).unwrap();
        db.execute("UPDATE notes SET body='- [ ] Pay' WHERE id=?1", [note.id])
            .unwrap();
        assert!(create(&mut db, &draft).is_err());
        let items = linked_items(&db, note.id, "- [ ] Pay").unwrap();
        assert!(!items[0].chosen);
        assert_eq!(
            items[0].linked,
            Some(vestra_core::list_tasks(&db).unwrap()[0].id)
        );
    }

    #[test]
    fn retries_duplicates_and_single_note_conversion_are_independent() {
        let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let body = "- [ ] Pay\n- [x] Sent\n- [ ] Pay\n- [ ] Skip";
        let note = vestra_core::create_note(
            &db,
            "Pay".into(),
            "".into(),
            "".into(),
            body.into(),
            None,
            None,
        )
        .unwrap();
        vestra_core::convert_note_to_task(&db, note.id).unwrap();
        let mut draft = Extract {
            note: note.id,
            project: None,
            items: parse(body),
        };
        assert!(draft.items.iter().all(|item| !item.chosen));
        draft.items[0].chosen = true;
        draft.items[1].chosen = true;
        draft.items[1].title = "Missing".into();
        assert!(create(&mut db, &draft).is_err());
        assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 1);
        draft.items[1].title = "Pay".into();
        draft.items[1].due = DateFieldState::new(rune_kit::DateValue::new(2026, 12, 16));
        for _ in 0..2 {
            create(&mut db, &draft).unwrap();
        }

        assert_eq!(vestra_core::get_note(&db, note.id).unwrap().body, body);
        vestra_core::convert_note_to_task(&db, note.id).unwrap();
        let tasks = vestra_core::list_tasks(&db).unwrap();
        assert_eq!(tasks.len(), 3);
        assert!(tasks.iter().all(|t| t.owner.is_empty()));
        assert_eq!(tasks.iter().filter(|t| t.due_date.is_some()).count(), 1);
    }
}

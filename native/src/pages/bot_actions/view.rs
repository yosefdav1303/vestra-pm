use super::*;
use crate::Page;
use crate::pages::parts::{Look, btn, face, tool};
use chrono::{Local, TimeZone};
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextArea, TextInput};

fn paragraph(value: impl Into<String>, k: &Kit) -> El {
    text(value.into())
        .font(face(13., 500.))
        .color(k.c.text_base)
        .w_full()
        .wrap()
}

fn link(label: String, k: &Kit) -> El {
    row()
        .w_full()
        .py(6.)
        .center_y()
        .gap(8.)
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .child(paragraph(label, k).w(0.).grow(1.))
        .child(icon(&ui::ARROW_UP_RIGHT, 14.).color(k.c.text_muted))
}

fn note_link(s: &App, id: i64, project: Option<i64>, label: &str, k: &Kit) -> El {
    let Some(note) = s
        .store
        .note(id)
        .filter(|n| n.project_id == project && visible(n, bot_view::scope(s)))
    else {
        return ui::muted(t("Source unavailable"), k);
    };
    link(format!("{label} · {}", note.title), k).on_press(move |s: &mut App| {
        if s.store
            .note(id)
            .is_some_and(|n| n.project_id == project && visible(n, bot_view::scope(s)))
        {
            crate::pages::open_note(s, id);
            s.page = Page::Notes;
        }
    })
}

fn task_link(s: &App, id: i64, project: Option<i64>, label: &str, k: &Kit) -> El {
    let Some(task) = s
        .store
        .task(id)
        .filter(|task| task.project_id == project && task.deleted_at.is_none())
    else {
        return ui::muted(t("Source unavailable"), k);
    };
    let label = if label.ends_with(&task.title) {
        format!("{label} · TSK-{id:03}")
    } else {
        format!("{label} · TSK-{id:03} · {}", task.title)
    };
    link(label, k).on_press(move |s: &mut App| {
        if allowed(bot_view::scope(s), project)
            && s.store.task(id).is_some_and(|t| t.project_id == project)
        {
            s.edit_task(id);
        }
    })
}

fn week(s: &mut App, id: i64) {
    let result = s
        .store
        .reader()
        .ok_or_else(changed)
        .and_then(|db| Draft::weekly(db, id, bot_view::scope(s)));
    answer(s, t("Weekly digest"), result);
}

fn refresh(s: &mut App, at: usize) {
    if s.chat.busy() {
        return;
    }
    crate::pages::flush_note(s);
    if s.note_dirty.is_some() {
        return;
    }
    let Some(draft) = s.chat.drafts.get(at) else {
        return;
    };
    let turn = draft.turn;
    let Some((true, prompt)) = s.chat.thread.get(turn.saturating_sub(1)) else {
        return;
    };
    let result = s
        .store
        .reader()
        .ok_or_else(changed)
        .and_then(|db| draft.refresh(db, bot_view::scope(s), prompt));
    if matches!(draft.state, State::Created(_)) || draft.saved.is_some() {
        // Keep each approval and Undo with its original result.
        let prompt = prompt.clone();
        answer(s, &prompt, result);
        return;
    }
    match result {
        Err(e) => s.chat.error = Some(e),
        Ok(mut fresh) => {
            fresh.turn = turn;
            if s.chat.drafts.iter().filter(|d| d.turn == turn).count() == 1 {
                s.chat.thread[turn].1 = message(&fresh).to_owned();
            }
            s.chat.drafts[at] = fresh;
            s.chat.error = None;
            assistant::save_chats(s);
        }
    }
}

fn notes(s: &App, mut body: El, scope: Option<i64>, k: &Kit) -> El {
    for note in s.store.notes.iter().filter(|n| visible(n, scope)).take(10) {
        let id = note.id;
        let title = if note.title.is_empty() {
            t("Untitled")
        } else {
            &note.title
        };
        let project = s
            .store
            .project_name(note.project_id)
            .unwrap_or(t("No project"));
        body = body.child(
            link(format!("{title} · {project} · #{id}"), k)
                .key(format!("bot-pick-note-{id}"))
                .on_press(move |s: &mut App| from_note(s, id)),
        );
    }
    body.child(
        btn(None, t("Paste meeting notes"), Look::Outline, true, k).on_press_tx(
            |s: &mut App, tx: &mut Tx| {
                s.chat.prompt = TextEdit::new(format!(
                    "{}:\n{}",
                    t("Take follow-ups from these notes"),
                    s.chat.prompt.text
                ));
                tx.focus("chat-input", false);
            },
        ),
    )
}

enum Action {
    Create,
    Undo,
    Cancel,
    Save,
}

fn apply(s: &mut App, at: usize, action: Action) {
    if matches!(action, Action::Create) && !bot_view::allows(s, Builtin::Reports) {
        s.chat.error = Some(crate::pages::bot_requests::off_words(Builtin::Reports));
        return;
    }
    let scope = bot_view::scope(s);
    let Some(draft) = s.chat.drafts.get_mut(at) else {
        return;
    };
    let ok = match action {
        Action::Create if matches!(draft.state, State::Review) => s
            .store
            .write(|db| draft.create(db, scope))
            .map(|items| draft.state = State::Created(items)),
        Action::Undo if matches!(draft.state, State::Created(_)) => s
            .store
            .write(|db| draft.undo(db, scope))
            .map(|_| draft.state = State::Undone),
        Action::Save if draft.saved.is_none() => s
            .store
            .write(|db| draft.save(db, scope))
            .map(|id| draft.saved = Some(id)),
        Action::Cancel if matches!(draft.state, State::Review) => {
            draft.state = State::Cancelled;
            draft.edit = None;
            Some(())
        }
        _ => return,
    };
    if ok.is_none() {
        s.chat.error = Some(s.store.error.clone().unwrap_or_else(changed));
        return;
    }
    if draft.brief.is_none() {
        s.chat.thread[draft.turn].1 = summary(draft);
    }
    s.chat.error = None;
    assistant::save_chats(s);
}

fn summary(draft: &Draft) -> String {
    match &draft.state {
        State::Created(items) => {
            let selected = draft.items.iter().filter(|item| item.selected).count();
            let mut summary =
                t("Tasks created · {0}").replace("{0}", &draft.created().count().to_string());
            let skipped = draft
                .items
                .iter()
                .filter(|item| !item.selected && item.existing.is_empty())
                .count();
            if skipped > 0 {
                summary.push_str(" · ");
                summary.push_str(&t("Skipped · {0}").replace("{0}", &skipped.to_string()));
            }
            if selected > items.len() {
                summary.push_str(" · ");
                summary.push_str(
                    &t("Could not save {0}").replace("{0}", &(selected - items.len()).to_string()),
                );
            }
            summary
        }
        State::Cancelled => t("Cancelled").into(),
        State::Undone => t("Undone").into(),
        State::Review => message(draft).into(),
    }
}

fn finish_edit(s: &mut App, at: usize) {
    let Some(draft) = s.chat.drafts.get_mut(at) else {
        return;
    };
    let Some((idx, edit)) = draft.edit.as_ref() else {
        return;
    };
    let key = meeting::key(&edit.text);
    if key.is_empty() {
        s.chat.error = Some(t("A task needs a title").into());
        return;
    }
    if s.store.tasks.iter().any(|task| {
        task.project_id == draft.project
            && task.status != "cancelled"
            && task.deleted_at.is_none()
            && meeting::key(&task.title) == key
    }) || draft
        .items
        .iter()
        .enumerate()
        .any(|(n, item)| n != *idx && meeting::key(&item.title) == key)
    {
        s.chat.error = Some(t("Choose a different title. This task already exists.").into());
        return;
    }
    draft.items[*idx].title = edit.text.trim().to_owned();
    draft.edit = None;
    s.chat.error = None;
    assistant::save_chats(s);
}

fn turn_key(s: &App, draft: &Draft) -> String {
    if draft.brief.is_some()
        && s.chat
            .drafts
            .iter()
            .filter(|d| d.turn == draft.turn)
            .count()
            > 1
    {
        format!("{}-{}", draft.turn, draft.project.unwrap_or_default())
    } else {
        draft.turn.to_string()
    }
}

fn line(s: &App, at: usize, index: usize, k: &Kit) -> El {
    let draft = &s.chat.drafts[at];
    let item = &draft.items[index];
    let mut mark = el()
        .size(17., 17.)
        .radius(4.)
        .center()
        .border(1., k.c.text_muted);
    if item.selected {
        mark = mark.child(icon(&ui::CHECK, 13.).color(k.c.text_base));
    }
    let mut result = row().w_full().center_y().gap(10.).py(3.);
    if let Some((_, edit)) = draft.edit.as_ref().filter(|(i, _)| *i == index) {
        return result
            .child(
                TextInput::new(edit)
                    .width(None)
                    .autofocus()
                    .placeholder(t("Task title"))
                    .on_edit(move |s: &mut App| &mut s.chat.drafts[at].edit.as_mut().unwrap().1)
                    .on_submit(move |s: &mut App, _: &mut Tx| finish_edit(s, at))
                    .build(k)
                    .grow(1.)
                    .w(0.),
            )
            .child(
                btn(None, t("Done"), Look::Outline, true, k)
                    .on_press(move |s: &mut App| finish_edit(s, at)),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, true, k).on_press(move |s: &mut App| {
                    s.chat.drafts[at].edit = None;
                    s.chat.error = None;
                }),
            );
    }
    result = result.child(
        row()
            .center_y()
            .py(6.)
            .gap(9.)
            .grow(1.)
            .w(0.)
            .key(format!("bot-select-{}-{index}", turn_key(s, draft)))
            .role("checkbox")
            .label(item.title.clone())
            .focusable(true)
            .press_on_return()
            .child(mark)
            .child(paragraph(item.title.clone(), k).grow(1.).w(0.))
            .on_press(move |s: &mut App| {
                let item = &mut s.chat.drafts[at].items[index];
                item.selected = !item.selected;
                assistant::save_chats(s);
            }),
    );
    if draft.edit.is_none() {
        result = result.child(tool(&ui::PENCIL, t("Edit title"), false, k).on_press(
            move |s: &mut App| {
                let draft = &mut s.chat.drafts[at];
                draft.edit = Some((index, TextEdit::new(draft.items[index].title.clone())));
            },
        ));
    }
    result
}

fn choose(s: &mut App, at: usize, project: i64, event: Option<i64>, note: Option<i64>) {
    if s.chat.busy() {
        return;
    }
    crate::pages::flush_note(s);
    if s.note_dirty.is_some() {
        return;
    }
    let draft = &s.chat.drafts[at];
    let request = match &draft.source {
        Source::ChooseBrief { request, .. } => request,
        _ => &draft.brief.as_ref().unwrap().request,
    };
    let result = s.store.reader().ok_or_else(changed).and_then(|db| {
        brief::build(
            db,
            bot_view::scope(s),
            project,
            request.clone(),
            event,
            note,
        )
    });
    match result {
        Err(error) => s.chat.error = Some(error),
        Ok(mut result) => {
            result.turn = draft.turn;
            if s.chat
                .drafts
                .iter()
                .filter(|d| d.turn == draft.turn)
                .count()
                == 1
            {
                s.chat.thread[draft.turn].1 = message(&result).to_owned();
            }
            s.chat.drafts[at] = result;
            s.chat.error = None;
            assistant::save_chats(s);
        }
    }
}

fn brief_text(s: &App, at: usize, mut body: El, k: &Kit) -> El {
    let draft = &s.chat.drafts[at];
    let info = draft.brief.as_ref().unwrap();
    if info.team() {
        body = body.child(paragraph(t("Team update · Draft only"), k));
        if info.closed {
            return body.child(btn(None, t("Show draft"), Look::Outline, true, k).key(format!("bot-brief-open-{at}")).on_press(
                move |s: &mut App| {
                    s.chat.drafts[at].brief.as_mut().unwrap().closed = false;
                    assistant::save_chats(s);
                },
            ));
        }
        body = body.child(paragraph(
            t("No channel, recipient, sender account or attachments selected."),
            k,
        ));
    }
    if let Some(edit) = &info.edit {
        return body
            .child(
                TextArea::new(edit)
                    .width(None)
                    .auto_grow(4, 240)
                    .on_edit(move |s: &mut App| {
                        s.chat.drafts[at]
                            .brief
                            .as_mut()
                            .unwrap()
                            .edit
                            .as_mut()
                            .unwrap()
                    })
                    .build(k)
                    .key(format!("bot-brief-text-{at}")),
            )
            .child(
                row()
                    .gap(6.)
                    .child(btn(None, t("Done"), Look::Outline, true, k).key(format!("bot-brief-done-{at}")).on_press(
                        move |s: &mut App| {
                            let info = s.chat.drafts[at].brief.as_mut().unwrap();
                            if let Some(edit) = info
                                .edit
                                .take()
                                .filter(|value| !value.text.trim().is_empty())
                            {
                                info.body = edit.text.clone();
                                assistant::save_chats(s);
                            }
                        },
                    ))
                    .child(btn(None, t("Cancel"), Look::Ghost, true, k).on_press(
                        move |s: &mut App| {
                            s.chat.drafts[at].brief.as_mut().unwrap().edit = None;
                        },
                    )),
            );
    }
    let Ok(text) = draft.update_body(&s.store.tasks) else {
        return body.child(paragraph(changed(), k));
    };
    let mut controls = row().gap(6.);
    if draft.saved.is_none() {
        controls = controls.child(
            btn(None, t("Edit"), Look::Outline, true, k)
                .key(format!("bot-brief-edit-{at}"))
                .on_press(move |s: &mut App| {
                    let info = s.chat.drafts[at].brief.as_mut().unwrap();
                    info.edit = Some(TextEdit::new(info.body.clone()));
                }),
        );
    }
    controls = controls.child(
        btn(None, t("Copy"), Look::Outline, true, k)
            .key(format!("bot-brief-copy-{at}"))
            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                let draft = &s.chat.drafts[at];
                let scope = bot_view::scope(s);
                let result = s.store.reader().ok_or_else(changed).and_then(|db| {
                    draft.validate(db, scope)?;
                    draft.check_brief(db, scope)?;
                    draft.update_body(&s.store.tasks)
                });
                match result {
                    Ok(text) => {
                        tx.copy(text);
                        s.chat.said = Some(t("Answer copied").to_owned());
                    }
                    Err(error) => s.chat.error = Some(error),
                }
            }),
    );
    if info.team() {
        controls = controls.child(btn(None, t("Close"), Look::Ghost, true, k).key(format!("bot-brief-close-{at}")).on_press(
            move |s: &mut App| {
                s.chat.drafts[at].brief.as_mut().unwrap().closed = true;
                assistant::save_chats(s);
            },
        ));
    }
    body.child(paragraph(text, k)).child(controls)
}

pub(in crate::pages) fn card(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let mut results = s
        .chat
        .drafts
        .iter()
        .enumerate()
        .filter(|(_, d)| d.turn == turn)
        .filter_map(|(at, _)| result(s, at, k));
    let first = results.next()?;
    Some(
        results.fold(col().w_full().gap(12.).child(first), |body, item| {
            body.child(item)
        }),
    )
}

fn result(s: &App, at: usize, k: &Kit) -> Option<El> {
    let draft = &s.chat.drafts[at];
    let turn = turn_key(s, draft);
    let scope = bot_view::scope(s);
    let project = draft.project;
    let mut body = col().w_full().gap(6.).key(format!("bot-review-{turn}"));
    if !allowed(scope, project) {
        return Some(ui::muted(t("Source unavailable"), k));
    }
    match draft.source {
        Source::ChooseBrief { ref choices, .. } => {
            for &(id, event) in choices {
                let Some(project) = s
                    .store
                    .project_name(Some(id))
                    .filter(|_| allowed(scope, Some(id)))
                else {
                    continue;
                };
                let mut label = format!("{project} · #{id}");
                if let Some(task_id) = event {
                    let Some(task) = s
                        .store
                        .task(task_id)
                        .filter(|t| t.project_id == Some(id) && t.deleted_at.is_none())
                    else {
                        continue;
                    };
                    let date = task.due_date.and_then(ui::day_of)?;
                    label.push_str(&format!(" · {date} · {} · TSK-{task_id:03}", task.title));
                }
                body = body.child(
                    link(label, k).on_press(move |s: &mut App| choose(s, at, id, event, None)),
                );
            }
            return Some(body);
        }
        Source::ChooseNote => return Some(notes(s, body, project, k)),
        Source::ChooseProject => {
            for project in s
                .store
                .projects
                .iter()
                .filter(|p| allowed(scope, Some(p.id)))
            {
                let id = project.id;
                body = body
                    .child(link(project.name.clone(), k).on_press(move |s: &mut App| week(s, id)));
            }
            return Some(body);
        }
        Source::Note { id, .. } => {
            if !s
                .store
                .note(id)
                .is_some_and(|n| visible(n, scope) && n.project_id == project)
            {
                return Some(ui::muted(t("Source unavailable"), k));
            }
            body = body.child(note_link(s, id, project, t("Source"), k));
        }
        Source::Week | Source::Paste | Source::Project | Source::NoRisk => {}
    }
    let when = crate::pages::date_picker::stamp(Local.timestamp_opt(draft.checked, 0).single()?);
    let name = s
        .store
        .project_name(project)
        .unwrap_or(if matches!(draft.source, Source::NoRisk) {
            t("Entire workspace")
        } else {
            t("No project")
        });
    body = body.child(ui::muted(format!("{name} · {when}"), k));
    if let Some(info) = &draft.brief {
        let id = project?;
        if !s
            .store
            .projects
            .iter()
            .any(|p| p.id == id && !matches!(p.status.as_str(), "archived" | "done"))
            || draft.evidence.iter().filter_map(|f| f.task).any(|id| {
                !s.store
                    .task(id)
                    .is_some_and(|task| task.project_id == project && task.deleted_at.is_none())
            })
        {
            return Some(ui::muted(t("Source unavailable"), k));
        }
        if !matches!(draft.state, State::Review) {
            body = body.child(paragraph(summary(draft), k));
        }
        if matches!(info.request, brief::Request::Meeting { .. }) {
            body = brief_text(s, at, body, k);
            if info.checked_tasks > 5 + usize::from(info.event.is_some()) {
                body = body.child(
                    link(t("Show all open tasks").into(), k).on_press(move |s: &mut App| {
                        if allowed(bot_view::scope(s), Some(id)) {
                            use crate::pages::project_page::{Tab, open_project};
                            open_project(s, id, Tab::Tasks);
                        }
                    }),
                );
            }
        }
        body = body.child(
            btn(
                None,
                if info.steps {
                    t("Hide steps")
                } else {
                    t("View steps")
                },
                Look::Ghost,
                true,
                k,
            )
            .key(format!("bot-steps-{at}"))
            .on_press(move |s: &mut App| {
                let info = s.chat.drafts[at].brief.as_mut().unwrap();
                info.steps = !info.steps;
            }),
        );
        if info.steps {
            body = body.child(paragraph(
                t("Open tasks checked · {0}").replace("{0}", &info.checked_tasks.to_string()),
                k,
            ));
            if let Source::Note { id, .. } = draft.source {
                body = body.child(note_link(s, id, project, t("Meeting notes checked"), k));
            } else if draft.evidence.iter().any(|fact| fact.text == t("I found no meeting notes in this project.")) {
                body = body.child(paragraph(t("No matching meeting notes"), k));
            }
            if !draft.items.is_empty() {
                body = body.child(paragraph(
                    t("Follow-ups checked against Tasks · {0}").replace("{0}", &draft.items.len().to_string()),
                    k,
                ));
            }
        }
        if matches!(draft.state, State::Review)
            && draft.saved.is_none()
            && draft.edit.is_none()
            && info.edit.is_none()
            && s.store.notes.iter().any(|n| visible(n, project))
        {
            if matches!(info.request, brief::Request::Risk { followups: true, .. })
                && matches!(draft.source, Source::Note{..})
                && draft.items.is_empty() && info.picked.is_none()
            {
                body = body.child(paragraph(t("The latest note lists no follow-ups. Choose a note to review individual lines."), k));
            }
            body = body.child(
                btn(
                    None,
                    if info.choosing {
                        t("Cancel")
                    } else {
                        t("Choose a note")
                    },
                    Look::Outline,
                    true,
                    k,
                )
                .on_press(move |s: &mut App| {
                    let info = s.chat.drafts[at].brief.as_mut().unwrap();
                    info.choosing = !info.choosing;
                }),
            );
            if info.choosing {
                let event = info.event;
                for note in s.store.notes.iter().filter(|n| visible(n, project)) {
                    let note_id = note.id;
                    body = body.child(
                        link(format!("{} · #{note_id}", note.title), k)
                            .on_press(move |s: &mut App| choose(s, at, id, event, Some(note_id))),
                    );
                }
            }
        }
    }
    let show_links = draft
        .brief
        .as_ref()
        .is_none_or(|info| info.steps || matches!(info.request, brief::Request::Risk { .. }));
    for fact in draft.evidence.iter().filter(|_| show_links) {
        body = body.child(match (fact.task, fact.note) {
            (Some(id), _) => task_link(s, id, project, &fact.text, k),
            (_, Some(id)) => note_link(s, id, project, &fact.text, k),
            _ => paragraph(fact.text.clone(), k),
        });
    }
    if matches!(draft.source, Source::Week) {
        let id = project?;
        body = body.child(
            btn(None, t("Check again"), Look::Outline, true, k)
                .on_press(move |s: &mut App| week(s, id)),
        );
        if s.store.notes.iter().any(|note| visible(note, project)) {
            body = body.child(
                btn(None, t("Choose a note"), Look::Outline, true, k).on_press(
                    move |s: &mut App| {
                        answer(
                            s,
                            t("Take follow-ups from this note"),
                            Ok(Draft::new(Source::ChooseNote, project)),
                        )
                    },
                ),
            );
        }
    }
    for (index, item) in draft.items.iter().enumerate() {
        if !item.existing.is_empty() {
            let label = if item.existing.len() > 1 {
                t("Multiple matches")
            } else {
                t("Already in Tasks")
            };
            for &id in &item.existing {
                body = body.child(task_link(s, id, project, label, k));
            }
        } else if matches!(draft.state, State::Review) {
            body = body.child(line(s, at, index, k));
        }
    }
    match &draft.state {
        State::Review if draft.items.iter().any(|item| item.existing.is_empty()) => {
            let count = draft.items.iter().filter(|item| item.selected).count();
            let mut actions = row().gap(6.);
            if count > 0
                && draft.edit.is_none()
                && draft.brief.as_ref().is_none_or(|b| b.edit.is_none())
            {
                let label = if count == 1 {
                    t("Create task").to_owned()
                } else {
                    t("Create {0} tasks").replace("{0}", &count.to_string())
                };
                actions = actions.child(
                    btn(None, &label, Look::Primary, false, k)
                        .key(format!("bot-create-{turn}"))
                        .on_press(move |s: &mut App| apply(s, at, Action::Create)),
                );
            }
            body = body.child(
                actions.child(
                    btn(None, t("Cancel"), Look::Ghost, false, k)
                        .on_press(move |s: &mut App| apply(s, at, Action::Cancel)),
                ),
            );
        }
        State::Created(items) => {
            for item in items {
                body = body.child(task_link(s, item.id, project, t("Open task"), k));
            }
            body = body.child(
                btn(
                    None,
                    if draft.brief.as_ref().is_some_and(|b| !b.previous.is_empty()) {
                        t("Undo this batch of tasks")
                    } else {
                        t("Undo and archive created tasks")
                    },
                    Look::Outline,
                    true,
                    k,
                )
                .key(format!("bot-undo-{turn}"))
                .on_press(move |s: &mut App| apply(s, at, Action::Undo)),
            );
        }
        State::Cancelled | State::Undone | State::Review => {}
    }
    if let Some(info) = &draft.brief {
        if info.team() && !matches!(draft.state, State::Cancelled) {
            body = brief_text(s, at, body, k);
        }
        if info.edit.is_some() {
            return Some(body);
        }
    }
    if let Some(id) = draft.saved {
        body = body.child(note_link(s, id, project, t("Open note"), k));
    } else if matches!(draft.source, Source::Week)
        || matches!(draft.state, State::Created(_))
        || draft.brief.is_some()
            && matches!(draft.state, State::Review)
            && draft.items.iter().all(|i| !i.existing.is_empty())
    {
        body = body.child(
            btn(None, t("Save to Notes"), Look::Outline, true, k)
                .key(format!("bot-save-{turn}"))
                .on_press(move |s: &mut App| apply(s, at, Action::Save)),
        );
    }
    let remaining = draft
        .items
        .iter()
        .filter(|item| item.existing.is_empty())
        .count();
    let resume = matches!(&draft.state, State::Created(items) if items.len() < remaining);
    if resume
        || matches!(draft.state, State::Review)
            && matches!(
                draft.source,
                Source::Note { .. } | Source::Paste | Source::Project
            )
            && draft.edit.is_none()
    {
        body = body.child(
            btn(
                None,
                if resume {
                    t("Resume from here")
                } else {
                    t("Check again")
                },
                Look::Ghost,
                true,
                k,
            )
            .key(format!("bot-refresh-{turn}"))
            .on_press(move |s: &mut App| refresh(s, at)),
        );
    }
    Some(body)
}

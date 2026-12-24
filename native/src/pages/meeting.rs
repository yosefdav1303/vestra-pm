//! Review a meeting in the Notes editor before creating or linking anything.
use super::meeting_data::{self as data, Draft, Mode};
use super::parts::{Look, btn, face, tool};
use super::project_page::{self, Tab};
use crate::{App, Page, i18n::t, ui};
use rune::{El, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};

pub(super) fn open(s: &mut App, id: i64, mode: Mode) {
    super::flush_note(s);
    if s.note_dirty.is_some() {
        return;
    }
    if s.note != Some(id) {
        super::open_note(s, id);
    }
    let (Some(note), Some(db)) = (s.store.note(id), s.store.reader()) else {
        return;
    };
    let draft = match data::draft(db, note, mode) {
        Ok(d) => d,
        Err(e) => {
            s.store.error = Some(e);
            return;
        }
    };
    s.page = Page::Notes;
    s.nv.source = None;
    s.nv.extract = None;
    s.nv.block = None;
    s.nv.cell = None;
    s.nv.selecting_all = false;
    s.nv.drag_sel = None;
    s.nv.titling = false;
    s.nv.meeting = Some(draft);
}

pub(super) fn trigger(id: i64, k: &Kit) -> El {
    btn(
        Some(&ui::SPARKLES),
        t("Review meeting"),
        Look::Outline,
        false,
        k,
    )
    .key("meeting-open")
    .on_press(move |s: &mut App| open(s, id, Mode::Review))
}

fn submit(s: &mut App) {
    super::flush_note(s);
    if s.note_dirty.is_some() {
        return;
    }
    let Some(d) = s.nv.meeting.as_ref().filter(|d| Some(d.id) == s.note) else {
        return;
    };
    if d.mode == Mode::Review {
        if s.store.write(|db| data::apply(db, d)).is_some() {
            let project = d.project;
            s.nv.meeting = None;
            if let Some(id) = project {
                if s.projects.open.is_some() {
                    project_page::close_project(s);
                }
                project_page::open_project(s, id, Tab::Board);
            } else {
                s.page = Page::Tasks;
            }
        }
    } else {
        let body = data::output(d, &s.store.tasks);
        if !body.is_empty()
            && let Some(id) = s.store.write(|db| data::save_output(db, d, &body))
        {
            super::open_note(s, id);
        }
    }
}

fn heading(label: &str, n: usize, k: &Kit) -> El {
    ui::eyebrow(&format!("{label} · {n}"), k).pt(8.)
}

fn paragraph(line: &str, k: &Kit) -> El {
    text(line.to_owned())
        .font(face(14.0, 500.0).lh(20.))
        .color(k.c.text_base)
        .w_full()
        .wrap()
}

fn linked(s: &App, id: i64, k: &Kit) -> El {
    let Some(task) = s.store.task(id) else {
        return ui::muted(format!("TSK-{id:03} · {}", t("In trash")), k);
    };
    row()
        .w_full()
        .gap(10.)
        .py(6.)
        .radius(6.)
        .hover_fill(k.c.hover)
        .role("button")
        .label(task.title.clone())
        .focusable(true)
        .press_on_return()
        .key(format!("meeting-linked-{id}"))
        .on_press(move |s: &mut App| s.edit_task(id))
        .child(icon(&ui::LINK, 16.).color(ui::rgb("#4fcf8c")))
        .child(
            col()
                .grow(1.)
                .w(0.)
                .gap(4.)
                .child(paragraph(&task.title, k))
                .child(ui::label(
                    format!("TSK-{id:03} · {}", ui::status_label(&task.status)),
                    k,
                )),
        )
        .child(icon(&ui::ARROW_UP_RIGHT, 14.).color(k.c.text_muted))
}

fn proposals(d: &Draft, k: &Kit) -> (El, Option<String>) {
    let c = &k.c;
    let mut list = col().w_full().gap(6.);
    let mut count = 0;
    let mut valid = true;
    let mut titles = std::collections::HashSet::new();
    if !d.proposals.is_empty() {
        list = list.child(heading(t("Follow-ups"), d.proposals.len(), k));
    } else if d.linked.is_empty() {
        list = list.child(
            ui::muted(
                t("Use a Follow-ups heading or add unchecked items in Notes."),
                k,
            )
            .w_full()
            .wrap(),
        );
    }
    for (index, item) in d.proposals.iter().enumerate() {
        let mut check = el()
            .size(17., 17.)
            .radius(4.)
            .center()
            .border(1., c.text_muted);
        if item.chosen {
            count += 1;
            check = check
                .fill(ui::rgb(ui::PINK_DARK))
                .child(icon(&ui::CHECK, 13.).color(ui::rgb("#151518")));
        }
        let title = &item.title.text;
        let key = data::key(title);
        let matched = d.matches.get(&key);
        let (hint, color) = if key.is_empty() {
            valid &= !item.chosen;
            (t("A task needs a title").into(), c.danger.fg)
        } else if item.chosen && !titles.insert(key) {
            (
                t("Shared task in this selection").into(),
                ui::rgb("#edbe5a"),
            )
        } else if let Some(ids) = matched {
            if let [id] = ids.as_slice() {
                (format!("{} TSK-{id:03}", t("Link to")), ui::rgb("#4fcf8c"))
            } else {
                valid &= !item.chosen;
                (
                    t("Multiple tasks match. Change the title or deselect it.").into(),
                    c.danger.fg,
                )
            }
        } else {
            (t("New task").into(), c.text_muted)
        };
        let editing = d.editing == Some(index);
        let mut line = row()
            .key(format!("meeting-row-{index}"))
            .w_full()
            .gap(10.)
            .py(9.)
            .border_sides([0., 0., 1., 0.], c.border_muted)
            .child(
                el().pt(2.)
                    .child(check)
                    .key(format!("meeting-check-{index}"))
                    .role("checkbox")
                    .label(title.clone())
                    .focusable(true)
                    .press_on_return()
                    .on_press(move |s: &mut App| {
                        if let Some(item) =
                            s.nv.meeting
                                .as_mut()
                                .and_then(|d| d.proposals.get_mut(index))
                        {
                            item.chosen = !item.chosen;
                        }
                    }),
            );
        let field = if editing {
            TextInput::new(&item.title)
                .width(None)
                .autofocus()
                .placeholder(t("Task title"))
                .on_edit(move |s: &mut App| {
                    &mut s.nv.meeting.as_mut().unwrap().proposals[index].title
                })
                .on_submit(|s: &mut App, _: &mut Tx| {
                    if let Some(d) = &mut s.nv.meeting {
                        d.editing = None;
                    }
                })
                .build(k)
                .key(format!("meeting-title-{index}"))
        } else {
            paragraph(title, k).key("proposal-title")
        };
        line = line
            .child(
                col().w(0.).grow(1.).gap(4.).child(field).child(
                    text(hint)
                        .font(face(12.0, 500.0))
                        .color(color)
                        .w_full()
                        .wrap(),
                ),
            )
            .child(
                tool(
                    if editing { &ui::CHECK } else { &ui::PENCIL },
                    if editing { t("Done") } else { t("Edit title") },
                    false,
                    k,
                )
                .key(format!("meeting-edit-{index}"))
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    if let Some(d) = &mut s.nv.meeting {
                        d.editing = (!editing).then_some(index);
                    }
                    if !editing {
                        tx.focus(format!("meeting-title-{index}"), false);
                    }
                }),
            );
        list = list.child(line);
    }
    (
        list,
        (count > 0 && valid).then(|| format!("{} · {count}", t("Apply selection"))),
    )
}

fn summary(s: &App, d: &Draft, k: &Kit) -> (El, Option<String>) {
    let mut list = col().w_full().gap(10.);
    if d.mode == Mode::Decision {
        list = list.child(heading(
            t("Meeting decisions"),
            d.sections.decisions.len(),
            k,
        ));
        if d.sections.decisions.is_empty() {
            list = list.child(
                ui::muted(t("Add a Decisions heading in Notes."), k)
                    .w_full()
                    .wrap(),
            );
        }
        for line in &d.sections.decisions {
            list = list.child(
                col()
                    .w_full()
                    .padding(12.)
                    .radius(9.)
                    .fill(ui::rgb("#edbe5a").alpha(0.09))
                    .child(paragraph(line, k)),
            );
        }
        if !d.sections.reasons.is_empty() {
            list = list.child(ui::eyebrow(t("Rationale"), k));
            for line in &d.sections.reasons {
                list = list.child(paragraph(line, k));
            }
        }
    }
    list = list.child(heading(t("Open questions"), d.sections.questions.len(), k));
    for line in &d.sections.questions {
        list = list.child(paragraph(line, k));
    }
    let can_save = if d.mode == Mode::Agenda {
        let tasks = data::agenda(d, &s.store.tasks);
        list = list.child(heading(t("Review open tasks"), tasks.len(), k));
        for task in &tasks {
            list = list.child(linked(s, task.id, k));
        }
        !tasks.is_empty() || !d.sections.questions.is_empty()
    } else {
        !d.sections.decisions.is_empty()
    };
    (list, can_save.then(|| t("Save to Notes").to_owned()))
}

pub(super) fn panel(s: &App, k: &Kit) -> Option<El> {
    let d = s.nv.meeting.as_ref().filter(|d| Some(d.id) == s.note)?;
    let c = &k.c;
    let mut tabs = row().w_full().gap(3.);
    for (key, mode, label) in [
        ("tasks", Mode::Review, "Tasks"),
        ("decision", Mode::Decision, t("Decisions")),
        ("agenda", Mode::Agenda, "Agenda"),
    ] {
        tabs = tabs.child(
            btn(
                None,
                label,
                if mode == d.mode {
                    Look::Outline
                } else {
                    Look::Ghost
                },
                true,
                k,
            )
            .key(format!("meeting-{key}"))
            .on_press(move |s: &mut App| {
                if let Some(d) = &mut s.nv.meeting {
                    d.mode = mode;
                    d.editing = None;
                }
            }),
        );
    }
    let mut panel = col()
        .key("meeting-panel")
        .w(372.)
        .h_full()
        .padding(20.)
        .gap(14.)
        .border_sides([0., 0., 0., 1.], c.border_muted)
        .fill(c.layer_01)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(
                    icon(&ui::SPARKLES, 18.).color(ui::rgb(if ui::theme().light {
                        ui::PINK_LIGHT
                    } else {
                        ui::PINK_DARK
                    })),
                )
                .child(
                    text(t("Review meeting"))
                        .font(face(17.0, 500.0))
                        .color(c.text_base),
                )
                .child(spacer())
                .child(
                    tool(&ui::CLOSE, t("Close"), false, k)
                        .key("meeting-close")
                        .on_press(|s: &mut App| s.nv.meeting = None),
                ),
        )
        .child(
            ui::muted(
                format!(
                    "{} · {}",
                    s.store.project_name(d.project).unwrap_or(t("No project")),
                    s.note_title.text
                ),
                k,
            )
            .w_full()
            .truncate(),
        )
        .child(tabs);
    let (mut list, caption) = if d.mode == Mode::Review {
        proposals(d, k)
    } else {
        summary(s, d, k)
    };
    if d.mode != Mode::Agenda && !d.linked.is_empty() {
        list = list.child(heading(t("Already linked"), d.linked.len(), k));
        for id in &d.linked {
            list = list.child(linked(s, *id, k));
        }
    }
    let list_key = match d.mode {
        Mode::Review => "proposals",
        Mode::Decision => "decisions",
        Mode::Agenda => "agenda",
    };
    panel = panel
        .child(
            list.key(list_key)
                .grow(1.)
                .min_h(0.)
                .scroll(rune::ScrollSpec::default()),
        )
        .children(s.store.error.as_ref().map(|e| {
            text(e.clone())
                .key("meeting-error")
                .color(c.danger.fg)
                .wrap()
                .w_full()
        }));
    if let Some(label) = caption {
        panel = panel.child(
            btn(Some(&ui::CHECK), &label, Look::Primary, false, k)
                .w_full()
                .h(36.)
                .key("meeting-apply")
                .on_press(submit),
        );
    } else if let Some(id) = d.project
        && d.mode == Mode::Review
    {
        panel = panel.child(
            btn(Some(&ui::KANBAN), t("Open Board"), Look::Outline, false, k)
                .key("meeting-board")
                .on_press(move |s: &mut App| project_page::open_project(s, id, Tab::Board)),
        );
    }
    Some(panel)
}

//! The Tasks, Timeline and Notes tabs of a project's page.

use chrono::NaiveDate;
use rune::{Color, El, col, el, row, text};
use rune_kit::Kit;
use vestra_core::Task;

use super::calendar::{code, face};
use super::project_page::{
    Filter, Sums, Tab, add_row, due, due_chip, go, note, notes_list, panel, tick, track,
};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of};

const OK: &str = "#4fcf8c";
const AMBER: &str = "#edbe5a";
const RED: &str = "#f2716b";
const BLUE: &str = "#6bbfe8";

fn chip(words: String, ink: Color) -> El {
    el().h(19.0)
        .px(7.0)
        .center()
        .radius(9.5)
        .fill(ink.alpha(0.14))
        .child(text(words).font(face(12.0, 500.0)).color(ink))
}

fn status_ink(status: &str, k: &Kit) -> Color {
    match status {
        "backlog" => ui::rgb("#8b95a5"),
        "todo" => ui::rgb(BLUE),
        "in_progress" => ui::rgb(AMBER),
        "review" => ui::rgb("#a78bfa"),
        "done" => ui::rgb(OK),
        _ => k.c.text_muted,
    }
}

pub(super) fn tasks_tab(s: &App, sum: &Sums, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let filter = s.projects.page.filter;
    let mut picks = row().w_full().gap(6.0).center_y();
    for (id, name, count) in [
        (Filter::Open, t("Open"), sum.open.len()),
        (Filter::Done, t("Done"), sum.done.len()),
        (Filter::Late, t("Overdue"), sum.late.len()),
    ] {
        let on = filter == id;
        picks = picks.child(
            el().key(name)
                .h(24.0)
                .px(9.0)
                .center()
                .radius(7.0)
                .fill(if on { c.layer_02 } else { Color::TRANSPARENT })
                .border(1.0, c.text_base.alpha(if on { 0.3 } else { 0.12 }))
                .role("button")
                .label(name)
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| s.projects.page.filter = id)
                .child(
                    text(format!("{name} · {count}"))
                        .font(face(12.0, 500.0))
                        .color(if on { c.text_base } else { c.text_muted }),
                ),
        );
    }
    picks = picks.child(el().grow(1.0)).child(
        super::parts::btn(
            None,
            t("Open as board"),
            super::parts::Look::Outline,
            false,
            k,
        )
        .on_press(|s: &mut App| go(s, Tab::Board))
        .key("pw-as-board"),
    );
    const WIDTHS: [f32; 6] = [34.0, 84.0, 120.0, 100.0, 100.0, 140.0];
    let cell = |index: usize, child: El| el().w(WIDTHS[index]).px(10.0).child(child);
    let head_text = |words: &str| {
        text(words.to_owned())
            .font(face(12.0, 500.0))
            .color(c.text_muted)
    };
    let head = row()
        .w_full()
        .h(32.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(cell(0, el()))
        .child(cell(1, head_text("ID")))
        .child(el().grow(1.0).px(10.0).child(head_text("Task")))
        .child(cell(2, head_text("Status")))
        .child(cell(3, head_text(t("Priority"))))
        .child(cell(4, head_text(t("Due"))))
        .child(cell(5, head_text("Sprint")));
    let shown = match filter {
        Filter::Open => &sum.open,
        Filter::Done => &sum.done,
        Filter::Late => &sum.late,
    };
    let mut table = ui::card(k).w_full().child(head);
    for task in shown {
        let id = task.id;
        let sprint = task
            .sprint_id
            .and_then(|id| s.store.sprints.iter().find(|sprint| sprint.id == id))
            .map_or_else(|| "–".to_owned(), |sprint| sprint.name.clone());
        let priority = match task.priority.as_str() {
            "urgent" => ui::rgb(RED),
            "high" => ui::rgb(AMBER),
            "medium" => ui::rgb(BLUE),
            _ => c.text_muted,
        };
        table = table.child(
            row()
                .key(format!("pw-row-{id}"))
                .w_full()
                .h(35.0)
                .center_y()
                .hover_fill(c.hover)
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                .child(cell(0, tick(task, k)))
                .child(cell(
                    1,
                    text(code(task)).font(face(12.0, 400.0)).color(c.text_faint),
                ))
                .child(
                    el().grow(1.0).w(0.0).px(10.0).child(
                        text(task.title.clone())
                            .font(face(13.0, 500.0))
                            .color(c.text_base)
                            .truncate()
                            .on_press(move |s: &mut App| s.edit_task(id)),
                    ),
                )
                .child(cell(
                    2,
                    row().child(chip(
                        t(ui::status_label(&task.status)).to_owned(),
                        status_ink(&task.status, k),
                    )),
                ))
                .child(cell(3, row().child(chip(task.priority.clone(), priority))))
                .child(cell(4, due_chip(task, k)))
                .child(cell(
                    5,
                    text(sprint)
                        .font(face(12.0, 400.0))
                        .color(c.text_muted)
                        .truncate(),
                )),
        );
    }
    if shown.is_empty() {
        table = table.child(el().px(14.0).py(12.0).child(note(t("No tasks here."), k)));
    }
    table = table.child(el().w_full().px(14.0).pt(6.0).pb(10.0).child(add_row(
        s,
        "pw-add-table",
        k,
        layer,
    )));
    col().w_full().gap(12.0).child(picks).child(table)
}

pub(super) fn timeline_tab(sum: &Sums, k: &Kit) -> El {
    let c = &k.c;
    let today = ui::today();
    let start_of = |task: &Task| task.start_date.and_then(day_of);
    let mut dated: Vec<(&Task, NaiveDate, NaiveDate)> = sum
        .items
        .iter()
        .filter_map(|task| {
            let end = due(task).or(start_of(task))?;
            Some((*task, start_of(task).unwrap_or(end).min(end), end))
        })
        .collect();
    dated.sort_by_key(|line| line.1);
    if dated.is_empty() {
        return panel(k).child(note(
            t("No dates yet. Give a task a start or due date to see it on the timeline."),
            k,
        ));
    }
    let from = dated
        .iter()
        .map(|line| line.1)
        .min()
        .unwrap_or(today)
        .min(today);
    let to = dated
        .iter()
        .map(|line| line.2)
        .max()
        .unwrap_or(today)
        .max(today);
    let last = from + chrono::Duration::days(((to - from).num_days() + 1).max(14) - 1);
    let day = |day: NaiveDate| {
        text(super::date_picker::short_day(day))
            .font(face(12.0, 400.0))
            .color(c.text_muted)
    };
    let mut card = ui::card(k).w_full().py(4.0).child(
        row()
            .w_full()
            .h(30.0)
            .px(14.0)
            .gap(12.0)
            .center_y()
            .child(el().w(220.0))
            .child(day(from))
            .child(el().grow(1.0))
            .child(day(last)),
    );
    let (now, _) = track(today, today, from, to);
    for (task, start, end) in dated {
        let id = task.id;
        let late = task.status != "done" && due(task).is_some_and(|day| day < today);
        let ink = if late {
            ui::rgb(RED)
        } else {
            status_ink(&task.status, k)
        };
        let (left, width) = track(start, end, from, to);
        card = card.child(
            row()
                .key(format!("pw-tl-{id}"))
                .w_full()
                .h(36.0)
                .px(14.0)
                .gap(12.0)
                .center_y()
                .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
                .child(
                    el().w(220.0).child(
                        text(task.title.clone())
                            .font(face(13.0, 500.0))
                            .color(c.text_base)
                            .truncate()
                            .on_press(move |s: &mut App| s.edit_task(id)),
                    ),
                )
                .child(
                    el().grow(1.0)
                        .w(0.0)
                        .h(36.0)
                        .child(
                            row()
                                .absolute(0.0, 0.0)
                                .w_full()
                                .h(36.0)
                                .child(el().grow(now.max(0.0001)))
                                .child(el().w(1.0).h(36.0).fill(ui::rgb(AMBER).alpha(0.7)))
                                .child(el().grow((1.0 - now).max(0.0001))),
                        )
                        .child(
                            row()
                                .absolute(0.0, 10.0)
                                .w_full()
                                .h(16.0)
                                .child(el().grow(left.max(0.0001)))
                                .child(
                                    el().grow(width)
                                        .h(16.0)
                                        .radius(5.0)
                                        .fill(ink.alpha(0.3))
                                        .border(1.0, ink.alpha(0.55))
                                        .role("button")
                                        .label(format!(
                                            "{}: {} – {}",
                                            task.title,
                                            super::date_picker::short_day(start),
                                            super::date_picker::short_day(end)
                                        ))
                                        .on_press(move |s: &mut App| s.edit_task(id)),
                                )
                                .child(el().grow((1.0 - left - width).max(0.0001))),
                        ),
                ),
        );
    }
    let hidden = sum.items.len()
        - sum
            .items
            .iter()
            .filter(|task| task.due_date.is_some() || task.start_date.is_some())
            .count();
    if hidden > 0 {
        card = card.child(el().px(14.0).py(10.0).child(note(
            &format!("{hidden} {}", t("tasks without dates are not shown.")),
            k,
        )));
    }
    card
}

pub(super) fn notes_tab(s: &App, id: i64, k: &Kit) -> El {
    col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(note(t("Notes in this project."), k))
                .child(el().grow(1.0))
                .child(
                    super::parts::btn(None, t("New note"), super::parts::Look::Outline, false, k)
                        .on_press(move |s: &mut App| {
                            if super::new_note(s, t("Untitled"), "Notes", "", "")
                                && let Some(note) = s.note
                            {
                                s.store.write(|connection| {
                                    vestra_core::set_note_project(connection, note, Some(id))
                                });
                            }
                        })
                        .key("pw-new-note"),
                ),
        )
        .child(panel(k).children(notes_list(s, id, usize::MAX, k)))
}

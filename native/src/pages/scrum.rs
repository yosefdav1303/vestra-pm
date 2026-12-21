//! The Scrum board, drawn after the React client's sprint board.

use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Dialog, Kit, TextInput};
use vestra_core::{Sprint, Task};

use super::parts::{Look, btn};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of};

pub(crate) const BLUE: &str = "#6bbfe8";
const BACKLOG: &str = "#8b95a5";
const AMBER: &str = "#edbe5a";
const RED: &str = "#f2716b";
const REVIEW: &str = "#a78bfa";
pub(crate) const OK: &str = "#4fcf8c";
/// Every board column keeps this width; the board scrolls sideways past the window.
const COLUMN: f32 = 300.0;

#[derive(Default)]
pub struct ScrumView {
    /// 0 board, 1 backlog, 2 files, 3 other sprints.
    pub tab: u8,
    /// `None` shows every project, `Some(None)` tasks without one.
    pub project: Option<Option<i64>>,
    pub owner: Option<String>,
    pub swimlane: bool,
    pub all_done: bool,
    pub form: bool,
    pub name: rune::TextEdit,
    pub goal: rune::TextEdit,
    /// One "Add task" line per column.
    pub adds: [rune::TextEdit; 5],
    pub carry: super::scrum_drag::Carry,
    pub lanes: super::scrum_drag::Lanes,
    /// The Done-card move waiting for explicit confirmation.
    pub reopen: Option<(i64, &'static str)>,
}

pub(super) fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn ink_of(status: &str) -> Color {
    ui::rgb(match status {
        "backlog" => BACKLOG,
        "todo" => BLUE,
        "in_progress" => AMBER,
        "review" => REVIEW,
        _ => OK,
    })
}

fn glyph_of(status: &str) -> &'static Icon {
    match status {
        "backlog" => &ui::STATUS_BACKLOG,
        "todo" => &ui::STATUS_TODO,
        "in_progress" => &ui::STATUS_PROGRESS,
        "review" => &ui::STATUS_REVIEW,
        _ => &ui::STATUS_DONE,
    }
}

fn name_of(status: &str) -> &'static str {
    match status {
        "backlog" => "Backlog",
        "todo" => "To do",
        "in_progress" => "In progress",
        "review" => "Review",
        _ => "Done",
    }
}

fn next_status(status: &str) -> &'static str {
    match status {
        "backlog" => "todo",
        "todo" => "in_progress",
        "in_progress" => "review",
        "review" => "done",
        _ => "todo",
    }
}

fn chip(label: String, ink: Color) -> El {
    row()
        .h(19.0)
        .px(7.0)
        .gap(4.0)
        .center()
        .radius(9.5)
        .fill(ink.alpha(0.14))
        .child(text(label).font(face(10.5, 650.0)).color(ink))
}

fn button(glyph: &'static Icon, label: String, height: f32, k: &Kit) -> El {
    let size = if height > 24.0 { 12.0 } else { 11.5 };
    row()
        .h(height)
        .px(if height > 24.0 { 10.0 } else { 8.0 })
        .gap(6.0)
        .center()
        .radius(7.0)
        .border(1.0, k.c.text_base.alpha(0.16))
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 14.0).color(k.c.text_base))
        .child(text(label).font(face(size, 650.0)).color(k.c.text_base))
}

fn points(tasks: &[&Task]) -> f64 {
    tasks
        .iter()
        .filter_map(|task| super::estimate::points(&task.estimate))
        .fold(0.0, |sum, value| sum + value)
}

pub(super) fn priority_bars(priority: &str, k: &Kit) -> El {
    let tone = match priority {
        "urgent" => ui::rgb(RED),
        "high" => ui::rgb(AMBER),
        "medium" => ui::rgb(BLUE),
        _ => k.c.text_muted,
    };
    let level = match priority {
        "urgent" | "high" => 3,
        "medium" => 2,
        _ => 1,
    };
    let mut bars = row()
        .h(11.0)
        .gap(1.5)
        .items_end()
        .role("img")
        .label(format!("{} {}", t("Priority"), priority));
    for step in 1..=3 {
        bars = bars.child(el().size(2.5, 3.0 + 2.5 * step as f32).radius(1.0).fill(
            if step <= level {
                tone
            } else {
                k.c.text_faint.alpha(0.35)
            },
        ));
    }
    bars
}

fn card(s: &App, task: &Task, mixed: bool, k: &Kit) -> El {
    let c = &k.c;
    let id = task.id;
    let done = task.status == "done";
    let fade = if done { 0.6 } else { 1.0 };
    let held = matches!(s.scrum.carry, super::scrum_drag::Carry::Held { id: carried, .. } if carried == id);
    let code = if task.requirement.is_empty() {
        format!("TSK-{id:03}")
    } else {
        task.requirement.clone()
    };
    let bars = priority_bars(&task.priority, k);
    let today = ui::today();
    let due = task.due_date.and_then(day_of);
    let (when, ink) = match (done, task.completed_at.and_then(day_of), due) {
        (true, Some(day), _) => (
            format!("{} {}", t("done"), super::date_picker::short_day(day)),
            c.text_muted,
        ),
        (_, _, None) => (t("no due date").to_owned(), c.text_muted),
        (false, _, Some(day)) if day < today => (
            format!("{} {}", (today - day).num_days(), t("days overdue")),
            ui::rgb(RED),
        ),
        (false, _, Some(day)) if day == today => (t("today").to_owned(), ui::rgb(AMBER)),
        (_, _, Some(day)) => (super::date_picker::short_day(day), c.text_muted),
    };
    let mut foot = row()
        .w_full()
        .min_h(20.0)
        .gap(8.0)
        .center_y()
        .child(text(code).font(face(10.5, 600.0)).color(c.text_faint))
        .child(bars)
        .child(text(when).font(face(11.5, 400.0)).color(ink))
        .child(el().grow(1.0));
    if !super::estimate::summary(task).is_empty() {
        foot = foot.child(
            text(super::estimate::summary(task))
                .font(face(11.5, 400.0))
                .color(c.text_muted),
        );
    }
    if let Some(initial) = task.owner.trim().chars().next() {
        foot = foot.child(
            el().size(20.0, 20.0)
                .center()
                .radius(10.0)
                .fill(c.text_base.alpha(0.1))
                .role("img")
                .label(task.owner.clone())
                .child(
                    text(initial.to_uppercase().to_string())
                        .font(face(9.5, 700.0))
                        .color(c.text_base),
                ),
        );
    }
    let mut body = col()
        .key(format!("card-{id}"))
        .w_full()
        .px(11.0)
        .py(10.0)
        .gap(8.0)
        .radius(12.0)
        .fill(c.layer_02)
        .border(1.0, c.border_muted)
        .opacity(if held { 0.35 } else { fade })
        .role("button")
        .label(task.title.clone())
        .focusable(true)
        .press_on_return()
        .hover_fill(c.hover)
        .on_press(move |s: &mut App| s.edit_task(id))
        .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
            super::scrum_drag::drag_card(s, id, drag, tx)
        });
    if mixed
        && let Some(project) = s
            .store
            .projects
            .iter()
            .find(|project| Some(project.id) == task.project_id)
    {
        body = body.child(
            row().child(
                row()
                    .h(20.0)
                    .px(7.0)
                    .gap(6.0)
                    .center_y()
                    .radius(6.0)
                    .border(1.0, c.border_muted)
                    .child(
                        el().size(6.0, 6.0)
                            .radius(2.0)
                            .fill(ui::rgb(&project.color)),
                    )
                    .child(
                        text(project.name.clone())
                            .font(face(11.0, 500.0))
                            .color(c.text_muted),
                    ),
            ),
        );
    }
    let next = next_status(&task.status);
    body = body.child(
        row()
            .w_full()
            .gap(6.0)
            .child(
                text(task.title.clone())
                    .font(face(13.0, 600.0).lh(18.0))
                    .color(c.text_base)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(
                el().size(20.0, 20.0)
                    .center()
                    .radius(5.0)
                    .hover_fill(c.hover)
                    .role("button")
                    .label(format!("{} {}", t("Move to"), name_of(next)))
                    .focusable(true)
                    .press_on_return()
                    .child(icon(&ui::GRIP, 14.0).color(c.text_faint))
                    .on_press(move |s: &mut App| {
                        if done {
                            s.scrum.reopen = Some((id, next));
                            return;
                        }
                        s.store.write(|connection| {
                            vestra_core::set_task_status(connection, id, next.into())
                        });
                    }),
            ),
    );
    body.child(foot)
}

fn add_to(s: &mut App, index: usize) {
    let title = s.scrum.adds[index].text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let status = ui::STATUSES[index];
    // A project's own board adds to that project, outside any sprint.
    let inside = (s.page == crate::Page::Projects)
        .then_some(s.projects.open)
        .flatten();
    let project = inside.or(s.scrum.project.flatten());
    let sprint = if inside.is_some() {
        None
    } else {
        current(s).map(|sprint| sprint.id)
    };
    let made = s.store.write(|connection| {
        let task = vestra_core::create_task(
            connection,
            title,
            String::new(),
            "medium".into(),
            project,
            sprint,
        )?;
        if status == "backlog" {
            return Ok(task);
        }
        // A new task starts in Backlog; Review is reached through In progress.
        if status == "review" {
            vestra_core::set_task_status(connection, task.id, "in_progress".into())?;
        }
        vestra_core::set_task_status(connection, task.id, status.into())
    });
    if made.is_some() {
        s.scrum.adds[index] = rune::TextEdit::new("");
    }
}

fn column(s: &App, index: usize, items: &[&Task], k: &Kit) -> El {
    let c = &k.c;
    let status = ui::STATUSES[index];
    let list: Vec<&&Task> = items.iter().filter(|task| task.status == status).collect();
    let mut head = row()
        .w_full()
        .px(2.0)
        .pt(2.0)
        .pb(4.0)
        .gap(8.0)
        .center_y()
        .child(icon(glyph_of(status), 15.0).color(ink_of(status)))
        .child(
            text(name_of(status))
                .font(face(13.0, 700.0))
                .color(c.text_base),
        )
        .child(
            text(list.len().to_string())
                .font(face(13.0, 400.0))
                .color(c.text_faint),
        );
    head = head.child(el().grow(1.0));
    if status == "in_progress" {
        let ink = if list.len() > 3 {
            ui::rgb(RED)
        } else {
            c.text_muted
        };
        head = head.child(chip(format!("{} {} / 3", t("Limit"), list.len()), ink));
    }
    head = head.child(
        el().size(22.0, 22.0)
            .center()
            .radius(6.0)
            .hover_fill(c.hover)
            .role("button")
            .label(format!("{} {}", t("Add a task to"), name_of(status)))
            .focusable(true)
            .press_on_return()
            .child(icon(&ui::PLUS, 14.0).color(c.text_muted))
            .on_press_tx(move |_: &mut App, tx: &mut Tx| {
                tx.scroll_into_view(format!("add-{status}"));
                tx.focus(format!("add-{status}"), false)
            }),
    );
    let (lane_fill, lane_edge) = match super::scrum_drag::verdict(s, index) {
        super::scrum_drag::Verdict::Elsewhere => (c.layer_01, c.border_muted),
        super::scrum_drag::Verdict::Accepts => (c.hover, c.border_strong),
        super::scrum_drag::Verdict::Denies => (c.layer_01, ui::rgb(RED)),
    };
    // Columns hug their cards and stop at the board's height, where the cards scroll.
    let height = s.scrum.lanes.board[3];
    let room = if height > 0.0 { height } else { f32::MAX };
    let body = col()
        .key(format!("column-{status}"))
        .w(COLUMN)
        .shrink_by(0.0)
        .max_h(room)
        .self_start()
        .px(10.0)
        .py(10.0)
        .gap(8.0)
        .radius(15.0)
        .fill(lane_fill)
        .border(1.0, lane_edge)
        .on_layout(move |s: &mut App, rect| s.scrum.lanes.columns[index] = rect)
        .child(head);
    let shown = if status == "done" && !s.scrum.all_done {
        list.len().min(3)
    } else {
        list.len()
    };
    let mixed = s.scrum.project.is_none();
    let mut cards = col().w_full().gap(8.0);
    for task in &list[..shown] {
        cards = cards.child(card(s, task, mixed, k));
    }
    if status == "done" && list.len() > 3 {
        let more = if s.scrum.all_done {
            t("Compact").to_owned()
        } else {
            format!("+ {} {}", list.len() - 3, t("more done tasks"))
        };
        cards = cards.child(
            row()
                .w_full()
                .py(4.0)
                .center()
                .role("button")
                .label(more.clone())
                .focusable(true)
                .press_on_return()
                .child(text(more).font(face(11.5, 400.0)).color(c.text_faint))
                .on_press(|s: &mut App| s.scrum.all_done = !s.scrum.all_done),
        );
    }
    cards = cards.child(
        row()
            .w_full()
            .h(32.0)
            .px(4.0)
            .gap(6.0)
            .center_y()
            .child(icon(&ui::PLUS, 13.0).color(c.text_faint))
            .child(
                el().grow(1.0).min_w(0.0).child(
                    TextInput::new(&s.scrum.adds[index])
                        .placeholder(t("Add task"))
                        .plain()
                        .width(None)
                        .on_edit(move |s: &mut App| &mut s.scrum.adds[index])
                        .on_submit(move |s: &mut App, _: &mut Tx| add_to(s, index))
                        .build(k)
                        .key(format!("add-{status}")),
                ),
            ),
    );
    body.child(
        cards
            .shrink_by(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default()),
    )
}

/// The five status columns, with the card being dragged drawn on top.
pub(super) fn board(s: &App, items: &[&Task], k: &Kit) -> El {
    let mut lanes = row()
        .key("board-lanes")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .scroll_x()
        .scroll_drag_auto_scroll(rune::DragAutoScroll::default().on_pointer_drag(true));
    for index in 0..ui::STATUSES.len() {
        lanes = lanes.child(column(s, index, items, k));
    }
    let [left, _, width, _] = s.scrum.lanes.board;
    let overflows = width > 0.0
        && s.scrum.lanes.columns.iter().any(|lane| {
            lane[2] > 0.0 && (lane[0] < left - 1.0 || lane[0] + lane[2] > left + width + 1.0)
        });
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .on_layout(|s: &mut App, rect| s.scrum.lanes.board = rect)
                .child(lanes),
        )
        .children(overflows.then(|| {
            row()
                .w_full()
                .gap(8.0)
                .justify_center()
                .child(
                    btn(
                        Some(&ui::CHEVRON_LEFT),
                        t("Scroll left"),
                        Look::Outline,
                        true,
                        k,
                    )
                    .key("board-left")
                    .on_press_tx(|s: &mut App, tx: &mut Tx| step(s, tx, false)),
                )
                .child(
                    btn(
                        Some(&ui::CHEVRON_RIGHT),
                        t("Scroll right"),
                        Look::Outline,
                        true,
                        k,
                    )
                    .key("board-right")
                    .on_press_tx(|s: &mut App, tx: &mut Tx| step(s, tx, true)),
                )
        }))
        .children(super::scrum_drag::ghost(s, k))
}

/// Scrolls the board until the nearest column cut off on that side shows whole, or as far
/// toward it as the board is wide.
fn step(s: &App, tx: &mut Tx, right: bool) {
    let [left, _, width, _] = s.scrum.lanes.board;
    let lanes = s.scrum.lanes.columns.iter().filter(|lane| lane[2] > 0.0);
    let by = if right {
        lanes
            .map(|lane| lane[0] + lane[2] - (left + width))
            .find(|past| *past > 1.0)
    } else {
        lanes
            .map(|lane| lane[0] - left)
            .rfind(|past| *past < -1.0)
    };
    if let Some(by) = by {
        let at = left - s.scrum.lanes.columns[0][0];
        tx.scroll_to_x("board-lanes", at + by.clamp(-width, width));
    }
}

/// The confirmation shown before a completed task leaves Done through a board drag.
pub fn reopen_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some((id, next)) = s.scrum.reopen else {
        return;
    };
    let target = ui::status_label(next);
    let move_label = format!("{} {target}", t("Move to"));
    let mut dialog = Dialog::new("board-reopen", t("Move out of Done?"))
        .description(t(
            "Warning: this task is already marked done. Moving it will reopen the task and clear its completion date.",
        ))
        .width(430.0)
        .fit()
        .open(true)
        .click_outside(false)
        .close_button(false)
        .on_close(|s: &mut App| s.scrum.reopen = None);
    if let Some(task) = s.store.task(id) {
        dialog = dialog.child(
            col().w_full().padding(16.0).child(
                text(task.title.clone())
                    .font(face(12.5, 650.0))
                    .color(k.c.text_base)
                    .wrap(),
            ),
        );
    }
    dialog
        .footer(
            row()
                .gap(8.0)
                .child(
                    btn(None, t("Keep done"), Look::Outline, false, k)
                        .key("reopen-cancel")
                        .on_press(|s: &mut App| s.scrum.reopen = None),
                )
                .child(
                    btn(None, &move_label, Look::Primary, false, k)
                        .key("reopen-confirm")
                        .on_press(move |s: &mut App| {
                            s.scrum.reopen = None;
                            s.store.write(|connection| {
                                vestra_core::set_task_status(connection, id, next.into())
                            });
                        }),
                ),
        )
        .build(k, layer);
}

/// The sprint on the board: the picked one, else the active one, else the first.
fn current(s: &App) -> Option<&Sprint> {
    let all = &s.store.sprints;
    let wanted = s.scrum.project.map(Option::unwrap_or_default);
    let own: Vec<&Sprint> = all
        .iter()
        .filter(|sprint| Some(sprint.project_id.unwrap_or_default()) == wanted)
        .collect();
    let candidates: Vec<&Sprint> = if own.is_empty() {
        all.iter().collect()
    } else {
        own
    };
    s.sprint
        .and_then(|id| all.iter().find(|sprint| sprint.id == id))
        .or_else(|| {
            candidates
                .iter()
                .find(|sprint| sprint.status == "active")
                .copied()
        })
        .or_else(|| candidates.first().copied())
}

fn create_sprint(s: &mut App, _: &mut Tx) {
    let name = s.scrum.name.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    let goal = s.scrum.goal.text.trim().to_owned();
    let project = s.scrum.project.flatten();
    if let Some(sprint) = s
        .store
        .write(|connection| vestra_core::create_sprint(connection, name, goal, project))
    {
        s.sprint = Some(sprint.id);
        s.scrum.form = false;
        s.scrum.name = rune::TextEdit::new("");
        s.scrum.goal = rune::TextEdit::new("");
    }
}

/// What the top bar's last two crumbs read: the project shown, then the sprint.
pub fn scrum_crumbs(s: &App) -> (String, String) {
    let sprint = current(s);
    let named = |id: Option<i64>| {
        s.store
            .projects
            .iter()
            .find(|project| Some(project.id) == id)
            .map(|project| project.name.clone())
    };
    let project = match s.scrum.project {
        Some(None) => t("No project").to_owned(),
        Some(id) => named(id).unwrap_or_else(|| t("All projects").to_owned()),
        None => sprint
            .and_then(|sprint| named(sprint.project_id))
            .unwrap_or_else(|| t("All projects").to_owned()),
    };
    (
        project,
        sprint.map_or_else(|| t("All tasks").to_owned(), |sprint| sprint.name.clone()),
    )
}

fn ribbon(s: &App, all: &[&Task], k: &Kit) -> El {
    let c = &k.c;
    let pill = |on: bool| {
        let mut item = row()
            .h(32.0)
            .px(10.0)
            .gap(7.0)
            .center_y()
            .radius(8.0)
            .border(1.0, c.border_muted)
            .role("button")
            .focusable(true)
            .press_on_return();
        if on {
            item = item.fill(c.hover).border(1.0, c.text_base.alpha(0.16));
        }
        item
    };
    let name = |label: String, on: bool| {
        text(label)
            .font(face(12.5, 400.0))
            .color(if on { c.text_base } else { c.text_faint })
    };
    let open = |project: Option<Option<i64>>| {
        all.iter()
            .filter(|task| task.status != "done")
            .filter(|task| project.is_none_or(|id| task.project_id == id))
            .count()
    };
    let count = |n: usize| {
        text(format!("{n} {}", t("open")))
            .font(face(11.0, 400.0))
            .color(c.text_faint)
    };
    let on = s.scrum.project.is_none();
    let mut line = row().w_full().gap(8.0).center_y().child(
        pill(on)
            .key("all")
            .label(t("All projects"))
            .child(icon(&ui::LAYERS, 14.0).color(if on { c.text_base } else { c.text_faint }))
            .child(name(t("All projects").into(), on))
            .child(count(open(None)))
            .on_press(|s: &mut App| s.scrum.project = None),
    );
    for project in s
        .store
        .projects
        .iter()
        .filter(|project| project.status != "archived")
    {
        let id = project.id;
        let on = s.scrum.project == Some(Some(id));
        line = line.child(
            pill(on)
                .key(format!("project-{id}"))
                .label(project.name.clone())
                .child(
                    el().size(9.0, 9.0)
                        .radius(3.0)
                        .fill(ui::rgb(&project.color)),
                )
                .child(name(project.name.clone(), on))
                .child(count(open(Some(Some(id)))))
                .on_press(move |s: &mut App| s.scrum.project = Some(Some(id))),
        );
    }
    let on = s.scrum.project == Some(None);
    line.child(
        pill(on)
            .key("none")
            .label(t("No project"))
            .child(el().size(9.0, 9.0).radius(3.0).border(1.5, c.text_faint))
            .child(name(t("No project").into(), on))
            .on_press(|s: &mut App| s.scrum.project = Some(None)),
    )
    .child(
        pill(false)
            .key("new")
            .label(t("New project"))
            .child(icon(&ui::PLUS, 14.0).color(c.text_faint))
            .child(name(t("New project").into(), false))
            .on_press(|s: &mut App| s.page = crate::Page::Projects),
    )
}

pub fn scrum(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let view = &s.scrum;
    let sprint = current(s);
    let all: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status != "cancelled")
        .collect();
    let in_sprint: Vec<&Task> = all
        .iter()
        .filter(|task| sprint.is_none_or(|sprint| task.sprint_id == Some(sprint.id)))
        .copied()
        .collect();
    let seen = |task: &&&Task| {
        view.owner.as_ref().is_none_or(|owner| &task.owner == owner)
            && view.project.is_none_or(|id| task.project_id == id)
    };
    let visible: Vec<&Task> = in_sprint.iter().filter(seen).copied().collect();
    let done: Vec<&Task> = in_sprint
        .iter()
        .filter(|task| task.status == "done")
        .copied()
        .collect();
    let percent = if in_sprint.is_empty() {
        0
    } else {
        (done.len() as f32 / in_sprint.len() as f32 * 100.0).round() as i32
    };
    let mut backlog: Vec<&Task> = all
        .iter()
        .filter(|task| task.sprint_id.is_none() && task.status != "done")
        .filter(seen)
        .copied()
        .collect();
    backlog.sort_by_key(|task| {
        (
            match task.priority.as_str() {
                "urgent" => 0,
                "high" => 1,
                "medium" => 2,
                _ => 3,
            },
            task.id,
        )
    });
    let (shown, _) = scrum_crumbs(s);
    let sprint_menu = super::menu::menu(
        s,
        k,
        layer,
        row()
            .key("sprint-pick")
            .gap(7.0)
            .center_y()
            .role("button")
            .label(t("Choose sprint"))
            .focusable(true)
            .press_on_return()
            .child(
                text(sprint.map_or_else(|| t("No sprint yet").to_owned(), |x| x.name.clone()))
                    .font(TextStyle {
                        tracking: -0.39,
                        ..face(13.0, 600.0)
                    })
                    .color(c.text_base),
            )
            .child(icon(&ui::CHEVRON_DOWN, 15.0).color(c.text_muted)),
        super::menu::Menu {
            key: "sprint-menu",
            label: t("Choose sprint"),
            choices: s
                .store
                .sprints
                .iter()
                .map(|entry| {
                    (
                        entry.name.clone(),
                        sprint.is_some_and(|shown| shown.id == entry.id),
                    )
                })
                .collect(),
            pick: |s, at| s.sprint = s.store.sprints.get(at).map(|sprint| sprint.id),
        },
    );
    let mut pick = row()
        .min_h(26.0)
        .gap(8.0)
        .center_y()
        .child(sprint_menu)
        .child(
            row()
                .h(19.0)
                .px(7.0)
                .gap(4.0)
                .center()
                .radius(9.5)
                .fill(ui::rgb(BLUE).alpha(0.14))
                .child(icon(&ui::PROJECTS, 11.0).color(ui::rgb(BLUE)))
                .child(text(shown).font(face(10.5, 650.0)).color(ui::rgb(BLUE))),
        );
    if let Some(sprint) = sprint {
        let active = sprint.status == "active";
        pick = pick.child(chip(
            if active {
                t("active").to_owned()
            } else {
                sprint.status.clone()
            },
            if active { ui::rgb(OK) } else { c.text_muted },
        ));
        if let (Some(from), Some(to)) = (
            sprint.starts_at.and_then(day_of),
            sprint.ends_at.and_then(day_of),
        ) {
            let left = (to - ui::today()).num_days();
            let tail = if left >= 0 {
                format!(" · {left} {}", t("days left"))
            } else {
                format!(" · {} {}", -left, t("days over"))
            };
            pick = pick.child(
                text(format!(
                    "{} – {}{tail}",
                    super::date_picker::short_day(from),
                    super::date_picker::short_day(to)
                ))
                .font(face(12.5, 400.0))
                .color(c.text_muted),
            );
        }
    }
    let goal = sprint
        .map(|sprint| sprint.goal.as_str())
        .filter(|goal| !goal.is_empty())
        .unwrap_or(t("not set."));
    let noun = if in_sprint.len() == 1 {
        t("task")
    } else {
        t("tasks")
    };
    let progress = col()
        .w(190.0)
        .gap(5.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(format!(
                        "{} / {} {noun} · {} / {} {}",
                        done.len(),
                        in_sprint.len(),
                        points(&done),
                        points(&in_sprint),
                        t("points")
                    ))
                    .font(face(12.0, 400.0))
                    .color(c.text_muted),
                )
                .child(el().grow(1.0))
                .child(
                    text(format!("{percent}%"))
                        .font(face(12.0, 700.0))
                        .color(c.text_base),
                ),
        )
        .child(
            el().w_full().h(5.0).radius(2.5).fill(c.layer_02).child(
                el().size(190.0 * percent as f32 / 100.0, 5.0)
                    .radius(2.5)
                    .fill(ui::rgb(OK)),
            ),
        );
    let head = row()
        .w_full()
        .gap(8.0)
        .child(
            col().gap(3.0).child(pick).child(
                text(format!("Goal: {goal}"))
                    .font(face(12.5, 400.0))
                    .color(c.text_muted),
            ),
        )
        .child(el().grow(1.0))
        .child(progress)
        .child(
            button(&ui::PLUS, t("New sprint").into(), 28.0, k)
                .key("new-sprint")
                .on_press(|s: &mut App| s.scrum.form = true),
        );
    let tab = |index: u8, glyph: &'static Icon, label: &'static str, count: Option<usize>| {
        let on = view.tab == index;
        let ink = if on { c.text_base } else { c.text_muted };
        let mut item = row()
            .key(label)
            .h(32.0)
            .px(10.0)
            .gap(6.0)
            .center_y()
            .role("tab")
            .label(label)
            .focusable(true)
            .press_on_return()
            .border_sides(
                [0.0, 0.0, 2.0, 0.0],
                if on { c.text_base } else { Color::TRANSPARENT },
            )
            .child(icon(glyph, 14.0).color(ink))
            .child(text(label).font(face(12.5, 600.0)).color(ink));
        if let Some(count) = count {
            item = item.child(
                text(count.to_string())
                    .font(face(12.5, 600.0))
                    .color(c.text_faint),
            );
        }
        item.on_press(move |s: &mut App| s.scrum.tab = index)
    };
    let owner = view.owner.clone().unwrap_or_else(|| t("All owners").into());
    let tabs = row()
        .w_full()
        .gap(2.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(tab(0, &ui::SCRUM, "Board", None))
        .child(tab(1, &ui::LIST, "Backlog", Some(backlog.len())))
        .child(tab(2, &ui::PAPERCLIP, t("Files"), None))
        .child(tab(3, &ui::HISTORY, t("Other sprints"), None))
        .child(el().grow(1.0))
        .child(
            row()
                .gap(8.0)
                .pb(5.0)
                .center_y()
                .child(
                    button(&ui::USER, owner, 24.0, k)
                        .key("owner")
                        .child(icon(&ui::CHEVRON_DOWN, 13.0).color(c.text_muted))
                        .on_press(|s: &mut App| {
                            // Each press shows the next owner, then everyone again.
                            let mut owners: Vec<String> = s
                                .store
                                .tasks
                                .iter()
                                .map(|task| task.owner.clone())
                                .filter(|owner| !owner.is_empty())
                                .collect();
                            owners.sort();
                            owners.dedup();
                            let at = s
                                .scrum
                                .owner
                                .as_ref()
                                .and_then(|owner| owners.iter().position(|name| name == owner));
                            s.scrum.owner = match at {
                                None => owners.first().cloned(),
                                Some(at) => owners.get(at + 1).cloned(),
                            };
                        }),
                )
                .child(
                    button(
                        &ui::ROWS,
                        format!(
                            "Swimlane: {}",
                            if view.swimlane { "project" } else { t("off") }
                        ),
                        24.0,
                        k,
                    )
                    .key("swimlane")
                    .on_press(|s: &mut App| s.scrum.swimlane = !s.scrum.swimlane),
                ),
        );
    let mut page = col()
        .key("page")
        .w_full()
        .h_full()
        .px(28.0)
        .py(22.0)
        .gap(14.0)
        .child(row().child(super::work_tabs(s, k)))
        .child(head);
    if view.form {
        let input = |edit: &rune::TextEdit,
                     hint: &'static str,
                     access: fn(&mut App) -> &mut rune::TextEdit| {
            TextInput::new(edit)
                .placeholder(hint)
                .plain()
                .width(None)
                .on_edit(access)
                .on_submit(create_sprint)
                .build(k)
        };
        page = page.child(
            row()
                .w_full()
                .min_h(42.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(13.0)
                .fill(c.layer_01)
                .border(1.0, c.border_muted)
                .child(
                    el().w(180.0)
                        .child(input(&view.name, t("Sprint name"), |s| &mut s.scrum.name)),
                )
                .child(el().grow(1.0).min_w(0.0).child(input(
                    &view.goal,
                    t("Goal: what should get done?"),
                    |s| &mut s.scrum.goal,
                )))
                .child(
                    row()
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(7.0)
                        .role("button")
                        .label(t("Cancel"))
                        .focusable(true)
                        .press_on_return()
                        .child(
                            text(t("Cancel"))
                                .font(face(11.5, 650.0))
                                .color(c.text_muted),
                        )
                        .on_press(|s: &mut App| s.scrum.form = false),
                )
                .child(
                    row()
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(7.0)
                        .fill(ui::rgb("#e5e5e5"))
                        .role("button")
                        .label(t("Create sprint"))
                        .focusable(true)
                        .press_on_return()
                        .child(
                            text(t("Create sprint"))
                                .font(face(11.5, 650.0))
                                .color(ui::rgb("#171717")),
                        )
                        .on_press_tx(create_sprint),
                ),
        );
    }
    page = page.child(ribbon(s, &all, k)).child(tabs);
    let list_card = || {
        col()
            .w_full()
            .radius(14.0)
            .fill(c.layer_01)
            .border(1.0, c.border_muted)
    };
    let empty = |words: &'static str| {
        el().px(14.0)
            .py(14.0)
            .child(text(words).font(face(12.5, 400.0)).color(c.text_muted))
    };
    page.child(match view.tab {
        1 => {
            let mut list = list_card();
            if backlog.is_empty() {
                list = list.child(empty(t("Backlog is empty.")));
            }
            for task in &backlog {
                let id = task.id;
                let tone = match task.priority.as_str() {
                    "urgent" => ui::rgb(RED),
                    "high" => ui::rgb(AMBER),
                    "medium" => ui::rgb(BLUE),
                    _ => c.text_muted,
                };
                let mut line = row()
                    .key(format!("backlog-{id}"))
                    .w_full()
                    .min_h(38.0)
                    .px(12.0)
                    .gap(10.0)
                    .center_y()
                    .hover_fill(c.hover)
                    .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                    .child(
                        text(format!("TSK-{id:03}"))
                            .font(face(10.5, 600.0))
                            .color(c.text_faint),
                    )
                    .child(
                        text(task.title.clone())
                            .font(face(12.5, 400.0))
                            .color(c.text_base)
                            .truncate()
                            .grow(1.0)
                            .on_press(move |s: &mut App| s.edit_task(id)),
                    )
                    .child(chip(task.priority.clone(), tone));
                if let Some(sprint) = sprint {
                    let to = sprint.id;
                    line = line.child(
                        row()
                            .h(24.0)
                            .px(8.0)
                            .center()
                            .radius(7.0)
                            .border(1.0, c.text_base.alpha(0.16))
                            .role("button")
                            .focusable(true)
                            .press_on_return()
                            .child(
                                text(format!("{} {}", t("To"), sprint.name))
                                    .font(face(11.5, 650.0))
                                    .color(c.text_base),
                            )
                            .on_press(move |s: &mut App| {
                                s.store.write(|connection| {
                                    vestra_core::set_task_sprint(connection, id, Some(to))
                                });
                            }),
                    );
                }
                list = list.child(line);
            }
            list.scroll(rune::ScrollSpec::default())
        }
        2 => el().child(
            text(t("Create a sprint to attach files to it."))
                .font(face(12.5, 400.0))
                .color(c.text_muted),
        ),
        3 => {
            let mut list = list_card();
            let past: Vec<&Sprint> = s
                .store
                .sprints
                .iter()
                .filter(|item| Some(item.id) != sprint.map(|sprint| sprint.id))
                .collect();
            if past.is_empty() {
                list = list.child(empty(t("No other sprints yet.")));
            }
            for item in past {
                let id = item.id;
                let items: Vec<&&Task> = all
                    .iter()
                    .filter(|task| task.sprint_id == Some(id))
                    .collect();
                let finished = items.iter().filter(|task| task.status == "done").count();
                list = list.child(
                    row()
                        .key(format!("sprint-{id}"))
                        .w_full()
                        .min_h(38.0)
                        .px(12.0)
                        .gap(10.0)
                        .center_y()
                        .hover_fill(c.hover)
                        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                        .role("button")
                        .focusable(true)
                        .press_on_return()
                        .child(
                            text(item.name.clone())
                                .font(face(12.5, 700.0))
                                .color(c.text_base),
                        )
                        .child(
                            text(item.goal.clone())
                                .font(face(12.5, 400.0))
                                .color(c.text_muted)
                                .truncate()
                                .grow(1.0),
                        )
                        .child(
                            text(format!("{finished} / {} {}", items.len(), t("tasks")))
                                .font(face(12.5, 400.0))
                                .color(c.text_muted),
                        )
                        .child(chip(item.status.clone(), c.text_muted))
                        .on_press(move |s: &mut App| {
                            s.sprint = Some(id);
                            s.scrum.tab = 0;
                        }),
                );
            }
            list
        }
        _ => board(s, &visible, k),
    })
}

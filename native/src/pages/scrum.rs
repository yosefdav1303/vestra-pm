//! The Scrum board, drawn after the React client's sprint board.

use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Dialog, Kit, ScrollBar, ScrollBarStyle, TextInput};
use vestra_core::{Sprint, Task};

use super::parts::{Look, btn};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, Finish, day_of};

/// A column never gets narrower than this; past it the board scrolls sideways.
const COLUMN: f32 = 212.0;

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

fn button(glyph: &'static Icon, label: String, small: bool, k: &Kit) -> El {
    btn(Some(glyph), &label, Look::Outline, small, k)
}

fn points(tasks: &[&Task]) -> f64 {
    tasks
        .iter()
        .filter_map(|task| super::estimate::points(&task.estimate))
        .fold(0.0, |sum, value| sum + value)
}

fn card(s: &App, task: &Task, mixed: bool, k: &Kit) -> El {
    let c = &k.c;
    let id = task.id;
    let done = task.status == "done";
    let held = matches!(s.scrum.carry, super::scrum_drag::Carry::Held { id: carried, .. } if carried == id);
    let today = ui::today();
    let due = task.due_date.and_then(day_of);
    let (when, ink) = match (done, task.completed_at.and_then(day_of), due) {
        (true, Some(day), _) => (super::date_picker::short_day(day), c.text_muted),
        (_, _, None) => (t("no due date").to_owned(), c.text_muted),
        (false, _, Some(day)) if day < today => (
            match (today - day).num_days() {
                1 => t("1 day late").to_owned(),
                days => format!("{days} {}", t("days late")),
            },
            c.danger.fg,
        ),
        (false, _, Some(day)) if day == today => (t("today").to_owned(), c.text_base),
        (_, _, Some(day)) => (super::date_picker::short_day(day), c.text_muted),
    };
    let mark = if done {
        icon(&ui::CHECK, 14.0).color(c.success.fg)
    } else {
        icon(&ui::CALENDAR, 13.0).color(ink)
    };
    let mut foot = row()
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(10.0)
        .fill(ui::sunk(k))
        .child(mark)
        .child(
            text(when)
                .font(face(12.0, 400.0))
                .color(ink)
                .truncate()
                .grow(1.0)
                .w(0.0),
        );
    let steps = steps(s, id);
    if !steps.is_empty() {
        let ready = steps.iter().filter(|step| step.status == "done").count();
        foot = foot.child(
            text(format!("{ready} {} {}", t("of"), steps.len()))
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        );
    }
    if let Some(points) = super::estimate::points(&task.estimate) {
        foot = foot.child(
            text(format!("{points} pt"))
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        );
    } else if let Some(minutes) = super::estimate::duration(task) {
        foot = foot.child(
            text(super::estimate::format_minutes(minutes))
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        );
    }
    if !task.owner.trim().is_empty() {
        foot = foot.child(ui::avatar(&task.owner, 20.0, k).label(task.owner.clone()));
    }
    let body = ui::bezel(k)
        .key(format!("card-{id}"))
        .w_full()
        .hover_group()
        .hover_border(c.border_strong)
        .opacity(if held { 0.35 } else { 1.0 })
        .role("button")
        .label(task.title.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| s.edit_task(id))
        .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
            super::scrum_drag::drag_card(s, id, drag, tx)
        });
    let project = s
        .store
        .projects
        .iter()
        .find(|project| Some(project.id) == task.project_id);
    let next = next_status(&task.status);
    let picture = super::notes_images::cover(s, id).map(|(image, name)| {
        el().w_full()
            .h(96.0)
            .clip_corners([10.0, 10.0, 4.0, 4.0])
            .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
            .role("img")
            .label(name)
    });
    let code = if task.requirement.trim().is_empty() {
        format!("TSK-{id:03}")
    } else {
        task.requirement.clone()
    };
    let quiet = |words: String| text(words).font(face(12.0, 400.0)).color(c.text_faint);
    let files = s
        .store
        .attachments
        .iter()
        .filter(|(owner, _)| *owner == id)
        .count();
    // What the task is at a glance: its priority by name, its code, its project, its files.
    let about = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(ui::pill(
            ui::priority_label(&task.priority),
            if done {
                None
            } else {
                ui::priority_tone(&task.priority)
            },
            k,
        ))
        .child(quiet(code).truncate())
        .child(el().grow(1.0))
        .children((files > 0).then(|| {
            row()
                .gap(4.0)
                .center_y()
                .role("img")
                .label(format!("{files} {}", t("attachments")))
                .child(icon(&ui::PAPERCLIP, 13.0).color(c.text_faint))
                .child(quiet(files.to_string()))
        }));
    let list = (task.status == "in_progress")
        .then(|| steps_list(&steps, k))
        .flatten();
    body.children(picture)
        .child(
            row()
                .w_full()
                .padding(8.0)
                .gap(8.0)
                .items_start()
                .child(ui::task_tile(project, 20.0))
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .child(
                            text(task.title.clone())
                                .font(face(14.0, 500.0).lh(20.0))
                                .color(if done { c.text_muted } else { c.text_base })
                                .wrap()
                                .w_full(),
                        )
                        .children(project.filter(|_| mixed).map(|project| {
                            text(project.name.clone())
                                .font(face(12.0, 400.0).lh(17.0))
                                .color(c.text_faint)
                                .truncate()
                                .w_full()
                        })),
                )
                .child(
                    el().size(24.0, 24.0)
                        .center()
                        .radius(6.0)
                        .hover_fill(c.hover)
                        .role("button")
                        .label(format!("{} {}", t("Move to"), name_of(next)))
                        .focusable(true)
                        .press_on_return()
                        .group_opacity(0.5, 1.0)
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
        )
        .child(el().w_full().px(8.0).pb(8.0).child(about))
        .children(list)
        .child(foot)
}

fn steps(s: &App, id: i64) -> Vec<&Task> {
    s.store
        .tasks
        .iter()
        .filter(|task| task.parent_id == Some(id))
        .collect()
}

/// The first subtasks of a card in progress, each with where it stands.
fn steps_list(steps: &[&Task], k: &Kit) -> Option<El> {
    if steps.is_empty() {
        return None;
    }
    let c = &k.c;
    let mut list = col()
        .w_full()
        .px(8.0)
        .radius(10.0)
        .border(1.0, c.border_muted);
    for (place, step) in steps.iter().take(3).enumerate() {
        let done = step.status == "done";
        list = list.child(
            row()
                .w_full()
                .h(28.0)
                .gap(8.0)
                .center_y()
                .border_sides(
                    [if place == 0 { 0.0 } else { 1.0 }, 0.0, 0.0, 0.0],
                    c.border_muted,
                )
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(ui::status_tone(&step.status)),
                )
                .child(
                    text(step.title.clone())
                        .font(face(12.0, 500.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    text(t(if done { "done" } else { "open" }))
                        .font(face(12.0, 400.0))
                        .color(c.text_faint),
                ),
        );
    }
    Some(el().w_full().px(8.0).pb(8.0).child(list))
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
        .h(24.0)
        .px(4.0)
        .gap(6.0)
        .center_y()
        .child(icon(ui::status_icon(status), 15.0).color(ui::status_tone(status)))
        .child(
            text(name_of(status))
                .font(face(14.0, 500.0))
                .color(c.text_base),
        );
    // In progress shows its limit of three beside the count.
    let limited = status == "in_progress";
    let count = if limited {
        format!("{}/3", list.len())
    } else {
        list.len().to_string()
    };
    let over = limited && list.len() > 3;
    head = head
        .child(
            ui::pill(count, over.then_some(c.danger.fg), k)
                .h(20.0)
                .label(if limited {
                    format!("{} {} / 3", t("Limit"), list.len())
                } else {
                    list.len().to_string()
                }),
        )
        .child(el().grow(1.0));
    let sum = points(&list.iter().map(|task| **task).collect::<Vec<_>>());
    if sum > 0.0 {
        head = head.child(
            text(format!("{sum} pt"))
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        );
    }
    head = head.child(
        el().size(24.0, 24.0)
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
    let lane = if ui::theme().light {
        ui::blend(c.page, c.text_base, 0.05)
    } else {
        ui::side()
    };
    let (lane_fill, lane_edge) = match super::scrum_drag::verdict(s, index) {
        super::scrum_drag::Verdict::Elsewhere => (lane, Color::TRANSPARENT),
        super::scrum_drag::Verdict::Accepts => (lane, c.border_strong),
        super::scrum_drag::Verdict::Denies => (lane, c.danger.fg),
    };
    // Columns fill the board's height; the cards scroll inside them.
    let height = s.scrum.lanes.board[3];
    let body = col()
        .key(format!("column-{status}"))
        .w(0.0)
        .min_w(COLUMN)
        .grow(1.0)
        .padding(8.0)
        .gap(8.0)
        .radius(16.0)
        .fill(lane_fill)
        .border(1.0, lane_edge)
        .on_layout(move |s: &mut App, rect| s.scrum.lanes.columns[index] = rect)
        .child(head);
    let body = if height > 0.0 { body.h(height) } else { body };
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
                .child(text(more).font(face(12.0, 400.0)).color(c.text_faint))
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
        .gap(12.0)
        .scroll_x()
        .scroll_drag_auto_scroll(rune::DragAutoScroll::default().on_pointer_drag(true));
    for index in 0..ui::STATUSES.len() {
        lanes = lanes.child(column(s, index, items, k));
    }
    let lanes = lanes.scroll_bar_styled(
        ScrollBarStyle::native(k.c.border_muted, k.c.border_strong)
            .inside()
            .always_visible()
            .horizontal(),
    );
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .on_layout(|s: &mut App, rect| s.scrum.lanes.board = rect)
                .child(lanes),
        )
        .children(super::scrum_drag::ghost(s, k))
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
                    .font(face(13.0, 500.0))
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
    // Another project's sprint is never shown for the chosen one: a task added there would
    // land in it. A sprint without a project serves them all.
    let candidates: Vec<&Sprint> = match wanted {
        None => all.iter().collect(),
        Some(_) if own.is_empty() => all
            .iter()
            .filter(|sprint| sprint.project_id.is_none())
            .collect(),
        Some(_) => own,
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

/// Filters the board by project, on that project's own sprint.
fn choose_project(s: &mut App, project: Option<Option<i64>>) {
    if s.scrum.project != project {
        s.scrum.project = project;
        s.sprint = None;
    }
}

/// Shows a sprint picked by name, and its project when another one was chosen.
fn choose_sprint(s: &mut App, at: usize) {
    let Some(sprint) = s.store.sprints.get(at) else {
        return;
    };
    s.sprint = Some(sprint.id);
    if sprint.project_id.is_some() && s.scrum.project.is_some_and(|shown| shown != sprint.project_id) {
        s.scrum.project = Some(sprint.project_id);
    }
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
            .hover_fill(c.hover)
            .role("button")
            .focusable(true)
            .press_on_return();
        if on {
            item = item.surface(k).border(1.0, c.border_base);
        }
        item
    };
    let name = |label: String, on: bool| {
        text(label)
            .font(face(13.0, 400.0))
            .color(if on { c.text_base } else { c.text_muted })
    };
    let open = |project: Option<Option<i64>>| {
        all.iter()
            .filter(|task| task.status != "done")
            .filter(|task| project.is_none_or(|id| task.project_id == id))
            .count()
    };
    let count = |n: usize| {
        text(format!("{n} {}", t("open")))
            .font(face(12.0, 400.0))
            .color(c.text_faint)
    };
    let on = s.scrum.project.is_none();
    let mut line = row().w_full().flex_wrap().gap(8.0).center_y().child(
        pill(on)
            .key("all")
            .label(t("All projects"))
            .child(icon(&ui::LAYERS, 14.0).color(if on { c.text_base } else { c.text_faint }))
            .child(name(t("All projects").into(), on))
            .child(count(open(None)))
            .on_press(|s: &mut App| choose_project(s, None)),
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
                .child(ui::project_tile(project, 18.0))
                .child(name(project.name.clone(), on))
                .child(count(open(Some(Some(id)))))
                .on_press(move |s: &mut App| choose_project(s, Some(Some(id)))),
        );
    }
    let on = s.scrum.project == Some(None);
    line.child(
        pill(on)
            .key("none")
            .label(t("No project"))
            .child(el().size(9.0, 9.0).radius(3.0).border(1.5, c.text_faint))
            .child(name(t("No project").into(), on))
            .on_press(|s: &mut App| choose_project(s, Some(None))),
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

/// Whether the owner and project chosen above the board let the task through.
fn seen(view: &ScrumView, task: &Task) -> bool {
    view.owner.as_ref().is_none_or(|owner| &task.owner == owner)
        && view.project.is_none_or(|id| task.project_id == id)
}

/// Whether the task stands in the Backlog tab.
fn waits(view: &ScrumView, task: &Task) -> bool {
    task.sprint_id.is_none() && task.status != "done" && seen(view, task)
}

/// The tasks of the open tab: the backlog, or else the board column by column.
pub(super) fn shown(s: &App) -> Vec<&Task> {
    let sprint = current(s).map(|sprint| sprint.id);
    let mut tasks: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status != "cancelled")
        .filter(|task| match s.scrum.tab {
            1 => waits(&s.scrum, task),
            _ => sprint.is_none_or(|id| task.sprint_id == Some(id)) && seen(&s.scrum, task),
        })
        .collect();
    tasks.sort_by_key(|task| ui::STATUSES.iter().position(|status| *status == task.status));
    tasks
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
    let visible: Vec<&Task> = in_sprint.iter().filter(|task| seen(view, task)).copied().collect();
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
        .filter(|task| waits(view, task))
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
                    .font(ui::display(17.0, 500.0))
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
            pick: choose_sprint,
        },
    );
    let mut pick = row().min_h(26.0).gap(8.0).center_y().child(sprint_menu);
    if let Some(sprint) = sprint {
        let active = sprint.status == "active";
        pick = pick.child(ui::pill(
            if active {
                t("Active")
            } else {
                match sprint.status.as_str() {
                    "planned" => t("Planned"),
                    "completed" | "done" => t("Done"),
                    other => other,
                }
            }
            .to_owned(),
            active.then_some(c.success.fg),
            k,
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
                .font(face(13.0, 400.0))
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
        .w(260.0)
        .gap(8.0)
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
                        .font(face(12.0, 500.0))
                        .color(c.success.fg),
                ),
        )
        .child(ui::bar(done.len(), in_sprint.len(), k));
    let head = row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(
            col().grow(1.0).w(0.0).gap(3.0).child(pick).child(
                text(format!("{} {goal}", t("Goal:")))
                    .font(face(13.0, 400.0))
                    .color(c.text_muted)
                    .truncate()
                    .w_full(),
            ),
        )
        .child(progress)
        .child(
            button(&ui::PLUS, t("New sprint").into(), false, k)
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
            .child(text(label).font(face(13.0, 500.0)).color(ink));
        if let Some(count) = count {
            item = item.child(
                text(count.to_string())
                    .font(face(13.0, 500.0))
                    .color(c.text_faint),
            );
        }
        item.on_press(move |s: &mut App| s.scrum.tab = index)
    };
    let owner = view.owner.clone().unwrap_or_else(|| t("All owners").into());
    let tabs = row()
        .w_full()
        .flex_wrap()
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
                .child(super::task_excel::button(s, k, layer, super::task_excel::Place::Board))
                .child(
                    button(&ui::USER, owner, true, k)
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
                            if view.swimlane { t("project") } else { t("off") }
                        ),
                        true,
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
                .radius(12.0)
                .surface(k)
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
                    btn(None, t("Cancel"), Look::Ghost, true, k)
                        .key("sprint-cancel")
                        .on_press(|s: &mut App| s.scrum.form = false),
                )
                .child(
                    btn(None, t("Create sprint"), Look::Primary, true, k)
                        .key("sprint-create")
                        .on_press_tx(create_sprint),
                ),
        );
    }
    page = page
        .child(ribbon(s, &all, k))
        .child(tabs)
        .children(super::task_excel::notice(s, k));
    let list_card = || ui::bezel(k).w_full();
    let empty = |words: &'static str| {
        el().px(14.0)
            .py(14.0)
            .child(text(words).font(face(13.0, 400.0)).color(c.text_muted))
    };
    page.child(match view.tab {
        1 => {
            let mut list = list_card();
            if backlog.is_empty() {
                list = list.child(empty(t("Backlog is empty.")));
            }
            for task in &backlog {
                let id = task.id;
                let mut line = row()
                    .key(format!("backlog-{id}"))
                    .w_full()
                    .min_h(44.0)
                    .px(12.0)
                    .gap(12.0)
                    .center_y()
                    .hover_fill(c.hover)
                    .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                    .children(
                        s.store
                            .projects
                            .iter()
                            .find(|project| Some(project.id) == task.project_id)
                            .map(|project| ui::project_tile(project, 20.0)),
                    )
                    .child(
                        text(format!("TSK-{id:03}"))
                            .font(face(12.0, 500.0))
                            .color(c.text_faint),
                    )
                    .child(
                        text(task.title.clone())
                            .font(face(13.0, 400.0))
                            .color(c.text_base)
                            .truncate()
                            .grow(1.0)
                            .on_press(move |s: &mut App| s.edit_task(id)),
                    )
                    .child(ui::pill(
                        ui::priority_label(&task.priority),
                        ui::priority_tone(&task.priority),
                        k,
                    ));
                if let Some(sprint) = sprint {
                    let to = sprint.id;
                    line = line.child(
                        btn(
                            None,
                            &format!("{} {}", t("To"), sprint.name),
                            Look::Outline,
                            true,
                            k,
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
                .font(face(13.0, 400.0))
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
                                .font(face(13.0, 500.0))
                                .color(c.text_base),
                        )
                        .child(
                            text(item.goal.clone())
                                .font(face(13.0, 400.0))
                                .color(c.text_muted)
                                .truncate()
                                .grow(1.0),
                        )
                        .child(
                            text(format!("{finished} / {} {}", items.len(), t("tasks")))
                                .font(face(13.0, 400.0))
                                .color(c.text_muted),
                        )
                        .child(ui::pill(item.status.clone(), None, k))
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

//! The Tasks list, drawn after the React client's task table.

use std::collections::HashSet;

use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Placement, Popover, TextInput};
use vestra_core::Task;

use super::{task_excel, task_views};
use super::parts::{Look, btn};
use crate::i18n::t;
use crate::ui::{self, Finish, day_of, is_open};
use crate::{App, Page};

const ROW: f32 = 38.0;
const TITLE_WIDTH: f32 = 280.0;
const ID_WIDTH: f32 = 84.0;

fn table_width(view: &TaskView) -> f32 {
    let properties: f32 = task_views::COLUMNS.into_iter()
        .zip(std::iter::once(ID_WIDTH).chain(WIDTHS))
        .filter(|((id, _), _)| !view.hidden.contains(id))
        .map(|(_, width)| width)
        .sum();
    34.0 + TITLE_WIDTH + properties + 40.0
}

const WIDTHS: [f32; 7] = [136., 92., 118., 104., 68., 84., 92.];

#[derive(Default)]
pub struct TaskView {
    /// 0 not done, 1 all, 2 done.
    pub filter: u8,
    /// 0 due date, 1 priority, 2 last modified, 3 title.
    pub sort: u8,
    /// 0 project, 1 status, 2 none.
    pub group: u8,
    pub compact: bool,
    pub closed: HashSet<String>,
    pub picked: HashSet<i64>,
    /// Key of the group whose "New task" line is being typed in.
    pub adding: Option<String>,
    pub title: rune::TextEdit,
    pub quick: rune::TextEdit,
    /// Column ids the table leaves out.
    pub hidden: HashSet<&'static str>,
    /// The name being typed for a saved view.
    pub naming: rune::TextEdit,
    /// The status a bulk change is being previewed for.
    pub bulk: Option<&'static str>,
    /// What the last bulk status change replaced.
    pub undo: Vec<super::task_bulk::Snapshot>,
}

fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

/// List, Scrum and Timeline: the three views behind the sidebar's Tasks.
pub fn work_tabs(s: &App, k: &Kit) -> El {
    let tab = |page: Option<Page>, name: &'static str, glyph: &'static Icon| {
        let on = page == Some(s.page);
        let ink = if on {
            ui::active_ink(k)
        } else {
            k.c.text_muted
        };
        let mut item = row()
            .key(name)
            .h(28.0)
            .px(12.0)
            .gap(6.0)
            .center_y()
            .radius(7.0)
            .role("tab")
            .label(t(name))
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 14.0).color(ink))
            .child(text(t(name)).font(face(13.0, 500.0)).color(ink));
        if on {
            item = item.fill(k.c.layer_02);
        }
        match page {
            Some(page) => item.on_press(move |s: &mut App| s.page = page),
            None => item,
        }
    };
    row()
        .gap(2.0)
        .px(3.0)
        .py(3.0)
        .radius(10.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(tab(Some(Page::Tasks), "List", &ui::TASKS))
        .child(tab(Some(Page::Scrum), "Scrum", &ui::SCRUM))
        .child(tab(Some(Page::Timeline), "Timeline", &ui::TIMELINE))
}

fn button(glyph: &'static Icon, words: String, k: &Kit) -> El {
    btn(Some(glyph), &words, Look::Outline, true, k)
}

fn status_name(status: &str) -> &'static str {
    match status {
        "backlog" => "Backlog",
        "todo" => "To do",
        "in_progress" => "In progress",
        "review" => "Review",
        "done" => "Done",
        _ => t("Archived"),
    }
}

fn cell(width: f32, _k: &Kit) -> El {
    row().w(width).h_full().px(8.0).center_y()
}

fn head(s: &App, k: &Kit) -> El {
    let name = |glyph: &'static Icon, label: &'static str| {
        row()
            .gap(5.0)
            .center_y()
            .child(icon(glyph, 12.0).color(k.c.text_faint))
            .child(
                text(label)
                    .font(face(12.0, 500.0))
                    .color(k.c.text_faint),
            )
    };
    let columns: [(&Icon, &str); 7] = [
        (&ui::CIRCLE_DOT, "Status"),
        (&ui::FLAG, t("Priority")),
        (&ui::CALENDAR_PLAIN, t("Due")),
        (&ui::USER, t("Owner")),
        (&ui::GAUGE, t("Points")),
        (&ui::TIMER, t("Duration")),
        (&ui::REPEAT, "Sprint"),
    ];
    let mut line = ui::table_head(k).child(cell(34.0, k));
    if !s.tasks.hidden.contains("id") {
        line = line.child(cell(ID_WIDTH, k).child(name(&ui::HASH, "ID")));
    }
    line = line.child(cell(TITLE_WIDTH, k).grow(1.0).min_w(TITLE_WIDTH).child(name(&ui::TYPE, "Task")));
    for (((glyph, label), width), (id, _)) in columns
        .into_iter()
        .zip(WIDTHS)
        .zip(task_views::COLUMNS.into_iter().skip(1))
    {
        if !s.tasks.hidden.contains(id) {
            line = line.child(cell(width, k).child(name(glyph, label)));
        }
    }
    line.child(
        row()
            .w(40.0)
            .h_full()
            .px(10.0)
            .center_y()
            .role("button")
            .label(t("New task"))
            .focusable(true)
            .press_on_return()
            .child(icon(&ui::PLUS, 12.0).color(k.c.text_faint))
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                // Only a list by project has a line of its own to type in; the box over the
                // table takes a task in every other case.
                let first = groups(s).first().map(|group| group.key.clone());
                match first.filter(|_| s.tasks.group != 1) {
                    Some(key) => {
                        s.tasks.closed.remove(&key);
                        s.tasks.adding = Some(key);
                        tx.focus("tasks-new", false);
                    }
                    None => tx.focus("tasks-quick", false),
                }
            }),
    )
}

fn status_choices(current: &str) -> Vec<&'static str> {
    let mut statuses = ui::STATUSES.to_vec();
    if current == "cancelled" {
        statuses.push("cancelled");
    }
    statuses
        .into_iter()
        .filter(|status| *status == current || vestra_core::transition_allowed(current, status))
        .collect()
}

/// The current status and its valid transitions under one row's chip, matching the React table.
fn status_menu(s: &App, k: &Kit, layer: &mut Vec<El>, task: &Task, trigger: El) -> El {
    let key = format!("task-status-{}", task.id);
    let trigger_key = key.clone();
    let choices = status_choices(&task.status);
    let first = choices.iter().position(|status| *status == task.status).unwrap_or(0);
    let trigger = trigger.on_press_tx(move |s: &mut App, tx: &mut Tx| {
        if s.open.as_deref() == Some(&trigger_key) {
            s.open = None;
        } else {
            s.open = Some(trigger_key.clone());
            tx.focus(format!("{trigger_key}-{first}"), false);
        }
    });
    let mut menu = Popover::new(key.clone())
        .trigger(trigger)
        .open(s.open.as_deref() == Some(&key))
        .padding(4.0)
        .placement(Placement::BottomStart)
        .on_close(|s: &mut App| s.open = None)
        .label(t("Status"))
        .width(170.0);
    let mut list = col().w_full().role("menu").label(t("Status")).focus_group();
    for (at, status) in choices.into_iter().enumerate() {
        let current = status == task.status;
        let id = task.id;
        let mut line = row()
            .key(format!("{key}-{at}"))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(7.0)
            .role("menuitemradio")
            .label(ui::status_label(status))
            .child(icon(ui::status_icon(status), 14.0).color(ui::status_tone(status)))
            .child(
                text(ui::status_label(status))
                    .font(face(13.0, 500.0))
                    .color(k.c.text_base)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            );
        line = line.hover_fill(k.c.hover).focusable(true).press_on_return().on_press(
            move |s: &mut App| {
                if !current {
                    s.store.write(|connection| {
                        vestra_core::set_task_status(connection, id, status.to_owned())
                    });
                }
                s.open = None;
            },
        );
        if current {
            line = line.child(icon(&ui::CHECK, 14.0).color(k.c.text_muted));
        }
        list = list.child(line);
    }
    menu = menu.child(list);
    menu.build(k, layer)
}

fn task_row(s: &App, task: &Task, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let id = task.id;
    let on = s.tasks.picked.contains(&id);
    let done = task.status == "done";
    let plain =
        |label: String, ink: Color| text(label).font(face(12.0, 400.0)).color(ink).truncate();
    let code = if task.requirement.is_empty() {
        format!("TSK-{id:03}")
    } else {
        task.requirement.clone()
    };
    // The box keeps the ink of the table's other marks; the press around it is 24 wide.
    let mut tick = el()
        .size(16.0, 16.0)
        .radius(4.0)
        .center()
        .border(1.5, c.text_base.alpha(if ui::theme().light { 0.5 } else { 0.38 }));
    if on {
        tick = tick
            .fill(c.bg_contrast)
            .border(1.5, c.bg_contrast)
            .child(icon(&ui::CHECK, 11.0).color(c.text_contrast));
    }
    let length = task.title.len();
    let mut title = text(task.title.clone())
        .key(format!("task-title-{id}"))
        .font(face(13.0, 500.0))
        .color(if done { c.text_muted } else { c.text_base })
        .truncate()
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(task.title.clone())
        .on_press(move |s: &mut App| s.edit_task(id));
    if done {
        title = title.strike(0, length, None);
    }
    let tone = (task.status != "backlog").then(|| ui::status_tone(&task.status));
    let state_trigger = ui::pill_with(
        Some(ui::status_icon(&task.status)),
        status_name(&task.status),
        tone,
        k,
    )
    .role("button")
    .label(format!("{} {}", t("Status"), task.title))
    .focusable(true)
    .press_on_return()
    .key(format!("task-status-trigger-{id}"));
    let state = status_menu(s, k, layer, task, state_trigger);
    let priority = ui::pill(
        ui::priority_label(&task.priority),
        ui::priority_tone(&task.priority),
        k,
    );
    let today = ui::today();
    let due = match task.due_date.and_then(|at| day_of(at).map(|day| (day, at))) {
        Some((day, at)) => {
            let date = if day == today {
                t("today").to_owned()
            } else {
                super::date_picker::short_day(day)
            };
            let color = if !is_open(task) {
                c.text_faint
            } else if day < today {
                c.danger.fg
            } else if day == today {
                c.text_base
            } else {
                c.text_muted
            };
            plain(format!("{date}, {}", super::calendar::clock(at)), color)
        }
        None => plain("–".into(), c.text_faint),
    };
    let owner = if task.owner.is_empty() {
        plain("–".into(), c.text_faint)
    } else {
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(ui::avatar(&task.owner, 20.0, k))
            .child(plain(task.owner.clone(), c.text_base).grow(1.0).w(0.0))
    };
    let estimate =
        super::estimate::points(&task.estimate).map_or_else(|| "–".into(), |v| v.to_string());
    let duration = super::estimate::duration(task)
        .map(super::estimate::format_minutes)
        .unwrap_or_else(|| "–".into());
    let sprint = match task.sprint_id {
        Some(sprint) => s
            .store
            .sprints
            .iter()
            .find(|entry| entry.id == sprint)
            .map_or("–".to_owned(), |entry| entry.name.clone()),
        None if task.project_id.is_some() => "Backlog".to_owned(),
        None => "–".to_owned(),
    };
    let mut last = row().w(40.0).h_full().px(10.0).center_y();
    if s.tasks.compact
        && let Some(project) = s
            .store
            .projects
            .iter()
            .find(|project| Some(project.id) == task.project_id)
    {
        last = last.child(plain(project.name.clone(), c.text_faint));
    }
    let mut line = row()
        .key(format!("task-{id}"))
        .on_drop_hover(super::notch_tray::copy_hover)
        .on_drop_files(move |s: &mut App, paths, tx| super::notch_tray::attach(s, id, paths, tx))
        .w_full()
        .h(ROW)
        .hover_fill(c.hover)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(
            cell(34.0, k).child(
                ui::press_box(tick, on, 16.0)
                    .label(format!("{} {}", t("Select"), task.title))
                    .on_press(move |s: &mut App| {
                        if !s.tasks.picked.remove(&id) {
                            s.tasks.picked.insert(id);
                        }
                    }),
            ),
        );
    if !s.tasks.hidden.contains("id") {
        line = line.child(cell(ID_WIDTH, k).child(plain(code, c.text_faint)));
    }
    line = line.child(cell(TITLE_WIDTH, k).grow(1.0).min_w(TITLE_WIDTH).child(title));
    let cells = [
        state,
        priority,
        due,
        owner,
        plain(estimate, c.text_muted),
        plain(duration, c.text_muted),
        plain(sprint, c.text_muted),
    ];
    for ((inner, width), (id, _)) in cells
        .into_iter()
        .zip(WIDTHS)
        .zip(task_views::COLUMNS.into_iter().skip(1))
    {
        if !s.tasks.hidden.contains(id) {
            line = line.child(cell(width, k).child(inner));
        }
    }
    line = line.child(last);
    if on || s.detail.as_ref().is_some_and(|d| d.id == id) {
        line = line.fill(ui::sunk(k));
    }
    line
}

struct Group<'a> {
    key: String,
    name: String,
    project: Option<i64>,
    items: Vec<&'a Task>,
}

fn rank(priority: &str) -> u8 {
    match priority {
        "urgent" => 0,
        "high" => 1,
        "medium" => 2,
        _ => 3,
    }
}

fn groups(s: &App) -> Vec<Group<'_>> {
    let view = &s.tasks;
    let mut rows: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| match view.filter {
            1 => true,
            2 => task.status == "done",
            _ => !matches!(task.status.as_str(), "done" | "cancelled"),
        })
        .collect();
    match view.sort {
        1 => rows.sort_by_key(|task| rank(&task.priority)),
        2 => rows.sort_by_key(|task| std::cmp::Reverse(task.updated_at)),
        3 => rows.sort_by_key(|task| task.title.to_lowercase()),
        _ => rows.sort_by_key(|task| task.due_date.unwrap_or(i64::MAX)),
    }
    let mut out = Vec::new();
    match view.group {
        0 => {
            let mut push = |key: String, name: String, project: Option<i64>| {
                let items: Vec<&Task> = rows
                    .iter()
                    .filter(|task| task.project_id == project)
                    .copied()
                    .collect();
                if !items.is_empty() {
                    out.push(Group {
                        key,
                        name,
                        project,
                        items,
                    });
                }
            };
            for project in &s.store.projects {
                push(
                    format!("p{}", project.id),
                    project.name.clone(),
                    Some(project.id),
                );
            }
            push("p0".into(), t("No project").into(), None);
        }
        1 => {
            for status in ui::STATUSES {
                let items: Vec<&Task> = rows
                    .iter()
                    .filter(|task| task.status == status)
                    .copied()
                    .collect();
                if !items.is_empty() {
                    out.push(Group {
                        key: status.into(),
                        name: status_name(status).into(),
                        project: None,
                        items,
                    });
                }
            }
        }
        _ => out.push(Group {
            key: "all".into(),
            name: String::new(),
            project: None,
            items: rows,
        }),
    }
    out
}

/// The tasks the list holds under its filter, in the order they stand there.
pub(super) fn shown(s: &App) -> Vec<&Task> {
    groups(s).into_iter().flat_map(|group| group.items).collect()
}

fn add_in(s: &mut App, project: Option<i64>) {
    let title = s.tasks.title.text.trim().to_owned();
    if title.is_empty() {
        s.tasks.adding = None;
        return;
    }
    let made = s.store.write(|connection| {
        vestra_core::create_task(
            connection,
            title,
            String::new(),
            "medium".into(),
            project,
            None,
        )
    });
    if made.is_some() {
        s.tasks.title = rune::TextEdit::new("");
    }
}

fn quick_add(s: &mut App, _: &mut Tx) {
    let title = s.tasks.quick.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let quick = super::quickadd::parse(&title, chrono::Local::now());
    let made = s.store.write(|connection| {
        let task = vestra_core::create_task(
            connection,
            if quick.title.is_empty() {
                title
            } else {
                quick.title
            },
            String::new(),
            quick.priority.into(),
            None,
            None,
        )?;
        if quick.due.is_some() {
            vestra_core::update_task(
                connection,
                task.id,
                task.title.clone(),
                String::new(),
                task.priority.clone(),
                String::new(),
                String::new(),
                String::new(),
                None,
                None,
                quick.due,
                None,
                None,
            )?;
        }
        if !quick.repeat.is_empty() {
            vestra_core::set_task_recurrence(connection, task.id, quick.repeat.into())?;
        }
        Ok(())
    });
    if made.is_some() {
        s.tasks.quick = rune::TextEdit::new("");
    }
}

/// The points done and the points in all of a project's tasks.
fn points(s: &App, project: Option<i64>) -> (f64, f64) {
    s.store
        .tasks
        .iter()
        .filter(|task| {
            project.is_some() && task.project_id == project && task.status != "cancelled"
        })
        .filter_map(|task| Some((task, super::estimate::points(&task.estimate)?)))
        .fold((0.0, 0.0), |(done, total), (task, points)| {
            let done = if task.status == "done" {
                done + points
            } else {
                done
            };
            (done, total + points)
        })
}

fn table(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let mut table = col().w_full().child(head(s, k));
    for group in groups(s) {
        let closed = s.tasks.closed.contains(&group.key);
        if s.tasks.group != 2 {
            let key = group.key.clone();
            let project = s
                .store
                .projects
                .iter()
                .find(|project| Some(project.id) == group.project);
            let (done, total) = points(s, group.project);
            let mut line = row()
                .key(format!("group-{}", group.key))
                .w_full()
                .h(40.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                .hover_fill(c.hover)
                .role("button")
                .label(group.name.clone())
                .focusable(true)
                .press_on_return()
                .child(
                    icon(
                        if closed {
                            &ui::CHEVRON_RIGHT
                        } else {
                            &ui::CHEVRON_DOWN
                        },
                        14.0,
                    )
                    .color(c.text_muted),
                )
                .children(
                    (project.is_some() || group.key == "p0").then(|| ui::task_tile(project, 20.0)),
                )
                .child(
                    text(group.name.clone())
                        .font(face(13.0, 500.0))
                        .color(c.text_base),
                )
                .child(
                    text(group.items.len().to_string())
                        .font(face(13.0, 400.0))
                        .color(c.text_faint),
                )
                .child(el().grow(1.0));
            if let Some(project) = project
                && total > 0.0
            {
                let tone = ui::solid(ui::project_tone(project.id, &project.color));
                line = line
                    .child(
                        el().w(100.0)
                            .child(ui::meter(done as usize, total as usize, tone, k)),
                    )
                    .child(
                        row().w(112.0).child(el().grow(1.0)).child(
                            text(format!("{done} {} {total} {}", t("of"), t("points")))
                                .font(face(12.0, 400.0))
                                .color(c.text_muted),
                        ),
                    );
            }
            table = table.child(
                line
                    .on_press(move |s: &mut App| {
                        if !s.tasks.closed.remove(&key) {
                            s.tasks.closed.insert(key.clone());
                        }
                    }),
            );
        }
        if closed {
            continue;
        }
        for task in &group.items {
            table = table.child(task_row(s, task, k, layer));
        }
        if s.tasks.group == 1 {
            continue;
        }
        let key = group.key.clone();
        let project = group.project;
        let line = row()
            .key(format!("new-{}", group.key))
            .w_full()
            .h(ROW)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
            .child(icon(&ui::PLUS, 14.0).color(c.text_faint));
        table = table.child(if s.tasks.adding.as_deref() == Some(&group.key) {
            line.child(
                el().grow(1.0).min_w(0.0).child(
                    TextInput::new(&s.tasks.title)
                        .placeholder(t("Task title, then Enter"))
                        .plain()
                        .width(None)
                        .autofocus()
                        .on_edit(|s: &mut App| &mut s.tasks.title)
                        .on_submit(move |s: &mut App, _: &mut Tx| add_in(s, project))
                        .build(k)
                        .key("tasks-new"),
                ),
            )
        } else {
            line.role("button")
                .label(t("New task"))
                .focusable(true)
                .press_on_return()
                .child(
                    text(t("New task"))
                        .font(face(13.0, 400.0))
                        .color(c.text_faint),
                )
                .on_press(move |s: &mut App| s.tasks.adding = Some(key.clone()))
        });
    }
    table
}

pub fn tasks(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let view = &s.tasks;
    let live = s.store.tasks.len();
    let projects = s.store.projects.len();
    let count = format!(
        "{live} {} · {projects} {}",
        if live == 1 { t("task") } else { t("tasks") },
        if projects == 1 {
            t("project")
        } else {
            t("projects")
        },
    );
    let open = s.store.tasks.iter().filter(|task| is_open(task));
    let due = |keep: &dyn Fn(chrono::NaiveDate) -> bool| {
        s.store
            .tasks
            .iter()
            .filter(|task| is_open(task) && task.due_date.and_then(day_of).is_some_and(keep))
            .count()
    };
    let today = ui::today();
    let late = due(&|day| day < today);
    let figure = |count: usize, words: &str, ink: Color| {
        row()
            .gap(5.0)
            .center_y()
            .child(
                text(count.to_string())
                    .font(face(13.0, 500.0))
                    .color(if count == 0 { c.text_faint } else { ink }),
            )
            .child(text(words.to_owned()).font(face(12.0, 400.0)).color(c.text_muted))
    };
    let title = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            text("Tasks")
                .font(ui::display(22.0, 500.0))
                .color(c.text_base),
        )
        .child(text(count).font(face(13.0, 400.0)).color(c.text_muted))
        .child(el().grow(1.0))
        .child(figure(open.count(), t("open"), c.text_base))
        .child(figure(
            due(&|day| day == today),
            t("due today"),
            c.warning.fg,
        ))
        .child(figure(late, t("overdue"), c.danger.fg));
    let mut quick = row()
        .w_full()
        .min_h(42.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(12.0)
        .surface(k)
        .child(icon(&ui::ZAP, 16.0).color(c.text_muted))
        .child(
            el().grow(1.0).min_w(0.0).child(
                TextInput::new(&view.quick)
                    .placeholder(t("Try: follow up vendor tomorrow priority high every week"))
                    .plain()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.tasks.quick)
                    .on_submit(quick_add)
                    .build(k)
                    .key("tasks-quick"),
            ),
        );
    // What the line will become, read while it is typed.
    if !view.quick.text.trim().is_empty() {
        let read = super::quickadd::parse(&view.quick.text, chrono::Local::now());
        if let Some((day, at)) = read.due.and_then(|at| Some((day_of(at)?, at))) {
            quick = quick.child(ui::pill(
                format!(
                    "{}, {}",
                    super::date_picker::short_day(day),
                    super::calendar::clock(at)
                ),
                Some(ui::rgb("#6bbfe8")),
                k,
            ));
        }
        if read.priority != "medium" {
            quick = quick.child(ui::pill(
                ui::priority_label(read.priority),
                ui::priority_tone(read.priority),
                k,
            ));
        }
        if !read.repeat.is_empty() {
            quick = quick.child(ui::pill_with(
                Some(&ui::REPEAT),
                t("Repeats"),
                Some(ui::rgb("#a78bfa")),
                k,
            ));
        }
    }
    let quick = quick.child(ui::cap("Enter", k));
    let filter = [t("not done"), t("all"), t("done")][usize::from(view.filter % 3)];
    let sort =
        [t("Due date"), t("Priority"), t("Last modified"), t("Title")][usize::from(view.sort % 4)];
    let group = ["Project", "Status", t("none")][usize::from(view.group % 3)];
    let layout = if view.compact {
        (&ui::LIST, t("Compact"))
    } else {
        (&ui::TASKS, t("Table"))
    };
    let tools = row()
        .w_full()
        .flex_wrap()
        .gap(5.0)
        .center_y()
        .child(task_excel::button(s, k, layer, task_excel::Place::List))
        .child(
            button(layout.0, layout.1.into(), k)
                .key("layout")
                .on_press(|s: &mut App| s.tasks.compact = !s.tasks.compact),
        )
        .child(
            button(&ui::FILTER, filter.to_owned(), k)
                .key("filter")
                .on_press(|s: &mut App| s.tasks.filter = (s.tasks.filter + 1) % 3),
        )
        .child(
            button(&ui::SORT, sort.into(), k)
                .key("sort")
                .on_press(|s: &mut App| s.tasks.sort = (s.tasks.sort + 1) % 4),
        )
        .child(
            button(&ui::ROWS, group.to_owned(), k)
                .key("group")
                .on_press(|s: &mut App| s.tasks.group = (s.tasks.group + 1) % 3),
        )
        .child(task_views::views(
            s,
            k,
            layer,
            btn(None, t("Saved views"), Look::Outline, true, k)
                .key("views")
                .child(icon(&ui::CHEVRON_DOWN, 14.0).color(c.text_muted)),
        ))
        .child(task_views::naming(
            s,
            k,
            layer,
            button(&ui::SAVE, t("Save view").into(), k).key("save"),
        ))
        .child(task_views::columns(
            s,
            k,
            layer,
            btn(Some(&ui::SETTINGS), t("Properties"), Look::Ghost, true, k).key("properties"),
        ));
    let estimate: f64 = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task))
        .filter_map(|task| super::estimate::points(&task.estimate))
        .fold(0.0, |sum, points| sum + points);
    let duration = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task))
        .filter_map(super::estimate::duration)
        .sum::<i64>();
    let foot_text = |label: String| text(label).font(face(12.0, 400.0)).color(c.text_muted);
    let foot = row()
        .w_full()
        .h(38.0)
        .px(24.0)
        .gap(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
        .child(foot_text(t("Tick tasks for bulk actions").into()))
        .child(el().grow(1.0))
        .child(foot_text(format!(
            "{} {estimate} {} {late} · {}",
            t("Open estimate:"),
            t("points · Overdue:"),
            super::estimate::format_minutes(duration)
        )));
    let bulk = super::task_bulk::actions(s, k, layer);
    let list = ui::bezel(k)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            col()
                .key("task-list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(
                    row()
                        .w_full()
                        .scroll_x()
                        .child(table(s, k, layer).grow(1.0).min_w(table_width(&s.tasks))),
                ),
        );
    let mut page = col()
        .key("page")
        .w_full()
        .h_full()
        .child(row().px(24.0).pt(14.0).child(work_tabs(s, k)))
        .child(
            col()
                .w_full()
                .px(24.0)
                .pt(16.0)
                .gap(12.0)
                .child(title)
                .child(quick)
                .child(tools.clip_corners([0.0; 4]))
                .children(task_excel::notice(s, k)),
        )
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(24.0)
                .py(12.0)
                .child(list),
        )
        .children(super::task_bulk::preview(s, k))
        .child(foot);
    if !bulk.is_empty() {
        let mut bar = row()
            .h(44.0)
            .pl(14.0)
            .pr(8.0)
            .gap(6.0)
            .center_y()
            .radius(12.0)
            .floating(k);
        if !view.picked.is_empty() {
            bar = bar.child(
                text(format!("{} {}", view.picked.len(), t("selected")))
                    .font(face(13.0, 500.0))
                    .color(c.text_base)
                    .mr(6.0),
            );
        }
        bar = bar.children(bulk);
        if !view.picked.is_empty() {
            bar = bar.child(
                super::parts::tool(&ui::CLOSE, t("Clear selection"), false, k)
                    .key("bulk-clear")
                    .on_press(|s: &mut App| {
                        s.tasks.picked.clear();
                        s.tasks.bulk = None;
                    }),
            );
        }
        // Over the list's lower edge, so ticking a row never moves the table.
        page = page.child(
            row()
                .w_full()
                .h(0.0)
                .justify_center()
                .child(bar.mt(-100.0)),
        );
    }
    page
}

#[cfg(test)]
#[path = "tasklist_tests.rs"]
mod tests;

//! Timeline: projects, sprints and dated tasks on a day grid, as the React Timeline page.

use std::collections::HashSet;

use super::date_picker::{self, Style};
use chrono::{Datelike, Duration, NaiveDate};
use rune::{Color, El, TextEdit, col, el, icon, row, text};
use rune_kit::DateFieldState;
use rune_kit::{Kit, SelectOption, TextInput};
use vestra_core::{Sprint, Task};

use super::calendar::{arrow, face, small};
use super::parts::{Look, btn};
use crate::i18n::t;
use crate::ui::{self, Finish, day_of};
use crate::{App, select};

const LEFT: f32 = 272.0;
/// The day heads, a project's row and any other row.
const HEAD: f32 = 46.0;
const TALL: f32 = 46.0;
const LOW: f32 = 38.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    Week,
    Month,
    Quarter,
}

impl Zoom {
    fn weeks(self) -> i64 {
        match self {
            Zoom::Week => 4,
            Zoom::Month => 12,
            Zoom::Quarter => 24,
        }
    }

    /// The first day shown. Week looks one week back, the wider views two.
    fn start(self, today: NaiveDate, offset: i64) -> NaiveDate {
        range_start(today, offset + i64::from(self == Zoom::Week))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Grab {
    Move,
    Start,
    End,
}

#[derive(Clone, Copy)]
pub struct TaskDrag {
    id: i64,
    grab: Grab,
    start: Option<i64>,
    due: Option<i64>,
    days: i64,
}

pub struct TimelineView {
    /// Weeks the range is moved from its default start.
    pub offset: i64,
    pub zoom: Zoom,
    pub grouped: bool,
    pub milestones: bool,
    pub closed: HashSet<String>,
    /// The sprint whose dates are being edited in the left column.
    pub editing: Option<i64>,
    pub edit_from: DateFieldState,
    pub edit_to: DateFieldState,
    pub adding: bool,
    /// The add form makes a sprint instead of a task.
    pub sprint: bool,
    pub title: TextEdit,
    pub project: Option<i64>,
    pub from: DateFieldState,
    pub to: DateFieldState,
    /// The task bar being moved or resized, with its original dates.
    pub drag: Option<TaskDrag>,
    /// The lanes' width, as layout last reported it.
    pub width: f32,
}

impl Default for TimelineView {
    fn default() -> Self {
        let today = ui::today();
        TimelineView {
            offset: 0,
            zoom: Zoom::Week,
            grouped: true,
            milestones: true,
            closed: HashSet::new(),
            editing: None,
            edit_from: DateFieldState::empty(),
            edit_to: DateFieldState::empty(),
            adding: false,
            sprint: false,
            title: TextEdit::new(""),
            project: None,
            from: DateFieldState::new(Some(date_picker::value(today))),
            to: DateFieldState::new(Some(date_picker::value(today + Duration::days(13)))),
            drag: None,
            width: 0.0,
        }
    }
}

/// The first and one-past-last day columns a start/end pair covers, clipped to the range.
pub fn span(start: Option<i64>, end: Option<i64>, days: i64) -> Option<(i64, i64)> {
    let from = start.or(end)?.max(0);
    let to = (end.or(start)? + 1).min(days);
    (to > 0 && from < days && to > from).then_some((from, to))
}

/// The Monday two weeks before this week, moved by `offset` weeks.
pub fn range_start(today: NaiveDate, offset: i64) -> NaiveDate {
    today - Duration::days(i64::from(today.weekday().num_days_from_monday()) + 14 - offset * 7)
}

enum Line<'a> {
    Project {
        key: String,
        name: String,
        start: Option<i64>,
        end: Option<i64>,
        percent: usize,
        /// The project's own colour; `None` for tasks without one.
        tone: Option<u32>,
        late: bool,
        project: Option<&'a vestra_core::Project>,
    },
    Sprint {
        sprint: &'a Sprint,
        late: bool,
    },
    Task(&'a Task),
}

fn task_day(task: &Task) -> Option<i64> {
    task.due_date.or(task.start_date)
}

fn lines<'a>(s: &'a App, today: NaiveDate) -> Vec<Line<'a>> {
    let view = &s.timeline;
    let live: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status != "cancelled")
        .collect();
    let overdue = |task: &Task| {
        task.status != "done"
            && task
                .due_date
                .and_then(day_of)
                .is_some_and(|day| day < today)
    };
    let sprint_line = |sprint: &'a Sprint| Line::Sprint {
        sprint,
        late: sprint
            .ends_at
            .and_then(day_of)
            .is_some_and(|day| day < today)
            && live
                .iter()
                .any(|task| task.sprint_id == Some(sprint.id) && task.status != "done"),
    };
    let task_lines = |items: &[&'a Task]| -> Vec<Line<'a>> {
        if !view.milestones {
            return Vec::new();
        }
        let mut dated: Vec<&Task> = items
            .iter()
            .filter(|task| task_day(task).is_some())
            .copied()
            .collect();
        dated.sort_by_key(|task| task_day(task));
        dated.into_iter().map(Line::Task).collect()
    };
    let mut out = Vec::new();
    if !view.grouped {
        out.extend(s.store.sprints.iter().map(sprint_line));
        out.extend(task_lines(&live));
        return out;
    }
    let groups = s.store.projects.iter().map(Some).chain([None]);
    for project in groups {
        let id = project.map(|project| project.id);
        let name = project.map_or_else(
            || t("No project").to_owned(),
            |project| project.name.clone(),
        );
        let items: Vec<&Task> = live
            .iter()
            .filter(|task| task.project_id == id)
            .copied()
            .collect();
        let own: Vec<&Sprint> = s
            .store
            .sprints
            .iter()
            .filter(|sprint| sprint.project_id == id)
            .collect();
        let points: Vec<i64> = own
            .iter()
            .flat_map(|sprint| [sprint.starts_at, sprint.ends_at])
            .chain(
                items
                    .iter()
                    .flat_map(|task| [task.due_date, task.start_date]),
            )
            .flatten()
            .collect();
        if points.is_empty() && own.is_empty() {
            continue;
        }
        let done = items.iter().filter(|task| task.status == "done").count();
        let key = format!("p{}", id.unwrap_or(0));
        let shut = view.closed.contains(&key);
        out.push(Line::Project {
            key,
            name,
            start: points.iter().min().copied(),
            end: points.iter().max().copied(),
            percent: if items.is_empty() {
                0
            } else {
                (done as f32 / items.len() as f32 * 100.0).round() as usize
            },
            tone: Some(project.map_or_else(
                || ui::tone(5),
                |project| ui::project_tone(project.id, &project.color),
            )),
            late: items.iter().any(|task| overdue(task)),
            project,
        });
        if shut {
            continue;
        }
        out.extend(own.into_iter().map(sprint_line));
        out.extend(task_lines(&items));
    }
    out
}

fn at_on_day(day: NaiveDate, before: i64) -> Option<i64> {
    super::planning::on_date(day, Some(before)).or_else(|| ui::noon(day))
}

fn shift_at(at: i64, days: i64) -> Option<i64> {
    let day = day_of(at)? + Duration::days(days);
    at_on_day(day, at)
}

pub fn dates_after(
    start: Option<i64>,
    due: Option<i64>,
    grab: Grab,
    days: i64,
) -> (Option<i64>, Option<i64>) {
    if days == 0 {
        return (start, due);
    }
    if grab == Grab::Move {
        return (
            start.and_then(|at| shift_at(at, days)),
            due.and_then(|at| shift_at(at, days)),
        );
    }
    let (Some(start_at), Some(due_at)) = (start, due) else {
        return (start, due);
    };
    let (Some(start_day), Some(due_day)) = (day_of(start_at), day_of(due_at)) else {
        return (start, due);
    };
    match grab {
        Grab::Start => {
            let day = (start_day + Duration::days(days)).min(due_day);
            (at_on_day(day, start_at), due)
        }
        Grab::End => {
            let day = (due_day + Duration::days(days)).max(start_day);
            (start, at_on_day(day, due_at))
        }
        Grab::Move => unreachable!(),
    }
}

pub fn pixel_days(dx: f32, width: f32, days: i64) -> i64 {
    if width <= 0.0 {
        return 0;
    }
    (dx * days as f32 / width).round() as i64
}

fn save_task_dates(s: &mut App, id: i64, start: Option<i64>, due: Option<i64>) {
    let Some(task) = s.store.task(id).cloned() else {
        return;
    };
    s.store.write(|connection| {
        vestra_core::update_task(
            connection,
            id,
            task.title,
            task.description,
            task.priority,
            task.owner,
            task.estimate,
            task.requirement,
            task.project_id,
            task.sprint_id,
            due,
            start,
            None,
        )
        .map(|_| ())
    });
}

fn drag_task(s: &mut App, id: i64, grab: Grab, drag: &mut rune::Drag, tx: &mut rune::Tx) {
    let scale = Scale {
        start: s.timeline.zoom.start(ui::today(), s.timeline.offset),
        days: s.timeline.zoom.weeks() * 7,
        weeks: s.timeline.zoom.weeks(),
        width: s.timeline.width,
        today: ui::today(),
    };
    let days = pixel_days(drag.dx, scale.width, scale.days);
    match drag.phase {
        rune::Phase::Down => {
            if let Some(task) = s.store.task(id) {
                s.timeline.drag = Some(TaskDrag {
                    id,
                    grab,
                    start: task.start_date,
                    due: task.due_date,
                    days: 0,
                });
            }
        }
        rune::Phase::Move => {
            if !matches!(s.timeline.drag, Some(active) if active.id == id && active.grab == grab)
                && let Some(task) = s.store.task(id)
            {
                s.timeline.drag = Some(TaskDrag {
                    id,
                    grab,
                    start: task.start_date,
                    due: task.due_date,
                    days: 0,
                });
            }
            if let Some(active) = &mut s.timeline.drag
                && active.id == id
                && active.days != days
            {
                active.days = days;
                tx.instant();
            }
        }
        rune::Phase::Up => {
            if let Some(active) = &mut s.timeline.drag {
                active.days = days;
            }
            let Some(active) = s.timeline.drag.take() else {
                return;
            };
            if drag.cancelled() || active.id != id || active.days == 0 {
                return;
            }
            let (start, due) = dates_after(active.start, active.due, active.grab, active.days);
            save_task_dates(s, id, start, due);
        }
    }
}

fn resize_handle(id: i64, grab: Grab, x: f32, k: &Kit) -> El {
    row()
        .key(format!(
            "tl-resize-{id}-{}",
            if grab == Grab::Start { "s" } else { "e" }
        ))
        .absolute(x, 0.0)
        .w(8.0)
        .h_full()
        .center()
        .role("button")
        .hover_fill(k.c.text_base.alpha(0.08))
        .label(if grab == Grab::Start {
            t("Move start date")
        } else {
            t("Move end date")
        })
        .on_drag(
            move |s: &mut App, drag: &mut rune::Drag, tx: &mut rune::Tx| {
                drag_task(s, id, grab, drag, tx)
            },
        )
        .child(
            el().w(2.0)
                .h(10.0)
                .radius(1.0)
                .group_opacity(0.0, 1.0)
                .fill(k.c.text_base.alpha(0.55)),
        )
}

fn add(s: &mut App) {
    let title = s.timeline.title.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let from = date_picker::selected(&s.timeline.from);
    let to = date_picker::selected(&s.timeline.to);
    let sprint = s.timeline.sprint;
    if !matches!((from, to), (Some(a), Some(b)) if a <= b) {
        s.store.error = Some(t("Pick valid dates first").to_owned());
        return;
    }
    let project = s.timeline.project;
    let from = from.and_then(ui::noon);
    let to = to.and_then(ui::noon);
    let saved = s.store.write(|db| {
        let tx = db.transaction().map_err(|error| error.to_string())?;
        if sprint {
            let made = vestra_core::create_sprint(&tx, title, String::new(), project)?;
            vestra_core::set_sprint_dates(&tx, made.id, from, to)?;
        } else {
            let id = super::planning::insert_task(&tx, &title, project, to)?;
            let task = vestra_core::get_task(&tx, id)?;
            vestra_core::update_task(
                &tx,
                id,
                task.title,
                task.description,
                task.priority,
                task.owner,
                task.estimate,
                task.requirement,
                task.project_id,
                task.sprint_id,
                to,
                from,
                None,
            )?;
        }
        tx.commit().map_err(|error| error.to_string())
    });
    if saved.is_some() {
        s.timeline.title = TextEdit::new("");
        s.timeline.adding = false;
    }
}

fn save_dates(s: &mut App) {
    let Some(id) = s.timeline.editing else {
        return;
    };
    let from = date_picker::selected(&s.timeline.edit_from).and_then(ui::noon);
    let to = date_picker::selected(&s.timeline.edit_to).and_then(ui::noon);
    if matches!((from,to), (Some(a),Some(b)) if a>b) {
        s.store.error = Some(t("Pick valid dates first").to_owned());
        return;
    }
    if s.store
        .write(|connection| vestra_core::set_sprint_dates(connection, id, from, to))
        .is_some()
    {
        s.timeline.editing = None;
    }
}

fn form(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let view = &s.timeline;
    let kinds = vec![
        SelectOption::new("task", t("Task with a date range")),
        SelectOption::new("sprint", "Sprint"),
    ];
    let project = view.project.map(|id| id.to_string());
    let mut line = row()
        .key("tl-add")
        .w_full()
        .px(20.0)
        .pb(12.0)
        .gap(8.0)
        .center_y()
        .child(
            select(
                s,
                "tl-kind",
                kinds,
                Some(if view.sprint { "sprint" } else { "task" }),
                |s, value| s.timeline.sprint = value == "sprint",
            )
            .build(k, layer),
        )
        .child(
            el().grow(1.0).w(0.0).child(
                TextInput::new(&view.title)
                    .placeholder(if view.sprint {
                        t("Sprint name")
                    } else {
                        t("Task name")
                    })
                    .width(None)
                    .autofocus()
                    .on_edit(|s: &mut App| &mut s.timeline.title)
                    .on_submit(|s: &mut App, _| add(s))
                    .build(k)
                    .key("tl-title"),
            ),
        )
        .child(
            select(
                s,
                "tl-project",
                super::tasks::project_options(s, t("No project")),
                Some(project.as_deref().unwrap_or("")),
                |s, value| s.timeline.project = value.parse().ok(),
            )
            .build(k, layer),
        )
        .child(el().w(148.).child(date_picker::field(
            &view.from,
            "tl-from",
            t("Start date"),
            Style::Required,
            |s| &mut s.timeline.from,
            k,
            layer,
        )));
    line = line
        .child(text("–").color(k.c.text_muted))
        .child(el().w(148.).child(date_picker::field(
            &view.to,
            "tl-to",
            if view.sprint {
                t("End date")
            } else {
                t("Due date")
            },
            Style::Required,
            |s| &mut s.timeline.to,
            k,
            layer,
        )));
    line.child(
        super::parts::btn(None, t("Add"), super::parts::Look::Primary, false, k)
            .on_press(add)
            .key("tl-add-go"),
    )
    .child(
        super::parts::btn(None, t("Cancel"), super::parts::Look::Outline, false, k)
            .on_press(|s: &mut App| s.timeline.adding = false)
            .key("tl-add-cancel"),
    )
}

fn head(s: &App, start: NaiveDate, days: i64, k: &Kit) -> El {
    let view = &s.timeline;
    let jump = (view.zoom.weeks() as f32 / 3.0).ceil() as i64;
    let last = start + Duration::days(days - 1);
    let month = |day: NaiveDate| format!("{} {}", date_picker::short_month(day), day.year());
    let label = format!("{} – {}", month(start), month(last));
    let mut line = row()
        .w_full()
        .flex_wrap()
        .px(20.0)
        .py(14.0)
        .gap(8.0)
        .center_y()
        .child(
            text("Timeline")
                .font(ui::display(22.0, 500.0))
                .color(k.c.text_base),
        )
        .child(text(label).font(face(13.0, 400.0)).color(k.c.text_muted))
        .child(
            arrow(&ui::CHEVRON_LEFT, t("Back"), k)
                .key("tl-back")
                .on_press(move |s: &mut App| s.timeline.offset -= jump),
        )
        .child(
            arrow(&ui::CHEVRON_RIGHT, t("Forward"), k)
                .key("tl-forward")
                .on_press(move |s: &mut App| s.timeline.offset += jump),
        );
    if view.offset != 0 {
        line = line.child(
            small(t("Go to today"), true, k)
                .key("tl-today")
                .on_press(|s: &mut App| s.timeline.offset = 0),
        );
    }
    line = line.child(el().grow(1.0));
    for (zoom, name) in [
        (Zoom::Week, "Week"),
        (Zoom::Month, "Month"),
        (Zoom::Quarter, "Quarter"),
    ] {
        line = line.child(
            small(t(name), view.zoom == zoom, k)
                .key(format!("tl-zoom-{name}"))
                .on_press(move |s: &mut App| s.timeline.zoom = zoom),
        );
    }
    let group = format!(
        "{} {}",
        t("Group:"),
        if view.grouped { "Project" } else { t("off") }
    );
    line.child(
        small(&group, true, k)
            .key("tl-group")
            .on_press(|s: &mut App| s.timeline.grouped = !s.timeline.grouped),
    )
    .child(
        super::parts::btn(
            Some(&ui::DIAMOND),
            t("Milestone"),
            if view.milestones {
                super::parts::Look::Outline
            } else {
                super::parts::Look::Ghost
            },
            true,
            k,
        )
        .key("tl-milestone")
        .on_press(|s: &mut App| s.timeline.milestones = !s.timeline.milestones),
    )
    .child(
        btn(Some(&ui::PLUS), t("Add"), Look::Primary, true, k)
            .key("tl-add-open")
            .on_press(|s: &mut App| {
                s.timeline.adding = !s.timeline.adding;
                if s.timeline.adding {
                    let today = ui::today();
                    s.timeline.from = DateFieldState::new(Some(date_picker::value(today)));
                    s.timeline.to =
                        DateFieldState::new(Some(date_picker::value(today + Duration::days(13))));
                }
            }),
    )
}

fn name_row(tall: bool, k: &Kit) -> El {
    let mut item = row()
        .w_full()
        .h(if tall { TALL } else { LOW })
        .pr(14.0)
        .pl(if tall { 14.0 } else { 34.0 })
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .role("button")
        .focusable(true)
        .press_on_return();
    if tall {
        item = item.fill(k.c.text_base.alpha(0.03));
    }
    item
}

fn left(s: &App, line: &Line, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    match line {
        Line::Project {
            key,
            name,
            project,
            late,
            ..
        } => {
            let shut = s.timeline.closed.contains(key);
            let toggle = key.clone();
            let mut item = name_row(true, k)
                .key(format!("tl-name-{key}"))
                .label(name.clone())
                .on_press(move |s: &mut App| {
                    if !s.timeline.closed.remove(&toggle) {
                        s.timeline.closed.insert(toggle.clone());
                    }
                })
                .child(
                    icon(
                        if shut {
                            &ui::CHEVRON_RIGHT
                        } else {
                            &ui::CHEVRON_DOWN
                        },
                        14.0,
                    )
                    .color(c.text_muted),
                )
                .child(ui::task_tile(*project, 20.0))
                .child(
                    text(name.clone())
                        .font(face(13.0, 500.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                );
            if *late {
                item = item.child(ui::pill(t("Late"), Some(c.danger.fg), k));
            }
            item
        }
        Line::Sprint { sprint, .. } if s.timeline.editing == Some(sprint.id) => row()
            .key(format!("tl-edit-{}", sprint.id))
            .w_full()
            .h(LOW)
            .px(8.0)
            .gap(4.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
            .child(el().grow(1.0).w(0.0).child(date_picker::field(
                &s.timeline.edit_from,
                "tl-edit-from",
                t("Start date"),
                Style::Compact,
                |s| &mut s.timeline.edit_from,
                k,
                layer,
            )))
            .child(el().grow(1.0).w(0.0).child(date_picker::field(
                &s.timeline.edit_to,
                "tl-edit-to",
                t("End date"),
                Style::Compact,
                |s| &mut s.timeline.edit_to,
                k,
                layer,
            )))
            .child(small("OK", false, k).key("tl-edit-ok").on_press(save_dates)),
        Line::Sprint { sprint, .. } => {
            let id = sprint.id;
            let (from, to) = (sprint.starts_at, sprint.ends_at);
            let mut item = name_row(false, k)
                .key(format!("tl-name-s{id}"))
                .label(sprint.name.clone())
                .on_press(move |s: &mut App| {
                    s.timeline.edit_from = date_picker::from_timestamp(from);
                    s.timeline.edit_to = date_picker::from_timestamp(to);
                    s.timeline.editing = Some(id);
                })
                .child(icon(&ui::SCRUM, 14.0).color(c.text_faint))
                .child(
                    text(sprint.name.clone())
                        .font(face(13.0, 400.0))
                        .color(c.text_muted)
                        .truncate()
                        .grow(1.0),
                );
            if from.is_none() || to.is_none() {
                item = item.child(
                    text(t("set dates"))
                        .font(face(12.0, 400.0))
                        .color(c.text_faint),
                );
            }
            item
        }
        Line::Task(task) => {
            let id = task.id;
            let mut words = text(task.title.clone())
                .font(face(13.0, 400.0))
                .color(c.text_muted)
                .truncate()
                .grow(1.0)
                .w(0.0);
            if task.status == "done" {
                words = words.strike(0, task.title.len(), None);
            }
            name_row(false, k)
                .key(format!("tl-name-t{id}"))
                .label(task.title.clone())
                .on_press(move |s: &mut App| s.edit_task(id))
                .child(
                    icon(ui::status_icon(&task.status), 14.0).color(ui::status_tone(&task.status)),
                )
                .child(words)
                .children((!task.owner.trim().is_empty()).then(|| ui::avatar(&task.owner, 18.0, k)))
        }
    }
}

struct Scale {
    start: NaiveDate,
    days: i64,
    weeks: i64,
    width: f32,
    today: NaiveDate,
}

impl Scale {
    fn index(&self, at: i64) -> Option<i64> {
        day_of(at).map(|day| (day - self.start).num_days())
    }

    fn x(&self, index: f32) -> f32 {
        index / self.days as f32 * self.width
    }
}

fn bar_metrics(scale: &Scale, start: Option<i64>, end: Option<i64>) -> Option<(f32, f32)> {
    let (from, to) = span(
        start.and_then(|at| scale.index(at)),
        end.and_then(|at| scale.index(at)),
        scale.days,
    )?;
    Some((scale.x(from as f32), scale.x((to - from) as f32)))
}

/// The white bar a task or a sprint sits on.
fn bar(scale: &Scale, start: Option<i64>, end: Option<i64>, late: bool, k: &Kit) -> Option<El> {
    let (x, width) = bar_metrics(scale, start, end)?;
    Some(
        row()
            .absolute(x, 6.0)
            .w(width)
            .h(26.0)
            .center_y()
            .radius(8.0)
            .clip_rounded(8.0)
            .raised(k)
            .hover_group()
            .border(1.0, if late { k.c.danger.fg } else { k.c.border_base }),
    )
}

fn lane(s: &App, line: &Line, scale: &Scale, k: &Kit) -> El {
    let c = &k.c;
    let tall = matches!(line, Line::Project { .. });
    let mut item = row()
        .w_full()
        .h(if tall { TALL } else { LOW })
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted);
    if tall {
        item = item.fill(c.text_base.alpha(0.03));
    }
    if scale.width <= 0.0 {
        return item;
    }
    let now = (scale.today - scale.start).num_days();
    if (0..scale.days).contains(&now) {
        let at = scale.x(now as f32 + 0.5);
        item = item.child(
            el().absolute(at, 0.0)
                .w(1.5)
                .h_full()
                .fill(ui::rgb("#e8722a").alpha(0.8)),
        );
    }
    match line {
        Line::Project {
            start,
            end,
            percent,
            tone,
            ..
        } => {
            if let Some((x, width)) = bar_metrics(scale, *start, *end) {
                let color = tone.map_or(c.text_faint, ui::solid);
                // White reads on the filled part, the page's ink on the pale one.
                let filled = width * *percent as f32 / 100.0;
                item = item.child(
                    row()
                        .absolute(x, 11.0)
                        .w(width)
                        .h(24.0)
                        .clip_rounded(8.0)
                        .fill(color.alpha(0.22))
                        .child(
                            el().absolute(0.0, 0.0)
                                .w_frac(*percent as f32 / 100.0)
                                .h_full()
                                .fill(color),
                        )
                        .child(
                            text(format!("{percent}%"))
                                .font(face(12.0, 500.0))
                                .color(if filled > 34.0 {
                                    Color::WHITE
                                } else {
                                    c.text_base
                                })
                                .absolute(8.0, 4.0),
                        ),
                );
            }
        }
        Line::Sprint { sprint, late } => {
            if let Some(shape) = bar(scale, sprint.starts_at, sprint.ends_at, *late, k) {
                item = item.child(
                    shape.child(
                        text(sprint.name.clone())
                            .font(face(12.0, 500.0))
                            .color(if *late { c.danger.fg } else { c.text_muted })
                            .truncate()
                            .px(10.0),
                    ),
                );
            } else if sprint.starts_at.is_none() || sprint.ends_at.is_none() {
                item = item.child(
                    text(t("No dates yet. Click the sprint name on the left."))
                        .font(face(12.0, 400.0))
                        .color(c.text_faint)
                        .absolute(10.0, 10.0),
                );
            }
        }
        Line::Task(task) => {
            let id = task.id;
            let late = task.status != "done"
                && task
                    .due_date
                    .and_then(day_of)
                    .is_some_and(|day| day < scale.today);
            let (start, due) = s
                .timeline
                .drag
                .filter(|active| active.id == id)
                .map_or((task.start_date, task.due_date), |active| {
                    dates_after(active.start, active.due, active.grab, active.days)
                });
            let mut ranged = false;
            if let (Some(from), Some(end)) = (start, due)
                && from <= end
                && let (Some(shape), Some((_, width))) = (
                    bar(scale, start, due, late, k),
                    bar_metrics(scale, start, due),
                )
            {
                ranged = true;
                let mut shape = shape
                    .key(format!("tl-bar-{id}"))
                    .role("button")
                    .label(task.title.clone())
                    .focusable(true)
                    .press_on_return()
                    .on_press(move |s: &mut App| s.edit_task(id))
                    .on_drag(
                        move |s: &mut App, drag: &mut rune::Drag, tx: &mut rune::Tx| {
                            drag_task(s, id, Grab::Move, drag, tx)
                        },
                    );
                if width > 62.0 {
                    shape = shape.child(
                        text(task.title.clone())
                            .font(face(12.0, 500.0))
                            .color(if late { c.danger.fg } else { c.text_base })
                            .max_w(width - 22.0)
                            .truncate()
                            .absolute(11.0, 5.0),
                    );
                }
                shape = shape
                    .child(resize_handle(id, Grab::Start, 0.0, k))
                    .child(resize_handle(id, Grab::End, width - 8.0, k));
                item = item.child(shape);
            }
            let index = due.or(start).and_then(|at| scale.index(at));
            if !ranged && let Some(index) = index.filter(|index| (0..scale.days).contains(index)) {
                let mark = el()
                    .size(12.0, 12.0)
                    .radius(3.0)
                    .fill(if late {
                        c.danger.fg
                    } else {
                        ui::status_tone(&task.status)
                    })
                    .rotate(std::f32::consts::FRAC_PI_4);
                item = item.child(
                    row()
                        .key(format!("tl-ms-{id}"))
                        .absolute(scale.x(index as f32) + 3.0, 0.0)
                        .h(LOW)
                        .gap(9.0)
                        .center_y()
                        .role("button")
                        .label(task.title.clone())
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut App| s.edit_task(id))
                        .on_drag(
                            move |s: &mut App, drag: &mut rune::Drag, tx: &mut rune::Tx| {
                                drag_task(s, id, Grab::Move, drag, tx)
                            },
                        )
                        .child(mark)
                        .child(
                            text(task.title.clone())
                                .font(face(12.0, 400.0))
                                .color(c.text_muted),
                        ),
                );
            }
        }
    }
    let _ = s;
    item
}

pub fn timeline(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let view = &s.timeline;
    let today = ui::today();
    let weeks = view.zoom.weeks();
    let scale = Scale {
        start: view.zoom.start(today, view.offset),
        days: weeks * 7,
        weeks,
        width: view.width,
        today,
    };
    let all = lines(s, today);
    let mut names = col()
        .w(LEFT)
        .fill(ui::side())
        .border_sides([0.0, 1.0, 0.0, 0.0], c.border_muted)
        .child(
            row()
                .w_full()
                .h(HEAD)
                .px(16.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                .child(ui::eyebrow(
                    if view.grouped {
                        t("Project and task")
                    } else {
                        t("Task")
                    },
                    k,
                )),
        );
    let mut heads = row()
        .w_full()
        .h(HEAD)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted);
    if view.zoom == Zoom::Week {
        for index in 0..scale.days {
            let day = scale.start + Duration::days(index);
            let rest = index % 7 > 4;
            let letter = super::calendar::weekday(day)
                .chars()
                .next()
                .unwrap_or(' ')
                .to_string();
            let mut number = el().size(20.0, 20.0).center().radius(10.0);
            let mut ink = if rest { c.text_faint } else { c.text_muted };
            if day == today {
                number = number.fill(ui::rgb("#e8722a"));
                ink = ui::rgb("#171717");
            }
            heads = heads.child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .h_full()
                    .center()
                    .child(
                        text(letter)
                            .font(face(11.0, 400.0).lh(14.0))
                            .color(c.text_faint),
                    )
                    .child(
                        number.child(
                            text(day.day().to_string())
                                .font(face(12.0, 500.0).lh(16.0))
                                .color(ink),
                        ),
                    ),
            );
        }
    } else {
        for week in 0..weeks {
            let day = scale.start + Duration::days(week * 7);
            let words = if view.zoom != Zoom::Quarter || week % 2 == 0 {
                date_picker::short_day(day)
            } else {
                String::new()
            };
            heads = heads.child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .h_full()
                    .px(8.0)
                    .center_y()
                    .clip_corners([0.0; 4])
                    .border_sides([0.0, 1.0, 0.0, 0.0], c.border_muted)
                    .child(text(words).font(face(12.0, 400.0)).color(c.text_faint)),
            );
        }
    }
    let mut lanes = col()
        .grow(1.0)
        .w(0.0)
        .clip_corners([0.0; 4])
        .on_layout(|s: &mut App, rect| s.timeline.width = rect[2])
        .child(heads);
    if scale.width > 0.0 {
        for week in 0..weeks {
            let monday = scale.x(week as f32 * 7.0);
            lanes = lanes
                .child(
                    el().absolute(scale.x(week as f32 * 7.0 + 5.0), HEAD)
                        .w(scale.x(2.0))
                        .h_full()
                        .fill(c.text_base.alpha(0.025)),
                )
                .child(
                    el().absolute(monday, 0.0)
                        .w(1.0)
                        .h_full()
                        .fill(c.border_muted),
                );
        }
    }
    for line in &all {
        names = names.child(left(s, line, k, layer));
        lanes = lanes.child(lane(s, line, &scale, k));
    }
    let mut grid = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(row().w_full().child(names).child(lanes));
    if all.is_empty() {
        grid = grid.child(el().px(20.0).py(16.0).child(ui::muted(
            t("Nothing here yet. Use Add to put a task or sprint on the timeline."),
            k,
        )));
    }
    let mut page = col()
        .key("page")
        .w_full()
        .h_full()
        .child(row().px(24.0).pt(14.0).child(super::work_tabs(s, k)))
        .child(head(s, scale.start, scale.days, k));
    if view.adding {
        page = page.child(form(s, k, layer));
    }
    page.child(grid)
}

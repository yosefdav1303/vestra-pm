//! Timeline: projects, sprints and dated tasks on a week grid, as the React Timeline page.

use std::collections::HashSet;

use chrono::{Datelike, Duration, NaiveDate};
use rune::{Color, El, TextEdit, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SelectOption, TextInput};
use vestra_core::{Sprint, Task};

use super::calendar::{arrow, face, small};
use crate::i18n::t;
use crate::ui::{self, day_of};
use crate::{App, select};

const OK: &str = "#4fcf8c";
const AMBER: &str = "#edbe5a";
const RED: &str = "#f2716b";
const BLUE: &str = "#6bbfe8";
const LEFT: f32 = 250.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    Week,
    Month,
    Quarter,
}

impl Zoom {
    fn weeks(self) -> i64 {
        match self {
            Zoom::Week => 6,
            Zoom::Month => 12,
            Zoom::Quarter => 24,
        }
    }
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
    pub edit_from: TextEdit,
    pub edit_to: TextEdit,
    pub adding: bool,
    /// The add form makes a sprint instead of a task.
    pub sprint: bool,
    pub title: TextEdit,
    pub project: Option<i64>,
    pub from: TextEdit,
    pub to: TextEdit,
    /// The lanes' width, as layout last reported it.
    pub width: f32,
}

fn stamp(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

impl Default for TimelineView {
    fn default() -> Self {
        let today = ui::today();
        TimelineView {
            offset: 0,
            zoom: Zoom::Month,
            grouped: true,
            milestones: true,
            closed: HashSet::new(),
            editing: None,
            edit_from: TextEdit::new(""),
            edit_to: TextEdit::new(""),
            adding: false,
            sprint: false,
            title: TextEdit::new(""),
            project: None,
            from: TextEdit::new(stamp(today)),
            to: TextEdit::new(stamp(today + Duration::days(13))),
            width: 0.0,
        }
    }
}

pub fn parse_day(words: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(words.trim(), "%Y-%m-%d").ok()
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
        tone: &'static str,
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
    let groups = s
        .store
        .projects
        .iter()
        .map(|project| (Some(project.id), project.name.clone()))
        .chain([(None, t("No project").to_owned())]);
    for (id, name) in groups {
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
            tone: if items.iter().any(|task| overdue(task)) {
                AMBER
            } else if id.is_none() {
                ""
            } else {
                OK
            },
        });
        if shut {
            continue;
        }
        out.extend(own.into_iter().map(sprint_line));
        out.extend(task_lines(&items));
    }
    out
}

fn ink(tone: &str, k: &Kit) -> Color {
    if tone.is_empty() {
        k.c.text_muted
    } else {
        ui::rgb(tone)
    }
}

fn status_tone(status: &str) -> &'static str {
    match status {
        "todo" => BLUE,
        "in_progress" => AMBER,
        "blocked" => RED,
        "done" => OK,
        _ => "",
    }
}

fn add(s: &mut App) {
    let title = s.timeline.title.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let from = parse_day(&s.timeline.from.text);
    let to = parse_day(&s.timeline.to.text);
    let sprint = s.timeline.sprint;
    let valid = match (from, to) {
        (Some(from), Some(to)) => !sprint || to >= from,
        (Some(_), None) => !sprint,
        _ => false,
    };
    if !valid {
        s.store.error = Some(t("Pick valid dates first").to_owned());
        return;
    }
    let project = s.timeline.project;
    let from = from.and_then(ui::noon);
    let to = to.and_then(ui::noon);
    let saved = s.store.write(|connection| {
        if sprint {
            let made = vestra_core::create_sprint(connection, title, String::new(), project)?;
            vestra_core::set_sprint_dates(connection, made.id, from, to).map(|_| ())
        } else {
            let made = vestra_core::create_task(
                connection,
                title,
                String::new(),
                "medium".into(),
                project,
                None,
            )?;
            vestra_core::triage_task(connection, made.id, project, None, None, from).map(|_| ())
        }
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
    let from = parse_day(&s.timeline.edit_from.text).and_then(ui::noon);
    let to = parse_day(&s.timeline.edit_to.text).and_then(ui::noon);
    if s.store
        .write(|connection| vestra_core::set_sprint_dates(connection, id, from, to))
        .is_some()
    {
        s.timeline.editing = None;
    }
}

fn date_input(
    edit: &TextEdit,
    key: &'static str,
    access: fn(&mut App) -> &mut TextEdit,
    k: &Kit,
) -> El {
    el().w(112.0).child(
        TextInput::new(edit)
            .placeholder("YYYY-MM-DD")
            .width(None)
            .on_edit(access)
            .build(k)
            .key(key),
    )
}

fn form(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let view = &s.timeline;
    let kinds = vec![
        SelectOption::new("task", t("Task with a due date")),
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
        .child(date_input(
            &view.from,
            "tl-from",
            |s| &mut s.timeline.from,
            k,
        ));
    if view.sprint {
        line = line.child(date_input(&view.to, "tl-to", |s| &mut s.timeline.to, k));
    }
    line.child(
        Button::new(t("Add"))
            .variant(ButtonVariant::Submit)
            .on_press(add)
            .build(k)
            .key("tl-add-go"),
    )
    .child(
        Button::new(t("Cancel"))
            .variant(ButtonVariant::Outline)
            .on_press(|s: &mut App| s.timeline.adding = false)
            .build(k)
            .key("tl-add-cancel"),
    )
}

fn head(s: &App, start: NaiveDate, days: i64, k: &Kit) -> El {
    let view = &s.timeline;
    let jump = (view.zoom.weeks() as f32 / 3.0).ceil() as i64;
    let last = start + Duration::days(days - 1);
    let label = format!("{} – {}", start.format("%b %Y"), last.format("%b %Y"));
    let mut line = row()
        .w_full()
        .px(20.0)
        .py(14.0)
        .gap(8.0)
        .center_y()
        .child(
            text("Timeline")
                .font(ui::display(22.0, 800.0))
                .color(k.c.text_base),
        )
        .child(text(label).font(face(12.5, 400.0)).color(k.c.text_muted))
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
            small(t("Today"), true, k)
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
        small("Milestone", view.milestones, k)
            .key("tl-milestone")
            .on_press(|s: &mut App| s.timeline.milestones = !s.timeline.milestones),
    )
    .child(
        row()
            .key("tl-add-open")
            .h(26.0)
            .px(10.0)
            .gap(6.0)
            .center()
            .radius(7.0)
            .fill(k.c.text_base)
            .role("button")
            .label(t("Add"))
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut App| s.timeline.adding = !s.timeline.adding)
            .child(icon(&ui::PLUS, 13.0).color(k.c.page))
            .child(text(t("Add")).font(face(11.5, 650.0)).color(k.c.page)),
    )
}

fn name_row(tall: bool, k: &Kit) -> El {
    let mut item = row()
        .w_full()
        .h(if tall { 44.0 } else { 36.0 })
        .pr(14.0)
        .pl(if tall { 14.0 } else { 34.0 })
        .gap(7.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.text_base.alpha(0.09))
        .role("button")
        .focusable(true)
        .press_on_return();
    if tall {
        item = item.fill(k.c.text_base.alpha(0.025));
    }
    item
}

fn left(s: &App, line: &Line, k: &Kit) -> El {
    let c = &k.c;
    match line {
        Line::Project { key, name, .. } => {
            let shut = s.timeline.closed.contains(key);
            let toggle = key.clone();
            name_row(true, k)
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
                .child(
                    text(name.clone())
                        .font(face(13.0, 700.0))
                        .color(c.text_base)
                        .truncate(),
                )
        }
        Line::Sprint { sprint, .. } if s.timeline.editing == Some(sprint.id) => row()
            .key(format!("tl-edit-{}", sprint.id))
            .w_full()
            .h(36.0)
            .px(8.0)
            .gap(4.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], c.text_base.alpha(0.09))
            .child(
                el().grow(1.0).w(0.0).child(
                    TextInput::new(&s.timeline.edit_from)
                        .placeholder("YYYY-MM-DD")
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.timeline.edit_from)
                        .on_submit(|s: &mut App, _| save_dates(s))
                        .build(k)
                        .key("tl-edit-from"),
                ),
            )
            .child(
                el().grow(1.0).w(0.0).child(
                    TextInput::new(&s.timeline.edit_to)
                        .placeholder("YYYY-MM-DD")
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.timeline.edit_to)
                        .on_submit(|s: &mut App, _| save_dates(s))
                        .build(k)
                        .key("tl-edit-to"),
                ),
            )
            .child(small("OK", false, k).key("tl-edit-ok").on_press(save_dates)),
        Line::Sprint { sprint, .. } => {
            let id = sprint.id;
            let (from, to) = (sprint.starts_at, sprint.ends_at);
            let mut item = name_row(false, k)
                .key(format!("tl-name-s{id}"))
                .label(sprint.name.clone())
                .on_press(move |s: &mut App| {
                    let words =
                        |at: Option<i64>| at.and_then(day_of).map(stamp).unwrap_or_default();
                    s.timeline.edit_from = TextEdit::new(words(from));
                    s.timeline.edit_to = TextEdit::new(words(to));
                    s.timeline.editing = Some(id);
                })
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
                        .font(face(11.5, 400.0))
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
                .truncate();
            if task.status == "done" {
                words = words.strike(0, task.title.len(), None);
            }
            name_row(false, k)
                .key(format!("tl-name-t{id}"))
                .label(task.title.clone())
                .on_press(move |s: &mut App| s.edit_task(id))
                .child(icon(&ui::DIAMOND, 13.0).color(c.text_muted))
                .child(words)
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

fn bar(
    scale: &Scale,
    start: Option<i64>,
    end: Option<i64>,
    tone: &str,
    tall: bool,
    k: &Kit,
) -> Option<El> {
    let (from, to) = span(
        start.and_then(|at| scale.index(at)),
        end.and_then(|at| scale.index(at)),
        scale.days,
    )?;
    let color = ink(tone, k);
    Some(
        row()
            .absolute(scale.x(from as f32), if tall { 11.0 } else { 9.0 })
            .w(scale.x((to - from) as f32))
            .h(if tall { 22.0 } else { 18.0 })
            .center_y()
            .clip_rounded(6.0)
            .fill(color.alpha(if tall { 0.26 } else { 0.22 }))
            .border(1.0, color.alpha(0.45)),
    )
}

fn lane(s: &App, line: &Line, scale: &Scale, first: bool, k: &Kit) -> El {
    let c = &k.c;
    let tall = matches!(line, Line::Project { .. });
    let mut item = row()
        .w_full()
        .h(if tall { 44.0 } else { 36.0 })
        .border_sides([0.0, 0.0, 1.0, 0.0], c.text_base.alpha(0.09));
    if tall {
        item = item.fill(c.text_base.alpha(0.025));
    }
    for _ in 0..scale.weeks {
        item = item.child(
            el().grow(1.0)
                .w(0.0)
                .h_full()
                .border_sides([0.0, 1.0, 0.0, 0.0], c.text_base.alpha(0.11)),
        );
    }
    if scale.width <= 0.0 {
        return item;
    }
    let now = (scale.today - scale.start).num_days();
    if (0..scale.days).contains(&now) {
        let at = scale.x(now as f32 + 0.5);
        item = item.child(el().absolute(at, 0.0).w(1.5).h_full().fill(ui::rgb(AMBER)));
        if first {
            item = item.child(
                text(t("Today"))
                    .font(face(10.0, 700.0))
                    .color(ui::rgb(AMBER))
                    .absolute(at + 5.0, 2.0),
            );
        }
    }
    match line {
        Line::Project {
            start,
            end,
            percent,
            tone,
            ..
        } => {
            if let Some(shape) = bar(scale, *start, *end, tone, true, k) {
                let color = ink(tone, k);
                item = item.child(
                    shape
                        .child(
                            el().absolute(0.0, 0.0)
                                .w_frac(*percent as f32 / 100.0)
                                .h_full()
                                .fill(color.alpha(0.35)),
                        )
                        .child(
                            text(format!("{percent}%"))
                                .font(face(11.0, 650.0))
                                .color(c.text_base)
                                .absolute(8.0, 3.0),
                        ),
                );
            }
        }
        Line::Sprint { sprint, late } => {
            let tone = if *late { RED } else { "" };
            if let Some(shape) = bar(scale, sprint.starts_at, sprint.ends_at, tone, false, k) {
                item = item.child(shape);
            } else if sprint.starts_at.is_none() || sprint.ends_at.is_none() {
                item = item.child(
                    text(t("No dates yet. Click the sprint name on the left."))
                        .font(face(11.5, 400.0))
                        .color(c.text_faint)
                        .absolute(10.0, 10.0),
                );
            }
        }
        Line::Task(task) => {
            let id = task.id;
            let tone = status_tone(&task.status);
            if let (Some(from), Some(due)) = (task.start_date, task.due_date)
                && from < due
                && let Some(shape) = bar(scale, Some(from), Some(due), tone, false, k)
            {
                // The bar itself is the obvious click target, not just the milestone diamond.
                item = item.child(
                    shape
                        .key(format!("tl-bar-{id}"))
                        .role("button")
                        .label(task.title.clone())
                        .on_press(move |s: &mut App| s.edit_task(id)),
                );
            }
            let index = task_day(task).and_then(|at| scale.index(at));
            if let Some(index) = index.filter(|index| (0..scale.days).contains(index)) {
                let late = task.status != "done"
                    && task
                        .due_date
                        .and_then(day_of)
                        .is_some_and(|day| day < scale.today);
                let mut mark = el()
                    .size(13.0, 13.0)
                    .radius(2.0)
                    .fill(if tone.is_empty() {
                        c.text_base
                    } else {
                        ui::rgb(tone)
                    })
                    .rotate(std::f32::consts::FRAC_PI_4);
                if late {
                    mark = mark.border(2.0, ui::rgb(RED));
                }
                item = item.child(
                    row()
                        .key(format!("tl-ms-{id}"))
                        .absolute(scale.x(index as f32) + 3.0, 0.0)
                        .h(36.0)
                        .gap(9.0)
                        .center_y()
                        .role("button")
                        .label(task.title.clone())
                        .on_press(move |s: &mut App| s.edit_task(id))
                        .child(mark)
                        .child(
                            text(task.title.clone())
                                .font(face(11.5, 400.0))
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
        start: range_start(today, view.offset),
        days: weeks * 7,
        weeks,
        width: view.width,
        today,
    };
    let all = lines(s, today);
    let mut names = col()
        .w(LEFT)
        .border_sides([0.0, 1.0, 0.0, 0.0], c.border_muted)
        .child(
            el().w_full()
                .h(34.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted),
        );
    let mut heads = row()
        .w_full()
        .h(34.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted);
    for week in 0..weeks {
        let day = scale.start + Duration::days(week * 7);
        let words = if view.zoom != Zoom::Quarter || week % 2 == 0 {
            day.format("%-d %b").to_string()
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
                .child(text(words).font(face(11.5, 400.0)).color(c.text_faint)),
        );
    }
    let mut lanes = col()
        .grow(1.0)
        .w(0.0)
        .clip_corners([0.0; 4])
        .on_layout(|s: &mut App, rect| s.timeline.width = rect[2])
        .child(heads);
    for (index, line) in all.iter().enumerate() {
        names = names.child(left(s, line, k));
        lanes = lanes.child(lane(s, line, &scale, index == 0, k));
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

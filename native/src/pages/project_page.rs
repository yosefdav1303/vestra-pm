//! One project's page: overview, tasks, files, notes, board and timeline, as the React
//! project workspace.

use chrono::NaiveDate;
use rune::{Color, El, Icon, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SelectOption, TextInput};
use vestra_core::{Project, Task};

use super::calendar::face;
use crate::i18n::t;
use crate::ui::{self, Finish, day_of};
use crate::{App, Page, select};

const AMBER: &str = "#edbe5a";
const RED: &str = "#f2716b";
const COLORS: [&str; 5] = ["#5b9dff", "#ef6b6b", "#5fd08f", "#e5b454", "#b48cff"];
const STATUS: [(&str, &str); 4] = [
    ("planned", "Planned"),
    ("active", "Active"),
    ("paused", "On hold"),
    ("done", "Done"),
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Overview,
    Tasks,
    Files,
    Notes,
    Board,
    Timeline,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Open,
    Done,
    Late,
}

#[derive(Default)]
pub struct Workspace {
    pub weekly: bool,
    pub previous_week: bool,
    pub(super) digest: std::cell::RefCell<Option<super::weekly::Digest>>,
    pub tab: Tab,
    pub filter: Filter,
    pub name: TextEdit,
    pub description: TextEdit,
    pub title: TextEdit,
    pub due: rune_kit::DateFieldState,
    pub confirm: bool,
}

/// Whole days from `today` to `target`; negative once the target has passed.
pub fn days_left(target: Option<NaiveDate>, today: NaiveDate) -> Option<i64> {
    target.map(|day| (day - today).num_days())
}

pub fn percent(done: usize, total: usize) -> usize {
    if total == 0 {
        0
    } else {
        (done as f32 / total as f32 * 100.0).round() as usize
    }
}

/// Where a bar starts and how wide it is, as shares of a track that covers at least 14 days.
pub fn track(start: NaiveDate, end: NaiveDate, from: NaiveDate, to: NaiveDate) -> (f32, f32) {
    let span = ((to - from).num_days() + 1).max(14) as f32;
    let left = (start - from).num_days() as f32 / span;
    let width = (((end - start).num_days() + 1) as f32 / span).max(0.015);
    (left, width.min(1.0 - left))
}

pub fn open_project(s: &mut App, id: i64, tab: Tab) {
    let Some(project) = s.store.projects.iter().find(|project| project.id == id) else {
        return;
    };
    s.projects.page = Workspace {
        tab,
        name: TextEdit::new(project.name.clone()),
        description: TextEdit::new(project.description.clone()),
        ..Workspace::default()
    };
    s.projects.open = Some(id);
    s.scrum.project = Some(Some(id));
    s.page = Page::Projects;
}

fn current(s: &App) -> Option<&Project> {
    let id = s.projects.open?;
    s.store.projects.iter().find(|project| project.id == id)
}

/// Writes the name and description when they differ; an empty name goes back to the saved one.
fn save(s: &mut App, color: Option<String>) {
    let Some(project) = current(s) else { return };
    let id = project.id;
    let name = s.projects.page.name.text.trim().to_owned();
    let description = s.projects.page.description.text.trim().to_owned();
    if name.is_empty() {
        s.projects.page.name = TextEdit::new(project.name.clone());
        return;
    }
    if color.is_none() && name == project.name && description == project.description {
        return;
    }
    s.store
        .write(|connection| vestra_core::update_project(connection, id, name, description, color));
}

pub fn close_project(s: &mut App) {
    save(s, None);
    s.projects.open = None;
    s.scrum.project = None;
}

pub(super) fn go(s: &mut App, tab: Tab) {
    save(s, None);
    s.projects.page.weekly = false;
    s.projects.page.digest.take();
    s.projects.page.tab = tab;
}

fn add_task(s: &mut App) {
    let Some(id) = s.projects.open else { return };
    let title = s.projects.page.title.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let due = super::date_picker::selected(&s.projects.page.due).and_then(ui::noon);
    let made = s.store.write(|db| {
        let tx = db.transaction().map_err(|error| error.to_string())?;
        super::planning::insert_task(&tx, &title, Some(id), due)?;
        tx.commit().map_err(|error| error.to_string())
    });
    if made.is_some() {
        s.projects.page.title = TextEdit::new("");
        s.projects.page.due = Default::default();
    }
}

pub(super) struct Sums<'a> {
    pub(super) items: Vec<&'a Task>,
    pub(super) open: Vec<&'a Task>,
    pub(super) done: Vec<&'a Task>,
    pub(super) late: Vec<&'a Task>,
    pub(super) target: Option<NaiveDate>,
}

pub(super) fn due(task: &Task) -> Option<NaiveDate> {
    task.due_date.and_then(day_of)
}

fn sums(s: &App, id: i64) -> Sums<'_> {
    let today = ui::today();
    let items: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.project_id == Some(id) && task.status != "cancelled")
        .collect();
    let mut open: Vec<&Task> = items
        .iter()
        .filter(|task| task.status != "done")
        .copied()
        .collect();
    open.sort_by_key(|task| task.due_date.unwrap_or(i64::MAX));
    let mut done: Vec<&Task> = items
        .iter()
        .filter(|task| task.status == "done")
        .copied()
        .collect();
    done.sort_by_key(|task| std::cmp::Reverse(task.updated_at));
    let late = open
        .iter()
        .filter(|task| due(task).is_some_and(|day| day < today))
        .copied()
        .collect();
    Sums {
        target: items.iter().filter_map(|task| due(task)).max(),
        items,
        open,
        done,
        late,
    }
}

fn ago(at: i64) -> String {
    let seconds = (chrono::Utc::now().timestamp() - at).max(0);
    match seconds {
        0..=59 => t("just now").to_owned(),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

pub(super) fn panel(k: &Kit) -> El {
    ui::card(k).w_full().px(16.0).py(14.0).gap(8.0)
}

pub(super) fn note(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(12.0, 400.0))
        .color(k.c.text_muted)
        .wrap()
}

fn link(words: &str, k: &Kit) -> El {
    // Bare text never enters the hit-test tree, so a press on it went nowhere:
    // the link needs a real layout box around the label.
    row()
        .min_h(24.0)
        .px(4.0)
        .center_y()
        .radius(6.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(words.to_owned())
                .font(face(12.0, 500.0))
                .color(k.c.text_muted),
        )
}

pub(super) fn tick(task: &Task, k: &Kit) -> El {
    let id = task.id;
    let mut tick = el()
        .size(15.0, 15.0)
        .radius(4.0)
        .center()
        .border(1.5, k.c.text_base.alpha(if ui::theme().light { 0.5 } else { 0.38 }));
    if task.status == "done" {
        tick = tick
            .fill(k.c.text_base)
            .border(1.5, k.c.text_base)
            .child(icon(&ui::CHECK, 11.0).color(k.c.page));
    }
    ui::press_box(tick, task.status == "done", 15.0)
        .label(format!("{} {}", t("Done"), task.title))
        .on_press(move |s: &mut App| s.toggle_done(id))
}

pub(super) fn due_chip(task: &Task, k: &Kit) -> El {
    let Some(day) = due(task) else {
        return text("–").font(face(12.0, 400.0)).color(k.c.text_faint);
    };
    let today = ui::today();
    let (words, ink) = if task.status == "done" {
        (super::date_picker::short_day(day), k.c.text_muted)
    } else if day < today {
        (
            match (today - day).num_days() {
                1 => t("1 day late").to_owned(),
                days => format!("{days} {}", t("days late")),
            },
            ui::rgb(RED),
        )
    } else if day == today {
        (t("today").to_owned(), ui::rgb(AMBER))
    } else {
        (super::date_picker::short_day(day), k.c.text_muted)
    };
    text(words).font(face(12.0, 500.0)).color(ink)
}

fn task_line(task: &Task, k: &Kit) -> El {
    let id = task.id;
    let done = task.status == "done";
    row()
        .key(format!("pw-task-{id}"))
        .w_full()
        .h(30.0)
        .gap(10.0)
        .center_y()
        .child(tick(task, k))
        .child(
            el().grow(1.0).w(0.0).child(
                text(task.title.clone())
                    .font(face(13.0, 500.0))
                    .color(if done { k.c.text_muted } else { k.c.text_base })
                    .truncate()
                    .on_press(move |s: &mut App| s.edit_task(id)),
            ),
        )
        .child(due_chip(task, k))
}

pub(super) fn add_row(s: &App, key: &'static str, k: &Kit, layer: &mut Vec<El>) -> El {
    row()
        .key(key)
        .w_full()
        .pt(6.0)
        .gap(8.0)
        .center_y()
        .child(icon(&ui::PLUS, 14.0).color(k.c.text_muted))
        .child(
            el().grow(1.0).w(0.0).child(
                TextInput::new(&s.projects.page.title)
                    .placeholder(t("Add a task, press Enter…"))
                    .plain()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.projects.page.title)
                    .on_submit(|s: &mut App, _: &mut Tx| add_task(s))
                    .build(k),
            ),
        )
        .child(el().w(156.).child(super::date_picker::field(
            &s.projects.page.due,
            "project-due",
            t("Due date"),
            super::date_picker::Style::Optional,
            |s| &mut s.projects.page.due,
            k,
            layer,
        )))
        .child(
            super::parts::btn(None, t("Add"), super::parts::Look::Outline, false, k)
                .on_press(add_task),
        )
}

fn kpi(name: &str, value: String, ink: Color, below: El, k: &Kit) -> El {
    ui::card(k)
        .grow(1.0)
        .w(0.0)
        .px(16.0)
        .py(14.0)
        .gap(4.0)
        .child(
            text(name.to_owned())
                .font(face(13.0, 400.0))
                .color(k.c.text_muted),
        )
        .child(text(value).font(ui::display(24.0, 500.0)).color(ink))
        .child(below)
}

fn files_card(s: &App, project: &Project, k: &Kit) -> El {
    let id = project.id;
    let mut card = panel(k).child(ui::eyebrow(t("Files"), k));
    let list: Vec<_> = s
        .store
        .files
        .iter()
        .filter(|file| file.project_id == Some(id))
        .collect();
    if list.is_empty() {
        card = card.child(note(t("No files in this project."), k).key("pw-files-empty"));
    }
    for file in list {
        let path = file.relative_path.clone();
        let linked = file.is_linked();
        card = card.child(
            row()
                .key(format!("pw-file-{}", file.id))
                .w_full()
                .min_h(if linked { 42.0 } else { 30.0 })
                .py(4.0)
                .gap(10.0)
                .center_y()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(file.name.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| super::files::open_file(s, &path, false))
                .child(icon(if linked { &ui::LINK } else { &ui::PAPERCLIP }, 14.0).color(k.c.text_muted))
                .child(
                    el().grow(1.0).w(0.0).child(
                        col().w_full().gap(1.0)
                            .child(
                                text(file.name.clone())
                                    .font(face(13.0, 500.0))
                                    .color(k.c.text_base)
                                    .truncate(),
                            )
                            .children(linked.then(|| {
                                text(file.location.clone())
                                    .font(face(12.0, 400.0))
                                    .color(k.c.text_faint)
                                    .truncate()
                            })),
                    ),
                )
                .child(
                    text(ago(file.updated_at))
                        .font(face(12.0, 400.0))
                        .color(k.c.text_faint),
                ),
        );
    }
    card.child(
        row().key("pw-files-actions").gap(10.0).center_y()
            .child(
                link(t("Attach files"), k)
                    .key("pw-files-attach")
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                        super::files_actions::link_files(s, tx, Some(id))
                    }),
            )
            .child(
                link(t("Open Files"), k)
                    .key("pw-files-open")
                    .on_press(|s: &mut App| s.page = Page::Files),
            ),
    )
}

pub(super) fn notes_list(s: &App, id: i64, limit: usize, k: &Kit) -> Vec<El> {
    let pages: Vec<_> = s
        .store
        .notes
        .iter()
        .filter(|note| note.project_id == Some(id) && note.folder != "Archive")
        .take(limit)
        .collect();
    if pages.is_empty() {
        return vec![note(t("No notes in this project."), k)];
    }
    pages
        .into_iter()
        .map(|page| {
            let note = page.id;
            row()
                .key(format!("pw-note-{note}"))
                .w_full()
                .h(30.0)
                .gap(10.0)
                .center_y()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(page.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    super::open_note(s, note);
                    s.page = Page::Notes;
                })
                .child(icon(&ui::NOTES, 14.0).color(k.c.text_muted))
                .child(
                    el().grow(1.0).w(0.0).child(
                        text(page.title.clone())
                            .font(face(13.0, 500.0))
                            .color(k.c.text_base)
                            .truncate(),
                    ),
                )
                .child(
                    text(ago(page.updated_at))
                        .font(face(12.0, 400.0))
                        .color(k.c.text_faint),
                )
        })
        .collect()
}

fn overview(s: &App, project: &Project, sum: &Sums, k: &Kit, layer: &mut Vec<El>) -> El {
    if s.projects.page.weekly {
        return super::weekly::view(s, project.id, sum, k);
    }
    let c = &k.c;
    let today = ui::today();
    let share = percent(sum.done.len(), sum.items.len());
    let dim = |words: String| text(words).font(face(12.0, 400.0)).color(c.text_faint);
    let left = days_left(sum.target, today);
    let kpis = row()
        .w_full()
        .gap(12.0)
        .child(kpi(
            t("Progress"),
            format!("{share}%"),
            c.text_base,
            ui::bar(sum.done.len(), sum.items.len(), k),
            k,
        ))
        .child(kpi(
            t("Open tasks"),
            sum.open.len().to_string(),
            c.text_base,
            dim(format!(
                "{} / {} {}",
                sum.done.len(),
                sum.items.len(),
                t("done")
            )),
            k,
        ))
        .child(kpi(
            t("Overdue"),
            sum.late.len().to_string(),
            if sum.late.is_empty() {
                c.text_base
            } else {
                ui::rgb(RED)
            },
            dim(sum.late.first().map_or_else(
                || t("Nothing overdue").to_owned(),
                |task| task.title.clone(),
            ))
            .truncate(),
            k,
        ))
        .child(kpi(
            if left.is_some_and(|days| days < 0) {
                t("Days past target")
            } else {
                t("Days left")
            },
            left.map_or_else(|| "–".to_owned(), |days| days.abs().to_string()),
            c.text_base,
            dim(sum.target.map_or_else(
                || t("No due dates yet").to_owned(),
                |day| format!("{} {}", t("Target"), super::date_picker::short_day(day)),
            )),
            k,
        ));
    let mut next = panel(k).child(
        row()
            .w_full()
            .center_y()
            .child(ui::eyebrow(t("Next up"), k))
            .child(el().grow(1.0))
            .child(
                link(t("All tasks"), k)
                    .key("pw-all-tasks")
                    .on_press(|s: &mut App| go(s, Tab::Tasks)),
            ),
    );
    if sum.open.is_empty() {
        next = next.child(note(t("No open tasks."), k));
    }
    for task in sum.open.iter().take(5) {
        next = next.child(task_line(task, k));
    }
    next = next.child(add_row(s, "pw-add", k, layer));
    let mut marks = panel(k).child(ui::eyebrow(t("Milestones"), k));
    let mut dated: Vec<&&Task> = sum
        .items
        .iter()
        .filter(|task| task.due_date.is_some())
        .collect();
    dated.sort_by_key(|task| task.due_date);
    if dated.is_empty() {
        marks = marks.child(note(
            t("Tasks with a due date in this project show up as milestones."),
            k,
        ));
    }
    for task in dated.into_iter().take(5) {
        marks = marks.child(task_line(task, k).key(format!("pw-mark-{}", task.id)));
    }
    let pages = panel(k)
        .child(
            row()
                .w_full()
                .center_y()
                .child(ui::eyebrow("Notes", k))
                .child(el().grow(1.0))
                .child(
                    link(t("All notes"), k)
                        .key("pw-all-notes")
                        .on_press(|s: &mut App| go(s, Tab::Notes)),
                ),
        )
        .children(notes_list(s, project.id, 4, k));
    let mut activity = panel(k).child(ui::eyebrow(t("Activity"), k));
    let mut recent = sum.items.clone();
    recent.sort_by_key(|task| std::cmp::Reverse(task.updated_at));
    if recent.is_empty() {
        activity = activity.child(note(t("No activity yet."), k));
    }
    for task in recent.into_iter().take(4) {
        activity = activity.child(note(
            &format!(
                "{} · {} · {}",
                ago(task.updated_at),
                task.title,
                t(ui::status_label(&task.status))
            ),
            k,
        ));
    }
    col()
        .w_full()
        .gap(12.0)
        .child(
            row().w_full().center_y().child(
                super::parts::btn(
                    Some(&ui::CALENDAR_CHECK),
                    t("Weekly digest"),
                    super::parts::Look::Outline,
                    false,
                    k,
                )
                .key("weekly-open")
                .on_press(|s: &mut App| s.projects.page.weekly = true),
            ),
        )
        .child(kpis)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(col().grow(1.25).w(0.0).gap(12.0).child(next).child(marks))
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(12.0)
                        .child(files_card(s, project, k))
                        .child(pages)
                        .child(activity),
                ),
        )
}

fn head(s: &App, project: &Project, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let square = |glyph: &'static Icon, label: &str| {
        el().size(28.0, 28.0)
            .center()
            .radius(7.0)
            .raised(k)
            .role("button")
            .label(label.to_owned())
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 15.0).color(c.text_muted))
    };
    let mut swatches = row().gap(6.0).center_y();
    for color in COLORS {
        let on = project.color == color;
        swatches = swatches.child(
            el().key(color)
                .size(18.0, 18.0)
                .center()
                .radius(9.0)
                .border(2.0, if on { c.text_base } else { Color::TRANSPARENT })
                .role("button")
                .label(format!("{} {color}", t("Project color")))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| save(s, Some(color.to_owned())))
                .child(el().size(12.0, 12.0).radius(6.0).fill(ui::solid(ui::project_tone(project.id, color)))),
        );
    }
    let options = STATUS
        .iter()
        .map(|(key, name)| SelectOption::new(*key, t(name)))
        .collect();
    let id = project.id;
    let archive = if s.projects.page.confirm {
        super::parts::btn(None, t("Archive?"), super::parts::Look::Outline, false, k)
            .on_press(move |s: &mut App| {
                if s.store
                    .write(|connection| vestra_core::archive_project(connection, id))
                    .is_some()
                {
                    s.projects.open = None;
                    s.scrum.project = None;
                }
            })
            .on_focus_change(|s: &mut App, focused, _| {
                if !focused {
                    s.projects.page.confirm = false;
                }
            })
            .key("pw-archive")
    } else {
        square(&ui::ARCHIVE, t("Archive project"))
            .key("pw-archive")
            .on_press(|s: &mut App| s.projects.page.confirm = true)
    };
    row()
        .key("pw-head")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            square(&ui::ARROW_LEFT, t("Back to projects"))
                .key("pw-back")
                .on_press(close_project),
        )
        .child(ui::project_tile(project, 40.0))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .child(
                    TextInput::new(&s.projects.page.name)
                        .plain()
                        .width(None)
                        .text_style(ui::display(24.0, 500.0).lh(30.0))
                        .on_edit(|s: &mut App| &mut s.projects.page.name)
                        .on_submit(|s: &mut App, _: &mut Tx| save(s, None))
                        .build(k)
                        .key("pw-name"),
                )
                .child(
                    TextInput::new(&s.projects.page.description)
                        .placeholder(t("Add a short description"))
                        .plain()
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.projects.page.description)
                        .on_submit(|s: &mut App, _: &mut Tx| save(s, None))
                        .build(k)
                        .key("pw-description"),
                ),
        )
        .child(swatches)
        .child(
            select(
                s,
                "pw-status",
                options,
                Some(project.status.as_str()),
                move |s, value| {
                    let status = value.to_owned();
                    s.store.write(|connection| {
                        vestra_core::set_project_status(connection, id, status)
                    });
                },
            )
            .build(k, layer),
        )
        .child(
            super::parts::btn(None, t("Add task"), super::parts::Look::Primary, false, k)
                .on_press(|s: &mut App| go(s, Tab::Tasks))
                .key("pw-add-task"),
        )
        .child(archive)
}

fn tabs(s: &App, sum: &Sums, files: usize, notes: usize, k: &Kit) -> El {
    let c = &k.c;
    let mut line = row()
        .key("pw-tabs")
        .w_full()
        .gap(2.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted);
    for (id, label, glyph) in [
        (Tab::Overview, t("Overview").to_owned(), &ui::GRID),
        (
            Tab::Tasks,
            format!("Tasks · {}", sum.items.len()),
            &ui::SQUARE_CHECK,
        ),
        (
            Tab::Files,
            format!("{} · {files}", t("Files")),
            &ui::PAPERCLIP,
        ),
        (Tab::Notes, format!("Notes · {notes}"), &ui::NOTES),
        (Tab::Board, t("Board").to_owned(), &ui::KANBAN),
        (Tab::Timeline, "Timeline".to_owned(), &ui::TIMELINE),
    ] {
        let on = s.projects.page.tab == id;
        let ink = if on { c.text_base } else { c.text_muted };
        line = line.child(
            row()
                .key(label.clone())
                .h(32.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .border_sides(
                    [0.0, 0.0, 2.0, 0.0],
                    if on { c.text_base } else { Color::TRANSPARENT },
                )
                .role("tab")
                .label(label.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| go(s, id))
                .child(icon(glyph, 14.0).color(ink))
                .child(text(label).font(face(13.0, 500.0)).color(ink)),
        );
    }
    line
}

pub fn project_page(s: &App, project: &Project, k: &Kit, layer: &mut Vec<El>) -> El {
    let id = project.id;
    let sum = sums(s, id);
    let files = s
        .store
        .files
        .iter()
        .filter(|file| file.project_id == Some(id))
        .count();
    let notes = s
        .store
        .notes
        .iter()
        .filter(|note| note.project_id == Some(id) && note.folder != "Archive")
        .count();
    let tab = s.projects.page.tab;
    let work = matches!(tab, Tab::Tasks | Tab::Board);
    let mut tabs = tabs(s, &sum, files, notes, k);
    if work {
        let place = super::task_excel::Place::Project(id);
        tabs = tabs
            .child(el().grow(1.0))
            .child(el().pb(4.0).child(super::task_excel::button(s, k, layer, place)));
    }
    let body = match tab {
        Tab::Overview => overview(s, project, &sum, k, layer),
        Tab::Tasks => super::project_tabs::tasks_tab(s, &sum, k, layer),
        Tab::Files => files_card(s, project, k),
        Tab::Notes => super::project_tabs::notes_tab(s, id, k),
        Tab::Board => super::scrum::board(s, &sum.items, k),
        Tab::Timeline => super::project_tabs::timeline_tab(&sum, k),
    };
    let body = if tab == Tab::Board {
        body
    } else {
        col()
            .key(if s.projects.page.weekly {
                "weekly-body"
            } else {
                "pw-body"
            })
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .pb(16.0)
            .child(body)
            .scroll(rune::ScrollSpec::default())
    };
    col()
        .key(format!("project-page-{id}"))
        .w_full()
        .h_full()
        .px(28.0)
        .py(22.0)
        .gap(14.0)
        .child(head(s, project, k, layer))
        .child(tabs)
        .children(work.then(|| super::task_excel::notice(s, k)).flatten())
        .child(body)
}

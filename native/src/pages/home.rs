//! Home: the day at a glance, laid out as the desktop app's overview.

use chrono::{Local, Timelike};
use rune::{El, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::home_widgets as widgets;
use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::illus::{self, Shape};
use crate::ui::{self, day_of, is_open};
use crate::{App, Page};

fn greeting() -> &'static str {
    match Local::now().hour() {
        0..=10 => t("Good morning"),
        11..=18 => t("Good afternoon"),
        _ => t("Good evening"),
    }
}

fn short_ago(at: i64) -> String {
    let minutes = (Local::now().timestamp() - at).max(0) / 60;
    if (1440..2880).contains(&minutes) {
        t("yesterday").to_owned()
    } else {
        super::parts::ago(at)
    }
}

fn title(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(ui::display(16.0, 500.0))
        .color(k.c.text_base)
}

fn panel(k: &Kit) -> El {
    ui::card(k).w_full().padding(16.0)
}

fn words(message: &str, k: &Kit) -> El {
    text(message.to_owned())
        .font(face(13.0, 400.0).lh(18.0))
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

/// A quiet word that opens a page.
fn link(words: &str, page: Page, key: &'static str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(13.0, 400.0).lh(20.0))
        .color(k.c.text_muted)
        .role("link")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .key(key)
        .on_press(move |s: &mut App| match page {
            Page::Assistant => super::bot_view::enter(s, true),
            _ => s.page = page,
        })
}

fn hours(minutes: i64) -> String {
    let h = t("h");
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (whole, 0) => format!("{whole}{h}"),
        (whole, m) => format!("{whole}{h} {m}m"),
    }
}

/// Minutes of the working day still open: up to 18:00, less the focus blocks planned in it.
fn free_until_six(now: i64, end: i64, blocks: &[(i64, i64)]) -> i64 {
    let mut left = (end - now).max(0);
    for &(start, stop) in blocks {
        left -= (stop.min(end) - start.max(now)).max(0);
    }
    left.max(0) / 60
}

fn capture(s: &mut App, _: &mut Tx) {
    let mut words = s.new_task.text.trim().to_owned();
    // A typed prefix picks the kind, as in the desktop app.
    for (prefix, kind) in [
        ("/task ", 0),
        ("/note ", 1),
        ("/remind ", 2),
        ("/ingat ", 2),
    ] {
        if let Some(rest) = words.strip_prefix(prefix) {
            (words, s.capture_kind) = (rest.trim().to_owned(), kind);
            break;
        }
    }
    if words.is_empty() {
        return;
    }
    if s.capture_kind == 2 {
        let at = super::notch::moment_in(&words);
        super::notch::add_reminder_at(s, words, at);
        clear_capture(s);
        return;
    }
    if s.capture_kind == 1 {
        if super::new_note(s, &words, "Inbox", "", "") {
            clear_capture(s);
        }
        return;
    }
    let made = s.store.write(|connection| {
        vestra_core::create_task(
            connection,
            words,
            String::new(),
            "medium".into(),
            None,
            None,
        )
    });
    if made.is_some() {
        clear_capture(s);
    }
}

/// Empties the capture box but keeps its keyboard focus, so the next thought types straight
/// in — a fresh TextEdit is unfocused, which used to force a click after every capture.
fn clear_capture(s: &mut App) {
    s.new_task = rune::TextEdit::new("");
    s.new_task.focused = true;
}

const PROJECT: f32 = 148.0;
const PRIORITY: f32 = 84.0;
const DUE: f32 = 88.0;
const ACT: f32 = 96.0;

/// One row of "Your tasks". `timing` is the running timer when it runs for this task.
fn task_line(s: &App, task: &Task, timing: Option<&str>, wide: bool, first: bool, k: &Kit) -> El {
    let c = &k.c;
    let id = task.id;
    let done = task.status == "done";
    let now = ui::today();
    let day = task.due_date.and_then(day_of);
    let late = !done && day.is_some_and(|day| day < now);
    let name = text(task.title.clone())
        .font(face(14.0, 500.0).lh(20.0))
        .color(if done { c.text_faint } else { c.text_base })
        .truncate()
        .grow(1.0)
        .w(0.0)
        .key(format!("home-open-{id}"))
        .role("button")
        .label(task.title.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| s.edit_task(id));
    let mut line = ui::line(first, 40.0, k)
        .key(format!("home-task-{id}"))
        .child(
            ui::tick(done, k)
                .label(task.title.clone())
                .key(format!("home-check-{id}"))
                .on_press(move |s: &mut App| s.toggle_done(id)),
        )
        .child(if done {
            name.strike(0, task.title.len(), None)
        } else {
            name
        });
    if wide {
        let mut cell = row().w(PROJECT).gap(8.0).center_y();
        let project = s
            .store
            .projects
            .iter()
            .find(|project| Some(project.id) == task.project_id);
        cell = cell.child(ui::task_tile(project, 18.0)).child(
            text(project.map_or(t("No project"), |project| project.name.as_str()).to_owned())
                .font(face(13.0, 400.0))
                .color(if project.is_some() {
                    c.text_muted
                } else {
                    c.text_faint
                })
                .truncate()
                .grow(1.0)
                .w(0.0),
        );
        line = line.child(cell);
    }
    let due = match day {
        Some(_) if late => {
            let days = day.map_or(0, |day| (now - day).num_days());
            if days == 1 {
                t("1 day late").to_owned()
            } else {
                format!("{days} {}", t("days late"))
            }
        }
        Some(day) if day == now => task
            .due_date
            .map(super::calendar::clock)
            .unwrap_or_default(),
        Some(day) => super::date_picker::short_day(day),
        None => String::new(),
    };
    line = line
        .child(
            row().w(PRIORITY).child(ui::pill(
                ui::priority_label(&task.priority),
                ui::priority_tone(&task.priority),
                k,
            )),
        )
        .child(
            text(due)
                .font(face(13.0, if late { 500.0 } else { 400.0 }))
                .color(if late { c.danger.fg } else { c.text_muted })
                .w(DUE),
        );
    let act = if let Some(timing) = timing {
        ui::pill_with(
            Some(&ui::TIMER),
            timing.to_owned(),
            Some(ui::rgb("#ff9f5a")),
            k,
        )
        .key(format!("home-timing-{id}"))
    } else if done {
        el()
    } else if late {
        btn(None, t("Reschedule"), Look::Outline, true, k)
            .key(format!("home-move-{id}"))
            .on_press(move |s: &mut App| super::planning::reschedule(s, id, ui::today()))
    } else {
        btn(None, t("Focus"), Look::Outline, true, k)
            .key(format!("home-focus-{id}"))
            .label(format!("{}: {}", t("Start focus"), task.title))
            .on_press(move |s: &mut App| super::planning::focus(s, id))
    };
    line.child(row().w(ACT).child(spacer()).child(act))
}

/// The box above the list: a task, or `/note` and `/remind` for the other two.
fn capture_box(s: &App, wide: bool, k: &Kit) -> El {
    let c = &k.c;
    let kinds = ["/task", "/note", "/remind"];
    let kind = usize::from(s.capture_kind).min(kinds.len() - 1);
    let field = row()
        .grow(1.0)
        .w(0.0)
        .max_w(360.0)
        .h(32.0)
        .pl(10.0)
        .pr(5.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .fill(ui::sunk(k))
        .border(1.0, c.border_muted)
        .child(icon(&ui::PLUS, 15.0).color(c.text_muted))
        .child(
            row().grow(1.0).w(0.0).child(
                TextInput::new(&s.new_task)
                    .plain()
                    .placeholder(if wide {
                        t("Add a task, note or reminder")
                    } else {
                        t("Add a task")
                    })
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.new_task)
                    .on_submit(capture)
                    .build(k)
                    .key("home-capture"),
            ),
        )
        .child(
            ui::cap(kinds[kind], k)
                .hover_fill(c.layer_02)
                .role("button")
                .label(format!("{}: {}", t("Add as"), kinds[kind]))
                .focusable(true)
                .press_on_return()
                .key("home-kind")
                .on_press(move |s: &mut App| s.capture_kind = ((kind + 1) % kinds.len()) as u8),
        );
    if !wide {
        return field;
    }
    field.child(
            ui::cap("Enter", k)
                .hover_fill(c.layer_02)
                .role("button")
                .label(t("Add capture"))
                .focusable(true)
                .press_on_return()
                .key("home-add")
                .on_press_tx(capture),
    )
}

struct Recent {
    at: i64,
    name: String,
    about: String,
    shape: Shape,
    tone: u32,
    open: Open,
}

#[derive(Clone, Copy)]
enum Open {
    Note(i64),
    Canvas(i64),
    Files,
}

/// The pages, canvases and files touched last, newest first.
fn recent(s: &App) -> Vec<Recent> {
    let tone_of = |project: Option<i64>, other: u32| {
        s.store
            .projects
            .iter()
            .find(|item| Some(item.id) == project)
            .map_or(other, |item| ui::project_tone(item.id, &item.color))
    };
    let mut found: Vec<Recent> = s
        .store
        .notes
        .iter()
        .filter(|note| note.folder != super::ARCHIVE_FOLDER && note.deleted_at.is_none())
        .map(|note| Recent {
            at: note.updated_at,
            name: if note.title.is_empty() {
                t("Untitled").to_owned()
            } else {
                note.title.clone()
            },
            about: format!("{} {}", t("Edited"), short_ago(note.updated_at)),
            shape: if matches!(note.folder.as_str(), "Decision" | "Decisions") {
                Shape::Card
            } else {
                Shape::Sheets
            },
            tone: tone_of(note.project_id, ui::folder_mark(&note.folder).1),
            open: Open::Note(note.id),
        })
        .collect();
    if let Some(newest) = s.store.files.iter().map(|file| file.updated_at).max() {
        let count = s.store.files.len();
        found.push(Recent {
            at: newest,
            name: t("Files").to_owned(),
            about: format!(
                "{count} {}",
                if count == 1 { t("file") } else { t("files") }
            ),
            shape: Shape::Drawer,
            tone: ui::tone(3),
            open: Open::Files,
        });
    }
    if let Some(board) = s.store.canvases.iter().filter(|board| board.items > 0).last() {
        found.push(Recent {
            at: 0,
            name: board.name.clone(),
            about: "Canvas".to_owned(),
            shape: Shape::Board,
            tone: ui::tone(0),
            open: Open::Canvas(board.id),
        });
    }
    found.sort_by_key(|item| std::cmp::Reverse(item.at));
    found
}

fn recent_card(item: Recent, index: usize, k: &Kit) -> El {
    let open = item.open;
    ui::bezel(k)
        .key(format!("home-recent-{index}"))
        .grow(1.0)
        .w(0.0)
        .hover_border(k.c.border_strong)
        .role("button")
        .label(item.name.clone())
        .focusable(true)
        .press_on_return()
        .child(illus::stage(item.shape, item.tone, 124.0, k))
        .child(
            col()
                .w_full()
                .px(8.0)
                .pt(8.0)
                .pb(5.0)
                .child(
                    text(item.name)
                        .font(face(13.0, 500.0).lh(18.0))
                        .color(k.c.text_base)
                        .truncate()
                        .w_full(),
                )
                .child(
                    text(item.about)
                        .font(face(12.0, 400.0).lh(17.0))
                        .color(k.c.text_faint)
                        .truncate()
                        .w_full(),
                ),
        )
        .on_press(move |s: &mut App| match open {
            Open::Note(id) => {
                super::open_note(s, id);
                s.page = Page::Notes;
            }
            Open::Canvas(id) => {
                super::show_canvas(s, id);
                s.page = Page::Canvas;
            }
            Open::Files => s.page = Page::Files,
        })
}

/// "2 tasks due today and 1 is late", in the app's language.
fn sum_up(due: usize, late: usize) -> String {
    let tasks = |count: usize| if count == 1 { t("task") } else { t("tasks") };
    match (due, late) {
        (0, 0) => t("Nothing is due today").to_owned(),
        (0, late) => format!("{late} {} {}", tasks(late), t("late")),
        (due, 0) => format!("{due} {} {}", tasks(due), t("due today")),
        (due, late) => format!(
            "{due} {} {}, {late} {}",
            tasks(due),
            t("due today"),
            t("late")
        ),
    }
}

/// The weather the Notch already reads, once a city is set there.
fn weather(k: &Kit) -> Option<El> {
    let crate::desk::Sky::Known(sky) = crate::desk::read().sky else {
        return None;
    };
    Some(
        row()
            .gap(8.0)
            .center_y()
            .child(super::notch_style::weather(
                sky.code,
                sky.day,
                0,
                super::notch_style::WeatherIcons::Color,
                super::notch_style::WeatherSlot::Inline,
            ))
            .child(
                text(format!("{}° {}", sky.temperature.round() as i64, sky.city))
                    .font(face(13.0, 400.0))
                    .color(k.c.text_muted),
            ),
    )
}

/// `room` is how wide the page is.
pub fn home(s: &App, k: &Kit, body: El, room: f32) -> El {
    let c = &k.c;
    let now = ui::today();
    let wide = room >= 1080.0;
    let clock = Local::now().timestamp();
    let name = s.store.setting("native.name").unwrap_or_default();
    let hello = if name.trim().is_empty() {
        greeting().to_owned()
    } else {
        format!("{}, {}", greeting(), name.trim())
    };

    let open: Vec<&Task> = s.store.tasks.iter().filter(|task| is_open(task)).collect();
    let dated = |keep: &dyn Fn(chrono::NaiveDate) -> bool| -> Vec<&Task> {
        let mut found: Vec<&Task> = open
            .iter()
            .filter(|task| task.due_date.and_then(day_of).is_some_and(keep))
            .copied()
            .collect();
        found.sort_by_key(|task| task.due_date);
        found
    };
    let overdue = dated(&|day| day < now);
    let due = dated(&|day| day == now);
    let later = dated(&|day| day > now);
    // Tasks finished today stay on the list, struck through, as Today shows them: a row
    // that vanishes the moment it is checked feels like the click deleted it.
    let mut finished: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| {
            task.status == "done" && task.due_date.and_then(day_of).is_some_and(|day| day <= now)
        })
        .filter(|task| task.completed_at.and_then(day_of) == Some(now))
        .collect();
    finished.sort_by_key(|task| task.due_date);
    let undated = open.iter().filter(|task| task.due_date.is_none()).count();

    let head = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            col()
                .gap(2.0)
                .child(
                    text(super::calendar::long_label(now))
                        .font(ui::display(26.0, 500.0))
                        .color(c.text_base),
                )
                .child(
                    text(format!("{hello}. {}.", sum_up(due.len(), overdue.len())))
                        .font(face(14.0, 400.0).lh(20.0))
                        .color(c.text_muted),
                ),
        )
        .child(spacer())
        .children(weather(k))
        .child(
            btn(Some(&ui::SLIDERS), t("Customize"), Look::Outline, false, k)
                .key("home-widgets")
                .on_press(|s: &mut App| {
                    s.open = match s.open.as_deref() {
                        Some(widgets::MENU) => None,
                        _ => Some(widgets::MENU.to_owned()),
                    };
                }),
        );

    let off = widgets::hidden(s);
    let show = |id: &str| !off.iter().any(|item| item == id);

    // The day in four figures.
    let sprint = s
        .store
        .sprints
        .iter()
        .find(|sprint| sprint.status == "active");
    let mut stats = row().w_full().gap(12.0);
    let mut figures = 0;
    if show("today") {
        figures += 2;
        let foot = match overdue.len() {
            0 => t("Nothing is late").to_owned(),
            1 => t("1 task is late").to_owned(),
            late => format!("{late} {}", t("tasks are late")),
        };
        let six = super::planning::at(now, "18:00").unwrap_or(clock);
        let nine = super::planning::at(now, "09:00").unwrap_or(clock);
        let blocks: Vec<(i64, i64)> = s
            .store
            .planned
            .iter()
            .map(|block| (block.start, block.end))
            .collect();
        let free = free_until_six(clock.max(nine), six, &blocks);
        let work: i64 = overdue
            .iter()
            .chain(due.iter())
            .filter_map(|task| super::estimate::duration(task))
            .sum();
        stats = stats
            .child(
                ui::stat(
                    &ui::SQUARE_CHECK,
                    t("Due today"),
                    due.len().to_string(),
                    foot,
                    (!overdue.is_empty()).then_some(c.danger.fg),
                    k,
                )
                .key("home-stat-due")
                .focusable(true)
                .press_on_return()
                .on_press(|s: &mut App| s.page = Page::Today),
            )
            .child(ui::stat(
                &ui::CLOCK,
                t("Free before 18:00"),
                hours(free),
                if work > 0 {
                    format!("{} {}", hours(work), t("of work left"))
                } else {
                    t("No durations set for today").to_owned()
                },
                (work > free).then_some(c.warning.fg),
                k,
            ));
    }
    if show("sprint")
        && let Some(sprint) = sprint
    {
        figures += 1;
        let inside = |task: &&Task| task.sprint_id == Some(sprint.id);
        let total = s.store.tasks.iter().filter(inside).count();
        let done = s
            .store
            .tasks
            .iter()
            .filter(inside)
            .filter(|task| task.status == "done")
            .count();
        let foot = match sprint.ends_at.and_then(day_of).map(|end| (end - now).num_days()) {
            Some(0) => t("Ends today").to_owned(),
            Some(1) => t("1 day left").to_owned(),
            Some(days) if days > 1 => format!("{days} {}", t("days left")),
            Some(_) => t("Past its end date").to_owned(),
            None => t("No end date").to_owned(),
        };
        stats = stats.child(
            ui::stat(
                &ui::SCRUM,
                &sprint.name,
                format!("{done} {} {total}", t("of")),
                foot,
                None,
                k,
            )
            .key("home-stat-sprint")
                .focusable(true)
                .press_on_return()
            .on_press(|s: &mut App| s.page = Page::Scrum),
        );
    }
    if show("focus") {
        figures += 1;
        let sessions: Vec<i64> = s
            .store
            .focus
            .iter()
            .filter(|session| day_of(session.started_at) == Some(now))
            .map(|session| session.seconds)
            .collect();
        stats = stats.child(
            ui::stat(
                &ui::TIMER,
                t("Focus today"),
                hours(sessions.iter().sum::<i64>() / 60),
                format!("{} {} 4 {}", sessions.len(), t("of"), t("sessions done")),
                (!sessions.is_empty()).then_some(c.success.fg),
                k,
            )
            .key("home-stat-focus")
                .focusable(true)
                .press_on_return()
            .on_press(|s: &mut App| s.page = Page::Focus),
        );
    }

    let mut main = col().grow(1.0).w(0.0).gap(16.0);
    if show("today") {
        let label = |words: &str| text(words.to_owned()).font(face(12.0, 500.0)).color(c.text_faint);
        let mut heads = ui::table_head(k)
            .px(12.0)
            .gap(12.0)
            .child(label(t("Task")).grow(1.0).w(0.0));
        if wide {
            heads = heads.child(label(t("Project")).w(PROJECT));
        }
        heads = heads
            .child(label(t("Priority")).w(PRIORITY))
            .child(label(t("Due")).w(DUE))
            .child(el().w(ACT));
        let running = s.timer.running.is_some();
        let timing = super::focus::clock(s.timer.shown);
        let mut list = col().w_full();
        let rows: Vec<&Task> = overdue
            .iter()
            .take(4)
            .chain(due.iter().take(5))
            .chain(finished.iter().take(3))
            .chain(later.iter())
            .copied()
            .take(7)
            .collect();
        for (index, task) in rows.iter().enumerate() {
            let timing = (running && s.timer.task == Some(task.id)).then_some(timing.as_str());
            list = list.child(task_line(s, task, timing, wide, index == 0, k));
        }
        if rows.is_empty() {
            list = list.child(el().w_full().px(12.0).py(16.0).child(words(
                t("No tasks with a due date yet. Set dates from Tasks or Calendar."),
                k,
            )));
        }
        if undated > 0 {
            list = list.child(
                ui::line(rows.is_empty(), 36.0, k)
                    .key("home-undated")
                    .focusable(true)
                    .press_on_return()
                    .child(icon(&ui::INBOX, 15.0).color(c.text_faint))
                    .child(
                        text(format!(
                            "{undated} {}",
                            if undated == 1 {
                                t("open task has no due date")
                            } else {
                                t("open tasks have no due date")
                            }
                        ))
                            .font(face(13.0, 400.0))
                            .color(c.text_muted),
                    )
                    .on_press(|s: &mut App| s.page = Page::Tasks),
            );
        }
        main = main.child(
            ui::card(k)
                .w_full()
                .px(8.0)
                .pt(14.0)
                .pb(4.0)
                .child(
                    row()
                        .w_full()
                        .px(8.0)
                        .pb(12.0)
                        .gap(12.0)
                        .center_y()
                        .child(title(t("Your tasks"), k))
                        .child(spacer())
                        .child(capture_box(s, wide, k))
                        .child(
                            btn(None, t("All tasks"), Look::Outline, false, k)
                                .key("home-open-tasks")
                                .on_press(|s: &mut App| s.page = Page::Tasks),
                        ),
                )
                .child(heads)
                .child(list),
        );
    }
    if show("recent") {
        let mut cards = row().w_full().gap(12.0);
        let found = recent(s);
        let empty = found.is_empty();
        for (index, item) in found.into_iter().take(if wide { 4 } else { 3 }).enumerate() {
            cards = cards.child(recent_card(item, index, k));
        }
        main = main.child(if empty {
            panel(k)
                .gap(10.0)
                .child(words(t("No pages or files yet."), k))
                .child(
                    row().child(
                        btn(Some(&ui::PLUS), t("New page"), Look::Outline, true, k)
                            .key("home-first-page")
                            .on_press(|s: &mut App| {
                                super::new_note(s, "Untitled", "Inbox", "", "");
                            }),
                    ),
                )
        } else {
            cards
        });
    }

    let mut side = col().gap(16.0);
    let mut sides = 0;
    if show("sprint") {
        let chart = sprint.and_then(|sprint| super::burndown::burndown(sprint, &s.store.tasks, now));
        let head = |name: &str, about: String| {
            row()
                .w_full()
                .gap(8.0)
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(2.0)
                        .child(title(name, k))
                        .child(words(&about, k)),
                )
                .child(link(t("Open board"), Page::Scrum, "home-board", k))
        };
        let card = match (sprint, chart) {
            (Some(sprint), Some(chart)) => {
                let unit = if chart.in_points { t("points") } else { t("tasks") };
                let about = match chart.behind() {
                    0 => format!("{} {}", t("On plan for"), sprint.name),
                    more if more > 0 => {
                        format!("{more} {unit} {} {}", t("behind the plan for"), sprint.name)
                    }
                    less => format!(
                        "{} {unit} {} {}",
                        -less,
                        t("ahead of the plan for"),
                        sprint.name
                    ),
                };
                panel(k)
                    .gap(18.0)
                    .child(head(
                        if chart.in_points {
                            t("Points left")
                        } else {
                            t("Tasks left")
                        },
                        about,
                    ))
                    .child(chart.view(132.0, k))
            }
            (Some(sprint), None) => panel(k).child(head(
                &sprint.name,
                t("Give the sprint dates and tasks to see what is left each day.").to_owned(),
            )),
            (None, _) => panel(k).gap(10.0).child(title("Sprint", k)).child(words(
                t("No sprint yet. Create one in Scrum to see its progress here."),
                k,
            ))
            .child(
                row().child(
                    btn(None, t("Create sprint"), Look::Outline, true, k)
                        .key("home-create-sprint")
                        .on_press(|s: &mut App| {
                            s.page = Page::Scrum;
                            s.scrum.form = true;
                        }),
                ),
            ),
        };
        side = side.child(card);
        sides += 1;
    }
    if show("agenda") {
        let mut events = super::notch::reminders(s)
            .into_iter()
            .filter(|r| r.2.and_then(day_of).is_none_or(|d| d >= now))
            .map(|(_, words, time)| (time, words, &ui::BELL))
            .collect::<Vec<_>>();
        events.extend(
            open.iter()
                .filter(|task| task.due_date.is_some_and(|at| at >= clock))
                .map(|task| (task.due_date, task.title.clone(), &ui::SQUARE_CHECK)),
        );
        events.extend(
            s.store
                .planned
                .iter()
                .filter(|b| day_of(b.start) == Some(now) && b.end >= clock)
                .map(|b| (Some(b.start), format!("{} · {}", t("Focus"), b.title), &ui::TIMER)),
        );
        events.sort_by_key(|event| event.0.unwrap_or(i64::MAX));
        let mut agenda = panel(k).py(12.0).child(
            row()
                .w_full()
                .pb(4.0)
                .center_y()
                .child(title(t("Agenda"), k))
                .child(spacer())
                .child(link("Calendar", Page::Calendar, "home-calendar", k)),
        );
        if events.is_empty() {
            agenda = agenda.child(words(t("Nothing coming up."), k));
        }
        for (at, name, glyph) in events.into_iter().take(4) {
            let when = at
                .map(|time| match day_of(time) {
                    Some(day) if day != now => super::date_picker::short_day(day),
                    _ => super::calendar::clock(time),
                })
                .unwrap_or_default();
            agenda = agenda.child(
                row()
                    .w_full()
                    .h(32.0)
                    .gap(12.0)
                    .center_y()
                    .child(
                        text(when)
                            .font(face(13.0, 500.0))
                            .color(c.text_muted)
                            .w(48.0),
                    )
                    .child(
                        text(name)
                            .font(face(13.0, 400.0))
                            .color(c.text_base)
                            .truncate()
                            .grow(1.0)
                            .w(0.0),
                    )
                    .child(icon(glyph, 15.0).color(c.text_faint)),
            );
        }
        side = side.child(agenda);
        sides += 1;
    }
    if show("assistant") {
        side = side.child(assistant(s, k));
        sides += 1;
    }

    let mut grid = row().w_full().gap(16.0);
    let mains = show("today") || show("recent");
    if mains {
        grid = grid.child(main);
    }
    if sides > 0 {
        grid = grid.child(if mains {
            side.w((room * 0.34).clamp(280.0, 400.0))
        } else {
            side.grow(1.0).w(0.0)
        });
    }
    let mut body = body.px(28.0).py(24.0).gap(16.0).child(head);
    if figures > 0 {
        body = body.child(stats);
    }
    body.child(grid).children(widgets::menu(s, k))
}

fn assistant(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let send = |s: &mut App| {
        super::bot_view::enter(s, true);
        if !s.chat.prompt.text.trim().is_empty() {
            super::assistant::ask(s, false);
        }
    };
    let mut card = panel(k).gap(4.0).child(
        row()
            .w_full()
            .gap(8.0)
            .pb(4.0)
            .center_y()
            .child(icon(&ui::ASSISTANT, 16.0).color(c.text_muted))
            .child(title("Vestra Bot", k))
            .child(spacer())
            .child(link(t("Open"), Page::Assistant, "home-assistant", k)),
    );
    for name in [
        "Summarize the active sprint",
        "What needs review?",
        "Draft a retro",
    ] {
        card = card.child(
            row()
                .w_full()
                .h(32.0)
                .px(8.0)
                .mx(-8.0)
                .gap(8.0)
                .center_y()
                .radius(8.0)
                .hover_fill(c.hover)
                .role("button")
                .label(t(name).to_owned())
                .focusable(true)
                .press_on_return()
                .key(format!("home-prompt-{name}"))
                .child(
                    text(t(name).to_owned())
                        .font(face(13.0, 400.0))
                        .color(c.text_base)
                        .grow(1.0)
                        .w(0.0)
                        .truncate(),
                )
                .child(icon(&ui::ARROW_UP_RIGHT, 14.0).color(c.text_faint))
                .on_press(move |s: &mut App| {
                    s.chat.prompt = rune::TextEdit::new(t(name));
                    super::bot_view::enter(s, true);
                    super::assistant::ask(s, false);
                }),
        );
    }
    card.child(
        row()
            .w_full()
            .h(36.0)
            .mt(6.0)
            .pl(12.0)
            .pr(5.0)
            .gap(8.0)
            .center_y()
            .radius(8.0)
            .fill(ui::sunk(k))
            .border(1.0, c.border_muted)
            .child(
                row().grow(1.0).w(0.0).child(
                    TextInput::new(&s.chat.prompt)
                        .plain()
                        .placeholder(t("Ask about your workspace…"))
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.chat.prompt)
                        .on_submit(move |s: &mut App, _: &mut Tx| send(s))
                        .build(k)
                        .key("home-ask"),
                ),
            )
            .child(
                el().size(26.0, 26.0)
                    .center()
                    .radius(7.0)
                    .hover_fill(c.hover)
                    .role("button")
                    .label(t("Ask Vestra"))
                    .focusable(true)
                    .press_on_return()
                    .child(icon(&ui::ARROW_UP, 15.0).color(c.text_muted))
                    .key("home-ask-send")
                    .on_press(send),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_time_leaves_out_planned_blocks_and_never_goes_below_zero() {
        let hour = 3600;
        let six = 18 * hour;
        assert_eq!(free_until_six(14 * hour, six, &[]), 240);
        let blocks = [(13 * hour, 15 * hour), (17 * hour, 20 * hour)];
        assert_eq!(free_until_six(14 * hour, six, &blocks), 120);
        assert_eq!(free_until_six(19 * hour, six, &blocks), 0);
        assert_eq!(free_until_six(17 * hour, six, &[(16 * hour, 19 * hour)]), 0);
    }

    #[test]
    fn durations_read_as_hours_and_minutes() {
        assert_eq!(hours(0), "0m");
        assert_eq!(hours(50), "50m");
        assert_eq!(hours(120), "2h");
        assert_eq!(hours(280), "4h 40m");
    }
}

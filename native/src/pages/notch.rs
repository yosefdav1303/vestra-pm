//! Notch: the pill at the top centre of the screen that opens into a panel on hover, as in
//! the desktop app (`notch.tsx`, `notch.css`). It is a second window over the same workspace.

use std::time::Instant;

use chrono::{Datelike, Duration, Local, NaiveDate};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::plan::clock;
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};

/// The collapsed pill when nothing needs attention.
pub const NOTCH_SIZE: (f32, f32) = (148.0, 36.0);
const PANEL_SIZE: (f32, f32) = (420.0, 390.0);
/// How often the Notch rereads what the main window may have changed.
pub const NOTCH_REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

const TABS: [(&str, &Icon, &str); 5] = [
    ("Today", &ui::TODAY, "#edbe5a"),
    ("Capture", &ui::PLUS, "#6bbfe8"),
    ("Focus", &ui::FOCUS, "#edbe5a"),
    ("Agenda", &ui::CALENDAR, "#4fcf8c"),
    ("Search", &ui::SEARCH, "#6bbfe8"),
];
const PANEL: &str = "#0a0a0c";
const AMBER: &str = "#edbe5a";
const RED: &str = "#f2716b";
const OK: &str = "#4fcf8c";

/// What the Notch window shows, apart from the workspace it shares with the main window.
#[derive(Default)]
pub struct Island {
    pub open: bool,
    pub tab: usize,
    /// Capture saves a note instead of a task.
    pub note: bool,
    pub day: Option<NaiveDate>,
    /// The size the window was last asked to take.
    size: (f32, f32),
}

impl Island {
    /// The panel state named on the command line: `open`, then a tab name.
    pub fn shown(words: &[String]) -> Self {
        let named = |name: &str| words.iter().any(|word| word.eq_ignore_ascii_case(name));
        Self {
            open: named("open"),
            tab: TABS
                .iter()
                .position(|(name, _, _)| named(name))
                .unwrap_or(0),
            ..Self::default()
        }
    }
}

fn ink(alpha: f32) -> Color {
    Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh((size * 1.35).round())
}

struct Buckets<'a> {
    overdue: Vec<&'a Task>,
    today: Vec<&'a Task>,
    done_today: usize,
    open: usize,
}

fn buckets(tasks: &[Task]) -> Buckets<'_> {
    let now = ui::today();
    let due = |task: &&Task| task.due_date.and_then(day_of);
    let open = || tasks.iter().filter(|task| is_open(task));
    let mut overdue: Vec<_> = open()
        .filter(|task| due(task).is_some_and(|day| day < now))
        .collect();
    overdue.sort_by_key(|task| task.due_date);
    Buckets {
        overdue,
        today: open().filter(|task| due(task) == Some(now)).collect(),
        done_today: tasks
            .iter()
            .filter(|task| task.completed_at.and_then(day_of) == Some(now))
            .count(),
        open: open().count(),
    }
}

/// The size the window should have for what it shows now.
pub fn wanted_size(s: &App) -> (f32, f32) {
    if s.island.open {
        return PANEL_SIZE;
    }
    let width = if s.timer.running.is_some() {
        250.0
    } else if !buckets(&s.store.tasks).overdue.is_empty() {
        236.0
    } else {
        NOTCH_SIZE.0
    };
    (width, NOTCH_SIZE.1)
}

/// Resizes the window when the pill changes width or the panel opens.
pub fn fit(s: &mut App, tx: &mut Tx) {
    let size = wanted_size(s);
    if size != s.island.size {
        s.island.size = size;
        tx.resize_window_instant(size);
    }
}

/// The open task to do next: in progress first, then the earliest due date.
pub fn next_task(tasks: &[Task]) -> Option<&Task> {
    tasks
        .iter()
        .filter(|task| is_open(task))
        .min_by_key(|task| {
            (
                task.status != "in_progress",
                task.due_date.unwrap_or(i64::MAX),
                task.id,
            )
        })
}

fn capture(s: &mut App, _: &mut Tx) {
    let title = s.new_task.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    if s.island.note {
        let (first, rest) = title.split_once('\n').unwrap_or((&title, ""));
        let (first, rest) = (first.to_owned(), rest.to_owned());
        if s.store
            .write(|connection| {
                vestra_core::create_note(
                    connection,
                    first,
                    String::new(),
                    String::new(),
                    rest,
                    None,
                    None,
                )
            })
            .is_some()
        {
            s.new_task = rune::TextEdit::new("");
        }
        return;
    }
    if s.store
        .write(|connection| {
            vestra_core::create_task(
                connection,
                title,
                String::new(),
                "medium".into(),
                None,
                None,
            )
        })
        .is_some()
    {
        s.new_task = rune::TextEdit::new("");
    }
}

fn pill(s: &App) -> El {
    let found = buckets(&s.store.tasks);
    let strong = |words: String| {
        text(words)
            .font(face(11.5, 650.0))
            .color(ui::rgb("#e6e9f5"))
    };
    let small = |words: String| text(words).font(face(10.5, 500.0)).color(ink(0.5));
    let mut line = row().gap(8.0).center_y();
    if s.timer.running.is_some() {
        let title = s
            .timer
            .task
            .and_then(|id| s.store.task(id))
            .map_or_else(|| t("Free session").to_owned(), |task| task.title.clone());
        let total = (s.timer.minutes * 60).max(1) as f32;
        let done = 1.0 - s.timer.shown as f32 / total;
        line = line
            .child(icon(&ui::FOCUS, 12.0).color(ink(0.9)))
            .child(strong(clock(s.timer.shown)).color(ui::rgb(AMBER)))
            .child(el().grow(1.0).min_w(0.0).child(small(title).truncate()))
            .child(
                el().size(34.0, 3.0).radius(2.0).fill(ink(0.15)).child(
                    el().size(34.0 * done.clamp(0.0, 1.0), 3.0)
                        .radius(2.0)
                        .fill(ui::rgb(AMBER)),
                ),
            );
    } else if !found.overdue.is_empty() {
        line = line
            .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(RED)))
            .child(strong(format!("{} {}", found.overdue.len(), t("overdue"))));
        if !found.today.is_empty() {
            line = line.child(small(format!("· {} {}", found.today.len(), t("today"))));
        }
    } else {
        let now = Local::now();
        line = line
            .child(strong(now.format("%H:%M").to_string()))
            .child(small(now.format("%a").to_string()));
    }
    row()
        .w_full()
        .h(NOTCH_SIZE.1)
        .px(12.0)
        .center()
        .fill(ui::rgb("#000000"))
        .corners([0.0, 0.0, 16.0, 16.0])
        .child(line)
        .on_press_tx(|s: &mut App, tx| {
            s.island.open = true;
            fit(s, tx);
        })
}

fn kicker(words: &'static str) -> El {
    text(t(words).to_uppercase())
        .font(face(9.5, 700.0).tracking(0.95))
        .color(ink(0.38))
}

fn hint(words: impl Into<String>) -> El {
    text(words.into()).font(face(10.5, 450.0)).color(ink(0.45))
}

fn empty(first: &'static str, second: &'static str) -> El {
    col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(2.0)
        .child(hint(t(first)))
        .child(hint(t(second)))
}

fn tile(count: usize, name: &'static str, tone: Option<&str>) -> El {
    let late = tone == Some(RED);
    col()
        .grow(1.0)
        .w(0.0)
        .gap(1.0)
        .px(10.0)
        .py(7.0)
        .radius(10.0)
        .fill(if late {
            ui::rgb(RED).alpha(0.12)
        } else {
            ink(0.05)
        })
        .border(
            1.0,
            if late {
                ui::rgb(RED).alpha(0.3)
            } else {
                ink(0.06)
            },
        )
        .child(
            text(count.to_string())
                .font(face(18.0, 800.0))
                .color(tone.map_or(ink(1.0), ui::rgb)),
        )
        .child(text(t(name)).font(face(10.0, 450.0)).color(ink(0.5)))
}

fn start_focus(s: &mut App, task: Option<i64>, tx: &mut Tx) {
    s.timer.task = task;
    if s.timer.running.is_none() {
        s.timer.shown = s.timer.minutes * 60;
        s.timer.running = Some((Instant::now(), Local::now().timestamp()));
    }
    s.island.tab = 2;
    tx.request_poll();
}

fn task_row(task: &Task, late: bool) -> El {
    let id = task.id;
    let mut line = row()
        .w_full()
        .min_h(36.0)
        .gap(9.0)
        .px(10.0)
        .center_y()
        .radius(10.0)
        .fill(if late {
            ui::rgb(RED).alpha(0.12)
        } else {
            ink(0.05)
        })
        .border(
            1.0,
            if late {
                ui::rgb(RED).alpha(0.3)
            } else {
                ink(0.06)
            },
        )
        .child(
            el().size(14.0, 14.0)
                .radius(4.0)
                .border(1.2, ink(0.35))
                .role("checkbox")
                .label(format!("{}: {}", t("Mark done"), task.title))
                .on_press(move |s: &mut App| s.toggle_done(id))
                .key(format!("notch-done-{id}")),
        )
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(task.title.clone())
                    .font(face(12.0, 600.0))
                    .color(ui::rgb("#e6e9f5"))
                    .truncate(),
            ),
        );
    if late {
        let days = task
            .due_date
            .and_then(day_of)
            .map_or(0, |day| (ui::today() - day).num_days());
        line = line.child(
            text(format!("{days}{}", t("d late")))
                .font(face(10.5, 500.0))
                .color(ui::rgb(RED)),
        );
    }
    line.child(
        el().size(22.0, 22.0)
            .radius(6.0)
            .center()
            .child(icon(&ui::PLAY, 12.0).color(ink(0.6)))
            .role("button")
            .label(format!("{}: {}", t("Start focus"), task.title))
            .on_press_tx(move |s: &mut App, tx| start_focus(s, Some(id), tx))
            .key(format!("notch-play-{id}")),
    )
    .key(format!("notch-task-{id}"))
}

fn today_tab(s: &App) -> El {
    let found = buckets(&s.store.tasks);
    let mut body = col().w_full().grow(1.0).min_h(0.0).gap(8.0).child(
        row()
            .w_full()
            .gap(8.0)
            .child(tile(
                found.overdue.len(),
                "Overdue",
                (!found.overdue.is_empty()).then_some(RED),
            ))
            .child(tile(found.today.len(), "Due today", None))
            .child(tile(
                found.done_today,
                "Done today",
                (found.done_today > 0).then_some(OK),
            )),
    );
    if found.overdue.is_empty() && found.today.is_empty() {
        body = body.child(empty(
            "Nothing overdue and nothing due today.",
            "Tasks with a due date show up here.",
        ));
    }
    if !found.overdue.is_empty() {
        body = body.child(kicker("Overdue"));
    }
    for task in found.overdue.iter().take(2) {
        body = body.child(task_row(task, true));
    }
    if !found.today.is_empty() {
        body = body.child(kicker("Today"));
    }
    let room = if found.overdue.is_empty() { 4 } else { 1 };
    for task in found.today.iter().take(room) {
        body = body.child(task_row(task, false));
    }
    body.child(el().grow(1.0)).child(hint(format!(
        "{} {}",
        found.open,
        if found.open == 1 {
            t("open task")
        } else {
            t("open tasks")
        }
    )))
}

fn capture_tab(s: &App, k: &Kit) -> El {
    let kind = |note: bool, name: &'static str, where_to: &'static str, glyph: &'static Icon| {
        let on = s.island.note == note;
        row()
            .grow(1.0)
            .w(0.0)
            .gap(8.0)
            .px(9.0)
            .py(7.0)
            .center_y()
            .radius(10.0)
            .fill(ink(if on { 0.1 } else { 0.04 }))
            .border(1.0, ink(if on { 0.25 } else { 0.08 }))
            .child(icon(glyph, 14.0).color(ink(if on { 1.0 } else { 0.6 })))
            .child(
                col()
                    .child(text(name).font(face(11.5, 650.0)).color(ink(0.92)))
                    .child(hint(t(where_to))),
            )
            .role("button")
            .label(name)
            .on_press(move |s: &mut App| s.island.note = note)
            .key(if note {
                "notch-kind-note"
            } else {
                "notch-kind-task"
            })
    };
    let input = TextInput::new(&s.new_task)
        .placeholder(if s.island.note {
            t("Write the note. The first line becomes its title.")
        } else {
            t("What needs to be done?")
        })
        .width(None)
        .on_edit(|s: &mut App| &mut s.new_task)
        .on_submit(capture)
        .build(k)
        .key("notch-capture");
    col()
        .w_full()
        .grow(1.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(kind(false, "Task", "to Tasks", &ui::TASKS))
                .child(kind(true, "Note", "to Notes", &ui::NOTES)),
        )
        .child(input)
        .child(el().grow(1.0))
        .child(hint(format!("Enter {}", t("save"))))
}

fn chip(words: String, on: bool) -> El {
    el().px(9.0)
        .h(24.0)
        .center()
        .radius(7.0)
        .fill(ink(0.06))
        .border(1.0, ink(if on { 0.25 } else { 0.0 }))
        .child(
            text(words)
                .font(face(11.0, 600.0))
                .color(ink(if on { 1.0 } else { 0.6 })),
        )
}

fn soft_button(words: &'static str, primary: bool) -> El {
    el().h(28.0)
        .px(10.0)
        .center()
        .radius(8.0)
        .fill(if primary { ink(0.92) } else { ink(0.08) })
        .child(text(t(words)).font(face(11.5, 600.0)).color(if primary {
            ui::rgb("#0a0a0c")
        } else {
            ink(0.92)
        }))
        .role("button")
        .label(t(words))
}

fn focus_tab(s: &App) -> El {
    let running = s.timer.running.is_some();
    let attached = s.timer.task.and_then(|id| s.store.task(id));
    let ring = el()
        .size(112.0, 112.0)
        .radius(56.0)
        .center()
        .border(6.0, if running { ui::rgb(AMBER) } else { ink(0.1) })
        .child(
            text(clock(s.timer.shown))
                .font(ui::display(26.0, 800.0))
                .color(ink(1.0)),
        );
    let toggle = if running {
        soft_button("Stop and log", true).on_press(|s: &mut App| {
            if let Some((started, started_at)) = s.timer.running {
                super::log_focus(s, started_at, started.elapsed().as_secs() as i64);
            }
        })
    } else {
        soft_button("Start", true).on_press_tx(|s: &mut App, tx| {
            let task = s.timer.task;
            start_focus(s, task, tx);
        })
    };
    let mut side = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(kicker(if running {
            "Working on"
        } else {
            "Ready to focus"
        }))
        .child(
            text(attached.map_or_else(|| t("Free session").to_owned(), |task| task.title.clone()))
                .font(face(13.5, 700.0))
                .color(ink(0.95))
                .truncate(),
        );
    side = if attached.is_some() {
        side.child(
            el().child(hint(t("Detach task")))
                .role("button")
                .label(t("Detach task"))
                .on_press(|s: &mut App| s.timer.task = None)
                .key("notch-detach"),
        )
    } else {
        side.child(hint(t("Pick a task from the Today tab.")))
    };
    side = side.child(row().gap(6.0).pt(4.0).child(toggle.key("notch-toggle")));
    let mut lengths = row().w_full().gap(6.0);
    for (work, rest) in [(25, 5), (50, 10), (90, 15)] {
        lengths = lengths.child(
            chip(format!("{work} / {rest}"), s.timer.minutes == work)
                .role("button")
                .label(format!("{work} min"))
                .on_press(move |s: &mut App| {
                    if s.timer.running.is_none() {
                        (s.timer.minutes, s.timer.shown) = (work, work * 60);
                    }
                })
                .key(format!("notch-length-{work}")),
        );
    }
    let mut body = col()
        .w_full()
        .grow(1.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .py(6.0)
                .center_y()
                .child(ring)
                .child(side),
        )
        .child(lengths);
    if let Some(task) = next_task(&s.store.tasks).filter(|task| Some(task.id) != s.timer.task) {
        body = body.child(kicker("Up next")).child(task_row(task, false));
    }
    body
}

fn agenda_tab(s: &App) -> El {
    let first = ui::today();
    let on_day = |day: NaiveDate| {
        s.store
            .tasks
            .iter()
            .filter(move |task| is_open(task) && task.due_date.and_then(day_of) == Some(day))
    };
    let mut week = row().w_full().gap(4.0);
    for offset in 0..7 {
        let day = first + Duration::days(offset);
        let count = on_day(day).count();
        let on = s.island.day == Some(day);
        week = week.child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(1.0)
                .py(6.0)
                .center()
                .radius(10.0)
                .fill(ink(if on { 0.12 } else { 0.04 }))
                .border(1.0, ink(if offset == 0 { 0.25 } else { 0.06 }))
                .child(hint(day.format("%a").to_string()))
                .child(
                    text(day.day().to_string())
                        .font(face(14.0, 800.0))
                        .color(ink(0.95)),
                )
                .child(
                    text(if count > 0 {
                        count.to_string()
                    } else {
                        "·".into()
                    })
                    .font(face(9.5, 700.0))
                    .color(if count > 0 { ui::rgb(OK) } else { ink(0.25) }),
                )
                .role("button")
                .label(day.format("%A %d").to_string())
                .on_press(move |s: &mut App| {
                    s.island.day = (s.island.day != Some(day)).then_some(day);
                })
                .key(format!("notch-day-{offset}")),
        );
    }
    let mut body = col().w_full().grow(1.0).min_h(0.0).gap(8.0).child(week);
    let days: Vec<NaiveDate> = match s.island.day {
        Some(day) => vec![day],
        None => (0..7)
            .map(|offset| first + Duration::days(offset))
            .collect(),
    };
    let mut shown = 0;
    for day in days {
        for task in on_day(day) {
            if shown == 5 {
                break;
            }
            shown += 1;
            body = body.child(
                row()
                    .w_full()
                    .min_h(36.0)
                    .gap(9.0)
                    .px(10.0)
                    .center_y()
                    .radius(10.0)
                    .fill(ink(0.05))
                    .border(1.0, ink(0.06))
                    .child(
                        el().grow(1.0).min_w(0.0).child(
                            text(task.title.clone())
                                .font(face(12.0, 600.0))
                                .color(ui::rgb("#e6e9f5"))
                                .truncate(),
                        ),
                    )
                    .child(hint(day.format("%a %d").to_string())),
            );
        }
    }
    if shown == 0 {
        body = body.child(empty(
            if s.island.day.is_some() {
                "Nothing due on this day."
            } else {
                "Nothing due in the next 7 days."
            },
            "Add a task due date in Calendar.",
        ));
    }
    body
}

fn search_tab(s: &App, k: &Kit) -> El {
    let needle = s.query.text.trim().to_lowercase();
    let input = TextInput::new(&s.query)
        .placeholder(t("Search tasks and pages"))
        .width(None)
        .on_edit(|s: &mut App| &mut s.query)
        .build(k)
        .key("notch-search");
    let mut body = col().w_full().grow(1.0).min_h(0.0).gap(8.0).child(input);
    if needle.is_empty() {
        return body.child(empty(
            "Type to search the workspace.",
            "Tasks and pages are searched.",
        ));
    }
    let has = |words: &str| words.to_lowercase().contains(&needle);
    let tasks = s
        .store
        .tasks
        .iter()
        .filter(|task| task.deleted_at.is_none() && has(&task.title))
        .map(|task| (&ui::TASKS, task.title.clone()));
    let notes = s
        .store
        .notes
        .iter()
        .filter(|note| note.deleted_at.is_none() && (has(&note.title) || has(&note.body)))
        .map(|note| (&ui::NOTES, note.title.clone()));
    let hits: Vec<_> = tasks.chain(notes).take(6).collect();
    if hits.is_empty() {
        return body.child(empty("Nothing found.", "Try another word."));
    }
    for (glyph, title) in hits {
        body = body.child(
            row()
                .w_full()
                .min_h(34.0)
                .gap(9.0)
                .px(10.0)
                .center_y()
                .radius(10.0)
                .fill(ink(0.05))
                .border(1.0, ink(0.06))
                .child(icon(glyph, 14.0).color(ink(0.6)))
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text(title)
                            .font(face(12.0, 600.0))
                            .color(ui::rgb("#e6e9f5"))
                            .truncate(),
                    ),
                ),
        );
    }
    body
}

fn panel(s: &App, k: &Kit) -> El {
    let tab = s.island.tab.min(TABS.len() - 1);
    let (name, glyph, accent) = TABS[tab];
    let accent = ui::rgb(accent);
    let head = row()
        .w_full()
        .h(36.0)
        .gap(8.0)
        .px(14.0)
        .center_y()
        .fill(ui::rgb("#000000"))
        .child(icon(glyph, 14.0).color(accent))
        .child(
            text(t(name))
                .font(face(11.5, 650.0))
                .color(ui::rgb("#e6e9f5")),
        )
        .child(el().grow(1.0))
        .child(hint(Local::now().format("%H:%M").to_string()))
        .child(
            el().size(22.0, 22.0)
                .radius(6.0)
                .center()
                .child(icon(&ui::CHEVRON_UP, 14.0).color(ink(0.6)))
                .role("button")
                .label(t("Close notch"))
                .on_press_tx(|s: &mut App, tx| {
                    s.island.open = false;
                    fit(s, tx);
                })
                .key("notch-close"),
        );
    let body = match tab {
        0 => today_tab(s),
        1 => capture_tab(s, k),
        2 => focus_tab(s),
        3 => agenda_tab(s),
        _ => search_tab(s, k),
    };
    let mut rail = row()
        .w_full()
        .h(52.0)
        .px(8.0)
        .center_y()
        .justify_between()
        .border_sides([1.0, 0.0, 0.0, 0.0], ink(0.08));
    for (index, (name, glyph, _)) in TABS.iter().enumerate() {
        let on = index == tab;
        rail = rail.child(
            col()
                .size(48.0, 42.0)
                .gap(3.0)
                .center()
                .radius(9.0)
                .fill(if on { accent.alpha(0.16) } else { ink(0.0) })
                .child(icon(glyph, 14.0).color(if on { accent } else { ink(0.42) }))
                .child(
                    text(t(name))
                        .font(face(8.5, 600.0))
                        .color(ink(if on { 1.0 } else { 0.42 })),
                )
                .role("tab")
                .label(t(name))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| s.island.tab = index)
                .key(format!("notch-tab-{index}")),
        );
    }
    let mut inner = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(14.0)
        .py(12.0)
        .gap(8.0);
    if let Some(error) = &s.store.error {
        inner = inner.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(RED)),
        );
    }
    col()
        .w_full()
        .h_full()
        .fill(ui::rgb(PANEL))
        .corners([0.0, 0.0, 26.0, 26.0])
        .clip_corners([0.0, 0.0, 26.0, 26.0])
        .border_sides([0.0, 1.0, 1.0, 1.0], ink(0.09))
        .child(head)
        .child(inner.child(body))
        .child(rail)
}

/// The Notch window: the pill, or the panel while the pointer is over it.
pub fn notch(s: &App, k: &Kit) -> El {
    el().w_full()
        .h_full()
        .child(if s.island.open { panel(s, k) } else { pill(s) })
        .on_hover_change(|s: &mut App, over, tx| {
            s.island.open = over;
            fit(s, tx);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: i64, status: &str, due: Option<i64>) -> Task {
        Task {
            id,
            status: status.into(),
            due_date: due,
            ..Task::default()
        }
    }

    #[test]
    fn next_task_prefers_work_in_progress_then_the_earliest_due_date() {
        let tasks = [
            task(1, "todo", None),
            task(2, "todo", Some(50)),
            task(3, "done", Some(1)),
            task(4, "todo", Some(20)),
        ];
        assert_eq!(next_task(&tasks).map(|task| task.id), Some(4));
        let tasks = [
            task(1, "todo", Some(5)),
            task(2, "in_progress", None),
            task(3, "cancelled", Some(1)),
        ];
        assert_eq!(next_task(&tasks).map(|task| task.id), Some(2));
        assert!(next_task(&[task(1, "done", None)]).is_none());
    }
}

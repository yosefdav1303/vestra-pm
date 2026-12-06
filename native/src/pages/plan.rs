//! Calendar, Focus and Settings.

use std::time::Instant;

use chrono::{Datelike, Duration, Local, Months, NaiveDate, TimeZone};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SegmentedControl, SelectOption, Switch};
use vestra_core::Task;

use crate::i18n::{self, t};
use crate::ui::{self, day_of, is_open, today};
use crate::{App, select};

const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_ID: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];
const DAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAYS_ID: [&str; 7] = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];

fn shift_month(s: &mut App, months: i32) {
    let first = s.month.with_day(1).unwrap_or(s.month);
    let moved = if months < 0 {
        first.checked_sub_months(Months::new(1))
    } else {
        first.checked_add_months(Months::new(1))
    };
    s.month = moved.unwrap_or(first);
}

fn day_cell(s: &App, day: NaiveDate, in_month: bool, k: &Kit) -> El {
    let c = &k.c;
    let due: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status != "cancelled" && task.due_date.and_then(day_of) == Some(day))
        .collect();
    let is_today = day == today();
    let mut cell = col()
        .key(format!("day-{day}"))
        .min_w(0.0)
        .min_h(96.0)
        .padding(8.0)
        .gap(4.0)
        .radius(k.radius.md)
        .fill(if in_month {
            c.layer_01
        } else {
            rune::Color::TRANSPARENT
        })
        .border(
            1.0,
            if is_today {
                c.border_strong
            } else {
                c.border_muted
            },
        )
        .child(
            text(day.day().to_string())
                .font(if is_today {
                    k.ty.small_medium
                } else {
                    k.ty.small
                })
                .color(if is_today {
                    c.text_base
                } else if in_month {
                    c.text_muted
                } else {
                    c.text_faint
                }),
        );
    for task in due.iter().take(3) {
        let id = task.id;
        cell = cell.child(
            row()
                .key(format!("due-{id}"))
                .w_full()
                .gap(6.0)
                .center_y()
                .on_press(move |s: &mut App| s.edit_task(id))
                .child(
                    rune::el()
                        .size(6.0, 6.0)
                        .radius(3.0)
                        .fill(ui::status_color(&task.status, k)),
                )
                .child(
                    text(task.title.clone())
                        .font(k.ty.small)
                        .color(if is_open(task) {
                            c.text_base
                        } else {
                            c.text_faint
                        })
                        .grow(1.0)
                        .truncate(),
                ),
        );
    }
    if due.len() > 3 {
        cell = cell.child(ui::label(format!("+{} {}", due.len() - 3, t("more")), k));
    }
    cell
}

pub fn calendar(s: &App, k: &Kit, body: El) -> El {
    let (months, days) = if i18n::is_indonesian() {
        (MONTHS_ID, DAYS_ID)
    } else {
        (MONTHS_EN, DAYS_EN)
    };
    let first = s.month.with_day(1).unwrap_or(s.month);
    let step = |name: &'static str, months: i32| {
        Button::new(name)
            .variant(ButtonVariant::Outline)
            .on_press(move |s: &mut App| shift_month(s, months))
            .build(k)
            .key(name)
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(format!(
                "{} {}",
                months[first.month0() as usize],
                first.year()
            ))
            .font(k.ty.ui_medium)
            .color(k.c.text_base)
            .grow(1.0),
        )
        .child(step(t("Previous"), -1))
        .child(
            Button::new("Today")
                .variant(ButtonVariant::Outline)
                .on_press(|s: &mut App| s.month = today())
                .build(k),
        )
        .child(step(t("Next"), 1));
    let names = days
        .iter()
        .fold(row().w_full().gap(6.0).equal_columns(7), |names, day| {
            names.child(row().child(ui::label(*day, k)))
        });
    let mut grid = col().w_full().gap(6.0).child(names);
    let mut day = first - Duration::days(i64::from(first.weekday().num_days_from_monday()));
    while day.month() == first.month() || day < first {
        let mut week = row().w_full().gap(6.0).equal_columns(7);
        for _ in 0..7 {
            week = week.child(day_cell(s, day, day.month() == first.month(), k));
            day += Duration::days(1);
        }
        grid = grid.child(week);
    }
    body.child(head).child(grid)
}

pub(super) fn clock(seconds: i64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// Writes the finished session and resets the timer.
pub fn log_focus(s: &mut App, started_at: i64, seconds: i64) {
    let task = s.timer.task;
    s.timer.running = None;
    s.timer.shown = s.timer.minutes * 60;
    if seconds > 0 {
        s.store.write(|connection| {
            vestra_core::add_focus_session(connection, task, started_at, seconds)
        });
    }
    if !task.and_then(|id| s.store.task(id)).is_some_and(is_open) {
        s.timer.task = None;
    }
}

pub fn focus(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    const LENGTHS: [i64; 3] = [15, 25, 50];
    let running = s.timer.running.is_some();
    let mut tasks = vec![SelectOption::new("", t("No task"))];
    tasks.extend(
        s.store
            .tasks
            .iter()
            .filter(|task| is_open(task))
            .map(|task| SelectOption::new(task.id.to_string(), task.title.clone())),
    );
    let picked = s.timer.task.map(|id| id.to_string());
    let labels: Vec<String> = LENGTHS
        .iter()
        .map(|minutes| format!("{minutes} {}", t("min")))
        .collect();
    let toggle = if running {
        Button::new(t("Stop and log"))
            .variant(ButtonVariant::Outline)
            .on_press(|s: &mut App| {
                if let Some((started, started_at)) = s.timer.running {
                    log_focus(s, started_at, started.elapsed().as_secs() as i64);
                }
            })
    } else {
        Button::new(t("Start"))
            .variant(ButtonVariant::Submit)
            .on_press_tx(|s: &mut App, tx| {
                s.timer.running = Some((Instant::now(), Local::now().timestamp()));
                tx.request_poll();
            })
    };
    let mut setup = row().gap(16.0).center_y();
    if !running {
        setup = setup.child(
            SegmentedControl::new(
                &labels,
                LENGTHS
                    .iter()
                    .position(|minutes| *minutes == s.timer.minutes),
            )
            .label(t("Length"))
            .on_pick(|s: &mut App, index, _| {
                s.timer.minutes = LENGTHS[index];
                s.timer.shown = LENGTHS[index] * 60;
            })
            .build(k),
        );
    }
    let setup = setup
        .child(
            select(
                s,
                "focus-task",
                tasks,
                Some(picked.as_deref().unwrap_or("")),
                |s, value| s.timer.task = value.parse().ok(),
            )
            .build(k, layer),
        )
        .child(toggle.build(k))
        .child(
            Button::new(t("Open Notch"))
                .variant(ButtonVariant::Outline)
                .on_press(super::open_notch)
                .build(k)
                .key("open-notch"),
        );
    let timer = ui::card(k)
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .child(
            text(clock(s.timer.shown))
                .font(rune::TextStyle::new(56.0, 500.0).lh(64.0))
                .color(k.c.text_base),
        )
        .child(setup);
    let start_of_day = Local
        .from_local_datetime(&today().and_hms_opt(0, 0, 0).unwrap_or_default())
        .earliest()
        .map_or(0, |moment| moment.timestamp());
    let focused: i64 = s
        .store
        .focus
        .iter()
        .filter(|session| session.started_at >= start_of_day)
        .map(|session| session.seconds)
        .sum();
    let mut recent = col().w_full().gap(4.0);
    for session in s.store.focus.iter().take(8) {
        let name = session
            .task_id
            .and_then(|id| s.store.task(id))
            .map_or(t("No task"), |task| task.title.as_str());
        let when = Local
            .timestamp_opt(session.started_at, 0)
            .single()
            .map(|moment| moment.format("%d %b %H:%M").to_string())
            .unwrap_or_default();
        recent = recent.child(
            row()
                .key(format!("session-{}", session.id))
                .w_full()
                .h(36.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(k.radius.md)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(
                    text(name.to_owned())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .grow(1.0),
                )
                .child(ui::label(when, k))
                .child(ui::label(
                    format!("{} {}", (session.seconds + 30) / 60, t("min")),
                    k,
                )),
        );
    }
    if s.store.focus.is_empty() {
        recent = recent.child(ui::muted(t("No sessions yet"), k));
    }
    body.child(timer)
        .child(ui::label(
            format!("{}: {} {}", t("Focused today"), focused / 60, t("min")),
            k,
        ))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(ui::heading(t("Recent sessions"), s.store.focus.len(), k))
                .child(recent),
        )
}

fn setting(name: &str, detail: impl Into<String>, control: Option<El>, k: &Kit) -> El {
    let words = col()
        .grow(1.0)
        .gap(4.0)
        .child(
            text(name.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            text(detail.into())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    let line = row().w_full().gap(16.0).center_y().child(words);
    ui::card(k).w_full().padding(16.0).child(match control {
        Some(control) => line.child(control),
        None => line,
    })
}

pub fn settings(s: &App, k: &Kit, body: El) -> El {
    let language = SegmentedControl::new(
        &["English", "Indonesia"],
        Some(usize::from(i18n::is_indonesian())),
    )
    .label(t("Language"))
    .on_pick(|s: &mut App, index, _| {
        let indonesian = index == 1;
        i18n::set_indonesian(indonesian);
        s.store.write(|connection| {
            vestra_core::write_setting(
                connection,
                "native.language",
                if indonesian { "id" } else { "en" },
            )
        });
    })
    .build(k);
    let backup = s.store.setting("backup.auto_enabled").as_deref() != Some("false");
    let backup_switch = Switch::new(backup)
        .label(t("Automatic backup"))
        .hide_label()
        .on_toggle(move |s: &mut App| {
            s.store.write(|connection| {
                vestra_core::write_setting(
                    connection,
                    "backup.auto_enabled",
                    if backup { "false" } else { "true" },
                )
            });
        })
        .build(k);
    let folder = s
        .store
        .root
        .as_ref()
        .map(|root| root.display().to_string())
        .unwrap_or_default();
    body.child(setting(
        t("Language"),
        "English / Indonesia",
        Some(language),
        k,
    ))
    .child(setting(
        t("Workspace folder"),
        format!(
            "{folder}\n{}",
            t("Change the folder in the Vestra desktop app. This window follows it.")
        ),
        None,
        k,
    ))
    .child(setting(
        t("Automatic backup"),
        t("Keeps a daily copy of the workspace database"),
        Some(backup_switch),
        k,
    ))
    .child(setting(
        t("About"),
        format!(
            "Vestra {}. {}",
            env!("CARGO_PKG_VERSION"),
            t("Native window drawn by Rune, no webview")
        ),
        None,
        k,
    ))
}

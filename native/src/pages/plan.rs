//! Calendar, Focus and Settings.

use chrono::{Datelike, Duration, Months, NaiveDate};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SegmentedControl, Switch};
use vestra_core::Task;

use crate::App;
use crate::i18n::{self, t};
use crate::ui::{self, day_of, is_open, today};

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

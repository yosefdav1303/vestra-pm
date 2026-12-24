//! The Calendar page, drawn after the React client's month grid and day panel.

use std::collections::HashMap;

use chrono::{Datelike, Duration, Local, Months, NaiveDate, Timelike};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::notch::{add_reminder_at, reminders, remove_reminder};
use crate::App;
use crate::i18n::{self, t};
use crate::ui::{self, day_of, today};

const BLUE: &str = "#6bbfe8";
const AMBER: &str = "#edbe5a";
const OK: &str = "#4fcf8c";

pub(super) const MONTHS_ID: [&str; 12] = [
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
pub(super) const DAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub(super) const DAYS_ID: [&str; 7] = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];
const LONG_DAYS_ID: [&str; 7] = [
    "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Month,
    Week,
    Day,
    Agenda,
}

pub struct CalendarView {
    pub selected: NaiveDate,
    pub span: Span,
    pub plan: Option<super::planning::Draft>,
    pub tasks: bool,
    pub sprints: bool,
    /// The add form makes a reminder instead of a task.
    pub reminder: bool,
    pub text: rune::TextEdit,
    pub time: rune::TextEdit,
    pub hand: super::calendar_drag::Hand,
}

impl Default for CalendarView {
    fn default() -> Self {
        CalendarView {
            selected: today(),
            span: Span::Month,
            plan: None,
            tasks: true,
            sprints: true,
            reminder: false,
            text: rune::TextEdit::new(""),
            time: rune::TextEdit::new("09:00"),
            hand: Default::default(),
        }
    }
}

/// One line in a day: a sprint mark or a task.
struct Entry<'a> {
    at: i64,
    label: String,
    work: bool,
    task: Option<&'a Task>,
    /// A future repeat of a recurring task, shown but not editable.
    projected: bool,
}

impl Entry<'_> {
    fn ink(&self, k: &Kit) -> Color {
        match self.task {
            None => ui::rgb(OK),
            Some(task) if task.status == "done" => k.c.text_muted,
            Some(task) if matches!(task.priority.as_str(), "urgent" | "high") => ui::rgb(AMBER),
            Some(_) => ui::rgb(BLUE),
        }
    }
}

pub(super) fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

pub(super) fn month_name(day: NaiveDate) -> String {
    if i18n::is_indonesian() {
        MONTHS_ID[day.month0() as usize].to_owned()
    } else {
        day.format("%B").to_string()
    }
}

/// The weekday's whole name.
pub(super) fn weekday(day: NaiveDate) -> String {
    if i18n::is_indonesian() {
        LONG_DAYS_ID[day.weekday().num_days_from_monday() as usize].to_owned()
    } else {
        day.format("%A").to_string()
    }
}

pub(super) fn long_label(day: NaiveDate) -> String {
    format!("{}, {} {}", weekday(day), day.day(), month_name(day))
}

/// "Friday, 11 Dec", where the whole month name has no room.
pub(super) fn short_label(day: NaiveDate) -> String {
    format!("{}, {}", weekday(day), super::date_picker::short_day(day))
}

pub(super) fn clock(at: i64) -> String {
    chrono::TimeZone::timestamp_opt(&Local, at, 0)
        .single()
        .map_or_else(String::new, |moment| {
            format!("{:02}:{:02}", moment.hour(), moment.minute())
        })
}

/// The grid's days: whole weeks from the Monday on or before the 1st.
fn cells(month: NaiveDate) -> Vec<NaiveDate> {
    let first = month.with_day(1).unwrap_or(month);
    let start = first - Duration::days(i64::from(first.weekday().num_days_from_monday()));
    let days: Vec<NaiveDate> = (0..42).map(|index| start + Duration::days(index)).collect();
    // The last week is left out when none of it is in the month.
    if days[35].month() == first.month() {
        days
    } else {
        days[..35].to_vec()
    }
}

fn by_day<'a>(s: &'a App, end: NaiveDate) -> HashMap<NaiveDate, Vec<Entry<'a>>> {
    let mut map: HashMap<NaiveDate, Vec<Entry<'a>>> = HashMap::new();
    if s.cal.sprints {
        for sprint in &s.store.sprints {
            for (at, word) in [(sprint.starts_at, t("starts")), (sprint.ends_at, t("ends"))] {
                if let Some(at) = at
                    && let Some(day) = day_of(at)
                {
                    map.entry(day).or_default().push(Entry {
                        at,
                        work: false,
                        label: format!("{} {word}", sprint.name),
                        task: None,
                        projected: false,
                    });
                }
            }
        }
    }
    for block in &s.store.planned {
        if let Some(day) = day_of(block.start) {
            map.entry(day).or_default().push(Entry {
                at: block.start,
                work: true,
                label: format!("{} · Focus · {}", clock(block.start), block.title),
                task: None,
                projected: false,
            });
        }
    }
    if !s.cal.tasks {
        return map;
    }
    for task in &s.store.tasks {
        let Some(due) = task.due_date.filter(|_| task.status != "cancelled") else {
            continue;
        };
        let Some(day) = day_of(due) else { continue };
        let label = if task.recurrence.is_empty() {
            task.title.clone()
        } else {
            format!("↻ {}", task.title)
        };
        map.entry(day).or_default().push(Entry {
            at: due,
            work: false,
            label: label.clone(),
            task: Some(task),
            projected: false,
        });
        if task.recurrence.is_empty() || task.status == "done" {
            continue;
        }
        let mut at = due;
        for _ in 0..400 {
            let Some(next) = vestra_core::add_recurrence(at, &task.recurrence) else {
                break;
            };
            let Some(day) = day_of(next).filter(|day| *day <= end && next > at) else {
                break;
            };
            at = next;
            map.entry(day).or_default().push(Entry {
                at: next,
                work: false,
                label: label.clone(),
                task: Some(task),
                projected: true,
            });
        }
    }
    for entries in map.values_mut() {
        entries.sort_by_key(|entry| entry.at);
    }
    map
}

fn shift(s: &mut App, step: i32) {
    s.cal.hand.days.clear();
    s.cal.plan = None;
    if matches!(s.cal.span, Span::Week | Span::Day) {
        let days = if s.cal.span == Span::Day { 1 } else { 7 };
        s.cal.selected += Duration::days(i64::from(step) * days);
        s.month = s.cal.selected;
        return;
    }
    let first = s.month.with_day(1).unwrap_or(s.month);
    let moved = if step < 0 {
        first.checked_sub_months(Months::new(1))
    } else {
        first.checked_add_months(Months::new(1))
    };
    s.month = moved.unwrap_or(first);
    s.cal.selected = s.month;
}

pub(super) fn small(label: &str, on: bool, k: &Kit) -> El {
    let mut item = row()
        .h(26.0)
        .px(9.0)
        .gap(6.0)
        .center()
        .radius(7.0)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .hover_fill(k.c.hover);
    if on {
        item = item.border(1.0, k.c.text_base.alpha(0.16));
    }
    item.child(text(label.to_owned()).font(face(11.5, 650.0)).color(if on {
        k.c.text_base
    } else {
        k.c.text_muted
    }))
}

pub(super) fn arrow(glyph: &'static Icon, label: &str, k: &Kit) -> El {
    el().size(26.0, 26.0)
        .center()
        .radius(7.0)
        .border(1.0, k.c.text_base.alpha(0.16))
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 14.0).color(k.c.text_muted))
}

fn head(s: &App, k: &Kit) -> El {
    let week = s.cal.span == Span::Week;
    let filter = match (s.cal.tasks, s.cal.sprints) {
        (true, true) => "Task · Sprint".to_owned(),
        (true, false) => "Task".to_owned(),
        (false, true) => "Sprint".to_owned(),
        (false, false) => t("None").to_owned(),
    };
    let mut line = row()
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(4.0)
        .flex_wrap()
        .center_y()
        .child(
            text(format!("{} {}", month_name(s.month), s.month.year()))
                .font(ui::display(20.0, 750.0))
                .color(k.c.text_base),
        )
        .child(
            arrow(
                &ui::CHEVRON_LEFT,
                if s.cal.span == Span::Day {
                    t("Previous day")
                } else if week {
                    t("Previous week")
                } else {
                    t("Previous month")
                },
                k,
            )
            .key("cal-previous")
            .on_press(|s: &mut App| shift(s, -1)),
        )
        .child(
            arrow(
                &ui::CHEVRON_RIGHT,
                if s.cal.span == Span::Day {
                    t("Next day")
                } else if week {
                    t("Next week")
                } else {
                    t("Next month")
                },
                k,
            )
            .key("cal-next")
            .on_press(|s: &mut App| shift(s, 1)),
        )
        .child(
            small(t("Go to today"), true, k)
                .key("cal-today")
                .on_press(|s: &mut App| {
                    s.cal.hand.days.clear();
                    s.cal.plan = None;
                    s.month = today();
                    s.cal.selected = today();
                }),
        )
        .child(el().grow(1.0));
    for (span, name) in [
        (Span::Month, t("Month")),
        (Span::Week, t("Week")),
        (Span::Day, t("Day")),
        (Span::Agenda, "Agenda"),
    ] {
        line = line.child(
            small(name, s.cal.span == span, k)
                .key(format!("cal-span-{name}"))
                .on_press(move |s: &mut App| {
                    s.cal.hand.days.clear();
                    s.cal.plan = None;
                    if matches!(span, Span::Day | Span::Week) {
                        s.month = s.cal.selected;
                    }
                    s.cal.span = span;
                }),
        );
    }
    line.child(
        row()
            .h(26.0)
            .px(9.0)
            .gap(6.0)
            .center()
            .radius(7.0)
            .border(1.0, k.c.text_base.alpha(0.16))
            .hover_fill(k.c.hover)
            .role("button")
            .label(filter.clone())
            .focusable(true)
            .press_on_return()
            .key("cal-filter")
            .child(icon(&ui::FILTER, 14.0).color(k.c.text_base))
            .children(
                (!s.cal.tasks || !s.cal.sprints)
                    .then(|| text(filter).font(face(11.5, 650.)).color(k.c.text_base)),
            )
            .on_press(|s: &mut App| {
                (s.cal.tasks, s.cal.sprints) = match (s.cal.tasks, s.cal.sprints) {
                    (true, true) => (true, false),
                    (true, false) => (false, true),
                    (false, true) => (false, false),
                    (false, false) => (true, true),
                };
            }),
    )
}

fn event(entry: &Entry, day: NaiveDate, k: &Kit) -> El {
    let ink = entry.ink(k);
    let done = entry.task.is_some_and(|task| task.status == "done");
    let mut words = text(entry.label.clone())
        .font(face(11.0, 600.0).lh(15.0))
        .color(ink)
        .truncate();
    if done {
        words = words.strike(0, entry.label.len(), None);
    }
    let mut item = row()
        .w_full()
        .px(6.0)
        .py(2.0)
        .radius(5.0)
        .fill(if done { k.c.layer_02 } else { ink.alpha(0.14) })
        .child(words);
    if let Some(task) = entry.task {
        let id = task.id;
        item = item
            .key(format!("cal-ev-{id}-{day}"))
            .role("button")
            .label(entry.label.clone())
            .on_press(move |s: &mut App| {
                s.cal.selected = day;
                s.edit_task(id);
            });
        if !entry.projected {
            item = item.on_drag(
                move |s: &mut App, drag: &mut rune::Drag, tx: &mut rune::Tx| {
                    super::calendar_drag::drag_task(s, id, drag, tx)
                },
            );
        }
    }
    item
}

fn cell(
    s: &App,
    day: NaiveDate,
    index: usize,
    entries: Option<&Vec<Entry>>,
    due: &[&(i64, String, Option<i64>)],
    k: &Kit,
) -> El {
    let c = &k.c;
    let max = if s.cal.span == Span::Week { 12 } else { 3 };
    let in_month = day.month() == s.month.month();
    let number = text(day.day().to_string()).font(face(12.0, 650.0).lh(18.0));
    let number = if day == today() {
        el().px(7.0)
            .radius(10.0)
            .fill(c.text_base)
            .child(number.color(c.page))
    } else {
        el().child(number.color(if in_month { c.text_base } else { c.text_faint }))
    };
    let mut item = col()
        .key(format!("day-{day}"))
        .grow(1.0)
        .w(0.0)
        .h_full()
        .px(7.0)
        .py(6.0)
        .gap(3.0)
        .clip_corners([0.0; 4])
        .border_sides([0.0, 1.0, 1.0, 0.0], c.border_muted)
        .role("button")
        .label(super::date_picker::display(day))
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| s.cal.selected = day)
        .on_layout(move |s: &mut App, rect| {
            s.cal.hand.days.insert(day, rect);
        })
        .child(row().pb(1.0).child(number));
    if super::calendar_drag::target(s) == Some(day) {
        item = item.fill(c.text_base.alpha(0.10));
    } else if day == s.cal.selected {
        item = item.fill(c.text_base.alpha(0.05));
    } else if index % 7 > 4 {
        item = item.fill(c.text_base.alpha(0.015));
    }
    let more = |count: usize| {
        text(format!("+{count} {}", t("more")))
            .font(face(11.5, 400.0))
            .color(c.text_faint)
    };
    let count = entries.map_or(0, Vec::len);
    for entry in entries.into_iter().flatten().take(max) {
        item = item.child(event(entry, day, k));
    }
    if count > max {
        item = item.child(more(count - max));
    }
    let room = if s.cal.span == Span::Week {
        12
    } else {
        max.saturating_sub(count).max(1)
    };
    for (_, words, at) in due.iter().take(room) {
        item = item.child(
            row()
                .w_full()
                .px(6.0)
                .py(2.0)
                .gap(4.0)
                .center_y()
                .child(icon(&ui::BELL, 12.0).color(ui::rgb(AMBER)))
                .child(
                    text(format!("{} {words}", clock(at.unwrap_or(0))))
                        .font(face(11.0, 600.0).lh(15.0))
                        .color(ui::rgb(AMBER))
                        .truncate(),
                ),
        );
    }
    if due.len() > room {
        item = item.child(more(due.len() - room));
    }
    item
}

fn dot(ink: Color) -> El {
    el().size(7.0, 7.0).radius(3.5).fill(ink)
}

fn agenda(
    s: &App,
    days: &[NaiveDate],
    map: &HashMap<NaiveDate, Vec<Entry>>,
    saved: &[(i64, String, Option<i64>)],
    k: &Kit,
) -> El {
    let c = &k.c;
    let mut list = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(20.0)
        .py(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
        .scroll(rune::ScrollSpec::default());
    let mut any = false;
    for day in days.iter().filter(|day| day.month() == s.month.month()) {
        let due: Vec<_> = saved
            .iter()
            .filter(|item| item.2.and_then(day_of) == Some(*day))
            .collect();
        let entries = map.get(day);
        if due.is_empty() && entries.is_none() {
            continue;
        }
        any = true;
        let day = *day;
        let mut lines = col().grow(1.0).w(0.0).gap(3.0);
        for (_, words, at) in due {
            lines = lines.child(
                row()
                    .min_h(34.0)
                    .gap(8.0)
                    .center_y()
                    .child(icon(&ui::BELL, 12.0).color(ui::rgb(AMBER)))
                    .child(
                        text(words.clone())
                            .font(face(12.5, 400.0))
                            .color(ui::rgb(AMBER))
                            .truncate()
                            .grow(1.0),
                    )
                    .child(
                        text(clock(at.unwrap_or(0)))
                            .font(face(11.5, 400.0))
                            .color(c.text_faint),
                    ),
            );
        }
        for entry in entries.into_iter().flatten() {
            let mut line = row()
                .min_h(34.0)
                .gap(8.0)
                .center_y()
                .child(dot(entry.ink(k)))
                .child(
                    text(entry.label.clone())
                        .font(face(12.5, 400.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0),
                );
            if let Some(task) = entry.task {
                let id = task.id;
                line = line
                    .key(format!("agenda-{id}-{day}"))
                    .radius(8.0)
                    .hover_fill(c.hover)
                    .on_press(move |s: &mut App| s.edit_task(id))
                    .child(text(code(task)).font(face(11.5, 400.0)).color(c.text_faint));
            }
            lines = lines.child(line);
        }
        let name = if i18n::is_indonesian() {
            DAYS_ID[day.weekday().num_days_from_monday() as usize].to_owned()
        } else {
            day.format("%a").to_string()
        };
        let month: String = month_name(day).chars().take(3).collect();
        list = list.child(
            row()
                .w_full()
                .py(8.0)
                .gap(10.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                .child(
                    el().w(110.0)
                        .pt(9.0)
                        .key(format!("agenda-day-{day}"))
                        .on_press(move |s: &mut App| s.cal.selected = day)
                        .child(ui::eyebrow(&format!("{name}, {} {month}", day.day()), k)),
                )
                .child(lines),
        );
    }
    if !any {
        list = list.child(
            el().py(14.0).child(
                text(t("Nothing scheduled this month."))
                    .font(face(12.5, 400.0))
                    .color(c.text_muted),
            ),
        );
    }
    list
}

pub(super) fn code(task: &Task) -> String {
    if task.requirement.is_empty() {
        format!("TSK-{:03}", task.id)
    } else {
        task.requirement.clone()
    }
}

fn submit(s: &mut App, _: &mut Tx) {
    let words = s.cal.text.text.trim().to_owned();
    if words.is_empty() {
        return;
    }
    let day = s.cal.selected;
    let done = if s.cal.reminder {
        let Some((hour, minute)) = s.cal.time.text.trim().split_once(':') else {
            return;
        };
        let Some(at) = hour
            .parse()
            .ok()
            .zip(minute.parse().ok())
            .and_then(|(hour, minute)| day.and_hms_opt(hour, minute, 0))
            .and_then(|moment| moment.and_local_timezone(Local).single())
        else {
            return;
        };
        add_reminder_at(s, words, Some(at.timestamp()))
    } else {
        s.store
            .write(|connection| {
                vestra_core::create_capture_task(
                    connection,
                    words,
                    "medium".into(),
                    ui::noon(day),
                    String::new(),
                )
            })
            .is_some()
    };
    if done {
        s.cal.text = rune::TextEdit::new("");
    }
}

/// Overlapping timed tasks and reminders closer than 30 minutes on the same day —
/// the conflict warning the Tauri calendar showed.
fn conflicts(
    map: &HashMap<NaiveDate, Vec<Entry>>,
    day: NaiveDate,
    due: &[(i64, String, Option<i64>)],
) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let timed: Vec<&vestra_core::Task> = map
        .get(&day)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.task)
        .filter(|task| task.start_date.is_some() && task.due_date.is_some())
        .collect();
    for left in 0..timed.len() {
        for right in (left + 1)..timed.len() {
            let (a, b) = (timed[left], timed[right]);
            let overlap = a.start_date.unwrap_or(0) < b.due_date.unwrap_or(0)
                && b.start_date.unwrap_or(0) < a.due_date.unwrap_or(0);
            if overlap && a.id != b.id {
                found.push(format!("{} + {}", a.title, b.title));
            }
        }
    }
    let mut times: Vec<(i64, &str)> = due
        .iter()
        .filter_map(|(_, words, at)| at.map(|at| (at, words.as_str())))
        .collect();
    times.sort();
    for index in 1..times.len() {
        if (times[index].0 - times[index - 1].0).abs() < 30 * 60 {
            found.push(format!("{} + {}", times[index - 1].1, times[index].1));
        }
    }
    found.sort();
    found.dedup();
    found.truncate(3);
    found
}

fn side(s: &App, map: &HashMap<NaiveDate, Vec<Entry>>, k: &Kit) -> El {
    let c = &k.c;
    let day = s.cal.selected;
    let label = long_label(day);
    let card = || {
        col()
            .w_full()
            .radius(9.0)
            .fill(c.layer_01)
            .border(1.0, c.border_muted)
    };
    let note = |words: String| {
        text(words)
            .font(face(11.5, 400.0).lh(16.0))
            .color(c.text_faint)
            .w_full()
            .wrap()
    };
    let mut kinds = row().gap(5.0);
    for (reminder, name) in [(false, t("Task")), (true, t("Reminder"))] {
        let on = s.cal.reminder == reminder;
        let mut chip = el()
            .h(20.0)
            .px(8.0)
            .center()
            .radius(6.0)
            .key(format!("cal-kind-{name}"))
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| s.cal.reminder = reminder)
            .child(text(name).font(face(11.0, 600.0)).color(if on {
                c.text_base
            } else {
                c.text_muted
            }));
        chip = if on {
            chip.border(1.0, c.text_base.alpha(0.3))
        } else {
            chip.fill(c.layer_02)
        };
        kinds = kinds.child(chip);
    }
    let empty = s.cal.text.text.trim().is_empty();
    let mut controls = row().w_full().gap(8.0).center_y();
    if s.cal.reminder {
        controls = controls.child(
            el().w(110.0)
                .h(30.0)
                .radius(7.0)
                .fill(c.layer_02)
                .border(1.0, c.border_muted)
                .child(
                    TextInput::new(&s.cal.time)
                        .plain()
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.cal.time)
                        .on_submit(submit)
                        .build(k)
                        .label(t("Time")),
                ),
        );
    }
    controls = controls.child(el().grow(1.0)).child(
        el().h(26.0)
            .px(10.0)
            .center()
            .radius(7.0)
            .fill(ui::rgb("#e5e5e5").alpha(if empty { 0.5 } else { 1.0 }))
            .key("cal-add")
            .role("button")
            .label(t("Add"))
            .focusable(true)
            .press_on_return()
            .on_press_tx(submit)
            .child(
                text(t("Add"))
                    .font(face(11.5, 650.0))
                    .color(ui::rgb("#171717")),
            ),
    );
    let add = card()
        .radius(10.0)
        .px(10.0)
        .py(10.0)
        .gap(8.0)
        .child(kinds)
        .child(
            TextInput::new(&s.cal.text)
                .plain()
                .placeholder(if s.cal.reminder {
                    t("Remind me to…")
                } else {
                    t("New task due on this date")
                })
                .width(None)
                .on_edit(|s: &mut App| &mut s.cal.text)
                .on_submit(submit)
                .build(k)
                .key("cal-add-input"),
        )
        .child(controls);
    let mut panel = col()
        .w(280.0)
        .h_full()
        .px(16.0)
        .py(16.0)
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(
            row()
                .w_full()
                .center_y()
                .child(ui::eyebrow(&label, k))
                .child(el().grow(1.))
                .children((s.cal.span != Span::Day).then(|| {
                    arrow(&ui::TIMER, t("Day"), k)
                        .key("cal-show-day")
                        .on_press(|s: &mut App| {
                            s.cal.span = Span::Day;
                            s.month = s.cal.selected;
                            s.cal.hand.days.clear();
                        })
                })),
        )
        .child(el().h(10.0))
        .child(add)
        .children(
            s.store
                .error
                .as_ref()
                .map(|e| text(e.clone()).color(c.danger.fg).wrap().w_full()),
        );
    let mut due: Vec<_> = reminders(s)
        .into_iter()
        .filter(|item| item.2.and_then(day_of) == Some(day))
        .collect();
    due.sort_by_key(|item| item.2);
    let clashes = conflicts(map, day, &due);
    let mut items = col().w_full().gap(6.0).pt(10.0);
    if !clashes.is_empty() {
        let mut warning = card()
            .px(11.0)
            .py(9.0)
            .gap(4.0)
            .border(1.0, ui::rgb(AMBER).alpha(0.45))
            .child(
                text(t("Possible time conflict"))
                    .font(face(12.0, 700.0))
                    .color(ui::rgb(AMBER)),
            );
        for clash in clashes {
            warning = warning.child(
                text(clash)
                    .font(face(11.5, 400.0))
                    .color(c.text_muted)
                    .w_full()
                    .wrap(),
            );
        }
        items = items.child(warning);
    }
    let has_reminders = !due.is_empty();
    for (id, words, at) in due {
        items = items.child(
            card().px(11.0).py(9.0).child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(icon(&ui::BELL, 12.0).color(c.text_muted))
                    .child(
                        text(clock(at.unwrap_or(0)))
                            .font(face(12.5, 700.0))
                            .color(c.text_base),
                    )
                    .child(
                        text(words.clone())
                            .font(face(12.5, 400.0))
                            .color(c.text_base)
                            .truncate()
                            .grow(1.0),
                    )
                    .child(
                        el().size(22.0, 22.0)
                            .center()
                            .radius(6.0)
                            .hover_fill(c.hover)
                            .key(format!("cal-reminder-delete-{id}"))
                            .role("button")
                            .label(format!("{} {words}", t("Delete reminder")))
                            .on_press(move |s: &mut App| remove_reminder(s, id))
                            .child(icon(&ui::TRASH, 13.0).color(c.text_muted)),
                    ),
            ),
        );
    }
    let entries = map.get(&day);
    if entries.is_none() && !has_reminders {
        items = items.child(note(t("Nothing scheduled on this date.").to_owned()));
    }
    for entry in entries.into_iter().flatten() {
        let Some(task) = entry.task else {
            items = items.child(
                card()
                    .px(11.0)
                    .py(9.0)
                    .child(
                        row().gap(8.0).center_y().child(dot(ui::rgb(OK))).child(
                            text(entry.label.clone())
                                .font(face(12.5, 700.0))
                                .color(c.text_base),
                        ),
                    )
                    .child(
                        el().pl(15.0)
                            .child(note(if entry.work { "Focus" } else { "Sprint" }.to_owned())),
                    ),
            );
            continue;
        };
        let id = task.id;
        let done = task.status == "done";
        let mut check = el().size(15.0, 15.0).radius(4.0).center().border(
            1.5,
            if done {
                ui::rgb(OK)
            } else {
                c.text_base.alpha(0.28)
            },
        );
        if done {
            check = check
                .fill(ui::rgb(OK))
                .child(icon(&ui::CHECK, 10.0).color(c.page));
        }
        if !entry.projected {
            check = check
                .key(format!("cal-check-{id}"))
                .role("checkbox")
                .label(task.title.clone())
                .on_press(move |s: &mut App| s.toggle_done(id));
        }
        let mut detail = format!("{} · {}", clock(entry.at), code(task));
        let estimate = super::estimate::summary(task);
        if !estimate.is_empty() {
            detail.push_str(&format!(" · {estimate}"));
        }
        if let Some(name) = s.store.project_name(task.project_id) {
            detail.push_str(&format!(" · {name}"));
        }
        items = items.child(
            card()
                .px(11.0)
                .py(9.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(check)
                        .child(
                            text(entry.label.clone())
                                .font(face(12.5, 700.0))
                                .color(c.text_base)
                                .truncate()
                                .grow(1.0)
                                .key(format!("cal-open-{id}-{}", entry.projected))
                                .on_press(move |s: &mut App| s.edit_task(id)),
                        )
                        .child(dot(match task.status.as_str() {
                            "done" => ui::rgb(OK),
                            "in_progress" => ui::rgb(AMBER),
                            "review" => ui::rgb("#a78bfa"),
                            "backlog" => ui::rgb("#8b95a5"),
                            _ => ui::rgb(BLUE),
                        })),
                )
                .child(el().w_full().pl(23.0).child(note(detail))),
        );
        if s.cal.span == Span::Day && !done && !entry.projected {
            items = items.child(
                row()
                    .gap(6.0)
                    .child(
                        small(t("Schedule focus"), true, k)
                            .key(format!("plan-{id}"))
                            .on_press(move |s: &mut App| super::planning::start(s, id, day)),
                    )
                    .child(
                        small(t("Reschedule"), false, k)
                            .key(format!("move-{id}"))
                            .on_press(move |s: &mut App| super::planning::reschedule(s, id, day)),
                    ),
            );
        }
    }
    panel = panel.child(items);
    let loose: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| {
            task.due_date.is_none() && !matches!(task.status.as_str(), "done" | "cancelled")
        })
        .collect();
    panel = panel.child(el().h(20.0)).child(
        col()
            .w_full()
            .pt(14.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
            .child(ui::eyebrow(
                &format!("{} {}", t("Tasks without a due date ·"), loose.len()),
                k,
            ))
            .child(
                el().w_full().pt(4.0).pb(8.0).child(note(format!(
                    "{} {label}.",
                    t(
                        "These are not due on the selected date. Drag one onto a date, or click it to make it due on"
                    )
                ))),
            ),
    );
    let mut list = col().w_full().gap(6.0);
    for task in loose {
        let id = task.id;
        list = list.child(
            row()
                .w_full()
                .min_h(34.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(9.0)
                .fill(c.layer_01)
                .border(1.0, c.border_muted)
                .hover_fill(c.hover)
                .key(format!("cal-loose-{id}"))
                .role("button")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    super::planning::drop_on(s, id, s.cal.selected);
                })
                .on_drag(
                    move |s: &mut App, drag: &mut rune::Drag, tx: &mut rune::Tx| {
                        super::calendar_drag::drag_task(s, id, drag, tx)
                    },
                )
                .child(icon(&ui::GRIP, 14.0).color(c.text_faint))
                .child(
                    text(task.title.clone())
                        .font(face(12.5, 400.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0),
                ),
        );
    }
    panel = panel.child(list);
    if s.cal.span != Span::Day {
        panel = panel.child(el().grow(1.0).min_h(10.0)).child(note(
            t("Open Day to schedule work sessions or change a deadline.").to_owned(),
        ));
    }
    panel
}

pub fn calendar(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let days = cells(s.month);
    let end = days.last().copied().unwrap_or(s.month);
    let map = by_day(s, end.max(s.cal.selected));
    let saved = reminders(s);
    let mut main = col().grow(1.0).w(0.0).h_full().child(head(s, k));
    if s.cal.span == Span::Day {
        main = main.child(super::planning::timeline(s, s.cal.selected, k));
    } else if s.cal.span == Span::Agenda {
        main = main.child(agenda(s, &days, &map, &saved, k));
    } else {
        let names = if i18n::is_indonesian() {
            DAYS_ID
        } else {
            DAYS_EN
        };
        let mut heads = row().w_full().h(28.0);
        for name in names {
            heads = heads.child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .h_full()
                    .px(10.0)
                    .center_y()
                    .border_sides([0.0, 1.0, 1.0, 0.0], c.border_muted)
                    .child(ui::eyebrow(name, k)),
            );
        }
        let mut grid = col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
            .child(heads);
        let shown: Vec<NaiveDate> = if s.cal.span == Span::Week {
            let start = s.cal.selected
                - Duration::days(i64::from(s.cal.selected.weekday().num_days_from_monday()));
            (0..7).map(|index| start + Duration::days(index)).collect()
        } else {
            days
        };
        for week in shown.chunks(7) {
            let mut line = row().w_full().grow(1.0).h(0.0).min_h(0.0);
            for (index, day) in week.iter().enumerate() {
                let due: Vec<_> = saved
                    .iter()
                    .filter(|item| item.2.and_then(day_of) == Some(*day))
                    .collect();
                line = line.child(cell(s, *day, index, map.get(day), &due, k));
            }
            grid = grid.child(line);
        }
        main = main.child(grid);
    }
    row()
        .key("page")
        .w_full()
        .h_full()
        .on_layout(|s: &mut App, rect| s.cal.hand.page = rect)
        .child(main)
        .child(super::planning::panel(s, k, layer).unwrap_or_else(|| side(s, &map, k)))
        .children(super::calendar_drag::ghost(s, k))
}

//! Notch: the pill at the top centre of the screen that opens into a panel on hover, as in
//! the desktop app (`notch.tsx`, `notch.css`). It is a second window over the same workspace.

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::focus::clock;
use super::island::{self, Mode, Pill, Shell, Style};
use super::notch_ask;
use super::{calendar, notch_desk, notch_style};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};

/// The collapsed pill when nothing needs attention.
pub use island::{PANEL as PANEL_SIZE, PILL as NOTCH_SIZE};
/// How often the Notch rereads what the main window may have changed.
pub const NOTCH_REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

pub(super) const MEDIA_TAB: usize = 3;
pub(super) const TABS: [(&str, &Icon); 6] = [
    ("Today", &ui::SUN),
    ("Capture", &ui::PLUS),
    ("Focus", &ui::TIMER),
    ("Media", &ui::MUSIC),
    ("Calendar", &ui::CALENDAR),
    ("Ask", &ui::MESSAGE),
];
pub(super) const INK: &str = "#e6e9f5";
pub(super) const AMBER: &str = "#edbe5a";
pub(super) const RED: &str = "#f2716b";
pub(super) const OK: &str = "#4fcf8c";
const REMINDERS: &str = "notch.reminders";
pub(super) const CITY: &str = "notch.weather_city";

#[derive(Clone, Copy, PartialEq)]
pub enum Detail {
    Search,
    Weather,
    Tasks,
    CaptureDate,
    CaptureProject,
    CaptureTime,
    Tray,
}

/// What one Notch window shows, apart from the workspace it shares with the main window.
pub struct Island {
    /// The window's key: `notch` on the primary display, `notch-2`, ... on the others.
    pub key: String,
    /// Where this Notch hangs: its display's top centre in device pixels, and the display's scale.
    pub anchor: Option<(i32, i32, f64)>,
    /// Pill, tucked, stepped aside or open, and the choices from Settings.
    pub shell: Shell,
    pub(super) tray: super::notch_tray::Tray,
    pub tab: usize,
    pub detail: Option<Detail>,
    pub frame: usize,
    pub(super) hero_started: Option<(usize, std::time::Instant)>,
    pub(super) attack_frame: Option<usize>,
    pub reduced_motion: std::cell::Cell<bool>,
    /// What Capture saves: a task, a note or a reminder.
    pub kind: usize,
    /// Selected workspace search filter.
    pub filter: usize,
    /// The city typed into the weather row.
    pub city: rune::TextEdit,
    /// The weather row is asking for another city.
    pub city_edit: bool,
    /// The song, weather and device as last read.
    pub desk: crate::desk::Desk,
    pub lyric_cues: usize,
    pub day: Option<NaiveDate>,
    pub capture_day: Option<NaiveDate>,
    date_start: NaiveDate,
    pub capture_project: Option<i64>,
    pub captured: Vec<Captured>,
    /// The Ask tab's question box, latest answer, and the provider call in flight.
    pub ask_input: rune::TextEdit,
    pub ask_turns: Vec<(String, String)>,
    pub ask_pending: Option<String>,
    pub ask_answer: String,
    pub ask_error: Option<String>,
    pub ask_busy: bool,
    pub ask_inbox: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// false shows the Ask chat inside the Ask tab; true shows the free translator.
    pub ask_translate: bool,
    /// The translator's source box, language choices, latest translation, and call in flight.
    pub tr_input: rune::TextEdit,
    /// 0 is automatic; otherwise one more than the language's index in `LANGS`.
    pub tr_source: usize,
    /// Index into the target language list in `notch_ask`.
    pub tr_target: usize,
    /// The language picker's search text.
    pub tr_language: rune::TextEdit,
    pub tr_output: String,
    pub tr_meta: String,
    pub tr_error: Option<String>,
    pub tr_busy: bool,
    pub tr_inbox: Option<std::sync::mpsc::Receiver<Result<(String, String), String>>>,
    /// The hotkey chord serial this window last answered, and an Ask opening left
    /// waiting for the window to finish unhiding.
    pub summon_seen: u64,
    pub summon_open: bool,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            key: "notch".to_owned(),
            anchor: None,
            shell: Shell::default(),
            tray: Default::default(),
            tab: 0,
            detail: None,
            frame: 0,
            hero_started: None,
            attack_frame: None,
            reduced_motion: Default::default(),
            kind: 0,
            filter: 0,
            city: rune::TextEdit::default(),
            city_edit: false,
            desk: crate::desk::Desk::default(),
            lyric_cues: 0,
            day: None,
            capture_day: None,
            date_start: ui::today(),
            capture_project: None,
            captured: Vec::new(),
            ask_input: rune::TextEdit::default(),
            ask_turns: Vec::new(),
            ask_pending: None,
            ask_answer: String::new(),
            ask_error: None,
            ask_busy: false,
            ask_inbox: None,
            ask_translate: false,
            tr_input: rune::TextEdit::default(),
            tr_source: 0,
            tr_target: 1,
            tr_language: rune::TextEdit::default(),
            tr_output: String::new(),
            tr_meta: String::new(),
            tr_error: None,
            tr_busy: false,
            tr_inbox: None,
            summon_seen: 0,
            summon_open: false,
        }
    }
}

impl Island {
    /// The panel state named on the command line: `open`, then a tab name.
    pub fn shown(words: &[String]) -> Self {
        let named = |name: &str| words.iter().any(|word| word.eq_ignore_ascii_case(name));
        let mut shell = Shell::default();
        if named("open") {
            shell.mode = Mode::Open;
        }
        Self {
            shell,
            detail: if named("search") {
                Some(Detail::Search)
            } else if named("weather") {
                Some(Detail::Weather)
            } else if named("tray") {
                Some(Detail::Tray)
            } else {
                None
            },
            ask_translate: named("translate"),
            kind: if named("reminder") {
                2
            } else if named("note") {
                1
            } else {
                0
            },
            tab: TABS.iter().position(|(name, _)| named(name)).unwrap_or(0),
            ..Self::default()
        }
    }
}

pub(super) fn ink(alpha: f32) -> Color {
    Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

pub(super) fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh((size * 1.35).round())
}

pub(super) struct Buckets<'a> {
    pub overdue: Vec<&'a Task>,
    pub today: Vec<&'a Task>,
    pub done_today: usize,
}

pub(super) fn buckets(tasks: &[Task]) -> Buckets<'_> {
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
    }
}

/// How many open tasks are overdue and due today.
pub(super) fn due_counts(s: &App) -> (usize, usize) {
    let mut overdue = 0;
    let mut today = 0;
    let now = ui::today();
    for task in s.store.tasks.iter().filter(|task| is_open(task)) {
        if let Some(day) = task.due_date.and_then(day_of) {
            overdue += usize::from(day < now);
            today += usize::from(day == now);
        }
    }
    (overdue, today)
}

/// The size the window should have for what it shows now.
pub fn wanted_size(s: &App) -> (f32, f32) {
    s.island.shell.frame(island::pill(s))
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

pub struct Captured {
    title: String,
    target: Option<crate::NotchJump>,
}

fn capture(s: &mut App, tx: &mut Tx) {
    if s.new_task.text.trim().is_empty() || s.store.location_changed() {
        return;
    }
    if s.island.capture_project.is_some() && (s.store.stale() || s.store.external_changes()) {
        s.store.reload();
    }
    let project = capture_project(s);
    if s.island.capture_project != project {
        s.island.capture_project = None;
        s.store.error = Some(t("Project unavailable. Choose another project.").to_owned());
        return;
    }
    let Some(item) = save_capture(s, project) else {
        return;
    };
    s.island.captured.insert(0, item);
    s.island.captured.truncate(3);
    s.new_task = rune::TextEdit::new("");
    s.remind_time = rune::TextEdit::new("");
    s.nv.source = None;
    s.island.capture_day = None;
    super::focus::wake_windows();
    tx.request_poll();
}

fn capture_project(s: &App) -> Option<i64> {
    s.island.capture_project.filter(|id| {
        s.store
            .projects
            .iter()
            .any(|p| p.id == *id && p.status != "archived")
    })
}

fn save_capture(s: &mut App, project: Option<i64>) -> Option<Captured> {
    if s.island.kind == 1 {
        let (first, rest) = super::notes_source::split_capture(&s.new_task.text);
        let note = s.store.write(|db| {
            vestra_core::create_note(db, first, String::new(), String::new(), rest, None, project)
        })?;
        return Some(Captured {
            title: note.title,
            target: Some(crate::NotchJump::Note(note.id)),
        });
    }
    let words = s.new_task.text.trim().to_owned();
    let quick = capture_input(s);
    let Ok(due) = capture_due(s, quick.due) else {
        s.store.error = Some(t("Enter a valid date and time (HH:MM).").to_owned());
        return None;
    };
    if s.island.kind == 2 {
        return insert_reminder(s, words.clone(), due, project).then_some(Captured {
            title: words,
            target: None,
        });
    }
    if quick.title.is_empty() {
        s.store.error = Some(t("A task needs a title").to_owned());
        return None;
    }
    let task = s.store.write(|db| {
        vestra_core::create_capture_task_in_project(
            db,
            quick.title,
            quick.priority.into(),
            due,
            quick.repeat.into(),
            project,
        )
    })?;
    Some(Captured {
        title: task.title,
        target: Some(crate::NotchJump::Task(task.id)),
    })
}

fn claim_alert(db: &rusqlite::Connection, id: i64, now: i64) -> Result<bool, String> {
    db.execute(
        "UPDATE work_blocks SET remind=0 WHERE id=?1 AND remind=1
         AND starts_at BETWEEN ?2 AND ?2+300
         AND task_id IN (SELECT id FROM tasks WHERE deleted_at IS NULL AND status NOT IN ('done','cancelled'))",
        [id, now],
    ).map(|changed| changed == 1).map_err(|e| e.to_string())
}

pub fn tick_alerts(s: &mut App, tx: &mut Tx) -> bool {
    let now = Local::now().timestamp();
    let Some(block) = s.store.planned.iter().find(|b| b.remind && b.start >= now) else {
        return false;
    };
    let wait = block.start - 300 - now;
    if wait > 0 {
        tx.wake_after(std::time::Duration::from_secs(wait as u64));
        return false;
    }
    // Main and all Notch windows can wake for the same session.
    let (id, message) = (
        block.id,
        format!("{} · {}", calendar::clock(block.start), block.title),
    );
    if s.store.write(|db| claim_alert(db, id, now)) == Some(true) {
        crate::tray::notify("Vestra Focus", &message);
    }
    true
}

pub fn reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
    let mut items: Vec<_> = saved_reminders(s)
        .into_iter()
        .map(|item| {
            let text = match s.store.project_name(item.project_id) {
                Some(name) => format!("{name} · {}", item.text),
                None => item.text,
            };
            (item.id, text, item.at)
        })
        .collect();
    items.extend(
        s.store
            .planned
            .iter()
            .filter(|b| b.remind && b.start >= Local::now().timestamp())
            .map(|b| (-b.id, format!("Focus · {}", b.title), Some(b.start - 300))),
    );
    items
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Reminder {
    id: i64,
    text: String,
    at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
}

/// A saved note as the Fast note widget edits it: the words as typed, without the project name.
pub struct FastNote {
    pub id: i64,
    pub text: String,
    pub shown: String,
    pub at: Option<i64>,
    pub color: Option<String>,
}

pub fn fast_notes(s: &App) -> Vec<FastNote> {
    saved_reminders(s)
        .into_iter()
        .map(|item| FastNote {
            id: item.id,
            shown: match s.store.project_name(item.project_id) {
                Some(name) => format!("{name} · {}", item.text),
                None => item.text.clone(),
            },
            text: item.text,
            at: item.at,
            color: item.color,
        })
        .collect()
}

pub fn add_note(s: &mut App, text: String, at: Option<i64>, color: Option<&str>) -> bool {
    edit_reminders(s, |items| {
        let id = items
            .iter()
            .filter_map(|item| item["id"].as_i64())
            .max()
            .unwrap_or(0)
            + 1;
        items.push(serde_json::json!(Reminder {
            id,
            text,
            at,
            project_id: None,
            color: color.map(str::to_owned),
        }));
    })
}

/// Rewrite a note. A time changed in the words moves the reminder, which may then be announced again.
pub fn update_note(s: &mut App, id: i64, text: String, color: Option<&str>) -> bool {
    edit_reminders(s, |items| {
        let Some(item) = items
            .iter_mut()
            .find(|item| item["id"].as_i64() == Some(id))
        else {
            return;
        };
        if item["text"].as_str() != Some(&text) {
            let at = time_in(&text);
            // The same clock time in the old words means the reminder was not moved.
            if at != item["text"].as_str().and_then(time_in) {
                item["at"] = serde_json::json!(at);
                if let Some(fields) = item.as_object_mut() {
                    fields.remove("alerted");
                }
            }
            item["text"] = serde_json::json!(text);
        }
        if let Some(fields) = item.as_object_mut() {
            match color {
                Some(color) => {
                    fields.insert("color".to_owned(), serde_json::json!(color));
                }
                None => {
                    fields.remove("color");
                }
            }
        }
    })
}

fn saved_reminders(s: &App) -> Vec<Reminder> {
    let saved = s.store.setting(REMINDERS).unwrap_or_default();
    serde_json::from_str::<Vec<serde_json::Value>>(&saved)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect()
}

pub(super) fn reminder_times(
    db: &rusqlite::Connection,
    scope: Option<i64>,
) -> Result<Vec<i64>, String> {
    let err = |e: rusqlite::Error| e.to_string();
    db.prepare(
        "SELECT json_extract(r.value,'$.at') FROM settings s, json_each(s.value) r
         WHERE s.key=?1 AND (?2 IS NULL OR json_extract(r.value,'$.project_id')=?2)
         AND json_type(r.value,'$.at')='integer'",
    )
    .map_err(err)?
    .query_map(rusqlite::params![REMINDERS, scope], |row| row.get(0))
    .map_err(err)?
    .collect::<rusqlite::Result<Vec<_>>>()
    .map_err(err)
}

// Read under the write lock so simultaneous captures keep both reminders.
// Edit only the affected records, preserving unknown fields from other versions.
fn edit_reminders(s: &mut App, edit: impl FnOnce(&mut Vec<serde_json::Value>)) -> bool {
    s.store
        .write(|db| {
            vestra_core::immediate_write(db, |tx| {
                let mut items = match vestra_core::read_setting(tx, REMINDERS)? {
                    Some(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string())?,
                    None => Vec::new(),
                };
                edit(&mut items);
                let value = serde_json::to_string(&items).map_err(|e| e.to_string())?;
                vestra_core::write_setting(tx, REMINDERS, &value)
            })
        })
        .is_some()
}

/// How long a reminder may be late and still be announced; older ones are settled quietly.
const ALERT_LATE: i64 = 600;

fn alert_due(item: &serde_json::Value, now: i64) -> bool {
    item["alerted"].as_bool() != Some(true) && item["at"].as_i64().is_some_and(|at| at <= now)
}

/// Whether a timed reminder is waiting to be announced, and the seconds until the next one.
pub(super) fn unalerted_reminders(s: &App, now: i64) -> (bool, Option<i64>) {
    let saved = s.store.setting(REMINDERS).unwrap_or_default();
    let items = serde_json::from_str::<Vec<serde_json::Value>>(&saved).unwrap_or_default();
    let due = items.iter().any(|item| alert_due(item, now));
    let next = items
        .iter()
        .filter(|item| item["alerted"].as_bool() != Some(true))
        .filter_map(|item| item["at"].as_i64())
        .filter(|at| *at > now)
        .min()
        .map(|at| at - now);
    (due, next)
}

/// Marks due reminders as announced and returns the words of those this window should
/// announce. The mark is made under the write lock, so only one window gets each.
pub(super) fn claim_reminder_alerts(s: &mut App, now: i64) -> Vec<String> {
    let mut words = Vec::new();
    edit_reminders(s, |items| {
        for item in items.iter_mut().filter(|item| alert_due(item, now)) {
            if item["at"].as_i64().is_some_and(|at| now - at <= ALERT_LATE)
                && let Some(text) = item["text"].as_str()
            {
                words.push(text.to_owned());
            }
            item["alerted"] = serde_json::Value::Bool(true);
        }
    });
    words
}

/// A time written as `14:30` in the words, as today's timestamp (tomorrow's once it has passed).
pub fn time_in(words: &str) -> Option<i64> {
    let at = words.split_whitespace().find_map(|word| {
        // "14:30." at the end of a sentence is still 14:30; a signed "-05:00" is an offset.
        let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !"+-−".contains(c));
        let (hour, minute) = word.split_once(':')?;
        chrono::NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
    })?;
    let now = Local::now();
    let mut day = now.date_naive();
    if at <= now.time() {
        day += Duration::days(1);
    }
    day.and_time(at)
        .and_local_timezone(Local)
        .single()
        .map(|moment| moment.timestamp())
}

pub fn add_reminder_at(s: &mut App, words: String, at: Option<i64>) -> bool {
    insert_reminder(s, words, at, None)
}

fn insert_reminder(s: &mut App, text: String, at: Option<i64>, project_id: Option<i64>) -> bool {
    edit_reminders(s, |items| {
        let id = items
            .iter()
            .filter_map(|item| item["id"].as_i64())
            .max()
            .unwrap_or(0)
            + 1;
        items.push(serde_json::json!(Reminder {
            id,
            text,
            at,
            project_id,
            color: None,
        }));
    })
}

/// Adds a reminder and returns its number, so it can be taken back.
pub(super) fn remind_about(s: &mut App, text: String, at: i64, project: Option<i64>) -> Option<i64> {
    let added = insert_reminder(s, text, Some(at), project);
    added.then(|| saved_reminders(s).iter().map(|item| item.id).max()).flatten()
}

pub fn remove_reminder(s: &mut App, id: i64) {
    if id < 0 {
        s.store.write(|db| {
            db.execute("UPDATE work_blocks SET remind=0 WHERE id=?1", [-id])
                .map_err(|e| e.to_string())
        });
        return;
    }
    edit_reminders(s, |items| {
        items.retain(|item| item["id"].as_i64() != Some(id))
    });
}

/// The dark surface the pill and the panel share, by the style picked in Settings.
pub(super) fn surface(shape: El, prefs: &island::Prefs, round: f32, keyed: bool) -> El {
    let shape = notch_style::tint(shape, prefs.theme, prefs.style == Style::Glass && !keyed);
    match prefs.style {
        Style::Bar => shape.corners([0.0, 0.0, round, round]),
        Style::Island => shape.radius(round).border(1.0, ink(0.09)),
        Style::Glass => shape.radius(round).border(1.0, ink(0.2)),
    }
}

/// One lyric line in the collapsed pill. The equalizer sits only on the left, so the line
/// needs a matching spacer on the right; otherwise the words centre over the space left of
/// the pill, not over the pill itself, and the lyric reads off-centre. The text must fill
/// its flexible slot too: `align` centres inside the text box, not in the pill around it.
fn lyric_line(words: &str, cue: usize) -> El {
    row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(notch_desk::bars())
        .child(notch_desk::roll(
            el().grow(1.0).min_w(0.0).child(
                text(words.to_owned())
                    .font(face(11.5, 650.0))
                    .color(ui::rgb(INK))
                    .w_full()
                    .truncate()
                    .align(rune::Align::Center),
            ),
            cue,
        ))
        .child(el().size(18.0, 14.0))
}

fn level_line(level: crate::desk::levels::Level, motion: bool) -> El {
    use crate::desk::levels::Kind;
    static POP: [rune::Beat; 3] = [
        rune::Beat::new(0.0).scale(0.8),
        rune::Beat::new(0.11).scale(1.15),
        rune::Beat::new(0.24),
    ];
    let (glyph, label, color) = match level.kind {
        Kind::Brightness => (&ui::SUN, t("Brightness"), ui::rgb(AMBER)),
        Kind::Volume if level.muted => (&ui::MUTED, t("Muted"), ink(0.65)),
        Kind::Volume => (&ui::VOLUME, t("Volume"), ui::rgb(INK)),
    };
    let value = if level.muted {
        t("Muted").to_owned()
    } else {
        format!("{}%", level.value)
    };
    let mut symbol = el()
        .size(18.0, 18.0)
        .center()
        .child(icon(glyph, 17.0).color(color));
    if motion {
        symbol = symbol
            .sequence(rune::Sequence::new(&POP))
            .key(label.to_owned());
    }
    row()
        .center_y()
        .gap(9.0)
        .label(format!("{label} · {value}"))
        .child(symbol)
        .child(
            el().size(94.0, 5.0).radius(2.5).fill(ink(0.18)).child(
                el().size(94.0 * level.fraction(motion), 5.0)
                    .radius(2.5)
                    .fill(color),
            ),
        )
        .child(
            text(value)
                .w(44.0)
                .font(face(11.5, 650.0))
                .color(ui::rgb(INK)),
        )
}

pub(super) fn idle_line(prefs: &island::Prefs, sky: &crate::desk::Sky, island: &Island) -> El {
    let reduced = island.reduced_motion.get();
    let frame = if reduced { 0 } else { island.frame };
    if let Some(hero) = prefs.clock_hero() {
        let attack = if reduced { None } else { island.attack_frame };
        return notch_style::hero_clock(
            hero,
            frame,
            attack,
            &Local::now().format("%H:%M").to_string(),
        );
    }
    let mut line = row().gap(8.0).center();
    if prefs.idle_text {
        line = line.child(
            text(Local::now().format("%H:%M").to_string())
                .font(face(14.0, 650.0))
                .color(Color::WHITE),
        );
    }
    match (prefs.idle, sky) {
        (notch_style::Idle::Animal, _) => line.child(notch_style::pet(prefs.pet, frame)),
        (notch_style::Idle::Weather, crate::desk::Sky::Known(weather)) => {
            line = line.child(notch_style::weather(
                weather.code,
                weather.day,
                frame,
                prefs.weather_icons,
                notch_style::WeatherSlot::Compact,
            ));
            if prefs.idle_text {
                line = line.child(
                    text(format!("{}°", weather.temperature.round() as i64))
                        .font(face(11.5, 650.0))
                        .color(Color::WHITE),
                );
            }
            line
        }
        _ if !prefs.idle_text => line.child(icon(&ui::CLOCK, 18.0).color(Color::WHITE)),
        _ => line,
    }
}

fn reminder_text(overdue: usize, today: usize) -> (String, Option<String>) {
    if overdue > 0 {
        let extra = (today > 0).then(|| format!("· {} {}", today, t("today")));
        (format!("{} {}", overdue, t("overdue")), extra)
    } else {
        let label = if today == 1 {
            t("task today")
        } else {
            t("tasks today")
        };
        (format!("{today} {label}"), None)
    }
}

pub(super) fn reminder_width(overdue: usize, today: usize) -> f32 {
    // Window clipping, pointer checks and drawing all use the same measurement.
    thread_local! {
        static LAST: std::cell::Cell<Option<((usize, usize, bool), f32)>> = const { std::cell::Cell::new(None) };
    }
    let key = (overdue, today, crate::i18n::is_indonesian());
    if let Some((previous, width)) = LAST.get()
        && previous == key
    {
        return width;
    }
    let (main, extra) = reminder_text(overdue, today);
    let mut width =
        2.0 * 12.0 + 6.0 + 8.0 + rune::text::measure(&main, &[], face(11.5, 650.0), None).0;
    if let Some(extra) = extra {
        width += 8.0 + rune::text::measure(&extra, &[], face(10.5, 500.0), None).0;
    }
    let width = (width + 4.0).ceil().max(island::PILL.0);
    LAST.set(Some((key, width)));
    width
}

fn pill(s: &App) -> El {
    let small = |words: String| text(words).font(face(10.5, 500.0)).color(ink(0.5));
    let mut line = row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .justify_center();
    let state = island::pill(s);
    match state {
        Pill::Level => {
            if let Some(level) = s.island.desk.level {
                line = level_line(level, !s.island.reduced_motion.get());
            }
        }
        Pill::Focus => {
            let title = s
                .timer
                .task
                .and_then(|id| s.store.task(id))
                .map_or_else(|| t("Free session").to_owned(), |task| task.title.clone());
            let total = s.timer.total().max(1) as f32;
            let done = 1.0 - s.timer.shown as f32 / total;
            let tone = ui::rgb(if s.timer.on_break { OK } else { AMBER });
            line = line
                .child(icon(&ui::TIMER, 13.0).color(tone))
                .child(
                    text(clock(s.timer.shown))
                        .font(face(13.0, 700.0))
                        .color(tone),
                )
                .child(el().grow(1.0).min_w(0.0).child(small(title).truncate()))
                .child(
                    el().size(28.0, 3.0).radius(2.0).fill(ink(0.25)).child(
                        el().size(28.0 * done.clamp(0.0, 1.0), 3.0)
                            .radius(2.0)
                            .fill(tone),
                    ),
                );
        }
        Pill::Tasks { overdue, today } => {
            let (main, extra) = reminder_text(overdue, today);
            let color = if overdue > 0 { RED } else { OK };
            line = line
                .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(color)))
                .child(text(main).font(face(11.5, 650.0)).color(ui::rgb(INK)));
            if let Some(extra) = extra {
                line = line.child(small(extra));
            }
        }
        Pill::Lyric => {
            let words = s.island.desk.lyric().map_or("", |(_, line, _)| line);
            line = lyric_line(words, s.island.lyric_cues);
        }
        Pill::Idle | Pill::Clock | Pill::Sky => {
            line = idle_line(&s.island.shell.prefs, &s.island.desk.sky, &s.island);
        }
    }
    row()
        .w_full()
        .h(NOTCH_SIZE.1)
        .px(if state.idle() { 8.0 } else { 12.0 })
        .center()
        .role("button")
        .label(t("Open the notch panel"))
        .child(line)
        .on_press_tx(island::toggle_panel)
}

/// The thin line a tucked or stepped-aside Notch leaves; a click brings the pill back.
fn handle() -> El {
    el().w_full()
        .h_full()
        .fill(Color::BLACK.alpha(0.01))
        .child(
            row().w_full().center().child(
                el().size(44.0, 3.0)
                    .corners([0.0, 0.0, 3.0, 3.0])
                    .fill(ink(0.45)),
            ),
        )
        .on_press_tx(island::handle)
}

fn link(words: &'static str, target: crate::Page) -> El {
    el().child(hint(format!("{} ↗", t(words))))
        .role("button")
        .label(t(words))
        .focusable(true)
        .press_on_return()
        .on_press_tx(move |_: &mut App, tx| {
            crate::open_in_main(crate::NotchJump::Page(target), tx);
        })
}

/// A bordered field with a leading icon, as the desktop Notch draws its inputs.
pub(super) fn boxed(glyph: &'static Icon, input: TextInput, k: &Kit, tall: f32) -> El {
    row()
        .w_full()
        .h(tall)
        .gap(8.0)
        .px(10.0)
        .center_y()
        .radius(10.0)
        .fill(ink(0.04))
        .border(1.0, ink(0.12))
        .child(icon(glyph, 14.0).color(ink(0.5)))
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .child(input.plain().width(None).build(k).key("notch-field")),
        )
}

pub(super) fn hint(words: impl Into<String>) -> El {
    text(words.into()).font(face(12.0, 480.0)).color(ink(0.70))
}

fn foot(left: String, right: Option<(&'static str, crate::Page)>) -> El {
    let mut line = row()
        .w_full()
        .center_y()
        .child(hint(left))
        .child(el().grow(1.0));
    if let Some((words, target)) = right {
        line = line.child(link(words, target).key(words));
    }
    line
}

pub(super) fn scroll(body: El) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(body)
}

pub(super) fn heading(words: &str) -> El {
    text(words.to_owned())
        .font(face(14.0, 650.0))
        .color(ink(0.96))
}

pub(super) fn action(name: &str) -> El {
    el().h(32.0)
        .px(14.0)
        .center()
        .radius(8.0)
        .fill(ink(0.96))
        .hover_fill(ink(0.85))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(name.to_owned())
                .font(face(12.5, 650.0))
                .color(Color::BLACK),
        )
}

fn start_focus(s: &mut App, task: Option<i64>, tx: &mut Tx) {
    s.island.tab = 2;
    let active = s.timer.running.is_some() || s.timer.paused.is_some();
    if active && (s.timer.on_break || s.timer.task != task) {
        return;
    }
    if s.timer.on_break {
        s.timer.on_break = false;
        s.timer.clear();
    }
    s.timer.task = task;
    if s.timer.running.is_none() {
        s.timer.start();
    }
    tx.request_poll();
}

fn check(id: i64, title: &str) -> El {
    el().size(15.0, 15.0)
        .radius(7.5)
        .focusable(true)
        .press_on_return()
        .border(1.5, ink(0.35))
        .role("checkbox")
        .label(format!("{}: {title}", t("Mark done")))
        .on_press(move |s: &mut App| s.toggle_done(id))
        .key(format!("notch-done-{id}"))
}

pub(super) fn tool(glyph: &'static Icon, name: String) -> El {
    el().size(28.0, 28.0)
        .focusable(true)
        .press_on_return()
        .radius(6.0)
        .center()
        .hover_fill(ink(0.1))
        .child(icon(glyph, 16.0).color(ink(0.76)))
        .role("button")
        .label(name)
}

fn plate() -> El {
    row().w_full().min_h(37.0).gap(10.0).center_y()
}

pub(super) fn title_of(words: &str) -> El {
    el().grow(1.0).min_w(0.0).child(
        text(words.to_owned())
            .font(face(13.0, 500.0))
            .color(ui::rgb(INK))
            .truncate(),
    )
}

fn task_row(task: &Task, when: String, late: bool) -> El {
    let id = task.id;
    plate()
        .child(check(id, &task.title))
        .child(
            title_of(&task.title)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(task.title.clone())
                .on_press_tx(move |_: &mut App, tx| {
                    crate::open_in_main(crate::NotchJump::Task(id), tx)
                })
                .key(format!("notch-open-task-{id}")),
        )
        .child(hint(when).color(if late { ui::rgb(RED) } else { ink(0.72) }))
        .child(
            tool(&ui::PLAY, format!("{}: {}", t("Start focus"), task.title))
                .on_press_tx(move |s: &mut App, tx| start_focus(s, Some(id), tx))
                .key(format!("notch-play-{id}")),
        )
        .key(format!("notch-task-{id}"))
}

fn reminder_row(id: i64, words: &str, at: Option<i64>, when: String) -> El {
    let due = at.is_some_and(|at| at <= Local::now().timestamp());
    plate()
        .child(icon(&ui::BELL, 15.0).color(ink(0.7)))
        .child(title_of(words))
        .child(hint(when).color(if due { ui::rgb(RED) } else { ink(0.72) }))
        .child(
            tool(&ui::CHECK, format!("{}: {words}", t("Mark done")))
                .on_press(move |s: &mut App| remove_reminder(s, id))
                .key(format!("notch-reminder-done-{id}")),
        )
        .key(format!("notch-reminder-{id}"))
}

pub(super) fn divider() -> El {
    el().w(1.0).h(62.0).fill(ink(0.14))
}

fn today_tab(s: &App) -> El {
    row()
        .w_full()
        .h_full()
        .gap(20.0)
        .center_y()
        .child(clock_and_weather(s))
        .child(divider())
        .child(col().grow(1.0).min_w(0.0).h_full().child(agenda(s)))
}

fn agenda(s: &App) -> El {
    let mut found = buckets(&s.store.tasks);
    let mut items = reminders(s);
    let count = found.overdue.len() + found.today.len();
    if count == 0 && items.is_empty() {
        let mut empty = row().w_full().h_full().center().gap(22.0);
        let prefs = s.island.shell.prefs;
        if prefs.idle == notch_style::Idle::Animal {
            empty = empty.child(notch_style::pet(prefs.pet, s.island.frame).size(64.0, 47.0));
        }
        return empty.child(
            col()
                .gap(8.0)
                .child(heading(t("All caught up for today")).font(face(17.0, 670.0)))
                .child(
                    row()
                        .gap(12.0)
                        .center_y()
                        .child(
                            action(t("Add task"))
                                .on_press(|s: &mut App| {
                                    s.island.tab = 1;
                                    s.island.kind = 0;
                                })
                                .key("notch-add-task"),
                        )
                        .child(
                            el().h(32.0)
                                .center()
                                .child(hint(t("View tomorrow")))
                                .role("button")
                                .label(t("View tomorrow"))
                                .focusable(true)
                                .press_on_return()
                                .on_press(|s: &mut App| {
                                    s.island.tab = 4;
                                    s.island.day = Some(ui::today() + Duration::days(1));
                                })
                                .key("notch-tomorrow"),
                        ),
                ),
        );
    }
    // Today has 88 points above the tabs. Keep the summary outside the scrolling rows.
    let row_height = 32.0;
    let total = count + found.done_today;
    let progress = format!("{} {} {total} {}", found.done_today, t("of"), t("done"));
    let summary = if total == 0 {
        heading(t("Reminders"))
    } else if items.is_empty() {
        hint(progress)
    } else {
        hint(format!(
            "{progress}  ·  {} ({})",
            t("Reminders"),
            items.len()
        ))
        .truncate()
    };
    let header = row()
        .w_full()
        .h(24.0)
        .gap(8.0)
        .center_y()
        .child(el().grow(1.0).min_w(0.0).child(summary))
        .child(link("Open Today", crate::Page::Today).key("Open Today"));
    let mut body = col().w_full();
    found.today.sort_by_key(|task| task.due_date);
    for task in found.overdue.into_iter().chain(found.today) {
        let Some(at) = task.due_date else { continue };
        let Some(day) = day_of(at) else { continue };
        let days = (ui::today() - day).num_days();
        let late = days > 0;
        let when = if late {
            if days == 1 {
                t("Yesterday").to_owned()
            } else {
                format!("{days}{}", t("d late"))
            }
        } else {
            calendar::clock(at)
        };
        body = body.child(task_row(task, when, late).min_h(row_height));
    }
    if !items.is_empty() {
        items.sort_by_key(|item| item.2.unwrap_or(i64::MAX));
        for (id, words, at) in items {
            let when = at
                .and_then(|at| Local.timestamp_opt(at, 0).single())
                .map_or_else(String::new, |moment| {
                    if moment.date_naive() == ui::today() {
                        moment.format("%H:%M").to_string()
                    } else {
                        moment.format("%-d %b %H:%M").to_string()
                    }
                });
            body = body.child(reminder_row(id, &words, at, when).min_h(row_height));
        }
    }
    col().w_full().h_full().child(header).child(scroll(body))
}

fn calendar_tab(s: &App) -> El {
    let first = ui::today();
    let days = if crate::i18n::is_indonesian() {
        calendar::DAYS_ID
    } else {
        calendar::DAYS_EN
    };
    let range = first..=first + Duration::days(6);
    let selected = s.island.day.filter(|day| range.contains(day));
    let mut events = Vec::new();
    for task in s.store.tasks.iter().filter(|task| is_open(task)) {
        if let Some(at) = task.due_date {
            events.push((at, Some(task), None));
        }
    }
    for (id, words, at) in reminders(s) {
        if let Some(at) = at {
            events.push((at, None, Some((id, words))));
        }
    }
    events.retain(|event| day_of(event.0).is_some_and(|day| range.contains(&day)));
    events.sort_by_key(|event| event.0);
    let mut week = row().w_full().gap(3.0);
    let mut agenda = col().w_full();
    let mut empty = true;
    for offset in 0..7 {
        let day = first + Duration::days(offset);
        let on = selected == Some(day);
        let today = day == first;
        let weekday = days[day.weekday().num_days_from_monday() as usize];
        let background = if on {
            ink(0.95)
        } else if today {
            ui::rgb(AMBER)
        } else {
            ink(0.0)
        };
        let mut has_events = false;
        for (at, task, reminder) in events.iter().filter(|event| day_of(event.0) == Some(day)) {
            has_events = true;
            if selected.is_some_and(|pick| pick != day) {
                continue;
            }
            empty = false;
            let when = if selected.is_some() {
                calendar::clock(*at)
            } else {
                format!(
                    "{} {}",
                    day.day(),
                    calendar::month_name(day)
                        .chars()
                        .take(3)
                        .collect::<String>()
                )
            };
            if let Some(task) = task {
                agenda = agenda.child(task_row(task, when, false));
            } else if let Some((id, words)) = reminder {
                agenda = agenda.child(reminder_row(*id, words, Some(*at), when));
            }
        }
        week = week.child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(5.0)
                .center()
                .radius(8.0)
                .hover_fill(ink(0.06))
                .child(if today {
                    text(weekday).font(face(12.0, 750.0)).color(ui::rgb(AMBER))
                } else {
                    hint(weekday)
                })
                .child(
                    el().size(28.0, 28.0)
                        .center()
                        .radius(14.0)
                        .fill(background)
                        .child(
                            text(day.day().to_string())
                                .font(face(13.0, 600.0))
                                .color(if on || today { Color::BLACK } else { ink(0.9) }),
                        ),
                )
                .child(
                    el().size(4.0, 4.0)
                        .radius(2.0)
                        .fill(ui::rgb(AMBER).alpha(if has_events { 1.0 } else { 0.0 })),
                )
                .role("button")
                .label(if today {
                    format!("{} · {}", t("Today"), calendar::long_label(day))
                } else {
                    calendar::long_label(day)
                })
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    s.island.day = (s.island.day != Some(day)).then_some(day)
                })
                .key(format!("notch-day-{offset}")),
        );
    }
    if empty {
        agenda = agenda.child(hint(t(if selected.is_some() {
            "Nothing due on this day."
        } else {
            "Nothing due in the next 7 days."
        })));
    }
    let label = selected.map_or_else(|| t("Next 7 days").to_owned(), calendar::long_label);
    let toggle = t(if selected.is_some() {
        "All days"
    } else {
        "Today"
    });
    row()
        .w_full()
        .h_full()
        .gap(18.0)
        .center_y()
        .child(
            col()
                .w(310.0)
                .gap(4.0)
                .child(heading(&format!(
                    "{} {}",
                    calendar::long_label(first),
                    first.year()
                )))
                .child(week),
        )
        .child(divider())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(heading(&label).truncate())
                        .child(el().grow(1.0))
                        .child(
                            el().h(24.0)
                                .center()
                                .child(hint(toggle))
                                .role("button")
                                .label(toggle)
                                .focusable(true)
                                .press_on_return()
                                .on_press(move |s: &mut App| {
                                    s.island.day = selected.is_none().then_some(first)
                                })
                                .key("notch-cal-range"),
                        ),
                )
                .child(scroll(
                    agenda.child(
                        el().pt(8.0)
                            .child(link("Open Calendar", crate::Page::Calendar)),
                    ),
                )),
        )
}

pub(super) fn segment(name: &str, on: bool) -> El {
    row()
        .grow(1.0)
        .w(0.0)
        .h(31.0)
        .center()
        .radius(8.0)
        .fill(ink(if on { 0.16 } else { 0.035 }))
        .hover_fill(ink(0.12))
        .child(
            text(name.to_owned())
                .font(face(12.5, 600.0))
                .color(ink(if on { 1.0 } else { 0.7 })),
        )
        .role("tab")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return()
}

fn invalid_time(value: &str) -> bool {
    let input = value.trim();
    !input.is_empty() && (input.split_whitespace().count() != 1 || time_in(input).is_none())
}

fn capture_input(s: &App) -> super::quickadd::Quick {
    let time = chrono::NaiveTime::parse_from_str(s.remind_time.text.trim(), "%H:%M").ok();
    super::quickadd::parse_with_clock(&s.new_task.text, Local::now(), time, s.island.kind == 2)
}

// Without a date or time, reminders stay unscheduled and tasks default to noon today.
fn capture_due(s: &App, parsed: Option<i64>) -> Result<Option<i64>, ()> {
    resolve_due(
        s.island.capture_day,
        s.remind_time.text.trim(),
        parsed,
        s.island.kind == 2,
    )
}

fn resolve_due(
    day: Option<NaiveDate>,
    time: &str,
    parsed: Option<i64>,
    reminder: bool,
) -> Result<Option<i64>, ()> {
    if invalid_time(time) {
        return Err(());
    }
    let day = day.or_else(|| parsed.and_then(day_of));
    let due = match (day, time.is_empty()) {
        (Some(date), false) => super::planning::at(date, time),
        (None, false) => time_in(time),
        (Some(date), true) => super::planning::on_date(date, parsed),
        (None, true) if reminder => return Ok(None),
        (None, true) => ui::noon(ui::today()),
    };
    due.map(Some).ok_or(())
}

fn capture_projects(s: &App) -> El {
    let selected = capture_project(s);
    let mut list = col().w_full().gap(3.0);
    let projects = s
        .store
        .projects
        .iter()
        .filter(|p| p.status != "archived")
        .map(|p| (Some(p.id), p.name.as_str()));
    for (id, name) in std::iter::once((None, t("No project"))).chain(projects) {
        list = list.child(
            row()
                .w_full()
                .h(28.0)
                .px(8.0)
                .center_y()
                .gap(8.0)
                .radius(7.0)
                .fill(ink(if selected == id { 0.16 } else { 0.035 }))
                .hover_fill(ink(0.2))
                .child(icon(&ui::FOLDER, 14.0).color(ink(0.8)))
                .child(hint(name).truncate())
                .role("button")
                .label(name.to_owned())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    s.island.capture_project = id;
                    back(s);
                })
                .key(format!("notch-project-{id:?}")),
        );
    }
    scroll(list)
}

fn capture_times(s: &App, k: &Kit) -> El {
    let mut choices = row().w_full().gap(6.0);
    for time in ["", "08:00", "09:00", "12:00", "14:00", "17:00", "20:00"] {
        let label = if time.is_empty() { t("Auto") } else { time };
        choices = choices.child(
            segment(label, time == s.remind_time.text.trim())
                .on_press(move |s: &mut App| {
                    s.remind_time = rune::TextEdit::new(time);
                    back(s);
                })
                .key(format!("notch-clock-{time}")),
        );
    }
    let valid = !invalid_time(&s.remind_time.text);
    let apply = |s: &mut App, _: &mut Tx| {
        if !invalid_time(&s.remind_time.text) {
            back(s);
        }
    };
    col().w_full().gap(6.0).child(choices).child(
        row()
            .center_y()
            .gap(10.0)
            .child(hint(t("Use HH:MM")).color(if valid { ink(0.8) } else { ui::rgb(RED) }))
            .child(
                TextInput::new(&s.remind_time)
                    .placeholder("14:30")
                    .width(Some(100.0))
                    .on_edit(|s: &mut App| &mut s.remind_time)
                    .on_submit(apply)
                    .build(k)
                    .key("notch-remind-time"),
            )
            .child(
                action(t("Done"))
                    .on_press_tx(apply)
                    .opacity(if valid { 1.0 } else { 0.45 })
                    .key("notch-time-apply"),
            ),
    )
}

fn capture_dates(s: &App) -> El {
    let first = s.island.date_start;
    let jump = |offset: i64, glyph: &'static Icon, label: &'static str| {
        tool(glyph, t(label).to_owned())
            .on_press(move |s: &mut App| {
                s.island.date_start += Duration::days(offset);
            })
            .key(format!("notch-week-{offset}"))
    };
    let mut week =
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(jump(-7, &ui::CHEVRON_LEFT, "Previous week"));
    let days = if crate::i18n::is_indonesian() {
        calendar::DAYS_ID
    } else {
        calendar::DAYS_EN
    };
    let parsed = capture_input(s);
    let selected = capture_due(s, parsed.due).ok().flatten().and_then(day_of);
    for i in 0..7 {
        let date = first + Duration::days(i);
        let on = selected == Some(date);
        week = week.child(
            col()
                .w(0.0)
                .grow(1.0)
                .h(56.0)
                .gap(4.0)
                .center()
                .radius(9.0)
                .fill(ink(if on { 0.14 } else { 0.04 }))
                .hover_fill(ink(0.18))
                .child(hint(days[date.weekday().num_days_from_monday() as usize]))
                .child(heading(&super::date_picker::short_day(date)))
                .role("button")
                .label(calendar::long_label(date))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    s.island.capture_day = Some(date);
                    back(s);
                })
                .key(format!("notch-capture-day-{i}")),
        );
    }
    col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(heading(&super::date_picker::display(first)))
                .child(
                    hint(t("Auto"))
                        .role("button")
                        .label(t("Auto"))
                        .focusable(true)
                        .press_on_return()
                        .on_press(|s: &mut App| {
                            s.island.capture_day = None;
                            back(s);
                        })
                        .key("notch-auto-date"),
                ),
        )
        .child(week.child(jump(7, &ui::CHEVRON_RIGHT, "Next week")))
}

fn capture_button(glyph: &'static Icon, label: &str) -> El {
    row()
        .center_y()
        .gap(6.0)
        .h(30.0)
        .px(7.0)
        .radius(7.0)
        .fill(ink(0.055))
        .hover_fill(ink(0.14))
        .child(icon(glyph, 14.0).color(ink(0.75)))
        .child(hint(label).truncate())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
}

fn capture_tab(s: &App, k: &Kit) -> El {
    let mut kinds = row().w(264.0).gap(4.0);
    for (index, name) in ["Task", "Note", "Reminder"].iter().enumerate() {
        kinds = kinds.child(
            segment(t(name), s.island.kind == index)
                .on_press(move |s: &mut App| s.island.kind = index)
                .key(format!("notch-kind-{index}")),
        );
    }
    let input = if s.island.kind == 1 {
        rune_kit::TextArea::new(&s.new_task)
            .placeholder(t("Write the note. The first line becomes its title."))
            .line_home_end(true)
            .return_inserts_newline(true)
            .reveal_caret_on_focus(true)
            .on_key_preview(|s: &mut App, key, tx| {
                if key.is_command('f') || key.is_command('h') {
                    super::notes_source::open_search(s, tx);
                    return true;
                }
                if key.is_command('d') {
                    super::notes_source::duplicate(&mut s.new_task);
                    return true;
                }
                false
            })
            .plain()
            .width(None)
            .rows(1)
            .max_height(46.0)
            .on_edit(|s: &mut App| &mut s.new_task)
            .build(k)
    } else {
        TextInput::new(&s.new_task)
            .placeholder(t(if s.island.kind == 2 {
                "Remind me to… (add 14:30 for a time)"
            } else {
                "What needs to be done?"
            }))
            .plain()
            .width(None)
            .on_edit(|s: &mut App| &mut s.new_task)
            .on_submit(capture)
            .build(k)
    };
    let mut ready = !s.new_task.text.trim().is_empty();
    let options = if s.island.kind == 1 {
        super::notes_source::capture_tools()
    } else {
        let quick = capture_input(s);
        let due = capture_due(s, quick.due);
        ready &= due.is_ok();
        let at = due.ok().flatten();
        let day = at.and_then(day_of).or(s.island.capture_day);
        let label = match day {
            Some(day) if day == ui::today() => t("Today").to_owned(),
            Some(day) if day == ui::today() + Duration::days(1) => t("Tomorrow").to_owned(),
            Some(day) => super::date_picker::short_day(day),
            None => t("Pick a date").to_owned(),
        };
        let time = if due.is_err() {
            t("Use HH:MM").to_owned()
        } else if let Some(at) = at.filter(|_| {
            quick.due.is_some() || !s.remind_time.text.trim().is_empty() || s.island.kind == 2
        }) {
            calendar::clock(at)
        } else {
            t("Time").to_owned()
        };
        row()
            .gap(4.0)
            .child(
                capture_button(&ui::CALENDAR, &label)
                    .on_press(move |s: &mut App| {
                        s.island.date_start = day.unwrap_or_else(ui::today);
                        s.island.detail = Some(Detail::CaptureDate);
                    })
                    .key("notch-capture-date"),
            )
            .child(
                capture_button(&ui::CLOCK, &time)
                    .on_press(|s: &mut App| s.island.detail = Some(Detail::CaptureTime))
                    .key("notch-capture-time"),
            )
    };
    let top = if let Some(search) = s.nv.source.as_ref().filter(|_| s.island.kind == 1) {
        row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(
                el().grow(1.)
                    .min_w(0.)
                    .child(super::notes_source::search_bar(&s.new_task, search, k)),
            )
            .child(
                tool(&ui::CLOSE, t("Close").to_owned())
                    .key("capture-close-find")
                    .on_press_tx(|s: &mut App, tx| {
                        s.nv.source = None;
                        tx.focus("notch-capture", false);
                    }),
            )
    } else {
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(kinds)
            .child(
                el().grow(1.0).min_w(0.0).child(
                    col()
                        .w_full()
                        .h(30.0)
                        .scroll(rune::ScrollSpec::default())
                        .children(just_captured(s)),
                ),
            )
            .child(options)
    };
    let save_label = ["Save task", "Save note", "Save reminder"][s.island.kind.min(2)];
    let save = action(t(save_label))
        .opacity(if ready { 1.0 } else { 0.45 })
        .key("notch-save");
    let save = if ready {
        save.on_press_tx(capture)
    } else {
        save
    };
    let field = el()
        .grow(1.0)
        .min_w(0.0)
        .h(46.0)
        .center_y()
        .px(12.0)
        .radius(10.0)
        .fill(ink(0.035))
        .border(1.0, ink(0.22))
        .child(input.key("notch-capture"));
    let mut entry = row().w_full().gap(8.0).center_y().child(field);
    if s.store.projects.iter().any(|p| p.status != "archived") {
        let label = s
            .store
            .project_name(capture_project(s))
            .unwrap_or(t("No project"));
        entry = entry.child(
            capture_button(&ui::FOLDER, label)
                .max_w(140.0)
                .on_press(|s: &mut App| s.island.detail = Some(Detail::CaptureProject))
                .key("notch-capture-project"),
        );
    }
    col().w_full().gap(6.0).child(top).child(entry.child(save))
}

fn search(s: &App, k: &Kit) -> El {
    row()
        .w_full()
        .h_full()
        .gap(17.0)
        .center_y()
        .child(
            col()
                .w(280.0)
                .gap(8.0)
                .child(
                    boxed(
                        &ui::SEARCH,
                        TextInput::new(&s.query)
                            .placeholder(t("Search workspace…"))
                            .on_edit(|s: &mut App| &mut s.query)
                            .on_change(|s: &mut App, _| s.store.search_notch(&s.query.text)),
                        k,
                        38.0,
                    )
                    .key("notch-search-box"),
                )
                .child(search_filters(s)),
        )
        .child(divider())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(scroll(col().w_full().children(search_hits(s)))),
        )
}

fn search_filters(s: &App) -> El {
    const FILTERS: [&str; 4] = ["All", "Task", "Pages", "File"];
    let mut filters = row().gap(6.0);
    for (index, name) in FILTERS.into_iter().enumerate() {
        filters = filters.child(
            chip(t(name).to_owned(), s.island.filter == index)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(t(name))
                .on_press(move |s: &mut App| s.island.filter = index)
                .key(format!("notch-filter-{index}")),
        );
    }
    filters
}

/// Workspace search across tasks, notes and files.
fn search_hits(s: &App) -> Vec<El> {
    let needle = s.query.text.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let has = |words: &str| words.to_lowercase().contains(&needle);
    let filter = s.island.filter;
    let tasks = s
        .store
        .tasks
        .iter()
        .filter(|task| matches!(filter, 0 | 1) && has(&task.title))
        .map(|task| {
            (
                &ui::TASKS,
                task.title.clone(),
                t("Task").to_owned(),
                crate::NotchJump::Task(task.id),
            )
        });
    let notes = s
        .store
        .hits
        .notes
        .iter()
        .filter(|_| matches!(filter, 0 | 2))
        .map(|(id, title, folder)| {
            (
                &ui::NOTES,
                title.clone(),
                folder.clone(),
                crate::NotchJump::Note(*id),
            )
        });
    let files = s
        .store
        .hits
        .files
        .iter()
        .filter(|_| matches!(filter, 0 | 3))
        .map(|(id, name)| {
            (
                &ui::FILES,
                name.clone(),
                t("File").to_owned(),
                crate::NotchJump::File(*id),
            )
        });
    let hits: Vec<_> = tasks.chain(notes).chain(files).take(50).collect();
    if hits.is_empty() {
        return vec![hint(t("Nothing found."))];
    }
    hits.into_iter()
        .enumerate()
        .map(|(index, (glyph, title, place, jump))| {
            row()
                .key(format!("notch-hit-{index}"))
                .w_full()
                .min_h(36.0)
                .gap(9.0)
                .px(10.0)
                .center_y()
                .radius(10.0)
                .hover_fill(ink(0.09))
                .role("button")
                .label(title.clone())
                .focusable(true)
                .press_on_return()
                .child(icon(glyph, 14.0).color(ink(0.6)))
                .child(title_of(&title))
                .child(hint(place).max_w(110.0).truncate())
                .on_press_tx(move |_: &mut App, tx| crate::open_in_main(jump, tx))
        })
        .collect()
}

/// The last two things Capture saved, each opening where it went.
fn just_captured(s: &App) -> Vec<El> {
    let mut rows = Vec::new();

    for (index, item) in s.island.captured.iter().enumerate() {
        let target = item.target;
        let (glyph, label) = match target {
            Some(crate::NotchJump::Task(_)) => (&ui::SQUARE_CHECK, t("Open task")),
            Some(crate::NotchJump::Note(_)) => (&ui::NOTES, t("Open note")),
            _ => (&ui::BELL, t("Reminder")),
        };
        rows.push(
            row()
                .w_full()
                .h(28.0)
                .px(9.0)
                .gap(8.0)
                .center_y()
                .radius(8.0)
                .fill(ink(0.04))
                .child(icon(glyph, 13.0).color(ink(0.6)))
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text(format!("{label} · {}", item.title))
                            .font(face(11.5, 650.0))
                            .color(ink(1.0))
                            .truncate(),
                    ),
                )
                .child(icon(&ui::ARROW_UP_RIGHT, 12.0).color(ink(0.4)))
                .role("button")
                .label(format!("{label} · {}", item.title))
                .focusable(true)
                .press_on_return()
                .on_press_tx(move |s: &mut App, tx| match target {
                    Some(jump) => crate::open_in_main(jump, tx),
                    None => s.island.tab = 0,
                })
                .key(format!("notch-captured-{index}")),
        );
    }
    rows
}

fn chip(words: String, on: bool) -> El {
    el().px(8.0)
        .h(27.0)
        .center()
        .radius(9.5)
        .fill(ink(if on { 0.16 } else { 0.06 }))
        .border(1.0, ink(if on { 0.25 } else { 0.0 }))
        .child(
            text(words)
                .font(face(11.0, 600.0))
                .color(ink(if on { 1.0 } else { 0.6 })),
        )
}

fn round(glyph: &'static Icon, name: &'static str) -> El {
    el().size(28.0, 28.0)
        .focusable(true)
        .press_on_return()
        .radius(8.0)
        .center()
        .fill(ink(0.08))
        .child(icon(glyph, 14.0).color(ink(0.92)))
        .role("button")
        .label(t(name))
}

fn task_picker(s: &App) -> El {
    let mut choices = col().w_full();
    let options = std::iter::once((None, t("Free session"))).chain(
        s.store
            .tasks
            .iter()
            .filter(|task| is_open(task))
            .map(|task| (Some(task.id), task.title.as_str())),
    );
    for (id, name) in options {
        let mut item = plate()
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .press_on_return()
            .hover_fill(ink(0.08))
            .child(title_of(name));
        if id == s.timer.task {
            item = item.child(icon(&ui::CHECK, 16.0).color(ui::rgb(OK)));
        }
        choices = choices.child(item.key(format!("notch-attach-{id:?}")).on_press(
            move |s: &mut App| {
                s.timer.task = id;
                s.island.detail = None;
            },
        ));
    }
    scroll(choices)
}

fn focus_tab(s: &App) -> El {
    let timer = &s.timer;
    let running = timer.running.is_some();
    let active = running || timer.paused.is_some() || timer.on_break;
    let tone = ui::rgb(if timer.on_break { OK } else { AMBER });
    let label = if timer.on_break {
        t("Break").to_owned()
    } else if active {
        format!("{} {}", t("Session"), timer.rounds + 1)
    } else {
        t("Focus and break duration").to_owned()
    };
    let clock = col()
        .w(150.0)
        .gap(2.0)
        .items_center()
        .child(
            text(clock(timer.shown))
                .font(face(32.0, 650.0))
                .color(if active { tone } else { ink(0.98) }),
        )
        .child(hint(label).max_w(148.0).truncate());
    let mut body = col().w(298.0).gap(7.0).items_center();
    if active {
        let progress = 1.0 - timer.shown as f32 / timer.total().max(1) as f32;
        body = body.child(
            el().size(270.0, 4.0).radius(2.0).fill(ink(0.15)).child(
                el().size(270.0 * progress.clamp(0.0, 1.0), 4.0)
                    .radius(2.0)
                    .fill(tone),
            ),
        );
    } else {
        let mut lengths = row().w(298.0).gap(4.0);
        for (work, rest) in [(15, 5), (30, 5), (60, 10)] {
            lengths = lengths.child(
                segment(
                    &format!("{work} / {rest} {}", t("min")),
                    (timer.minutes, timer.rest) == (work, rest),
                )
                .on_press(move |s: &mut App| s.timer.set_preset(work, rest))
                .key(format!("notch-length-{work}")),
            );
        }
        body = body.child(lengths);
    }
    let task = timer
        .task
        .and_then(|id| s.store.task(id))
        .map_or(t("Free session"), |task| task.title.as_str());
    let mut attached = row().h(28.0).gap(7.0).center_y().child(
        text(task.to_owned())
            .font(face(13.0, 550.0))
            .color(ink(0.9))
            .max_w(269.0)
            .truncate(),
    );
    if !active {
        attached = attached
            .child(icon(&ui::CHEVRON_DOWN, 14.0).color(ink(0.75)))
            .role("button")
            .label(t("Choose task"))
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut App| s.island.detail = Some(Detail::Tasks))
            .key("notch-choose-task");
    }
    let button = if running {
        "Pause"
    } else if timer.paused.is_some() {
        "Resume"
    } else if timer.on_break {
        "Start break"
    } else {
        "Start focus"
    };
    let mut controls = row().center_y().gap(14.0);
    if active {
        controls = controls.child(
            round(&ui::RESET, "Reset")
                .on_press(|s: &mut App| {
                    s.timer.on_break = false;
                    s.timer.clear();
                })
                .key("notch-reset"),
        );
    }
    controls = controls.child(
        action(t(button))
            .w(130.0)
            .on_press_tx(|s: &mut App, tx| {
                if s.timer.running.is_some() {
                    s.timer.pause();
                } else {
                    s.timer.start();
                }
                tx.request_poll();
            })
            .key("notch-toggle"),
    );
    if active {
        controls = controls.child(
            round(
                &ui::SKIP,
                if timer.on_break {
                    "Skip break"
                } else {
                    "Skip to break"
                },
            )
            .on_press_tx(super::focus::skip)
            .key("notch-skip"),
        );
    }
    let today = ui::today();
    let sessions = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(today))
        .count();
    row()
        .w_full()
        .gap(14.0)
        .center_y()
        .child(clock)
        .child(divider())
        .child(body.child(attached))
        .child(
            col()
                .grow(1.0)
                .gap(9.0)
                .items_center()
                .child(controls)
                .child(foot(
                    format!(
                        "{sessions} {}",
                        t(if sessions == 1 {
                            "session done"
                        } else {
                            "sessions done"
                        })
                    ),
                    Some(("Stats", crate::Page::Focus)),
                )),
        )
}

fn back(s: &mut App) {
    if s.island.detail == Some(Detail::Tray) {
        super::notch_tray::back(s);
        return;
    }
    s.island.detail = None;
    s.island.city_edit = false;
    s.open = None;
}

fn clock_and_weather(s: &App) -> El {
    let mut weather = col().w(94.0).gap(5.0).center();
    if let crate::desk::Sky::Known(sky) = &s.island.desk.sky {
        weather = weather
            .child(
                row()
                    .center_y()
                    .gap(5.0)
                    .child(notch_style::weather(
                        sky.code,
                        sky.day,
                        s.island.frame,
                        s.island.shell.prefs.weather_icons,
                        notch_style::WeatherSlot::Compact,
                    ))
                    .child(
                        heading(&format!("{}°", sky.temperature.round() as i64))
                            .font(face(17.0, 650.0)),
                    ),
            )
            .child(hint(sky.city.clone()).max_w(102.0).truncate());
    } else {
        weather = weather
            .child(icon(&ui::CLOUD, 19.0).color(ink(0.75)))
            .child(hint(t("Weather")));
    }
    let mut clock = row()
        .gap(10.0)
        .center_y()
        .child(heading(&Local::now().format("%H:%M").to_string()).font(face(30.0, 680.0)));
    // The empty agenda shows the pet large; beside the clock it keeps the busy days company.
    let prefs = s.island.shell.prefs;
    let busy = due_counts(s) != (0, 0) || !reminders(s).is_empty();
    if prefs.idle == notch_style::Idle::Animal && busy {
        clock = clock.child(notch_style::pet(prefs.pet, s.island.frame).size(38.0, 28.0));
    }
    row()
        .w(258.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(clock)
                .child(hint(calendar::long_label(ui::today())).truncate()),
        )
        .child(
            weather
                .role("button")
                .label(t("Weather"))
                .focusable(true)
                .press_on_return()
                .on_press(|s: &mut App| s.island.detail = Some(Detail::Weather))
                .key("notch-weather"),
        )
}

fn tools(s: &App) -> El {
    let mut head = row().gap(8.0).center_y();
    if s.island.detail != Some(Detail::Search) {
        head = head.child(
            tool(&ui::SEARCH, t("Search").to_owned())
                .on_press_tx(|s: &mut App, tx| {
                    s.open = None;
                    s.island.detail = Some(Detail::Search);
                    tx.focus("notch-field", false);
                })
                .key("notch-open-search"),
        );
    }
    head.child(
        tool(&ui::SETTINGS, t("Settings").to_owned())
            .on_press_tx(|s: &mut App, tx| {
                island::handle(s, tx);
                crate::open_in_main(crate::NotchJump::Settings(1), tx);
            })
            .key("notch-settings"),
    )
    .child(
        tool(&ui::CHEVRON_UP, t("Close notch").to_owned())
            .on_press_tx(island::handle)
            .key("notch-close"),
    )
}

fn panel(s: &App, k: &Kit) -> El {
    let tab = s.island.tab.min(TABS.len() - 1);
    let body = match s.island.detail {
        Some(Detail::Tray) => super::notch_tray::view(s, k),
        Some(Detail::Search) => search(s, k),
        Some(Detail::Weather) => notch_desk::weather(s, k),
        Some(Detail::Tasks) => row()
            .w_full()
            .h_full()
            .gap(16.0)
            .center_y()
            .child(heading(t("Choose task")))
            .child(divider())
            .child(col().h_full().grow(1.0).min_w(0.0).child(task_picker(s))),
        Some(Detail::CaptureDate) => capture_dates(s),
        Some(Detail::CaptureProject) => capture_projects(s),
        Some(Detail::CaptureTime) => capture_times(s, k),
        None => match tab {
            0 => today_tab(s),
            1 => capture_tab(s, k),
            2 => focus_tab(s),
            MEDIA_TAB => notch_desk::media_tab(s),
            4 => calendar_tab(s),
            _ => notch_ask::ask_home(s, k, ui::rgb(AMBER)),
        },
    };
    let mut rail = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(4.0)
        .center_y()
        .justify_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], ink(0.11));
    if let Some(level) = s.island.desk.level {
        rail = rail.child(level_line(level, !s.island.reduced_motion.get()));
    }
    for (index, (name, glyph)) in TABS.iter().enumerate() {
        let on = index == tab && s.island.detail.is_none();
        let color = if on { ui::rgb(AMBER) } else { ink(0.76) };
        let button = row()
            .h(32.0)
            .gap(6.0)
            .px(10.0)
            .center()
            .radius(9.0)
            .fill(ink(if on { 0.09 } else { 0.0 }))
            .hover_fill(ink(0.12))
            .child(icon(glyph, 16.0).color(color));
        rail = rail.child(
            button
                .role("tab")
                .label(*name)
                .focusable(true)
                .press_on_return()
                .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
                    s.island.detail = None;
                    back(s);
                    s.island.tab = index;
                    island::fit(s, tx);
                })
                .key(format!("notch-tab-{index}")),
        );
    }
    rail = rail
        .child(super::notch_tray::button(s))
        .child(el().w(1.0).h(20.0).fill(ink(0.15)))
        .child(tools(s));
    let panel_height = s.island.shell.panel_height();
    // Locked lyrics give the tab bar's height back, so the panel is that much shorter.
    let bare = panel_height < PANEL_SIZE.1;
    let mut inner = row()
        .w_full()
        .h(panel_height - if bare { 0.0 } else { island::RAIL })
        .px(23.0)
        .py(8.0)
        .center_y()
        .gap(12.0);
    if s.island.detail.is_some() {
        inner = inner.child(
            tool(&ui::CHEVRON_LEFT, t("Back").to_owned())
                .on_press(back)
                .key("notch-back"),
        );
    }
    let mut content = col().grow(1.0).min_w(0.0).h_full();
    if s.island.detail.is_some() || tab != TABS.len() - 1 {
        content = content.justify_center();
    }
    if let Some(error) = &s.store.error {
        content = content.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(RED))
                .truncate(),
        );
    }
    col()
        .size(PANEL_SIZE.0, panel_height)
        .child(inner.child(content.child(body).key(format!("notch-body-{tab}"))))
        .children((!bare).then_some(rail))
        .on_key_preview(|s: &mut App, key: &rune::KeyEvent, tx| {
            if !matches!(key.key, rune::Key::Escape) {
                return false;
            }
            if s.open.take().is_none() {
                if s.island.detail.is_some() {
                    back(s);
                } else {
                    island::handle(s, tx);
                }
            }
            true
        })
}

/// The Notch's arrival once, when its window shows, as the React client's `notch-in`.
static ARRIVE: [rune::Beat; 2] = [
    rune::Beat::new(0.0)
        .opacity(0.0)
        .translate(0.0, -6.0)
        .scale(0.97),
    rune::Beat::new(0.22),
];

/// The Notch window: the pill, the thin line it leaves, or the panel, hanging from the top
/// centre of a window that may be wider than it.
pub fn notch(s: &App, k: &Kit) -> El {
    let shell = &s.island.shell;
    let live = island::pill(s);
    let zoom = shell.zoom();
    let (width, height) = shell.window(live);
    island::trace_view(shell.mode, (width, height));
    let shape = match shell.mode {
        Mode::Tucked | Mode::Dodged => el().size(width / zoom, height / zoom).child(handle()),
        Mode::Open | Mode::Pill => {
            let gap = shell.prefs.gap();
            let (w, h) = shell.visible_size(live);
            // The bar hangs like a phone notch: its bottom corners turn tighter than a capsule's.
            let round = if shell.prefs.style == Style::Bar {
                (h * 0.3).min(16.0)
            } else {
                (h / 2.0).min(23.0)
            };
            let corners = if shell.prefs.style == Style::Bar {
                [0.0, 0.0, round, round]
            } else {
                [round; 4]
            };
            let progress = shell.expansion();
            let contents = if shell.open() {
                panel(s, k).opacity(((progress - 0.46) / 0.54).clamp(0.0, 1.0))
            } else {
                pill(s).opacity((1.0 - progress * 3.0).max(0.0))
            };
            let body = surface(
                row().size(w, h).center().clip_corners(corners),
                &shell.prefs,
                round,
                s.island.anchor.is_some() && crate::corners::keyed_notch(),
            );
            let ear = shell.prefs.ear();
            let mut hung = row().w(w + 2.0 * ear).h(h + gap).pt(gap).justify_center();
            if ear > 0.0 {
                hung = hung.child(notch_style::ear(shell.prefs.theme, (w, h), ear, false));
            }
            hung = hung.child(body.child(contents));
            if ear > 0.0 {
                hung = hung.child(notch_style::ear(shell.prefs.theme, (w, h), ear, true));
                hung = hung.child(notch_style::rim((w, h), ear, round).absolute(0.0, gap));
            }
            hung
        }
    };
    #[cfg(not(windows))]
    let shape = if shell.mode == Mode::Pill && shell.prefs.behavior == island::Behavior::Dodge {
        shape.on_pointer_move_local(island::moved)
    } else {
        shape
    };
    let shape = super::notch_tray::drop_target(shape).on_hover_change(|s: &mut App, over, tx| {
        if over {
            island::entered(s, tx);
        } else {
            island::left(s, tx);
        }
    });
    row()
        .w_full()
        .h_full()
        .justify_center()
        .child(shape)
        .sequence(rune::Sequence::new(&ARRIVE))
        .key("notch-shell")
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
    fn capture_schedule_respects_picked_values_and_undated_reminders() {
        let day = ui::today() + Duration::days(2);
        let parsed = super::super::planning::at(ui::today(), "14:30");
        assert_eq!(resolve_due(None, "", None, true), Ok(None));
        assert_eq!(
            resolve_due(None, "", None, false),
            Ok(ui::noon(ui::today()))
        );
        assert_eq!(
            resolve_due(Some(day), "", parsed, false),
            Ok(super::super::planning::at(day, "14:30"))
        );
        assert_eq!(
            resolve_due(Some(day), "09:15", parsed, true),
            Ok(super::super::planning::at(day, "09:15"))
        );
        assert!(resolve_due(Some(day), "24:00", parsed, true).is_err());
    }

    #[test]
    fn reminders_without_projects_still_load_alongside_new_captures() {
        let saved =
            r#"[{"id":1,"text":"Call","at":null},{"id":2,"text":"QA","at":100,"project_id":7}]"#;
        let items: Vec<Reminder> = serde_json::from_str(saved).unwrap();
        assert_eq!(items[0].project_id, None);
        assert_eq!(items[1].project_id, Some(7));
        assert_eq!(serde_json::to_string(&items).unwrap(), saved);
    }

    #[test]
    fn project_capture_keeps_the_schedule_and_repeat_anchor() {
        let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let project = vestra_core::create_project(&db, "Shop".into(), String::new(), None).unwrap();
        let task = vestra_core::create_capture_task_in_project(
            &mut db,
            "QA".into(),
            "high".into(),
            Some(12345),
            "daily".into(),
            Some(project.id),
        )
        .unwrap();
        assert_eq!(task.project_id, Some(project.id));
        assert_eq!(task.due_date, Some(12345));
        assert_eq!(task.recurrence_anchor, task.due_date);
        assert_eq!(task.recurrence, "daily");
        assert_eq!(task.priority, "high");
    }

    #[test]
    fn only_one_window_claims_a_session_alert() {
        let db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        db.execute_batch(
            "INSERT INTO tasks(id,title,created_at,updated_at) VALUES (1,'Test',1,1);
            INSERT INTO work_blocks(id,task_id,starts_at,ends_at,remind) VALUES(1,1,1000,2000,1);",
        )
        .unwrap();
        assert!(!claim_alert(&db, 1, 699).unwrap());
        assert!(claim_alert(&db, 1, 700).unwrap());
        assert!(!claim_alert(&db, 1, 701).unwrap());
    }

    #[test]
    fn malformed_reminder_time_cannot_silently_drop_the_alert() {
        for invalid in ["25:00", "17:60", "9pm", "abc 17:30"] {
            assert!(invalid_time(invalid));
        }
        for valid in ["", " 9:15 ", "17:30"] {
            assert!(!invalid_time(valid));
        }
    }

    #[test]
    fn lyric_glyphs_centre_across_the_whole_pill() {
        fn view(_: &(), _: &mut rune::Cx<()>) -> El {
            row()
                .size(280.0, NOTCH_SIZE.1)
                .px(12.0)
                .center()
                .child(lyric_line("Love of My Life", 1))
        }

        let mut rt = rune::Runtime::new((), view, (280.0, NOTCH_SIZE.1), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        let glyphs: Vec<[f32; 4]> = rt
            .instances
            .iter()
            .filter(|instance| instance.params[1] == rune::render::KIND_GLYPH)
            .map(|instance| instance.rect)
            .collect();
        assert!(!glyphs.is_empty(), "the lyric draws glyphs");
        let left = glyphs
            .iter()
            .map(|rect| rect[0])
            .fold(f32::INFINITY, f32::min);
        let right = glyphs
            .iter()
            .map(|rect| rect[0] + rect[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let centre = (left + right) * 0.5;
        assert!(
            (centre - 140.0).abs() < 1.5,
            "lyric centre {centre} should sit at the pill centre 140.0; glyphs {glyphs:?}"
        );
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

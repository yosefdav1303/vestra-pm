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
/// The Notch's one accent: progress, and what is waiting for the user.
pub(super) const HOT: &str = "#ff9f5a";
/// The focus clock, reminders and high priority.
pub(super) const AMBER: &str = "#edbe5a";
pub(super) const GREEN: &str = "#3fc777";
pub(super) const BLUE: &str = "#4aa8f0";
/// Tiles on the Notch's black: a reminder, a focus session, the assistant, a picture.
const BELL_TILE: u32 = 0xc98a14;
const FOCUS_TILE: u32 = 0x2f9a5a;
pub(super) const ASK_TILE: u32 = 0x2f7fd1;
/// Kept for what is late or went wrong.
pub(super) const RED: &str = "#e8776f";
/// The open tab's glyph, one colour each.
const TAB_TONES: [&str; 6] = [AMBER, GREEN, HOT, "#f59fc0", BLUE, "#35b9cf"];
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
    MorningBrief,
    Workflow,
    WhatsAppApproval(i64,[u8;32]),

    PhoneCaptureApproval(i64,[u8;64]),
}

/// What one Notch window shows, apart from the workspace it shares with the main window.
pub struct Island {
    /// The window's key: `notch` on the primary display, `notch-2`, ... on the others.
    pub key: String,
    /// Where this Notch hangs: its display's top centre in device pixels, and the display's scale.
    pub anchor: Option<(i32, i32, f64)>,
    /// Pill, tucked, stepped aside or open, and the choices from Settings.
    pub shell: Shell,
    /// The reminder or report that waits to be closed.
    pub(super) card: super::notch_alert::Card,
    pub(super) workflow_review: Option<super::canvas_workflow_run::Review>,
    pub(super) brief_pending: Option<super::morning_brief::Pending>,
    pub(super) tray: super::notch_tray::Tray,
    /// The bots that think, are done or need the user.
    pub(super) bots: super::notch_bot::Bots,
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
    /// The translation shown was saved to Notes.
    pub tr_saved: bool,
    /// The words the translation shown was made from; the box may have changed since.
    pub tr_from: String,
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
            card: Default::default(),
            brief_pending: None,
            workflow_review: None,
            tray: Default::default(),
            bots: Default::default(),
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
            tr_saved: false,
            tr_from: String::new(),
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

/// Puts words from elsewhere in the Notch in Capture as a new task, or shows the draft that is
/// already there: what the user typed is never replaced.
pub(super) fn draft_task(s: &mut App, words: String, tx: &mut Tx) {
    if s.new_task.text.trim().is_empty() {
        s.new_task = rune::TextEdit::new(words);
        s.remind_time = rune::TextEdit::new("");
        s.island.capture_day = None;
        s.island.capture_project = None;
        s.island.kind = 0;
    }
    s.island.tab = 1;
    island::fit(s, tx);
    tx.focus("notch-capture", false);
}

/// What Capture saved, to open or take back.
#[derive(Clone, Copy, PartialEq)]
enum Saved {
    Task(i64),
    Note(i64),
    Reminder(i64),
}

pub struct Captured {
    title: String,
    saved: Saved,
}

/// Takes the last capture back: a task or a note goes to the trash, a reminder is removed.
fn undo_capture(s: &mut App) {
    // After the workspace moved, the same id can belong to something else.
    if s.store.location_changed() {
        return;
    }
    let Some(item) = s.island.captured.first() else {
        return;
    };
    let (saved, title) = (item.saved, item.title.clone());
    let undone = match saved {
        Saved::Task(id) => s
            .store
            .write(|db| vestra_core::delete_task(db, id))
            .is_some(),
        Saved::Note(id) => s
            .store
            .write(|db| vestra_core::delete_note(db, id))
            .is_some(),
        // A removed reminder's id is used again, so its words must still match.
        Saved::Reminder(id) => edit_reminders(s, |items| {
            items.retain(|item| {
                item["id"].as_i64() != Some(id) || item["text"].as_str() != Some(title.as_str())
            });
        }),
    };
    if undone {
        s.island.captured.remove(0);
        super::focus::wake_windows();
    }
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
            saved: Saved::Note(note.id),
        });
    }
    let words = s.new_task.text.trim().to_owned();
    let quick = capture_input(s);
    let Ok(due) = capture_due(s, quick.due) else {
        s.store.error = Some(t("Enter a valid date and time (HH:MM).").to_owned());
        return None;
    };
    if s.island.kind == 2 {
        return insert_reminder(s, words.clone(), due, project).map(|id| Captured {
            title: words,
            saved: Saved::Reminder(id),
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
        saved: Saved::Task(task.id),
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
    let words = format!("{} · {}", t("Focus at {0}").replace("{0}", &calendar::clock(block.start)), block.title);
    if s.store.write(|db| claim_alert(db, id, now)) == Some(true) {
        crate::tray::notify("Vestra Focus", &message);
        // The plan has told its reminder; the card stays until the user closes it.
        edit_reminders(s, |items| {
            let made = Reminder { id: next_id(items), text: words, at: Some(now), once: true, ..Default::default() };
            let mut made = serde_json::json!(made);
            made["alerted"] = serde_json::Value::Bool(true);
            made["rings"] = serde_json::Value::Bool(true);
            items.push(made);
        });
    }
    true
}

/// The reminders the Notch Today tab shows, same rule as the Today page: no date, or before
/// local midnight tonight. Later ones wait for their day.
pub(super) fn today_reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
    let end = (ui::today() + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .and_then(|at| at.and_local_timezone(Local).single())
        .map_or(i64::MAX, |at| at.timestamp());
    reminders(s)
        .into_iter()
        .filter(|item| item.2.is_none_or(|at| at < end))
        .collect()
}

pub fn reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
    let mut items: Vec<_> = saved_reminders(s)
        .into_iter()
        .filter(|item| !item.closed)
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

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Reminder {
    id: i64,
    text: String,
    at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    /// Made to remind and nothing else, so it goes when its card is closed. A Fast note and
    /// anything saved by an earlier version keeps its words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    once: bool,
    /// Its card was closed. Only the Fast note widget still shows it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
}

/// A number no reminder had before, so an Undo in an old chat never removes a newer one.
fn next_id(items: &[serde_json::Value]) -> i64 {
    let last = items.iter().filter_map(|item| item["id"].as_i64()).max().unwrap_or(0);
    (last + 1).max(Local::now().timestamp_millis())
}

/// Forgets that a reminder was announced or closed, because it has a new time.
fn renew(item: &mut serde_json::Value) {
    if let Some(fields) = item.as_object_mut() {
        for key in ["alerted", "held", "rings", "closed"] {
            fields.remove(key);
        }
    }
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
        let note = Reminder {
            id: next_id(items),
            text,
            at,
            color: color.map(str::to_owned),
            ..Default::default()
        };
        items.push(serde_json::json!(note));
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
            let at = note_moment(&text);
            // The same day and time in the old words means the reminder was not moved.
            if at != item["text"].as_str().and_then(note_moment) {
                item["at"] = serde_json::json!(at);
                renew(item);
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

/// How long after its time a reminder still gets a Windows notification. Its card in the
/// Notch has no such limit.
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

/// Whether the card of a reminder shows: its time has come and the user has not closed it.
/// One that an earlier version announced says nothing about a card and stays quiet.
fn rings(item: &serde_json::Value, now: i64) -> bool {
    let is = |key: &str| item[key].as_bool() == Some(true);
    item["at"].as_i64().is_some_and(|at| at <= now) && !is("closed") && (is("rings") || !is("alerted"))
}

/// The reminders whose card shows, as number, words and time, the latest first.
pub(super) fn ringing(s: &App, now: i64) -> Vec<(i64, String, i64)> {
    let saved = s.store.setting(REMINDERS).unwrap_or_default();
    let items = serde_json::from_str::<Vec<serde_json::Value>>(&saved).unwrap_or_default();
    let mut found: Vec<_> = items
        .into_iter()
        .filter(|item| rings(item, now))
        .filter_map(|item| {
            let words = item["text"].as_str()?;
            let words = match s.store.project_name(item["project_id"].as_i64()) {
                Some(name) => format!("{name} · {words}"),
                None => words.to_owned(),
            };
            Some((item["id"].as_i64()?, words, item["at"].as_i64()?))
        })
        .collect();
    found.sort_by_key(|(id, _, at)| std::cmp::Reverse((*at, *id)));
    found
}

/// The user closed the card of a reminder: a reminder is done with, a note keeps its words.
pub(super) fn close_reminder(s: &mut App, id: i64) -> bool {
    edit_reminders(s, |items| {
        let this = |item: &serde_json::Value| item["id"].as_i64() == Some(id);
        items.retain(|item| !this(item) || item["once"].as_bool() != Some(true));
        for item in items.iter_mut().filter(|item| this(item)) {
            item["closed"] = serde_json::Value::Bool(true);
            item["alerted"] = serde_json::Value::Bool(true);
        }
    })
}

/// Sets a reminder aside until `at`.
pub(super) fn snooze_reminder(s: &mut App, id: i64, at: i64) -> bool {
    edit_reminders(s, |items| {
        for item in items.iter_mut().filter(|item| item["id"].as_i64() == Some(id)) {
            item["at"] = serde_json::json!(at);
            renew(item);
        }
    })
}

/// Whether a focus session is running, which keeps reminders silent until its break.
pub(super) fn holding(s: &App) -> bool {
    s.timer.running.is_some() && !s.timer.on_break
}

/// Marks reminders that came due during a focus session, so the break announces them late;
/// true when there was a new one.
pub(super) fn hold_reminder_alerts(s: &mut App, now: i64) -> bool {
    let saved = s.store.setting(REMINDERS).unwrap_or_default();
    let mut items = serde_json::from_str::<Vec<serde_json::Value>>(&saved).unwrap_or_default();
    // Every window asks each second: write only when there is something to mark.
    hold_alerts(&mut items, now) && edit_reminders(s, |items| _ = hold_alerts(items, now))
}

fn hold_alerts(items: &mut [serde_json::Value], now: i64) -> bool {
    let mut found = false;
    for item in items.iter_mut().filter(|item| alert_due(item, now)) {
        let fresh = item["at"].as_i64().is_some_and(|at| now - at <= ALERT_LATE);
        if fresh && item["held"].as_bool() != Some(true) {
            item["held"] = serde_json::Value::Bool(true);
            found = true;
        }
    }
    found
}

/// How many reminders wait for the break.
pub(super) fn held_count(s: &App) -> usize {
    let saved = s.store.setting(REMINDERS).unwrap_or_default();
    let items = serde_json::from_str::<Vec<serde_json::Value>>(&saved).unwrap_or_default();
    items
        .iter()
        .filter(|item| {
            item["held"].as_bool() == Some(true) && item["alerted"].as_bool() != Some(true)
        })
        .count()
}

/// Marks due reminders as announced and returns the words of those this window should
/// announce. The mark is made under the write lock, so only one window gets each.
pub(super) fn claim_reminder_alerts(s: &mut App, now: i64) -> Vec<String> {
    let mut words = Vec::new();
    edit_reminders(s, |items| words = claim_alerts(items, now));
    words
}

/// The reminders a focus session held back, claimed as it ends.
pub(super) fn claim_held_alerts(s: &mut App, now: i64) -> Vec<String> {
    if held_count(s) == 0 {
        return Vec::new();
    }
    claim_reminder_alerts(s, now)
}

fn claim_alerts(items: &mut [serde_json::Value], now: i64) -> Vec<String> {
    let mut words = Vec::new();
    for item in items.iter_mut().filter(|item| alert_due(item, now)) {
        // One that a focus session held back is still news, however long the session was.
        let held = item["held"].as_bool() == Some(true);
        if (held || item["at"].as_i64().is_some_and(|at| now - at <= ALERT_LATE))
            && let Some(text) = item["text"].as_str()
        {
            words.push(text.to_owned());
        }
        item["alerted"] = serde_json::Value::Bool(true);
        item["rings"] = serde_json::Value::Bool(true);
    }
    words
}

/// The day and time in the words of a reminder: "tomorrow 9", "28 desember jam 9", "14:30".
pub fn moment_in(words: &str) -> Option<i64> {
    super::quickadd::parse_with_clock(words, Local::now(), None, true).due
}

/// The same for a Fast note, which only reminds when a clock time stands in it.
pub fn note_moment(words: &str) -> Option<i64> {
    time_in(words).and_then(|_| moment_in(words))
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
    insert_reminder(s, words, at, None).is_some()
}

/// Saves a reminder and gives its id. If an open reminder with the same text, time and
/// project already exists, returns its id without adding a duplicate.
fn insert_reminder(
    s: &mut App,
    text: String,
    at: Option<i64>,
    project_id: Option<i64>,
) -> Option<i64> {
    let mut id = 0;
    let needle = text.trim().to_owned();
    edit_reminders(s, |items| {
        if let Some(existing) = items.iter().find(|item| {
            item["closed"].as_bool() != Some(true)
                && item["at"].as_i64() == at
                && item["project_id"].as_i64() == project_id
                && item["text"]
                    .as_str()
                    .is_some_and(|saved| saved.trim().eq_ignore_ascii_case(&needle))
        }) && let Some(found_id) = existing["id"].as_i64()
        {
            id = found_id;
            return;
        }
        id = next_id(items);
        let made = Reminder { id, text, at, project_id, once: true, ..Default::default() };
        items.push(serde_json::json!(made));
    })
    .then_some(id)
}

/// Adds a reminder and returns its number, so it can be taken back.
pub(super) fn remind_about(
    s: &mut App,
    text: String,
    at: i64,
    project: Option<i64>,
) -> Option<i64> {
    insert_reminder(s, text, Some(at), project)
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

/// The dark shape the pill and the panel share, by the style picked in Settings. `open` is how
/// far the pill of this `size` has grown into the panel, from 0 to 1.
pub(super) fn shell_shape(
    body: El,
    prefs: &island::Prefs,
    size: (f32, f32),
    open: f32,
    keyed: bool,
) -> El {
    let round = prefs.round(open).min(size.1 / 2.0);
    match prefs.style {
        Style::Bar => notch_style::bar(
            prefs.theme,
            size,
            prefs.ear(open),
            round,
            body.clip_corners([0.0, 0.0, round, round]),
        ),
        Style::Island | Style::Glass => {
            let glass = prefs.style == Style::Glass;
            notch_style::tint(body, prefs.theme, glass && !keyed)
                .clip_corners([round; 4])
                .radius(round)
                .border(1.0, ink(if glass { 0.2 } else { 0.09 }))
        }
    }
}

/// One lyric line in the collapsed pill, between the album cover and the equalizer. Both ends
/// take the same width, or the words would centre between them and not in the pill; the text
/// must fill its slot too, because `align` centres inside the text box.
fn lyric_line(art: El, words: &str, cue: usize) -> El {
    row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(el().size(22.0, 22.0).child(art))
        .child(notch_desk::roll(
            el().grow(1.0).min_w(0.0).child(
                text(words.to_owned())
                    .font(face(12.0, 650.0))
                    .color(Color::WHITE)
                    .w_full()
                    .truncate()
                    .align(rune::Align::Center),
            ),
            cue,
        ))
        .child(el().size(22.0, 14.0).center().child(notch_desk::bars()))
}

/// A plain progress bar that fills the room it is given.
pub(super) fn meter(share: f32, tone: Color) -> El {
    let share = share.clamp(0.0, 1.0);
    row()
        .grow(1.0)
        .h(4.0)
        .radius(2.0)
        .clip_rounded(2.0)
        .fill(ink(0.18))
        .child(el().h(4.0).radius(2.0).fill(tone).grow(share.max(0.0001)))
        .child(el().grow((1.0 - share).max(0.0001)))
}

/// The volume or brightness just changed; `wide` is how much room the bar has.
fn level_line(level: crate::desk::levels::Level, motion: bool, wide: f32) -> El {
    use crate::desk::levels::Kind;
    static POP: [rune::Beat; 3] = [
        rune::Beat::new(0.0).scale(0.8),
        rune::Beat::new(0.11).scale(1.15),
        rune::Beat::new(0.24),
    ];
    let (glyph, label) = match level.kind {
        Kind::Brightness => (&ui::SUN, t("Brightness")),
        Kind::Volume if level.muted => (&ui::MUTED, t("Muted")),
        Kind::Volume => (&ui::VOLUME, t("Volume")),
    };
    let value = if level.muted {
        t("Muted").to_owned()
    } else {
        format!("{}%", level.value)
    };
    let mut symbol = el()
        .size(18.0, 18.0)
        .center()
        .child(icon(glyph, 16.0).color(ink(0.8)));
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
        .child(row().w(wide).child(meter(level.fraction(motion), ink(0.8))))
        .child(
            text(value)
                .w(44.0)
                .font(face(12.0, 650.0))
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

/// "1 day late", for a task that was due `days` ago.
fn late_words(days: i64) -> String {
    if days == 1 {
        t("1 day late").to_owned()
    } else {
        format!("{days} {}", t("days late"))
    }
}

/// The task the collapsed pill names, and when it was or is due.
fn told_task(s: &App, overdue: bool) -> Option<(&Task, String)> {
    let found = buckets(&s.store.tasks);
    let task = if overdue {
        found.overdue.first().copied()
    } else {
        found.today.iter().min_by_key(|task| task.due_date).copied()
    }?;
    let at = task.due_date?;
    let when = if overdue {
        late_words((ui::today() - day_of(at)?).num_days())
    } else {
        calendar::clock(at)
    };
    Some((task, when))
}

/// The forecast's code for rain, for the icon that announces it.
const RAIN: i64 = 61;

fn pill(s: &App, k: &Kit) -> El {
    if let Some(alert) = s.island.card.alert() {
        return super::notch_alert::card(s, alert);
    }
    let small = |words: String| text(words).font(face(11.5, 500.0)).color(ink(0.62));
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
                line = level_line(level, !s.island.reduced_motion.get(), 114.0);
            }
        }
        Pill::Bot(..) if super::notch_bot::beside_timer(s, k).is_none() => {
            line = super::notch_bot::line(s, k);
        }
        Pill::Focus | Pill::Bot(..) => {
            let title = s
                .timer
                .task
                .and_then(|id| s.store.task(id))
                .map_or_else(|| t("Free session").to_owned(), |task| task.title.clone());
            let total = s.timer.total().max(1) as f32;
            let done = 1.0 - s.timer.shown as f32 / total;
            line = line
                .child(ui::tile(&ui::TIMER, FOCUS_TILE, 20.0))
                .child(
                    text(clock(s.timer.shown))
                        .font(face(13.5, 700.0))
                        .color(ui::rgb(clock_tone(s))),
                )
                .child(el().grow(1.0).min_w(0.0).child(small(title).truncate()))
                .child(row().w(50.0).child(meter(done, ui::rgb(phase_tone(s)))))
                .children(super::notch_bot::beside_timer(s, k));
        }
        Pill::Tasks { overdue, today } => {
            let late = overdue > 0;
            let tone = if late { ui::rgb(RED) } else { ink(0.62) };
            // The counts can be a moment ahead of the tasks while the workspace reloads.
            let (told, when) = match told_task(s, late) {
                Some((task, when)) => (Some(task), when),
                None => (None, String::new()),
            };
            let title = told.map_or("", |task| task.title.as_str());
            line = line
                .children(told.map(|task| tile_of(s, task)))
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text(title.to_owned())
                            .font(face(12.0, 600.0))
                            .color(Color::WHITE)
                            .truncate(),
                    ),
                )
                .child(text(when).font(face(11.5, 600.0)).color(tone));
            let more = (overdue + today).saturating_sub(1);
            if more > 0 {
                line = line.child(small(format!("+{more}")));
            }
        }
        Pill::Lyric => {
            let words = s.island.desk.lyric().map_or("", |(_, line, _)| line);
            line = lyric_line(notch_desk::cover(s, 22.0, 6.0), words, s.island.lyric_cues);
        }
        // Drawn above, for as long as there is something to show.
        Pill::Alert(_) => {}
        Pill::Idle | Pill::Clock | Pill::Sky => {
            line = idle_line(&s.island.shell.prefs, &s.island.desk.sky, &s.island);
        }
        Pill::Left(count) => {
            line = idle_line(&s.island.shell.prefs, &s.island.desk.sky, &s.island)
                .child(small(format!("{count} {}", t("left"))));
        }
        Pill::Rain(hour) => {
            let frame = if s.island.reduced_motion.get() {
                0
            } else {
                s.island.frame
            };
            line = row()
                .gap(8.0)
                .center()
                .child(
                    text(Local::now().format("%H:%M").to_string())
                        .font(face(14.0, 650.0))
                        .color(Color::WHITE),
                )
                .child(notch_style::weather(
                    RAIN,
                    true,
                    frame,
                    s.island.shell.prefs.weather_icons,
                    notch_style::WeatherSlot::Compact,
                ))
                .child(
                    text(format!("{} {hour:02}:00", t("Rain")))
                        .font(face(11.5, 600.0))
                        .color(ui::rgb(BLUE)),
                );
        }
    }
    row()
        .w_full()
        .h(NOTCH_SIZE.1)
        .px(if state.idle() { 8.0 } else { 14.0 })
        .center()
        .role("button")
        .label(match state {
            Pill::Bot(..) => super::notch_bot::label(s),
            _ => t("Open the notch panel").to_owned(),
        })
        .child(line)
        .on_press_tx(|s: &mut App, tx| match super::notch_bot::waiting(s) {
            Some(bot) if !s.island.shell.open() => super::notch_bot::open(s,bot,tx),
            _ => island::toggle_panel(s, tx),
        })
}

/// Focus counts in the accent; a break is quiet.
fn phase_tone(s: &App) -> &'static str {
    if s.timer.on_break { GREEN } else { HOT }
}

/// The running clock: amber while focusing, green on a break.
fn clock_tone(s: &App) -> &'static str {
    if s.timer.on_break { GREEN } else { AMBER }
}

fn tile_of(s: &App, task: &Task) -> El {
    ui::task_tile(project_of(s, task), 20.0)
}

fn project_of<'a>(s: &'a App, task: &Task) -> Option<&'a vestra_core::Project> {
    s.store
        .projects
        .iter()
        .find(|project| Some(project.id) == task.project_id)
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

/// Quiet words that act when pressed.
pub(super) fn text_link(words: &str) -> El {
    el().h(24.0)
        .center()
        .child(
            text(words.to_owned())
                .font(face(12.0, 600.0))
                .color(ink(0.76)),
        )
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
}

fn link(words: &'static str, target: crate::Page) -> El {
    row()
        .h(24.0)
        .gap(4.0)
        .center_y()
        .child(hint(t(words)))
        .child(icon(&ui::ARROW_UP_RIGHT, 13.0).color(ink(0.7)))
        .role("button")
        .label(t(words))
        .focusable(true)
        .press_on_return()
        .on_press_tx(move |_: &mut App, tx| {
            crate::open_in_main(crate::NotchJump::Page(target), tx);
        })
}

/// A bordered field with a leading icon, as the desktop Notch draws its inputs.
pub(super) fn boxed(
    glyph: &'static Icon,
    input: TextInput,
    k: &Kit,
    tall: f32,
    key: &'static str,
) -> El {
    row()
        .w_full()
        .h(tall)
        .px(10.0)
        .center_y()
        .radius(10.0)
        .fill(ink(0.05))
        .border(1.0, ui::rgb(BLUE).alpha(0.4))
        .child(icon(glyph, 15.0).color(ui::rgb(BLUE)))
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .child(input.plain().width(None).build(k).key(key)),
        )
}

pub(super) fn hint(words: impl Into<String>) -> El {
    let words = words.into();
    #[cfg(test)]
    note_today_words(&words);
    text(words).font(face(12.0, 500.0)).color(ink(0.78))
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
    #[cfg(test)]
    note_today_words(words);
    text(words.to_owned())
        .font(face(14.0, 650.0))
        .color(ink(0.96))
}

/// A panel button; the primary one is white and there is one to a page.
pub(super) fn button(glyph: Option<&'static Icon>, name: &str, primary: bool) -> El {
    let tone = if primary { Color::BLACK } else { ui::rgb(INK) };
    let mut item = row()
        .h(28.0)
        .px(12.0)
        .gap(6.0)
        .center()
        .radius(8.0)
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return();
    item = if primary {
        item.fill(ink(0.96)).hover_fill(ink(0.85))
    } else {
        item.fill(ink(0.05))
            .border(1.0, ink(0.16))
            .hover_fill(ink(0.12))
    };
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, 13.0).color(tone));
    }
    #[cfg(test)]
    note_today_words(name);
    item.child(text(name.to_owned()).font(face(12.0, 650.0)).color(tone))
}

pub(super) fn action(name: &str) -> El {
    button(None, name, true)
}

pub(super) fn start_focus(s: &mut App, task: Option<i64>, tx: &mut Tx) {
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

fn ring(late: bool) -> El {
    el().size(16.0, 16.0)
        .radius(8.0)
        .focusable(true)
        .press_on_return()
        .border(1.5, if late { ui::rgb(RED) } else { ink(0.55) })
        .hover_fill(ink(0.2))
        .role("checkbox")
}

fn check(id: i64, title: &str, late: bool) -> El {
    ring(late)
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
    row().w_full().min_h(30.0).gap(10.0).center_y()
}

pub(super) fn title_of(words: &str) -> El {
    el().grow(1.0).min_w(0.0).child(
        text(words.to_owned())
            .font(face(13.5, 550.0))
            .color(ui::rgb(INK))
            .truncate(),
    )
}

fn task_row(s: &App, task: &Task, when: String, late: bool) -> El {
    let id = task.id;
    plate()
        .child(check(id, &task.title, late))
        .child(tile_of(s, task))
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
        .child(hint(when).color(if late { ui::rgb(RED) } else { ink(0.8) }))
        .child(
            tool(&ui::PLAY, format!("{}: {}", t("Start focus"), task.title))
                .on_press_tx(move |s: &mut App, tx| start_focus(s, Some(id), tx))
                .key(format!("notch-play-{id}")),
        )
        .key(format!("notch-task-{id}"))
}

fn reminder_row(id: i64, words: &str, at: Option<i64>, when: String) -> El {
    let due = at.is_some_and(|at| at <= Local::now().timestamp());
    let done = move |s: &mut App| remove_reminder(s, id);
    plate()
        .child(
            ring(due)
                .label(format!("{}: {words}", t("Mark done")))
                .on_press(done)
                .key(format!("notch-reminder-ring-{id}")),
        )
        .child(ui::tile(&ui::BELL, BELL_TILE, 20.0))
        .child(title_of(words))
        .child(hint(when).color(ui::rgb(if due { RED } else { AMBER })))
        .child(
            tool(&ui::CHECK, format!("{}: {words}", t("Mark done")))
                .on_press(done)
                .key(format!("notch-reminder-done-{id}")),
        )
        .key(format!("notch-reminder-{id}"))
}

pub(super) fn divider() -> El {
    el().w(1.0).h(84.0).fill(ink(0.12))
}

fn today_tab(s: &App) -> El {
    let normal = if due_counts(s) == (0, 0) && today_reminders(s).is_empty() && super::update_notice::news(s).is_none()
    {
        all_clear(s)
    } else {
        row()
            .w_full()
            .h_full()
            .gap(20.0)
            .center_y()
            .child(day_so_far(s))
            .child(divider())
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .h_full()
                    .justify_center()
                    .child(agenda(s)),
            )
    };
    if super::morning_brief::ready(s) {
        col().w_full().h_full().gap(4.0)
            .child(button(None,t("Morning Brief"),false).key("notch-today-brief").on_press_tx(super::morning_brief::open))
            .child(normal.grow(1.0).min_h(0.0))
    } else { normal }
}

/// Nothing is due: the pet, and what the user may want to do instead.
fn all_clear(s: &App) -> El {
    let mut page = row().w_full().h_full().center().gap(24.0);
    let prefs = s.island.shell.prefs;
    if prefs.idle == notch_style::Idle::Animal {
        page = page.child(notch_style::pet(prefs.pet, s.island.frame).size(78.0, 57.0));
    }
    page.child(
        col()
            .gap(9.0)
            .child(
                col()
                    .child(heading(t("All caught up for today")).font(ui::display(19.0, 700.0)))
                    .child(date_and_weather(s)),
            )
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        button(Some(&ui::PLUS), t("Add task"), true)
                            .on_press(|s: &mut App| {
                                s.island.tab = 1;
                                s.island.kind = 0;
                            })
                            .key("notch-add-task"),
                    )
                    .child(
                        button(None, t("View tomorrow"), false)
                            .on_press(|s: &mut App| {
                                s.island.tab = 4;
                                s.island.day = Some(ui::today() + Duration::days(1));
                            })
                            .key("notch-tomorrow"),
                    )
                    .child(
                        button(Some(&ui::TIMER), t("Start a free focus"), false)
                            .on_press_tx(|s: &mut App, tx| start_focus(s, None, tx))
                            .key("notch-free-focus"),
                    ),
            ),
    )
}

/// Test-only record of the reminder rows the agenda really built, so a test can see
/// which reminders reached the list (Rune's El keeps its children private).
#[cfg(test)]
thread_local! {
    static AGENDA_ROWS_BUILT: std::cell::RefCell<Option<Vec<(i64, String)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Test-only record of the words the Today tab put on screen and whether it built the
/// agenda view, so a test can tell the all-clear screen from the agenda.
#[cfg(test)]
thread_local! {
    static TODAY_WORDS_BUILT: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
    static AGENDA_VIEW_BUILT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn note_today_words(words: &str) {
    TODAY_WORDS_BUILT.with(|built| {
        if let Some(built) = built.borrow_mut().as_mut() {
            built.push(words.to_owned());
        }
    });
}

fn agenda(s: &App) -> El {
    #[cfg(test)]
    AGENDA_VIEW_BUILT.with(|built| built.set(true));
    let mut found = buckets(&s.store.tasks);
    let mut items = today_reminders(s);
    let count = found.overdue.len() + found.today.len();
    let update = super::update_notice::notch_row(s);
    let rows = count + items.len() + usize::from(update.is_some());
    let total = count + found.done_today;
    let progress = format!("{} {} {total} {}", found.done_today, t("of"), t("done"));
    let summary = if total == 0 && items.is_empty() {
        hint(t("All caught up for today"))
    } else if total == 0 {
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
    let mut body = col().w_full().children(update);
    found.today.sort_by_key(|task| task.due_date);
    for task in found.overdue.into_iter().chain(found.today) {
        let Some(at) = task.due_date else { continue };
        let Some(day) = day_of(at) else { continue };
        let days = (ui::today() - day).num_days();
        let late = days > 0;
        let when = if late {
            late_words(days)
        } else {
            calendar::clock(at)
        };
        body = body.child(task_row(s, task, when, late));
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
            #[cfg(test)]
            AGENDA_ROWS_BUILT.with(|rows| {
                if let Some(rows) = rows.borrow_mut().as_mut() {
                    rows.push((id, words.clone()));
                }
            });
            body = body.child(reminder_row(id, &words, at, when));
        }
    }
    let list = col().w_full().child(header).child(scroll(body));
    // One or two rows sit in the middle, level with the clock.
    if rows < 3 {
        list.h(24.0 + 30.0 * rows as f32)
    } else {
        list.h_full()
    }
}

/// Tasks and reminders in one day from which the Calendar tab calls it full.
const FULL_DAY: usize = 4;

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
    let mut week = row().w_full().gap(5.0);
    let mut agenda = col().w_full();
    let mut empty = true;
    let mut full = Vec::new();
    for offset in 0..7 {
        let day = first + Duration::days(offset);
        let on = selected == Some(day);
        let today = day == first;
        let weekday = days[day.weekday().num_days_from_monday() as usize];
        let mut due = 0;
        for (at, task, reminder) in events.iter().filter(|event| day_of(event.0) == Some(day)) {
            due += 1;
            if selected.is_some_and(|pick| pick != day) {
                continue;
            }
            empty = false;
            let when = if today || selected.is_some() {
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
                agenda = agenda.child(task_row(s, task, when, false));
            } else if let Some((id, words)) = reminder {
                agenda = agenda.child(reminder_row(*id, words, Some(*at), when));
            }
        }
        if due >= FULL_DAY {
            full.push(calendar::weekday(day));
        }
        let small = |words: String| text(words).font(face(11.0, 550.0)).color(ink(0.62));
        week = week.child(
            col()
                .grow(1.0)
                .w(0.0)
                .h(78.0)
                .py(8.0)
                .items_center()
                .radius(10.0)
                .fill(ink(if on {
                    0.2
                } else if today {
                    0.1
                } else {
                    0.0
                }))
                .hover_fill(ink(0.12))
                .child(small(weekday.to_owned()))
                .child(el().grow(1.0))
                .child(
                    text(day.day().to_string())
                        .font(face(16.0, 700.0))
                        .color(Color::WHITE),
                )
                .child(el().grow(1.0))
                .child(small(if due > 0 {
                    format!("{due} {}", t("due"))
                } else {
                    " ".to_owned()
                }))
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
    let load = match full.as_slice() {
        [] => t("No day looks full").to_owned(),
        [one] => format!("{one} {}", t("is full")),
        [most @ .., last] => {
            format!("{} {} {last} {}", most.join(", "), t("and"), t("are full"))
        }
    };
    row()
        .w_full()
        .h_full()
        .gap(20.0)
        .center_y()
        .child(
            col().w(318.0).gap(8.0).child(week).child(
                row()
                    .w_full()
                    .center_y()
                    .child(
                        el().grow(1.0)
                            .min_w(0.0)
                            .child(hint(load).font(face(11.5, 500.0)).truncate()),
                    )
                    .child(link("Open Calendar", crate::Page::Calendar)),
            ),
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
                        .h(24.0)
                        .center_y()
                        .child(el().grow(1.0).min_w(0.0).child(hint(label).truncate()))
                        .child(
                            text_link(toggle)
                                .on_press(move |s: &mut App| {
                                    s.island.day = selected.is_none().then_some(first)
                                })
                                .key("notch-cal-range"),
                        ),
                )
                .child(scroll(agenda)),
        )
}

/// One choice of a switch or a row of presets.
pub(super) fn segment(glyph: Option<&'static Icon>, name: &str, on: bool) -> El {
    let tone = if on { Color::WHITE } else { ink(0.7) };
    let mut item = row()
        .h(24.0)
        .px(9.0)
        .gap(5.0)
        .center()
        .radius(7.0)
        .fill(ink(if on { 0.16 } else { 0.0 }))
        .hover_fill(ink(0.12))
        .role("tab")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return();
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, 12.0).color(tone));
    }
    item.child(text(name.to_owned()).font(face(11.5, 600.0)).color(tone))
}

/// The groove the segments of one switch sit in.
pub(super) fn switch() -> El {
    row().gap(2.0).px(2.0).py(2.0).radius(9.0).fill(ink(0.06))
}

/// A small choice or fact that stands alone, such as a date or a project.
pub(super) fn chip(glyph: Option<&'static Icon>, words: &str, on: bool) -> El {
    toned(glyph, words, on, None)
}

/// A chip in the colour of what was read from the words: blue for a date, amber for a priority.
fn toned(glyph: Option<&'static Icon>, words: &str, on: bool, tone: Option<&str>) -> El {
    let tone = tone.map(ui::rgb);
    let mut item = row()
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .fill(tone.map_or(ink(if on { 0.18 } else { 0.07 }), |tone| tone.alpha(0.2)));
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, 14.0).color(tone.unwrap_or(ink(0.7))));
    }
    item.child(
        text(words.to_owned())
            .font(face(12.0, 500.0))
            .color(tone.unwrap_or(if on { Color::WHITE } else { ink(0.76) }))
            .truncate(),
    )
}

fn pick(glyph: Option<&'static Icon>, words: &str, on: bool) -> El {
    pressable(chip(glyph, words, on), words)
}

fn pressable(chip: El, words: &str) -> El {
    chip.hover_fill(ink(0.14))
        .role("button")
        .label(words.to_owned())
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
    let mut choices = switch().w_full();
    for time in ["", "08:00", "09:00", "12:00", "14:00", "17:00", "20:00"] {
        let label = if time.is_empty() { t("Auto") } else { time };
        choices = choices.child(
            segment(None, label, time == s.remind_time.text.trim())
                .grow(1.0)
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

/// A reminder's quick times: what to write in the time box, on which day, and its name.
fn quick_times(now: chrono::DateTime<Local>) -> [(String, NaiveDate, String); 3] {
    let soon = now + Duration::minutes(30);
    let today = now.date_naive();
    let evening = if now.format("%H:%M").to_string().as_str() < "17:30" {
        ("17:30".to_owned(), today, format!("{} 17:30", t("At")))
    } else {
        let soon = now + Duration::minutes(60);
        let at = soon.format("%H:%M").to_string();
        (at, soon.date_naive(), t("In 1 hour").to_owned())
    };
    [
        (
            soon.format("%H:%M").to_string(),
            soon.date_naive(),
            t("In 30 min").to_owned(),
        ),
        evening,
        (
            "09:00".to_owned(),
            today + Duration::days(1),
            format!("{} 09:00", t("Tomorrow")),
        ),
    ]
}

/// The day and time chips over the words, showing what was read from them.
fn capture_when(s: &App, quick: &super::quickadd::Quick, due: Result<Option<i64>, ()>) -> El {
    let reminder = s.island.kind == 2;
    let at = due.ok().flatten();
    let day = at.and_then(day_of).or(s.island.capture_day);
    let typed = s.remind_time.text.trim();
    let mut line = row().gap(6.0).center_y();
    let mut quick_pick = false;
    if reminder {
        for (index, (time, date, name)) in quick_times(Local::now()).into_iter().enumerate() {
            let on = !typed.is_empty() && typed == time && s.island.capture_day == Some(date);
            quick_pick |= on;
            line = line.child(
                pick(None, &name, on)
                    .on_press(move |s: &mut App| {
                        s.island.capture_day = (!on).then_some(date);
                        s.remind_time = rune::TextEdit::new(if on { "" } else { time.as_str() });
                    })
                    .key(format!("notch-quick-{index}")),
            );
        }
    } else {
        if quick.priority == "high" || quick.priority == "urgent" {
            let (word, tone) = if quick.priority == "high" {
                ("High", AMBER)
            } else {
                ("Urgent", RED)
            };
            line = line.child(toned(None, t(word), false, Some(tone)));
        }
        let label = match day {
            Some(day) if day == ui::today() => t("Today").to_owned(),
            Some(day) if day == ui::today() + Duration::days(1) => t("Tomorrow").to_owned(),
            Some(day) => super::date_picker::short_day(day),
            None => t("Pick a date").to_owned(),
        };
        line = line.child(date_pick(&label, day));
    }
    let set = !quick_pick && (quick.due.is_some() || !typed.is_empty());
    let time = if due.is_err() {
        t("Use HH:MM").to_owned()
    } else if let Some(at) = at.filter(|_| set) {
        calendar::clock(at)
    } else {
        t(if reminder { "Pick a time" } else { "Time" }).to_owned()
    };
    let tone = set.then_some(if reminder { AMBER } else { BLUE });
    line.child(
        pressable(toned(Some(&ui::CLOCK), &time, false, tone), &time)
            .on_press(|s: &mut App| s.island.detail = Some(Detail::CaptureTime))
            .key("notch-capture-time"),
    )
}

fn date_pick(label: &str, day: Option<NaiveDate>) -> El {
    let tone = day.map(|_| BLUE);
    pressable(toned(Some(&ui::CALENDAR), label, false, tone), label)
        .on_press(move |s: &mut App| {
            s.island.date_start = day.unwrap_or_else(ui::today);
            s.island.detail = Some(Detail::CaptureDate);
        })
        .key("notch-capture-date")
}

/// What Capture saved last, with a way back and a way in.
fn last_saved(s: &App) -> Option<El> {
    let item = s.island.captured.first()?;
    let saved = item.saved;
    Some(
        row()
            .w_full()
            .h(28.0)
            .gap(9.0)
            .center_y()
            .child(icon(&ui::STATUS_DONE, 15.0).color(ui::rgb(GREEN)))
            .child(
                text(item.title.clone())
                    .font(face(12.0, 550.0))
                    .color(ui::rgb(INK))
                    .max_w(380.0)
                    .truncate(),
            )
            .child(hint(t("saved")))
            .child(el().grow(1.0))
            .child(
                button(Some(&ui::UNDO), t("Undo"), false)
                    .on_press(undo_capture)
                    .key("notch-undo"),
            )
            .child(
                button(None, t("Open"), false)
                    .on_press_tx(move |s: &mut App, tx| match saved {
                        Saved::Task(id) => crate::open_in_main(crate::NotchJump::Task(id), tx),
                        Saved::Note(id) => crate::open_in_main(crate::NotchJump::Note(id), tx),
                        Saved::Reminder(_) => s.island.tab = 0,
                    })
                    .key("notch-open-saved"),
            ),
    )
}

fn capture_tab(s: &App, k: &Kit) -> El {
    let note = s.island.kind == 1;
    let reminder = s.island.kind == 2;
    let mut kinds = switch();
    for (index, (name, glyph)) in [
        ("Task", &ui::SQUARE_CHECK),
        ("Note", &ui::NOTES),
        ("Reminder", &ui::BELL),
    ]
    .into_iter()
    .enumerate()
    {
        kinds = kinds.child(
            segment(Some(glyph), t(name), s.island.kind == index)
                .on_press(move |s: &mut App| s.island.kind = index)
                .key(format!("notch-kind-{index}")),
        );
    }
    let input = if note {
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
            .rows(2)
            .max_height(50.0)
            .on_edit(|s: &mut App| &mut s.new_task)
            .build(k)
    } else {
        TextInput::new(&s.new_task)
            .placeholder(t(if reminder {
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
    let quick = capture_input(s);
    let due = capture_due(s, quick.due);
    let typed = !s.new_task.text.trim().is_empty();
    let ready = typed && (note || due.is_ok());
    let save_label = ["Save task", "Save note", "Save reminder"][s.island.kind.min(2)];
    let save = action(t(save_label))
        .opacity(if ready { 1.0 } else { 0.45 })
        .key("notch-save");
    let save = if ready {
        save.on_press_tx(capture)
    } else {
        save
    };
    let project = s
        .store
        .projects
        .iter()
        .any(|p| p.status != "archived")
        .then(|| {
            let label = s
                .store
                .project_name(capture_project(s))
                .unwrap_or(t("No project"));
            pick(Some(&ui::FOLDER), label, false)
                .max_w(150.0)
                .on_press(|s: &mut App| s.island.detail = Some(Detail::CaptureProject))
                .key("notch-capture-project")
        });
    let top = row().w_full().h(28.0).center_y().gap(8.0);
    let page = col().w_full().h_full().gap(9.0);
    if note {
        let top = if let Some(search) = &s.nv.source {
            top.child(
                el().grow(1.0)
                    .min_w(0.0)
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
            top.child(kinds).child(el().grow(1.0)).children(project)
        };
        // An empty note has nothing to format yet: say where the last one went instead.
        let foot = if typed { None } else { last_saved(s) }.unwrap_or_else(|| {
            row()
                .w_full()
                .center_y()
                .child(super::notes_source::capture_tools())
                .child(el().grow(1.0))
                .child(save)
        });
        let paper = col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .pt(9.0)
            .pb(6.0)
            .pl(12.0)
            .pr(6.0)
            .radius(10.0)
            .fill(ink(0.05))
            .border(1.0, ui::rgb(BLUE).alpha(0.45))
            .child(
                el().w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(input.key("notch-capture")),
            )
            .child(foot);
        return page.child(top).child(paper);
    }
    let mut top = top
        .child(kinds)
        .child(el().grow(1.0))
        .child(capture_when(s, &quick, due));
    let mut below = row().w_full().h(28.0).gap(9.0).center_y();
    if reminder {
        let at = due.ok().flatten();
        let words = match at {
            Some(at) => {
                let day = day_of(at).unwrap_or_else(ui::today);
                let day = if day == ui::today() {
                    String::new()
                } else {
                    format!("{}, ", super::date_picker::short_day(day))
                };
                format!(
                    "{} {day}{}",
                    t("You get a notification at"),
                    calendar::clock(at)
                )
            }
            None => t("Without a time it waits on Today.").to_owned(),
        };
        let day = at.and_then(day_of).or(s.island.capture_day);
        let label = day.map_or_else(
            || t("Pick a date").to_owned(),
            super::date_picker::short_day,
        );
        below = below
            .child(icon(&ui::CLOCK, 14.0).color(ink(0.6)))
            .child(el().grow(1.0).min_w(0.0).child(hint(words).truncate()))
            .child(date_pick(&label, day))
            .children(project);
        if !typed && let Some(saved) = last_saved(s) {
            below = saved;
        }
    } else {
        top = top.children(project);
        below = below.child(icon(&ui::INFO, 14.0).color(ink(0.6))).child(
            hint(t(
                "Type tomorrow, monday, 14:30 or urgent and it is filled in.",
            ))
            .truncate(),
        );
        if let Some(saved) = last_saved(s) {
            below = saved;
        }
    }
    let tone = if reminder { AMBER } else { GREEN };
    let field = row()
        .w_full()
        .h(40.0)
        .pl(11.0)
        .pr(6.0)
        .center_y()
        .radius(10.0)
        .fill(ink(0.05))
        .border(1.0, ui::rgb(tone).alpha(0.45))
        .child(icon(if reminder { &ui::BELL } else { &ui::PLUS }, 15.0).color(ui::rgb(tone)))
        .child(el().grow(1.0).min_w(0.0).child(input.key("notch-capture")))
        .child(save);
    page.child(top).child(field).child(below)
}

fn search(s: &App, k: &Kit) -> El {
    const FILTERS: [&str; 4] = ["All", "Task", "Pages", "File"];
    let mut filters = switch();
    for (index, name) in FILTERS.into_iter().enumerate() {
        filters = filters.child(
            segment(None, t(name), s.island.filter == index)
                .on_press(move |s: &mut App| s.island.filter = index)
                .key(format!("notch-filter-{index}")),
        );
    }
    col()
        .w_full()
        .h_full()
        .gap(5.0)
        .child(
            boxed(
                &ui::SEARCH,
                TextInput::new(&s.query)
                    .placeholder(t("Search workspace…"))
                    .on_edit(|s: &mut App| &mut s.query)
                    .on_change(|s: &mut App, _| s.store.search_notch(&s.query.text)),
                k,
                36.0,
                "notch-field",
            )
            .pr(4.0)
            .child(filters)
            .key("notch-search-box"),
        )
        .child(scroll(col().w_full().children(search_hits(s))))
}

/// Workspace search across tasks, notes and files.
pub(super) fn search_hits(s: &App) -> Vec<El> {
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
            let place = project_of(s, task).map_or(t("Task"), |project| project.name.as_str());
            (
                tile_of(s, task),
                task.title.clone(),
                place.to_owned(),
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
            let (glyph, tone) = ui::folder_mark(folder);
            (
                ui::tile(glyph, tone, 20.0),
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
            let (glyph, tone) = super::files::kind_mark(name);
            (
                ui::tile(glyph, tone, 20.0),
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
        .map(|(index, (tile, title, place, jump))| {
            row()
                .key(format!("notch-hit-{index}"))
                .w_full()
                .min_h(28.0)
                .gap(10.0)
                .px(8.0)
                .center_y()
                .radius(8.0)
                .hover_fill(ink(0.09))
                .role("button")
                .label(title.clone())
                .focusable(true)
                .press_on_return()
                .child(tile)
                .child(title_of(&title))
                .child(hint(place).max_w(220.0).truncate())
                .on_press_tx(move |_: &mut App, tx| crate::open_in_main(jump, tx))
        })
        .collect()
}

/// The tasks a focus session can be for.
pub(super) fn pickable(s: &App) -> impl Iterator<Item = &Task> {
    s.store.tasks.iter().filter(|task| is_open(task))
}

fn task_picker(s: &App) -> El {
    let mut choices = col().w_full();
    let options = std::iter::once((None, t("Free session")))
        .chain(pickable(s).map(|task| (Some(task), task.title.as_str())));
    for (task, name) in options {
        let id = task.map(|task| task.id);
        let mut item = plate()
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .press_on_return()
            .hover_fill(ink(0.08))
            .child(task.map_or_else(
                || ui::tile(&ui::TIMER, FOCUS_TILE, 20.0),
                |task| tile_of(s, task),
            ))
            .child(title_of(name));
        if id == s.timer.task {
            item = item.child(icon(&ui::CHECK, 16.0).color(Color::WHITE));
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
    let today = ui::today();
    let (sessions, seconds) = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(today))
        .fold((0, 0), |(count, sum), session| {
            (count + 1, sum + session.seconds)
        });
    let label = if active {
        let phase = if timer.on_break {
            t("Break").to_owned()
        } else {
            format!("{} {}", t("Session"), timer.rounds + 1)
        };
        if running {
            let ends = Local::now() + Duration::seconds(timer.shown);
            format!("{} {} · {phase}", t("Ends"), ends.format("%H:%M"))
        } else if timer.paused.is_some() {
            format!("{} · {phase}", t("Paused"))
        } else {
            phase
        }
    } else if sessions == 0 {
        t("No sessions yet today").to_owned()
    } else {
        format!(
            "{sessions} {}, {}",
            t(if sessions == 1 { "session" } else { "sessions" }),
            super::focus::duration(seconds)
        )
    };
    let clock = col()
        .w(156.0)
        .gap(2.0)
        .child(
            text(clock(timer.shown))
                .font(ui::display(36.0, 750.0))
                .color(if active {
                    ui::rgb(clock_tone(s))
                } else {
                    Color::WHITE
                }),
        )
        .child(hint(label).truncate());
    let task = timer.task.and_then(|id| s.store.task(id));
    let name = task.map_or(t("Free session"), |task| task.title.as_str());
    let mut attached = row()
        .w_full()
        .h(24.0)
        .gap(9.0)
        .center_y()
        .child(task.map_or_else(
            || ui::tile(&ui::TIMER, FOCUS_TILE, 20.0),
            |task| tile_of(s, task),
        ))
        .child(title_of(name));
    let mut controls = row().w_full().gap(6.0).center_y();
    let mut page = col().grow(1.0).min_w(0.0).gap(11.0);
    if active {
        let done = 1.0 - timer.shown as f32 / timer.total().max(1) as f32;
        attached = attached.child(
            hint(format!(
                "{}%",
                (done.clamp(0.0, 1.0) * 100.0).round() as i64
            ))
            .color(ui::rgb(clock_tone(s))),
        );
        page = page
            .child(attached)
            .child(row().w_full().child(meter(done, ui::rgb(phase_tone(s)))));
    } else {
        let due = task
            .and_then(|task| task.due_date)
            .filter(|at| day_of(*at) == Some(today))
            .map(|at| hint(format!("{} {}", t("due at"), calendar::clock(at))));
        page = page.child(
            attached
                .children(due)
                .child(icon(&ui::CHEVRON_DOWN, 14.0).color(ink(0.7)))
                .role("button")
                .label(t("Choose task"))
                .focusable(true)
                .press_on_return()
                .on_press(|s: &mut App| s.island.detail = Some(Detail::Tasks))
                .key("notch-choose-task"),
        );
        for (work, rest) in [(15, 5), (25, 5), (50, 10)] {
            controls = controls.child(
                pick(
                    None,
                    &format!("{work} / {rest}"),
                    (timer.minutes, timer.rest) == (work, rest),
                )
                .on_press(move |s: &mut App| s.timer.set_preset(work, rest))
                .key(format!("notch-length-{work}")),
            );
        }
        controls = controls.child(el().grow(1.0)).child(
            button(Some(&ui::GAUGE), t("Stats"), false)
                .on_press_tx(|_: &mut App, tx| {
                    crate::open_in_main(crate::NotchJump::Page(crate::Page::Focus), tx);
                })
                .key("Stats"),
        );
    }
    let (word, glyph) = if running {
        ("Pause", &ui::PAUSE)
    } else if timer.paused.is_some() {
        ("Resume", &ui::PLAY)
    } else if timer.on_break {
        ("Start break", &ui::PLAY)
    } else {
        ("Start focus", &ui::PLAY)
    };
    controls = controls.child(
        button(Some(glyph), t(word), true)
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
        controls = controls
            .child(
                button(Some(&ui::RESET), t("Reset"), false)
                    .on_press(|s: &mut App| {
                        s.timer.on_break = false;
                        s.timer.clear();
                    })
                    .key("notch-reset"),
            )
            .child(
                button(
                    Some(&ui::SKIP),
                    t(if timer.on_break {
                        "Skip break"
                    } else {
                        "Skip to break"
                    }),
                    false,
                )
                .on_press_tx(super::focus::skip)
                .key("notch-skip"),
            );
    }
    page = page.child(controls);
    if !active {
        page = page.child(
            row()
                .gap(7.0)
                .center_y()
                .child(icon(&ui::BELL, 13.0).color(ink(0.6)))
                .child(hint(t("Reminders wait here until the break"))),
        );
    }
    row()
        .w_full()
        .h_full()
        .gap(20.0)
        .center_y()
        .child(clock)
        .child(divider())
        .child(page)
}

fn back(s: &mut App) {
    if s.island.detail == Some(Detail::Tray) {
        super::notch_tray::back(s);
        return;
    }
    s.island.detail = None;
    s.island.brief_pending = None;
    s.island.workflow_review = None;
    s.island.city_edit = false;
    s.open = None;
}

/// The working day the Today tab counts down, in minutes from midnight.
const WORK_DAY: (i64, i64) = (9 * 60, 18 * 60);

/// How much of the working day is gone and how long is left, until it is over.
fn work_day(minute: i64) -> Option<(f32, String)> {
    let (start, end) = WORK_DAY;
    let left = end - minute;
    if left <= 0 {
        return None;
    }
    let gone = (minute - start).max(0) as f32 / (end - start) as f32;
    let mut words = String::new();
    if left >= 60 {
        words = format!("{} {} ", left / 60, t("h"));
    }
    if left % 60 > 0 {
        words.push_str(&format!("{} {} ", left % 60, t("m")));
    }
    Some((gone, format!("{words}{} {:02}:00", t("until"), end / 60)))
}

/// Today's date with the weather beside it, which opens the hours ahead.
fn date_and_weather(s: &App) -> El {
    let mut weather = row().h(22.0).gap(5.0).center_y();
    weather = if let crate::desk::Sky::Known(sky) = &s.island.desk.sky {
        weather
            .child(notch_style::weather(
                sky.code,
                sky.day,
                s.island.frame,
                s.island.shell.prefs.weather_icons,
                notch_style::WeatherSlot::Inline,
            ))
            .child(
                text(format!("{}°", sky.temperature.round() as i64))
                    .font(face(12.0, 650.0))
                    .color(ui::rgb(INK)),
            )
    } else {
        weather.child(icon(&ui::CLOUD, 15.0).color(ink(0.7)))
    };
    row()
        .gap(8.0)
        .center_y()
        .child(hint(calendar::short_label(ui::today())).truncate())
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

fn day_so_far(s: &App) -> El {
    let now = Local::now();
    let mut clock = row().gap(10.0).center_y().child(
        text(now.format("%H:%M").to_string())
            .font(ui::display(31.0, 750.0))
            .color(Color::WHITE),
    );
    let prefs = s.island.shell.prefs;
    if prefs.idle == notch_style::Idle::Animal {
        clock = clock.child(notch_style::pet(prefs.pet, s.island.frame).size(38.0, 28.0));
    }
    let mut page = col()
        .w(186.0)
        .gap(3.0)
        .child(clock)
        .child(date_and_weather(s));
    let minute = i64::from(chrono::Timelike::hour(&now) * 60 + chrono::Timelike::minute(&now));
    if let Some((gone, words)) = work_day(minute) {
        page = page
            .child(row().w_full().pt(6.0).child(meter(gone, ink(0.7))))
            .child(hint(words).font(face(11.0, 500.0)));
    }
    page
}

fn tools(s: &App) -> El {
    let searching = s.island.detail == Some(Detail::Search);
    row()
        .gap(2.0)
        .center_y()
        .child(
            tool(&ui::SEARCH, t("Search").to_owned())
                .fill(ink(if searching { 0.13 } else { 0.0 }))
                .on_press_tx(|s: &mut App, tx| {
                    s.open = None;
                    s.island.detail = Some(Detail::Search);
                    tx.focus("notch-field", false);
                    island::fit(s, tx);
                })
                .key("notch-open-search"),
        )
        .child(
            tool(&ui::SETTINGS, t("Settings").to_owned())
                .on_press_tx(|s: &mut App, tx| {
                    island::handle(s, tx);
                    crate::open_in_main(crate::NotchJump::Settings(1), tx);
                })
                .key("notch-settings"),
        )
        .children(super::control_ui::notch_stop(s))
        .child(
            tool(&ui::CLOSE, t("Close notch").to_owned())
                .on_press_tx(island::handle)
                .key("notch-close"),
        )
}

fn panel(s: &App, k: &Kit) -> El {
    let tab = s.island.tab.min(TABS.len() - 1);
    let body = super::control_ui::notch_review(s).unwrap_or_else(||match s.island.detail {
        Some(Detail::Tray) => super::notch_tray::view(s, k),
        Some(Detail::MorningBrief) => super::morning_brief::panel(s),
        Some(Detail::Workflow) => super::canvas_workflow_run::panel(s),
        Some(Detail::WhatsAppApproval(id,digest)) => super::bot_whatsapp_approval::panel(s,super::bot_whatsapp_approval::Ticket{id,digest}),

        Some(Detail::PhoneCaptureApproval(id,hash))=>super::phone_capture::panel(s,super::phone_capture::Ticket{id,hash}),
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
            _ => notch_ask::ask_home(s, k),
        },
    });
    let mut rail = row()
        .w_full()
        .h(island::RAIL)
        .gap(2.0)
        .center_y()
        .justify_center();
    if let Some(level) = s.island.desk.level {
        // Off to the side, so a volume key never moves the tabs under the pointer.
        rail = rail
            .child(level_line(level, !s.island.reduced_motion.get(), 40.0).absolute(24.0, 13.0));
    }
    for (index, (name, glyph)) in TABS.iter().enumerate() {
        let on = index == tab && !matches!(s.island.detail, Some(Detail::Search | Detail::Tray));
        let tone = if on { Color::WHITE } else { ink(0.7) };
        let mut button = row()
            .h(30.0)
            .gap(7.0)
            .center()
            .radius(9.0)
            .fill(ink(if on { 0.13 } else { 0.0 }))
            .hover_fill(ink(0.12))
            .child(icon(glyph, 16.0).color(if on { ui::rgb(TAB_TONES[index]) } else { tone }));
        button = if on {
            button
                .pl(9.0)
                .pr(11.0)
                .child(text(t(name)).font(face(12.0, 650.0)).color(Color::WHITE))
        } else {
            button.w(32.0)
        };
        rail = rail.child(
            button
                .role("tab")
                .label(t(name))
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
        .child(
            row()
                .w(11.0)
                .justify_center()
                .child(el().w(1.0).h(18.0).fill(ink(0.14))),
        )
        .child(tools(s));
    let panel_height = s.island.shell.panel_height();
    // Locked lyrics give the tab bar's height back, so the panel is that much shorter.
    let bare = island::lyrics_locked(s);
    // Below the page, so nothing moves under the pointer when a reminder comes.
    let strip = super::notch_alert::panel_alert(s).map(|alert| super::notch_alert::strip(s, alert));
    let taken = if bare { 0.0 } else { island::RAIL } + strip.as_ref().map_or(0.0, |_| island::STRIP);
    let mut inner = row()
        .w_full()
        .h(panel_height - taken)
        .px(24.0)
        .pt(4.0)
        .pb(if bare || strip.is_some() { 4.0 } else { 16.0 })
        .center_y()
        .gap(12.0);
    // Search and the tray sit in the tab bar, so another tab is the way out of them.
    let nested = match s.island.detail {
        None | Some(Detail::Search) => false,
        Some(Detail::Tray) => super::notch_tray::nested(s),
        Some(_) => true,
    };
    if nested {
        inner = inner.child(
            tool(&ui::CHEVRON_LEFT, t("Back").to_owned())
                .on_press(back)
                .key("notch-back"),
        );
    }
    let mut content = col().grow(1.0).min_w(0.0).h_full().justify_center();
    if let Some(error) = &s.store.error {
        content = content.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(RED))
                .truncate(),
        );
    }
    let body = el().w_full().grow(1.0).min_h(0.0).center_y().child(body);
    col()
        .size(PANEL_SIZE.0, panel_height)
        .children((!bare).then_some(rail))
        .child(inner.child(content.child(body).key(format!("notch-body-{tab}"))))
        .children(strip)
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
            let progress = shell.expansion();
            let contents = if shell.open() {
                panel(s, k).opacity(((progress - 0.46) / 0.54).clamp(0.0, 1.0))
            } else {
                pill(s, k).opacity((1.0 - progress * 3.0).max(0.0) * shell.settled())
            };
            let body = row().size(w, h).center().child(contents);
            let keyed = s.island.anchor.is_some() && crate::corners::keyed_notch();
            let hung = shell_shape(body, &shell.prefs, (w, h), progress, keyed);
            let caption = (!shell.open())
                .then(|| super::notch_bot::status_caption(s))
                .flatten()
                .map(|words| {
                    let cap_max_w = (w + 2.0 * shell.prefs.ear(0.0) - 8.0).max(w);
                    row()
                        .key("notch-bot-status")
                        .w_full()
                        .justify_center()
                        .pt(4.0)
                        .child(
                            el().max_w(cap_max_w)
                                .px(8.0)
                                .py(2.0)
                                .radius(8.0)
                                .fill(Color::BLACK.alpha(0.82))
                                .child(
                                    text(words.to_owned())
                                        .font(face(10.5, 500.0))
                                        .color(ink(0.88))
                                        .truncate(),
                                ),
                        )
                });
            col()
                .h(h + gap + if caption.is_some() { island::BOT_CAPTION_HEIGHT } else { 0.0 })
                .pt(gap)
                .child(hung)
                .children(caption)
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
                .size(312.0, NOTCH_SIZE.1)
                .px(14.0)
                .center()
                .child(lyric_line(el(), "Love of My Life", 1))
        }

        let mut rt = rune::Runtime::new((), view, (312.0, NOTCH_SIZE.1), rune::Env::new(true, 1.0));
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
            (centre - 156.0).abs() < 1.5,
            "lyric centre {centre} should sit at the pill centre 156.0; glyphs {glyphs:?}"
        );
    }

    #[test]
    fn the_work_day_counts_down_and_then_goes_away() {
        assert_eq!(work_day(8 * 60), Some((0.0, "10 h until 18:00".into())));
        let (gone, words) = work_day(14 * 60 + 20).unwrap();
        assert!((gone - 320.0 / 540.0).abs() < 0.001);
        assert_eq!(words, "3 h 40 m until 18:00");
        assert_eq!(work_day(17 * 60 + 45).unwrap().1, "15 m until 18:00");
        assert_eq!(work_day(18 * 60), None);
    }

    #[test]
    fn quick_reminder_times_stay_ahead_of_the_clock() {
        let at = |hour, minute| {
            Local
                .with_ymd_and_hms(2026, 12, 11, hour, minute, 0)
                .single()
                .unwrap()
        };
        let day = |day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        let names = |now| quick_times(now).map(|(time, date, _)| (time, date));
        assert_eq!(
            names(at(14, 20)),
            [
                ("14:50".to_owned(), day(11)),
                ("17:30".to_owned(), day(11)),
                ("09:00".to_owned(), day(12)),
            ]
        );
        // Late in the evening half an hour from now is tomorrow, and 17:30 has passed.
        assert_eq!(
            names(at(23, 45))[..2],
            [("00:15".to_owned(), day(12)), ("00:45".to_owned(), day(12))]
        );
    }

    #[test]
    fn a_reminder_held_by_focus_is_announced_late_and_only_once() {
        let mut items = vec![
            serde_json::json!({"id": 1, "text": "Call", "at": 1_000}),
            serde_json::json!({"id": 2, "text": "Old", "at": 100}),
            serde_json::json!({"id": 3, "text": "Later", "at": 9_000}),
        ];
        assert!(hold_alerts(&mut items, 1_005));
        assert!(!hold_alerts(&mut items, 1_006), "marked once");
        // A 50 minute session later, well past the point where a late alert is dropped.
        assert_eq!(claim_alerts(&mut items, 4_000), ["Call"]);
        assert!(claim_alerts(&mut items, 4_001).is_empty());
        assert_eq!(claim_alerts(&mut items, 9_000), ["Later"]);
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

    /// Local time on a day, as the reminder stores it.
    fn local_at(day: NaiveDate, hour: u32, minute: u32) -> i64 {
        Local
            .from_local_datetime(&day.and_hms_opt(hour, minute, 0).unwrap())
            .earliest()
            .unwrap()
            .timestamp()
    }

    fn with_reminders(items: serde_json::Value) -> crate::App {
        let mut app = super::super::migration_gate_tests::start();
        let write = |db: &mut rusqlite::Connection| {
            vestra_core::write_setting(db, REMINDERS, &items.to_string())
        };
        app.store.write(write).unwrap();
        app
    }

    /// The reminders the Notch Today tab lists.
    fn notch_today_reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
        today_reminders(s)
    }

    #[test]
    fn notch_today_leaves_out_reminders_for_tomorrow() {
        use super::super::migration_gate_tests::{ENV, fixture_workspace};
        let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
        let _dir = fixture_workspace();
        let today = ui::today();
        let tomorrow = today + Duration::days(1);
        let app = with_reminders(serde_json::json!([
            { "id": 1, "text": "It's", "at": local_at(today, 0, 4) },
            { "id": 2, "text": "Vestra Landing page", "at": local_at(today, 12, 0) },
            { "id": 3, "text": "Cek/kembangkan Vestra POS", "at": local_at(tomorrow, 9, 0) },
            { "id": 4, "text": "- VESTRA DEVELOPMENT", "at": null },
            { "id": 5, "text": "Late from yesterday", "at": local_at(today - Duration::days(1), 18, 0) },
            { "id": 6, "text": "Closed today", "at": local_at(today, 15, 0), "closed": true },
        ]));
        let mut ids: Vec<i64> = notch_today_reminders(&app).into_iter().map(|item| item.0).collect();
        ids.sort();
        assert!(!ids.contains(&3), "a reminder for tomorrow 09:00 is not in Notch Today: {ids:?}");
        assert_eq!(ids, [1, 2, 4, 5], "today, undated and overdue reminders stay");
    }

    #[test]
    fn notch_today_ends_at_local_midnight() {
        use super::super::migration_gate_tests::{ENV, fixture_workspace};
        let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
        let _dir = fixture_workspace();
        let today = ui::today();
        let tomorrow = today + Duration::days(1);
        let app = with_reminders(serde_json::json!([
            { "id": 1, "text": "Last minute today", "at": local_at(today, 23, 59) },
            { "id": 2, "text": "Midnight tomorrow", "at": local_at(tomorrow, 0, 0) },
            { "id": 3, "text": "Early tomorrow", "at": local_at(tomorrow, 6, 30) },
        ]));
        let mut ids: Vec<i64> = notch_today_reminders(&app).into_iter().map(|item| item.0).collect();
        ids.sort();
        assert_eq!(ids, [1], "23:59 today stays, 00:00 tomorrow and later do not");
    }

    /// Reminder rows the Notch Today tab built, as (id, text), in display order.
    fn today_rows_built(s: &App) -> Vec<(i64, String)> {
        AGENDA_ROWS_BUILT.with(|rows| *rows.borrow_mut() = Some(Vec::new()));
        let _today = today_tab(s);
        AGENDA_ROWS_BUILT.with(|rows| rows.borrow_mut().take().unwrap_or_default())
    }

    /// The Notch Today tab and its agenda must list today's reminders only, built through the real wiring.
    #[test]
    fn notch_today_rows_leave_out_tomorrow_and_next_week_reminders() {
        use super::super::migration_gate_tests::{ENV, fixture_workspace};
        let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
        let _dir = fixture_workspace();
        let today = ui::today();
        let app = with_reminders(serde_json::json!([
            { "id": 1, "text": "Today morning", "at": local_at(today, 9, 0) },
            { "id": 2, "text": "Today evening", "at": local_at(today, 18, 0) },
            { "id": 3, "text": "Tomorrow morning", "at": local_at(today + Duration::days(1), 9, 0) },
            { "id": 4, "text": "Next week", "at": local_at(today + Duration::days(7), 9, 0) },
        ]));
        let rows = today_rows_built(&app);
        let ids: Vec<i64> = rows.iter().map(|row| row.0).collect();
        let texts: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
        assert!(ids.contains(&1) && ids.contains(&2), "today's reminders are listed: {rows:?}");
        assert!(!ids.contains(&3), "tomorrow's reminder is not a Notch Today row: {rows:?}");
        assert!(!ids.contains(&4), "next week's reminder is not a Notch Today row: {rows:?}");
        assert_eq!(ids.len(), 2, "exactly today's two reminder rows: {rows:?}");
        assert_eq!(texts, ["Today morning", "Today evening"]);

        let later_only = with_reminders(serde_json::json!([
            { "id": 3, "text": "Tomorrow morning", "at": local_at(today + Duration::days(1), 9, 0) },
            { "id": 4, "text": "Next week", "at": local_at(today + Duration::days(7), 9, 0) },
        ]));
        let rows = today_rows_built(&later_only);
        assert!(rows.is_empty(), "only tomorrow and next week: no reminder rows, {rows:?}");
    }

    /// What the Notch Today tab built: reminder rows, the words on screen, and whether the agenda view was built.
    fn today_tab_built(s: &App) -> (Vec<(i64, String)>, Vec<String>, bool) {
        AGENDA_ROWS_BUILT.with(|rows| *rows.borrow_mut() = Some(Vec::new()));
        TODAY_WORDS_BUILT.with(|words| *words.borrow_mut() = Some(Vec::new()));
        AGENDA_VIEW_BUILT.with(|built| built.set(false));
        let _today = today_tab(s);
        (
            AGENDA_ROWS_BUILT.with(|rows| rows.borrow_mut().take().unwrap_or_default()),
            TODAY_WORDS_BUILT.with(|words| words.borrow_mut().take().unwrap_or_default()),
            AGENDA_VIEW_BUILT.with(|built| built.get()),
        )
    }

    /// With reminders only for tomorrow and next week, the real today_tab picks the all-clear screen.
    #[test]
    fn notch_today_shows_all_clear_when_reminders_are_only_later() {
        use super::super::migration_gate_tests::{ENV, fixture_workspace};
        let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
        let _dir = fixture_workspace();
        let today = ui::today();
        let mut later_only = with_reminders(serde_json::json!([
            { "id": 3, "text": "Tomorrow morning", "at": local_at(today + Duration::days(1), 9, 0) },
            { "id": 4, "text": "Next week", "at": local_at(today + Duration::days(7), 9, 0) },
        ]));
        // The fixture has an overdue task; clear tasks so only the later reminders remain.
        later_only.store.tasks.clear();
        assert_eq!(due_counts(&later_only), (0, 0), "no tasks due today or overdue");
        assert!(!reminders(&later_only).is_empty(), "the later reminders are saved");
        assert!(today_reminders(&later_only).is_empty(), "none of them is due today");
        let (rows, words, agenda_built) = today_tab_built(&later_only);
        let has = |label: &str| words.iter().any(|word| word == t(label));
        assert!(has("All caught up for today"), "all-clear heading is shown: {words:?}");
        for action in ["Add task", "View tomorrow", "Start a free focus"] {
            assert!(has(action), "all-clear action {action:?} is shown: {words:?}");
        }
        assert!(!agenda_built, "the agenda view is not built: {words:?}");
        assert!(!has("Open Today"), "no agenda header: {words:?}");
        assert!(rows.is_empty(), "no agenda reminder rows: {rows:?}");
    }

}

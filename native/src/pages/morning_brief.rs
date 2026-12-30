//! M1-2: a local, read-only daily brief. Only explicit Accept changes a source.
use super::{island, notch, settings};
use crate::{App, NotchJump, i18n::t};
use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Kit, TextInput};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const CONFIG: &str = "native.morning-brief.config";
const STATE: &str = "native.morning-brief.state";
const REMINDERS: &str = "notch.reminders";
const LIMIT: usize = 7;
const TAG: &str = "vestra-morning-brief";
const STALE: &str = "Morning Brief source changed. Review it again.";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Config {
    enabled: bool,
    minute: u32,
    weekdays: bool,
    quiet_start: u32,
    quiet_end: u32,
    catchup_end: u32,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            minute: 480,
            weekdays: true,
            quiet_start: 1320,
            quiet_end: 420,
            catchup_end: 720,
        }
    }
}
impl Config {
    fn valid(&self) -> bool {
        self.minute < 1440
            && self.quiet_start < 1440
            && self.quiet_end < 1440
            && self.catchup_end < 1440
            && self.catchup_end >= self.minute
    }
    fn quiet(&self, m: u32) -> bool {
        match self.quiet_start.cmp(&self.quiet_end) {
            std::cmp::Ordering::Less => m >= self.quiet_start && m < self.quiet_end,
            std::cmp::Ordering::Greater => m >= self.quiet_start || m < self.quiet_end,
            std::cmp::Ordering::Equal => false,
        }
    }
    fn due(&self, day: NaiveDate, m: u32) -> bool {
        if !self.enabled
            || !self.valid()
            || (self.weekdays && day.weekday().number_from_monday() > 5)
            || self.quiet(m)
        {
            return false;
        }
        // A morning inside a quiet interval is held to its end, even if that
        // extends the normal catch-up window. Cross-midnight evening schedules
        // do not generate yesterday's brief on the following day.
        let effective = if self.quiet(self.minute) {
            if self.quiet_start > self.quiet_end && self.minute >= self.quiet_start {
                return false;
            }
            self.quiet_end
        } else {
            self.minute
        };
        m >= effective && m <= self.catchup_end.max(effective)
    }
}
fn config(db: &rusqlite::Connection) -> Config {
    match vestra_core::read_setting(db, CONFIG).ok().flatten() {
        None => Config::default(),
        Some(raw) => serde_json::from_str::<Config>(&raw)
            .ok()
            .filter(Config::valid)
            .unwrap_or(Config {
                enabled: false,
                ..Default::default()
            }),
    }
}
fn minute(now: &chrono::DateTime<Local>) -> u32 {
    now.hour() * 60 + now.minute()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum Source {
    Checklist {
        note: i64,
        line: usize,
        hash: String,
    },
    Note {
        note: i64,
        updated: i64,
    },
    Reminder {
        id: i64,
        at: Option<i64>,
        hash: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Item {
    source: Source,
    title: String,
    words: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Brief {
    day: String,
    at: i64,
    items: Vec<Item>,
    dismissed: bool,
    saved_note: Option<i64>,
}
fn stored(db: &rusqlite::Connection) -> Result<Option<Brief>, String> {
    vestra_core::read_setting(db, STATE)?
        .map(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string()))
        .transpose()
}
fn persist(db: &rusqlite::Connection, brief: &Brief) -> Result<(), String> {
    vestra_core::write_setting(
        db,
        STATE,
        &serde_json::to_string(brief).map_err(|e| e.to_string())?,
    )
}
fn short(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(130)
        .collect()
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn checklist(line: &str) -> Option<&str> {
    let line = line.trim_start();
    ["- [ ] ", "* [ ] ", "+ [ ] "]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
}
fn date_in(s: &str) -> Option<NaiveDate> {
    s.as_bytes().windows(10).find_map(|bytes| {
        if bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let slice = std::str::from_utf8(bytes).ok()?;
        NaiveDate::parse_from_str(slice, "%Y-%m-%d").ok()
    })
}
fn reminder_rows(db: &rusqlite::Connection) -> Result<Vec<serde_json::Value>, String> {
    match vestra_core::read_setting(db, REMINDERS)? {
        Some(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}
fn collect(db: &rusqlite::Connection, day: NaiveDate, now: i64) -> Result<Vec<Item>, String> {
    let mut candidates = Vec::new();
    let yesterday = day.pred_opt().unwrap_or(day);
    for note in vestra_core::list_notes(db, false)? {
        if note.folder == super::ARCHIVE_FOLDER || note.tags.split(',').any(|tag| tag.trim() == TAG)
        {
            continue;
        }
        let recent =
            crate::ui::day_of(note.updated_at).is_some_and(|date| date >= yesterday && date <= day);
        let titled = date_in(&note.title).is_some_and(|date| date >= yesterday && date <= day);
        let mut any_checklist = false;
        let mut fenced = false;
        for (line_n, line) in note.body.lines().enumerate() {
            let raw = line.trim_start();
            if raw.starts_with("```") || raw.starts_with("~~~") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            if ["- [", "* [", "+ ["]
                .iter()
                .any(|prefix| raw.starts_with(prefix))
            {
                any_checklist = true;
            }
            let Some(words) = checklist(line) else {
                continue;
            };
            let due = date_in(words);
            if due.is_some_and(|d| d > day)
                || (due.is_none() && !recent && !titled)
                || words.trim().is_empty()
            {
                continue;
            }
            let priority = if due.is_some_and(|d| d < day) { 0 } else { 2 };
            candidates.push((
                priority,
                note.updated_at.saturating_neg(),
                note.id,
                line_n,
                Item {
                    source: Source::Checklist {
                        note: note.id,
                        line: line_n,
                        hash: hash(line),
                    },
                    title: short(&note.title),
                    words: short(words),
                },
            ));
        }
        if !any_checklist && (recent || titled) && !note.title.trim().is_empty() {
            candidates.push((
                4,
                note.updated_at.saturating_neg(),
                note.id,
                0,
                Item {
                    source: Source::Note {
                        note: note.id,
                        updated: note.updated_at,
                    },
                    title: short(&note.title),
                    words: short(&note.title),
                },
            ));
        }
    }
    for r in reminder_rows(db)? {
        if r["closed"].as_bool() == Some(true) {
            continue;
        }
        let (Some(id), Some(words)) = (r["id"].as_i64(), r["text"].as_str()) else {
            continue;
        };
        if id <= 0 || words.trim().is_empty() {
            continue;
        }
        let at = r["at"].as_i64();
        if at.is_some_and(|at| crate::ui::day_of(at).is_none_or(|date| date > day)) {
            continue;
        }
        let priority = if at.is_some_and(|at| at <= now) {
            1
        } else if at.is_some() {
            3
        } else {
            5
        };
        candidates.push((
            priority,
            at.unwrap_or(i64::MAX),
            id,
            0,
            Item {
                source: Source::Reminder {
                    id,
                    at,
                    hash: hash(words),
                },
                title: t("Reminder").into(),
                words: short(words),
            },
        ));
    }
    candidates.sort_by_key(|(priority, time, id, line, _)| (*priority, *time, *id, *line));
    Ok(candidates
        .into_iter()
        .take(LIMIT)
        .map(|(_, _, _, _, item)| item)
        .collect())
}

/// Only primary Notch claims today's brief. All source rows are read in the
/// same transaction; the only write is the feature's own daily state.
pub(super) fn poll(s: &mut App, now: chrono::DateTime<Local>, tx: &mut Tx) -> bool {
    if !s.notch || s.island.key != "notch" {
        return false;
    }
    tx.wake_after(std::time::Duration::from_secs(15));
    let day = now.date_naive();
    let Some(reader) = s.store.reader() else {
        return false;
    };
    if !config(reader).due(day, minute(&now))
        || stored(reader)
            .ok()
            .flatten()
            .is_some_and(|b| b.day == day.to_string())
    {
        return false;
    }
    let result = s.store.with_bots(|db| {
        vestra_core::immediate_write(db, |db| {
            if !config(db).due(day, minute(&now))
                || stored(db)?.is_some_and(|b| b.day == day.to_string())
            {
                return Ok(false);
            }
            let items = collect(db, day, now.timestamp())?;
            persist(
                db,
                &Brief {
                    day: day.to_string(),
                    at: now.timestamp(),
                    items,
                    dismissed: false,
                    saved_note: None,
                },
            )?;
            Ok(true)
        })
    });
    matches!(result, Some(Ok(true)))
}
fn active(s: &App, now: chrono::DateTime<Local>) -> Option<Brief> {
    let db = s.store.reader()?;
    let cfg = config(db);
    if !cfg.enabled
        || cfg.quiet(minute(&now))
        || s.island.key != "notch"
        || (cfg.weekdays && now.weekday().number_from_monday() > 5)
    {
        return None;
    }
    stored(db)
        .ok()
        .flatten()
        .filter(|b| b.day == now.date_naive().to_string() && !b.dismissed)
}
pub(super) fn alert(s: &App, at: i64) -> Option<(String, i64)> {
    let now = Local.timestamp_opt(at, 0).single()?;
    let b = active(s, now)?;
    Some((
        if b.items.is_empty() {
            format!(
                "{} · {}",
                t("Morning Brief"),
                t("No urgent decisions today")
            )
        } else {
            format!("{} · {}", t("Morning Brief"), b.items.len())
        },
        b.at,
    ))
}
pub(super) fn dismiss(s: &mut App) {
    s.island.brief_pending = None;
    s.store.with_bots(|db| {
        vestra_core::immediate_write(db, |db| {
            if let Some(mut b) = stored(db)? {
                b.dismissed = true;
                persist(db, &b)?;
            }
            Ok(())
        })
    });
    s.island.detail = None;
    super::focus::wake_windows();
}
pub(super) fn open(s: &mut App, tx: &mut Tx) {
    s.island.brief_pending = None;
    if !s.island.shell.open() {
        island::toggle_panel(s, tx)
    }
    s.island.detail = Some(notch::Detail::MorningBrief);
    island::fit(s, tx);
}
pub(super) fn ready(s: &App) -> bool {
    active(s, Local::now()).is_some()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Done(Item),
    Tomorrow(Item),
    Save(Vec<Item>),
}
#[derive(Clone, Debug)]
pub(super) struct Pending {
    day: String,
    action: Action,
}
fn check_note(db: &rusqlite::Connection, source: &Source) -> Result<vestra_core::Note, String> {
    let note_id = match source {
        Source::Checklist { note, .. } | Source::Note { note, .. } => *note,
        _ => return Err(t(STALE).into()),
    };
    let note = vestra_core::get_note(db, note_id)?;
    if note.deleted_at.is_some() || note.folder == super::ARCHIVE_FOLDER {
        return Err(t(STALE).into());
    }
    match source {
        Source::Checklist {
            line,
            hash: expected,
            ..
        } => {
            let text = note
                .body
                .lines()
                .nth(*line)
                .ok_or_else(|| t(STALE).to_owned())?;
            if hash(text) != *expected || checklist(text).is_none() {
                return Err(t(STALE).into());
            }
        }
        Source::Note { updated, .. } if note.updated_at != *updated => return Err(t(STALE).into()),
        _ => {}
    }
    Ok(note)
}
fn tomorrow(day: NaiveDate) -> Result<i64, String> {
    day.succ_opt()
        .and_then(|date| date.and_hms_opt(9, 0, 0))
        .and_then(|time| time.and_local_timezone(Local).single())
        .map(|d| d.timestamp())
        .ok_or_else(|| t("Invalid local time").to_owned())
}
fn accept(
    db: &rusqlite::Connection,
    pending: &Pending,
    now: chrono::DateTime<Local>,
) -> Result<(), String> {
    vestra_core::immediate_write(db, |db| {
        let mut b = stored(db)?
            .filter(|b| {
                b.day == pending.day && b.day == now.date_naive().to_string() && !b.dismissed
            })
            .ok_or_else(|| t(STALE).to_owned())?;
        let cfg = config(db);
        if !cfg.enabled
            || cfg.quiet(minute(&now))
            || (cfg.weekdays && now.weekday().number_from_monday() > 5)
        {
            return Err(t(STALE).into());
        }
        match &pending.action {
            Action::Save(expected) => {
                if &b.items != expected {
                    return Err(t(STALE).into());
                }
                if b.saved_note.is_some() {
                    return Err(t("Morning Brief already saved").into());
                }
                let mut body = format!("# {}\n\n{}\n\n", t("Morning Brief"), t("Source: Local"));
                if b.items.is_empty() {
                    body.push_str(t("No urgent decisions today"))
                }
                for item in &b.items {
                    body.push_str(&format!("- {}: {}\n", item.title, item.words))
                }
                let note = vestra_core::create_note(
                    db,
                    format!("{} · {}", t("Morning Brief"), b.day),
                    "Daily".into(),
                    TAG.into(),
                    body,
                    None,
                    None,
                )?;
                b.saved_note = Some(note.id);
            }
            Action::Done(item) | Action::Tomorrow(item) => {
                let i = b
                    .items
                    .iter()
                    .position(|held| held == item)
                    .ok_or_else(|| t(STALE).to_owned())?;
                let snooze = matches!(pending.action, Action::Tomorrow(_));
                match &item.source {
                    Source::Reminder {
                        id,
                        at,
                        hash: expected,
                    } => {
                        let mut rows = reminder_rows(db)?;
                        let mut matches = rows
                            .iter()
                            .enumerate()
                            .filter(|(_, r)| r["id"].as_i64() == Some(*id));
                        let (n, r) = matches.next().ok_or_else(|| t(STALE).to_owned())?;
                        if matches.next().is_some()
                            || r["closed"].as_bool() == Some(true)
                            || r["at"].as_i64() != *at
                            || r["text"].as_str().map(hash).as_ref() != Some(expected)
                        {
                            return Err(t(STALE).into());
                        }
                        if snooze {
                            rows[n]["at"] = serde_json::json!(tomorrow(now.date_naive())?);
                            if let Some(obj) = rows[n].as_object_mut() {
                                for key in ["alerted", "held", "rings", "closed"] {
                                    obj.remove(key);
                                }
                            }
                        } else if rows[n]["once"].as_bool() == Some(true) {
                            rows.remove(n);
                        } else {
                            rows[n]["closed"] = true.into();
                            rows[n]["alerted"] = true.into();
                        }
                        vestra_core::write_setting(
                            db,
                            REMINDERS,
                            &serde_json::to_string(&rows).map_err(|e| e.to_string())?,
                        )?;
                    }
                    Source::Checklist { .. } | Source::Note { .. } => {
                        let note = check_note(db, &item.source)?;
                        if snooze {
                            let mut rows = reminder_rows(db)?;
                            let words = format!("{}: {}", item.title, item.words);
                            let at = tomorrow(now.date_naive())?;
                            if !rows.iter().any(|r| {
                                r["closed"].as_bool() != Some(true)
                                    && r["text"].as_str() == Some(words.as_str())
                                    && r["at"].as_i64() == Some(at)
                            }) {
                                let id = rows
                                    .iter()
                                    .filter_map(|r| r["id"].as_i64())
                                    .max()
                                    .unwrap_or(0)
                                    .checked_add(1)
                                    .ok_or("Reminder id overflow")?
                                    .max(now.timestamp_millis());
                                rows.push(serde_json::json!({"id":id,"text":words,"at":at,"once":true,"project_id":note.project_id}));
                                vestra_core::write_setting(
                                    db,
                                    REMINDERS,
                                    &serde_json::to_string(&rows).map_err(|e| e.to_string())?,
                                )?;
                            }
                        } else {
                            // Preserve every byte except the exact unchecked marker.
                            let Source::Checklist { line, .. } = &item.source else {
                                return Err(t(STALE).into());
                            };
                            let mut lines = note
                                .body
                                .split_inclusive('\n')
                                .map(str::to_owned)
                                .collect::<Vec<_>>();
                            let text = lines.get_mut(*line).ok_or_else(|| t(STALE).to_owned())?;
                            let at = text.find("[ ]").ok_or_else(|| t(STALE).to_owned())?;
                            text.replace_range(at..at + 3, "[x]");
                            let body = lines.concat();
                            vestra_core::record_note_version(db, note.id, true)?;
                            db.execute("UPDATE notes SET body=?1,updated_at=?2 WHERE id=?3 AND deleted_at IS NULL",
                                rusqlite::params![body,vestra_core::now_unix(),note.id]).map_err(|e|e.to_string())?;
                        }
                    }
                }
                b.items.remove(i);
            }
        }
        persist(db, &b)
    })
}
fn propose(s: &mut App, day: String, action: Action) {
    s.island.brief_pending = Some(Pending { day, action })
}
fn accepted(s: &mut App) {
    let Some(pending) = s.island.brief_pending.take() else {
        return;
    };
    s.store.write(|db| accept(db, &pending, Local::now()));
    super::focus::wake_windows();
}
fn pending_text(p: &Pending) -> String {
    match &p.action {
        Action::Done(i) => format!("{}: {} · {}", t("Mark done"), i.title, i.words),
        Action::Tomorrow(i) => format!(
            "{} (09:00): {} · {}",
            t("Defer until tomorrow"),
            i.title,
            i.words
        ),
        Action::Save(items) => format!(
            "{} ({})",
            t("Save Morning Brief as Daily Note"),
            items.len()
        ),
    }
}
pub(super) fn panel(s: &App) -> El {
    let Some(b) = active(s, Local::now()) else {
        return col().child(notch::hint(t("No urgent decisions today")));
    };
    let mut top = row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(notch::heading(t("Morning Brief")))
        .child(notch::hint(t("Source: Local")))
        .child(rune::spacer());
    if let Some(id) = b.saved_note {
        top = top.child(
            notch::button(None, t("Open note"), false)
                .key("brief-saved-note")
                .on_press_tx(move |_: &mut App, tx| crate::open_in_main(NotchJump::Note(id), tx)),
        );
    } else {
        let day = b.day.clone();
        let items = b.items.clone();
        top = top.child(
            notch::button(None, t("Save as Daily Note"), false)
                .key("brief-save")
                .on_press(move |s: &mut App| propose(s, day.clone(), Action::Save(items.clone()))),
        );
    }
    let mut out = col().w_full().h_full().gap(6.).child(top);
    if let Some(p) = &s.island.brief_pending {
        out = out.child(notch::hint(pending_text(p)).wrap()).child(
            row()
                .gap(6.)
                .child(
                    notch::button(None, t("Accept"), true)
                        .key("brief-accept")
                        .on_press(accepted),
                )
                .child(
                    notch::button(None, t("Reject"), false)
                        .key("brief-reject")
                        .on_press(|s: &mut App| s.island.brief_pending = None),
                ),
        );
    }
    // Keep the list in its own bounded scroller, just like the other native
    // Notch lists. The confirmation controls must not overlap the viewport.
    let mut list = col().w_full().gap(5.);
    if b.items.is_empty() {
        list = list.child(notch::hint(t("No urgent decisions today")))
    }
    for (n, item) in b.items.iter().enumerate() {
        let source = item.clone();
        let day = b.day.clone();
        let mut line = col()
            .w_full()
            .gap(3.)
            .key(format!("brief-item-{n}"))
            .child(notch::hint(format!("{} · {}", item.title, item.words)).wrap());
        let mut actions = row().gap(4.);
        match item.source {
            Source::Checklist { note, .. } | Source::Note { note, .. } => {
                actions = actions.child(
                    notch::button(None, t("Open note"), false)
                        .key(format!("brief-open-{n}"))
                        .on_press_tx(move |_: &mut App, tx| {
                            crate::open_in_main(NotchJump::Note(note), tx)
                        }),
                );
            }
            _ => {}
        }
        if !matches!(item.source, Source::Note { .. }) {
            let done = source.clone();
            let day_done = day.clone();
            actions = actions.child(
                notch::button(None, t("Mark done"), false)
                    .key(format!("brief-done-{n}"))
                    .on_press(move |s: &mut App| {
                        propose(s, day_done.clone(), Action::Done(done.clone()))
                    }),
            );
        }
        let tomorrow = source.clone();
        actions = actions.child(
            notch::button(None, t("Defer until tomorrow"), false)
                .key(format!("brief-tomorrow-{n}"))
                .on_press(move |s: &mut App| {
                    propose(s, day.clone(), Action::Tomorrow(tomorrow.clone()))
                }),
        );
        let ask = item.words.clone();
        actions = actions.child(
            notch::button(None, t("Ask Bot"), false)
                .key(format!("brief-ask-{n}"))
                .on_press_tx(move |s: &mut App, tx| {
                    // Prefill only; the user chooses whether to send this data to a model.
                    s.island.brief_pending = None;
                    s.island.ask_input = TextEdit::new(&ask);
                    s.island.detail = None;
                    s.island.tab = 5;
                    island::fit(s, tx);
                    tx.focus("notch-ask-input", false);
                }),
        );
        line = line.child(actions);
        list = list.child(line);
    }
    out.child(notch::scroll(list))
}

// Existing Notch Settings section; one Save validates the complete local schedule.
pub(super) struct Form {
    enabled: bool,
    weekdays: bool,
    minute: TextEdit,
    quiet_start: TextEdit,
    quiet_end: TextEdit,
    catchup_end: TextEdit,
    message: String,
}
impl Default for Form {
    fn default() -> Self {
        Self::from(Config::default())
    }
}
fn time(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}
fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}
impl Form {
    fn from(c: Config) -> Self {
        Self {
            enabled: c.enabled,
            weekdays: c.weekdays,
            minute: TextEdit::new(&time(c.minute)),
            quiet_start: TextEdit::new(&time(c.quiet_start)),
            quiet_end: TextEdit::new(&time(c.quiet_end)),
            catchup_end: TextEdit::new(&time(c.catchup_end)),
            message: String::new(),
        }
    }
}
pub(super) fn load_form(s: &mut App) {
    s.set.morning = s
        .store
        .reader()
        .map(config)
        .map(Form::from)
        .unwrap_or_default()
}
fn save_form(s: &mut App) {
    let form = &s.set.morning;
    let next = (|| {
        Some(Config {
            enabled: form.enabled,
            weekdays: form.weekdays,
            minute: parse_time(&form.minute.text)?,
            quiet_start: parse_time(&form.quiet_start.text)?,
            quiet_end: parse_time(&form.quiet_end.text)?,
            catchup_end: parse_time(&form.catchup_end.text)?,
        })
    })();
    let Some(c) = next.filter(Config::valid) else {
        s.set.morning.message = t("Invalid Morning Brief schedule").into();
        return;
    };
    let value = serde_json::to_string(&c).unwrap();
    if s.store
        .write(|db| vestra_core::write_setting(db, CONFIG, &value))
        .is_some()
    {
        s.set.morning = Form::from(c);
        s.set.morning.message = t("Saved").into();
        super::focus::wake_windows();
    }
}
pub(super) fn settings_rows(s: &App, k: &Kit) -> El {
    let f = &s.set.morning;
    let mut out = col()
        .w_full()
        .child(settings::line(
            t("Morning Brief"),
            t("Local Notes and reminders only"),
            Some(
                settings::toggle(f.enabled, t("Morning Brief"), k)
                    .key("brief-setting-enabled")
                    .on_press(|s: &mut App| s.set.morning.enabled = !s.set.morning.enabled),
            ),
            k,
        ))
        .child(settings::line(
            t("Weekdays only"),
            t("Otherwise every day"),
            Some(
                settings::toggle(f.weekdays, t("Weekdays only"), k)
                    .key("brief-setting-weekdays")
                    .on_press(|s: &mut App| s.set.morning.weekdays = !s.set.morning.weekdays),
            ),
            k,
        ));
    for (name, key, edit, get) in [
        (
            "Brief time",
            "brief-setting-time",
            &f.minute,
            (|s: &mut App| &mut s.set.morning.minute) as fn(&mut App) -> &mut TextEdit,
        ),
        (
            "Quiet hours start",
            "brief-setting-quiet-start",
            &f.quiet_start,
            |s: &mut App| &mut s.set.morning.quiet_start,
        ),
        (
            "Quiet hours end",
            "brief-setting-quiet-end",
            &f.quiet_end,
            |s: &mut App| &mut s.set.morning.quiet_end,
        ),
        (
            "Catch-up until",
            "brief-setting-catchup",
            &f.catchup_end,
            |s: &mut App| &mut s.set.morning.catchup_end,
        ),
    ] {
        out = out.child(settings::line(
            t(name),
            t("Local time (HH:MM)"),
            Some(
                TextInput::new(edit)
                    .label(t(name))
                    .description(t("Local time (HH:MM)"))
                    .width(Some(100.))
                    .on_edit(get)
                    .build(k)
                    .key(key),
            ),
            k,
        ));
    }
    out.child(
        row()
            .gap(6.)
            .center_y()
            .child(
                super::parts::btn(None, t("Save"), super::parts::Look::Outline, true, k)
                    .key("brief-setting-save")
                    .on_press(save_form),
            )
            .child(settings::muted(f.message.clone(), k)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn synthetic() -> (tempfile::TempDir, App, i64, String) {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        app.notch = true;
        let now = Local::now().timestamp();
        let body =
            "- [ ] Check invoice\n- [ ] Review margin\n- [ ] Call supplier\n- [x] Already done";
        let reminders = serde_json::json!([
            {"id":123,"text":"Active reminder","at":now-60,"once":true,"alerted":true},
            {"id":124,"text":"Completed reminder","at":now-120,"closed":true},
            {"id":125,"text":"Future reminder","at":now+3*86400},
        ])
        .to_string();
        let id = app
            .store
            .write(|db| {
                vestra_core::write_setting(db, "native.onboarded", "1")?;
                vestra_core::write_setting(
                    db,
                    CONFIG,
                    &serde_json::to_string(&Config {
                        minute: 0,
                        catchup_end: 1439,
                        quiet_start: 0,
                        quiet_end: 0,
                        weekdays: false,
                        enabled: true,
                    })
                    .unwrap(),
                )?;
                vestra_core::write_setting(db, REMINDERS, &reminders)?;
                Ok(vestra_core::create_note(
                    db,
                    "Synthetic priorities".into(),
                    "Inbox".into(),
                    String::new(),
                    body.into(),
                    None,
                    None,
                )?
                .id)
            })
            .unwrap();
        (root, app, id, reminders)
    }
    #[test]
    fn schedule_quiet_hours_catchup_and_weekdays_are_deterministic() {
        let monday = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let saturday = monday + chrono::Duration::days(5);
        let c = Config {
            minute: 480,
            quiet_start: 1320,
            quiet_end: 540,
            catchup_end: 720,
            ..Default::default()
        };
        assert!(!c.due(monday, 479));
        assert!(
            !c.due(monday, 480),
            "hold the scheduled brief inside quiet hours"
        );
        assert!(c.due(monday, 540), "deliver once quiet hours end");
        assert!(c.due(monday, 719), "catch up after sleep");
        assert!(!c.due(monday, 721), "no late catch-up");
        assert!(!c.due(saturday, 600), "weekday mode");
        assert!(
            Config {
                weekdays: false,
                ..c.clone()
            }
            .due(saturday, 600)
        );
        assert!(
            !Config {
                enabled: false,
                ..c
            }
            .due(monday, 600)
        );
        assert_eq!(parse_time("08:01"), Some(481));
        assert_eq!(parse_time("25:00"), None);
    }
    #[test]
    fn daily_claim_is_once_and_read_only_with_priority_cap() {
        let (_root, mut app, id, reminders) = synthetic();
        let local = Local::now();
        let source = vestra_core::get_note(app.store.reader().unwrap(), id).unwrap();
        let mut tx = Tx::default();
        assert!(poll(&mut app, local, &mut tx));
        let b = active(&app, local).unwrap();
        assert_eq!(b.items.len(), 4);
        assert!(b.items.iter().any(|i| i.words == "Active reminder"));
        assert!(!b.items.iter().any(|i| i.words.contains("Completed")
            || i.words.contains("Already done")
            || i.words.contains("Future")));
        assert!(
            !poll(&mut app, local, &mut tx),
            "second tick cannot claim another"
        );
        assert_eq!(
            vestra_core::get_note(app.store.reader().unwrap(), id)
                .unwrap()
                .body,
            source.body
        );
        assert_eq!(
            app.store.setting(REMINDERS).as_deref(),
            Some(reminders.as_str())
        );
        let raw = app.store.setting(STATE).unwrap();
        assert_eq!(active(&app, local).unwrap(), b);
        // More notes only affect a later day's read, not the persisted snapshot.
        app.store
            .write(|db| {
                for i in 0..12 {
                    vestra_core::create_note(
                        db,
                        format!("Note {i}"),
                        "Inbox".into(),
                        String::new(),
                        "- [ ] Another".into(),
                        None,
                        None,
                    )?;
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            collect(
                app.store.reader().unwrap(),
                local.date_naive(),
                local.timestamp()
            )
            .unwrap()
            .len(),
            LIMIT
        );
        assert_eq!(app.store.setting(STATE).as_deref(), Some(raw.as_str()));
    }
    #[test]
    fn brief_waits_behind_existing_notification_without_losing_readiness() {
        let (_root, mut app, _, _) = synthetic();
        let now = Local::now();
        app.store
            .write(|db| {
                let mut rows = reminder_rows(db)?;
                rows[0]["alerted"] = false.into();
                vestra_core::write_setting(db, REMINDERS, &serde_json::to_string(&rows).unwrap())
            })
            .unwrap();
        assert!(poll(&mut app, now, &mut Tx::default()));
        assert!(ready(&app));
        let alert = super::super::notch_alert::current(&app, now.timestamp()).unwrap();
        assert_eq!(alert.what, super::super::notch_alert::What::Reminder(123));
        assert_eq!(alert.more, 1, "brief waits behind the existing alert");
        // Explicitly close the existing fixture notification, then the same
        // persisted brief becomes the card, not a new generation.
        let marker = app.store.setting(STATE).unwrap();
        super::super::notch_alert::close(&mut app, alert.what);
        assert_eq!(
            super::super::notch_alert::current(&app, now.timestamp())
                .unwrap()
                .what,
            super::super::notch_alert::What::Brief
        );
        assert_eq!(app.store.setting(STATE).as_deref(), Some(marker.as_str()));
        app.timer.start();
        assert!(
            super::super::notch_alert::current(&app, now.timestamp()).is_none(),
            "a running Focus pill keeps its priority"
        );
        assert!(ready(&app));
        app.timer.running = None;
        assert_eq!(
            super::super::notch_alert::current(&app, now.timestamp())
                .unwrap()
                .what,
            super::super::notch_alert::What::Brief
        );
    }

    #[test]
    fn quiet_hours_and_dismissal_hold_across_reopen() {
        let (root, mut app, _, _) = synthetic();
        let day = Local::now().date_naive();
        let at = |hour, minute| {
            day.and_hms_opt(hour, minute, 0)
                .unwrap()
                .and_local_timezone(Local)
                .single()
                .unwrap()
        };
        app.store
            .write(|db| {
                vestra_core::write_setting(
                    db,
                    CONFIG,
                    &serde_json::to_string(&Config {
                        enabled: true,
                        minute: 480,
                        weekdays: false,
                        quiet_start: 1320,
                        quiet_end: 540,
                        catchup_end: 720,
                    })
                    .unwrap(),
                )
            })
            .unwrap();
        let mut tx = Tx::default();
        assert!(!poll(&mut app, at(8, 0), &mut tx));
        assert!(alert(&app, at(8, 0).timestamp()).is_none());
        assert!(app.store.setting(STATE).is_none());
        // Fresh process after the scheduled minute catches up once.
        drop(app);
        let mut app = crate::test_app(root.path());
        app.notch = true;
        assert!(poll(&mut app, at(9, 1), &mut tx));
        assert!(alert(&app, at(9, 1).timestamp()).is_some());
        dismiss(&mut app);
        drop(app);
        let mut app = crate::test_app(root.path());
        app.notch = true;
        assert!(!poll(&mut app, at(9, 2), &mut tx));
        assert!(alert(&app, at(9, 2).timestamp()).is_none());
    }

    #[test]
    fn real_notch_actions_require_accept_and_check_source() {
        let (_root, mut app, note, reminders) = synthetic();
        super::super::notch_alert::tick(&mut app, &mut Tx::default());
        let original = vestra_core::get_note(app.store.reader().unwrap(), note)
            .unwrap()
            .body;
        let mut rt = rune::Runtime::new(app, crate::view, (780., 430.), rune::Env::new(true, 1.));
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("notch-brief-open").is_some());
        rt.click("notch-brief-open");
        // The production Notch animation is wall-clock driven by the desktop
        // poll callback, which Runtime::new does not install. Advance that
        // real sizing/clip transition, then click only a genuinely visible hit.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while rt.state.island.shell.expansion() < 1.0 && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(16));
            island::advance_test_animation(&mut rt.state, &mut Tx::default());
            // Runtime invalidates automatically for handlers; this is the desktop poll
            // callback emulated outside a handler, so explicitly request its redraw.
            rt.invalidate();
            rt.frame(1. / 60.);
        }
        assert!(
            rt.state.island.shell.open() && rt.state.island.shell.expansion() == 1.0,
            "native Notch animation settles before the user can click"
        );
        assert!(rt.find("brief-item-0").is_some());
        // Reminder 0 is first; selecting Done does not mutate it.
        let (x, y) = rt
            .find("brief-done-0")
            .expect("Done on the visible first brief record");
        let hit = rt
            .elements_at(x, y)
            .into_iter()
            .filter_map(|e| e.key().map(str::to_owned))
            .collect::<Vec<_>>();
        assert!(
            hit.iter().any(|k| k == "brief-done-0"),
            "actual visible hit target: {hit:?}"
        );
        rt.click("brief-done-0");
        assert!(
            rt.state.island.brief_pending.is_some() && rt.find("brief-reject").is_some(),
            "Done must open a real confirmation; hit={hit:?}, detail={}, panel open={}",
            rt.state.island.detail == Some(notch::Detail::MorningBrief),
            rt.state.island.shell.open()
        );
        assert_eq!(
            rt.state.store.setting(REMINDERS).as_deref(),
            Some(reminders.as_str())
        );
        rt.click("brief-reject");
        assert_eq!(
            rt.state.store.setting(REMINDERS).as_deref(),
            Some(reminders.as_str())
        );
        rt.click("brief-done-0");
        assert!(
            rt.find("brief-accept").is_some(),
            "fresh selection shows Accept"
        );
        assert_eq!(
            rt.state.store.setting(REMINDERS).as_deref(),
            Some(reminders.as_str())
        );
        rt.click("brief-accept");
        assert!(
            !reminder_rows(rt.state.store.reader().unwrap())
                .unwrap()
                .iter()
                .any(|r| r["id"] == 123)
        );
        // The next visible item is the first checklist, with the same explicit gate.
        rt.click("brief-done-0");
        assert_eq!(
            vestra_core::get_note(rt.state.store.reader().unwrap(), note)
                .unwrap()
                .body,
            original
        );
        rt.click("brief-accept");
        assert!(
            vestra_core::get_note(rt.state.store.reader().unwrap(), note)
                .unwrap()
                .body
                .contains("- [x] Check invoice")
        );
        rt.click("brief-save");
        let before = vestra_core::list_notes(rt.state.store.reader().unwrap(), false)
            .unwrap()
            .len();
        rt.click("brief-accept");
        assert_eq!(
            vestra_core::list_notes(rt.state.store.reader().unwrap(), false)
                .unwrap()
                .len(),
            before + 1
        );
    }
    #[test]
    fn empty_brief_and_stale_actions_do_not_mutate_sources() {
        let (_root, mut app, id, reminders) = synthetic();
        let now = Local::now();
        assert!(poll(&mut app, now, &mut Tx::default()));
        let brief = active(&app, now).unwrap();
        let item = brief
            .items
            .iter()
            .find(|i| matches!(i.source, Source::Checklist { .. }))
            .unwrap()
            .clone();
        let pending = Pending {
            day: brief.day.clone(),
            action: Action::Done(item),
        };
        app.store
            .write(|db| {
                let old = vestra_core::get_note(db, id)?;
                vestra_core::update_note(
                    db,
                    id,
                    old.title,
                    old.folder,
                    old.tags,
                    "- [ ] Changed".into(),
                )?;
                Ok(())
            })
            .unwrap();
        assert!(accept(app.store.reader().unwrap(), &pending, now).is_err());
        assert_eq!(
            vestra_core::get_note(app.store.reader().unwrap(), id)
                .unwrap()
                .body,
            "- [ ] Changed"
        );
        assert_eq!(
            app.store.setting(REMINDERS).as_deref(),
            Some(reminders.as_str())
        );
        // A truly empty workspace still receives the no-urgent-decisions card.
        let root = tempfile::tempdir().unwrap();
        let mut empty = crate::test_app(root.path());
        empty.notch = true;
        empty
            .store
            .write(|db| {
                vestra_core::write_setting(
                    db,
                    CONFIG,
                    &serde_json::to_string(&Config {
                        minute: 0,
                        catchup_end: 1439,
                        quiet_start: 0,
                        quiet_end: 0,
                        weekdays: false,
                        enabled: true,
                    })
                    .unwrap(),
                )
            })
            .unwrap();
        assert!(poll(&mut empty, now, &mut Tx::default()));
        assert!(
            alert(&empty, now.timestamp())
                .unwrap()
                .0
                .contains(t("No urgent decisions today"))
        );
    }
}

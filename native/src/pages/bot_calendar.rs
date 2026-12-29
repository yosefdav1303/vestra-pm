use super::{assistant, bot_requests, bot_view, calendar, estimate, notch, planning, quickadd};
use crate::{App, bots::Builtin, i18n::t, ui};
use chrono::{DateTime, Local};
use rune::TextEdit;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;
mod view;
pub(super) use view::card;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Source {
    id: i64,
    title: String,
    project: Option<i64>,
    start: Option<i64>,
    due: Option<i64>,
    duration: Option<i64>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Session {
    start: i64,
    end: i64,
    id: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Item {
    task: Source,
    minutes: Option<i64>,
    selected: bool,
    slot: Option<Session>,
}

#[derive(Clone, Serialize, Deserialize)]
enum State {
    Review,
    Created,
    Cancelled,
    Undone,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Plan {
    pub turn: usize,
    scope: Option<i64>,
    before: Option<i64>,
    items: Vec<Item>,
    state: State,
    #[serde(skip)]
    edit: Option<(usize, TextEdit)>,
}

/// The queue must not answer a review card with a previously typed message.
pub(super) fn awaits_review(held: &Plan) -> bool {
    matches!(held.state, State::Review)
}

fn changed() -> String {
    t("Tasks or Calendar changed. Check again before scheduling.").into()
}

fn source(db: &Connection, id: i64, scope: Option<i64>) -> Result<Source, String> {
    let task = db
        .query_row(
            &vestra_core::task_select(
                "id=?1 AND (?2 IS NULL OR project_id=?2) AND deleted_at IS NULL
                 AND status NOT IN ('done','cancelled')",
            ),
            params![id, scope],
            vestra_core::map_task_row,
        )
        .map_err(|_| changed())?;
    Ok(Source {
        id,
        duration: estimate::duration(&task).filter(|&m| m > 0),
        title: task.title,
        project: task.project_id,
        start: task.start_date,
        due: task.due_date,
    })
}

struct Calendar {
    busy: Vec<(i64, i64)>,
    sessions: Vec<(i64, Session)>,
}

impl Calendar {
    fn read(db: &Connection, scope: Option<i64>, now: i64, before: i64) -> Result<Self, String> {
        let mut times = notch::reminder_times(db, scope)?;
        let err = |e: rusqlite::Error| e.to_string();
        let mut deadlines = db
            .prepare(
                "SELECT due_date,recurrence FROM tasks WHERE (?1 IS NULL OR project_id=?1)
                  AND deleted_at IS NULL AND status NOT IN ('done','cancelled') AND due_date < ?2
                 UNION ALL SELECT starts_at,'' FROM sprints WHERE (?1 IS NULL OR project_id=?1)
                 UNION ALL SELECT ends_at,'' FROM sprints WHERE (?1 IS NULL OR project_id=?1)",
            )
            .map_err(err)?;
        let deadlines = deadlines
            .query_map(params![scope, before], |r| {
                Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(err)?;
        for row in deadlines {
            let (Some(mut at), repeat) = row.map_err(err)? else {
                continue;
            };
            for _ in 0..=400 {
                if at >= before {
                    break;
                }
                if at >= now {
                    times.push(at);
                }
                let Some(next) = vestra_core::add_recurrence(at, &repeat).filter(|&v| v > at)
                else {
                    break;
                };
                at = next;
            }
        }
        let mut blocks = db
            .prepare(
                "SELECT b.task_id,b.id,b.starts_at,b.ends_at,b.remind,
                 ?1 IS NULL OR t.project_id IS ?1
                 FROM work_blocks b JOIN tasks t ON b.task_id=t.id
                 WHERE t.deleted_at IS NULL
                 AND t.status NOT IN ('done','cancelled') AND b.ends_at>?2 AND b.starts_at<?3
                 ORDER BY b.starts_at",
            )
            .map_err(err)?;
        let mut rows = blocks
            .query(params![scope, now, before + 300])
            .map_err(err)?;
        let mut busy = Vec::new();
        let mut sessions = Vec::new();
        while let Some(row) = rows.next().map_err(err)? {
            let (start, end) = (row.get(2).map_err(err)?, row.get(3).map_err(err)?);
            // Outside the bot's scope, only the busy time range may be used.
            if !row.get::<_, bool>(5).map_err(err)? {
                busy.push((start, end));
                continue;
            }
            let slot = Session {
                start,
                end,
                id: Some(row.get(1).map_err(err)?),
            };
            if row.get::<_, bool>(4).map_err(err)? {
                times.push(slot.start.saturating_sub(300));
            }
            if slot.start < before {
                busy.push((slot.start, slot.end));
                sessions.push((row.get(0).map_err(err)?, slot));
            }
        }
        busy.extend(
            times
                .into_iter()
                .filter(|&v| (now..before).contains(&v))
                .map(|v| (v, v + 1)),
        );
        Ok(Self { busy, sessions })
    }

    fn existing(&self, task: i64) -> Option<Session> {
        self.sessions.iter().find(|s| s.0 == task).map(|s| s.1)
    }

    /// The end of a busy time that overlaps the range. Touching ranges do not overlap.
    fn conflict(&self, start: i64, end: i64) -> Option<i64> {
        self.busy
            .iter()
            .find(|&&(a, b)| a < end && b > start)
            .map(|v| v.1)
    }

    fn find(&mut self, now: i64, before: i64, item: &Item) -> Option<Session> {
        let seconds = item
            .minutes?
            .checked_mul(60)
            .filter(|v| (60..=86400).contains(v))?;
        let from = item.task.start.unwrap_or(now).max(now);
        let mut day = ui::day_of(from)?;
        let last = ui::day_of(before)?;
        while day < last {
            let mut start = planning::at(day, "09:00")?.max(from);
            let limit = planning::at(day, "17:00")?.min(before);
            start = (start + 59).div_euclid(60) * 60;
            while start + seconds <= limit {
                let end = start + seconds;
                if let Some(busy_until) = self.conflict(start, end) {
                    start = (busy_until + 59).div_euclid(60) * 60;
                    continue;
                }
                self.busy.push((start, end));
                return Some(Session {
                    start,
                    end,
                    id: None,
                });
            }
            day = day.succ_opt()?;
        }
        None
    }
}

impl Plan {
    fn new(
        db: &Connection,
        ids: &[i64],
        scope: Option<i64>,
        now: i64,
        before: Option<i64>,
        minutes: Option<i64>,
    ) -> Result<Self, String> {
        let mut items = Vec::new();
        for &id in ids {
            if items.len() == 3 {
                break;
            }
            if items.iter().any(|item: &Item| item.task.id == id) {
                continue;
            }
            let task = source(db, id, scope)?;
            items.push(Item {
                minutes: minutes.or(task.duration),
                task,
                selected: true,
                slot: None,
            });
        }
        let mut plan = Self {
            turn: 0,
            scope,
            before,
            items,
            state: State::Review,
            edit: None,
        };
        plan.refresh(db, scope, now)?;
        Ok(plan)
    }

    fn refresh(&mut self, db: &Connection, scope: Option<i64>, now: i64) -> Result<(), String> {
        if !matches!(self.state, State::Review) || self.scope != scope {
            return Err(changed());
        }
        let Some(before) = self.before else {
            return Ok(());
        };
        let mut calendar = Calendar::read(db, scope, now, before)?;
        for item in &mut self.items {
            let task = source(db, item.task.id, scope)?;
            if task.project != item.task.project {
                return Err(changed());
            }
            if item.task.duration != task.duration {
                item.minutes = task.duration;
            }
            item.task = task;
            if let Some(slot) = calendar.existing(item.task.id) {
                item.slot = Some(slot);
                item.selected = false;
            } else {
                item.slot = if item.selected {
                    calendar.find(now, before, item)
                } else {
                    None
                };
            }
        }
        Ok(())
    }

    fn create(&mut self, db: &Connection, scope: Option<i64>, now: i64) -> Result<(), String> {
        if !matches!(self.state, State::Review) || self.scope != scope || self.edit.is_some() {
            return Err(changed());
        }
        let before = self.before.ok_or_else(changed)?;
        let created = vestra_core::immediate_write(db, |tx| {
            let mut current = Calendar::read(tx, scope, now, before)?;
            let mut created = Vec::new();
            for (index, item) in self.items.iter().enumerate().filter(|(_, i)| i.selected) {
                let task = item.task.id;
                let slot = item.slot.ok_or_else(changed)?;
                if source(tx, task, scope)? != item.task
                    || slot.id.is_some()
                    || slot.start < now
                    || slot.end > before
                    || slot.end <= slot.start
                    || item.minutes.and_then(|v| v.checked_mul(60)) != Some(slot.end - slot.start)
                    || current.existing(task).is_some()
                    || current.conflict(slot.start, slot.end).is_some()
                {
                    return Err(changed());
                }
                tx.execute(
                    "INSERT INTO work_blocks(task_id,starts_at,ends_at,remind) VALUES(?1,?2,?3,0)",
                    params![task, slot.start, slot.end],
                )
                .map_err(|e| e.to_string())?;
                current.busy.push((slot.start, slot.end));
                created.push((index, tx.last_insert_rowid()));
            }
            if created.is_empty() {
                return Err(changed());
            }
            Ok(created)
        })?;
        for (index, id) in created {
            self.items[index].slot.as_mut().unwrap().id = Some(id);
        }
        self.state = State::Created;
        Ok(())
    }

    fn undo(&mut self, db: &Connection, scope: Option<i64>, now: i64) -> Result<(), String> {
        if !matches!(self.state, State::Created) || self.scope != scope {
            return Err(changed());
        }
        vestra_core::immediate_write(db, |tx| {
            for item in self.items.iter().filter(|i| i.selected) {
                let slot = item.slot.ok_or_else(changed)?;
                if slot.start <= now || source(tx, item.task.id, scope)? != item.task {
                    return Err(t("A session changed or started. Review it in Calendar.").into());
                }
                let count = tx.execute(
                    "DELETE FROM work_blocks WHERE id=?1 AND task_id=?2 AND starts_at=?3 AND ends_at=?4 AND remind=0",
                    params![slot.id, item.task.id, slot.start, slot.end],
                ).map_err(|e| e.to_string())?;
                if count != 1 {
                    return Err(t("A session changed or started. Review it in Calendar.").into());
                }
            }
            Ok(())
        })?;
        self.state = State::Undone;
        Ok(())
    }

    fn needs_duration(&self) -> bool {
        self.items.iter().any(|i| i.selected && i.minutes.is_none())
    }

    fn set_duration(&mut self, minutes: i64) {
        let missing = self.needs_duration();
        for item in &mut self.items {
            if item.selected && (!missing || item.minutes.is_none()) {
                item.minutes = Some(minutes);
            }
        }
    }

    fn count(&self) -> usize {
        self.items.iter().filter(|item| item.selected).count()
    }

    fn ready(&self) -> bool {
        self.edit.is_none()
            && self.count() > 0
            && self.items.iter().all(|i| !i.selected || i.slot.is_some())
    }

    fn message(&self) -> String {
        match self.state {
            State::Created => {
                t("Sessions added to Calendar · {0}").replace("{0}", &self.count().to_string())
            }
            State::Cancelled => t("Cancelled").into(),
            State::Undone => t("Undone").into(),
            State::Review if self.items.is_empty() => {
                t("Ask for your priorities first so I know which tasks to schedule.").into()
            }
            State::Review if self.before.is_none() => {
                t("Before which day should I schedule these tasks?").into()
            }
            State::Review if self.needs_duration() => {
                t("How much time should I set aside for each task with no duration?").into()
            }
            State::Review if self.items.iter().any(|i| i.selected && i.slot.is_none()) => {
                t("Some tasks won’t fit. Change the duration or deselect a task.").into()
            }
            State::Review
                if self
                    .items
                    .iter()
                    .all(|i| i.slot.is_some_and(|v| v.id.is_some())) =>
            {
                t("These tasks already have sessions in Calendar.").into()
            }
            State::Review => t("Review the times before adding sessions to Calendar.").into(),
        }
    }
}

pub(super) fn request(words: &str) -> bool {
    let has = |phrases: &[&str]| phrases.iter().any(|p| words.contains(p));
    has(&[
        "susun waktu",
        "atur waktu",
        "cari waktu",
        "carikan waktu",
        "cari slot",
        "jadwalkan",
        "jadwalin",
        "schedule ",
        "find time",
        "find a slot",
        "block time",
        "plan time",
        "make time",
        "set aside time",
    ]) && has(&[
        "prioritas",
        "priorities",
        "priority",
        "tugas itu",
        "tugas ini",
        "these tasks",
        "those tasks",
        "these three",
        "those three",
        "schedule them",
    ]) && !has(&[
        "setiap ",
        "tiap ",
        "every ",
        "jangan ",
        "don't ",
        "do not ",
        "reschedule ",
    ])
}

fn deadline(words: &str, now: DateTime<Local>) -> Option<i64> {
    let words = words.replace("jum'at", "jumat");
    let exclusive = words.contains("before ") || words.contains("sebelum ");
    let mut day = ui::day_of(quickadd::parse(&words, now).due?)?;
    if !exclusive {
        day = day.succ_opt()?;
    }
    planning::at(day, "00:00")
}

fn duration(words: &str) -> Option<i64> {
    let mut tokens = words.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        let word = token.trim_matches([',', '.', ':']);
        if !word.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let minutes = if word.ends_with(char::is_alphabetic) {
            estimate::minutes(word)
        } else {
            estimate::minutes(&format!(
                "{word} {}",
                tokens.peek()?.trim_matches([',', '.'])
            ))
        };
        if minutes.is_some() {
            return minutes;
        }
    }
    None
}

pub(super) fn handle(s: &mut App, prompt: &str) -> bool {
    let words = prompt.trim().to_lowercase();
    if !bot_view::allows(s, Builtin::Calendar) {
        return request(&words) && bot_requests::turned_off(s, prompt, Builtin::Calendar);
    }
    let now = Local::now();
    let scope = bot_view::scope(s);
    let prior = s.chat.slots.last().filter(|p| {
        matches!(p.state, State::Review)
            && p.turn + 1 == s.chat.thread.len()
            && !p.items.is_empty()
            && p.scope == scope
            && p.edit.is_none()
    });
    let new = request(&words);
    let answer = if new {
        let ids = bot_requests::last_tasks(s);
        s.store.reader().ok_or_else(changed).and_then(|db| {
            Plan::new(
                db,
                &ids,
                scope,
                now.timestamp(),
                deadline(&words, now),
                duration(&words),
            )
        })
    } else if let Some(plan) = prior {
        let mut plan = plan.clone();
        let reply = words.trim_end_matches(['.', '!']);
        if matches!(reply, "cancel" | "batal" | "batalkan") {
            plan.state = State::Cancelled;
            Ok(plan)
        } else {
            if plan.before.is_none()
                || reply.starts_with("before ")
                || reply.starts_with("sebelum ")
            {
                let date = reply
                    .strip_prefix("before ")
                    .or_else(|| reply.strip_prefix("sebelum "))
                    .unwrap_or(reply);
                if !quickadd::parse(date, now).title.is_empty() {
                    return false;
                }
                let Some(before) = deadline(&format!("before {date}"), now) else {
                    return false;
                };
                plan.before = Some(before);
            } else if let Some(minutes) = estimate::minutes(
                reply
                    .trim_end_matches(" each")
                    .trim_start_matches("masing-masing "),
            ) {
                plan.set_duration(minutes);
            } else {
                return false;
            }
            s.store.reader().ok_or_else(changed).and_then(|db| {
                plan.refresh(db, scope, now.timestamp())?;
                Ok(plan)
            })
        }
    } else {
        return false;
    };
    match answer {
        Ok(mut plan) => {
            if !new {
                s.chat.slots.pop();
            }
            s.chat.thread.push((true, prompt.to_owned()));
            plan.turn = s.chat.thread.len();
            s.chat.thread.push((false, plan.message()));
            s.chat.slots.push(plan);
            s.chat.prompt = assistant::cleared_prompt();
            s.chat.used.clear();
            s.chat.error = None;
            s.chat.said = None;
            assistant::save_chats(s);
        }
        Err(e) => s.chat.error = Some(e),
    }
    true
}

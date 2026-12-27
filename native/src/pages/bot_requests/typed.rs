//! Measures how many typed requests get the right result. Every expected value is read from
//! the test workspace with its own query, never from the app's answer.

use super::*;
use crate::pages::{assistant_act, load_chats, palette};
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Timelike};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

mod fixture;
mod review;
mod table;
use table::Want;

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
}

pub(super) fn at(days: i64, minute: u32) -> i64 {
    let day = today() + Duration::days(days);
    let time = day.and_hms_opt(minute / 60, minute % 60, 0).unwrap();
    Local.from_local_datetime(&time).unwrap().timestamp()
}

fn now() -> DateTime<Local> {
    Local.timestamp_opt(at(0, 600), 0).unwrap()
}

/// Replaces `@3` with the start of that day, and the names of the usual filters.
fn sql(query: &str) -> String {
    let query = query
        .replace("late", "open AND due_date<@0")
        .replace("open", "status NOT IN ('done','cancelled')")
        .replace("live", "deleted_at IS NULL AND folder!='Archive'")
        .replace("FROM tasks WHERE", "FROM tasks WHERE deleted_at IS NULL AND");
    let mut parts = query.split('@');
    let mut out = parts.next().unwrap().to_owned();
    for part in parts {
        let end = part
            .char_indices()
            .find(|(i, c)| !(c.is_ascii_digit() || *i == 0 && *c == '-'))
            .map_or(part.len(), |(i, _)| i);
        out += &at(part[..end].parse().unwrap(), 0).to_string();
        out += &part[end..];
    }
    out
}

fn ids(db: &Connection, query: &str) -> Vec<i64> {
    let mut found: Vec<i64> = db
        .prepare(&sql(query))
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    found.sort_unstable();
    found
}

/// What the user sees after sending a message.
#[derive(Debug, Default)]
struct Seen {
    model: bool,
    text: String,
    outcome: Value,
    act: Value,
    reminder: Value,
    drafts: usize,
}

impl Seen {
    fn sources(&self, kinds: &[&str]) -> Vec<i64> {
        let list = self.outcome["sources"].as_array().cloned().unwrap_or_default();
        list.iter()
            .filter_map(|source| kinds.iter().find_map(|kind| source.get(*kind)))
            .filter_map(|id| id.as_i64().or_else(|| id[0].as_i64()))
            .collect()
    }

    fn head(&self) -> &str {
        self.text.lines().next().unwrap_or_default()
    }

    fn counts(&self, number: usize) -> bool {
        let words = |text: &str, word: &str| {
            text.split(|c: char| !c.is_alphanumeric()).any(|w| w == word)
        };
        words(self.head(), &number.to_string())
            || number == 0
                && ["tidak", "belum", "kosong"]
                    .iter()
                    .any(|word| words(&self.head().to_lowercase(), word))
    }

    fn all(&self) -> String {
        format!("{}\n{}", self.text, self.outcome["rows"])
    }

    fn asks(&self) -> bool {
        !self.outcome["clarify"].is_null()
            || self.outcome["choices"] == true
            || self.outcome["options"].as_array().is_some_and(|o| !o.is_empty())
    }
}

/// The same order as `assistant::send`.
fn send(app: &mut App, prompt: &str) -> Seen {
    let saved_reminders = app.store.setting("notch.reminders").unwrap_or_default();
    app.chat = Default::default();
    let mut seen = Seen::default();
    for part in prompt.split(" >> ") {
        seen = message(app, part);
    }
    if app.store.setting("notch.reminders").unwrap_or_default() != saved_reminders {
        let raw = saved_reminders.clone();
        app.store.write(move |db| vestra_core::write_setting(db, "notch.reminders", &raw));
    }
    seen
}

fn message(app: &mut App, prompt: &str) -> Seen {
    let mut seen = Seen::default();
    let before: Vec<Value> = serde_json::from_str(&app.store.setting("notch.reminders").unwrap_or_default()).unwrap_or_default();
    if handle_at(app, prompt, now()) {
        if app.chat.local_search.is_some() {
            local::finish_search(app);
        }
    } else if palette::local(app, prompt) {
        seen.text = "palette".into();
        return seen;
    } else if let Some((answer, act)) = assistant_act::plan_at(app, prompt, now()) {
        app.chat.thread.push((false, answer));
        if let Some((title, kind)) = act {
            seen.act = json!({"title": title, "kind": kind});
        }
    } else {
        seen.model = true;
    }
    if let Some(act) = app.chat.acts.last() {
        seen.act = json!({"title": act.title, "kind": act.kind});
    }
    let after: Vec<Value> = serde_json::from_str(&app.store.setting("notch.reminders").unwrap_or_default()).unwrap_or_default();
    if after.len() > before.len() {
        seen.reminder = after.last().cloned().unwrap_or(Value::Null);
    }
    if let Some((false, text)) = app.chat.thread.last() {
        seen.text = text.clone();
    }
    if let Some(out) = app.chat.outcomes.last() {
        seen.outcome = serde_json::to_value(out).unwrap();
    }
    seen.drafts = app.chat.drafts.len();
    seen
}

fn day_minute(stamp: &Value) -> Option<(i64, u32)> {
    let due = Local.timestamp_opt(stamp.as_i64()?, 0).single()?;
    Some(((due.date_naive() - today()).num_days(), due.hour() * 60 + due.minute()))
}

fn right(db: &Connection, want: &Want, seen: &Seen) -> bool {
    let kind = &seen.act["kind"];
    let quiet = kind.is_null() && seen.drafts == 0;
    let set = |mut found: Vec<i64>, query: &str| {
        found.sort_unstable();
        let want = ids(db, query);
        // An empty answer may offer a next step.
        quiet && !seen.model && (want.is_empty() || !seen.asks()) && found == want
            && (want.len() == 1 || seen.counts(want.len()))
    };
    let moved = |day: i64, minute: Option<u32>, stamp: &Value| {
        day_minute(stamp).is_some_and(|(d, m)| d == day && minute.is_none_or(|want| want == m))
    };
    match want {
        Want::Tasks(query) => set(seen.sources(&["Task"]), query),
        Want::Order(want) => quiet && seen.sources(&["Task"]) == *want,
        Want::Notes(query) => set(seen.sources(&["Note", "NoteAt"]), query),
        Want::Files(query) => set(seen.sources(&["File"]), query),
        Want::Projects(query) => set(seen.sources(&["Project"]), query),
        Want::Count(query) => {
            quiet && !seen.model && !seen.asks() && seen.counts(ids(db, query).len())
        }
        Want::Progress(id) => {
            let all = format!("SELECT id FROM tasks WHERE status!='cancelled' AND project_id={id}");
            let done = ids(db, &format!("{all} AND status='done'")).len();
            let all = ids(db, &all).len();
            quiet && seen.head().contains(&format!("{done} dari {all}"))
        }
        Want::Focus(query) => {
            let query = sql(&format!("SELECT sum(seconds) FROM focus_sessions WHERE {query}"));
            let minutes: i64 = db.query_row(&query, [], |r| r.get(0)).unwrap();
            let minutes = minutes / 60;
            let want = match (minutes / 60, minutes % 60) {
                (0, m) => format!("{m} menit"),
                (h, 0) => format!("{h} jam"),
                (h, m) => format!("{h} jam {m} menit"),
            };
            quiet && seen.head().contains(&want)
        }
        Want::Says(words) => {
            let all = seen.all();
            quiet && !seen.model && words.iter().all(|word| all.contains(word))
        }
        Want::New(title, day, minute, priority, project) => {
            let new = &kind["Create"];
            seen.act["title"] == *title
                && new["priority"] == *priority
                && new["project"].as_i64() == *project
                && match day {
                    Some(day) => moved(*day, *minute, &new["due"]),
                    None => new["due"].is_null(),
                }
        }
        Want::Remind(title, day, minute, project) => {
            seen.act.is_null()
                && seen.reminder["text"] == *title
                && seen.reminder["project_id"].as_i64() == *project
                && moved(*day, *minute, &seen.reminder["at"])
        }
        Want::Note(title) => seen.act["title"] == *title && !kind["Note"].is_null(),
        Want::Status(id, to) => kind["Edit"] == json!({"task": id, "set": {"Status": to}}),
        Want::Priority(id, to) => kind["Edit"] == json!({"task": id, "set": {"Priority": to}}),
        Want::Project(id, to) => kind["Edit"] == json!({"task": id, "set": {"Project": to}}),
        Want::Trash(id) => kind["Edit"] == json!({"task": id, "set": "Trash"}),
        Want::Due(id, day, minute) => {
            kind["Schedule"]["task"] == *id && moved(*day, *minute, &kind["Schedule"]["due"])
        }
        Want::Which(want) => {
            let mut found = seen.sources(&["Task"]);
            found.sort_unstable();
            quiet && seen.asks() && found == *want
        }
        Want::Ask => quiet && !seen.model && seen.asks(),
        Want::Model => seen.model && quiet,
        // A clear public question is searched at once; an unsure one waits on a card.
        Want::Web => quiet && seen.outcome["query"].as_str().is_some_and(|words| !words.is_empty()),
        Want::Schedule => {
            !seen.outcome["job"].is_null() && seen.outcome["pending"] == true && quiet
        }
    }
}

/// Runs one part of the table in a process of its own, because the workspace folder comes
/// from an env var. The parts are separate tests, so they run side by side.
fn measure(name: &str, rows: &[(&str, Want)], least: usize) {
    const CHILD: &str = "VESTRA_TYPED_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        fixture::build(dir.path());
        if name == "large" {
            fixture::fill(dir.path(), 3000);
        }
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("pages::bot_requests::typed::{name}")])
            .args(["--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("VESTRA_WORKSPACE_ROOT", dir.path())
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&run.stdout);
        println!("{out}");
        assert!(run.status.success(), "{out}\n{}", String::from_utf8_lossy(&run.stderr));
        return;
    }
    let mut app = crate::workspace(false);
    assert!(app.store.error.is_none(), "{:?}", app.store.error);
    crate::pages::bot_view::load(&mut app);
    load_chats(&mut app);
    let root = std::env::var("VESTRA_WORKSPACE_ROOT").unwrap();
    let db = Connection::open(vestra_core::database_path(Path::new(&root))).unwrap();
    let mark = || -> (i64, i64, i64) {
        let query = "SELECT (SELECT sum(updated_at)+count(*) FROM tasks),
             (SELECT count(*) FROM notes),(SELECT count(*) FROM bot_jobs)";
        db.query_row(query, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    };
    let before = mark();
    let mut good = 0;
    let mut times = Vec::new();
    for (prompt, want) in rows {
        let start = std::time::Instant::now();
        let seen = send(&mut app, prompt);
        times.push((start.elapsed().as_millis(), *prompt));
        assert_eq!(mark(), before, "“{prompt}” changed the workspace without approval");
        if right(&db, want, &seen) {
            good += 1;
        } else {
            let sources = &seen.outcome["sources"];
            println!(
                "WRONG {prompt} | {}{} | {sources} | {}",
                if seen.model { "MODEL " } else { "" },
                seen.text.replace('\n', " / ").chars().take(150).collect::<String>(),
                seen.act
            );
        }
    }
    times.sort_unstable();
    let middle = times.get(times.len() / 2).map_or(0, |(ms, _)| *ms);
    println!("RIGHT {name} {good} of {} (middle {middle} ms, slowest {:?})", rows.len(), times.last());
    assert!(good >= least, "{name}: {good} of {} are right, {least} expected", rows.len());
}

#[test]
fn counts() {
    measure("counts", table::COUNTS, table::COUNTS.len());
}

#[test]
fn lists() {
    measure("lists", table::LISTS, table::LISTS.len());
}

#[test]
fn dates() {
    measure("dates", table::DATES, table::DATES.len());
}

#[test]
fn finds() {
    measure("finds", table::FINDS, table::FINDS.len());
}

#[test]
fn changes() {
    measure("changes", table::CHANGES, table::CHANGES.len());
}

#[test]
fn fresh() {
    measure("fresh", table::FRESH, table::FRESH.len());
}

#[test]
fn third() {
    measure("third", table::THIRD, table::THIRD.len());
}

/// The second day, time or project of a message that corrects itself counts.
#[test]
fn slips() {
    measure("slips", table::SLIPS, table::SLIPS.len());
}

/// Every answer comes at once, also with thousands of tasks.
#[test]
fn large() {
    const CHILD: &str = "VESTRA_TYPED_CHILD";
    if std::env::var_os(CHILD).is_none() {
        return measure("large", &[], 0);
    }
    let mut app = crate::workspace(false);
    let mut times: Vec<(u128, &str)> = table::LARGE
        .iter()
        .map(|prompt| {
            let start = std::time::Instant::now();
            send(&mut app, prompt);
            (start.elapsed().as_millis(), *prompt)
        })
        .collect();
    times.sort_unstable();
    println!("RIGHT large, {} tasks: {times:?}", app.store.tasks.len());
    // An unoptimised build on a busy computer. The app itself is many times faster.
    assert!(times[times.len() / 2].0 < 1500, "{times:?}");
}

#[test]
fn fifth() {
    measure("fifth", table::FIFTH, table::FIFTH.len());
}

#[test]
fn fourth() {
    measure("fourth", table::FOURTH, table::FOURTH.len());
}

#[test]
fn talk() {
    measure("talk", table::TALK, table::TALK.len());
}

/// What goes to a model: the date and true numbers.
#[test]
fn context() {
    const CHILD: &str = "VESTRA_TYPED_CHILD";
    if std::env::var_os(CHILD).is_none() {
        return measure("context", &[], 0);
    }
    use crate::pages::assistant_ctx as ctx;
    let app = crate::workspace(false);
    assert!(ctx::clock(now()).contains("Thursday, 2026-12-24 10:00"), "{}", ctx::clock(now()));
    let facts = ctx::overview(&app, now());
    let root = std::env::var("VESTRA_WORKSPACE_ROOT").unwrap();
    let db = Connection::open(vestra_core::database_path(Path::new(&root))).unwrap();
    let count = |filter: &str| ids(&db, &format!("SELECT id FROM tasks WHERE {filter} AND parent_id IS NULL")).len();
    let head = format!(
        "Open tasks: {}, {} late, {} due today.",
        count("open"),
        count("late"),
        count("open AND due_date>=@0 AND due_date<@1")
    );
    assert!(facts.contains(&head), "{head}: {facts}");
    for name in ["Alpha", "Toko Online", "Rumah", "Review"] {
        assert!(facts.contains(&format!("- {name} | ")), "{name}: {facts}");
    }
}

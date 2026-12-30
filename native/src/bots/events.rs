//! Event-triggered routines (#306, v0.12.0 M1-3): file/folder triggers with a deterministic
//! pre-filter, a 2 second debounce that still fires within 5 seconds, local change checks
//! before a scheduled routine calls the model, and token estimates that are labeled as such.

use super::Job;
use rusqlite::Connection;

/// Quiet time after the last file event before a batch runs.
pub const FILE_DEBOUNCE_MS: u64 = 2_000;
/// Longest a file event waits, counted from the first event of its batch.
pub const FILE_DEADLINE_MS: u64 = 5_000;

/// Milliseconds on a monotonic clock. Tests use a manual one.
pub trait Clock {
    fn now_ms(&self) -> u64;
}

/// What a watched folder reports about one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Created,
    Modified,
    Moved,
}

/// The deterministic pre-filter of one file routine. An empty list does not restrict.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub extensions: Vec<String>,
    pub patterns: Vec<String>,
    pub keywords: Vec<String>,
    pub regex: Option<String>,
}

/// A routine that runs when files change in one folder the user chose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Watch {
    pub job: i64,
    pub folder: String,
    pub filter: Filter,
    /// Most runs in one hour. `None` means no limit of its own.
    pub hourly: Option<u32>,
    /// Token budget for this routine. `None` means none.
    pub budget: Option<u64>,
}

/// One file event as the watcher saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileEvent {
    pub job: i64,
    pub name: String,
    pub change: Change,
}

/// What became of one batch of file events.
#[derive(Clone, Debug, PartialEq)]
pub enum Batch {
    /// Run the routine once for these files.
    Run(Vec<String>),
    /// The hourly limit is reached; nothing is called.
    Limited(Vec<String>),
}

/// Counts from the local event log.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub checked: u64,
    pub skipped: u64,
    pub runs: u64,
}

/// The local look at tasks before a scheduled change routine calls the model.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// Not a routine that asks to hear about changes; it runs as before.
    Plain,
    First,
    Same,
    Changed(String),
    Unreadable(String),
}

pub(super) fn migrate(_db: &Connection) -> Result<(), String> {
    Ok(())
}

pub fn matches(_filter: &Filter, _name: &str, _content: Option<&str>) -> bool {
    false
}

pub fn save_watch(_db: &Connection, _watch: &Watch) -> Result<(), String> {
    Ok(())
}

pub fn watches(_db: &Connection) -> Vec<Watch> {
    Vec::new()
}

pub fn watches_changes(_what: &str) -> bool {
    false
}

pub fn look(_db: &Connection, _job: &Job) -> Look {
    Look::Plain
}

pub fn remember(_db: &Connection, _job: i64) -> Result<(), String> {
    Ok(())
}

pub fn note_quiet(_db: &Connection, _job: &Job, _period: &str, _now: chrono::DateTime<chrono::Local>, _look: &Look) -> Result<(), String> {
    Ok(())
}

pub fn metrics(_db: &Connection, _job: i64) -> Metrics {
    Metrics::default()
}

pub fn badge(_metrics: &Metrics) -> String {
    String::new()
}

pub fn estimate_run(_job: &Job) -> Option<u64> {
    None
}

pub fn estimate_words(_job: &Job) -> String {
    String::new()
}

pub fn used_tokens(_db: &Connection, _job: i64) -> Option<u64> {
    None
}

pub fn over_budget(_db: &Connection, _job: i64) -> bool {
    false
}

pub fn untrusted(payload: &str) -> String {
    payload.to_owned()
}

pub fn app_event(_db: &Connection, _kind: &str, _tags: &str, _now_ms: u64) -> Vec<i64> {
    Vec::new()
}

pub fn watch_note(_db: &Connection, _job: i64, _tag: &str) -> Result<(), String> {
    Ok(())
}

/// Collects file events and decides when a batch is due.
#[derive(Default)]
pub struct Engine {
    _held: (),
}

impl Engine {
    pub fn file(&mut self, _db: &Connection, _event: &FileEvent, _now_ms: u64) -> Result<(), String> {
        Ok(())
    }

    pub fn due(&mut self, _db: &Connection, _now_ms: u64) -> Result<Vec<(i64, Batch)>, String> {
        Ok(Vec::new())
    }

    pub fn next_wake(&self) -> Option<u64> {
        None
    }

    pub fn pending(&self) -> bool {
        false
    }
}

/// Starts and stops the OS watchers of the enabled file routines.
#[derive(Default)]
pub struct Watchers {
    _held: (),
}

impl Watchers {
    pub fn sync(&mut self, _db: &Connection) {}

    pub fn running(&self) -> usize {
        0
    }

    pub fn take(&mut self) -> Vec<FileEvent> {
        Vec::new()
    }

    pub fn failed(&mut self) -> Vec<i64> {
        Vec::new()
    }
}

pub fn claim_batch(_fleet: &mut super::Fleet, _db: &mut Connection, _job: i64, _files: &[String], _now: chrono::DateTime<chrono::Local>) -> Result<Option<super::routine::Claim>, String> {
    Ok(None)
}

pub fn batch_text(_job: i64) -> Option<String> {
    None
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;

//! Typed Canvas workflow definitions. Dry runs are local simulations, never an execution grant.
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const MAX_NODES: usize = 32;
pub const MAX_INPUT: usize = 8192;
pub const MAX_TIMEOUT_MS: u64 = 30_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub hop_limit: usize,
    pub timeout_ms: u64,
}

impl Default for Definition {
    fn default() -> Self {
        Self { nodes: vec![], edges: vec![], hop_limit: MAX_NODES, timeout_ms: MAX_TIMEOUT_MS }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: u32,
    pub label: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger { File, Schedule }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transform { Trim, Uppercase, Lowercase, FilterContains }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action { Note, Pptx, Word, Excel, Notch }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Kind {
    Trigger { source: Trigger, pattern: String },
    Transform { operation: Transform, value: String },
    BotStep { bot_id: i64, skill: String, cloud_model: String, sample: String, fail_sample: bool },
    Condition { contains: String },
    Action { output: Action, title: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route { Next, Yes, No }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge { pub from: u32, pub to: u32, pub route: Route }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved { pub revision: i64, pub definition: Definition }
impl Default for Saved {
    fn default() -> Self { Self { revision: 0, definition: Definition::default() } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status { Idle, Running, Success, Error, WaitingAccept, Skipped }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step { pub id: u32, pub status: Status, pub duration_ms: u64, pub detail: String }

pub struct DryRun {
    pub steps: Vec<Step>,
    pub done: bool,
    pub summary: String,
}

pub fn validate(_definition: &Definition) -> Result<u32, String> { Ok(1) }
pub fn load(_db: &Connection, _canvas: i64) -> Result<Saved, String> { Ok(Saved::default()) }
pub fn save(_db: &mut Connection, _canvas: i64, _expected: i64, _definition: &Definition) -> Result<i64, String> { Ok(1) }
impl DryRun {
    pub fn start(_definition: &Definition, _input: &str, _now: Instant) -> Result<Self, String> {
        Ok(Self { steps: vec![], done: true, summary: String::new() })
    }
    pub fn tick(&mut self, _now: Instant) -> bool { false }
    pub fn stop(&mut self, _now: Instant) { self.done = true; }
}

#[cfg(test)]
#[path = "canvas_workflow_tests.rs"]
mod tests;

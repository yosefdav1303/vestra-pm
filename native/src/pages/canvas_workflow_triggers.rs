//! RED contract: a local opt-in event/period launch intent never itself calls a model.
use super::canvas_workflow as graph;
use super::canvas_workflow_live as live;
use crate::bots::events::FileEvent;
use rusqlite::Connection;
use serde::{Deserialize,Serialize};

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Mode{Every{minutes:u32},Daily{minute:u32},File{folder:String,extension:String,hourly:u32}}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec{pub root:String,pub canvas:i64,pub revision:i64,pub graph_digest:String,pub binding:live::Bind,pub mode:Mode}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config{pub id:i64,pub epoch:i64,pub enabled:bool,pub armed:u64,pub last_period:Option<String>,pub spec:Spec}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Phase{Pending,Consumed,Rejected,Held,Expired}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct LaunchRef{pub id:i64,pub digest:String}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch{pub id:i64,pub config:i64,pub epoch:i64,pub root:String,pub session:String,pub source_key:String,pub files:Vec<String>,pub period:Option<String>,pub created:u64,pub expires:u64,pub phase:Phase,pub spec:Spec,pub digest:String,pub run:Option<i64>,pub words:String}
impl Launch{pub fn reference(&self)->LaunchRef{LaunchRef{id:self.id,digest:self.digest.clone()}}}
fn todo()->String{"Dedicated workflow trigger contract not implemented".into()}
pub fn arm(_: &Connection,_:&live::Context,_:i64,_:i64,_:&graph::Definition,_:&live::Bind,_:Mode,_:u64)->Result<Config,String>{Err(todo())}
pub fn config(_: &Connection,_:i64)->Result<Option<Config>,String>{Ok(None)}
pub fn observe(_: &Connection,_:&live::Context,_:&FileEvent,_:u64)->Result<bool,String>{Err(todo())}
pub fn stage_due(_: &Connection,_:&live::Context,_:u64)->Result<usize,String>{Err(todo())}
pub fn pending(_: &Connection,_:&live::Context,_:u64)->Result<Vec<Launch>,String>{Ok(vec![])}
pub fn get(_: &Connection,_:i64)->Result<Option<Launch>,String>{Ok(None)}
pub fn reject(_: &Connection,_:&live::Context,_:&LaunchRef,_:u64)->Result<(),String>{Err(todo())}
pub fn consume(_: &Connection,_:&live::Context,_:&LaunchRef,_:&graph::Definition,_:&live::Bind,_:&str,_:u64)->Result<live::Run,String>{Err(todo())}
pub fn disable(_: &Connection,_:&live::Context,_:i64,_:u64)->Result<(),String>{Err(todo())}
pub fn hold_copied(_: &Connection,_:u64)->Result<usize,String>{Err(todo())}
#[cfg(test)]
#[path="canvas_workflow_trigger_tests.rs"]
mod tests;

//! Durable, manual workflow execution claim and local action receipt. No chat or Make fabrication.
use super::canvas_workflow::{self as graph, Action, Definition, Kind};
use crate::bots::{ModelRef, routine_models::TokenUsage};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bind {
    pub bot: i64,
    pub name: String,
    pub project: Option<i64>,
    pub off: String,
    pub skill: i64,
    pub version: i64,
    pub skill_digest: String,
    pub model: ModelRef,
    pub route_digest: String,
}
impl Bind {
    pub fn skill_ref(&self)->String { format!("managed:{}:{}:{}", self.skill,self.version,self.skill_digest) }
    pub fn model_ref(&self)->String {
        if self.model.via=="custom" { format!("local|{}",serde_json::to_string(&self.model).unwrap_or_default()) }
        else { format!("{}|{}|{}",self.model.provider,self.model.via,self.model.model) }
    }
}
#[derive(Clone,Debug,PartialEq)]
pub struct Context { pub root:String, pub session:String, pub now:u64 }

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Phase { Running, Waiting, Done, Error, Stopped, Rejected, Interrupted }
impl Phase {pub fn active(self)->bool{matches!(self,Self::Running|Self::Waiting)}}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Called { Claimed, Answered, Failed }
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {pub node:u32,pub outcome:Called,pub usage:TokenUsage}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {pub node:u32,pub output:Action,pub title:String,pub body:String,pub digest:String}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {pub node:u32,pub output:Action,pub id:i64,pub digest:String}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id:i64,pub canvas:i64,pub revision:i64,pub graph_digest:String,pub binding:Bind,
    pub root:String,pub session:String,pub deadline:u64,pub input_digest:String,
    pub phase:Phase,pub current:u32,pub words:String,pub attempt:Option<Attempt>,
    pub pending:Option<Preview>,pub receipt:Option<Receipt>,pub notice:Option<Preview>,
}
fn unimplemented()->String{"Live workflow contract not implemented".into()}
pub fn digest(raw:&str)->String{crate::bots::skill_files::digest(raw)}
pub fn definition_digest(d:&Definition)->Result<String,String>{serde_json::to_string(d).map(|raw|digest(&raw)).map_err(|e|e.to_string())}
pub fn supported(_d:&Definition)->Result<(),String>{Err(unimplemented())}
pub fn binding_text(_db:&Connection,_root:&Path,_bind:&Bind)->Result<String,String>{Err(unimplemented())}
pub fn start(_db:&Connection,_ctx:&Context,_canvas:i64,_revision:i64,_d:&Definition,_bind:&Bind,_input:&str)->Result<Run,String>{Err(unimplemented())}
pub fn get(_db:&Connection,_id:i64)->Result<Option<Run>,String>{Ok(None)}
pub fn active(_db:&Connection,_ctx:&Context)->Result<Option<Run>,String>{Ok(None)}
pub fn recover(_db:&Connection,_ctx:&Context)->Result<usize,String>{Ok(0)}
pub fn advance(_db:&Connection,_ctx:&Context,_id:i64,_from:u32,_to:Option<u32>,_route:&str)->Result<Run,String>{Err(unimplemented())}
pub fn claim(_db:&Connection,_ctx:&Context,_id:i64,_node:u32,_route:&str)->Result<Run,String>{Err(unimplemented())}
pub fn settle(_db:&Connection,_ctx:&Context,_id:i64,_node:u32,_route:&str,_usage:Option<TokenUsage>)->Result<Run,String>{Err(unimplemented())}
pub fn propose(_db:&Connection,_ctx:&Context,_id:i64,_node:u32,_route:&str,_body:&str)->Result<Run,String>{Err(unimplemented())}
pub fn decide(_db:&Connection,_ctx:&Context,_id:i64,_digest:&str,_route:&str,_yes:bool)->Result<Run,String>{Err(unimplemented())}
pub fn stop(_db:&Connection,_ctx:&Context,_id:i64,_reason:&str)->Result<Run,String>{Err(unimplemented())}
pub fn notices(_db:&Connection,_ctx:&Context)->Result<Vec<Run>,String>{Ok(vec![])}
pub fn close_notice(_db:&Connection,_ctx:&Context,_id:i64)->Result<(),String>{Err(unimplemented())}

#[cfg(test)]
#[path="canvas_workflow_live_tests.rs"]
mod tests;

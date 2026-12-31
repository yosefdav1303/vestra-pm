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
pub enum Action { Note, Pptx, Word, Excel, Notch, Markdown }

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
    definition: Definition,
    input: String,
    started: Instant,
    node_started: Instant,
    current: u32,
    hops: usize,
}

fn bounded(s: &str) -> bool { s.len() <= MAX_INPUT }
fn present(s: &str) -> bool { bounded(s) && !s.trim().is_empty() }
fn outgoing(definition: &Definition, id: u32) -> impl Iterator<Item=&Edge> {
    definition.edges.iter().filter(move |e| e.from == id)
}

/// Only unambiguous directed trees are accepted in this first workflow version.
/// A branch is exclusive; joins and cycles are rejected rather than run twice.
fn validate_limits(definition:&Definition)->Result<(),String>{
    if !(1..=MAX_NODES).contains(&definition.hop_limit) || !(1..=MAX_TIMEOUT_MS).contains(&definition.timeout_ms){return Err("Set a hop limit of 1–32 and a timeout of 1–30000 ms".into());}
    Ok(())
}
pub fn validate_saved(definition:&Definition)->Result<(),String>{
    validate_limits(definition)?;
    if definition.nodes.is_empty() && definition.edges.is_empty(){Ok(())}else{validate(definition).map(|_|())}
}
pub fn validate(definition: &Definition) -> Result<u32, String> {
    use std::collections::{HashMap, HashSet};
    if definition.nodes.is_empty() || definition.nodes.len() > MAX_NODES
        || definition.edges.len() >= MAX_NODES {
        return Err("Add 1–32 workflow nodes".into());
    }
    validate_limits(definition)?;
    let mut ids=HashSet::new();
    let mut root=None;
    for node in &definition.nodes {
        if node.id==0 || !ids.insert(node.id) || !present(&node.label) {
            return Err("Node IDs and labels must be unique IDs and non-empty labels".into());
        }
        match &node.kind {
            Kind::Trigger{source,pattern} => {
                if root.replace(node.id).is_some() || (*source==Trigger::File && !present(pattern)) || !bounded(pattern) {
                    return Err("Use exactly one trigger and a file suffix for File".into());
                }
            }
            Kind::Transform{operation,value} => {
                if !bounded(value) || (*operation==Transform::FilterContains && !present(value)) {
                    return Err("Enter a non-empty filter value".into());
                }
            }
            Kind::BotStep{bot_id,skill,cloud_model,sample,..} => {
                if *bot_id<=0 || !present(skill) || !present(cloud_model) || !bounded(sample) {
                    return Err("Bot Step needs a bot ID, skill, cloud model and bounded sample".into());
                }
            }
            Kind::Condition{contains} if !present(contains) => return Err("Enter condition text".into()),
            Kind::Action{title,..} if !present(title) => return Err("Enter an action title".into()),
            _ => {}
        }
    }
    let root=root.ok_or("Add exactly one trigger")?;
    let mut parents=HashMap::<u32,usize>::new();
    for edge in &definition.edges {
        if !ids.contains(&edge.from) || !ids.contains(&edge.to) || edge.from==edge.to || edge.to==root {
            return Err("Invalid edge or edge into trigger".into());
        }
        let count=parents.entry(edge.to).or_insert(0);
        *count+=1;
        if *count>1 { return Err("A workflow node has more than one incoming edge".into()); }
    }
    for node in &definition.nodes {
        let edges:Vec<_>=outgoing(definition,node.id).collect();
        match &node.kind {
            Kind::Condition{..} if edges.len()!=2
                || edges.iter().filter(|e|e.route==Route::Yes).count()!=1
                || edges.iter().filter(|e|e.route==Route::No).count()!=1 =>
                    return Err("Connect both Yes and No condition branches".into()),
            Kind::Condition{..} => {},
            Kind::Action{..} if !edges.is_empty() => return Err("Actions must end a branch".into()),
            _ if edges.len()>1 || edges.iter().any(|e|e.route!=Route::Next) =>
                return Err("Use one Next edge or a Condition with Yes/No branches".into()),
            _=>{}
        }
        if node.id!=root && !parents.contains_key(&node.id) {
            return Err("Connect every node to the trigger".into());
        }
    }
    let mut visited=HashSet::new();
    let mut stack=vec![root];
    while let Some(id)=stack.pop(){
        if !visited.insert(id) { return Err("Workflow contains a loop".into()); }
        stack.extend(outgoing(definition,id).map(|e|e.to));
    }
    if visited.len()!=definition.nodes.len(){ return Err("Disconnected node or loop".into()); }
    Ok(root)
}

const TABLE: &str = "CREATE TABLE IF NOT EXISTS canvas_workflows (
    canvas_id INTEGER PRIMARY KEY REFERENCES canvases(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL CHECK(revision > 0),
    definition TEXT NOT NULL
)";
fn exists(db:&Connection,canvas:i64)->Result<(),String>{
    let found:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM canvases WHERE id=?1)",[canvas],|r|r.get(0)).map_err(|e|e.to_string())?;
    if found { Ok(()) } else { Err("Canvas not found".into()) }
}
fn has_table(db:&Connection)->Result<bool,String>{
    db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='canvas_workflows')",[],|r|r.get(0)).map_err(|e|e.to_string())
}
pub fn load(db: &Connection, canvas: i64) -> Result<Saved, String> {
    use rusqlite::OptionalExtension;
    exists(db,canvas)?;
    if !has_table(db)? { return Ok(Saved::default()); }
    let row:Option<(i64,String)>=db.query_row("SELECT revision,definition FROM canvas_workflows WHERE canvas_id=?1",[canvas],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
    let Some((revision,raw))=row else{return Ok(Saved::default())};
    if raw.len()>2_000_000 || revision<1 { return Err("Invalid saved workflow".into()); }
    let definition=serde_json::from_str(&raw).map_err(|e|format!("Invalid saved workflow: {e}"))?;
    validate_saved(&definition)?;
    Ok(Saved{revision,definition})
}
pub fn save(db: &mut Connection, canvas: i64, expected: i64, definition: &Definition) -> Result<i64, String> {
    validate_saved(definition)?;
    let data=serde_json::to_string(definition).map_err(|e|e.to_string())?;
    if data.len()>2_000_000 { return Err("Workflow is too large".into()); }
    let tx=db.transaction().map_err(|e|e.to_string())?;
    tx.execute_batch(TABLE).map_err(|e|e.to_string())?;
    let current=load(&tx,canvas)?;
    if expected!=current.revision {return Err("Workflow changed in another window. Reload it before saving.".into());}
    let next=expected.checked_add(1).ok_or("Workflow revision limit reached")?;
    tx.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(?1,?2,?3)
        ON CONFLICT(canvas_id) DO UPDATE SET revision=excluded.revision,definition=excluded.definition",
        rusqlite::params![canvas,next,data]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e|e.to_string())?;
    Ok(next)
}


/// Local curated template definitions are intentionally not live jobs. The catalog accepts only
/// these compiled-in graphs, never a file, script, model output, or arbitrary JSON.
pub(super) const LOCAL_TEMPLATES:&[&str]=&["file-note","schedule-markdown"];
pub(super) struct LocalTemplate{
    pub id:&'static str,
    pub title:&'static str,
    pub category:&'static str,
    pub about:&'static str,
    pub definition:Definition,
}
pub(super) fn local_template(id:&str)->Option<LocalTemplate>{
    let (id,title,category,about,source,pattern,operation,output,action_title)=match id{
        "file-note"=>("file-note","Template: File text to Note","Notes","Sample .txt suffix, trim and preview a Note. No folder is set.",
            Trigger::File,".txt",Transform::Trim,Action::Note,"Prepared text note"),
        "schedule-markdown"=>("schedule-markdown","Template: Scheduled text to Markdown","Exports","Simulated schedule, uppercase and preview Markdown. No schedule is set.",
            Trigger::Schedule,"",Transform::Uppercase,Action::Markdown,"Prepared text export"),
        _=>return None,
    };
    Some(LocalTemplate{id,title,category,about,definition:Definition{
        nodes:vec![
            Node{id:1,label:match source{Trigger::File=>"File suffix (sample only)",Trigger::Schedule=>"Schedule (not configured)"}.into(),kind:Kind::Trigger{source,pattern:pattern.into()}},
            Node{id:2,label:format!("Transform · {operation:?}"),kind:Kind::Transform{operation,value:String::new()}},
            Node{id:3,label:format!("Preview {output:?}"),kind:Kind::Action{output,title:action_title.into()}},
        ],
        edges:vec![Edge{from:1,to:2,route:Route::Next},Edge{from:2,to:3,route:Route::Next}],
        hop_limit:MAX_NODES,timeout_ms:MAX_TIMEOUT_MS,
    }})
}
pub(super) fn template_review(template:&LocalTemplate)->Result<(String,String),String>{
    validate(&template.definition)?;
    let compact=serde_json::to_string(&template.definition).map_err(|e|e.to_string())?;
    let pretty=serde_json::to_string_pretty(&template.definition).map_err(|e|e.to_string())?;
    Ok((pretty,crate::bots::skill_files::digest(&compact)))
}
pub(super) fn template_owner(db:&Connection)->Result<bool,String>{
    // Canvases do not have per-bot or per-project ACLs. This is an owner-only global workspace
    // operation; never expose it to another bot or an owner scoped to a restricted project.
    db.query_row("SELECT EXISTS(SELECT 1 FROM bots WHERE id=0 AND archived=0 AND project IS NULL)",[],|r|r.get(0)).map_err(|e|e.to_string())
}
const TEMPLATE_RECEIPTS:&str="CREATE TABLE IF NOT EXISTS canvas_template_installs (
    template_id TEXT PRIMARY KEY,
    canvas_id INTEGER NOT NULL UNIQUE REFERENCES canvases(id) ON DELETE CASCADE,
    owner_bot INTEGER NOT NULL CHECK(owner_bot=0),
    graph_digest TEXT NOT NULL
)";
/// Explicit owner review creates a new Canvas, revision 1 and dedupe receipt in one transaction.
/// No triggers, run records, Bot Step bindings or actions are created. Existing graphs are untouched.
pub(super) fn install_local_template(db:&mut Connection,actor:i64,id:&str,reviewed_digest:&str)->Result<i64,String>{
    use rusqlite::TransactionBehavior;
    if actor!=0{return Err("Only the unrestricted Vestra owner may create a global Canvas copy.".into())}
    let template=local_template(id).ok_or("Unknown local template")?;
    let (_,digest)=template_review(&template)?;
    if reviewed_digest!=digest{return Err("Template review changed; preview again.".into())}
    let raw=serde_json::to_string(&template.definition).map_err(|e|e.to_string())?;
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;
    if !template_owner(&tx)?{return Err("Only the unrestricted Vestra owner may create a global Canvas copy.".into())}
    tx.execute_batch(TABLE).map_err(|e|e.to_string())?;
    tx.execute_batch(TEMPLATE_RECEIPTS).map_err(|e|e.to_string())?;
    let duplicate:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM canvas_template_installs WHERE template_id=?1)",[id],|r|r.get(0)).map_err(|e|e.to_string())?;
    if duplicate{return Err("This local template has already been copied. Edit the existing Canvas.".into())}
    let canvas=vestra_core::create_canvas(&tx,template.title)?;
    tx.execute("INSERT INTO canvas_workflows(canvas_id,revision,definition) VALUES(?1,1,?2)",rusqlite::params![canvas.id,raw]).map_err(|e|e.to_string())?;
    tx.execute("INSERT INTO canvas_template_installs(template_id,canvas_id,owner_bot,graph_digest) VALUES(?1,?2,0,?3)",rusqlite::params![id,canvas.id,digest]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e|e.to_string())?;
    Ok(canvas.id)
}

impl DryRun {
    pub fn start(definition: &Definition, input: &str, now: Instant) -> Result<Self, String> {
        let current=validate(definition)?;
        if !bounded(input){ return Err("Sample input is too large".into()); }
        let steps=definition.nodes.iter().map(|n| Step{id:n.id,status:if n.id==current {Status::Running}else{Status::Idle},duration_ms:0,detail:String::new()}).collect();
        Ok(Self{steps,done:false,summary:"Dry run: local sample only".into(),definition:definition.clone(),input:input.into(),started:now,node_started:now,current,hops:0})
    }
    fn elapsed(&self,now:Instant)->u64{
        now.saturating_duration_since(self.node_started).as_millis().min(u64::MAX as u128) as u64
    }
    fn settle(&mut self, status:Status, detail:String, now:Instant) {
        let duration_ms=self.elapsed(now);
        if let Some(s)=self.steps.iter_mut().find(|s|s.id==self.current){
            s.status=status;s.detail=detail;s.duration_ms=duration_ms;
        }
    }
    fn finish_skipped(&mut self, reason:&str){
        for step in &mut self.steps {if step.status==Status::Idle {step.status=Status::Skipped;step.detail="Not on this branch".into();}}
        self.done=true;self.summary=reason.into();
    }
    fn fail(&mut self, reason:String, now:Instant){
        self.settle(Status::Error,reason.clone(),now);self.done=true;self.summary=reason;
    }
    /// One bounded local step per UI tick. No workspace reads, model calls, or writes.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.done {return false;}
        if now.saturating_duration_since(self.started)>=Duration::from_millis(self.definition.timeout_ms){
            self.fail("Timeout: test stopped".into(),now);return true;
        }
        // Leave Running observable as a separate state, not a batch of green labels.
        if self.elapsed(now)<150 {return false;}
        let Some(node)=self.definition.nodes.iter().find(|n|n.id==self.current).cloned() else {
            self.fail("Node missing".into(),now);return true;
        };
        let mut route=Route::Next;
        let mut filtered=false;
        let detail=match node.kind{
            Kind::Trigger{source:Trigger::File,pattern}=>{
                if !self.input.to_ascii_lowercase().ends_with(&pattern.to_ascii_lowercase()) {filtered=true;}
                format!("Sample filename {}{}",self.input,if filtered {" did not match"}else{" matched"})
            }
            Kind::Trigger{source:Trigger::Schedule,..}=>"Simulated scheduled trigger (no scheduler started)".into(),
            Kind::Transform{operation,value}=>{
                match operation{
                    Transform::Trim=>self.input=self.input.trim().into(),
                    Transform::Uppercase=>self.input=self.input.to_uppercase(),
                    Transform::Lowercase=>self.input=self.input.to_lowercase(),
                    Transform::FilterContains=>{filtered=!self.input.contains(&value);}
                }
                if !bounded(&self.input){self.fail("Transform exceeded input limit".into(),now);return true;}
                format!("Local transform: {}{}",self.input,if filtered {" (filtered out)"}else{""})
            }
            Kind::BotStep{sample,fail_sample,..}=>{
                if fail_sample {self.fail("Simulated Bot Step error; no model call was made".into(),now);return true;}
                self.input=sample;
                format!("Simulated Bot Step output (0 model calls): {}",self.input)
            }
            Kind::Condition{contains}=>{
                route=if self.input.contains(&contains){Route::Yes}else{Route::No};
                format!("Condition: {route:?}")
            }
            Kind::Action{output,title}=>
                format!("Preview only: {output:?}: {title}. Real action requires fresh Accept. Nothing created. Sample payload: {}", self.input),
        };
        self.settle(Status::Success,detail,now);
        self.hops+=1;
        if filtered {self.finish_skipped("Test complete: sample filtered out");return true;}
        let next=outgoing(&self.definition,self.current).find(|e|e.route==route).map(|e|e.to);
        let Some(next)=next else {self.finish_skipped("Test complete: no action executed");return true;};
        if self.hops>=self.definition.hop_limit{
            self.done=true;self.summary="Hop limit: test stopped".into();return true;
        }
        self.current=next;self.node_started=now;
        if let Some(step)=self.steps.iter_mut().find(|s|s.id==next){
            step.status=Status::Running;
        }
        true
    }
    /// The host only needs a wake while the local test is active. Schedule the
    /// earlier of the next visual step and the global deadline, never a busy loop.
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        if self.done { return None; }
        let step = Duration::from_millis(150).saturating_sub(now.saturating_duration_since(self.node_started));
        let deadline = Duration::from_millis(self.definition.timeout_ms).saturating_sub(now.saturating_duration_since(self.started));
        Some(step.min(deadline).max(Duration::from_millis(1)))
    }
    pub fn stop(&mut self, now: Instant) {
        if !self.done {self.fail("Stopped by user".into(),now);}
    }
}
#[cfg(test)]
#[path = "canvas_workflow_tests.rs"]
mod tests;

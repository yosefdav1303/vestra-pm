//! Durable, manual workflow execution claim and local action receipt. No chat or Make fabrication.
use super::canvas_workflow::{self as graph, Action, Definition, Kind};
use super::canvas_workflow_export as export;
use std::time::Instant;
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
pub enum Phase { Running, Waiting, Publishing, Done, Error, Stopped, Rejected, Interrupted }
pub fn needs_recovery(db:&Connection,_ctx:&Context)->Result<bool,String>{
    Ok(!rows(db,true)?.is_empty())
}
pub fn recover_abandoned(db:&Connection,_ctx:&Context)->Result<usize,String>{
    if !table(db)?{return Ok(0)}
    vestra_core::immediate_write(db,|db|{
        let mut count=0;
        for mut run in rows(db,true)?{
            {
                let publishing=run.phase==Phase::Publishing;
                run.phase=Phase::Interrupted;run.pending=None;
                run.words=if publishing{"Approved file publication interrupted. Output may exist without a completed Make receipt; no replay.".into()}else{"Interrupted previous workflow. Unknown model usage stays unknown; no replay.".into()};
                save(db,&run)?;count+=1;
            }
        }
        Ok(count)
    })
}
impl Phase {pub fn active(self)->bool{matches!(self,Self::Running|Self::Waiting|Self::Publishing)}}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Called { Claimed, Answered, Failed }
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {pub node:u32,pub outcome:Called,pub usage:TokenUsage,#[serde(default)]pub request_digest:Option<String>}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {pub node:u32,pub output:Action,pub title:String,pub body:String,pub digest:String,
    #[serde(default,skip_serializing_if="Option::is_none")] pub file:Option<export::FileSpec>}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {pub node:u32,pub output:Action,pub spec:export::FileSpec,pub review_digest:String,pub claimed_at:i64}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileReceipt {pub spec:export::FileSpec,pub title:String,pub output_sha256:String,pub input_sha256:String,pub request_sha256:String,pub claimed_at:i64,pub committed_at:i64}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {pub node:u32,pub output:Action,pub id:i64,pub digest:String,
    #[serde(default,skip_serializing_if="Option::is_none")] pub file:Option<FileReceipt>}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub id:i64,pub canvas:i64,pub revision:i64,pub graph_digest:String,pub binding:Bind,
    pub root:String,pub session:String,pub deadline:u64,pub input_digest:String,
    pub phase:Phase,pub current:u32,pub words:String,pub attempt:Option<Attempt>,
    pub pending:Option<Preview>,pub receipt:Option<Receipt>,pub notice:Option<Preview>,
    #[serde(default,skip_serializing_if="Option::is_none")] pub publication:Option<Publication>,
}
const TABLE:&str="CREATE TABLE IF NOT EXISTS canvas_workflow_live_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    canvas INTEGER NOT NULL,
    root TEXT NOT NULL, session TEXT NOT NULL, phase TEXT NOT NULL, record TEXT NOT NULL
)";
const STALE:&str="Workflow changed, stopped or is no longer authorized. Run it again.";
fn err(e:impl std::fmt::Display)->String{e.to_string()}
pub fn digest(raw:&str)->String{crate::bots::skill_files::digest(raw)}
pub fn definition_digest(d:&Definition)->Result<String,String>{serde_json::to_string(d).map(|raw|digest(&raw)).map_err(err)}
fn hex(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn phase_word(phase:Phase)->&'static str{match phase{
    Phase::Running=>"running",Phase::Waiting=>"waiting",Phase::Publishing=>"publishing",Phase::Done=>"done",Phase::Error=>"error",
    Phase::Stopped=>"stopped",Phase::Rejected=>"rejected",Phase::Interrupted=>"interrupted",
}}
pub fn supported(d:&Definition)->Result<(),String>{
    graph::validate(d)?;
    if d.nodes.iter().filter(|n|matches!(&n.kind,Kind::BotStep{..})).count()!=1{
        return Err("A manual live workflow currently needs exactly one Bot Step.".into());
    }
    if d.nodes.iter().any(|n|matches!(&n.kind,Kind::Action{output:Action::Excel,..}))
        && d.nodes.iter().filter(|n|matches!(&n.kind,Kind::Action{..})).count()!=1{
        return Err("A bounded Excel workflow currently requires one Excel terminal only.".into());
    }
    Ok(())
}
pub fn loopback(base:&str)->bool{
    let Ok(url)=url::Url::parse(base) else{return false;};
    if !matches!(url.scheme(),"http"|"https")||!url.username().is_empty()||url.password().is_some()
        ||url.query().is_some()||url.fragment().is_some()||url.path()!="/"{return false;}
    match url.host(){
        Some(url::Host::Ipv4(ip))=>ip.is_loopback(),
        Some(url::Host::Ipv6(ip))=>ip.is_loopback(),
        Some(url::Host::Domain(_))=>false,
        _=>false,
    }
}
fn off_has(off:&str,item:&str)->bool{off.split(',').any(|s|s.trim()==item)}
fn owner(db:&Connection,bot:i64)->Result<(String,Option<i64>,String),String>{
    use rusqlite::OptionalExtension;
    db.query_row("SELECT name,project,coalesce(builtins_off,'') FROM bots WHERE id=?1 AND archived=0",[bot],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?.ok_or_else(||"Bot unavailable".into())
}
pub fn bot_choices(db:&Connection)->Result<Vec<(i64,String,Option<i64>)>,String>{
    let mut stmt=db.prepare("SELECT id,name,project FROM bots WHERE id>0 AND archived=0 ORDER BY id").map_err(err)?;
    stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)
}
/// Only the selected, approved, current, permission-free canonical managed SKILL.md is read.
/// No unapproved file, legacy fuzzy match, bot history, instruction profile or attachment.
pub fn skill_choices(db:&Connection,root:&Path,bot:i64)->Result<Vec<(String,String)>,String>{
    let (_,project,_)=owner(db,bot)?;
    let fleet=crate::bots::Fleet::default();
    let mut out=vec![];
    for skill in fleet.usable_skills(db,bot,project)?{
        let Some(v)=skill.in_force().filter(|v|v.approved)else{continue;};
        let Some((raw,digest))=fleet.approved_skill_markdown(db,bot,skill.id)?else{continue;};
        let Some(current)=crate::bots::skill_files::read_managed(root,bot,skill.id)?else{continue;};
        if current!=raw||crate::bots::skill_files::digest(&current)!=digest
           ||crate::bots::skill_files::managed_instructions(&raw).is_err(){continue;}
        if crate::bots::skill_permission::accepted(db,bot,skill.id,v.number,&digest)?.is_some(){continue;}
        out.push((format!("managed:{}:{}:{}",skill.id,v.number,digest),format!("{} · v{}",v.body.name,v.number)));
    }
    Ok(out)
}
pub fn binding_text(db:&Connection,root:&Path,bind:&Bind)->Result<String,String>{
    if bind.bot<=0||bind.skill<=0||bind.version<=0||!hex(&bind.skill_digest)||!hex(&bind.route_digest){return Err(STALE.into());}
    let (name,project,off)=owner(db,bind.bot)?;
    if (name,project,off)!=(bind.name.clone(),bind.project,bind.off.clone()){return Err(STALE.into());}
    if let Some(project)=bind.project{
        let live:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1 AND status!='archived')",[project],|r|r.get(0)).map_err(err)?;
        if !live{return Err(STALE.into());}
    }
    let model=&bind.model;
    if model.model.trim().is_empty()||model.model.len()>256{return Err(STALE.into());}
    if model.provider=="custom"&&model.via=="custom"{
        let Some(base)=model.base.as_deref().filter(|base|loopback(base))else{return Err(STALE.into());};
        for (key,expected) in [("provider.kind","ollama"),("provider.url",base),("provider.model",model.model.as_str())]{
            if vestra_core::read_setting(db,key)?.as_deref()!=Some(expected){return Err(STALE.into());}
        }
    }else if model.via!="key"||model.base.is_some()||!super::ai::MAKERS.iter().any(|m|m.id==model.provider){
        return Err("Live workflow requires an exact direct cloud API or explicitly configured loopback Ollama route.".into());
    }
    let fleet=crate::bots::Fleet::default();
    let skill=fleet.usable_skills(db,bind.bot,bind.project)?.into_iter().find(|s|s.id==bind.skill)
        .ok_or_else(||STALE.to_owned())?;
    if skill.in_force().filter(|v|v.approved).map(|v|v.number)!=Some(bind.version){return Err(STALE.into());}
    let (raw,digest)=fleet.approved_skill_markdown(db,bind.bot,bind.skill)?.ok_or_else(||STALE.to_owned())?;
    let current=crate::bots::skill_files::read_managed(root,bind.bot,bind.skill)?.ok_or_else(||STALE.to_owned())?;
    if current!=raw||digest!=bind.skill_digest||crate::bots::skill_files::digest(&current)!=digest
        ||crate::bots::skill_permission::accepted(db,bind.bot,bind.skill,bind.version,&digest)?.is_some(){return Err(STALE.into());}
    crate::bots::skill_files::managed_instructions(&raw)
}
pub fn bind_text_parts(db:&Connection,root:&Path,bot:i64,skill_ref:&str,model:ModelRef,route_digest:String)->Result<(Bind,String),String>{
    let mut refs=skill_ref.split(':');
    if refs.next()!=Some("managed"){return Err("Choose an exact active approved SKILL.md version.".into());}
    let skill=refs.next().and_then(|n|n.parse().ok()).ok_or("Choose an approved skill")?;
    let version=refs.next().and_then(|n|n.parse().ok()).ok_or("Choose an approved skill version")?;
    let skill_digest=refs.next().filter(|s|hex(s)).ok_or("Choose an exact skill digest")?.to_owned();
    if refs.next().is_some(){return Err("Invalid skill reference".into());}
    let(name,project,off)=owner(db,bot)?;
    let b=Bind{bot,name,project,off,skill,version,skill_digest,model,route_digest};
    let text=binding_text(db,root,&b)?;
    Ok((b,text))
}
fn graph_now(db:&Connection,r:&Run)->Result<Definition,String>{
    let g=graph::load(db,r.canvas)?;
    if g.revision!=r.revision||definition_digest(&g.definition)?!=r.graph_digest{return Err(STALE.into());}
    supported(&g.definition)?;
    Ok(g.definition)
}
pub(super) fn permits(d:&Definition,b:&Bind)->Result<(),String>{
    for n in &d.nodes{
        match &n.kind{
            Kind::BotStep{bot_id,skill,cloud_model,..} if *bot_id!=b.bot||skill!=&b.skill_ref()||cloud_model!=&b.model_ref()=>return Err(STALE.into()),
            Kind::Action{output:Action::Note|Action::Word|Action::Markdown|Action::Pptx|Action::Excel,..} if off_has(&b.off,"workspace")=>return Err("This bot's workspace ability is off.".into()),
            Kind::Action{output:Action::Notch,..} if off_has(&b.off,"reports")=>return Err("This bot's reports ability is off.".into()),
            _=>{}
        }
    }
    Ok(())
}
fn table(db:&Connection)->Result<bool,String>{
    db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='canvas_workflow_live_runs')",[],|r|r.get(0)).map_err(err)
}
fn parse(id:i64,canvas:i64,root:String,session:String,phase:String,raw:String)->Result<Run,String>{
    if raw.len()>128_000{return Err("Invalid workflow receipt".into());}
    let r:Run=serde_json::from_str(&raw).map_err(err)?;
    if r.id!=id||r.canvas!=canvas||r.root!=root||r.session!=session||phase_word(r.phase)!=phase{return Err("Invalid workflow receipt".into());}
    Ok(r)
}
pub fn get(db:&Connection,id:i64)->Result<Option<Run>,String>{
    use rusqlite::OptionalExtension;
    if !table(db)?{return Ok(None)}
    let row=db.query_row("SELECT id,canvas,root,session,phase,record FROM canvas_workflow_live_runs WHERE id=?1",[id],|r|
        Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional().map_err(err)?;
    row.map(|(id,c,root,s,phase,raw)|parse(id,c,root,s,phase,raw)).transpose()
}
fn rows(db:&Connection,only_active:bool)->Result<Vec<Run>,String>{
    if !table(db)?{return Ok(vec![])}
    let sql=if only_active{
        "SELECT id,canvas,root,session,phase,record FROM canvas_workflow_live_runs WHERE phase IN ('running','waiting','publishing') ORDER BY id DESC"
    }else{
        "SELECT id,canvas,root,session,phase,record FROM canvas_workflow_live_runs ORDER BY id DESC LIMIT 100"
    };
    let mut stmt=db.prepare(sql).map_err(err)?;
    let values=stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).map_err(err)?
        .collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
    values.into_iter().map(|(id,c,r,s,p,raw)|parse(id,c,r,s,p,raw)).collect()
}
fn save(db:&Connection,r:&Run)->Result<(),String>{
    let raw=serde_json::to_string(r).map_err(err)?;
    if raw.len()>128_000{return Err("Workflow receipt exceeds local limit".into());}
    let n=db.execute("UPDATE canvas_workflow_live_runs SET phase=?2,record=?3 WHERE id=?1 AND root=?4 AND session=?5",
        rusqlite::params![r.id,phase_word(r.phase),raw,r.root,r.session]).map_err(err)?;
    if n!=1{return Err(STALE.into());}
    Ok(())
}
fn same_context(r:&Run,ctx:&Context)->bool{r.root==ctx.root&&r.session==ctx.session}
fn held(r:&Run,ctx:&Context)->bool{same_context(r,ctx)&&ctx.now<r.deadline&&r.phase.active()}
fn recover_inner(db:&Connection,ctx:&Context)->Result<usize,String>{
    let mut n=0;
    for mut r in rows(db,true)?{
        if !held(&r,ctx){
            let publishing=r.phase==Phase::Publishing;
            r.phase=Phase::Interrupted;r.pending=None;r.words=if publishing{"Approved file publication interrupted. Output may exist without a completed Make receipt; no replay.".into()}else{"Interrupted. No action will be replayed.".into()};
            save(db,&r)?;n+=1;
        }
    }
    Ok(n)
}
pub fn recover(db:&Connection,ctx:&Context)->Result<usize,String>{
    if !table(db)?{return Ok(0)}
    vestra_core::immediate_write(db,|db|recover_inner(db,ctx))
}
pub fn active(db:&Connection,ctx:&Context)->Result<Option<Run>,String>{
    Ok(rows(db,true)?.into_iter().find(|r|held(r,ctx)))
}
pub fn latest(db:&Connection,ctx:&Context,canvas:i64)->Result<Option<Run>,String>{
    Ok(rows(db,false)?.into_iter().find(|r|r.root==ctx.root&&r.canvas==canvas))
}
pub fn start(db:&Connection,ctx:&Context,canvas:i64,revision:i64,d:&Definition,bind:&Bind,input:&str)->Result<Run,String>{
    vestra_core::immediate_write(db,|db|start_in_transaction(db,ctx,canvas,revision,d,bind,input))
}
/// Caller holds the IMMEDIATE transaction; an exact launch intent may share the
/// transaction with this durable Run birth without nested transactions.
pub(super) fn start_in_transaction(db:&Connection,ctx:&Context,canvas:i64,revision:i64,d:&Definition,bind:&Bind,input:&str)->Result<Run,String>{
    supported(d)?;
    if input.len()>graph::MAX_INPUT||input.trim().is_empty()||ctx.root.is_empty()||ctx.session.is_empty(){return Err("Enter the explicit current input.".into());}
        db.execute_batch(TABLE).map_err(err)?;
        recover_inner(db,ctx)?;
        if active(db,ctx)?.is_some(){return Err("Another live workflow is active. Stop it first.".into());}
        let saved=graph::load(db,canvas)?;
        if revision<=0||saved.revision!=revision||saved.definition!=*d{return Err("Save the exact workflow before running live.".into());}
        binding_text(db,Path::new(&ctx.root),bind)?;permits(d,bind)?;
        let current=graph::validate(d)?;
        let deadline=ctx.now.checked_add(d.timeout_ms).ok_or("Workflow deadline overflow")?;
        db.execute("INSERT INTO canvas_workflow_live_runs(canvas,root,session,phase,record) VALUES(?1,?2,?3,'running','')",
            rusqlite::params![canvas,ctx.root,ctx.session]).map_err(err)?;
        let r=Run{id:db.last_insert_rowid(),canvas,revision,graph_digest:definition_digest(d)?,binding:bind.clone(),root:ctx.root.clone(),session:ctx.session.clone(),deadline,input_digest:digest(input),
            phase:Phase::Running,current,words:"Live workflow started from explicit current input.".into(),attempt:None,pending:None,receipt:None,notice:None,publication:None};
        save(db,&r)?;Ok(r)
}

fn current(db:&Connection,ctx:&Context,id:i64,route:&str,expected:Phase)->Result<(Run,Definition),String>{
    let r=get(db,id)?.ok_or(STALE)?;
    if !held(&r,ctx)||r.phase!=expected||r.binding.route_digest!=route{return Err(STALE.into());}
    let graph=graph_now(db,&r)?;
    binding_text(db,Path::new(&ctx.root),&r.binding)?;permits(&graph,&r.binding)?;
    Ok((r,graph))
}
pub fn advance(db:&Connection,ctx:&Context,id:i64,from:u32,to:Option<u32>,route:&str)->Result<Run,String>{
    vestra_core::immediate_write(db,|db|{
        let(mut r,d)=current(db,ctx,id,route,Phase::Running)?;
        if r.current!=from{return Err(STALE.into());}
        let n=d.nodes.iter().find(|n|n.id==from).ok_or(STALE)?;
        if matches!(&n.kind,Kind::Action{..})||matches!(&n.kind,Kind::BotStep{..})&&!r.attempt.as_ref().is_some_and(|a|a.node==from&&a.outcome==Called::Answered){return Err(STALE.into());}
        if let Some(to)=to{
            if !d.edges.iter().any(|e|e.from==from&&e.to==to){return Err(STALE.into());}
            r.current=to;r.words=format!("Running node #{to}");
        }else{r.phase=Phase::Done;r.words="Workflow finished without an action.".into();}
        save(db,&r)?;Ok(r)
    })
}
#[cfg(test)]
pub fn claim(db:&Connection,ctx:&Context,id:i64,node:u32,route:&str)->Result<Run,String>{
    claim_exact(db,ctx,id,node,route,&digest("synthetic test request"))
}
pub fn claim_exact(db:&Connection,ctx:&Context,id:i64,node:u32,route:&str,request_digest:&str)->Result<Run,String>{
    if !hex(request_digest){return Err("Invalid reviewed request digest".into());}
    vestra_core::immediate_write(db,|db|{
        let(mut r,d)=current(db,ctx,id,route,Phase::Running)?;
        if r.current!=node||r.attempt.is_some()||!d.nodes.iter().any(|n|n.id==node&&matches!(&n.kind,Kind::BotStep{..})){return Err(STALE.into());}
        r.attempt=Some(Attempt{node,outcome:Called::Claimed,usage:TokenUsage::default(),request_digest:Some(request_digest.into())});r.words="Exact selected model request claimed. No retry.".into();
        save(db,&r)?;Ok(r)
    })
}
pub fn settle(db:&Connection,ctx:&Context,id:i64,node:u32,route:&str,usage:Option<TokenUsage>)->Result<Run,String>{
    vestra_core::immediate_write(db,|db|{
        let(mut r,_)=current(db,ctx,id,route,Phase::Running)?;
        if r.current!=node{return Err(STALE.into());}
        let a=r.attempt.as_mut().filter(|a|a.node==node&&a.outcome==Called::Claimed).ok_or(STALE)?;
        if let Some(usage)=usage{a.outcome=Called::Answered;a.usage=usage;r.words="Model answered.".into();}
        else{a.outcome=Called::Failed;r.phase=Phase::Error;r.words="Selected model failed. No fallback or downstream action.".into();}
        save(db,&r)?;Ok(r)
    })
}
fn preview_digest(r:&Run,p:&Preview)->Result<String,String>{
    let base=(r.id,r.canvas,r.revision,&r.graph_digest,&r.binding,&r.root,&r.session,&r.input_digest,r.attempt.as_ref().and_then(|a|a.request_digest.as_ref()),p.node,p.output,&p.title,&p.body);
    // Preserve old Note/Notch digests; file reviews additionally bind the exact
    // destination, source text and deterministic output checksum.
    if let Some(file)=&p.file{serde_json::to_string(&(base,file)).map(|raw|digest(&raw)).map_err(err)}
    else{serde_json::to_string(&base).map(|raw|digest(&raw)).map_err(err)}
}
pub fn propose(db:&Connection,ctx:&Context,id:i64,node:u32,route:&str,body:&str)->Result<Run,String>{
    if body.trim().is_empty()||body.len()>graph::MAX_INPUT{return Err("Local action output is empty or exceeds the review limit.".into());}
    vestra_core::immediate_write(db,|db|{
        let(mut r,d)=current(db,ctx,id,route,Phase::Running)?;
        if r.current!=node||r.receipt.is_some()||r.pending.is_some()||r.publication.is_some(){return Err(STALE.into());}
        let Some(Kind::Action{output,title})=d.nodes.iter().find(|n|n.id==node).map(|n|&n.kind)else{return Err(STALE.into());};
        if !matches!(output,Action::Note|Action::Notch|Action::Word|Action::Markdown|Action::Pptx|Action::Excel){return Err(STALE.into());}
        let title=title.trim();
        let file=if export::is_export(*output){Some(export::prepare(Path::new(&r.root),r.id,node,title,body,*output)?)}else{None};
        let mut p=Preview{node,output:*output,title:title.into(),body:body.into(),digest:String::new(),file};
        p.digest=preview_digest(&r,&p)?;
        r.phase=Phase::Waiting;r.pending=Some(p);r.words="Waiting for fresh Accept in Notch. Nothing created.".into();
        save(db,&r)?;Ok(r)
    })
}
pub fn decide(db:&Connection,ctx:&Context,id:i64,digest:&str,route:&str,yes:bool)->Result<Run,String>{
    if yes&&get(db,id)?.and_then(|r|r.pending).is_some_and(|p|export::is_export(p.output)){
        let started=Instant::now();
        claim_export(db,ctx,id,digest,route)?;
        return complete_export(db,ctx,id,digest,route,started);
    }
    vestra_core::immediate_write(db,|db|{
        let mut r=if yes{current(db,ctx,id,route,Phase::Waiting)?.0}else{
            let r=get(db,id)?.ok_or(STALE)?;if !same_context(&r,ctx)||r.phase!=Phase::Waiting{return Err(STALE.into());}r
        };
        let p=r.pending.clone().filter(|p|p.node==r.current&&p.digest==digest).ok_or(STALE)?;
        if preview_digest(&r,&p)?!=digest||r.receipt.is_some(){return Err(STALE.into());}
        if !yes{r.phase=Phase::Rejected;r.pending=None;r.words="Rejected. Nothing created.".into();save(db,&r)?;return Ok(r);}
        let output_id=match p.output{
            Action::Note=>vestra_core::create_note(db,p.title.clone(),"Inbox".into(),String::new(),p.body.clone(),None,r.binding.project)?.id,
            Action::Notch=>{r.notice=Some(p.clone());r.id},
            _=>return Err(STALE.into()),
        };
        r.receipt=Some(Receipt{node:p.node,output:p.output,id:output_id,digest:p.digest,file:None});
        r.phase=Phase::Done;r.pending=None;r.words="Exact approved local action completed once.".into();save(db,&r)?;Ok(r)
    })
}
/// Durable one-use claim, committed before any possible filesystem effect.
fn claim_export(db:&Connection,ctx:&Context,id:i64,digest:&str,route:&str)->Result<Run,String>{
    vestra_core::immediate_write(db,|db|{
        let(mut r,_)=current(db,ctx,id,route,Phase::Waiting)?;
        let p=r.pending.clone().filter(|p|p.node==r.current&&p.digest==digest&&export::is_export(p.output)).ok_or(STALE)?;
        let spec=p.file.clone().ok_or(STALE)?;
        if r.receipt.is_some()||r.publication.is_some()||preview_digest(&r,&p)?!=digest{return Err(STALE.into());}
        export::validate(&spec,r.id,p.node,&p.title,&p.body,p.output)?;
        if !r.attempt.as_ref().is_some_and(|a|a.outcome==Called::Answered&&a.request_digest.as_ref().is_some_and(|d|hex(d)))||!hex(&r.input_digest){return Err(STALE.into());}
        r.publication=Some(Publication{node:p.node,output:p.output,spec,review_digest:digest.into(),claimed_at:vestra_core::now_unix()});
        r.phase=Phase::Publishing;r.words="Accepted exact local file. Publication claimed once; no replay.".into();
        save(db,&r)?;Ok(r)
    })
}
fn claimed(r:&Run,p:&Preview,digest:&str)->Result<Publication,String>{
    let claim=r.publication.clone().ok_or(STALE)?;
    if r.phase!=Phase::Publishing||r.receipt.is_some()||p.node!=r.current||p.node!=claim.node||p.output!=claim.output||
       p.file.as_ref()!=Some(&claim.spec)||p.digest!=digest||claim.review_digest!=digest||preview_digest(r,p)?!=digest||
       !r.attempt.as_ref().is_some_and(|a|a.outcome==Called::Answered&&a.request_digest.as_ref().is_some_and(|d|hex(d)))||!hex(&r.input_digest){return Err(STALE.into());}
    export::validate(&claim.spec,r.id,p.node,&p.title,&p.body,p.output)?;
    Ok(claim)
}
/// Private construction: the Make writer can only get a token after an exact
/// current publishing claim and actual pinned local file verification.
pub(super) struct VerifiedClaimedExport<'a>{run:&'a Run,preview:&'a Preview,claim:&'a Publication,published:&'a export::Published}
impl<'a> VerifiedClaimedExport<'a>{
    pub(super) fn run(&self)->&Run{self.run}
    pub(super) fn preview(&self)->&Preview{self.preview}
    pub(super) fn claim(&self)->&Publication{self.claim}
    pub(super) fn output_sha256(&self)->&str{self.published.output_sha256()}
    pub(super) fn verify(&self,db:&Connection)->Result<(),String>{
        if get(db,self.run.id)?.as_ref()!=Some(self.run)||claimed(self.run,self.preview,&self.claim.review_digest)?!=*self.claim{return Err(STALE.into());}
        self.published.verify(Path::new(&self.run.root),&self.claim.spec)
    }
}
fn fresh_context(ctx:&Context,started:Instant)->Context{
    Context{now:ctx.now.saturating_add(started.elapsed().as_millis().min(u64::MAX as u128) as u64),..ctx.clone()}
}
/// Completion owns SQLite IMMEDIATE lock across this small bounded local
/// publication. Stop before this transaction changes phase and prevents any
/// file effect; an already accepted/committed output cannot be recalled.
/// Any failure after possible publication holds an orphan, never retries it.
fn complete_export(db:&Connection,ctx:&Context,id:i64,digest:&str,route:&str,started:Instant)->Result<Run,String>{
    let mut may_exist=false;
    // Keep the actual pinned file/directory handles alive through SQLite
    // COMMIT, not merely through the closure's ledger insert.
    let mut published_hold=None;
    let result=vestra_core::immediate_write(db,|db|{
        let (mut r,_)=current(db,&fresh_context(ctx,started),id,route,Phase::Publishing)?;
        let p=r.pending.clone().ok_or(STALE)?;
        let claim=claimed(&r,&p,digest)?;
        match export::publish(Path::new(&r.root),r.id,p.node,&p.title,&p.body,p.output,&claim.spec){
            Ok(file)=>{may_exist=true;published_hold=Some(file);},
            Err(e)=>{may_exist=e.may_exist;return Err(e.message);}
        }
        let published=published_hold.as_ref().ok_or(STALE)?;
        // Revalidate exact route/graph/managed skill and elapsed deadline even
        // after the deterministic local writer. A stale published file is held,
        // not silently turned into success or deleted by recovery.
        let (fresh,_)=current(db,&fresh_context(ctx,started),id,route,Phase::Publishing)?;
        if fresh!=r{return Err(STALE.into());}
        let token=VerifiedClaimedExport{run:&r,preview:&p,claim:&claim,published};
        let make_id=super::bot_make::index_workflow(db,&token)?;
        let request_sha256=r.attempt.as_ref().and_then(|a|a.request_digest.clone()).ok_or(STALE)?;
        let file=FileReceipt{spec:claim.spec.clone(),title:p.title.clone(),output_sha256:published.output_sha256().into(),
            input_sha256:r.input_digest.clone(),request_sha256,claimed_at:claim.claimed_at,committed_at:vestra_core::now_unix()};
        r.receipt=Some(Receipt{node:p.node,output:p.output,id:make_id,digest:p.digest,file:Some(file)});
        r.phase=Phase::Done;r.pending=None;r.words="Exact approved local workflow file saved in Make.".into();
        save(db,&r)?;Ok(r)
    });
    match result{
        Ok(r)=>Ok(r),
        Err(error)=>{
            // The preclaim was already durable. Never reconstruct a pending
            // approval, overwrite a destination, delete a possible orphan or
            // claim success when SQLite/filesystem outcome is uncertain.
            let text=if may_exist{"Workflow export outcome unconfirmed. File may exist; no automatic replay.".to_owned()}
                else{format!("Approved workflow file not written: {}",error.chars().take(180).collect::<String>())};
            let _=vestra_core::immediate_write(db,|db|{
                if let Some(mut r)=get(db,id)?.filter(|r|same_context(r,ctx)&&r.phase==Phase::Publishing&&r.publication.as_ref().is_some_and(|p|p.review_digest==digest)){
                    r.phase=if may_exist{Phase::Interrupted}else{Phase::Error};r.pending=None;r.words=text.clone();save(db,&r)?;
                }
                Ok(())
            });
            Err(text)
        }
    }
}
pub fn stop(db:&Connection,ctx:&Context,id:i64,reason:&str)->Result<Run,String>{
    vestra_core::immediate_write(db,|db|{
        let mut r=get(db,id)?.ok_or(STALE)?;
        if !same_context(&r,ctx)||!r.phase.active(){return Err(STALE.into());}
        let publishing=r.phase==Phase::Publishing;
        r.phase=if publishing{Phase::Interrupted}else{Phase::Stopped};r.pending=None;r.words=if publishing{"Stopped after approval claim. Possible local output must not be replayed.".into()}else{reason.chars().take(200).collect()};
        if r.attempt.as_ref().is_some_and(|a|a.outcome==Called::Claimed){r.words.push_str(" A claimed request may still settle; usage unknown.");}
        save(db,&r)?;Ok(r)
    })
}
pub fn notices(db:&Connection,ctx:&Context)->Result<Vec<Run>,String>{
    Ok(rows(db,false)?.into_iter().filter(|r|same_context(r,ctx)&&r.phase==Phase::Done&&r.notice.is_some()&&r.receipt.as_ref().is_some_and(|rc|rc.output==Action::Notch&&rc.id==r.id)).collect())
}
pub fn close_notice(db:&Connection,ctx:&Context,id:i64)->Result<(),String>{
    vestra_core::immediate_write(db,|db|{
        let mut r=get(db,id)?.ok_or(STALE)?;
        if !same_context(&r,ctx)||r.phase!=Phase::Done||r.notice.is_none(){return Err(STALE.into());}
        r.notice=None;save(db,&r)
    })
}
#[cfg(test)]
#[path="canvas_workflow_live_tests.rs"]
mod tests;


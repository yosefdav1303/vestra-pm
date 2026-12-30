//! Dedicated local opt-in trigger authority. No legacy job, model, report or file read.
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
use rusqlite::{params,OptionalExtension};
const TTL:u64=10*60_000;
const HOUR:u64=60*60_000;
const MAX_CONFIGS:u64=16;
const MAX_FILES:usize=32;
const SCHEMA:&str="CREATE TABLE IF NOT EXISTS canvas_workflow_trigger_configs(
 id INTEGER PRIMARY KEY AUTOINCREMENT, canvas INTEGER NOT NULL UNIQUE, root TEXT NOT NULL,
 epoch INTEGER NOT NULL, enabled INTEGER NOT NULL, record TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS canvas_workflow_trigger_batches(
 config INTEGER PRIMARY KEY, record TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS canvas_workflow_launch_intents(
 id INTEGER PRIMARY KEY AUTOINCREMENT, config INTEGER NOT NULL, epoch INTEGER NOT NULL,
 root TEXT NOT NULL, session TEXT NOT NULL, source_key TEXT NOT NULL, phase TEXT NOT NULL,
 created INTEGER NOT NULL, record TEXT NOT NULL, UNIQUE(config,epoch,source_key)
);
CREATE INDEX IF NOT EXISTS canvas_workflow_launch_config ON canvas_workflow_launch_intents(config,created);
CREATE TABLE IF NOT EXISTS canvas_workflow_trigger_holds(
 id INTEGER PRIMARY KEY AUTOINCREMENT, config INTEGER NOT NULL, source TEXT NOT NULL,
 at INTEGER NOT NULL, reason TEXT NOT NULL, payload TEXT NOT NULL
)";
const STALE:&str="Workflow trigger scope or launch changed. Review and enable again.";
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn checked_json<T:Serialize>(value:&T)->Result<String,String>{let raw=serde_json::to_string(value).map_err(err)?;if raw.len()>128_000{return Err("Workflow trigger record exceeds limit".into());}Ok(raw)}
fn from_json<T:serde::de::DeserializeOwned>(raw:String)->Result<T,String>{if raw.len()>128_000{return Err("Invalid workflow trigger record".into());}serde_json::from_str(&raw).map_err(err)}
fn digest<T:Serialize>(value:&T)->Result<String,String>{Ok(live::digest(&checked_json(value)?))}
fn table(db:&Connection,name:&str)->Result<bool,String>{db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",[name],|r|r.get(0)).map_err(err)}
fn phase_word(p:Phase)->&'static str{match p{Phase::Pending=>"pending",Phase::Consumed=>"consumed",Phase::Rejected=>"rejected",Phase::Held=>"held",Phase::Expired=>"expired"}}
fn off(bind:&live::Bind,id:&str)->bool{bind.off.split(',').any(|word|word.trim()==id)}
fn context_matches(ctx:&live::Context,root:&str)->bool{!ctx.root.is_empty()&&!ctx.session.is_empty()&&ctx.root==root}
pub fn folder_value(path:&str)->Result<String,String>{
    let path=std::path::Path::new(path.trim());if !path.is_absolute(){return Err("Choose a folder with its full path.".into());}
    let path=path.canonicalize().map_err(|_|"The chosen folder could not be read.")?;
    if !path.is_dir(){return Err("Choose an existing folder.".into());}
    path.to_str().map(str::to_owned).ok_or("Invalid folder path".into())
}
fn valid_mode(mode:&Mode,definition:&graph::Definition)->Result<(),String>{
    let source=definition.nodes.iter().find_map(|node|match &node.kind{graph::Kind::Trigger{source,pattern}=>Some((*source,pattern)),_=>None}).ok_or("Missing trigger")?;
    match mode{
        Mode::Every{minutes} if source.0==graph::Trigger::Schedule&&(30..=1440).contains(minutes)=>Ok(()),
        Mode::Daily{minute} if source.0==graph::Trigger::Schedule&&*minute<1440=>Ok(()),
        Mode::File{folder,extension,hourly} if source.0==graph::Trigger::File&&(1..=24).contains(hourly)
            && extension==source.1&&extension.starts_with('.')&&extension.len()>1&&extension.len()<=17&&extension[1..].bytes().all(|b|b.is_ascii_alphanumeric())=>{
                if folder_value(folder)?==*folder{Ok(())}else{Err("Review the current canonical folder before enabling.".into())}
            }
        _=>Err("Match the saved trigger: interval 30–1440 minutes, daily time, or a simple extension such as .xlsx and hourly limit 1–24.".into())
    }
}
pub(super) fn same_scope(a:&live::Bind,b:&live::Bind)->bool{let mut a=a.clone();a.route_digest=b.route_digest.clone();a==*b}
fn validate_spec(db:&Connection,ctx:&live::Context,s:&Spec)->Result<graph::Definition,String>{
    if !context_matches(ctx,&s.root)||s.revision<=0||off(&s.binding,"schedules")||matches!(&s.mode,Mode::File{..})&&off(&s.binding,"workspace"){return Err(STALE.into());}
    let current=graph::load(db,s.canvas)?;
    if current.revision!=s.revision||live::definition_digest(&current.definition)?!=s.graph_digest{return Err(STALE.into());}
    live::supported(&current.definition)?;
    live::binding_text(db,std::path::Path::new(&s.root),&s.binding)?;
    live::permits(&current.definition,&s.binding)?;
    valid_mode(&s.mode,&current.definition)?;
    Ok(current.definition)
}
pub(super) fn validate_review(db:&Connection,ctx:&live::Context,s:&Spec)->Result<(),String>{validate_spec(db,ctx,s).map(drop)}
fn read_configs(db:&Connection)->Result<Vec<Config>,String>{
    if !table(db,"canvas_workflow_trigger_configs")?{return Ok(vec![]);}
    let mut stmt=db.prepare("SELECT id,canvas,root,epoch,enabled,record FROM canvas_workflow_trigger_configs ORDER BY id").map_err(err)?;
    let rows=stmt.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,bool>(4)?,r.get::<_,String>(5)?))).map_err(err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
    rows.into_iter().map(|(id,canvas,root,epoch,enabled,raw)|{
        let c:Config=from_json(raw)?;
        if (c.id,c.spec.canvas,&c.spec.root,c.epoch,c.enabled)!=(id,canvas,&root,epoch,enabled)||id<=0||epoch<=0{return Err("Invalid trigger config".into());}Ok(c)
    }).collect()
}
pub fn config(db:&Connection,canvas:i64)->Result<Option<Config>,String>{Ok(read_configs(db)?.into_iter().find(|c|c.spec.canvas==canvas))}
fn cfg_id(db:&Connection,id:i64)->Result<Option<Config>,String>{Ok(read_configs(db)?.into_iter().find(|c|c.id==id))}
/// Unique watcher identity for the saved config incarnation. Re-enabling the
/// identical folder still restarts its OS watcher; stale queued events can never
/// be assigned to the next epoch.
pub fn watch_id(c:&Config)->Result<i64,String>{
    if !(1..=i64::from(i32::MAX)).contains(&c.id)||!(1..=i64::from(u32::MAX)).contains(&c.epoch){return Err("Workflow watcher identity limit".into());}
    Ok((c.id<<32)|c.epoch)
}
fn cfg_watch(db:&Connection,watch:i64)->Result<Option<Config>,String>{
    Ok(read_configs(db)?.into_iter().find(|c|watch_id(c).ok()==Some(watch)))
}
fn save_config(db:&Connection,c:&Config)->Result<(),String>{
    let n=db.execute("UPDATE canvas_workflow_trigger_configs SET root=?2,epoch=?3,enabled=?4,record=?5 WHERE id=?1",params![c.id,c.spec.root,c.epoch,c.enabled,checked_json(c)?]).map_err(err)?;
    if n!=1{return Err(STALE.into());}Ok(())
}
fn archive<T:Serialize>(db:&Connection,id:i64,source:&str,now:u64,why:&str,value:&T)->Result<(),String>{
    db.execute("INSERT INTO canvas_workflow_trigger_holds(config,source,at,reason,payload) VALUES(?1,?2,?3,?4,?5)",params![id,source,now,why,checked_json(value)?]).map_err(err)?;
    Ok(())
}
pub fn latest_hold(db:&Connection,canvas:i64)->Result<Option<String>,String>{
    let Some(c)=config(db,canvas)?else{return Ok(None);};
    db.query_row("SELECT reason FROM canvas_workflow_trigger_holds WHERE config=?1 ORDER BY id DESC LIMIT 1",[c.id],|r|r.get(0)).optional().map_err(err)
}
fn period(mode:&Mode,armed:u64,now:u64)->Option<String>{
    let now=chrono::DateTime::from_timestamp_millis(i64::try_from(now).ok()?)?.with_timezone(&chrono::Local);
    match mode{
        Mode::Every{minutes}=>crate::bots::workflow_period(Some(*minutes),None,armed,now),
        Mode::Daily{minute}=>crate::bots::workflow_period(None,Some(*minute),armed,now),
        Mode::File{..}=>None,
    }
}
pub fn arm(db:&Connection,ctx:&live::Context,canvas:i64,revision:i64,d:&graph::Definition,bind:&live::Bind,mode:Mode,now:u64)->Result<Config,String>{
    let spec=Spec{root:ctx.root.clone(),canvas,revision,graph_digest:live::definition_digest(d)?,binding:bind.clone(),mode};
    vestra_core::immediate_write(db,|db|{
        db.execute_batch(SCHEMA).map_err(err)?;
        validate_spec(db,ctx,&spec)?;
        let prior=config(db,canvas)?;
        if prior.as_ref().is_none_or(|c|!c.enabled){
            let count:u64=db.query_row("SELECT count(*) FROM canvas_workflow_trigger_configs WHERE enabled=1",[],|r|r.get(0)).map_err(err)?;
            if count>=MAX_CONFIGS{return Err("Pause a workflow trigger before enabling another.".into());}
        }
        let (id,epoch)=if let Some(prior)=prior{
            hold_pending(db,prior.id,now,"Previous trigger authority replaced by explicit enable.")?;
            archive(db,prior.id,"config",now,"Replaced previous trigger authority",&prior)?;
            (prior.id,prior.epoch.checked_add(1).ok_or("Trigger epoch limit")?)
        }else{
            db.execute("INSERT INTO canvas_workflow_trigger_configs(canvas,root,epoch,enabled,record) VALUES(?1,?2,1,1,'')",params![canvas,spec.root]).map_err(err)?;
            (db.last_insert_rowid(),1)
        };
        // A past daily slot is never caught up on fresh enable; an interval anchors now.
        let last_period=period(&spec.mode,now,now);
        let c=Config{id,epoch,enabled:true,armed:now,last_period,spec};
        watch_id(&c)?;save_config(db,&c)?;Ok(c)
    })
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch{config:i64,epoch:i64,session:String,first:u64,last:u64,files:Vec<String>,overflow:bool}
fn batch(db:&Connection,id:i64)->Result<Option<Batch>,String>{
    if !table(db,"canvas_workflow_trigger_batches")?{return Ok(None);}
    let raw:Option<String>=db.query_row("SELECT record FROM canvas_workflow_trigger_batches WHERE config=?1",[id],|r|r.get(0)).optional().map_err(err)?;
    let value:Option<Batch>=raw.map(from_json).transpose()?;
    if value.as_ref().is_some_and(|b|b.config!=id||b.files.is_empty()||b.files.len()>MAX_FILES||b.last<b.first){return Err("Invalid pending workflow batch".into());}Ok(value)
}
fn clear_batch(db:&Connection,id:i64)->Result<(),String>{db.execute("DELETE FROM canvas_workflow_trigger_batches WHERE config=?1",[id]).map_err(err)?;Ok(())}
fn hold_batch(db:&Connection,id:i64,now:u64,why:&str)->Result<(),String>{
    if let Some(b)=batch(db,id)?{archive(db,id,"batch",now,why,&b)?;clear_batch(db,id)?;}Ok(())
}
fn normal_name(name:&str)->bool{
    !name.is_empty()&&name.len()<=255&&!name.chars().any(char::is_control)&&!name.contains(['/', '\\',':'])
        && matches!(std::path::Path::new(name).components().collect::<Vec<_>>().as_slice(),[std::path::Component::Normal(_)])
}
pub fn observe(db:&Connection,ctx:&live::Context,e:&FileEvent,now:u64)->Result<bool,String>{
    if !normal_name(&e.name)||cfg_watch(db,e.job)?.is_none(){return Ok(false);}
    vestra_core::immediate_write(db,|db|{
        let Some(c)=cfg_watch(db,e.job)?.filter(|c|c.enabled&&context_matches(ctx,&c.spec.root))else{return Ok(false);};
        if validate_spec(db,ctx,&c.spec).is_err(){disable_inner(db,c,now,"Trigger scope changed. Review and enable again.")?;return Ok(false);}
        let Mode::File{extension,..}=&c.spec.mode else{return Ok(false);};
        let filter=crate::bots::events::Filter{extensions:vec![extension.clone()],..Default::default()};
        if !crate::bots::events::matches(&filter,&e.name,None){return Ok(false);}
        let mut previous=batch(db,c.id)?;
        if previous.as_ref().is_some_and(|b|b.epoch!=c.epoch||b.session!=ctx.session){
            hold_batch(db,c.id,now,"Old session/binding batch held; no replay.")?;previous=None;
        }
        let mut b=previous.unwrap_or(Batch{config:c.id,epoch:c.epoch,session:ctx.session.clone(),first:now,last:now,files:vec![],overflow:false});
        b.last=b.last.max(now);
        if !b.files.contains(&e.name){if b.files.len()<MAX_FILES{b.files.push(e.name.clone());}else{b.overflow=true;}}
        db.execute("INSERT INTO canvas_workflow_trigger_batches(config,record) VALUES(?1,?2) ON CONFLICT(config) DO UPDATE SET record=excluded.record",params![c.id,checked_json(&b)?]).map_err(err)?;
        Ok(true)
    })
}
fn parse_launch(id:i64,config:i64,epoch:i64,root:String,session:String,key:String,phase:String,created:u64,raw:String)->Result<Launch,String>{
    let r:Launch=from_json(raw)?;
    if (r.id,r.config,r.epoch,&r.root,&r.session,&r.source_key,phase_word(r.phase),r.created)!=(id,config,epoch,&root,&session,&key,phase.as_str(),created)
       || r.digest!=launch_digest(&r)?{return Err("Invalid workflow launch receipt".into());}Ok(r)
}
fn launch_digest(r:&Launch)->Result<String,String>{digest(&(r.id,r.config,r.epoch,&r.root,&r.session,&r.source_key,&r.files,&r.period,r.created,r.expires,&r.spec))}
pub fn get(db:&Connection,id:i64)->Result<Option<Launch>,String>{
    if !table(db,"canvas_workflow_launch_intents")?{return Ok(None);}
    let row=db.query_row("SELECT id,config,epoch,root,session,source_key,phase,created,record FROM canvas_workflow_launch_intents WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?))).optional().map_err(err)?;
    row.map(|(id,c,e,root,s,k,p,t,raw)|parse_launch(id,c,e,root,s,k,p,t,raw)).transpose()
}
fn launches_pending(db:&Connection)->Result<Vec<Launch>,String>{
    if !table(db,"canvas_workflow_launch_intents")?{return Ok(vec![]);}
    let mut stmt=db.prepare("SELECT id,config,epoch,root,session,source_key,phase,created,record FROM canvas_workflow_launch_intents WHERE phase='pending' ORDER BY id").map_err(err)?;
    let rows=stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?))).map_err(err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
    rows.into_iter().map(|(id,c,e,root,s,k,p,t,raw)|parse_launch(id,c,e,root,s,k,p,t,raw)).collect()
}
fn save_launch(db:&Connection,r:&Launch)->Result<(),String>{
    let n=db.execute("UPDATE canvas_workflow_launch_intents SET phase=?2,record=?3 WHERE id=?1",params![r.id,phase_word(r.phase),checked_json(r)?]).map_err(err)?;
    if n!=1{return Err(STALE.into());}Ok(())
}
fn hold_launch(db:&Connection,mut r:Launch,now:u64,phase:Phase,reason:&str)->Result<(),String>{
    archive(db,r.config,"launch",now,reason,&r)?;
    r.phase=phase;r.words=reason.into();save_launch(db,&r)
}
fn hold_pending(db:&Connection,id:i64,now:u64,why:&str)->Result<(),String>{
    for r in launches_pending(db)?.into_iter().filter(|r|r.config==id){hold_launch(db,r,now,Phase::Held,why)?;}
    hold_batch(db,id,now,why)
}
fn disable_inner(db:&Connection,mut c:Config,now:u64,why:&str)->Result<(),String>{
    archive(db,c.id,"config",now,why,&c)?;
    hold_pending(db,c.id,now,why)?;
    c.enabled=false;save_config(db,&c)
}
pub fn disable(db:&Connection,ctx:&live::Context,id:i64,now:u64)->Result<(),String>{
    vestra_core::immediate_write(db,|db|{
        let c=cfg_id(db,id)?.filter(|c|context_matches(ctx,&c.spec.root)).ok_or(STALE)?;
        disable_inner(db,c,now,"Paused by user. Future enable starts with new events/periods.")
    })
}
pub fn watch_failed(db:&Connection,ctx:&live::Context,id:i64,now:u64)->Result<bool,String>{
    vestra_core::immediate_write(db,|db|{
        let Some(c)=cfg_watch(db,id)?.filter(|c|c.enabled&&context_matches(ctx,&c.spec.root))else{return Ok(false);};
        disable_inner(db,c,now,"The folder watcher could not start. Review the folder and enable again.")?;Ok(true)
    })
}
pub fn watch_overflow(db:&Connection,ctx:&live::Context,id:i64,now:u64)->Result<bool,String>{
    vestra_core::immediate_write(db,|db|{
        let Some(c)=cfg_watch(db,id)?.filter(|c|c.enabled&&context_matches(ctx,&c.spec.root))else{return Ok(false);};
        disable_inner(db,c,now,"Folder event burst exceeded local queue limit; trigger held. Review and enable again.")?;Ok(true)
    })
}
pub fn hold_copied(db:&Connection,now:u64)->Result<usize,String>{
    // Caller owns the freshly verified destination's IMMEDIATE backup transaction.
    let mut count=0;
    for c in read_configs(db)?{
        if c.enabled||batch(db,c.id)?.is_some()||launches_pending(db)?.iter().any(|r|r.config==c.id){
            disable_inner(db,c,now,"Copied workflow trigger held. Review and enable in the new workspace.")?;count+=1;
        }
    }
    Ok(count)
}
fn local_pending_context(r:&Launch,ctx:&live::Context,now:u64)->bool{r.phase==Phase::Pending&&context_matches(ctx,&r.root)&&r.session==ctx.session&&now<r.expires}
fn offer(db:&Connection,c:&Config,ctx:&live::Context,files:Vec<String>,period:Option<String>,key:String,now:u64)->Result<bool,String>{
    // Existing waiting launch is not silently replaced or stacked.
    if launches_pending(db)?.iter().any(|p|p.config==c.id){
        archive(db,c.id,"source",now,"Earlier launch is waiting. This new event/period is held.",&(files,period,key))?;return Ok(false);
    }
    if let Mode::File{hourly,..}=c.spec.mode{
        let n:u64=db.query_row("SELECT count(*) FROM canvas_workflow_launch_intents WHERE config=?1 AND created>?2",params![c.id,now.saturating_sub(HOUR)],|r|r.get(0)).map_err(err)?;
        if n>=u64::from(hourly){archive(db,c.id,"source",now,"Hourly local launch limit reached.",&(files,period,key))?;return Ok(false);}
    }
    let added=db.execute("INSERT INTO canvas_workflow_launch_intents(config,epoch,root,session,source_key,phase,created,record) VALUES(?1,?2,?3,?4,?5,'pending',?6,'') ON CONFLICT(config,epoch,source_key) DO NOTHING",params![c.id,c.epoch,ctx.root,ctx.session,key,now]).map_err(err)?;
    if added!=1{return Ok(false);}
    let mut r=Launch{id:db.last_insert_rowid(),config:c.id,epoch:c.epoch,root:ctx.root.clone(),session:ctx.session.clone(),source_key:key,files,period,created:now,expires:now.saturating_add(TTL),phase:Phase::Pending,spec:c.spec.clone(),digest:String::new(),run:None,words:"Local workflow ready for fresh input and review. No model called.".into()};
    r.digest=launch_digest(&r)?;save_launch(db,&r)?;Ok(true)
}
#[cfg(test)]
pub fn stage_due(db:&Connection,ctx:&live::Context,now:u64)->Result<usize,String>{stage_due_at(db,ctx,now,now)}
pub fn stage_due_at(db:&Connection,ctx:&live::Context,event_now:u64,now:u64)->Result<usize,String>{
    if !table(db,"canvas_workflow_trigger_configs")?{return Ok(0);}
    vestra_core::immediate_write(db,|db|{
        for r in launches_pending(db)?{
            if !local_pending_context(&r,ctx,now){
                let phase=if context_matches(ctx,&r.root)&&r.session==ctx.session&&now>=r.expires{Phase::Expired}else{Phase::Held};
                hold_launch(db,r,now,phase,"Previous launch held or expired. No model call or replay.")?;
            }
        }
        let mut count=0;
        for mut c in read_configs(db)?.into_iter().filter(|c|c.enabled){
            if validate_spec(db,ctx,&c.spec).is_err(){disable_inner(db,c,now,"Trigger binding, permission, source or root changed. Review and enable again.")?;continue;}
            match &c.spec.mode{
                Mode::File{..}=>{
                    let Some(b)=batch(db,c.id)?else{continue;};
                    if b.epoch!=c.epoch||b.session!=ctx.session{hold_batch(db,c.id,now,"Old file batch held after restart or config change.")?;continue;}
                    if event_now<crate::bots::events::debounce_at(b.first,b.last){continue;}
                    if b.overflow{hold_batch(db,c.id,now,"Batch exceeds 32 matched basenames; held without a model call.")?;continue;}
                    // Actual persisted batch read/validated in this same IMMEDIATE transaction.
                    let key=digest(&(c.id,c.epoch,&c.spec,&b.session,b.first,b.last,&b.files))?;
                    if offer(db,&c,ctx,b.files,None,key,now)?{count+=1;}
                    clear_batch(db,c.id)?;
                }
                _=>{
                    let Some(key)=period(&c.spec.mode,c.armed,now)else{continue;};
                    if c.last_period.as_ref().is_some_and(|old|old>=&key){continue;}
                    let source=digest(&(c.id,c.epoch,&c.spec,&key))?;
                    if offer(db,&c,ctx,vec![],Some(key.clone()),source,now)?{count+=1;}
                    c.last_period=Some(key);save_config(db,&c)?;
                }
            }
        }
        Ok(count)
    })
}
pub fn pending(db:&Connection,ctx:&live::Context,now:u64)->Result<Vec<Launch>,String>{
    let configs=read_configs(db)?;
    Ok(launches_pending(db)?.into_iter().filter(|r|local_pending_context(r,ctx,now)&&configs.iter().any(|c|c.id==r.config&&c.enabled&&c.epoch==r.epoch&&c.spec==r.spec)).collect())
}
pub fn inspect(db:&Connection,ctx:&live::Context,reference:&LaunchRef,now:u64)->Result<Launch,String>{
    let r=get(db,reference.id)?.filter(|r|local_pending_context(r,ctx,now)&&r.digest==reference.digest).ok_or(STALE)?;
    let c=cfg_id(db,r.config)?.filter(|c|c.enabled&&c.epoch==r.epoch&&c.spec==r.spec).ok_or(STALE)?;
    validate_spec(db,ctx,&c.spec)?;Ok(r)
}
pub fn reject(db:&Connection,ctx:&live::Context,reference:&LaunchRef,now:u64)->Result<(),String>{
    vestra_core::immediate_write(db,|db|{
        let mut r=get(db,reference.id)?.filter(|r|local_pending_context(r,ctx,now)&&r.digest==reference.digest).ok_or(STALE)?;
        r.phase=Phase::Rejected;r.words="Launch dismissed. No model called.".into();save_launch(db,&r)
    })
}
pub fn consume(db:&Connection,ctx:&live::Context,reference:&LaunchRef,d:&graph::Definition,bind:&live::Bind,input:&str,now:u64)->Result<live::Run,String>{
    vestra_core::immediate_write(db,|db|{
        let mut r=inspect(db,ctx,reference,now)?;
        if !same_scope(&r.spec.binding,bind)||live::definition_digest(d)?!=r.spec.graph_digest{return Err(STALE.into());}
        // The launch source is never copied into current model input. Fresh exact
        // reviewed input and current model binding come only from the main Workflow UI.
        let created=live::start_in_transaction(db,ctx,r.spec.canvas,r.spec.revision,d,bind,input)?;
        r.phase=Phase::Consumed;r.run=Some(created.id);r.words="Fresh explicit Workflow Start consumed this launch once.".into();
        save_launch(db,&r)?;Ok(created)
    })
}
/// Read-only planning for desktop idle work; only active configs need bounded wakes.
pub fn has_work(db:&Connection)->Result<bool,String>{Ok(read_configs(db)?.iter().any(|c|c.enabled)||!launches_pending(db)?.is_empty())}
pub fn watches(db:&Connection,ctx:&live::Context)->Result<Vec<crate::bots::events::Watch>,String>{
    Ok(read_configs(db)?.into_iter().filter(|c|c.enabled&&context_matches(ctx,&c.spec.root)&&validate_spec(db,ctx,&c.spec).is_ok()).filter_map(|c|if let Mode::File{folder,extension,hourly}=&c.spec.mode{
        Some(crate::bots::events::Watch{job:watch_id(&c).ok()?,folder:folder.clone(),filter:crate::bots::events::Filter{extensions:vec![extension.clone()],..Default::default()},hourly:Some(*hourly),budget:None})
    }else{None}).collect())
}
pub fn next_wake_at(db:&Connection,event_now:u64,now:u64)->Result<Option<u64>,String>{
    let mut next=None;
    for c in read_configs(db)?.into_iter().filter(|c|c.enabled){
        if let Some(b)=batch(db,c.id)?{
            let wake=crate::bots::events::debounce_at(b.first,b.last).saturating_sub(event_now).max(1);
            next=Some(next.map_or(wake,|old:u64|old.min(wake)));
        }
        if !matches!(c.spec.mode,Mode::File{..}){next=Some(next.map_or(15_000,|old:u64|old.min(15_000)));}
    }
    for r in launches_pending(db)?{let wake=r.expires.saturating_sub(now).max(1);next=Some(next.map_or(wake,|old:u64|old.min(wake)));}
    Ok(next)
}
pub fn need_tick_at(db:&Connection,ctx:&live::Context,event_now:u64,now:u64)->Result<bool,String>{
    if launches_pending(db)?.iter().any(|r|!local_pending_context(r,ctx,now)){return Ok(true);}
    for c in read_configs(db)?.into_iter().filter(|c|c.enabled){
        if validate_spec(db,ctx,&c.spec).is_err(){return Ok(true);}
        if let Some(b)=batch(db,c.id)?{if b.epoch!=c.epoch||b.session!=ctx.session||event_now>=crate::bots::events::debounce_at(b.first,b.last){return Ok(true);}}
        if period(&c.spec.mode,c.armed,now).is_some_and(|key|c.last_period.as_ref().is_none_or(|old|old<&key)){return Ok(true);}
    }
    Ok(false)
}
#[cfg(test)]
#[path="canvas_workflow_trigger_tests.rs"]
mod tests;

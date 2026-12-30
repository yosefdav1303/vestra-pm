//! Host-only bounded group workspace creation. A model can propose data, but
//! only a fresh native Accept can commit one exact local item and its receipt.
use super::{model::{Job,Room},rootpin,prepare,save,same_root,advance,KEY};
use std::path::Path;
use crate::{App,i18n::t};
use rusqlite::{Connection,TransactionBehavior,params};
use serde::{Deserialize,Serialize};

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub(super) enum Request{
    CreateTask{title:String},
    CreateNote{title:String,body:String},
}
impl Request{
    pub fn title(&self)->&str{match self{Self::CreateTask{title}|Self::CreateNote{title,..}=>title}}
    pub fn body(&self)->Option<&str>{match self{Self::CreateNote{body,..}=>Some(body),_=>None}}
    pub fn kind(&self)->&'static str{match self{Self::CreateTask{..}=>"Create task",Self::CreateNote{..}=>"Create note"}}
    fn valid(&self)->bool{
        let title=self.title();
        !title.is_empty()&&title.trim()==title&&title.chars().count()<=256&&title.len()<=1024&&
        !title.chars().any(char::is_control)&&self.body().is_none_or(|body|
            !body.trim().is_empty()&&body.len()<=12_000&&body.chars().all(|c|!c.is_control()||matches!(c,'\n'|'\r'|'\t')))
    }
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectPin{pub id:i64,pub name:String,pub updated:i64,pub status:String}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScopePin{pub project:Option<ProjectPin>,pub digest:String}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum State {Pending,Accepted{id:i64,at:i64},Rejected,Stopped,Interrupted,Stale}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OriginPin{pub root:String,pub room:String}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReceiptPin{pub digest:String,pub item_created:i64}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Action{
    pub job:u64,pub request:Request,pub scope:ScopePin,pub fingerprint:String,pub state:State,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub origin:Option<OriginPin>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub receipt:Option<ReceiptPin>,
}
fn digest<T:Serialize>(value:&T)->Option<String>{serde_json::to_string(value).ok().map(|raw|crate::bots::skill_files::digest(&raw))}
fn hex(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn legacy_fingerprint(job:&Job,request:&Request,scope:&ScopePin)->Option<String>{
    digest(&(job.id,&job.to,&job.chain,&job.stamp,&job.model,&job.task,request,scope))
}
fn fingerprint(job:&Job,request:&Request,scope:&ScopePin,origin:&OriginPin)->Option<String>{
    digest(&("vestra-group-action-v2",job.id,&job.to,&job.chain,&job.stamp,&job.model,&job.task,request,scope,origin))
}
fn receipt_digest(action:&Action,id:i64,at:i64,item_created:i64)->Option<String>{
    digest(&("vestra-group-receipt-v1",&action.origin,&action.fingerprint,action.request.kind(),id,at,item_created))
}
impl Action{
    pub fn valid_for(&self,job:&Job,room:Option<&str>)->bool{
        if !(self.job==job.id&&self.request.valid()&&hex(&self.scope.digest)&&hex(&self.fingerprint)&&
            self.scope.project.as_ref().is_none_or(|p|p.id>0&&!p.name.trim().is_empty()&&p.name.len()<=1024&&!p.name.chars().any(char::is_control)&&!p.status.trim().is_empty()&&p.status!="archived")&&
            job.answer_raw.as_ref().and_then(|raw|split(raw).1).as_ref()==Some(&self.request)){return false}
        if let Some(origin)=&self.origin{
            if !hex(&origin.root)||!hex(&origin.room)||room!=Some(origin.room.as_str())||
                fingerprint(job,&self.request,&self.scope,origin).as_ref()!=Some(&self.fingerprint){return false}
            match self.state{
                State::Accepted{id,at}=>id>0&&at>0&&self.receipt.as_ref().is_some_and(|r|
                    r.item_created>0&&hex(&r.digest)&&receipt_digest(self,id,at,r.item_created).as_ref()==Some(&r.digest)),
                _=>self.receipt.is_none(),
            }
        }else{
            // Preserve the exact legacy audit format without claiming a root
            // or reconstructing a receipt from the current workspace.
            self.receipt.is_none()&&legacy_fingerprint(job,&self.request,&self.scope).as_ref()==Some(&self.fingerprint)&&
                match self.state{State::Accepted{id,at}=>id>0&&at>0,_=>true}
        }
    }
}
/// A single exact terminal proposal, never inferred from prose or ordinary
/// Vestra order fences. Unknown fields/types and multiple proposals fail closed.
pub(super) fn split(raw:&str)->(String,Option<Request>){
    let raw=raw.trim();
    let Some((body,tail))=raw.rsplit_once("\n```group-workspace\n")else{return (raw.into(),None)};
    if body.contains("```group-workspace")||body.contains("```group-handoff"){return (raw.into(),None)}
    let Some(json)=tail.strip_suffix("\n```")else{return (raw.into(),None)};
    let Ok(request)=serde_json::from_str::<Request>(json)else{return(raw.into(),None)};
    if !request.valid(){return(raw.into(),None)}
    (body.trim().to_owned(),Some(request))
}
fn denied()->String{t("Group workspace proposal blocked: permission, route or project scope changed or is unavailable.").into()}
/// No project chosen by model. An unscoped participant can share the one
/// exact scoped project; two different scopes have no intersection.
fn scope(db:&Connection,chain:&[i64])->Result<ScopePin,String>{
    if chain.is_empty(){return Err(denied())}
    let mut project=None;
    // Fingerprint exact persisted profile, model reference, scope and ability
    // rows only; the model never gets these or any workspace content.
    let mut rows=Vec::new();
    for id in chain{
        let row=db.query_row("SELECT id,project,builtins_off,name,instructions,model,color FROM bots WHERE id=?1 AND archived=0",[id],|r|Ok((
            r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,String>(3)?,
            r.get::<_,String>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,Option<String>>(6)?))).map_err(|_|denied())?;
        let off=row.2.as_deref().unwrap_or_default();
        if off.split(',').any(|flag|!flag.is_empty()&&(!crate::bots::Builtin::ALL.iter().any(|(_,name)|*name==flag)||flag=="workspace")){
            return Err(denied())
        }
        if let Some(next)=row.1{
            if project.is_some_and(|prior|prior!=next){return Err(denied())}
            project=Some(next);
        }
        rows.push(row);
    }
    let project=if let Some(id)=project{
        let pin=db.query_row("SELECT id,name,status,updated_at FROM projects WHERE id=?1",[id],|r|Ok(ProjectPin{id:r.get(0)?,name:r.get(1)?,status:r.get(2)?,updated:r.get(3)?})).map_err(|_|denied())?;
        if pin.status=="archived"||pin.status.trim().is_empty()||pin.name.trim().is_empty()||pin.name.len()>1024||pin.name.chars().any(char::is_control){return Err(denied())}
        Some(pin)
    }else{None};
    let digest=digest(&(&rows,&project)).ok_or_else(denied)?;
    Ok(ScopePin{project,digest})
}
/// Re-resolve each dispatch-pinned actual member in this epoch, including
/// the exact role, matching approved skill, model route and credential hash.
fn live_profile(s:&App,id:i64)->Result<(),String>{
    let cached=s.bot_ui.fleet.bots.iter().find(|b|b.id==id).ok_or_else(denied)?;
    s.store.read(|db|{
        let (project,off,name,instructions,model)=db.query_row("SELECT project,builtins_off,name,instructions,model FROM bots WHERE id=?1 AND archived=0",[id],|r|Ok((
            r.get::<_,Option<i64>>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,Option<String>>(4)?))).map_err(|_|denied())?;
        let parsed=model.map(|raw|serde_json::from_str::<crate::bots::ModelRef>(&raw).map_err(|_|denied())).transpose()?;
        let off=off.as_deref().unwrap_or_default().split(',').filter(|x|!x.is_empty()).collect::<std::collections::BTreeSet<_>>();
        let expected=crate::bots::Builtin::ALL.iter().filter(|(flag,_)|cached.off.contains(flag)).map(|(_,name)|*name).collect::<std::collections::BTreeSet<_>>();
        if project!=cached.project||name!=cached.name||instructions!=cached.instructions||parsed!=cached.model||off!=expected{return Err(denied())}
        Ok(())
    })
}
fn routes<'a>(s:&mut App,room:&'a Room,job:&'a Job)->Result<(),String>{
    let mut current=job;
    for (index,id) in job.chain.iter().enumerate().rev(){
        live_profile(s,*id)?;
        if current.to.id!=*id||!prepare(s,room,*id,&current.task).is_ok_and(|p|p.stamp==current.stamp){return Err(denied())}
        if index>0{
            let parent=current.parent.ok_or_else(denied)?;
            current=room.jobs.iter().find(|prior|prior.id==parent).ok_or_else(denied)?;
        }
    }
    Ok(())
}
fn current_root(s:&App)->Result<String,String>{
    let root=s.store.root.as_ref().ok_or_else(rootpin::unavailable)?;
    let pin=s.store.read(|db|rootpin::current(db,root))?;
    if s.bot_ui.group.provenance_root.as_ref()!=Some(&pin){return Err(rootpin::unavailable())}
    Ok(pin)
}
pub(super) fn offer(s:&mut App,room:&mut Room,job:&Job,request:Request)->Result<Action,String>{
    routes(s,room,job)?;
    let root=current_root(s)?;
    let scope=s.store.read(|db|scope(db,&job.chain))?;
    let logical=match room.identity.clone(){Some(id)=>id,None=>rootpin::room_identity(&root,room)?};
    let origin=OriginPin{root,room:logical.clone()};
    let fingerprint=fingerprint(job,&request,&scope,&origin).ok_or_else(denied)?;
    // Assign the room only when a genuinely new action is offered. Old audit
    // actions are never updated, even when the legacy room gains an identity.
    room.identity=Some(logical);
    Ok(Action{job:job.id,request,scope,fingerprint,state:State::Pending,origin:Some(origin),receipt:None})
}
/// No automatic calls or writes: compare the UI capture with the one current
/// pending card, then bind the entire persisted room and live scope inside
/// the exact transaction that inserts the workspace item and receipt.
pub(super) fn decide(s:&mut App,expected:&Action,yes:bool){
    if !same_root(s)||s.bot_ui.group.locked{return}
    let Some(mut room)=s.bot_ui.group.room.clone()else{return};
    if room.pending_action()!=Some(expected){s.bot_ui.group.error=Some(t("This group workspace proposal is no longer current.").into());return}
    let Some(job)=room.jobs.iter().find(|job|job.id==expected.job).cloned()else{return};
    if !yes{
        room.job_mut(job.id).unwrap().action.as_mut().unwrap().state=State::Rejected;
        if save(s,room){s.bot_ui.group.error=None;let _=advance(s);}
        return
    }
    if expected.origin.is_none()||!offer(s,&mut room,&job,expected.request.clone()).is_ok_and(|fresh|fresh==*expected){
        room.job_mut(job.id).unwrap().action.as_mut().unwrap().state=State::Stale;
        let _=save(s,room);
        s.bot_ui.group.error=Some(denied());return
    }
    let old=s.bot_ui.group.raw.clone();
    let Some(root)=s.store.root.clone()else{return};
    let expected_origin=expected.origin.as_ref().unwrap();
    let result=s.store.write(|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;
        if rootpin::current(&tx,&root)?!=expected_origin.root||room.identity.as_ref()!=Some(&expected_origin.room)||
            vestra_core::read_setting(&tx,KEY)?!=old||scope(&tx,&job.chain)?!=expected.scope{return Err(denied())}
        let project=expected.scope.project.as_ref().map(|p|p.id);
        let (id,item_created)=match &expected.request{
            Request::CreateTask{title}=>{
                let id=super::super::planning::insert_task(&tx,title,project,None)?;
                let task=vestra_core::get_task(&tx,id)?;
                if task.title!=*title||task.project_id!=project||task.deleted_at.is_some(){return Err(denied())}
                let created=tx.query_row("SELECT created_at FROM tasks WHERE id=?1",[id],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())?;
                (id,created)
            }
            Request::CreateNote{title,body}=>{
                let note=vestra_core::create_note(&tx,title.clone(),"Inbox".into(),String::new(),body.clone(),None,project)?;
                if note.title!=*title||note.body!=*body||note.project_id!=project||note.deleted_at.is_some(){return Err(denied())}
                (note.id,note.updated_at)
            }
        };
        let at=vestra_core::now_unix();
        let action=room.job_mut(job.id).unwrap().action.as_mut().unwrap();
        action.state=State::Accepted{id,at};
        let receipt=receipt_digest(action,id,at,item_created).ok_or_else(denied)?;
        action.receipt=Some(ReceiptPin{digest:receipt,item_created});
        if !room.valid(){return Err(denied())}
        let raw=serde_json::to_string(&room).map_err(|_|denied())?;
        if raw.len()>super::model::MAX_ROOM_BYTES||rootpin::current(&tx,&root)?!=expected_origin.root{return Err(denied())}
        vestra_core::write_setting(&tx,KEY,&raw)?;
        tx.commit().map_err(|e|e.to_string())?;
        Ok(raw)
    });
    if let Some(raw)=result{
        s.bot_ui.group.raw=Some(raw);
        s.bot_ui.group.room=Some(room);
        s.bot_ui.group.error=None;
        let _=advance(s);
    }else{
        // The transaction rolled back; require a new request, never rerun the
        // stale captured approval (even if another app changed the room).
        s.bot_ui.group.error=Some(denied());
        s.bot_ui.group.locked=true;
    }
}

/// Minimal typed local source. It conveys no chat, prompt or role content.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct TaskOrigin{
    pub root:String,pub room:String,pub member:i64,pub job:u64,pub item:i64,
    pub receipt:String,pub accepted_at:i64,pub item_created:i64,pub project:Option<i64>,
}
pub(super) fn task_origins(db:&Connection,root:&Path)->Vec<TaskOrigin>{
    fn checked(db:&Connection,root:&Path)->Option<Vec<TaskOrigin>>{
        let current=rootpin::current(db,root).ok()?;
        let raw=vestra_core::read_setting(db,KEY).ok()??;
        if raw.len()>super::model::MAX_ROOM_BYTES{return None}
        let room:Room=serde_json::from_str(&raw).ok()?;
        if !room.valid(){return None}
        let logical=room.identity.as_ref()?;
        let mut origins=Vec::new();
        for job in &room.jobs{
            let Some(action)=&job.action else{continue};
            let State::Accepted{id,at}=action.state else{continue};
            if !matches!(&action.request,Request::CreateTask{..}){continue}
            let (Some(origin),Some(receipt))=(&action.origin,&action.receipt)else{continue};
            if origin.root!=current||&origin.room!=logical||!action.valid_for(job,Some(logical.as_str())){continue}
            let expected=action.scope.project.as_ref().map(|p|p.id);
            if let Some(project)=expected{
                if !db.query_row("SELECT status FROM projects WHERE id=?1",[project],|r|r.get::<_,String>(0)).is_ok_and(|status|status!="archived"&&!status.trim().is_empty()){continue}
            }
            let Ok((created,project,deleted))=db.query_row("SELECT created_at,project_id,deleted_at FROM tasks WHERE id=?1",[id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<i64>>(2)?)))else{continue};
            if created!=receipt.item_created||project!=expected||deleted.is_some(){continue}
            origins.push(TaskOrigin{root:origin.root.clone(),room:logical.clone(),member:job.to.id,job:job.id,item:id,receipt:receipt.digest.clone(),accepted_at:at,item_created:created,project});
        }
        Some(origins)
    }
    checked(db,root).unwrap_or_default()
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_one_strict_terminal_workspace_create_is_parsed(){
        let task="Answer\n```group-workspace\n{\"kind\":\"create_task\",\"title\":\"A\"}\n```";
        assert!(matches!(split(task).1,Some(Request::CreateTask{title}) if title=="A"));
        for bad in [
            "Answer\n```group-workspace\n{\"kind\":\"delete_task\",\"title\":\"A\"}\n```",
            "Answer\n```group-workspace\n{\"kind\":\"create_task\",\"title\":\"A\",\"project\":5}\n```",
            "Answer\n```group-workspace\n{\"kind\":\"create_task\",\"title\":\"A\",\"title\":\"B\"}\n```",
            "Answer\n```group-workspace\n{\"kind\":\"create_task\",\"title\":\" A \"}\n```",
            "Answer\n```group-handoff\n{}\n```\n```group-workspace\n{\"kind\":\"create_task\",\"title\":\"A\"}\n```",
            "Answer\n```group-workspace\n{\"kind\":\"create_task\",\"title\":\"A\"}\n```\nExtra",
        ]{assert!(split(bad).1.is_none(),"{bad}");}
    }
}

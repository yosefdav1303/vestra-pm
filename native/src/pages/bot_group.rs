//! Local group chat. Separate from ordinary Bot threads, memory, attachments,
//! coordinator seats, background fold and workspace action execution.
mod model;
mod worker;
mod workspace;
use model::{Member,Room,Proposal,Status,Decision,MentionError,MAX_HOPS};
use super::{bot_model,bot_view,bot_learn};
use super::parts::{btn,Look,face};
use crate::{App,ui};
use crate::i18n::t;
use rune::{El,TextEdit,ScrollSpec,Tx,col,row,el,text,spacer};
use rune_kit::{Kit,TextArea};
use std::path::PathBuf;

const KEY:&str="native.bot.group.v1";
const NO_SCOPE:&str="Group replies use only the current chosen Bot, its approved role and matching skill, and the exact text you send. No ordinary chat, memory, attachments, notes or tasks are shared. Creating a task or note requires a fresh Accept.";
const RULE:&str="You are in a local multi-Bot group. Answer only the current text. You may not read files, search, send, change notes or tasks, execute tools, or ask another Bot directly. Do not quote private role/skill instructions. If another member is needed, give your answer then optionally place one exact proposal at the end in a group-handoff fenced code block with JSON {\"bot\":123,\"task\":\"exact proposed task\"}; use a listed stable member ID. The host will show the proposal to the user and send nothing until they explicitly approve it. The recipient receives only the approved task, never your chat or history. You may propose one local creation only, never execute it. Instead of a handoff, optionally end with one exact group-workspace fenced block: JSON {\"kind\":\"create_task\",\"title\":\"exact title\"} or {\"kind\":\"create_note\",\"title\":\"exact title\",\"body\":\"exact body\"}. Host chooses the allowed destination; do not include project, IDs or other fields. No edits, deletes, sending or other actions. User must see and physically Accept the exact proposal.";
pub(crate) fn worker_main(){worker::run()}

pub(super) struct State{
    room:Option<Room>,
    raw:Option<String>,
    root:Option<PathBuf>,
    generation:u64,
    locked:bool,
    picked:Vec<i64>,
    input:TextEdit,
    worker:Option<worker::Worker>,
    error:Option<String>,
}
impl Default for State{
    fn default()->Self{Self{room:None,raw:None,root:None,generation:0,locked:false,picked:vec![],input:TextEdit::new(""),worker:None,error:None}}
}

pub(super) fn load(s:&mut App){
    if s.notch{return}
    let mut state=State::default();
    state.root=s.store.root.clone();
    state.generation=crate::store::location_generation();
    if state.root.is_none(){state.locked=true;state.error=Some(t("Group workspace is unavailable.").into());s.bot_ui.group=state;return}
    match s.store.read(|db|vestra_core::read_setting(db,KEY)){
        Ok(raw)=>{
            if let Some(ref raw)=raw{
                match if raw.len()<=model::MAX_ROOM_BYTES{serde_json::from_str::<Room>(raw).ok()}else{None}{
                    Some(room) if room.valid()=>state.room=Some(room),
                    _=>{state.locked=true;state.error=Some(t("Group history could not be verified. Nothing was changed.").into());}
                }
            }
            state.raw=raw;
        }
        Err(_)=>{state.locked=true;state.error=Some(t("Group history could not be verified. Nothing was changed.").into());}
    }
    s.bot_ui.group=state;
    if let Some(mut room)=s.bot_ui.group.room.clone(){
        if room.recovery(){let _=save(s,room);}
    }
}
fn same_root(s:&App)->bool{
    !s.notch&&s.store.root.is_some()&&s.store.root==s.bot_ui.group.root
        &&crate::store::location_generation()==s.bot_ui.group.generation
}
fn save(s:&mut App,room:Room)->bool{
    if !same_root(s)||s.bot_ui.group.locked||!room.valid(){
        s.bot_ui.group.error=Some(t("Group history could not be verified. Nothing was changed.").into());return false
    }
    let Ok(raw)=serde_json::to_string(&room)else{return false};
    if raw.len()>model::MAX_ROOM_BYTES{s.bot_ui.group.error=Some(t("Group queue or history is full. Existing history was retained.").into());return false}
    let old=s.bot_ui.group.raw.clone();
    let written=s.store.write(|db|vestra_core::immediate_write(db,|db|{
        if vestra_core::read_setting(db,KEY)?!=old{return Err("Group history changed; reopen the workspace.".into())}
        vestra_core::write_setting(db,KEY,&raw)
    })).is_some();
    if written{s.bot_ui.group.raw=Some(raw);s.bot_ui.group.room=Some(room);true}
    else{s.bot_ui.group.error=Some(t("Group history changed; reopen the workspace.").into());s.bot_ui.group.locked=true;false}
}
fn live_member(s:&App,id:i64)->Option<Member>{
    let b=s.bot_ui.fleet.bots.iter().find(|b|b.id==id)?;
    Some(Member{id,name:b.name.clone(),color:b.color})
}
fn pick(s:&mut App,id:i64){
    if s.bot_ui.group.room.is_some()||s.bot_ui.group.locked||live_member(s,id).is_none(){return}
    let chosen=&mut s.bot_ui.group.picked;
    if let Some(at)=chosen.iter().position(|n|*n==id){chosen.remove(at);}
    else if chosen.len()<4{chosen.push(id);}
}
fn create(s:&mut App){
    if s.bot_ui.group.room.is_some()||s.bot_ui.group.locked{return}
    let members:Vec<_>=s.bot_ui.group.picked.iter().filter_map(|id|live_member(s,*id)).collect();
    if members.len()!=s.bot_ui.group.picked.len(){return}
    if let Some(room)=Room::create(members){
        let _=save(s,room);
    }else{s.bot_ui.group.error=Some(t("Choose 2 to 4 Bots. The first chosen Bot leads.").into());}
}
struct Prepared{
    member:Member,model:String,stamp:String,system:String,route:super::ai::Route,
}
fn prepare(s:&mut App,room:&Room,id:i64,task:&str)->Result<Prepared,String>{
    if room.member(id).is_none(){return Err(t("This Bot is not a group member.").into())}
    let member=live_member(s,id).ok_or_else(||t("This group Bot is no longer available.").to_owned())?;
    let bot=s.bot_ui.fleet.bots.iter().find(|b|b.id==id).ok_or_else(||t("This group Bot is no longer available.").to_owned())?;
    let profile=bot.instructions.clone();
    let project=bot.project;
    let off=crate::bots::Builtin::ALL.iter().filter(|(flag,_)|bot.off.contains(flag)).map(|(_,name)|*name).collect::<Vec<_>>();
    let line=bot_model::line(s,id).map_err(|e|e.words(s,id))?;
    let route=line.group_route().ok_or_else(||t("This group Bot needs a directly connected API model. Account-agent group requests are not supported.").to_owned())?;
    // Same identity contract as the M1 privacy route: no raw credential leaves
    // process memory. Changing the key/model/endpoint invalidates old consent.
    let credential=route.key.as_ref().map(|key|crate::bots::skill_files::digest(key));
    let route_stamp=crate::bots::skill_files::digest(&serde_json::to_string(&(&line.to,&route.name,&route.kind,&route.base,&route.model,credential)).map_err(|_|t("Group model route could not be verified.").to_owned())?);
    // Read only this Bot's approved matching skill, with a blank conversation.
    // Never load either its remembered facts or its ordinary chat. In
    // particular, do not call brief::prompt or hand::seats.
    let old_active=std::mem::replace(&mut s.bot_ui.active,id);
    let old_chat=std::mem::take(&mut s.chat);
    let skill=bot_learn::rule(s,task).unwrap_or_default();
    s.chat=old_chat;s.bot_ui.active=old_active;
    let members=room.members.iter().filter(|m|m.id!=id).map(|m|format!("#{}: {}",m.id,m.name)).collect::<Vec<_>>().join("\n");
    let system=format!("You are {} (Bot #{id}).\n\nYOUR APPROVED ROLE\n{}\n\n{}\n\n{}\n\nGROUP MEMBERS (names and stable IDs only)\n{}",member.name,profile,skill,RULE,members);
    let stamp=crate::bots::skill_files::digest(&serde_json::to_string(&(&member,project,&off,&route_stamp,&system)).map_err(|_|t("Group model route could not be verified.").to_owned())?);
    let model=format!("{} · {}",route.name,route.model);
    Ok(Prepared{member,model,stamp,system,route})
}
pub(super) fn send(s:&mut App){
    if !same_root(s)||s.bot_ui.group.locked{return}
    let Some(mut room)=s.bot_ui.group.room.clone()else{return};
    if room.pending_action().is_some(){
        s.bot_ui.group.error=Some(t("Use the visible Accept or Reject card first. Typed text cannot approve a workspace action.").into());return
    }
    let words=s.bot_ui.group.input.text.clone();
    let (id,task)=match room.mention(&words){
        Ok(pair)=>pair,
        Err(e)=>{
            let reason=match e{
                MentionError::Empty=>"Write a group message first.",
                MentionError::Unknown=>"Unknown group mention. Use the exact @#Bot ID.",
                MentionError::Ambiguous=>"Ambiguous group mention. Choose the exact @#Bot ID.",
                MentionError::TooLong=>"Group message is too long.",
            };
            s.bot_ui.group.error=Some(t(reason).into());return
        }
    };
    let prepared=match prepare(s,&room,id,&task){Ok(p)=>p,Err(e)=>{s.bot_ui.group.error=Some(e);return}};
    if room.push(prepared.member,None,None,task,vec![id],prepared.stamp,prepared.model).is_none(){
        s.bot_ui.group.error=Some(t("Group queue or history is full. Existing history was retained.").into());return
    }
    if save(s,room){
        s.bot_ui.group.input=TextEdit::new("");
        s.bot_ui.group.error=None;
        let _=advance(s);
    }
}
fn fail_job(s:&mut App,id:u64,reason:&str)->bool{
    let Some(mut room)=s.bot_ui.group.room.clone()else{return false};
    let Some(job)=room.job_mut(id)else{return false};
    if !job.status.pending(){return false}
    job.status=Status::Failed;job.error=Some(reason.into());
    save(s,room)
}
fn advance(s:&mut App)->bool{
    if !same_root(s)||s.bot_ui.group.locked||s.bot_ui.group.worker.is_some(){return false}
    let Some(mut room)=s.bot_ui.group.room.clone()else{return false};
    let Some(id)=room.next_queued()else{return false};
    let Some(job)=room.jobs.iter().find(|j|j.id==id).cloned()else{return false};
    let prep=match prepare(s,&room,job.to.id,&job.task){
        Ok(p) if p.stamp==job.stamp=>p,
        _=>return fail_job(s,id,t("Bot role, skill or model route changed. Send a fresh request.")),
    };
    // Save running BEFORE the child can make a provider request.
    room.job_mut(id).unwrap().status=Status::Running;
    if !save(s,room){return false}
    match worker::Worker::spawn(id,prep.route,prep.system,job.task){
        Ok(work)=>{s.bot_ui.group.worker=Some(work);true}
        Err(_)=>fail_job(s,id,t("Group model request could not start.")),
    }
}
fn finish(s:&mut App,id:u64,reply:worker::Reply)->bool{
    let Some(mut room)=s.bot_ui.group.room.clone()else{return false};
    let Some(job)=room.jobs.iter().find(|j|j.id==id&&j.status==Status::Running).cloned()else{return false};
    let Some(raw)=reply.answer else{return fail_job(s,id,t("Group model request failed. No automatic retry."))};
    let (action_answer,request)=workspace::split(&raw);
    let (answer,handoff)=if request.is_some(){(action_answer,None)}else{model::split_reply(&raw)};
    let live=room.job_mut(id).unwrap();
    live.status=Status::Done;live.answer=Some(answer);live.answer_raw=Some(raw);live.tokens=reply.tokens;
    if let Some(request)=request{
        let source=room.jobs.iter().find(|j|j.id==id).cloned().unwrap();
        match workspace::offer(s,&room,&source,request){
            Ok(action)=>room.job_mut(id).unwrap().action=Some(action),
            Err(error)=>room.job_mut(id).unwrap().error=Some(error),
        }
    }else if let Some(hand)=handoff{
        let capped=job.chain.len()>MAX_HOPS;
        if room.member(hand.bot).is_none(){
            room.job_mut(id).unwrap().error=Some(t("Handoff rejected: recipient is not a group member.").into());
        }else if !capped&&job.chain.contains(&hand.bot){
            room.job_mut(id).unwrap().error=Some(t("Handoff rejected: this Bot is already in the chain.").into());
        }else if let Ok(target)=prepare(s,&room,hand.bot,&hand.task){
            let proposal=Proposal{job:id,to:target.member,task:hand.task,stamp:target.stamp,model:target.model,capped};
            let source=room.job_mut(id).unwrap();source.proposed=Some(proposal.clone());source.decision=Some(Decision::Pending);
            room.proposal=Some(proposal);
        }else{room.job_mut(id).unwrap().error=Some(t("Handoff rejected: recipient model is unavailable.").into());}
    }
    save(s,room)
}
pub(super) fn poll(s:&mut App)->bool{
    if s.notch{return false}
    if !same_root(s){
        let had=s.bot_ui.group.worker.take().is_some();
        return had
    }
    let result=s.bot_ui.group.worker.as_ref().and_then(|w|w.poll().map(|r|(w.id,r)));
    if let Some((id,reply))=result{
        s.bot_ui.group.worker=None;
        let changed=finish(s,id,reply);
        return advance(s)||changed
    }
    advance(s)
}
pub(super) fn tick(s:&mut App,tx:&mut Tx)->bool{
    let changed=poll(s);
    // The child may complete while the app is idle. Keep this wake bounded
    // to active group work; the main poll's changed flag refreshes the view.
    if s.bot_ui.group.worker.is_some(){
        tx.wake_after(std::time::Duration::from_millis(50));
    }
    changed
}
fn approve(s:&mut App,expected:Proposal){
    if !same_root(s)||s.bot_ui.group.locked{return}
    let Some(mut room)=s.bot_ui.group.room.clone()else{return};
    if room.proposal.as_ref()!=Some(&expected){
        s.bot_ui.group.error=Some(t("This handoff is no longer current.").into());return
    }
    if !prepare(s,&room,expected.to.id,&expected.task).is_ok_and(|p|p.stamp==expected.stamp){
        s.bot_ui.group.error=Some(t("Recipient model or role changed. Reject this handoff and send a fresh message.").into());return
    }
    if room.approve(&expected).is_some()&&save(s,room){s.bot_ui.group.error=None;let _=advance(s);}
}
fn reject(s:&mut App,expected:Proposal){
    let Some(mut room)=s.bot_ui.group.room.clone()else{return};
    if room.proposal.as_ref()!=Some(&expected){return}
    if let Some(j)=room.job_mut(expected.job){j.error=Some(t("Handoff rejected by the user.").into());j.decision=Some(Decision::Rejected);}
    room.proposal=None;
    if save(s,room){let _=advance(s);}
}
pub(super) fn member_busy(s:&App,id:i64)->bool{
    s.bot_ui.group.room.as_ref().is_some_and(|r|r.jobs.iter().any(|j|j.status==Status::Running&&j.to.id==id))
}
pub(super) fn stop(s:&mut App){
    // Dropping a production worker kills its child process and socket now.
    s.bot_ui.group.worker=None;
    let Some(mut room)=s.bot_ui.group.room.clone()else{return};
    room.stop();
    let _=save(s,room);
}
fn pause(s:&mut App){
    let Some(mut room)=s.bot_ui.group.room.clone()else{return};
    room.paused=!room.paused;
    if save(s,room){let _=advance(s);}
}
fn identity(member:&Member,k:&Kit)->El{
    let color=member.color.map(|[r,g,b]|ui::rgb(&format!("#{r:02x}{g:02x}{b:02x}"))).unwrap_or(k.c.text_muted);
    row().gap(7.).center_y()
        .child(el().size(10.,10.).radius(5.).fill(color))
        .child(text(format!("{} · #{}",member.name,member.id)).font(face(13.,650.)).color(k.c.text_base).truncate())
}
fn line(words:&str,k:&Kit)->El{
    text(words.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap()
}
fn editor(s:&App,k:&Kit)->El{
    let mut pane=col().key("group-setup").w_full().px(26.).py(18.).gap(10.)
        .child(text(t("Create a group chat")).font(face(20.,700.)).color(k.c.text_base))
        .child(line(t("Choose 2 to 4 Bots. The first chosen Bot leads."),k))
        .child(line(t(NO_SCOPE),k));
    for bot in &s.bot_ui.fleet.bots{
        let id=bot.id;let picked=s.bot_ui.group.picked.contains(&id);
        let member=Member{id,name:bot.name.clone(),color:bot.color};
        pane=pane.child(row().w_full().h(40.).center_y().px(10.).gap(8.).radius(8.)
            .hover_fill(k.c.hover).role("button").focusable(true).press_on_return()
            .key(format!("group-member-{id}")).on_press(move|s:&mut App|pick(s,id))
            .child(identity(&member,k)).child(spacer()).child(line(if picked{t("Selected")}else{t("Select")},k)));
    }
    pane.child(btn(None,t("Create group"),Look::Primary,false,k).key("bot-group-create").on_press(create))
}
fn history(room:&Room,k:&Kit)->El{
    let mut thread=col().key("group-thread-scroll").w_full().grow(1.).min_h(0.).gap(12.).px(20.).py(14.).scroll(ScrollSpec::default());
    for job in &room.jobs{
        let label=job.from.as_ref().map(|m|format!("{} · #{}",m.name,m.id)).unwrap_or_else(||t("You").into());
        let mut block=col().key(format!("group-job-{}",job.id)).w_full().px(12.).py(10.).gap(7.).radius(10.).fill(k.c.layer_01)
            .child(line(&format!("{label} → {} · #{}",job.to.name,job.to.id),k))
            .child(text(job.task.clone()).color(k.c.text_base).font(k.ty.ui).wrap())
            .child(row().w_full().gap(8.).center_y().child(identity(&job.to,k)).child(spacer()).child(line(&job.model,k)))
            .child(line(t(match job.status{Status::Queued=>"Queued",Status::Running=>"Typing",Status::Done=>"Done",Status::Failed=>"Failed",Status::Stopped=>"Stopped",Status::Held=>"Held after restart"}),k))
            .child(line(&format!("{} {}",t("Hops remaining:"),MAX_HOPS.saturating_sub(job.chain.len().saturating_sub(1))),k));
        if let Some(answer)=&job.answer{block=block.child(super::assistant_view::article(answer,k));}
        if let Some(error)=&job.error{block=block.child(line(t(error),k));}
        if let (Some(proposal),Some(decision))=(&job.proposed,job.decision){
            if decision!=Decision::Pending{
                let status=t(match decision{Decision::Accepted=>"Handoff accepted",Decision::Rejected=>"Handoff rejected",Decision::Stopped=>"Handoff stopped",Decision::Pending=>"Pending"});
                block=block.child(line(&format!("{status} → {} · #{}: {}",proposal.to.name,proposal.to.id,proposal.task),k));
            }
        }
        if let Some(action)=&job.action{
            let label=match action.state{
                workspace::State::Pending=>t("Workspace proposal awaiting Accept").into(),
                workspace::State::Accepted{id,..}=>format!("{} · #{}",t("Created after Accept"),id),
                workspace::State::Rejected=>t("Workspace proposal rejected").into(),
                workspace::State::Stopped=>t("Workspace proposal stopped").into(),
                workspace::State::Interrupted=>t("Workspace proposal interrupted. Not replayed.").into(),
                workspace::State::Stale=>t("Workspace proposal stale. Nothing created.").into(),
            };
            block=block.child(line(&format!("{} · {}: {}",label,t(action.request.kind()),action.request.title()),k));
        }
        if let Some(tokens)=job.tokens{block=block.child(line(&format!("{} {tokens}",t("Tokens:")),k));}
        if job.chain.len()>MAX_HOPS&&job.status==Status::Done{
            block=block.child(line(t("3-hop limit reached. Continue only with fresh user permission."),k));
        }
        thread=thread.child(block);
    }
    thread
}
pub(super) fn pane(s:&App,k:&Kit)->El{
    let mut page=col().key("bot-group-shell").w_full().grow(1.).min_h(0.).gap(8.);
    if let Some(err)=&s.bot_ui.group.error{page=page.child(el().px(18.).child(text(err.clone()).color(k.c.danger.fg).font(k.ty.ui).wrap()));}
    let Some(room)=&s.bot_ui.group.room else{return page.child(editor(s,k))};
    let mut members=col().w_full().px(20.).pt(10.).gap(4.)
        .child(text(t("Group chat")).font(face(20.,700.)).color(k.c.text_base))
        .child(line(&format!("{} @#{} · {}",t("Without a mention, the leader answers:"),room.leader,room.member(room.leader).map(|m|m.name.as_str()).unwrap_or("")),k))
        .child(line(t(NO_SCOPE),k));
    for member in &room.members{
        let configured=bot_model::of(s,member.id).map(|to|super::assistant_view::maker_and_model(s,&to)).unwrap_or_else(||t("No model").into());
        members=members.child(row().w_full().gap(8.).center_y().key(format!("group-member-live-{}",member.id))
            .child(identity(member,k)).child(spacer()).child(line(&configured,k)));
    }
    page=page.child(members).child(history(room,k));
    if let Some(proposal)=&room.proposal{
        let yes=proposal.clone();let no=proposal.clone();
        let title=if proposal.capped{"3-hop limit reached. Continue with this exact handoff?"}else{"Approve exact handoff?"};
        page=page.child(col().key("group-handoff-review").w_full().px(18.).py(10.).gap(6.).fill(k.c.layer_02)
            .child(text(t(title)).font(face(15.,700.)).color(k.c.text_base))
            .child(identity(&proposal.to,k)).child(line(&proposal.model,k))
            .child(text(proposal.task.clone()).color(k.c.text_base).font(k.ty.ui).wrap())
            .child(line(t("Only this exact text will be sent to the named model."),k))
            .child(row().gap(8.)
                .child(btn(None,t("Reject"),Look::Outline,false,k).key("group-handoff-reject").on_press(move|s:&mut App|reject(s,no.clone())))
                .child(btn(None,t(if proposal.capped{"Continue"}else{"Accept"}),Look::Primary,false,k).key("group-handoff-accept").on_press(move|s:&mut App|approve(s,yes.clone())))));
    }
    if let Some(action)=room.pending_action(){
        let yes=action.clone();let no=action.clone();
        let source=room.jobs.iter().find(|job|job.id==action.job).unwrap();
        let destination=action.scope.project.as_ref().map(|p|format!("{} · #{}",p.name,p.id)).unwrap_or_else(||t("Personal workspace Inbox").into());
        let mut fields=col().w_full().gap(4.)
            .child(line(&format!("{}: {}",t("Destination"),destination),k))
            .child(line(t(action.request.kind()),k))
            .child(text(action.request.title().to_owned()).font(k.ty.ui).color(k.c.text_base).wrap());
        if let Some(body)=action.request.body(){
            fields=fields.child(line(t("Note body (scroll to review)"),k))
                .child(text(body.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap());
        }
        page=page.child(col().key("group-workspace-review").w_full().px(18.).py(10.).gap(6.).fill(k.c.layer_02)
            .child(text(t("Approve exact workspace creation?")).font(face(15.,700.)).color(k.c.text_base))
            .child(identity(&source.to,k)).child(line(&source.model,k))
            .child(fields.max_h(115.).scroll(ScrollSpec::default()))
            .child(line(t("Only the exact local item above will be created. No changes before Accept."),k))
            .child(row().gap(8.)
                .child(btn(None,t("Reject"),Look::Outline,false,k).key("group-workspace-reject").on_press(move|s:&mut App|workspace::decide(s,&no,false)))
                .child(btn(None,t("Accept"),Look::Primary,false,k).key("group-workspace-accept").on_press(move|s:&mut App|workspace::decide(s,&yes,true)))));
    }
    page.child(col().w_full().px(18.).pb(14.).gap(6.)
        .child(line(t("Use @#Bot ID or an exact unique name. Member names and IDs are visible to the selected model."),k))
        .child(row().w_full().gap(8.).items_end()
            .child(TextArea::new(&s.bot_ui.group.input).plain().width(None).auto_grow(1,100)
                .placeholder(t("Write a group message…"))
                .on_edit(|s:&mut App|&mut s.bot_ui.group.input)
                .on_key(|s:&mut App,key:&rune::KeyEvent,_:&mut Tx|{
                    if key.key!=rune::Key::Enter||key.mods.shift{return false}
                    send(s);true
                }).build(k).key("group-input").grow(1.).min_w(0.))
            .child(btn(None,t("Send"),Look::Primary,false,k).key("group-send").on_press(send))
            .child(btn(None,t(if room.paused{"Resume"}else{"Pause"}),Look::Outline,false,k).key("group-pause").on_press(pause))
            .child(btn(None,t("Stop"),Look::Danger,false,k).key("group-stop").on_press(stop))))
}

/// Notch only reads a summary, never starts or recovers a group worker.
pub(super) fn notch_words(s:&App)->Option<String>{
    let raw=s.store.read(|db|vestra_core::read_setting(db,KEY)).ok()??;
    if raw.len()>model::MAX_ROOM_BYTES{return None}
    let room:Room=serde_json::from_str(&raw).ok()?;
    if !room.valid(){return None}
    if room.proposal.as_ref().is_some_and(|p|p.capped){return Some(t("Group chat: 3-hop limit reached.").into())}
    if room.proposal.is_some(){return Some(t("Group chat: handoff needs approval.").into())}
    if room.pending_action().is_some(){return Some(t("Group chat: workspace proposal needs approval.").into())}
    let running=room.jobs.iter().find(|j|j.status==Status::Running)?;
    if s.notch&&!crate::MAIN_OPEN.load(std::sync::atomic::Ordering::Relaxed){return Some(t("Group work interrupted. Open the group to review.").into())}
    Some(format!("{} {} · {} {}",t("Group chat:"),running.to.name,t("Hops remaining:"),MAX_HOPS.saturating_sub(running.chain.len().saturating_sub(1))))
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::pages::{migration_gate_tests::{ENV,fixture_workspace,add_bot},test_model};
    use std::time::{Instant,Duration};
    use rune::{Runtime,Env};
    fn frames(rt:&mut Runtime<App>){for _ in 0..12{rt.frame(1./60.);}}
    fn setup(base:&str,root:&tempfile::TempDir)->(Runtime<App>,Vec<i64>){
        let mut app=test_model::open_with(root,base,"leader");
        app.store.write(|db|vestra_core::write_setting(db,"native.onboarded","1")).unwrap();
        let two=add_bot(&mut app,"Peer two");
        let three=add_bot(&mut app,"Peer three");
        let four=add_bot(&mut app,"Peer four");
        for (id,model) in [(two,"two"),(three,"three"),(four,"four")]{test_model::give(&mut app,id,base,model);}
        for (id,name,role) in [(0,"Vestra","LEADER_ROLE_818181"),(two,"Peer two","TWO_ROLE_818181"),(three,"Peer three","THREE_ROLE_818181"),(four,"Peer four","FOUR_ROLE_818181")]{
            bot_view::change(&mut app,|fleet,db|fleet.edit_bot(db,id,name.into(),role.into())).unwrap();
        }
        app.store.write(|db|Ok(crate::bots::stored_skill(db,two,None,"GROUP_TWO_RULE",true))).unwrap();
        let private=root.path().join("group-private.txt");std::fs::write(&private,b"PRIVATE_ATTACHMENT_818181").unwrap();
        app.chat.docs=vec![super::super::assistant_attach::read(&private).unwrap()];
        bot_view::enter(&mut app,true);
        app.chat.thread=vec![(true,"PRIVATE_PREVIOUS_USER_818181".into()),(false,"PRIVATE_PREVIOUS_ANSWER_818181".into())];
        super::super::assistant::save_chats(&mut app);
        super::super::assistant_side::keep(&mut app,"PRIVATE_MEMORY_818181").unwrap();
        let mut rt=Runtime::new(app,crate::view,(1280.,860.),Env::new(true,1.));
        frames(&mut rt);rt.click("bot-group-open");frames(&mut rt);
        let ids=vec![0,two,three,four];
        for id in &ids{rt.click(&format!("group-member-{id}"));frames(&mut rt);}
        rt.click("bot-group-create");frames(&mut rt);
        assert!(rt.find("bot-group-shell").is_some());
        (rt,ids)
    }
    fn ask(rt:&mut Runtime<App>,words:&str){
        rt.state.bot_ui.group.input=TextEdit::new(words);
        frames(rt);rt.click("group-send");frames(rt);
    }
    fn finished(rt:&mut Runtime<App>,count:usize){
        let end=Instant::now()+Duration::from_secs(15);
        loop{
            // Direct state mutation in a test bypasses the real host poll hook.
            // Mirror its changed signal so the native view is rebuilt before clicking.
            if tick(&mut rt.state,&mut Tx::default()){rt.invalidate();}
            if rt.state.bot_ui.group.room.as_ref().unwrap().jobs.iter().filter(|j|j.status==Status::Done).count()>=count{break}
            assert!(Instant::now()<end,"group replies did not settle: {:?}",rt.state.bot_ui.group.error);
            std::thread::sleep(Duration::from_millis(15));
        }
        frames(rt)
    }
    fn hand(id:i64,task:&str)->String{
        format!("Plain group answer.\n```group-handoff\n{}\n```",serde_json::json!({"bot":id,"task":task}))
    }
    #[test]
    fn actual_group_hops_use_only_exact_current_task_and_require_consent_at_hard_cap(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        let normal=rt.state.chat.thread.clone();
        ask(&mut rt,"Current group request only");
        let first=test_model::next(&inbox);assert_eq!(first.model(),"leader");
        assert!(first.prompt().contains("Current group request only"));
        assert!(first.system().contains("LEADER_ROLE_818181"));
        for private in ["PRIVATE_PREVIOUS_USER_818181","PRIVATE_PREVIOUS_ANSWER_818181","PRIVATE_MEMORY_818181","PRIVATE_ATTACHMENT_818181","group-private.txt","TWO_ROLE_818181","THREE_ROLE_818181","FOUR_ROLE_818181","GROUP_TWO_RULE","Discussed the launch plan."]{assert!(!first.all().contains(private));}
        let replied=Instant::now();
        first.reply.send(hand(ids[1],"Summarize a meeting with the vendor")).unwrap();finished(&mut rt,1);
        assert!(replied.elapsed()<Duration::from_secs(5),"completed response did not become visible promptly");
        assert!(rt.find("group-handoff-review").is_some());
        test_model::nothing(&inbox);
        for (i,target) in [(1,"two"),(2,"three"),(3,"four")]{
            assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().proposal.as_ref().unwrap().to.id,ids[i]);
            assert!(rt.find("group-handoff-accept").is_some());
            rt.click("group-handoff-accept");frames(&mut rt);
            let call=test_model::next(&inbox);assert_eq!(call.model(),target);
            assert!(!call.all().contains("PRIVATE_PREVIOUS_ANSWER_818181")&&!call.prompt().contains("Current group request only"));
            let expected=["","Summarize a meeting with the vendor","Approved task three","Approved task four"][i];
            assert_eq!(call.prompt(),expected);
            let role=["","TWO_ROLE_818181","THREE_ROLE_818181","FOUR_ROLE_818181"][i];assert!(call.system().contains(role));
            for other in ["LEADER_ROLE_818181","TWO_ROLE_818181","THREE_ROLE_818181","FOUR_ROLE_818181"]{if other!=role{assert!(!call.all().contains(other));}}
            assert_eq!(call.system().contains("GROUP_TWO_RULE"),i==1);
            let next=(i+1)%4;
            let text=if i==3{"Explicit new epoch"}else{["","","Approved task three","Approved task four"][i+1]};
            call.reply.send(hand(ids[next],text)).unwrap();finished(&mut rt,i+1);
            test_model::nothing(&inbox);
        }
        let room=rt.state.bot_ui.group.room.as_ref().unwrap();
        assert_eq!(room.jobs.last().unwrap().chain,ids);
        assert!(room.proposal.as_ref().unwrap().capped);
        assert!(notch_words(&rt.state).unwrap().contains("3-hop"));
        assert_eq!(rt.state.chat.thread,normal);
        test_model::nothing(&inbox);
        rt.click("group-handoff-accept");frames(&mut rt);
        let call=test_model::next(&inbox);assert_eq!(call.model(),"leader");
        assert_eq!(call.prompt(),"Explicit new epoch");
        call.reply.send("Completed new epoch".into()).unwrap();finished(&mut rt,5);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs.last().unwrap().chain,vec![0]);
        assert_eq!(rt.state.chat.thread,normal);
    }
    #[test]
    fn actual_group_fifo_stop_and_restart_do_not_replay_or_mix_private_history(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        ask(&mut rt,&format!("@#{} first exact",ids[1]));
        let first=test_model::next(&inbox);assert_eq!(first.model(),"two");
        ask(&mut rt,&format!("@#{} second exact",ids[2]));
        test_model::nothing(&inbox);
        first.reply.send("First completed".into()).unwrap();finished(&mut rt,1);
        let second=test_model::next(&inbox);assert_eq!(second.model(),"three");
        second.reply.send("Second completed".into()).unwrap();finished(&mut rt,2);
        ask(&mut rt,"@#999 wrong");assert!(rt.state.bot_ui.group.error.is_some());test_model::nothing(&inbox);
        ask(&mut rt,&format!("@#{} delayed",ids[1]));
        let delayed=test_model::next(&inbox);
        let stopped=Instant::now();rt.click("group-stop");frames(&mut rt);
        assert!(stopped.elapsed()<Duration::from_secs(1),"Stop did not return within one second");
        let _=delayed.reply.send("LATE_PRIVATE_RESPONSE".into());
        std::thread::sleep(Duration::from_millis(100));poll(&mut rt.state);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs.last().unwrap().status,Status::Stopped);
        assert!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs.iter().all(|j|j.answer.as_ref().is_none_or(|a|!a.contains("LATE_PRIVATE_RESPONSE"))));
        rt.click("group-pause");frames(&mut rt);
        ask(&mut rt,&format!("@#{} in flight before restart",ids[1]));
        let running=test_model::next(&inbox);
        ask(&mut rt,&format!("@#{} queued before restart",ids[2]));test_model::nothing(&inbox);
        let before=rt.state.bot_ui.group.room.as_ref().unwrap().jobs.clone();
        drop(rt);
        let _=running.reply.send("OLD REQUEST MUST NOT LAND".into());
        let mut app=super::super::migration_gate_tests::start();
        let room=app.bot_ui.group.room.as_ref().unwrap();
        assert_eq!(room.jobs.len(),before.len());
        assert_eq!(room.jobs[0].answer.as_deref(),Some("First completed"));
        assert_eq!(room.jobs[1].answer.as_deref(),Some("Second completed"));
        assert!(room.jobs[room.jobs.len()-2..].iter().all(|j|j.status==Status::Held));
        poll(&mut app);test_model::nothing(&inbox);
        assert!(app.chat.thread.iter().any(|(_,w)|w.contains("PRIVATE_PREVIOUS_ANSWER_818181")));
    }

    #[test]
    fn actual_group_handoff_rechecks_route_and_rejects_loop_without_extra_call(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        ask(&mut rt,"Ask for a helper");
        let first=test_model::next(&inbox);
        first.reply.send(hand(ids[1],"old approved target")).unwrap();finished(&mut rt,1);
        test_model::give(&mut rt.state,ids[1],&base,"changed-two");frames(&mut rt);
        rt.click("group-handoff-accept");frames(&mut rt);
        assert!(rt.state.bot_ui.group.error.is_some());test_model::nothing(&inbox);
        rt.click("group-handoff-reject");frames(&mut rt);
        // Same exact model, changed Builtin scope must invalidate the old consent too.
        ask(&mut rt,"Ask for a second helper proposal");
        let fresh=test_model::next(&inbox);fresh.reply.send(hand(ids[1],"old scoped target")).unwrap();finished(&mut rt,2);
        bot_view::change(&mut rt.state,|fleet,db|fleet.set_builtins(db,ids[1],&[crate::bots::Builtin::Workspace])).unwrap();
        frames(&mut rt);rt.click("group-handoff-accept");frames(&mut rt);
        assert!(rt.state.bot_ui.group.error.is_some());test_model::nothing(&inbox);
        rt.click("group-handoff-reject");frames(&mut rt);
        ask(&mut rt,&format!("@#{} fresh current route",ids[1]));
        let second=test_model::next(&inbox);assert_eq!(second.model(),"changed-two");
        second.reply.send(hand(0,"exact next")).unwrap();finished(&mut rt,3);
        rt.click("group-handoff-accept");frames(&mut rt);
        let third=test_model::next(&inbox);assert_eq!(third.model(),"leader");
        third.reply.send(hand(ids[1],"loop must not dispatch")).unwrap();finished(&mut rt,4);
        let room=rt.state.bot_ui.group.room.as_ref().unwrap();
        assert!(room.proposal.is_none());
        assert!(room.jobs.last().unwrap().error.as_ref().unwrap().contains("already in the chain"));
        test_model::nothing(&inbox);
    }
    // C06: model proposals stay inert until the exact fresh physical Accept.
    fn workspace_reply(kind:&str,title:&str,body:Option<&str>)->String{
        let wire=if let Some(body)=body{serde_json::json!({"kind":kind,"title":title,"body":body})}else{serde_json::json!({"kind":kind,"title":title})};
        format!("Synthetic proposal.\n```group-workspace\n{}\n```",wire)
    }
    fn task_count(rt:&Runtime<App>,title:&str)->i64{
        rt.state.store.read(|db|db.query_row("SELECT count(*) FROM tasks WHERE title=?1",[title],|r|r.get(0)).map_err(|e|e.to_string())).unwrap()
    }
    fn note_count(rt:&Runtime<App>,title:&str,body:&str)->i64{
        rt.state.store.read(|db|db.query_row("SELECT count(*) FROM notes WHERE title=?1 AND body=?2",[title,body],|r|r.get(0)).map_err(|e|e.to_string())).unwrap()
    }
    #[test]
    fn actual_group_workspace_accept_requires_fresh_exact_card_and_never_replays(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        let original=rt.state.chat.thread.clone();
        ask(&mut rt,&format!("@#{} Please propose a task Review the sample",ids[1]));
        let call=test_model::next(&inbox);assert_eq!(call.model(),"two");
        call.reply.send(workspace_reply("create_task","C06 Exact sample task",None)).unwrap();finished(&mut rt,1);
        assert_eq!(task_count(&rt,"C06 Exact sample task"),0);
        test_model::nothing(&inbox);
        assert!(rt.find("group-workspace-accept").is_some(),"C06 actual group workspace Accept card missing");
        assert!(rt.find("group-workspace-reject").is_some());
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"C06 Exact sample task"),1);
        assert!(rt.find("group-workspace-accept").is_none());
        assert_eq!(rt.state.chat.thread,original);
        test_model::nothing(&inbox);
        ask(&mut rt,"Propose a note about this fictional sample");
        let note=test_model::next(&inbox);note.reply.send(workspace_reply("create_note","C06 Exact sample note",Some("Exact body"))).unwrap();finished(&mut rt,2);
        assert_eq!(note_count(&rt,"C06 Exact sample note","Exact body"),0);
        assert!(rt.find("group-workspace-reject").is_some());
        rt.click("group-workspace-reject");frames(&mut rt);
        assert_eq!(note_count(&rt,"C06 Exact sample note","Exact body"),0);
        ask(&mut rt,"Propose a new sample task for review");
        let pending=test_model::next(&inbox);pending.reply.send(workspace_reply("create_task","C06 Pending interrupted",None)).unwrap();finished(&mut rt,3);
        assert!(rt.find("group-workspace-accept").is_some());
        drop(rt);
        let app=super::super::migration_gate_tests::start();
        let mut reopened=Runtime::new(app,crate::view,(1280.,860.),Env::new(true,1.));
        frames(&mut reopened);super::super::bot_view::enter(&mut reopened.state,true);reopened.invalidate();frames(&mut reopened);
        reopened.click("bot-group-open");frames(&mut reopened);
        assert!(reopened.find("group-workspace-accept").is_none());
        assert_eq!(task_count(&reopened,"C06 Exact sample task"),1);
        assert_eq!(task_count(&reopened,"C06 Pending interrupted"),0);
        assert_eq!(note_count(&reopened,"C06 Exact sample note","Exact body"),0);
        test_model::nothing(&inbox);
    }

    #[test]
    fn actual_group_workspace_note_stop_stale_route_and_typed_yes_are_inert(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        ask(&mut rt,"Propose an exact fictional note");
        let call=test_model::next(&inbox);
        call.reply.send(workspace_reply("create_note","C06 Accepted note",Some("Line one\nLine two"))).unwrap();finished(&mut rt,1);
        let captured=rt.state.bot_ui.group.room.as_ref().unwrap().pending_action().unwrap().clone();
        assert!(rt.find("group-workspace-review").is_some());
        ask(&mut rt,"iya");
        assert_eq!(note_count(&rt,"C06 Accepted note","Line one\nLine two"),0);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs.len(),1);
        test_model::nothing(&inbox);
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(note_count(&rt,"C06 Accepted note","Line one\nLine two"),1);
        let room=rt.state.bot_ui.group.room.as_ref().unwrap();
        let receipt=room.jobs[0].action.as_ref().unwrap();
        let workspace::State::Accepted{id,at}=receipt.state else{panic!("missing durable accepted receipt")};
        assert!(id>0&&at>0);
        let durable=rt.state.store.read(|db|vestra_core::read_setting(db,KEY)).unwrap().unwrap();
        let restored:Room=serde_json::from_str(&durable).unwrap();assert_eq!(&restored,room);
        workspace::decide(&mut rt.state,&captured,true);
        assert_eq!(note_count(&rt,"C06 Accepted note","Line one\nLine two"),1);
        ask(&mut rt,"Propose a task that will be stopped");
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Stopped task",None)).unwrap();finished(&mut rt,2);
        let stopped=rt.state.bot_ui.group.room.as_ref().unwrap().pending_action().unwrap().clone();
        rt.click("group-stop");frames(&mut rt);assert!(rt.find("group-workspace-accept").is_none());
        workspace::decide(&mut rt.state,&stopped,true);
        assert_eq!(task_count(&rt,"C06 Stopped task"),0);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs[1].action.as_ref().unwrap().state,workspace::State::Stopped);
        rt.click("group-pause");frames(&mut rt);
        ask(&mut rt,&format!("@#{} Propose a stale task",ids[1]));
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Stale route",None)).unwrap();finished(&mut rt,3);
        test_model::give(&mut rt.state,ids[1],&base,"new-two");
        rt.invalidate();frames(&mut rt);
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"C06 Stale route"),0);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs[2].action.as_ref().unwrap().state,workspace::State::Stale);
        test_model::nothing(&inbox);
        ask(&mut rt,&format!("@#{} Propose a task before permission changes",ids[1]));
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Stale permission",None)).unwrap();finished(&mut rt,4);
        bot_view::change(&mut rt.state,|fleet,db|fleet.set_builtins(db,ids[1],&[crate::bots::Builtin::Workspace])).unwrap();
        rt.invalidate();frames(&mut rt);
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"C06 Stale permission"),0);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs[3].action.as_ref().unwrap().state,workspace::State::Stale);
        test_model::nothing(&inbox);
        ask(&mut rt,&format!("@#{} Propose a task while workspace is off",ids[1]));
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Off denied",None)).unwrap();finished(&mut rt,5);
        assert!(rt.find("group-workspace-accept").is_none());
        assert_eq!(task_count(&rt,"C06 Off denied"),0);
        assert!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs[4].error.is_some());
        test_model::nothing(&inbox);
    }
    #[test]
    fn actual_group_workspace_uses_exact_intersection_and_denies_disjoint_handoff(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        let (one,two)=rt.state.store.write(|db|Ok((
            vestra_core::create_project(db,"Synthetic project one".into(),String::new(),None)?.id,
            vestra_core::create_project(db,"Synthetic project two".into(),String::new(),None)?.id))).unwrap();
        // Synthetic persisted preconditions, with the fleet matching the real DB.
        let set=|rt:&mut Runtime<App>,id:i64,project:i64|{
            rt.state.store.write(|db|db.execute("UPDATE bots SET project=?2 WHERE id=?1",rusqlite::params![id,project]).map(|_|()).map_err(|e|e.to_string())).unwrap();
            rt.state.bot_ui.fleet.bots.iter_mut().find(|b|b.id==id).unwrap().project=Some(project);
            rt.invalidate();frames(rt);
        };
        set(&mut rt,0,one);set(&mut rt,ids[1],two);
        ask(&mut rt,"Propose work with different scoped member");
        test_model::next(&inbox).reply.send(hand(ids[1],"Current approved helper task")).unwrap();finished(&mut rt,1);
        rt.click("group-handoff-accept");frames(&mut rt);
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Disjoint scope",None)).unwrap();finished(&mut rt,2);
        assert!(rt.find("group-workspace-accept").is_none());
        assert_eq!(task_count(&rt,"C06 Disjoint scope"),0);
        assert!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs[1].error.is_some());
        // Same scope, exact project receipt rather than unrelated Inbox.
        set(&mut rt,ids[1],one);
        ask(&mut rt,"Propose a task with same scoped helper");
        test_model::next(&inbox).reply.send(hand(ids[1],"Current approved shared scope")).unwrap();finished(&mut rt,3);
        rt.click("group-handoff-accept");frames(&mut rt);
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Shared scope",None)).unwrap();finished(&mut rt,4);
        let action=rt.state.bot_ui.group.room.as_ref().unwrap().pending_action().unwrap();assert_eq!(action.scope.project.as_ref().unwrap().id,one);
        assert_eq!(task_count(&rt,"C06 Shared scope"),0);
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"C06 Shared scope"),1);
        let actual=rt.state.store.read(|db|db.query_row("SELECT project_id FROM tasks WHERE title='C06 Shared scope'",[],|r|r.get::<_,Option<i64>>(0)).map_err(|e|e.to_string())).unwrap();
        assert_eq!(actual,Some(one));
        // A project disappearing/archiving after the card cannot become Inbox.
        ask(&mut rt,"Propose one more scoped task");
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Archived scope",None)).unwrap();finished(&mut rt,5);
        rt.state.store.write(|db|db.execute("UPDATE projects SET status='archived' WHERE id=?1",[one]).map(|_|()).map_err(|e|e.to_string())).unwrap();
        rt.invalidate();frames(&mut rt);
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"C06 Archived scope"),0);
        assert_eq!(rt.state.bot_ui.group.room.as_ref().unwrap().jobs[4].action.as_ref().unwrap().state,workspace::State::Stale);
        test_model::nothing(&inbox);
    }

    #[test]
    fn actual_group_workspace_receipt_failure_rolls_back_item_and_never_replays(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,_ids)=setup(&base,&root);
        ask(&mut rt,"Propose a fictional task for atomic receipt");
        test_model::next(&inbox).reply.send(workspace_reply("create_task","C06 Atomic rollback",None)).unwrap();finished(&mut rt,1);
        let pending=rt.state.store.read(|db|vestra_core::read_setting(db,KEY)).unwrap().unwrap();
        rt.state.store.write(|db|db.execute_batch(
            "CREATE TEMP TRIGGER c06_fail_receipt BEFORE UPDATE ON settings
             WHEN NEW.key='native.bot.group.v1' AND instr(NEW.value,'\"Accepted\"')>0
             BEGIN SELECT RAISE(ABORT,'synthetic receipt failure'); END;"
        ).map_err(|e|e.to_string())).unwrap();
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"C06 Atomic rollback"),0);
        assert_eq!(rt.state.store.read(|db|vestra_core::read_setting(db,KEY)).unwrap().unwrap(),pending);
        assert!(rt.state.bot_ui.group.locked);
        test_model::nothing(&inbox);
        drop(rt);
        let mut app=super::super::migration_gate_tests::start();
        assert_eq!(app.bot_ui.group.room.as_ref().unwrap().jobs[0].action.as_ref().unwrap().state,workspace::State::Interrupted);
        let count=app.store.read(|db|db.query_row("SELECT count(*) FROM tasks WHERE title='C06 Atomic rollback'",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
        assert_eq!(count,0);poll(&mut app);test_model::nothing(&inbox);
    }

    #[test]
    fn actual_group_new_action_binds_root_room_and_exact_accepted_item(){
        let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
        let root=fixture_workspace();let(base,inbox)=test_model::receiver();
        let(mut rt,ids)=setup(&base,&root);
        ask(&mut rt,&format!("@#{} Propose a fictional source-bound task",ids[1]));
        test_model::next(&inbox).reply.send(workspace_reply("create_task","ROOTPIN exact task",None)).unwrap();finished(&mut rt,1);
        assert_eq!(task_count(&rt,"ROOTPIN exact task"),0);
        assert!(rt.find("group-workspace-accept").is_some());
        let before:serde_json::Value=serde_json::from_str(&rt.state.store.read(|db|vestra_core::read_setting(db,KEY)).unwrap().unwrap()).unwrap();
        let action=&before["jobs"][0]["action"];
        assert!(action["origin"]["root"].as_str().is_some_and(|s|s.len()==64),"new actual group action is missing a durable canonical root pin");
        assert_eq!(action["origin"]["room"],before["identity"]);
        assert!(action["receipt"].is_null());
        rt.click("group-workspace-accept");frames(&mut rt);
        assert_eq!(task_count(&rt,"ROOTPIN exact task"),1);
        let after:serde_json::Value=serde_json::from_str(&rt.state.store.read(|db|vestra_core::read_setting(db,KEY)).unwrap().unwrap()).unwrap();
        let accepted=&after["jobs"][0]["action"];
        assert_eq!(accepted["origin"],action["origin"]);
        assert_eq!(accepted["fingerprint"],action["fingerprint"]);
        assert!(accepted["receipt"]["digest"].as_str().is_some_and(|s|s.len()==64));
        assert!(!after.to_string().contains(&root.path().to_string_lossy().to_string()));
        test_model::nothing(&inbox);
    }

}

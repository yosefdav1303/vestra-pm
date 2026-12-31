//! Explicit trigger setup, shared local scheduler pump, and review-only local launch UI.
use super::{canvas_workflow as graph,canvas_workflow_live as live,canvas_workflow_run as run,canvas_workflow_triggers as model};
use crate::{App,bots::events::{self,Clock}};
use super::parts::{btn,face,Look};
use rune::{col,row,text,El,TextEdit,Tx,WakeKey};
use rune_kit::{Kit,TextInput};
use std::{sync::Mutex,time::Duration};
const WAKE:WakeKey=WakeKey::new(0x57465452);
pub(super) fn wall_now()->u64{chrono::Local::now().timestamp_millis().max(0) as u64}
#[derive(Default)]
struct Pump{
    scope:Option<(String,String)>,
    watchers:events::Watchers,
    clock:events::SystemClock,
    last_revision:Option<(u64,u64,Option<i64>)>,
    idle:bool,
    next_due:Option<std::time::Instant>,
    wanted:std::collections::HashSet<i64>,
    queued:std::collections::VecDeque<events::FileEvent>,
}
static PUMP:Mutex<Option<Pump>>=Mutex::new(None);
/// The existing main/tray Bot poll invokes this in whichever window owns background work.
/// OS file events wake the actual shared native windows. No idle wake for an unused workspace.
pub(super) fn poll(s:&mut App,tx:&mut Tx)->bool{
    let Some(ctx)=run::context(s)else{tx.cancel_wake(WAKE);return false;};
    let Ok(mut slot)=PUMP.lock()else{return false;};
    let state=slot.get_or_insert_with(Pump::default);
    let scope=(ctx.root.clone(),ctx.session.clone());
    let revision=s.store.revision();
    if state.scope.as_ref()!=Some(&scope){
        if !s.store.read(model::has_work).unwrap_or(false){
            // A real move changes the location/session generation. An unrelated
            // no-work snapshot at the same generation must not take over this
            // owner's OS watcher (main and Notch share the real workspace).
            if state.scope.as_ref().is_none_or(|old|old.1!=scope.1){
                *state=Pump{scope:Some(scope),idle:true,last_revision:Some(revision),..Default::default()};
            }
            tx.cancel_wake(WAKE);return false;
        }
        *state=Pump{scope:Some(scope.clone()),..Default::default()};
    }
    let resync=state.last_revision!=Some(revision)||state.watchers.needs_sync();
    if resync{
        state.last_revision=Some(revision);
        if !s.store.read(model::has_work).unwrap_or(false){
            state.watchers.sync_custom(format!("{}:{}",ctx.root,ctx.session),vec![]);
            state.wanted.clear();state.queued.clear();state.next_due=None;state.idle=true;
            tx.cancel_wake(WAKE);return false;
        }
        state.idle=false;
        let watches=s.store.read(|db|model::watches(db,&ctx)).unwrap_or_default();
        state.wanted=watches.iter().map(|w|w.job).collect();
        state.watchers.sync_custom(format!("{}:{}",ctx.root,ctx.session),watches);
        state.queued.retain(|event|state.wanted.contains(&event.job));
    }else if state.idle{
        tx.cancel_wake(WAKE);return false;
    }
    let events=state.watchers.take();
    let failed=state.watchers.failed();
    let due=state.next_due.is_some_and(|at|std::time::Instant::now()>=at);
    if !resync&&!due&&events.is_empty()&&failed.is_empty()&&state.queued.is_empty(){
        if let Some(at)=state.next_due{tx.wake_after_key(WAKE,at.saturating_duration_since(std::time::Instant::now()));}
        else{tx.cancel_wake(WAKE);}
        return false;
    }
    let event_now=state.clock.now_ms();let wall=wall_now();
    let mut overflow=std::collections::HashSet::new();
    if state.queued.len().saturating_add(events.len())>1024{
        overflow.extend(state.queued.drain(..).map(|e|e.job));overflow.extend(events.into_iter().map(|e|e.job));
    }else{state.queued.extend(events);}
    let take=state.queued.len().min(64);
    let events:Vec<_>=state.queued.drain(..take).collect();
    let more=!state.queued.is_empty();
    let mut changed=false;
    if !events.is_empty() || !failed.is_empty()||!overflow.is_empty(){
        changed=s.store.write(|db|{
            let mut hit=false;
            for id in &overflow{hit|=model::watch_overflow(db,&ctx,*id,wall)?;}
            for e in &events{hit|=model::observe(db,&ctx,e,event_now)?;}
            for id in &failed{hit|=model::watch_failed(db,&ctx,*id,wall)?;}
            Ok(hit)
        }).unwrap_or(false);
    }
    if s.store.read(|db|model::need_tick_at(db,&ctx,event_now,wall)).unwrap_or(false){
        let staged=s.store.write(|db|model::stage_due_at(db,&ctx,event_now,wall));
        changed|=staged.is_some();
    }
    let next=s.store.read(|db|model::next_wake_at(db,event_now,wall)).ok().flatten();
    let next=if more{Some(next.map_or(25,|n|n.min(25)))}else{next};
    if let Some(wait)=next{
        let delay=Duration::from_millis(wait.clamp(1,60_000));
        state.next_due=Some(std::time::Instant::now()+delay);
        tx.wake_after_key(WAKE,delay);
    }else{state.next_due=None;tx.cancel_wake(WAKE);}
    changed
}
pub(super) fn next_launch(s:&App)->Option<model::Launch>{
    let ctx=run::context(s)?;
    s.store.read(|db|model::pending(db,&ctx,wall_now())).ok()?.into_iter().next()
}
pub(super) fn dismiss(s:&mut App,reference:&model::LaunchRef)->bool{
    let Some(ctx)=run::context(s)else{return false;};
    s.store.write(|db|model::reject(db,&ctx,reference,wall_now())).is_some()
}
#[derive(Clone,PartialEq)]
struct Prepared{root:String,canvas:i64,revision:i64,definition:graph::Definition,binding:live::Bind,mode:model::Mode}
#[derive(Default)]
pub(super) struct Setup{
    pub open:bool,source:Option<graph::Trigger>,daily:bool,timing:TextEdit,folder:TextEdit,hourly:TextEdit,
    preview:Option<Prepared>,words:String,
}
fn configured(s:&App,canvas:i64)->Option<model::Config>{s.store.read(|db|model::config(db,canvas)).ok().flatten()}
pub(super) fn open(s:&mut App,d:&graph::Definition){
    let source=d.nodes.iter().find_map(|n|if let graph::Kind::Trigger{source,..}=n.kind{Some(source)}else{None});
    let Some(source)=source else{return;};
    let mut setup=Setup{open:true,source:Some(source),daily:false,timing:TextEdit::new("30"),folder:TextEdit::new(""),hourly:TextEdit::new("4"),preview:None,words:String::new()};
    if let Some(c)=configured(s,s.store.canvas){
        match c.spec.mode{
            model::Mode::Every{minutes}=>setup.timing=TextEdit::new(minutes.to_string()),
            model::Mode::Daily{minute}=>{setup.daily=true;setup.timing=TextEdit::new(format!("{:02}:{:02}",minute/60,minute%60));}
            model::Mode::File{folder,hourly,..}=>{setup.folder=TextEdit::new(folder);setup.hourly=TextEdit::new(hourly.to_string());}
        }
    }
    s.board.workflow.trigger_setup=setup;
}
fn prepare(s:&App,canvas:i64,revision:i64,d:&graph::Definition)->Result<Prepared,String>{
    let ctx=run::context(s).ok_or("Open workspace first.")?;
    let stored=s.store.read(|db|graph::load(db,canvas))?;
    if revision<=0||stored.revision!=revision||stored.definition!=*d{return Err("Save the exact workflow before enabling a trigger.".into());}
    graph::validate(d)?;db_supported(d)?;
    let setup=&s.board.workflow.trigger_setup;
    let (source,pattern)=d.nodes.iter().find_map(|n|if let graph::Kind::Trigger{source,pattern}=&n.kind{Some((*source,pattern.clone()))}else{None}).ok_or("Choose one saved trigger.")?;
    let mode=match source{
        graph::Trigger::File=>model::Mode::File{folder:model::folder_value(&setup.folder.text)?,extension:pattern,hourly:setup.hourly.text.trim().parse().map_err(|_|"Enter a positive hourly limit.")?},
        graph::Trigger::Schedule if setup.daily=>{
            let Some((h,m))=setup.timing.text.trim().split_once(':')else{return Err("Enter a daily local time HH:MM.".into());};
            let h:u32=h.parse().map_err(|_|"Invalid local hour")?;let m:u32=m.parse().map_err(|_|"Invalid minute")?;
            if h>23||m>59{return Err("Invalid local time.".into());}model::Mode::Daily{minute:h*60+m}
        }
        graph::Trigger::Schedule=>model::Mode::Every{minutes:setup.timing.text.trim().parse().map_err(|_|"Enter minutes.")?}
    };
    let (binding,_)=run::binding_of(s,d)?;
    // Read-only exact config validation also checks bot permissions, saved skill and folder.
    let spec=model::Spec{root:ctx.root.clone(),canvas,revision,graph_digest:live::definition_digest(d)?,binding:binding.clone(),mode:mode.clone()};
    s.store.read(|db|model::validate_review(db,&ctx,&spec))?;
    Ok(Prepared{root:ctx.root,canvas,revision,definition:d.clone(),binding,mode})
}
fn db_supported(d:&graph::Definition)->Result<(),String>{live::supported(d)}
fn preview(s:&mut App,canvas:i64,revision:i64,d:graph::Definition){
    let result=prepare(s,canvas,revision,&d);
    let setup=&mut s.board.workflow.trigger_setup;
    setup.preview=None;
    match result{Ok(p)=>{setup.preview=Some(p);setup.words="Confirm this exact local trigger. No model or action runs automatically.".into();},Err(e)=>setup.words=e}
}
fn enable(s:&mut App){
    let Some(prepared)=s.board.workflow.trigger_setup.preview.take()else{return;};
    let result=(||{
        if prepare(s,prepared.canvas,prepared.revision,&prepared.definition)?!=prepared{return Err("Review changed; review again.".into());}
        let ctx=run::context(s).ok_or("No current workspace.")?;
        s.store.write(|db|model::arm(db,&ctx,prepared.canvas,prepared.revision,&prepared.definition,&prepared.binding,prepared.mode.clone(),wall_now()))
            .ok_or_else(||"Unable to save exact trigger authority.".to_owned())
    })();
    s.board.workflow.trigger_setup.words=match result{
        Ok(_)=>{super::focus::wake_windows();"Enabled. Only future matched events/periods offer a local launch.".into()},
        Err(e)=>e,
    };
}
fn pause(s:&mut App,id:i64){
    if let Some(ctx)=run::context(s){
        if s.store.write(|db|model::disable(db,&ctx,id,wall_now())).is_some(){
            s.board.workflow.trigger_setup.preview=None;
            s.board.workflow.trigger_setup.words="Paused. Pending authority held; no retry.".into();
        }
    }
}
fn label(words:impl Into<String>,k:&Kit)->El{text(words.into()).font(face(12.0,500.0).lh(17.0)).color(k.c.text_muted).wrap()}
fn head(words:impl Into<String>,k:&Kit)->El{text(words.into()).font(face(14.0,650.0)).color(k.c.text_base).wrap()}
fn field(label_text:&str,key:&str,value:&TextEdit,edit:fn(&mut App)->&mut TextEdit,k:&Kit)->El{
    col().w_full().gap(4.0).child(label(label_text,k)).child(TextInput::new(value).label(label_text).placeholder(label_text).width(None).on_edit(edit).build(k).key(key.to_owned()))
}
pub(super) fn mode_words(mode:&model::Mode)->String{match mode{
    model::Mode::Every{minutes}=>format!("Every {minutes} minutes after enable"),
    model::Mode::Daily{minute}=>format!("Daily at {:02}:{:02} local time",minute/60,minute%60),
    model::Mode::File{folder,extension,hourly}=>format!("Folder: {folder}\nFilename extension: {extension} · At most {hourly} local launches per hour"),
}}
pub(super) fn source_words(launch:&model::Launch)->String{
    if let Some(period)=&launch.period{format!("Scheduled local period {period}")}
    else{format!("Matched {} file(s) in chosen folder. Names are local metadata only.",launch.files.len())}
}
pub(super) fn view(s:&App,k:&Kit,d:&graph::Definition,revision:i64)->El{
    let setup=&s.board.workflow.trigger_setup;let canvas=s.store.canvas;
    let mut body=col().w_full().gap(8.0).padding(12.0)
        .child(head("Workflow trigger · local launch only",k))
        .child(label("A match creates one local offer in Notch. Nothing is sent to any model until you explicitly open the offer, enter current text and Start live. Each output requires another exact Accept.",k));
    if let Some(c)=configured(s,canvas){
        body=body.child(head(if c.enabled{"Enabled"}else{"Paused / held"},k)).child(label(mode_words(&c.spec.mode),k))
            .child(label(format!("Bound Canvas revision {} · Bot {} · skill v{}",c.spec.revision,c.spec.binding.name,c.spec.binding.version),k));
        if c.enabled{let id=c.id;body=body.child(btn(None,"Pause trigger",Look::Danger,true,k).key("workflow-trigger-pause").on_press(move|s:&mut App|pause(s,id)));}
        if let Ok(Some(reason))=s.store.read(|db|model::latest_hold(db,canvas)){body=body.child(label(reason,k));}
    }
    if let Some(ctx)=run::context(s){
        for launch in s.store.read(|db|model::pending(db,&ctx,wall_now())).unwrap_or_default().into_iter().filter(|r|r.spec.canvas==canvas){
            let reference=launch.reference();let dismiss_ref=reference.clone();
            body=body.child(head(format!("Launch #{}",launch.id),k)).child(label(source_words(&launch),k));
            if !launch.files.is_empty(){body=body.child(label(launch.files.join("\n"),k));}
            body=body.child(row().gap(6.0).child(btn(None,"Review launch",Look::Primary,true,k).key(format!("workflow-launch-review-{}",launch.id))
                .on_press(move|s:&mut App|super::canvas_workflow_view::open_trigger_launch(s,reference.clone())))
                .child(btn(None,"Dismiss launch",Look::Outline,true,k).key(format!("workflow-launch-dismiss-{}",launch.id)).on_press(move|s:&mut App|{dismiss(s,&dismiss_ref);})));
        }
    }
    let mut footer=row().gap(6.0);
    if let Some(p)=&setup.preview{
        let destination=p.binding.model.base.clone().unwrap_or_else(||p.binding.model.provider.clone());
        body=body.child(head("Review exact trigger permission",k))
            .child(label(format!("Current workspace · {}\nSaved Canvas #{} revision {}",p.root,p.canvas,p.revision),k))
            .child(label(mode_words(&p.mode),k))
            .child(label(format!("Bot {} · approved skill v{} · selected model {} ({})",p.binding.name,p.binding.version,p.binding.model.model,destination),k))
            .child(label("No old event replay; no file content read, no filenames forwarded, no background provider call. A future launch waits for your fresh explicit input and approval.",k));
        footer=footer.child(btn(None,"Enable trigger",Look::Primary,true,k).key("workflow-trigger-enable").on_press(enable))
            .child(btn(None,"Cancel setup review",Look::Ghost,true,k).key("workflow-trigger-cancel").on_press(|s:&mut App|s.board.workflow.trigger_setup.preview=None));
    }else{
        match setup.source{
            Some(graph::Trigger::File)=>{
                body=body.child(field("Existing folder (full path)","workflow-trigger-folder",&setup.folder,|s|&mut s.board.workflow.trigger_setup.folder,k))
                    .child(field("Local launches per hour (1–24)","workflow-trigger-hourly",&setup.hourly,|s|&mut s.board.workflow.trigger_setup.hourly,k))
                    .child(label("Uses only the saved filename extension filter and local OS metadata. No keyword or file contents.",k));
            }
            Some(graph::Trigger::Schedule)=>{
                body=body.child(btn(None,if setup.daily{"Daily at local time"}else{"Every N minutes"},Look::Outline,true,k).key("workflow-trigger-period-kind")
                    .on_press(|s:&mut App|{let f=&mut s.board.workflow.trigger_setup;f.daily=!f.daily;f.timing=TextEdit::new(if f.daily{"09:00"}else{"30"});}))
                    .child(field(if setup.daily{"Local time HH:MM"}else{"Interval minutes (30–1440)"},"workflow-trigger-time",&setup.timing,|s|&mut s.board.workflow.trigger_setup.timing,k));
            }
            None=>body=body.child(label("Save one valid File or Schedule trigger first.",k)),
        }
        let d=d.clone();
        footer=footer.child(btn(None,"Review trigger",Look::Primary,true,k).key("workflow-trigger-preview").on_press(move|s:&mut App|preview(s,canvas,revision,d.clone())));
    }
    footer=footer.child(btn(None,"Back to workflow",Look::Ghost,true,k).key("workflow-trigger-back").on_press(|s:&mut App|s.board.workflow.trigger_setup=Setup::default()));
    col().key("workflow-trigger-setup").w_full().h_full().pt(54.0).px(12.0).pb(8.0).gap(8.0)
        .child(col().key("workflow-trigger-scroll").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(body))
        .child(label(setup.words.clone(),k)).child(footer)
}

#[cfg(test)]
#[cfg(any(windows,target_os="linux"))]
mod tests{
    use super::*;
    use crate::{Page,bots::{Fleet,Origin,Procedure,ModelRef}};
    use super::super::{canvas_workflow_view,notch_alert,island,notch,test_model};
    use std::time::Instant;
    fn click(rt:&mut rune::Runtime<App>,key:&str){
        for _ in 0..6{rt.frame(1.0/60.0);}
        let r=rt.elements().iter().find(|e|e.key.as_deref()==Some(key)).unwrap_or_else(||panic!("missing actual control {key}")).rect;
        let(x,y)=(r[0]+r[2]/2.0,r[1]+r[3]/2.0);rt.pointer_move(x,y);for _ in 0..4{rt.frame(1.0/60.0);}
        let r=rt.elements().iter().find(|e|e.key.as_deref()==Some(key)).expect("still visible after hover").rect;
        let(x,y)=(r[0]+r[2]/2.0,r[1]+r[3]/2.0);rt.pointer_move(x,y);rt.pointer_down(x,y);rt.pointer_up(x,y);rt.frame(1.0/60.0);
    }
    fn tick(rt:&mut rune::Runtime<App>){
        rt.update(|s,tx|{poll(s,tx);canvas_workflow_view::tick(s,tx);});rt.frame(1.0/60.0);std::thread::sleep(Duration::from_millis(20));
    }
    fn wait(rt:&mut rune::Runtime<App>,mut ready:impl FnMut(&App)->bool){
        let until=Instant::now()+Duration::from_secs(8);
        while !ready(&rt.state){assert!(Instant::now()<until,"actual workflow state missing; store {:?}",rt.state.store.error);tick(rt);}
    }
    struct MainGuard(bool);
    impl Drop for MainGuard{fn drop(&mut self){crate::MAIN_OPEN.store(self.0,std::sync::atomic::Ordering::Relaxed);let _=crate::take_notch_jump();if let Ok(mut slot)=PUMP.lock(){*slot=None;}}}
    #[test]
    fn real_os_file_event_actual_setup_notch_launch_and_fresh_model_action_approval(){
        let _env=super::super::migration_gate_tests::ENV.lock().unwrap_or_else(|e|e.into_inner());
        let _main_guard=MainGuard(crate::MAIN_OPEN.swap(true,std::sync::atomic::Ordering::Relaxed));
        let _=crate::take_notch_jump();
        let root=tempfile::tempdir().unwrap();let folder=tempfile::tempdir().unwrap();
        let mut app=crate::test_app(root.path());let(base,inbox)=test_model::receiver_with_usage();
        for(k,v)in[("native.onboarded","1"),("provider.kind","ollama"),("provider.name","Trigger QA"),("provider.url",&base),("provider.model","trigger-fake")]{test_model::write(&mut app,k,v);}
        let canvas=app.store.canvas;
        let(bot,skill,version,digest)=app.store.write(|db|{
            let mut fleet=Fleet::load(db)?;let bot=fleet.add(db,"Real trigger QA".into(),"PRIVATE_PROFILE_443".into())?;
            let(skill,version)=fleet.publish_manual_skill(db,root.path(),bot,None,None,&Procedure{name:"QA launch".into(),purpose:"Use exact supplied text".into(),steps:vec!["Return one sentence".into()],..Default::default()},&Origin{manual:true,..Default::default()},None)?;
            let(_,digest)=fleet.approved_skill_markdown(db,bot,skill)?.unwrap();Ok((bot,skill,version,digest))
        }).unwrap();
        let to=ModelRef{provider:"custom".into(),via:"custom".into(),model:"trigger-fake".into(),base:Some(base)};
        let def=graph::Definition{nodes:vec![
            graph::Node{id:1,label:"File trigger".into(),kind:graph::Kind::Trigger{source:graph::Trigger::File,pattern:".xlsx".into()}},
            graph::Node{id:2,label:"Bot Step".into(),kind:graph::Kind::BotStep{bot_id:bot,skill:format!("managed:{skill}:{version}:{digest}"),cloud_model:format!("local|{}",serde_json::to_string(&to).unwrap()),sample:"PRIVATE_SAMPLE_443".into(),fail_sample:false}},
            graph::Node{id:3,label:"Note".into(),kind:graph::Kind::Action{output:graph::Action::Note,title:"Triggered QA receipt".into()}}],edges:vec![graph::Edge{from:1,to:2,route:graph::Route::Next},graph::Edge{from:2,to:3,route:graph::Route::Next}],hop_limit:8,timeout_ms:30000};
        app.store.write(|db|{graph::save(db,canvas,0,&def)?;vestra_core::create_note(db,"Private QA".into(),"Inbox".into(),String::new(),"PRIVATE_WORKSPACE_443".into(),None,None)?;Ok(())}).unwrap();
        app.page=Page::Canvas;
        let mut main=rune::Runtime::new(app,crate::view,(1000.,680.),rune::Env::new(true,1.));
        click(&mut main,"workflow-mode");click(&mut main,"workflow-trigger-settings");
        click(&mut main,"workflow-trigger-folder");assert!(main.state.board.workflow.trigger_setup.folder.focused);
        main.paste(folder.path().to_str().unwrap());main.frame(1./60.);
        click(&mut main,"workflow-trigger-preview");assert!(main.state.board.workflow.trigger_setup.preview.is_some(),"{}",main.state.board.workflow.trigger_setup.words);
        assert!(main.state.store.read(|db|model::config(db,canvas)).unwrap().is_none());test_model::nothing(&inbox);
        click(&mut main,"workflow-trigger-enable");
        let cfg=main.state.store.read(|db|model::config(db,canvas)).unwrap().unwrap();assert!(cfg.enabled);
        click(&mut main,"workflow-trigger-back");
        wait(&mut main,|_|PUMP.lock().is_ok_and(|p|p.as_ref().is_some_and(|p|p.watchers.running()==1)));
        // Windows launches the blocking OS read in a spawned thread. Give it
        // a brief settle before writing real disposable files.
        std::thread::sleep(Duration::from_millis(300));
        let idle_revision=main.state.store.revision();
        for _ in 0..5{tick(&mut main);}
        assert_eq!(main.state.store.revision(),idle_revision,"idle file watch neither writes nor reloads workspace");
        assert!(PUMP.lock().is_ok_and(|p|p.as_ref().is_some_and(|p|p.next_due.is_none())),"idle OS watcher has no scheduled polling wake");
        std::fs::write(folder.path().join("ignore.txt"),"PRIVATE_WRONG_FILE_BYTES_443").unwrap();
        std::fs::write(folder.path().join("PRIVATE_FILENAME_443.xlsx"),"PRIVATE_FILE_BYTES_443").unwrap();
        std::thread::sleep(Duration::from_millis(250));
        std::fs::write(folder.path().join("SECOND_PRIVATE_443.xlsx"),"SECOND_PRIVATE_BYTES_443").unwrap();
        wait(&mut main,|s|next_launch(s).is_some());
        let ctx=run::context(&main.state).unwrap();
        let mut files=next_launch(&main.state).unwrap().files;files.sort();assert_eq!(files,vec!["PRIVATE_FILENAME_443.xlsx","SECOND_PRIVATE_443.xlsx"]);
        assert!(main.state.store.read(|db|live::active(db,&ctx)).unwrap().is_none());
        test_model::nothing(&inbox);
        let launch=next_launch(&main.state).unwrap();
        let mut na=crate::test_app(root.path());na.notch=true;notch_alert::tick(&mut na,&mut Tx::default());
        assert!(matches!(na.island.card.alert().map(|a|a.what),Some(notch_alert::What::WorkflowLaunch(..))));
        let mut notch_rt=rune::Runtime::new(na,crate::view,(780.,430.),rune::Env::new(true,1.));
        std::thread::sleep(Duration::from_millis(850));click(&mut notch_rt,"notch-workflow-launch-review");
        let jump=crate::take_notch_jump().expect("physical Notch launch sent actual main jump");
        assert!(matches!(jump,crate::NotchJump::WorkflowLaunch(id,_) if id==launch.id));
        main.update(|s,_tx|crate::refresh_main(s,Some(jump)));
        main.frame(1./60.);
        // No matched file name, file bytes or old data is prefilled into the live request.
        click(&mut main,"workflow-review-live");
        assert!(main.state.board.workflow.live.preview.is_none());
        assert!(main.state.board.workflow.live.words.contains("enter current typed input"));
        test_model::nothing(&inbox);
        click(&mut main,"workflow-input");main.paste("QA CURRENT EXPLICIT INPUT 443");main.frame(1./60.);
        click(&mut main,"workflow-review-live");assert!(main.state.board.workflow.live.preview.is_some(),"{}",main.state.board.workflow.live.words);
        test_model::nothing(&inbox);
        click(&mut main,"workflow-start-live");
        wait(&mut main,|s|run::current(s).is_some_and(|r|r.attempt.is_some()));
        let call=test_model::next(&inbox);assert_eq!(call.prompt(),"QA CURRENT EXPLICIT INPUT 443");
        assert!(call.system().contains("Return one sentence"));assert!(!call.all().contains("PRIVATE_"));
        let consumed=main.state.store.read(|db|model::get(db,launch.id)).unwrap().unwrap();
        assert_eq!(consumed.phase,model::Phase::Consumed);assert!(consumed.run.is_some());
        assert!(next_launch(&main.state).is_none());
        call.reply.send("Actual triggered synthetic note.".into()).unwrap();
        wait(&mut main,|s|run::current(s).is_some_and(|r|r.phase==live::Phase::Waiting));
        assert_eq!(main.state.store.read(|db|db.query_row("SELECT count(*) FROM notes",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),1);
        std::thread::sleep(Duration::from_millis(1050));notch_rt.state.store.reload();notch_alert::tick(&mut notch_rt.state,&mut Tx::default());
        notch_rt.invalidate();notch_rt.frame(1./60.);
        std::thread::sleep(Duration::from_millis(850));click(&mut notch_rt,"notch-workflow-review");
        let until=Instant::now()+Duration::from_secs(2);
        while notch_rt.state.island.shell.expansion()<1.0&&Instant::now()<until{
            std::thread::sleep(Duration::from_millis(16));island::advance_test_animation(&mut notch_rt.state,&mut Tx::default());notch_rt.invalidate();notch_rt.frame(1./60.);
        }
        assert_eq!(notch_rt.state.island.detail==Some(notch::Detail::Workflow),true);
        click(&mut notch_rt,"workflow-review-accept");
        wait(&mut main,|s|!s.board.workflow.live.running());
        let done=main.state.store.read(|db|live::get(db,consumed.run.unwrap())).unwrap().unwrap();assert_eq!(done.phase,live::Phase::Done);
        assert_eq!(vestra_core::get_note(main.state.store.reader().unwrap(),done.receipt.unwrap().id).unwrap().body,"Actual triggered synthetic note.");
        test_model::nothing(&inbox);
        click(&mut main,"workflow-trigger-settings");click(&mut main,"workflow-trigger-pause");
        assert!(!main.state.store.read(|db|model::config(db,canvas)).unwrap().unwrap().enabled);
        std::fs::write(folder.path().join("PAUSED_PRIVATE_443.xlsx"),"still private").unwrap();tick(&mut main);
        assert!(next_launch(&main.state).is_none());test_model::nothing(&inbox);
        assert_eq!(std::fs::read_to_string(folder.path().join("PRIVATE_FILENAME_443.xlsx")).unwrap(),"PRIVATE_FILE_BYTES_443");
    }
}

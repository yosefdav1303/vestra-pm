use super::*;
use crate::{bots::{Fleet,Origin,Procedure,ModelRef},bots::events::{FileEvent,Change}};
use graph::{Action,Definition,Node,Kind,Edge,Route,Trigger};
const T:u64=1_800_000_000_000;
struct Fixture{root:tempfile::TempDir,folder:tempfile::TempDir,db:Connection,ctx:live::Context,canvas:i64,revision:i64,def:Definition,bind:live::Bind}
fn fixture(source:Trigger)->Fixture{
    let root=tempfile::tempdir().unwrap();let folder=tempfile::tempdir().unwrap();
    vestra_core::ensure_layout(root.path()).unwrap();let mut db=vestra_core::open_database(&vestra_core::database_path(root.path())).unwrap();
    let mut fleet=Fleet::load(&db).unwrap();let bot=fleet.add(&mut db,"Trigger QA Bot".into(),"PRIVATE PROFILE NEVER SEND".into()).unwrap();
    let(skill,version)=fleet.publish_manual_skill(&mut db,root.path(),bot,None,None,&Procedure{name:"QA launch".into(),purpose:"Format current data only".into(),steps:vec!["Return one sentence".into()],..Default::default()},&Origin{manual:true,..Default::default()},None).unwrap();
    let(_,skill_digest)=fleet.approved_skill_markdown(&db,bot,skill).unwrap().unwrap();
    let model=ModelRef{provider:"custom".into(),via:"custom".into(),model:"fake".into(),base:Some("http://127.0.0.1:11434".into())};
    for (k,v) in [("provider.kind","ollama"),("provider.url","http://127.0.0.1:11434"),("provider.model","fake")]{vestra_core::write_setting(&db,k,v).unwrap();}
    let bind=live::Bind{bot,name:"Trigger QA Bot".into(),project:None,off:String::new(),skill,version,skill_digest,model,route_digest:live::digest("exact synthetic route")};
    let def=Definition{nodes:vec![
        Node{id:1,label:"Trigger".into(),kind:Kind::Trigger{source,pattern:if source==Trigger::File{".xlsx".into()}else{"Review schedule".into()}}},
        Node{id:2,label:"Bot".into(),kind:Kind::BotStep{bot_id:bot,skill:bind.skill_ref(),cloud_model:bind.model_ref(),sample:"NEVER SEND SAMPLE".into(),fail_sample:false}},
        Node{id:3,label:"Action".into(),kind:Kind::Action{output:Action::Note,title:"Triggered result".into()}}],edges:vec![Edge{from:1,to:2,route:Route::Next},Edge{from:2,to:3,route:Route::Next}],hop_limit:8,timeout_ms:30000};
    let canvas=vestra_core::create_canvas(&db,"Trigger QA").unwrap().id;let revision=graph::save(&mut db,canvas,0,&def).unwrap();
    let ctx=live::Context{root:root.path().canonicalize().unwrap().display().to_string(),session:"trigger-test-session".into(),now:1000};
    Fixture{root,folder,db,ctx,canvas,revision,def,bind}
}
fn enable(f:&Fixture,mode:Mode)->Config{
    let r=arm(&f.db,&f.ctx,f.canvas,f.revision,&f.def,&f.bind,mode,T);assert!(r.is_ok(),"explicit opt-in must work: {r:?}");r.unwrap()
}
fn file_mode(f:&Fixture,hourly:u32)->Mode{Mode::File{folder:f.folder.path().canonicalize().unwrap().display().to_string(),extension:".xlsx".into(),hourly}}
fn event(c:&Config,name:&str)->FileEvent{FileEvent{job:watch_id(c).unwrap(),name:name.into(),change:Change::Modified}}
fn notes(f:&Fixture)->i64{f.db.query_row("SELECT count(*) FROM notes",[],|r|r.get(0)).unwrap()}
fn no_legacy_jobs(f:&Fixture){
    let count:i64=f.db.query_row("SELECT count(*) FROM bot_jobs",[],|r|r.get(0)).unwrap();assert_eq!(count,0);
    let fleet=Fleet::load(&f.db).unwrap();assert!(fleet.jobs.is_empty(),"ordinary existing reader sees no shadow run");
}
#[test]
fn explicit_schedule_due_once_local_offer_and_atomic_fresh_launch(){
    let f=fixture(Trigger::Schedule);
    assert_eq!(stage_due(&f.db,&f.ctx,T).unwrap(),0);
    let c=enable(&f,Mode::Every{minutes:30});assert!(c.enabled);
    assert_eq!(stage_due(&f.db,&f.ctx,T+1_799_999).unwrap(),0);
    assert_eq!(stage_due(&f.db,&f.ctx,T+1_800_000).unwrap(),1);
    assert_eq!(stage_due(&f.db,&f.ctx,T+1_800_000).unwrap(),0);
    let launch=pending(&f.db,&f.ctx,T+1_800_000).unwrap().pop().unwrap();
    assert!(launch.period.is_some());assert!(launch.files.is_empty());assert_eq!(launch.phase,Phase::Pending);
    assert!(live::active(&f.db,&f.ctx).unwrap().is_none());assert_eq!(notes(&f),0);
    assert!(consume(&f.db,&f.ctx,&launch.reference(),&f.def,&f.bind,"",T+1_800_000).is_err());
    let mut wrong=launch.reference();wrong.digest="tampered".into();
    assert!(consume(&f.db,&f.ctx,&wrong,&f.def,&f.bind,"explicit current input",T+1_800_000).is_err());
    let run=consume(&f.db,&f.ctx,&launch.reference(),&f.def,&f.bind,"explicit current input",T+1_800_000).unwrap();
    let settled=get(&f.db,launch.id).unwrap().unwrap();assert_eq!(settled.phase,Phase::Consumed);assert_eq!(settled.run,Some(run.id));
    assert!(consume(&f.db,&f.ctx,&launch.reference(),&f.def,&f.bind,"duplicate",T+1_800_001).is_err());
    assert_eq!(notes(&f),0);assert!(run.attempt.is_none());no_legacy_jobs(&f);
}
#[test]
fn filtered_real_batch_debounces_deduplicates_and_hourly_cap_never_claims_absent_row(){
    let f=fixture(Trigger::File);let c=enable(&f,file_mode(&f,1));
    assert_eq!(stage_due(&f.db,&f.ctx,T+10_000).unwrap(),0,"no actual pending row");
    assert!(!observe(&f.db,&f.ctx,&event(&c,"ignore.txt"),T+10_001).unwrap());
    assert!(!observe(&f.db,&f.ctx,&event(&c,"../outside.xlsx"),T+10_002).unwrap());
    assert!(observe(&f.db,&f.ctx,&event(&c,"first.xlsx"),T+10_100).unwrap());
    assert!(observe(&f.db,&f.ctx,&event(&c,"second.XLSX"),T+10_800).unwrap());
    assert!(observe(&f.db,&f.ctx,&event(&c,"first.xlsx"),T+11_100).unwrap());
    assert_eq!(stage_due(&f.db,&f.ctx,T+13_099).unwrap(),0);
    assert_eq!(stage_due(&f.db,&f.ctx,T+13_100).unwrap(),1);
    let p=pending(&f.db,&f.ctx,T+13_100).unwrap().pop().unwrap();assert_eq!(p.files,vec!["first.xlsx","second.XLSX"]);assert!(p.period.is_none());
    assert_eq!(stage_due(&f.db,&f.ctx,T+20_000).unwrap(),0);
    reject(&f.db,&f.ctx,&p.reference(),T+20_000).unwrap();assert_eq!(get(&f.db,p.id).unwrap().unwrap().phase,Phase::Rejected);
    assert!(observe(&f.db,&f.ctx,&event(&c,"third.xlsx"),T+20_001).unwrap());
    assert_eq!(stage_due(&f.db,&f.ctx,T+22_001).unwrap(),0,"cap reached");
    assert!(pending(&f.db,&f.ctx,T+22_001).unwrap().is_empty());
    assert!(live::active(&f.db,&f.ctx).unwrap().is_none());assert_eq!(notes(&f),0);no_legacy_jobs(&f);
}
#[test]
fn restart_restore_hold_and_explicit_reenable_only_new_event(){
    let f=fixture(Trigger::File);let c=enable(&f,file_mode(&f,4));
    observe(&f.db,&f.ctx,&event(&c,"old.xlsx"),T+1).unwrap();assert_eq!(stage_due(&f.db,&f.ctx,T+2001).unwrap(),1);
    let old=pending(&f.db,&f.ctx,T+2001).unwrap().pop().unwrap();
    observe(&f.db,&f.ctx,&event(&c,"unclaimed.xlsx"),T+2002).unwrap();
    let mut reboot=f.ctx.clone();reboot.session="fresh-session".into();
    assert_eq!(stage_due(&f.db,&reboot,T+10001).unwrap(),0);
    assert!(pending(&f.db,&reboot,T+10001).unwrap().is_empty());assert_eq!(get(&f.db,old.id).unwrap().unwrap().phase,Phase::Held);
    assert!(consume(&f.db,&reboot,&old.reference(),&f.def,&f.bind,"never",T+10001).is_err());
    assert!(observe(&f.db,&reboot,&event(&c,"new.xlsx"),T+10002).unwrap());assert_eq!(stage_due(&f.db,&reboot,T+12002).unwrap(),1);
    let fresh=pending(&f.db,&reboot,T+12002).unwrap().pop().unwrap();assert_eq!(fresh.files,vec!["new.xlsx"]);
    assert_eq!(hold_copied(&f.db,T+12003).unwrap(),1);
    assert!(!config(&f.db,f.canvas).unwrap().unwrap().enabled);
    assert_eq!(get(&f.db,fresh.id).unwrap().unwrap().phase,Phase::Held);
    assert!(consume(&f.db,&reboot,&fresh.reference(),&f.def,&f.bind,"never",T+12003).is_err());
    assert!(!observe(&f.db,&reboot,&event(&c,"disabled.xlsx"),T+12004).unwrap());
    let rearmed=arm(&f.db,&reboot,f.canvas,f.revision,&f.def,&f.bind,file_mode(&f,4),T+12005).unwrap();
    assert!(rearmed.epoch>c.epoch);assert_ne!(watch_id(&rearmed).unwrap(),watch_id(&c).unwrap());assert!(!observe(&f.db,&reboot,&event(&c,"stale-watcher.xlsx"),T+12006).unwrap());assert_eq!(stage_due(&f.db,&reboot,T+12006).unwrap(),0);
    assert!(observe(&f.db,&reboot,&event(&rearmed,"newly-enabled.xlsx"),T+12007).unwrap());
    assert_eq!(stage_due(&f.db,&reboot,T+14007).unwrap(),1);
    assert_eq!(pending(&f.db,&reboot,T+14007).unwrap().pop().unwrap().files,vec!["newly-enabled.xlsx"]);assert_eq!(notes(&f),0);no_legacy_jobs(&f);
}
#[test]
fn exact_scope_edit_permission_model_root_and_expiry_block_launch(){
    for reason in ["skill","definition","permission","route","root","expiry","disable"]{
        let mut f=fixture(Trigger::File);let c=enable(&f,file_mode(&f,4));
        observe(&f.db,&f.ctx,&event(&c,"source.xlsx"),T+1).unwrap();assert_eq!(stage_due(&f.db,&f.ctx,T+2001).unwrap(),1);
        let p=pending(&f.db,&f.ctx,T+2001).unwrap().pop().unwrap();
        let mut ctx=f.ctx.clone();let mut time=T+2002;
        match reason{
            "skill"=>{let folder=crate::bots::skill_files::managed_folder(f.root.path(),f.bind.bot,f.bind.skill).unwrap().unwrap();std::fs::write(folder.join("SKILL.md"),"Unapproved edit").unwrap();}
            "definition"=>{f.def.nodes[2].label="Edited".into();graph::save(&mut f.db,f.canvas,f.revision,&f.def).unwrap();}
            "permission"=>{f.db.execute("UPDATE bots SET builtins_off='schedules' WHERE id=?1",[f.bind.bot]).unwrap();}
            "route"=>{vestra_core::write_setting(&f.db,"provider.url","http://127.0.0.1:9999").unwrap();}
            "root"=>ctx.root.push_str("-other"),
            "expiry"=>time=p.expires,
            "disable"=>disable(&f.db,&ctx,c.id,time).unwrap(),
            _=>unreachable!()
        }
        assert!(consume(&f.db,&ctx,&p.reference(),&f.def,&f.bind,"explicit current data",time).is_err(),"{reason}");
        assert_eq!(notes(&f),0,"{reason}");assert!(live::active(&f.db,&f.ctx).unwrap().is_none(),"{reason}");no_legacy_jobs(&f);
    }
}

#[test]
fn shared_daily_period_skips_past_enable_slot_and_claims_future_day_once(){
    use chrono::{Local,TimeZone};
    let f=fixture(Trigger::Schedule);
    let arm_time=Local.with_ymd_and_hms(2026,12,27,10,30,0).single().unwrap().timestamp_millis() as u64;
    let before=Local.with_ymd_and_hms(2026,12,28,9,59,59).single().unwrap().timestamp_millis() as u64;
    let due=Local.with_ymd_and_hms(2026,12,28,10,0,0).single().unwrap().timestamp_millis() as u64;
    let c=arm(&f.db,&f.ctx,f.canvas,f.revision,&f.def,&f.bind,Mode::Daily{minute:600},arm_time).unwrap();
    assert_eq!(c.last_period.as_deref(),Some("2026-12-27"));
    assert_eq!(stage_due(&f.db,&f.ctx,arm_time).unwrap(),0);
    assert_eq!(stage_due(&f.db,&f.ctx,before).unwrap(),0);
    assert_eq!(stage_due(&f.db,&f.ctx,due).unwrap(),1);
    assert_eq!(stage_due(&f.db,&f.ctx,due+1).unwrap(),0);
    assert_eq!(pending(&f.db,&f.ctx,due).unwrap().pop().unwrap().period.as_deref(),Some("2026-12-28"));
    assert!(live::active(&f.db,&f.ctx).unwrap().is_none());no_legacy_jobs(&f);
}
#[test]
fn monotonic_debounce_does_not_fire_early_on_wall_clock_jump_and_failed_claim_is_atomic(){
    let f=fixture(Trigger::File);let c=enable(&f,file_mode(&f,4));
    observe(&f.db,&f.ctx,&event(&c,"clock.xlsx"),T+1).unwrap();
    assert_eq!(stage_due_at(&f.db,&f.ctx,T+2000,T+100_000).unwrap(),0);
    assert_eq!(stage_due_at(&f.db,&f.ctx,T+2001,T+100_001).unwrap(),1);
    let p=pending(&f.db,&f.ctx,T+100_001).unwrap().pop().unwrap();
    let existing=live::start(&f.db,&f.ctx,f.canvas,f.revision,&f.def,&f.bind,"manual only").unwrap();
    assert!(consume(&f.db,&f.ctx,&p.reference(),&f.def,&f.bind,"fresh input",T+100_002).is_err());
    assert_eq!(get(&f.db,p.id).unwrap().unwrap().phase,Phase::Pending);assert!(get(&f.db,p.id).unwrap().unwrap().run.is_none());
    live::stop(&f.db,&f.ctx,existing.id,"manual stop").unwrap();
    assert!(consume(&f.db,&f.ctx,&p.reference(),&f.def,&f.bind,"fresh input",T+100_003).is_ok());
    assert_eq!(notes(&f),0);no_legacy_jobs(&f);
}

/// Combined M2 boundary: an armed schedule creates only the exact launch
/// intent. Consuming that intent does not authorize the actual file; that
/// requires a second exact approved output claim, once, under the same Run.
#[test]
fn scheduled_text_export_requires_separate_exact_approval_and_make_receipt(){
    for output in [Action::Word,Action::Markdown]{
        let mut f=fixture(Trigger::Schedule);
        f.def.nodes[2].kind=Kind::Action{output,title:"Triggered exact text export".into()};
        f.revision=graph::save(&mut f.db,f.canvas,f.revision,&f.def).unwrap();
        enable(&f,Mode::Every{minutes:30});
        let due=T+1_800_000;
        assert_eq!(stage_due(&f.db,&f.ctx,due).unwrap(),1);
        let launch=pending(&f.db,&f.ctx,due).unwrap().pop().unwrap();
        let exports=f.root.path().join("Exports");
        let empty=||{
            assert_eq!(std::fs::read_dir(&exports).unwrap().count(),0);
            assert!(vestra_core::read_setting(&f.db,"native.make.v1").unwrap().is_none());
            assert_eq!(notes(&f),0);
        };
        empty();
        let run=consume(&f.db,&f.ctx,&launch.reference(),&f.def,&f.bind,"current synthetic input",due).unwrap();
        assert!(consume(&f.db,&f.ctx,&launch.reference(),&f.def,&f.bind,"again",due).is_err());
        empty();
        let route=&f.bind.route_digest;
        live::advance(&f.db,&f.ctx,run.id,1,Some(2),route).unwrap();
        live::claim(&f.db,&f.ctx,run.id,2,route).unwrap();
        live::settle(&f.db,&f.ctx,run.id,2,route,Some(crate::bots::routine_models::TokenUsage{input:Some(3),output:Some(2),total:Some(5)})).unwrap();
        live::advance(&f.db,&f.ctx,run.id,2,Some(3),route).unwrap();
        let held=live::propose(&f.db,&f.ctx,run.id,3,route,"Synthetic model text, not a command").unwrap();
        let preview=held.pending.clone().unwrap();let spec=preview.file.as_ref().unwrap();
        empty();
        assert!(live::decide(&f.db,&f.ctx,run.id,"stale review digest",route,true).is_err());
        empty();
        let saved=live::decide(&f.db,&f.ctx,run.id,&preview.digest,route,true).unwrap();
        assert_eq!(saved.phase,live::Phase::Done);
        let receipt=saved.receipt.unwrap();let file=receipt.file.unwrap();
        assert_eq!(std::fs::read_dir(&exports).unwrap().count(),1);
        let data=std::fs::read(exports.join(&spec.name)).unwrap();
        assert_eq!(super::super::canvas_workflow_export::sha(&data),file.output_sha256);
        assert_eq!(file.output_sha256,spec.expected_sha256);
        let rows:serde_json::Value=serde_json::from_str(&vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap()).unwrap();
        let rows=rows.as_array().unwrap();assert_eq!(rows.len(),1);
        assert_eq!(rows[0]["id"].as_i64(),Some(receipt.id));assert!(rows[0]["chat"].is_null()&&rows[0]["turn"].is_null());
        assert_eq!(rows[0]["origin"]["Workflow"]["run"].as_i64(),Some(run.id));
        assert_eq!(rows[0]["review_sha256"].as_str(),Some(preview.digest.as_str()));
        assert_eq!(rows[0]["output_sha256"].as_str(),Some(file.output_sha256.as_str()));
        assert!(live::decide(&f.db,&f.ctx,run.id,&preview.digest,route,true).is_err());
        assert_eq!(std::fs::read_dir(exports).unwrap().count(),1);assert_eq!(notes(&f),0);
    }
}

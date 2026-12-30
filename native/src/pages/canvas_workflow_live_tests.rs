use super::*;
use crate::bots::{Fleet,Origin,Procedure};
use super::graph::{Node,Edge,Route,Trigger};

struct Fixture {root:tempfile::TempDir,db:Connection,ctx:Context,canvas:i64,revision:i64,def:Definition,bind:Bind}
fn fixture(output:Action)->Fixture{
    let root=tempfile::tempdir().unwrap();vestra_core::ensure_layout(root.path()).unwrap();
    let mut db=vestra_core::open_database(&vestra_core::database_path(root.path())).unwrap();
    let mut fleet=Fleet::load(&db).unwrap();
    let bot=fleet.add(&mut db,"Synthetic Workflow Bot".into(),"Do not include this instruction".into()).unwrap();
    let (skill,version)=fleet.publish_manual_skill(&mut db,root.path(),bot,None,None,&Procedure{name:"Synthetic format".into(),purpose:"Summarize typed sample".into(),steps:vec!["Return one short sentence".into()],..Default::default()},&Origin{manual:true,..Default::default()},None).unwrap();
    let (_,skill_digest)=fleet.approved_skill_markdown(&db,bot,skill).unwrap().unwrap();
    let model=ModelRef{provider:"custom".into(),via:"custom".into(),model:"fake".into(),base:Some("http://127.0.0.1:11434".into())};
    for (key,val) in [("provider.kind","ollama"),("provider.url","http://127.0.0.1:11434"),("provider.model","fake")]{vestra_core::write_setting(&db,key,val).unwrap();}
    let bind=Bind{bot,name:"Synthetic Workflow Bot".into(),project:None,off:"".into(),skill,version,skill_digest,model,route_digest:digest("synthetic resolved route")};
    let def=Definition{nodes:vec![
        Node{id:1,label:"File trigger".into(),kind:Kind::Trigger{source:Trigger::File,pattern:".xlsx".into()}},
        Node{id:2,label:"Bot step".into(),kind:Kind::BotStep{bot_id:bot,skill:bind.skill_ref(),cloud_model:bind.model_ref(),sample:"Never send sample fallback".into(),fail_sample:false}},
        Node{id:3,label:"Action".into(),kind:Kind::Action{output,title:"Synthetic workflow result".into()}},
    ],edges:vec![Edge{from:1,to:2,route:Route::Next},Edge{from:2,to:3,route:Route::Next}],hop_limit:8,timeout_ms:30000};
    let canvas=vestra_core::create_canvas(&db,"Synthetic workflow").unwrap().id;
    let revision=graph::save(&mut db,canvas,0,&def).unwrap();
    let ctx=Context{root:root.path().canonicalize().unwrap().display().to_string(),session:"synthetic-session-1".into(),now:1000};
    Fixture{root,db,ctx,canvas,revision,def,bind}
}
fn start_run(f:&Fixture)->Run{
    let result=start(&f.db,&f.ctx,f.canvas,f.revision,&f.def,&f.bind,"synthetic.xlsx");
    assert!(result.is_ok(),"live manual start expected: {result:?}");result.unwrap()
}
fn proposal(f:&Fixture)->Run{
    let run=start_run(f);
    let route=&f.bind.route_digest;
    advance(&f.db,&f.ctx,run.id,1,Some(2),route).unwrap();
    claim(&f.db,&f.ctx,run.id,2,route).unwrap();
    assert!(claim(&f.db,&f.ctx,run.id,2,route).is_err(),"no duplicate provider claim");
    settle(&f.db,&f.ctx,run.id,2,route,Some(TokenUsage{input:Some(3),output:Some(2),total:Some(5)})).unwrap();
    advance(&f.db,&f.ctx,run.id,2,Some(3),route).unwrap();
    propose(&f.db,&f.ctx,run.id,3,route,"Provider output, not a command").unwrap()
}
fn notes(f:&Fixture)->i64{f.db.query_row("SELECT COUNT(*) FROM notes",[],|r|r.get(0)).unwrap()}
#[test]
fn exact_fresh_accept_one_note_and_at_most_one_durable_receipt(){
    let f=fixture(Action::Note); let run=proposal(&f);let p=run.pending.as_ref().unwrap();
    assert_eq!(run.phase,Phase::Waiting);assert_eq!(notes(&f),0);assert_eq!(p.body,"Provider output, not a command");
    assert!(decide(&f.db,&f.ctx,run.id,"wrong digest",&f.bind.route_digest,true).is_err());
    assert_eq!(notes(&f),0);
    let done=decide(&f.db,&f.ctx,run.id,&p.digest,&f.bind.route_digest,true).unwrap();
    assert_eq!(done.phase,Phase::Done);assert_eq!(notes(&f),1);
    assert_eq!(done.attempt.unwrap().usage.total,Some(5));
    let receipt=done.receipt.unwrap();let note=vestra_core::get_note(&f.db,receipt.id).unwrap();
    assert_eq!(receipt.output,Action::Note);assert_eq!(note.title,"Synthetic workflow result");assert_eq!(note.body,p.body);
    assert!(decide(&f.db,&f.ctx,run.id,&p.digest,&f.bind.route_digest,true).is_err());assert_eq!(notes(&f),1);
    assert!(get(&f.db,run.id).unwrap().unwrap().pending.is_none());
}
#[test]
fn rejection_stop_and_provider_failure_never_write_or_advance(){
    let f=fixture(Action::Note);let r=proposal(&f);
    let rejected=decide(&f.db,&f.ctx,r.id,&r.pending.unwrap().digest,&f.bind.route_digest,false).unwrap();
    assert_eq!(rejected.phase,Phase::Rejected);assert!(rejected.receipt.is_none());assert_eq!(notes(&f),0);
    let r=start_run(&f);advance(&f.db,&f.ctx,r.id,1,Some(2),&f.bind.route_digest).unwrap();
    claim(&f.db,&f.ctx,r.id,2,&f.bind.route_digest).unwrap();
    assert!(start(&f.db,&f.ctx,f.canvas,f.revision,&f.def,&f.bind,"duplicate").is_err());
    stop(&f.db,&f.ctx,r.id,"Stopped by user").unwrap();
    assert!(settle(&f.db,&f.ctx,r.id,2,&f.bind.route_digest,Some(TokenUsage::default())).is_err());
    assert!(advance(&f.db,&f.ctx,r.id,2,Some(3),&f.bind.route_digest).is_err());assert_eq!(notes(&f),0);
    let r=start_run(&f);advance(&f.db,&f.ctx,r.id,1,Some(2),&f.bind.route_digest).unwrap();
    claim(&f.db,&f.ctx,r.id,2,&f.bind.route_digest).unwrap();
    let failed=settle(&f.db,&f.ctx,r.id,2,&f.bind.route_digest,None).unwrap();
    assert_eq!(failed.phase,Phase::Error);assert_eq!(failed.attempt.unwrap().usage.total,None);
    assert!(advance(&f.db,&f.ctx,r.id,2,Some(3),&f.bind.route_digest).is_err());assert_eq!(notes(&f),0);
}
#[test]
fn stale_skill_definition_route_root_restart_and_deadline_cannot_approve(){
    for reason in ["skill","definition","route","root","restart","deadline"]{
        let mut f=fixture(Action::Note);let run=proposal(&f);let p=run.pending.unwrap();
        let mut ctx=f.ctx.clone();let mut route=f.bind.route_digest.clone();
        match reason{
            "skill"=>{let folder=crate::bots::skill_files::managed_folder(f.root.path(),f.bind.bot,f.bind.skill).unwrap().unwrap();std::fs::write(folder.join("SKILL.md"),"Unapproved content").unwrap();}
            "definition"=>{f.def.nodes[2].label="Edited".into();graph::save(&mut f.db,f.canvas,f.revision,&f.def).unwrap();}
            "route"=>{vestra_core::write_setting(&f.db,"provider.url","http://127.0.0.1:9999").unwrap();route=digest("new route");}
            "root"=>{ctx.root.push_str("-copy");}
            "restart"=>{ctx.session="new-session".into();assert_eq!(recover(&f.db,&ctx).unwrap(),1);}
            "deadline"=>{ctx.now=run.deadline;assert_eq!(recover(&f.db,&ctx).unwrap(),1);}
            _=>unreachable!()
        }
        assert!(decide(&f.db,&ctx,run.id,&p.digest,&route,true).is_err(),"{reason}");
        assert_eq!(notes(&f),0,"{reason}");assert!(get(&f.db,run.id).unwrap().unwrap().receipt.is_none(),"{reason}");
    }
}
#[test]
fn notification_waits_for_exact_accept_and_closes_once_exports_fail_closed(){
    let f=fixture(Action::Notch);let r=proposal(&f);assert!(notices(&f.db,&f.ctx).unwrap().is_empty());
    let p=r.pending.unwrap();let done=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap();
    assert_eq!(done.receipt.as_ref().unwrap().output,Action::Notch);
    assert_eq!(notices(&f.db,&f.ctx).unwrap().len(),1);assert_eq!(notes(&f),0);
    close_notice(&f.db,&f.ctx,r.id).unwrap();assert!(notices(&f.db,&f.ctx).unwrap().is_empty());
    assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
    let f=fixture(Action::Pptx);assert!(supported(&f.def).is_err());
    assert!(start(&f.db,&f.ctx,f.canvas,f.revision,&f.def,&f.bind,"test").is_err());
    assert!(active(&f.db,&f.ctx).unwrap().is_none());
}

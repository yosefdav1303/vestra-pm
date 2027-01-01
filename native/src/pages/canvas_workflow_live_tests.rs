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
const EXCEL_BODY:&str=r#"{"headers":["Item","Qty"],"rows":[["Paku & baut",123],["0001",-7]]}"#;
fn proposal(f:&Fixture)->Run{proposal_body(f,if f.def.nodes.iter().any(|n|matches!(&n.kind,Kind::Action{output:Action::Excel,..})){EXCEL_BODY}else{"Provider output, not a command"})}
fn proposal_body(f:&Fixture,body:&str)->Run{
    let run=start_run(f);
    let route=&f.bind.route_digest;
    advance(&f.db,&f.ctx,run.id,1,Some(2),route).unwrap();
    claim(&f.db,&f.ctx,run.id,2,route).unwrap();
    assert!(claim(&f.db,&f.ctx,run.id,2,route).is_err(),"no duplicate provider claim");
    settle(&f.db,&f.ctx,run.id,2,route,Some(TokenUsage{input:Some(3),output:Some(2),total:Some(5)})).unwrap();
    advance(&f.db,&f.ctx,run.id,2,Some(3),route).unwrap();
    propose(&f.db,&f.ctx,run.id,3,route,body).unwrap()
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
    let f=fixture(Action::Excel);assert!(supported(&f.def).is_ok(),"bounded Excel terminal must be supported");
    let disabled=Bind{off:"workspace".into(),..f.bind.clone()};assert!(permits(&f.def,&disabled).is_err());
    assert!(active(&f.db,&f.ctx).unwrap().is_none());
}

// RED: the approved host Word route must publish a real local file AND its
// exact non-chat Make receipt only after consuming the fresh reviewed action.
#[test]
fn reviewed_word_workflow_commits_actual_file_and_exact_non_chat_make_once(){
    use sha2::{Digest,Sha256};
    let f=fixture(Action::Word);
    assert!(supported(&f.def).is_ok(),"reviewed bounded Word workflow must be supported instead of failing preflight");
    let r=proposal(&f);let p=r.pending.as_ref().unwrap();
    let exports=f.root.path().join("Exports");
    assert_eq!(std::fs::read_dir(&exports).unwrap().count(),0);
    assert!(vestra_core::read_setting(&f.db,"native.make.v1").unwrap().is_none());
    assert!(decide(&f.db,&f.ctx,r.id,"wrong",&f.bind.route_digest,true).is_err());
    assert_eq!(std::fs::read_dir(&exports).unwrap().count(),0);
    let done=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap();
    assert_eq!(done.phase,Phase::Done);
    let receipt=done.receipt.unwrap();assert_eq!(receipt.output,Action::Word);
    let paths=std::fs::read_dir(&exports).unwrap().map(|e|e.unwrap().path()).collect::<Vec<_>>();
    assert_eq!(paths.len(),1);assert_eq!(paths[0].extension().and_then(|x|x.to_str()),Some("docx"));
    let bytes=std::fs::read(&paths[0]).unwrap();
    let text=super::super::assistant_docs::docx(bytes.clone()).unwrap();
    assert!(text.contains("Synthetic workflow result")&&text.contains("Provider output, not a command"),"{text}");
    let raw=vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap();
    let rows:serde_json::Value=serde_json::from_str(&raw).unwrap();
    let rows=rows.as_array().unwrap();assert_eq!(rows.len(),1);
    assert_eq!(rows[0]["id"].as_i64(),Some(receipt.id));
    assert!(rows[0]["chat"].is_null()&&rows[0]["turn"].is_null(),"no fabricated chat for workflow output");
    assert_eq!(rows[0]["output_sha256"].as_str(),Some(format!("{:x}",Sha256::digest(&bytes)).as_str()));
    assert_eq!(rows[0]["review_sha256"].as_str(),Some(p.digest.as_str()));
    assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
    assert_eq!(std::fs::read_dir(&exports).unwrap().count(),1);
    assert_eq!(vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap(),raw);
}


#[test]
fn reviewed_pptx_workflow_commits_exact_editable_text_only_slides_without_replay(){
    use std::io::{Cursor,Read};
    let f=fixture(Action::Pptx);
    assert!(supported(&f.def).is_ok(),"reviewed bounded PPTX workflow must be supported instead of failing preflight");
    let disabled=Bind{off:"workspace".into(),..f.bind.clone()};
    assert!(permits(&f.def,&disabled).is_err(),"workspace-off must deny PPTX output");
    // Even model text that looks like a chart request is rendered literally as
    // an unverified editable draft, not inferred as verified source data.
    let body="## Synthetic facts & decisions\nObserved synthetic result\n| Period | Actual | Forecast |\n| --- | --- | --- |\n| Q1 | 100 | |\n| Q2 | | 125.5 |\nSource: unverified model text\nAssumptions: sample only";
    let r=proposal_body(&f,body);
    let p=r.pending.as_ref().unwrap();
    let spec=p.file.as_ref().unwrap();
    assert!(spec.name.ends_with(".pptx"));
    assert_eq!(spec.source_sha256,export::sha(body.as_bytes()));
    assert_eq!(p.body,body);assert!(export_paths(&f).is_empty());no_make(&f);
    assert!(decide(&f.db,&f.ctx,r.id,"wrong",&f.bind.route_digest,true).is_err());
    assert!(export_paths(&f).is_empty());no_make(&f);
    let done=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap();
    assert_eq!(done.phase,Phase::Done);
    let receipt=done.receipt.as_ref().unwrap();
    let file=receipt.file.as_ref().unwrap();
    assert_eq!(receipt.output,Action::Pptx);
    assert_eq!(&file.spec,spec);
    assert_eq!(file.output_sha256,spec.expected_sha256);
    let paths=export_paths(&f);assert_eq!(paths.len(),1);
    let bytes=std::fs::read(&paths[0]).unwrap();
    assert_eq!(export::sha(&bytes),spec.expected_sha256);
    // The reviewed artifact must be a real Office package of editable text,
    // not a Markdown file renamed to PPTX or an image-only slide.
    let mut z=zip::ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
    let names=z.file_names().map(str::to_owned).collect::<Vec<_>>();
    assert!(names.iter().any(|n|n=="ppt/presentation.xml"));
    assert!(names.iter().any(|n|n=="[Content_Types].xml"));
    assert!(!names.iter().any(|n|n.starts_with("ppt/charts/")||n.starts_with("ppt/embeddings/")||n.starts_with("ppt/media/")));
    let mut slide_text=String::new();
    for n in names.iter().filter(|n|n.starts_with("ppt/slides/slide")&&n.ends_with(".xml")){
        z.by_name(n).unwrap().read_to_string(&mut slide_text).unwrap();
    }
    assert!(slide_text.contains("<a:t>Synthetic facts &amp; decisions</a:t>"));
    assert!(slide_text.contains("Observed synthetic result")&&slide_text.contains("125.5"));
    assert!(slide_text.contains("Model-provided figures are not independently verified"));
    drop(z);
    let raw=vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap();
    let rows:serde_json::Value=serde_json::from_str(&raw).unwrap();
    assert_eq!(rows.as_array().unwrap().len(),1);
    assert_eq!(rows[0]["format"],"pptx");assert_eq!(rows[0]["id"].as_i64(),Some(receipt.id));
    assert!(rows[0]["chat"].is_null()&&rows[0]["turn"].is_null());
    assert_eq!(rows[0]["output_sha256"].as_str(),Some(spec.expected_sha256.as_str()));
    assert_eq!(rows[0]["review_sha256"].as_str(),Some(p.digest.as_str()));
    assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
    assert_eq!(export_paths(&f).len(),1);
    assert_eq!(vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap(),raw);
    let mut app=crate::test_app(f.root.path());
    let fingerprint=super::super::bot_make::root_fingerprint(&app).unwrap();
    super::super::bot_make::open_item(&mut app,receipt.id,fingerprint);
    assert!(app.bot_ui.make.preview.as_ref().is_some_and(|(id,text)|*id==receipt.id&&text.contains("Observed synthetic result")&&text.contains("not independently verified")),"{:?}",app.bot_ui.make.error);
    std::fs::write(&paths[0],b"tampered synthetic file").unwrap();
    super::super::bot_make::open_item(&mut app,receipt.id,fingerprint);
    assert!(app.bot_ui.make.preview.is_none()&&app.bot_ui.make.error.is_some());
    assert_eq!(notes(&f),0);
}

fn export_paths(f:&Fixture)->Vec<std::path::PathBuf>{
    std::fs::read_dir(f.root.path().join("Exports")).unwrap().map(|e|e.unwrap().path()).collect()
}
fn no_make(f:&Fixture){assert!(vestra_core::read_setting(&f.db,"native.make.v1").unwrap().is_none());}
#[test]
fn markdown_exact_text_and_three_formats_reject_stop_stale_and_restart_before_publication(){
    for output in [Action::Word,Action::Markdown,Action::Pptx,Action::Excel]{
        for reason in ["reject","stop","root","route","revision","skill","deadline","restart","tampered_body","tampered_name"]{
            let mut f=fixture(output);let r=proposal(&f);let p=r.pending.clone().unwrap();
            assert!(p.file.is_some());assert!(export_paths(&f).is_empty());no_make(&f);
            let mut ctx=f.ctx.clone();let mut route=f.bind.route_digest.clone();
            match reason{
                "reject"=>{let done=decide(&f.db,&ctx,r.id,&p.digest,&route,false).unwrap();assert_eq!(done.phase,Phase::Rejected);}
                "stop"=>{let done=stop(&f.db,&ctx,r.id,"Stop before approval").unwrap();assert_eq!(done.phase,Phase::Stopped);}
                "root"=>{ctx.root.push_str("-restored");}
                "route"=>{route=digest("different provider route");}
                "revision"=>{f.def.nodes[2].label="Changed workflow".into();graph::save(&mut f.db,f.canvas,f.revision,&f.def).unwrap();}
                "skill"=>{let folder=crate::bots::skill_files::managed_folder(f.root.path(),f.bind.bot,f.bind.skill).unwrap().unwrap();std::fs::write(folder.join("SKILL.md"),"Changed unapproved skill").unwrap();}
                "deadline"=>{ctx.now=r.deadline;assert_eq!(recover(&f.db,&ctx).unwrap(),1);}
                "restart"=>{ctx.session="other session".into();assert_eq!(recover(&f.db,&ctx).unwrap(),1);}
                "tampered_body"=>{let mut changed=r.clone();changed.pending.as_mut().unwrap().body="Unreviewed body".into();save(&f.db,&changed).unwrap();}
                "tampered_name"=>{let mut changed=r.clone();changed.pending.as_mut().unwrap().file.as_mut().unwrap().name="unexpected.docx".into();save(&f.db,&changed).unwrap();}
                _=>unreachable!(),
            }
            assert!(decide(&f.db,&ctx,r.id,&p.digest,&route,true).is_err(),"{output:?} {reason}");
            assert!(export_paths(&f).is_empty(),"{reason}");no_make(&f);
            assert!(get(&f.db,r.id).unwrap().unwrap().receipt.is_none(),"{reason}");
        }
    }
    let f=fixture(Action::Markdown);let r=proposal(&f);let p=r.pending.clone().unwrap();
    let spec=p.file.clone().unwrap();assert!(spec.name.ends_with(".md"));
    let done=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap();
    let file=done.receipt.as_ref().unwrap().file.as_ref().unwrap();
    let data=std::fs::read(f.root.path().join("Exports").join(&spec.name)).unwrap();
    assert_eq!(data,b"# Synthetic workflow result\n\nProvider output, not a command");
    assert_eq!(file.spec, spec);assert_eq!(file.output_sha256,export::sha(&data));
    assert_eq!(file.input_sha256,r.input_digest);
    assert_eq!(file.request_sha256,r.attempt.unwrap().request_digest.unwrap());
    assert_eq!(export_paths(&f).len(),1);
    let f=fixture(Action::Excel);no_make(&f);
}
#[test]
fn exact_occupied_output_refused_and_durable_claim_is_not_replayed_after_stop_or_restart(){
    for output in [Action::Word,Action::Pptx,Action::Excel]{
        let f=fixture(output);let r=proposal(&f);let p=r.pending.clone().unwrap();
        let path=f.root.path().join("Exports").join(&p.file.as_ref().unwrap().name);
        std::fs::write(&path,b"User's pre-existing synthetic file").unwrap();
        assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
        assert_eq!(std::fs::read(&path).unwrap(),b"User's pre-existing synthetic file");no_make(&f);
        let failed=get(&f.db,r.id).unwrap().unwrap();
        assert_eq!(failed.phase,Phase::Error);assert!(failed.receipt.is_none()&&failed.publication.is_some()&&failed.pending.is_none());
        assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
    }
    for stop_claim in [true,false]{
        let f=fixture(Action::Markdown);let r=proposal(&f);let p=r.pending.clone().unwrap();
        let claimed=claim_export(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest).unwrap();
        assert_eq!(claimed.phase,Phase::Publishing);assert!(claimed.publication.is_some());
        assert!(export_paths(&f).is_empty());no_make(&f);
        if stop_claim{assert_eq!(stop(&f.db,&f.ctx,r.id,"Stop before next transaction").unwrap().phase,Phase::Interrupted);}
        else{let mut ctx=f.ctx.clone();ctx.session="restarted".into();assert_eq!(recover(&f.db,&ctx).unwrap(),1);}
        assert!(complete_export(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,Instant::now()).is_err());
        assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
        assert!(export_paths(&f).is_empty());no_make(&f);
        let held=get(&f.db,r.id).unwrap().unwrap();assert_eq!(held.phase,Phase::Interrupted);assert!(held.receipt.is_none()&&held.publication.is_some()&&held.pending.is_none());
    }
}
#[test]
fn actual_published_orphan_is_held_and_make_and_workflow_receipt_rollback_together(){
    for failure in ["ledger","run"]{
        let f=fixture(Action::Markdown);let r=proposal(&f);let p=r.pending.clone().unwrap();
        let spec=p.file.clone().unwrap();let path=f.root.path().join("Exports").join(&spec.name);
        let sql=if failure=="ledger"{"CREATE TRIGGER qa_abort_export BEFORE INSERT ON settings WHEN NEW.key='native.make.v1' BEGIN SELECT RAISE(ABORT,'synthetic ledger failure'); END;"}
            else{"CREATE TRIGGER qa_abort_export BEFORE UPDATE ON canvas_workflow_live_runs WHEN NEW.phase='done' BEGIN SELECT RAISE(ABORT,'synthetic receipt failure'); END;"};
        f.db.execute_batch(sql).unwrap();
        let err=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap_err();assert!(err.contains("unconfirmed"),"{err}");
        assert!(path.is_file(),"actual file published before injected DB completion fault");
        assert_eq!(export::sha(&std::fs::read(&path).unwrap()),spec.expected_sha256);
        no_make(&f);
        let held=get(&f.db,r.id).unwrap().unwrap();
        assert_eq!(held.phase,Phase::Interrupted);assert!(held.receipt.is_none()&&held.publication.is_some()&&held.pending.is_none());
        f.db.execute_batch("DROP TRIGGER qa_abort_export").unwrap();
        assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
        let ctx=Context{session:"reopened".into(),..f.ctx.clone()};recover(&f.db,&ctx).unwrap();
        assert_eq!(export_paths(&f).len(),1);no_make(&f);
    }
}
#[cfg(unix)]
#[test]
fn linked_exports_is_refused_after_review_without_writing_outside_workspace(){
    let f=fixture(Action::Markdown);let r=proposal(&f);let p=r.pending.clone().unwrap();
    let exports=f.root.path().join("Exports");let original=f.root.path().join("original-exports");
    std::fs::rename(&exports,&original).unwrap();let outside=tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("sentinel.txt"),b"external synthetic sentinel").unwrap();
    std::os::unix::fs::symlink(outside.path(),&exports).unwrap();
    assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(),1);
    assert_eq!(std::fs::read(outside.path().join("sentinel.txt")).unwrap(),b"external synthetic sentinel");
    no_make(&f);assert!(get(&f.db,r.id).unwrap().unwrap().receipt.is_none());
}
#[test]
fn committed_workflow_file_reopens_in_make_and_tamper_or_restored_root_denies_access(){
    let f=fixture(Action::Markdown);let r=proposal(&f);let p=r.pending.clone().unwrap();
    let done=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap();let receipt=done.receipt.unwrap();
    let spec=receipt.file.unwrap().spec;let path=f.root.path().join("Exports").join(&spec.name);
    let bytes=std::fs::read(&path).unwrap();
    // The configured root may use a noncanonical but identical path (notably
    // Windows ordinary drive paths vs canonical extended paths).
    let alias=f.root.path().join("Exports").join("..");
    assert_eq!(alias.canonicalize().unwrap(),f.root.path().canonicalize().unwrap());
    let mut app=crate::test_app(&alias);let fingerprint=super::super::bot_make::root_fingerprint(&app).unwrap();
    super::super::bot_make::open_item(&mut app,receipt.id,fingerprint);
    assert!(app.bot_ui.make.preview.as_ref().is_some_and(|(id,words)|*id==receipt.id&&words.contains("Provider output, not a command")),"{:?}",app.bot_ui.make.error);
    std::fs::write(&path,b"tampered workflow output").unwrap();
    super::super::bot_make::open_item(&mut app,receipt.id,fingerprint);
    assert!(app.bot_ui.make.preview.is_none()&&app.bot_ui.make.error.is_some());
    std::fs::write(&path,&bytes).unwrap();drop(app);
    f.db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    let copy=tempfile::tempdir().unwrap();vestra_core::ensure_layout(copy.path()).unwrap();
    std::fs::copy(vestra_core::database_path(f.root.path()),vestra_core::database_path(copy.path())).unwrap();
    std::fs::copy(&path,copy.path().join("Exports").join(&spec.name)).unwrap();
    let mut restored=crate::test_app(copy.path());let new_root=super::super::bot_make::root_fingerprint(&restored).unwrap();
    assert_ne!(fingerprint,new_root);
    super::super::bot_make::open_item(&mut restored,receipt.id,fingerprint);
    assert!(restored.bot_ui.make.selected.is_none(),"old Notch root cannot open new workspace");
    super::super::bot_make::open_item(&mut restored,receipt.id,new_root);
    assert!(restored.bot_ui.make.preview.is_none()&&restored.bot_ui.make.error.as_ref().is_some_and(|e|e.contains("different workspace")));
    assert_eq!(std::fs::read(&path).unwrap(),bytes);
}

#[test]
fn exact_workflow_make_older_source_and_confirmed_removal_preserve_other_output_and_receipt(){
    let f=fixture(Action::Markdown);
    let first=proposal(&f);let p=first.pending.clone().unwrap();
    let done=decide(&f.db,&f.ctx,first.id,&p.digest,&f.bind.route_digest,true).unwrap();
    let receipt=done.receipt.unwrap();let id=receipt.id;
    let first_path=f.root.path().join("Exports").join(&receipt.file.as_ref().unwrap().spec.name);
    let later=proposal(&f);let p2=later.pending.clone().unwrap();
    let done2=decide(&f.db,&f.ctx,later.id,&p2.digest,&f.bind.route_digest,true).unwrap();
    let other=done2.receipt.unwrap();let other_path=f.root.path().join("Exports").join(&other.file.as_ref().unwrap().spec.name);
    assert_ne!(id,other.id);assert_ne!(first_path,other_path);assert!(first_path.is_file()&&other_path.is_file());
    vestra_core::write_setting(&f.db,"native.onboarded","1").unwrap();
    vestra_core::write_setting(&f.db,"native.bot_intro","1").unwrap();
    let mut app=crate::test_app(f.root.path());let root=super::super::bot_make::root_fingerprint(&app).unwrap();
    super::super::bot_make::open_item(&mut app,id,root);
    let mut rt=rune::Runtime::new(app,crate::view,(1440.,1000.),rune::Env::new(true,1.));
    fn click(rt:&mut rune::Runtime<crate::App>,key:&str){
        for _ in 0..12{rt.frame(1./60.);}
        let r=rt.elements().into_iter().find(|e|!e.exiting&&e.key.as_deref()==Some(key)).unwrap_or_else(||panic!("missing {key}")).rect;
        let(x,y)=(r[0]+r[2]/2.,r[1]+r[3]/2.);
        assert!(x>=0.&&x<1440.&&y>=0.&&y<1000.,"{key} outside viewport {r:?}");
        rt.pointer_move(x,y);rt.pointer_down(x,y);rt.pointer_up(x,y);for _ in 0..12{rt.frame(1./60.);}
    }
    click(&mut rt,&format!("make-source-{id}"));
    let source=rt.accessibility_json().to_string();
    assert!(source.contains(&format!("Exact historical workflow receipt • Canvas #{} / run #{} / node #3",f.canvas,first.id)), "{source}");
    assert!(!source.contains(&format!("Exact historical workflow receipt • Canvas #{} / run #{} / node #3",f.canvas,later.id)));
    click(&mut rt,&format!("make-delete-{id}"));
    assert!(first_path.is_file()&&other_path.is_file(),"confirmation alone cannot delete output");
    click(&mut rt,&format!("make-confirm-{id}"));
    assert!(!first_path.exists(),"physical exact removal deletes first output");
    assert!(other_path.is_file(),"different workflow output preserved");
    let rows:serde_json::Value=serde_json::from_str(&vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap()).unwrap();
    let rows=rows.as_array().unwrap();
    assert!(rows.iter().find(|r|r["id"].as_i64()==Some(id)).unwrap()["removed_at"].as_i64().is_some());
    assert!(rows.iter().find(|r|r["id"].as_i64()==Some(other.id)).unwrap()["removed_at"].is_null());
    assert_eq!(get(&f.db,first.id).unwrap().unwrap().receipt,Some(receipt));
    assert!(decide(&f.db,&f.ctx,first.id,&p.digest,&f.bind.route_digest,true).is_err());
    assert!(!first_path.exists());
}

#[test]
fn actual_claim_token_indexes_same_origin_once_and_rollback_retains_no_fake_receipt(){
    let f=fixture(Action::Word);let run=proposal(&f);let p=run.pending.clone().unwrap();
    claim_export(&f.db,&f.ctx,run.id,&p.digest,&f.bind.route_digest).unwrap();
    let result:Result<(),String>=vestra_core::immediate_write(&f.db,|db|{
        let (held,_)=current(db,&f.ctx,run.id,&f.bind.route_digest,Phase::Publishing)?;
        let p=held.pending.clone().ok_or(STALE)?;let claim=claimed(&held,&p,&p.digest)?;
        let published=export::publish(Path::new(&held.root),held.id,p.node,&p.title,&p.body,p.output,&claim.spec).map_err(|e|e.message)?;
        let token=VerifiedClaimedExport{run:&held,preview:&p,claim:&claim,published:&published};
        let a=super::super::bot_make::index_workflow(db,&token)?;
        let b=super::super::bot_make::index_workflow(db,&token)?;assert_eq!(a,b);
        let ledger=vestra_core::read_setting(db,"native.make.v1")?.unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&ledger).unwrap().as_array().unwrap().len(),1);
        Err("synthetic completion rollback".into())
    });
    assert_eq!(result.unwrap_err(),"synthetic completion rollback");
    no_make(&f);assert_eq!(export_paths(&f).len(),1);
    let new=Context{session:"restarted".into(),..f.ctx.clone()};assert_eq!(recover(&f.db,&new).unwrap(),1);
    assert_eq!(get(&f.db,run.id).unwrap().unwrap().phase,Phase::Interrupted);
    assert!(decide(&f.db,&f.ctx,run.id,&p.digest,&f.bind.route_digest,true).is_err());
    no_make(&f);assert_eq!(export_paths(&f).len(),1);
}

#[test]
fn reviewed_excel_workflow_commits_literal_typed_table_once(){
    use std::io::{Cursor,Read};
    let f=fixture(Action::Excel);
    assert!(supported(&f.def).is_ok(),"reviewed structured Excel workflow must be supported");
    let r=proposal_body(&f,EXCEL_BODY);let p=r.pending.as_ref().unwrap();
    let spec=p.file.as_ref().unwrap();
    assert!(spec.name.ends_with(".xlsx"));assert_eq!(p.body,EXCEL_BODY);
    assert_eq!(spec.source_sha256,export::sha(EXCEL_BODY.as_bytes()));
    assert!(export_paths(&f).is_empty());no_make(&f);
    let exact=export::validate(spec,r.id,p.node,&p.title,&p.body,p.output).unwrap();
    assert_eq!(exact,export::validate(spec,r.id,p.node,&p.title,&p.body,p.output).unwrap());
    assert!(decide(&f.db,&f.ctx,r.id,"wrong",&f.bind.route_digest,true).is_err());
    let done=decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).unwrap();
    let receipt=done.receipt.as_ref().unwrap();
    assert_eq!(done.phase,Phase::Done);assert_eq!(receipt.output,Action::Excel);
    let paths=export_paths(&f);assert_eq!(paths.len(),1);
    let bytes=std::fs::read(&paths[0]).unwrap();assert_eq!(bytes,exact);
    assert_eq!(export::sha(&bytes),spec.expected_sha256);
    let mut z=zip::ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
    let names=z.file_names().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(names.len(),5,"only five internal worksheet/package members: {names:?}");
    assert!(names.iter().any(|n|n=="xl/workbook.xml"));
    assert!(!names.iter().any(|n|n.starts_with("xl/externalLinks/")||n.starts_with("xl/charts/")||n.contains("vbaProject")));
    for name in names.iter().filter(|n|n.ends_with(".rels")){
        let mut xml=String::new();z.by_name(name).unwrap().read_to_string(&mut xml).unwrap();assert!(!xml.contains("TargetMode"));
    }
    let mut xml=String::new();z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains(r#"<c r="A2" t="inlineStr"><is><t xml:space="preserve">Paku &amp; baut</t>"#));
    assert!(xml.contains(r#"<c r="B2" t="n"><v>123</v></c>"#));
    assert!(xml.contains(r#"<c r="A3" t="inlineStr"><is><t xml:space="preserve">0001</t>"#));
    assert!(xml.contains(r#"<c r="B3" t="n"><v>-7</v></c>"#));
    assert!(!xml.contains("<f")&&!xml.contains("hyperlink"));drop(z);
    let text=super::super::assistant_docs::xlsx(bytes.clone()).unwrap();
    assert!(text.contains("Draft (unverified)")&&text.contains("Paku & baut")&&text.contains("0001"));
    let raw=vestra_core::read_setting(&f.db,"native.make.v1").unwrap().unwrap();
    let rows:serde_json::Value=serde_json::from_str(&raw).unwrap();
    assert_eq!(rows.as_array().unwrap().len(),1);assert_eq!(rows[0]["format"],"xlsx");
    assert_eq!(rows[0]["output_sha256"].as_str(),Some(spec.expected_sha256.as_str()));
    assert_eq!(rows[0]["review_sha256"].as_str(),Some(p.digest.as_str()));
    assert!(rows[0]["chat"].is_null()&&rows[0]["turn"].is_null());
    assert!(decide(&f.db,&f.ctx,r.id,&p.digest,&f.bind.route_digest,true).is_err());assert_eq!(export_paths(&f).len(),1);
    let mut app=crate::test_app(f.root.path());let fingerprint=super::super::bot_make::root_fingerprint(&app).unwrap();
    super::super::bot_make::open_item(&mut app,receipt.id,fingerprint);
    assert!(app.bot_ui.make.preview.as_ref().is_some_and(|(id,text)|*id==receipt.id&&text.contains("0001")),"{:?}",app.bot_ui.make.error);
    std::fs::write(&paths[0],b"tampered synthetic file").unwrap();super::super::bot_make::open_item(&mut app,receipt.id,fingerprint);
    assert!(app.bot_ui.make.preview.is_none()&&app.bot_ui.make.error.is_some());assert_eq!(notes(&f),0);
}

#[test]
fn excel_rejects_ambiguous_or_formula_data_without_publication(){
    let invalid=[
        r#"{"headers":["A"],"rows":[["=1+1"]]}"#,
        r#"{"headers":["A"],"rows":[[" @formula"]]}"#,
        r#"{"headers":["+A"],"rows":[[1]]}"#,
        r#"{"headers":["A"],"rows":[[1.5]]}"#,
        r#"{"headers":["A"],"rows":[[1234567890123456]]}"#,
        r#"{"headers":["A"],"rows":[[null]]}"#,
        r#"{"headers":["A"],"rows":[[true]]}"#,
        r#"{"headers":["A"],"rows":[[{"x":1}]]}"#,
        r#"{"headers":["A","a"],"rows":[[1,2]]}"#,
        r#"{"headers":["A"],"headers":["B"],"rows":[[1]]}"#,
        r#"{"headers":["A","B"],"rows":[[1]]}"#,
        r#"{"headers":["A"],"rows":[[1]],"formula":"=1+1"}"#,
        r#"{"headers":["A"],"rows":[["_x0041_"]]}"#,
        "Here is a table: 1",
    ];
    let f=fixture(Action::Excel);
    for body in invalid{
        let r=start_run(&f);let route=&f.bind.route_digest;
        advance(&f.db,&f.ctx,r.id,1,Some(2),route).unwrap();
        claim(&f.db,&f.ctx,r.id,2,route).unwrap();
        settle(&f.db,&f.ctx,r.id,2,route,Some(TokenUsage::default())).unwrap();
        advance(&f.db,&f.ctx,r.id,2,Some(3),route).unwrap();
        assert!(propose(&f.db,&f.ctx,r.id,3,route,body).is_err(),"accepted invalid table {body}");
        let held=get(&f.db,r.id).unwrap().unwrap();
        assert!(held.pending.is_none()&&held.receipt.is_none());assert!(export_paths(&f).is_empty());no_make(&f);
        stop(&f.db,&f.ctx,r.id,"invalid model table refused").unwrap();
    }
}

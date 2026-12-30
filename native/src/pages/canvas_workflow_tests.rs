use super::*;
use std::time::{Duration, Instant};

fn sample() -> Definition {
    Definition {
        nodes: vec![
            Node { id: 1, label: "File trigger".into(), kind: Kind::Trigger { source: Trigger::File, pattern: ".xlsx".into() } },
            Node { id: 2, label: "Bot".into(), kind: Kind::BotStep { bot_id: 7, skill: "Review".into(), cloud_model: "Economy".into(), sample: "Synthetic result".into(), fail_sample: false } },
            Node { id: 3, label: "Create Note".into(), kind: Kind::Action { output: Action::Note, title: "Review draft".into() } },
        ],
        edges: vec![Edge { from: 1, to: 2, route: Route::Next }, Edge { from: 2, to: 3, route: Route::Next }],
        hop_limit: 8, timeout_ms: 10_000,
    }
}
fn status(run:&DryRun,id:u32) -> Option<Status> { run.steps.iter().find(|s|s.id==id).map(|s|s.status.clone()) }
fn finish(run:&mut DryRun, start:Instant) {
    for n in 1..=50 { run.tick(start+Duration::from_millis(n*100)); if run.done { break; } }
}

#[test]
fn actual_dry_run_follows_edges_and_previews_action_without_a_write() {
    let d=sample(); let now=Instant::now();
    assert_eq!(validate(&d),Ok(1));
    let mut run=DryRun::start(&d,"sample.xlsx",now).unwrap();
    assert_eq!(status(&run,1),Some(Status::Running));
    assert_eq!(status(&run,2),Some(Status::Idle));
    run.tick(now+Duration::from_millis(200));
    assert_eq!(status(&run,1),Some(Status::Success));
    assert_eq!(status(&run,2),Some(Status::Running));
    assert_eq!(status(&run,3),Some(Status::Idle));
    run.tick(now+Duration::from_millis(400));
    assert_eq!(status(&run,2),Some(Status::Success));
    assert_eq!(status(&run,3),Some(Status::Running));
    finish(&mut run, now);
    assert!(run.done);
    assert_eq!(status(&run,3),Some(Status::Success));
    let preview=&run.steps.iter().find(|s|s.id==3).unwrap().detail;
    assert!(preview.contains("Preview only") && preview.contains("Accept"));
}

#[test]
fn second_step_error_stops_downstream_and_stop_never_resumes() {
    let mut d=sample();
    if let Kind::BotStep { fail_sample, .. }=&mut d.nodes[1].kind { *fail_sample=true; }
    let now=Instant::now();
    let mut r=DryRun::start(&d,"sample.xlsx",now).unwrap(); finish(&mut r,now);
    assert_eq!(status(&r,1),Some(Status::Success)); assert_eq!(status(&r,2),Some(Status::Error)); assert_eq!(status(&r,3),Some(Status::Idle));
    assert!(r.done);
    let mut r=DryRun::start(&sample(),"sample.xlsx",now).unwrap();
    r.stop(now+Duration::from_millis(1)); finish(&mut r,now);
    assert_eq!(status(&r,1),Some(Status::Error)); assert_eq!(status(&r,2),Some(Status::Idle));
}

#[test]
fn invalid_graph_and_host_bounds_fail_closed() {
    let mut d=sample(); d.edges[1].to=1;
    assert!(validate(&d).is_err());
    let mut d=sample(); d.edges[1].to=999;
    assert!(validate(&d).is_err());
    let mut d=sample(); d.nodes.push(d.nodes[0].clone());
    assert!(validate(&d).is_err());
    let mut d=sample(); d.timeout_ms=MAX_TIMEOUT_MS+1;
    assert!(validate(&d).is_err());
    let mut d=sample(); d.hop_limit=0;
    assert!(validate(&d).is_err());
    let mut d=sample(); d.hop_limit=1;
    let now=Instant::now();
    let mut r=DryRun::start(&d,"sample.xlsx",now).unwrap(); finish(&mut r,now);
    assert!(r.done && r.summary.contains("Hop"));
    assert_eq!(status(&r,2),Some(Status::Idle));
    let mut d=sample(); d.timeout_ms=1;
    let mut r=DryRun::start(&d,"sample.xlsx",now).unwrap();
    r.tick(now+Duration::from_millis(2));
    assert!(r.done && r.summary.contains("Timeout"));
    assert_eq!(status(&r,2),Some(Status::Idle));
    assert!(DryRun::start(&sample(),&"x".repeat(MAX_INPUT+1),now).is_err());
}

#[test]
fn explicit_branch_and_transform_are_deterministic() {
    let mut d=sample();
    d.nodes[1].kind=Kind::Transform{operation:Transform::Uppercase,value:String::new()};
    d.nodes.push(Node{id:4,label:"Condition".into(),kind:Kind::Condition{contains:"XLSX".into()}});
    d.nodes.push(Node{id:5,label:"Else".into(),kind:Kind::Action{output:Action::Notch,title:"Else".into()}});
    d.edges=vec![Edge{from:1,to:2,route:Route::Next},Edge{from:2,to:4,route:Route::Next},Edge{from:4,to:3,route:Route::Yes},Edge{from:4,to:5,route:Route::No}];
    let now=Instant::now();let mut r=DryRun::start(&d,"sample.xlsx",now).unwrap();finish(&mut r,now);
    assert_eq!(status(&r,3),Some(Status::Success));assert_eq!(status(&r,5),Some(Status::Skipped));
    assert!(r.steps.iter().find(|s|s.id==2).unwrap().detail.contains("SAMPLE.XLSX"));
    d.nodes[0].kind=Kind::Trigger{source:Trigger::File,pattern:".csv".into()};
    let mut r=DryRun::start(&d,"sample.csv",now).unwrap();finish(&mut r,now);
    assert_eq!(status(&r,5),Some(Status::Success));assert_eq!(status(&r,3),Some(Status::Skipped));
}

#[test]
fn definition_roundtrips_and_cas_preserves_other_canvases_and_notes() {
    let dir=tempfile::tempdir().unwrap();
    vestra_core::ensure_layout(dir.path()).unwrap();
    let path=vestra_core::database_path(dir.path());
    let mut db=vestra_core::open_database(&path).unwrap();
    let a=vestra_core::create_canvas(&db,"Workflow A").unwrap().id;
    let b=vestra_core::create_canvas(&db,"Diagram B").unwrap().id;
    let def=sample();
    assert_eq!(load(&db,a).unwrap(),Saved::default());
    let rev=save(&mut db,a,0,&def).unwrap();
    assert!(rev>0);
    assert_eq!(load(&db,b).unwrap(),Saved::default());
    assert!(save(&mut db,a,0,&def).is_err());
    assert!(save(&mut db,999999,0,&def).is_err());
    let before:i64=db.query_row("SELECT COUNT(*) FROM notes",[],|r|r.get(0)).unwrap();
    let now=Instant::now();let mut run=DryRun::start(&def,"sample.xlsx",now).unwrap();finish(&mut run,now);
    let after:i64=db.query_row("SELECT COUNT(*) FROM notes",[],|r|r.get(0)).unwrap();
    assert_eq!(before,after);drop(db);
    let mut db=vestra_core::open_database(&path).unwrap();
    assert_eq!(load(&db,a).unwrap(),Saved{revision:rev,definition:def.clone()});
    vestra_core::delete_canvas(&mut db,a).unwrap();
    assert!(load(&db,a).is_err());
    assert_eq!(load(&db,b).unwrap(),Saved::default());
}

#[test]
fn removing_all_nodes_clears_saved_workflow_without_deleting_canvas() {
    let dir=tempfile::tempdir().unwrap();vestra_core::ensure_layout(dir.path()).unwrap();
    let mut db=vestra_core::open_database(&vestra_core::database_path(dir.path())).unwrap();
    let id=vestra_core::create_canvas(&db,"Workflow").unwrap().id;
    let rev=save(&mut db,id,0,&sample()).unwrap();
    let clear_rev=save(&mut db,id,rev,&Definition::default()).unwrap();
    assert!(clear_rev>rev);
    assert_eq!(load(&db,id).unwrap(),Saved{revision:clear_rev,definition:Definition::default()});
    assert!(vestra_core::list_canvases(&db).unwrap().iter().any(|c|c.id==id));
    assert!(DryRun::start(&Definition::default(),"",Instant::now()).is_err());
}

#[test]
fn corrupt_or_unrecognized_definition_is_not_executed_or_silently_replaced() {
    let dir=tempfile::tempdir().unwrap();vestra_core::ensure_layout(dir.path()).unwrap();
    let mut db=vestra_core::open_database(&vestra_core::database_path(dir.path())).unwrap();
    let id=vestra_core::create_canvas(&db,"Workflow").unwrap().id;
    let rev=save(&mut db,id,0,&sample()).unwrap();
    let raw=serde_json::to_string(&sample()).unwrap().replace("\"type\":\"Action\"","\"type\":\"Shell\"");
    db.execute("UPDATE canvas_workflows SET definition=? WHERE canvas_id=?",rusqlite::params![raw,id]).unwrap();
    assert!(load(&db,id).is_err());assert!(save(&mut db,id,rev,&sample()).is_err());
    let persisted:String=db.query_row("SELECT definition FROM canvas_workflows WHERE canvas_id=?",[id],|r|r.get(0)).unwrap();
    assert_eq!(persisted,raw);
}

#[test]
fn local_test_requests_only_bounded_wakes_until_completion_stop_or_timeout() {
    let now=Instant::now();
    let mut run=DryRun::start(&sample(),"sample.xlsx",now).unwrap();
    assert_eq!(run.next_wake(now),Some(Duration::from_millis(150)));
    assert_eq!(run.next_wake(now+Duration::from_millis(100)),Some(Duration::from_millis(50)));
    run.tick(now+Duration::from_millis(150));
    assert_eq!(status(&run,2),Some(Status::Running));
    assert_eq!(run.next_wake(now+Duration::from_millis(150)),Some(Duration::from_millis(150)));
    run.stop(now+Duration::from_millis(160));
    assert_eq!(run.next_wake(now+Duration::from_millis(160)),None);
    let mut deadline=sample();deadline.timeout_ms=10;
    let mut run=DryRun::start(&deadline,"sample.xlsx",now).unwrap();
    assert_eq!(run.next_wake(now),Some(Duration::from_millis(10)));
    run.tick(now+Duration::from_millis(10));
    assert_eq!(run.next_wake(now+Duration::from_millis(10)),None);
}

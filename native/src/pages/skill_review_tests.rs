//! Reviewer entry-point test: no provider or active skill before explicit review configuration.
use crate::pages::migration_gate_tests::{ENV, fixture_workspace};
use crate::pages::test_model::{nothing, open_with, receiver, talk};
use crate::pages::{bot_learn, bot_view};
use rune::{Env, Runtime};

#[test]
fn automatic_candidates_offer_an_explicit_independent_reviewer_without_activating() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "author");
    app.store
        .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
        .unwrap();
    bot_learn::set_mode(&mut app, bot_learn::Mode::Auto);
    for (request, correction) in [
        ("Summarize vendor meeting", "always use exactly 3 bullets"),
        (
            "Summarize planning meeting",
            "always write exactly 3 bullets",
        ),
        (
            "Summarize project meeting",
            "from now on use exactly 3 bullets",
        ),
    ] {
        talk(&mut app, &inbox, request, "- First\n- Second");
        talk(&mut app, &inbox, correction, "- First\n- Second\n- Third");
    }
    assert_eq!(bot_learn::pending(&app), Some(1));
    assert!(bot_learn::kept(&app).is_empty());
    nothing(&inbox);
    bot_view::enter(&mut app, true);
    bot_view::profile(&mut app);
    let mut rt = Runtime::new(app, crate::view, (1440.0, 900.0), Env::new(true, 1.0));
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.find("bot-skill-reviewer").is_some(),
        "pending automatic skill requires explicit independent reviewer settings and a synthetic retest"
    );
}

use crate::pages::skill_review;
use crate::pages::test_model::{next, receiver_with_usage, write};
use crate::{
    App,
    bots::{ModelRef, skill_review as review},
};
use std::time::{Duration, Instant};

/// Reviewer mechanics are synthetic-only, not a grant to inject workspace notes.
/// This fixture contains an unrelated 'Meeting notes' and 'Write the brief' task;
/// generic author examples otherwise fuzzy-match them and are correctly ineligible.
fn synthetic_author_only(app:&mut App) {
    let bot=app.bot_ui.active;
    let mut off=bot_view::active(app).map(|bot|bot.off.clone()).unwrap_or_default();
    if !off.contains(&crate::bots::Builtin::Workspace){off.push(crate::bots::Builtin::Workspace);}
    bot_view::change(app,|fleet,db|fleet.set_builtins(db,bot,&off)).unwrap();
    assert!(!bot_view::allows(app,crate::bots::Builtin::Workspace));
}
fn author_without_workspace(call:&crate::pages::test_model::Call) {
    let actual=call.prompt();
    assert!(!actual.contains("THE USER'S WORKSPACE")&&!actual.contains("Discussed the launch plan.")&&!actual.contains("Write the brief"),"synthetic author input contains local workspace data");
}

fn candidate(
    app: &mut App,
    inbox: &std::sync::mpsc::Receiver<crate::pages::test_model::Call>,
    count: usize,
) {
    synthetic_author_only(app);
    let fixed = (0..count)
        .map(|n| format!("- Internal source item {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    for (request, correction) in [
        (
            "Summarize vendor meeting",
            format!("always use exactly {count} bullets"),
        ),
        (
            "Summarize planning meeting",
            format!("always write exactly {count} bullets"),
        ),
        (
            "Summarize project meeting",
            format!("from now on use exactly {count} bullets"),
        ),
    ] {
        let original=talk(
            app,
            inbox,
            request,
            "- Confidential fictional source one\n- Confidential fictional source two",
        );
        author_without_workspace(&original);
        let corrected=talk(app, inbox, &correction, &fixed);
        author_without_workspace(&corrected);
    }
}
fn fixture_model(base: &str, model: &str) -> ModelRef {
    ModelRef {
        provider: "custom".into(),
        via: "custom".into(),
        model: model.into(),
        base: Some(base.into()),
    }
}
fn candidate_id(app: &App) -> (i64, String) {
    app.store.read(|db|db.query_row("SELECT id,body_digest FROM bot_skill_review_candidates WHERE bot=? ORDER BY id DESC LIMIT 1",[app.bot_ui.active],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|e|e.to_string())).unwrap()
}
fn settle_review(app: &mut App, id: i64, state: &str) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        skill_review::poll(app, &mut rune::Tx::default());
        if app
            .store
            .read(|db| {
                db.query_row(
                    "SELECT state FROM bot_skill_review_results WHERE candidate=?",
                    [id],
                    |r| r.get::<_, String>(0),
                )
                .map_err(|e| e.to_string())
            })
            .ok()
            .as_deref()
            == Some(state)
        {
            break;
        }
        assert!(Instant::now() < until, "review did not reach {state}");
        std::thread::sleep(Duration::from_millis(15));
    }
}
#[test]
fn independent_reviewer_from_profile_has_exact_source_and_synthetic_only_request() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver_with_usage();
    let mut app = open_with(&dir, &base, "author");
    write(&mut app, "native.onboarded", "1");
    write(&mut app,"provider.models",&serde_json::json!({"kind":"ollama","url":base,"models":[{"id":"author"},{"id":"reviewer"}]}).to_string());
    bot_learn::set_mode(&mut app, bot_learn::Mode::Auto);
    candidate(&mut app, &inbox, 3);
    let (id, digest) = candidate_id(&app);
    let bot = app.bot_ui.active;
    assert!(app.store.read(|db| review::preview(db, bot, id)).is_err());
    nothing(&inbox);
    bot_view::enter(&mut app, true);
    bot_view::profile(&mut app);
    let mut rt = Runtime::new(app, crate::view, (1280.0, 1600.0), Env::new(true, 1.0));
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("bot-skill-review-enable-custom-reviewer").is_some());
    assert!(rt.find("bot-skill-review-enable-custom-author").is_none());
    rt.click("bot-skill-review-enable-custom-reviewer");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    nothing(&inbox); // Existing pending candidates require the explicit run button.
    assert!(
        rt.find(&format!("bot-skill-review-run-{id}")).is_some(),
        "source evidence must be locally verifiable"
    );
    rt.click(&format!("bot-skill-review-run-{id}"));
    let call = next(&inbox);
    assert_eq!(call.model(), "reviewer");
    assert!(call.prompt().contains("exactly 3"));
    for secret in [
        "Internal source",
        "Confidential",
        "Summarize vendor",
        "always use exactly",
        "always write",
        "from now on",
    ] {
        assert!(
            !call.all().contains(secret),
            "source text leaked to reviewer: {secret}"
        );
    }
    assert!(call.all().contains("\"max_tokens\":128"));
    assert!(!call.all().contains("\"tools\""));
    call.reply
        .send("- Blue notebook\n- Green kite\n- Red mug".into())
        .unwrap();
    settle_review(&mut rt.state, id, "verified");
    let saved=bot_learn::kept(&rt.state);
    assert_eq!(saved.len(),1,"verified explicit reviewer route publishes the ordinary skill");
    let skill=saved[0].id;
    assert_eq!(saved[0].active,Some(1));
    let receipt=rt.state.store.read(|db|db.query_row("SELECT body_digest FROM bot_skill_review_activations WHERE candidate=?1 AND bot=?2 AND skill=?3 AND version=1",rusqlite::params![id,bot,skill],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(receipt,digest);
    assert!(skill_review::verified(&rt.state,bot,id,&digest).is_err(),"consumed independent proof cannot publish twice");
    assert!(rt.state.store.read(|db| review::verified_candidate(db, bot+100,id,&digest)).is_err());
    let path=dir.path().join("bots").join(bot.to_string()).join("skills").join(format!("vestra-managed-{skill}")).join("SKILL.md");
    let before=std::fs::read(&path).unwrap();
    drop(rt);
    let mut app=crate::pages::migration_gate_tests::start();
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(std::fs::read(&path).unwrap(),before);
    nothing(&inbox);
    write(&mut app,"provider.url","http://127.0.0.1:1");
    assert!(skill_review::verified(&app,bot,id,&digest).is_err());
    write(&mut app,"provider.url",&base);
    app.store.write(|db|review::disable(db,bot)).unwrap();
    assert!(skill_review::verified(&app,bot,id,&digest).is_err());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1),"disabling the reviewer does not delete an already approved skill");
}

#[test]
fn automatic_retest_failure_and_interruption_are_not_approval_or_replay() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver_with_usage();
    let mut app = open_with(&dir, &base, "author");
    bot_learn::set_mode(&mut app, bot_learn::Mode::Auto);
    skill_review::enable(&mut app, fixture_model(&base, "author"));
    assert!(
        app.store
            .read(|db| review::config(db, app.bot_ui.active))
            .unwrap()
            .is_none()
    );
    skill_review::enable(&mut app, fixture_model(&base, "reviewer"));
    synthetic_author_only(&mut app);
    author_without_workspace(&talk(&mut app,&inbox,"Summarize vendor meeting","- First\n- Second"));
    author_without_workspace(&talk(&mut app,&inbox,"always use exactly 3 bullets","- First\n- Second\n- Third"));
    let (id, digest) = candidate_id(&app);
    let call = next(&inbox);
    assert_eq!(
        call.model(),
        "reviewer",
        "new candidate runs only after explicit opt-in"
    );
    call.reply.send("- One\n- Two".into()).unwrap();
    settle_review(&mut app, id, "failed");
    assert!(skill_review::verified(&app, app.bot_ui.active, id, &digest).is_err());
    skill_review::start(&mut app, id);
    nothing(&inbox);
    assert!(bot_learn::kept(&app).is_empty());
    let (attempts, known) = app
        .store
        .read(|db| {
            db.query_row(
                "SELECT COUNT(*),SUM(1-uncertain) FROM bot_skill_review_budget",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!((attempts, known), (1, 1));
}

#[test]
fn formatting_whitelist_and_strict_validator_reject_ambiguous_rules() {
    for invalid in [
        "always use three bullets",
        "always use exactly 3 bullets and email it",
        "always use exactly 9 bullets",
        "always use exactly 3 bullets?",
    ] {
        assert_eq!(review::formatting(invalid), None);
    }
    assert_eq!(review::formatting("Always use exactly 3 bullets."), Some(3));
    assert_eq!(review::bullet_count("- One\n  - Nested\n- Three"), None);
    assert_eq!(review::bullet_count("Intro\n- One\n- Two"), None);
    assert_eq!(review::bullet_count("- One\n- Two"), Some(2));
    let explicit = crate::bots::learn::Said {
        request: "Summarize vendor meeting".into(),
        words: "always use exactly 3 bullets".into(),
    };
    assert!(review::new_source_threshold(&[explicit.clone()]));
    assert!(!review::new_source_threshold(&[
        explicit.clone(),
        explicit.clone()
    ]));
    let another = crate::bots::learn::Said {
        request: "Summarize planning meeting".into(),
        words: explicit.words.clone(),
    };
    assert!(review::new_source_threshold(&[explicit, another]));
}

#[test]
fn changed_source_and_durable_interrupted_claim_fail_closed() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver_with_usage();
    let mut app = open_with(&dir, &base, "author");
    bot_learn::set_mode(&mut app, bot_learn::Mode::Auto);
    candidate(&mut app, &inbox, 3);
    let (id, digest) = candidate_id(&app);
    let bot = app.bot_ui.active;
    skill_review::enable(&mut app, fixture_model(&base, "reviewer"));
    let evidence = app.store.read(|db| review::preview(db, bot, id)).unwrap();
    let key = crate::pages::assistant::bot_key("native.chats", bot);
    let raw = app.store.setting(&key).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let turns = value["chats"][0]["turns"].as_array_mut().unwrap();
    turns[1][1] = serde_json::json!("- Changed old reply");
    write(&mut app, &key, &value.to_string());
    assert!(app.store.read(|db| review::preview(db, bot, id)).is_err());
    skill_review::start(&mut app, id);
    nothing(&inbox);
    write(&mut app, &key, &raw);
    assert!(app.store.read(|db| review::preview(db, bot, id)).is_ok());
    // A synthetic already-spent daily budget cannot be bypassed by changing or enabling a reviewer.
    app.store.write(|db|{
        for _ in 0..3{
            db.execute("INSERT INTO bot_skill_review_budget(day,bot,epoch,stamp,reviewer,reserved,tokens,uncertain) VALUES(unixepoch()/86400,?1,?2,?3,?4,1024,80,0)",rusqlite::params![bot,evidence.config.epoch,evidence.config.stamp,serde_json::to_string(&evidence.config.model).unwrap()]).map_err(|e|e.to_string())?;
        }
        Ok(())
    }).unwrap();
    skill_review::start(&mut app, id);
    nothing(&inbox);
    assert_eq!(
        app.store
            .read(|db| db
                .query_row("SELECT count(*) FROM bot_skill_review_results", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .map_err(|e| e.to_string()))
            .unwrap(),
        0
    );
    // Reset only the fabricated test ledger, then simulate a process dying after a real durable claim.
    app.store
        .write(|db| {
            db.execute("DELETE FROM bot_skill_review_budget", [])
                .map_err(|e| e.to_string())
        })
        .unwrap();
    // Simulate a process dying after durable claim and before it can record usage.
    app.store
        .write(|db| review::claim(db, bot, id, &evidence.config.stamp, false))
        .unwrap();
    drop(app);
    let mut app = crate::pages::migration_gate_tests::start();
    skill_review::start(&mut app, id);
    nothing(&inbox);
    assert!(skill_review::verified(&app, bot, id, &digest).is_err());
    let state = app
        .store
        .read(|db| {
            db.query_row(
                "SELECT state FROM bot_skill_review_results WHERE candidate=?",
                [id],
                |r| r.get::<_, String>(0),
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!(state, "running");
    let (attempts, unknown) = app
        .store
        .read(|db| {
            db.query_row(
                "SELECT count(*),sum(uncertain) FROM bot_skill_review_budget",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!((attempts, unknown), (1, 1));
    assert!(bot_learn::kept(&app).is_empty());
}

#[test]
fn reviewed_skill_activates_exact_canonical_version_and_rolls_back_nine_to_seven_actual_uses() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    candidate(&mut app,&inbox,3);
    let bot=app.bot_ui.active;
    let(initial,initial_digest)=candidate_id(&app);
    skill_review::enable(&mut app,fixture_model(&base,"reviewer"));
    skill_review::start(&mut app,initial);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(call.prompt().contains("exactly 3"));
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    settle_review(&mut app,initial,"verified");
    let old=bot_learn::kept(&app);
    assert_eq!(old.len(),1,"verified and opted-in ordinary skill must activate through canonical file publication");
    let id=old[0].id;
    assert_eq!(old[0].active,Some(1));
    let path=dir.path().join("bots").join(bot.to_string()).join("skills").join(format!("vestra-managed-{id}")).join("SKILL.md");
    assert!(path.is_file());
    let first=std::fs::read_to_string(&path).unwrap();
    assert!(first.contains("exactly 3 bullets"));
    assert!(skill_review::verified(&app,bot,initial,&initial_digest).is_err(),"spent proof cannot be used twice");
    let good3="- One\n- Two\n- Three";
    let bad3="- One\n- Two";
    for n in 0..10{
        let call=talk(&mut app,&inbox,"Summarize vendor meeting",if n==9{bad3}else{good3});
        assert!(call.system().contains("exactly 3 bullets"));
    }
    talk(&mut app,&inbox,"Summarize planning meeting",good3);
    talk(&mut app,&inbox,"always use exactly 4 bullets","- One\n- Two\n- Three\n- Four");
    let(revision,revision_digest)=candidate_id(&app);
    assert_ne!(revision,initial);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(call.prompt().contains("exactly 4")&&!call.all().contains("Summarize planning"));
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug\n- Yellow pencil".into()).unwrap();
    settle_review(&mut app,revision,"verified");
    assert_eq!(bot_learn::kept(&app)[0].id,id);
    assert_eq!(bot_learn::kept(&app)[0].active,Some(2));
    let second=std::fs::read_to_string(&path).unwrap();
    assert!(second.contains("exactly 4 bullets")&&!second.contains("exactly 3 bullets"));
    assert!(skill_review::verified(&app,bot,revision,&revision_digest).is_err());
    let good4="- One\n- Two\n- Three\n- Four";
    for n in 0..10{
        let call=talk(&mut app,&inbox,"Summarize vendor meeting",if n<7{good4}else{good3});
        assert!(call.system().contains("exactly 4 bullets"),"actual dispatched version 2 before decline rollback");
    }
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1),"9/10 to 7/10 must roll back");
    assert_eq!(std::fs::read_to_string(&path).unwrap(),first,"actual automatic rollback must restore original canonical bytes");
    let stats=app.store.read(|db|{
        let last=|version:i64|{
            db.query_row("SELECT COUNT(*),SUM(verified) FROM (SELECT verified FROM bot_skill_uses WHERE bot=?1 AND skill=?2 AND version=?3 AND trial=1 ORDER BY id DESC LIMIT 10)",rusqlite::params![bot,id,version],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).map_err(|e|e.to_string())
        };
        Ok((last(1)?,last(2)?))
    }).unwrap();
    assert_eq!(stats,((10,9),(10,7)));
    let correction=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_uses WHERE bot=?1 AND skill=?2 AND version=1 AND trial=0 AND verified IS NULL",rusqlite::params![bot,id],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert!(correction>=1,"explicit revision audit is not a performance trial");
    let rollbacks=|app:&App|app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_changelog WHERE skill=? AND operation='rollback-performance'",[id],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(rollbacks(&app),1);
    nothing(&inbox);
    drop(app);
    let mut app=crate::pages::migration_gate_tests::start();
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(std::fs::read_to_string(&path).unwrap(),first);
    nothing(&inbox);
    // User explicitly chooses version 2, then changes primary model. Even ten bad results
    // on the new route are not evidence that this skill version deteriorated relative to
    // the old route's ten trials.
    bot_learn::switch(&mut app,id,2);
    assert_eq!(std::fs::read_to_string(&path).unwrap(),second);
    crate::pages::test_model::give(&mut app,bot,&base,"alternate");
    for _ in 0..10{
        let call=talk(&mut app,&inbox,"Summarize vendor meeting",good3);
        assert_eq!(call.model(),"alternate");
    }
    assert_eq!(bot_learn::kept(&app)[0].active,Some(2));
    assert_eq!(rollbacks(&app),1,"confounded model change must not trigger another rollback");
    assert_eq!(std::fs::read_to_string(&path).unwrap(),second);
    let routes=app.store.read(|db|db.query_row("SELECT COUNT(DISTINCT model_digest) FROM bot_skill_uses WHERE skill=? AND version=2 AND trial=1",[id],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(routes,2,"actual main model/route changes must be pinned in the observations");
    // An ordinary prompt with an attachment is an actual use but unknown performance.
    bot_learn::switch(&mut app,id,1);
    crate::pages::test_model::give(&mut app,bot,&base,"author");
    app.chat.docs=vec![crate::pages::assistant_attach::image_bytes("synthetic.png","image/png",&[42;64],None).unwrap()];
    let call=talk(&mut app,&inbox,"Summarize vendor meeting",good3);
    assert!(call.system().contains("exactly 3 bullets"));
    let unknown=app.store.read(|db|db.query_row("SELECT verified FROM bot_skill_uses WHERE skill=? AND version=1 AND trial=1 ORDER BY id DESC LIMIT 1",[id],|r|r.get::<_,Option<bool>>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(unknown,None,"attachment-context ordinary use must be recorded but never scored as success");
    nothing(&inbox);
}

#[test]
fn saved_independent_proof_rechecks_current_route_before_any_publication() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    candidate(&mut app,&inbox,3);
    let bot=app.bot_ui.active;
    let(id,digest)=candidate_id(&app);
    skill_review::enable(&mut app,fixture_model(&base,"reviewer"));
    let evidence=app.store.read(|db|review::preview(db,bot,id)).unwrap();
    let claim=app.store.write(|db|review::claim(db,bot,id,&evidence.config.stamp,false)).unwrap();
    assert!(app.store.write(|db|review::finish(db,&claim,Some(&evidence.config.stamp),Some("- Blue notebook\n- Green kite\n- Red mug"),Some(80))).unwrap());
    assert!(skill_review::verified(&app,bot,id,&digest).is_ok());
    write(&mut app,"provider.url","http://127.0.0.1:1");
    assert!(skill_review::activate_verified(&mut app,bot,id,&digest).is_err());
    assert!(bot_learn::kept(&app).is_empty());
    write(&mut app,"provider.url",&base);
    assert!(skill_review::verified(&app,bot,id,&digest).is_ok());
    app.store.write(|db|review::disable(db,bot)).unwrap();
    assert!(skill_review::activate_verified(&mut app,bot,id,&digest).is_err());
    assert!(bot_learn::kept(&app).is_empty());
    nothing(&inbox);
}

#[test]
fn activated_managed_skill_requires_an_explicit_independent_retest_control() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let (base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    write(&mut app,"native.onboarded","1");
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    candidate(&mut app,&inbox,3);
    let (candidate,_)=candidate_id(&app);
    skill_review::enable(&mut app,fixture_model(&base,"reviewer"));
    skill_review::start(&mut app,candidate);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    settle_review(&mut app,candidate,"verified");
    let skill=bot_learn::kept(&app)[0].id;
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    nothing(&inbox);
    bot_view::enter(&mut app,true);
    bot_view::profile(&mut app);
    app.bot_ui.learn.open=Some(skill);
    let mut rt=Runtime::new(app,crate::view,(1280.0,1600.0),Env::new(true,1.0));
    for _ in 0..24 {rt.frame(1.0/60.0);}
    assert!(rt.find("bot-skill-open").is_some());
    assert!(rt.find(&format!("bot-active-retest-{skill}")).is_some(),
        "an already activated managed skill needs an explicit independent retest entry point");
    nothing(&inbox);
}

use crate::bots::skill_active_retest as active_review;
use crate::pages::skill_active_retest as active_ui;

fn activate_for_retest(app:&mut App,base:&str,inbox:&std::sync::mpsc::Receiver<crate::pages::test_model::Call>)->i64{
    bot_learn::set_mode(app,bot_learn::Mode::Auto);
    candidate(app,inbox,3);
    let (candidate,_)=candidate_id(app);
    skill_review::enable(app,fixture_model(base,"reviewer"));
    skill_review::start(app,candidate);
    let call=next(inbox);
    assert_eq!(call.model(),"reviewer");
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    settle_review(app,candidate,"verified");
    let kept=bot_learn::kept(app);
    assert_eq!(kept.len(),1);
    assert_eq!(kept[0].active,Some(1));
    kept[0].id
}
fn settle_active(app:&mut App,bot:i64,skill:i64,state:&str){
    let until=Instant::now()+Duration::from_secs(20);
    loop{
        active_ui::poll(app,&mut rune::Tx::default());
        if app.store.read(|db|active_review::latest(db,bot,skill,1)).ok().flatten().is_some_and(|(_,s,_,_)|s==state){return;}
        assert!(Instant::now()<until,"active retest did not reach {state}");
        std::thread::sleep(Duration::from_millis(15));
    }
}
fn active_file(dir:&std::path::Path,bot:i64,skill:i64)->std::path::PathBuf{
    dir.join("bots").join(bot.to_string()).join("skills").join(format!("vestra-managed-{skill}")).join("SKILL.md")
}
#[test]
fn active_retest_ui_evaluates_exact_synthetic_result_and_durable_failure_without_mutation(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    write(&mut app,"native.onboarded","1");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let path=active_file(dir.path(),bot,skill);
    let original=std::fs::read(&path).unwrap();
    let e=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    assert_eq!(e.version,1);
    assert_eq!(e.count,3);
    nothing(&inbox);
    bot_view::enter(&mut app,true);
    bot_view::profile(&mut app);
    app.bot_ui.learn.open=Some(skill);
    let mut rt=Runtime::new(app,crate::view,(1440.0,2000.0),Env::new(true,1.0));
    for _ in 0..24{rt.frame(1.0/60.0);}
    let button=format!("bot-active-retest-{skill}");
    assert!(rt.find(&button).is_some());
    nothing(&inbox);
    rt.click(&button);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(call.prompt().contains("exactly 3"));
    for forbidden in ["Confidential","Internal source","Summarize vendor","always use","SKILL.md","vestra-managed"]{assert!(!call.all().contains(forbidden));}
    assert!(call.all().contains("\"max_tokens\":128")&&!call.all().contains("\"tools\""));
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    settle_active(&mut rt.state,bot,skill,"passed");
    assert!(rt.state.store.read(active_review::pending_active_failures).unwrap().is_empty());
    assert_eq!(std::fs::read(&path).unwrap(),original);
    for _ in 0..24{rt.frame(1.0/60.0);}
    rt.click(&button);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    call.reply.send("- Blue notebook\n- Green kite".into()).unwrap();
    settle_active(&mut rt.state,bot,skill,"failed");
    let failures=rt.state.store.read(active_review::pending_active_failures).unwrap();
    assert_eq!(failures.len(),1);
    let (owner,which,version,digest)=failures[0].clone();
    assert_eq!((owner,which,version),(bot,skill,1));
    let proof=active_ui::verified_active_failure(&rt.state,bot,skill,1,&digest).unwrap();
    assert_eq!(proof.evidence,e);
    assert_eq!(proof.tokens,80);
    assert!(active_ui::verified_active_failure(&rt.state,bot+1,skill,1,&digest).is_err());
    assert!(active_ui::verified_active_failure(&rt.state,bot,skill,1,"bad").is_err());
    assert_eq!(bot_learn::kept(&rt.state)[0].active,Some(1));
    assert_eq!(std::fs::read(&path).unwrap(),original);
    drop(rt);
    // Reopen the actual local store and fleet, before normal application polling.
    // This specific regression exercises worker proof durability and transactional
    // invalidation. The separate real startup test below exercises consumption.
    let mut app=crate::test_app(dir.path());
    assert!(app.store.error.is_none());
    bot_view::load(&mut app);
    crate::pages::load_ai(&mut app);
    assert!(app.bot_ui.error.is_none());
    assert!(active_ui::verified_active_failure(&app,bot,skill,1,&digest).is_ok());
    nothing(&inbox);
    app.store.write(|db|{
        let tx=db.transaction().map_err(|e|e.to_string())?;
        active_review::consume_active_failure(&tx,bot,skill,1,&digest)?;
        tx.rollback().map_err(|e|e.to_string())
    }).unwrap();
    assert!(active_ui::verified_active_failure(&app,bot,skill,1,&digest).is_ok());
    bot_learn::pause(&mut app,skill,true);
    bot_learn::pause(&mut app,skill,false);
    assert!(active_ui::verified_active_failure(&app,bot,skill,1,&digest).is_err());
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    assert_eq!(std::fs::read(&path).unwrap(),original);
    let e=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    app.bot_ui.learn.open=Some(skill);
    active_ui::start(&mut app,bot,skill,e.version,&e.identity);
    nothing(&inbox); // activation plus two retests share the daily cap.
    let attempts=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_review_budget",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(attempts,3);
}
#[test]
fn active_retest_transport_and_changed_route_are_unknown_not_failure(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let path=active_file(dir.path(),bot,skill);
    let raw=std::fs::read(&path).unwrap();
    let e=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    app.bot_ui.learn.open=Some(skill);
    crate::pages::test_model::give(&mut app,bot,&base,"reviewer");
    active_ui::start(&mut app,bot,skill,1,&e.identity);
    nothing(&inbox);
    crate::pages::test_model::give(&mut app,bot,&base,"author");
    std::fs::write(&path,b"changed locally").unwrap();
    active_ui::start(&mut app,bot,skill,1,&e.identity);
    nothing(&inbox);
    std::fs::write(&path,&raw).unwrap();
    active_ui::start(&mut app,bot,skill,1,&e.identity);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    write(&mut app,"provider.url","http://127.0.0.1:1");
    call.reply.send("- Wrong item".into()).unwrap();
    settle_active(&mut app,bot,skill,"unknown");
    write(&mut app,"provider.url",&base);
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    active_ui::start(&mut app,bot,skill,1,&e.identity);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    drop(call);
    let until=Instant::now()+Duration::from_secs(45);
    loop{
        active_ui::poll(&mut app,&mut rune::Tx::default());
        let rows=app.store.read(|db|db.query_row("SELECT count(*),sum(state='unknown') FROM bot_skill_active_retests",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).map_err(|e|e.to_string())).unwrap();
        if rows==(2,2){break;}
        assert!(Instant::now()<until,"transport retest did not settle");
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(std::fs::read(&path).unwrap(),raw);
    let unknown=app.store.read(|db|db.query_row("SELECT sum(uncertain) FROM bot_skill_review_budget",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(unknown,1);
    nothing(&inbox);
}
#[test]
fn active_retest_durable_interrupted_claim_never_replays(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let e=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    app.store.write(|db|active_review::claim(db,&e,&e.config.stamp)).unwrap();
    drop(app);
    let mut app=crate::pages::migration_gate_tests::start();
    app.bot_ui.learn.open=Some(skill);
    active_ui::start(&mut app,bot,skill,1,&e.identity);
    nothing(&inbox);
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    assert_eq!(app.store.read(|db|active_review::latest(db,bot,skill,1)).unwrap().unwrap().1,"running");
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
}

fn finish_failed_active_version(app:&mut App,bot:i64,skill:i64,version:i64,inbox:&std::sync::mpsc::Receiver<crate::pages::test_model::Call>)->String{
    let e=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    assert_eq!(e.version,version);
    app.bot_ui.learn.open=Some(skill);
    active_ui::start(app,bot,skill,version,&e.identity);
    let call=next(inbox);
    assert_eq!(call.model(),"reviewer");
    call.reply.send("- Blue notebook\n- Green kite".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    loop{
        active_ui::poll(app,&mut rune::Tx::default());
        if let Some((_,_,_,digest))=app.store.read(active_review::pending_active_failures).unwrap().into_iter().find(|(b,s,v,_)|(*b,*s,*v)==(bot,skill,version)){
            assert!(active_ui::verified_active_failure(app,bot,skill,version,&digest).is_ok());
            return digest
        }
        assert!(Instant::now()<until,"actual independent failure receipt missing");
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn actual_failed_active_retest_is_consumed_once_and_rolls_back_to_exact_prior_version(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let path=active_file(dir.path(),bot,skill);
    let prior=std::fs::read(&path).unwrap();
    talk(&mut app,&inbox,"Summarize planning meeting","- One\n- Two\n- Three");
    talk(&mut app,&inbox,"always use exactly 4 bullets","- One\n- Two\n- Three\n- Four");
    let(revision,_)=candidate_id(&app);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug\n- Yellow pencil".into()).unwrap();
    settle_review(&mut app,revision,"verified");
    assert_eq!(bot_learn::kept(&app)[0].active,Some(2));
    let second=std::fs::read(&path).unwrap();
    assert_ne!(second,prior);
    let digest=finish_failed_active_version(&mut app,bot,skill,2,&inbox);
    // The worker only stores a receipt. The real application polling path consumes it
    // under the exact route/journal checks, not a model instruction or a test-only setter.
    bot_view::poll(&mut app,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1),"one evaluated independent active retest failure must roll back to exact prior version");
    assert_eq!(std::fs::read(&path).unwrap(),prior);
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    assert!(active_ui::verified_active_failure(&app,bot,skill,2,&digest).is_err(),"receipt consumed cannot replay");
    let count=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_changelog WHERE skill=? AND operation='rollback-retest'",[skill],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(count,1);
    nothing(&inbox);
    drop(app);
    let mut app=crate::pages::migration_gate_tests::start();
    bot_view::poll(&mut app,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(std::fs::read(&path).unwrap(),prior);
    nothing(&inbox);
}

#[test]
fn first_reviewed_version_failed_retest_pauses_but_preserves_exact_version_and_file(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let path=active_file(dir.path(),bot,skill);
    let prior=std::fs::read(&path).unwrap();
    let digest=finish_failed_active_version(&mut app,bot,skill,1,&inbox);
    bot_view::poll(&mut app,&mut rune::Tx::default());
    let kept=bot_learn::kept(&app);
    assert!(kept[0].paused,"failed first version without prior approved version must disable the skill");
    assert_eq!(kept[0].active,Some(1));
    assert_eq!(std::fs::read(&path).unwrap(),prior);
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    assert!(active_ui::verified_active_failure(&app,bot,skill,1,&digest).is_err());
    nothing(&inbox);
    bot_learn::pause(&mut app,skill,false);
    bot_view::poll(&mut app,&mut rune::Tx::default());
    assert!(!bot_learn::kept(&app)[0].paused,"explicit user resume must not replay the old failure");
    nothing(&inbox);
}

#[test]
fn off_then_auto_preserves_consumed_activation_audit_but_never_replays_pending_review(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let proof=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    let path=active_file(dir.path(),bot,skill);
    let raw=std::fs::read(&path).unwrap();
    bot_learn::set_mode(&mut app,bot_learn::Mode::Off);
    assert_eq!(bot_learn::pending(&app),Some(0));
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    let historical=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_review_candidates c JOIN bot_skill_review_results r ON r.candidate=c.id WHERE c.id=?1 AND c.bot=?2 AND c.state='stale' AND r.state='verified'",rusqlite::params![proof.activation_candidate,bot],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(historical,1,"Off clears unused pending work, not consumed approved activation provenance");
    assert_eq!(std::fs::read(&path).unwrap(),raw);
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    bot_view::poll(&mut app,&mut rune::Tx::default());
    nothing(&inbox);
    skill_review::enable(&mut app,fixture_model(&base,"reviewer"));
    let fresh=app.store.read(|db|active_review::active_evidence(db,bot,skill)).unwrap();
    assert_eq!(fresh.activation_candidate,proof.activation_candidate);
    assert_ne!(fresh.config.epoch,proof.config.epoch);
    nothing(&inbox);
}

#[test]
fn prepared_retest_swap_recovers_after_restart_with_exact_route_and_consumes_once(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    let skill=activate_for_retest(&mut app,&base,&inbox);
    let bot=app.bot_ui.active;
    let path=active_file(dir.path(),bot,skill);
    let prior=std::fs::read(&path).unwrap();
    talk(&mut app,&inbox,"Summarize planning meeting","- One\n- Two\n- Three");
    talk(&mut app,&inbox,"always use exactly 4 bullets","- One\n- Two\n- Three\n- Four");
    let(revision,_)=candidate_id(&app);
    next(&inbox).reply.send("- Blue notebook\n- Green kite\n- Red mug\n- Yellow pencil".into()).unwrap();
    settle_review(&mut app,revision,"verified");
    let digest=finish_failed_active_version(&mut app,bot,skill,2,&inbox);
    let proof=active_ui::verified_active_failure(&app,bot,skill,2,&digest).unwrap();
    let rollback=bot_view::change(&mut app,|fleet,db|fleet.schedule_verified_retest_rollback(db,&proof)).unwrap().unwrap();
    let root=app.store.root.clone().unwrap();
    bot_view::change(&mut app,|fleet,db|fleet.prepare_retest_swap_for_test(db,&root,&rollback)).unwrap();
    // Crash after the atomic target-file swap, before the old active pointer transaction.
    assert_eq!(std::fs::read(&path).unwrap(),prior);
    assert_eq!(bot_learn::kept(&app)[0].active,Some(2));
    assert!(app.store.read(|db|active_review::verified_active_failure(db,bot,skill,2,&digest)).is_ok());
    assert!(active_ui::verified_active_failure(&app,bot,skill,2,&digest).is_err(),"old active physical bytes are already swapped");
    nothing(&inbox);
    drop(app);
    let mut app=crate::pages::migration_gate_tests::start();
    bot_view::poll(&mut app,&mut rune::Tx::default());
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(std::fs::read(&path).unwrap(),prior);
    assert!(app.store.read(active_review::pending_active_failures).unwrap().is_empty());
    let events=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_changelog WHERE skill=? AND operation='rollback-retest'",[skill],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(events,1);
    nothing(&inbox);
}


#[test]
fn actual_current_note_or_memory_in_author_input_cannot_be_independent_skill_evidence() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    for memory in [false,true] {
        let dir=fixture_workspace();let (base,inbox)=receiver_with_usage();
        let mut app=open_with(&dir,&base,"author");
        bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
        if memory {
            synthetic_author_only(&mut app);
            talk(&mut app,&inbox,"Tell me about birds","Birds have feathers.");
            crate::pages::assistant_side::keep(&mut app,"Vendor meeting remembered fact SYNTHETIC_PRIVATE_MEMORY_REVIEW_728344").unwrap();
        }
        let original=talk(&mut app,&inbox,"Summarize vendor meeting","- One\n- Two");
        let marker=if memory{"SYNTHETIC_PRIVATE_MEMORY_REVIEW_728344"}else{"Discussed the launch plan."};
        assert!(original.prompt().contains(marker),"expected actual local source in author input");
        let turn=app.chat.thread.len()-1;
        let chat=app.chat.current.unwrap();
        assert!(!app.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_turns WHERE bot=?1 AND chat=?2 AND turn=?3)",rusqlite::params![app.bot_ui.active,chat,turn as i64],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap());
        talk(&mut app,&inbox,"always use exactly 3 bullets","- One\n- Two\n- Three");
        assert!(bot_learn::kept(&app).is_empty());
        let (id,_)=candidate_id(&app);
        skill_review::enable(&mut app,fixture_model(&base,"reviewer"));
        assert!(app.store.read(|db|review::preview(db,app.bot_ui.active,id)).is_err());
        skill_review::start(&mut app,id);
        nothing(&inbox);
        assert!(bot_learn::kept(&app).is_empty());
    }
}

#[test]
fn idle_independent_reviewer_options_are_collapsed_without_grant_but_pending_is_contextual(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    write(&mut app,"native.onboarded","1");
    write(&mut app,"provider.models",&serde_json::json!({"kind":"ollama","url":base,"models":[{"id":"author"},{"id":"reviewer"}]}).to_string());
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    assert_eq!(bot_learn::pending(&app),Some(0));
    bot_view::enter(&mut app,true);bot_view::profile(&mut app);
    let mut rt=Runtime::new(app,crate::view,(1280.,1600.),Env::new(true,1.));
    let frames=|rt:&mut Runtime<App>|{for _ in 0..24{rt.frame(1./60.);}};
    frames(&mut rt);
    assert!(rt.find("bot-skill-reviewer").is_some()&&rt.find("bot-skill-review-pending").is_some());
    assert!(rt.find("bot-skill-review-enable-custom-reviewer").is_none(),"idle reviewer setup must be collapsed");
    rt.click("bot-profile-advanced");frames(&mut rt);
    assert!(rt.find("bot-skill-review-enable-custom-reviewer").is_some());
    assert!(rt.find("bot-skill-review-enable-custom-author").is_none());
    assert!(rt.state.store.read(|db|review::config(db,0)).ok().flatten().is_none_or(|c|!c.enabled));
    nothing(&inbox);
    rt.click("bot-cancel");frames(&mut rt);
    candidate(&mut rt.state,&inbox,3);
    assert_eq!(bot_learn::pending(&rt.state),Some(1));
    // Runtime state supplied by the synthetic model must be committed via
    // update; mutating rt.state directly leaves the previously closed tree.
    rt.update(|s,_|bot_view::profile(s));frames(&mut rt);
    assert!(rt.find("bot-profile-panel").is_some(),"actual pending profile must have committed");
    assert!(rt.find("bot-skill-review-enable-custom-reviewer").is_some(),"pending evidence opens its relevant reviewer setup");
    assert!(rt.state.store.read(|db|review::config(db,0)).ok().flatten().is_none_or(|c|!c.enabled));
    nothing(&inbox);
}

#[cfg(all(windows,not(feature="store")))]
#[test]
fn emergency_stop_remains_unique_on_actual_managed_skill_detail(){
    use crate::bots::control;
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _control=control::CONTROL_TEST_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    write(&mut app,"native.onboarded","1");
    bot_learn::set_mode(&mut app,bot_learn::Mode::Auto);
    candidate(&mut app,&inbox,3);
    let(id,_)=candidate_id(&app);
    skill_review::enable(&mut app,fixture_model(&base,"reviewer"));
    skill_review::start(&mut app,id);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    settle_review(&mut app,id,"verified");
    let skill=bot_learn::kept(&app)[0].id;
    assert_eq!(bot_learn::kept(&app)[0].active,Some(1));
    nothing(&inbox);
    app.store.write(|db|control::set_enabled(db,0,true)).unwrap();
    bot_view::enter(&mut app,true);bot_view::profile(&mut app);
    let mut rt=Runtime::new(app,crate::view,(1280.,1600.),Env::new(true,1.));
    for _ in 0..48{rt.frame(1./60.);}
    let key=format!("bot-skill-{skill}");
    let(x,y)=rt.find(&key).expect("actual managed skill entry");
    assert!(rt.contains(&key,x,y));
    rt.click(&key);
    for _ in 0..48{rt.frame(1./60.);}
    assert!(rt.find("bot-skill-back").is_some());
    assert!(rt.find(&format!("bot-active-retest-{skill}")).is_some());
    let elements=rt.elements();
    let body=elements.iter().find(|e|!e.exiting&&e.key.as_deref()==Some("bot-profile-body")).unwrap();
    let stops:Vec<_>=elements.iter().filter(|e|!e.exiting&&e.key.as_deref()==Some("bot-control-stop")).collect();
    assert_eq!(stops.len(),1,"enabled owner must retain exactly one emergency Stop on managed skill detail");
    assert!(!stops[0].path.starts_with(&format!("{}/",body.path)));
    let[x,y,w,h]=stops[0].rect;
    assert!(x>=0.&&y>=0.&&x+w<=1280.&&y+h<=1600.&&rt.contains("bot-control-stop",x+w/2.,y+h/2.));
    nothing(&inbox);
}

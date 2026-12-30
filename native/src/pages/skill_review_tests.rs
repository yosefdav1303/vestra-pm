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

fn candidate(
    app: &mut App,
    inbox: &std::sync::mpsc::Receiver<crate::pages::test_model::Call>,
    count: usize,
) {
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
        talk(
            app,
            inbox,
            request,
            "- Confidential fictional source one\n- Confidential fictional source two",
        );
        talk(app, inbox, &correction, &fixed);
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
    let proof = skill_review::verified(&rt.state, bot, id, &digest).unwrap();
    assert_eq!(proof.evidence.count, 3);
    assert_eq!(proof.tokens, 80);
    assert!(bot_learn::kept(&rt.state).is_empty());
    assert!(
        rt.state
            .store
            .read(|db| review::verified_candidate(db, bot + 100, id, &digest))
            .is_err()
    );
    assert!(skill_review::verified(&rt.state, bot, id, "bad").is_err());
    drop(rt);
    // Reopening the actual workspace initializes a new App and does not submit another request.
    let mut app = crate::pages::migration_gate_tests::start();
    assert!(skill_review::verified(&app, bot, id, &digest).is_ok());
    nothing(&inbox);
    write(&mut app, "provider.url", "http://127.0.0.1:1");
    assert!(skill_review::verified(&app, bot, id, &digest).is_err());
    write(&mut app, "provider.url", &base);
    assert!(skill_review::verified(&app, bot, id, &digest).is_ok());
    app.store.write(|db| review::disable(db, bot)).unwrap();
    assert!(skill_review::verified(&app, bot, id, &digest).is_err());
    assert!(bot_learn::kept(&app).is_empty());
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
    candidate(&mut app, &inbox, 3);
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

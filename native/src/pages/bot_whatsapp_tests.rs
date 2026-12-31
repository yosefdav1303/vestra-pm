use super::*;
use crate::pages::{migration_gate_tests::ENV, test_model};
const A: &str = "62000000001@s.whatsapp.net";
const B: &str = "62000000002@s.whatsapp.net";
const C: &str = "62000000003@s.whatsapp.net";
const D: &str = "62000000004@s.whatsapp.net";
fn wait(s: &mut App, mut done: impl FnMut(&App) -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(
            Instant::now() < until,
            "WhatsApp fixture did not settle: {:?}",
            s.set.whatsapp.status
        );
        poll(s, &mut Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn pump(s: &mut App) {
    let until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < until {
        poll(s, &mut Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn records(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}
fn advance(s: &mut App) {
    s.set.whatsapp.clock = Some(s.set.whatsapp.clock.unwrap() - Duration::from_secs(4));
}
fn incoming(s: &App, sender: &str, id: &str, text: &str) {
    assert!(s.set.whatsapp.pipe.as_ref().unwrap().send(json!({"type":"fixture_message","message":{"sender":sender,"chat":sender,"id":id,"from_me":false,"live":true,"echo":false,"forwarded":false,"text":text}})));
}
fn verify_number(s: &mut App, log: &Path, phone: &str) {
    s.set.whatsapp.number = TextEdit::new(phone);
    advance(s);
    let count = records(log).len();
    send_code(s);
    wait(s, |_| records(log).len() > count);
    let last = records(log).last().unwrap().clone();
    assert_eq!(last["kind"], "challenge");
    let code = last["text"]
        .as_str()
        .unwrap()
        .strip_prefix("Vestra verification code: ")
        .unwrap();
    s.set.whatsapp.code = TextEdit::new(code);
    verify(s);
    assert_eq!(s.set.whatsapp.status, Some("Number verified"));
    advance(s);
    wait(s, |_| records(log).len() > count + 1);
}
fn last_reply(log: &Path) -> Option<Value> {
    records(log)
        .into_iter()
        .rev()
        .find(|m| m["kind"] == "reply")
}
#[test]
fn real_host_pipe_gate_and_api_provider_do_not_expose_untrusted_or_other_sender_data() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    let log = root.path().join("synthetic-pipe.jsonl");
    let (base, calls) = test_model::receiver();
    for (k, v) in [
        ("provider.kind", "ollama"),
        ("provider.name", "QA"),
        ("provider.url", base.as_str()),
        ("provider.model", "synthetic"),
    ] {
        test_model::write(&mut s, k, v);
    }
    s.set.ai.choice.clear();
    s.store
        .write(|db| {
            vestra_core::create_task(
                db,
                "OWNER_PRIVATE_TASK".into(),
                "owner secret".into(),
                "medium".into(),
                None,
                None,
            )
        })
        .unwrap();
    s.store
        .write(|db| {
            vestra_core::create_note(
                db,
                "OWNER_PRIVATE_NOTE".into(),
                String::new(),
                String::new(),
                "OWNER_PRIVATE_BODY".into(),
                None,
                None,
            )
        })
        .unwrap();
    settings::save(&mut s, ENABLED, "true");
    let binding = Binding::new(root.path()).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("whatsapp-sidecar/fixture.mjs");
    let mut cmd = Command::new("node");
    cmd.arg(fixture).arg(&log);
    let pipe = Pipe::spawn(cmd).unwrap();
    assert!(pipe.send(json!({"type":"start"})));
    let form = &mut s.set.whatsapp;
    form.pipe = Some(pipe);
    form.binding = Some(binding);
    form.generation = crate::store::location_generation();
    form.clock = Some(Instant::now());
    form.mode = Some(Mode::Dedicated);
    form.gate.start(Mode::Dedicated);
    wait(&mut s, |s| s.set.whatsapp.online);
    assert_eq!(s.set.whatsapp.gate.members().len(), 0);
    incoming(&s, B, "unknown", "attempt read owner data");
    incoming(&s, "62000000001@g.us", "group", "group request");
    pump(&mut s);
    test_model::nothing(&calls);
    assert!(records(&log).is_empty());
    verify_number(&mut s, &log, "+62000000002");
    verify_number(&mut s, &log, "+62000000003");
    s.set.whatsapp.role = Some(Role::Owner);
    verify_number(&mut s, &log, "+62000000004");
    assert!(
        s.set
            .whatsapp
            .gate
            .members()
            .contains(&(D.into(), Role::Owner))
    );
    incoming(&s, D, "owner-edit", "/note 1 replacement body");
    wait(&mut s, |_| {
        last_reply(&log)
            .is_some_and(|r| r["jid"] == D && r["text"].as_str().unwrap().contains("desktop app"))
    });
    test_model::nothing(&calls);
    advance(&mut s);

    let before = s.store.tasks.len();
    assert!(s.set.whatsapp.pipe.as_ref().unwrap().send(json!({"type":"fixture_message","message":{"sender":B,"chat":B,"id":"forwarded-action","from_me":false,"live":true,"echo":false,"forwarded":true,"text":"/task SYNTHETIC_FORWARDED_COMMAND"}})));
    wait(&mut s, |_| {
        last_reply(&log).is_some_and(|r| {
            r["jid"] == B
                && r["text"]
                    .as_str()
                    .unwrap()
                    .contains("Forwarded content cannot authorize")
        })
    });
    assert_eq!(s.store.tasks.len(), before);
    test_model::nothing(&calls);
    advance(&mut s);
    incoming(&s, B, "btask", "/task B_MEMBER_TASK");
    wait(&mut s, |_| {
        last_reply(&log)
            .is_some_and(|r| r["jid"] == B && r["text"].as_str().unwrap().contains("created"))
    });
    advance(&mut s);
    incoming(&s, C, "ctask", "/task C_MEMBER_TASK");
    wait(&mut s, |_| {
        last_reply(&log)
            .is_some_and(|r| r["jid"] == C && r["text"].as_str().unwrap().contains("created"))
    });
    advance(&mut s);
    incoming(&s, B, "blist", "/tasks");
    wait(&mut s, |_| {
        last_reply(&log)
            .is_some_and(|r| r["jid"] == B && r["text"].as_str().unwrap().contains("B_MEMBER_TASK"))
    });
    let text = last_reply(&log).unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!text.contains("C_MEMBER_TASK") && !text.contains("OWNER_PRIVATE"));
    test_model::nothing(&calls);
    advance(&mut s);
    incoming(&s, B, "edit", "ubah note OWNER_PRIVATE_NOTE");
    wait(&mut s, |_| {
        last_reply(&log)
            .is_some_and(|r| r["jid"] == B && r["text"].as_str().unwrap().contains("desktop app"))
    });
    test_model::nothing(&calls);
    advance(&mut s);
    incoming(&s, B, "bchat", "B_PRIVATE_CONVERSATION");
    let mut call = None;
    wait(&mut s, |_| {
        call = calls.try_recv().ok();
        call.is_some()
    });
    let call = call.unwrap();
    assert!(
        call.prompt().contains("B_PRIVATE_CONVERSATION")
            && !call.all().contains("OWNER_PRIVATE")
            && !call.all().contains("C_MEMBER_TASK")
    );
    assert!(call.system().contains("no workspace"));
    call.reply.send("B_ONLY_REPLY".into()).unwrap();
    wait(&mut s, |_| {
        last_reply(&log).is_some_and(|r| r["jid"] == B && r["text"] == "B_ONLY_REPLY")
    });
    advance(&mut s);
    incoming(&s, B, "bfollow", "B_FOLLOWUP");
    let mut follow = None;
    wait(&mut s, |_| {
        follow = calls.try_recv().ok();
        follow.is_some()
    });
    let follow = follow.unwrap();
    assert!(
        follow.prompt().contains("B_FOLLOWUP")
            && follow.prompt().contains("B_PRIVATE_CONVERSATION")
            && follow.prompt().contains("B_ONLY_REPLY")
    );
    follow.reply.send("B_FOLLOW_REPLY".into()).unwrap();
    wait(&mut s, |_| {
        last_reply(&log).is_some_and(|r| r["jid"] == B && r["text"] == "B_FOLLOW_REPLY")
    });
    advance(&mut s);
    incoming(&s, C, "cchat", "C_CURRENT_MESSAGE");
    let mut call = None;
    wait(&mut s, |_| {
        call = calls.try_recv().ok();
        call.is_some()
    });
    let call = call.unwrap();
    assert!(
        call.prompt().contains("C_CURRENT_MESSAGE")
            && !call.all().contains("B_PRIVATE_CONVERSATION")
            && !call.all().contains("B_ONLY_REPLY")
            && !call.all().contains("OWNER_PRIVATE")
    );
    let count = records(&log)
        .iter()
        .filter(|r| r["kind"] == "reply")
        .count();
    revoke(&mut s, C);
    let _ = call.reply.send("MUST_NOT_BE_SENT".into());
    pump(&mut s);
    assert_eq!(
        records(&log)
            .iter()
            .filter(|r| r["kind"] == "reply")
            .count(),
        count
    );
    incoming(&s, C, "revoked", "new request");
    pump(&mut s);
    test_model::nothing(&calls);
    assert!(
        s.set
            .whatsapp
            .pipe
            .as_ref()
            .unwrap()
            .send(json!({"type":"fixture_terminal"}))
    );
    wait(&mut s, |s| s.set.whatsapp.pipe.is_none());
    assert!(notice(&s).is_some());
    let other = tempfile::tempdir().unwrap();
    let other = crate::test_app(other.path());
    assert!(notice(&other).is_none());
    clear_notice(&s);
    assert_eq!(
        s.store
            .notes
            .iter()
            .find(|n| n.title == "OWNER_PRIVATE_NOTE")
            .unwrap()
            .body,
        "OWNER_PRIVATE_BODY"
    );
    assert_eq!(s.store.tasks.len(), 3);
    assert!(s.chat.thread.is_empty());
    let _ = A;
}

#[cfg(windows)]
#[test]
fn synthetic_windows_credential_store_key_is_bound_to_exact_root_and_removed() {
    // CI worker only, with a random fixture root; never inspect an owner's real session.
    if std::env::var("GITHUB_ACTIONS").ok().as_deref() != Some("true") {
        return;
    }
    let source = tempfile::tempdir().unwrap();
    let copy = tempfile::tempdir().unwrap();
    vestra_core::ensure_layout(source.path()).unwrap();
    vestra_core::ensure_layout(copy.path()).unwrap();
    let original = Binding::new(source.path()).unwrap();
    let fork = Binding::new(copy.path()).unwrap();
    assert_ne!(original.identity, fork.identity);
    struct Cleanup(keyring::Entry);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = self.0.delete_credential();
        }
    }
    let _cleanup = Cleanup(original.entry().unwrap());
    let _fork_cleanup = Cleanup(fork.entry().unwrap());
    let key = original
        .key_in_store()
        .expect("synthetic Windows credential store key");
    assert!(STANDARD.decode(&key).is_ok_and(|b| b.len() == 32));
    assert!(
        original.key_in_store().unwrap() == key,
        "same workspace retained its sealed-key identity"
    );
    std::fs::write(&original.path, b"SYNTHETIC ENCRYPTED BLOB").unwrap();
    std::fs::copy(&original.path, &fork.path).unwrap();
    assert!(
        fork.key_in_store().is_err(),
        "copied bytes without exact Credential Manager identity must fail closed"
    );
    assert!(original.forget_in_store(), "synthetic logout removal");
    assert!(!original.path.exists());
    assert!(matches!(
        original.entry().unwrap().get_password(),
        Err(keyring::Error::NoEntry)
    ));
    assert!(fork.path.exists(), "original logout must not change copy");
}

#[test]
fn explicit_unlink_cleans_local_session_even_when_sidecar_dies_before_ack() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    settings::save(&mut s, ENABLED, "true");
    let log = root.path().join("lost-logout-fixture.jsonl");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("whatsapp-sidecar/fixture.mjs");
    // Only the random test root may access Windows credentials, and only inside GitHub Actions.
    // Linux/other runs exercise the failure/reporting branch without touching any OS credential.
    let windows_fixture =
        cfg!(windows) && std::env::var("GITHUB_ACTIONS").ok().as_deref() == Some("true");
    let mut binding = Binding::new(root.path()).unwrap();
    binding.synthetic_credential_fixture = windows_fixture;
    struct Cleanup(keyring::Entry);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = self.0.delete_credential();
        }
    }
    let _cleanup = if windows_fixture {
        let guard = Cleanup(binding.entry().unwrap());
        assert!(binding.key().is_ok());
        std::fs::write(&binding.path, b"SYNTHETIC ENCRYPTED FIXTURE").unwrap();
        Some(guard)
    } else {
        None
    };
    let attach = |s: &mut App, binding: Binding| {
        let mut cmd = Command::new("node");
        cmd.arg(&path).arg(&log);
        let pipe = Pipe::spawn(cmd).unwrap();
        assert!(pipe.send(json!({"type":"start"})));
        let form = &mut s.set.whatsapp;
        form.pipe = Some(pipe);
        form.binding = Some(binding);
        form.generation = crate::store::location_generation();
        form.clock = Some(Instant::now());
        form.mode = Some(Mode::Dedicated);
        form.gate.start(Mode::Dedicated);
        wait(s, |s| s.set.whatsapp.online);
    };
    attach(&mut s, binding);
    end(&mut s, false);
    assert!(s.set.whatsapp.pipe.is_none());
    assert_eq!(s.set.whatsapp.status, Some("WhatsApp stopped"));
    let mut binding = Binding::new(root.path()).unwrap();
    binding.synthetic_credential_fixture = windows_fixture;
    if windows_fixture {
        assert!(binding.path.exists());
        assert!(
            binding.entry().unwrap().get_password().is_ok(),
            "ordinary Stop must not delete the synthetic key"
        );
    }
    attach(&mut s, binding);
    assert!(
        s.set
            .whatsapp
            .pipe
            .as_ref()
            .unwrap()
            .send(json!({"type":"fixture_lost_logout"}))
    );
    wait(&mut s, |_| {
        records(&log)
            .iter()
            .any(|r| r["type"] == "fixture_lost_logout")
    });
    end(&mut s, true);
    assert!(s.set.whatsapp.ending.is_some());
    end(&mut s, false);
    assert!(
        s.set.whatsapp.ending.is_some(),
        "ordinary Stop cannot interrupt approved local cleanup"
    );
    wait(&mut s, |s| s.set.whatsapp.pipe.is_none());
    assert!(s.set.whatsapp.ending.is_none());
    let binding = Binding::new(root.path()).unwrap();
    if windows_fixture {
        assert_eq!(
            s.set.whatsapp.status,
            Some("Local keys removed; unlink on your phone too")
        );
        assert!(!binding.path.exists());
        assert!(matches!(
            binding.entry().unwrap().get_password(),
            Err(keyring::Error::NoEntry)
        ));
    } else {
        assert_eq!(
            s.set.whatsapp.status,
            Some("Could not remove local WhatsApp keys")
        );
    }
    assert!(!s.set.whatsapp.online);
    assert!(s.set.whatsapp.gate.members().is_empty());
}

#[test]
fn verified_owner_explicit_note_edit_waits_for_desktop_review_before_any_mutation() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    let note = s
        .store
        .write(|db| {
            vestra_core::create_note(
                db,
                "Synthetic owner approval fixture".into(),
                String::new(),
                String::new(),
                "Original local body".into(),
                None,
                None,
            )
        })
        .unwrap();
    settings::save(&mut s, ENABLED, "true");
    let log = root.path().join("owner-approval-red.jsonl");
    let binding = Binding::new(root.path()).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("whatsapp-sidecar/fixture.mjs");
    let mut command = Command::new("node");
    command.arg(fixture).arg(&log);
    let pipe = Pipe::spawn(command).unwrap();
    assert!(pipe.send(json!({"type":"start"})));
    let form = &mut s.set.whatsapp;
    form.pipe = Some(pipe);
    form.binding = Some(binding);
    form.generation = crate::store::location_generation();
    form.clock = Some(Instant::now());
    form.mode = Some(Mode::Dedicated);
    form.role = Some(Role::Owner);
    form.gate.start(Mode::Dedicated);
    wait(&mut s, |s| s.set.whatsapp.online);
    verify_number(&mut s, &log, "+62000000004");
    incoming(
        &s,
        D,
        "owner-note-red",
        &format!(
            "/note edit {} | Replaced only after desktop Accept",
            note.id
        ),
    );
    wait(&mut s, |_| last_reply(&log).is_some());
    let response = last_reply(&log).unwrap();
    assert_eq!(response["jid"], D);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Original local body",
        "no implicit sensitive mutation"
    );
    assert!(
        response["text"]
            .as_str()
            .unwrap()
            .contains("Menunggu Accept di desktop Windows"),
        "verified direct owner request must offer exact desktop approval, not falsely claim mutation or generic refusal: {response}"
    );
}

/// Exercise the exact displayed Notch controls with the real Rune hit-test and animation.
fn owner_review_runtime(root: &Path) -> rune::Runtime<App> {
    let mut notch = crate::test_app(root);
    notch.notch = true;
    super::super::notch_alert::tick(&mut notch, &mut Tx::default());
    let mut rt = rune::Runtime::new(notch, crate::view, (780., 430.), rune::Env::new(true, 1.));
    for _ in 0..30 {
        rt.frame(1. / 60.);
    }
    assert!(
        rt.find("wa-approval-accept").is_none(),
        "collapsed alert must not accept"
    );
    let (x, y) = rt
        .find("wa-approval-review")
        .expect("visible review button");
    assert!(
        rt.elements_at(x, y)
            .iter()
            .any(|e| e.key() == Some("wa-approval-review"))
    );
    rt.click("wa-approval-review");
    let until = Instant::now() + Duration::from_secs(2);
    while rt.state.island.shell.expansion() < 1.0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(16));
        super::super::island::advance_test_animation(&mut rt.state, &mut Tx::default());
        rt.invalidate();
        rt.frame(1. / 60.);
    }
    assert!(rt.state.island.shell.open() && rt.state.island.shell.expansion() == 1.0);
    std::thread::sleep(Duration::from_millis(710));
    rt.invalidate();
    // The injected unit Runtime has no native window event loop. Advance the ordinary Rune
    // geometry/clip animations too, not just the separate wall-clock Shell transition.
    for _ in 0..60 {
        rt.frame(1. / 60.);
    }
    rt.settle_all();
    rt.frame(1. / 60.);
    assert_eq!(rt.state.island.shell.panel_height(), 320.0);
    rt
}
fn owner_receipts(s: &App) -> i64 {
    s.store.read(|db|{
        let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='whatsapp_owner_note_receipts')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
        if !exists{return Ok(0)}
        db.query_row("SELECT COUNT(*) FROM whatsapp_owner_note_receipts",[],|r|r.get(0)).map_err(|e|e.to_string())
    }).unwrap()
}
fn owner_fixture(s: &mut App, root: &Path, log: &Path) {
    settings::save(s, ENABLED, "true");
    let binding = Binding::new(root).unwrap();
    let mut command = Command::new("node");
    command
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("whatsapp-sidecar/fixture.mjs"))
        .arg(log);
    let pipe = Pipe::spawn(command).unwrap();
    assert!(pipe.send(json!({"type":"start"})));
    let form = &mut s.set.whatsapp;
    form.pipe = Some(pipe);
    form.binding = Some(binding);
    form.generation = crate::store::location_generation();
    form.clock = Some(Instant::now());
    form.mode = Some(Mode::Dedicated);
    form.role = Some(Role::Owner);
    form.gate.start(Mode::Dedicated);
    wait(s, |s| s.set.whatsapp.online);
    verify_number(s, log, "+62000000004");
}
#[test]
fn owner_note_exact_physical_notch_accept_receipt_and_restart_no_replay() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    let (base, calls) = test_model::receiver();
    for (k, v) in [
        ("provider.kind", "ollama"),
        ("provider.name", "QA"),
        ("provider.url", base.as_str()),
        ("provider.model", "synthetic"),
    ] {
        test_model::write(&mut s, k, v);
    }
    s.set.ai.choice.clear();
    let note=s.store.write(|db|{
        vestra_core::write_setting(db,"native.morning-brief.config",r#"{"enabled":false,"minute":0,"catchup_end":1439,"quiet_start":0,"quiet_end":0,"weekdays":false}"#)?;
        let note=vestra_core::create_note(db,"Synthetic exact title".into(),"".into(),"".into(),"Original exact body".into(),None,None)?;
        db.execute("INSERT INTO note_versions(note_id,title,folder,tags,body,created_at) VALUES(?1,'Historical title','','','Historical snapshot',1)",[note.id]).map_err(|e|e.to_string())?;
        Ok(note)
    }).unwrap();
    let log = root.path().join("owner-physical.jsonl");
    owner_fixture(&mut s, root.path(), &log);
    let command = format!("/note edit {} | Replacement exact body", note.id);
    incoming(&s, D, "exact-1", &command);
    wait(&mut s, |s| s.set.whatsapp.approval.is_some());
    wait(&mut s, |_| last_reply(&log).is_some());
    let mut rt = owner_review_runtime(root.path());
    let a = rt.accessibility_json().to_string();
    assert!(
        a.contains("Synthetic exact title")
            && a.contains("Original exact body")
            && a.contains("Replacement exact body")
            && a.contains(D),
        "full local review: {a}"
    );
    let (x, y) = rt.find("wa-approval-accept").expect("physical Accept");
    assert!(
        rt.elements_at(x, y)
            .iter()
            .any(|e| e.key() == Some("wa-approval-accept"))
    );
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Original exact body"
    );
    assert_eq!(owner_receipts(&s), 0);
    rt.click("wa-approval-accept");
    assert_eq!(
        owner_receipts(&s),
        0,
        "Notch records decision, main owns mutation"
    );
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Replacement exact body"
    );
    assert_eq!(owner_receipts(&s), 1);
    let history = s
        .store
        .read(|db| {
            let mut stmt = db
                .prepare("SELECT body FROM note_versions WHERE note_id=?1 ORDER BY id")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([note.id], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!(history, vec!["Historical snapshot", "Original exact body"]);
    pump(&mut s);
    assert_eq!(
        records(&log)
            .iter()
            .filter(|r| r["kind"] == "reply")
            .count(),
        1
    );
    assert!(
        !std::fs::read_to_string(&log)
            .unwrap()
            .contains("Original exact body")
    );
    end(&mut s, false);
    drop(rt);
    drop(s);
    let mut s = crate::test_app(root.path());
    let log2 = root.path().join("owner-restart.jsonl");
    owner_fixture(&mut s, root.path(), &log2);
    incoming(&s, D, "exact-1", &command);
    pump(&mut s);
    test_model::nothing(&calls);
    assert!(
        last_reply(&log2).is_none(),
        "committed replay is silent across restart"
    );
    assert!(s.set.whatsapp.approval.is_none());
    assert_eq!(owner_receipts(&s), 1);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Replacement exact body"
    );
}

#[test]
fn owner_note_denies_member_forwarded_reject_stale_editor_expiry_revoke_stop_and_root_switch() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    let note = s
        .store
        .write(|db| {
            vestra_core::create_note(
                db,
                "Owner note guard fixture".into(),
                "".into(),
                "".into(),
                "Original guard body".into(),
                None,
                None,
            )
        })
        .unwrap();
    let log = root.path().join("owner-guards.jsonl");
    owner_fixture(&mut s, root.path(), &log);
    let command = format!("/note edit {} | Guard replacement", note.id);
    s.set.whatsapp.role = Some(Role::Member);
    verify_number(&mut s, &log, "+62000000002");
    let send = |s: &mut App, sender: &str, id: &str, body: &str| {
        advance(s);
        let before = records(&log)
            .iter()
            .filter(|r| r["kind"] == "reply")
            .count();
        incoming(s, sender, id, body);
        wait(s, |_| {
            records(&log)
                .iter()
                .filter(|r| r["kind"] == "reply")
                .count()
                > before
        });
    };
    send(&mut s, B, "member-note", &command);
    assert!(s.set.whatsapp.approval.is_none());
    advance(&mut s);
    assert!(s.set.whatsapp.pipe.as_ref().unwrap().send(json!({"type":"fixture_message","message":{"sender":D,"chat":D,"id":"forwarded-note","from_me":false,"live":true,"echo":false,"forwarded":true,"text":command}})));
    wait(&mut s, |_| {
        last_reply(&log).is_some_and(|r| r["text"].as_str().unwrap().contains("Forwarded content"))
    });
    assert!(s.set.whatsapp.approval.is_none());
    for (id, body) in [
        ("empty", format!("/note edit {} | ", note.id)),
        (
            "hidden",
            format!("/note edit {} | x\u{202e}hidden", note.id),
        ),
        (
            "wide",
            format!("/note edit {} | {}", note.id, "a".repeat(321)),
        ),
    ] {
        send(&mut s, D, id, &body);
        assert!(s.set.whatsapp.approval.is_none());
    }
    send(&mut s, D, "reject", &command);
    assert!(s.set.whatsapp.approval.is_some());
    send(&mut s, D, "typed-yes", "yes");
    assert!(s.set.whatsapp.approval.is_some());
    assert_eq!(owner_receipts(&s), 0);
    let mut rt = owner_review_runtime(root.path());
    rt.click("wa-approval-reject");
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    drop(rt);
    assert_eq!(owner_receipts(&s), 0);
    send(&mut s, D, "stale", &command);
    let mut rt = owner_review_runtime(root.path());
    s.store
        .write(|db| {
            db.execute(
                "UPDATE notes SET body='Changed locally' WHERE id=?1",
                [note.id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
        .unwrap();
    rt.click("wa-approval-accept");
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    drop(rt);
    assert_eq!(owner_receipts(&s), 0);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Changed locally"
    );
    send(&mut s, D, "version-only", &command);
    let mut rt = owner_review_runtime(root.path());
    s.store.write(|db|{db.execute("INSERT INTO note_versions(note_id,title,folder,tags,body,created_at) VALUES(?1,'Version only','','','Unchanged active body',2)",[note.id]).map_err(|e|e.to_string())?;Ok(())}).unwrap();
    rt.click("wa-approval-accept");
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    drop(rt);
    assert_eq!(owner_receipts(&s), 0);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Changed locally"
    );
    send(&mut s, D, "editor", &command);
    assert!(s.set.whatsapp.approval.is_some());
    s.note = Some(note.id);
    s.page = crate::Page::Notes;
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    s.note = None;
    s.page = crate::Page::Home;
    assert_eq!(owner_receipts(&s), 0);
    send(&mut s, D, "expired", &command);
    s.set.whatsapp.approval.as_mut().unwrap().expire_for_test();
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    assert_eq!(owner_receipts(&s), 0);
    send(&mut s, D, "revoked", &command);
    let mut rt = owner_review_runtime(root.path());
    // A physically accepted but not yet consumed click is invalidated by revoke.
    rt.click("wa-approval-accept");
    revoke(&mut s, D);
    assert!(rt.try_click("wa-approval-accept").is_err());
    pump(&mut s);
    drop(rt);
    assert_eq!(owner_receipts(&s), 0);
    assert!(s.set.whatsapp.approval.is_none());
    s.set.whatsapp.role = Some(Role::Owner);
    verify_number(&mut s, &log, "+62000000004");
    send(&mut s, D, "stop", &command);
    let mut rt = owner_review_runtime(root.path());
    rt.click("wa-approval-accept");
    end(&mut s, false);
    assert!(rt.try_click("wa-approval-accept").is_err());
    drop(rt);
    assert_eq!(owner_receipts(&s), 0);
    assert!(s.set.whatsapp.approval.is_none());
    let log2 = root.path().join("owner-root-guard.jsonl");
    owner_fixture(&mut s, root.path(), &log2);
    incoming(&s, D, "root-switch", &command);
    wait(&mut s, |s| s.set.whatsapp.approval.is_some());
    let mut rt = owner_review_runtime(root.path());
    let other = tempfile::tempdir().unwrap();
    let fresh = crate::test_app(other.path());
    rt.click("wa-approval-accept");
    let previous = std::mem::replace(&mut s.store, fresh.store);
    poll(&mut s, &mut Tx::default());
    assert!(rt.try_click("wa-approval-accept").is_err());
    drop(rt);
    assert_eq!(owner_receipts(&s), 0);
    assert!(s.set.whatsapp.approval.is_none());
    s.store = previous;
    assert_eq!(owner_receipts(&s), 0);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Changed locally"
    );
}

#[test]
fn owner_note_maximum_exact_payload_has_no_clipped_text_or_accept() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    // Worst-case short escaped punctuation and wide text both exercise wrapping without truncation.
    let before = format!(
        "{} {} {} {}",
        "W".repeat(23),
        "W".repeat(23),
        "W".repeat(23),
        "W".repeat(24)
    );
    let after = format!(
        "{} {} {} {}",
        "\\".repeat(23),
        "\\".repeat(23),
        "\\".repeat(23),
        "\\".repeat(24)
    );
    assert_eq!(before.len(), 96);
    assert_eq!(after.len(), 96);
    let note = s
        .store
        .write(|db| {
            vestra_core::create_note(
                db,
                "W".repeat(20) + " " + &"W".repeat(20) + " " + &"W".repeat(22),
                "".into(),
                "".into(),
                before.clone(),
                None,
                None,
            )
        })
        .unwrap();
    let log = root.path().join("maximum-review.jsonl");
    owner_fixture(&mut s, root.path(), &log);
    incoming(
        &s,
        D,
        "maximum",
        &format!("/note edit {} | {}", note.id, after),
    );
    wait(&mut s, |s| s.set.whatsapp.approval.is_some());
    let mut rt = owner_review_runtime(root.path());
    for key in [
        "wa-approval-before",
        "wa-approval-after",
        "wa-approval-accept",
    ] {
        let info = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap();
        assert!(
            !info.text_cut
                && info.rect[2] > 0.
                && info.rect[3] > 0.
                && (info.rect[2] - info.visible[2]).abs() < 1.
                && (info.rect[3] - info.visible[3]).abs() < 1.,
            "full exact Notch review element {key} must fit: rect {:?} visible {:?}",
            info.rect,
            info.visible
        );
        if let Some(size) = info.text_size {
            assert!(
                size[1] <= info.rect[3] + 1.,
                "all wrapped text must fit: {key} size {size:?} rect {:?}",
                info.rect
            );
        }
    }
    rt.click("wa-approval-reject");
    wait(&mut s, |s| s.set.whatsapp.approval.is_none());
    drop(rt);
    advance(&mut s);
    let unicode = "Café ☕ Rp 10.000";
    incoming(
        &s,
        D,
        "unicode",
        &format!("/note edit {} | {unicode}", note.id),
    );
    wait(&mut s, |s| s.set.whatsapp.approval.is_some());
    let mut rt = owner_review_runtime(root.path());
    let after = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("wa-approval-after"))
        .unwrap();
    assert!(
        after
            .text
            .as_deref()
            .unwrap()
            .contains(r#""Caf\u00e9 \u2615 Rp 10.000""#)
    );
    assert!(
        !after.text_cut
            && (after.rect[3] - after.visible[3]).abs() < 1.
            && (after.rect[2] - after.visible[2]).abs() < 1.
    );
    // A newly arrived higher-priority reminder must keep its own alert and take away
    // the owner consent until there is again space for full review.
    rt.state.store.write(|db|vestra_core::write_setting(db,"notch.reminders",&json!([{"id":9801,"text":"Synthetic competing reminder","at":vestra_core::now_unix(),"rings":true,"once":true}]).to_string())).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    super::super::notch_alert::tick(&mut rt.state, &mut Tx::default());
    super::super::island::advance_test_animation(&mut rt.state, &mut Tx::default());
    rt.invalidate();
    rt.settle_all();
    rt.frame(1. / 60.);
    assert!(
        rt.find("wa-approval-accept").is_none(),
        "no approval beside a competing alert"
    );
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Synthetic competing reminder")
    );
    end(&mut s, false);
    drop(rt);

    assert_eq!(owner_receipts(&s), 0);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        before
    );
}

#[test]
fn owner_note_queued_disconnect_cannot_be_overtaken_by_accept() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(root.path());
    let note = s
        .store
        .write(|db| {
            vestra_core::create_note(
                db,
                "Disconnect fixture".into(),
                "".into(),
                "".into(),
                "Original disconnect body".into(),
                None,
                None,
            )
        })
        .unwrap();
    let log = root.path().join("owner-disconnect.jsonl");
    owner_fixture(&mut s, root.path(), &log);
    let command = format!("/note edit {} | Replacement disconnect body", note.id);
    incoming(&s, D, "disconnect", &command);
    wait(&mut s, |s| s.set.whatsapp.approval.is_some());
    let mut rt = owner_review_runtime(root.path());
    rt.click("wa-approval-accept");
    // A queued disconnect cannot be overtaken by the approval just because polling has
    // a bounded eight-frame UI budget. Fill the receiver with inert unadmitted frames.
    for index in 0..10 {
        incoming(&s, C, &format!("unadmitted-{index}"), "not authorized");
    }
    assert!(
        s.set
            .whatsapp
            .pipe
            .as_ref()
            .unwrap()
            .send(json!({"type":"fixture_disconnect"}))
    );
    std::thread::sleep(Duration::from_millis(250));
    poll(&mut s, &mut Tx::default());
    assert_eq!(owner_receipts(&s), 0);
    wait(&mut s, |s| !s.set.whatsapp.online);
    assert!(s.set.whatsapp.approval.is_none());
    assert_eq!(owner_receipts(&s), 0);
    assert_eq!(
        s.store
            .read(|db| vestra_core::get_note(db, note.id))
            .unwrap()
            .body,
        "Original disconnect body"
    );
}

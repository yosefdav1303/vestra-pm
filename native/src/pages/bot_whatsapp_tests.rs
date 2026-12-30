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

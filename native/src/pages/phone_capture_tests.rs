use super::*;
use crate::pages::{migration_gate_tests::ENV, test_model};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpStream},
    path::Path,
};

fn request(port: u16, v: Value) -> Option<Value> {
    let mut stream = TcpStream::connect_timeout(
        &SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into(),
        Duration::from_secs(2),
    )
    .ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    let b = serde_json::to_vec(&v).unwrap();
    stream.write_all(&(b.len() as u32).to_be_bytes()).ok()?;
    stream.write_all(&b).ok()?;
    let mut size = [0; 4];
    stream.read_exact(&mut size).ok()?;
    let n = u32::from_be_bytes(size) as usize;
    if n > 4096 {
        return None;
    }
    let mut response = vec![0; n];
    stream.read_exact(&mut response).ok()?;
    serde_json::from_slice(&response).ok()
}
fn pair_value(c: &wire::Challenge) -> Value {
    json!({"type":"pair","nonce":c.nonce,"code":c.code,"device":c.device,"role":c.role})
}
fn paired(svc: &Service) -> String {
    let c = svc.challenge().unwrap();
    let response = request(svc.port, pair_value(&c)).unwrap();
    assert_eq!(response["state"], "paired_fixture_only");
    response["token"].as_str().unwrap().to_owned()
}
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(w, h, image::Rgb([210, 220, 230]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}
fn jpeg() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(12, 8, image::Rgb([210, 220, 230]))
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}
fn wav(seconds: u32) -> Vec<u8> {
    let samples = seconds * 16000;
    let data = samples * 2;
    let mut v = Vec::with_capacity((44 + data) as usize);
    v.extend(b"RIFF");
    v.extend((36 + data).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(16000u32.to_le_bytes());
    v.extend(32000u32.to_le_bytes());
    v.extend(2u16.to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(b"data");
    v.extend(data.to_le_bytes());
    v.resize((44 + data) as usize, 0);
    v
}
fn upload(
    token: &str,
    role: Role,
    id: &str,
    format: &str,
    bytes: &[u8],
    kind: Kind,
    title: &str,
    body: &str,
) -> Value {
    json!({"type":"upload","token":token,"device":"fixture-device","role":role,"id":id,"format":format,"bytes_base64":STANDARD.encode(bytes),"draft":{"kind":kind,"title":title,"body":body}})
}
fn denied(v: Option<Value>) {
    assert!(v.is_none_or(|x| x["ok"] == false));
}
fn wait(mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < until, "fixture did not settle");
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn receipt_count(s: &App) -> i64 {
    s.store.read(|db|{let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='phone_capture_receipts')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{return Ok(0)}db.query_row("SELECT COUNT(*) FROM phone_capture_receipts",[],|r|r.get(0)).map_err(|e|e.to_string())}).unwrap()
}

#[test]
fn phone_capture_real_loopback_nonce_attempts_expiry_role_media_and_replay() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let svc = Service::start(
        "binding".into(),
        "principal".into(),
        "device-scope".into(),
        "fixture-device".into(),
        Role::Owner,
    )
    .unwrap();
    let c = svc.challenge().unwrap();
    let correct = pair_value(&c);
    assert!(svc.descriptor(&c).starts_with(&format!(
        "vestra-capture-fixture://127.0.0.1:{}/pair?nonce=",
        svc.port
    )));
    assert!(!svc.descriptor(&c).contains(&format!("code={}", c.code)));
    for field in ["nonce", "code", "device", "role", "nonce"] {
        let mut bad = correct.clone();
        bad[field] = if field == "role" {
            json!("member")
        } else {
            json!("incorrect")
        };
        denied(request(svc.port, bad));
    }
    denied(request(svc.port, correct));
    assert!(svc.challenge().is_none() && !svc.paired());
    svc.stop();
    let port = svc.port;
    drop(svc);
    wait(|| TcpStream::connect(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).is_err());
    let svc = Service::start(
        "binding".into(),
        "principal".into(),
        "device-scope".into(),
        "fixture-device".into(),
        Role::Owner,
    )
    .unwrap();
    let expired = pair_value(&svc.challenge().unwrap());
    svc.expire_challenge();
    denied(request(svc.port, expired));
    drop(svc);
    let svc = Service::start(
        "binding".into(),
        "principal".into(),
        "device-scope".into(),
        "fixture-device".into(),
        Role::Owner,
    )
    .unwrap();
    let pair = pair_value(&svc.challenge().unwrap());
    let token = paired(&svc);
    assert!(svc.paired() && svc.challenge().is_none());
    denied(request(svc.port, pair));
    let media = png(12, 8);
    let valid = upload(
        &token,
        Role::Owner,
        "image-id",
        "png",
        &media,
        Kind::Note,
        "Receipt test",
        "Manual capture details",
    );
    for (field, val) in [
        ("token", json!("invalid")),
        ("device", json!("other-device")),
        ("role", json!("member")),
        ("format", json!("wav")),
        ("bytes_base64", json!("not base64")),
        ("path", json!("C:/private/file")),
    ] {
        let mut bad = valid.clone();
        bad[field] = val;
        denied(request(svc.port, bad));
        assert!(svc.take().is_none());
    }
    let large = upload(
        &token,
        Role::Owner,
        "large",
        "png",
        &png(1025, 8),
        Kind::Note,
        "Too wide",
        "Refuse image dimensions",
    );
    denied(request(svc.port, large));
    denied(request(
        svc.port,
        upload(
            &token,
            Role::Owner,
            "large-bytes",
            "png",
            &vec![0; 512 * 1024 + 1],
            Kind::Note,
            "Too big",
            "Refuse byte count",
        ),
    ));
    let mut bad_wav = wav(1);
    bad_wav[22] = 2;
    denied(request(
        svc.port,
        upload(
            &token,
            Role::Owner,
            "bad-audio",
            "wav",
            &bad_wav,
            Kind::Task,
            "Bad WAV",
            "Refuse stereo",
        ),
    ));
    let response = request(svc.port, valid.clone()).unwrap();
    assert_eq!(response["state"], "volatile_received_not_saved");
    assert_eq!(response["source_sha256"], wire::sha(&media));
    let offer = svc.take().expect("validated volatile upload");
    assert!(svc.live(&offer));
    assert_eq!(offer.media.digest, wire::sha(&media));
    assert_eq!(offer.media.dimensions, Some((12, 8)));
    assert_eq!(offer.media.bytes, media.len());
    assert_eq!(offer.draft.body, "Manual capture details");
    denied(request(svc.port, valid.clone()));
    svc.finish();
    denied(request(svc.port, valid));
    let image = jpeg();
    let j = request(
        svc.port,
        upload(
            &token,
            Role::Owner,
            "jpeg",
            "jpeg",
            &image,
            Kind::Task,
            "Image task",
            "Manually entered",
        ),
    )
    .unwrap();
    assert_eq!(j["source_sha256"], wire::sha(&image));
    assert_eq!(svc.take().unwrap().media.dimensions, Some((12, 8)));
    svc.finish();
    let audio = wav(30);
    let w = request(
        svc.port,
        upload(
            &token,
            Role::Owner,
            "audio",
            "wav",
            &audio,
            Kind::Task,
            "Voice task",
            "Manual text only",
        ),
    )
    .unwrap();
    assert_eq!(w["source_sha256"], wire::sha(&audio));
    assert_eq!(svc.take().unwrap().media.duration_ms, Some(30000));
    svc.finish();
    svc.stop();
    denied(request(
        svc.port,
        upload(
            &token,
            Role::Owner,
            "revoked",
            "png",
            &media,
            Kind::Task,
            "No writes",
            "Revoked token",
        ),
    ));
    drop(svc);
}

fn main_runtime(root: &Path, role: Role) -> rune::Runtime<App> {
    main_runtime_device(root, role, "fixture-device")
}
fn main_runtime_device(root: &Path, role: Role, device: &str) -> rune::Runtime<App> {
    let mut app = crate::test_app(root);
    app.store.write(|db|{vestra_core::write_setting(db,"native.onboarded","1")?;vestra_core::write_setting(db,"native.name","Synthetic Capture QA")?;vestra_core::write_setting(db,"native.morning-brief.config",r#"{"enabled":false,"minute":0,"catchup_end":1439,"quiet_start":0,"quiet_end":0,"weekdays":false}"#)?;Ok(())}).unwrap();
    let mut rt = rune::Runtime::new(app, crate::view, (1440., 900.), rune::Env::new(true, 1.));
    for _ in 0..20 {
        rt.frame(1. / 60.);
    }
    rt.click("Settings");
    rt.click("set-nav-26");
    assert!(rt.find("phone-capture-start").is_none());
    rt.click("phone-capture-enable");
    rt.state.set.phone.device = TextEdit::new(device);
    rt.invalidate();
    rt.frame(1. / 60.);
    rt.click(if role == Role::Owner {
        "phone-role-owner"
    } else {
        "phone-role-member"
    });
    rt.click("phone-capture-start");
    assert!(rt.state.set.phone.service.is_some() && rt.find("phone-capture-qr").is_some());
    rt
}
fn admit_main(main: &mut rune::Runtime<App>, value: Value) {
    let port = main.state.set.phone.service.as_ref().unwrap().port;
    assert_eq!(
        request(port, value).unwrap()["state"],
        "volatile_received_not_saved"
    );
    wait(|| {
        poll(&mut main.state, &mut Tx::default());
        main.state.set.phone.pending.is_some()
    });
}
fn review_runtime(root: &Path) -> rune::Runtime<App> {
    let mut app = crate::test_app(root);
    app.notch = true;
    super::super::notch_alert::tick(&mut app, &mut Tx::default());
    let mut rt = rune::Runtime::new(app, crate::view, (780., 430.), rune::Env::new(true, 1.));
    for _ in 0..30 {
        rt.frame(1. / 60.);
    }
    assert!(rt.find("phone-review-accept").is_none());
    let (x, y) = rt.find("phone-review-open").expect("visible review card");
    assert!(
        rt.elements_at(x, y)
            .iter()
            .any(|e| e.key() == Some("phone-review-open"))
    );
    rt.click("phone-review-open");
    let until = Instant::now() + Duration::from_secs(2);
    while rt.state.island.shell.expansion() < 1. && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(16));
        island::advance_test_animation(&mut rt.state, &mut Tx::default());
        rt.invalidate();
        rt.frame(1. / 60.);
    }
    assert!(rt.state.island.shell.open() && rt.state.island.shell.expansion() == 1.);
    std::thread::sleep(Duration::from_millis(710));
    rt.invalidate();
    for _ in 0..60 {
        rt.frame(1. / 60.);
    }
    rt.settle_all();
    rt.frame(1. / 60.);
    assert_eq!(rt.state.island.shell.panel_height(), 320.);
    rt
}
fn physical(rt: &mut rune::Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).expect("actual physical review control");
    assert!(
        rt.elements_at(x, y).iter().any(|e| e.key() == Some(key)),
        "visible hit target {key}"
    );
    rt.click(key);
}
fn settle_main(main: &mut rune::Runtime<App>) {
    wait(|| {
        poll(&mut main.state, &mut Tx::default());
        main.state.set.phone.pending.is_none()
    });
}

#[test]
fn phone_capture_owner_image_actual_pointer_accept_receipt_and_silent_workspace_replay() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut main = main_runtime(root.path(), Role::Owner);
    let (base, calls) = test_model::receiver();
    for (k, v) in [
        ("provider.kind", "ollama"),
        ("provider.name", "QA"),
        ("provider.url", base.as_str()),
        ("provider.model", "synthetic"),
    ] {
        test_model::write(&mut main.state, k, v);
    }
    main.state.set.ai.choice.clear();
    let port = main.state.set.phone.service.as_ref().unwrap().port;
    let token = paired(main.state.set.phone.service.as_ref().unwrap());
    let media = png(24, 16);
    let title = "Manual receipt note";
    let body = "Merchant Example; total 12000";
    let value = upload(
        &token,
        Role::Owner,
        "owner-image",
        "png",
        &media,
        Kind::Note,
        title,
        body,
    );
    admit_main(&mut main, value.clone());
    let mut rt = review_runtime(root.path());
    let a = rt.accessibility_json().to_string();
    assert!(
        a.contains(title)
            && a.contains(body)
            && a.contains(&wire::sha(&media))
            && a.contains("fixture-device")
            && a.contains("Manual draft only"),
        "full exact review {a}"
    );
    for key in [
        "phone-review-digest",
        "phone-review-title",
        "phone-review-body",
        "phone-review-accept",
    ] {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap();
        assert!(
            !e.text_cut
                && (e.rect[2] - e.visible[2]).abs() < 1.
                && (e.rect[3] - e.visible[3]).abs() < 1.,
            "full review visible: {key} {:?} {:?}",
            e.rect,
            e.visible
        );
    }
    assert!(main.state.store.notes.is_empty() && main.state.store.tasks.is_empty());
    assert_eq!(receipt_count(&main.state), 0);
    physical(&mut rt, "phone-review-accept");
    assert_eq!(
        receipt_count(&main.state),
        0,
        "physical decision alone does not write"
    );
    settle_main(&mut main);
    assert_eq!(main.state.store.notes.len(), 1);
    assert_eq!(main.state.store.notes[0].title, title);
    assert_eq!(main.state.store.notes[0].body, body);
    assert!(main.state.store.tasks.is_empty() && main.state.store.files.is_empty());
    assert_eq!(receipt_count(&main.state), 1);
    let receipt=main.state.store.read(|db|db.query_row("SELECT role,kind,media_kind,media_bytes,source_digest,width,height,length(action),length(session),length(title_digest),length(body_digest) FROM phone_capture_receipts",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?,r.get::<_,i64>(5)?,r.get::<_,i64>(6)?,r.get::<_,i64>(7)?,r.get::<_,i64>(8)?,r.get::<_,i64>(9)?,r.get::<_,i64>(10)?))).map_err(|e|e.to_string())).unwrap();
    assert_eq!(
        receipt,
        (
            "owner".into(),
            "note".into(),
            "png".into(),
            media.len() as i64,
            wire::sha(&media),
            24,
            16,
            64,
            64,
            64,
            64
        )
    );
    denied(request(port, value));
    main.click("phone-capture-enable");
    drop(rt);
    drop(main);
    wait(|| TcpStream::connect(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).is_err());
    let mut fresh = main_runtime(root.path(), Role::Owner);
    let newport = fresh.state.set.phone.service.as_ref().unwrap().port;
    let newtoken = paired(fresh.state.set.phone.service.as_ref().unwrap());
    denied(request(
        newport,
        upload(
            &token,
            Role::Owner,
            "stale-token",
            "png",
            &media,
            Kind::Note,
            title,
            body,
        ),
    ));
    assert_eq!(
        request(
            newport,
            upload(
                &newtoken,
                Role::Owner,
                "owner-image",
                "png",
                &media,
                Kind::Note,
                title,
                body
            )
        )
        .unwrap()["state"],
        "volatile_received_not_saved"
    );
    poll(&mut fresh.state, &mut Tx::default());
    assert!(fresh.state.set.phone.pending.is_none());
    assert_eq!(receipt_count(&fresh.state), 1);
    assert_eq!(fresh.state.store.notes.len(), 1);
    test_model::nothing(&calls);
}

#[test]
fn phone_capture_member_only_own_task_real_wav_reject_then_accept() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut main = main_runtime(root.path(), Role::Member);
    main.state
        .store
        .write(|db| {
            vestra_core::create_note(
                db,
                "Owner private note".into(),
                String::new(),
                String::new(),
                "Owner private body".into(),
                None,
                None,
            )?;
            vestra_core::create_task(
                db,
                "Owner private task".into(),
                "Owner private description".into(),
                "medium".into(),
                None,
                None,
            )?;
            Ok(())
        })
        .unwrap();
    let svc = main.state.set.phone.service.as_ref().unwrap();
    let token = paired(svc);
    let port = svc.port;
    let audio = wav(30);
    denied(request(
        port,
        upload(
            &token,
            Role::Member,
            "note",
            "wav",
            &audio,
            Kind::Note,
            "Forbidden",
            "Member cannot touch notes",
        ),
    ));
    denied(request(port, json!({"type":"read_notes","token":token})));
    denied(request(
        port,
        upload(
            &token,
            Role::Owner,
            "role",
            "wav",
            &audio,
            Kind::Task,
            "Role spoof",
            "Reject",
        ),
    ));
    assert!(main.state.set.phone.pending.is_none());
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Member,
            "reject",
            "wav",
            &audio,
            Kind::Task,
            "Member first task",
            "My manual recording note",
        ),
    );
    let mut rt = review_runtime(root.path());
    let a = rt.accessibility_json().to_string();
    assert!(
        a.contains("Member first task")
            && a.contains("30000 ms")
            && !a.contains("Owner private body")
            && !a.contains("Owner private note")
    );
    physical(&mut rt, "phone-review-reject");
    settle_main(&mut main);
    drop(rt);
    assert_eq!(main.state.store.tasks.len(), 1);
    assert_eq!(receipt_count(&main.state), 0);
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Member,
            "accept",
            "wav",
            &audio,
            Kind::Task,
            "Member own new task",
            "My manual task body",
        ),
    );
    let mut rt = review_runtime(root.path());
    physical(&mut rt, "phone-review-accept");
    assert_eq!(receipt_count(&main.state), 0);
    settle_main(&mut main);
    assert_eq!(main.state.store.tasks.len(), 2);
    assert_eq!(main.state.store.notes.len(), 1);
    assert_eq!(main.state.store.notes[0].body, "Owner private body");
    assert_eq!(receipt_count(&main.state), 1);
    let oracle=main.state.store.read(|db|db.query_row("SELECT t.title,t.description,r.role,r.media_kind,r.duration_ms,r.source_digest,a.principal=r.principal FROM phone_capture_receipts r JOIN tasks t ON t.id=r.target JOIN phone_capture_own_tasks a ON a.task=t.id",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,i64>(4)?,r.get::<_,String>(5)?,r.get::<_,bool>(6)?))).map_err(|e|e.to_string())).unwrap();
    assert_eq!(
        oracle,
        (
            "Member own new task".into(),
            "My manual task body".into(),
            "member".into(),
            "wav".into(),
            30000,
            wire::sha(&audio),
            true
        )
    );
    assert!(main.state.store.files.is_empty());
}

#[test]
fn phone_capture_physical_accept_then_revoke_or_root_profile_change_writes_nothing() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut main = main_runtime(root.path(), Role::Owner);
    let token = paired(main.state.set.phone.service.as_ref().unwrap());
    let media = png(20, 20);
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Owner,
            "revoke",
            "png",
            &media,
            Kind::Note,
            "No write",
            "Revoke after exact click",
        ),
    );
    let mut rt = review_runtime(root.path());
    physical(&mut rt, "phone-review-accept");
    main.invalidate();
    main.frame(1. / 60.);
    main.click("phone-capture-revoke");
    assert!(main.state.set.phone.pending.is_none());
    assert_eq!(receipt_count(&main.state), 0);
    assert!(main.state.store.notes.is_empty());
    drop(rt);
    drop(main);
    let mut main = main_runtime(root.path(), Role::Owner);
    let token = paired(main.state.set.phone.service.as_ref().unwrap());
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Owner,
            "profile",
            "png",
            &media,
            Kind::Note,
            "No write",
            "Profile changes invalidate",
        ),
    );
    let mut rt = review_runtime(root.path());
    physical(&mut rt, "phone-review-accept");
    main.state
        .store
        .write(|db| vestra_core::write_setting(db, "native.name", "Changed local profile"))
        .unwrap();
    poll(&mut main.state, &mut Tx::default());
    assert!(main.state.set.phone.pending.is_none());
    assert_eq!(receipt_count(&main.state), 0);
    assert!(main.state.store.notes.is_empty());
    drop(rt);
}

#[test]
fn phone_capture_exact_maximum_payload_and_competing_reminder_cannot_hide_authority() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let device = "W".repeat(32);
    let mut main = main_runtime_device(root.path(), Role::Owner, &device);
    let token = paired(main.state.set.phone.service.as_ref().unwrap());
    let media = png(8, 8);
    let title = format!("{} {} {}", "W".repeat(20), "W".repeat(20), "W".repeat(22));
    let body = format!(
        "{} {} {} {}",
        "\\".repeat(23),
        "\\".repeat(23),
        "\\".repeat(23),
        "\\".repeat(24)
    );
    assert_eq!(title.len(), 64);
    assert_eq!(body.len(), 96);
    let mut value = upload(
        &token,
        Role::Owner,
        "max",
        "png",
        &media,
        Kind::Note,
        &title,
        &body,
    );
    value["device"] = json!(device);
    admit_main(&mut main, value);
    let mut rt = review_runtime(root.path());
    for key in [
        "phone-review-device",
        "phone-review-digest",
        "phone-review-title",
        "phone-review-body",
        "phone-review-accept",
    ] {
        let e = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap();
        assert!(
            !e.text_cut
                && e.rect[2] > 0.
                && e.rect[3] > 0.
                && (e.rect[2] - e.visible[2]).abs() < 1.
                && (e.rect[3] - e.visible[3]).abs() < 1.,
            "complete bounded review visible {key} rect {:?} shown {:?}",
            e.rect,
            e.visible
        );
        if let Some(size) = e.text_size {
            assert!(
                size[1] <= e.rect[3] + 1.,
                "complete text height {key} {size:?}"
            );
        }
    }
    rt.state.store.write(|db|vestra_core::write_setting(db,"notch.reminders",&json!([{"id":9001,"text":"Synthetic competing reminder","at":vestra_core::now_unix(),"rings":true,"once":true}]).to_string())).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    super::super::notch_alert::tick(&mut rt.state, &mut Tx::default());
    island::advance_test_animation(&mut rt.state, &mut Tx::default());
    rt.invalidate();
    rt.settle_all();
    rt.frame(1. / 60.);
    assert!(rt.find("phone-review-accept").is_none());
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Synthetic competing reminder")
    );
    main.state.set.phone.stop("Phone capture stopped");
    assert_eq!(receipt_count(&main.state), 0);
}

#[test]
fn phone_capture_accepted_decision_expired_or_root_switched_never_commits() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut main = main_runtime(root.path(), Role::Owner);
    let token = paired(main.state.set.phone.service.as_ref().unwrap());
    let media = png(10, 10);
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Owner,
            "expired",
            "png",
            &media,
            Kind::Note,
            "Expired proposal",
            "No note write",
        ),
    );
    let mut rt = review_runtime(root.path());
    physical(&mut rt, "phone-review-accept");
    main.state.set.phone.pending.as_mut().unwrap().offer.expires =
        Instant::now() - Duration::from_millis(1);
    settle_main(&mut main);
    assert_eq!(receipt_count(&main.state), 0);
    assert!(main.state.store.notes.is_empty());
    drop(rt);
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Owner,
            "root-switch",
            "png",
            &media,
            Kind::Note,
            "Wrong root",
            "No note write",
        ),
    );
    let mut rt = review_runtime(root.path());
    physical(&mut rt, "phone-review-accept");
    let other = tempfile::tempdir().unwrap();
    let fresh = crate::test_app(other.path());
    let previous = std::mem::replace(&mut main.state.store, fresh.store);
    poll(&mut main.state, &mut Tx::default());
    assert!(main.state.set.phone.pending.is_none());
    assert_eq!(receipt_count(&main.state), 0);
    assert!(main.state.store.notes.is_empty());
    main.state.store = previous;
    assert_eq!(receipt_count(&main.state), 0);
    assert!(main.state.store.notes.is_empty());
    drop(rt);
    drop(main);
    let fresh = crate::test_app(root.path());
    assert!(
        !fresh.set.phone.enabled
            && fresh.set.phone.service.is_none()
            && fresh.set.phone.pending.is_none()
    );
    assert_eq!(receipt_count(&fresh), 0);
}

#[test]
fn phone_capture_committed_device_message_cannot_replay_after_role_changes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let mut main = main_runtime(root.path(), Role::Owner);
    let token = paired(main.state.set.phone.service.as_ref().unwrap());
    let media = png(10, 10);
    admit_main(
        &mut main,
        upload(
            &token,
            Role::Owner,
            "same-device-message",
            "png",
            &media,
            Kind::Task,
            "Owner original task",
            "Only one accepted task",
        ),
    );
    let mut rt = review_runtime(root.path());
    physical(&mut rt, "phone-review-accept");
    settle_main(&mut main);
    assert_eq!(receipt_count(&main.state), 1);
    main.state.set.phone.disable();
    drop(rt);
    drop(main);
    let mut member = main_runtime(root.path(), Role::Member);
    let svc = member.state.set.phone.service.as_ref().unwrap();
    let token = paired(svc);
    let response = request(
        svc.port,
        upload(
            &token,
            Role::Member,
            "same-device-message",
            "png",
            &media,
            Kind::Task,
            "Replayed owner request",
            "Must not offer another task",
        ),
    )
    .unwrap();
    assert_eq!(response["state"], "volatile_received_not_saved");
    poll(&mut member.state, &mut Tx::default());
    assert!(
        member.state.set.phone.pending.is_none(),
        "same authenticated device and message must not get a fresh review by switching roles"
    );
    assert_eq!(receipt_count(&member.state), 1);
    assert_eq!(member.state.store.tasks.len(), 1);
    assert_eq!(member.state.store.tasks[0].title, "Owner original task");
    let member_principal = Scope::from(&member.state)
        .unwrap()
        .principal("fixture-device", Role::Member);
    let own = member
        .state
        .store
        .read(|db| {
            db.query_row(
                "SELECT COUNT(*) FROM phone_capture_own_tasks WHERE principal=?1",
                [member_principal],
                |r| r.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!(
        own, 0,
        "Member did not inherit Owner task provenance after role change"
    );
}

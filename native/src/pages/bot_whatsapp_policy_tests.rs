use super::*;
const A: &str = "62000000001@s.whatsapp.net";
const B: &str = "62000000002@s.whatsapp.net";
const C: &str = "62000000003@s.whatsapp.net";
fn msg(sender: &str, id: &str, from_me: bool) -> Incoming {
    Incoming {
        sender: sender.into(),
        chat: sender.into(),
        id: id.into(),
        from_me,
        live: true,
        echo: false,
        forwarded: false,
        text: "hello".into(),
    }
}
#[test]
fn deny_before_model_and_exact_self_sender() {
    let mut gate = Gate::default();
    assert!(gate.claim(&msg(A, "off", true), 0).is_none());
    gate.start(Mode::SelfChat);
    assert!(gate.claim(&msg(A, "notbound", true), 0).is_none());
    assert!(gate.bind(A));
    for m in [
        msg(B, "other", true),
        msg("62000000001@g.us", "group", true),
        msg(A, "notself", false),
        Incoming {
            echo: true,
            ..msg(A, "echo", true)
        },
        Incoming {
            chat: B.into(),
            ..msg(A, "forged-chat", true)
        },
        Incoming {
            live: false,
            ..msg(A, "history", true)
        },
    ] {
        assert!(gate.claim(&m, 0).is_none());
    }
    let permit = gate.claim(&msg(A, "own", true), 0).unwrap();
    assert_eq!(permit.role(), Role::Owner);
    assert!(gate.claim(&msg(A, "own", true), 0).is_none());
    assert!(gate.reply(&permit, 0));
    assert!(!gate.bind(B));
    assert!(!gate.allowed(&permit));
    assert!(!gate.reply(&permit, 60_000));
}
#[test]
fn verification_expiry_five_attempts_and_stale_epoch() {
    let mut gate = Gate::default();
    gate.start(Mode::Dedicated);
    assert!(gate.bind(A));
    assert!(gate.claim(&msg(B, "unknown", false), 0).is_none());
    assert!(gate.challenge(B, Role::Member, "012345".into(), 0));
    assert!(!gate.verify(B, "012345", 600_000));
    assert!(gate.claim(&msg(B, "expired", false), 600_000).is_none());
    assert!(gate.challenge(B, Role::Member, "222222".into(), 610_000));
    for _ in 0..5 {
        assert!(!gate.verify(B, "000000", 610_001));
    }
    assert!(!gate.verify(B, "222222", 610_002));
    assert!(gate.challenge(B, Role::Member, "333333".into(), 620_000));
    assert!(gate.verify(B, "333333", 620_001));
    assert!(!gate.verify(B, "333333", 620_002));
    let old = gate.claim(&msg(B, "first", false), 623_000).unwrap();
    let principal = gate.principal(&old).unwrap();
    assert_eq!(old.role(), Role::Member);
    assert!(gate.claim(&msg(C, "other", false), 623_000).is_none());
    gate.revoke(B);
    assert!(!gate.allowed(&old));
    assert!(!gate.reply(&old, 623_000));
    assert!(gate.challenge(B, Role::Owner, "444444".into(), 623_000));
    assert!(gate.verify(B, "444444", 623_001));
    assert!(!gate.allowed(&old));
    let fresh = gate.claim(&msg(B, "fresh", false), 626_000).unwrap();
    assert_eq!(fresh.role(), Role::Owner);
    assert_eq!(gate.principal(&fresh).unwrap(), principal);
    gate.stop();
    assert!(!gate.allowed(&fresh));
}
#[test]
fn global_rate_gap_and_sender_bound_task_scope() {
    let mut gate = Gate::default();
    gate.start(Mode::SelfChat);
    assert!(gate.bind(A));
    for i in 0..20 {
        let p = gate
            .claim(&msg(A, &format!("message-{i}"), true), i * 3_000)
            .unwrap();
        assert!(gate.reply(&p, i * 3_000));
        assert!(!gate.reply(&p, i * 3_000 + 2_999));
        assert!(
            gate.claim(&msg(A, "too-fast", true), i * 3_000 + 2_999)
                .is_none()
        );
    }
    assert!(gate.claim(&msg(A, "rate-limited", true), 59_999).is_none());
    let p = gate.claim(&msg(A, "new-window", true), 60_000).unwrap();
    assert!(gate.reply(&p, 60_000));
    let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
    vestra_core::create_task(
        &mut db,
        "OWNER PRIVATE".into(),
        "private".into(),
        "high".into(),
        None,
        None,
    )
    .unwrap();
    create_task(&mut db, "principal-b", "msg1", "B OWN TASK").unwrap();
    create_task(&mut db, "principal-c", "msg1", "C OWN TASK").unwrap();
    assert!(
        create_task(&mut db, "principal-b", "msg1", "DUPLICATE")
            .unwrap()
            .contains("already created")
    );
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 3);
    let b = own_tasks(&db, "principal-b").unwrap();
    let c = own_tasks(&db, "principal-c").unwrap();
    assert!(b.contains("B OWN TASK") && !b.contains("C OWN TASK") && !b.contains("OWNER PRIVATE"));
    assert!(c.contains("C OWN TASK") && !c.contains("B OWN TASK") && !c.contains("OWNER PRIVATE"));
    assert_eq!(own_tasks(&db, "new-sender").unwrap(), "No own tasks.");
    assert!(matches!(request("ubah note rahasia"), Request::DesktopOnly));
    assert!(matches!(request("/note 1 xyz"), Request::DesktopOnly));
}

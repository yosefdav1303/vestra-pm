use super::*;
use std::cell::Cell;
fn fixture() -> (tempfile::TempDir, Connection) {
    let root = tempfile::tempdir().unwrap();
    let db = Connection::open(root.path().join("control.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TABLE bots(id INTEGER PRIMARY KEY,archived INTEGER NOT NULL,project INTEGER);
        INSERT INTO bots VALUES(0,0,NULL),(1,0,NULL),(2,0,99),(3,1,NULL);",
    )
    .unwrap();
    migrate(&db).unwrap();
    (root, db)
}
fn origin(bot: i64) -> Origin {
    Origin {
        bot,
        chat: 7,
        route: "a".repeat(64),
    }
}
fn target(risk: Risk) -> AttestedTarget {
    AttestedTarget {
        kind: TargetKind::Field,
        identity: "b".repeat(64),
        display: "Synthetic fixture field".into(),
        risk,
    }
}
fn state(db: &Connection, id: i64) -> String {
    db.query_row(
        "SELECT state FROM bot_control_audit WHERE id=?",
        [id],
        |r| r.get(0),
    )
    .unwrap()
}
fn submit(db: &Connection, root: &Path, bot: i64) -> Review {
    propose(
        db,
        root,
        origin(bot),
        Action::Click { i: 8, j: 9 },
        target(Risk::Safe),
    )
    .unwrap()
}
fn fake_decide(
    db: &Connection,
    root: &Path,
    review: &Review,
    decision: Decision,
    calls: &Cell<usize>,
) -> Result<&'static str, String> {
    decide_with(
        db,
        root,
        review,
        decision,
        |o, _| Some((o.clone(), target(Risk::Safe))),
        |_, cancel| {
            assert!(!cancel.cancelled() && overlay_active());
            calls.set(calls.get() + 1);
            Execution::Completed
        },
    )
}
#[cfg(not(feature = "store"))]
#[test]
fn explicit_review_is_one_use_and_reject_is_zero_execution() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    assert!(!enabled(&db, 0).unwrap() && !enabled(&db, 1).unwrap());
    assert!(
        propose(
            &db,
            root,
            origin(0),
            Action::Click { i: 8, j: 9 },
            target(Risk::Safe)
        )
        .is_err()
    );
    set_enabled(&db, 0, true).unwrap();
    assert!(enabled(&db, 0).unwrap() && !enabled(&db, 1).unwrap());
    assert!(set_enabled(&db, 2, true).is_err() && set_enabled(&db, 3, true).is_err());
    let r = submit(&db, root, 0);
    let calls = Cell::new(0);
    assert_eq!(state(&db, r.id), "waiting");
    assert_eq!(calls.get(), 0);
    let mut changed = r.clone();
    changed.digest = "d".repeat(64);
    assert!(fake_decide(&db, root, &changed, Decision::Accept, &calls).is_err());
    assert_eq!(state(&db, r.id), "waiting");
    assert_eq!(
        fake_decide(&db, root, &r, Decision::Reject, &calls).unwrap(),
        "rejected"
    );
    assert_eq!(calls.get(), 0);
    assert!(fake_decide(&db, root, &r, Decision::Accept, &calls).is_err());
    let r = submit(&db, root, 0);
    assert_eq!(
        fake_decide(&db, root, &r, Decision::Accept, &calls).unwrap(),
        "completed"
    );
    assert_eq!(state(&db, r.id), "completed");
    assert_eq!(calls.get(), 1);
    assert!(!overlay_active());
    assert!(fake_decide(&db, root, &r, Decision::Accept, &calls).is_err());
    assert_eq!(calls.get(), 1);
}
#[cfg(not(feature = "store"))]
#[test]
fn protected_targets_and_secret_like_actions_are_denied_without_raw_log_payload() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    set_enabled(&db, 0, true).unwrap();
    for risk in [
        Risk::Unknown,
        Risk::Password,
        Risk::Otp,
        Risk::Payment,
        Risk::Uac,
        Risk::CredentialStore,
        Risk::Login,
        Risk::SensitiveScreen,
        Risk::UntrustedPrompt,
        Risk::TerminalPrompt,
        Risk::SystemSettings,
        Risk::RemoteSession,
        Risk::ExternalSubmit,
    ] {
        let mut t = target(risk);
        t.display = "SYNTHETIC_PROTECTED_TARGET_MARKER".into();
        assert!(
            propose(
                &db,
                root,
                origin(0),
                Action::Type("SYNTHETIC_PROTECTED_PAYLOAD_MARKER".into()),
                t
            )
            .is_err()
        );
        assert_eq!(recent(&db, 0).unwrap()[0].reason, risk.denial());
    }
    for action in [
        Action::Type("123456".into()),
        Action::Type("password = SYNTHETIC_FAKE_VALUE".into()),
        Action::Type("foo\u{202e}bar".into()),
        Action::OpenApp("C:\\private\\command.exe".into()),
    ] {
        assert!(propose(&db, root, origin(0), action, target(Risk::Safe)).is_err());
    }
    assert!(reviews(root).is_empty());
    let all: Vec<(String, String, String)> = db
        .prepare("SELECT target,digest,reason FROM bot_control_audit")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(all.iter().all(|(target, hash, why)| target == "field"
        && hash.is_empty()
        && !why.contains("SYNTHETIC")));
}
#[cfg(not(feature = "store"))]
#[test]
fn changed_target_origin_permission_and_emergency_stop_never_reuse_a_card() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    set_enabled(&db, 0, true).unwrap();
    let calls = Cell::new(0);
    let stale = submit(&db, root, 0);
    let mut changed = target(Risk::Safe);
    changed.identity = "c".repeat(64);
    assert_eq!(
        decide_with(
            &db,
            root,
            &stale,
            Decision::Accept,
            |o, _| Some((o.clone(), changed)),
            |_, _| {
                calls.set(1);
                Execution::Completed
            }
        )
        .unwrap(),
        "stale"
    );
    let stale = submit(&db, root, 0);
    assert_eq!(
        decide_with(
            &db,
            root,
            &stale,
            Decision::Accept,
            |o, _| {
                let mut next = o.clone();
                next.route = "c".repeat(64);
                Some((next, target(Risk::Safe)))
            },
            |_, _| {
                calls.set(1);
                Execution::Completed
            }
        )
        .unwrap(),
        "stale"
    );
    let revoked = submit(&db, root, 0);
    set_enabled(&db, 0, false).unwrap();
    set_enabled(&db, 0, true).unwrap();
    assert!(fake_decide(&db, root, &revoked, Decision::Accept, &calls).is_err());
    assert_eq!(state(&db, revoked.id), "disabled");
    let stopped = submit(&db, root, 0);
    stop_now();
    assert!(fake_decide(&db, root, &stopped, Decision::Accept, &calls).is_err());
    assert_eq!(state(&db, stopped.id), "stopped");
    assert_eq!(calls.get(), 0);
    // The next action requires its own new, physical approval; Stop cannot be resumed.
    let fresh = submit(&db, root, 0);
    assert_eq!(
        fake_decide(&db, root, &fresh, Decision::Accept, &calls).unwrap(),
        "completed"
    );
    assert_eq!(calls.get(), 1);
}
#[cfg(not(feature = "store"))]
#[test]
fn expiry_and_stop_during_synthetic_execution_are_terminal_no_replay() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    set_enabled(&db, 0, true).unwrap();
    let calls = Cell::new(0);
    let expired = submit(&db, root, 0);
    live()
        .unwrap()
        .iter_mut()
        .find(|p| p.review == expired)
        .unwrap()
        .deadline = Instant::now() - Duration::from_millis(1);
    assert!(fake_decide(&db, root, &expired, Decision::Accept, &calls).is_err());
    assert_eq!(state(&db, expired.id), "expired");
    let r = submit(&db, root, 0);
    assert_eq!(
        decide_with(
            &db,
            root,
            &r,
            Decision::Accept,
            |o, _| Some((o.clone(), target(Risk::Safe))),
            |_, cancel| {
                assert!(!cancel.cancelled() && overlay_active());
                stop_now();
                assert!(cancel.stopped());
                Execution::Stopped
            }
        )
        .unwrap(),
        "stopped"
    );
    assert!(fake_decide(&db, root, &r, Decision::Accept, &calls).is_err());
    assert_eq!(calls.get(), 0);
    assert!(!overlay_active());
}
#[cfg(not(feature = "store"))]
#[test]
fn missing_live_payload_restart_and_restored_fork_never_replay() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    set_enabled(&db, 0, true).unwrap();
    let r = submit(&db, root, 0);
    // Simulate the absence of any live payload after restart without altering history.
    live().unwrap().retain(|p| p.review != r);
    recover(&db, root).unwrap();
    assert_eq!(state(&db, r.id), "interrupted");
    let calls = Cell::new(0);
    assert!(fake_decide(&db, root, &r, Decision::Accept, &calls).is_err());
    let r = submit(&db, root, 0);
    let fork = tempfile::tempdir().unwrap();
    std::fs::copy(
        root.join("control.sqlite"),
        fork.path().join("control.sqlite"),
    )
    .unwrap();
    let copy = Connection::open(fork.path().join("control.sqlite")).unwrap();
    recover(&copy, fork.path()).unwrap();
    assert_eq!(state(&copy, r.id), "interrupted");
    assert!(fake_decide(&copy, fork.path(), &r, Decision::Accept, &calls).is_err());
    assert_eq!(
        state(&db, r.id),
        "waiting",
        "restore must not alter original workspace"
    );
    assert_eq!(
        fake_decide(&db, root, &r, Decision::Reject, &calls).unwrap(),
        "rejected"
    );
    assert_eq!(calls.get(), 0);
}
#[cfg(not(feature = "store"))]
#[test]
fn distinct_bots_cannot_share_or_reuse_review_identity() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    set_enabled(&db, 0, true).unwrap();
    set_enabled(&db, 1, true).unwrap();
    let a = submit(&db, root, 0);
    let b = submit(&db, root, 1);
    let calls = Cell::new(0);
    let mut swapped = a.clone();
    swapped.id = b.id;
    assert!(fake_decide(&db, root, &swapped, Decision::Accept, &calls).is_err());
    assert_eq!(state(&db, a.id), "waiting");
    assert_eq!(state(&db, b.id), "waiting");
    assert_eq!(
        fake_decide(&db, root, &a, Decision::Accept, &calls).unwrap(),
        "completed"
    );
    assert_eq!(state(&db, b.id), "waiting");
    assert_eq!(
        fake_decide(&db, root, &b, Decision::Reject, &calls).unwrap(),
        "rejected"
    );
    assert_eq!(calls.get(), 1);
}
#[cfg(feature = "store")]
#[test]
fn store_build_cannot_enable_or_propose_control() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    assert!(!supported() && !enabled(&db, 0).unwrap());
    assert!(set_enabled(&db, 0, true).is_err());
    assert!(
        propose(
            &db,
            root.path(),
            origin(0),
            Action::Screenshot,
            target(Risk::Safe)
        )
        .is_err()
    );
}

#[cfg(not(feature = "store"))]
#[test]
fn late_fixture_done_ack_keeps_uncertain_evidence_and_completed_history_without_replay() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    let root = root.path();
    set_enabled(&db, 0, true).unwrap();
    let calls = Cell::new(0);
    let completed = submit(&db, root, 0);
    assert_eq!(
        fake_decide(&db, root, &completed, Decision::Accept, &calls).unwrap(),
        "completed"
    );
    let late = submit(&db, root, 0);
    assert_eq!(
        decide_with(
            &db,
            root,
            &late,
            Decision::Accept,
            |o, _| Some((o.clone(), target(Risk::Safe))),
            |_, cancel| {
                calls.set(calls.get() + 1);
                stop_now();
                assert!(cancel.stopped());
                Execution::FixtureDoneAfterCancel
            }
        )
        .unwrap(),
        "uncertain"
    );
    let reason: String = db
        .query_row(
            "SELECT reason FROM bot_control_audit WHERE id=?",
            [late.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(reason, "fixture_acknowledged_done_after_cancel");
    assert_eq!(state(&db, completed.id), "completed");
    assert!(fake_decide(&db, root, &late, Decision::Accept, &calls).is_err());
    assert_eq!(calls.get(), 2);
    let generic = submit(&db, root, 0);
    assert_eq!(
        decide_with(
            &db,
            root,
            &generic,
            Decision::Accept,
            |o, _| Some((o.clone(), target(Risk::Safe))),
            |_, _| {
                stop_now();
                Execution::Completed
            }
        )
        .unwrap(),
        "uncertain"
    );
    let reason: String = db
        .query_row(
            "SELECT reason FROM bot_control_audit WHERE id=?",
            [generic.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        reason, "completion_after_cancel_or_deadline",
        "generic guard unchanged"
    );
}

#[cfg(not(feature = "store"))]
#[test]
fn stop_during_attestation_cannot_create_a_new_waiting_review() {
    let _lock = CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db) = fixture();
    set_enabled(&db, 0, true).unwrap();
    let before = stop_epoch();
    let reviewed = target(Risk::Safe); // exact target proof begins before Stop
    stop_now(); // arrives while the host attestation is still in progress
    assert!(
        propose_attested(
            &db,
            root.path(),
            origin(0),
            Action::Click { i: 8, j: 9 },
            reviewed,
            before
        )
        .is_err(),
        "stale attestation must never create a fresh review after Stop"
    );
    assert!(reviews(root.path()).is_empty());
    let count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM bot_control_audit WHERE state='waiting'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
    let fresh = propose_attested(
        &db,
        root.path(),
        origin(0),
        Action::Click { i: 8, j: 9 },
        target(Risk::Safe),
        stop_epoch(),
    )
    .expect("a fresh post-Stop explicit request may still be reviewed");
    assert_eq!(reviews(root.path())[0].id, fresh.id);
    let calls = Cell::new(0);
    assert_eq!(
        fake_decide(&db, root.path(), &fresh, Decision::Reject, &calls).unwrap(),
        "rejected"
    );
    assert_eq!(calls.get(), 0);
}

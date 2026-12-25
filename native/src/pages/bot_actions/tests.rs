use super::*;

fn fixture(body: &str) -> (Connection, Note) {
    let db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
    let project = vestra_core::create_project(&db, "Toko".into(), String::new(), None).unwrap();
    let note = vestra_core::create_note(
        &db,
        "Review Toko".into(),
        "Work".into(),
        String::new(),
        body.into(),
        None,
        Some(project.id),
    )
    .unwrap();
    (db, note)
}

fn add(db: &mut Connection, title: &str, project: Option<i64>) -> i64 {
    vestra_core::create_task(
        db,
        title.into(),
        String::new(),
        "medium".into(),
        project,
        None,
    )
    .unwrap()
    .id
}

#[test]
fn recognizes_paste_without_turning_unrelated_questions_into_tasks() {
    for header in [
        "Ambil tindak lanjut dari catatan ini:",
        "Take follow-ups from these notes:",
        "Meeting notes:",
    ] {
        let prompt = format!("{header}\nEmail Pat\nCall Sam");
        assert_eq!(meeting_prompt(&prompt), Some("Email Pat\nCall Sam"));
    }
    assert_eq!(
        meeting_prompt("Dari catatan ini, buat tugas yang belum ada."),
        Some("")
    );
    assert_eq!(meeting_prompt("Apa saja tugas rapat hari ini?"), None);
    assert_eq!(meeting_prompt("Write a follow-up email to Alex"), None);
    assert_eq!(meeting_prompt("Buat tugas beli kertas"), None);
    assert_eq!(meeting_prompt("Buat tugas rapat besok jam 9"), None);
    for raw in [
        "- Send a quote\n- Book tickets",
        "1. Kirim penawaran\n2. Pesan tiket",
        "Tindak lanjut:\n- Kirim proposal\n- Periksa dokumen",
    ] {
        assert_eq!(meeting_prompt(raw), Some(raw));
    }
    let pasted = "Meeting notes:\n- Search the web for deals\n- Keep this private";
    assert_eq!(
        meeting_prompt(pasted),
        Some("- Search the web for deals\n- Keep this private")
    );
    assert!(!mentions("ringkasan proyek toko", "ok"));
    assert!(mentions("ringkasan proyek toko", "Toko"));
}

#[test]
fn empty_workspace_can_turn_selected_plain_text_into_tasks_without_a_provider() {
    let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
    let body = "Email Pat\nCall Sam\n- [x] Paid\nEmail  PAT.\n~~~\nCode\n~~~";
    let mut draft = Draft::meeting(&db, None, body, None).unwrap();
    assert_eq!(draft.items.len(), 2);
    assert!(draft.items.iter().all(|item| !item.selected));
    assert!(draft.create(&mut db, None).is_err());
    draft.items[1].selected = true;
    draft.items[1].title = "Call Sam after lunch".into();
    let made = draft.create(&mut db, None).unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(
        vestra_core::get_task(&db, made[0].id).unwrap().title,
        "Call Sam after lunch"
    );
    assert!(draft.create(&mut db, None).is_err());
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 1);
    assert!(vestra_core::list_notes(&db, false).unwrap().is_empty());
}

#[test]
fn skips_ambiguous_titles_rechecks_source_and_never_links_the_wrong_task() {
    let (mut db, note) = fixture("## Tindak lanjut\n- Kirim\n- Telepon\n- Arsip");
    let first = add(&mut db, "Kirim", note.project_id);
    let second = add(&mut db, "Kirim.", note.project_id);
    add(&mut db, "Telepon", None);
    let mut old = Draft::meeting(&db, Some(&note), &note.body, note.project_id).unwrap();
    assert_eq!(old.items[0].existing, [first, second]);
    assert!(!old.items[0].selected);
    assert!(old.items[1].selected);
    old.items[1].title = "Telepon staf".into();
    db.execute(
        "UPDATE notes SET body=body || ' lagi' WHERE id=?1",
        [note.id],
    )
    .unwrap();
    assert!(old.create(&mut db, note.project_id).is_err());
    assert!(meeting::links(&db, note.id).unwrap().is_empty());
    let note = vestra_core::get_note(&db, note.id).unwrap();
    let fresh = old.refresh(&db, None, "").unwrap();
    assert_eq!(fresh.items[1].title, "Telepon staf");
    assert!(!fresh.items[2].selected);
    let made = fresh.create(&mut db, note.project_id).unwrap();
    assert!(fresh.create(&mut db, note.project_id).is_err());
    assert_eq!(
        meeting::links(&db, note.id).unwrap(),
        [("telepon".into(), made[0].id)]
    );
    assert_eq!(
        vestra_core::get_task(&db, made[0].id).unwrap().project_id,
        note.project_id
    );
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 4);
    let reopened = Draft::meeting(&db, Some(&note), &note.body, None).unwrap();
    assert_eq!(reopened.items[1].existing, [made[0].id]);
}

#[test]
fn resume_after_partial_link_failure_retries_only_unfinished_tasks_after_restart() {
    let (mut db, note) = fixture("- [ ] First\n- [ ] Second\n- [ ] Third");
    db.execute_batch(
        "CREATE TEMP TRIGGER fail_third BEFORE INSERT ON meeting_tasks WHEN NEW.item='third'
         BEGIN SELECT RAISE(ABORT, 'interrupted'); END;",
    )
    .unwrap();
    let mut draft = Draft::meeting(&db, Some(&note), &note.body, None).unwrap();
    draft.items[2].title = "Third edited".into();
    let made = draft.create(&mut db, None).unwrap();
    assert_eq!(made.len(), 2);
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 2);
    assert_eq!(meeting::links(&db, note.id).unwrap().len(), 2);
    draft.state = State::Created(made);
    let recovered: Draft = serde_json::from_slice(&serde_json::to_vec(&draft).unwrap()).unwrap();
    db.execute_batch("DROP TRIGGER fail_third").unwrap();
    let next = recovered.refresh(&db, None, "").unwrap();
    assert_eq!(next.items.iter().filter(|i| i.selected).count(), 1);
    assert_eq!(next.items[2].title, "Third edited");
    assert_eq!(next.create(&mut db, None).unwrap().len(), 1);
    assert!(next.create(&mut db, None).is_err());
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 3);
    assert_eq!(meeting::links(&db, note.id).unwrap().len(), 3);
}

#[test]
fn rechecking_pasted_lines_keeps_manual_titles_and_never_selects_a_finished_line() {
    let (mut db, _) = fixture("");
    let prompt = "- Send quote\n- Book tickets";
    let mut draft = Draft::meeting(&db, None, meeting_prompt(prompt).unwrap(), None).unwrap();
    draft.items[0].title = "Send new quote".into();
    draft.items[0].selected = true;
    draft.items[1].title = "Book train tickets".into();
    draft.state = State::Created(draft.create(&mut db, None).unwrap());
    let mut fresh = draft.refresh(&db, None, prompt).unwrap();
    assert_eq!(fresh.items[0].existing.len(), 1);
    assert_eq!(fresh.items[1].title, "Book train tickets");
    assert!(fresh.items.iter().all(|item| !item.selected));
    fresh.items[1].selected = true;
    assert_eq!(fresh.create(&mut db, None).unwrap().len(), 1);
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 2);
}

#[test]
fn refuses_out_of_scope_cancelled_and_stale_changes_atomically() {
    let (mut db, note) = fixture("- [ ] First\n- [ ] Second");
    let other = Some(note.project_id.unwrap() + 1);
    assert!(Draft::meeting(&db, Some(&note), &note.body, other).is_err());
    let mut draft = Draft::meeting(&db, Some(&note), &note.body, None).unwrap();
    assert!(draft.create(&mut db, other).is_err());
    draft.state = State::Cancelled;
    assert!(draft.create(&mut db, None).is_err());
    draft.state = State::Review;
    add(&mut db, "Second", note.project_id);
    assert!(draft.create(&mut db, None).is_err());
    assert!(meeting::links(&db, note.id).unwrap().is_empty());
    assert_eq!(vestra_core::list_tasks(&db).unwrap().len(), 1);
}

#[test]
fn saved_report_and_undo_survive_reopening_without_overwriting_manual_edits() {
    let (mut db, note) = fixture("Decision: Approved\n- [ ] Send\n- [ ] File");
    let mut draft = Draft::meeting(&db, Some(&note), &note.body, None).unwrap();
    let made = draft.create(&mut db, None).unwrap();
    let (one, two) = (made[0].id, made[1].id);
    draft.state = State::Created(made);
    let draft: Draft = serde_json::from_str(&serde_json::to_string(&draft).unwrap()).unwrap();
    let id = draft.save(&mut db, note.project_id).unwrap();
    let report = vestra_core::get_note(&db, id).unwrap();
    assert!(report.body.contains(&format!("vestra-note:{}", note.id)));
    assert!(report.body.contains(&format!("TSK-{one:03}")));
    assert_eq!(report.parent_id, Some(note.id));
    assert_eq!(report.project_id, note.project_id);
    db.execute("UPDATE notes SET body='Edited' WHERE id=?1", [id])
        .unwrap();
    assert_eq!(draft.save(&mut db, None).unwrap(), id);
    assert_eq!(vestra_core::get_note(&db, id).unwrap().body, "Edited");
    db.execute("UPDATE tasks SET title='Changed' WHERE id=?1", [two])
        .unwrap();
    assert!(draft.undo(&mut db, None).is_err());
    assert_ne!(vestra_core::get_task(&db, one).unwrap().status, "cancelled");
    assert_eq!(meeting::links(&db, note.id).unwrap().len(), 2);
    db.execute("UPDATE tasks SET title='File' WHERE id=?1", [two])
        .unwrap();
    draft.undo(&mut db, None).unwrap();
    assert!(meeting::links(&db, note.id).unwrap().is_empty());
    assert_eq!(vestra_core::get_task(&db, one).unwrap().status, "cancelled");
    assert_eq!(vestra_core::get_task(&db, two).unwrap().status, "cancelled");
}

#[test]
fn weekly_review_reuses_project_events_and_rechecks_before_saving() {
    let (mut db, note) = fixture("");
    let project = note.project_id.unwrap();
    let task = add(&mut db, "Send invoice", Some(project));
    let other = add(&mut db, "Private", None);
    let draft = Draft::weekly(&db, project, Some(project)).unwrap();
    assert!(draft.evidence.iter().any(|e| e.task == Some(task)));
    assert!(!draft.evidence.iter().any(|e| e.task == Some(other)));
    assert!(Draft::weekly(&db, project, Some(project + 1)).is_err());
    add(&mut db, "New work", Some(project));
    assert!(draft.save(&mut db, None).is_err());
    let draft = Draft::weekly(&db, project, None).unwrap();
    let id = draft.save(&mut db, None).unwrap();
    assert_eq!(draft.save(&mut db, None).unwrap(), id);
}

const RISK: &str = "Cek proyek yang terancam terlambat, cari penyebabnya dari rapat terakhir, buat tindak lanjut dan siapkan update buat tim.";

fn briefs(db: &Connection, scope: Option<i64>, prompt: &str) -> Vec<Draft> {
    let words = prompt.to_lowercase();
    let request = brief::request(&words).unwrap();
    brief::collect(db, scope, &words, request).unwrap()
}

fn dated(db: &mut Connection, project: Option<i64>, title: &str, date: chrono::NaiveDate) -> i64 {
    let id = add(db, title, project);
    planning::change_due(db, id, ui::noon(date)).unwrap();
    id
}

#[test]
fn recognizes_local_project_work_and_preparation_in_both_languages() {
    for prompt in [
        RISK,
        "Check projects at risk, use the last meeting to create follow-ups and prepare a team update",
    ] {
        assert!(matches!(
            brief::request(&prompt.to_lowercase()),
            Some(brief::Request::Risk {
                team: true,
                followups: true
            })
        ));
    }
    for prompt in [
        "Siapkan bahan rapat dengan klien besok.",
        "Prepare for tomorrow’s client meeting",
    ] {
        assert!(
            matches!(brief::request(&prompt.to_lowercase()), Some(brief::Request::Meeting { day: Some(day), client:true }) if day == ui::today().succ_opt().unwrap().to_string())
        );
    }
    for prompt in [
        "Meeting notes: take follow-ups",
        "Ambil tindak lanjut dari catatan rapat",
        "Monitor project risk every Monday",
        "Buat tugas rapat besok",
    ] {
        assert!(brief::request(&prompt.to_lowercase()).is_none());
    }
}

#[test]
fn project_risk_uses_project_local_evidence_and_skips_unavailable_tasks_and_notes() {
    let (mut db, note) = fixture(
        "Decision: Wait for bids\nBlocker: Missing quote\n## Follow-ups\n- Ask vendor\n- Check costs",
    );
    let scope = note.project_id;
    let late = dated(
        &mut db,
        scope,
        "Prepare quote",
        ui::today().pred_opt().unwrap(),
    );
    let existing = add(&mut db, "Ask vendor", scope);
    let blocker = add(&mut db, "Check approval", scope);
    db.execute(
        "UPDATE tasks SET depends_on=?1 WHERE id=?2",
        params![blocker.to_string(), late],
    )
    .unwrap();
    let other = vestra_core::create_project(&db, "Other".into(), String::new(), None).unwrap();
    dated(
        &mut db,
        Some(other.id),
        "Secret",
        ui::today().pred_opt().unwrap(),
    );
    for status in ["done", "cancelled", "deleted"] {
        let task = dated(&mut db, scope, "Hidden", ui::today().pred_opt().unwrap());
        if status == "deleted" {
            db.execute("UPDATE tasks SET deleted_at=1 WHERE id=?1", [task])
                .unwrap();
        } else {
            db.execute(
                "UPDATE tasks SET status=?1 WHERE id=?2",
                params![status, task],
            )
            .unwrap();
        }
    }
    let outside = vestra_core::create_note(
        &db,
        "Meeting".into(),
        "Work".into(),
        String::new(),
        "Decision: Private".into(),
        None,
        Some(other.id),
    )
    .unwrap();
    vestra_core::create_note(
        &db,
        "Meeting".into(),
        crate::pages::ARCHIVE_FOLDER.into(),
        String::new(),
        "Decision: Archived".into(),
        None,
        scope,
    )
    .unwrap();
    let mut result = briefs(&db, scope, RISK);
    assert_eq!(result.len(), 1);
    let draft = result.pop().unwrap();
    let body = &draft.brief.as_ref().unwrap().body;
    for visible in ["Missing quote", "Wait for bids", "Prepare quote"] {
        assert!(body.contains(visible));
    }
    for private in ["Secret", "Hidden", "Private", "Archived"] {
        assert!(!body.contains(private));
    }
    assert!(draft.evidence.iter().any(|e| e.note == Some(note.id)));
    assert!(draft.evidence.iter().any(|e| e.task == Some(blocker)));
    assert_eq!(draft.items[0].existing, [existing]);
    assert!(!draft.items[0].selected && draft.items[1].selected);
    assert_eq!(briefs(&db, None, RISK).len(), 2);
    assert!(draft.create(&mut db, Some(other.id)).is_err());
    assert!(
        brief::build(
            &db,
            scope,
            scope.unwrap(),
            brief::request(&RISK.to_lowercase()).unwrap(),
            None,
            Some(outside.id)
        )
        .is_err()
    );
    db.execute("UPDATE tasks SET status='done' WHERE id=?1", [late])
        .unwrap();
    assert!(draft.create(&mut db, scope).is_err());
    assert!(meeting::links(&db, note.id).unwrap().is_empty());
    assert!(matches!(briefs(&db, scope, RISK)[0].source, Source::NoRisk));
}

#[test]
fn team_update_tracks_only_read_back_tasks_across_selection_failure_restart_and_undo() {
    let (mut db, note) =
        fixture("Decision: Approved\n## Actions\n- Call Pat\n- Skip me\n- Email Sam");
    let project = note.project_id;
    dated(
        &mut db,
        project,
        "Approval",
        ui::today().pred_opt().unwrap(),
    );
    let mut draft = briefs(&db, project, RISK).pop().unwrap();
    draft.items[1].selected = false;
    draft.items[2].title = "Email Kim".into();
    db.execute_batch("CREATE TEMP TRIGGER pause_pair BEFORE INSERT ON meeting_tasks WHEN NEW.item='email sam' BEGIN SELECT RAISE(ABORT, 'retry'); END;").unwrap();
    assert!(draft.created().next().is_none());
    draft.state = State::Created(draft.create(&mut db, project).unwrap());
    assert_eq!(draft.created().count(), 1);
    let text = draft
        .update_body(&vestra_core::list_tasks(&db).unwrap())
        .unwrap();
    assert!(text.contains("Call Pat") && !text.contains("Skip me") && !text.contains("Email Kim"));
    db.execute_batch("DROP TRIGGER pause_pair").unwrap();
    let loaded: Draft = serde_json::from_slice(&serde_json::to_vec(&draft).unwrap()).unwrap();
    let mut rest = loaded.refresh(&db, project, RISK).unwrap();
    assert_eq!(rest.items.iter().filter(|i| i.selected).count(), 1);
    assert_eq!(rest.items[2].title, "Email Kim");
    rest.state = State::Created(rest.create(&mut db, project).unwrap());
    assert!(rest.create(&mut db, project).is_err());
    let tasks = vestra_core::list_tasks(&db).unwrap();
    let text = rest.update_body(&tasks).unwrap();
    assert!(text.contains("Call Pat") && text.contains("Email Kim") && !text.contains("Skip me"));
    assert_eq!(tasks.len(), 3);
    rest.brief.as_mut().unwrap().closed = true;
    assert_eq!(meeting::links(&db, note.id).unwrap().len(), 2);
    rest.undo(&mut db, project).unwrap();
    rest.state = State::Undone;
    let text = rest
        .update_body(&vestra_core::list_tasks(&db).unwrap())
        .unwrap();
    assert!(text.contains("Call Pat") && !text.contains("Email Kim"));
    assert_eq!(meeting::links(&db, note.id).unwrap().len(), 1);
}

#[test]
fn meeting_preparation_uses_local_calendar_latest_note_and_editable_scoped_snapshot() {
    let (mut db, note) = fixture("Decision: Previous choice");
    let project = note.project_id;
    let tomorrow = ui::today().succ_opt().unwrap();
    let event = dated(&mut db, project, "Rapat dengan klien", tomorrow);
    let action = add(&mut db, "Review invoice", project);
    let latest = vestra_core::create_note(
        &db,
        "Meeting".into(),
        "Work".into(),
        String::new(),
        "Decision: Keep budget\nQuestion: Who approves?".into(),
        None,
        project,
    )
    .unwrap();
    let ask = "Prepare for tomorrow's client meeting";
    let mut draft = briefs(&db, project, ask).pop().unwrap();
    let info = draft.brief.as_mut().unwrap();
    assert_eq!(info.event, Some(event));
    assert!(info.body.contains("Keep budget") && info.body.contains("Who approves?"));
    assert!(!info.body.contains("Previous choice"));
    assert!(draft.items.is_empty());
    info.body = "Custom agenda".into();
    let id = draft.save(&mut db, project).unwrap();
    assert_eq!(draft.save(&mut db, project).unwrap(), id);
    let saved = vestra_core::get_note(&db, id).unwrap();
    assert_eq!(saved.parent_id, Some(latest.id));
    for expected in [
        "Custom agenda".to_string(),
        format!("TSK-{action:03}"),
        format!("vestra-note:{}", latest.id),
    ] {
        assert!(saved.body.contains(&expected));
    }
    dated(&mut db, project, "Client meeting 2", tomorrow);
    assert!(
        matches!(briefs(&db,project,ask)[0].source, Source::ChooseBrief { ref choices,.. } if choices.len()==2)
    );
    planning::change_due(&db, event, ui::noon(ui::today())).unwrap();
    assert!(draft.save(&mut db, project).is_err());
}

#[test]
fn unclear_project_and_missing_notes_do_not_pull_an_unrelated_meeting() {
    let (mut db, note) = fixture("");
    dated(
        &mut db,
        note.project_id,
        "Late",
        ui::today().pred_opt().unwrap(),
    );
    let draft = briefs(&db, note.project_id, RISK).pop().unwrap();
    assert!(matches!(draft.source, Source::Project));
    assert!(draft.items.is_empty() && draft.evidence.iter().all(|e| e.note.is_none()));
    assert!(draft.brief.unwrap().body.contains("Late"));
    let other = vestra_core::create_project(&db, "Toko".into(), String::new(), None).unwrap();
    let ask = "Check project Toko at risk of delay";
    assert!(
        matches!(briefs(&db,None,ask)[0].source, Source::ChooseBrief { ref choices,.. } if choices.len()==2)
    );
    let missing = briefs(
        &db,
        Some(other.id),
        "Check project Missing at risk of delay",
    );
    assert!(matches!(missing[0].source,Source::ChooseBrief{ref choices,..} if choices.is_empty()));
}

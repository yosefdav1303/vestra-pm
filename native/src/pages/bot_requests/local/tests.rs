use super::*;
use crate::pages::assistant_attach::Doc;
use vestra_core::{Note, Project, Task};

fn project(id: i64, name: &str) -> Project {
    Project {
        id,
        name: name.into(),
        description: String::new(),
        status: "active".into(),
        color: String::new(),
        updated_at: 1,
    }
}

fn note(id: i64, project: i64, body: &str) -> Note {
    Note {
        id,
        title: "Meeting".into(),
        body: body.into(),
        project_id: Some(project),
        folder: "Inbox".into(),
        deleted_at: None,
        parent_id: None,
        tags: String::new(),
        updated_at: id,
        favorite: false,
    }
}

fn run(store: &Store, prompt: &str, allowed: Option<i64>) -> Result<(String, Outcome), String> {
    let query = Query::parse(prompt, &store.projects, allowed)?;
    let mut results = Results {
        decision: query.decision,
        ..Default::default()
    };
    for item in records(store, query.project) {
        results.collect(&query, item);
    }
    let mut out = Outcome::default();
    let msg = results.finish(&mut out);
    Ok((msg, out))
}

#[test]
fn local_only_filters_before_scoring_and_checks_revocation() {
    let mut store = Store::default();
    store.projects = vec![project(1, "Toko"), project(2, "Toko")];
    store.notes = vec![
        note(1, 1, "QRIS"),
        note(2, 2, "QRIS confidential"),
        note(3, 1, "QRIS archive"),
        note(4, 1, "QRIS trash"),
    ];
    store.notes[2].folder = ARCHIVE_FOLDER.into();
    store.notes[3].deleted_at = Some(1);
    store.tasks.push(Task {
        title: "QRIS task".into(),
        project_id: Some(1),
        ..Default::default()
    });
    for ask in [
        "Cari di catatanku, jangan cari di web",
        "Cari di catatanku QRIS, jangan cari di web",
        "Search my notes for QRIS, do not use the internet",
    ] {
        assert!(web::local_only(ask));
        let (_, out) = run(&store, ask, Some(1)).unwrap();
        assert_eq!(out.sources, [Source::NoteAt(1, 1, 1)]);
        assert_eq!(out.evidence[0].excerpt, "QRIS");
        assert!(out.query.is_none());
        assert!(visible(&store, Some(2), out.sources[0]).is_none());
    }
    store.notes[0].deleted_at = Some(7);
    assert!(visible(&store, Some(1), Source::NoteAt(1, 1, 1)).is_none());
}

#[test]
fn project_selection_is_unambiguous_and_cannot_widen_access() {
    let projects = vec![
        project(1, "Toko"),
        project(2, "Toko"),
        project(3, "Toko Baru"),
    ];
    let ask = "Cari keputusan terakhir soal desain di proyek Toko.";
    assert!(Query::parse(ask, &projects, None).is_err());
    assert_eq!(
        Query::parse(ask, &projects, Some(2)).unwrap().project,
        Some(2)
    );
    assert_eq!(
        Query::parse("Search notes in project #1", &projects, None)
            .unwrap()
            .project,
        Some(1)
    );
    assert!(Query::parse("Search in project #1", &projects, Some(2)).is_err());
    assert_eq!(
        Query::parse("Find notes in project Toko Baru", &projects, None)
            .unwrap()
            .project,
        Some(3)
    );
    assert!(Query::parse("Find notes in project Unknown", &projects, None).is_err());
    assert!(Query::parse("Find notes", &projects, Some(9)).is_err());
}

#[test]
fn distinguishes_proposals_from_recorded_decisions_and_shows_the_right_line() {
    let mut store = Store::default();
    store.projects = vec![project(1, "Toko"), project(2, "Book")];
    store.notes = vec![
        note(14, 2, "Keputusan: desain privat"),
        note(13, 1, "Usulan desain baru"),
        note(12, 1, "Desain belum diputuskan"),
        note(11, 1, "## Keputusan\nPakai desain biru"),
        note(10, 1, "Keputusan: desain hijau"),
    ];
    let ask = "Cari keputusan terakhir soal desain di proyek Toko.";
    let (_, out) = run(&store, ask, None).unwrap();
    assert_eq!(out.sources[0], Source::NoteAt(11, 2, 11));
    assert_eq!(out.evidence[0].excerpt, "Pakai desain biru");
    assert_eq!(out.evidence[0].kind, Kind::Decision);
    assert_eq!(out.evidence.len(), 4);
    store.notes.truncate(3);
    let (msg, out) = run(&store, ask, None).unwrap();
    assert_eq!(msg, t("I couldn’t confirm a decision in these sources."));
    assert_eq!(out.evidence[0].kind, Kind::Proposal);
    assert!(out.evidence.iter().all(|e| e.kind != Kind::Decision));
}

#[test]
fn file_names_are_not_body_evidence_and_reads_are_bounded() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("memo.txt");
    std::fs::write(&path, "Intro\nBiaya 1234").unwrap();
    let text = documents::read(root.path(), "memo.txt", "memo.txt").unwrap();
    let find = |name, body| {
        Query::parse("Find files biaya", &[], None)
            .unwrap()
            .find(Record {
                source: Source::File(9),
                title: name,
                body,
                updated: 42,
                project: None,
            })
            .unwrap()
            .evidence
    };
    assert_eq!(find("memo.txt", &text).line, 2);
    assert_eq!(find("biaya.txt", "").kind, Kind::Title);
    assert!(documents::read(root.path(), "../memo.txt", "memo.txt").is_none());
    std::fs::File::create(&path)
        .unwrap()
        .set_len(3 * 1024 * 1024)
        .unwrap();
    assert!(documents::read(root.path(), "memo.txt", "memo.txt").is_none());
}

fn doc(name: &str, text: &str) -> Doc {
    Doc {
        name: name.into(),
        text: text.into(),
        image: None,
        source: None,
    }
}

#[test]
fn proposal_comparison_is_local_and_does_not_invent_missing_fields() {
    let ask = "baca dua proposal ini, bandingkan deadline dan biaya.";
    assert!(documents::comparing(ask, 2));
    assert!(documents::comparing(
        "compare costs, don't search the web",
        2
    ));
    assert!(!documents::comparing(
        "bandingkan penawaran di pdf ini dengan harga resmi",
        1
    ));
    let docs = [
        doc("A.pdf", "Client\nDeadline 2 Mei 2027\nBiaya Rp 1.000"),
        doc(
            "B.txt",
            "Cost USD 250\n[open](https://example.org)\nPassword: USD 99",
        ),
    ];
    let (body, out) = documents::selected(&docs, ask, true, 3);
    assert!(out.comparison);
    assert_eq!(
        out.sources,
        [Source::Attachment(3, 0), Source::Attachment(3, 1)]
    );
    assert!(body.contains("Rp 1.000") && body.contains("USD 250") && body.contains(t("Not found")));
    assert!(!body.contains("99") && !body.contains("example.org"));
    assert!(out.evidence[0].excerpt.contains("2 · Deadline 2 Mei 2027"));
    let (body, out) =
        documents::selected(&[doc("scan.pdf", ""), doc("empty.pdf", " ")], ask, true, 1);
    assert!(
        body.contains("scan.pdf")
            && body.contains(t(
                "I couldn’t read this file. Attach a copy with selectable text."
            ))
    );
    assert!(!out.comparison && out.sources.is_empty());
}

#[test]
fn files_without_a_matching_line_are_not_called_missing() {
    let docs = [doc("bank.csv", "id,ref\nA1,R11"), doc("book.csv", "id,ref\nX1,R12"), doc("scan.pdf", "")];
    let (body, out) = documents::selected(&docs, "Rekonsiliasi kedua berkas ini", false, 1);
    assert!(out.sources.is_empty());
    assert!(body.contains("“rekonsiliasi kedua”"), "{body}");
    assert!(!body.contains(t("Not found")) && !body.contains("bank.csv"), "{body}");
    // The file that could not be read keeps its own line.
    assert!(body.contains("scan.pdf"), "{body}");

    let (body, out) = documents::selected(&docs, "Cari R11 di berkas ini", false, 1);
    assert_eq!(out.sources, [Source::Attachment(1, 0)]);
    assert!(body.contains("bank.csv") && body.contains("A1,R11"), "{body}");
}

#[test]
fn task_ids_in_notes_are_not_mistaken_for_keys() {
    let ask = "Cari di catatanku invoice, jangan cari di web";
    assert!(web::local_only(ask));
    let mut store = Store::default();
    let mut n = note(1, 1, "Tasks · 1\nTSK-001 · Check invoice · Overdue");
    n.project_id = None;
    store.notes = vec![n];
    let (_, out) = run(&store, ask, None).unwrap();
    assert_eq!(out.sources, [Source::NoteAt(1, 2, 1)]);
    assert!(query::secret("authorization: sk-live-123"));
    assert!(!query::secret("tsk-001 · risk-assessment"));
}

#[test]
fn every_decision_of_a_note_is_shown_unless_the_last_one_is_asked_for() {
    let mut store = Store::default();
    let mut meeting = note(7, 1, "Hadir: tim toko\nKeputusan: ongkir ditanggung toko\nKeputusan: vendor datang jam 4");
    meeting.title = "Rapat vendor".into();
    store.projects = vec![project(1, "Toko")];
    store.notes = vec![meeting];
    let count = |n: usize| t("{0} recorded decisions").replace("{0}", &n.to_string());

    let (msg, out) = run(&store, "cari keputusan rapat vendor", None).unwrap();
    assert_eq!(msg, count(2));
    assert_eq!(out.sources, [Source::NoteAt(7, 2, 7)]);
    assert_eq!(out.evidence[0].excerpt, "Keputusan: ongkir ditanggung toko");
    assert_eq!(out.evidence[0].more, ["Keputusan: vendor datang jam 4"]);

    let (msg, out) = run(&store, "cari keputusan terakhir rapat vendor", None).unwrap();
    assert_eq!(msg, t("1 recorded decision"));
    assert_eq!(out.sources, [Source::NoteAt(7, 3, 7)]);
    assert!(out.evidence[0].more.is_empty());

    // A long list counts the decisions it does not show.
    store.notes[0].body = (1..=11).map(|n| format!("Keputusan: nomor {n}\n")).collect();
    let (msg, out) = run(&store, "cari keputusan rapat vendor", None).unwrap();
    assert_eq!(msg, count(11));
    assert_eq!((out.evidence[0].more.len(), out.evidence[0].rest), (7, 3));

    // Six sources are shown, and the answer says that more of them match.
    store.notes = (1..=9).map(|id| note(id, 1, "Keputusan: desain biru")).collect();
    let (msg, out) = run(&store, "cari keputusan desain", None).unwrap();
    assert_eq!(out.sources.len(), 6);
    assert!(msg.starts_with(&count(6)) && msg.contains('9'), "{msg}");
}

#[test]
fn an_answer_saved_by_an_earlier_version_still_opens() {
    let saved = r#"{"project":1,"updated":7,"line":2,"excerpt":"QRIS","kind":"Decision","attachment":null}"#;
    let ev: Evidence = serde_json::from_str(saved).unwrap();
    assert_eq!((ev.excerpt.as_str(), ev.more.len(), ev.rest), ("QRIS", 0, 0));
}

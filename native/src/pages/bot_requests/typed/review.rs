//! Requests an independent review found answered wrongly.
use super::*;

/// Runs `check` in a process of its own, like `measure`.
fn alone(name: &str, check: impl Fn(&mut App)) {
    const CHILD: &str = "VESTRA_TYPED_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        fixture::build(dir.path());
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("pages::bot_requests::typed::review::{name}"), "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("VESTRA_WORKSPACE_ROOT", dir.path())
            .output()
            .unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        return;
    }
    let mut app = crate::workspace(false);
    crate::pages::bot_view::load(&mut app);
    load_chats(&mut app);
    check(&mut app);
}

/// Open and urgent outside Alpha: 5, 18 and 23. Inside Alpha: 9 and 12.
#[test]
fn review_not_in_a_project_is_not_that_project() {
    alone("review_not_in_a_project_is_not_that_project", |app| {
        let mut wrong = Vec::new();
        for words in [
            "berapa tugas urgent yang bukan di Alpha",
            "tugas urgent yang tidak di proyek Alpha",
            "how many urgent tasks are not in Alpha",
            "urgent tasks outside Alpha",
        ] {
            let seen = send(app, words);
            if !seen.model && !seen.asks() && !seen.counts(3) {
                wrong.push(format!("{words} -> {}", seen.head()));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

#[test]
fn review_all_finished_tasks_is_not_one_open_task() {
    alone("review_all_finished_tasks_is_not_one_open_task", |app| {
        let mut wrong = Vec::new();
        for words in ["hapus semua tugas selesai", "hapus tugas yang sudah selesai", "delete all done tasks"] {
            let seen = send(app, words);
            if !seen.act.is_null() {
                wrong.push(format!("{words} -> {}", seen.act));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

#[test]
fn review_noon_is_twelve() {
    alone("review_noon_is_twelve", |app| {
        let mut wrong = Vec::new();
        for words in ["remind me tomorrow at noon to pay rent", "remind me next friday at noon to pay rent", "remind me tomorrow at midday to pay rent"] {
            let seen = send(app, words);
            let time = day_minute(&seen.act["kind"]["Create"]["due"]).map(|(_, minute)| minute);
            if !seen.model && !seen.act.is_null() && time != Some(720) {
                wrong.push(format!("{words} -> minute {time:?}, title {}", seen.act["title"]));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

/// "Not" must never give the list it excludes.
#[test]
fn review_not_turns_the_list_around() {
    alone("review_not_turns_the_list_around", |app| {
        let db = vestra_core::open_database(&vestra_core::database_path(Path::new(&std::env::var("VESTRA_WORKSPACE_ROOT").unwrap()))).unwrap();
        let mut wrong = Vec::new();
        const LIVE: &str = "deleted_at IS NULL AND status NOT IN ('done','cancelled')";
        let late = now().date_naive().and_hms_opt(0, 0, 0).unwrap().and_local_timezone(Local).unwrap().timestamp();
        for (words, rule) in [
            ("tugas telat yang bukan urgent", format!("priority!='urgent' AND due_date<{late}")),
            ("tugas yang tidak urgent", "priority!='urgent'".to_owned()),
            ("tasks that aren't in progress", "status!='in_progress'".to_owned()),
            ("tugas yang bukan dari Toko Online", "coalesce(project_id,0)!=2".to_owned()),
        ] {
            let seen = send(app, words);
            let count: usize = db.query_row(&format!("SELECT count(*) FROM tasks WHERE {LIVE} AND {rule}"), [], |r| r.get(0)).unwrap();
            if !seen.model && !seen.counts(count) {
                wrong.push(format!("{words}: {count} expected -> {}", seen.head()));
            }
        }
        for words in ["tandai semua tugas telat sebagai selesai", "ingetin minum obat 2 jam lagi", "bikinin task urgent: telpon PLN besok pagi"] {
            let seen = send(app, words);
            let kind = &seen.act["kind"]["Create"];
            let fine = match words {
                "ingetin minum obat 2 jam lagi" => kind["due"].as_i64() == Some((now() + Duration::hours(2)).timestamp()) && seen.act["title"] == "minum obat",
                "bikinin task urgent: telpon PLN besok pagi" => kind["priority"] == "urgent" && seen.act["title"] == "telpon PLN",
                _ => seen.act.is_null() && seen.asks() && !seen.head().contains("telat”"),
            };
            if !fine {
                wrong.push(format!("{words} -> {} {}", seen.act, seen.head()));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

/// A suggestion under a list must lead to an answer of its own, in both languages.
#[test]
fn the_next_questions_show_another_list() {
    alone("the_next_questions_show_another_list", |app| {
        for words in ["Tugas mana yang terlambat?", "Tugas apa yang jatuh tempo minggu ini?", "Tugas mana yang mendesak?",
            "Which tasks are overdue?", "Which tasks are due this week?", "Which tasks are urgent?"] {
            let seen = send(app, words);
            assert!(!seen.model && !seen.sources(&["Task"]).is_empty(), "{words}: {seen:?}");
        }
        let first = send(app, "tugas yang telat apa aja");
        let offered = first.outcome["next"].as_array().cloned().unwrap_or_default();
        assert_eq!(offered.len(), 2, "{first:?}");
        for words in offered {
            let seen = send(app, words.as_str().unwrap());
            assert_ne!(seen.sources(&["Task"]), first.sources(&["Task"]), "{words}");
        }
    });
}

/// Home offers the first two sentences. In review: 10, 17 and 23.
#[test]
fn what_needs_review_lists_the_tasks_in_review() {
    alone("what_needs_review_lists_the_tasks_in_review", |app| {
        let mut wrong = Vec::new();
        for words in [
            "What needs review?",
            "Apa yang perlu ditinjau?",
            "tugas apa yang perlu direview",
            "what needs to be reviewed",
            "which tasks need review",
        ] {
            let seen = send(app, words);
            let mut shown = seen.sources(&["Task"]);
            shown.sort_unstable();
            if seen.model || shown != [10, 17, 23] {
                wrong.push(format!("{words} -> {} {shown:?} model {}", seen.head(), seen.model));
            }
        }
        // The project called Review is still a project.
        let seen = send(app, "tugas yang harus dikerjakan di proyek Review");
        let mut shown = seen.sources(&["Task"]);
        shown.sort_unstable();
        if shown != [23, 24, 25, 26] {
            wrong.push(format!("{seen:?}"));
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

/// The note is named once with every decision under it, and copying gives the same words.
#[test]
fn review_found_decisions_are_shown_and_copied_together() {
    alone("review_found_decisions_are_shown_and_copied_together", |app| {
        let body = "Keputusan: ongkir ditanggung toko\nKeputusan: vendor datang jam 4 sore";
        let write = |app: &mut App, query: &str| {
            app.store.write(|db| db.execute(query, []).map_err(|error| error.to_string())).unwrap();
            app.store.reload();
        };
        write(app, &format!(
            "INSERT INTO notes(title,body,project_id,folder,updated_at) VALUES('Serah terima gudang','{body}',2,'Inbox',5)"
        ));
        let seen = send(app, "cari keputusan serah terima gudang");
        assert!(seen.counts(2), "{seen:?}");
        let turn = app.chat.thread.len() - 1;
        let said = app.chat.thread[turn].1.clone();
        let copied = full_text(app, turn, &said);
        assert_eq!(copied.matches("Serah terima gudang").count(), 1, "{copied}");
        for part in ["Toko Online", "ongkir ditanggung toko", "vendor datang jam 4 sore"] {
            assert!(copied.contains(part), "{copied}");
        }

        // Once the note changed, its old lines are no longer shown.
        write(app, "UPDATE notes SET updated_at=9 WHERE title='Serah terima gudang'");
        let copied = full_text(app, turn, &said);
        assert!(copied.contains(t("This source changed. Search again.")), "{copied}");
        assert!(!copied.contains("ongkir"), "{copied}");
    });
}

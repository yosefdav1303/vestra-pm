use super::assistant::with_style_skills;
use super::assistant_more::asked;
use super::skills::Skill;

#[test]
fn an_answer_is_regenerated_from_the_question_before_it() {
    let thread = vec![
        (true, "first".to_owned()),
        (false, "one".to_owned()),
        (true, "second".to_owned()),
        (false, "two".to_owned()),
    ];
    assert_eq!(asked(&thread, 1), Some(0));
    assert_eq!(asked(&thread, 3), Some(2));
    assert_eq!(asked(&thread[1..], 0), None);
}

#[test]
fn always_on_writing_styles_join_the_system_prompt_once() {
    let skills = vec![
        Skill {
            id: "naskah-id".into(),
            title: "naskah-id".into(),
            hint: String::new(),
            prompt: "Ikuti EYD V.".into(),
            source: "nothinx/naskah-id/SKILL.md".into(),
        },
        Skill {
            id: "tidy".into(),
            title: "tidy".into(),
            hint: String::new(),
            prompt: "Tidy.".into(),
            source: "owner/repo/skills/tidy/SKILL.md".into(),
        },
    ];
    let system = with_style_skills("Base.".into(), &skills, None);
    assert!(system.contains("Always follow this skill (naskah-id)"));
    assert!(system.contains("Ikuti EYD V."));
    assert!(!system.contains("Tidy."));
    let again = with_style_skills("Base.".into(), &skills, Some("naskah-id"));
    assert!(!again.contains("Ikuti EYD V."));
}

/// The chat page as it is drawn, so what stands on it can be looked up by its key.
mod chat_page {
    use rune::Runtime;

    fn frames(rt: &mut Runtime<crate::App>) {
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
    }

    fn page(thread: &[(bool, &str)]) -> (tempfile::TempDir, Runtime<crate::App>) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        crate::pages::bot_view::load(&mut app);
        crate::pages::load_chats(&mut app);
        app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
        crate::pages::bot_view::enter(&mut app, true);
        app.chat.thread = thread.iter().map(|(mine, words)| (*mine, (*words).to_owned())).collect();
        let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
        frames(&mut rt);
        (dir, rt)
    }

    fn rect(rt: &Runtime<crate::App>, key: &str) -> Option<[f32; 4]> {
        rt.elements().iter().find(|el| el.key.as_deref() == Some(key) && !el.exiting).map(|el| el.rect)
    }

    fn press(rt: &mut Runtime<crate::App>, key: &str) {
        let [x, y, w, h] = rect(rt, key).unwrap_or_else(|| panic!("missing {key}"));
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(rt);
    }

    #[test]
    fn a_word_file_is_offered_for_a_report_and_not_for_a_greeting() {
        let long = "Harga semen naik sejak awal bulan karena ongkos kirim. ".repeat(9);
        let (_dir, rt) = page(&[
            (true, "halo"),
            (false, "Halo, ada yang bisa kubantu?"),
            (true, "harga semen gimana"),
            (false, &long),
            (true, "buatkan laporan singkat"),
            (false, "# Laporan\n\nHarga stabil."),
            (true, "cek lagi"),
            (false, crate::i18n::t("Stopped. No more results will be added.")),
        ]);
        for (turn, offered) in [(1, false), (3, true), (5, true), (7, false)] {
            assert_eq!(rect(&rt, &format!("chat-docx-{turn}")).is_some(), offered, "{turn}");
        }
    }

    #[test]
    fn new_reports_stay_in_sight_until_they_are_read() {
        let (_dir, mut rt) = page(&[(true, "halo"), (false, "Halo.")]);
        assert!(rect(&rt, "chat-news-list").is_none() && rect(&rt, "bot-reports-0").is_none());
        let ui = &mut rt.state.bot_ui;
        rt.state
            .store
            .with_bots(|db| {
                for title in ["Satu", "Dua"] {
                    db.execute(
                        "INSERT INTO bot_runs(bot,title,body,at,sources,status,extra) VALUES(0,?1,'Isi laporan',?2,'[]','pending',NULL)",
                        rusqlite::params![title, chrono::Local::now().timestamp_millis()],
                    )
                    .map_err(|error| error.to_string())?;
                }
                ui.fleet.seen(db, 0)?;
                ui.fleet.news(db, true)
            })
            .unwrap()
            .unwrap();
        rt.set_viewport((1281.0, 860.0), 1.0);
        frames(&mut rt);
        // The list of bots says so with a mark of its own, next to the last words of the chat.
        assert!(rect(&rt, "bot-reports-0").is_some() && rect(&rt, "chat-news-list").is_some());
        let first = rt.state.bot_ui.fleet.runs[0].id;
        press(&mut rt, &format!("chat-news-{first}"));
        assert_eq!(rt.state.bot_ui.fleet.unread(0), 1);
        press(&mut rt, "chat-news-read-all");
        assert_eq!(rt.state.bot_ui.fleet.unread(0), 0);
        assert!(rect(&rt, "chat-news-list").is_none() && rect(&rt, "bot-reports-0").is_none());
    }
}

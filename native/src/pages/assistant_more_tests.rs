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

// Composer follow-up (test strength): the real app view drawn by the rune Runtime, driven by
// real pointer and key events, with layout read back from the runtime's elements.
#[cfg(test)]
mod composer_single_row_ui {
    use rune::{Key, KeyEvent, Mods, Runtime};

    fn frames(rt: &mut Runtime<crate::App>, n: usize) {
        for _ in 0..n {
            rt.frame(1.0 / 60.0);
        }
    }

    fn rect(rt: &Runtime<crate::App>, key: &str) -> [f32; 4] {
        rt.elements()
            .iter()
            .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
            .unwrap_or_else(|| panic!("{key} is drawn"))
            .rect
    }

    fn model(rt: &Runtime<crate::App>) -> [f32; 4] {
        if rt.elements().iter().any(|el| el.key.as_deref() == Some("chat-model")) {
            rect(rt, "chat-model")
        } else {
            rect(rt, "chat-connect")
        }
    }

    fn setup(width: f32) -> (tempfile::TempDir, Runtime<crate::App>) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        crate::pages::bot_view::load(&mut app);
        crate::pages::load_chats(&mut app);
        app.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
            .unwrap();
        crate::pages::bot_view::enter(&mut app, true);
        let mut rt = Runtime::new(app, crate::view, (width, 860.0), rune::Env::new(true, 1.0));
        frames(&mut rt, 5);
        (dir, rt)
    }

    fn click_field(rt: &mut Runtime<crate::App>) {
        let f = rect(rt, "chat-input");
        let (x, y) = (f[0] + 20.0, f[1] + f[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(rt, 3);
    }

    fn key(rt: &mut Runtime<crate::App>, key: Key, shift: bool) {
        rt.key(KeyEvent { key, mods: Mods { shift, ..Default::default() } });
        frames(rt, 3);
    }

    fn type_text(rt: &mut Runtime<crate::App>, text: &str) {
        for c in text.chars() {
            key(rt, Key::Text(c.to_string()), false);
        }
    }

    fn type_lines(rt: &mut Runtime<crate::App>, lines: &[&str]) {
        click_field(rt);
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                key(rt, Key::Enter, true);
            }
            type_text(rt, line);
        }
    }

    fn bottom(b: [f32; 4]) -> f32 {
        b[1] + b[3]
    }

    #[test]
    fn multiline_controls_are_bottom_aligned_with_the_field() {
        let (_dir, mut rt) = setup(1280.0);
        type_lines(&mut rt, &["satu", "dua", "tiga"]);
        assert_eq!(rt.state.chat.prompt.text, "satu\ndua\ntiga");
        let input = rect(&rt, "chat-input");
        assert!(input[3] > 50.0, "three lines grow the field: {input:?}");
        for (name, b) in [
            ("+", rect(&rt, "bot-tools")),
            ("model", model(&rt)),
            ("Send", rect(&rt, "ask")),
        ] {
            assert!(
                (bottom(b) - bottom(input)).abs() <= 2.0,
                "{name} is bottom-aligned with the field: {name} {b:?}, field {input:?}"
            );
        }
    }

    #[test]
    fn model_and_send_stay_inside_the_card() {
        for width in [1180.0, 760.0] {
            let (_dir, mut rt) = setup(width);
            for lines in [&["halo"][..], &["satu", "dua", "tiga"][..]] {
                if lines.len() > 1 {
                    type_lines(&mut rt, lines);
                }
                let card = rect(&rt, "chat-composer-card");
                let input = rect(&rt, "chat-input");
                let plus = rect(&rt, "bot-tools");
                let model = model(&rt);
                let send = rect(&rt, "ask");
                for (name, b) in [("model", model), ("Send", send)] {
                    assert!(
                        b[0] >= card[0] - 0.5 && b[0] + b[2] <= card[0] + card[2] + 0.5,
                        "{name} stays inside the composer card at {width}: {name} {b:?}, card {card:?}"
                    );
                    assert!(
                        b[0] + b[2] <= width + 0.5,
                        "{name} stays inside the {width} window: {b:?}"
                    );
                }
                assert!(plus[0] + plus[2] <= input[0] + 0.5, "+ is left of the field");
                assert!(input[0] + input[2] <= model[0] + 0.5, "field is left of the model: {input:?} {model:?}");
                assert!(model[0] + model[2] <= send[0] + 0.5, "model is left of Send");
                // The field takes the space between + and the model, so the row has no gap.
                assert!(
                    model[0] - (input[0] + input[2]) <= 12.0,
                    "field fills up to the model at {width}: field {input:?}, model {model:?}"
                );
            }
        }
    }

    #[test]
    fn enter_sends_and_the_composer_returns_to_one_row() {
        let (_dir, mut rt) = setup(1280.0);
        let idle_card = rect(&rt, "chat-composer-card")[3];
        let idle_field = rect(&rt, "chat-input")[3];
        type_lines(&mut rt, &["satu", "dua", "tiga"]);
        let grown = rect(&rt, "chat-composer-card")[3];
        assert!(grown > idle_card + 20.0, "three lines grow the card: {idle_card} -> {grown}");
        key(&mut rt, Key::Enter, false);
        frames(&mut rt, 5);
        assert_eq!(rt.state.chat.prompt.text, "", "Enter clears the composer");
        assert!(
            rt.state.chat.thread.iter().any(|(mine, words)| *mine && words == "satu\ndua\ntiga"),
            "Enter sends the message into the thread: {:?}",
            rt.state.chat.thread
        );
        let card = rect(&rt, "chat-composer-card");
        let field = rect(&rt, "chat-input");
        assert!((card[3] - idle_card).abs() <= 1.0, "composer card is one row again: {card:?} vs idle {idle_card}");
        assert!((field[3] - idle_field).abs() <= 1.0, "field is one row again: {field:?} vs idle {idle_field}");
    }
}


#[test]
fn right_click_on_a_chat_message_offers_copy_of_that_message() {
    use super::assistant_more::{message_copy_text, message_menu_items};
    assert_eq!(message_menu_items(), ["Copy"]);
    let thread = vec![
        (true, "REMINDER HR ini apa aja ya untuk treasury system analyst banking?".to_owned()),
        (false, "Hari ini, Minggu 27 Desember 2026, belum ada reminder.".to_owned()),
    ];
    // What the user sent.
    assert_eq!(
        message_copy_text(&thread, 0).as_deref(),
        Some("REMINDER HR ini apa aja ya untuk treasury system analyst banking?")
    );
    // The bot's reply.
    assert_eq!(
        message_copy_text(&thread, 1).as_deref(),
        Some("Hari ini, Minggu 27 Desember 2026, belum ada reminder.")
    );
    assert_eq!(message_copy_text(&thread, 2), None);
}

// Right-click Copy through the real UI runtime: right clicks and Copy clicks are real pointer events,
// and the clipboard is the runtime's memory clipboard.
mod right_click_copy_ui {
    use rune::Runtime;

    type Board = rune::clipboard::MemoryClipboard;

    fn frames(rt: &mut Runtime<crate::App>, n: usize) {
        for _ in 0..n {
            rt.frame(1.0 / 60.0);
        }
    }

    fn rect(rt: &Runtime<crate::App>, key: &str) -> Option<[f32; 4]> {
        rt.elements()
            .iter()
            .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
            .map(|el| el.rect)
    }

    fn right_click(rt: &mut Runtime<crate::App>, x: f32, y: f32) {
        rt.pointer_move(x, y);
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        frames(rt, 3);
    }

    fn click(rt: &mut Runtime<crate::App>, x: f32, y: f32) {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(rt, 3);
    }

    fn clip(board: &Board) -> Option<String> {
        board.text().map(|t| t.to_string()).filter(|t| !t.is_empty())
    }

    /// A Vestra Bot chat showing the given thread, drawn by the real app view.
    fn setup(thread: Vec<(bool, String)>) -> (tempfile::TempDir, Runtime<crate::App>, Board) {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        crate::pages::bot_view::load(&mut app);
        crate::pages::load_chats(&mut app);
        app.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
            .unwrap();
        crate::pages::bot_view::enter(&mut app, true);
        app.chat.thread = thread;
        app.chat.current = None;
        crate::pages::assistant::save_chats(&mut app);
        let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        frames(&mut rt, 5);
        (dir, rt, board)
    }

    fn chat_a() -> Vec<(bool, String)> {
        vec![
            (true, "tanya satu".to_owned()),
            (false, "jawab satu".to_owned()),
            (true, "tanya dua".to_owned()),
            (false, "Jawaban bot kedua".to_owned()),
        ]
    }

    /// Right-clicks a turn (a user bubble or a bot reply) and returns where it was pressed.
    fn right_click_turn(rt: &mut Runtime<crate::App>, index: usize) -> (f32, f32) {
        let mine = rt.state.chat.thread[index].0;
        let (x, y) = if mine {
            let r = rect(rt, &format!("chat-mine-{index}")).expect("user bubble drawn");
            (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
        } else {
            let r = rect(rt, &format!("chat-turn-{index}")).expect("bot reply drawn");
            (r[0] + 60.0, r[1] + 10.0)
        };
        right_click(rt, x, y);
        (x, y)
    }

    fn menu_drawn(rt: &Runtime<crate::App>) -> bool {
        rect(rt, "chat-msg-menu").is_some()
    }

    #[test]
    fn right_click_on_the_user_bubble_then_copy_copies_that_message() {
        let (_dir, mut rt, board) = setup(chat_a());
        right_click_turn(&mut rt, 2);
        assert!(menu_drawn(&rt), "right click on the user bubble opens the Copy menu");
        let c = rect(&rt, "chat-msg-copy").unwrap();
        click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
        assert_eq!(clip(&board).as_deref(), Some("tanya dua"));
        assert!(!menu_drawn(&rt), "Copy closes the menu");
    }

    #[test]
    fn right_click_on_the_bot_reply_then_copy_copies_that_message() {
        let (_dir, mut rt, board) = setup(chat_a());
        right_click_turn(&mut rt, 1);
        assert!(menu_drawn(&rt), "right click on the bot reply opens the Copy menu");
        let c = rect(&rt, "chat-msg-copy").unwrap();
        click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
        assert_eq!(clip(&board).as_deref(), Some("jawab satu"));
        assert!(!menu_drawn(&rt), "Copy closes the menu");
    }

    #[test]
    fn the_button_beside_a_sent_message_copies_that_message() {
        let (_dir, mut rt, board) = setup(chat_a());
        for (index, words) in [(0, "tanya satu"), (2, "tanya dua")] {
            let c = rect(&rt, &format!("chat-mine-copy-{index}")).expect("a copy button beside the bubble");
            let bubble = rect(&rt, &format!("chat-mine-{index}")).unwrap();
            assert!(c[0] + c[2] <= bubble[0], "the button stays off the bubble: {c:?} {bubble:?}");
            click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
            assert_eq!(clip(&board).as_deref(), Some(words));
        }
        assert!(rt.state.chat.said.is_some(), "it says that the message was copied");
        assert!(rect(&rt, "chat-mine-copy-1").is_none(), "an answer keeps its own button");
    }

    #[test]
    fn a_long_message_stays_inside_a_narrow_window() {
        let long = "tolong rapikan daftar tugas proyek toko bangunan minggu ini ".repeat(4);
        let (_dir, mut rt, _board) = setup(vec![(true, long), (false, "siap".into())]);
        for width in [1280.0, 760.0, 560.0] {
            rt.set_viewport((width, 860.0), 1.0);
            frames(&mut rt, 5);
            let line = rect(&rt, "chat-turn-1").unwrap();
            let bubble = rect(&rt, "chat-mine-0").unwrap();
            let copy = rect(&rt, "chat-mine-copy-0").unwrap();
            assert!(bubble[0] + bubble[2] <= line[0] + line[2] + 1.0, "{width}: {bubble:?} {line:?}");
            assert!(copy[0] >= line[0] - 1.0, "{width}: {copy:?} {line:?}");
        }
    }

    #[test]
    fn right_click_copy_of_an_answer_leaves_out_its_addresses() {
        let answer = "Kurs dolar Rp16.250 [\\[1\\]](https://tugu.example/0)\n\nSources\n\n1. [Kurs](https://tugu.example/0)";
        let (_dir, mut rt, board) = setup(vec![(true, "kurs dolar".into()), (false, answer.into())]);
        right_click_turn(&mut rt, 1);
        let c = rect(&rt, "chat-msg-copy").unwrap();
        click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
        assert_eq!(clip(&board).as_deref(), Some("Kurs dolar Rp16.250"));
    }

    #[test]
    fn copy_menu_does_not_survive_new_chat() {
        let (_dir, mut rt, board) = setup(chat_a());
        right_click_turn(&mut rt, 3);
        assert!(menu_drawn(&rt));
        let c = rect(&rt, "chat-msg-copy").unwrap();
        crate::pages::assistant_view::new_chat(&mut rt.state);
        frames(&mut rt, 3);
        assert!(rt.state.chat.thread.is_empty());
        // Click where Copy was, the way a user would.
        click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
        assert_eq!(clip(&board), None, "Copy after New chat must not copy the old chat's message");
        assert!(!menu_drawn(&rt), "New chat closes the Copy menu");
    }

    #[test]
    fn copy_menu_does_not_survive_switching_chat() {
        let (_dir, mut rt, board) = setup(chat_a());
        let first = rt.state.chat.current.unwrap();
        crate::pages::assistant_view::new_chat(&mut rt.state);
        rt.state.chat.thread = vec![
            (true, "percakapan kedua".to_owned()),
            (false, "jawaban kedua".to_owned()),
        ];
        crate::pages::assistant::save_chats(&mut rt.state);
        frames(&mut rt, 3);
        right_click_turn(&mut rt, 1);
        assert!(menu_drawn(&rt));
        let c = rect(&rt, "chat-msg-copy").unwrap();
        crate::pages::assistant_more::open(&mut rt.state, first);
        frames(&mut rt, 3);
        assert_eq!(rt.state.chat.current, Some(first));
        click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
        assert_eq!(clip(&board), None, "Copy after switching chat must not copy a message");
        assert!(!menu_drawn(&rt), "switching chat closes the Copy menu");
    }

    #[test]
    fn copy_keeps_the_text_of_the_message_the_menu_was_opened_on() {
        let (_dir, mut rt, board) = setup(chat_a());
        right_click_turn(&mut rt, 3);
        assert!(menu_drawn(&rt));
        // The turns under the open menu change without New chat or opening another chat.
        rt.state.chat.thread = vec![
            (true, "lain a".to_owned()),
            (false, "lain b".to_owned()),
            (true, "lain c".to_owned()),
            (false, "PESAN CHAT LAIN".to_owned()),
        ];
        // A redraw (here a window resize) rebuilds the menu.
        rt.set_viewport((1200.0, 820.0), 1.0);
        frames(&mut rt, 3);
        assert!(menu_drawn(&rt));
        let c = rect(&rt, "chat-msg-copy").unwrap();
        click(&mut rt, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
        assert_eq!(
            clip(&board).as_deref(),
            Some("Jawaban bot kedua"),
            "Copy copies the message the menu was opened on, not whatever sits at that turn now"
        );
    }
}

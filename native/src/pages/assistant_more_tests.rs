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


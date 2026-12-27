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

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

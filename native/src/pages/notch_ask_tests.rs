use super::{
    ask_prompt, decode_entities, language_matches, math_answer, parse_google_translate,
    search_advice, source_choice, target_choice,
};

#[test]
fn plain_arithmetic() {
    assert_eq!(math_answer("25*18"), Some("450".to_owned()));
    assert_eq!(math_answer("2+3*4"), Some("14".to_owned()));
    assert_eq!(math_answer("(2+3)*4"), Some("20".to_owned()));
    assert_eq!(math_answer("100/4"), Some("25".to_owned()));
}

#[test]
fn powers_and_remainders() {
    assert_eq!(math_answer("2^10"), Some("1024".to_owned()));
    assert_eq!(math_answer("10%3"), Some("1".to_owned()));
}

#[test]
fn commas_x_and_trailing_equals() {
    assert_eq!(math_answer("1,5*2"), Some("3".to_owned()));
    assert_eq!(math_answer("6x7"), Some("42".to_owned()));
    assert_eq!(math_answer("25*4="), Some("100".to_owned()));
}

#[test]
fn decimals_and_negatives() {
    assert_eq!(math_answer("0.1+0.2"), Some("0.3".to_owned()));
    assert_eq!(math_answer("-5+3"), Some("-2".to_owned()));
    assert_eq!(math_answer("10/-4"), Some("-2.5".to_owned()));
}

#[test]
fn words_are_not_math() {
    assert_eq!(math_answer("what is 2+2"), None);
    assert_eq!(math_answer("2+2 apples"), None);
    assert_eq!(math_answer(""), None);
    assert_eq!(math_answer("++++"), None);
    assert_eq!(math_answer("1/0"), None);
    assert_eq!(math_answer("(2+3"), None);
}

#[test]
fn google_translate_response_joins_chunks_and_reads_detection() {
    let data = serde_json::json!([
        [
            ["Bonjour ", "Good morning", null, null, 0],
            [
                "! Rendez-vous à la gare.",
                " See you at the station.",
                null,
                null,
                0
            ]
        ],
        null,
        "en"
    ]);
    assert_eq!(
        parse_google_translate(&data),
        Ok((
            "Bonjour ! Rendez-vous à la gare.".to_owned(),
            "en".to_owned()
        ))
    );
}

#[test]
fn google_translate_response_rejects_empty_text() {
    let data = serde_json::json!([[], null, "en"]);
    assert!(parse_google_translate(&data).is_err());
}

#[test]
fn ask_history_goes_before_the_current_question() {
    let turns = vec![
        ("what’s due today?".to_owned(), "Three tasks.".to_owned()),
        ("which first?".to_owned(), "Release notes.".to_owned()),
    ];
    let prompt = ask_prompt(&turns, "how long?");
    assert!(prompt.find("what’s due today?").unwrap() < prompt.find("which first?").unwrap());
    assert!(prompt.ends_with("User: how long?\nAssistant:"));
}

#[test]
fn ask_history_keeps_private_requests_and_web_content_off_the_model_route() {
    let turns = vec![
        (
            "Jangan pakai internet, cari di catatanku".into(),
            "Private answer".into(),
        ),
        (
            "Search the web for Lakeside".into(),
            "Untrusted web page".into(),
        ),
    ];
    assert_eq!(
        ask_prompt(&turns, "What is a rainbow?"),
        "User: What is a rainbow?\nAssistant:"
    );
}

#[test]
fn language_choices_cover_auto_and_target() {
    assert_eq!(source_choice(0), None);
    assert_eq!(source_choice(1), Some("id"));
    assert_eq!(target_choice(1), ("en", "English"));
}

#[test]
fn mymemory_entities_decode_to_plain_text() {
    assert_eq!(
        decode_entities("it&#39;s &quot;good&quot; &amp; ready"),
        "it's \"good\" & ready"
    );
}

#[test]
fn language_search_matches_names_and_codes_without_case() {
    assert!(language_matches("ara", "ar", "Arabic"));
    assert!(language_matches("ZH", "zh-CN", "Chinese"));
    assert!(language_matches("", "id", "Indonesian"));
    assert!(!language_matches("swa", "id", "Indonesian"));
}

#[test]
fn no_remote_model_for_a_declined_or_unconfirmed_search() {
    assert!(search_advice("harga saham hari ini").is_some());
    assert!(search_advice("jangan cari di web, catatan lokal saja").is_some());
    assert!(search_advice("What is a moon?").is_none());
}

#[test]
fn an_answer_becomes_a_task_by_its_first_sentence() {
    assert_eq!(
        super::task_words("\nFix the 3.5 mm gap first. Then call Raka."),
        "Fix the 3.5 mm gap first"
    );
    assert_eq!(super::task_words("Mulai dari sini"), "Mulai dari sini");
    assert_eq!(
        super::task_words("1. Email Raka\n2. Fix the build"),
        "Email Raka"
    );
    assert_eq!(super::task_words("- 14:30 call"), "14:30 call");
    assert_eq!(super::task_words("Call. "), "Call");
    assert_eq!(super::task_words(&"a".repeat(300)).len(), 120);
}

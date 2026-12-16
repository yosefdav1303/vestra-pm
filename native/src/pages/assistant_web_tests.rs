use super::assistant_web::{Hit, cited, cited_plain, context, parse, wants, wants_current};

#[test]
fn only_an_explicit_request_searches_the_web() {
    assert!(wants("Cari di web harga kopi"));
    assert!(wants("please search the web for rune"));
    assert!(!wants("what is the weather like"));
}

#[test]
fn public_live_market_questions_can_search_without_private_workspace_words() {
    assert!(wants_current("harga ihsg sekarang"));
    assert!(wants_current("berapa harga bitcoin hari ini"));
    assert!(wants_current("latest stock market news"));
    assert!(wants_current("stock price now"));
    assert!(!wants_current("harga saham untuk project saya"));
    assert!(!wants_current("do you know the market"));
    assert!(!wants_current("what should I do today"));
    assert!(!wants_current("what is the weather like"));
}

#[test]
fn a_result_block_becomes_a_title_link_and_snippet() {
    let html = r#"<div class="snippet" data-type="web"><a href="https://example.com/a?x=1&amp;y=2"><div class="title search-snippet-title line-clamp-1">Kopi <b>[enak]</b></div></a><div class="content desktop-default-regular t-primary">Harga &amp; rasa.</div></div><div data-type="web"><a href="javascript:x"><div class="title search-snippet-title">Bad</div></a></div>"#;
    assert_eq!(
        parse(html),
        [Hit {
            title: "Kopi (enak)".into(),
            url: "https://example.com/a?x=1&y=2".into(),
            snippet: "Harga & rasa.".into(),
        }]
    );
}

#[test]
fn results_lead_the_question_and_sources_follow_the_answer() {
    let hits = [Hit {
        title: "Kopi".into(),
        url: "https://example.com".into(),
        snippet: String::new(),
    }];
    let sent = context(&hits, "Question:\nharga?");
    assert!(sent.starts_with("Web search results:\n[1] Kopi\nNo snippet available."));
    assert!(sent.ends_with("Question:\nharga?"));
    assert!(cited("Murah.".into(), &hits).ends_with("1. [Kopi](https://example.com)"));
    assert!(cited_plain("Murah.".into(), &hits).ends_with("1. Kopi — https://example.com"));
    assert_eq!(cited("Murah.".into(), &[]), "Murah.");
    assert_eq!(context(&[], "x"), "x");
}

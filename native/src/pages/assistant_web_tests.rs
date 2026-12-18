use super::assistant_web::{Hit, cited, context, parse, plain_cited, query, wants};

#[test]
fn explicit_and_public_current_facts_search_the_web() {
    assert!(wants("Cari di web harga kopi"));
    assert!(wants("please search the web for rune"));
    assert!(wants("bro harga saham sekarang brp"));
    assert!(wants("harga IHSG sekarang berapa"));
    assert!(wants("latest bitcoin news"));
    assert!(!wants("what is the weather like"));
    assert!(!wants("current status of my project"));
    assert!(!wants("tell me what you know"));
}

#[test]
fn search_queries_drop_chat_filler_and_expand_shorthand() {
    assert_eq!(
        query("bro harga saham sekarang brp?"),
        "harga saham sekarang berapa"
    );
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
    assert_eq!(cited("Murah.".into(), &[]), "Murah.");
    assert_eq!(context(&[], "x"), "x");
    assert!(plain_cited("Murah.".into(), &hits).ends_with("1. Kopi\nhttps://example.com"));
}

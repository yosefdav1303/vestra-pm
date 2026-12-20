use super::assistant_web::{
    Hit, cited, cited_plain, context, parse, parse_bing, query, quote_hit, search, wants,
    wants_current,
};

#[test]
fn only_an_explicit_request_searches_the_web() {
    assert!(wants("Cari di web harga kopi"));
    assert!(wants("please search the web for rune"));
    assert!(!wants("what is the weather like"));
}

#[test]
fn public_live_market_questions_can_search_without_private_workspace_words() {
    assert!(wants_current("bro harga saham sekarang brp"));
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
fn search_queries_drop_chat_filler_and_expand_shorthand() {
    assert_eq!(
        query("bro harga saham sekarang brp?"),
        "harga saham sekarang berapa"
    );
    assert_eq!(query("arti kata bro"), "arti kata bro");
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
fn bing_cards_decode_redirected_result_links() {
    let html = r#"<ol><li class="b_algo" data-id><h2><a target="_blank" href="https://www.bing.com/ck/a?!&amp;p=x&amp;u=a1aHR0cHM6Ly9leGFtcGxlLmNvbS9h&amp;ntb=1"><strong>IHSG</strong> hari ini</a></h2><div class="b_caption"><p class="b_lineclamp2">Indeks &amp; pasar terkini.</p></div></li></ol>"#;
    assert_eq!(
        parse_bing(html),
        [Hit {
            title: "IHSG hari ini".into(),
            url: "https://example.com/a".into(),
            snippet: "Indeks & pasar terkini.".into(),
        }]
    );
}

#[test]
fn a_yahoo_chart_becomes_a_live_quote_hit() {
    let body = r#"{"chart":{"result":[{"meta":{"currency":"IDR","longName":"IDX COMPOSITE","regularMarketPrice":5156.447,"regularMarketChangePercent":1.88,"regularMarketDayLow":5094.385,"regularMarketDayHigh":5183.236}}]}}"#;
    let hit = quote_hit(body, "https://finance.yahoo.com/quote/%5EJKSE").unwrap();
    assert_eq!(hit.title, "IDX COMPOSITE live quote");
    assert_eq!(hit.url, "https://finance.yahoo.com/quote/%5EJKSE");
    assert!(hit.snippet.contains("5156.45 IDR"));
    assert!(hit.snippet.contains("+1.88%"));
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

#[test]
#[ignore = "uses the public network"]
fn ihsg_searches_find_a_live_quote() {
    let hits = search("harga ihsg sekarang").expect("live search");
    assert!(hits.iter().any(|hit| hit.title.contains("IDX COMPOSITE")));
}

#[test]
#[ignore = "uses the public network"]
fn a_general_live_search_finds_results_through_an_available_engine() {
    assert!(
        !search("latest indonesia news")
            .expect("live search")
            .is_empty()
    );
}

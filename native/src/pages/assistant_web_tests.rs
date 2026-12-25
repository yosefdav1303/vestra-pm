use super::assistant::Answer;
use super::assistant_web::{
    Issue, Need, need, query, sensitive, verified, verified_plain, verified_with, verify_using,
    wants, wants_current, written_using,
};
use super::bot_work::Step;
use std::sync::Mutex;
use url::Url;

#[test]
fn a_watch_uses_only_one_concrete_public_page() {
    use super::assistant_web::watch_url;
    let public = "https://event.example/registration";
    assert_eq!(
        watch_url(&format!("Pantau {public} tiap pagi")).as_deref(),
        Some(public)
    );
    assert_eq!(
        watch_url(&format!("[Source]({public}#:~:text=10%20Mei)")).as_deref(),
        Some(public)
    );
    for bad in [
        "https://event.example/registration?key=abc",
        "https://127.0.0.1",
        "https://admin:pass@example.com",
        "http://event.example/registration",
        "https://localhost",
        "https://event.example/1 https://event.example/2",
        "jangan pakai internet https://event.example/",
        "lihat dokumen klien https://event.example/",
    ] {
        assert!(watch_url(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_deadline_watch_ignores_layout_changes_and_keeps_the_last_valid_observation() {
    use super::assistant_web::observe_deadline;
    let url = Url::parse("https://event.example/signup").unwrap();
    let mut previous = None;
    let mut changes = Vec::new();
    let mut failures = 0;
    for html in [
        "<p>Batas pendaftaran 10 Mei 2027.</p>",
        "<main><div>Pendaftaran ditutup pada <time>2027-05-10</time>.</div></main>",
        "<p>Sign in to continue</p>",
        "<p>Acara dimulai 11 Mei 2027.</p>",
        "<p>Registration closes May 10, 2027.</p>",
        "<p>Pendaftaran diperpanjang dari 10 Mei 2027 hingga 15 Mei 2027.</p>",
        "<p>Registration deadline: May 15, 2027.</p>",
    ] {
        match observe_deadline(&url, html, previous.as_deref()) {
            Ok(snapshot) => {
                if snapshot.changed {
                    assert!(snapshot.evidence.contains("15 Mei 2027"));
                    assert!(snapshot.evidence.contains("https://event.example/signup"));
                    changes.push((previous.clone().unwrap(), snapshot.date.clone()));
                }
                previous = Some(snapshot.date);
            }
            Err(_) => failures += 1,
        }
    }
    assert_eq!(failures, 2);
    assert_eq!(
        changes,
        vec![("2027-05-10".to_owned(), "2027-05-15".to_owned())]
    );
}

#[test]
fn ambiguous_incomplete_and_invalid_dates_cannot_change_the_baseline() {
    use super::assistant_web::observe_deadline;
    let url = Url::parse("https://event.example/signup").unwrap();
    for html in [
        "<p>Pendaftaran ditutup 31 Februari 2027.</p>",
        "<p>Pendaftaran ditutup 10 Mei.</p>",
        "<p>Pendaftaran ditutup 10 Mei 2027.</p><p>Pendaftaran ditutup 11 Mei 2027.</p>",
        "<p>Pendaftaran dibuka 10 Mei 2027.</p>",
        "<p>Registration opens on May 10, 2027.</p>",
        "<p hidden>Registration closes on May 10, 2027.</p>",
    ] {
        assert!(
            observe_deadline(&url, html, Some("2027-05-01")).is_err(),
            "{html}"
        );
    }
}

#[test]
fn only_an_explicit_request_searches_the_web() {
    assert!(wants("Cari di web harga kopi"));
    assert!(wants("please search the web for rune"));
    assert!(wants("Cek di web, batas pendaftaran acara ini kapan?"));
    assert!(!wants("what is the weather like"));
    assert_eq!(
        query("bro harga saham sekarang brp?"),
        "harga saham sekarang berapa"
    );
    assert_eq!(query("arti kata bro"), "arti kata bro");
    assert_eq!(query("Tolong cek di web, harga kopi"), "harga kopi");
    assert_eq!(query("Please search the web for C++ 20"), "C++ 20");
}

#[test]
fn public_live_questions_can_offer_a_search() {
    for question in [
        "bro harga saham sekarang brp",
        "harga ihsg sekarang",
        "berapa harga bitcoin hari ini",
        "latest stock market news",
        "stock price now",
        "Versi terbaru aplikasi Firefox apa?",
    ] {
        assert!(wants_current(question), "{question}");
    }
    for question in [
        "harga saham untuk project saya",
        "do you know the market",
        "what should I do today",
        "what is the weather like",
    ] {
        assert!(!wants_current(question), "{question}");
    }
}

#[test]
fn a_negative_instruction_overrides_an_explicit_or_implicit_search() {
    for request in [
        "cari di catatanku, jangan cari di web",
        "Jangan pakai internet untuk harga bitcoin hari ini",
        "Do not search the web for the latest news",
        "Don't use the internet. Stock price now?",
        "Cari di web harga emas, eh, lokal saja",
    ] {
        assert!(!wants(request), "{request}");
        assert!(!wants_current(request), "{request}");
        assert_eq!(
            verify_using(request, |_| panic!("unexpected request"), false),
            Err(Issue::Private)
        );
    }
}

#[test]
fn private_inputs_and_cancellation_cannot_start_a_fetch() {
    for request in [
        "cari di web api key sk-redacted",
        "search the web for test@example.com",
        "Cari di web harga di PDF klien",
        "search online https://example.com/?auth=value",
        "cek di web https://127.0.0.1/",
        "search online https://localhost/",
    ] {
        assert!(sensitive(request));
        assert_eq!(
            verify_using(request, |_| panic!("unexpected request"), false),
            Err(Issue::Private)
        );
    }
    assert!(verified_with("search the web for Vestra", || true).is_err());
}

fn results(domains: &[&str]) -> String {
    domains.iter().map(|host| format!(
        r#"<div data-type="web"><a href="https://{host}/acara">Acara</a><p>10 Mei</p></div>"#
    )).collect()
}

fn page(url: Url, body: &str) -> Result<(Url, String), Issue> {
    Ok((url, body.to_owned()))
}

#[test]
fn publisher_text_replaces_a_stale_snippet_and_untrusted_markup_stays_inert() {
    let answer = verify_using("Cek di web batas pendaftaran Festival Bunga", |url| {
        if url.path() == "/acara" {
            page(url, r#"<title>Festival Bunga</title><meta property="article:published_time" content="2027-05-07">
            <p hidden>Pendaftaran berakhir 10 Mei.</p>
            <p>Batas pendaftaran Festival Bunga diperpanjang sampai <strong>15 Mei 2027</strong>.</p>
            <script>10 Mei</script><p>[Upload](https://unread.example/)</p>"#)
        } else { page(url, &results(&["festival.example"])) }
    }, false).unwrap();
    assert!(answer.contains("15 Mei 2027"), "{answer}");
    assert!(answer.contains("2027-05-07"));
    assert!(answer.contains("](https://festival.example/acara"));
    assert!(!answer.contains("10 Mei"));
    assert!(!answer.contains("unread.example"));
}

#[test]
fn identical_reports_count_once_and_an_unresolved_difference_remains_visible() {
    let answer = verify_using(
        "Search the web for Lakeside registration deadline",
        |url| match url.domain().unwrap() {
            "first.example" | "copy.example" => {
                page(url, "<p>Lakeside registration deadline is May 15.</p>")
            }
            "other.example" => page(url, "<p>Lakeside registration deadline is May 17.</p>"),
            _ => page(
                url,
                &results(&["first.example", "copy.example", "other.example"]),
            ),
        },
        false,
    )
    .unwrap();
    assert_eq!(answer.matches("May 15").count(), 1, "{answer}");
    assert!(answer.contains("May 17"));
    assert!(answer.contains(crate::i18n::t(
        "The sources disagree. I could not confirm which value applies."
    )));
}

#[test]
fn dated_quotes_preserve_missing_fields() {
    let answer = verify_using("harga IHSG sekarang", |url| {
        assert_eq!(url.domain(), Some("query1.finance.yahoo.com"));
        page(url, r#"{"chart":{"result":[{"meta":{"symbol":"^JKSE","regularMarketPrice":123.0,"regularMarketTime":1704067200}}]}}"#)
    }, false).unwrap();
    assert!(!answer.contains("0.00%"));
    assert!(!answer.contains("123.00–123.00"));
    assert!(!answer.to_lowercase().contains("live"));
    assert!(answer.contains("2024-01-01"));
    assert!(answer.contains("WIB"));
    assert!(answer.contains("123.00"));
    assert!(answer.contains(crate::i18n::t("I could not confirm a current value.")));
}

#[test]
fn missing_or_future_quote_times_and_another_symbol_cannot_supply_current_prices() {
    for meta in [
        r#"{"symbol":"^JKSE","regularMarketPrice":123.0}"#,
        r#"{"symbol":"^JKSE","regularMarketPrice":123.0,"regularMarketTime":4102444800}"#,
        r#"{"symbol":"OTHER","regularMarketPrice":123.0,"regularMarketTime":1704067200}"#,
    ] {
        assert_eq!(
            verify_using(
                "IHSG sekarang",
                move |url| {
                    page(
                        url,
                        &format!(r#"{{"chart":{{"result":[{{"meta":{meta}}}]}}}}"#),
                    )
                },
                false
            ),
            Err(Issue::Unreadable)
        );
    }
}

#[test]
fn a_price_uses_only_available_issuer_fields() {
    let answer = verify_using("harga IHSG", |url| page(url,
        r#"{"chart":{"result":[{"meta":{"symbol":"^JKSE","currency":"IDR","regularMarketPrice":5156.447,"regularMarketTime":1704067200,"regularMarketChangePercent":1.88}}]}}"#
    ), true).unwrap();
    assert!(answer.contains("5156.45 IDR"));
    assert!(answer.contains("+1.88%"));
    assert!(!answer.contains("]("));
}

#[test]
fn blocked_empty_unrelated_and_offline_are_distinct() {
    let question = "Cari di web pendaftaran Festival Bunga";
    assert_eq!(
        verify_using(question, |_| Err(Issue::Offline), false),
        Err(Issue::Offline)
    );
    assert_eq!(
        verify_using(question, |url| page(url, "<html></html>"), false),
        Err(Issue::Empty)
    );
    for (body, expected) in [
        (
            "<title>Festival Bunga</title><p>Sign in to continue</p>",
            Issue::Locked,
        ),
        (
            "<title>Festival Bunga</title><p>Parkir tersedia.</p>",
            Issue::Irrelevant,
        ),
        (
            "<p>Pendaftaran lomba lari di kota lama.</p>",
            Issue::Irrelevant,
        ),
    ] {
        let answer = verify_using(
            question,
            move |url| {
                if url.path() == "/acara" {
                    page(url, body)
                } else {
                    page(url, &results(&["festival.example"]))
                }
            },
            false,
        );
        assert_eq!(answer, Err(expected), "{body}");
    }
}

#[test]
fn a_comparison_requires_separate_evidence_per_period() {
    let answer = verify_using("Bandingkan panen kopi 2024 dan 2025", |url| {
        if url.path() == "/acara" {
            page(url, "<main><p>Panen kopi 2024 sebesar 120 ton.</p><p>Panen kopi 2025 sebesar 125 ton.</p></main>")
        } else { page(url, &results(&["harvest.example"])) }
    }, false).unwrap();
    assert!(answer.contains("2024 sebesar 120 ton"), "{answer}");
    assert!(answer.contains("2025 sebesar 125 ton"));
    assert_eq!(answer.matches("](https://harvest.example").count(), 2);
    assert!(!answer.contains(crate::i18n::t(
        "The sources disagree. I could not confirm which value applies."
    )));
}

#[test]
#[ignore = "uses the public network"]
fn public_search_in_indonesian() {
    let answer = verified("Cari di web harga IHSG sekarang").expect("public quote");
    println!("{answer}");
    assert!(answer.contains("WIB"));
}

#[test]
#[ignore = "uses the public network"]
fn public_search_in_english() {
    let answer = verified_plain("Search the web for IANA example domains").expect("public search");
    println!("{answer}");
    assert!(answer.contains("https://"));
}

const GOLD: &str = "<title>Harga emas</title><p>Harga emas Antam Rp 2.650.000 per gram.</p>";

/// A search page with one result, whose article is `GOLD`.
fn gold(url: Url) -> Result<(Url, String), Issue> {
    if url.path() == "/acara" {
        return page(url, GOLD);
    }
    page(url, &results(&["emas.example"]))
}

#[test]
fn a_model_that_misses_the_answer_gets_one_more_search_with_its_own_words() {
    let steps = Mutex::new(Vec::new());
    let replies = Mutex::new(vec!["Rp 2.650.000 [1].", "SEARCH: harga emas antam hari ini"]);
    let answer = written_using(
        "harga emas batangan",
        gold,
        &|step| steps.lock().unwrap().push(step),
        &|system, prompt| {
            assert!(prompt.contains("Question: harga emas batangan") && !system.is_empty());
            let text = replies.lock().unwrap().pop().expect("two requests at most").to_owned();
            Ok(Answer { tokens: Some(100), ..Answer::plain(text) })
        },
    )
    .unwrap();
    assert!(answer.text.starts_with("Rp 2.650.000"), "{}", answer.text);
    assert_eq!(answer.tokens, Some(200), "both requests count");
    let searched: Vec<_> = steps
        .into_inner()
        .unwrap()
        .into_iter()
        .filter_map(|step| if let Step::Searching(words) = step { Some(words) } else { None })
        .collect();
    assert_eq!(searched, ["harga emas batangan", "harga emas antam hari ini"]);
}

#[test]
fn a_model_that_finds_nothing_or_fails_never_leaves_an_empty_answer() {
    let ask = |reply: Result<&'static str, &'static str>| {
        written_using("harga emas antam", gold, &|_| {}, &move |_, _| {
            reply.map(|text| Answer::plain(text.to_owned())).map_err(str::to_owned)
        })
        .unwrap()
        .text
    };
    for reply in ["NO ANSWER", "", "SEARCH: https://evil.example/"] {
        let text = ask(Ok(reply));
        assert!(text.contains("emas.example") && !text.contains("NO ANSWER"), "{text}");
        assert!(!text.contains("evil.example"), "{text}");
    }
    let text = ask(Err("The provider took too long to respond. Try again in a moment."));
    assert!(text.contains("“Harga emas Antam Rp 2.650.000 per gram.”"), "{text}");
    assert!(text.contains(crate::i18n::t("This is what the pages say:")), "{text}");
}

/// The accuracy record: what every question finds without a model, and the pages a model
/// would read. Set VESTRA_PUBLIC_NETWORK=1, and VESTRA_WEB_RECORD to the file that receives it.
#[test]
#[ignore = "uses the public network"]
fn twenty_public_questions() {
    let file = std::env::var("VESTRA_WEB_RECORD").unwrap();
    let list = std::env::var("VESTRA_WEB_QUESTIONS").map(|path| std::fs::read_to_string(path).unwrap());
    let list = list.unwrap_or_else(|_| include_str!("assistant_web/questions.txt").to_owned());
    let asked: Vec<_> = list
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split_once('\t').unwrap())
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let records = Mutex::new(std::collections::BTreeMap::new());
    // Two at a time. More would make search pages refuse, which one person never sees.
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((kind, question)) = asked.get(at) else {
                        break;
                    };
                    let record = record(at + 1, kind, question);
                    records.lock().unwrap().insert(at, record);
                }
            });
        }
    });
    let all: Vec<_> = records.into_inner().unwrap().into_values().collect();
    assert_eq!(all.len(), asked.len());
    std::fs::write(file, all.concat()).unwrap();
}

fn record(number: usize, kind: &str, question: &str) -> String {
    let route = match need(question) {
        Need::Web => "searches",
        Need::Unsure => "asks first",
        Need::No => "no search",
    };
    let started = std::time::Instant::now();
    // Searching twice makes search pages refuse, so the quotes are only measured on request.
    let answer = match std::env::var_os("VESTRA_WEB_QUOTES") {
        Some(_) => verified(question).unwrap_or_else(|error| format!("ERROR {error}")),
        None => String::new(),
    };
    let took = started.elapsed().as_secs();
    let read = super::bot_web::gather(question, &|| false);
    let read = read.map_or_else(|error| format!("ERROR {error}"), |found| found.prompt());
    format!(
        "## {number}. {question} ({kind})\nroute: {route} · {took} s\n\n{answer}\n\n<<< pages\n{read}\n>>>\n\n"
    )
}

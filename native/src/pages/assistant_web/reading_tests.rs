use super::super::paper;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn hit(url: &str, title: &str) -> Hit {
    let url = Url::parse(url).unwrap();
    Hit {
        site: url.domain().unwrap().trim_start_matches("www.").to_owned(),
        title: title.to_owned(),
        snippet: String::new(),
        url,
    }
}

fn listed(sites: &[&str]) -> String {
    let block = |site: &&str| {
        format!(r#"<div class="result"><a class="result__a" href="https://{site}/a">Harga emas</a></div>"#)
    };
    sites.iter().map(block).collect()
}

fn searched(url: &Url) -> bool {
    url.query_pairs().any(|(key, _)| key == "q")
}

fn reader(work: impl Fn(Url) -> Body + Send + Sync + 'static) -> Reader {
    Arc::new(work)
}

#[test]
fn one_publisher_counts_once_whatever_its_address() {
    for (host, owner) in [
        ("www.bi.go.id", "bi.go.id"),
        ("news.detik.com", "detik.com"),
        ("a.b.co.uk", "b.co.uk"),
        ("example.com", "example.com"),
    ] {
        assert_eq!(site(host), owner);
    }
    let hits = vec![
        hit("https://news.detik.com/1", "harga emas"),
        hit("https://finance.detik.com/2", "harga emas"),
        hit("https://www.youtube.com/watch", "harga emas"),
        hit("https://logammulia.com/3", "harga emas"),
    ];
    let sites: Vec<_> = order(hits, "harga emas").into_iter().map(|hit| hit.site).collect();
    assert_eq!(sites, ["news.detik.com", "logammulia.com"]);
}

#[test]
fn a_public_office_and_a_fresh_page_come_first() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let line = &["Kurs dolar rupiah ditutup di 16.200."][..];
    let papers = || {
        vec![
            (0, paper("https://old.example/a", "Kurs dolar rupiah", Some("2023-01-05"), line)),
            (1, paper("https://new.example/a", "Kurs dolar rupiah", Some("2026-12-24"), line)),
            (2, paper("https://www.bi.go.id/kurs", "Kurs dolar rupiah", None, line)),
            (3, paper("https://other.example/a", "Resep kopi", None, &["Seduh kopi dengan air panas."])),
        ]
    };
    let first = |question| {
        let kept = choose(papers(), question, today);
        assert!(kept.iter().all(|paper| paper.url.domain() != Some("other.example")));
        kept[0].url.domain().unwrap().to_owned()
    };
    assert_eq!(first("kurs dolar rupiah hari ini"), "new.example");
    assert_eq!(first("arti dolar rupiah"), "www.bi.go.id");
}

#[test]
fn a_search_page_that_refuses_hands_over_to_the_next_one() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let read = reader(move |url| {
        if searched(&url) {
            let host = url.domain().unwrap().to_owned();
            seen.lock().unwrap().push(host.clone());
            return match host.as_str() {
                "html.duckduckgo.com" => Err(Issue::Locked),
                _ => Ok((url, listed(&["toko.example"]))),
            };
        }
        Ok((url, "<title>Harga emas</title><p>Harga emas Rp 2.650.000 per gram.</p>".to_owned()))
    });
    let steps = Mutex::new(Vec::new());
    let papers = collect("harga emas", &read, &|| false, &|step| steps.lock().unwrap().push(step)).unwrap();
    assert_eq!(papers.len(), 1);
    assert_eq!(*asked.lock().unwrap(), ["html.duckduckgo.com", "search.brave.com"]);
    assert_eq!(
        steps.into_inner().unwrap(),
        [Step::Searching("harga emas".into()), Step::Reading(vec!["toko.example".into()])]
    );
}

#[test]
fn every_way_a_search_can_fail_has_its_own_name() {
    let run = |read: Reader| collect("harga emas", &read, &|| false, &|_| {}).err();
    assert_eq!(run(reader(|_| Err(Issue::Locked))), Some(Issue::Refused));
    assert_eq!(run(reader(|_| Err(Issue::Offline))), Some(Issue::Offline));
    assert_eq!(run(reader(|url| Ok((url, "<p>Tidak ada hasil.</p>".into())))), Some(Issue::Empty));
    let unrelated = reader(|url| {
        let body = if searched(&url) { listed(&["a.example"]) } else { "<p>Resep kopi susu gula aren.</p>".into() };
        Ok((url, body))
    });
    assert_eq!(run(unrelated), Some(Issue::Irrelevant));
}

#[test]
fn links_in_a_request_are_opened_without_a_search() {
    let count = Arc::new(AtomicUsize::new(0));
    let opened = count.clone();
    let read = reader(move |url| {
        assert!(!searched(&url));
        opened.fetch_add(1, Ordering::Relaxed);
        Ok((url, "<title>Berita</title><p>Isi halaman yang ditautkan.</p>".into()))
    });
    let papers = collect("ringkas https://a.example/1 https://b.example/2", &read, &|| false, &|_| {}).unwrap();
    assert_eq!((papers.len(), count.load(Ordering::Relaxed)), (2, 2));
}

#[test]
fn a_slow_page_does_not_hold_the_answer_and_stop_ends_at_once() {
    let read = reader(|url| {
        if searched(&url) {
            return Ok((url, listed(&["a.example", "b.example", "c.example", "slow.example"])));
        }
        if url.domain() == Some("slow.example") {
            std::thread::sleep(Duration::from_secs(20));
        }
        Ok((url, "<title>Harga emas</title><p>Harga emas Rp 2.650.000 per gram.</p>".into()))
    });
    let started = Instant::now();
    assert_eq!(collect("harga emas", &read, &|| false, &|_| {}).unwrap().len(), 3);
    assert!(started.elapsed() < Duration::from_secs(12));

    let started = Instant::now();
    let stopped = || started.elapsed() > Duration::from_millis(200);
    let slow = reader(|_| {
        std::thread::sleep(Duration::from_secs(20));
        Err(Issue::Offline)
    });
    assert_eq!(collect("harga emas", &slow, &stopped, &|_| {}).err(), Some(Issue::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(2));
}

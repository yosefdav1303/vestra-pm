use super::*;
use std::sync::Arc;

fn job(number: &str) -> String {
    format!(
        r#"<script type="application/ld+json">{{"@type":"JobPosting","title":"Treasury Analyst {number}","identifier":"{number}","hiringOrganization":"Bank Contoh","description":"OPICS"}}</script><h1>x</h1>"#
    )
}

type Asked = Arc<Mutex<Vec<String>>>;

fn site(pages: Vec<(&'static str, Result<String, Issue>)>) -> (Reader, Asked) {
    let asked: Asked = Arc::default();
    let seen = asked.clone();
    let read: Reader = Arc::new(move |url: Url| {
        seen.lock().unwrap().push(url.to_string());
        let page = pages.iter().find(|(address, _)| *address == url.as_str());
        match page {
            Some((_, page)) => page.clone().map(|body| (url, body)),
            None => Err(Issue::Status(404)),
        }
    });
    (read, asked)
}

fn run(plan: &Plan, pages: Vec<(&'static str, Result<String, Issue>)>, search: Result<String, Issue>) -> (Haul, Vec<String>) {
    let (read, asked) = site(pages);
    let search: Reader = Arc::new(move |url| search.clone().map(|body| (url, body)));
    let haul = walk(plan, search, read, Duration::ZERO, &AtomicBool::new(false));
    let asked = asked.lock().unwrap().clone();
    (haul, asked)
}

fn plan() -> Plan {
    Plan { searches: vec!["lowongan IT Treasury Indonesia".into()], words: vec!["treasury".into()], ..Plan::default() }
}

fn found(list: &[(&str, &str)]) -> Result<String, Issue> {
    Ok(list.iter().map(|(url, title)| format!(r#"<div class="result"><a class="result__a" href="{url}">{title}</a></div>"#)).collect())
}

#[test]
fn the_rules_of_a_site_are_followed() {
    let rules = Rules::read("User-agent: *\nDisallow: /search\nAllow: /search/jobs\nCrawl-delay: 5\n\nUser-agent: OtherBot\nDisallow: /");
    let at = |path: &str| Url::parse(&format!("https://a.example{path}")).unwrap();
    assert!(rules.allow(&at("/job/1")) && !rules.allow(&at("/search?q=x")) && rules.allow(&at("/search/jobs/1")));
    assert_eq!(rules.pause, Duration::from_secs(5));
    let own = Rules::read("User-agent: Googlebot\nUser-agent: VestraBot\nDisallow: /*.pdf$\nDisallow: /private*/x\n\nUser-agent: *\nDisallow: /");
    assert!(own.allow(&at("/job/1")) && !own.allow(&at("/a/b.pdf")) && own.allow(&at("/a.pdf?x")) && !own.allow(&at("/private-1/x")));
    assert!(Rules::read("").allow(&at("/")) && Rules::read("User-agent: *\nDisallow:").allow(&at("/x")));
    assert!(!Rules::read("User-agent: *\nDisallow: /").allow(&at("/x")));
}

#[test]
fn search_pages_a_list_and_the_users_links_lead_to_openings_once() {
    let plan = Plan {
        given: vec!["https://karier.bankcontoh.example/jobs".into()],
        known: vec!["https://karier.bankcontoh.example/jobs/1".into()],
        skip: vec!["https://portal.example/skip".into()],
        ..plan()
    };
    let list = r#"<a href="/jobs/1">Treasury 1</a><a href="/jobs/2">Treasury 2</a><a href="/jobs/3">Driver</a>"#;
    let (haul, asked) = run(
        &plan,
        vec![
            ("https://karier.bankcontoh.example/jobs", Ok(list.into())),
            ("https://karier.bankcontoh.example/jobs/1", Ok(job("BA-1"))),
            ("https://karier.bankcontoh.example/jobs/2", Ok(job("BA-2"))),
            ("https://portal.example/9", Ok(job("BA-9"))),
        ],
        found(&[
            ("https://portal.example/9?utm_source=a", "Treasury 9"),
            ("https://portal.example/skip", "Treasury old"),
            ("https://portal.example/news", "Resep kopi"),
        ]),
    );
    assert_eq!(asked.iter().filter(|url| url.ends_with("/robots.txt")).count(), 2, "{asked:?}");
    assert_eq!(asked.len(), 6, "{asked:?}");
    let mut jobs: Vec<String> = haul.checks.iter().filter_map(|check| check.seen.as_ref().ok()).map(|job| job.ids[0].clone()).collect();
    jobs.sort();
    // The address with its counting part is not on the fake portal, so nothing is made up for it.
    assert_eq!(jobs, ["BA-1", "BA-2"]);
    assert!(haul.left.is_empty() && !haul.offline);
}

#[test]
fn a_site_that_forbids_turns_away_or_falls_silent_is_left_alone_and_named() {
    let known = ["https://no.example/1", "https://locked.example/1", "https://locked.example/2", "https://down.example/1", "https://slow.example/1"];
    let plan = Plan { known: known.iter().map(|url| (*url).to_owned()).collect(), ..Plan::default() };
    let (haul, asked) = run(
        &plan,
        vec![
            ("https://no.example/robots.txt", Ok("User-agent: *\nDisallow: /".into())),
            ("https://locked.example/1", Err(Issue::Status(403))),
            ("https://down.example/robots.txt", Err(Issue::Status(503))),
            ("https://slow.example/1", Err(Issue::Offline)),
        ],
        Err(Issue::Offline),
    );
    assert!(!asked.iter().any(|url| ["https://no.example/1", "https://locked.example/2", "https://down.example/1"].contains(&url.as_str())), "{asked:?}");
    let why = |url: &str| haul.checks.iter().find(|check| check.url == url).unwrap().seen.clone().unwrap_err();
    assert_eq!(known.map(why), [Why::Refused, Why::Refused, Why::Refused, Why::Silent, Why::Silent]);
    let sources: Vec<_> = haul.sources.iter().map(|source| (source.host.as_str(), source.read, source.why.as_deref())).collect();
    assert_eq!(sources, [("down.example", 0, Some("silent")), ("locked.example", 0, Some("refused")), ("no.example", 0, Some("refused")), ("slow.example", 0, Some("silent"))]);
}

#[test]
fn a_search_without_an_answer_is_kept_for_later() {
    let (haul, _) = run(&plan(), Vec::new(), Err(Issue::Offline));
    assert_eq!(haul.left, plan().searches);
    assert!(haul.offline);
    let (haul, _) = run(&plan(), Vec::new(), Ok("<p>No results</p>".into()));
    assert!(haul.left.is_empty() && !haul.offline, "nothing found is an answer too");
}

#[test]
fn stopping_ends_a_look_before_its_next_page() {
    let (read, asked) = site(Vec::new());
    let known = (0..9).map(|n| format!("https://a.example/{n}")).collect();
    let haul = walk(&Plan { known, ..plan() }, read.clone(), read, Duration::from_secs(9), &AtomicBool::new(true));
    assert!(haul.checks.is_empty() && asked.lock().unwrap().len() <= 1);
}

#[test]
fn many_known_jobs_of_one_site_leave_room_for_a_new_one() {
    let known: Vec<String> = (0..20).map(|n| format!("https://portal.example/job/{n}")).collect();
    let plan = Plan { known, ..plan() };
    let (haul, asked) = run(&plan, vec![("https://portal.example/new", Ok(job("BA-99")))], found(&[("https://portal.example/new", "Treasury new")]));
    assert!(haul.checks.iter().any(|check| check.seen.as_ref().is_ok_and(|job| job.ids == ["BA-99"])));
    assert_eq!(asked.len(), 1 + EACH + 1, "the rules, a part of the known jobs, and the new one");
}

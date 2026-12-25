//! Finds pages and reads several of them at the same time, then keeps the ones that fit best.

use super::evidence::{said, subjects};
use super::intent::{CURRENT_WORDS, mentions};
use super::text::{self, Text};
use super::{Issue, network};
use crate::pages::bot_work::Step;
use chrono::{Local, NaiveDate};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use url::Url;

pub(super) type Body = Result<(Url, String), Issue>;
/// Fetches one page. It runs on several threads, and a slow one is left behind.
pub(super) type Reader = Arc<dyn Fn(Url) -> Body + Send + Sync>;

/// A page that was read.
pub(super) struct Paper {
    pub url: Url,
    pub text: Text,
}

/// How long everything may take, from the first search to the last page.
const TOTAL: Duration = Duration::from_secs(13);
/// After this, enough pages are better than all pages.
const ENOUGH: Duration = Duration::from_secs(7);
const TICK: Duration = Duration::from_millis(40);
/// When the next search page is asked although the last one has not answered.
const PATIENCE: Duration = Duration::from_millis(2500);
const OPENED: usize = 8;
const KEPT: usize = 5;

/// What is asked for, not what it is about.
const KINDS: &[&str] = &[
    "news", "berita", "harga", "price", "cuaca", "weather", "version", "versi", "time", "jadwal",
    "schedule",
];

pub(super) struct Hit {
    pub url: Url,
    pub site: String,
    pub title: String,
    pub snippet: String,
}

/// The part of a host that one publisher owns: "bi.go.id", "example.com".
pub(super) fn site(host: &str) -> String {
    let labels: Vec<_> = host.trim_end_matches('.').split('.').collect();
    let country = labels.last().is_some_and(|last| last.len() == 2);
    let second = labels.len().checked_sub(2).map(|at| labels[at]);
    let shared = country && second.is_some_and(|s| s.len() <= 3 && !matches!(s, "bi" | "bca" | "bri"));
    let take = if shared { 3 } else { 2 };
    labels[labels.len().saturating_sub(take)..].join(".")
}

pub(super) fn current(question: &str) -> bool {
    let text = question.to_lowercase();
    mentions(&text, CURRENT_WORDS)
        || mentions(
            &text,
            &["kurs", "cuaca", "weather", "berita", "news", "harga", "price", "ceo", "next"],
        )
}

fn publisher(host: &str, terms: &[&str]) -> bool {
    let labels: Vec<_> = host.split('.').collect();
    terms.iter().any(|term| term.len() >= 3 && labels.contains(term))
        || terms
            .windows(2)
            .any(|pair| labels.contains(&format!("{}{}", pair[0], pair[1]).as_str()))
}

/// Public offices, schools and the publisher itself know their own facts first.
fn standing(host: &str, terms: &[&str]) -> i32 {
    let labels: Vec<_> = host.split('.').collect();
    let mut points = 0;
    if publisher(host, terms) {
        points += 4;
    }
    if labels.iter().any(|label| matches!(*label, "go" | "gov" | "edu" | "ac" | "int" | "mil")) {
        points += 3;
    }
    if host.ends_with("wikipedia.org") {
        points += 2;
    }
    // These need an account or a script before they show any text.
    if [
        "youtube.com", "facebook.com", "instagram.com", "tiktok.com", "x.com", "twitter.com",
        "pinterest.com", "scribd.com", "quora.com", "linkedin.com", "threads.net",
        "threads.com", "brainly.co.id", "reddit.com",
    ]
    .iter()
    .any(|name| site(host) == *name)
    {
        points -= 20;
    }
    points
}

fn freshness(date: Option<&str>, today: NaiveDate) -> i32 {
    let age = date
        .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
        .map(|date| (today - date).num_days());
    match age {
        // Nobody published it tomorrow, so the date is wrong.
        Some(..=-2) => 0,
        Some(..=2) => 6,
        Some(..=31) => 4,
        Some(..=200) => 1,
        Some(..=500) => -2,
        Some(_) => -6,
        None => 0,
    }
}

fn covered(terms: &[&str], text: &str) -> i32 {
    if terms.is_empty() {
        return 10;
    }
    let held = terms.iter().filter(|term| said(text, term)).count();
    (held * 10 / terms.len()) as i32
}

/// Whether another page of this publisher fits. One page speaks for a publisher, but the
/// articles of an encyclopedia are about different things.
fn room<'a>(held: impl Iterator<Item = &'a str>, host: &str) -> bool {
    let most = if host.ends_with("wikipedia.org") { 3 } else { 1 };
    held.filter(|other| site(other) == site(host)).count() < most
}

/// The results in the order they are worth opening, one page for each publisher.
pub(super) fn order(hits: Vec<Hit>, question: &str) -> Vec<Hit> {
    let terms = subjects(question);
    let mut scored: Vec<_> = hits
        .into_iter()
        .enumerate()
        .map(|(at, hit)| {
            let shown = format!("{} {}", hit.title, hit.snippet).to_lowercase();
            let points = standing(&hit.site, &terms) + covered(&terms, &shown) / 3 - at as i32;
            (points, hit)
        })
        .collect();
    scored.sort_by_key(|(points, _)| -points);
    let mut kept: Vec<Hit> = Vec::new();
    for (points, hit) in scored {
        if points > -12 && room(kept.iter().map(|held| held.site.as_str()), &hit.site) {
            kept.push(hit);
        }
    }
    kept.truncate(OPENED);
    kept
}

/// Asks the search pages one after another and moves on when one refuses or stays silent.
fn search(
    terms: &str,
    read: &Reader,
    cancelled: &dyn Fn() -> bool,
    until: Instant,
) -> Result<Vec<Hit>, Issue> {
    let (tell, told) = channel();
    let mut waiting = network::search_pages(terms).into_iter();
    let mut open = 0;
    let mut asked = Instant::now();
    let mut problems = Vec::new();
    let mut next = true;
    let lower = terms.to_lowercase();
    let about = subjects(&lower);
    let fits = |hits: &[Hit]| {
        hits.iter().any(|hit| {
            let shown = format!("{} {} {}", hit.title, hit.snippet, hit.url).to_lowercase();
            // "News about OpenAI" is not any page with news.
            let named = about.iter().any(|term| !KINDS.contains(term) && said(&shown, term));
            covered(&about, &shown) >= 5 && (named || about.iter().all(|term| KINDS.contains(term)))
        })
    };
    // Results about something else, kept in case no search page does better.
    let mut stray = None;
    loop {
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        if next || asked.elapsed() > PATIENCE {
            if let Some(url) = waiting.next() {
                let (read, tell) = (read.clone(), tell.clone());
                std::thread::spawn(move || {
                    let found = read(url).and_then(|(page, body)| network::results(&page, &body));
                    tell.send(found).ok();
                });
                open += 1;
            }
            asked = Instant::now();
            next = false;
        }
        if open == 0 || Instant::now() > until {
            break;
        }
        match told.recv_timeout(TICK) {
            Ok(Ok(hits)) if fits(&hits) => return Ok(hits),
            Ok(Ok(hits)) => {
                stray.get_or_insert(hits);
                open -= 1;
                next = true;
            }
            Ok(Err(Issue::Cancelled)) => return Err(Issue::Cancelled),
            Ok(Err(issue)) => {
                problems.push(issue);
                open -= 1;
                next = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(hits) = stray {
        return Ok(hits);
    }
    Err(if problems.contains(&Issue::Locked) {
        Issue::Refused
    } else if problems.contains(&Issue::Empty) {
        Issue::Empty
    } else {
        problems.pop().unwrap_or(Issue::Offline)
    })
}

/// Takes one page apart at a time, because a large one needs many times its size in memory.
fn taken(body: &str) -> Result<Text, Issue> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    text::read(body)
}

/// Opens `links` together. Pages that fail are left out, unless none could be read.
fn open(
    links: Vec<Url>,
    read: &Reader,
    cancelled: &dyn Fn() -> bool,
    until: Instant,
) -> Result<Vec<(usize, Paper)>, Issue> {
    let (tell, told) = channel();
    let started = Instant::now();
    let mut left = links.len();
    for (at, url) in links.into_iter().enumerate() {
        let (read, tell) = (read.clone(), tell.clone());
        std::thread::spawn(move || {
            let paper = read(url).and_then(|(url, body)| Ok(Paper { text: taken(&body)?, url }));
            tell.send((at, paper)).ok();
        });
    }
    let mut papers = Vec::new();
    let mut problem = Issue::Irrelevant;
    while left > 0 {
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        let now = Instant::now();
        if now > until || papers.len() >= 3 && started.elapsed() > ENOUGH {
            break;
        }
        match told.recv_timeout(TICK) {
            Ok((at, Ok(paper))) => {
                left -= 1;
                papers.push((at, paper));
            }
            Ok((_, Err(issue))) => {
                left -= 1;
                problem = issue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if papers.is_empty() {
        return Err(problem);
    }
    papers.sort_by_key(|(at, _)| *at);
    Ok(papers)
}

/// Searches for `terms`, or opens the links inside it, and returns the best pages first.
pub(super) fn collect(
    terms: &str,
    read: &Reader,
    cancelled: &dyn Fn() -> bool,
    steps: &dyn Fn(Step),
) -> Result<Vec<Paper>, Issue> {
    let until = Instant::now() + TOTAL;
    let given: Vec<_> = terms.split_whitespace().filter_map(network::public_url).take(5).collect();
    let words = words(terms);
    let linked = !given.is_empty();
    let links = if linked {
        given
    } else {
        steps(Step::Searching(words.clone()));
        let hits = order(search(&words, read, cancelled, until)?, &words.to_lowercase());
        if hits.is_empty() {
            return Err(Issue::Empty);
        }
        steps(Step::Reading(hits.iter().map(|hit| hit.site.clone()).collect()));
        hits.into_iter().map(|hit| hit.url).collect()
    };
    if linked {
        let hosts = links.iter().filter_map(|url| url.domain().map(str::to_owned));
        steps(Step::Reading(hosts.collect()));
    }
    let papers = open(links, read, cancelled, until)?;
    if linked {
        return Ok(papers.into_iter().map(|(_, paper)| paper).collect());
    }
    let papers = choose(papers, &words.to_lowercase(), Local::now().date_naive());
    if papers.is_empty() { Err(Issue::Irrelevant) } else { Ok(papers) }
}

/// The words of a request without its links.
pub(super) fn words(terms: &str) -> String {
    let words: Vec<_> = terms.split_whitespace().filter(|word| !word.contains("://")).collect();
    words.join(" ")
}

/// Ranks what was really on the pages. Search results only promised it.
pub(super) fn choose(papers: Vec<(usize, Paper)>, question: &str, today: NaiveDate) -> Vec<Paper> {
    let terms = subjects(question);
    let recent = current(question);
    let mut scored: Vec<_> = papers
        .into_iter()
        .filter_map(|(at, paper)| {
            let host = paper.url.domain().unwrap_or_default();
            let shown = format!("{} {} {host}", paper.text.title, paper.text.lines.join(" ")).to_lowercase();
            let fit = covered(&terms, &shown);
            if fit < 5 {
                return None;
            }
            let mut points = fit * 2 + standing(host, &terms) - at as i32;
            if recent {
                points += freshness(paper.text.date(), today);
            }
            Some((points, paper))
        })
        .collect();
    scored.sort_by_key(|(points, _)| -points);
    let mut kept: Vec<Paper> = Vec::new();
    for (_, paper) in scored {
        let host = paper.url.domain().unwrap_or_default();
        // A redirect can lead two results to one publisher or to one page.
        if !kept.iter().any(|held| held.url == paper.url)
            && room(kept.iter().map(|held| held.url.domain().unwrap_or_default()), host)
        {
            kept.push(paper);
        }
    }
    kept.truncate(KEPT);
    kept
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;

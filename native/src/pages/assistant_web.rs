//! Search pages supply links. Only the publisher's page or dated data can supply an answer.
//! With a model the answer is written from those pages, without one it is quoted from them.

use super::bot_web::{Found, Page};
use super::bot_work::Step;
use crate::i18n::t;
use chrono::{DateTime, Local, Utc};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use url::Url;

#[path = "assistant_web/answer.rs"]
mod answer;
#[path = "assistant_web/evidence.rs"]
mod evidence;
#[path = "assistant_web/intent.rs"]
mod intent;
#[path = "assistant_web/listing.rs"]
mod listing;
#[path = "assistant_web/network.rs"]
mod network;
#[path = "assistant_web/reading.rs"]
mod reading;
#[path = "assistant_web/scan.rs"]
pub(super) mod scan;
#[path = "assistant_web/text.rs"]
mod text;
#[path = "assistant_web/watch.rs"]
mod watch;
pub(super) use answer::{requested, stands, vetted};
pub(super) use intent::{
    Need, alone, beside, common, drive_path, folder_named, followup, holds, inner, left_out, local_only, names_opening, need, on_device, plain_fact, public_half, query,
    reads, says_what, secret, seeks_opening, sensitive, spelled, wants, wants_current, without, without_private,
};
#[cfg(test)]
use reading::Body;
use reading::{Haul, Paper, Reader};
#[cfg(test)]
pub(super) use watch::observe_deadline;
pub use watch::{deadline, watch_url};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Issue {
    Offline,
    Locked,
    /// Every search page turned the request away.
    Refused,
    Unreadable,
    Empty,
    Irrelevant,
    Private,
    Cancelled,
    /// The number a site gave instead of its page. `known` puts it into words.
    Status(u16),
}

impl Issue {
    fn known(self) -> Self {
        match self {
            Self::Status(401 | 403 | 407 | 429 | 451) => Self::Locked,
            Self::Status(_) => Self::Unreadable,
            other => other,
        }
    }

    fn message(self) -> &'static str {
        match self.known() {
            Self::Status(_) => unreachable!(),
            Self::Offline => t("Could not reach the source. Check your connection and try again."),
            Self::Locked => t("The source restricted access. Try another public link."),
            Self::Refused => {
                t("The search pages turned the request away. Wait a minute, then try again.")
            }
            Self::Unreadable => t("Could not read the source. Try another public link."),
            Self::Empty => t("No web results found. Try different terms or provide a public link."),
            Self::Irrelevant => {
                t("The pages did not confirm this. Try a more specific question or a public link.")
            }
            Self::Private => t("Use only public terms or a public link. Nothing was sent."),
            Self::Cancelled => t("Search stopped."),
        }
    }
}

/// Says which addresses the user gave could not be read, above an answer from other pages.
fn unread(closed: &[(String, Issue)]) -> String {
    let line = |(host, issue): &(String, Issue)| {
        let words = match issue {
            Issue::Offline => t("{0} did not respond, so this comes from other public pages. What the site itself says is not verified."),
            Issue::Locked => t("{0} restricted access, so this comes from other public pages. What the site itself says is not verified."),
            _ => t("{0} could not be read, so this comes from other public pages. What the site itself says is not verified."),
        };
        format!("{}\n\n", words.replace("{0}", host))
    };
    closed.iter().map(line).collect()
}

/// How long one page may take, with every address it leads to.
const PAGE: Duration = Duration::from_secs(9);

/// Marks a search as over, so pages that are still loading end by themselves.
#[derive(Default)]
struct Open(Arc<AtomicBool>);

impl Open {
    fn reader(&self) -> Reader {
        #[cfg(test)]
        if let Some(read) = SERVED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return read;
        }
        let (agent, over) = (network::agent(), self.0.clone());
        Arc::new(move |url| {
            let over = || over.load(Ordering::Relaxed);
            network::fetch(&agent, url, Instant::now() + PAGE, &over).map_err(Issue::known)
        })
    }

    /// Reads pages under Vestra's own name, and passes on the number a site answers with.
    fn robot(&self) -> Reader {
        #[cfg(test)]
        if let Some(read) = SERVED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return read;
        }
        let (agent, over) = (network::agent_as(network::NAME), self.0.clone());
        Arc::new(move |url| {
            let over = || over.load(Ordering::Relaxed);
            network::fetch(&agent, url, Instant::now() + PAGE, &over)
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
pub fn verified(question: &str) -> Result<String, String> {
    verified_with(question, || false)
}

#[cfg(test)]
pub fn verified_with(question: &str, cancelled: impl Fn() -> bool) -> Result<String, String> {
    run(question, &cancelled, false)
}

pub fn verified_plain(question: &str) -> Result<String, String> {
    run(question, &|| false, true)
}

fn run(question: &str, cancelled: &dyn Fn() -> bool, plain: bool) -> Result<String, String> {
    let open = Open::default();
    allowed(question)
        .and_then(|terms| quotes(&terms, &open.reader(), cancelled, &|_| {}, plain))
        .map_err(|issue| issue.message().to_owned())
}

/// The words of a request, when they may leave this device without asking.
fn allowed(question: &str) -> Result<String, Issue> {
    let terms = query(question);
    if fits(&terms) && !local_only(question) && !sensitive(question) {
        Ok(terms)
    } else {
        Err(Issue::Private)
    }
}

fn fits(terms: &str) -> bool {
    !terms.is_empty() && terms.len() <= 400
}

/// How many letters of one page a model reads. Five pages stay near 5,000 tokens.
const SHARE: usize = 3600;

fn pages(terms: &str, papers: &[Paper], share: usize) -> Vec<Page> {
    let words = reading::words(terms).to_lowercase();
    let subjects = evidence::subjects(&words);
    let page = |paper: &Paper| Page {
        title: paper.text.title.replace('[', "(").replace(']', ")"),
        url: paper.url.to_string(),
        published: paper.text.date().map(str::to_owned),
        text: text::focus(&paper.text, &subjects, share),
        known: false,
    };
    papers.iter().map(page).collect()
}

/// The words of one search as they leave this device. `None` when they hold a secret.
fn searchable(words: &str) -> Option<String> {
    let terms = Some(query(words)).filter(|terms| !terms.is_empty()).unwrap_or_else(|| words.trim().to_owned());
    (fits(&terms) && !local_only(&terms) && !secret(&terms)).then_some(terms)
}

/// Pages kept from each search, and letters of each page, when a request needs several searches.
const FEW: usize = 3;
const SMALL: usize = 2400;

/// The public pages read for one request. A page keeps its number over every search.
#[derive(Default)]
pub(super) struct Shelf {
    papers: Vec<Paper>,
    found: Found,
    /// Addresses the user gave that could not be read.
    closed: Vec<(String, Issue)>,
}

impl Shelf {
    pub fn is_empty(&self) -> bool {
        self.papers.is_empty()
    }

    /// Reads the best pages for every search at the same time, so call it from a worker
    /// thread. Gives back the searches that brought nothing, with the reason. `typed` is what the
    /// user wrote, which tells their addresses from those of the model.
    pub fn fill(&mut self, searches: &[String], typed: &str, stopped: &AtomicBool, steps: &Sender<Step>) -> Vec<(String, String)> {
        let open = Open::default();
        let read = open.reader();
        let look = |words: &str| {
            let terms = searchable(words).ok_or(Issue::Private)?;
            let tell = |step| drop(steps.send(step));
            let haul = if market(&terms) {
                Haul { papers: vec![index(&read, &tell)?], ..Haul::default() }
            } else {
                reading::collect(&terms, typed, &read, &|| stopped.load(Ordering::Relaxed), &tell)?
            };
            Ok((terms, haul))
        };
        let found: Vec<Result<(String, Haul), Issue>> = std::thread::scope(|scope| {
            let hands: Vec<_> = searches.iter().map(|words| scope.spawn(|| look(words))).collect();
            hands.into_iter().map(|hand| hand.join().unwrap_or(Err(Issue::Unreadable))).collect()
        });
        let (most, share) = if searches.len() > 1 { (FEW, SMALL) } else { (usize::MAX, SHARE) };
        let mut missed = Vec::new();
        for (words, found) in searches.iter().zip(found) {
            let (terms, Haul { mut papers, closed }) = match found {
                Ok(found) => found,
                Err(issue) => {
                    missed.push((words.clone(), issue.message().to_owned()));
                    continue;
                }
            };
            for shut in closed {
                if !self.closed.iter().any(|(host, _)| *host == shut.0) {
                    self.closed.push(shut);
                }
            }
            papers.retain(|paper| !self.papers.iter().any(|held| held.url == paper.url));
            papers.truncate(most);
            self.found.pages.extend(pages(&terms, &papers, share));
            self.papers.extend(papers);
        }
        missed
    }

    /// Every page that was read, as numbered data with how to work with them.
    pub fn prompt(&self) -> String {
        self.with(&self.found.prompt())
    }

    /// The same for the model, which gets only the start of a page another bot told it about.
    pub fn told(&self) -> String {
        self.with(&self.found.told())
    }

    fn with(&self, pages: &str) -> String {
        let shut: String = self
            .closed
            .iter()
            .map(|(host, _)| format!("\n- {host} could not be opened. The pages below are other sources. Vestra tells the user so itself, so never write as if you read {host}."))
            .collect();
        format!("{}{shut}\n\n{pages}", answer::RULES)
    }

    /// Takes over the pages that the answer of another bot stands on. Gives back that answer
    /// with the numbers these pages have here.
    pub fn absorb(&mut self, other: Shelf, reply: &str) -> String {
        let (text, mut cited) = answer::cited(reply, &other.papers);
        if cited.is_empty() {
            cited = (1..=other.papers.len().min(FEW)).collect();
        }
        for shut in other.closed {
            if !self.closed.iter().any(|(host, _)| *host == shut.0) {
                self.closed.push(shut);
            }
        }
        let mut places = std::collections::HashMap::new();
        for (at, (paper, page)) in other.papers.into_iter().zip(other.found.pages).enumerate() {
            if !cited.contains(&(at + 1)) {
                continue;
            }
            let held = self.papers.iter().position(|held| held.url == paper.url);
            let place = held.unwrap_or_else(|| {
                self.papers.push(paper);
                self.found.pages.push(super::bot_web::Page { known: true, ..page });
                self.papers.len() - 1
            });
            places.insert(at + 1, place + 1);
        }
        answer::renumbered(&text, &|number| places.get(&number).copied())
    }

    /// The model's reply with checked page numbers, then the pages it used.
    pub fn finish(&self, reply: &str, known: &str) -> String {
        let (words, flows) = super::assistant_flow::aside(reply);
        let text = answer::finish(&words, known, &self.papers, &self.found);
        format!("{}{}", unread(&self.closed), super::assistant_flow::back(text, &flows))
    }
}

/// The exchange's own number for the stock index, as a page.
fn index(read: &Reader, steps: &dyn Fn(Step)) -> Result<Paper, Issue> {
    let url = Url::parse(INDEX).unwrap();
    steps(Step::Reading(vec!["finance.yahoo.com".to_owned()]));
    let (url, body) = read(url)?;
    let line = market_quote(url.clone(), &body, true)?;
    let text = text::Text {
        title: "IHSG".to_owned(),
        published: Some(Local::now().format("%Y-%m-%d").to_string()),
        lines: vec![line],
        ..Default::default()
    };
    Ok(Paper { url, text })
}

const INDEX: &str = "https://query1.finance.yahoo.com/v8/finance/chart/%5EJKSE";

/// What a model wrote after reading pages, with every link of its own removed.
pub(super) fn without_links(text: &str) -> String {
    answer::bare(text)
}

/// One question for the web without a model. The words were typed as a public question or
/// confirmed on the card, and nothing else leaves this device.
pub(super) struct Lookup {
    pub words: String,
    pub stopped: Arc<AtomicBool>,
    pub steps: Sender<Step>,
}

impl Lookup {
    /// The sentences that answer, each with its page.
    pub fn quotes(&self) -> Result<String, String> {
        let open = Open::default();
        let done = searchable(&self.words).ok_or(Issue::Private).and_then(|terms| {
            let stopped = || self.stopped.load(Ordering::Relaxed);
            quotes(&terms, &open.reader(), &stopped, &|step| drop(self.steps.send(step)), false)
        });
        done.map_err(|issue| issue.message().to_owned())
    }
}

fn checked() -> String {
    format!("{} · {}", t("Checked"), super::date_picker::stamp(Local::now()))
}

fn quoted(terms: &str, papers: &[Paper], plain: bool) -> Result<String, Issue> {
    let words = reading::words(terms);
    match evidence::report(&words, papers, plain) {
        // "Ringkas https://..." names a page and nothing to look for in it.
        Err(Issue::Irrelevant) if words != terms || terms.split_whitespace().any(|word| intent::typed_site(word).is_some()) => {
            evidence::gist(papers, plain)
        }
        report => report,
    }
}

/// The sentences that answer, each with its page.
fn quotes(
    terms: &str,
    read: &Reader,
    cancelled: &dyn Fn() -> bool,
    steps: &dyn Fn(Step),
    plain: bool,
) -> Result<String, Issue> {
    let mut note = String::new();
    let answer = if market(terms) {
        let url = Url::parse(INDEX).unwrap();
        steps(Step::Reading(vec!["finance.yahoo.com".to_owned()]));
        let (url, body) = read(url)?;
        market_quote(url, &body, plain)?
    } else {
        let haul = reading::collect(terms, terms, read, cancelled, steps)?;
        note = unread(&haul.closed);
        quoted(terms, &haul.papers, plain)?
    };
    Ok(format!("{note}{answer}\n\n{}", checked()))
}

/// The index itself, which the exchange data answers with an exact time.
pub(super) fn market(terms: &str) -> bool {
    let lower = terms.to_lowercase();
    intent::mentions(&lower, &["ihsg", "idx composite", "jakarta composite"])
        && !intent::mentions(
            &lower,
            &[
                "history", "historical", "tahun", "sejarah", "berita", "news", "compare",
                "bandingkan", "why", "mengapa", "kenapa", "apa itu", "what is", "prediksi",
            ],
        )
        && !lower
            .split_whitespace()
            .any(|w| w.parse::<u16>().is_ok_and(|n| (1900..=2100).contains(&n)))
        && !lower.contains("://")
}

fn market_quote(url: Url, body: &str, plain: bool) -> Result<String, Issue> {
    let data: serde_json::Value = serde_json::from_str(body).map_err(|_| Issue::Unreadable)?;
    let meta = &data["chart"]["result"][0]["meta"];
    if meta["symbol"].as_str() != Some("^JKSE") {
        return Err(Issue::Unreadable);
    }
    let price = meta["regularMarketPrice"]
        .as_f64()
        .ok_or(Issue::Unreadable)?;
    let observed = meta["regularMarketTime"]
        .as_i64()
        .and_then(|time| DateTime::from_timestamp(time, 0))
        .filter(|time| *time <= Utc::now())
        .ok_or(Issue::Unreadable)?;
    let wib = chrono::FixedOffset::east_opt(7 * 3600).unwrap();
    let mut text = format!("IHSG · {price:.2}");
    if let Some(currency) = meta["currency"]
        .as_str()
        .filter(|s| s.len() == 3 && s.chars().all(|c| c.is_ascii_uppercase()))
    {
        text.push_str(&format!(" {currency}"));
    }
    if let Some(change) = meta["regularMarketChangePercent"].as_f64() {
        text.push_str(&format!(" ({change:+.2}%)"));
    } else {
        text.push_str(&format!(" · {}", t("Change unavailable")));
    }
    let time = observed.with_timezone(&wib).format("%Y-%m-%d %H:%M WIB");
    let source = evidence::link(&url, "Yahoo Finance", plain);
    let mut answer = format!("{text} · {time}  \n{source}");
    if observed.with_timezone(&wib).date_naive() != Utc::now().with_timezone(&wib).date_naive() {
        answer.push_str(&format!(
            "\n\n{}",
            t("I could not confirm a current value.")
        ));
    }
    Ok(answer)
}

/// Pages that a test of the whole chat serves instead of the network.
#[cfg(test)]
pub(super) static SERVED: std::sync::Mutex<Option<Reader>> = std::sync::Mutex::new(None);

/// A page as the reader hands it on.
#[cfg(test)]
fn paper(url: &str, title: &str, date: Option<&str>, lines: &[&str]) -> Paper {
    Paper {
        url: Url::parse(url).unwrap(),
        text: text::Text {
            title: title.to_owned(),
            published: date.map(str::to_owned),
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            ..Default::default()
        },
    }
}

/// The same search with pages that a test supplies.
#[cfg(test)]
pub(super) fn verify_using(
    question: &str,
    read: impl Fn(Url) -> Body + Send + Sync + 'static,
    plain: bool,
) -> Result<String, Issue> {
    let read: Reader = Arc::new(read);
    quotes(&allowed(question)?, &read, &|| false, &|_| {}, plain)
}

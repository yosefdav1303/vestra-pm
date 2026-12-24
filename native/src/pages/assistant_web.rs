//! Search pages supply links. Only the publisher's page or dated data can supply an answer.
//! With a model the answer is written from those pages, without one it is quoted from them.

use super::assistant::Answer;
use super::bot_model::Line;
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
#[path = "assistant_web/network.rs"]
mod network;
#[path = "assistant_web/reading.rs"]
mod reading;
#[path = "assistant_web/text.rs"]
mod text;
#[path = "assistant_web/watch.rs"]
mod watch;
pub(super) use answer::{MAY_SEARCH, requested};
pub(super) use intent::{
    Need, alone, common, followup, holds, local_only, need, own, public_half, query, reads, secret,
    sensitive, wants, wants_current, without_private,
};
use reading::{Body, Paper, Reader};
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
}

impl Issue {
    fn message(self) -> &'static str {
        match self {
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
            network::fetch(&agent, url, Instant::now() + PAGE, &over)
        })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn verified(question: &str) -> Result<String, String> {
    verified_with(question, || false)
}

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

/// The text of the best public pages about `terms`.
pub(super) fn read_pages(terms: &str, cancelled: &dyn Fn() -> bool) -> Result<Vec<Page>, String> {
    let open = Open::default();
    allowed(terms)
        .and_then(|terms| {
            let papers = reading::collect(&terms, &open.reader(), cancelled, &|_| {})?;
            Ok(pages(&terms, &papers))
        })
        .map_err(|issue| issue.message().to_owned())
}

/// How many letters of one page a model reads. Five pages stay near 5,000 tokens.
const SHARE: usize = 3600;

fn pages(terms: &str, papers: &[Paper]) -> Vec<Page> {
    let words = reading::words(terms).to_lowercase();
    let subjects = evidence::subjects(&words);
    let page = |paper: &Paper| Page {
        title: paper.text.title.replace('[', "(").replace(']', ")"),
        url: paper.url.to_string(),
        published: paper.text.date().map(str::to_owned),
        text: text::focus(&paper.text, &subjects, SHARE),
    };
    papers.iter().map(page).collect()
}

/// What a model wrote after reading pages, with every link of its own removed.
pub(super) fn without_links(text: &str) -> String {
    answer::bare(text)
}

/// A link that names the site next to the title the page gave itself.
pub(super) fn link(url: &str, title: &str) -> String {
    Url::parse(url).map_or_else(|_| title.replace(['[', ']'], ""), |url| evidence::link(&url, title, false))
}

/// One question for the web. The words were typed as a public question or confirmed on the
/// card, and nothing else leaves this device.
pub(super) struct Lookup {
    pub words: String,
    /// Names from the workspace, which a further search by the model must not contain.
    pub names: Vec<String>,
    /// The bot's model, when one is connected.
    pub line: Option<Line>,
    pub reasoning: String,
    pub stopped: Arc<AtomicBool>,
    pub steps: Sender<Step>,
}

impl Lookup {
    /// Sentences for a comparison that Vestra calculates itself.
    pub fn quotes(&self) -> Result<String, String> {
        self.with_reader(&|terms, read| {
            quotes(terms, read, &|| self.stopped(), &|step| self.tell(step), false)
        })
    }

    /// An answer written by the model, or the sentences themselves when there is no model.
    pub fn answer(&self) -> Result<Answer, String> {
        self.with_reader(&|terms, read| {
            let (stopped, tell) = (|| self.stopped(), |step| self.tell(step));
            match self.line.as_ref().filter(|_| !market(terms)) {
                Some(line) => write(terms, &self.names, read, &stopped, &tell, &|system, prompt| {
                    self.ask(line, system, prompt)
                }),
                None => quotes(terms, read, &stopped, &tell, false).map(Answer::plain),
            }
        })
    }

    fn ask(&self, line: &Line, system: &str, prompt: &str) -> Result<Answer, String> {
        let model = line.to.model.clone();
        if !line.account() {
            self.tell(Step::Waiting(model.clone()));
        }
        let steps = self.steps.clone();
        let report = move |kind: crate::acp::StreamChunkKind, words: &str| {
            if let Some(step) = super::bot_work::reported(kind.as_str(), words, &model) {
                steps.send(step).ok();
            }
        };
        line.ask(system, prompt, &[], &self.reasoning, Some(Box::new(report)))
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    fn tell(&self, step: Step) {
        self.steps.send(step).ok();
    }

    fn with_reader<T>(
        &self,
        work: &dyn Fn(&str, &Reader) -> Result<T, Issue>,
    ) -> Result<T, String> {
        let open = Open::default();
        let terms = query(&self.words);
        let done = if fits(&terms) && !local_only(&terms) && !secret(&terms) {
            work(&terms, &open.reader())
        } else {
            Err(Issue::Private)
        };
        done.map_err(|issue| issue.message().to_owned())
    }
}

fn checked() -> String {
    format!("{} · {}", t("Checked"), Local::now().format("%Y-%m-%d %H:%M %:z"))
}

type Ask<'a> = dyn Fn(&str, &str) -> Result<Answer, String> + 'a;

/// Lets the model answer from the pages. It may ask for one more search with other words.
fn write(
    terms: &str,
    names: &[String],
    read: &Reader,
    cancelled: &dyn Fn() -> bool,
    steps: &dyn Fn(Step),
    ask: &Ask,
) -> Result<Answer, Issue> {
    let mut papers = reading::collect(terms, read, cancelled, steps)?;
    let mut tokens = None;
    for again in [true, false] {
        let found = Found {
            pages: pages(terms, &papers),
        };
        let reply = ask(&answer::system(again), &answer::prompt(terms, &found));
        if cancelled() {
            return Err(Issue::Cancelled);
        }
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => return Ok(Answer::plain(unwritten(terms, &papers, &error))),
        };
        tokens = tokens.or(Some(0)).zip(reply.tokens).map(|(a, b)| a + b).or(tokens);
        match answer::reply(&reply.text) {
            answer::Reply::Answer(text) => {
                let text = answer::finish(&text, terms, &papers, &found);
                let text = format!("{text}\n\n{}", checked());
                return Ok(Answer { tokens, ..Answer::plain(text) });
            }
            // The user saw and sent the question. A name from the workspace that is not in it
            // stays here, whatever a page told the model.
            answer::Reply::Search(words)
                if again && !names.iter().any(|name| {
                    holds(&words.to_lowercase(), name) && !holds(&terms.to_lowercase(), name)
                }) =>
            {
                match reading::collect(&words, read, cancelled, steps) {
                    Ok(more) => papers = joined(more, papers),
                    Err(Issue::Cancelled) => return Err(Issue::Cancelled),
                    Err(_) => break,
                }
            }
            _ => break,
        }
    }
    let sites: Vec<_> = papers.iter().filter_map(|paper| paper.url.domain()).collect();
    let text = t("I read these pages and did not find the answer: {0}. Try other words.")
        .replace("{0}", &sites.join(", "));
    Ok(Answer { tokens, ..Answer::plain(text) })
}

/// The pages of the second search, then the first ones that are not among them.
fn joined(mut more: Vec<Paper>, papers: Vec<Paper>) -> Vec<Paper> {
    for paper in papers {
        if more.len() < 6 && !more.iter().any(|held| held.url == paper.url) {
            more.push(paper);
        }
    }
    more
}

/// The pages are still worth showing when only the model failed.
fn unwritten(terms: &str, papers: &[Paper], error: &str) -> String {
    let found = quoted(terms, papers, false).unwrap_or_else(|_| {
        let list = papers.iter().enumerate();
        list.map(|(at, paper)| format!("{}. {}", at + 1, evidence::source(paper)))
            .collect::<Vec<_>>()
            .join("\n")
    });
    let why = t("The AI did not write an answer: {0}").replace("{0}", t(error));
    format!("{why}\n\n{}\n\n{found}\n\n{}", t("This is what the pages say:"), checked())
}

fn quoted(terms: &str, papers: &[Paper], plain: bool) -> Result<String, Issue> {
    let words = reading::words(terms);
    match evidence::report(&words, papers, plain) {
        // "Ringkas https://..." names a page and nothing to look for in it.
        Err(Issue::Irrelevant) if words != terms => evidence::gist(papers, plain),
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
    let answer = if market(terms) {
        let url = Url::parse("https://query1.finance.yahoo.com/v8/finance/chart/%5EJKSE").unwrap();
        steps(Step::Reading(vec!["finance.yahoo.com".to_owned()]));
        let (url, body) = read(url)?;
        market_quote(url, &body, plain)?
    } else {
        quoted(terms, &reading::collect(terms, read, cancelled, steps)?, plain)?
    };
    Ok(format!("{answer}\n\n{}", checked()))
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

/// The same answer with pages and a model that a test supplies.
#[cfg(test)]
pub(super) fn written_using(
    question: &str,
    read: impl Fn(Url) -> Body + Send + Sync + 'static,
    steps: &dyn Fn(Step),
    ask: &Ask,
) -> Result<Answer, Issue> {
    let read: Reader = Arc::new(read);
    write(&allowed(question)?, &[], &read, &|| false, steps, ask)
}

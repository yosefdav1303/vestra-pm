//! Looks at public job pages the way a guest would be asked to: it says who it is, follows the
//! rules a site has for programs, opens one page of a site at a time with a pause between them,
//! and never signs in anywhere.

use super::reading::{self, Reader};
use super::{Issue, Open, listing, network, searchable};
use crate::bots::hunt::{Check, Source, Why};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use url::Url;

/// How long one look may take, and how many pages it opens.
const TOTAL: Duration = Duration::from_secs(4 * 60);
const PAGES: usize = 60;
const FRESH: usize = 30;
/// Pages of one site in each part of a look, so checking many known jobs leaves room for new ones.
const EACH: usize = 12;
/// The pause between two pages of one site, unless its rules ask for a longer one.
const PAUSE: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(20);
/// Sites read at the same time.
const HANDS: usize = 4;

/// What one look has to do.
#[derive(Default)]
pub(in crate::pages) struct Plan {
    pub searches: Vec<String>,
    /// Openings already on the list.
    pub known: Vec<String>,
    /// Openings and career pages the user gave.
    pub given: Vec<String>,
    /// Pages that were read before and did not fit.
    pub skip: Vec<String>,
    /// Words that a link in a list of jobs has to hold.
    pub words: Vec<String>,
}

#[derive(Debug, Default)]
pub(in crate::pages) struct Haul {
    pub checks: Vec<Check>,
    pub sources: Vec<Source>,
    /// Searches without an answer.
    pub left: Vec<String>,
    /// Why, when no search at all was answered.
    pub offline: bool,
}

/// The rules of one site for programs.
#[derive(Clone, Debug, Default)]
struct Rules {
    /// The beginning of a path, and whether it may be read.
    paths: Vec<(String, bool)>,
    pause: Duration,
}

impl Rules {
    /// Takes the part for Vestra by name, otherwise the part for everyone.
    fn read(text: &str) -> Self {
        let (mut own, mut all) = (None::<Rules>, None::<Rules>);
        let (mut names, mut open): (Vec<String>, bool) = (Vec::new(), false);
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim().to_lowercase(), value.trim());
            if key == "user-agent" {
                if !open {
                    names.clear();
                }
                open = true;
                names.push(value.to_lowercase());
                for (name, held) in [("vestrabot", &mut own), ("*", &mut all)] {
                    if names.iter().any(|held| held == name) {
                        held.get_or_insert_default();
                    }
                }
                continue;
            }
            open = false;
            let mut tell = |work: &dyn Fn(&mut Rules)| {
                for (name, held) in [("vestrabot", &mut own), ("*", &mut all)] {
                    if names.iter().any(|held| held == name) {
                        work(held.get_or_insert_default());
                    }
                }
            };
            match key.as_str() {
                // An empty rule forbids nothing.
                "disallow" if !value.is_empty() => tell(&|rules| rules.paths.push((value.to_owned(), false))),
                "allow" if !value.is_empty() => tell(&|rules| rules.paths.push((value.to_owned(), true))),
                "crawl-delay" => {
                    if let Ok(wait) = value.parse::<f64>()
                        && (0.0..86_400.0).contains(&wait)
                    {
                        tell(&|rules| rules.pause = Duration::from_secs_f64(wait));
                    }
                }
                _ => {}
            }
        }
        own.or(all).unwrap_or_default()
    }

    /// The longest rule that fits decides, and of two equal ones the one that allows.
    fn allow(&self, url: &Url) -> bool {
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_owned(),
        };
        let fitting = self.paths.iter().filter(|(rule, _)| matches(rule, &path));
        fitting.max_by_key(|(rule, allows)| (rule.len(), *allows)).is_none_or(|(_, allows)| *allows)
    }
}

/// Whether a path begins with a rule, in which "*" stands for anything and "$" for the end.
fn matches(rule: &str, path: &str) -> bool {
    let (rule, whole) = rule.strip_suffix('$').map_or((rule, false), |rule| (rule, true));
    let parts: Vec<&str> = rule.split('*').collect();
    let Some(mut rest) = path.strip_prefix(parts[0]) else { return false };
    for (at, part) in parts.iter().enumerate().skip(1) {
        let last = whole && at + 1 == parts.len();
        let Some(found) = (if last { rest.rfind(part) } else { rest.find(part) }) else { return false };
        rest = &rest[found + part.len()..];
    }
    !whole || rest.is_empty()
}

fn why(issue: Issue) -> Why {
    match issue {
        Issue::Offline | Issue::Cancelled | Issue::Status(408 | 429 | 500..=599) => Why::Silent,
        Issue::Locked | Issue::Refused | Issue::Private | Issue::Status(401 | 402 | 403 | 407 | 451) => Why::Refused,
        Issue::Status(_) => Why::Gone,
        _ => Why::Unclear,
    }
}

struct Page {
    asked: Url,
    seen: Result<(Url, String), Why>,
}

struct Look<'a> {
    read: Reader,
    pause: Duration,
    until: Instant,
    stopped: &'a AtomicBool,
    rules: Mutex<HashMap<String, Result<Rules, Why>>>,
    /// Pages opened, for each site.
    opened: Mutex<HashMap<String, usize>>,
}

impl Look<'_> {
    fn over(&self) -> bool {
        self.stopped.load(Ordering::Relaxed) || Instant::now() > self.until
    }

    /// Waits in short steps, so stopping a routine never hangs on a pause.
    fn wait(&self, long: Duration) {
        let end = Instant::now() + long;
        while Instant::now() < end && !self.over() {
            std::thread::sleep(Duration::from_millis(50).min(long));
        }
    }

    fn rules(&self, host: &str) -> Result<Rules, Why> {
        if let Some(held) = self.rules.lock().unwrap().get(host) {
            return held.clone();
        }
        let read = Url::parse(&format!("https://{host}/robots.txt")).ok().map(|url| (self.read)(url));
        let rules = match read {
            Some(Ok((_, text))) => Ok(Rules::read(&text)),
            // Without such a page nothing is forbidden. A site in trouble is left alone for now.
            Some(Err(issue)) if why(issue) == Why::Silent => Err(Why::Silent),
            _ => Ok(Rules::default()),
        };
        self.rules.lock().unwrap().insert(host.to_owned(), rules.clone());
        rules
    }

    /// The pages of one site, one after another.
    fn site(&self, host: &str, urls: Vec<Url>) -> Vec<Page> {
        let rules = match self.rules(host) {
            Ok(rules) => rules,
            Err(why) => return urls.into_iter().map(|asked| Page { asked, seen: Err(why) }).collect(),
        };
        let pause = if self.pause.is_zero() { self.pause } else { self.pause.max(rules.pause) };
        let mut found = Vec::new();
        let mut shut = None;
        for (at, url) in urls.into_iter().enumerate() {
            let count = {
                let mut opened = self.opened.lock().unwrap();
                let count = opened.entry(host.to_owned()).or_default();
                *count += 1;
                *count
            };
            // A site that asks for very long pauses gets one page in a look.
            if at >= EACH || self.over() || pause > LONGEST && count > 1 {
                break;
            }
            if !rules.allow(&url) {
                found.push(Page { asked: url, seen: Err(Why::Refused) });
                continue;
            }
            // After a site turned one page away or fell silent, the others are not tried.
            if let Some(why) = shut {
                found.push(Page { asked: url, seen: Err(why) });
                continue;
            }
            if count > 1 {
                self.wait(pause);
            }
            let seen = (self.read)(url.clone()).map_err(why);
            if let Err(reason @ (Why::Refused | Why::Silent)) = seen {
                shut = Some(reason);
            }
            found.push(Page { asked: url, seen });
        }
        found
    }

    /// Opens `urls`, several sites at a time.
    fn visit(&self, urls: Vec<Url>) -> Vec<Page> {
        let mut sites: Vec<(String, Vec<Url>)> = Vec::new();
        for url in urls {
            let host = url.domain().unwrap_or_default().to_owned();
            match sites.iter_mut().find(|(held, _)| *held == host) {
                Some((_, list)) => list.push(url),
                None => sites.push((host, vec![url])),
            }
        }
        let waiting = Mutex::new(sites.into_iter());
        let done = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..HANDS {
                scope.spawn(|| {
                    loop {
                        let Some((host, urls)) = waiting.lock().unwrap().next() else { return };
                        let pages = self.site(&host, urls);
                        done.lock().unwrap().extend(pages);
                    }
                });
            }
        });
        done.into_inner().unwrap()
    }
}

/// Does one look. It runs on a worker thread for up to a few minutes.
pub(in crate::pages) fn look(plan: &Plan, stopped: &AtomicBool) -> Haul {
    let open = Open::default();
    let pause = if cfg!(test) { Duration::ZERO } else { PAUSE };
    walk(plan, open.reader(), open.robot(), pause, stopped)
}

fn walk(plan: &Plan, search: Reader, read: Reader, pause: Duration, stopped: &AtomicBool) -> Haul {
    let look = Look {
        read,
        pause,
        until: Instant::now() + TOTAL,
        stopped,
        rules: Mutex::default(),
        opened: Mutex::default(),
    };
    let mut haul = Haul::default();
    let mut asked: Vec<String> = plan.skip.iter().map(|url| crate::bots::hunt::canonical(url)).collect();
    let mut fresh = |urls: Vec<Url>, most: usize| -> Vec<Url> {
        let mut kept = Vec::new();
        for url in urls {
            let name = crate::bots::hunt::canonical(url.as_str());
            if kept.len() < most && !asked.contains(&name) {
                asked.push(name);
                kept.push(url);
            }
        }
        kept
    };
    let addresses = |list: &[String]| list.iter().filter_map(|url| network::public_url(url)).collect::<Vec<_>>();
    let given: Vec<String> = plan.given.iter().map(|url| crate::bots::hunt::canonical(url)).collect();
    let is_given = |url: &Url| given.contains(&crate::bots::hunt::canonical(url.as_str()));
    let fits = |words: &str| crate::bots::hunt::named(words, &plan.words);

    let first = fresh(addresses(&plan.given).into_iter().chain(addresses(&plan.known)).collect(), PAGES);
    let mut pages = look.visit(first);

    // Search pages only say where to look. They are asked one after another.
    let mut hits = Vec::new();
    for (at, words) in plan.searches.iter().enumerate() {
        if look.over() {
            haul.left.extend(plan.searches[at..].iter().cloned());
            break;
        }
        if at > 0 {
            look.wait(pause);
        }
        let Some(terms) = searchable(words) else { continue };
        let until = Instant::now() + Duration::from_secs(20);
        match reading::search(&terms, &search, &|| stopped.load(Ordering::Relaxed), until) {
            Ok(found) => hits.extend(found.into_iter().filter(|hit| {
                !hit.site.ends_with("wikipedia.org") && (fits(&hit.title) || fits(&hit.snippet))
            })),
            Err(Issue::Empty) => {}
            Err(_) => haul.left.push(words.clone()),
        }
    }
    haul.offline = !plan.searches.is_empty() && haul.left.len() == plan.searches.len();
    let found = fresh(hits.into_iter().map(|hit| hit.url).collect(), FRESH);
    pages.extend(look.visit(found));

    // A list of openings leads to their own pages, once and not further.
    let mut inner = Vec::new();
    for page in &pages {
        if let Ok((url, body)) = &page.seen
            && listing::read(url, body, false).is_none()
        {
            inner.extend(listing::links(url, body, &fits).into_iter().take(EACH));
        }
    }
    let inner = fresh(inner, FRESH);
    pages.extend(look.visit(inner));

    for page in pages {
        let host = page.asked.domain().unwrap_or_default().trim_start_matches("www.").to_owned();
        let seen = page.seen.and_then(|(url, body)| {
            let given = is_given(&page.asked);
            let read = listing::read(&url, &body, given);
            // Sent on to another page, an address says nothing about its own opening.
            let moved = crate::bots::hunt::canonical(url.as_str()) != crate::bots::hunt::canonical(page.asked.as_str());
            match read {
                Some(listing) => Ok(Some(listing)),
                None if moved => Err(Why::Gone),
                None => Ok(None),
            }
        });
        let reason = match &seen {
            Err(Why::Silent) => Some("silent"),
            Err(Why::Refused) => Some("refused"),
            _ => None,
        };
        match haul.sources.iter_mut().find(|source| source.host == host) {
            Some(source) => {
                source.read += u32::from(seen.is_ok());
                source.why = source.why.take().or(reason.map(str::to_owned));
            }
            None => haul.sources.push(Source { host, read: u32::from(seen.is_ok()), why: reason.map(str::to_owned) }),
        }
        let seen = seen.and_then(|listing| listing.ok_or(Why::Unclear));
        haul.checks.push(Check { url: page.asked.to_string(), seen });
    }
    haul.sources.sort_by(|one, two| one.host.cmp(&two.host));
    haul
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;

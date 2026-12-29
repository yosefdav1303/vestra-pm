//! Job research: the list of openings a routine already knows, and what is different after
//! another look. Everything here is worked out on this device; no model decides that an
//! opening is new or closed.

use super::err;
use super::language::normalize;
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const DAY: i64 = 86_400_000;
/// Openings kept for one routine.
const KEPT: usize = 600;
/// How long an opening that does not fit is remembered, so its page is not read every day.
const ASIDE: i64 = 45 * DAY;
/// After this long without a readable page an opening is no longer looked up.
const LOST: i64 = 30 * DAY;

/// What a routine looks for, beyond its search words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hunt {
    /// Words every opening has to be about: "IT", "Treasury".
    #[serde(default)]
    pub about: Vec<String>,
    /// Words that move an opening up, the most important first.
    #[serde(default)]
    pub first: Vec<String>,
    #[serde(default)]
    pub without: Vec<String>,
    #[serde(default)]
    pub place: String,
    /// Openings and career pages the user gave.
    #[serde(default)]
    pub links: Vec<String>,
    /// Openings the user knows already, by their number.
    #[serde(default)]
    pub ids: Vec<String>,
    /// Whether the first look is summed up too, instead of only kept to compare with.
    #[serde(default)]
    pub greet: bool,
    /// The conversation it was made in, which gets its messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<i64>,
}

/// One opening as a page showed it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub url: String,
    pub ids: Vec<String>,
    pub title: String,
    pub org: String,
    pub place: String,
    pub country: String,
    pub contract: String,
    /// The last day to apply, as "2027-01-05".
    pub closes: Option<String>,
    pub published: Option<String>,
    /// Sentences from its requirements, in its own words.
    pub needs: Vec<String>,
    /// Another page the advertisement sends applicants to.
    pub apply: Option<String>,
    /// What the page says when the opening is over.
    pub shut: Option<String>,
    /// The page belongs to the employer, or to the system the employer runs its openings with.
    pub official: bool,
    /// Everything on the page, to match words with.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No answer, or an error that may be over soon.
    Silent,
    /// The site does not allow programs to read this page.
    Refused,
    /// The page is not there, or leads somewhere else. That alone does not mean the job is gone.
    Gone,
    /// The page has no opening Vestra can read.
    Unclear,
}

impl Why {
    pub fn passing(self) -> bool {
        self == Self::Silent
    }
}

/// What came of opening one page.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub url: String,
    pub seen: Result<Listing, Why>,
}

/// How one site answered in the latest look.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub host: String,
    pub read: u32,
    /// `None` when it answered. Otherwise "silent", "refused", "gone" or "unclear".
    pub why: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    #[default]
    Open,
    Closed,
    /// Read once and out of what was asked for.
    Aside,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub url: String,
    pub official: bool,
    /// Whether the page showed it open when it was last read.
    pub open: bool,
    /// What the page said when it was over.
    pub words: String,
    pub read: i64,
}

/// An opening on the list, joined from every page about it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Find {
    #[serde(skip)]
    pub id: i64,
    pub state: State,
    pub title: String,
    pub org: String,
    pub place: String,
    pub contract: String,
    pub closes: Option<String>,
    pub published: Option<String>,
    pub needs: Vec<String>,
    pub ids: Vec<String>,
    /// The page its facts come from stands first.
    pub links: Vec<Link>,
    /// Milliseconds since 1970, as all times here.
    pub found: i64,
    pub verified: i64,
    /// When it was last looked up, with or without an answer.
    pub tried: i64,
    /// Another opening with the same name that may be the same one.
    pub twin: Option<String>,
    pub points: i32,
}

impl Find {
    pub fn link(&self) -> &str {
        self.links.first().map_or("", |link| &link.url)
    }

    fn holds(&self, url: &str) -> bool {
        self.links.iter().any(|link| same(&link.url, url))
    }

    /// The words of the page that says it is over.
    pub fn evidence(&self) -> Option<&Link> {
        self.links.iter().find(|link| !link.open && !link.words.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Closes,
    Place,
    Contract,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Published since the last look.
    Published,
    /// New on the list, but older or without a date.
    Found,
    Reopened,
    Changed(Vec<(Field, String, String)>),
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Its place in the list that came back with it.
    pub find: usize,
    pub kind: Kind,
}

#[derive(Debug, Default, PartialEq)]
pub struct Compared {
    /// The whole list, with what was seen now.
    pub finds: Vec<Find>,
    pub events: Vec<Event>,
    /// Openings whose pages did not answer. Their last known state stays.
    pub unsure: usize,
}

/// A page's address without what only counts visitors.
pub fn canonical(url: &str) -> String {
    let Ok(mut url) = url::Url::parse(url) else { return url.to_owned() };
    url.set_fragment(None);
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| {
            let key = key.to_lowercase();
            !key.starts_with("utm_")
                && !["ref", "src", "source", "trk", "gclid", "fbclid", "trackingid", "refid", "origin", "from", "gh_src", "lever-source"]
                    .contains(&key.as_str())
        })
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    url.set_query(None);
    if !kept.is_empty() {
        url.query_pairs_mut().extend_pairs(kept);
    }
    let text = url.as_str().trim_end_matches('/').to_owned();
    text.replacen("https://www.", "https://", 1)
}

fn same(one: &str, two: &str) -> bool {
    canonical(one) == canonical(two)
}

fn host(url: &str) -> String {
    let host = url::Url::parse(url).ok().and_then(|url| url.domain().map(str::to_owned)).unwrap_or_default();
    host.trim_start_matches("www.").to_owned()
}

/// A company's name without its legal form: "PT Bank Contoh Tbk" is "bank contoh".
fn firm(name: &str) -> String {
    const FORMS: &[&str] = &["pt", "tbk", "cv", "persero", "ltd", "inc", "llc", "corp", "co", "limited", "group", "indonesia"];
    let words = plain(name);
    let kept: Vec<&str> = words.split_whitespace().filter(|word| !FORMS.contains(word)).collect();
    if kept.is_empty() { words } else { kept.join(" ") }
}

/// Lowercase words with single spaces, so punctuation is never a difference.
fn plain(text: &str) -> String {
    let text: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn like(one: &str, two: &str) -> bool {
    let sorted = |text: &str| {
        let text = plain(text);
        let mut words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        words.sort();
        words.dedup();
        words
    };
    sorted(one) == sorted(two)
}

/// Whether `text`, in plain words, holds `words` as whole words.
fn says(text: &str, words: &str) -> bool {
    let words = plain(words);
    !words.is_empty() && format!(" {text} ").contains(&format!(" {words} "))
}

/// Other ways to write the short names people use for a role.
fn forms(word: &str) -> Vec<String> {
    let word = plain(word);
    const SHORT: &[&[&str]] = &[
        &["ba", "business analyst", "analis bisnis", "system analyst", "sistem analis"],
        &["qa", "quality assurance", "tester", "software tester", "test engineer", "qa engineer"],
        &["pm", "project manager", "manajer proyek"],
        &["dev", "developer", "engineer", "programmer"],
        &["it", "information technology", "teknologi informasi"],
        &["hr", "human resources", "sdm"],
    ];
    match SHORT.iter().find(|forms| forms.contains(&word.as_str())) {
        // "Business analyst" also reads as the longer names, but "developer" never as "dev ops".
        Some(forms) => forms.iter().map(|form| (*form).to_owned()).collect(),
        None => vec![word],
    }
}

fn mentions(text: &str, word: &str) -> bool {
    forms(word).iter().any(|form| says(text, form))
}

/// Systems that treasury teams of banks run. Work with one of them is IT treasury work,
/// whatever the title says.
const SYSTEMS: &[&str] = &[
    "opics", "murex", "calypso", "summit", "front arena", "guava", "kondor", "wallstreet suite", "finastra",
    "treasury system", "treasury systems", "sistem treasury", "treasury management system", "capital markets",
];
const TECHNICAL: &[&str] = &[
    "software", "developer", "programmer", "system analyst", "business analyst", "analis bisnis", "implementation",
    "implementasi", "application support", "aplikasi", "integration", "integrasi", "sql", "uat", "java", "python", "api",
    "quality assurance", "tester", "information technology", "teknologi informasi", "system", "sistem", "it",
];
/// The same letters for other work: transport systems, and people who handle cash.
const TRANSPORT: &[&str] = &[
    "transportation management", "transport management", "transportation", "transportasi", "logistics", "logistik", "fleet",
    "armada", "freight", "warehouse", "gudang", "delivery", "pengiriman", "trucking", "supply chain",
];
const CASH: &[&str] = &[
    "cash handling", "petty cash", "kas kecil", "kas operasional", "cash management", "pengelolaan kas", "kasir", "cashier",
    "teller", "uang tunai", "cash in transit", "cash pick up", "cash officer",
];

impl Hunt {
    fn treasury(&self) -> bool {
        self.about.iter().chain(&self.first).any(|word| {
            let word = plain(word);
            word == "treasury" || word == "tms" || SYSTEMS.contains(&word.as_str())
        })
    }

    /// How well an opening fits, or `None` when it is something else.
    pub fn points(&self, listing: &Listing) -> Option<i32> {
        let title = plain(&listing.title);
        let head = format!("{title} {} {} {}", plain(&listing.contract), plain(&listing.org), plain(&listing.place));
        let text = format!("{head} {}", plain(&listing.text));
        if self.without.iter().any(|word| says(&head, word)) {
            return None;
        }
        if !self.near(listing, &text) {
            return None;
        }
        let system = SYSTEMS.iter().any(|word| says(&text, word));
        if self.treasury() {
            let other = [TRANSPORT, CASH].iter().any(|words| words.iter().any(|word| says(&text, word)));
            if other && !system {
                return None;
            }
            let technical = self.about.iter().any(|word| plain(word) == "it");
            if technical && !system && !TECHNICAL.iter().any(|word| says(&text, word)) {
                return None;
            }
        }
        // "It" is also an English word, so it alone never makes an opening fit.
        let about: Vec<&String> = self.about.iter().filter(|word| plain(word) != "it").collect();
        let about = if about.is_empty() { self.about.iter().collect() } else { about };
        let held = about.iter().filter(|word| mentions(&text, word)).count();
        let special = self.treasury() && system;
        if !special && !about.is_empty() && held * 2 < about.len().max(2) {
            return None;
        }
        let mut points = 0;
        for word in &about {
            points += if mentions(&title, word) { 3 } else { i32::from(mentions(&text, word)) };
        }
        let count = self.first.len() as i32;
        for (at, word) in self.first.iter().enumerate() {
            let weight = 2 * (count - at as i32) + 4;
            points += if mentions(&title, word) { weight + 2 } else if mentions(&text, word) { weight } else { 0 };
        }
        Some(points + i32::from(listing.official))
    }

    /// Whether the opening is where it should be. A page without a place is given the benefit
    /// of the doubt.
    fn near(&self, listing: &Listing, text: &str) -> bool {
        let wanted = plain(&self.place);
        if wanted.is_empty() || says(&plain(&listing.place), "remote") {
            return true;
        }
        let country = plain(&listing.country);
        if wanted == "indonesia" {
            return country.is_empty() || ["id", "idn", "indonesia"].contains(&country.as_str());
        }
        listing.place.is_empty() || says(text, &wanted) || plain(&listing.place).contains(&wanted)
    }

    /// What of the opening answers the words that count most.
    pub fn met(&self, find: &Find) -> Vec<String> {
        let text = plain(&format!("{} {}", find.title, find.needs.join(" ")));
        self.first.iter().chain(&self.about).filter(|word| plain(word) != "it" && mentions(&text, word)).cloned().collect()
    }
}

/// Puts what was read now beside the list and says what is different. `first` is the look that
/// only makes the list. `before` is when the last complete look was.
pub fn compare(
    held: Vec<Find>,
    checks: &[Check],
    hunt: &Hunt,
    first: bool,
    before: Option<i64>,
    now: DateTime<Local>,
) -> Compared {
    let at = now.timestamp_millis();
    let mut finds = held;
    let old = finds.clone();
    let mut unsure = 0;
    for find in finds.iter_mut().filter(|find| find.state != State::Aside) {
        let asked: Vec<&Check> = checks.iter().filter(|check| find.holds(&check.url)).collect();
        if asked.is_empty() {
            continue;
        }
        find.tried = at;
        if !asked.iter().any(|check| check.seen.is_ok()) {
            unsure += 1;
        }
    }
    let mut touched = Vec::new();
    for check in checks {
        let Ok(listing) = &check.seen else { continue };
        let known = finds.iter().position(|find| joins(find, listing, &check.url));
        let spot = match known {
            Some(spot) => spot,
            None => {
                let points = hunt.points(listing);
                let twin = finds.iter().find(|find| {
                    find.state != State::Aside && like(&find.title, &listing.title) && firm(&find.org) == firm(&listing.org)
                });
                finds.push(Find {
                    state: if points.is_none() { State::Aside } else { State::Open },
                    found: at,
                    points: points.unwrap_or_default(),
                    twin: twin.map(|find| find.link().to_owned()),
                    ..Find::default()
                });
                finds.len() - 1
            }
        };
        let find = &mut finds[spot];
        if find.state == State::Aside && known.is_some() {
            find.tried = at;
            continue;
        }
        add(find, listing, &check.url, at);
        if !touched.contains(&spot) {
            touched.push(spot);
        }
    }
    let mut events = Vec::new();
    for spot in touched {
        let before_now = old.get(spot);
        let find = &mut finds[spot];
        if find.state == State::Aside {
            continue;
        }
        find.verified = at;
        let open = is_open(find, at);
        let was = before_now.map(|find| find.state);
        find.state = if open { State::Open } else { State::Closed };
        let kind = match (was, open) {
            (None, true) => {
                let known = find.ids.iter().any(|id| hunt.ids.iter().any(|held| held.eq_ignore_ascii_case(id)));
                let since = before.and_then(|at| Local.timestamp_millis_opt(at).single()).map(|at| at.date_naive().to_string());
                let fresh = find.published.as_ref().zip(since).is_some_and(|(day, since)| *day >= since);
                (!known).then_some(if fresh { Kind::Published } else { Kind::Found })
            }
            // Over before it was ever on the list: nothing the user could have used.
            (None, false) => None,
            (Some(State::Closed), true) => Some(Kind::Reopened),
            (Some(State::Open), false) => Some(Kind::Closed),
            (Some(_), true) => {
                let old = before_now.unwrap();
                // Another page now speaks for it. It writes the same facts differently.
                let moved = !same(old.link(), find.link());
                let changed = if moved { Vec::new() } else { changes(old, find) };
                (!changed.is_empty()).then_some(Kind::Changed(changed))
            }
            (Some(_), false) => None,
        };
        events.extend(kind.map(|kind| Event { find: spot, kind }));
    }
    if first {
        events.clear();
    }
    let rank = |event: &Event| match event.kind {
        Kind::Published => 0,
        Kind::Found => 1,
        Kind::Reopened => 2,
        Kind::Changed(_) => 3,
        Kind::Closed => 4,
    };
    events.sort_by_key(|event| (rank(event), -finds[event.find].points, event.find));
    Compared { finds, events, unsure }
}

/// Whether a page is about an opening on the list. The same title alone never is enough.
fn joins(find: &Find, listing: &Listing, asked: &str) -> bool {
    if find.holds(&listing.url) || find.holds(asked) || listing.apply.as_ref().is_some_and(|url| find.holds(url)) {
        return true;
    }
    let numbered = find.ids.iter().any(|id| listing.ids.iter().any(|other| other.eq_ignore_ascii_case(id)));
    let page = host(&listing.url);
    numbered
        && (!listing.org.is_empty() && firm(&find.org) == firm(&listing.org)
            || find.links.iter().any(|link| host(&link.url) == page))
}

/// Takes over what one page says about an opening.
fn add(find: &mut Find, listing: &Listing, asked: &str, at: i64) {
    let link = Link {
        url: listing.url.clone(),
        official: listing.official,
        open: listing.shut.is_none(),
        words: listing.shut.clone().unwrap_or_default(),
        read: at,
    };
    match find.links.iter_mut().find(|held| same(&held.url, &listing.url) || same(&held.url, asked)) {
        Some(held) => *held = link,
        None => find.links.push(link),
    }
    // Where applicants are sent is another address of the same opening, to be read next time.
    if let Some(apply) = listing.apply.as_ref().filter(|url| !find.holds(url)) {
        find.links.push(Link { url: apply.clone(), ..Link::default() });
    }
    for id in &listing.ids {
        if !find.ids.iter().any(|held| held.eq_ignore_ascii_case(id)) {
            find.ids.push(id.clone());
        }
    }
    // The employer's own page speaks for the opening, then the page that was found first. One
    // that was never read says nothing yet.
    find.links.sort_by_key(|link| (link.read == 0, !link.official));
    if !same(find.link(), &listing.url) {
        return;
    }
    let take = |held: &mut String, new: &String| {
        if !new.is_empty() {
            held.clone_from(new);
        }
    };
    take(&mut find.title, &listing.title);
    take(&mut find.org, &listing.org);
    take(&mut find.place, &listing.place);
    take(&mut find.contract, &listing.contract);
    if listing.closes.is_some() {
        find.closes.clone_from(&listing.closes);
    }
    if listing.published.is_some() {
        find.published.clone_from(&listing.published);
    }
    if !listing.needs.is_empty() {
        find.needs.clone_from(&listing.needs);
    }
}

/// The employer's page decides. Without one that was read, one open page is enough to stay open.
fn is_open(find: &Find, at: i64) -> bool {
    let read = |link: &&Link| link.read > 0;
    let official: Vec<&Link> = find.links.iter().filter(read).filter(|link| link.official).collect();
    if let Some(newest) = official.iter().map(|link| link.read).max() {
        return official.iter().filter(|link| link.read == newest).any(|link| link.open);
    }
    // A portal that did not answer today may still show it, so its last word counts for a while.
    find.links.iter().filter(read).any(|link| link.open && at - link.read < 7 * DAY)
}

fn changes(old: &Find, new: &Find) -> Vec<(Field, String, String)> {
    let mut found = Vec::new();
    let (before, after) = (old.closes.clone().unwrap_or_default(), new.closes.clone().unwrap_or_default());
    if before != after && !after.is_empty() {
        found.push((Field::Closes, before, after));
    }
    for (field, before, after) in
        [(Field::Place, &old.place, &new.place), (Field::Contract, &old.contract, &new.contract)]
    {
        // A page that now also names the place told nothing that changed.
        if !before.is_empty() && !after.is_empty() && !like(before, after) {
            found.push((field, before.clone(), after.clone()));
        }
    }
    found
}

/// Pages of the list to open again, those that waited longest first.
pub fn again(finds: &[Find], since: i64, now: i64) -> Vec<String> {
    let mut due: Vec<&Find> = finds
        .iter()
        .filter(|find| match find.state {
            State::Open => find.verified.max(find.found) + LOST > now,
            // It may open again, but not every day is worth a look.
            State::Closed => find.verified + 14 * DAY > now,
            State::Aside => false,
        })
        .filter(|find| find.verified < since)
        .collect();
    due.sort_by_key(|find| (find.state == State::Closed, find.tried, -find.points));
    let mut links: Vec<String> = Vec::new();
    for find in due {
        for link in find.links.iter().filter(|link| link.official || link.read == 0).chain(find.links.first()).take(2) {
            if !links.contains(&link.url) {
                links.push(link.url.clone());
            }
        }
    }
    links
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_finds (
            id INTEGER PRIMARY KEY, job INTEGER NOT NULL REFERENCES bot_jobs(id) ON DELETE CASCADE,
            find TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS bot_find_jobs ON bot_finds(job);
         CREATE TABLE IF NOT EXISTS bot_hunts (
            job INTEGER PRIMARY KEY REFERENCES bot_jobs(id) ON DELETE CASCADE,
            listed INTEGER, looked INTEGER, streak INTEGER NOT NULL DEFAULT 0,
            told INTEGER NOT NULL DEFAULT 0, left TEXT NOT NULL DEFAULT '[]',
            sources TEXT NOT NULL DEFAULT '[]'
         );",
    )
    .map_err(err)
}

/// What a routine remembers between its looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// When the first list was complete. Before that nothing is news.
    pub listed: Option<i64>,
    /// When the last look ended that reached everything it could.
    pub looked: Option<i64>,
    /// Planned looks in a row that could not reach everything.
    pub streak: i64,
    pub told: bool,
    /// Searches that got no answer and are asked again.
    pub left: Vec<String>,
    pub sources: Vec<Source>,
}

pub fn memory(db: &Connection, job: i64) -> Result<Memory, String> {
    let list = |raw: String| serde_json::from_str(&raw).unwrap_or_default();
    db.query_row("SELECT listed,looked,streak,told,left,sources FROM bot_hunts WHERE job=?", [job], |r| {
        Ok(Memory {
            listed: r.get(0)?,
            looked: r.get(1)?,
            streak: r.get(2)?,
            told: r.get(3)?,
            left: list(r.get(4)?),
            sources: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        })
    })
    .optional()
    .map(Option::unwrap_or_default)
    .map_err(err)
}

pub(super) fn remember(db: &Connection, job: i64, memory: &Memory) -> Result<(), String> {
    db.execute(
        "INSERT INTO bot_hunts(job,listed,looked,streak,told,left,sources) VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(job) DO UPDATE SET listed=?2,looked=?3,streak=?4,told=?5,left=?6,sources=?7",
        params![
            job,
            memory.listed,
            memory.looked,
            memory.streak,
            memory.told,
            serde_json::to_string(&memory.left).map_err(err)?,
            serde_json::to_string(&memory.sources).map_err(err)?
        ],
    )
    .map(|_| ())
    .map_err(err)
}

pub fn list(db: &Connection, job: i64) -> Result<Vec<Find>, String> {
    let rows: Vec<(i64, String)> = db
        .prepare("SELECT id,find FROM bot_finds WHERE job=? ORDER BY id")
        .map_err(err)?
        .query_map([job], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, raw)| Some(Find { id, ..serde_json::from_str(&raw).ok()? }))
        .collect())
}

/// Writes the list back and lets go of what no longer matters.
pub(super) fn keep(db: &Connection, job: i64, finds: &[Find], now: i64) -> Result<(), String> {
    let stale = |find: &Find| match find.state {
        State::Aside => find.found.max(find.tried) + ASIDE < now,
        State::Closed => find.verified + 180 * DAY < now,
        State::Open => false,
    };
    let mut kept: Vec<&Find> = finds.iter().filter(|find| !stale(find)).collect();
    if kept.len() > KEPT {
        kept.sort_by_key(|find| (find.state != State::Open, find.state == State::Aside, -find.verified));
        kept.truncate(KEPT);
    }
    let ids: Vec<i64> = kept.iter().filter(|find| find.id > 0).map(|find| find.id).collect();
    for find in list(db, job)?.iter().filter(|find| !ids.contains(&find.id)) {
        db.execute("DELETE FROM bot_finds WHERE id=?", [find.id]).map_err(err)?;
    }
    for find in kept {
        let raw = serde_json::to_string(find).map_err(err)?;
        if find.id > 0 {
            db.execute("UPDATE bot_finds SET find=? WHERE id=?", params![raw, find.id]).map_err(err)?;
        } else {
            db.execute("INSERT INTO bot_finds(job,find) VALUES(?,?)", params![job, raw]).map_err(err)?;
        }
    }
    Ok(())
}

pub(super) fn forget(db: &Connection, job: i64) -> Result<(), String> {
    db.execute("DELETE FROM bot_finds WHERE job=?", [job]).map_err(err)?;
    db.execute("DELETE FROM bot_hunts WHERE job=?", [job]).map_err(err)?;
    Ok(())
}

/// Reads a day as pages write it for programs: "2027-01-05T23:59+07:00".
pub fn iso_day(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let day = NaiveDate::parse_from_str(raw.get(..10)?, "%Y-%m-%d").ok()?;
    // "1970-01-01" and "9999-12-31" stand for no date.
    let year = chrono::Datelike::year(&day);
    (2000..2100).contains(&year).then(|| day.to_string())
}

/// The words of a routine that a page has to be about, to follow a link in a list of jobs.
pub fn strong(hunt: &Hunt) -> Vec<String> {
    let words = hunt.about.iter().chain(&hunt.first).filter(|word| normalize(word) != "it");
    words.flat_map(|word| forms(word)).collect()
}

pub fn named(text: &str, words: &[String]) -> bool {
    let text = plain(text);
    words.iter().any(|word| says(&text, word))
}

#[cfg(test)]
#[path = "hunt_tests.rs"]
mod tests;

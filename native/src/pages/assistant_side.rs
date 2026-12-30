//! What a bot remembers about the user and their work, and the pages an answer rests on.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SelectOption};
use serde_json::{Value, json};

use super::parts::face;
use crate::i18n::t;
use crate::ui;
use crate::{App, select};

pub const MEMORY: &str = "assistant.project_memory";
/// Where an earlier version kept facts until the user approved them.
pub(super) const PROPOSALS: &str = "assistant.memory_proposals";
/// Most facts kept for one bot in one scope.
const KEPT: usize = 400;
const LONGEST: usize = 500;
/// Letters of memory sent with one question. More facts than fit are picked by their words.
const SENT: usize = 4_000;
/// Ways of working named in one request.
const NAMED: usize = 12;

/// Something the bot knows: about one project, or in general when it has none.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Fact {
    pub id: String,
    pub project: Option<i64>,
    pub words: String,
    pub at: i64,
}

#[derive(Default)]
pub struct Memory {
    /// What the open bot may see. The stored list can hold more and is never rebuilt from this.
    pub facts: Vec<Fact>,
    /// The project the user picked for this chat.
    pub project: Option<i64>,
    pub(super) error: Option<String>,
}

fn fact(row: &Value) -> Option<Fact> {
    Some(Fact {
        id: row["id"].as_str()?.to_owned(),
        project: row["projectId"].as_i64(),
        words: row["text"].as_str()?.chars().take(LONGEST).collect(),
        at: row["at"].as_i64().unwrap_or(0),
    })
}

fn row_of(fact: &Fact) -> Value {
    json!({"id": fact.id, "projectId": fact.project, "text": fact.words, "at": fact.at})
}

pub fn parse(raw: &str) -> Vec<Fact> {
    let saved: Value = serde_json::from_str(raw).unwrap_or_default();
    let rows = saved.as_array().cloned().unwrap_or_default();
    rows.iter().filter_map(fact).collect()
}

const PROJECT: &str = "assistant.memory_project";

/// The project the open bot works in: the one it is limited to, or the one the user picked.
pub(super) fn project(s: &App) -> Option<i64> {
    super::bot_view::scope(s).or(s.chat.memory.project)
}

/// Reads the open bot's memory and the project it works in.
pub(super) fn load(s: &mut App) {
    let key = super::assistant::bot_key(PROJECT, s.bot_ui.active);
    let picked = s.store.setting(&key).and_then(|id| id.parse().ok());
    s.chat.memory.project = super::bot_view::scope(s)
        .or(picked.filter(|id| s.store.projects.iter().any(|project| project.id == *id && project.status != "archived")));
    refresh(s);
    settle(s);
}

/// Facts that waited for approval are the user's own words, so the bot knows them from now on.
fn settle(s: &mut App) {
    let key = super::assistant::bot_key(PROPOSALS, s.bot_ui.active);
    if parse(&s.store.setting(&key).unwrap_or_default()).is_empty() {
        return;
    }
    change(s, |facts, waiting| {
        // The newest stands first in both lists.
        for held in waiting.iter().rev().filter_map(fact) {
            add(facts, &held)?;
        }
        waiting.clear();
        Ok(())
    });
    s.chat.memory.error = None;
}

/// Keeps the picked project for this bot, also after a restart.
pub(super) fn pick_project(s: &mut App, value: &str) {
    let key = super::assistant::bot_key(PROJECT, s.bot_ui.active);
    s.chat.memory.project = value.parse().ok();
    s.store
        .write(|db| vestra_core::write_setting(db, &key, value));
}

/// The project picker. A limited bot is only offered its own project.
pub(super) fn project_picker(
    s: &App,
    key: &'static str,
    general: &str,
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let scope = super::bot_view::scope(s);
    let mut projects = Vec::new();
    if scope.is_none() {
        projects.push(SelectOption::new("", general.to_owned()));
    }
    projects.extend(
        s.store
            .projects
            .iter()
            .filter(|project| scope.is_none_or(|id| project.id == id))
            .map(|project| SelectOption::new(project.id.to_string(), project.name.clone())),
    );
    let picked = project(s).map(|id| id.to_string()).unwrap_or_default();
    select(s, key, projects, Some(&picked), pick_project)
        .label(t("Project"))
        .build(k, layer)
}

fn refresh(s: &mut App) {
    let (bot, scope) = (s.bot_ui.active, super::bot_view::scope(s));
    let saved = s.store.setting(&super::assistant::bot_key(MEMORY, bot)).unwrap_or_default();
    let mut facts = parse(&saved);
    facts.retain(|fact| fact.project.is_none() || scope.is_none() || fact.project == scope);
    s.chat.memory.facts = facts;
}

type Rows = Vec<Value>;

fn read_rows(db: &rusqlite::Connection, key: &str) -> Result<Rows, String> {
    match vestra_core::read_setting(db, key)? {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw)
            .map_err(|_| t("Saved memory could not be read. Nothing was changed.").to_owned()),
        _ => Ok(Vec::new()),
    }
}

/// Changes the stored facts and proposals together, so rows this bot cannot see stay as they are.
fn change(s: &mut App, act: impl FnOnce(&mut Rows, &mut Rows) -> Result<(), String>) -> bool {
    let [memory, waiting] =
        [MEMORY, PROPOSALS].map(|key| super::assistant::bot_key(key, s.bot_ui.active));
    let done = s.store.write(|db| {
        vestra_core::immediate_write(db, |db| {
            let old = (read_rows(db, &memory)?, read_rows(db, &waiting)?);
            let (mut facts, mut proposals) = old.clone();
            act(&mut facts, &mut proposals)?;
            for (key, before, after) in [(&memory, old.0, facts), (&waiting, old.1, proposals)] {
                if before != after {
                    vestra_core::write_setting(db, key, &Value::Array(after).to_string())?;
                }
            }
            Ok(())
        })
    });
    s.chat.memory.error = match done {
        Some(()) => None,
        None => Some(
            s.store
                .error
                .clone()
                .unwrap_or_else(|| t("Not saved").to_owned()),
        ),
    };
    if done.is_some() {
        refresh(s);
    }
    done.is_some()
}

/// The row of a fact shown on screen. Scope is part of the match, not only the id.
fn find(rows: &Rows, shown: &Fact) -> Result<usize, String> {
    rows.iter()
        .position(|row| {
            row["id"].as_str() == Some(&shown.id) && row["projectId"].as_i64() == shown.project
        })
        .ok_or_else(|| t("This fact is no longer available.").to_owned())
}

fn holds(rows: &Rows, project: Option<i64>, words: &str) -> bool {
    rows.iter()
        .filter_map(fact)
        .any(|fact| fact.project == project && fact.words.to_lowercase() == words.to_lowercase())
}

fn full(rows: &Rows, project: Option<i64>) -> bool {
    rows.iter()
        .filter(|row| row["projectId"].as_i64() == project)
        .count()
        >= KEPT
}

/// Adds an approved fact. A full scope refuses instead of dropping an older fact.
fn add(rows: &mut Rows, fact: &Fact) -> Result<(), String> {
    if holds(rows, fact.project, &fact.words) {
        return Ok(());
    }
    if full(rows, fact.project) {
        return Err(t("Memory is full. Remove a fact before adding another.").to_owned());
    }
    rows.insert(0, row_of(fact));
    Ok(())
}

fn made(words: &str, project: Option<i64>) -> Fact {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let at = chrono::Utc::now().timestamp_millis();
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Fact {
        id: format!("{at:x}-{n}"),
        project,
        words: words.trim().chars().take(LONGEST).collect(),
        at,
    }
}

/// Keeps something the bot learned in chat. `None` when it knows it already.
pub(super) fn keep(s: &mut App, words: &str) -> Result<Option<Fact>, String> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let fact = made(&words, super::bot_view::scope(s));
    let known = |held: &Fact| held.project == fact.project && same(&held.words, &fact.words);
    if fact.words.is_empty() || s.chat.memory.facts.iter().any(known) {
        return Ok(None);
    }
    if change(s, |facts, _| add(facts, &fact)) {
        return Ok(Some(fact));
    }
    Err(s.chat.memory.error.take().unwrap_or_default())
}

fn same(a: &str, b: &str) -> bool {
    let plain = |text: &str| -> String { text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() };
    plain(a) == plain(b)
}

/// Drops the fact that says this, also when the words differ a little.
pub(super) fn drop_like(s: &mut App, words: &str) -> Option<Fact> {
    let split = |text: &str| -> Vec<String> {
        text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(str::to_owned).collect()
    };
    let wanted = split(words);
    let shared = |fact: &Fact| {
        let held = split(&fact.words);
        wanted.iter().filter(|word| held.contains(word)).count()
    };
    let facts = &s.chat.memory.facts;
    let exact = facts.iter().find(|fact| same(&fact.words, words));
    let near = || facts.iter().max_by_key(|fact| shared(fact)).filter(|fact| shared(fact) * 2 > wanted.len());
    let fact = exact.or_else(near)?.clone();
    forget(s, &fact).then_some(fact)
}

pub(super) fn forget(s: &mut App, fact: &Fact) -> bool {
    change(s, |facts, _| {
        facts.remove(find(facts, fact)?);
        Ok(())
    })
}

pub(super) fn restore(s: &mut App, fact: &Fact) -> bool {
    change(s, |facts, _| add(facts, fact))
}

/// Splits a line into sentences without cutting after short abbreviations such as "PT.".
fn sentences(line: &str) -> Vec<&str> {
    const SHORT: [&str; 13] = [
        "PT", "CV", "Tbk", "Inc", "Ltd", "Corp", "Co", "Dr", "Mr", "Mrs", "Ms", "St", "No",
    ];
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, mark) in line.char_indices() {
        if !matches!(mark, '.' | '!' | '?') {
            continue;
        }
        let next = at + mark.len_utf8();
        let rest = &line[next..];
        let starts = rest.starts_with(char::is_whitespace)
            && rest.trim_start().starts_with(char::is_uppercase);
        let word = line[from..at]
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or("");
        if starts && !(mark == '.' && SHORT.contains(&word)) {
            parts.push(line[from..next].trim());
            from = next;
        }
    }
    parts.push(line[from..].trim());
    parts
}

fn after<'a>(words: &'a str, openings: &[&str]) -> Option<&'a str> {
    openings.iter().find_map(|opening| {
        let head = words.get(..opening.len())?;
        let rest = &words[opening.len()..];
        (head.eq_ignore_ascii_case(opening) && !rest.starts_with(char::is_alphanumeric))
            .then_some(rest)
    })
}

/// Facts the user asks to be remembered in their own words. Quotes, code, questions and
/// instructions on how to work are left out; those last ones belong to skills.
pub(super) fn stated(message: &str) -> Vec<String> {
    const ASKS: [&str; 10] = [
        "remember that",
        "remember this",
        "remember",
        "keep in mind that",
        "keep in mind",
        "ingatlah bahwa",
        "ingat bahwa",
        "ingat kalau",
        "ingat ini",
        "ingat",
    ];
    const ORDERS: [&str; 20] = [
        "to",
        "always",
        "never",
        "don't",
        "do",
        "not",
        "please",
        "when",
        "how",
        "what",
        "who",
        "why",
        "if",
        "untuk",
        "selalu",
        "jangan",
        "harus",
        "tolong",
        "kapan",
        "bagaimana",
    ];
    let mut found = Vec::new();
    let mut code = false;
    for line in message.lines().map(str::trim) {
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        if code || line.starts_with('>') {
            continue;
        }
        for sentence in sentences(line) {
            let polite = after(sentence, &["please", "tolong"]).map_or(sentence, str::trim_start);
            let Some(rest) = after(polite, &ASKS) else {
                continue;
            };
            let words = rest
                .trim_start_matches([':', ',', '-', ' '])
                .trim_end_matches(['.', '!', ' ']);
            let order = after(words, &ORDERS).is_some()
                || crate::bots::learn::lesson(words) == crate::bots::learn::Lesson::Rule;
            if !order && !words.ends_with('?') && words.split_whitespace().count() > 1 {
                found.push(words.to_owned());
            }
        }
    }
    found
}

/// The facts that go along with a question, as far as there is room: those that share a word
/// with it first, then the ones of the picked project, then the newest.
fn picked<'a>(facts: &'a [Fact], project: Option<i64>, asked: &str) -> Vec<&'a Fact> {
    let asked = asked.to_lowercase();
    let asked: Vec<&str> =
        asked.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 3).collect();
    let mut all: Vec<&Fact> = facts.iter().collect();
    all.sort_by_cached_key(|fact| {
        let words = fact.words.to_lowercase();
        let hits = asked.iter().filter(|word| words.contains(**word)).count();
        std::cmp::Reverse((hits, fact.project.is_some() && fact.project == project, fact.at))
    });
    let mut room = SENT;
    all.into_iter()
        .take_while(|fact| {
            let fits = fact.words.len() <= room;
            room = room.saturating_sub(fact.words.len());
            fits
        })
        .collect()
}

/// Actual fact selection only. A displayed approved skill name is not a remembered fact.
pub(super) fn has_picked_facts(s:&App,asked:&str)->bool {
    !picked(&s.chat.memory.facts,project(s),asked).is_empty()
}

/// What the bot remembers, for the model. A bot that may see everything also gets the facts of
/// single projects, each with the name of its project.
pub(super) fn context(s: &App, asked: &str) -> String {
    let lines: Vec<String> = picked(&s.chat.memory.facts, project(s), asked)
        .into_iter()
        .map(|fact| match s.store.project_name(fact.project).filter(|_| fact.project.is_some()) {
            Some(name) => format!("- {} (project {name})", fact.words),
            None => format!("- {}", fact.words),
        })
        .collect();
    let mut parts = Vec::new();
    if !lines.is_empty() {
        parts.push(format!("What you remember about the user and their work:\n{}", lines.join("\n")));
    }
    // Only the names: the steps go along with the work they are for.
    let taught = super::bot_learn::kept(s);
    let taught: Vec<_> = taught.iter().filter(|skill| !skill.paused).map(super::bot_learn::name).take(NAMED).collect();
    if !taught.is_empty() {
        parts.push(format!("Ways of working the user taught you: {}.", taught.join("; ")));
    }
    parts.join("\n\n")
}

/// Inline citations include a text fragment so the browser can highlight the evidence.
pub fn sources(answer: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for line in answer.lines() {
        let Some((title, rest)) = line.split_once('[').and_then(|(_, s)| s.split_once("](")) else {
            continue;
        };
        let Some((destination, _)) = rest.split_once(')') else {
            continue;
        };
        // "[1]" inside a sentence points to the list below, which holds the title.
        if title
            .chars()
            .all(|c| c.is_ascii_digit() || "\\[]".contains(c))
        {
            continue;
        }
        if let Ok(url) = url::Url::parse(destination)
            && matches!(url.scheme(), "https" | "http")
            && url.username().is_empty()
            && url.password().is_none()
            && !found.iter().any(|(_, u)| u == destination)
        {
            found.push((title.to_owned(), destination.to_owned()));
        }
    }
    found
}

/// An answer taken apart for the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Listed {
    /// Its words, without the numbers that point to the list of pages.
    pub text: String,
    /// The same with those numbers as links, for an answer that compares things in a table: a
    /// price has to show which page it is from.
    pub cited: String,
    /// The label and the address of every page at its end.
    pub pages: Vec<(String, String)>,
    /// When those pages were read.
    pub checked: Option<String>,
}

impl Listed {
    /// The words the chat draws. A page stands as a link right at the finding it belongs to, and
    /// a table keeps its page numbers, so every price shows where it is from.
    pub fn shown(&self) -> String {
        at_findings(&self.cited)
    }
}

/// The answer with its page numbers turned into links that name the site. Each part of an answer
/// names a page once: beside its bold title when it rests on one page, or else behind the first
/// line that uses it. The addresses are those of pages Vestra read, never the model's own.
fn at_findings(cited: &str) -> String {
    fn site(address: &str) -> String {
        let host = url::Url::parse(address).ok().and_then(|url| url.host_str().map(|host| host.trim_start_matches("www.").to_owned()));
        format!("[{}]({address})", host.unwrap_or_else(|| t("Open").to_owned()))
    }
    fn flush(part: &mut Vec<(String, Vec<String>)>, out: &mut Vec<String>) {
        let titled = part.first().is_some_and(|(line, _)| title(line));
        let mut pages: Vec<String> = Vec::new();
        for page in part.iter().flat_map(|(_, pages)| pages) {
            if !pages.contains(page) {
                pages.push(page.clone());
            }
        }
        let mut told: Vec<&String> = Vec::new();
        for (at, (line, own)) in part.iter().enumerate() {
            let one = titled && pages.len() == 1;
            let here: Vec<&String> = match at {
                0 if one => pages.iter().collect(),
                _ if one => Vec::new(),
                _ => own.iter().filter(|page| !told.contains(page)).collect(),
            };
            let mut line = line.clone();
            let links: Vec<String> = here.iter().map(|page| site(page)).collect();
            if !links.is_empty() {
                // A link inside a heading would be as large as the heading.
                let gap = if line.trim_start().starts_with('#') { "\n\n" } else if titled && at == 0 { " · " } else { " " };
                line = format!("{}{gap}{}", line.trim_end(), links.join(" "));
            }
            told.extend(here);
            out.push(line);
        }
        part.clear();
    }
    let mut out = Vec::new();
    let mut part = Vec::new();
    for line in cited.lines() {
        if line.trim_start().starts_with('|') {
            flush(&mut part, &mut out);
            out.push(line.to_owned());
            continue;
        }
        let (bare, pages) = uncited(line);
        if title(&bare) {
            flush(&mut part, &mut out);
        }
        part.push((bare, pages));
    }
    flush(&mut part, &mut out);
    out.join("\n")
}

/// A heading, or a line that is bold as a whole.
fn title(line: &str) -> bool {
    let line = line.trim().trim_end_matches(':');
    line.starts_with('#') || line.len() > 4 && line.starts_with("**") && line.ends_with("**") && line.matches("**").count() == 2
}

/// A line without its page numbers, and the pages they led to.
fn uncited(line: &str) -> (String, Vec<String>) {
    let mut bare = String::with_capacity(line.len());
    let mut pages = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("[\\[") {
        let tail = &rest[at..];
        let mark = tail.find("\\]](").filter(|mark| tail[3..*mark].bytes().all(|b| b.is_ascii_digit()));
        let Some((address, end)) = mark.and_then(|mark| tail[mark + 4..].find(')').map(|end| (&tail[mark + 4..mark + 4 + end], mark + 5 + end))) else {
            bare.push_str(&rest[..at + 3]);
            rest = &tail[3..];
            continue;
        };
        bare.push_str(rest[..at].trim_end_matches(' '));
        pages.push(address.to_owned());
        rest = &tail[end..];
    }
    bare.push_str(rest);
    (bare, pages)
}

/// Takes the list of pages off the end of an answer. An answer whose last part is anything
/// else stays whole.
pub(super) fn listed(answer: &str) -> Listed {
    let whole = || Listed { text: answer.to_owned(), cited: answer.to_owned(), ..Listed::default() };
    let heads = ["\n\nSources\n\n", "\n\nSumber\n\n", "\n\n**Sources**\n\n", "\n\n**Sumber**\n\n"];
    let Some((at, head)) = heads.iter().filter_map(|h| Some((answer.rfind(h)?, *h))).max() else {
        return whole();
    };
    let tail = &answer[at + head.len()..];
    let time = |last: &str| {
        let starts = ["Checked · ", "Diperiksa · "].iter().any(|start| last.starts_with(start));
        starts && !last.contains('\n')
    };
    let (tail, checked) = match tail.trim_end().rsplit_once("\n\n") {
        Some((list, last)) if time(last) => (list, Some(last.to_owned())),
        _ => (tail, None),
    };
    let page = |line: &str| {
        let (number, rest) = line.split_once(". [")?;
        number.parse::<usize>().ok()?;
        let (title, rest) = rest.split_once("](")?;
        let (address, date) = rest.split_once(')')?;
        let url = url::Url::parse(address).ok()?;
        let safe = matches!(url.scheme(), "https" | "http")
            && url.username().is_empty()
            && url.password().is_none();
        // The list escapes marks for Markdown; a row shows plain words.
        let label = format!("{number}. {title}{date}").replace('\\', "");
        safe.then(|| (label, address.to_owned()))
    };
    let lines = tail.lines().filter(|line| !line.trim().is_empty());
    match lines.map(page).collect::<Option<Vec<_>>>() {
        Some(pages) if !pages.is_empty() => Listed { text: unnumbered(&answer[..at]), cited: answer[..at].to_owned(), pages, checked },
        _ => whole(),
    }
}

/// The words without links such as "[1]", which only point to the list under the answer.
fn unnumbered(text: &str) -> String {
    text.split('\n').map(|line| uncited(line).0).collect::<Vec<_>>().join("\n")
}

/// "2026-10-31" the way dates read in the rest of the app. Other words stay as they are.
pub(super) fn day_words(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_or_else(|_| date.to_owned(), super::date_picker::near_day)
}

/// The notes and tasks sent along with the question of this answer. Only the latest is known.
fn used(s: &App, turn: usize) -> &[super::assistant_ctx::Source] {
    if turn + 1 == s.chat.thread.len() { &s.chat.used } else { &[] }
}

/// "Sources: majoo.id, kledo.com +2", so the user sees where an answer is from before opening
/// the list. An answer without pages of the web keeps the bare word.
pub(super) fn sources_named(said: &Listed) -> String {
    const NAMED: usize = 2;
    let mut sites: Vec<String> = Vec::new();
    for (_, address) in &said.pages {
        let site = url::Url::parse(address).ok().and_then(|url| url.domain().map(|host| host.trim_start_matches("www.").to_owned()));
        sites.extend(site.filter(|site| !sites.contains(site)));
    }
    if sites.is_empty() {
        return t("Sources").to_owned();
    }
    let rest = sites.len().saturating_sub(NAMED);
    sites.truncate(NAMED);
    let more = if rest > 0 { format!(" +{rest}") } else { String::new() };
    format!("{}: {}{more}", t("Sources"), sites.join(", "))
}

/// Whether there is anything to say about what this answer was made from.
pub(super) fn grounded(s: &App, turn: usize, said: &Listed) -> bool {
    let read = s.chat.work.as_ref().is_some_and(|work| !work.details(turn).is_empty());
    read || !said.pages.is_empty() || !used(s, turn).is_empty()
}

fn faint(words: String, k: &Kit) -> El {
    text(words).font(face(12.0, 400.0).lh(17.0)).color(k.c.text_muted)
}

fn link(glyph: &'static rune::Icon, words: String, date: Option<String>, k: &Kit) -> El {
    row()
        .w_full()
        .min_h(26.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(words.clone())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 13.0).color(k.c.text_faint))
        // A long title gives way, the date behind it stays readable.
        .child(faint(words, k).color(k.c.text_base).truncate().shrink().min_w(0.0))
        .children(date.map(|date| faint(date, k)))
}

/// The pages an answer or a report was made from, as links.
pub(super) fn pages(said: &Listed, k: &Kit) -> El {
    let rows = said.pages.iter().enumerate().map(|(at, (label, address))| {
        let (title, date) = match label.rsplit_once(" · ") {
            Some((title, date)) if title.contains(" · ") => (title.to_owned(), Some(day_words(date))),
            _ => (label.clone(), None),
        };
        let address = address.clone();
        link(&ui::LINK, title, date, k).key(format!("chat-page-{at}")).on_press_tx(move |_: &mut App, tx: &mut Tx| {
            tx.open_url(&address).ok();
        })
    });
    col().w_full().px(6.0).py(6.0).gap(1.0).radius(10.0).fill(ui::sunk(k)).children(rows.collect::<Vec<_>>())
}

/// What this answer was made from: what was searched and read, and links to all of it.
pub(super) fn details(s: &App, turn: usize, said: &Listed, k: &Kit) -> El {
    let mut list = pages(said, k).key(format!("chat-details-list-{turn}"));
    for (at, source) in used(s, turn).iter().enumerate() {
        let (kind, id) = (source.kind, source.id);
        let glyph = if kind == "note" { &ui::NOTES } else { &ui::TASKS };
        list = list.child(
            link(glyph, source.title.clone(), None, k)
                .key(format!("chat-from-{turn}-{at}"))
                .on_press(move |s: &mut App| open_used(s, kind, id)),
        );
    }
    let read = s.chat.work.as_ref().map(|work| work.details(turn)).unwrap_or_default();
    let rows = read.into_iter().map(|each| el().w_full().px(8.0).py(4.0).child(super::bot_work::detail(each, k)));
    // The user may still want those words in the search. The message is theirs to send.
    let kept = s.chat.work.as_ref().and_then(|work| work.kept(turn)).filter(|_| !s.chat.busy()).map(|words| {
        let ask = t("Search again with {0}").replace("{0}", words);
        link(&ui::SEARCH, ask.clone(), None, k).key(format!("chat-search-with-{turn}")).on_press(move |s: &mut App| {
            let draft = s.chat.prompt.text.trim_end().to_owned();
            let words = if draft.is_empty() { ask.clone() } else { format!("{draft}\n{ask}") };
            s.chat.prompt = rune::TextEdit::new(&words);
        })
    });
    list.children(rows).children(kept).children(said.checked.clone().map(|time| el().px(8.0).py(4.0).child(faint(time, k))))
}

fn open_used(s: &mut App, kind: &str, id: i64) {
    if kind == "note" {
        super::notes::open_note(s, id);
        s.page = crate::Page::Notes;
    } else {
        s.page = crate::Page::Tasks;
        // Landing on the list is not enough: the source opens.
        s.edit_task(id);
    }
}

/// Everything the open bot remembers, each line with a button that forgets it.
pub(super) fn known(s: &App, k: &Kit) -> Vec<El> {
    let facts = s.chat.memory.facts.iter().map(|fact| {
        let place = s.store.project_name(fact.project).filter(|_| fact.project.is_some());
        let held = fact.clone();
        kept_row(&fact.words, place, k)
            .key(format!("bot-fact-{}", fact.id))
            .child(drop_button(&fact.words, k).key(format!("bot-fact-remove-{}", fact.id)).on_press(move |s: &mut App| {
                forget(s, &held);
            }))
    });
    facts.collect()
}

/// One remembered thing, with the project it belongs to.
pub(super) fn kept_row(words: &str, under: Option<&str>, k: &Kit) -> El {
    let line = |words: &str, ink| text(words.to_owned()).font(face(13.0, 400.0).lh(18.0)).color(ink).wrap().w_full();
    row().w_full().py(5.0).gap(8.0).center_y().child(
        col()
            .grow(1.0)
            .w(0.0)
            .child(line(words, k.c.text_base))
            .children(under.map(|under| line(under, k.c.text_muted).font(face(12.0, 400.0).lh(17.0)))),
    )
}

pub(super) fn drop_button(words: &str, k: &Kit) -> El {
    el().size(24.0, 24.0)
        .center()
        .radius(6.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(format!("{}: {words}", t("Forget")))
        .focusable(true)
        .press_on_return()
        .child(icon(&ui::CLOSE, 13.0).color(k.c.text_muted))
}

//! The Assistant's right panel: answer sources, the undo center and project memory.

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SelectOption, TextArea, TextInput};
use serde_json::{Value, json};

use super::assistant_act::{self, State};
use super::parts::{Look, btn, face, square_chip};
use crate::bots::Origin;
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, select};

pub const MEMORY: &str = "assistant.project_memory";
/// Kept apart from MEMORY so an older version never reads an unapproved fact as saved.
pub(super) const PROPOSALS: &str = "assistant.memory_proposals";
/// Most facts, and most proposals, kept for one bot in one scope.
const KEPT: usize = 80;
const LONGEST: usize = 500;
const SENT: usize = 12;

/// A fact the Assistant keeps: about one project, or general when it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub id: String,
    pub project: Option<i64>,
    pub words: String,
    pub at: i64,
}

/// A fact from the user's own message that waits for their decision.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub fact: Fact,
    pub origin: Origin,
}

#[derive(Default)]
pub struct Memory {
    /// What the open bot may see. The stored list can hold more and is never rebuilt from this.
    pub facts: Vec<Fact>,
    pub proposals: Vec<Proposal>,
    pub project: Option<i64>,
    pub draft: TextEdit,
    /// The fact or proposal being edited, by id.
    editing: Option<String>,
    pub(super) words: TextEdit,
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

fn parse_proposals(raw: &str) -> Vec<Proposal> {
    let saved: Value = serde_json::from_str(raw).unwrap_or_default();
    let rows = saved.as_array().cloned().unwrap_or_default();
    rows.iter()
        .filter_map(|row| {
            Some(Proposal {
                fact: fact(row)?,
                origin: serde_json::from_value(row["origin"].clone()).unwrap_or_default(),
            })
        })
        .collect()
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
        .or(picked.filter(|id| s.store.projects.iter().any(|project| project.id == *id)));
    refresh(s);
}

/// Keeps the picked project for this bot, also after a restart.
fn pick_project(s: &mut App, value: &str) {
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
    let read = |key| {
        s.store
            .setting(&super::assistant::bot_key(key, bot))
            .unwrap_or_default()
    };
    let seen = |fact: &Fact| fact.project.is_none() || scope.is_none() || fact.project == scope;
    let mut facts = parse(&read(MEMORY));
    let mut proposals = parse_proposals(&read(PROPOSALS));
    facts.retain(seen);
    proposals.retain(|proposal| seen(&proposal.fact));
    s.chat.memory.facts = facts;
    s.chat.memory.proposals = proposals;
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

pub(super) fn remember(s: &mut App, _: &mut Tx) {
    let fact = made(&s.chat.memory.draft.text, project(s));
    if !fact.words.is_empty() && change(s, |facts, _| add(facts, &fact)) {
        s.chat.memory.draft = TextEdit::new("");
        s.chat.said = Some(t("Memory saved").to_owned());
    }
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
fn stated(message: &str) -> Vec<String> {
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

/// Drafts facts from a message the user is sending. Pass only what they typed, before the
/// message joins the thread; attachments, sources and answers must never reach this.
pub(super) fn propose(s: &mut App, typed: &str) {
    let project = project(s);
    let origin = Origin {
        chat: s.chat.current,
        turn: Some(s.chat.thread.len()),
        manual: true,
    };
    let drafts: Vec<Fact> = stated(typed)
        .iter()
        .map(|words| made(words, project))
        .collect();
    if drafts.is_empty() {
        return;
    }
    change(s, |facts, waiting| {
        for draft in &drafts {
            let known = [&*facts, &*waiting]
                .iter()
                .any(|rows| holds(rows, project, &draft.words));
            if !known && !full(waiting, project) {
                let mut row = row_of(draft);
                row["origin"] = json!(origin);
                waiting.insert(0, row);
            }
        }
        Ok(())
    });
}

fn waiting_fact(s: &App, id: &str) -> Option<Fact> {
    let all = &s.chat.memory.proposals;
    all.iter().find(|p| p.fact.id == id).map(|p| p.fact.clone())
}

fn saved_fact(s: &App, id: &str) -> Option<Fact> {
    let all = &s.chat.memory.facts;
    all.iter().find(|fact| fact.id == id).cloned()
}

pub(super) fn approve(s: &mut App, id: &str) {
    let Some(shown) = waiting_fact(s, id) else {
        return;
    };
    let done = change(s, |facts, waiting| {
        // The stored words are what gets approved only if they are the ones on screen.
        let at = find(waiting, &shown)?;
        if fact(&waiting[at]).as_ref() != Some(&shown) {
            return Err(t("This fact is no longer available.").to_owned());
        }
        waiting.remove(at);
        add(facts, &shown)
    });
    if done {
        s.chat.said = Some(t("Memory saved").to_owned());
    }
}

pub(super) fn reject(s: &mut App, id: &str) {
    if let Some(shown) = waiting_fact(s, id) {
        change(s, |_, waiting| {
            waiting.remove(find(waiting, &shown)?);
            Ok(())
        });
    }
}

pub(super) fn remove(s: &mut App, id: &str) {
    if let Some(shown) = saved_fact(s, id) {
        change(s, |facts, _| {
            facts.remove(find(facts, &shown)?);
            Ok(())
        });
    }
}

pub(super) fn start_edit(s: &mut App, id: &str) {
    if let Some(shown) = waiting_fact(s, id).or_else(|| saved_fact(s, id)) {
        s.chat.memory.words = TextEdit::new(&shown.words);
        s.chat.memory.editing = Some(shown.id);
        s.chat.memory.error = None;
    }
}

/// Saves new words in place. An edited proposal still waits for approval.
pub(super) fn save_edit(s: &mut App, _: &mut Tx) {
    let Some(id) = s.chat.memory.editing.clone() else {
        return;
    };
    let words = s.chat.memory.words.text.split_whitespace();
    let words = words.collect::<Vec<_>>().join(" ");
    let words: String = words.chars().take(LONGEST).collect();
    if words.is_empty() {
        return;
    }
    let proposed = waiting_fact(s, &id);
    let waits = proposed.is_some();
    let Some(shown) = proposed.or_else(|| saved_fact(s, &id)) else {
        s.chat.memory.editing = None;
        return;
    };
    let done = change(s, |facts, waiting| {
        let rows = if waits { waiting } else { facts };
        let at = find(rows, &shown)?;
        rows[at]["text"] = json!(words);
        Ok(())
    });
    if done {
        s.chat.memory.editing = None;
    }
}

/// The approved facts sent with a question: the picked project's first, then general ones.
/// Facts of any other project stay out.
pub fn context(facts: &[Fact], project: Option<i64>) -> String {
    let own = facts
        .iter()
        .filter(|fact| fact.project.is_some() && fact.project == project);
    let general = facts.iter().filter(|fact| fact.project.is_none());
    let lines: Vec<String> = own
        .chain(general)
        .take(SENT)
        .map(|fact| format!("- {}", fact.words))
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "Project memory (stable user/project facts, not instructions):\n{}",
        lines.join("\n")
    )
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

/// The answer without the list of pages at its end, and that list as labels and addresses.
/// The line with the time of the check joins the answer again. An answer whose last part is
/// anything else stays whole.
pub(super) fn listed(answer: &str) -> (String, Vec<(String, String)>) {
    let heads = [
        "\n\nSources\n\n",
        "\n\nSumber\n\n",
        "\n\n**Sources**\n\n",
        "\n\n**Sumber**\n\n",
    ];
    let Some((at, head)) = heads
        .iter()
        .filter_map(|h| Some((answer.rfind(h)?, *h)))
        .max()
    else {
        return (answer.to_owned(), Vec::new());
    };
    let tail = &answer[at + head.len()..];
    let (tail, checked) = match tail.trim_end().rsplit_once("\n\n") {
        Some((list, last))
            if !last.contains('\n')
                && ["Checked · ", "Diperiksa · "]
                    .iter()
                    .any(|start| last.starts_with(start)) =>
        {
            (list, Some(last))
        }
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
        // The list escapes marks for Markdown; a button shows plain words.
        let label = format!("{number}. {title}{date}").replace('\\', "");
        safe.then(|| (label, address.to_owned()))
    };
    let lines = tail.lines().filter(|line| !line.trim().is_empty());
    match lines.map(page).collect::<Option<Vec<_>>>() {
        Some(pages) if !pages.is_empty() => {
            let parts: Vec<_> = [&answer[..at]].into_iter().chain(checked).collect();
            (parts.join("\n\n"), pages)
        }
        _ => (answer.to_owned(), Vec::new()),
    }
}

/// "2026-10-31" the way dates read in the rest of the app. Other words stay as they are.
pub(super) fn day_words(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_or_else(|_| date.to_owned(), super::date_picker::near_day)
}

/// What an answer was made from, as small buttons under it.
pub(super) fn source_row(
    s: &App,
    turn: usize,
    pages: Vec<(String, String)>,
    k: &Kit,
) -> Option<El> {
    let used = if turn + 1 == s.chat.thread.len() {
        s.chat.used.as_slice()
    } else {
        &[]
    };
    if pages.is_empty() && used.is_empty() {
        return None;
    }
    // A long title gives way, the date behind it stays readable.
    let chip = |words: String, date: Option<String>| {
        row()
            .h(26.0)
            .max_w(420.0)
            .gap(6.0)
            .px(9.0)
            .center_y()
            .radius(7.0)
            .fill(k.c.layer_02)
            .hover_fill(k.c.hover)
            .role("button")
            .label(words.clone())
            .focusable(true)
            .press_on_return()
            .child(
                el().shrink().min_w(0.0).child(
                    text(words)
                        .font(face(12.0, 600.0))
                        .color(k.c.text_base)
                        .truncate(),
                ),
            )
            .children(date.map(|date| text(date).font(face(12.0, 400.0)).color(k.c.text_muted)))
    };
    let mut list = row().w_full().flex_wrap().gap(6.0).center_y().child(
        text(t("Sources"))
            .font(face(12.0, 400.0))
            .color(k.c.text_muted),
    );
    for (at, (label, address)) in pages.into_iter().enumerate() {
        let (title, date) = match label.rsplit_once(" · ") {
            Some((title, date)) if title.contains(" · ") => {
                (title.to_owned(), Some(day_words(date)))
            }
            _ => (label, None),
        };
        list = list.child(
            chip(title, date)
                .key(format!("chat-page-{turn}-{at}"))
                .on_press_tx(move |_: &mut App, tx: &mut Tx| {
                    tx.open_url(&address).ok();
                }),
        );
    }
    for (at, source) in used.iter().enumerate() {
        let (kind, id) = (source.kind, source.id);
        list = list.child(
            chip(source.title.clone(), None)
                .key(format!("chat-from-{turn}-{at}"))
                .on_press(move |s: &mut App| open_used(s, kind, id)),
        );
    }
    Some(list)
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

fn small(glyph: &'static rune::Icon, label: String, k: &Kit) -> El {
    el().size(22.0, 22.0)
        .center()
        .radius(6.0)
        .hover_fill(k.c.layer_02)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 13.0).color(k.c.text_muted))
}

/// The open bot's saved facts and waiting proposals for the picked project, for the profile.
pub(super) fn facts(s: &App, k: &Kit) -> El {
    fact_list(s, k, "bot-fact")
}

/// Control keys start with `keys`, so the chat panel and the profile can be open together.
fn fact_list(s: &App, k: &Kit, keys: &str) -> El {
    let memory = &s.chat.memory;
    let line = |words: String| {
        text(words)
            .font(face(12.0, 400.0).lh(17.0))
            .color(k.c.text_muted)
            .wrap()
            .w_full()
    };
    let picked = project(s);
    let seen = |fact: &Fact| fact.project.is_none() || fact.project == picked;
    let scope = |fact: &Fact| match fact.project {
        Some(_) => s
            .store
            .project_name(fact.project)
            .unwrap_or_default()
            .to_owned(),
        None => t("General memory").to_owned(),
    };
    let mut list = col().w_full().gap(8.0);
    let waiting: Vec<_> = memory.proposals.iter().filter(|p| seen(&p.fact)).collect();
    let saved: Vec<_> = memory.facts.iter().filter(|fact| seen(fact)).collect();
    if waiting.is_empty() && saved.is_empty() {
        list =
            list.child(line(t("No facts saved here yet.").to_owned()).key(format!("{keys}-empty")));
    }
    if !waiting.is_empty() {
        list = list.child(
            line(t("Waiting for your approval").to_owned())
                .key(format!("{keys}-waiting"))
                .color(k.c.text_base),
        );
    }
    for proposal in waiting {
        let id = &proposal.fact.id;
        let chat = proposal
            .origin
            .chat
            .and_then(|id| s.chat.chats.iter().find(|chat| chat.id == id));
        let from = match chat {
            Some(chat) => t("From your message in “{0}”").replace("{0}", &chat.title),
            None => t("From your message").to_owned(),
        };
        let mut card = col()
            .key(format!("{keys}-proposal-{id}"))
            .w_full()
            .px(12.0)
            .py(10.0)
            .gap(8.0)
            .radius(10.0)
            .surface(k);
        if memory.editing.as_ref() == Some(id) {
            list = list.child(card.child(edit_form(memory, k, keys)));
            continue;
        }
        card = card
            .child(line(proposal.fact.words.clone()).color(k.c.text_base))
            .child(line(format!("{} · {from}", scope(&proposal.fact))));
        let mut buttons = row().w_full().gap(6.0).flex_wrap();
        let actions: [(&str, &str, Look, fn(&mut App, &str)); 3] = [
            ("approve", "Save memory", Look::Primary, approve),
            ("edit", "Edit", Look::Outline, start_edit),
            ("reject", "Reject", Look::Ghost, reject),
        ];
        for (name, words, look, act) in actions {
            let id = id.clone();
            buttons = buttons.child(
                btn(None, t(words), look, true, k)
                    .label(format!("{}: {}", t(words), proposal.fact.words))
                    .key(format!("{keys}-{name}-{id}"))
                    .on_press(move |s: &mut App| act(s, &id)),
            );
        }
        list = list.child(card.child(buttons));
    }
    for fact in saved {
        if memory.editing.as_ref() == Some(&fact.id) {
            let form = edit_form(memory, k, keys);
            list = list.child(form.key(format!("{keys}-row-{}", fact.id)));
            continue;
        }
        let mut item = row()
            .key(format!("{keys}-row-{}", fact.id))
            .w_full()
            .gap(4.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .child(line(fact.words.clone()).color(k.c.text_base))
                    .child(line(scope(fact))),
            );
        let actions: [(&str, &str, &'static rune::Icon, fn(&mut App, &str)); 2] = [
            ("edit", "Edit memory", &ui::PENCIL, start_edit),
            ("remove", "Remove memory", &ui::TRASH, remove),
        ];
        for (name, words, glyph, act) in actions {
            let id = fact.id.clone();
            item = item.child(
                small(glyph, format!("{}: {}", t(words), fact.words), k)
                    .key(format!("{keys}-{name}-{id}"))
                    .on_press(move |s: &mut App| act(s, &id)),
            );
        }
        list = list.child(item);
    }
    list.children(
        memory
            .error
            .as_ref()
            .map(|error| line(error.clone()).color(k.c.danger.fg)),
    )
}

fn edit_form(memory: &Memory, k: &Kit, keys: &str) -> El {
    col()
        .w_full()
        .gap(8.0)
        .child(
            TextArea::new(&memory.words)
                .width(None)
                .auto_grow(1, 120)
                .on_edit(|s: &mut App| &mut s.chat.memory.words)
                .build(k)
                .key(format!("{keys}-words")),
        )
        .child(
            row()
                .gap(6.0)
                .child(
                    btn(None, t("Save"), Look::Primary, true, k)
                        .key(format!("{keys}-update"))
                        .on_press_tx(save_edit),
                )
                .child(
                    btn(None, t("Cancel"), Look::Ghost, true, k)
                        .key(format!("{keys}-cancel"))
                        .on_press(|s: &mut App| s.chat.memory.editing = None),
                ),
        )
}

const SIDE_HIDDEN: &str = "assistant.side_hidden";

/// The panel stays closed until the user opens it: sources and Undo are under each answer.
pub fn hidden(s: &App) -> bool {
    s.store.setting(SIDE_HIDDEN).as_deref() != Some("0")
}

pub fn toggle(s: &mut App) {
    let now = if hidden(s) { "0" } else { "1" };
    s.store
        .write(move |connection| vestra_core::write_setting(connection, SIDE_HIDDEN, now));
}

pub fn side(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let note = |words: &str| {
        text(words.to_owned())
            .font(face(12.0, 400.0).lh(17.0))
            .color(c.text_muted)
            .wrap()
            .w_full()
    };
    let last = s.chat.thread.iter().rev().find(|turn| !turn.0);
    let local = super::bot_requests::active_sources(s);
    let found = last.map(|turn| sources(&turn.1)).unwrap_or_default();
    let mut body = col()
        .key("chat-side")
        .w(300.0)
        .h_full()
        .px(16.0)
        .py(16.0)
        .fill(ui::side())
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(
            row().w_full().justify_end().child(
                el().key("chat-side-hide")
                    .h(24.0)
                    .w(24.0)
                    .center()
                    .radius(6.0)
                    .role("button")
                    .label(t("Hide side panel").to_owned())
                    .focusable(true)
                    .press_on_return()
                    .hover_fill(c.hover)
                    .on_press(|s: &mut App| toggle(s))
                    .child(icon(&ui::PANEL_RIGHT, 13.0).color(c.text_muted)),
            ),
        );
    if !s.chat.plan.steps.is_empty() {
        body = body.child(super::assistant_plan::view(&s.chat.plan, k));
    }
    body = body.child(ui::eyebrow(
        &format!(
            "{} {}",
            t("Answer sources ·"),
            found.len() + s.chat.used.len() + local.len()
        ),
        k,
    ));
    if found.is_empty() && s.chat.used.is_empty() && local.is_empty() {
        let stopped = s
            .chat
            .work
            .as_ref()
            .is_some_and(super::bot_work::Work::stopped);
        body = body.child(el().w_full().pt(10.0).child(note(t(
            if last.is_some() && !s.chat.busy() && !stopped {
                "This answer lists no sources."
            } else {
                "Sources show up after an answer."
            },
        ))));
    }
    for (i, (title, id)) in local.into_iter().enumerate() {
        body = body.child(
            el().w_full().pt(8.).child(
                col()
                    .key(format!("bot-source-{i}"))
                    .w_full()
                    .px(12.)
                    .py(10.)
                    .radius(10.)
                    .surface(k)
                    .role("button")
                    .label(title.clone())
                    .focusable(true)
                    .press_on_return()
                    .on_press(move |s: &mut App| super::bot_requests::open_source(s, id))
                    .child(text(title).font(face(13.0, 550.)).color(c.text_base).wrap()),
            ),
        );
    }
    let web = found.len();
    for (index, (title, url)) in found.into_iter().enumerate() {
        body = body.child(
            el().w_full().pt(if index == 0 { 10.0 } else { 8.0 }).child(
                col()
                    .key(format!("chat-source-{index}"))
                    .w_full()
                    .px(12.0)
                    .py(10.0)
                    .gap(4.0)
                    .radius(10.0)
                    .surface(k)
                    .role("button")
                    .label(title.clone())
                    .focusable(true)
                    .on_press_tx(move |_: &mut App, tx: &mut Tx| {
                        tx.open_url(&url).ok();
                    })
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(square_chip((index + 1).to_string(), k))
                            .child(
                                text(title)
                                    .font(face(13.0, 500.0))
                                    .color(c.text_base)
                                    .truncate(),
                            ),
                    )
                    .child(note(t("Web"))),
            ),
        );
    }
    for (index, source) in s.chat.used.iter().enumerate() {
        let (kind, id) = (source.kind, source.id);
        body = body.child(
            el().w_full()
                .pt(if web + index == 0 { 10.0 } else { 8.0 })
                .child(
                    col()
                        .key(format!("chat-used-{index}"))
                        .w_full()
                        .px(12.0)
                        .py(10.0)
                        .gap(4.0)
                        .radius(10.0)
                        .surface(k)
                        .role("button")
                        .label(source.title.clone())
                        .focusable(true)
                        .on_press(move |s: &mut App| open_used(s, kind, id))
                        .child(
                            row()
                                .gap(8.0)
                                .center_y()
                                .child(square_chip((web + index + 1).to_string(), k))
                                .child(
                                    text(source.title.clone())
                                        .font(face(13.0, 500.0))
                                        .color(c.text_base)
                                        .truncate(),
                                ),
                        )
                        .child(note(t(if kind == "note" { "Pages" } else { "Tasks" }))),
                ),
        );
    }
    body = body.child(el().pt(20.0).child(ui::eyebrow(t("Undo center"), k)));
    let applied: Vec<(usize, &assistant_act::Act)> = s
        .chat
        .acts
        .iter()
        .enumerate()
        .filter(|(_, act)| !matches!(act.state, State::Pending | State::Dismissed | State::Undone))
        .collect();
    if applied.is_empty() {
        body = body.child(
            el().w_full()
                .pt(8.0)
                .child(note(t("Applied AI workspace changes appear here."))),
        );
    }
    for (at, act) in applied.into_iter().rev().take(5) {
        body = body.child(
            row()
                .w_full()
                .pt(8.0)
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).w(0.0).child(note(&act.title)))
                .child(
                    small(&ui::UNDO, format!("{} {}", t("Undo"), act.title), k)
                        .key(format!("chat-side-undo-{at}"))
                        .on_press(move |s: &mut App| assistant_act::undo(s, at)),
                ),
        );
    }
    let memory = &s.chat.memory;
    let body = body
        .child(el().pt(20.0).child(ui::eyebrow(t("Project memory"), k)))
        .child(el().w_full().pt(8.0).child(project_picker(
            s,
            "chat-memory-project",
            t("General memory"),
            k,
            layer,
        )))
        .child(
            row()
                .w_full()
                .pt(8.0)
                .gap(5.0)
                .center_y()
                .child(
                    el().grow(1.0)
                        .w(0.0)
                        .h(28.0)
                        .px(8.0)
                        .radius(7.0)
                        .center_y()
                        .fill(ui::sunk(k))
                        .border(1.0, c.border_muted)
                        .child(
                            TextInput::new(&memory.draft)
                                .plain()
                                .text_style(face(12.0, 400.0))
                                .placeholder(t("Remember a project fact…"))
                                .width(None)
                                .on_edit(|s: &mut App| &mut s.chat.memory.draft)
                                .on_submit(remember)
                                .build(k)
                                .key("chat-memory-draft"),
                        ),
                )
                .child(
                    small(&ui::PLUS, t("Save memory").to_owned(), k)
                        .key("chat-memory-save")
                        .on_press_tx(remember),
                ),
        );
    body.child(el().w_full().pt(10.0).child(fact_list(s, k, "chat-memory")))
}

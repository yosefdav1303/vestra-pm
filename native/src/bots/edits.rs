//! Changing a routine with a plain sentence, and saying what the change means before it is
//! saved: other times, other search words, and whether more leaves this device than was approved.

use super::Job;
use super::hunt::Hunt;
use super::language::normalize;
use super::routine::{Ask, When};
use super::routine_words::retimed;
use crate::i18n::t;
use chrono::{DateTime, Local};

/// One thing that will be different.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub name: &'static str,
    pub before: String,
    pub after: String,
}

/// What a change of a routine does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Impact {
    pub changes: Vec<Change>,
    /// What will leave this device, or be read for it, that was not approved before.
    pub shared: Vec<String>,
}

impl Impact {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }
}

const ADD: &[&str] = &[
    "tambah", "tambahin", "tambahkan", "sertakan", "masukkan", "masukin", "cari juga", "juga cari", "add",
    "include", "also search for", "also search", "also include",
];
const DROP: &[&str] = &[
    "hapus", "hapusin", "buang", "hilangkan", "hilangin", "keluarkan", "jangan cari", "gak usah cari",
    "nggak usah cari", "tidak usah cari", "tanpa", "abaikan", "remove", "drop", "exclude", "leave out",
    "without", "ignore", "stop searching for",
];
const SWAP: &[&str] = &["ganti", "ubah", "change", "replace"];
const LEAD: &[&str] = &[
    "kata kunci", "kata pencarian", "pencarian", "topik", "keyword", "keywords", "search word", "search words",
    "topic", "the", "juga", "also",
];
const POLITE: &[&str] = &["tolong", "please", "dong", "ya", "coba", "terus", "lalu", "then", "dan", "and"];

/// The rest of `text` after one of `leads`, whichever case it was typed in.
fn after<'a>(text: &'a str, leads: &[&str]) -> Option<&'a str> {
    let text = text.trim_start();
    leads
        .iter()
        .filter_map(|lead| {
            let head = text.get(..lead.len())?;
            let rest = &text[lead.len()..];
            (head.eq_ignore_ascii_case(lead) && rest.starts_with(|c: char| c.is_whitespace() || c == ':')).then_some(rest)
        })
        .min_by_key(|rest| rest.len())
        .map(|rest| rest.trim_start_matches([':', ' ']).trim())
}

fn polite(mut text: &str) -> &str {
    while let Some(rest) = after(text, POLITE) {
        text = rest;
    }
    let mut text = text.trim().trim_end_matches(['.', ',', '!']);
    for end in [" ya", " dong", " aja", " saja", " please"] {
        text = text.strip_suffix(end).unwrap_or(text);
    }
    text.trim()
}

/// Whether a clause begins with something to do, so the "dan" before it joins two wishes and
/// not two names.
fn begins(text: &str) -> bool {
    let text = polite(text);
    [ADD, DROP, SWAP].iter().any(|list| after(text, list).is_some())
        || retimed(text, When::Days(1, 0)).is_some_and(|time| time.is_ok())
}

/// "Tambah Summit dan Front Arena, buang Calypso, jam 9" as three wishes.
fn clauses(words: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in words.split(['\n', ';']) {
        let mut rest = line;
        let mut held = String::new();
        loop {
            let cut = [", ", " dan ", " and ", " lalu ", " terus ", " then ", ". "]
                .iter()
                .filter_map(|mark| rest.to_ascii_lowercase().find(mark).map(|at| (at, mark.len())))
                .min();
            let Some((at, length)) = cut else {
                held.push_str(rest);
                break;
            };
            held.push_str(&rest[..at]);
            let next = &rest[at + length..];
            if begins(next) {
                found.push(std::mem::take(&mut held));
            } else {
                held.push_str(&rest[at..at + length]);
            }
            rest = next;
        }
        found.push(held);
    }
    found.into_iter().map(|part| polite(&part).to_owned()).filter(|part| !part.is_empty()).collect()
}

/// "Summit, Front Arena dan Guava" as three names.
pub(super) fn listed(words: &str) -> Vec<String> {
    let mut words = words;
    while let Some(rest) = after(words, LEAD) {
        words = rest;
    }
    let mut list = vec![words.to_owned()];
    for mark in [",", " dan ", " and ", " atau ", " or ", " & "] {
        list = list.iter().flat_map(|part| part.split(mark).map(str::to_owned).collect::<Vec<_>>()).collect();
    }
    let list = list.iter().map(|part| {
        let part = part.trim().trim_matches(['"', '“', '”', '\'', '.']);
        after(part, &["dan", "and", "atau", "or"]).unwrap_or(part).to_owned()
    });
    list.filter(|part| !part.is_empty()).collect()
}

/// Takes `name` out of a text without leaving a hole, wherever it stands as a word.
fn without(text: &str, name: &str) -> Option<String> {
    let (lower, wanted) = (text.to_lowercase(), name.to_lowercase());
    // Lowercase can change the length of a few letters, so cut only where both agree.
    if lower.len() != text.len() || wanted.is_empty() {
        return None;
    }
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    let at = lower.match_indices(&wanted).map(|(at, _)| at).find(|&at| {
        edge(lower[..at].chars().next_back()) && edge(lower[at + wanted.len()..].chars().next())
    })?;
    let (mut before, mut rest) = (&text[..at], &text[at + wanted.len()..]);
    if let Some(next) = rest.strip_prefix(", ") {
        rest = next;
    } else {
        for mark in [", dan ", ", and ", ", atau ", ", or ", " dan ", " and ", " atau ", " or ", ", "] {
            if let Some(kept) = before.strip_suffix(mark) {
                before = kept;
                break;
            }
        }
    }
    let joined = format!("{before}{rest}");
    Some(joined.split('\n').map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n"))
}

fn has(list: &str, name: &str) -> bool {
    normalize(list).contains(&normalize(name))
}

fn add(ask: &mut Ask, name: &str) {
    if let Some(hunt) = &mut ask.hunt {
        hunt.without.retain(|word| normalize(word) != normalize(name));
        if hunt.first.iter().chain(&hunt.about).any(|word| normalize(word) == normalize(name)) {
            return;
        }
        // A bare name finds everything, so its search says that it is about jobs too.
        let one = Hunt { first: vec![name.to_owned()], ..hunt.clone() };
        let line = super::hunt_words::searches(&one, crate::i18n::spoken(&ask.what) != Some(false)).pop();
        hunt.first.push(name.to_owned());
        if !has(&ask.what, name) {
            ask.what = format!("{} {}", closed(&ask.what), t("Also include: {0}.").replace("{0}", name));
        }
        let web = ask.web.get_or_insert_default();
        web.push_str(if web.trim().is_empty() { "" } else { "\n" });
        web.push_str(&line.unwrap_or_default());
        return;
    }
    let bullets = ask.what.lines().any(|line| line.trim_start().starts_with("- "));
    if !has(&ask.what, name) {
        ask.what = match bullets {
            true => format!("{}\n- {name}", ask.what.trim_end()),
            false => format!("{} {}", closed(&ask.what), t("Also include: {0}.").replace("{0}", name)),
        };
    }
    if let Some(web) = &mut ask.web
        && !web.lines().any(|line| normalize(line) == normalize(name))
    {
        web.push_str(if web.trim().is_empty() { "" } else { "\n" });
        web.push_str(name);
    }
}

/// A text that ends like a sentence, so another one can follow.
fn closed(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(['.', '!', '?', ':']) { text.to_owned() } else { format!("{text}.") }
}

fn drop(ask: &mut Ask, name: &str) {
    let wanted = normalize(name);
    if let Some(hunt) = &mut ask.hunt {
        hunt.first.retain(|word| normalize(word) != wanted);
        if !hunt.without.iter().chain(&hunt.about).any(|word| normalize(word) == wanted) {
            hunt.without.push(name.to_owned());
        }
        // The search for it goes with it.
        if let Some(web) = &ask.web {
            let left: Vec<&str> = web.lines().filter(|line| !has(line, name)).collect();
            if !left.is_empty() {
                ask.web = Some(left.join("\n"));
            }
        }
    }
    if let Some(web) = &ask.web {
        let left: Vec<String> = web
            .lines()
            .filter(|line| normalize(line) != wanted)
            .map(|line| without(line, name).unwrap_or_else(|| line.to_owned()))
            .filter(|line| !line.trim().is_empty())
            .collect();
        // The last search stays: a routine without one is another routine.
        if !left.is_empty() {
            ask.web = Some(left.join("\n"));
        }
    }
    let lines: Vec<&str> = ask.what.lines().collect();
    let kept: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| !line.trim_start().starts_with("- ") || normalize(line.trim_start_matches(['-', ' '])) != wanted)
        .collect();
    if kept.len() < lines.len() {
        ask.what = kept.join("\n");
    } else {
        ask.what = format!(
            "{} {}",
            closed(&without(&ask.what, name).unwrap_or_else(|| ask.what.clone())),
            t("Leave out: {0}.").replace("{0}", name)
        );
    }
}

fn swap(ask: &mut Ask, words: &str) -> bool {
    let mut words = words;
    while let Some(rest) = after(words, LEAD) {
        words = rest;
    }
    let lower = words.to_ascii_lowercase();
    let cut = [" menjadi ", " jadi ", " dengan ", " ke ", " with ", " to ", " into "]
        .iter()
        .filter_map(|mark| lower.find(mark).map(|at| (at, mark.len())))
        .min();
    let Some((at, length)) = cut else { return false };
    let (old, new) = (words[..at].trim(), words[at + length..].trim());
    let replace = |text: &str| {
        let at = text.to_ascii_lowercase().find(&old.to_ascii_lowercase())?;
        Some(format!("{}{new}{}", &text[..at], &text[at + old.len()..]))
    };
    let (what, web) = (replace(&ask.what), ask.web.as_deref().and_then(replace));
    let found = what.is_some() || web.is_some();
    if old.is_empty() || new.is_empty() || !found {
        return false;
    }
    ask.what = what.unwrap_or_else(|| ask.what.clone());
    ask.web = web.or_else(|| ask.web.take());
    true
}

/// The sentences of a text, each line of a list on its own.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for line in text.lines() {
        let mut from = 0;
        for (at, _) in line.match_indices(['.', '!', '?']) {
            if line[at + 1..].starts_with(' ') {
                found.push(line[from..=at].trim());
                from = at + 1;
            }
        }
        found.push(line[from..].trim());
    }
    found.retain(|part| !part.is_empty());
    found
}

/// Only the sentences that differ, so a long instruction does not hide a small change.
fn apart(old: &str, new: &str) -> (String, String) {
    let (before, after) = (sentences(old), sentences(new));
    let only = |these: &[&str], those: &[&str]| {
        these.iter().filter(|part| !those.contains(part)).copied().collect::<Vec<_>>().join("\n")
    };
    let (gone, come) = (only(&before, &after), only(&after, &before));
    // Moved sentences or other blank lines alone are shown whole.
    if gone.is_empty() && come.is_empty() { (old.to_owned(), new.to_owned()) } else { (gone, come) }
}

impl Job {
    /// The routine after a change in the user's own words. What is no known kind of change
    /// becomes one more sentence of the instruction, so nothing the user typed gets lost.
    pub fn reworded(&self, words: &str, now: DateTime<Local>) -> Result<Self, String> {
        let mut job = self.clone();
        let Some(mut ask) = self.ask().cloned() else {
            return Err(t("Ask for this change in chat.").into());
        };
        let asked = clauses(words);
        if asked.is_empty() {
            return Err(t("Write what should change.").into());
        }
        for part in asked {
            if let Some(time) = job.when().and_then(|when| retimed(&part, when)) {
                job.retime(time?, now)?;
            } else if let Some(names) = after(&part, ADD) {
                listed(names).iter().for_each(|name| add(&mut ask, name));
            } else if let Some(names) = after(&part, DROP) {
                listed(names).iter().for_each(|name| drop(&mut ask, name));
            } else if !after(&part, SWAP).is_some_and(|rest| swap(&mut ask, rest)) {
                let mut letters = part.chars();
                let first = letters.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
                ask.what = format!("{} {}", closed(&ask.what), closed(&format!("{first}{}", letters.as_str())));
            }
        }
        if let Some(hunt) = &mut ask.hunt
            && let Some(before) = self.hunt()
        {
            // Typed changes were taken over one by one. Only a rewritten sentence is read again.
            if hunt == before && ask.what != self.ask().map_or("", |ask| ask.what.as_str()) {
                *hunt = super::hunt_words::reread(before, &ask.what);
            }
        }
        if ask.what.chars().count() > 1000 {
            return Err(t("Use up to 1,000 characters for the instruction.").into());
        }
        job.rewrite(ask);
        Ok(job)
    }

    /// Whether a message only changes this routine: its time, or words to add or leave out.
    pub fn adjusts(&self, words: &str) -> bool {
        let parts = clauses(words);
        self.ask().is_some() && !parts.is_empty() && parts.iter().all(|part| begins(part))
    }

    /// What is different in `new`, and what it shares that the user has not approved yet.
    pub fn impact(&self, new: &Self, now: DateTime<Local>) -> Impact {
        let mut impact = Impact::default();
        let mut change = |name, before: String, after: String| {
            if before != after {
                impact.changes.push(Change { name, before, after });
            }
        };
        let none = Ask::default();
        let (old_ask, new_ask) = (self.ask().unwrap_or(&none), new.ask().unwrap_or(&none));
        let terms = |ask: &Ask| ask.terms().collect::<Vec<_>>().join(", ");
        let state = |job: &Self| t(if job.enabled { "Active" } else { "Paused" }).to_owned();
        change("State", state(self), state(new));
        change("Runs", self.plan(now), new.plan(now));
        change("Search words", terms(old_ask), terms(new_ask));
        let (before, after) = apart(&old_ask.what, &new_ask.what);
        change("Instructions", before, after);
        change("Reads", self.reading(), new.reading());
        let known: Vec<String> = old_ask.terms().map(normalize).collect();
        let fresh: Vec<&str> = new_ask.terms().filter(|term| !known.contains(&normalize(term))).collect();
        if !fresh.is_empty() {
            impact.shared.push(t("Also sent to web search: {0}.").replace("{0}", &fresh.join(", ")));
        }
        let wider = new_ask.reads
            && (!old_ask.reads
                || new_ask.all && !old_ask.all && new.project.is_none()
                || self.project.is_some() && new.project != self.project);
        if wider {
            impact.shared.push(t("Also sent to the bot’s model: {0}.").replace("{0}", &new.reading()));
        }
        impact
    }

    /// Takes over what the saved routine did since this change was written, so that saving the
    /// change never runs the same day twice.
    pub fn catch_up(&mut self, saved: &Self) {
        self.last = saved.last;
        self.period.clone_from(&saved.period);
    }

    /// What of the workspace the routine's model gets to read.
    pub fn reading(&self) -> String {
        let project = self.project_named();
        match self.ask() {
            Some(ask) if ask.reads && project.is_empty() && ask.all => t("Your tasks and notes, also those in projects").to_owned(),
            Some(ask) if ask.reads && project.is_empty() => t("Tasks and notes that belong to no project").to_owned(),
            Some(ask) if ask.reads => t("Tasks and notes in {0}").replace("{0}", project),
            _ => t("Nothing from your workspace").to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(what: &str, web: Option<&str>) -> Job {
        let ask = Ask { what: what.into(), web: web.map(str::to_owned), all: true, ..Ask::default() };
        Job::asking(0, ask, When::Days(0b0011111, 8 * 60 + 45), Local::now()).unwrap()
    }

    fn scan() -> Job {
        job("Cari lowongan treasury. Prioritaskan OPICS, Murex, atau Calypso.", Some("IT Treasury\nOPICS\nMurex\nCalypso"))
    }

    #[test]
    fn a_small_change_of_a_long_instruction_shows_only_that_sentence() {
        let long = job("Cari lowongan. Utamakan OPICS, Murex, atau Calypso.\n\nKirim ringkasan.", Some("treasury"));
        let (_, impact) = after_words(&long, "buang Calypso");
        assert_eq!(impact.changes[0].before, "Utamakan OPICS, Murex, atau Calypso.");
        assert!(impact.changes[0].after.starts_with("Utamakan OPICS, Murex."), "{:?}", impact.changes);
        assert!(!impact.changes[0].after.contains("Cari lowongan"));
        let (_, impact) = after_words(&long, "tambah Summit");
        let words = impact.changes.iter().find(|change| change.name == "Instructions").unwrap();
        assert!(words.before.is_empty(), "nothing is taken out: {words:?}");
    }

    #[test]
    fn a_job_research_keeps_what_it_looks_for_with_its_words() {
        let words = "tiap hari jam 8 cari lowongan IT Treasury di Indonesia. Utamakan OPICS dan Murex. Kabari kalau ada yang baru.";
        let ask = crate::bots::wanted(words, &[]).unwrap().unwrap().ask;
        let old = Job::asking(0, ask, When::Days(127, 480), Local::now()).unwrap();
        let (new, impact) = after_words(&old, "tambah Summit, buang Murex, jam 9");
        let hunt = new.hunt().unwrap();
        assert_eq!((hunt.first.clone(), hunt.without.clone()), (vec!["OPICS".into(), "Summit".into()], vec!["Murex".into()]));
        assert_eq!(new.ask().unwrap().terms().last(), Some("lowongan Summit Treasury Indonesia"));
        assert!(!new.ask().unwrap().web.as_ref().unwrap().contains("Murex"));
        assert_eq!(impact.shared.len(), 1);
        assert_eq!(new.when(), Some(When::Days(127, 540)));
    }

    fn after_words(job: &Job, words: &str) -> (Job, Impact) {
        let now = Local::now();
        let new = job.reworded(words, now).unwrap();
        let impact = job.impact(&new, now);
        (new, impact)
    }

    #[test]
    fn several_wishes_in_one_sentence_all_arrive() {
        let (new, impact) = after_words(&scan(), "tolong tambah Summit dan Front Arena, buang Calypso, dan pindah ke jam 9");
        let ask = new.ask().unwrap();
        assert_eq!(ask.web.as_deref(), Some("IT Treasury\nOPICS\nMurex\nSummit\nFront Arena"));
        assert_eq!(new.when(), Some(When::Days(0b0011111, 9 * 60)));
        assert!(ask.what.starts_with("Cari lowongan treasury. Prioritaskan OPICS, Murex."), "{}", ask.what);
        assert!(ask.what.contains("Also include: Summit.") && ask.what.ends_with("Leave out: Calypso."), "{}", ask.what);
        let names: Vec<_> = impact.changes.iter().map(|change| change.name).collect();
        assert_eq!(names, ["Runs", "Search words", "Instructions"]);
        assert_eq!(impact.shared, ["Also sent to web search: Summit, Front Arena."]);
    }

    #[test]
    fn fewer_words_or_another_time_need_no_new_permission() {
        for words in ["buang Murex", "geser ke jam 7", "hari Selasa aja", "remove Murex and move to 7:00"] {
            let (_, impact) = after_words(&scan(), words);
            assert!(!impact.is_empty() && impact.shared.is_empty(), "{words}: {impact:?}");
        }
    }

    #[test]
    fn topics_come_and_go_as_lines_of_the_list() {
        let held = job("Belanja Kamis\n- Harga cabai\n- Harga beras", Some("harga cabai\nharga beras"));
        let (new, _) = after_words(&held, "tambah harga telur, hapus harga beras");
        assert_eq!(new.ask().unwrap().what, "Belanja Kamis\n- Harga cabai\n- harga telur");
        assert_eq!(new.ask().unwrap().web.as_deref(), Some("harga cabai\nharga telur"));
    }

    #[test]
    fn a_word_is_exchanged_everywhere() {
        let (new, impact) = after_words(&scan(), "ganti kata kunci Murex jadi Kondor");
        assert_eq!(new.ask().unwrap().web.as_deref(), Some("IT Treasury\nOPICS\nKondor\nCalypso"));
        assert!(new.ask().unwrap().what.contains("OPICS, Kondor, atau Calypso"));
        assert_eq!(impact.shared, ["Also sent to web search: Kondor."]);
    }

    #[test]
    fn anything_else_joins_the_instruction_and_nothing_gets_lost() {
        let (new, impact) = after_words(&scan(), "urutkan dari yang paling cocok");
        assert!(new.ask().unwrap().what.ends_with("Calypso. Urutkan dari yang paling cocok."), "{:?}", new.ask());
        assert!(impact.shared.is_empty());
        assert!(scan().reworded("  ", Local::now()).is_err());
    }

    #[test]
    fn only_a_change_counts_as_one() {
        let job = scan();
        for words in ["tambah Summit", "jam 9 aja", "buang Murex dan Calypso", "hari Senin dan Kamis", "geser ke jam 7, tambah Guava"] {
            assert!(job.adjusts(words), "{words}");
        }
        for words in ["berapa gaji analis treasury", "apa itu Murex", "makasih ya", "buat tugas telepon bank"] {
            assert!(!job.adjusts(words), "{words}");
        }
    }

    #[test]
    fn reading_more_of_the_workspace_is_a_new_permission() {
        let old = scan();
        let mut new = old.clone();
        new.rewrite(Ask { reads: true, ..old.ask().unwrap().clone() });
        let impact = old.impact(&new, Local::now());
        assert_eq!(impact.shared, ["Also sent to the bot’s model: Your tasks and notes, also those in projects."]);
        assert!(new.impact(&old, Local::now()).shared.is_empty());
    }
}

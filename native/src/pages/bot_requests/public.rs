//! Which messages go to the public web, and the card that shows the words before they leave.

use super::super::{
    assistant,
    assistant_web::{self as web, Need},
    bot_prices::Offer,
    bot_view,
};
use super::{Outcome, answer, begin, previous, turned_off};
use crate::{App, bots::Builtin, i18n::t};
use rune::TextEdit;

/// Projects, files, notes and tasks whose name stands in the words.
fn names(s: &App, words: &str) -> Vec<String> {
    let lower = words.to_lowercase();
    let mut found = workspace_names(s);
    found.retain(|name| web::holds(&lower, name));
    found.sort();
    found.dedup();
    found
}

/// Every name in the workspace that would give something away in a search.
pub(in crate::pages) fn workspace_names(s: &App) -> Vec<String> {
    let projects = s.store.projects.iter().map(|project| &project.name);
    let files = s.store.files.iter().map(|file| &file.name);
    let notes = s.store.notes.iter().map(|note| &note.title);
    let tasks = s.store.tasks.iter().map(|task| &task.title);
    let titles = s.store.notes.iter().map(|note| &note.title).chain(s.store.tasks.iter().map(|task| &task.title));
    let people = titles.chain(s.store.projects.iter().map(|p| &p.name)).flat_map(|title| inner_names(title));
    projects
        .chain(files)
        .chain(notes)
        .chain(tasks)
        .map(|name| name.trim().to_lowercase())
        .chain(people)
        .filter(|name| name.chars().count() >= 3 && !web::common(name))
        .collect()
}

/// Two capitalised words inside a longer title, such as "Mira Lestari" in "Rapat dengan Mira
/// Lestari". The first word of a title is always capitalised, so it does not count.
fn inner_names(title: &str) -> impl Iterator<Item = String> + '_ {
    let words: Vec<&str> = title.split_whitespace().skip(1).collect();
    let proper = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let mut letters = word.chars();
        letters.next().is_some_and(char::is_uppercase) && letters.clone().count() >= 2 && letters.all(char::is_lowercase)
    };
    let pairs: Vec<String> = words
        .windows(2)
        .filter(|pair| pair.iter().all(|word| proper(word)))
        .map(|pair| {
            let bare = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            format!("{} {}", bare(pair[0]), bare(pair[1]))
        })
        .collect();
    pairs.into_iter()
}

/// Shows the words for a public question that nothing on this device answers.
pub(in crate::pages) fn offer_web(s: &mut App, prompt: &str) -> bool {
    let free = s.chat.docs.is_empty() && bot_view::allows(s, Builtin::Web);
    if !free || !web::alone(prompt) || private(s, prompt) {
        return false;
    }
    ask_first(s, prompt, t(NEEDS_THE_WEB), web::query(prompt));
    true
}

pub(in crate::pages) fn private(s: &App, words: &str) -> bool {
    web::sensitive(words) || !names(s, words).is_empty()
}

fn start(s: &mut App, prompt: &str, words: String, offer: Option<Offer>) {
    let result = Outcome {
        query: Some(words.clone()),
        offer: offer.clone(),
        ..Default::default()
    };
    begin(s, prompt, result);
    assistant::start_search(s, words, offer);
}

/// Shows the words and waits for the button. Nothing has left this device yet.
fn ask_first(s: &mut App, prompt: &str, say: &str, words: String) {
    let result = Outcome {
        query: Some(words),
        pending: true,
        ..Default::default()
    };
    answer(s, prompt, say, result);
}

const ONLY_THESE: &str =
    "Check public sources for this question? Only these words will be sent.";
const LOOKS_PRIVATE: &str =
    "Some words look private, so nothing was sent. Change the words, then search.";
const ALSO_A_NAME: &str = "“{0}” is also in your workspace. Only these words will be sent.";
const NO_WORDS: &str = "What should I look for on the web?";
const NEEDS_THE_WEB: &str = "This needs the public web. Only these words will be sent.";

/// Answers from the public web, or asks first. False when the message is not for the web.
pub(super) fn handle(s: &mut App, prompt: &str, mixed: bool) -> bool {
    let need = web::need(prompt);
    let asked = web::wants(prompt) || web::reads(prompt) || mixed;
    // Unasked, a question about public facts is only searched when the bot may use the web.
    let known = need != Need::No || web::public_half(prompt).is_some();
    let unasked = known && s.chat.docs.is_empty() && bot_view::allows(s, Builtin::Web);
    if !asked && !unasked {
        return false;
    }
    if turned_off(s, prompt, Builtin::Web) {
        return true;
    }
    let words = web::query(prompt);
    let names = names(s, &words);
    if words.is_empty() && !web::sensitive(prompt) {
        ask_first(s, prompt, t(NO_WORDS), words);
    } else if web::sensitive(prompt) {
        let half = web::public_half(prompt).filter(|half| self::names(s, half).is_empty());
        match half {
            Some(half) => ask_first(s, prompt, t(ONLY_THESE), half),
            None if !asked => return false,
            None => {
                ask_first(s, prompt, t(LOOKS_PRIVATE), String::new());
                s.chat.web_terms = TextEdit::new(&web::without_private(&words, &names));
            }
        }
    } else if let Some(name) = names.first() {
        if !asked && need != Need::Web {
            return false;
        }
        ask_first(s, prompt, &t(ALSO_A_NAME).replace("{0}", name), words);
    } else if mixed || need == Need::Unsure || !s.chat.docs.is_empty() {
        ask_first(s, prompt, t(ONLY_THESE), words);
    } else {
        start(s, prompt, words, None);
    }
    true
}

/// "Kalau tahun lalu?" after a search goes on with the same subject.
pub(super) fn follow(s: &mut App, prompt: &str) -> bool {
    let year = chrono::Datelike::year(&chrono::Local::now());
    let last = previous(s).filter(|o| !o.pending).and_then(|o| o.query.clone());
    let Some(words) = last.and_then(|last| web::followup(&last, prompt, year)) else {
        return false;
    };
    if turned_off(s, prompt, Builtin::Web) {
        return true;
    }
    if private(s, prompt) {
        ask_first(s, prompt, t(ONLY_THESE), words);
    } else {
        start(s, prompt, words, None);
    }
    true
}

/// The model asked for a search instead of guessing. Words the user typed are searched at
/// once, also when the model words a clear question differently. Any other word is shown
/// first, because the model also read the workspace.
pub(in crate::pages) fn for_model(s: &mut App, words: String) {
    let asked = s.chat.thread.iter().rev().find(|(user, _)| *user);
    let typed = asked.map(|(_, said)| said.to_lowercase()).unwrap_or_default();
    let known = words
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .all(|word| web::holds(&typed, word));
    if known && !private(s, &words) && !web::own(&words) {
        return start(s, "", words, None);
    }
    let question = asked.map(|(_, said)| said.clone()).unwrap_or_default();
    if web::alone(&question) && !private(s, &question) {
        return start(s, "", web::query(&question), None);
    }
    let offered = if web::sensitive(&words) {
        web::without_private(&words, &[])
    } else {
        words
    };
    ask_first(s, "", t(NEEDS_THE_WEB), offered);
}

/// Searches again with the same words, after a failure or a refusal.
pub(super) fn again(s: &mut App) {
    let last = previous(s).map(|out| (out.query.clone(), out.offer.clone()));
    let Some((Some(words), offer)) = last.filter(|_| !s.chat.busy()) else {
        return;
    };
    if bot_view::allows(s, Builtin::Web) {
        start(s, "", words, offer);
    } else {
        s.chat.error = Some(super::off_words(Builtin::Web));
    }
}

#[cfg(test)]
#[path = "public_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "review_tests.rs"]
mod review;

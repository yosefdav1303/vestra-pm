//! Answers and changes for what the user types about their own work, without a model.
//! `words` reads spelling, `dates` and `filters` read limits, `answer` and `change` decide.

use super::{
    Outcome, Source, answer as say, bot_actions, local, parse_job, previous, scope, turned_off,
};
use crate::App;
use crate::bots::{Builtin, Job};
use crate::pages::assistant_act::{self, Kind};
use chrono::{DateTime, Local};

mod answer;
mod change;
mod dates;
mod filters;
mod words;

#[derive(Default)]
struct Reply {
    say: String,
    act: Option<(String, Kind)>,
    reminder: Option<(String, i64, Option<i64>)>,
    tasks: Vec<i64>,
    sources: Vec<Source>,
    /// The text of each source, when it says more than its title.
    rows: Vec<String>,
    /// Buttons: the label, and the message it sends.
    options: Vec<(String, String)>,
    /// The request with `{}` where the user's next words belong.
    wants: Option<String>,
    /// The questions a next "yang Alpha aja" or "kalau besok?" goes on from.
    asked: Vec<String>,
    search: Option<local::Wanted>,
    needs: Option<Builtin>,
    /// Some words of the question were left out of this answer.
    unsure: bool,
}

impl Reply {
    fn act(say: &str, title: &str, kind: Kind) -> Self {
        Self {
            say: say.to_owned(),
            act: Some((title.to_owned(), kind)),
            ..Self::default()
        }
    }
}

/// The words of the user's own names, which are never corrected.
fn known(s: &App) -> Vec<words::Name> {
    let titles = s.store.tasks.iter().filter(|v| v.deleted_at.is_none()).map(|v| v.title.as_str());
    let projects = s.store.projects.iter().map(|p| p.name.as_str());
    let notes = s.store.notes.iter().filter(|n| n.deleted_at.is_none()).map(|n| n.title.as_str());
    titles.chain(projects).chain(notes).map(words::name).collect()
}

/// The request belongs to a schedule or a watch.
fn later(s: &App, prompt: &str) -> bool {
    match parse_job(s, prompt, None) {
        Some(Ok(job)) => !job.immediate(),
        Some(Err(_)) => true,
        None => false,
    }
}

/// The last answer is a schedule, so "geser ke Jumat" may be about it.
fn adjusting(s: &App) -> bool {
    previous(s).and_then(|out| out.job.as_ref()).is_some_and(|job| !job.immediate())
}

/// "Berapa tugas besok, eh maksudnya lusa": the request with the later day, time, project,
/// priority or status in place of the first one. A new note keeps every word.
fn corrected(s: &App, prompt: &str, now: DateTime<Local>) -> Option<String> {
    const SLIPS: [&str; 10] =
        ["eh", "maksudnya", "maksudku", "maksud", "ralat", "koreksi", "sorry", "sori", "mean", "meant"];
    let list = words::split(prompt, &known(s));
    let slip = |w: &words::Word| w.is.is_empty() && SLIPS.contains(&w.typed.as_str());
    let first = list.iter().position(slip).filter(|at| *at > 0)?;
    let small = |w: &words::Word| slip(w) || ["bukan", "tidak", "aku"].contains(&w.is) || w.typed == "salah";
    let from = (first..list.len()).find(|at| !small(&list[*at]))?;
    // The "I" of "I mean".
    let first = first - usize::from(list[first].typed.starts_with("mean") && list[first - 1].is == "aku");
    let (mut head, mut tail) = (list[..first].to_vec(), list[from..].to_vec());
    let saved = words::has(&head, "catat") || words::has(&head, "buat") && words::has(&head, "catatan");
    if head.is_empty() || tail.len() > 6 || saved {
        return None;
    }
    // A day inside a title is part of the title.
    change::full_title(s, &mut head);
    change::full_title(s, &mut tail);
    let titles: Vec<bool> = head.iter().map(|w| w.used).collect();
    let past = words::has(&head, "fokus") || words::has(&head, "selesai");
    let ask = || if past { dates::Ask::Past } else { dates::Ask::Ahead };
    let today = now.date_naive();
    let project = |list: &mut [words::Word]| {
        let mut filter = filters::Filter::default();
        filters::name_projects(s, list, &mut filter);
        !filter.projects.is_empty()
    };
    let readers: [&dyn Fn(&mut [words::Word]) -> bool; 5] = [
        &|list| dates::clock(list).is_some(),
        &|list| dates::range(list, today, ask()).is_some(),
        &project,
        &|list| filters::statuses(list).is_some(),
        &|list| !filters::priority(list).is_empty(),
    ];
    let mut changed = false;
    for read in readers {
        changed |= read(&mut tail) && read(&mut head);
    }
    if !changed {
        return None;
    }
    let kept = head.iter().zip(titles).filter(|(w, title)| !w.used || *title).map(|(w, _)| &prompt[w.at.clone()]);
    let kept: Vec<&str> = kept.chain([&prompt[list[from].at.start..]]).collect();
    Some(kept.join(" "))
}

fn show(s: &mut App, prompt: &str, reply: Reply) {
    if let Some(needs) = reply.needs
        && turned_off(s, prompt, needs)
    {
        return;
    }
    if let Some(wanted) = reply.search {
        return local::search_for(s, prompt, wanted);
    }
    if let Some((title, at, project)) = reply.reminder {
        let project = scope(s).or(project);
        let before = crate::pages::notch::reminders(s).len();
        let saved = crate::pages::notch::remind_about(s, title.clone(), at, project);
        let created = saved.filter(|_| crate::pages::notch::reminders(s).len() > before);
        let words = match saved {
            Some(_) => reply.say,
            None => crate::i18n::t("Not saved").to_owned(),
        };
        say(s, prompt, words, Outcome::default());
        if let Some(id) = created {
            let turn = s.chat.thread.len() - 1;
            crate::pages::bot_do::record_reminder(s, turn, title, id);
        }
        return;
    }
    if let Some((title, kind)) = reply.act {
        return assistant_act::propose(s, prompt, reply.say, Some((title, kind)));
    }
    // Keeps "yang proyek Toko saja" and "setiap Senin jam 8" working after the answer.
    let mut job = parse_job(s, prompt, None).and_then(Result::ok).filter(Job::immediate);
    if let Some(job) = &mut job {
        job.remember(&reply.tasks);
    }
    let mut sources = reply.sources;
    sources.extend(reply.tasks.into_iter().map(Source::Task));
    let result = Outcome {
        job,
        sources,
        rows: reply.rows,
        options: reply.options,
        wants: reply.wants,
        asked: reply.asked,
        ..Outcome::default()
    };
    say(s, prompt, reply.say, result);
}

fn read_change(s: &App, prompt: &str, now: DateTime<Local>) -> Option<Reply> {
    let meant = corrected(s, prompt, now);
    let prompt = meant.as_deref().unwrap_or(prompt);
    let wanted = previous(s).and_then(|out| out.wants.clone());
    let fresh = change::read(s, prompt, now);
    if fresh.is_some() {
        return fresh;
    }
    // A short reply completes the question that was asked.
    let wanted = wanted.filter(|_| prompt.split_whitespace().count() <= 8)?;
    change::read(s, &wanted.replace("{}", prompt.trim()), now)
        .filter(|reply| reply.act.is_some() || reply.reminder.is_some())
        .or_else(|| answer::read(s, &wanted.replace("{}", prompt.trim()), now).filter(|r| r.options.is_empty()))
}

/// A new task or note, or a change to a task. Shown as a card that waits for approval.
pub(super) fn change(s: &mut App, prompt: &str, now: DateTime<Local>) -> bool {
    let Some(reply) = read_change(s, prompt, now) else {
        return false;
    };
    show(s, prompt, reply);
    true
}

fn read_question(s: &App, prompt: &str, now: DateTime<Local>, read: answer::Read) -> Option<Reply> {
    let meant = corrected(s, prompt, now);
    let prompt = meant.as_deref().unwrap_or(prompt);
    let words = prompt.trim().to_lowercase();
    // "/task Check stock" has a reader of its own.
    if words.starts_with('/')
        || Job::repeats(prompt)
        || bot_actions::chat_only(prompt).is_some()
        || crate::pages::bot_calendar::request(&words)
    {
        return None;
    }
    let before = previous(s).and_then(|out| out.job.as_ref()).filter(|job| !job.immediate());
    for previous in [None, before] {
        if let Some(Ok(job)) = parse_job(s, prompt, previous)
            && !job.immediate()
        {
            return None;
        }
    }
    read(s, prompt, now)
}

/// A question about the user's own work.
pub(super) fn question(s: &mut App, prompt: &str, now: DateTime<Local>) -> bool {
    let Some(reply) = read_question(s, prompt, now, answer::read) else {
        return false;
    };
    show(s, prompt, reply);
    true
}

/// A short question about the user's own work of which every word was understood. Its answer
/// is counted from the workspace, so no model has to write it. False for anything else.
pub(super) fn sure(s: &mut App, prompt: &str, now: DateTime<Local>) -> bool {
    const LONGEST: usize = 120;
    if !s.chat.docs.is_empty() || prompt.chars().count() > LONGEST || super::outside(prompt) {
        return false;
    }
    let certain = |reply: &Reply| {
        let asks = reply.act.is_some() || reply.reminder.is_some() || reply.search.is_some() || reply.wants.is_some() || !reply.options.is_empty();
        !asks && !reply.unsure && reply.needs.is_none_or(|needs| crate::pages::bot_view::allows(s, needs))
    };
    let Some(reply) = read_question(s, prompt, now, answer::plain).filter(certain) else {
        return false;
    };
    show(s, prompt, reply);
    true
}

/// A status in the words the answers use.
pub(in crate::pages) fn status_words(status: &str) -> &'static str {
    filters::status_words(status)
}

/// The tasks a question for the model is about, the most pressing first. `None` when it does
/// not mention tasks.
pub(in crate::pages) fn tasks_asked(s: &App, question: &str, now: DateTime<Local>) -> Option<Vec<i64>> {
    answer::about(s, question, now.date_naive())
}

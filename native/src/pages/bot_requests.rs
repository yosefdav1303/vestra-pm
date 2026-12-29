use super::{
    assistant::{self, save_chats},
    assistant_web as web, bot_actions,
    bot_view::{self, change, scope},
    date_picker,
    parts::{Look, btn, face},
};
use crate::{
    App, Page,
    bots::{self, Builtin, Job},
    i18n::t,
    ui,
};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, TextInput};
use serde::{Deserialize, Serialize};

mod ask;
mod local;
mod public;
#[cfg(test)]
mod reminder_tests;
#[cfg(test)]
mod typed;
pub(super) use local::Source;
pub(super) use ask::{status_words, tasks_asked};
pub(super) use local::{Search, poll_search, search};
pub(super) use public::{offer_web, private, workspace_names};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Outcome {
    pub turn: usize,
    pub(super) job: Option<Job>,
    pub(super) pending: bool,
    paused: Option<i64>,
    pub(super) query: Option<String>,
    offer: Option<super::bot_prices::Offer>,
    note: Option<i64>,
    existing: Option<i64>,
    sources: Vec<Source>,
    comparison: bool,
    evidence: Vec<local::Evidence>,
    pub(super) preview: Option<String>,
    clarify: Option<String>,
    choices: bool,
    /// The request needs a built-in that is off, so the card leads to the profile.
    profile: bool,
    /// The report this conversation was opened from.
    pub(super) run: Option<i64>,
    /// The report was written by the bot's model, so later questions may build on it.
    pub(super) written: bool,
    /// The routine this message offers to delete.
    dropping: Option<i64>,
    /// The routine is drawn as a card, so the message itself does not describe it.
    drawn: bool,
    /// The answer is about the reminder for tasks left behind.
    pub(super) reminder: bool,
    /// The text of each source, when the answer says more than its title.
    rows: Vec<String>,
    /// Possible answers to a question: the label, and the message the button sends.
    options: Vec<(String, String)>,
    /// The question this list answers, and the shorter ones that narrowed it since.
    asked: Vec<String>,
    /// The request a short reply completes, with `{}` for the reply.
    wants: Option<String>,
}

impl Outcome {
    pub(super) fn report(id: i64, written: bool) -> Self {
        Self {
            run: Some(id),
            written,
            ..Default::default()
        }
    }

    /// The same, further down in a conversation.
    pub(super) fn report_at(turn: usize, id: i64) -> Self {
        Self { turn, ..Self::report(id, false) }
    }

    /// A question about `words`; a short reply completes them.
    pub(super) fn asking(words: String) -> Self {
        Self {
            clarify: Some(words),
            ..Default::default()
        }
    }

    pub(super) fn dropping(id: i64) -> Self {
        Self {
            dropping: Some(id),
            ..Default::default()
        }
    }

    pub(super) fn about_reminder() -> Self {
        Self {
            reminder: true,
            ..Default::default()
        }
    }
}

impl Outcome {
    /// An answer from public pages, so later questions may refer to it.
    pub(super) fn public(&self) -> bool {
        let asked = self.query.as_deref().is_some_and(|words| !words.is_empty());
        asked && !self.pending && self.offer.is_none() && self.job.is_none()
    }
}

/// Whether the last answer rests on nothing in the workspace.
pub(super) fn found_nothing(s: &App) -> bool {
    s.chat.outcomes.last().is_none_or(|out| out.sources.is_empty())
}

fn begin(s: &mut App, prompt: &str, mut result: Outcome) {
    // Without a prompt a button led here, and a draft in the composer stays.
    if !prompt.is_empty() {
        s.chat.thread.push((true, prompt.to_owned()));
        s.chat.prompt = assistant::cleared_prompt();
    }
    result.turn = s.chat.thread.len();
    s.chat.web_terms = TextEdit::new(result.query.as_deref().unwrap_or_default());
    s.chat.outcomes.push(result);
    s.chat.used.clear();
}

pub(super) fn answer(s: &mut App, prompt: &str, msg: impl Into<String>, result: Outcome) {
    begin(s, prompt, result);
    s.chat.thread.push((false, msg.into()));
    save_chats(s);
}

/// Says that the bot's profile has this ability turned off. Nothing is sent or changed.
pub(super) fn turned_off(s: &mut App, prompt: &str, what: Builtin) -> bool {
    if bot_view::allows(s, what) {
        return false;
    }
    let msg = off_words(what);
    let result = Outcome {
        profile: true,
        ..Default::default()
    };
    answer(s, prompt, msg, result);
    true
}

pub(super) fn off_words(what: Builtin) -> String {
    t("“{0}” is turned off for this bot. Nothing was sent or changed.")
        .replace("{0}", t(super::bot_profile::builtin(what)))
}

/// The job the last message is about.
pub(super) fn held_job(s: &App) -> Option<Job> {
    previous(s).and_then(|out| out.job.clone())
}

/// The message together with the request it answers a question about.
pub(super) fn completed(s: &App, prompt: &str) -> String {
    previous(s)
        .and_then(|out| out.clarify.as_ref())
        .and_then(|ask| Job::answer(ask, prompt).or_else(|| project_answer(s, ask, prompt)))
        .unwrap_or_else(|| prompt.to_owned())
}

fn bot_name(prompt: &str) -> Option<(&str, &str)> {
    let lower = prompt.to_ascii_lowercase();
    for verb in ["buat ", "buatkan ", "bikin ", "create "] {
        if let Some(after) = lower.strip_prefix(verb) {
            let Some((name, role)) = after.split_once(' ') else {
                continue;
            };
            if !matches!(
                name,
                "bot"
                    | "tugas"
                    | "task"
                    | "a"
                    | "the"
                    | "laporan"
                    | "catatan"
                    | "report"
                    | "jadwal"
            ) && [
                "buat bantu ",
                "untuk bantu ",
                "buat bantuin ",
                "to help ",
                "as a bot ",
            ]
            .iter()
            .any(|w| role.starts_with(w))
            {
                let end = verb.len() + name.len();
                return Some((&prompt[verb.len()..end], &prompt[end + 1..]));
            }
        }
    }
    let lead = [
        "buatkan bot ",
        "buat bot ",
        "tambah bot ",
        "bikin bot ",
        "create bot ",
        "create a bot ",
        "add a bot ",
        "add bot ",
    ]
    .into_iter()
    .find(|prefix| lower.starts_with(prefix))?;
    let mut rest = prompt[lead.len()..].trim();
    for word in ["bernama ", "named ", "called ", "baru "] {
        if rest.to_ascii_lowercase().starts_with(word) {
            rest = rest[word.len()..].trim();
        }
    }
    let l = rest.to_ascii_lowercase();
    let end = [
        " untuk ",
        " for ",
        " sebagai ",
        " yang ",
        ",",
        " to ",
        ":",
        " as ",
    ]
    .into_iter()
    .filter_map(|word| l.find(word))
    .min()
    .unwrap_or(rest.len());
    Some((
        rest[..end].trim_matches(['"', '\'']),
        rest[end..].trim_start_matches([':', ',', ' ']),
    ))
}

pub(super) fn last_tasks(s: &App) -> Vec<i64> {
    s.chat
        .outcomes
        .iter()
        .rev()
        .find(|o| o.sources.iter().any(|x| matches!(x, Source::Task(_))))
        .map(|o| {
            o.sources
                .iter()
                .filter_map(|src| match *src {
                    Source::Task(id) if src.describe(s).is_some() => Some(id),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn previous(s: &App) -> Option<&Outcome> {
    s.chat
        .outcomes
        .last()
        .filter(|out| out.turn + 1 == s.chat.thread.len())
}

/// Completes a question about the project with a reply that is only a project's name.
fn project_answer(s: &App, ask: &str, reply: &str) -> Option<String> {
    let reply = reply.trim().trim_end_matches(['.', '!']).to_lowercase();
    let name = ["proyek ", "project "]
        .iter()
        .find_map(|lead| reply.strip_prefix(lead))
        .unwrap_or(&reply)
        .trim();
    // Said first, so it wins over the unclear project in the request.
    (!name.is_empty() && s.store.projects.iter().any(|p| p.name.trim().to_lowercase() == name))
        .then(|| format!("proyek {name} {ask}"))
}

pub(super) fn parse_job(s: &App, words: &str, previous: Option<&Job>) -> Option<Result<Job, String>> {
    parse_job_at(s, words, previous, chrono::Local::now())
}

fn parse_job_at(
    s: &App,
    words: &str,
    previous: Option<&Job>,
    now: chrono::DateTime<chrono::Local>,
) -> Option<Result<Job, String>> {
    let active = s.bot_ui.active;
    if let Some(id) = scope(s) {
        let Some(project) = s.store.projects.iter().find(|p| p.id == id) else {
            return Some(Err(t("This source is no longer available.").into()));
        };
        let tasks = s
            .store
            .tasks
            .iter()
            .filter(|task| task.project_id == Some(id))
            .cloned()
            .collect::<Vec<_>>();
        bots::parse_at(
            words,
            active,
            std::slice::from_ref(project),
            &tasks,
            previous,
            now,
        )
    } else {
        bots::parse_at(words, active, &s.store.projects, &s.store.tasks, previous, now)
    }
}

pub(super) fn initial_job(s: &mut App, role: &str) {
    let words = role.to_lowercase();
    if ![
        "tiap ", "setiap ", "every ", "daily ", "pantau ", "watch ", "monitor ",
    ]
    .iter()
    .any(|w| words.contains(w))
    {
        return;
    }
    if let Some(Ok(job)) = parse_job(s, role, None)
        && !job.immediate()
        && scope(s).is_none_or(|id| job.project.is_none_or(|p| p == id))
    {
        propose(s, "", job);
    }
}

pub(super) fn propose(s: &mut App, prompt: &str, job: Job) {
    propose_at(s, prompt, job, chrono::Local::now());
}

fn propose_at(s: &mut App, prompt: &str, mut job: Job, now: chrono::DateTime<chrono::Local>) {
    let needs = if job.immediate() {
        Builtin::Reports
    } else {
        Builtin::Schedules
    };
    if turned_off(s, prompt, needs) || job.searches() && turned_off(s, prompt, Builtin::Web) {
        return;
    }
    if let Some(id) = scope(s) {
        let Some(project) = s.store.projects.iter().find(|p| p.id == id) else {
            return answer(
                s,
                prompt,
                t("This source is no longer available."),
                Outcome::default(),
            );
        };
        job.restrict(project);
    }
    if let Some(bot) = s.bot_ui.fleet.bots.iter().find(|b| b.id == job.bot) {
        job.apply_instructions(&bot.instructions);
    }
    let chat_only = bot_actions::chat_only(&job.request).filter(|_| job.ask().is_none());
    let weekly = matches!(chat_only, Some(bot_actions::ChatOnly::Partly(_)))
        && !job.immediate()
        && !job.monitoring();
    if weekly && !job.report_weekly() {
        let result = Outcome {
            clarify: Some(job.request.clone()),
            job: previous(s).and_then(|o| o.job.clone()),
            ..Default::default()
        };
        return answer(s, prompt, t("Which project should I use?"), result);
    }
    if !job.immediate()
        && let Some(existing) = s.bot_ui.fleet.identical_job(&job)
    {
        let msg = format!(
            "{}\n\n{}",
            t("This is already in My work."),
            super::bot_routine::describe(s, existing)
        );
        return answer(
            s,
            prompt,
            msg,
            Outcome {
                existing: Some(existing.id),
                job: Some(existing.clone()),
                ..Default::default()
            },
        );
    }
    let mut result = Outcome::default();
    let partly = match chat_only {
        Some(bot_actions::ChatOnly::Partly(name)) if job.monitoring() => Some(
            t("{0} can’t be scheduled yet. You can schedule this check instead:")
                .replace("{0}", name),
        ),
        _ if job.ask().is_some() => None,
        _ => job.gap().map(str::to_owned),
    };
    let msg = if job.immediate() {
        let Some(db) = s.store.reader() else {
            return answer(s, prompt, t("Source unavailable"), result);
        };
        match job.preview_at(db, now) {
            Ok(report) => {
                job.remember(&report.tasks);
                result.sources = report.tasks.into_iter().map(Source::Task).collect();
                report.body
            }
            Err(e) => return answer(s, prompt, e, result),
        }
    } else {
        result.pending = true;
        if job.ask().is_some() {
            result.drawn = true;
            waits_words(job.id == 0).to_owned()
        } else {
            super::bot_routine::describe(s, &job)
        }
    };
    let msg = partly.map_or(msg.clone(), |note| format!("{note}\n\n{msg}"));
    result.job = Some(job);
    answer(s, prompt, msg, result);
}

/// What stands above the card of a routine that waits for a yes.
fn waits_words(fresh: bool) -> &'static str {
    t(if fresh {
        "Here is the routine. It starts once you activate it."
    } else {
        "Here is what changes. Nothing is saved yet."
    })
}

/// Turns the summary of the first list on or off, on the card of a job research.
pub(super) fn greet(s: &mut App, greet: bool) {
    if let Some(job) = s.chat.outcomes.last_mut().filter(|out| out.pending && out.drawn).and_then(|out| out.job.as_mut()) {
        job.greet(greet);
        save_chats(s);
    }
}

/// Puts a routine the bot's model wrote under its answer, to be activated, edited or dropped.
pub(super) fn offer(s: &mut App, turn: usize, job: Job, note: Option<String>) {
    s.chat.outcomes.retain(|out| out.turn != turn);
    s.chat.outcomes.push(Outcome { turn, job: Some(job), pending: true, drawn: true, preview: note, ..Default::default() });
}

/// The routine that waits for a yes under the last message.
fn waiting_routine(s: &App) -> Option<(usize, Job)> {
    let out = previous(s).filter(|out| out.pending && out.drawn)?;
    Some((out.turn, out.job.clone()?))
}

/// "Ya, aktifkan", "batal" and "jam 9 aja" typed under the card of a routine do what its
/// buttons do, whether or not a model is connected.
pub(super) fn settle_card(s: &mut App, prompt: &str) -> bool {
    let Some((turn, job)) = waiting_routine(s) else { return false };
    let said = prompt.to_lowercase();
    let said: Vec<&str> = said.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    const YES: &[&str] = &[
        "ya", "iya", "yes", "ok", "oke", "okay", "sip", "setuju", "boleh", "aktifkan", "aktifin", "activate", "gas",
        "lanjut", "simpan", "save", "izinkan", "allow",
    ];
    const NO: &[&str] = &["batal", "batalkan", "batalin", "cancel", "jangan", "tidak", "nggak", "gak", "ga", "no"];
    // These say neither yes nor no by themselves: "jadi" alone could be either.
    const WITH: &[&str] = &["jadwalnya", "rutinitasnya", "aja", "dong", "please", "tolong", "sekarang", "it", "jadi", "dulu", "deh"];
    let all = |list: &[&str]| {
        said.len() <= 4
            && said.iter().any(|word| list.contains(word))
            && said.iter().all(|word| list.contains(word) || WITH.contains(word))
    };
    if all(NO) {
        cancel(s, turn);
        s.chat.prompt = assistant::cleared_prompt();
        return true;
    }
    if all(YES) {
        confirm(s, turn);
        // A refusal says why above the composer, and the words stay there to be sent again.
        if s.chat.error.is_none() {
            s.chat.prompt = assistant::cleared_prompt();
        }
        return true;
    }
    if !job.adjusts(prompt) {
        return false;
    }
    match job.reworded(prompt, chrono::Local::now()) {
        Ok(job) => propose(s, prompt, job),
        Err(error) => answer(s, prompt, error, Outcome { job: Some(job), pending: true, drawn: true, ..Default::default() }),
    }
    true
}

pub(super) fn edit_job(s: &mut App, id: i64) {
    if s.chat.busy() {
        return;
    }
    if let Some(job) = s
        .bot_ui
        .fleet
        .jobs
        .iter()
        .find(|j| j.bot == s.bot_ui.active && j.id == id)
        .cloned()
    {
        let msg = format!(
            "{}\n\n{}",
            job.summary(),
            t("What would you like to change?")
        );
        answer(
            s,
            "",
            msg,
            Outcome {
                job: Some(job),
                ..Default::default()
            },
        );
    }
}

pub(super) fn handle(s: &mut App, prompt: &str) -> bool {
    handle_at(s, prompt, chrono::Local::now())
}

/// "Berapa tinggi Gunung Bromo" asks about the world, also when a project has that name.
fn outside(prompt: &str) -> bool {
    web::wants(prompt) || web::need(prompt) == web::Need::Web
}

/// What Vestra answers by itself although an AI is connected: a list of the user's own tasks
/// when every word of the question was understood, a search that may not leave this computer, a
/// plan for the calendar, a watched page and the settings of the task reminder. The model
/// reads everything else, so no part of a longer request gets lost.
pub(super) fn exact(s: &mut App, prompt: &str) -> bool {
    if settle_card(s, prompt) {
        return true;
    }
    if super::bot_remind::handle(s, prompt) || super::bot_calendar::handle(s, prompt) {
        return true;
    }
    if web::local_only(prompt) && local::explicit(&prompt.to_lowercase()) && !web::on_device(prompt) {
        search(s, prompt);
        return true;
    }
    prompt.contains("://") && watch(s, prompt) || ask::sure(s, prompt, chrono::Local::now())
}

/// "Pantau https://… kalau berubah", also when the link stands in the answer before it.
fn watch(s: &mut App, prompt: &str) -> bool {
    let mut words = prompt.to_owned();
    if let Some(last) = previous(s).filter(|o| o.query.is_some() && !o.pending)
        && !prompt.contains("://")
        && let Some(url) = web::watch_url(&s.chat.thread[last.turn].1)
    {
        words.push(' ');
        words.push_str(&url);
    }
    let Some(watch) = bots::web_watch(&words, s.bot_ui.active) else {
        return false;
    };
    if turned_off(s, prompt, Builtin::Web) || turned_off(s, prompt, Builtin::Schedules) {
        return true;
    }
    match watch {
        Ok(job) if job.web_url().is_some_and(|url| !private(s, url)) && s.chat.docs.is_empty() => propose(s, prompt, job),
        Ok(_) => answer(s, prompt, t("Use only public terms or a public link. Nothing was sent."), Outcome::default()),
        Err(e) => answer(s, prompt, e, Outcome::default()),
    }
    true
}

fn handle_at(s: &mut App, prompt: &str, now: chrono::DateTime<chrono::Local>) -> bool {
    let lower = prompt.to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|term| lower.contains(term));
    if bot_actions::pasted(s, prompt)
        || settle_card(s, prompt)
        || super::bot_remind::handle(s, prompt)
        || super::bot_routine::handle(s, prompt)
    {
        return true;
    }
    // "Rekonsiliasi kedua berkas ini" as a first message points at files that are not there.
    let points = has(&[
        "berkas ini", "file ini", "dokumen ini", "kedua berkas", "kedua file", "these files", "this file",
        "these documents", "this document", "both files",
    ]);
    if points && s.chat.docs.is_empty() && s.chat.attachments.is_empty() && !s.chat.thread.iter().any(|(user, _)| *user) {
        let words = t("Attach the files first with the + button, then send this again.");
        answer(s, prompt, words, Outcome::default());
        return true;
    }
    if local::attachments(s, prompt) {
        return true;
    }
    // Only an AI can look outside Vestra. The notes do not answer in its place.
    let device = s.chat.docs.is_empty() && web::on_device(prompt);
    if web::local_only(prompt) && !device {
        search(s, prompt);
        return true;
    }
    if s.chat.docs.is_empty()
        && !prompt.contains("://")
        && (ask::change(s, prompt, now) || !device && !outside(prompt) && ask::question(s, prompt, now))
    {
        return true;
    }
    let mixed = has(&["bandingkan", "compare", "cocokkan"])
        && has(&[
            "publik", "public", "internet", "web", "online", "resmi", "official", "tarif", "harga",
            "price", "rate",
        ]);
    if mixed && (!s.chat.docs.is_empty() || has(&["pdf", "penawaran", "quote", "offer"])) {
        if turned_off(s, prompt, Builtin::Web) {
            return true;
        }
        match super::bot_prices::offer(&s.chat.docs) {
            Err(msg) => answer(s, prompt, msg, Outcome::default()),
            Ok(offer) => {
                let product = if private(s, &offer.product) {
                    String::new()
                } else {
                    offer.product.clone()
                };
                let msg = format!(
                    "{}\n\n{}",
                    offer.preview(),
                    t("Check public sources for this question? Only these words will be sent.")
                );
                s.chat.docs.clear();
                answer(
                    s,
                    prompt,
                    msg,
                    Outcome {
                        query: Some(product),
                        offer: Some(offer),
                        pending: true,
                        ..Default::default()
                    },
                );
            }
        }
        return true;
    }
    if public::follow(s, prompt) {
        return true;
    }
    if watch(s, prompt) || public::handle(s, prompt, mixed) {
        return true;
    }
    if !s.chat.docs.is_empty() {
        return false;
    }
    if let Some((name, role)) = bot_name(prompt) {
        bot_view::add(s, name, role);
        return true;
    }
    if bot_actions::handle(s, prompt) {
        return true;
    }
    if super::bot_calendar::handle(s, prompt) {
        return true;
    }
    if local::explicit(&lower) && !device {
        search(s, prompt);
        return true;
    }
    if has(&["urus proyek", "handle this project", "manage this project"]) {
        answer(
            s,
            prompt,
            t("What should I check first?"),
            Outcome {
                choices: true,
                ..Default::default()
            },
        );
        return true;
    }
    let bot = s.bot_ui.active;
    if let Some(result) = s.bot_ui.fleet.pause_match(prompt, bot) {
        match result {
            Err(msg) => answer(s, prompt, msg, Outcome::default()),
            Ok(id) => {
                if change(s, |f, db| f.enable_job(db, id, false)).is_some() {
                    answer(
                        s,
                        prompt,
                        t("Paused"),
                        Outcome {
                            paused: Some(id),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        return true;
    }
    let prev = previous(s);
    let previous_job = prev.and_then(|o| o.job.as_ref());
    let combined = completed(s, prompt);
    let words = combined.as_str();
    if Job::repeats(words)
        && let Some(bot_actions::ChatOnly::Fully(name)) = bot_actions::chat_only(words)
    {
        let msg = t("{0} can’t be scheduled yet. Ask for it in chat when you need it.")
            .replace("{0}", name);
        answer(s, prompt, msg, Outcome::default());
        return true;
    }
    if let Some(result) = parse_job_at(s, words, previous_job, now) {
        let editing = previous_job.cloned();
        match result {
            Ok(job) => propose_at(s, prompt, job, now),
            Err(msg) => answer(
                s,
                prompt,
                msg,
                Outcome {
                    clarify: Some(words.to_owned()),
                    job: editing,
                    ..Default::default()
                },
            ),
        }
        return true;
    }
    if let Some(out) = s
        .chat
        .outcomes
        .last_mut()
        .filter(|o| o.turn + 1 == s.chat.thread.len())
    {
        out.pending = false;
        out.clarify = None;
    }
    false
}

pub(super) fn confirm(s: &mut App, turn: usize) {
    if s.chat.busy() {
        return;
    }
    let Some(out) = previous(s).filter(|o| o.pending && o.turn == turn).cloned() else {
        return;
    };
    // The profile may have changed since the card was shown.
    let web = out.query.is_some()
        || out.job.as_ref().is_some_and(|j| j.web_url().is_some() || j.searches());
    for (needed, what) in [(web, Builtin::Web), (out.job.is_some(), Builtin::Schedules)] {
        if needed && !bot_view::allows(s, what) {
            s.chat.error = Some(off_words(what));
            return;
        }
    }
    if out.query.is_some() {
        let query = s.chat.web_terms.text.trim().to_owned();
        // The user sees these words and presses the button, so only secrets stay behind.
        if query.is_empty() || web::secret(&query) || web::local_only(&query) {
            s.chat.error =
                Some(t("Use only public terms or a public link. Nothing was sent.").to_owned());
            return;
        }
        s.chat.error = None;
        let mut offer = out.offer;
        if let Some(item) = &mut offer {
            item.product = query.clone();
        }
        let entry = s.chat.outcomes.last_mut().unwrap();
        entry.pending = false;
        entry.query = Some(query.clone());
        s.chat.thread[turn].1 = format!("{} · {}", t("Search the web"), query);
        begin(
            s,
            "",
            Outcome {
                query: Some(query.clone()),
                offer: offer.clone(),
                ..Default::default()
            },
        );
        assistant::start_search(s, query, offer);
    } else if let Some(mut job) = out.job {
        if job.web_url().is_some_and(|url| private(s, url))
            || job.bot != s.bot_ui.active
            || scope(s).is_some_and(|id| job.project != Some(id))
        {
            return;
        }
        if let Some(why) = super::bot_routine::refused(s, &job) {
            s.chat.error = Some(why);
            return;
        }
        let fresh = job.id == 0;
        job.answers_in(s.chat.current);
        if !fresh {
            let Some(saved) = s.bot_ui.fleet.jobs.iter().find(|held| held.id == job.id) else {
                s.chat.error = Some(t("This routine was deleted meanwhile.").into());
                return;
            };
            job.catch_up(saved);
        }
        job.approve(chrono::Local::now());
        if let Some(id) = change(s, |f, db| f.save_job(db, &job)) {
            job.id = id;
            let short = job.short();
            let out = s.chat.outcomes.last_mut().unwrap();
            out.job = Some(job);
            out.pending = false;
            let held = &mut s.chat.thread[turn].1;
            *held = if out.drawn && [waits_words(true), waits_words(false)].contains(&held.as_str()) {
                t(if fresh { "“{0}” is active." } else { "“{0}” is changed." }).replace("{0}", &short)
            } else if out.drawn {
                format!("{held}\n\n{}", t(if fresh { "“{0}” is active." } else { "“{0}” is changed." }).replace("{0}", &short))
            } else {
                format!("{}\n\n{held}", t("Saved in My work."))
            };
            save_chats(s);
        } else if let Some(error) = s.bot_ui.error.take() {
            s.chat.error = Some(error);
        }
    }
}
/// An answer with the list its rows show, for copying and for the model.
pub(super) fn full_text(s: &App, turn: usize, said: &str) -> String {
    let mut text = said.to_owned();
    if let Some(out) = s.chat.outcomes.iter().find(|o| o.turn == turn) {
        out.rows.iter().for_each(|row| text.push_str(&format!("\n- {row}")));
        for found in (0..out.sources.len()).filter_map(|i| local::found(s, out, i)) {
            text.push_str(&format!("\n- {} ({})", found.title, found.under.unwrap_or_default()));
            found.lines.iter().for_each(|line| text.push_str(&format!("\n  {line}")));
        }
    }
    text
}
/// Whether the card under this answer waits for the user.
pub(super) fn asks(s: &App, turn: usize) -> bool {
    let waits = |out: &&Outcome| {
        out.pending || out.clarify.is_some() || out.choices || out.profile || out.dropping.is_some() || !out.options.is_empty()
    };
    s.chat.outcomes.iter().filter(|out| out.turn == turn).any(|out| waits(&out))
}
fn cancel(s: &mut App, turn: usize) {
    if let Some(out) = s
        .chat
        .outcomes
        .last_mut()
        .filter(|o| o.turn == turn && o.pending)
    {
        *out = Outcome {
            turn,
            ..Default::default()
        };
        s.chat.thread[turn].1 = t("Cancelled").into();
        save_chats(s);
    }
}

fn preview(s: &mut App, turn: usize) {
    let Some(out) = s
        .chat
        .outcomes
        .last_mut()
        .filter(|o| o.turn == turn && o.pending)
    else {
        return;
    };
    if let (Some(db), Some(job)) = (s.store.reader(), out.job.as_ref()) {
        match job.preview(db) {
            Ok(r) => {
                out.preview = Some(r.body);
                out.sources = r.tasks.into_iter().map(Source::Task).collect();
            }
            Err(msg) => out.preview = Some(msg),
        }
        save_chats(s);
    }
}

/// One row of an answer: a title with what stands under it, and a date at the right.
#[derive(Default)]
struct Entry {
    title: String,
    under: Option<String>,
    /// What was found in this source.
    lines: Vec<String>,
    date: String,
    late: bool,
}

impl Entry {
    fn draw(self, label: String, k: &Kit) -> El {
        let faint = |words: String| text(words).font(face(12., 400.).lh(17.)).color(k.c.text_muted);
        let date = (!self.date.is_empty())
            .then(|| faint(self.date).color(if self.late { k.c.danger.fg } else { k.c.text_muted }));
        let head = row()
            .w_full()
            .gap(16.)
            .center_y()
            .child(
                col()
                    .grow(1.)
                    .w(0.)
                    .gap(1.)
                    .child(
                        text(self.title)
                            .font(face(13., 600.).lh(18.))
                            .color(k.c.text_base)
                            .wrap()
                            .w_full(),
                    )
                    .children(self.under.map(|under| faint(under).truncate())),
            )
            .children(date);
        let body = if self.lines.is_empty() {
            head.min_h(40.).py(8.)
        } else {
            let line = |words| text(words).font(face(13., 400.).lh(19.)).color(k.c.text_base).wrap().w_full();
            col().w_full().py(8.).gap(4.).child(head).children(self.lines.into_iter().map(line))
        };
        body.border_sides([0., 0., 1., 0.], k.c.border_muted)
            .hover_fill(k.c.hover)
            .role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
    }
}

/// A task of a list, read from the words the list holds for it.
fn item(s: &App, source: Source, words: &str) -> Entry {
    let (mut title, mut under, mut date) = (words, None, "");
    if let Source::Task(id) = source
        && let Some(task) = s.store.task(id)
        && let Some(rest) = words.strip_prefix(task.title.as_str())
        && (rest.is_empty() || rest.starts_with(" · "))
    {
        title = &words[..task.title.len()];
        date = rest.strip_prefix(" · ").unwrap_or_default();
        let place = match s.store.project_name(task.project_id) {
            Some(name) => name.to_owned(),
            None => format!("#{id}"),
        };
        if let Some(rest) = date.strip_prefix(place.as_str())
            && (rest.is_empty() || rest.starts_with(" · "))
        {
            under = Some(place);
            date = rest.strip_prefix(" · ").unwrap_or_default();
        }
    }
    let late = t("overdue since {0}").split("{0}").next().is_some_and(|start| date.starts_with(start));
    Entry { title: title.to_owned(), under, date: date.to_owned(), late, ..Default::default() }
}

fn long(words: &str, k: &Kit) -> El {
    let words: String = words.chars().take(300).collect();
    row()
        .min_h(28.)
        .px(10.)
        .py(6.)
        .shrink()
        .center_y()
        .radius(7.)
        .border(1., k.c.text_base.alpha(0.16))
        .hover_fill(k.c.hover)
        .role("button")
        .label(words.clone())
        .focusable(true)
        .press_on_return()
        .child(text(words).font(face(12., 600.).lh(16.)).color(k.c.text_base).wrap().shrink())
}

pub(super) fn card(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let out = s.chat.outcomes.iter().find(|o| o.turn == turn)?;
    let current = turn + 1 == s.chat.thread.len() && !s.chat.busy();
    let mut body = col().w_full().gap(6.);
    let mut actions = row().w_full().flex_wrap().gap(6.);
    if out.reminder {
        actions = actions.children(super::bot_remind::answer_buttons(s, k));
    }
    if let Some(id) = out.run {
        let run = &s.bot_ui.fleet.report(s.store.reader()?, id)?;
        body = body.children(super::bot_remind::live(s, run, k));
        if !super::bot_remind::is_reminder(run) {
            actions = actions.children(bot_view::keep_buttons(run, k));
        }
    }
    if let Some(job) = out.job.as_ref().filter(|_| out.drawn) {
        let live = s.bot_ui.fleet.jobs.iter().find(|held| held.id == job.id && job.id != 0);
        body = body.children(match live {
            Some(old) if out.pending => {
                let impact = old.impact(job, chrono::Local::now());
                Some(super::bot_routine_card::change(job, &impact, k))
            }
            // Once it is saved, the panel and the dialog show it as it is now.
            Some(_) => None,
            None if out.pending => Some(super::bot_routine_card::offer(s, job, k)),
            None => None,
        });
    }
    if current && out.pending {
        if out.query.is_some() {
            body = body.child(
                TextInput::new(&s.chat.web_terms)
                    .width(None)
                    .placeholder(t("Public search terms"))
                    .on_edit(|s: &mut App| &mut s.chat.web_terms)
                    .build(k)
                    .key("bot-public-terms"),
            );
        }
        if let Some(label) = if let Some(j) = &out.job {
            let old = s.bot_ui.fleet.jobs.iter().find(|held| held.id == j.id && j.id != 0);
            Some(match old.filter(|_| out.drawn) {
                Some(old) => super::bot_routine_card::consent(&old.impact(j, chrono::Local::now())),
                None if j.monitoring() => "Start monitoring",
                None if out.drawn => "Activate routine",
                None => "Activate",
            })
        } else {
            out.query
                .as_ref()
                .filter(|_| !s.chat.web_terms.text.trim().is_empty())
                .map(|_| "Check the web")
        } {
            actions = actions.child(
                btn(None, t(label), Look::Primary, false, k)
                    .key("bot-confirm")
                    .on_press(move |s: &mut App| confirm(s, turn)),
            );
        }
        if out.job.as_ref().is_some_and(|j| j.web_url().is_none() && j.ask().is_none()) {
            actions = actions.child(
                btn(None, t("Try now"), Look::Outline, false, k)
                    .key("bot-preview")
                    .on_press(move |s: &mut App| preview(s, turn)),
            );
        }
        if let Some(job) = &out.job {
            let asks = job.ask().is_some();
            actions = actions.child(
                btn(None, t("Edit"), Look::Outline, false, k)
                    .key("bot-edit")
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                        if asks {
                            if let Some(job) = held_job(s) {
                                super::bot_form::edit_waiting(s, &job);
                            }
                            return;
                        }
                        s.chat.said = Some(t("What would you like to change?").into());
                        tx.focus("chat-input", false);
                    }),
            );
        }
        actions = actions.child(
            btn(None, t("Cancel"), Look::Ghost, false, k)
                .key("bot-cancel")
                .on_press(move |s: &mut App| cancel(s, turn)),
        );
    }
    if current
        && !out.pending
        && out.query.is_some()
        && super::assistant_side::sources(&s.chat.thread[turn].1).is_empty()
    {
        let q = out.query.clone().unwrap_or_default();
        actions = actions.child(
            btn(None, t("Try again"), Look::Outline, false, k)
                .key("bot-again-web")
                .on_press(public::again),
        );
        actions = actions.child(
            btn(None, t("Edit search"), Look::Outline, false, k)
                .key("bot-retry-web")
                .on_press(move |s: &mut App| {
                    s.chat.web_terms = TextEdit::new(&q);
                    if let Some(out) = s.chat.outcomes.last_mut() {
                        out.pending = true;
                    }
                }),
        );
    }
    if let Some(id) = out.existing {
        actions = actions.child(
            btn(None, t("Edit"), Look::Outline, false, k)
                .key(format!("bot-edit-saved-{turn}"))
                .on_press(move |s: &mut App| super::bot_form::edit(s, id)),
        );
    }
    if let Some(id) = out
        .dropping
        .filter(|id| s.bot_ui.fleet.jobs.iter().any(|job| job.id == *id))
    {
        actions = actions.child(
            btn(None, t("Delete this routine"), Look::Danger, false, k)
                .key("routine-drop")
                .on_press(move |s: &mut App| {
                    if change(s, |f, db| f.delete_job(db, id)).is_some() {
                        s.chat.thread[turn].1 = t("Routine deleted.").into();
                        save_chats(s);
                    }
                }),
        );
    }
    if !out.pending
        && let Some(id) = out.job.as_ref().filter(|job| job.ask().is_some()).map(|job| job.id)
        && s.bot_ui.fleet.jobs.iter().any(|job| job.id == id)
    {
        actions = actions
            .child(
                btn(None, t("Run now"), Look::Outline, false, k)
                    .key(format!("routine-run-{turn}"))
                    .on_press(move |s: &mut App| super::bot_routine::run_now(s, id)),
            )
            .child(
                btn(None, t("Open routine"), Look::Ghost, false, k)
                    .key(format!("routine-work-{turn}"))
                    .on_press(move |s: &mut App| super::bot_routine_view::open(s, id)),
            );
    }
    if let Some(id) = out.note {
        actions = actions.child(
            btn(None, t("Open note"), Look::Outline, false, k)
                .key(format!("bot-note-{turn}"))
                .on_press(move |s: &mut App| Source::Note(id).open(s)),
        );
    }
    if current && out.profile {
        actions = actions.child(
            btn(None, t("Open profile"), Look::Outline, false, k)
                .key("bot-open-profile")
                .on_press(bot_view::profile),
        );
    }
    if current && out.choices {
        for (label, prompt) in [
            ("Check overdue tasks", "Which tasks are overdue?"),
            ("Prepare a report", "Show my tasks"),
        ] {
            actions = actions.child(btn(None, t(label), Look::Outline, false, k).on_press(
                move |s: &mut App| {
                    s.chat.prompt = TextEdit::new(t(prompt));
                    assistant::ask(s, false);
                },
            ));
        }
    }
    if current {
        for (i, (label, sent)) in out.options.iter().enumerate() {
            let sent = sent.clone();
            actions = actions.child(
                long(label, k)
                    .key(format!("bot-option-{i}"))
                    .on_press(move |s: &mut App| {
                        s.chat.prompt = TextEdit::new(&sent);
                        assistant::ask(s, false);
                    }),
            );
        }
    }
    if let Some(id) = out.paused.filter(|id| {
        s.bot_ui
            .fleet
            .jobs
            .iter()
            .any(|j| j.id == *id && j.bot == s.bot_ui.active && !j.enabled)
    }) {
        actions = actions.child(btn(None, t("Undo"), Look::Outline, false, k).on_press(
            move |s: &mut App| {
                if change(s, |f, db| f.enable_job(db, id, true)).is_some() {
                    if let Some(o) = s.chat.outcomes.iter_mut().find(|o| o.turn == turn) {
                        o.paused = None;
                    }
                    s.chat.thread[turn].1 = t("Active").into();
                    save_chats(s);
                }
            },
        ));
    }
    if let Some(preview) = &out.preview {
        body = body.child(
            text(preview.clone())
                .font(face(13., 400.))
                .color(k.c.text_base)
                .wrap(),
        );
    }
    // The choices already show these tasks.
    let shown = if out.options.is_empty() { out.sources.as_slice() } else { &[] };
    for (i, source) in shown.iter().copied().enumerate() {
        if let Some((label, _)) = source.describe(s) {
            let (entry, label) = match local::found(s, out, i) {
                Some(found) => {
                    let label = [&[label], found.lines.as_slice()].concat().join(". ");
                    (found, label)
                }
                None => {
                    body = body.children(local::opened(out, i).map(|lines| {
                        text(lines.to_owned()).font(face(13., 400.)).color(k.c.text_base).wrap()
                    }));
                    let words = out.rows.get(i).unwrap_or(&label);
                    (item(s, source, words), words.clone())
                }
            };
            body = body.child(
                entry
                    .draw(label, k)
                    .key(format!("result-{turn}-{i}"))
                    .on_press(move |s: &mut App| source.open(s)),
            );
        } else {
            body = body.child(
                text(t("Source unavailable"))
                    .font(face(12., 400.))
                    .color(k.c.text_muted),
            );
        }
    }
    Some(body.child(actions))
}

#[cfg(test)]
pub(self) fn notch_reminder_pending_for_test(app: &App) -> Option<usize> {
    app.chat.outcomes.last().filter(|o| o.pending).map(|o| o.turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_only_reuses_public_terms() {
        assert_eq!(
            web::followup("panen kopi 2025", "Bandingkan dengan tahun lalu", 2026),
            Some("panen kopi 2024 2025".to_owned())
        );
        assert_eq!(
            web::followup("current output", "Compare with last year", 2026),
            Some("output 2025 2026".to_owned())
        );
        assert!(web::followup("output", "Monitor this", 2026).is_none());
    }
    #[test]
    fn conversational_bot_setup() {
        assert_eq!(
            bot_name("Buat bot Rani untuk proyek Toko"),
            Some(("Rani", "untuk proyek Toko"))
        );
        assert_eq!(
            bot_name("Create a bot named Eka for the website"),
            Some(("Eka", "for the website"))
        );
        assert!(bot_name("Buat tugas cek invoice").is_none());
        assert_eq!(
            bot_name("Buat Rani buat bantu urusan proyek Toko."),
            Some(("Rani", "buat bantu urusan proyek Toko."))
        );
    }

    /// Runs one test in its own process, because the workspace folder comes from an env var.
    fn isolated(name: &str) -> bool {
        const CHILD: &str = "VESTRA_BOT_TEST_CHILD";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = vestra_core::database_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = vestra_core::open_database(&path).unwrap();
        vestra_core::create_project(&db, "Toko".into(), String::new(), None).unwrap();
        drop(db);
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("pages::bot_requests::tests::{name}")])
            .args(["--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env("VESTRA_WORKSPACE_ROOT", dir.path())
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && out.contains("1 passed"),
            "{out}\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
        false
    }

    fn start() -> App {
        let mut app = crate::workspace(false);
        assert!(app.store.error.is_none(), "{:?}", app.store.error);
        crate::pages::bot_view::load(&mut app);
        crate::pages::load_chats(&mut app);
        app
    }

    // Independent wording cases are independent workspaces, not separate chats of the same bot.
    fn fresh_start() -> (tempfile::TempDir, App) {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        crate::pages::bot_view::load(&mut app);
        app.store.write(|db| vestra_core::create_project(db, "Toko".into(), String::new(), None)).unwrap();
        crate::pages::load_chats(&mut app);
        (root, app)
    }

    fn active(app: &App) -> usize {
        app.bot_ui.fleet.jobs.iter().filter(|j| j.enabled).count()
    }

    fn pending(app: &App) -> Option<usize> {
        app.chat
            .outcomes
            .last()
            .filter(|o| o.pending)
            .map(|o| o.turn)
    }

    #[test]
    fn weekly_report_follows_the_requested_timing() {
        if !isolated("weekly_report_follows_the_requested_timing") {
            return;
        }
        for (words, scheduled) in [
            ("Buat laporan mingguan proyek Toko", false),
            ("Ringkas perkembangan proyek Toko minggu ini", false),
            ("Weekly review for project Toko", false),
            (
                "Setiap Senin jam 08.45 buat laporan mingguan proyek Toko",
                true,
            ),
            (
                "Every Monday at 08:45 send a weekly digest for project Toko",
                true,
            ),
            (
                "Jadwalkan laporan mingguan proyek Toko hari Senin jam 08.45",
                true,
            ),
        ] {
            let (_root, mut app) = fresh_start();
            assert!(handle(&mut app, words), "{words}");
            assert_eq!(app.chat.drafts.is_empty(), scheduled, "{words}");
            assert_eq!(pending(&app).is_some(), scheduled, "{words}");
            assert_eq!(active(&app), 0, "{words}");
        }
    }

    #[test]
    fn a_scheduled_weekly_digest_asks_for_its_project() {
        if !isolated("a_scheduled_weekly_digest_asks_for_its_project") {
            return;
        }
        for reply in ["Toko", "proyek toko."] {
            let (_root, mut app) = fresh_start();
            assert!(handle(
                &mut app,
                "Setiap Senin jam 08.45 buat laporan mingguan"
            ));
            assert!(pending(&app).is_none());
            assert_eq!(
                app.chat.thread.last().unwrap().1,
                t("Which project should I use?")
            );
            assert!(handle(&mut app, reply), "{reply}");
            let turn = pending(&app).unwrap();
            let card = &app.chat.thread[turn].1;
            assert!(card.contains("Toko") && card.contains("08:45"), "{card}");
            assert!(!card.contains(t("Tasks in {0}").split('{').next().unwrap()));
            preview(&mut app, turn);
            let shown = app.chat.outcomes.last().unwrap().preview.clone().unwrap();
            assert!(shown.starts_with(t("Weekly digest")), "{shown}");
        }
    }

    #[test]
    fn a_request_for_vestra_is_told_from_other_words() {
        if !isolated("a_request_for_vestra_is_told_from_other_words") {
            return;
        }
        let talked = || {
            let (root, mut app) = fresh_start();
            app.chat.thread = vec![(true, "Hai".into()), (false, "Halo".into())];
            (root, app)
        };
        for words in [
            "Buat bot Kasir yang selalu mencocokkan nomor referensi dulu",
            "Create a bot named Cashier that always checks the reference first",
            "Cari catatan gaji karyawan, hanya kalau statusnya aktif",
            "Cari catatan yang harus dibaca kalau rapat",
            "Cari invoice Acme, hanya yang belum dibayar, jangan yang lunas",
            "Find my salary notes, only use the latest if there are two",
            "Search my notes for the salary list, only the first one",
            "Cari waktu untuk tugas hari ini, harus pagi kalau bisa",
            "Ringkas tugas yang telat, jangan yang selesai, hanya proyek ini",
            "Ringkas tugas yang telat jangan yang selesai hanya minggu ini",
            "Tugas yang telat, jangan yang selesai, hanya minggu ini",
            "Which tasks are overdue? Only show the first five, never the done ones",
            "What should I work on first, if nothing is urgent show what is due, never done tasks",
            "Halo Vestra, tolong cek tugas hari ini dulu, jangan yang selesai, hanya proyek Toko",
            "Cek proyek Toko, tugas yang telat saja, jangan yang selesai, hanya minggu ini",
            "Untuk proyek Toko, tampilkan tugas yang telat, jangan yang selesai, hanya minggu ini",
            "Setiap Senin jam 08.45 ringkas tugas, jangan yang selesai, hanya yang telat",
            "Kalau tenggat proyek Toko mundur, kabari aku dan jangan ubah tugasnya",
            "Buat laporan mingguan proyek Toko, jangan yang selesai, hanya yang telat",
            "Siapkan bahan rapat besok, jangan terlalu panjang, hanya poin penting",
            "Urus proyek Toko, jangan ubah tenggat, hanya cek hambatan",
            "Cari di web harga kopi terbaru, hanya sumber resmi, jangan blog",
            "Kurs dolar hari ini berapa? Hanya dari bank sentral, jangan blog",
        ] {
            // A web request would leave this computer.
            if !words.contains("web") {
                let (_root, mut app) = talked();
                assert!(handle(&mut app, words), "{words}");
            }
        }
        for words in [
            "Cocokkan nomor referensi dulu. Kalau kosong, pakai tanggal dan nominal. Tandai kalau ada dua kandidat.",
            "Untuk rekonsiliasi, pakai nomor referensi dulu. Hanya kalau referensi bank kosong, gunakan tanggal dan nominal.",
            "Cek nomor referensi dulu. Kalau kosong, pakai tanggal dan nominal.",
            "Setiap kali rekonsiliasi, pakai nomor referensi dulu",
            "Kalau kurs beda, selalu pakai kurs tengah",
            "Kurs tengah bank sentral, jangan kurs jual, harus konsisten",
            "Periksa tanggal jatuh tempo dulu, kalau kosong pakai tanggal faktur",
            "Laporan mingguan harus selalu mulai dari hambatan",
            "Cari referensi dulu, kalau kosong pakai tanggal",
            "Cari keputusannya, kalau tidak ada tulis tidak ada, jangan menebak",
            "Stop dan tanya kalau laporan tidak lengkap. Jangan menebak.",
            "Always list decisions before tasks",
            "List the decisions first, then the tasks, always",
            "Kurang tepat, tugas yang telat harus di atas, jangan di bawah",
            "Kalau tanggal jatuh tempo kosong, beri tahu aku, jangan menebak",
            "Tampilkan tugas pakai tabel, jangan daftar",
        ] {
            // With an AI connected these reach it, because they are no request for a list.
            let (_root, mut app) = talked();
            assert!(!exact(&mut app, words), "{words}");
        }
    }

    #[test]
    fn schedules_wait_for_one_approval_across_cancel_and_restart() {
        if !isolated("schedules_wait_for_one_approval_across_cancel_and_restart") {
            return;
        }
        let words = "Setiap Senin dan Kamis pukul 08.45 ringkas tugas";
        let mut app = start();
        assert!(handle(&mut app, words));
        let turn = pending(&app).unwrap();
        assert_eq!((active(&app), active(&start())), (0, 0));
        cancel(&mut app, turn);
        confirm(&mut app, turn);
        assert_eq!((active(&app), active(&start())), (0, 0));

        assert!(handle(&mut app, words));
        let turn = pending(&app).unwrap();
        confirm(&mut app, turn);
        confirm(&mut app, turn);
        cancel(&mut app, turn);
        assert_eq!((active(&app), active(&start())), (1, 1));

        let mut app = start();
        let original_job = app.bot_ui.fleet.jobs.iter().find(|job| job.enabled).unwrap().clone();
        let original = original_job.id;
        let schedule = original_job.when();
        let before_approval = serde_json::to_value(&original_job).unwrap();
        assert!(handle(&mut app, words));
        assert_eq!(serde_json::to_value(app.bot_ui.fleet.jobs.iter().find(|job| job.id == original).unwrap()).unwrap(), before_approval, "request alone must not change a saved routine");
        // The continuous conversation retains the previous routine card. Repeating its exact
        // request may be treated as an edit, but confirmation must target the same saved job.
        if let Some(turn) = pending(&app) {
            assert_eq!(held_job(&app).unwrap().id, original);
            confirm(&mut app, turn);
            confirm(&mut app, turn);
        }
        assert_eq!(active(&app), 1);
        assert_eq!(app.bot_ui.fleet.jobs.iter().find(|job| job.enabled).unwrap().id, original);
        let reopened = start();
        assert_eq!(active(&reopened), 1);
        let held = reopened.bot_ui.fleet.jobs.iter().find(|job| job.enabled).unwrap();
        assert_eq!(held.id, original);
        assert_eq!(held.when(), schedule);
    }

    #[test]
    fn a_day_answer_completes_the_question() {
        if !isolated("a_day_answer_completes_the_question") {
            return;
        }
        for (words, reply, day) in [
            ("Setiap minggu jam 08.45 ringkas tugas", "Minggu", "Sunday"),
            (
                "Setiap minggu jam 08.45 ringkas tugas",
                "hari Senin",
                "Monday",
            ),
            ("Every week at 08:45 show my tasks", "Thursday", "Thursday"),
        ] {
            let (_root, mut app) = fresh_start();
            assert!(handle(&mut app, words));
            assert!(pending(&app).is_none(), "{words}");
            assert!(handle(&mut app, reply), "{words} / {reply}");
            let turn = pending(&app).unwrap();
            let held = app.chat.outcomes.iter().find(|out| out.turn == turn).unwrap();
            let plan = held.job.as_ref().unwrap().plan(chrono::Local::now());
            assert!(plan.contains(t(day)) && plan.contains("08:45"), "{plan}");
            assert_eq!(active(&app), 0);
        }
    }

    #[test]
    fn reminder_routine_keeps_prompt_and_later_question_passes_to_chat() {
        if !isolated("reminder_routine_keeps_prompt_and_later_question_passes_to_chat") {
            return;
        }
        let mut app = start();
        let prompt = "ingetin saya tiap senin jam 9 soal apa aja yang perlu di siapkan di hari itu , informasi kurs, harga bonds, harga mm dll ya";
        assert!(handle(&mut app, prompt));
        let turn = pending(&app).expect("expected pending routine card");
        let job = held_job(&app).expect("expected held routine job");
        let ask = job.ask().expect("expected AI routine with user instruction, not generic task report");
        let what = ask.what.to_lowercase();
        assert!(
            what.contains("kurs") && what.contains("bonds") && what.contains("mm"),
            "expected instruction preserved, got: {}",
            ask.what
        );
        confirm(&mut app, turn);
        assert!(pending(&app).is_none());
        assert_eq!(active(&app), 1);

        assert!(
            !handle(&mut app, "anda tau apa aja tentang trasury system analyst"),
            "ordinary question after saved AI routine must pass to chat"
        );
        assert!(pending(&app).is_none());

        // Also verify after a saved local task routine:
        let mut app2 = start();
        assert!(handle(&mut app2, "Setiap Senin jam 09:00 ringkas tugas"));
        let turn2 = pending(&app2).unwrap();
        confirm(&mut app2, turn2);
        assert!(
            !handle(&mut app2, "anda tau apa aja tentang trasury system analyst"),
            "ordinary question after saved local routine must pass to chat"
        );
        assert!(pending(&app2).is_none());

        // Switching topic while a routine card is still pending clears pending state:
        let mut app3 = start();
        assert!(handle(&mut app3, "Setiap Selasa jam 09:00 ringkas tugas"));
        assert!(pending(&app3).is_some());
        assert!(
            !handle(&mut app3, "anda tau apa aja tentang trasury system analyst"),
            "switching topic from pending routine must pass to chat"
        );
        assert!(pending(&app3).is_none());

        // Cancelling a pending routine also leaves no sticky state:
        let mut app4 = start();
        assert!(handle(&mut app4, "Setiap Rabu jam 09:00 ringkas tugas"));
        let turn4 = pending(&app4).unwrap();
        cancel(&mut app4, turn4);
        assert!(!handle(&mut app4, "anda tau apa aja tentang trasury system analyst"));
        assert!(pending(&app4).is_none());
    }
}

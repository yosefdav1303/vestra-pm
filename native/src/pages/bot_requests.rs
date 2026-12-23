use super::{
    assistant::{self, save_chats},
    assistant_web as web, bot_actions,
    bot_view::{self, change, scope},
    parts::{Look, btn, face},
};
use crate::{
    App, Page,
    bots::{self, Job},
    i18n::t,
};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, TextInput};
use serde::{Deserialize, Serialize};

mod local;
use local::Source;
pub(super) use local::{Search, poll_search, search};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Outcome {
    pub turn: usize,
    job: Option<Job>,
    pending: bool,
    paused: Option<i64>,
    pub(super) query: Option<String>,
    offer: Option<super::bot_prices::Offer>,
    note: Option<i64>,
    existing: Option<i64>,
    sources: Vec<Source>,
    comparison: bool,
    evidence: Vec<local::Evidence>,
    preview: Option<String>,
    clarify: Option<String>,
    choices: bool,
}

fn begin(s: &mut App, prompt: &str, mut result: Outcome) {
    if !prompt.is_empty() {
        s.chat.thread.push((true, prompt.to_owned()));
    }
    result.turn = s.chat.thread.len();
    s.chat.web_terms = TextEdit::new(result.query.as_deref().unwrap_or_default());
    s.chat.outcomes.push(result);
    s.chat.prompt = assistant::cleared_prompt();
    s.chat.used.clear();
    s.chat.plan = Default::default();
}

fn answer(s: &mut App, prompt: &str, msg: impl Into<String>, result: Outcome) {
    begin(s, prompt, result);
    s.chat.thread.push((false, msg.into()));
    save_chats(s);
}

pub(super) fn is_prompt(s: &App, turn: usize) -> bool {
    s.chat.outcomes.iter().any(|o| o.turn == turn)
}

pub(super) fn active_sources(s: &App) -> Vec<(String, usize)> {
    previous(s)
        .map(|o| {
            o.sources
                .iter()
                .enumerate()
                .filter_map(|(i, source)| Some((source.describe(s)?.0, i)))
                .collect()
        })
        .unwrap_or_default()
}
pub(super) fn open_source(s: &mut App, id: usize) {
    if let Some(source) = previous(s).and_then(|o| o.sources.get(id)).copied() {
        source.open(s);
    }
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

fn private(s: &App, q: &str) -> bool {
    let lower = q.to_lowercase();
    let named = |name: &str| {
        name.trim().chars().count() >= 3 && lower.contains(&name.trim().to_lowercase())
    };
    web::sensitive(q)
        || s.store.projects.iter().any(|p| named(&p.name))
        || s.store.files.iter().any(|f| named(&f.name))
        || s.store.notes.iter().any(|n| named(&n.title))
        || s.store.tasks.iter().any(|task| named(&task.title))
}

fn followup_query(last: &str, prompt: &str, year: i32) -> Option<String> {
    let words = prompt.to_lowercase();
    if !["bandingkan", "compare", "how about", "bagaimana", "gimana"]
        .iter()
        .any(|w| words.contains(w))
        || ![
            "tahun lalu",
            "tahun sebelumnya",
            "last year",
            "previous year",
        ]
        .iter()
        .any(|w| words.contains(w))
    {
        return None;
    }
    let mut period = None;
    let mut public = Vec::new();
    for part in last.split_whitespace() {
        let lower = part.to_lowercase();
        if matches!(
            lower.as_str(),
            "today"
                | "now"
                | "latest"
                | "current"
                | "sekarang"
                | "hari"
                | "ini"
                | "terbaru"
                | "terkini"
                | "saat"
                | "tahun"
                | "year"
        ) {
            continue;
        }
        if let Ok(n) = part.parse::<i32>()
            && (1901..=2100).contains(&n)
        {
            period = Some(n);
        } else {
            public.push(part);
        }
    }
    let year = period.unwrap_or(year);
    (!public.is_empty()).then(|| format!("{} {} {}", public.join(" "), year - 1, year))
}

fn public_search(s: &mut App, prompt: &str, explicit: bool) {
    let q = web::query(prompt);
    if q.trim().is_empty() || !s.chat.docs.is_empty() || web::sensitive(prompt) || private(s, &q) {
        answer(
            s,
            t("Search the web"),
            t("Use only public terms or a public link. Nothing was sent."),
            Outcome {
                query: Some(String::new()),
                pending: true,
                ..Default::default()
            },
        );
    } else if !explicit {
        answer(
            s,
            prompt,
            t("Check public sources for this question? Only these words will be sent."),
            Outcome {
                query: Some(q),
                pending: true,
                ..Default::default()
            },
        );
    } else {
        begin(
            s,
            prompt,
            Outcome {
                query: Some(q.clone()),
                ..Default::default()
            },
        );
        assistant::start_search(s, q, None);
    }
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

fn parse_job(s: &App, words: &str, previous: Option<&Job>) -> Option<Result<Job, String>> {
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
        bots::parse(
            words,
            active,
            std::slice::from_ref(project),
            &tasks,
            previous,
        )
    } else {
        bots::parse(words, active, &s.store.projects, &s.store.tasks, previous)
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

fn propose(s: &mut App, prompt: &str, mut job: Job) {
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
    if !job.immediate()
        && let Some(existing) = s.bot_ui.fleet.identical_job(&job)
    {
        let msg = format!(
            "{}\n\n{}",
            t("This is already in My work."),
            existing.summary()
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
    let msg = if job.immediate() {
        let Some(db) = s.store.reader() else {
            return answer(s, prompt, t("Source unavailable"), result);
        };
        match job.preview(db) {
            Ok(report) => {
                job.remember(&report.tasks);
                result.sources = report.tasks.into_iter().map(Source::Task).collect();
                report.body
            }
            Err(e) => return answer(s, prompt, e, result),
        }
    } else {
        result.pending = true;
        job.summary()
    };
    result.job = Some(job);
    answer(s, prompt, msg, result);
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
    let lower = prompt.to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|term| lower.contains(term));
    if bot_actions::pasted(s, prompt) {
        return true;
    }
    if local::attachments(s, prompt) {
        return true;
    }
    let mixed = has(&["bandingkan", "compare", "cocokkan"])
        && has(&[
            "publik", "public", "internet", "web", "online", "resmi", "official", "tarif", "harga",
            "price", "rate",
        ]);
    if web::local_only(prompt) {
        search(s, prompt);
        return true;
    }
    if mixed && (!s.chat.docs.is_empty() || has(&["pdf", "penawaran", "quote", "offer"])) {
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
    if let Some(last) = previous(s)
        .filter(|o| !o.pending)
        .and_then(|o| o.query.as_deref())
        && let Some(q) = followup_query(last, prompt, chrono::Datelike::year(&chrono::Local::now()))
    {
        answer(
            s,
            prompt,
            t("Check public sources for this question? Only these words will be sent."),
            Outcome {
                query: Some(q),
                pending: true,
                ..Default::default()
            },
        );
        return true;
    }
    let mut watch_request = prompt.to_owned();
    if let Some(last) = previous(s).filter(|o| o.query.is_some() && !o.pending)
        && !prompt.contains("://")
        && let Some(url) = web::watch_url(&s.chat.thread[last.turn].1)
    {
        watch_request.push(' ');
        watch_request.push_str(&url);
    }
    if let Some(watch) = bots::web_watch(&watch_request, s.bot_ui.active) {
        match watch {
            Ok(job)
                if job.web_url().is_some_and(|url| !private(s, url)) && s.chat.docs.is_empty() =>
            {
                propose(s, prompt, job)
            }
            Ok(_) => answer(
                s,
                prompt,
                t("Use only public terms or a public link. Nothing was sent."),
                Outcome::default(),
            ),
            Err(e) => answer(s, prompt, e, Outcome::default()),
        }
        return true;
    }
    if web::wants(prompt) || web::wants_current(prompt) || mixed || prompt.starts_with("https://") {
        public_search(
            s,
            prompt,
            web::wants(prompt) || prompt.starts_with("https://"),
        );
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
    if local::explicit(&lower) {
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
    let combined;
    let words = if let Some(ask) = prev.and_then(|o| o.clarify.as_ref()).filter(|_| {
        lower.chars().next().is_some_and(|c| c.is_ascii_digit()) || lower.starts_with("jam ")
    }) {
        combined = format!("{ask} {prompt}");
        &combined
    } else {
        prompt
    };
    if let Some(result) = parse_job(s, words, previous_job) {
        match result {
            Ok(job) => propose(s, prompt, job),
            Err(msg) => answer(
                s,
                prompt,
                msg,
                Outcome {
                    clarify: Some(words.to_owned()),
                    ..Default::default()
                },
            ),
        }
        return true;
    }
    false
}

fn confirm(s: &mut App, turn: usize) {
    if s.chat.busy() {
        return;
    }
    let Some(out) = previous(s).filter(|o| o.pending && o.turn == turn).cloned() else {
        return;
    };
    if out.query.is_some() {
        let query = s.chat.web_terms.text.trim().to_owned();
        if query.is_empty() || private(s, &query) || web::local_only(&query) {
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
        if let Some(id) = change(s, |f, db| f.save_job(db, &job)) {
            job.id = id;
            let out = s.chat.outcomes.last_mut().unwrap();
            out.job = Some(job);
            out.pending = false;
            s.chat.thread[turn].1 =
                format!("{}\n\n{}", t("Saved in My work."), s.chat.thread[turn].1);
            save_chats(s);
        }
    }
}
fn save_result(s: &mut App, turn: usize) {
    let Some(out) = s
        .chat
        .outcomes
        .iter()
        .find(|o| o.turn == turn && o.note.is_none() && !o.pending)
    else {
        return;
    };
    let Some((false, body)) = s.chat.thread.get(turn) else {
        return;
    };
    let project = scope(s).or_else(|| out.job.as_ref().and_then(|j| j.project));
    let title = out
        .query
        .as_deref()
        .unwrap_or_else(|| body.lines().next().unwrap_or("Vestra"))
        .chars()
        .take(80)
        .collect::<String>();
    let body = body.clone();
    if let Some(note) = s.store.write(|db| {
        vestra_core::create_note(
            db,
            title,
            "Inbox".into(),
            String::new(),
            body,
            None,
            project,
        )
    }) {
        s.chat
            .outcomes
            .iter_mut()
            .find(|o| o.turn == turn)
            .unwrap()
            .note = Some(note.id);
        save_chats(s);
    }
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

pub(super) fn card(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let out = s.chat.outcomes.iter().find(|o| o.turn == turn)?;
    let current = turn + 1 == s.chat.thread.len() && !s.chat.busy();
    let mut body = col().w_full().gap(6.);
    let mut actions = row().w_full().flex_wrap().gap(6.);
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
            Some(if j.monitoring() {
                "Start monitoring"
            } else {
                "Activate"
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
        if out.job.as_ref().is_some_and(|j| j.web_url().is_none()) {
            actions = actions.child(
                btn(None, t("Try now"), Look::Outline, false, k)
                    .key("bot-preview")
                    .on_press(move |s: &mut App| preview(s, turn)),
            );
        }
        if out.job.is_some() {
            actions = actions.child(
                btn(None, t("Edit"), Look::Outline, false, k)
                    .key("bot-edit")
                    .on_press_tx(|s: &mut App, tx: &mut Tx| {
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
                .on_press(move |s: &mut App| edit_job(s, id)),
        );
    }
    if let Some(id) = out.note {
        actions = actions.child(
            btn(None, t("Open note"), Look::Outline, false, k)
                .key(format!("bot-note-{turn}"))
                .on_press(move |s: &mut App| Source::Note(id).open(s)),
        );
    } else if !out.pending
        && (out.comparison
            || (out.query.is_some()
                && !super::assistant_side::sources(&s.chat.thread[turn].1).is_empty())
            || out.job.as_ref().is_some_and(|j| j.immediate()))
    {
        actions = actions.child(
            btn(None, t("Save to Notes"), Look::Outline, false, k)
                .key(format!("bot-save-result-{turn}"))
                .on_press(move |s: &mut App| save_result(s, turn)),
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
    body = body.child(actions);
    for (i, source) in out.sources.iter().copied().enumerate() {
        if let Some((label, _)) = source.describe(s) {
            if let Some(excerpt) = local::evidence(s, out, i) {
                body = body.child(
                    text(excerpt)
                        .font(face(13., 400.))
                        .color(k.c.text_base)
                        .wrap(),
                );
            }
            let title = label.chars().take(56).collect::<String>();
            body = body.child(
                btn(None, &title, Look::Outline, false, k)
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
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_only_reuses_public_terms() {
        assert_eq!(
            followup_query("panen kopi 2025", "Bandingkan dengan tahun lalu", 2026),
            Some("panen kopi 2024 2025".to_owned())
        );
        assert_eq!(
            followup_query("current output", "Compare with last year", 2026),
            Some("output 2025 2026".to_owned())
        );
        assert!(followup_query("output", "Monitor this", 2026).is_none());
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
}

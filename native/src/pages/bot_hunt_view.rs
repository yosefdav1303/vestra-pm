//! Where a job research shows up: its message in the conversation it was made in, a task about
//! one of its jobs, and the list with the sites it read.

use super::bot_requests::{Outcome, Source};
use super::bot_view::{change, hint, label};
use super::parts::{Look, btn, face};
use crate::bots::hunt::{self, Find, State};
use crate::bots::{Extra, Job, Pick, Run};
use crate::i18n::t;
use crate::{App, Page, ui};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;

/// Jobs shown in the dialog.
const SHOWN: usize = 80;

/// Puts new messages of job researches into the conversations they were made in. A message
/// carries the number of its report, so nothing puts it there twice.
pub(super) fn deliver(s: &mut App) -> bool {
    // An answer on its way keeps its conversation as it is, and the Notch shows none.
    if s.notch || s.chat.busy() {
        return false;
    }
    let bot = s.bot_ui.active;
    let homes: Vec<(i64, i64)> = s
        .bot_ui
        .fleet
        .runs
        .iter()
        .filter(|run| run.bot == bot && run.unread() && matches!(run.extra, Extra::Jobs(_)))
        .filter_map(|run| {
            let job = s.bot_ui.fleet.jobs.iter().find(|job| Some(job.id) == run.job)?;
            Some((run.id, job.hunt()?.chat?))
        })
        .collect();
    let mut changed = false;
    for (run, home) in homes.into_iter().rev() {
        let there = |outcomes: &[Outcome]| outcomes.iter().any(|out| out.run == Some(run));
        if there(&s.chat.outcomes) || s.chat.chats.iter().any(|chat| there(&chat.outcomes)) {
            continue;
        }
        let Some(report) = s.store.reader().and_then(|db| s.bot_ui.fleet.report(db, run)) else { continue };
        if s.chat.current == Some(home) {
            let turn = s.chat.thread.len();
            s.chat.outcomes.push(Outcome::report_at(turn, run));
            s.chat.thread.push((false, report.body));
        } else if let Some(chat) = s.chat.chats.iter_mut().find(|chat| chat.id == home) {
            let turn = chat.turns.len();
            chat.outcomes.push(Outcome::report_at(turn, run));
            chat.turns.push((false, report.body));
        } else {
            // The conversation was deleted, so opening the report makes a new one.
            continue;
        }
        super::assistant::save_chats(s);
        changed = true;
    }
    changed | seen(s)
}

/// A message in the conversation on screen has been read.
fn seen(s: &mut App) -> bool {
    if s.page != Page::Assistant || s.bot_ui.away || !super::bot_view::chatting(s) {
        return false;
    }
    let shown: Vec<i64> = s.chat.outcomes.iter().filter_map(|out| out.run).collect();
    let new: Vec<i64> = s
        .bot_ui
        .fleet
        .runs
        .iter()
        .filter(|run| run.unread() && matches!(run.extra, Extra::Jobs(_)) && shown.contains(&run.id))
        .map(|run| run.id)
        .collect();
    for run in &new {
        change(s, |fleet, db| fleet.seen(db, *run));
    }
    !new.is_empty()
}

/// The task about a job, made only when the user presses for it.
pub(super) fn task(s: &mut App, pick: &Pick) {
    let title = match pick.org.is_empty() {
        true => t("Apply: {0}").replace("{0}", &pick.title),
        false => format!("{} · {}", t("Apply: {0}").replace("{0}", &pick.title), pick.org),
    };
    let due = pick.closes.as_ref().and_then(|day| day.parse::<chrono::NaiveDate>().ok());
    let (title, url) = (title, pick.url.clone());
    let made = s.store.write(|db| {
        let task = vestra_core::create_task(db, title, url, "medium".into(), None, None)?;
        if let Some(day) = due {
            let noon = day.and_hms_opt(12, 0, 0).and_then(|at| at.and_local_timezone(chrono::Local).earliest());
            super::assistant_act::reschedule(db, &task, noon.map(|at| at.timestamp()), None, None)?;
        }
        Ok(task.id)
    });
    match made {
        Some(_) => s.store.reload(),
        None => s.chat.error = Some(t("The task could not be saved. Try again.").to_owned()),
    }
}

fn made(s: &App, pick: &Pick) -> Option<i64> {
    s.store.tasks.iter().find(|task| task.description.trim() == pick.url).map(|task| task.id)
}

/// One button for each of the best jobs of a report. Nothing is made before it is pressed.
pub(super) fn buttons(s: &App, run: &Run, k: &Kit) -> Vec<El> {
    let Extra::Jobs(picks) = &run.extra else { return Vec::new() };
    let one = picks.len() == 1;
    let button = |(at, pick): (usize, &Pick)| {
        let key = format!("job-task-{}-{at}", run.id);
        let short = match pick.title.char_indices().nth(28) {
            Some((at, _)) => format!("{}…", pick.title[..at].trim_end()),
            None => pick.title.clone(),
        };
        if let Some(id) = made(s, pick) {
            let words = if one { t("Open task").to_owned() } else { t("Open task: {0}").replace("{0}", &short) };
            return btn(Some(&ui::CHECK), &words, Look::Outline, false, k).key(key).on_press(move |s: &mut App| Source::Task(id).open(s));
        }
        let words = if one { t("Create task").to_owned() } else { t("Create task: {0}").replace("{0}", &short) };
        let pick = pick.clone();
        btn(Some(&ui::PLUS), &words, Look::Outline, false, k).key(key).on_press(move |s: &mut App| task(s, &pick))
    };
    picks.iter().enumerate().map(button).collect()
}

fn finds(s: &App, job: i64) -> Vec<Find> {
    let mut finds = s.store.reader().and_then(|db| hunt::list(db, job).ok()).unwrap_or_default();
    finds.retain(|find| find.state != State::Aside);
    finds.sort_by_key(|find| (find.state != State::Open, -find.points, -find.found));
    finds
}

pub(super) fn open_jobs(s: &App, job: i64) -> usize {
    finds(s, job).iter().filter(|find| find.state == State::Open).count()
}

fn faint(words: String, k: &Kit) -> El {
    text(words).font(face(12., 400.).lh(17.)).color(k.c.text_muted).wrap().w_full()
}

/// Every job the routine knows, then the sites with how each of them answered.
pub(super) fn list(s: &App, job: &Job, k: &Kit) -> El {
    let now = chrono::Local::now();
    let finds = finds(s, job.id);
    let memory = s.store.reader().and_then(|db| hunt::memory(db, job.id).ok()).unwrap_or_default();
    let mut body = col().w_full().gap(14.);
    if finds.is_empty() {
        body = body.child(hint(t("Nothing is on the list yet. The first check fills it."), k));
    }
    let count = finds.len().min(SHOWN);
    let rows = finds.into_iter().take(SHOWN).enumerate().map(|(at, find)| {
        let open = find.state == State::Open;
        let name = if find.org.is_empty() { find.title.clone() } else { format!("{} · {}", find.title, find.org) };
        let mut facts = Vec::new();
        if !open {
            facts.push(t("Closed").to_owned());
        }
        facts.extend([find.place.clone()].into_iter().filter(|place| !place.is_empty()));
        if let Some(day) = &find.closes {
            facts.push(t("apply until {0}").replace("{0}", &super::bot_hunt::day(day, now)));
        }
        let mut when = vec![t("Found: {0}").replace("{0}", &job.told(find.found, now))];
        if find.verified > 0 {
            when.push(t("Checked: {0}").replace("{0}", &job.told(find.verified, now)));
        }
        if find.tried > find.verified {
            when.push(t("No answer since then").to_owned());
        }
        let url = find.link().to_owned();
        let ink = if open { k.c.text_base } else { k.c.text_muted };
        let mut item = row()
            .key(format!("find-{}", find.id))
            .w_full()
            .py(11.)
            .px(2.)
            .gap(12.)
            .role("link")
            .label(name.clone())
            .focusable(true)
            .press_on_return()
            .hover_fill(k.c.hover)
            .on_press_tx(move |_: &mut App, tx: &mut Tx| {
                if url.starts_with("https://") {
                    tx.open_url(&url).ok();
                }
            })
            .child(
                col()
                    .grow(1.)
                    .w(0.)
                    .gap(3.)
                    .child(text(name).font(face(13., 600.).lh(18.)).color(ink).wrap().w_full())
                    .children((!facts.is_empty()).then(|| faint(facts.join(" · "), k)))
                    .child(faint(when.join(" · "), k)),
            )
            .child(row().h(18.).center_y().child(icon(&ui::EXTERNAL, 13.).color(k.c.text_faint)));
        if at + 1 < count {
            item = item.border_sides([0., 0., 1., 0.], k.c.border_muted);
        }
        item
    });
    if count > 0 {
        body = body.child(col().key("finds").w_full().px(14.).radius(12.).border(1., k.c.border_base).children(rows));
    }
    if !memory.sources.is_empty() || !memory.left.is_empty() {
        let mut sites = col().key("sources").w_full().px(16.).py(6.).radius(12.).border(1., k.c.border_base);
        let line = |name: &str, words: &str, good: bool| {
            row()
                .w_full()
                .py(6.)
                .gap(12.)
                .child(text(name.to_owned()).font(face(12., 500.).lh(17.)).color(k.c.text_base).wrap().grow(1.).w(0.))
                .child(text(words.to_owned()).font(face(12., 400.).lh(17.)).color(if good { k.c.text_muted } else { ui::rgb("#e0a458") }))
        };
        if !memory.left.is_empty() {
            sites = sites.child(line(t("Web search"), super::bot_hunt::reason(Some("silent")), false));
        }
        let sources = memory.sources.iter().take(40);
        sites = sites.children(sources.map(|source| line(&source.host, super::bot_hunt::reason(source.why.as_deref()), source.why.is_none())));
        body = body.child(label(t("Sites in the last check"), k)).child(sites);
    }
    body
}

//! One routine in a dialog: its switch, its times, what it was told to do, what it did so far,
//! and running, changing or deleting it.

use super::bot_view::{change, hint, label};
use super::parts::{Look, btn, face};
use crate::bots::Job;
use crate::bots::history::{self, Came, Execution};
use crate::i18n::{is_indonesian, t};
use crate::{App, ui};
use rune::{El, ScrollSpec, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, Kit};

pub struct State {
    job: i64,
    history: bool,
    /// The whole instruction is shown.
    full: bool,
    deleting: bool,
}

/// Runs shown in the dialog.
const SHOWN: usize = 60;
/// Lines of an instruction before it folds, and the letters that surely need more.
const LINES: usize = 7;

pub(super) fn open(s: &mut App, job: i64) {
    s.bot_ui.error = None;
    s.bot_ui.panel.detail = Some(State { job, history: false, full: false, deleting: false });
}

pub(super) fn open_history(s: &mut App, job: i64) {
    open(s, job);
    with(s, |state| state.history = true);
}

fn with(s: &mut App, f: impl FnOnce(&mut State)) {
    if let Some(state) = &mut s.bot_ui.panel.detail {
        f(state);
    }
}

fn close(s: &mut App) {
    s.bot_ui.panel.detail = None;
}

/// Starts the job now, whatever kind it is.
pub(super) fn run(s: &mut App, id: i64) {
    let Some(job) = s.bot_ui.fleet.jobs.iter().find(|job| job.id == id).cloned() else { return };
    if job.ask().is_some() {
        super::bot_routine::run_now(s, id);
    } else if job.web_url().is_some() {
        change(s, |f, db| f.retry_web(db, id));
    } else if let Some(run) = change(s, |f, db| f.run_job(db, &job)) {
        super::bot_remind::open(s, run);
        close(s);
    }
}

fn line(name: &str, value: El, last: bool, k: &Kit) -> El {
    let line = row()
        .w_full()
        .min_h(44.)
        .py(10.)
        .gap(16.)
        .center_y()
        .child(text(name.to_owned()).font(face(13., 600.).lh(18.)).color(k.c.text_base))
        .child(spacer())
        .child(value);
    if last { line } else { line.border_sides([0., 0., 1., 0.], k.c.border_muted) }
}

fn said(words: &str, k: &Kit) -> El {
    text(words.to_owned()).font(face(13., 400.).lh(18.)).color(k.c.text_muted).wrap().shrink()
}

fn frame(k: &Kit) -> El {
    col().w_full().px(16.).radius(12.).border(1., k.c.border_base)
}

/// A number with the marks people of this language read: 1.420 or 1,420.
fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut shown = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            shown.push(if is_indonesian() { '.' } else { ',' });
        }
        shown.push(digit);
    }
    shown
}

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 { t(one).to_owned() } else { t(many).replace("{0}", &number(n)) }
}

/// "1 AI call · 1,420 tokens". A provider that gives no number is not guessed at.
pub(super) fn cost(one: &Execution) -> String {
    let Some(cost) = one.cost else {
        return t("AI use unknown").to_owned();
    };
    let calls = count(u64::from(cost.calls), "1 AI call", "{0} AI calls");
    match cost.tokens {
        _ if cost.calls == 0 => calls,
        Some(tokens) => format!("{calls} · {}", count(tokens, "1 token", "{0} tokens")),
        None => format!("{calls} · {}", t("Tokens unknown")),
    }
}

/// What more there is to say about a run, under its name.
fn about(job: &Job, one: &Execution) -> String {
    let now = chrono::Local::now();
    let mut parts = Vec::new();
    match one.came {
        Came::Missed => parts.push(t("Vestra was not running at that time.").to_owned()),
        Came::Stopped => parts.push(t("You paused or changed the routine meanwhile.").to_owned()),
        _ => {}
    }
    if !one.words.is_empty() {
        parts.push(one.words.clone());
    }
    if let Some(planned) = one.planned.filter(|_| one.late()) {
        parts.push(t("Planned for {0}. It ran when Vestra was active again.").replace("{0}", &job.clock(planned, now)));
    }
    if let Some(next) = one.next {
        parts.push(t("Vestra tries again at {0}.").replace("{0}", &job.clock(next, now)));
    }
    parts.join(" ")
}

fn facts(job: &Job, one: &Execution) -> String {
    if one.came == Came::Missed {
        return String::new();
    }
    let now = chrono::Local::now();
    let mut parts = vec![job.clock(one.at, now)];
    if one.hand {
        parts.push(t("Started by you").to_owned());
    }
    parts.push(t(if one.run.is_some() { "1 message" } else { "No message" }).to_owned());
    if one.tries > 1 {
        let words = if job.monitoring() { "Checked {0} times" } else { "{0} tries" };
        parts.push(t(words).replace("{0}", &one.tries.to_string()));
    }
    if one.came != Came::Running {
        parts.push(cost(one));
    }
    parts.join(" · ")
}

fn runs(s: &App, job: &Job, k: &Kit) -> El {
    let all = s.store.reader().map(|db| history::of(db, job.id, SHOWN)).unwrap_or_default();
    if all.is_empty() {
        return hint(t("This routine has not run yet."), k);
    }
    let now = chrono::Local::now();
    let count = all.len();
    let faint = |words: String| text(words).font(face(12., 400.).lh(17.)).color(k.c.text_muted).wrap().w_full();
    let rows = all.into_iter().enumerate().map(|(at, one)| {
        let (words, glyph, ink) = super::bot_panel::outcome(s, &one, k);
        let day = job.told(one.at, now);
        let day = day.rsplit_once(", ").map_or(day.as_str(), |(day, _)| day).to_owned();
        let (more, facts) = (about(job, &one), facts(job, &one));
        let mut item = row()
            .w_full()
            .py(12.)
            .gap(12.)
            .child(row().h(18.).center_y().child(icon(glyph, 15.).color(ink)))
            .child(
                col()
                    .grow(1.)
                    .w(0.)
                    .gap(3.)
                    .child(
                        text(format!("{day} · {words}"))
                            .font(face(13., 600.).lh(18.))
                            .color(k.c.text_base)
                            .wrap()
                            .w_full(),
                    )
                    .children((!more.is_empty()).then(|| said(&more, k).w_full()))
                    .children((!facts.is_empty()).then(|| faint(facts))),
            );
        if at + 1 < count {
            item = item.border_sides([0., 0., 1., 0.], k.c.border_muted);
        }
        let Some(run) = one.run else { return item };
        item.key(format!("run-{}", one.id))
            .role("button")
            .label(format!("{day} · {words}"))
            .focusable(true)
            .press_on_return()
            .hover_fill(k.c.hover)
            .child(row().h(18.).center_y().child(icon(&ui::CHEVRON_RIGHT, 13.).color(k.c.text_faint)))
            .on_press(move |s: &mut App| {
                close(s);
                super::bot_panel::close(s);
                super::bot_remind::open(s, run);
            })
    });
    frame(k).children(rows)
}

/// The times of a routine, with the switch that only pauses it.
fn times(s: &App, job: &Job, k: &Kit) -> El {
    let now = chrono::Local::now();
    let (id, on) = (job.id, job.enabled);
    let last = s.store.reader().and_then(|db| {
        history::of(db, id, SHOWN).into_iter().find(|one| !matches!(one.came, Came::Missed | Came::Running))
    });
    let last = match last {
        Some(one) => format!("{} · {}", job.told(one.at, now), super::bot_panel::outcome(s, &one, k).0),
        None => job.last.map_or_else(|| t("Not yet").to_owned(), |at| job.told(at, now)),
    };
    let next = match job.upcoming(now) {
        _ if job.completed_once() => t("Completed").to_owned(),
        _ if !on => t("Paused").to_owned(),
        Some(next) => next,
        None => job.plan(now),
    };
    let switch = super::settings::toggle(on, t("Active"), k).key("routine-switch").on_press(move |s: &mut App| {
        change(s, |f, db| f.enable_job(db, id, !on));
    });
    frame(k)
        .children((!job.completed_once()).then(|| line(t("Active"), switch, false, k)))
        .child(line(t("Runs"), said(&job.plan(now), k), false, k))
        .child(line(t("Next run"), said(&next, k), false, k))
        .child(line(t("Last run"), said(&last, k), true, k))
}

fn instruction(state: &State, job: &Job, k: &Kit) -> El {
    let what = job.ask().map_or_else(|| job.summary(), |ask| ask.what.clone());
    let long = what.lines().count() > LINES || what.chars().count() > 420;
    let words = text(what).font(face(13., 400.).lh(20.)).color(k.c.text_base).wrap().w_full().selectable(true);
    let words = if long && !state.full { words.max_lines(LINES) } else { words };
    let mut body = frame(k).py(14.).gap(8.).child(
        el().w_full()
            .max_h(260.)
            .key("routine-words")
            .scroll(ScrollSpec::default())
            .child(words),
    );
    if long {
        let full = state.full;
        let (words, mark) = if full { ("Show less", &ui::CHEVRON_UP) } else { ("Show more", &ui::CHEVRON_DOWN) };
        body = body.child(
            row().w_full().center().child(
                btn(Some(mark), t(words), Look::Ghost, true, k)
                    .key("routine-more")
                    .expanded(full)
                    .on_press(move |s: &mut App| with(s, |state| state.full = !full)),
            ),
        );
    }
    body
}

/// What leaves this device for the routine, and what it reads here.
fn shares(job: &Job, k: &Kit) -> Option<El> {
    let ask = job.ask()?;
    let terms: Vec<&str> = ask.terms().collect();
    let mut lines = Vec::new();
    if !terms.is_empty() {
        lines.push(t("Searches the public web for: {0}.").replace("{0}", &terms.join(", ")));
    }
    if ask.reads {
        let project = job.project_named();
        lines.push(match project.is_empty() {
            true => t("Reads your tasks and notes and sends them to the bot’s model.").to_owned(),
            false => t("Reads tasks and notes in {0} and sends them to the bot’s model.").replace("{0}", project),
        });
    }
    (!lines.is_empty()).then(|| hint(&lines.join(" "), k))
}

pub(super) fn view(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(state) = &s.bot_ui.panel.detail else { return };
    let Some(job) = s.bot_ui.fleet.jobs.iter().find(|job| job.id == state.job) else { return };
    let id = job.id;
    let running = s.bot_ui.fleet.running(id, chrono::Local::now());
    let mut body = col().w_full().gap(14.);
    if let Some(error) = &s.bot_ui.error {
        body = body.child(text(error.clone()).font(face(12., 400.).lh(17.)).color(k.c.danger.fg).wrap().w_full());
    }
    let go = |words: &str, glyph| {
        btn(Some(glyph), t(if running { "Running now" } else { words }), Look::Outline, false, k)
            .key("routine-run")
            .on_press(move |s: &mut App| {
                if !running {
                    run(s, id);
                }
            })
    };
    let mut foot = row().w_full().gap(8.).center_y();
    if state.history {
        body = body.child(hint(&job.short(), k)).child(runs(s, job, k));
        foot = foot
            .child(
                btn(Some(&ui::ARROW_LEFT), t("Back to the routine"), Look::Ghost, false, k)
                    .key("routine-back")
                    .on_press(|s: &mut App| with(s, |state| state.history = false)),
            )
            .child(spacer())
            .child(go("Run again", &ui::REFRESH));
    } else if state.deleting {
        body = body.child(hint(t("Its history goes too. Reports it already sent stay in your chats."), k));
        foot = foot
            .child(spacer())
            .child(
                btn(None, t("Cancel"), Look::Outline, false, k)
                    .key("routine-delete-cancel")
                    .on_press(|s: &mut App| with(s, |state| state.deleting = false)),
            )
            .child(btn(None, t("Delete this routine"), Look::Danger, false, k).key("routine-delete-confirm").on_press(
                move |s: &mut App| {
                    if change(s, |f, db| f.delete_job(db, id)).is_some() {
                        close(s);
                    }
                },
            ));
    } else {
        body = body
            .child(times(s, job, k))
            .child(label(t("Instructions"), k))
            .child(instruction(state, job, k))
            .children(shares(job, k))
            .child(
                row()
                    .key("routine-history")
                    .w_full()
                    .h(40.)
                    .gap(10.)
                    .center_y()
                    .radius(8.)
                    .role("button")
                    .label(t("Run history"))
                    .focusable(true)
                    .press_on_return()
                    .hover_fill(k.c.hover)
                    .on_press(|s: &mut App| with(s, |state| state.history = true))
                    .child(icon(&ui::HISTORY, 15.).color(k.c.text_muted))
                    .child(text(t("Run history")).font(face(13., 500.)).color(k.c.text_base))
                    .child(spacer())
                    .child(icon(&ui::CHEVRON_RIGHT, 14.).color(k.c.text_muted)),
            );
        foot = foot
            .child(
                btn(Some(&ui::TRASH), t("Delete"), Look::Danger, false, k)
                    .key("routine-delete")
                    .on_press(|s: &mut App| with(s, |state| state.deleting = true)),
            )
            .child(spacer())
            .children((!job.completed_once()).then(|| go("Run now", &ui::PLAY)))
            .child(btn(Some(&ui::PENCIL), t("Edit"), Look::Primary, false, k).key("routine-edit").on_press(
                move |s: &mut App| {
                    close(s);
                    super::bot_panel::close(s);
                    super::bot_form::edit(s, id);
                },
            ));
    }
    let title = match (state.history, state.deleting) {
        (true, _) => t("Run history").to_owned(),
        (_, true) => t("Delete “{0}”?").replace("{0}", &job.short()),
        _ => job.short(),
    };
    Dialog::new("routine-detail", title)
        .width(600.)
        .fit()
        .open(true)
        .close_label(t("Close"))
        .on_close(close)
        .child(
            el().key("routine-body")
                .w_full()
                .shrink()
                .min_h(0.)
                .px(16.)
                .pb(16.)
                .scroll(ScrollSpec::default())
                .child(body),
        )
        .footer(foot)
        .build(k, layer);
}

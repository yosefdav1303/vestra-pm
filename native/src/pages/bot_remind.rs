//! The reminder about tasks left behind: its card, its settings in My work, and opening
//! a report from a notification or a list.

use super::bot_requests::{self, Outcome};
use super::bot_view::{self, change, hint, label};
use super::parts::{Look, btn, face};
use super::task_bulk::{self, Snapshot};
use crate::bots::{Builtin, Extra, Reason, Reminder, Run, Wish, wish};
use crate::i18n::t;
use crate::{App, Page, ui};
use rune::{El, TextEdit, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};

#[derive(Default)]
pub struct State {
    form: Option<Form>,
    /// Tasks marked done from a reminder, kept so each can be taken back.
    done: Vec<Snapshot>,
}

struct Form {
    days: u8,
    time: TextEdit,
    stale: TextEdit,
}

/// "8", "8.30" and "08:30" as minutes after midnight.
pub(super) fn minute_of(words: &str) -> Result<u32, String> {
    let words = words.trim().replace('.', ":");
    let (hour, minute) = words.split_once(':').unwrap_or((&words, "0"));
    match (hour.trim().parse::<u32>(), minute.trim().parse::<u32>()) {
        (Ok(hour), Ok(minute)) if hour < 24 && minute < 60 => Ok(hour * 60 + minute),
        _ => Err(t("Enter a time such as 08:30.").into()),
    }
}

pub(super) fn time_words(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

const SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// One button per weekday. `at` finds the chosen days in the open form.
pub(super) fn day_buttons(
    key: &'static str,
    days: u8,
    at: fn(&mut App) -> Option<&mut u8>,
    k: &Kit,
) -> El {
    row()
        .gap(6.)
        .flex_wrap()
        .children(SHORT.iter().enumerate().map(|(i, name)| {
            let on = days & (1 << i) != 0;
            let look = if on { Look::Primary } else { Look::Outline };
            btn(None, t(name), look, false, k)
                .key(format!("{key}-{i}"))
                .checked(on)
                .on_press(move |s: &mut App| {
                    if let Some(days) = at(s) {
                        *days ^= 1 << i;
                    }
                })
        }))
}

/// Handles "ingatkan kalau ada task yang nggak dilanjut" and what changes or stops it.
pub(super) fn handle(s: &mut App, prompt: &str) -> bool {
    let Some(asked) = wish(prompt) else {
        return false;
    };
    match asked {
        Err(message) => bot_requests::answer(s, prompt, message, Outcome::default()),
        Ok(asked) => {
            let on = matches!(asked, Wish::On { .. });
            if on && bot_requests::turned_off(s, prompt, Builtin::Schedules) {
                return true;
            }
            let bot = s.bot_ui.active;
            let next = asked.apply(s.bot_ui.fleet.reminder(bot), bot);
            let words = if save(s, &next) {
                said(&next)
            } else {
                let error = s.bot_ui.error.take();
                error.unwrap_or_else(|| t("Not saved").into())
            };
            bot_requests::answer(s, prompt, words, Outcome::about_reminder());
        }
    }
    true
}

fn said(held: &Reminder) -> String {
    if held.enabled {
        format!("{}\n\n{}", t("The task reminder is on."), held.summary())
    } else {
        t("The task reminder is off. Nothing will be reminded until you turn it on.").into()
    }
}

fn save(s: &mut App, next: &Reminder) -> bool {
    change(s, |f, db| f.set_reminder(db, next, chrono::Local::now())).is_some()
}

fn toggle(s: &mut App) {
    let bot = s.bot_ui.active;
    let mut next = s.bot_ui.fleet.reminder(bot).cloned();
    match &mut next {
        Some(held) => held.enabled = !held.enabled,
        None => next = Some(Reminder::new(bot)),
    }
    save(s, &next.unwrap());
}

fn edit(s: &mut App) {
    let bot = s.bot_ui.active;
    let held = s.bot_ui.fleet.reminder(bot).cloned();
    let held = held.unwrap_or_else(|| Reminder::new(bot));
    bot_view::show_work(s, None);
    s.bot_ui.remind.form = Some(Form {
        days: held.days,
        time: TextEdit::new(time_words(held.minute)),
        stale: TextEdit::new(held.stale.to_string()),
    });
}

fn submit(s: &mut App) {
    let bot = s.bot_ui.active;
    let Some(form) = &s.bot_ui.remind.form else {
        return;
    };
    let mut next = s.bot_ui.fleet.reminder(bot).cloned();
    let next = next.get_or_insert_with(|| Reminder::new(bot));
    next.enabled = true;
    next.days = form.days;
    match minute_of(&form.time.text) {
        Ok(minute) => next.minute = minute,
        Err(error) => return s.bot_ui.error = Some(error),
    }
    // Zero is refused with the sentence that names the allowed range.
    next.stale = form.stale.text.trim().parse().unwrap_or(0);
    if save(s, next) {
        s.bot_ui.remind.form = None;
    }
}

impl State {
    pub(super) fn close(&mut self) {
        self.form = None;
    }
    pub(super) fn editing(&self) -> bool {
        self.form.is_some()
    }
}

fn buttons(s: &App, k: &Kit) -> [El; 2] {
    let on = s.bot_ui.fleet.reminder(s.bot_ui.active).is_some_and(|held| held.enabled);
    let (words, look) = if on { ("Turn off", Look::Ghost) } else { ("Turn on", Look::Primary) };
    let change = btn(None, t("Change"), Look::Outline, true, k)
        .key("remind-edit")
        .on_press(edit);
    let switch = btn(None, t(words), look, true, k)
        .key("remind-toggle")
        .on_press(toggle);
    if on { [change, switch] } else { [switch, change] }
}

/// The reminder as a line in the panel beside the chat, where its switch is enough.
pub(super) fn panel_row(s: &App, k: &Kit) -> El {
    let held = s.bot_ui.fleet.reminder(s.bot_ui.active);
    let on = held.is_some_and(|held| held.enabled);
    let under = held.filter(|_| on).map_or_else(|| t("Off").to_owned(), Reminder::when);
    row()
        .w_full()
        .gap(10.)
        .px(12.)
        .py(8.)
        .center_y()
        .child(rune::icon(&ui::BELL, 14.).color(k.c.text_muted))
        .child(
            col()
                .grow(1.)
                .w(0.)
                .gap(2.)
                .child(label(t("Task reminder"), k))
                .child(hint(&under, k)),
        )
        .child(
            super::settings::toggle(on, t("Task reminder"), k)
                .key("panel-remind")
                .on_press(toggle),
        )
}

/// The reminder's place in My work.
pub(super) fn settings(s: &App, k: &Kit) -> El {
    let held = s.bot_ui.fleet.reminder(s.bot_ui.active).filter(|held| held.enabled);
    let mut body = col()
        .key("remind-settings")
        .w_full()
        .py(10.)
        .gap(8.)
        .border_sides([0., 0., 1., 0.], k.c.border_muted)
        .child(
            row()
                .gap(8.)
                .center_y()
                .child(label(t("Task reminder"), k))
                .child(hint(t(if held.is_some() { "On" } else { "Off" }), k)),
        );
    let Some(form) = &s.bot_ui.remind.form else {
        let about = held.map_or_else(
            || t("Get a short list of tasks that stopped moving. Nothing is sent anywhere.").into(),
            Reminder::summary,
        );
        return body
            .child(text(about).font(face(13., 500.)).color(k.c.text_base).wrap())
            .child(row().gap(6.).flex_wrap().children(buttons(s, k)));
    };
    body = body
        .child(hint(t("Days"), k))
        .child(day_buttons("remind-day", form.days, form_days, k))
        .child(
            row()
                .gap(16.)
                .flex_wrap()
                .child(field(t("Time"), "remind-time", &form.time, |form| &mut form.time, k))
                .child(field(
                    t("Days without change"),
                    "remind-stale",
                    &form.stale,
                    |form| &mut form.stale,
                    k,
                )),
        );
    body.child(
        row()
            .gap(6.)
            .child(
                btn(None, t("Save"), Look::Primary, false, k)
                    .key("remind-save")
                    .on_press(submit),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, false, k)
                    .key("remind-cancel")
                    .on_press(|s: &mut App| {
                        s.bot_ui.remind.form = None;
                        s.bot_ui.error = None;
                    }),
            ),
    )
}

fn form_days(s: &mut App) -> Option<&mut u8> {
    s.bot_ui.remind.form.as_mut().map(|form| &mut form.days)
}

fn field(
    name: &str,
    key: &'static str,
    edit: &TextEdit,
    at: fn(&mut Form) -> &mut TextEdit,
    k: &Kit,
) -> El {
    col().gap(6.).child(hint(name, k)).child(
        TextInput::new(edit)
            .width(Some(140.))
            .on_edit(move |s: &mut App| {
                at(s.bot_ui.remind.form.get_or_insert_with(|| Form {
                    days: 0,
                    time: TextEdit::new(""),
                    stale: TextEdit::new(""),
                }))
            })
            .on_submit(|s: &mut App, _| submit(s))
            .build(k)
            .key(key),
    )
}

/// Buttons under the answer to a typed request about the reminder.
pub(super) fn answer_buttons(s: &App, k: &Kit) -> [El; 2] {
    buttons(s, k)
}

fn finish(s: &mut App, id: i64) {
    match task_bulk::finish(s, id) {
        Some(before) => {
            s.bot_ui.remind.done.retain(|held| held.id != id);
            s.bot_ui.remind.done.push(before);
            s.bot_ui.error = None;
        }
        None => s.bot_ui.error = Some(s.store.error.clone().unwrap_or_else(|| t("Not saved").into())),
    }
}

fn undo(s: &mut App, id: i64) {
    let held = &mut s.bot_ui.remind.done;
    if let Some(at) = held.iter().position(|held| held.id == id) {
        let before = held.remove(at);
        task_bulk::restore(s, before);
    }
}

/// One task of a reminder as it is now, with what can be done about it.
fn task_line(s: &App, bot: i64, id: i64, reason: Option<Reason>, k: &Kit) -> El {
    let now = chrono::Local::now();
    let active = s.bot_ui.fleet.reminder(bot).is_some_and(|held| held.enabled);
    let mut line = row()
        .key(format!("remind-task-{id}"))
        .w_full()
        .py(8.)
        .gap(8.)
        .flex_wrap()
        .center_y()
        .border_sides([0., 0., 1., 0.], k.c.border_muted);
    let Some(task) = s.store.task(id) else {
        return line.child(hint(t("This task is no longer available."), k));
    };
    let closed = matches!(task.status.as_str(), "done" | "cancelled");
    let snoozed = s.bot_ui.fleet.snoozed(bot, id, now);
    let state = if task.status == "done" {
        t("Done").to_owned()
    } else if closed {
        t("Cancelled").to_owned()
    } else if snoozed {
        t("Reminder set for tomorrow").to_owned()
    } else {
        reason.map(Reason::words).unwrap_or_default()
    };
    line = line.child(
        col()
            .min_w(180.)
            .grow(1.)
            .gap(2.)
            .child(label(&task.title, k))
            .child(hint(&state, k)),
    );
    let mut actions = row().gap(6.).child(
        btn(None, t("Open"), Look::Outline, true, k)
            .key(format!("remind-open-{id}"))
            .on_press(move |s: &mut App| {
                s.page = Page::Tasks;
                s.edit_task(id);
            }),
    );
    if !closed {
        actions = actions
            .children((active && !snoozed).then(|| {
                btn(None, t("Remind me tomorrow"), Look::Ghost, true, k)
                    .key(format!("remind-later-{id}"))
                    .on_press(move |s: &mut App| {
                        change(s, |f, db| f.snooze(db, bot, id, chrono::Local::now()));
                    })
            }))
            .child(
                btn(Some(&ui::CHECK), t("Done"), Look::Outline, true, k)
                    .key(format!("remind-done-{id}"))
                    .on_press(move |s: &mut App| finish(s, id)),
            );
    } else if s
        .bot_ui
        .remind
        .done
        .iter()
        .any(|held| held.id == id && task_bulk::untouched(task, held))
    {
        actions = actions.child(
            btn(None, t("Undo"), Look::Outline, true, k)
                .key(format!("remind-undo-{id}"))
                .on_press(move |s: &mut App| undo(s, id)),
        );
    }
    line.child(actions)
}

fn change_button(bot: i64, k: &Kit) -> El {
    row().pt(4.).child(
        btn(Some(&ui::BELL), t("Change reminder"), Look::Ghost, true, k)
            .key("remind-change")
            .on_press(move |s: &mut App| {
                bot_view::enter(s, true);
                super::assistant::switch_bot(s, bot);
                edit(s);
            }),
    )
}

/// The tasks of a reminder, in My work.
fn tasks(s: &App, run: &Run, reasons: &[Reason], more: usize, k: &Kit) -> El {
    let lines = run.tasks.iter().enumerate().map(|(at, id)| task_line(s, run.bot, *id, reasons.get(at).copied(), k));
    col()
        .w_full()
        .gap(4.)
        .children(lines)
        .children((more > 0).then(|| hint(&crate::bots::left_behind::others(more), k)))
        .child(change_button(run.bot, k))
}

/// The tasks of today's reminder that Today does not list by their date: those in progress that
/// nobody touched.
pub(super) fn untouched(s: &App, k: &Kit) -> Option<El> {
    let mut found: Vec<(i64, i64, Reason)> = Vec::new();
    for run in s.bot_ui.fleet.runs.iter().filter(|run| run.status == "pending" && ui::day_of(run.at / 1000) == Some(ui::today())) {
        let Extra::Reminder { reasons, .. } = &run.extra else { continue };
        for (id, reason) in run.tasks.iter().zip(reasons) {
            if matches!(reason, Reason::Untouched(_)) && s.store.task(*id).is_some() && found.iter().all(|held| held.1 != *id) {
                found.push((run.bot, *id, *reason));
            }
        }
    }
    let bot = found.first()?.0;
    let count = format!("{} {}", found.len(), if found.len() == 1 { t("task") } else { t("tasks") });
    let lines = found.into_iter().map(|(bot, id, reason)| task_line(s, bot, id, Some(reason), k).px(16.));
    Some(ui::group(t("Not moving"), &count, k.c.text_base, k).children(lines).child(change_button(bot, k).px(8.).pb(8.)))
}

/// What a report shows in place of, or under, its text.
pub(super) fn live(s: &App, run: &Run, k: &Kit) -> Option<El> {
    match &run.extra {
        Extra::Reminder { reasons, more } => Some(tasks(s, run, reasons, *more, k)),
        Extra::Failed(fix) => super::bot_routine::fix(run, *fix, k),
        _ => None,
    }
}

pub(super) fn is_reminder(run: &Run) -> bool {
    run.extra.reminds()
}

/// A task reminder leads to Today, where its tasks are. It never becomes a chat.
fn remind(s: &mut App, run: &Run) {
    if run.waits() {
        let id = run.id;
        change(s, |f, db| f.seen(db, id));
    }
    s.page = Page::Today;
}

/// The dot that marks something the user has not looked at.
pub(super) fn dot(k: &Kit) -> El {
    el().size(7., 7.)
        .radius(4.)
        .fill(k.c.text_base)
        .role("img")
        .label(t("Unread").to_owned())
}

/// Shows a report in the conversation the user has with the bot, so it can be asked about there.
/// It never takes the place of that conversation, and never leaves it for another one.
pub(super) fn open(s: &mut App, id: i64) {
    let Some(run) = s.store.reader().and_then(|db| s.bot_ui.fleet.report(db, id)) else {
        return;
    };
    if is_reminder(&run) {
        return remind(s, &run);
    }
    super::assistant::switch_bot(s, run.bot);
    if run.unread() {
        change(s, |f, db| f.seen(db, id));
    }
    // An answer on its way keeps its conversation open, and so do words that are not sent yet.
    let typed = !s.chat.prompt.text.trim().is_empty() || !s.chat.docs.is_empty();
    if s.chat.busy() || s.chat.thread.is_empty() && typed {
        return bot_view::peek(s, id);
    }
    // A job research answers in the conversation it was made in.
    super::bot_hunt_view::deliver(s);
    let mine = |turns: &[(bool, String)]| turns.iter().any(|(mine, _)| *mine);
    let place = |outcomes: &[Outcome]| outcomes.iter().find(|out| out.run == Some(id)).map(|out| out.turn);
    if !mine(&s.chat.thread) {
        // Nothing was said here yet, or older versions made a chat of a report alone. The
        // conversation the user knows comes back, and the report joins it.
        let latest = s.chat.chats.iter().find(|chat| mine(&chat.turns)).map(|chat| chat.id);
        let alone = || s.chat.chats.iter().find(|chat| place(&chat.outcomes).is_some()).map(|chat| chat.id);
        let known = latest.or_else(alone).filter(|chat| s.chat.current != Some(*chat));
        if let Some(chat) = known {
            super::assistant_more::open(s, chat);
        }
    }
    if let Some(turn) = place(&s.chat.outcomes) {
        return reveal(s, turn);
    }
    // A question that waits for the user stays the last one of its conversation.
    let turn = s.chat.thread.len();
    let waits = s.chat.thread.last().is_some_and(|(mine, _)| {
        *mine || bot_requests::asks(s, turn - 1) || s.chat.halt.as_ref().is_some_and(|halt| halt.asks(s, turn - 1))
    });
    if waits || s.chat.error.is_some() {
        return bot_view::peek(s, id);
    }
    let title: String = run.title.chars().take(80).collect();
    let body = match run.body.trim_start().starts_with('#') || turn == 0 {
        true => run.body.clone(),
        false => format!("**{title}**\n\n{}", run.body),
    };
    bot_requests::answer(s, "", body, Outcome::report(id, run.extra == Extra::Answer));
    if turn == 0 {
        let made = s.chat.current;
        if let Some(chat) = s.chat.chats.iter_mut().find(|chat| Some(chat.id) == made) {
            chat.title = title;
        }
        super::assistant::save_chats(s);
    }
    reveal(s, turn);
}

/// Shows this answer of the open conversation, from its first line.
fn reveal(s: &mut App, turn: usize) {
    bot_view::show_chat(s);
    s.chat.reveal = Some(turn);
}

/// Where the card about a new report in the Notch leads.
pub fn open_report(s: &mut App, id: i64) {
    if !s.bot_ui.fleet.runs.iter().any(|run| run.id == id && is_reminder(run)) {
        bot_view::enter(s, true);
    }
    open(s, id);
}

/// Where the notification about new reports leads. One that was read or closed meanwhile is
/// still the one the notification spoke of, and without any the chat stays as it is.
pub fn open_newest(s: &mut App) {
    let runs = &s.bot_ui.fleet.runs;
    let waits = runs.iter().find(|run| run.waits());
    match waits.or_else(|| runs.iter().find(|run| !is_reminder(run))).map(|run| run.id) {
        Some(id) => open_report(s, id),
        None => bot_view::enter(s, true),
    }
}

/// How many new reports a bot has, on its line in the list. It is not the mark of a chat.
pub(super) fn badge(s: &App, bot: i64, k: &Kit) -> Option<El> {
    let new = s.bot_ui.fleet.unread(bot);
    (new > 0).then(|| {
        row()
            .key(format!("bot-reports-{bot}"))
            .h(20.)
            .px(7.)
            .gap(4.)
            .center_y()
            .radius(10.)
            .fill(k.c.layer_02)
            .border(1., k.c.border_muted)
            .role("img")
            .label(format!("{}: {new}", t("New reports")))
            .child(icon(&ui::NOTES, 11.).color(k.c.text_base))
            .child(text(new.to_string()).font(face(11., 650.)).color(k.c.text_base))
    })
}

/// Unread reports of the open bot, newest first, with one press that marks them all as read.
/// `place` keeps the rows of two lists apart.
pub(super) fn unread(s: &App, place: &str, k: &Kit) -> Option<El> {
    const SHOWN: usize = 3;
    let bot = s.bot_ui.active;
    let new: Vec<&Run> = s.bot_ui.fleet.runs.iter().filter(|run| run.bot == bot && run.unread()).collect();
    if new.is_empty() {
        return None;
    }
    let head = row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(ui::eyebrow(t("New reports"), k))
        .child(spacer())
        .child(
            btn(None, t("Mark all as read"), Look::Ghost, true, k)
                .key(format!("{place}-read-all"))
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.seen_all(db, bot));
                }),
        );
    let rest = new.len().saturating_sub(SHOWN);
    Some(
        col()
            .key(format!("{place}-list"))
            .w_full()
            .pb(12.)
            .gap(2.)
            .child(head)
            .children(new.iter().take(SHOWN).map(|run| report_row(run, place, k)))
            .children((rest > 0).then(|| {
                btn(None, &t("{0} more in My work").replace("{0}", &rest.to_string()), Look::Ghost, true, k)
                    .key(format!("{place}-more"))
                    .on_press(|s: &mut App| bot_view::show_work(s, None))
            })),
    )
}

pub(super) fn report_row(run: &Run, key: &str, k: &Kit) -> El {
    let id = run.id;
    row()
        .key(format!("{key}-{id}"))
        .w_full()
        .h(36.)
        .px(8.)
        .gap(10.)
        .center_y()
        .radius(8.)
        .hover_fill(k.c.hover)
        .role("button")
        .label(run.title.clone())
        .focusable(true)
        .press_on_return()
        .children(run.unread().then(|| dot(k)))
        .child(label(&run.title, k).min_w(0.))
        .child(spacer())
        .on_press(move |s: &mut App| open(s, id))
}

/// Shows one notification for reports nobody was told about yet.
pub(super) fn announce(s: &mut App) {
    let watching = s.page == Page::Assistant && !s.bot_ui.away;
    let ui = &mut s.bot_ui;
    if !ui.fleet.has_news() {
        return;
    }
    match s.store.with_bots(|db| ui.fleet.news(db, watching)) {
        Some(Ok(Some((title, body)))) => crate::tray::notify_reports(&title, &body),
        Some(Err(error)) => ui.error = Some(error),
        _ => {}
    }
}

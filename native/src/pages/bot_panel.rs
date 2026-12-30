//! The card behind the name of a bot: what it is for, a search in its chat, its routines and
//! what they did lately, and its AI model. It stands beside the chat and is closed until the
//! user presses the name, so the chat itself stays free of buttons.

use super::bot_routine_view as detail;
use super::bot_view::{self, change, hint, label};
use super::bot_turn::hand::{self, Mode};
use super::parts::{Look, btn, face, segment, segments, tool};
use crate::bots::history::{Came, Execution};
use crate::bots::{Builtin, Job};
use crate::i18n::t;
use crate::{App, ui};
use rune::{El, Icon, ScrollSpec, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};

pub(super) const WIDE: f32 = 316.;
/// The chat keeps at least this much beside the panel. With less room the panel lies over it.
const CHAT: f32 = 520.;
const SETTING: &str = "bot.card";
/// Runs listed before the rest are asked for.
const LATEST: usize = 4;
/// Places of the chat a search shows, at most.
const HITS: usize = 8;

#[derive(Default)]
pub struct State {
    /// Whether the user opened or closed the panel beside the chat. Kept for the next start.
    open: Option<bool>,
    /// The panel lies over a narrow chat.
    over: bool,
    pub(super) detail: Option<detail::State>,
}

impl State {
    pub(super) fn read(store: &crate::store::Store) -> Self {
        Self { open: store.setting(SETTING).map(|value| value == "open"), ..Self::default() }
    }

    /// Closes the topmost thing. False when nothing of this was open.
    pub(super) fn escape(&mut self) -> bool {
        self.detail.take().is_some() || std::mem::take(&mut self.over)
    }
}

/// Whether the panel has room beside a chat of this width.
pub(super) fn fits(space: f32) -> bool {
    space >= CHAT + WIDE
}

pub(super) fn beside(s: &App, space: f32) -> bool {
    fits(space) && s.bot_ui.panel.open == Some(true)
}

pub(super) fn over(s: &App, space: f32) -> bool {
    !fits(space) && s.bot_ui.panel.over
}

pub(super) fn shown(s: &App, space: f32) -> bool {
    beside(s, space) || over(s, space)
}

/// The press on the name of the bot. Over a list or a form it leads back to the chat first.
pub(super) fn toggle(s: &mut App, space: f32) {
    let open = !(bot_view::chatting(s) && shown(s, space));
    if !bot_view::chatting(s) {
        bot_view::show_chat(s);
    }
    if fits(space) { keep(s, open) } else { s.bot_ui.panel.over = open }
}

fn keep(s: &mut App, open: bool) {
    s.bot_ui.panel.open = Some(open);
    let value = if open { "open" } else { "closed" };
    s.store.write(|db| vestra_core::write_setting(db, SETTING, value));
}

pub(super) fn close(s: &mut App) {
    s.bot_ui.panel.over = false;
}

/// What a run came to, in a few words, with the sign in front of it.
pub(super) fn outcome(s: &App, one: &Execution, k: &Kit) -> (String, &'static Icon, rune::Color) {
    let (muted, good, warn) = (k.c.text_muted, ui::rgb("#7fc89b"), ui::rgb("#e0a458"));
    let (words, glyph, ink): (_, &'static Icon, _) = match one.came {
        Came::Running if s.bot_ui.fleet.running(one.job, chrono::Local::now()) => ("Running now", &ui::REFRESH, muted),
        Came::Running => ("Vestra closed before it finished", &ui::INFO, warn),
        Came::Sent => ("Report sent", &ui::MESSAGE, good),
        Came::Quiet => ("Nothing changed", &ui::CHECK, muted),
        Came::First => ("First check saved", &ui::LIST_CHECKS, muted),
        Came::Partly => ("Check not complete", &ui::INFO, warn),
        Came::Failed => ("Did not work", &ui::INFO, warn),
        Came::Deferred => ("Deferred", &ui::CLOCK, warn),
        Came::Missed => ("Missed", &ui::CLOCK, muted),
        Came::Stopped => ("Stopped", &ui::PAUSE, muted),
    };
    // A research says in a few words what it found: "1 baru, 1 tutup".
    let words = match brief(s, one) {
        true => one.words.clone(),
        false => t(words).to_owned(),
    };
    (words, glyph, ink)
}

/// Whether the words of a run are its name in the lists.
pub(super) fn brief(s: &App, one: &Execution) -> bool {
    matches!(one.came, Came::Sent | Came::First)
        && !one.words.is_empty()
        && s.bot_ui.fleet.jobs.iter().any(|job| job.id == one.job && job.hunt().is_some())
}

fn section(name: &str, side: Option<El>, k: &Kit) -> El {
    row().w_full().h(28.).center_y().child(label(name, k)).child(spacer()).children(side)
}

/// A press on its name opens the routine; the switch only pauses it.
fn routine(s: &App, job: &Job, k: &Kit) -> El {
    let now = chrono::Local::now();
    let (id, on, done) = (job.id, job.enabled, job.completed_once());
    let plan=if s.store.reader().is_some_and(|db|crate::bots::events::has_trigger(db,id)){t("On matching event").to_owned()}else{job.plan(now)};
    let under = match (done, on) {
        (true, _) => format!("{} · {}", t("Completed"), plan),
        (_, true) => plan.clone(),
        _ => format!("{} · {}", t("Paused"), plan),
    };
    // Vestra lists the routines of every bot, so there each says whose it is.
    let whose = s.bot_ui.fleet.bots.iter().find(|bot| bot.id == job.bot && bot.id != s.bot_ui.active);
    let under = whose.map_or_else(|| under.clone(), |bot| format!("{} · {under}", bot.name));
    let name = col()
        .grow(1.)
        .w(0.)
        .gap(3.)
        .child(
            text(job.short())
                .font(face(13., 600.).lh(18.))
                .color(k.c.text_base)
                .max_lines(2)
                .w_full(),
        )
        .child(text(under).font(face(12., 400.).lh(17.)).color(k.c.text_muted).wrap().w_full());
    row()
        .w_full()
        .gap(10.)
        .radius(10.)
        .border(1., k.c.border_muted)
        .fill(k.c.layer_02.alpha(0.5))
        .child(
            row()
                .key(format!("panel-routine-{id}"))
                .grow(1.)
                .w(0.)
                .pl(12.)
                .py(10.)
                .gap(10.)
                .radius(10.)
                .role("button")
                .label(job.short())
                .focusable(true)
                .press_on_return()
                .hover_fill(k.c.hover)
                .child(row().h(18.).center_y().child(icon(&ui::CLOCK, 14.).color(k.c.text_muted)))
                .child(name)
                .on_press(move |s: &mut App| detail::open(s, id)),
        )
        .child(row().pr(12.).pt(10.).children((!done).then(|| {
            super::settings::toggle(on, &t("Turn “{0}” on or off").replace("{0}", &job.short()), k)
                .key(format!("panel-switch-{id}"))
                .on_press(move |s: &mut App| {
                    change(s, |f, db| f.enable_job(db, id, !on));
                })
        })))
}

fn routines(s: &App, k: &Kit) -> El {
    let bot = s.bot_ui.active;
    let mut body = col().w_full().gap(8.).child(section(
        t("Routines"),
        Some(
            tool(&ui::PLUS, t("New routine"), false, k)
                .key("panel-add")
                .on_press_tx(super::bot_form::fresh),
        ),
        k,
    ));
    if !bot_view::allows(s, Builtin::Schedules) {
        body = body.child(hint(t("Schedules are turned off for this bot, so saved jobs do not run."), k));
    }
    let mut any = false;
    for job in s.bot_ui.fleet.jobs.iter().filter(|job| bot == 0 || job.bot == bot) {
        any = true;
        body = body.child(routine(s, job, k));
    }
    if !any {
        body = body.child(
            col()
                .w_full()
                .py(16.)
                .gap(8.)
                .center()
                .radius(10.)
                .border(1., k.c.border_base)
                .border_dash(4., 4.)
                .child(hint(t("No routines yet."), k))
                .child(
                    btn(Some(&ui::PLUS), t("Add a routine"), Look::Ghost, true, k)
                        .key("panel-add-first")
                        .on_press_tx(super::bot_form::fresh),
                ),
        );
    }
    body.child(super::bot_remind::panel_row(s, k))
}

fn activity(s: &App, k: &Kit) -> Option<El> {
    let bot = s.bot_ui.active;
    let now = chrono::Local::now();
    let mut any = false;
    let mut list = col().w_full();
    for one in s.bot_ui.fleet.executions.iter().filter(|one| bot == 0 || one.bot == bot).take(LATEST) {
        // A job that is gone took its history along, so this is only a moment between two reads.
        let Some(job) = s.bot_ui.fleet.jobs.iter().find(|job| job.id == one.job) else { continue };
        any = true;
        let (words, glyph, ink) = outcome(s, one, k);
        let (id, run) = (one.job, one.run);
        list = list.child(
            row()
                .key(format!("panel-run-{}", one.id))
                .w_full()
                .py(9.)
                .gap(10.)
                .role("button")
                .label(format!("{words}, {}", job.short()))
                .focusable(true)
                .press_on_return()
                .hover_fill(k.c.hover)
                .border_sides([0., 0., 1., 0.], k.c.border_muted)
                .child(row().h(18.).center_y().child(icon(glyph, 14.).color(ink)))
                .child(
                    col()
                        .grow(1.)
                        .w(0.)
                        .gap(2.)
                        .child(text(words).font(face(13., 600.).lh(18.)).color(k.c.text_base).truncate())
                        .child(
                            text(format!("{} · {}", job.told(one.at, now), job.short()))
                                .font(face(12., 400.).lh(17.))
                                .color(k.c.text_muted)
                                .truncate(),
                        ),
                )
                .child(row().h(18.).center_y().child(icon(&ui::CHEVRON_RIGHT, 13.).color(k.c.text_faint)))
                .on_press(move |s: &mut App| match run {
                    Some(run) => super::bot_remind::open(s, run),
                    None => detail::open_history(s, id),
                }),
        );
    }
    any.then(|| {
        col().w_full().gap(4.).child(section(
            t("Latest runs"),
            Some(
                tool(&ui::ARROW_UP_RIGHT, t("My work"), false, k)
                    .key("panel-work")
                    .on_press(|s: &mut App| bot_view::show_work(s, None)),
            ),
            k,
        ))
        .child(list)
    })
}

/// Words of this chat that hold what is searched for, newest first. A press goes there.
fn found(s: &App, k: &Kit) -> Vec<El> {
    let find = s.bot_ui.find.text.trim().to_lowercase();
    if find.chars().count() < 2 {
        return Vec::new();
    }
    let hits = s.chat.thread.iter().enumerate().rev().filter_map(|(turn, (_, words))| Some((turn, around(words, &find)?)));
    let rows: Vec<El> = hits
        .take(HITS)
        .map(|(turn, words)| {
            row()
                .key(format!("panel-found-{turn}"))
                .w_full()
                .px(10.)
                .py(7.)
                .radius(8.)
                .hover_fill(k.c.hover)
                .role("button")
                .label(words.clone())
                .focusable(true)
                .press_on_return()
                .child(text(words).font(face(12., 400.).lh(17.)).color(k.c.text_muted).max_lines(2).w_full())
                .on_press(move |s: &mut App| {
                    close(s);
                    super::assistant_view::go_to(s, turn);
                })
        })
        .collect();
    match rows.is_empty() {
        true => vec![hint(t("Nothing in this chat holds these words."), k)],
        false => rows,
    }
}

/// The words around the first place that holds `find`, without the marks of the answer.
fn around(words: &str, find: &str) -> Option<String> {
    let plain = words.replace(['*', '#', '`', '\n'], " ");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let at = plain.to_lowercase().find(find)?;
    let before = plain.char_indices().take_while(|(place, _)| *place < at).count();
    let from = before.saturating_sub(30);
    let piece: String = plain.chars().skip(from).take(120).collect();
    let (lead, tail) = (if from > 0 { "…" } else { "" }, if plain.chars().count() > from + 120 { "…" } else { "" });
    Some(format!("{lead}{piece}{tail}"))
}

/// Whether Vestra gives parts of the work to the other bots.
fn sharing(s: &App, k: &Kit) -> Option<El> {
    let others = s.bot_ui.fleet.bots.iter().any(|bot| bot.id != 0);
    if s.bot_ui.active != 0 || !others {
        return None;
    }
    let now = hand::mode(s);
    let choices = Mode::ALL.map(|mode| {
        segment(mode.name(), mode == now, k)
            .key(format!("panel-share-{}", mode.id()))
            .on_press(move |s: &mut App| hand::set_mode(s, mode))
    });
    let about = match now {
        Mode::Auto => "Vestra can share simple requests automatically. Attachments, private or workspace context, and additional recipients require your approval first.",
        Mode::Ask => "Vestra asks before each new group of recipients and shows the model and files that would be shared.",
        Mode::Off => "Vestra does everything by itself.",
    };
    Some(
        col()
            .w_full()
            .gap(8.)
            .child(section(t("Share work with other bots"), None, k))
            .child(row().w_full().child(segments(k).children(choices)))
            .child(hint(t(about), k)),
    )
}

/// Chats that were put away in an older version, each a press away from the conversation.
fn archived(s: &App, k: &Kit) -> Option<El> {
    if s.chat.archived.is_empty() {
        return None;
    }
    let rows = s.chat.archived.iter().map(|chat| {
        let id = chat["id"].as_i64().unwrap_or_default();
        let title = chat["title"].as_str().filter(|title| !title.trim().is_empty()).unwrap_or(t("Untitled")).to_owned();
        row()
            .w_full()
            .h(36.)
            .gap(10.)
            .center_y()
            .child(text(title).font(face(13., 400.)).color(k.c.text_muted).truncate().grow(1.).w(0.))
            .child(
                btn(None, t("Restore"), Look::Outline, true, k)
                    .key(format!("panel-restore-{id}"))
                    .on_press(move |s: &mut App| {
                        close(s);
                        super::assistant_more::rejoin(s, id);
                    }),
            )
    });
    Some(col().w_full().gap(4.).child(section(t("Archived chats"), None, k)).children(rows))
}

/// What the card shows, whether it stands beside the chat or lies over it.
pub(super) fn body(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let about = bot_view::active(s).map(|bot| bot.instructions.trim().to_owned()).unwrap_or_default();
    let about = match about.is_empty() {
        true if s.bot_ui.active == 0 => t("Your assistant for tasks, notes, files and routines.").to_owned(),
        true => t("No instructions yet. Add them in Bot settings.").to_owned(),
        false => about,
    };
    let who = col()
        .w_full()
        .pt(20.)
        .gap(10.)
        .items_center()
        .child(bot_view::still_face(s, 56., k))
        .child(
            text(bot_view::name(s).to_owned())
                .font(ui::display(17., 750.))
                .color(k.c.text_base)
                .truncate(),
        );
    let list = col()
        .key("bot-panel-list")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(18.)
        .pb(16.)
        .gap(20.)
        .scroll(ScrollSpec::default())
        .child(who)
        .child(text(about).font(face(13., 400.).lh(19.)).color(k.c.text_muted).max_lines(4).w_full())
        .children((!s.chat.thread.is_empty()).then(|| {
            col()
                .w_full()
                .gap(4.)
                .child(
                    TextInput::new(&s.bot_ui.find)
                        .width(None)
                        .placeholder(t("Search this chat"))
                        .on_edit(|s: &mut App| &mut s.bot_ui.find)
                        .build(k)
                        .key("panel-find"),
                )
                .children(found(s, k))
        }))
        .children(sharing(s, k))
        .child(routines(s, k))
        .children(super::assistant_view::model_picker(s, k, layer).map(|picker| {
            col().w_full().gap(4.).child(section(t("AI model"), None, k)).child(row().w_full().child(picker))
        }))
        .children(activity(s, k))
        .children(archived(s, k));
    col().w_full().grow(1.).min_h(0.).child(list).child(
        row()
            .key("panel-settings")
            .w_full()
            .h(44.)
            .px(18.)
            .gap(10.)
            .center_y()
            .border_sides([1., 0., 0., 0.], k.c.border_muted)
            .role("button")
            .label(t("Bot settings"))
            .focusable(true)
            .press_on_return()
            .hover_fill(k.c.hover)
            .on_press(|s: &mut App| {
                close(s);
                bot_view::profile(s);
            })
            .child(icon(&ui::SLIDERS, 14.).color(k.c.text_muted))
            .child(text(t("Bot settings")).font(face(13., 500.)).color(k.c.text_muted))
            .child(spacer())
            .child(icon(&ui::CHEVRON_RIGHT, 13.).color(k.c.text_faint)),
    )
}

/// The card standing beside the chat.
pub(super) fn aside(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    el().key("bot-panel")
        .w(WIDE)
        .h_full()
        .fill(ui::side())
        .border_sides([0., 0., 0., 1.], k.c.border_muted)
        .child(body(s, k, layer).h_full())
        .child(
            el().pin(None, Some(10.), Some(10.), None).child(
                tool(&ui::CLOSE, t("Close"), false, k).key("bot-panel-close").on_press(|s: &mut App| keep(s, false)),
            ),
        )
}

#[cfg(test)]
#[path = "bot_panel_tests.rs"]
mod tests;

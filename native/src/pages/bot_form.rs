//! The form for a routine, next to asking for one in chat. It always leads to the same card.

use super::bot_actions::{ChatOnly, chat_only};
use super::bot_remind::{day_buttons, minute_of, time_words};
use super::bot_requests;
use super::bot_view::{self, hint, label, scope};
use super::parts::{Look, btn};
use crate::bots::routine::{Ask, When};
use crate::bots::{self, Job};
use crate::i18n::t;
use crate::{App, ui};
use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Kit, TextArea, TextInput};

pub struct Form {
    /// The saved routine this changes, or 0.
    id: i64,
    enabled: bool,
    what: TextEdit,
    days: u8,
    time: TextEdit,
    /// Minutes between runs, kept from a routine that was typed that way.
    every: Option<u32>,
    /// The only day it runs, kept while no weekday is chosen.
    once: Option<chrono::NaiveDate>,
    web: bool,
    terms: TextEdit,
    project: Option<i64>,
    choosing: bool,
    error: Option<String>,
}

const WEEKDAYS: u8 = 0b0011111;

impl Form {
    fn new(what: &str, days: u8, minute: u32) -> Self {
        let mut what = TextEdit::new(what);
        what.focused = true;
        Self {
            id: 0,
            enabled: true,
            what,
            days,
            time: TextEdit::new(time_words(minute)),
            every: None,
            once: None,
            web: false,
            terms: TextEdit::new(""),
            project: None,
            choosing: false,
            error: None,
        }
    }

    fn of(job: &Job) -> Option<Self> {
        let ask = job.ask()?;
        let (days, minute, every, once) = match job.when()? {
            When::Days(days, minute) => (days, minute, None, None),
            When::Every(minutes) => (0, 9 * 60, Some(minutes), None),
            When::Once(day, minute) => (0, minute, None, Some(day)),
        };
        Some(Self {
            id: job.id,
            enabled: job.enabled,
            web: ask.web.is_some(),
            terms: TextEdit::new(ask.web.as_deref().unwrap_or_default()),
            project: job.project,
            every,
            once,
            ..Self::new(&ask.what, days, minute)
        })
    }
}

fn open(s: &mut App, form: Form) {
    bot_view::show_work(s, None);
    s.bot_ui.form = Some(form);
}

/// Opens an empty form, whatever the bot page shows.
pub(super) fn fresh(s: &mut App, tx: &mut Tx) {
    super::bot_panel::close(s);
    open(s, Form::new("", WEEKDAYS, 9 * 60));
    tx.focus("routine-what", false);
}

/// Opens a saved routine. A report made on this device is changed by typing instead.
pub(super) fn edit(s: &mut App, id: i64) {
    let job = s.bot_ui.fleet.jobs.iter().find(|job| job.id == id).cloned();
    match job.as_ref().and_then(Form::of) {
        Some(form) => open(s, form),
        None => {
            bot_view::show_chat(s);
            bot_requests::edit_job(s, id);
        }
    }
}

/// Opens a routine that still waits for its approval.
pub(super) fn edit_waiting(s: &mut App, job: &Job) {
    if let Some(form) = Form::of(job) {
        open(s, form);
    }
}

struct Start {
    key: &'static str,
    glyph: &'static rune::Icon,
    name: &'static str,
    about: &'static str,
    make: fn() -> Form,
}

const STARTS: [Start; 3] = [
    Start {
        key: "start-morning",
        glyph: &ui::LIST_CHECKS,
        name: "Morning summary",
        about: "Overdue tasks and tasks due today, every weekday",
        make: || Form::new(t("Show my tasks for today"), WEEKDAYS, 8 * 60),
    },
    Start {
        key: "start-project",
        glyph: &ui::NOTES,
        name: "Weekly project summary",
        about: "What changed in one project, every Friday",
        make: || Form {
            choosing: true,
            ..Form::new(t("Weekly report for this project"), 1 << 4, 16 * 60)
        },
    },
    Start {
        key: "start-news",
        glyph: &ui::SEARCH,
        name: "News about a topic",
        about: "Found on the web and summarized, every Monday",
        make: || Form {
            web: true,
            ..Form::new(t("Find the latest news about "), 1, 8 * 60)
        },
    },
];

/// Ways to begin, listed in My work.
pub(super) fn starts(s: &App, k: &Kit) -> El {
    let limited = scope(s);
    let mut body = col()
        .w_full()
        .pt(6.)
        .gap(2.)
        .child(
            row()
                .w_full()
                .gap(8.)
                .center_y()
                .child(ui::eyebrow(t("Add a routine"), k))
                .child(rune::spacer())
                .child(
                    btn(Some(&ui::PLUS), t("New routine"), Look::Outline, true, k)
                        .key("routine-new")
                        .on_press_tx(fresh),
                ),
        );
    for start in &STARTS {
        body = body.child(
            row()
                .key(start.key)
                .w_full()
                .min_h(44.)
                .px(8.)
                .py(6.)
                .gap(12.)
                .center_y()
                .radius(9.)
                .hover_fill(k.c.hover)
                .role("button")
                .label(t(start.name))
                .focusable(true)
                .press_on_return()
                .child(rune::icon(start.glyph, 16.).color(k.c.text_muted))
                .child(
                    col()
                        .grow(1.)
                        .w(0.)
                        .child(label(t(start.name), k))
                        .child(hint(t(start.about), k)),
                )
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    let mut form = (start.make)();
                    form.choosing &= limited.is_none();
                    form.project = limited;
                    form.what.set_caret(form.what.text.len());
                    open(s, form);
                    tx.focus("routine-what", false);
                }),
        );
    }
    body
}

/// The routine the form describes, or what is still missing.
fn read(s: &App) -> Result<Job, String> {
    let form = s.bot_ui.form.as_ref().ok_or_else(|| t("Not found").to_owned())?;
    let what = form.what.text.trim();
    let when = match form.every {
        Some(minutes) if form.days == 0 => When::Every(minutes),
        _ => match form.once.filter(|_| form.days == 0) {
            Some(day) => When::Once(day, minute_of(&form.time.text)?),
            None => When::Days(form.days, minute_of(&form.time.text)?),
        },
    };
    let now = chrono::Local::now();
    let bot = s.bot_ui.active;
    let project = scope(s)
        .or(form.project)
        .and_then(|id| s.store.projects.iter().find(|project| project.id == id));
    // The words decide what kind of routine this is, exactly as in chat.
    let said = format!("every day at 08:00 {what}");
    let weekly = matches!(chat_only(&said), Some(ChatOnly::Partly(_)));
    if weekly && project.is_none() {
        return Err(t("Choose a project for this summary.").into());
    }
    let names: Vec<_> = s.store.projects.iter().map(|project| project.name.as_str()).collect();
    let model = !weekly && bots::wanted(&said, &names).is_some_and(|found| found.is_ok_and(|w| w.sure));
    let local = (!form.web && !model && !what.is_empty() && form.id == 0)
        .then(|| {
            // The digest takes its project from the form, not from the words.
            let words = if weekly { "every day at 08:00 show my tasks" } else { said.as_str() };
            bot_requests::parse_job(s, words, None)
        })
        .flatten()
        .and_then(Result::ok)
        .filter(|job| !job.immediate() && !job.monitoring());
    let mut job = match local {
        Some(mut job) => {
            job.request = what.to_owned();
            job.retime(when, now)?;
            job
        }
        None => {
            let guess = bots::needs(what);
            let typed = form.terms.text.trim();
            let web = form.web.then(|| {
                if typed.is_empty() { bots::terms(what) } else { typed.to_owned() }
            });
            let held = s.bot_ui.fleet.jobs.iter().find(|job| job.id == form.id && form.id != 0);
            let hunt = match held.and_then(Job::hunt) {
                _ if !form.web => None,
                Some(hunt) if held.and_then(Job::ask).is_some_and(|ask| ask.what == what) => Some(hunt.clone()),
                Some(hunt) => Some(bots::hunt_words::reread(hunt, what)),
                None if held.is_some() => None,
                None => bots::hunt_words::sought(what).and_then(|ask| ask.hunt),
            };
            let ask = Ask {
                what: what.to_owned(),
                web,
                hunt,
                reads: guess.reads || project.is_some(),
                // The card says so before the user approves it.
                all: true,
            };
            Job::asking(bot, ask, when, now)?
        }
    };
    if let Some(project) = project {
        job.restrict(project);
    }
    (job.id, job.enabled) = (form.id, form.enabled);
    if let Some(held) = s.bot_ui.fleet.jobs.iter().find(|held| held.id == form.id && form.id != 0) {
        job.name.clone_from(&held.name);
        if held.zone.is_some() {
            job.zone = held.zone;
            job.retime(when, now)?;
        }
        job.catch_up(held);
    }
    match super::bot_routine::refused(s, &job) {
        Some(_) if form.web && bot_view::allows(s, bots::Builtin::Web) => Err(
            t("Use only public search words without names from your workspace.").into(),
        ),
        Some(error) => Err(error),
        None => Ok(job),
    }
}

fn submit(s: &mut App) {
    let made = if s.chat.busy() {
        Err(t("Wait for the current reply, then press Continue again.").to_owned())
    } else {
        read(s)
    };
    match made {
        Ok(job) => {
            s.bot_ui.form = None;
            bot_view::show_chat(s);
            bot_requests::propose(s, "", job);
        }
        Err(error) => {
            if let Some(form) = &mut s.bot_ui.form {
                form.error = Some(error);
            }
        }
    }
}

fn form_days(s: &mut App) -> Option<&mut u8> {
    s.bot_ui.form.as_mut().map(|form| &mut form.days)
}

fn edited(s: &mut App, at: fn(&mut Form) -> &mut TextEdit) -> &mut TextEdit {
    at(s.bot_ui.form.get_or_insert_with(|| Form::new("", 0, 0)))
}

pub(super) fn view(s: &App, form: &Form, k: &Kit) -> El {
    let title = if form.id == 0 { "New routine" } else { "Edit routine" };
    let mut body = col()
        .key("routine-form")
        .w_full()
        .max_w(560.)
        .gap(12.)
        .child(bot_view::heading(t(title), k))
        .child(label(t("What should happen?"), k))
        .child(
            TextArea::new(&form.what)
                .width(None)
                .auto_grow(3, 150)
                .placeholder(t("For example: summarize what I finished this week"))
                .on_edit(|s: &mut App| edited(s, |form| &mut form.what))
                .build(k)
                .key("routine-what"),
        )
        .child(label(t("Days"), k));
    if let Some(minutes) = form.every.filter(|_| form.days == 0) {
        body = body.child(hint(
            &t("Now every {0} minutes. Choose days to run at a set time instead.")
                .replace("{0}", &minutes.to_string()),
            k,
        ));
    }
    body = body
        .child(day_buttons("routine-day", form.days, form_days, k))
        .child(label(t("Time"), k))
        .child(
            TextInput::new(&form.time)
                .width(Some(140.))
                .placeholder("08:00")
                .on_edit(|s: &mut App| edited(s, |form| &mut form.time))
                .on_submit(|s: &mut App, _| submit(s))
                .build(k)
                .key("routine-time"),
        )
        .child(label(t("Search the web"), k))
        .child(
            row().gap(6.).children([(true, "On"), (false, "Off")].map(|(on, name)| {
                let look = if form.web == on { Look::Primary } else { Look::Outline };
                btn(None, t(name), look, false, k)
                    .key(if on { "routine-web-on" } else { "routine-web-off" })
                    .checked(form.web == on)
                    .on_press(move |s: &mut App| {
                        if let Some(form) = &mut s.bot_ui.form {
                            form.web = on;
                        }
                    })
            })),
        );
    if form.web {
        body = body
            .child(
                TextArea::new(&form.terms)
                    .width(None)
                    .auto_grow(1, 120)
                    .placeholder(t("Public search terms"))
                    .on_edit(|s: &mut App| edited(s, |form| &mut form.terms))
                    .build(k)
                    .key("routine-terms"),
            )
            .child(hint(
                t("Only these words are sent to the search, one search on each line. Leave this empty to take them from the instruction."),
                k,
            ));
    }
    if scope(s).is_none() {
        let name = form
            .project
            .and_then(|id| s.store.projects.iter().find(|project| project.id == id))
            .map_or(t("No project"), |project| project.name.as_str());
        body = body.child(label(t("Project"), k)).child(
            row().child(
                btn(Some(&ui::CHEVRON_DOWN), name, Look::Outline, false, k)
                    .key("routine-project")
                    .on_press(|s: &mut App| {
                        if let Some(form) = &mut s.bot_ui.form {
                            form.choosing = !form.choosing;
                        }
                    }),
            ),
        );
        if form.choosing {
            let all = s.store.projects.iter().map(|p| (Some(p.id), p.name.as_str()));
            for (id, name) in std::iter::once((None, t("No project"))).chain(all) {
                body = body.child(
                    btn(None, name, Look::Ghost, true, k)
                        .key(format!("routine-project-{}", id.unwrap_or(0)))
                        .on_press(move |s: &mut App| {
                            if let Some(form) = &mut s.bot_ui.form {
                                (form.project, form.choosing) = (id, false);
                            }
                        }),
                );
            }
        }
    }
    if let Some(error) = &form.error {
        body = body.child(
            rune::text(error.clone())
                .color(k.c.danger.fg)
                .font(k.ty.ui)
                .wrap(),
        );
    }
    body.child(hint(t("You check everything on a card before it starts."), k)).child(
        row()
            .gap(8.)
            .child(
                btn(None, t("Continue"), Look::Primary, false, k)
                    .key("routine-continue")
                    .on_press(submit),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, false, k)
                    .key("routine-cancel")
                    .on_press(|s: &mut App| s.bot_ui.form = None),
            ),
    )
}

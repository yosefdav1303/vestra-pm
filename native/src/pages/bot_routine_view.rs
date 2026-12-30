//! One routine in a dialog: its switch, its times, what it was told to do, what it did so far,
//! and running, changing or deleting it.

use super::bot_view::{change, hint, label};
use super::parts::{Look, btn, face};
use super::{bot_requests, bot_routine_card};
use crate::bots::{Builtin, Impact, Job};
use crate::bots::history::{self, Came, Execution};
use crate::i18n::{is_indonesian, t};
use crate::{App, ui};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, Kit, TextArea};

pub struct State {
    job: i64,
    history: bool,
    /// The list of a job research.
    finds: bool,
    /// The whole instruction is shown.
    full: bool,
    deleting: bool,
    wish: Option<Wish>,
    /// Folder, extensions and hourly limit of a file trigger, while they are edited.
    files: Option<[TextEdit; 8]>,
    checker: Option<CheckEdit>,
}

#[derive(Clone,Default)]
struct CheckEdit{
    criterion:TextEdit,
    model:Option<crate::bots::ModelRef>,
    menu:bool,
}

/// A change in the user's own words, and what it comes to once they looked.
#[derive(Default)]
struct Wish {
    words: TextEdit,
    /// The words the result below was made from, with the routine as it would be.
    result: Option<(String, Job)>,
}

/// Runs shown in the dialog.
const SHOWN: usize = 60;
/// Lines of an instruction before it folds, and the letters that surely need more.
const LINES: usize = 7;

pub(super) fn open(s: &mut App, job: i64) {
    s.bot_ui.error = None;
    s.bot_ui.panel.detail = Some(State { job, history: false, finds: false, full: false, deleting: false, wish: None, files: None, checker:None });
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

fn wish(s: &mut App) -> &mut Wish {
    let state = s.bot_ui.panel.detail.get_or_insert_with(|| State {
        job: 0,
        history: false,
        finds: false,
        full: false,
        deleting: false,
        wish: None,
        files: None,
        checker: None,
    });
    state.wish.get_or_insert_with(Wish::default)
}

fn saved(s: &App) -> Option<Job> {
    let id = s.bot_ui.panel.detail.as_ref()?.job;
    s.bot_ui.fleet.jobs.iter().find(|job| job.id == id).cloned()
}

/// Works out what the words change, without saving anything.
fn look(s: &mut App) {
    let Some(job) = saved(s) else { return };
    let words = wish(s).words.text.trim().to_owned();
    s.bot_ui.error = None;
    let now = chrono::Local::now();
    match job.reworded(&words, now) {
        Ok(new) if job.impact(&new, now).is_empty() => {
            s.bot_ui.error = Some(t("That is how the routine already works.").into());
        }
        Ok(new) => match super::bot_routine::refused(s, &new) {
            Some(why) => s.bot_ui.error = Some(why),
            None => wish(s).result = Some((words, new)),
        },
        Err(error) => s.bot_ui.error = Some(error),
    }
}

/// What stands under the words now, unless they were typed over since.
fn result(state: &Wish) -> Option<&Job> {
    state.result.as_ref().filter(|(words, _)| words == state.words.text.trim()).map(|(_, job)| job)
}

fn save(s: &mut App) {
    let Some(old) = saved(s) else { return };
    let Some(mut job) = result(wish(s)).cloned() else { return };
    let refused = match super::bot_view::allows(s, Builtin::Schedules) {
        true => super::bot_routine::refused(s, &job),
        false => Some(bot_requests::off_words(Builtin::Schedules)),
    };
    if refused.is_some() {
        s.bot_ui.error = refused;
        return;
    }
    // A pause since then stays a pause.
    job.enabled = old.enabled;
    job.catch_up(&old);
    job.approve(chrono::Local::now());
    if change(s, |f, db| f.save_job(db, &job)).is_some() {
        with(s, |state| state.wish = None);
    }
}

fn close(s: &mut App) {
    s.open=None;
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
    if !one.words.is_empty() && !(job.hunt().is_some() && matches!(one.came, Came::Sent | Came::First)) {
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
    if let Some(estimate) = crate::bots::events::estimate_run(job).filter(|_| one.cost.is_some_and(|c| c.calls > 0)) {
        parts.push(t("Estimate ~{0} tokens").replace("{0}", &estimate.to_string()));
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
        let attempts=s.store.reader().map(|db|crate::bots::routine_models::attempts(db,one.id)).unwrap_or_default();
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
                    .children((!facts.is_empty()).then(|| faint(facts)))
                    .children(attempts.iter().map(|attempt|faint(crate::bots::routine_models::labels(attempt)))),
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
    let triggered = s.store.reader().is_some_and(|db| crate::bots::events::has_trigger(db, id));
    let next = match job.upcoming(now) {
        _ if job.completed_once() => t("Completed").to_owned(),
        _ if !on => t("Paused").to_owned(),
        _ if triggered => t("On matching event").to_owned(),
        Some(next) => next,
        None => job.plan(now),
    };
    let switch = super::settings::toggle(on, t("Active"), k).key("routine-switch").on_press(move |s: &mut App| {
        change(s, |f, db| f.enable_job(db, id, !on));
    });
    frame(k)
        .children((!job.completed_once()).then(|| line(t("Active"), switch, false, k)))
        .child(line(t("Runs"), said(&if triggered { t("On matching event").to_owned() } else { job.plan(now) }, k), false, k))
        .child(line(t("Next run"), said(&next, k), false, k))
        .child(line(t("Last run"), said(&last, k), true, k))
        .children(s.store.reader().map(|db| {
            let events = crate::bots::events::trigger_of(db, id).is_some();
            let mut rows = vec![line(t("Token estimate"), said(&crate::bots::events::estimate_words(db, job), k), false, k)];
            if let Some(used) = crate::bots::events::used_tokens(db, id) {
                rows.push(line(t("Tokens used"), said(&used.to_string(), k), false, k));
            }
            if events {
                rows.push(line(t("Checks held"), said(&crate::bots::events::held_events(db, id).to_string(), k), false, k));
                rows.push(line(t("Events"), said(&crate::bots::events::badge(&crate::bots::events::metrics(db, id)), k), false, k));
            }
            rows
        }).unwrap_or_default())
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
    if job.hunt().is_some() {
        let words = t("Searches the public web for: {0}. Opens public job pages, follows the rules of each site and never signs in.");
        return Some(hint(&words.replace("{0}", &ask.terms().collect::<Vec<_>>().join(", ")), k));
    }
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

/// A line of the dialog that leads to another page of it.
fn way(key: &str, words: &str, glyph: &'static rune::Icon, k: &Kit) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .h(40.)
        .gap(10.)
        .center_y()
        .radius(8.)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .hover_fill(k.c.hover)
        .child(icon(glyph, 15.).color(k.c.text_muted))
        .child(text(words.to_owned()).font(face(13., 500.)).color(k.c.text_base))
        .child(spacer())
        .child(icon(&ui::CHEVRON_RIGHT, 14.).color(k.c.text_muted))
}


/// File/folder trigger of one routine: the folder the user chose, extensions, runs per hour.
fn file_trigger(s: &App, id: i64, state: &State, k: &Kit) -> El {
    let saved = s.store.reader().and_then(|db| crate::bots::events::trigger_of(db, id));
    let mut body = col().w_full().gap(6.).child(label(t("Event trigger"), k));
    if let Some(w) = saved.as_ref().filter(|w| !w.folder.is_empty()) {
        body = body.child(hint(&t("Watches {0}").replace("{0}", &w.folder), k))
            .child(hint(t("This replaces the scheduled run. Matching filenames are sent to the configured model; keyword checks read matching file contents locally."), k));
    }
    if let Some(tag) = s.store.reader().and_then(|db| crate::bots::events::note_tag(db, id)) {
        body = body.child(hint(&t("Watches note tag {0}").replace("{0}", &tag), k));
    }
    let Some(edits) = &state.files else {
        return body.child(
            btn(None, t(if saved.is_some() { "Change event trigger" } else { "Add event trigger" }), Look::Outline, false, k)
                .key("routine-files-edit")
                .on_press(move |s: &mut App| {
                    let saved = s.store.reader().and_then(|db| crate::bots::events::trigger_of(db, id));
                    let mut edits: [TextEdit; 8] = Default::default();
                    if let Some(w) = saved {
                        edits[0] = TextEdit::new(&w.folder);
                        edits[1] = TextEdit::new(&w.filter.extensions.join(", "));
                        edits[2] = TextEdit::new(&w.hourly.map(|h| h.to_string()).unwrap_or_default());
                        edits[3] = TextEdit::new(&w.filter.patterns.join(", "));
                        edits[4] = TextEdit::new(&w.filter.keywords.join(", "));
                        edits[5] = TextEdit::new(w.filter.regex.as_deref().unwrap_or_default());
                        edits[6] = TextEdit::new(&w.budget.map(|n| n.to_string()).unwrap_or_default());
                    }
                    edits[7] = TextEdit::new(&s.store.reader().and_then(|db| crate::bots::events::note_tag(db, id)).unwrap_or_default());
                    with(s, |state| state.files = Some(edits));
                }),
        );
    };
    let field = |at: usize, placeholder: &str| {
        col().w_full().gap(4.).child(label(t(placeholder), k)).child(TextArea::new(&edits[at])
            .width(None)
            .auto_grow(1, 40)
            .placeholder(t(placeholder))
            .on_edit(move |s: &mut App| {
                let state = s.bot_ui.panel.detail.as_mut().expect("routine detail");
                &mut state.files.get_or_insert_with(Default::default)[at]
            })
            .build(k).key(format!("routine-trigger-field-{at}")))
            .key(format!("routine-trigger-wrap-{at}"))
    };
    body.child(hint(t("This replaces the scheduled run. Matching filenames are sent to the configured model; keyword checks read matching file contents locally."), k)).child(field(0, "Full path of the folder to watch"))
        .child(field(1, "Extensions, for example xlsx, csv"))
        .child(field(2, "Most runs per hour, empty for no limit"))
        .child(field(3, "Filename patterns, for example report-*.csv"))
        .child(field(4, "Keywords in filename or file content"))
        .child(field(5, "Regular expression, optional"))
        .child(field(6, "Token budget, empty for no limit"))
        .child(field(7, "Note tag, optional"))
}


fn check_body(s:&App,job:&Job,state:&State,k:&Kit)->El{
    use crate::bots::routine_models as models;
    let id=job.id;
    let scope=s.store.reader().and_then(|db|models::check_scope(db,job));
    let config=s.store.reader().map(|db|models::check_policy(db,id));
    let exists=matches!(config.as_ref(),Some(Ok(Some(_))|Err(_)));
    let selected=config.and_then(Result::ok).flatten();
    let execution=super::routine_model::policy(s,id).ok();
    if state.checker.is_none()&&!exists&&(scope.is_none()||execution.as_ref().and_then(|p|p.primary.as_ref()).is_none()){return col();}
    let mut body=col().w_full().gap(6.).child(label(t("Relevance check"),k));
    if let Some(edit)=state.checker.as_ref(){
        let scope=scope.unwrap_or("");
        body=body.child(hint(t(if scope=="files"{"Send only matching filenames, not folder paths or file contents."}else if scope=="tasks"{"Send only changed task titles and old/new deadlines, within this routine's approved workspace scope."}else{"This routine no longer has a permitted local source for the relevance checker."}),k));
        if scope=="files" && let Some(watch)=s.store.reader().and_then(|db|crate::bots::events::watch_of(db,id)){
            body=body.child(hint(&t("Watches {0}").replace("{0}",&watch.folder),k));
        }
        if scope=="tasks"{body=body.children(shares(job,k));}
        body=body.child(hint(t("Save authorizes the selected economy model to receive only this change evidence when local relevance needs judgment. No model is called for no change or an unreadable source."),k))
            .child(label(t("Relevance condition"),k))
            .child(TextArea::new(&edit.criterion).width(None).auto_grow(2,120).placeholder(t("For example: only urgent delivery reports"))
                .on_edit(|s:&mut App|&mut s.bot_ui.panel.detail.as_mut().expect("routine detail").checker.as_mut().expect("checker edit").criterion)
                .build(k).key("routine-check-criterion"))
            .child(label(t("Economy check model"),k));
        let name=edit.model.as_ref().map(|to|super::assistant_view::maker_and_model(s,to)).unwrap_or_else(||t("Choose an economy model").into());
        body=body.child(btn(None,&name,Look::Outline,false,k).key("routine-check-picker").on_press(|s:&mut App|with(s,|state|{if let Some(edit)=state.checker.as_mut(){edit.menu=!edit.menu;}})));
        if edit.menu{
            let mut count=0;
            for (value,words,_) in super::routine_model::options(s){
                let Some(to)=super::routine_model::parse(&value).filter(|to|models::tier(to)=="Cloud · Economy") else{continue;};
                if execution.as_ref().is_some_and(|p|p.primary.as_ref()==Some(&to)||p.fallback.as_ref()==Some(&to)){continue;}
                count+=1;
                let chosen=edit.model.as_ref()==Some(&to);
                body=body.child(btn(None,&words,if chosen{Look::Primary}else{Look::Outline},false,k).key(format!("routine-check-choice-{value}")).on_press(move|s:&mut App|with(s,|state|{if let Some(edit)=state.checker.as_mut(){edit.model=Some(to.clone());edit.menu=false;}})));
            }
            if count==0{body=body.child(hint(t("No connected economy model is available."),k));}
        }
        return body;
    }
    if let Some(cfg)=selected.as_ref(){
        body=body.child(hint(&format!("{} · {}",super::assistant_view::maker_and_model(s,&cfg.model),cfg.criterion),k));
        if s.store.reader().and_then(|db|models::check_binding(db,job,&cfg.scope)).as_ref()!=Some(&cfg.binding){
            body=body.child(hint(t("The relevance checker needs review before the routine can run."),k));
        }
    }else if exists{
        body=body.child(hint(t("The relevance checker needs review before the routine can run."),k));
    }else{
        body=body.child(hint(t("Optional: use a separate economy model only when a known local change needs a relevance judgment."),k));
    }
    body.child(btn(None,t(if exists{"Edit relevance check"}else{"Add relevance check"}),Look::Outline,false,k).key("routine-check-edit")
        .on_press(move|s:&mut App|{
            let config=s.store.reader().and_then(|db|models::check_policy(db,id).ok().flatten());
            s.bot_ui.error=None;
            with(s,|state|state.checker=Some(CheckEdit{criterion:TextEdit::new(config.as_ref().map(|cfg|cfg.criterion.as_str()).unwrap_or_default()),model:config.map(|cfg|cfg.model),menu:false}));
        }))
}
fn check_footer(s:&App,job:&Job,k:&Kit)->El{
    use crate::bots::routine_models as models;
    let id=job.id;
    let exists=s.store.reader().is_some_and(|db|!matches!(models::check_policy(db,id),Ok(None)));
    row().w_full().gap(8.).center_y().flex_wrap()
        .children(exists.then(||btn(None,t("Disable relevance check"),Look::Danger,false,k).key("routine-check-remove").on_press(move|s:&mut App|{
            match s.store.with_bots(|db|models::forget_check(db,id)){
                Some(Ok(()))=>{s.bot_ui.error=None;with(s,|state|state.checker=None);super::wake_windows();}
                Some(Err(error))=>s.bot_ui.error=Some(error),None=>{}
            }
        })))
        .child(spacer())
        .child(btn(None,t("Cancel"),Look::Ghost,false,k).key("routine-check-cancel").on_press(|s:&mut App|{s.bot_ui.error=None;with(s,|state|state.checker=None);}))
        .child(btn(None,t("Save and authorize check"),Look::Primary,false,k).key("routine-check-save").on_press(move|s:&mut App|{
            let Some(job)=s.bot_ui.fleet.jobs.iter().find(|job|job.id==id).cloned()else{return;};
            let Some(edit)=s.bot_ui.panel.detail.as_ref().and_then(|state|state.checker.clone())else{return;};
            let Some(to)=edit.model.filter(|to|super::routine_model::connected(s,to))else{s.bot_ui.error=Some(t("Choose a connected economy model.").into());return;};
            match s.store.with_bots(|db|models::save_check(db,&job,to,edit.criterion.text.clone())){
                Some(Ok(()))=>{s.bot_ui.error=None;with(s,|state|state.checker=None);super::wake_windows();}
                Some(Err(error))=>s.bot_ui.error=Some(error),None=>{}
            }
        }))
}

/// Dedicated fixed footer. The scrollable editor never overlaps the routine's Delete or Run controls.
fn event_footer(s:&App,id:i64,k:&Kit)->El{
    let saved=s.store.reader().is_some_and(|db|crate::bots::events::has_trigger(db,id));
    row().w_full().gap(8.).center_y().flex_wrap()
        .children(saved.then(||btn(None,t("Remove event trigger"),Look::Danger,false,k)
            .key("routine-files-remove").on_press(move|s:&mut App|{
                match s.store.with_bots(|db|crate::bots::events::remove_watch(db,id)){
                    Some(Ok(()))=>{s.bot_ui.error=None;with(s,|state|state.files=None);},
                    Some(Err(error))=>s.bot_ui.error=Some(error),
                    None=>{}
                }
            })))
        .child(spacer())
        .child(btn(None,t("Cancel"),Look::Ghost,false,k).key("routine-files-cancel")
            .on_press(|s:&mut App|{s.bot_ui.error=None;with(s,|state|state.files=None);}))
        .child(btn(None,t("Save event trigger"),Look::Primary,false,k).key("routine-files-save").on_press(move|s:&mut App|{
                    let Some(edits) = s.bot_ui.panel.detail.as_ref().and_then(|st| st.files.clone()) else { return };
                    let values = |at: usize| edits[at].text.split(',').map(|e| e.trim().to_owned()).filter(|e| !e.is_empty()).collect::<Vec<_>>();
                    let extensions = values(1).into_iter().map(|e| e.trim_start_matches('.').to_owned()).filter(|e| !e.is_empty()).collect();
                    let positive = |at: usize| -> Result<Option<u64>, ()> {
                        let raw = edits[at].text.trim();
                        if raw.is_empty() { Ok(None) } else {
                            raw.parse::<u64>().ok().filter(|n| *n > 0 && *n <= i64::MAX as u64).map(Some).ok_or(())
                        }
                    };
                    let (Ok(hourly), Ok(budget)) = (positive(2), positive(6)) else {
                        s.bot_ui.error = Some(t("Enter a positive limit or leave it empty.").into());
                        return;
                    };
                    if hourly.is_some_and(|n| n > u32::MAX as u64) {
                        s.bot_ui.error = Some(t("Enter a positive limit or leave it empty.").into());
                        return;
                    }
                    let regex = edits[5].text.trim();
                    let watch = crate::bots::events::Watch {
                        job: id, folder: edits[0].text.trim().to_owned(),
                        filter: crate::bots::events::Filter { extensions, patterns: values(3), keywords: values(4), regex: (!regex.is_empty()).then(|| regex.to_owned()) },
                        hourly: hourly.map(|n| n as u32), budget,
                    };
                    let result = s.store.with_bots(|db| crate::bots::events::save_trigger(db, &watch, &edits[7].text));
                    match result {
                        Some(Ok(())) => { s.bot_ui.error=None; with(s, |state| state.files = None); },
                        Some(Err(error)) => s.bot_ui.error = Some(error),
                        None => {}
                    }

        }))
}

pub(super) fn view(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(state) = &s.bot_ui.panel.detail else { return };
    let Some(job) = s.bot_ui.fleet.jobs.iter().find(|job| job.id == state.job) else { return };
    let id = job.id;
    // Only a routine with an instruction can be changed in words; the others have their form.
    let words = job.ask().is_some();
    let running = s.bot_ui.fleet.running(id, chrono::Local::now());
    let mut body = col().w_full().gap(14.);
    if let Some(notice) = &s.bot_ui.routine_notice {
        body = body.child(text(notice.words(s.bot_ui.active)).font(face(12., 400.).lh(17.)).color(k.c.text_muted).wrap().w_full());
    }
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
    } else if state.finds {
        body = body.child(super::bot_hunt_view::list(s, job, k));
        foot = foot
            .child(
                btn(Some(&ui::ARROW_LEFT), t("Back to the routine"), Look::Ghost, false, k)
                    .key("routine-finds-back")
                    .on_press(|s: &mut App| with(s, |state| state.finds = false)),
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
    } else if let Some(held) = &state.wish {
        body = body.child(label(t("What should change?"), k)).child(
            TextArea::new(&held.words)
                .width(None)
                .auto_grow(2, 120)
                .placeholder(t("For example: at 9, add Summit, leave out Calypso"))
                .on_edit(|s: &mut App| &mut wish(s).words)
                .build(k)
                .key("routine-wish"),
        );
        foot = foot
            .child(
                btn(Some(&ui::ARROW_LEFT), t("Back to the routine"), Look::Ghost, false, k)
                    .key("routine-wish-back")
                    .on_press(|s: &mut App| {
                        s.bot_ui.error = None;
                        with(s, |state| state.wish = None);
                    }),
            )
            .child(spacer())
            .child(btn(None, t("All settings"), Look::Outline, false, k).key("routine-form-open").on_press(
                move |s: &mut App| {
                    close(s);
                    super::bot_panel::close(s);
                    super::bot_form::edit(s, id);
                },
            ));
        foot = match result(held) {
            Some(new) => {
                let impact: Impact = job.impact(new, chrono::Local::now());
                body = body.child(bot_routine_card::change(job, &impact, k));
                foot.child(
                    btn(None, t(bot_routine_card::consent(&impact)), Look::Primary, false, k)
                        .key("routine-wish-save")
                        .on_press(save),
                )
            }
            None => {
                body = body.child(hint(t("Write it as you would say it. You see what changes before it is saved."), k));
                foot.child(
                    btn(None, t("See what changes"), Look::Primary, false, k).key("routine-wish-look").on_press(look),
                )
            }
        };
    } else if state.checker.is_some() {
        body = body.child(check_body(s,job,state,k));
        foot = check_footer(s,job,k);
    } else if state.files.is_some() {
        body = body.child(file_trigger(s,id,state,k));
        foot = event_footer(s,id,k);
    } else {
        if words {
            body = body.child(super::routine_model::view(s,job,k)).child(file_trigger(s, id, state, k)).child(check_body(s,job,state,k));
        }
        body = body
            .child(times(s, job, k))
            .child(label(t("Instructions"), k))
            .child(instruction(state, job, k))
            .children(shares(job, k))
            .children(job.hunt().is_some().then(|| {
                let count = super::bot_hunt_view::open_jobs(s, id);
                let words = t("Jobs on the list ({0})").replace("{0}", &count.to_string());
                way("routine-finds", &words, &ui::LIST_CHECKS, k).on_press(|s: &mut App| with(s, |state| state.finds = true))
            }))
            .child(
                way("routine-history", t("Run history"), &ui::HISTORY, k)
                    .on_press(|s: &mut App| with(s, |state| state.history = true)),
            );
        foot = foot
            .child(
                btn(Some(&ui::TRASH), t("Delete"), Look::Danger, false, k)
                    .key("routine-delete")
                    .on_press(|s: &mut App| with(s, |state| state.deleting = true)),
            )
            .child(spacer())
            .children((!job.completed_once()).then(|| go("Run now", &ui::PLAY)))
            .child(btn(Some(&ui::PENCIL), t("Edit"), Look::Primary, false, k).key("routine-edit").on_press_tx(
                move |s: &mut App, tx: &mut Tx| {
                    if words {
                        with(s, |state| state.wish = Some(Wish::default()));
                        tx.focus("routine-wish", false);
                        return;
                    }
                    close(s);
                    super::bot_panel::close(s);
                    super::bot_form::edit(s, id);
                },
            ));
    }
    let title = match (state.history, state.deleting) {
        (true, _) => t("Run history").to_owned(),
        _ if state.finds => t("Jobs on the list").to_owned(),
        _ if state.wish.is_some() => t("Edit “{0}”").replace("{0}", &job.short()),
        _ if state.checker.is_some() => t("Relevance check").to_owned(),
        _ if state.files.is_some() => t("Event trigger").to_owned(),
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

#[cfg(test)]
pub(super) fn write(state: &mut State, words: &str) {
    state.wish.as_mut().unwrap().words = TextEdit::new(words);
}

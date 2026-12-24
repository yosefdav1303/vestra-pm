//! Connects a bot's learned skills to its chat: which one a request uses, what a correction
//! proposes and the card where the user decides.

use super::parts::{Look, btn, face};
use crate::App;
use crate::bots::learn::{self, Lesson, Match, Material, Refused};
use crate::bots::{Origin, Procedure, Proposed, Skill};
use crate::i18n::t;
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, TextArea, TextInput};

/// What a turn did with skills, saved with the conversation.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mark {
    Used {
        turn: usize,
        name: String,
        version: i64,
        /// Missing in chats saved before corrections could improve the skill they are about.
        #[serde(default)]
        skill: Option<i64>,
    },
    Drafted { turn: usize, skill: i64, version: i64 },
}

impl Mark {
    fn turn(&self) -> usize {
        match self {
            Mark::Used { turn, .. } | Mark::Drafted { turn, .. } => *turn,
        }
    }
}

/// Fixed when a request leaves, so a reply lands in the scope it was asked in.
struct Pending {
    project: Option<i64>,
    /// The skill, its name and version.
    used: Option<(i64, String, i64)>,
    taught: Option<Taught>,
}

/// What a proposal in the reply is checked against.
struct Taught {
    seen: Material,
    said: String,
    /// The user asked for a draft, so they are told when there is none.
    asked: bool,
}

struct Edit {
    /// The skill and version being changed; `None` for a new skill the user writes.
    of: Option<(i64, i64)>,
    /// The answer a new skill is written under; `None` in the profile.
    at: Option<usize>,
    purpose: String,
    name: TextEdit,
    lists: [TextEdit; 4],
}

impl Edit {
    fn new(of: Option<(i64, i64)>, body: &Procedure) -> Self {
        Edit {
            of,
            at: None,
            purpose: body.purpose.clone(),
            name: TextEdit::new(&body.name),
            lists: lists(body).map(|list| TextEdit::new(&list.join("\n"))),
        }
    }

    fn body(&self) -> Procedure {
        let read = |at: usize| self.lists[at].text.lines().map(str::to_owned).collect();
        Procedure {
            name: self.name.text.clone(),
            purpose: self.purpose.clone(),
            triggers: read(0),
            steps: read(1),
            limits: read(2),
            stops: read(3),
        }
    }
}

/// Skills that may fit the request in the composer; the user picks before it is sent.
pub struct Pick {
    options: Vec<Fit>,
    /// The request is a failed one being sent again, not the one in the composer.
    again: bool,
}

struct Fit {
    skill: i64,
    name: String,
    /// What this skill says and the others do not, when several compete.
    only: Vec<String>,
}

/// The user's pick for one request; the inner `None` means to go without a skill.
pub type Choice = Option<Option<i64>>;

#[derive(Default)]
pub struct State {
    pub marks: Vec<Mark>,
    pick: Option<Pick>,
    pub(super) choice: Choice,
    pending: Option<Pending>,
    edit: Option<Edit>,
    /// What earlier requests in this chat carried, which a skill must not repeat.
    seen: Material,
}

impl State {
    pub fn open(&mut self, marks: Vec<Mark>) {
        *self = State {
            marks,
            ..State::default()
        };
    }

    pub fn forget_request(&mut self) {
        self.pending = None;
    }

    /// The question on screen is about the failed request, which stays out of the composer.
    pub fn asked_again(&mut self) {
        if let Some(pick) = &mut self.pick {
            pick.again = true;
        }
    }

    /// The conversation is about files the user attached.
    pub fn had_files(&self) -> bool {
        self.seen.files
    }

    pub fn remember_file(&mut self, name: &str, text: &str) {
        self.seen.file(name);
        self.seen.add(text);
    }
}

pub(super) struct Rule {
    pub name: String,
    pub version: i64,
    /// Why this one, in the words the process view shows.
    pub why: String,
    skill: i64,
    body: Procedure,
}

impl Rule {
    pub fn text(&self) -> String {
        learn::instructions(&self.body)
    }

    /// Asks for the whole skill back, so a correction does not lose its other parts.
    pub fn revise(&self) -> String {
        learn::revise(&self.body)
    }
}

pub(super) enum Start {
    Send(Option<Rule>),
    /// The user has to choose first, so the composer keeps the request.
    Held,
}

fn rule(skill: &Skill, why: String) -> Option<Rule> {
    let version = skill.in_force()?;
    Some(Rule {
        name: version.body.name.clone(),
        version: version.number,
        why,
        skill: skill.id,
        body: version.body.clone(),
    })
}

fn usable(s: &App) -> Result<Vec<Skill>, String> {
    let (bot, project) = (s.bot_ui.active, super::assistant_side::project(s));
    s.store
        .read(|db| s.bot_ui.fleet.usable_skills(db, bot, project))
}

/// The chat ends in a model's answer, not in a card such as a schedule or a draft.
fn answered(s: &App) -> bool {
    let Some(turn) = s.chat.thread.len().checked_sub(1) else {
        return false;
    };
    !s.chat.thread[turn].0
        && !s.chat.outcomes.iter().any(|o| o.turn == turn)
        && !s.chat.slots.iter().any(|p| p.turn == turn)
        && !s.chat.drafts.iter().any(|d| d.turn == turn)
        && !s.chat.acts.iter().any(|a| a.turn == turn)
}

/// The message explains how the previous answer should have been made.
pub(super) fn correcting(s: &App, prompt: &str) -> bool {
    answered(s) && learn::lesson(prompt) == Lesson::Rule
}

/// The message rejects the previous answer without saying what to change.
pub(super) fn unclear(s: &App, prompt: &str) -> bool {
    (answered(s) || super::bot_requests::made_here(s)) && learn::lesson(prompt) == Lesson::Vague
}

/// A rule that no model will see becomes no draft, so the user is offered to write the skill.
pub(super) fn offer(s: &mut App, prompt: &str, why: &'static str) -> bool {
    let after = s.chat.docs.is_empty() && s.chat.thread.last().is_some_and(|(mine, _)| !mine);
    let fits = after && learn::lesson(prompt) == Lesson::Rule;
    if fits {
        super::bot_requests::offer_skill(s, prompt, t(why));
    }
    fits
}

const DRAFT: &str = "Turn the way this answer was made into a skill I can reuse.";

/// The message the "Draft a skill" button sends. It is recognised by its words, so sending
/// it again after an error still asks for a draft.
pub(super) fn drafting(s: &App, prompt: &str) -> bool {
    answered(s) && prompt == t(DRAFT)
}

/// A skill needs this request, so a generic local comparison leaves it alone. Skills guide
/// a model, so a bot without one keeps comparing on this device.
pub(super) fn claims(s: &App, prompt: &str) -> bool {
    if super::assistant::model(s).is_none() {
        return false;
    }
    match s.chat.learn.choice {
        Some(choice) => choice.is_some(),
        None => usable(s).is_ok_and(|skills| learn::matching(&skills, prompt) != Match::None),
    }
}

/// The skill the last answer followed.
fn followed(s: &App) -> Option<i64> {
    let last = s.chat.thread.len().checked_sub(1)?;
    s.chat.learn.marks.iter().find_map(|mark| match mark {
        Mark::Used { turn, skill, .. } if *turn == last => *skill,
        _ => None,
    })
}

fn fits(s: &App, prompt: &str) -> bool {
    usable(s).is_ok_and(|skills| {
        matches!(learn::matching(&skills, prompt), Match::One(_) | Match::Several(_))
    })
}

const LEFT_OUT: &str = "A saved skill fits this request, but skills only guide a model. This answer did not use it.";

/// Says so when a request answered on this device had a fitting skill. The user already
/// knows when they chose to go without it.
pub(super) fn left_out(s: &mut App, prompt: &str) {
    if s.chat.learn.choice.is_none() && fits(s, prompt) {
        let ready = super::bot_model::line(s, s.bot_ui.active).is_ok();
        s.chat.said = Some(t(if ready { LEFT_OUT } else { NO_MODEL }).into());
        s.chat.connect = !ready;
    }
}

/// Leaves skills out of a request with a fixed format, without asking which one to use.
/// True when one would have fitted, so the user can be told.
pub(super) fn set_aside(s: &mut App, prompt: &str) -> bool {
    s.chat.learn.pick = None;
    if let Some(choice) = s.chat.learn.choice.take() {
        return choice.is_some();
    }
    fits(s, prompt)
}

pub(super) fn start(s: &mut App, prompt: &str) -> Start {
    s.chat.learn.pick = None;
    let skills = match usable(s) {
        Ok(skills) => skills,
        Err(error) => {
            s.chat.error = Some(error);
            return Start::Held;
        }
    };
    let find = |id: i64| skills.iter().find(|skill| skill.id == id);
    match s.chat.learn.choice.take() {
        Some(None) => return Start::Send(None),
        // The picked skill may have been paused before the request was sent again.
        Some(Some(id)) if find(id).is_some() => {
            let why = t("You chose it for this request").to_owned();
            return Start::Send(find(id).and_then(|skill| rule(skill, why)));
        }
        _ => {}
    }
    let teaching = correcting(s, prompt) || drafting(s, prompt);
    if teaching && let Some(skill) = followed(s).and_then(find) {
        let why = t("The last answer used it").to_owned();
        return Start::Send(rule(skill, why));
    }
    let options = match learn::matching(&skills, prompt) {
        Match::One(skill) => {
            let trigger = skill
                .in_force()
                .and_then(|version| learn::trigger(&version.body, prompt))
                .unwrap_or_default();
            let why = t("Fits “{0}”").replace("{0}", trigger);
            return Start::Send(rule(skill, why));
        }
        Match::Unsure(skill) if !teaching => vec![skill],
        Match::Several(skills) => skills,
        Match::None | Match::Unsure(_) => return Start::Send(None),
    };
    let bodies = options.iter().filter_map(|skill| Some((skill.id, &skill.in_force()?.body)));
    let bodies: Vec<_> = bodies.collect();
    let rules = |body: &Procedure| [&body.steps, &body.limits, &body.stops].map(Clone::clone).concat();
    let options = bodies.iter().map(|(skill, body)| Fit {
        skill: *skill,
        name: body.name.clone(),
        only: match bodies.len() {
            1 => Vec::new(),
            _ => rules(body)
                .into_iter()
                .filter(|rule| {
                    !bodies.iter().any(|(id, other)| id != skill && rules(other).contains(rule))
                })
                .collect(),
        },
    });
    s.chat.learn.pick = Some(Pick {
        options: options.collect(),
        again: false,
    });
    Start::Held
}

/// Remembers what the reply to this request may record. Call it once the workspace sources
/// for the request are known.
pub(super) fn sent(
    s: &mut App,
    rule: Option<&Rule>,
    teach: bool,
    prompt: &str,
    docs: &[super::assistant_attach::Doc],
) {
    let turn = s.chat.thread.len();
    s.chat.learn.marks.retain(|mark| mark.turn() < turn);
    for doc in docs {
        s.chat.learn.remember_file(&doc.name, &doc.text);
    }
    for used in &s.chat.used {
        s.chat.learn.seen.title(&used.title);
        s.chat.learn.seen.add(&used.snippet);
    }
    let project = super::assistant_side::project(s);
    let taught = teach.then(|| {
        let mut seen = s.chat.learn.seen.clone();
        for fact in &s.chat.memory.facts {
            if fact.project.is_none() || fact.project == project {
                seen.add(&fact.words);
            }
        }
        for (_, answer) in s.chat.thread.iter().filter(|(mine, _)| !mine) {
            seen.mention(answer);
        }
        let asked = prompt == t(DRAFT);
        // The user explained the work in earlier messages when they ask for a draft.
        let mut said: Vec<String> = match asked {
            true => s.chat.thread.iter().filter(|(mine, _)| *mine).map(|(_, w)| w.clone()).collect(),
            false => vec![prompt.to_owned()],
        };
        said.iter_mut().for_each(|words| *words = learn::own(words));
        said.extend(rule.map(Rule::text));
        Taught {
            seen,
            said: said.join("\n"),
            asked,
        }
    });
    s.chat.learn.pending = Some(Pending {
        project,
        used: rule.map(|rule| (rule.skill, rule.name.clone(), rule.version)),
        taught,
    });
}

/// Takes a reply about to join the conversation and returns the part to show. A proposal
/// that cannot be used is left out without touching the answer, and the user is told why.
pub(super) fn receive(s: &mut App, reply: String) -> String {
    let Some(pending) = s.chat.learn.pending.take() else {
        return reply;
    };
    let turn = s.chat.thread.len();
    if let Some((skill, name, version)) = pending.used {
        s.chat.learn.marks.push(Mark::Used {
            turn,
            name,
            version,
            skill: Some(skill),
        });
    }
    let Some(taught) = pending.taught else {
        return reply;
    };
    let (mut answer, draft) = learn::split(&reply, &taught.seen, &taught.said);
    let note = match draft {
        None if taught.asked => Some("The model found no reusable way of working in this answer."),
        None => None,
        Some(Err(Refused::Unreadable)) => {
            Some("The model’s skill draft could not be read, so it was left out.")
        }
        Some(Err(Refused::Private)) => {
            Some("The model’s skill draft repeated data from your files or workspace, so it was left out.")
        }
        Some(Err(Refused::Action)) => {
            Some("The model’s skill draft had a step that acts on its own, so it was left out.")
        }
        Some(Ok(body)) => {
            let origin = Origin {
                chat: s.chat.current,
                turn: Some(turn),
                manual: false,
            };
            let (bot, project) = (s.bot_ui.active, pending.project);
            let stored = super::bot_view::change(s, |fleet, db| {
                fleet.propose_skill(db, bot, project, body, origin)
            });
            match stored {
                Some(Proposed::Waiting { skill, version }) => {
                    show_draft(s, turn, skill, version);
                    None
                }
                Some(Proposed::Known { .. }) => Some("This bot already works this way."),
                Some(Proposed::Rejected) => {
                    Some("You rejected this skill before, so it was not proposed again.")
                }
                None => Some("The skill draft could not be saved."),
            }
        }
    };
    if let Some(note) = note {
        s.chat.said = Some(t(note).into());
    }
    if answer.is_empty() {
        answer = t("The model sent no answer with this correction.").to_owned();
    }
    answer
}

fn choose(s: &mut App, id: Option<i64>) {
    let again = s.chat.learn.pick.take().is_some_and(|pick| pick.again);
    s.chat.learn.choice = Some(id);
    if again {
        super::assistant::retry(s);
    } else {
        super::assistant::send(s, false, false);
    }
    // The choice was for that request only, even when it could not be sent.
    s.chat.learn.choice = None;
}

/// The question shown above the composer when it is not clear which skill applies.
pub(super) fn question(s: &App, k: &Kit) -> Option<El> {
    let pick = s.chat.learn.pick.as_ref()?;
    let mut buttons = row().gap(8.0).flex_wrap();
    let mut apart = col().w_full().gap(6.0);
    for fit in &pick.options {
        let id = fit.skill;
        buttons = buttons.child(
            btn(None, &fit.name, Look::Outline, true, k)
                .key(format!("skill-pick-{id}"))
                .on_press(move |s: &mut App| choose(s, Some(id))),
        );
        // A few rules are enough to tell them apart; the profile has the rest.
        let few: Vec<String> = fit.only.iter().take(3).cloned().collect();
        apart = apart.children(listed(&fit.name, &few, k));
    }
    Some(
        col()
            .w_full()
            .gap(8.0)
            .child(line(t("Use a saved skill for this request?"), true, k))
            .children(pick.options.iter().any(|fit| !fit.only.is_empty()).then_some(apart))
            .child(
                buttons.child(
                    btn(None, t("Continue without it"), Look::Ghost, true, k)
                        .key("skill-pick-none")
                        .on_press(|s: &mut App| choose(s, None)),
                ),
            ),
    )
}

/// Shows a waiting draft under one answer only: the latest that proposed it.
fn show_draft(s: &mut App, turn: usize, skill: i64, version: i64) {
    forget_draft(s, skill, version);
    s.chat.learn.marks.push(Mark::Drafted {
        turn,
        skill,
        version,
    });
}

fn forget_draft(s: &mut App, skill: i64, version: i64) {
    s.chat.learn.marks.retain(
        |mark| !matches!(mark, Mark::Drafted { skill: held, version: v, .. } if *held == skill && *v == version),
    );
}

/// The latest answer, when no skill made it and none was drafted from it yet.
fn untaught(s: &App, turn: usize) -> bool {
    turn + 1 == s.chat.thread.len()
        && !s.chat.busy()
        && !s.chat.learn.marks.iter().any(|mark| mark.turn() == turn)
}

/// The button under the latest answer that turns how it was made into a skill.
pub(super) fn draft_button(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let shown = untaught(s, turn)
        && answered(s)
        && !s.chat.work.as_ref().is_some_and(super::bot_work::Work::stopped);
    if super::assistant::model(s).is_none() {
        return write_button(s, turn, k).filter(|_| shown);
    }
    shown.then(|| {
        btn(None, t("Draft a skill"), Look::Ghost, true, k)
            .key("skill-draft")
            .on_press(ask_for_draft)
    })
}

fn ask_for_draft(s: &mut App) {
    if s.chat.busy() {
        return;
    }
    let unsent = std::mem::replace(&mut s.chat.prompt, TextEdit::new(t(DRAFT)));
    let docs = std::mem::take(&mut s.chat.docs);
    super::assistant::send(s, false, false);
    (s.chat.prompt, s.chat.docs) = (unsent, docs);
}

/// Under an answer no model can learn from, the user writes the skill instead.
pub(super) fn write_button(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let open = s.chat.learn.edit.as_ref().is_some_and(|edit| edit.at == Some(turn));
    (untaught(s, turn) && !open).then(|| {
        btn(None, t("Write a skill"), Look::Outline, true, k)
            .key("skill-write")
            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                write_here(s, turn);
                tx.scroll_to_bottom("chat-thread-scroll");
                tx.focus("skill-name", false);
            })
    })
}

/// Opens the form under an answer, filled with what the user already said in this chat.
fn write_here(s: &mut App, turn: usize) {
    let said = s.chat.thread[..turn].iter().filter(|(mine, _)| *mine);
    let said: Vec<String> = said.map(|(_, words)| learn::own(words)).collect();
    let is = |words: &String, what: Lesson| learn::lesson(words) == what;
    let rule = said.last().filter(|words| is(words, Lesson::Rule));
    let work = said.iter().rev().find(|words| is(words, Lesson::Nothing));
    let work = work.and_then(|words| words.lines().next()).map(str::trim);
    let body = Procedure {
        triggers: work
            .filter(|words| !words.is_empty() && words.chars().count() <= 80)
            .map(str::to_owned)
            .into_iter()
            .collect(),
        steps: rule.map(|words| sentences(words)).unwrap_or_default(),
        ..Procedure::default()
    };
    s.bot_ui.error = None;
    s.chat.learn.edit = Some(Edit {
        at: Some(turn),
        ..Edit::new(None, &body)
    });
}

fn sentences(words: &str) -> Vec<String> {
    words
        .lines()
        .flat_map(|line| line.split(". "))
        .map(|part| part.trim().trim_end_matches('.').to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

pub(super) fn line(words: &str, strong: bool, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(12.5, if strong { 650.0 } else { 400.0 }).lh(19.0))
        .color(if strong { k.c.text_base } else { k.c.text_weak })
        .wrap()
        .w_full()
}

fn listed(title: &str, items: &[String], k: &Kit) -> Option<El> {
    (!items.is_empty()).then(|| {
        col()
            .w_full()
            .gap(2.0)
            .child(line(title, true, k))
            .children(items.iter().map(|item| line(&format!("• {item}"), false, k)))
    })
}

const FIELDS: [&str; 4] = ["When to use it", "Steps", "Limits", "Stop and ask when"];

fn lists(body: &Procedure) -> [&Vec<String>; 4] {
    [&body.triggers, &body.steps, &body.limits, &body.stops]
}

/// The lines a new version drops and adds, by field.
fn changes(old: &Procedure, new: &Procedure) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    for ((title, before), after) in FIELDS.iter().zip(lists(old)).zip(lists(new)) {
        let gone = before.iter().filter(|item| !after.contains(item)).map(|item| format!("− {item}"));
        let come = after.iter().filter(|item| !before.contains(item)).map(|item| format!("+ {item}"));
        found.extend(gone.chain(come).map(|item| (*title, item)));
    }
    found
}

/// The edit form of version `number`, when it is open.
pub(super) fn editing(s: &App, skill: i64, number: i64, k: &Kit) -> Option<El> {
    let edit = s.chat.learn.edit.as_ref()?;
    (edit.of == Some((skill, number))).then(|| form(s, edit, col().w_full().gap(10.0), k))
}

/// The form of a new skill the user writes, when it is open.
pub(super) fn writing(s: &App, k: &Kit) -> Option<El> {
    let edit = s.chat.learn.edit.as_ref()?;
    (edit.of.is_none() && edit.at.is_none()).then(|| form(s, edit, sheet(k), k))
}

/// A skill form is open, and it shows its own problems.
pub(super) fn form_open(s: &App) -> bool {
    s.chat.learn.edit.is_some()
}

pub(super) fn steps(body: &Procedure, k: &Kit) -> Vec<El> {
    FIELDS
        .iter()
        .zip(lists(body))
        .filter_map(|(title, items)| listed(t(title), items, k))
        .collect()
}

pub(super) fn start_edit(s: &mut App, skill: i64, version: i64, body: &Procedure) {
    s.bot_ui.error = None;
    s.chat.learn.edit = Some(Edit::new(Some((skill, version)), body));
}

pub(super) fn write_new(s: &mut App) {
    s.bot_ui.error = None;
    s.chat.learn.edit = Some(Edit::new(None, &Procedure::default()));
}

fn save_edit(s: &mut App) {
    let Some(edit) = &s.chat.learn.edit else {
        return;
    };
    let (of, at, body, bot) = (edit.of, edit.at, edit.body(), s.bot_ui.active);
    let typed = serde_json::to_string(&body).unwrap_or_default();
    if learn::safe(&body, &Material::default(), &typed).is_err() {
        s.bot_ui.error = Some(
            t("Steps can read, compare, write the answer or ask. Remove other actions and private data.")
                .into(),
        );
        return;
    }
    let Some((skill, old)) = of else {
        let origin = Origin {
            chat: at.and(s.chat.current),
            turn: None,
            manual: true,
        };
        let project = super::assistant_side::project(s);
        let stored = super::bot_view::change(s, |fleet, db| {
            fleet.propose_skill(db, bot, project, body, origin)
        });
        match (stored, at) {
            (Some(Proposed::Waiting { skill, version }), Some(turn)) => {
                s.chat.learn.edit = None;
                show_draft(s, turn, skill, version);
                super::assistant::save_chats(s);
            }
            (Some(Proposed::Known { .. }), Some(_)) => {
                s.chat.learn.edit = None;
                s.chat.said = Some(t("This bot already works this way.").into());
            }
            (Some(Proposed::Waiting { skill, .. } | Proposed::Known { skill }), None) => {
                s.chat.learn.edit = None;
                s.bot_ui.skill = Some(skill);
            }
            (Some(Proposed::Rejected) | None, _) => {}
        }
        return;
    };
    let Some(new) =
        super::bot_view::change(s, |fleet, db| fleet.edit_skill(db, bot, skill, old, body))
    else {
        return;
    };
    for mark in &mut s.chat.learn.marks {
        if let Mark::Drafted {
            skill: held,
            version,
            ..
        } = mark
            && *held == skill
            && *version == old
        {
            *version = new;
        }
    }
    s.chat.learn.edit = None;
    super::assistant::save_chats(s);
}

/// How a waiting draft is turned down: the label, its key, whether the same proposal stays
/// away, and what the user is told.
type Way = (&'static str, &'static str, bool, &'static str);
const ONCE: Way = ("Only this time", "skill-once", false, "Used for this answer only.");
const REJECT: Way = (
    "Reject",
    "skill-reject",
    true,
    "Rejected. This skill will not be proposed again.",
);
const DISCARD: Way = ("Discard draft", "skill-discard", false, "Draft discarded.");

fn drop(s: &mut App, skill: i64, version: i64, (_, _, remember, said): Way) {
    let bot = s.bot_ui.active;
    let done = super::bot_view::change(s, |fleet, db| {
        fleet.drop_candidate(db, bot, skill, version, remember)
    });
    if done.is_some() {
        forget_draft(s, skill, version);
        s.chat.said = Some(t(said).into());
        super::assistant::save_chats(s);
    }
}

pub(super) fn card(s: &App, turn: usize, k: &Kit) -> Vec<El> {
    let edit = s.chat.learn.edit.as_ref().filter(|edit| edit.at == Some(turn));
    s.chat
        .learn
        .marks
        .iter()
        .filter(|mark| mark.turn() == turn)
        .filter_map(|mark| match mark {
            Mark::Used { name, version, .. } => Some(line(
                &format!("{} {name} · {} {version}", t("Skill used:"), t("version")),
                false,
                k,
            )),
            Mark::Drafted { skill, version, .. } => {
                let bot = s.bot_ui.active;
                let skills = s.store.read(|db| s.bot_ui.fleet.skills(db, bot)).ok()?;
                let held = skills.iter().find(|held| held.id == *skill);
                held.and_then(|skill| proposal(s, skill, *version, true, k))
                    .or_else(|| Some(line(t("This skill draft is no longer waiting."), false, k)))
            }
        })
        .chain(edit.map(|edit| form(s, edit, sheet(k), k)))
        .collect()
}

fn sheet(k: &Kit) -> El {
    col()
        .w_full()
        .px(14.0)
        .py(14.0)
        .gap(10.0)
        .radius(12.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
}

fn problem(s: &App, k: &Kit) -> Option<El> {
    s.bot_ui.error.as_ref().map(|error| {
        text(error.clone())
            .font(face(12.0, 400.0))
            .color(k.c.danger.fg)
            .wrap()
            .w_full()
    })
}

/// A version waiting for the user's decision; `chat` when it stands under its answer.
pub(super) fn proposal(s: &App, skill: &Skill, number: i64, chat: bool, k: &Kit) -> Option<El> {
    let (bot, id) = (s.bot_ui.active, skill.id);
    let version = skill.version(number)?;
    let body = &version.body;
    let mut card = sheet(k);
    if version.approved {
        return Some(card.child(line(
            &format!("{} {} · {} {number}", t("Skill saved:"), body.name, t("version")),
            false,
            k,
        )));
    }
    let edit = s.chat.learn.edit.as_ref();
    if let Some(edit) = edit.filter(|edit| edit.of == Some((id, number))) {
        return Some(form(s, edit, card, k));
    }
    let owner = s.bot_ui.fleet.bots.iter().find(|b| b.id == bot)?;
    let scope = match skill.project {
        Some(project) => s.store.project_name(Some(project)).unwrap_or_default(),
        None => t("All of this bot's work"),
    };
    // Only a model's proposal names the answer it came from.
    let own = version.origin.manual && version.origin.turn.is_none();
    let mut whose = format!("{} · {scope}", owner.name);
    if own {
        whose = format!("{whose} · {}", t("Written by you"));
    }
    card = card
        .child(line(t("Save this way of working?"), true, k))
        .child(line(&body.name, true, k))
        .child(line(&whose, false, k));
    let held = skill.active.and_then(|number| skill.version(number));
    if let Some(held) = held {
        let replaces = t("Replaces version {0}").replace("{0}", &held.number.to_string());
        let mut list = col().w_full().gap(2.0).child(line(&replaces, true, k));
        let changed = changes(&held.body, body);
        if changed.is_empty() {
            list = list.child(line(t("Only the name, wording or order changed."), false, k));
        }
        for (field, item) in changed {
            list = list.child(line(&format!("{} · {item}", t(field)), false, k));
        }
        card = card.child(list);
    }
    card = card
        .children(steps(body, k))
        .child(line(&trial(s, skill, body), false, k));
    // A restored version can leave a draft behind that was written against another one.
    let current = version.base == skill.active;
    if !current {
        card = card.child(line(
            t("The saved version changed after this draft was written. Edit the draft to use it."),
            false,
            k,
        ));
    } else if skill.waiting().count() > 1 {
        card = card.child(line(
            t("Other drafts of this skill are waiting. Saving this one discards them."),
            false,
            k,
        ));
    }
    if !owner.instructions.trim().is_empty() {
        card = card.child(line(
            t("Where they conflict, this bot’s instructions come before the skill."),
            false,
            k,
        ));
    }
    if super::bot_model::of(s, owner.id).is_none() {
        card = card.child(line(t(NO_MODEL), false, k));
    }
    let edited = body.clone();
    let ways: &[Way] = match (own, chat) {
        (true, _) => &[DISCARD],
        (false, true) => &[ONCE, REJECT],
        (false, false) => &[REJECT],
    };
    Some(
        card.child(
            row()
                .gap(8.0)
                .flex_wrap()
                .children(current.then(|| {
                    btn(None, t("Save skill"), Look::Primary, true, k)
                        .key(format!("skill-save-{id}-{number}"))
                        .on_press(move |s: &mut App| {
                            super::bot_view::change(s, |fleet, db| {
                                fleet.approve_skill(db, bot, id, number)
                            });
                        })
                }))
                .child(
                    btn(None, t("Edit"), Look::Outline, true, k)
                        .key(format!("skill-edit-{id}-{number}"))
                        .on_press(move |s: &mut App| start_edit(s, id, number, &edited)),
                )
                .children(ways.iter().map(|way| {
                    btn(None, t(way.0), Look::Ghost, true, k)
                        .key(format!("{}-{id}-{number}", way.1))
                        .on_press(move |s: &mut App| drop(s, id, number, *way))
                })),
        )
        // The chat shows it above the conversation.
        .children(problem(s, k).filter(|_| !chat)),
    )
}

/// Shown where a bot has skills but no model to follow them.
pub(super) const NO_MODEL: &str = "Skills guide the AI. Connect one in Settings to use them.";

/// Tests the draft on this conversation's own requests, without a model or any write.
fn trial(s: &App, skill: &Skill, body: &Procedure) -> String {
    let mut draft = skill.clone();
    draft.paused = false;
    draft.active = Some(1);
    draft.versions = vec![crate::bots::Version {
        number: 1,
        body: body.clone(),
        origin: Origin::default(),
        approved: true,
        base: None,
        at: 0,
    }];
    let draft = [draft];
    let hit = s.chat.thread.iter().find(|(mine, words)| {
        *mine && matches!(learn::matching(&draft, words), Match::One(_))
    });
    match hit {
        Some((_, words)) => {
            let words: String = words.lines().next().unwrap_or("").chars().take(80).collect();
            format!("{} “{words}”", t("Would run for:"))
        }
        None => t("No request in this chat would start it. Check when to use it.").to_owned(),
    }
}

fn form(s: &App, edit: &Edit, card: El, k: &Kit) -> El {
    let mut card = card.child(line(t("Name"), true, k)).child(
        TextInput::new(&edit.name)
            .width(None)
            .on_edit(|s: &mut App| &mut s.chat.learn.edit.as_mut().unwrap().name)
            .build(k)
            .key("skill-name"),
    );
    for (at, title) in FIELDS.iter().enumerate() {
        card = card.child(line(t(title), true, k)).child(
            TextArea::new(&edit.lists[at])
                .width(None)
                .auto_grow(1, 120)
                .placeholder(t("One per line"))
                .on_edit(move |s: &mut App| {
                    &mut s.chat.learn.edit.as_mut().unwrap().lists[at]
                })
                .build(k)
                .key(format!("skill-field-{at}")),
        );
    }
    card.children(problem(s, k)).child(
        row()
            .gap(8.0)
            .child(
                btn(None, t(if edit.of.is_some() { "Update draft" } else { "Save draft" }), Look::Primary, true, k)
                    .key("skill-update")
                    .on_press(save_edit),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, true, k)
                    .key("skill-cancel")
                    .on_press(|s: &mut App| {
                        s.chat.learn.edit = None;
                        s.bot_ui.error = None;
                    }),
            ),
    )
}

#[cfg(test)]
#[path = "bot_learn_tests.rs"]
pub(super) mod tests;

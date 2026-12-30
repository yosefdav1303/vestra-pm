//! Carries out what the user told the bot to do. The model only names the work; Vestra does it,
//! and the list under the answer says what really happened. Deleting waits for a press.

use super::assistant_side as memory;
use super::bot_requests as asks;
use super::bot_view::{self, allows, scope};
use super::parts::{Look, btn, face};
use crate::bots::orders::{Change, Item, Order, Pick, Routine, Task};
use crate::bots::routine::{Ask, When};
use crate::bots::{Builtin, Job, day_words, hunt_words};
use crate::i18n::{speaking, spoken, t};
use crate::ui;
use crate::{App, Page};
use chrono::{Local, TimeZone, Timelike};
use rune::{El, ScrollSpec, col, icon, row, text};
use rune_kit::Kit;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// One thing the bot did or tried to do.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Deed {
    /// The answer in the thread this belongs to.
    pub turn: usize,
    pub title: String,
    pub kind: Kind,
    pub state: State,
    /// What could not be used, such as a date that does not exist.
    #[serde(default)]
    note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Bot(i64),
    Project(i64),
    /// The task and its subtasks.
    Task(Vec<i64>),
    Note(i64),
    Change(i64, Box<Before>),
    Delete(What),
    Reminder(i64),
    /// The routine, and how it was before a change.
    Routine(i64, Option<Box<serde_json::Value>>),
    /// A routine like this was there before the message.
    Held(i64),
    /// A canvas made from a drawing of the chat: the answer it stood in, and which one of it.
    Canvas(i64, usize, usize),
    Fact(memory::Fact),
    Forgot(memory::Fact),
    /// A way of working, with the version in force before and after.
    Skill { id: i64, was: Option<i64>, now: Option<i64> },
    /// A model proposal, never executed until the exact card is pressed.
    Proposed(Box<Order>, Option<i64>, Option<i64>, Option<i64>),
    ExcelCopy(String),
    PresentationCopy(String),
    ChartDocumentCopy { path: String, source: String, source_sha256: String, chart_sha256: String, review_sha256: String, output_sha256: String },
    Calculation,
    /// A coordinator document is only a draft until its own review card is pressed.
    DocumentDraft(Box<DocumentDraft>),
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocumentDraft {
    title: String,
    body: String,
    project: Option<i64>,
    project_name: Option<String>,
    scope: Option<i64>,
    #[serde(default)]
    receipt: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    Task(i64),
    Note(i64),
    Project(i64, String),
    Routine(i64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum State {
    Done,
    /// Waits until the user confirms it.
    Waiting,
    Kept,
    Undone,
    Failed(String),
}

/// The fields a change touched, as they were. The user may have edited the rest since.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    title: Option<String>,
    about: Option<String>,
    status: Option<(String, Option<i64>)>,
    priority: Option<String>,
    due: Option<(Option<i64>, Option<i64>, Option<i64>)>,
    project: Option<(Option<i64>, Option<i64>)>,
    /// The next task of a repeating one, made when this one was finished.
    next: Option<i64>,
}

type Made = Result<(String, Kind, Option<String>), String>;

/// Names the orders may use, with the projects this reply adds on the way.
struct Names {
    projects: Vec<(i64, String)>,
    picked: Option<i64>,
    scope: Option<i64>,
}

impl Names {
    /// The project an order names. The words are given back when there is none like it.
    fn project(&self, said: Option<&str>) -> Result<Option<i64>, String> {
        if let Some(id) = self.scope {
            return Ok(Some(id));
        }
        let Some(said) = said else {
            return Ok(self.picked);
        };
        let wanted = said.trim().to_lowercase();
        let same = |name: &str| name.trim().to_lowercase() == wanted;
        if let Some((id, _)) = self.projects.iter().find(|(_, name)| same(name)) {
            return Ok(Some(*id));
        }
        let near: Vec<_> = self
            .projects
            .iter()
            .filter(|(_, name)| {
                let name = name.trim().to_lowercase();
                name.contains(&wanted) || wanted.contains(&name)
            })
            .collect();
        match near[..] {
            [(id, _)] => Ok(Some(*id)),
            _ => Err(t("There is no project called “{0}”.").replace("{0}", said)),
        }
    }
}

fn fail(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Records a directly saved reminder under a chat turn so the user gets the same Undo button.
pub(super) fn record_reminder(s: &mut App, turn: usize, title: String, id: i64) {
    record(s, turn, title, Kind::Reminder(id));
}

/// Records something Vestra made without the model, with the same line and Undo as the rest.
pub(super) fn record(s: &mut App, turn: usize, title: String, kind: Kind) {
    s.chat.deeds.push(Deed { turn, title, kind, state: State::Done, note: None });
    super::assistant::save_chats(s);
}

/// Says under an answer what the bot learned from it, with the same Undo as everything else.
pub(super) fn record_skill(s: &mut App, turn: usize, title: String, kind: Kind, note: Option<String>) {
    s.chat.deeds.push(Deed { turn, title, kind, state: State::Done, note });
}


/// Host authorization is based on the current typed request, never a model's claim, a file
/// name, attachment text, earlier reply or a queued "yes". Only literal simple task creation
/// can be automatic; other recognized write requests preview each complete model order.
fn write_requests(typed: &str) -> Vec<String> {
    let excel=super::assistant_excel::wants_edit(typed,true);
    let words: Vec<String> = typed.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    // Conservative: a negated or advice-only request cannot authorize workspace writes.
    if typed.contains('?') || words.iter().any(|w| matches!(w.as_str(),
        "jangan" | "tanpa" | "tidak" | "nggak" | "ngga" | "gak" | "not" | "never" | "without" | "dont" | "don" | "no" |
        "saran" | "rekomendasi" | "recommend" | "recommendation" | "advice" | "advisory" | "triase" | "triage" |
        "jelaskan" | "explain" | "contoh" | "example" | "fictional" | "fiktif" | "simulasi" | "simulation" | "hanya" | "only")) {
        return if excel {vec!["excel".to_owned()]}else{Vec::new()};
    }
    // A leading /skill name only calls a skill. Its words never ask for a workspace change.
    // The placeholder keeps the words right after it from starting a leading action.
    let trimmed = typed.trim_start();
    let without_skill;
    let clauses = if trimmed.starts_with('/') {
        let end = trimmed.find(|c: char| c.is_whitespace() || c == ',' || c == ';').unwrap_or(trimmed.len());
        without_skill = format!("skill{}", &trimmed[end..]);
        without_skill.as_str()
    } else {
        typed
    };
    // Only explicit, leading action clauses count; a noun buried in an explanation does not.
    let mut intents: Vec<String> = clauses.split([',', ';', '\n']).flat_map(|clause| {
        let words: Vec<String> = clause.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        words.split(|w| matches!(w.as_str(), "dan" | "sama" | "terus" | "lalu" | "kemudian" | "and" | "then")).filter_map(write_clause).collect::<Vec<_>>()
    }).collect();
    if excel {
        intents.push("excel".to_owned());
    }
    if super::bot_pptx::presentation_output(typed){intents.push("pptx".to_owned());}
    if super::bot_pptx::chart_word_output(typed){intents.push("docx-chart".to_owned());}
    intents
}

fn write_clause(words: &[String]) -> Option<String> {
    let mut words = words.iter().map(String::as_str).skip_while(|w| matches!(*w, "tolong" | "please" | "bro" | "vestra" | "mohon"));
    let verb = words.next()?;
    if matches!(verb, "ingat" | "remember") { return Some("remember".into()); }
    if matches!(verb, "lupakan" | "forget") { return Some("forget".into()); }
    if matches!(verb, "reminder" | "pengingat" | "remind" | "ingetin" | "ingatkan") {
        return Some(if words.any(|w| matches!(w, "tiap" | "setiap" | "every" | "daily" | "weekly" | "harian" | "mingguan")) { "routine" } else { "remind" }.into());
    }
    let action = match verb {
        "buat" | "buatkan" | "bikin" | "buatin" | "bikinkan" | "create" | "make" | "add" | "tambah" | "tambahkan" | "tambahin" | "simpan" | "save" | "catat" => "create",
        "ubah" | "update" | "change" | "edit" | "pindah" | "pindahkan" | "pindahin" | "move" | "mark" | "tandai" | "set" => "change",
        "hapus" | "delete" | "remove" | "arsipkan" | "archive" => "delete",
        "jadwalkan" | "schedule" | "pause" | "jeda" => "routine",
        _ => return None,
    };
    let item = words.find(|w| !matches!(*w, "a" | "an" | "the" | "satu" | "baru" | "new" | "di" | "ke" | "jadi" | "sebagai" | "as" | "in" | "into"));
    let kind = match item {
        Some("task" | "tasks" | "tugas" | "todo") => "task",
        Some("note" | "notes" | "catatan") => "note",
        Some("project" | "proyek" | "projek" | "projects") => "project",
        Some("bot") => "bot",
        Some("routine" | "rutin" | "rutinitas" | "routines") => "routine",
        Some("reminder" | "pengingat") => "remind",
        Some("canvas" | "diagram" | "flowchart" | "design" | "desain") => "diagram",
        // Obscure wording never implies consent to an arbitrary workspace change.
        _ => return None,
    };
    Some(match action {
        "create" => kind.to_owned(),
        "routine" if kind == "routine" || kind == "remind" => kind.to_owned(),
        "change" | "delete" => format!("{action}:{kind}"),
        _ => return None,
    })
}

fn order_kind(order: &Order) -> Option<&'static str> {
    Some(match order {
        Order::Bot { .. } => "bot",
        Order::Project { .. } => "project",
        Order::Task(_) => "task",
        Order::Note { .. } => "note",
        Order::Change { .. } => "change:task",
        Order::Delete { what, .. } => match what {
            Item::Task => "delete:task", Item::Note => "delete:note",
            Item::Project => "delete:project", Item::Routine => "delete:routine",
        },
        Order::Remind { .. } => "remind",
        Order::Routine(ask) if ask.id.is_none() => "routine",
        Order::Routine(_) => "change:routine",
        Order::Remember(_) => "remember",
        Order::Forget(_) => "forget",
        Order::EditExcel { .. } => "excel",
        Order::ExportPptx { .. } => "pptx",
        Order::ExportDocxChart { .. } => "docx-chart",
        _ => return None,
    })
}

pub(super) fn can_draw(typed: Option<&str>) -> bool {
    typed.is_some_and(|words| write_requests(words).iter().any(|intent| intent == "diagram"))
}

fn literal_task(typed: &str, order: &Order) -> bool {
    let Order::Task(task) = order else { return false };
    // No inferred fields, targets, due dates, or subtasks are covered by this narrow exception.
    if task.project.is_some() || task.sprint.is_some() || task.due.is_some() || task.repeat.is_some()
        || task.odd.is_some() || !task.about.is_empty() || !task.parts.is_empty()
        || task.priority.as_deref().is_some_and(|w| w != "medium")
        || task.status.as_deref().is_some_and(|w| w != "todo") { return false; }
    let lower = typed.trim().to_lowercase();
    let typed = ["buat task ", "buatkan task ", "bikin task ", "create task ", "create a task ", "add task "]
        .iter().find_map(|p| lower.strip_prefix(p));
    typed.is_some_and(|w| w.trim_matches([' ', ':', '"']).eq_ignore_ascii_case(task.title.trim()))
}


fn proposal_destination(s: &App, order: &Order) -> Result<Option<i64>, String> {
    let named = match order {
        Order::Task(task) => task.project.as_deref(),
        Order::Note { project, .. } | Order::Remind { project, .. } => project.as_deref(),
        Order::Change { to, .. } => to.project.as_deref(),
        Order::Routine(ask) => ask.project.as_deref(),
        _ => None,
    };
    if let Some(limit) = scope(s) { return Ok(Some(limit)); }
    let Some(named) = named else { return Ok(memory::project(s)); };
    let mut matches = s.store.projects.iter().filter(|p| p.status != "archived" && p.name.trim().eq_ignore_ascii_case(named.trim()));
    let Some(project) = matches.next() else { return Err(t("The proposed destination does not match an existing project exactly.").to_owned()); };
    if matches.next().is_some() { return Err(t("The proposed destination matches more than one project.").to_owned()); }
    Ok(Some(project.id))
}

/// Resolve an existing item to its stable ID before displaying a proposal. No fuzzy selection
/// happens after confirmation. Memory deletion is not yet a safely previewable action.
fn freeze_order(s: &App, order: &mut Order) -> Result<String, String> {
    match order {
        Order::Change { task, .. } => {
            let db = s.store.reader().ok_or_else(|| t("Workspace is unavailable.").to_owned())?;
            let names = Names { projects: Vec::new(), picked: None, scope: scope(s) };
            let found = find_task(db, &names, task)?;
            *task = Pick::Id(found.id);
            Ok(format!("{} (#{})", found.title, found.id))
        }
        Order::Delete { what, pick } => {
            let (title, item) = doomed(s, *what, pick)?;
            let id = match item { What::Task(id) | What::Note(id) | What::Project(id, _) | What::Routine(id) => id };
            *pick = Pick::Id(id);
            Ok(format!("{title} (#{id})"))
        }
        Order::Routine(ask) if ask.id.is_some() => {
            let id = ask.id.unwrap();
            let job = s.bot_ui.fleet.jobs.iter().find(|job| job.id == id && job.bot == s.bot_ui.active)
                .ok_or_else(|| t("No routine matches this. Open My work to see them all.").to_owned())?;
            Ok(format!("{} (#{id})", job.short()))
        }
        Order::Forget(_) => Err(t("Open the bot's remembered facts to choose exactly what to remove.").to_owned()),
        _ => Ok(order.title()),
    }
}


fn literal_memory(typed: &str, order: &Order) -> bool {
    // This is the existing deterministic extraction of a fact the user explicitly dictates,
    // not an inferred model memory. It never authorizes an extra or reformulated fact.
    matches!(order, Order::Remember(words) if memory::stated(typed).iter().any(|fact| fact == words))
}

fn order_ability(order: &Order) -> Option<Builtin> {
    match order {
        Order::Task(_) | Order::Note { .. } | Order::Project { .. } | Order::Change { .. }
        | Order::Delete { what: Item::Task | Item::Note | Item::Project, .. }
        | Order::EditExcel { .. } | Order::ExportPptx { .. } | Order::ExportDocxChart { .. } => Some(Builtin::Workspace),
        Order::Routine(_) | Order::Remind { .. } | Order::Delete { what: Item::Routine, .. } => Some(Builtin::Schedules),
        _ => None,
    }
}

/// Receives model orders at the native reply boundary. This does not trust the provider to
/// classify intent and applies equally to structured and fallback-parsed response formats.
pub(super) fn model_orders(s: &mut App, turn: usize, orders: Vec<Order>, typed: Option<&str>, attachments: bool) {
    let intents = typed.map(write_requests).unwrap_or_default();
    let writes = orders.iter().filter(|order| order_kind(order).is_some()).count();
    let mut ready = Vec::new();
    let mut held = false;
    let mut denied = false;
    for mut order in orders {
        if matches!(&order, Order::ReviewNote { .. }) {
            if typed.is_some_and(|words| super::bot_turn::document_review_request(s, words).is_some() || super::bot_turn::short_document_delegation(words)) { ready.push(order); }
            else { denied = true; s.chat.deeds.push(Deed { turn, title: order.title(), kind: Kind::None, state: State::Failed(t("Not done: this workspace action was not requested in your current message.").to_owned()), note: None }); }
            continue;
        }
        let Some(kind) = order_kind(&order) else {
            ready.push(order);
            continue;
        };
        let title = order.title();
        if let Some(ability) = order_ability(&order).filter(|ability| !allows(s, *ability)) {
            denied = true;
            s.chat.deeds.push(Deed { turn, title, kind: Kind::None, state: State::Failed(asks::off_words(ability)), note: None });
            continue;
        }
        if !intents.iter().any(|intent| intent == kind) {
            denied = true;
            s.chat.deeds.push(Deed { turn, title, kind: Kind::None, state: State::Failed(t("Not done: this workspace action was not requested in your current message.").to_owned()), note: None });
        } else if writes == 1 && !attachments && (typed.is_some_and(|words| literal_task(words, &order) || literal_memory(words, &order))
            // Preserve the existing, non-executing review card for one explicitly requested new routine.
            || matches!(&order, Order::Routine(ask) if ask.id.is_none() && !ask.run && ask.on != Some(false))) {
            ready.push(order);
        } else {
            let picked = memory::project(s);
            let scope = scope(s);
            match freeze_order(s, &mut order).and_then(|title| proposal_destination(s, &order).map(|destination| (title, destination))) {
                Ok((title, destination)) => {
                    held = true;
                    s.chat.deeds.push(Deed { turn, title, kind: Kind::Proposed(Box::new(order), picked, scope, destination), state: State::Waiting, note: None });
                }
                Err(error) => {
                    denied = true;
                    s.chat.deeds.push(Deed { turn, title, kind: Kind::None, state: State::Failed(error), note: None });
                }
            }
        }
    }
    run(s, turn, ready);
    if held || denied {
        let notice = if held {
            t("Workspace proposals below have not been executed. Only approve the specific action you want.")
        } else {
            t("Vestra did not perform the blocked workspace actions below.")
        };
        if let Some((false, text)) = s.chat.thread.get_mut(turn) {
            text.push_str("\n\n");
            text.push_str(notice);
        }
    }
}

pub(super) fn proposal_waits(s: &App, turn: usize) -> bool {
    s.chat.deeds.iter().any(|deed| deed.turn == turn && deed.state == State::Waiting && matches!(deed.kind, Kind::Proposed(..)))
}

/// A direct click on one proposal in the open conversation is the only approval route.
/// Claim it in saved history before doing anything. It cannot be triggered by a later model,
/// typed yes, a queued message, or automatic replay, and is not reusable.
pub(super) fn proposal_decision(s: &mut App, turn: usize, at: usize, chat: Option<i64>, bot: i64, expected: &Kind, yes: bool) {
    if s.chat.busy() || s.chat.history_locked || s.chat.current != chat || s.bot_ui.active != bot { return; }
    let Some(index) = s.chat.deeds.iter().enumerate().filter(|(_, deed)| deed.turn == turn).nth(at).map(|(i, _)| i) else { return; };
    let deed = &s.chat.deeds[index];
    // A stale UI callback must not authorize another order that now occupies the same row.
    if &deed.kind != expected { return; }
    let Kind::Proposed(order, picked, limit, destination) = &deed.kind else { return; };
    if deed.state != State::Waiting { return; }
    let order = order.as_ref().clone();
    if yes && order_ability(&order).is_some_and(|ability| !allows(s, ability)) {
        s.chat.deeds[index].state = State::Failed(t("This ability was turned off. Nothing was executed.").to_owned());
        super::assistant::save_chats(s);
        return;
    }
    if yes && (*picked != memory::project(s) || *limit != scope(s) || proposal_destination(s, &order).ok() != Some(*destination)) {
        s.chat.deeds[index].state = State::Failed(t("Workspace destination changed. Request this action again.").to_owned());
        super::assistant::save_chats(s);
        return;
    }
    s.chat.deeds[index].state = State::Kept;
    s.chat.deeds[index].note = Some(if yes { t("Approval used; see the resulting action below.") } else { t("Cancelled. Nothing was changed.") }.to_owned());
    super::assistant::save_chats(s);
    // This existing runner still applies workspace scope, feature flags and delete/routine
    // confirmation. Do not ask the model again after approving a concrete proposal.
    if yes && super::assistant::proposal_claim_saved(s, index) { run(s, turn, vec![order]); super::assistant::save_chats(s); }
    else if yes {
        s.chat.deeds[index].state = State::Failed(t("Approval could not be safely saved. Nothing was executed.").to_owned());
        super::assistant::save_chats(s);
    }
}

/// Resolve the model's requested project exactly. No fuzzy project, default project, or
/// fallback to Inbox is allowed for a project-bound document proposal.
fn draft_destination(s: &App, name: Option<&str>, requires_project: bool) -> Result<(Option<i64>, Option<String>), String> {
    let limit = scope(s);
    if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
        let mut found = s.store.projects.iter().filter(|p| p.status != "archived" && p.name.trim().eq_ignore_ascii_case(name.trim()));
        let Some(project) = found.next() else { return Err(t("The requested project was not found exactly. No document was saved; name the project again.").to_owned()); };
        if found.next().is_some() || limit.is_some_and(|id| id != project.id) {
            return Err(t("The requested project is ambiguous or outside this bot's project. Nothing was saved.").to_owned());
        }
        return Ok((Some(project.id), Some(project.name.clone())));
    }
    if let Some(id) = limit {
        let project = s.store.projects.iter().find(|p| p.id == id && p.status != "archived")
            .ok_or_else(|| t("This bot's project is unavailable. Nothing was saved.").to_owned())?;
        return Ok((Some(id), Some(project.name.clone())));
    }
    if requires_project { return Err(t("The draft did not name a project. Nothing was saved; specify the exact project.").to_owned()); }
    Ok((None, None))
}

fn offer_document(s: &mut App, turn: usize, title: String, body: String, project: Option<String>, requires_project: bool) {
    let result = if title.trim().is_empty() || body.trim().is_empty() {
        Err(t("The model did not return the complete document body. Nothing was saved. Request the full draft.").to_owned())
    } else if !allows(s, Builtin::Workspace) {
        Err(asks::off_words(Builtin::Workspace))
    } else {
        draft_destination(s, project.as_deref(), requires_project)
    };
    let (project_id, project_name, state) = match result {
        Ok((id, name)) => (id, name, State::Waiting),
        Err(error) => (None, project, State::Failed(error)),
    };
    let draft = DocumentDraft { title: title.clone(), body, project: project_id, project_name, scope: scope(s), receipt: None };
    s.chat.deeds.push(Deed { turn, title, kind: Kind::DocumentDraft(Box::new(draft)), state, note: None });
}

pub(super) fn document_waits(s: &App, turn: usize) -> bool {
    s.chat.deeds.iter().any(|d| d.turn == turn && d.state == State::Waiting && matches!(d.kind, Kind::DocumentDraft(_)))
}

fn document_status(s: &mut App, turn: usize) {
    let pending = document_waits(s, turn);
    let saved: Vec<_> = s.chat.deeds.iter().filter_map(|deed| match (&deed.kind, &deed.state) {
        (Kind::Note(id), State::Done) if deed.turn == turn => s.store.note(*id).filter(|n| n.deleted_at.is_none()).map(|n| format!("{} ({})", n.title, s.store.project_name(n.project_id).unwrap_or_else(|| t("Notes / Inbox")))),
        _ => None,
    }).collect();
    let message = if pending && saved.is_empty() {
        t("Document draft ready for review. Nothing has been saved. Check the title, exact destination and full content below, then approve or cancel. Content and coverage are not independently verified.").to_owned()
    } else if !saved.is_empty() {
        let titles = saved.join(", ");
        format!("{}: {titles}. {}", t("Saved to Notes"), if pending { t("Other drafts still require approval.") } else { t("This is a draft; content and coverage are not independently verified.") })
    } else {
        t("No document has been confirmed saved. See the draft status below.").to_owned()
    };
    if let Some((false, text)) = s.chat.thread.get_mut(turn) { *text = message; }
}

/// Used by the document export path. A reviewed draft cannot export the host's status words
/// or a falsely successful model summary. Export only the body of an actually saved note.
pub(super) fn reviewed_document(s: &App, turn: usize) -> Option<Result<String, String>> {
    let draft = s.chat.deeds.iter().find_map(|d| match &d.kind {
        Kind::DocumentDraft(draft) if d.turn == turn => Some(draft),
        _ => None,
    })?;
    let saved = draft.receipt.and_then(|id| s.store.note(id)).filter(|note| note.deleted_at.is_none() && note.project_id == draft.project && note.title == draft.title && note.body == draft.body);
    Some(saved.map(|n| format!("# {}\n\n{}", n.title, n.body))
        .ok_or_else(|| t("This draft has not been confirmed saved. Review and approve its card before exporting it.").to_owned()))
}

/// One exact card button opens no model, accepts no typed affirmation, and claims the
/// proposal durably before saving. A restart cannot replay a consumed approval.
pub(super) fn document_decide(s: &mut App, turn: usize, at: usize, chat: Option<i64>, bot: i64, expected: &DocumentDraft, yes: bool) {
    if s.chat.busy() || s.chat.history_locked || s.chat.current != chat || s.bot_ui.active != bot { return; }
    let Some(index) = s.chat.deeds.iter().enumerate().filter(|(_, d)| d.turn == turn).nth(at).map(|(i, _)| i) else { return; };
    let deed = &s.chat.deeds[index];
    let Kind::DocumentDraft(draft) = &deed.kind else { return; };
    if deed.state != State::Waiting || draft.as_ref() != expected { return; }
    let draft = draft.as_ref().clone();
    if !yes {
        s.chat.deeds[index].state = State::Kept;
        s.chat.deeds[index].note = Some(t("Cancelled. No document was saved.").to_owned());
        document_status(s, turn);
        return super::assistant::save_chats(s);
    }
    let available = allows(s, Builtin::Workspace) && draft.scope == scope(s) && match draft.project {
        None => scope(s).is_none(),
        Some(id) => s.store.projects.iter().any(|p| p.id == id && p.status != "archived" && Some(&p.name) == draft.project_name.as_ref()),
    };
    if !available {
        s.chat.deeds[index].state = State::Failed(t("The exact destination or this bot's permissions changed. Nothing was saved. Request the draft again.").to_owned());
        document_status(s, turn);
        return super::assistant::save_chats(s);
    }
    s.chat.deeds[index].state = State::Kept;
    s.chat.deeds[index].note = Some(t("Approval recorded. Saving has not yet been confirmed.").to_owned());
    document_status(s, turn);
    super::assistant::save_chats(s);
    if !super::assistant::document_claim_saved(s, index) {
        s.chat.deeds[index].state = State::Failed(t("Approval could not be saved safely. Nothing was executed.").to_owned());
        document_status(s, turn);
        return super::assistant::save_chats(s);
    }
    // The note and source-linked receipt commit in the same SQLite transaction.
    // Verify the consumed exact approval against current durable history again inside
    // the transaction; a crash can never leave an unlinked successfully saved note.
    let key = super::assistant::bot_key(super::assistant::CHATS, bot);
    let expected_claim = serde_json::to_value(&s.chat.deeds[index]).ok();
    let mut completed = s.chat.deeds[index].clone();
    let saved_note = t("Approved and saved.").to_owned();
    let made = s.store.write(|db| {
        let tx = db.transaction().map_err(|e| e.to_string())?;
        let raw = vestra_core::read_setting(&tx, &key)?.ok_or("Missing saved document approval")?;
        let mut value: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let held = value["chats"].as_array_mut().and_then(|chats| chats.iter_mut().find(|held| held["id"].as_i64() == chat)).ok_or("Missing source chat")?;
        let deeds = held["deeds"].as_array_mut().ok_or("Missing source deeds")?;
        if expected_claim.is_none() || deeds.get(index) != expected_claim.as_ref() { return Err("Document approval changed".into()); }
        if let Some(id) = draft.project {
            let exact = tx.query_row("SELECT name, status FROM projects WHERE id=?1", [id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|e| e.to_string())?;
            if Some(&exact.0) != draft.project_name.as_ref() || exact.1 == "archived" { return Err("Document destination changed".into()); }
        }
        let note = vestra_core::create_note(&tx, draft.title.clone(), "Inbox".to_owned(), String::new(), draft.body.clone(), None, draft.project)?;
        if note.title != draft.title || note.body != draft.body || note.project_id != draft.project { return Err("Saved document differs from approved draft".into()); }
        let Kind::DocumentDraft(ref mut linked) = completed.kind else { return Err("Missing document draft".into()); };
        linked.receipt = Some(note.id);
        completed.note = Some(saved_note.clone());
        let receipt = Deed { turn, title: draft.title.clone(), kind: Kind::Note(note.id), state: State::Done, note: draft.project_name.clone() };
        deeds[index] = serde_json::to_value(&completed).map_err(|e| e.to_string())?;
        deeds.push(serde_json::to_value(&receipt).map_err(|e| e.to_string())?);
        held["turns"][turn][1] = serde_json::Value::String(format!("{}: {} ({}). {}", t("Saved to Notes"), draft.title, draft.project_name.as_deref().unwrap_or_else(|| t("Notes / Inbox")), t("This is a draft; content and coverage are not independently verified.")));
        vestra_core::write_setting(&tx, &key, &value.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(receipt)
    });
    match made {
        Some(receipt) => {
            s.chat.deeds[index] = completed;
            s.chat.deeds.push(receipt);
        }
        None => {
            s.chat.deeds[index].state = State::Failed(t("Saving could not be confirmed. Check Notes before requesting another copy.").to_owned());
        }
    }
    document_status(s, turn);
    super::assistant::save_chats(s);
}

/// Does everything the model listed for this answer.
pub(super) fn run(s: &mut App, turn: usize, orders: Vec<Order>) {
    let document = orders.iter().any(|order| matches!(order, Order::ReviewNote { .. }));
    // A project comes first, because tasks of the same reply may belong to it.
    let (mut first, rest): (Vec<_>, Vec<_>) =
        orders.into_iter().partition(|order| matches!(order, Order::Project { .. } | Order::Bot { .. }));
    first.extend(rest);
    let mut names = Names {
        // No page shows an archived project, so nothing new goes into one and its name is free.
        projects: s.store.projects.iter().filter(|p| p.status != "archived").map(|p| (p.id, p.name.clone())).collect(),
        picked: memory::project(s),
        scope: scope(s),
    };
    let closed = |id: &i64| s.store.projects.iter().any(|p| p.id == *id && p.status == "archived");
    names.picked = names.picked.filter(|id| !closed(id));
    let shut = names.scope.is_some_and(|id| closed(&id));
    let request = asked(s, turn);
    // One new routine waits on a card. Several of them at once keep the list with its Undo.
    let fresh = |order: &Order| matches!(order, Order::Routine(ask) if ask.id.is_none() || ask.on.is_none() && !ask.run);
    let alone = first.iter().filter(|order| fresh(order)).count() == 1;
    for order in first {
        let title = order.title();
        let made = match order {
            Order::Search(_) | Order::Look(_) | Order::Hand { .. } => continue,
            Order::Calculated { title,details } => Ok((title,Kind::Calculation,Some(details))),
            Order::ReviewNote { title, body, project, requires_project } => {
                // One document proposal per coordinator response. Do not silently create a second copy.
                if s.chat.deeds.iter().any(|d| d.turn == turn && matches!(d.kind, Kind::DocumentDraft(_))) {
                    Err(t("A document draft is already awaiting review in this response. No second document was offered.").to_owned())
                } else { offer_document(s, turn, title, body, project, requires_project); continue; }
            },
            Order::Barred(_) => {
                Err(t("Not done, because it came from a page Vestra read. Ask for it in a new message.").to_owned())
            }
            Order::Unread(_) => Err(t("One part of the answer could not be read, so it was not done.").to_owned()),
            Order::Bot { name, job } => {
                let project = names.scope;
                match bot_view::identity_floor(s) {
                    Ok(floor) => bot_view::change(s, |f, db| f.add_scoped_with_floor(db, name.clone(), job, project, floor))
                        .map(|id| (name, Kind::Bot(id), None))
                        .ok_or_else(|| s.bot_ui.error.take().unwrap_or_default()),
                    Err(error) => Err(error),
                }
            }
            Order::Routine(ask) => match routine(s, &names, ask, &request, alone) {
                Ok(Planned::Made(title, kind, note)) => Ok((title, kind, note)),
                Ok(Planned::Asks(job, note)) => {
                    asks::offer(s, turn, *job, note);
                    continue;
                }
                Err(error) => Err(error),
            },
            Order::Remind { title, at, project } => remind(s, &names, title, at, project.as_deref()),
            Order::Remember(words) => match memory::keep(s, &words) {
                Ok(Some(fact)) => Ok((words, Kind::Fact(fact), None)),
                Ok(None) => continue,
                Err(error) => Err(error),
            },
            Order::Forget(words) => match memory::drop_like(s, &words) {
                Some(fact) => Ok((fact.words.clone(), Kind::Forgot(fact), None)),
                None => super::bot_learn::drop_like(s, &words)
                    .map(|(name, kind)| (name, kind, None))
                    .ok_or_else(|| t("Nothing like this is remembered.").to_owned()),
            },
            Order::Delete { what, pick } => doomed(s, what, &pick).map(|(title, what)| (title, Kind::Delete(what), None)),
            order @ Order::ExportPptx { .. } => {
                if !allows(s, Builtin::Workspace) {Err(asks::off_words(Builtin::Workspace))}
                else if shut {Err(t("The project of this bot is archived. Restore it in Archive & Trash first.").to_owned())}
                else if let Some(root)=s.store.root.as_deref(){
                    super::bot_pptx::accept_order(root,&order).map(|output|(title.clone(),Kind::PresentationCopy(output.display().to_string()),Some(output.display().to_string())))
                }else{Err("Workspace unavailable; no presentation saved.".into())}
            }
            order @ Order::ExportDocxChart { .. } => {
                if !allows(s, Builtin::Workspace) { Err(asks::off_words(Builtin::Workspace)) }
                else if shut { Err(t("The project of this bot is archived. Restore it in Archive & Trash first.").to_owned()) }
                else if let Some(root) = s.store.root.as_deref() {
                    let Order::ExportDocxChart { source, source_sha256, chart_sha256, review_sha256, .. } = &order else { unreachable!() };
                    super::bot_pptx::accept_docx_order(root, &order).map(|(output, output_sha256)| {
                        let path = output.display().to_string();
                        (title.clone(), Kind::ChartDocumentCopy { path: path.clone(), source: source.clone(), source_sha256: source_sha256.clone(), chart_sha256: chart_sha256.clone(), review_sha256: review_sha256.clone(), output_sha256 }, Some(path))
                    })
                } else { Err("Workspace unavailable; no Word chart saved.".into()) }
            }
            Order::EditExcel { source, plan_json, source_sha256, review_sha256, .. } => {
                if !allows(s, Builtin::Workspace) {
                    Err(asks::off_words(Builtin::Workspace))
                } else if shut {
                    Err(t("The project of this bot is archived. Restore it in Archive & Trash first.").to_owned())
                } else {
                    super::assistant_excel::accept_order(&source, &plan_json, &source_sha256, &review_sha256)
                        .map(|output| (title.clone(), Kind::ExcelCopy(output.display().to_string()), Some(output.display().to_string())))
                }
            }
            order => {
                if !allows(s, Builtin::Workspace) {
                    Err(asks::off_words(Builtin::Workspace))
                } else if shut {
                    Err(t("The project of this bot is archived. Restore it in Archive & Trash first.").to_owned())
                } else {
                    let names = &mut names;
                    s.store
                        .write(|db| Ok(work(db, names, order)))
                        .unwrap_or_else(|| Err(t("Not saved").to_owned()))
                }
            }
        };
        s.chat.deeds.push(match made {
            Ok((title, kind, note)) => {
                let state = if matches!(kind, Kind::Delete(_)) { State::Waiting } else { State::Done };
                Deed { turn, title, kind, state, note }
            }
            Err(error) => Deed { turn, title, kind: Kind::None, state: State::Failed(t(&error).to_owned()), note: None },
        });
    }
    if document { document_status(s, turn); }
}

/// The user's message this answer belongs to.
fn asked(s: &App, turn: usize) -> String {
    let before = &s.chat.thread[..turn.min(s.chat.thread.len())];
    before.iter().rev().find(|(user, _)| *user).map(|(_, words)| words.clone()).unwrap_or_default()
}

/// Projects, tasks and notes, written one after the other on one connection.
fn work(db: &mut Connection, names: &mut Names, order: Order) -> Made {
    match order {
        Order::Project { name, about } => {
            if names.scope.is_some() {
                return Err(t("This bot only works in its own project.").to_owned());
            }
            let same = |held: &(i64, String)| held.1.trim().eq_ignore_ascii_case(name.trim());
            if names.projects.iter().any(same) {
                return Err(t("A project with this name already exists.").to_owned());
            }
            let project = vestra_core::create_project(db, name, about, None)?;
            names.projects.push((project.id, project.name.clone()));
            Ok((project.name, Kind::Project(project.id), None))
        }
        Order::Task(task) => create(db, names, task),
        Order::Note { title, body, project } => {
            let (project, note) = home(names, project.as_deref());
            let made = vestra_core::create_note(db, title, "Inbox".into(), String::new(), body, None, project)?;
            Ok((made.title, Kind::Note(made.id), note))
        }
        Order::Change { task, to } => {
            let task = find_task(db, names, &task)?;
            change(db, names, &task, to)
        }
        _ => Err(t("Not saved").to_owned()),
    }
}

/// Where new work goes, and what to say when the named project does not exist.
fn home(names: &Names, said: Option<&str>) -> (Option<i64>, Option<String>) {
    match names.project(said) {
        Ok(project) => (project, None),
        Err(note) => (None, Some(note)),
    }
}

fn odd_date(odd: Option<&String>) -> Option<String> {
    odd.map(|words| t("“{0}” is not a real date, so none was set.").replace("{0}", words))
}

fn joined(notes: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let notes: Vec<_> = notes.into_iter().flatten().collect();
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn sprint(db: &Connection, project: Option<i64>, said: &str) -> Result<i64, String> {
    let wanted = said.trim().to_lowercase();
    let all = vestra_core::list_sprints(db)?;
    let mut fits = all.iter().filter(|sprint| project.is_none() || sprint.project_id == project);
    let running = ["active", "current", "aktif", "sekarang"].contains(&wanted.as_str());
    let found = fits.find(|sprint| {
        if running { sprint.status == "active" } else { sprint.name.trim().to_lowercase() == wanted }
    });
    found.map(|sprint| sprint.id).ok_or_else(|| t("There is no sprint called “{0}”.").replace("{0}", said))
}

fn create(db: &mut Connection, names: &Names, ask: Task) -> Made {
    let (project, missing) = home(names, ask.project.as_deref());
    let (sprint, lost) = match ask.sprint.as_deref().map(|said| sprint(db, project, said)) {
        Some(Ok(id)) => (Some(id), None),
        Some(Err(note)) => (None, Some(note)),
        None => (None, None),
    };
    let priority = ask.priority.unwrap_or_else(|| "medium".into());
    let task = vestra_core::create_task(db, ask.title, ask.about, priority, project, sprint)?;
    if ask.due.is_some() {
        super::assistant_act::reschedule(db, &task, ask.due, None, None)?;
    }
    if let Some(repeat) = ask.repeat {
        vestra_core::set_task_recurrence(db, task.id, repeat)?;
    }
    super::assistant_act::move_to(db, task.id, ask.status.as_deref().unwrap_or("todo"))?;
    let mut ids = vec![task.id];
    for part in ask.parts {
        ids.push(vestra_core::create_subtask(db, task.id, part)?.id);
    }
    Ok((task.title, Kind::Task(ids), joined([missing, lost, odd_date(ask.odd.as_ref())])))
}

/// The one task a number or a title means. A finished task is found by its number only.
fn find_task(db: &Connection, names: &Names, pick: &Pick) -> Result<vestra_core::Task, String> {
    let ours = |task: &vestra_core::Task| names.scope.is_none_or(|id| task.project_id == Some(id));
    let none = || t("No task matches “{0}”.");
    match pick {
        Pick::Id(id) => vestra_core::get_task(db, *id)
            .ok()
            .filter(|task| task.deleted_at.is_none() && ours(task))
            .ok_or_else(|| none().replace("{0}", &format!("#{id}"))),
        Pick::Named(name) => {
            let wanted = name.trim().to_lowercase();
            let mut all = vestra_core::list_tasks(db)?;
            all.retain(|task| ours(task) && task.title.to_lowercase().contains(&wanted));
            if all.iter().any(|task| task.title.trim().to_lowercase() == wanted) {
                all.retain(|task| task.title.trim().to_lowercase() == wanted);
            }
            if all.iter().any(|task| !matches!(task.status.as_str(), "done" | "cancelled")) {
                all.retain(|task| !matches!(task.status.as_str(), "done" | "cancelled"));
            }
            match all.len() {
                1 => Ok(all.remove(0)),
                0 => Err(none().replace("{0}", name)),
                n => Err(t("{0} tasks match “{1}”. Say which one.")
                    .replace("{0}", &n.to_string())
                    .replace("{1}", name)),
            }
        }
    }
}

fn change(db: &mut Connection, names: &Names, task: &vestra_core::Task, to: Change) -> Made {
    let newest = |db: &Connection| -> Result<i64, String> {
        db.query_row("SELECT coalesce(max(id),0) FROM tasks", [], |r| r.get(0)).map_err(fail)
    };
    let (project, missing) = match to.project.as_deref() {
        Some(said) => home(names, Some(said)),
        None => (task.project_id, None),
    };
    let project = if missing.is_some() { task.project_id } else { project };
    let moved = project != task.project_id;
    let mut before = Before {
        title: to.title.as_ref().map(|_| task.title.clone()),
        about: to.about.as_ref().map(|_| task.description.clone()),
        priority: to.priority.as_ref().map(|_| task.priority.clone()),
        due: to.due.map(|_| (task.due_date, task.start_date, task.recurrence_anchor)),
        project: moved.then_some((task.project_id, task.sprint_id)),
        ..Before::default()
    };
    if before != Before::default() {
        vestra_core::update_task(
            db,
            task.id,
            to.title.clone().unwrap_or_else(|| task.title.clone()),
            to.about.unwrap_or_else(|| task.description.clone()),
            to.priority.unwrap_or_else(|| task.priority.clone()),
            task.owner.clone(),
            task.estimate.clone(),
            task.requirement.clone(),
            project,
            // A sprint belongs to the project the task leaves.
            if moved { None } else { task.sprint_id },
            to.due.unwrap_or(task.due_date),
            task.start_date,
            if to.due.is_some() { None } else { task.recurrence_anchor },
        )?;
    }
    if let Some(status) = to.status.filter(|status| *status != task.status) {
        let last = newest(db)?;
        super::assistant_act::move_to(db, task.id, &status)?;
        before.status = Some((task.status.clone(), task.completed_at));
        before.next = Some(newest(db)?).filter(|next| *next > last);
    }
    let note = joined([missing, odd_date(to.odd.as_ref())]);
    if before == Before::default() {
        return Err(note.unwrap_or_else(|| t("Nothing had to change.").to_owned()));
    }
    let title = to.title.unwrap_or_else(|| task.title.clone());
    Ok((title, Kind::Change(task.id, Box::new(before)), note))
}

fn restore(db: &Connection, id: i64, before: &Before) -> Result<(), String> {
    vestra_core::immediate_write(db, |tx| {
        let set = |sql: &str, values: &[&dyn rusqlite::ToSql]| {
            let sql = format!("UPDATE tasks SET {sql},updated_at=unixepoch() WHERE id=?1");
            tx.execute(&sql, values).map(|_| ()).map_err(fail)
        };
        if let Some(title) = &before.title {
            set("title=?2", params![id, title])?;
        }
        if let Some(about) = &before.about {
            set("description=?2", params![id, about])?;
        }
        if let Some((status, done)) = &before.status {
            set("status=?2,completed_at=?3", params![id, status, done])?;
        }
        if let Some(priority) = &before.priority {
            set("priority=?2", params![id, priority])?;
        }
        if let Some((due, start, anchor)) = &before.due {
            set("due_date=?2,start_date=?3,recurrence_anchor=?4", params![id, due, start, anchor])?;
        }
        if let Some((project, sprint)) = &before.project {
            set("project_id=?2,sprint_id=?3", params![id, project, sprint])?;
        }
        before.next.map_or(Ok(()), |next| vestra_core::delete_task(tx, next))
    })
}

fn remind(s: &mut App, names: &Names, title: String, at: Option<i64>, project: Option<&str>) -> Made {
    let Some(at) = at else {
        return Err(t("This reminder needs a day and a time.").to_owned());
    };
    if at <= Local::now().timestamp() {
        return Err(t("That time has already passed.").to_owned());
    }
    let (project, note) = home(names, project);
    let made = super::notch::remind_about(s, title.clone(), at, project);
    made.map(|id| (title, Kind::Reminder(id), note)).ok_or_else(|| t("Not saved").to_owned())
}

/// A routine that is saved, or one that starts or shares more only after the user's yes.
enum Planned {
    Made(String, Kind, Option<String>),
    Asks(Box<Job>, Option<String>),
}

fn routine(s: &mut App, names: &Names, ask: Routine, request: &str, alone: bool) -> Result<Planned, String> {
    if !allows(s, Builtin::Schedules) {
        return Err(asks::off_words(Builtin::Schedules));
    }
    let now = Local::now();
    let bot = s.bot_ui.active;
    let held = match ask.id {
        Some(id) => {
            let found = s.bot_ui.fleet.jobs.iter().find(|job| job.id == id && job.bot == bot).cloned();
            Some(found.ok_or_else(|| t("No routine matches this. Open My work to see them all.").to_owned())?)
        }
        None => None,
    };
    let (project, missing) = match (&ask.project, &held) {
        (None, Some(job)) => (job.project, None),
        (said, _) => home(names, said.as_deref()),
    };
    // Names from the workspace never leave in a search, whatever the model wrote, and an
    // address is only opened when the user typed it.
    let typed = super::bot_turn::typed(s, request);
    let safe = |words: &String| {
        !asks::private(s, words) && super::bot_turn::addresses(words).all(|address| super::assistant_web::stands(address, &typed))
    };
    let (search, private): (Vec<_>, Vec<_>) = if allows(s, Builtin::Web) {
        ask.search.iter().cloned().partition(safe)
    } else {
        (Vec::new(), ask.search.clone())
    };
    let left_out = (!private.is_empty()).then(|| {
        t("Not searched on the web, because it may hold private words: {0}.").replace("{0}", &private.join(", "))
    });
    let title = ask.title.trim();
    let mut what = title.to_owned();
    for topic in ask.topics.iter().filter(|topic| !topic.eq_ignore_ascii_case(title)) {
        what.push_str(&format!("\n- {topic}"));
    }
    let mut job = match &held {
        Some(job) => job.clone(),
        None => {
            let when = ask.when.ok_or_else(|| t("Choose when to run this job.").to_owned())?;
            let made = Ask { what: what.clone(), all: true, ..Ask::default() };
            // A job research is read from the user's own words, so what it keeps apart does not
            // hang on how the model put it.
            let hunt = Some(request).filter(|_| allows(s, Builtin::Web)).and_then(hunt_words::sought);
            let mut job = Job::asking(bot, hunt.unwrap_or(made), when, now)?;
            job.name = job.hunt().and_then(|hunt| hunt_words::title(hunt, request));
            job.keep_zone(request, when, now)?;
            job
        }
    };
    if let Some(when) = ask.when.filter(|_| held.is_some()) {
        job.retime(when, now)?;
    }
    if let Some(old) = job.ask().cloned().filter(|_| held.is_some() || job.hunt().is_none()) {
        let rewritten = held.is_none() || !ask.topics.is_empty();
        job.rewrite(Ask {
            what: if rewritten && !what.is_empty() { what } else { old.what },
            web: if search.is_empty() { old.web.filter(|_| ask.search.is_empty()) } else { Some(search.join("\n")) },
            reads: ask.reads.unwrap_or(old.reads || held.is_none() && search.is_empty()),
            all: old.all,
            hunt: old.hunt,
        });
    }
    if held.is_none() {
        job.request = request.to_owned();
        job.approve(now);
    }
    if let Some(project) = project.and_then(|id| s.store.projects.iter().find(|p| p.id == id)) {
        job.restrict(project);
    }
    if let Some(on) = ask.on {
        job.enabled = on;
    }
    if let Some(same) = s.bot_ui.fleet.identical_job(&job).filter(|_| held.is_none()) {
        return Ok(Planned::Made(same.short(), Kind::Held(same.id), Some(t("This is already in My work.").to_owned())));
    }
    let note = joined([missing, left_out]);
    let wider = held.as_ref().is_some_and(|old| !old.impact(&job, now).shared.is_empty());
    // "Jalankan sekarang" in the same message is a yes of its own.
    if alone && !ask.run && (held.is_none() && job.enabled || wider) {
        return Ok(Planned::Asks(Box::new(job), note));
    }
    let id = bot_view::change(s, |f, db| f.save_job(db, &job))
        .ok_or_else(|| s.bot_ui.error.take().unwrap_or_default())?;
    if ask.run {
        super::bot_routine::request_now(s, id)?;
    }
    let old = held.and_then(|job| serde_json::to_value(job).ok()).map(Box::new);
    Ok(Planned::Made(job.short(), Kind::Routine(id, old), note))
}

/// What would be deleted, checked before the user is asked.
fn doomed(s: &App, what: Item, pick: &Pick) -> Result<(String, What), String> {
    let limit = scope(s);
    let said = match pick {
        Pick::Id(id) => format!("#{id}"),
        Pick::Named(name) => name.clone(),
    };
    let hit = |id: i64, name: &str| match pick {
        Pick::Id(wanted) => *wanted == id,
        Pick::Named(wanted) => name.trim().to_lowercase() == wanted.trim().to_lowercase(),
    };
    let missing = || t("Nothing matches “{0}”, so nothing was deleted.").replace("{0}", &said);
    match what {
        Item::Task => {
            let db = s.store.reader().ok_or_else(missing)?;
            let names = Names { projects: Vec::new(), picked: None, scope: limit };
            find_task(db, &names, pick).map(|task| (task.title, What::Task(task.id)))
        }
        Item::Note => {
            let ours = |note: &&vestra_core::Note| note.deleted_at.is_none() && limit.is_none_or(|id| note.project_id == Some(id));
            let mut found = s.store.notes.iter().filter(ours).filter(|note| hit(note.id, &note.title));
            found.next().map(|note| (note.title.clone(), What::Note(note.id))).ok_or_else(missing)
        }
        Item::Project if limit.is_some() => Err(t("This bot only works in its own project.").to_owned()),
        Item::Project => {
            let mut found = s.store.projects.iter().filter(|project| hit(project.id, &project.name));
            found
                .next()
                .map(|project| (project.name.clone(), What::Project(project.id, project.status.clone())))
                .ok_or_else(missing)
        }
        Item::Routine => {
            let bot = s.bot_ui.active;
            let mut found = s.bot_ui.fleet.jobs.iter().filter(|job| job.bot == bot && hit(job.id, &job.short()));
            found.next().map(|job| (job.short(), What::Routine(job.id))).ok_or_else(missing)
        }
    }
}

fn delete(s: &mut App, what: &What) -> bool {
    match what.clone() {
        What::Task(id) => s.store.write(|db| vestra_core::delete_task(db, id)).is_some(),
        What::Note(id) => s.store.write(|db| vestra_core::delete_note(db, id)).is_some(),
        What::Project(id, _) => s.store.write(|db| vestra_core::archive_project(db, id)).is_some(),
        What::Routine(id) => bot_view::change(s, |f, db| f.delete_job(db, id)).is_some(),
    }
}

/// The user pressed Delete, or chose to keep everything.
fn decide(s: &mut App, turn: usize, go: bool) {
    let waiting: Vec<usize> = (0..s.chat.deeds.len())
        .filter(|at| s.chat.deeds[*at].turn == turn && s.chat.deeds[*at].state == State::Waiting)
        .collect();
    for at in waiting {
        let Kind::Delete(what) = s.chat.deeds[at].kind.clone() else { continue };
        s.chat.deeds[at].state = match go {
            false => State::Kept,
            true if delete(s, &what) => State::Done,
            true => State::Failed(s.store.error.clone().map_or_else(|| t("Not saved").to_owned(), |e| t(&e).to_owned())),
        };
    }
    super::assistant::save_chats(s);
}

fn reversible(deed: &Deed) -> bool {
    deed.state == State::Done
        && match &deed.kind {
            Kind::None | Kind::Calculation | Kind::PresentationCopy(_) | Kind::ChartDocumentCopy { .. } | Kind::ExcelCopy(_) | Kind::Proposed(..) | Kind::DocumentDraft(_) | Kind::Held(_) | Kind::Delete(What::Routine(_)) => false,
            _ => true,
        }
}

fn holds_work(s: &App, project: i64) -> bool {
    s.store.tasks.iter().any(|task| task.project_id == Some(project))
        || s.store.notes.iter().any(|note| note.deleted_at.is_none() && note.project_id == Some(project))
}

/// Takes back everything this answer did, the last thing first.
pub(super) fn undo(s: &mut App, turn: usize) {
    for at in (0..s.chat.deeds.len()).rev() {
        if s.chat.deeds[at].turn != turn || !reversible(&s.chat.deeds[at]) {
            continue;
        }
        let kind = s.chat.deeds[at].kind.clone();
        let done = match &kind {
            Kind::Bot(id) => bot_view::remove(s, *id),
            // Work the user put in it afterwards would go out of sight with it.
            Kind::Project(id) if holds_work(s, *id) => {
                s.chat.deeds[at].note = Some(t("Kept, because other work is in it now.").to_owned());
                false
            }
            Kind::Project(id) => s.store.write(|db| vestra_core::archive_project(db, *id)).is_some(),
            Kind::Task(ids) => s
                .store
                .write(|db| {
                    // The user may have deleted one of them already.
                    ids.iter().rev().for_each(|id| drop(vestra_core::delete_task(db, *id)));
                    Ok(())
                })
                .is_some(),
            Kind::Note(id) => s.store.write(|db| vestra_core::delete_note(db, *id)).is_some(),
            Kind::Change(id, before) => s.store.write(|db| restore(db, *id, before)).is_some(),
            Kind::Delete(What::Task(id)) => s
                .store
                .write(|db| db.execute("UPDATE tasks SET deleted_at=NULL,updated_at=unixepoch() WHERE id=?1", [id]).map_err(fail))
                .is_some(),
            Kind::Delete(What::Note(id)) => s.store.write(|db| vestra_core::restore_note(db, *id)).is_some(),
            Kind::Delete(What::Project(id, status)) => s
                .store
                .write(|db| {
                    db.execute("UPDATE projects SET status=?2,updated_at=unixepoch() WHERE id=?1", params![id, status]).map_err(fail)
                })
                .is_some(),
            Kind::Reminder(id) => {
                super::notch::remove_reminder(s, *id);
                true
            }
            Kind::Routine(id, None) => bot_view::change(s, |f, db| f.delete_job(db, *id)).is_some(),
            Kind::Routine(_, Some(old)) => serde_json::from_value::<Job>((**old).clone())
                .is_ok_and(|job| bot_view::change(s, |f, db| f.save_job(db, &job)).is_some()),
            Kind::Canvas(id, ..) => {
                let gone = s.store.write(|db| vestra_core::delete_canvas(db, *id)).is_some();
                // The page must not go on showing what is no longer there.
                if gone && s.store.canvas == *id {
                    super::canvas::show_canvas(s, 1);
                }
                gone
            }
            Kind::Fact(fact) => memory::forget(s, fact),
            Kind::Forgot(fact) => memory::restore(s, fact),
            Kind::Skill { id, was, now } => super::bot_learn::take_back(s, *id, *was, *now),
            Kind::Delete(What::Routine(_)) | Kind::Held(_) | Kind::Proposed(..) | Kind::Calculation | Kind::PresentationCopy(_) | Kind::ChartDocumentCopy { .. } | Kind::ExcelCopy(_) | Kind::DocumentDraft(_) | Kind::None => false,
        };
        if done {
            s.chat.deeds[at].state = State::Undone;
        }
    }
    super::assistant::save_chats(s);
}

/// What the model is told about these results in later messages, with the numbers it needs to
/// change them again.
pub(super) fn told(s: &App, turn: usize) -> Option<String> {
    let lines: Vec<String> = s
        .chat
        .deeds
        .iter()
        .filter(|deed| deed.turn == turn)
        .map(|deed| {
            let what = match &deed.kind {
                Kind::Bot(_) => "bot".to_owned(),
                Kind::Project(_) => "project".to_owned(),
                Kind::Task(ids) => format!("task #{}", ids[0]),
                Kind::Note(id) => format!("note #{id}"),
                Kind::Change(id, _) => format!("change of task #{id}"),
                Kind::Delete(_) => "delete".to_owned(),
                Kind::Reminder(_) => "reminder".to_owned(),
                Kind::Routine(id, _) | Kind::Held(id) => format!("routine {id}"),
                Kind::Canvas(..) => "canvas made from the flow above".to_owned(),
                Kind::Fact(_) => "remember".to_owned(),
                Kind::Forgot(_) => "forget".to_owned(),
                Kind::Skill { now: None, .. } => "forget the way of working".to_owned(),
                Kind::Skill { .. } => "way of working kept".to_owned(),
                Kind::Proposed(..) => "workspace proposal".to_owned(),
                Kind::ExcelCopy(_) => "Excel copy saved".to_owned(),
                Kind::PresentationCopy(_) => "presentation saved".to_owned(),
                Kind::ChartDocumentCopy { .. } => "Word chart document saved".to_owned(),
                Kind::Calculation => "local calculation (read-only)".to_owned(),
                Kind::DocumentDraft(_) => "document draft".to_owned(),
                Kind::None => "request".to_owned(),
            };
            let state = match &deed.state {
                State::Done => "done".to_owned(),
                State::Waiting => "waits for the user to confirm".to_owned(),
                State::Kept => "the user kept it".to_owned(),
                State::Undone => "undone by the user".to_owned(),
                State::Failed(why) => format!("NOT done: {why}"),
            };
            format!("{what} “{}”: {state}", deed.title)
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("; "))
}

/// The name of a kind of work, and its mark.
fn look(deed: &Deed) -> (&'static str, &'static rune::Icon) {
    match &deed.kind {
        Kind::Bot(_) => ("Bot", &ui::SPARKLES),
        Kind::Project(_) => ("Project", &ui::PROJECTS),
        Kind::Task(_) => ("Task", &ui::TASKS),
        Kind::Note(_) => ("Note", &ui::NOTES),
        Kind::Change(..) => ("Task changed", &ui::TASKS),
        Kind::Delete(_) => ("Delete", &ui::TRASH),
        Kind::Reminder(_) => ("Reminder", &ui::BELL),
        Kind::Routine(..) | Kind::Held(_) => ("Routine", &ui::CLOCK),
        Kind::Canvas(..) => ("Canvas", &ui::CANVAS),
        Kind::Fact(_) => ("Remembered", &ui::CHECK),
        Kind::Forgot(_) | Kind::Skill { now: None, .. } => ("Forgotten", &ui::CHECK),
        Kind::Skill { was: None, .. } => ("Skill saved", &ui::BOOK),
        Kind::Skill { .. } => ("Skill updated", &ui::BOOK),
        Kind::Proposed(..) => ("Workspace proposal (not executed)", &ui::TASKS),
        Kind::ExcelCopy(_) => ("Excel copy", &ui::NOTES),
        Kind::PresentationCopy(_) => ("PowerPoint presentation", &ui::NOTES),
        Kind::ChartDocumentCopy { .. } => ("Word document with chart", &ui::NOTES),
        Kind::Calculation => ("Calculated by Local Engine", &ui::CHECK),
        Kind::DocumentDraft(_) => ("Document draft", &ui::NOTES),
        Kind::None => ("Not done", &ui::CLOSE),
    }
}

fn moment(at: i64) -> String {
    let Some(at) = Local.timestamp_opt(at, 0).single() else {
        return String::new();
    };
    let day = day_words(at.date_naive(), Local::now().date_naive());
    // Noon is how a date without a time is stored.
    if (at.hour(), at.minute()) == (12, 0) { day } else { format!("{day}, {}", at.format("%H:%M")) }
}

/// What stands under the title: where it went and when it is due, as it is now.
fn under(s: &App, deed: &Deed) -> Vec<String> {
    let task = |id: i64| s.store.task(id);
    match &deed.kind {
        Kind::Task(ids) => {
            let Some(made) = task(ids[0]) else { return Vec::new() };
            let mut said: Vec<String> = s.store.project_name(made.project_id).map(str::to_owned).into_iter().collect();
            said.push(asks::status_words(&made.status).to_owned());
            if made.priority != "medium" {
                said.push(t("{0} priority").replace("{0}", &ui::priority_label(&made.priority).to_lowercase()));
            }
            said.extend(made.due_date.map(moment));
            match ids.len() - 1 {
                0 => {}
                1 => said.push(t("1 subtask").to_owned()),
                n => said.push(t("{0} subtasks").replace("{0}", &n.to_string())),
            }
            said
        }
        Kind::Change(id, before) => {
            let Some(now) = task(*id) else { return Vec::new() };
            let mut said = Vec::new();
            if before.status.is_some() {
                said.push(asks::status_words(&now.status).to_owned());
            }
            if before.priority.is_some() {
                said.push(t("{0} priority").replace("{0}", &ui::priority_label(&now.priority).to_lowercase()));
            }
            if before.due.is_some() {
                said.push(now.due_date.map_or_else(|| t("no due date").to_owned(), moment));
            }
            if before.project.is_some() {
                said.extend(s.store.project_name(now.project_id).map(str::to_owned));
            }
            if before.title.is_some() {
                said.push(t("new title").to_owned());
            }
            if before.about.is_some() {
                said.push(t("new description").to_owned());
            }
            said
        }
        Kind::Note(id) => {
            let project = s.store.note(*id).and_then(|note| s.store.project_name(note.project_id));
            project.map(str::to_owned).into_iter().collect()
        }
        Kind::Reminder(id) => {
            let all = super::notch::reminders(s);
            all.into_iter().find(|(held, ..)| held == id).and_then(|(_, _, at)| at).map(moment).into_iter().collect()
        }
        Kind::Routine(id, _) | Kind::Held(id) => {
            let Some(job) = s.bot_ui.fleet.jobs.iter().find(|job| job.id == *id) else { return Vec::new() };
            let mut said = vec![job.timing()];
            if !job.enabled {
                said.push(t("Paused").to_owned());
            } else if !matches!(job.when(), Some(When::Once(..)))
                && let Some(next) = job.next_run(Local::now())
            {
                let next = Local.from_local_datetime(&next).earliest().map(|at| moment(at.timestamp()));
                said.extend(next.map(|next| t("next {0}").replace("{0}", &next)));
            }
            said
        }
        Kind::Delete(what) => vec![
            t(match what {
                What::Task(_) => "Task",
                What::Note(_) => "Note",
                What::Project(..) => "Project",
                What::Routine(_) => "Routine",
            })
            .to_owned(),
        ],
        _ => Vec::new(),
    }
}

/// The parts of a routine, so the user sees that every part of the request arrived.
fn parts(s: &App, deed: &Deed) -> Vec<String> {
    let (Kind::Routine(id, _) | Kind::Held(id)) = &deed.kind else { return Vec::new() };
    let job = s.bot_ui.fleet.jobs.iter().find(|job| job.id == *id);
    let what = job.and_then(Job::ask).map(|ask| ask.what.as_str()).unwrap_or_default();
    what.lines().skip(1).map(|line| line.trim_start_matches("- ").to_owned()).filter(|line| !line.is_empty()).collect()
}

fn open(s: &mut App, kind: &Kind) {
    match kind {
        Kind::Bot(id) => super::assistant::switch_bot(s, *id),
        Kind::Project(id) => {
            super::project_page::open_project(s, *id, super::project_page::Tab::Board);
            s.page = Page::Projects;
        }
        Kind::Task(ids) => s.edit_task(ids[0]),
        Kind::Change(id, _) => s.edit_task(*id),
        Kind::Note(id) => {
            super::open_note(s, *id);
            s.page = Page::Notes;
        }
        Kind::Routine(..) | Kind::Held(_) => bot_view::show_work(s, None),
        Kind::Canvas(id, ..) => super::flow_canvas::open(s, *id),
        Kind::Fact(_) | Kind::Forgot(_) => bot_view::profile(s),
        Kind::Skill { id, .. } => super::bot_learn::show(s, *id),
        Kind::ExcelCopy(path) | Kind::PresentationCopy(path) | Kind::ChartDocumentCopy { path, .. } => {if let Err(error)=vestra_core::open_in_os(std::path::Path::new(path)){s.chat.error=Some(error);}},
        Kind::Delete(_) | Kind::Reminder(_) | Kind::Proposed(..) | Kind::Calculation | Kind::DocumentDraft(_) | Kind::None => {}
    }
}

/// Rows shown before the list folds.
const SHOWN: usize = 8;

/// The exact fields of a proposed action, in the user's language. Empty fields are left out.
fn proposal_details(s: &App, order: &Order, destination: Option<i64>) -> String {
    let mut lines: Vec<String> = Vec::new();
    fn add(lines: &mut Vec<String>, label: &str, value: impl AsRef<str>) {
        let value = value.as_ref();
        if !value.trim().is_empty() {
            lines.push(format!("{}: {value}", t(label)));
        }
    }
    fn date(at: i64) -> String {
        Local.timestamp_opt(at, 0).single()
            .map(|at| at.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| at.to_string())
    }
    fn priority(value: &str) -> &str {
        if ui::PRIORITIES.contains(&value) { ui::priority_label(value) } else { value }
    }
    fn status(value: &str) -> &str {
        if ui::STATUSES.contains(&value) || value == "cancelled" { ui::status_label(value) } else { value }
    }
    fn pick(pick: &Pick) -> String {
        match pick {
            Pick::Id(id) => format!("#{id}"),
            Pick::Named(name) => name.clone(),
        }
    }
    fn yes(on: bool) -> &'static str {
        if on { t("Yes") } else { t("No") }
    }

    let l = &mut lines;
    match order {
        Order::Bot { name, job } => {
            add(l, "Type", t("Create bot"));
            add(l, "Name", name);
            add(l, "Instructions", job);
        }
        Order::Project { name, about } => {
            add(l, "Type", t("New project"));
            add(l, "Name", name);
            add(l, "Description", about);
        }
        Order::Task(task) => {
            add(l, "Type", t("Create task"));
            add(l, "Title", &task.title);
            if let Some(v) = &task.priority { add(l, "Priority", priority(v)); }
            if let Some(v) = task.due { add(l, "Due date", date(v)); }
            if let Some(v) = odd_date(task.odd.as_ref()) { l.push(v); }
            if let Some(v) = &task.status { add(l, "Status", status(v)); }
            if let Some(v) = &task.sprint { add(l, "Sprint", v); }
            if let Some(v) = &task.repeat {
                let repeat = match v.as_str() {
                    "daily" => t("Daily"),
                    "weekdays" => t("Weekdays"),
                    "weekly" => t("Weekly"),
                    "monthly" => t("Monthly"),
                    other => other,
                };
                add(l, "Repeat", repeat);
            }
            add(l, "Description", &task.about);
            add(l, "Subtasks", task.parts.iter().filter(|p| !p.trim().is_empty()).cloned().collect::<Vec<_>>().join(", "));
        }
        Order::Note { title, body, .. } | Order::ReviewNote { title, body, .. } => {
            add(l, "Type", t("Create note"));
            add(l, "Title", title);
            add(l, "Contents", body);
        }
        Order::Change { task, to } => {
            add(l, "Type", t("Change task"));
            add(l, "Task", pick(task));
            if let Some(v) = &to.title { add(l, "Title", v); }
            if let Some(v) = &to.about {
                if v.trim().is_empty() { add(l, "Description", t("Remove")); } else { add(l, "Description", v); }
            }
            if let Some(v) = &to.status { add(l, "Status", status(v)); }
            if let Some(v) = &to.priority { add(l, "Priority", priority(v)); }
            match to.due {
                Some(Some(v)) => add(l, "Due date", date(v)),
                Some(None) => add(l, "Due date", t("No due date")),
                None => {}
            }
            if let Some(v) = odd_date(to.odd.as_ref()) { l.push(v); }
        }
        Order::Delete { what, pick: target } => {
            add(l, "Type", t("Delete"));
            let label = match what {
                Item::Task => "Task",
                Item::Note => "Note",
                Item::Project => "Project",
                Item::Routine => "Routine",
            };
            add(l, label, pick(target));
        }
        Order::Remind { title, at, .. } => {
            add(l, "Type", t("Reminder"));
            add(l, "Title", title);
            if let Some(v) = at { add(l, "Date", date(*v)); }
        }
        Order::Routine(ask) => {
            if let Some(id) = ask.id {
                add(l, "Type", t("Edit routine"));
                add(l, "Routine", format!("#{id}"));
            } else {
                add(l, "Type", t("New routine"));
            }
            add(l, "Title", &ask.title);
            add(l, "Topics", ask.topics.iter().filter(|p| !p.trim().is_empty()).cloned().collect::<Vec<_>>().join(", "));
            if let Some(when) = ask.when {
                let schedule = match when {
                    When::Days(days, minute) => format!("{} · {}", crate::bots::day_names(days), crate::bots::clock_text(minute)),
                    When::Every(minutes) => t("Every {0} minutes").replace("{0}", &minutes.to_string()),
                    When::Once(day, minute) => format!("{} · {}", day.format("%Y-%m-%d"), crate::bots::clock_text(minute)),
                };
                add(l, "Runs", schedule);
            }
            add(l, "Web search", ask.search.iter().filter(|p| !p.trim().is_empty()).cloned().collect::<Vec<_>>().join(", "));
            if let Some(reads) = ask.reads { add(l, "Reads tasks and notes", yes(reads)); }
            if let Some(on) = ask.on { add(l, "Status", t(if on { "On" } else { "Off" })); }
            if ask.run { add(l, "Run now", yes(true)); }
        }
        Order::Remember(words) => {
            add(l, "Type", t("Save memory"));
            add(l, "Contents", words);
        }
        Order::Forget(words) => {
            add(l, "Type", t("Remove memory"));
            add(l, "Contents", words);
        }
        // These orders are not proposed as workspace changes.
        Order::Hand { bot, task } => {
            add(l, "Bot", bot);
            add(l, "Contents", task);
        }
        Order::Search(words) => add(l, "Search", words.join(", ")),
        Order::Look(_) => {}
        Order::Unread(words) | Order::Barred(words) => add(l, "Contents", words),
        Order::Calculated { title,details } => {add(l,"Calculation",title);add(l,"Method",details);}
        Order::ExportPptx { title, source, .. } => {
            add(l, "Type", "PowerPoint presentation (.pptx)");
            add(l, "Name", title);
            if let Some(source)=source{add(l,"File",std::path::Path::new(source).file_name().and_then(|w|w.to_str()).unwrap_or(source));}
            add(l,"Destination","Local Exports folder, new file only");
            add(l,"Contents","The full reviewed slides and chart data appear above. No file saved before approval.");
        }
        Order::ExportDocxChart { title, source, .. } => {
            add(l, "Type", t("Word document with chart"));
            add(l, "Name", title);
            add(l, "File", std::path::Path::new(source).file_name().and_then(|w|w.to_str()).unwrap_or(source));
            add(l, "Destination", "Local Exports folder, new file only");
            add(l, "Contents", t("The exact reviewed source and chart data appear above. No file saved before approval."));
        }
        Order::EditExcel { source, summary, .. } => {
            add(l, "Type", "Edit Excel");
            add(l, "File", std::path::Path::new(source).file_name().and_then(|n| n.to_str()).unwrap_or(source));
            add(l, "Summary", summary);
        }
    }

    let named = match order {
        Order::Task(task) => task.project.as_deref(),
        Order::Note { project, .. } | Order::Remind { project, .. } => project.as_deref(),
        Order::Change { to, .. } => to.project.as_deref(),
        Order::Routine(ask) => ask.project.as_deref(),
        _ => None,
    };
    let placed = match order {
        Order::Change { to, .. } => to.project.is_some(),
        Order::Task(_) | Order::Note { .. } | Order::Remind { .. } | Order::Routine(_) => true,
        _ => destination.is_some() && matches!(order, Order::Bot { .. } | Order::Project { .. }),
    };
    if placed {
        let project = destination
            .map(|id| s.store.project_name(Some(id)).map(str::to_owned).unwrap_or_else(|| format!("#{id}")))
            .or_else(|| named.map(str::to_owned));
        if let Some(project) = project {
            add(l, "Project", &project);
            if let Some(named) = named.filter(|n| !n.trim().is_empty() && !n.trim().eq_ignore_ascii_case(project.trim())) {
                add(l, "Requested project", named);
            }
        }
    }
    lines.join("\n")
}

/// The list under an answer: what was made, changed or not done, in the user's language.
pub(super) fn card(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let deeds: Vec<&Deed> = s.chat.deeds.iter().filter(|deed| deed.turn == turn).collect();
    (!deeds.is_empty()).then(|| speaking(spoken(&asked(s, turn)), || list(s, turn, &deeds, k)))
}

fn list(s: &App, turn: usize, deeds: &[&Deed], k: &Kit) -> El {
    let c = &k.c;
    let faint = |words: String| text(words).font(face(12., 400.).lh(17.)).color(c.text_muted);
    let all = s.bot_ui.unfolded == Some(turn);
    let most = if all || deeds.len() <= SHOWN + 1 { deeds.len() } else { SHOWN };
    let mut body = col().w_full().key(format!("bot-did-{turn}"));
    // The answer above was written before the work was done, so it may say that all of it is.
    let missed = deeds.iter().filter(|deed| matches!(deed.state, State::Failed(_))).count();
    if missed > 0 && deeds.len() > 1 {
        let words = t("{0} of {1} was not done, whatever the answer above says.")
            .replace("{0}", &missed.to_string())
            .replace("{1}", &deeds.len().to_string());
        body = body.child(faint(words).key(format!("bot-did-missed-{turn}")).color(c.danger.fg).wrap().w_full());
    }
    for (at, deed) in deeds.iter().take(most).enumerate() {
        let (name, glyph) = look(deed);
        let (state, bad) = match &deed.state {
            State::Undone => (Some(t("Undone").to_owned()), false),
            State::Kept => (Some(t("Kept").to_owned()), false),
            State::Failed(why) => (Some(why.clone()), true),
            State::Done if matches!(deed.kind, Kind::Delete(_)) => (Some(t("Deleted").to_owned()), false),
            _ => (None, false),
        };
        let live = matches!(deed.state, State::Done | State::Waiting);
        let mut said = vec![t(name).to_owned()];
        match state {
            Some(state) if bad => said = vec![state],
            Some(state) => said.push(state),
            None => said.extend(under(s, deed)),
        }
        let mut words = col()
            .grow(1.)
            .w(0.)
            .gap(1.)
            .child(
                text(deed.title.clone())
                    .font(face(13., 600.).lh(18.))
                    .color(if live { c.text_base } else { c.text_muted })
                    .wrap()
                    .w_full(),
            )
            .child(faint(said.join(" · ")).color(if bad { c.danger.fg } else { c.text_muted }).wrap().w_full());
        if live {
            for part in parts(s, deed) {
                words = words.child(faint(format!("•  {part}")).color(c.text_base).wrap().w_full());
            }
        }
        if let Kind::Proposed(order, _, _, destination) = &deed.kind {
            // Full structured data, not a provider-written summary, is shown before approval.
            let details = proposal_details(s, order, *destination);
            words = words.child(faint(details).wrap().w_full());
            if deed.state == State::Waiting {
                if let Order::ExportDocxChart { chart_preview, chart_sha256, .. } = order.as_ref() {
                    if let Some(png) = super::bot_pptx::verified_preview(chart_preview, chart_sha256) {
                        let image = super::notes_images::cache().load(png);
                        words = words.child(rune::el().key(format!("docx-chart-preview-{turn}-{at}")).role("image").w_full().max_w(640.)
                            .label(t("Forecast chart preview").to_owned()).pixels(image.pixels()));
                    } else {
                        words = words.child(faint(t("Chart preview could not be verified. Request a new preview.").to_owned()).wrap().w_full());
                    }
                }
                let (chat, bot) = (s.chat.current, s.bot_ui.active);
                let (approve, cancel) = (deed.kind.clone(), deed.kind.clone());
                words = words.child(row().gap(6.)
                    .child(btn(None, t("Approve this action"), Look::Outline, false, k).key(format!("bot-proposal-yes-{turn}-{at}"))
                        .on_press(move |s: &mut App| proposal_decision(s, turn, at, chat, bot, &approve, true)))
                    .child(btn(None, t("Cancel"), Look::Ghost, false, k).key(format!("bot-proposal-no-{turn}-{at}"))
                        .on_press(move |s: &mut App| proposal_decision(s, turn, at, chat, bot, &cancel, false))));
            }
        }
        if let Kind::DocumentDraft(draft) = &deed.kind {
            let destination = draft.project_name.clone().unwrap_or_else(|| t("Notes / Inbox").to_owned());
            words = words.child(faint(format!("{}: {destination}", t("Save to"))).wrap().w_full())
                .child(faint(t("Draft content (review before saving)").to_owned()).wrap().w_full())
                .child(col().key(format!("doc-draft-body-{turn}-{at}")).w_full().max_h(280.).px(10.).py(8.)
                    .border_sides([1., 1., 1., 1.], c.border_muted).radius(6.).scroll(ScrollSpec::default())
                    .child(super::assistant_view::article(&draft.body, k)));
            if deed.state == State::Waiting {
                let (chat, bot) = (s.chat.current, s.bot_ui.active);
                let (approve, cancel) = (draft.as_ref().clone(), draft.as_ref().clone());
                words = words.child(row().gap(6.)
                    .child(btn(None, t("Approve and save"), Look::Primary, false, k).key(format!("doc-draft-approve-{turn}-{at}"))
                        .on_press(move |s: &mut App| document_decide(s, turn, at, chat, bot, &approve, true)))
                    .child(btn(None, t("Cancel"), Look::Ghost, false, k).key(format!("doc-draft-cancel-{turn}-{at}"))
                        .on_press(move |s: &mut App| document_decide(s, turn, at, chat, bot, &cancel, false))));
            }
        }
        if let Some(note) = &deed.note {
            if !matches!(deed.kind,Kind::Calculation)||all{words = words.child(faint(note.clone()).wrap().w_full());}
            else{words=words.child(faint("Click to see source, method, range and parameters".into()).wrap().w_full());}
        }
        let mut line = row()
            .w_full()
            .gap(10.)
            .py(8.)
            .key(format!("bot-did-{turn}-{at}"))
            .child(row().h(18.).center_y().child(icon(glyph, 15.).color(if bad { c.danger.fg } else { c.text_muted })))
            .child(words);
        if at + 1 < most {
            line = line.border_sides([0., 0., 1., 0.], c.border_muted);
        }
        let opens = live && !matches!(deed.kind, Kind::Delete(_) | Kind::Reminder(_) | Kind::Proposed(..) | Kind::DocumentDraft(_) | Kind::None);
        if opens {
            let kind = deed.kind.clone();
            line = line
                .hover_fill(c.hover)
                .role("button")
                .label(format!("{}: {}", t(name), deed.title))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| if matches!(kind,Kind::Calculation){s.bot_ui.unfolded=if s.bot_ui.unfolded==Some(turn){None}else{Some(turn)}}else{open(s,&kind)});
        }
        body = body.child(line);
    }
    let mut foot = row().w_full().gap(6.).pt(4.).flex_wrap().center_y();
    let mut any = false;
    if most < deeds.len() {
        any = true;
        foot = foot.child(
            btn(None, &t("Show all {0}").replace("{0}", &deeds.len().to_string()), Look::Outline, false, k)
                .key(format!("bot-did-all-{turn}"))
                .on_press(move |s: &mut App| s.bot_ui.unfolded = Some(turn)),
        );
    }
    let waiting = deeds.iter().filter(|deed| deed.state == State::Waiting && matches!(deed.kind, Kind::Delete(_))).count();
    if waiting > 0 {
        any = true;
        let name = if waiting == 1 { t("Delete").to_owned() } else { t("Delete {0}").replace("{0}", &waiting.to_string()) };
        foot = foot
            .child(
                btn(None, &name, Look::Danger, false, k)
                    .key(format!("bot-did-delete-{turn}"))
                    .on_press(move |s: &mut App| decide(s, turn, true)),
            )
            .child(
                btn(None, t("Cancel"), Look::Ghost, false, k)
                    .key(format!("bot-did-keep-{turn}"))
                    .on_press(move |s: &mut App| decide(s, turn, false)),
            );
    }
    let routine = deeds.iter().find_map(|deed| match &deed.kind {
        Kind::Routine(id, _) | Kind::Held(id) if deed.state == State::Done => Some(*id),
        _ => None,
    });
    let routine = routine.filter(|id| s.bot_ui.fleet.jobs.iter().any(|job| job.id == *id && job.ask().is_some()));
    if let Some(id) = routine {
        any = true;
        let fleet = &s.bot_ui.fleet;
        foot = if fleet.running(id, Local::now()) {
            foot.child(super::bot_work::going(s, t("Running now"), k).key(format!("routine-busy-{turn}")).pr(6.))
        } else {
            let last = fleet.runs.iter().find(|run| run.job == Some(id)).map(|run| run.id);
            let result = last.map(|run| {
                btn(None, t("Open result"), Look::Outline, false, k)
                    .key(format!("routine-result-{turn}"))
                    .on_press(move |s: &mut App| super::bot_remind::open_report(s, run))
            });
            foot.children(result).child(
                btn(None, t("Try now"), Look::Outline, false, k)
                    .key(format!("routine-run-{turn}"))
                    .on_press(move |s: &mut App| super::bot_routine::run_now(s, id)),
            )
        };
        foot = foot.child(
            btn(None, t("Edit"), Look::Outline, false, k)
                .key(format!("routine-edit-{turn}"))
                .on_press(move |s: &mut App| super::bot_form::edit(s, id)),
        );
    }
    if deeds.iter().any(|deed| reversible(deed)) {
        any = true;
        foot = foot.child(
            btn(None, t("Undo"), Look::Ghost, false, k)
                .key(format!("bot-did-undo-{turn}"))
                .on_press(move |s: &mut App| undo(s, turn)),
        );
    }
    body.children(any.then_some(foot))
}

#[cfg(test)]
#[path = "bot_do_tests.rs"]
mod tests;

pub(super) fn presentation_turn(s:&App,turn:usize)->bool{s.chat.deeds.iter().any(|d|d.turn==turn&&(matches!(d.kind,Kind::PresentationCopy(_))||matches!(&d.kind,Kind::Proposed(order,..) if matches!(order.as_ref(),Order::ExportPptx{..}))))}

/// A chart export is never a plain-text Word conversion, pending or saved.
pub(super) fn chart_document_turn(s: &App, turn: usize) -> bool {
    s.chat.deeds.iter().any(|d| d.turn == turn && (matches!(d.kind, Kind::ChartDocumentCopy { .. })
        || matches!(&d.kind, Kind::Proposed(order, ..) if matches!(order.as_ref(), Order::ExportDocxChart { .. }))))
}


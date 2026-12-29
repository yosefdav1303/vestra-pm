//! Local follow-ups stay attached to the answer that proposed them.
use super::{
    assistant, bot_view, checklist, meeting_data as meeting, notes_page, planning, weekly,
};
use crate::{
    App,
    bots::{Builtin, Job},
    i18n::t,
    ui,
};
use chrono::NaiveDate;
use rune::TextEdit;
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use vestra_core::Note;

mod brief;
#[cfg(test)]
mod tests;
pub(super) mod view;
pub(super) use view::card;

#[derive(Clone, Serialize, Deserialize)]
enum Source {
    ChooseNote,
    ChooseProject,
    Paste,
    Note {
        id: i64,
        digest: Vec<u8>,
    },
    Week,
    NoRisk,
    Project,
    ChooseBrief {
        request: brief::Request,
        choices: Vec<(i64, Option<i64>)>,
    },
}

#[derive(Clone, Serialize, Deserialize)]
struct Item {
    source: String,
    title: String,
    selected: bool,
    existing: Vec<i64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Created {
    id: i64,
    source: String,
    digest: Vec<u8>,
}

#[derive(Clone, Serialize, Deserialize)]
enum State {
    Review,
    Created(Vec<Created>),
    Cancelled,
    Undone,
}

#[derive(Clone, Serialize, Deserialize)]
struct Evidence {
    text: String,
    note: Option<i64>,
    task: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Draft {
    pub turn: usize,
    source: Source,
    project: Option<i64>,
    items: Vec<Item>,
    evidence: Vec<Evidence>,
    state: State,
    saved: Option<i64>,
    checked: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brief: Option<brief::Brief>,
    #[serde(skip)]
    edit: Option<(usize, TextEdit)>,
}

fn allowed(scope: Option<i64>, project: Option<i64>) -> bool {
    scope.is_none() || scope == project
}

fn visible(note: &Note, scope: Option<i64>) -> bool {
    allowed(scope, note.project_id)
        && note.deleted_at.is_none()
        && note.folder != super::ARCHIVE_FOLDER
}

/// The queue must not answer a review card with a previously typed message.
pub(super) fn awaits_review(held: &Draft) -> bool {
    matches!(held.state, State::Review)
}

fn changed() -> String {
    t("The source or Tasks changed. Check again before continuing.").into()
}

fn digest(value: &impl Serialize) -> Vec<u8> {
    Sha256::digest(serde_json::to_vec(value).expect("serializable workspace record")).to_vec()
}

fn lines(body: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    checklist::non_code_lines(body)
        .filter_map(|line| {
            use notes_page::Kind::*;
            let (kind, at) = notes_page::kind(line);
            if !matches!(kind, Text | Bullet | Number | Todo(false) | Quote) {
                return None;
            }
            let words = line[at..]
                .trim()
                .trim_start_matches("* ")
                .trim_start_matches("• ");
            let key = meeting::key(words);
            (!key.is_empty() && !words.ends_with(':') && seen.insert(key)).then(|| words.to_owned())
        })
        .collect()
}

impl Draft {
    fn new(source: Source, project: Option<i64>) -> Self {
        Self {
            turn: 0,
            source,
            project,
            items: Vec::new(),
            evidence: Vec::new(),
            state: State::Review,
            saved: None,
            checked: vestra_core::now_unix(),
            brief: None,
            edit: None,
        }
    }

    fn meeting(
        db: &Connection,
        note: Option<&Note>,
        body: &str,
        scope: Option<i64>,
    ) -> Result<Self, String> {
        let mut draft = Self::new(Source::Paste, scope);
        let mut linked = Vec::new();
        if let Some(note) = note {
            if !visible(note, scope) {
                return Err(changed());
            }
            draft.source = Source::Note {
                id: note.id,
                digest: digest(note),
            };
            draft.project = note.project_id;
            linked = meeting::links(db, note.id)?;
        }
        let matches = meeting::project_tasks(db, draft.project)?;
        let parsed = meeting::parse(body);
        for (label, data) in [
            (t("Meeting decisions"), parsed.decisions),
            (t("Open questions"), parsed.questions),
        ] {
            for entry in data {
                draft.evidence.push(Evidence {
                    text: format!("{label} · {entry}"),
                    note: None,
                    task: None,
                });
            }
        }
        let structured = !parsed.actions.is_empty();
        let actions = if structured {
            parsed.actions
        } else {
            lines(body)
        };
        for title in actions {
            let source = meeting::key(&title);
            let mut existing: Vec<_> = linked
                .iter()
                .filter(|(item, _)| item == &source)
                .map(|(_, id)| *id)
                .collect();
            if existing.is_empty() {
                let target = source
                    .strip_prefix("continue ")
                    .or_else(|| source.strip_prefix("lanjutkan "));
                if let Some(ids) = matches
                    .get(&source)
                    .or_else(|| target.and_then(|key| matches.get(key)))
                {
                    existing.clone_from(ids);
                }
            }
            existing.sort_unstable();
            existing.dedup();
            draft.items.push(Item {
                source,
                title: title.trim_end_matches('.').to_owned(),
                selected: structured && existing.is_empty(),
                existing,
            });
        }
        Ok(draft)
    }

    fn validate(&self, db: &Connection, scope: Option<i64>) -> Result<(), String> {
        if !allowed(scope, self.project) {
            return Err(changed());
        }
        if let Source::Note {
            id,
            digest: ref expected,
        } = self.source
        {
            let note = vestra_core::get_note(db, id).map_err(|_| changed())?;
            if !visible(&note, scope)
                || self.project != note.project_id
                || digest(&note) != *expected
            {
                return Err(changed());
            }
        }
        Ok(())
    }

    fn refresh(&self, db: &Connection, scope: Option<i64>, prompt: &str) -> Result<Self, String> {
        if !allowed(scope, self.project) {
            return Err(changed());
        }
        let mut fresh = match self.source {
            _ if self.brief.is_some() => self.refresh_brief(db, scope)?,
            Source::Note { id, .. } => {
                let note = vestra_core::get_note(db, id).map_err(|_| changed())?;
                if note.project_id != self.project {
                    return Err(changed());
                }
                Self::meeting(db, Some(&note), &note.body, scope)?
            }
            Source::Paste => {
                let body = meeting_prompt(prompt)
                    .filter(|body| !body.is_empty())
                    .ok_or_else(changed)?;
                Self::meeting(db, None, body, self.project)?
            }
            _ => return Err(changed()),
        };
        let existing = meeting::project_tasks(db, self.project)?;
        for item in &mut fresh.items {
            item.selected = false;
            if !item.existing.is_empty() {
                continue;
            }
            if let State::Created(tasks) = &self.state
                && let Some(done) = tasks.iter().find(|made| made.source == item.source)
            {
                item.existing.push(done.id);
                continue;
            }
            if let Some(old) = self
                .items
                .iter()
                .find(|old| old.source == item.source && old.existing.is_empty())
            {
                item.title.clone_from(&old.title);
                if let Some(ids) = existing.get(&meeting::key(&item.title)) {
                    item.existing.clone_from(ids);
                } else {
                    item.selected = old.selected;
                }
            }
        }
        Ok(fresh)
    }

    fn insert(&self, tx: &rusqlite::Transaction<'_>, item: &Item) -> Result<Created, String> {
        let id = planning::insert_task(tx, item.title.trim(), self.project, None)?;
        if let Source::Note { id: note, .. } = self.source {
            tx.execute(
                "INSERT INTO meeting_tasks(note_id,item,task_id) VALUES(?1,?2,?3)",
                params![note, item.source, id],
            )
            .map_err(|e| e.to_string())?;
        }
        let task = vestra_core::get_task(tx, id)?;
        if task.title != item.title.trim()
            || task.project_id != self.project
            || task.deleted_at.is_some()
        {
            return Err(changed());
        }
        Ok(Created {
            id,
            source: item.source.clone(),
            digest: digest(&task),
        })
    }

    fn create(&self, db: &mut Connection, scope: Option<i64>) -> Result<Vec<Created>, String> {
        if !matches!(self.state, State::Review) || self.edit.is_some() {
            return Err(changed());
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        self.validate(&tx, scope)?;
        self.check_brief(&tx, scope)?;
        let mut seen: HashSet<_> = meeting::project_tasks(&tx, self.project)?
            .into_keys()
            .collect();
        let linked = match self.source {
            Source::Note { id, .. } => meeting::links(&tx, id)?,
            Source::Paste | Source::Project => Vec::new(),
            _ => return Err(changed()),
        };
        let chosen = self.items.iter().filter(|item| item.selected);
        for item in chosen.clone() {
            let title = item.title.trim();
            let key = meeting::key(title);
            if key.is_empty()
                || !item.existing.is_empty()
                || linked.iter().any(|(source, _)| *source == item.source)
                || !seen.insert(key)
            {
                return Err(changed());
            }
        }
        // A stale review blocks every write. A later storage failure keeps completed task/link pairs.
        let mut result = Vec::new();
        for item in chosen {
            tx.execute_batch("SAVEPOINT follow_up")
                .map_err(|e| e.to_string())?;
            match self.insert(&tx, item) {
                Ok(task) => result.push(task),
                Err(error) if result.is_empty() => return Err(error),
                Err(_) => {
                    tx.execute_batch("ROLLBACK TO follow_up; RELEASE follow_up")
                        .map_err(|e| e.to_string())?;
                    break;
                }
            }
            tx.execute_batch("RELEASE follow_up")
                .map_err(|e| e.to_string())?;
        }
        if result.is_empty() {
            return Err(t("Choose at least one line.").into());
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    }

    fn undo(&self, db: &mut Connection, scope: Option<i64>) -> Result<(), String> {
        let State::Created(items) = &self.state else {
            return Err(changed());
        };
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        self.validate(&tx, scope)?;
        for item in items {
            let task = vestra_core::get_task(&tx, item.id)?;
            if self.project != task.project_id || item.digest != digest(&task) {
                return Err(t("A task has changed. Review it in Tasks before archiving.").into());
            }
            if let Source::Note { id, .. } = self.source {
                let removed = tx
                    .execute(
                        "DELETE FROM meeting_tasks WHERE note_id=?1 AND item=?2 AND task_id=?3",
                        params![id, item.source, item.id],
                    )
                    .map_err(|e| e.to_string())?;
                if removed != 1 {
                    return Err(changed());
                }
            }
            vestra_core::archive_task(&tx, item.id)?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    fn weekly(db: &Connection, project: i64, scope: Option<i64>) -> Result<Self, String> {
        if !allowed(scope, Some(project)) {
            return Err(changed());
        }
        let mut draft = Self::new(Source::Week, Some(project));
        let today = ui::today();
        let (first, events) = weekly::this_week(db, project).map_err(|e| e.to_string())?;
        draft.evidence.push(Evidence {
            text: format!("{} · {first} / {today}", t("Weekly digest")),
            note: None,
            task: None,
        });
        draft.evidence.extend(changes(db, project, today, events, [5, 10], &t)?);
        if draft.evidence.len() == 1 {
            draft.evidence.push(Evidence {
                text: t("No overdue tasks or recorded changes this week.").into(),
                note: None,
                task: None,
            });
        }
        Ok(draft)
    }

    fn save(&self, db: &mut Connection, scope: Option<i64>) -> Result<i64, String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        self.validate(&tx, scope)?;
        self.check_brief(&tx, scope)?;
        let (title, parent) = match self.source {
            _ if self.brief.is_some() => {
                let parent = match self.source {
                    Source::Note { id, .. } => Some(id),
                    _ => None,
                };
                (self.brief.as_ref().unwrap().title(), parent)
            }
            Source::Week => {
                let current = Self::weekly(&tx, self.project.ok_or_else(changed)?, scope)?;
                if digest(&current.evidence) != digest(&self.evidence) {
                    return Err(changed());
                }
                (t("Weekly digest"), None)
            }
            Source::Note { id, .. } => (t("Follow-ups"), Some(id)),
            Source::Paste => (t("Follow-ups"), None),
            _ => return Err(changed()),
        };
        let mut report: Vec<_> = self
            .evidence
            .iter()
            .map(|fact| match (fact.task, fact.note) {
                (Some(id), _) => format!("- TSK-{id:03} · {}", fact.text),
                (_, Some(id)) => format!("- {} [{}](vestra-note:{id})", fact.text, t("Source")),
                _ => format!("- {}", fact.text),
            })
            .collect();
        if let Some(brief) = &self.brief {
            report = vec![brief.body.clone()];
            report.extend(
                self.evidence
                    .iter()
                    .filter_map(|fact| fact.task.map(|id| format!("TSK-{id:03}"))),
            );
        }
        for created in self.created() {
            let task = vestra_core::get_task(&tx, created.id)?;
            if digest(&task) != created.digest || task.project_id != self.project {
                return Err(changed());
            }
            report.push(format!("- TSK-{:03} · {}", task.id, task.title));
        }
        if report.is_empty() {
            return Err(changed());
        }
        if let Some(id) = parent {
            report.push(format!("\n[{}](vestra-note:{id})", t("Source")));
        }
        let body = report.join("\n");
        let key = format!(
            "native.bot.report.{:x}",
            Sha256::digest(format!("{:?}/{parent:?}/{body}", self.project))
        );
        if let Some(id) = vestra_core::read_setting(&tx, &key)?.and_then(|raw| raw.parse().ok()) {
            let note = vestra_core::get_note(&tx, id)?;
            if !visible(&note, scope) || note.project_id != self.project {
                return Err(changed());
            }
            return Ok(id);
        }
        let note = vestra_core::create_note(
            &tx,
            title.into(),
            "Inbox".into(),
            String::new(),
            body,
            parent,
            self.project,
        )?;
        vestra_core::write_setting(&tx, &key, &note.id.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(note.id)
    }
}

fn note_draft(s: &App, id: i64) -> Result<Draft, String> {
    let db = s.store.reader().ok_or_else(changed)?;
    let note = vestra_core::get_note(db, id).map_err(|_| changed())?;
    Draft::meeting(db, Some(&note), &note.body, bot_view::scope(s))
}

fn message(draft: &Draft) -> &'static str {
    if let Some(brief) = &draft.brief {
        return brief.title();
    }
    match draft.source {
        Source::NoRisk => t("I found no overdue tasks or open dependencies."),
        Source::ChooseNote => t("Choose a note or paste your meeting notes here."),
        Source::ChooseBrief { ref choices, .. } if choices.is_empty() => t("No matching projects."),
        Source::ChooseBrief { ref choices, .. }
            if choices.iter().any(|(_, event)| event.is_some()) =>
        {
            t("Which meeting should I use?")
        }
        Source::ChooseBrief { .. } => t("Which project should I use?"),
        Source::ChooseProject => t("Which project should I check?"),
        Source::Week => t("Here are the latest project changes and overdue tasks."),
        _ if draft.items.is_empty() => t("I found no open action items."),
        _ if draft.items.iter().all(|i| !i.existing.is_empty()) => {
            t("These items already have matches in Tasks.")
        }
        _ if draft.items.iter().all(|i| !i.selected) => t("Choose the lines to turn into tasks."),
        _ => t("Review the follow-ups before creating tasks."),
    }
}

fn answer(s: &mut App, prompt: &str, result: Result<Draft, String>) {
    answers(s, prompt, result.map(|draft| vec![draft]));
}

fn answers(s: &mut App, prompt: &str, result: Result<Vec<Draft>, String>) {
    let mut drafts = match result {
        Ok(d) => d,
        Err(e) => {
            s.chat.error = Some(e);
            return;
        }
    };
    s.chat.thread.push((true, prompt.to_owned()));
    let turn = s.chat.thread.len();
    for draft in &mut drafts {
        draft.turn = turn;
    }
    s.chat.thread.push((false, message(&drafts[0]).to_owned()));
    s.chat.drafts.extend(drafts);
    s.chat.used.clear();
    s.chat.error = None;
    s.chat.said = None;
    s.chat.prompt = assistant::cleared_prompt();
    assistant::save_chats(s);
}

pub(super) fn from_note(s: &mut App, id: i64) {
    if s.chat.busy() {
        s.chat.said = Some(t("Wait for the current reply, then choose the note again.").into());
        return;
    }
    super::flush_note(s);
    if s.note_dirty.is_none() {
        let draft = note_draft(s, id);
        let unsent = std::mem::take(&mut s.chat.prompt);
        answer(s, t("Take follow-ups from this note"), draft);
        s.chat.prompt = unsent;
    }
}

fn meeting_prompt(prompt: &str) -> Option<&str> {
    let (head, rest) = prompt.split_once(['\n', ':']).unwrap_or((prompt, ""));
    let first = head.trim().to_lowercase();
    let list = |line: &str| {
        let line = line.trim();
        matches!(
            notes_page::kind(line).0,
            notes_page::Kind::Bullet | notes_page::Kind::Number | notes_page::Kind::Todo(_)
        ) || line.starts_with("* ")
            || line.starts_with("• ")
    };
    if (list(&first) && prompt.lines().skip(1).any(list))
        || first.starts_with("- [ ] ")
        || (first.starts_with('#') && !meeting::parse(prompt).actions.is_empty())
        || (!rest.trim().is_empty()
            && matches!(
                first.as_str(),
                "tindak lanjut" | "follow-ups" | "action items" | "tasks" | "tugas"
            ))
    {
        return Some(prompt);
    }
    let has = |terms: &[&str]| terms.iter().any(|term| first.contains(term));
    let source = has(&["catatan", "rapat", "notulen", "meeting", "note"]);
    let action = has(&["tindak lanjut", "follow-up", "follow up", "action item"]);
    let extract = has(&["catatan", "notulen", "note"])
        && (has(&["dari", "from", "extract"]) || !rest.is_empty())
        && has(&[
            "buat tugas",
            "buatkan tugas",
            "create task",
            "make task",
            "extract task",
        ]);
    if extract
        || (action && source)
        || matches!(
            first.as_str(),
            "catatan rapat"
                | "notulen"
                | "meeting notes"
                | "paste meeting notes"
                | "tempel catatan rapat"
                | "tindak lanjut"
                | "follow-ups"
                | "action items"
        )
    {
        return Some(rest.trim());
    }
    None
}

pub(super) fn pasted(s: &mut App, prompt: &str) -> bool {
    if !s.chat.docs.is_empty() {
        return false;
    }
    let Some(body) = meeting_prompt(prompt).filter(|body| !body.is_empty()) else {
        return false;
    };
    if super::bot_requests::turned_off(s, prompt, Builtin::Reports) {
        return true;
    }
    let result = s
        .store
        .reader()
        .ok_or_else(changed)
        .and_then(|db| Draft::meeting(db, None, body, bot_view::scope(s)));
    answer(s, prompt, result);
    true
}

type Say<'a> = &'a dyn Fn(&'static str) -> &'static str;

/// A project's overdue tasks and what changed in it, each cut at its own limit.
fn changes(
    db: &Connection,
    project: i64,
    today: NaiveDate,
    events: Vec<weekly::Event>,
    [most_late, most_events]: [usize; 2],
    say: Say,
) -> Result<Vec<Evidence>, String> {
    let fail = |e: rusqlite::Error| e.to_string();
    let line = |text: String, task: Option<i64>| Evidence {
        text,
        note: None,
        task,
    };
    let mut evidence = Vec::new();
    let mut late = 0;
    let mut open = db
        .prepare(
            "SELECT id,title,due_date FROM tasks WHERE project_id=?1 AND deleted_at IS NULL
             AND status NOT IN ('done','cancelled') AND due_date IS NOT NULL
             ORDER BY due_date,id",
        )
        .map_err(fail)?;
    let mut rows = open.query([project]).map_err(fail)?;
    while let Some(row) = rows.next().map_err(fail)? {
        let Some(date) = ui::day_of(row.get(2).map_err(fail)?).filter(|date| *date < today) else {
            break;
        };
        late += 1;
        if late <= most_late {
            let title: String = row.get(1).map_err(fail)?;
            let text = format!("{} · {date} · {title}", say("Overdue"));
            evidence.push(line(text, Some(row.get(0).map_err(fail)?)));
        }
    }
    if late > most_late {
        let cut = say("Showing {0} of {1} tasks. See the rest in Tasks.")
            .replace("{0}", &most_late.to_string())
            .replace("{1}", &late.to_string());
        evidence.push(line(format!("{} · {cut}", say("Overdue")), None));
    }
    let more = events.len() > most_events;
    for event in events.into_iter().take(most_events) {
        let Some(date) = ui::day_of(event.at) else {
            continue;
        };
        let id = event.id;
        if event.kind == "decision" {
            let note = vestra_core::get_note(db, id)?;
            if visible(&note, Some(project)) {
                let decision = meeting::parse(&note.body)
                    .decisions
                    .into_iter()
                    .next()
                    .unwrap_or(note.title);
                evidence.push(Evidence {
                    text: format!("{date} · {} · {decision}", say("Meeting decisions")),
                    note: Some(id),
                    task: None,
                });
            }
        } else {
            let task = vestra_core::get_task(db, id)?;
            let status = say(match event.kind.as_str() {
                "new" => "New task",
                key => ui::status_name(key.rsplit_once(" to ").map_or(key, |(_, to)| to)),
            });
            evidence.push(line(format!("{date} · {status} · {}", task.title), Some(id)));
        }
    }
    if more {
        let cut = say("Showing the latest {0} changes.").replace("{0}", &most_events.to_string());
        evidence.push(line(cut, None));
    }
    Ok(evidence)
}

/// The weekly digest a saved job reports: its text, and the tasks it mentions.
pub(crate) fn scheduled_digest(
    db: &Connection,
    project: i64,
    today: NaiveDate,
    say: Say,
) -> Result<(String, Vec<i64>), String> {
    let (first, events) = weekly::last_days(db, project, today).map_err(|e| e.to_string())?;
    let evidence = changes(db, project, today, events, [30, 30], say)?;
    let mut lines = vec![format!("{} · {first} / {today}", say("Weekly digest"))];
    if evidence.is_empty() {
        lines.push(say("No overdue tasks or recorded changes in the last seven days.").into());
    }
    let mut tasks = Vec::new();
    for item in evidence {
        lines.push(item.text.replace(['\n', '\r'], " "));
        if let Some(id) = item.task.filter(|id| !tasks.contains(id)) {
            tasks.push(id);
        }
    }
    Ok((lines.join("\n"), tasks))
}

fn weekly_request(words: &str) -> bool {
    let has = |terms: &[&str]| terms.iter().any(|term| words.contains(term));
    has(&[
        "weekly digest",
        "weekly review",
        "weekly report",
        "laporan mingguan",
        "ringkasan mingguan",
    ]) || (has(&["minggu ini", "this week"])
        && has(&["project", "proyek"])
        && has(&[
            "rangkum",
            "ringkas",
            "hambat",
            "laporan",
            "perkembangan",
            "summary",
            "summarize",
            "block",
            "progress",
        ]))
}

/// Reports that only run in chat. A saved job cannot produce them.
pub(super) enum ChatOnly {
    /// A task check covers part of it.
    Partly(&'static str),
    Fully(&'static str),
}

pub(super) fn chat_only(prompt: &str) -> Option<ChatOnly> {
    let words = prompt.trim().to_lowercase();
    if weekly_request(&words) {
        return Some(ChatOnly::Partly(t("Weekly digest")));
    }
    // brief::request ignores repeating requests, so ask it about a single run.
    let once: Vec<_> = words
        .split_whitespace()
        .filter(|w| !matches!(*w, "every" | "tiap" | "setiap"))
        .collect();
    match brief::request(&once.join(" ")) {
        Some(brief::Request::Risk { .. }) => Some(ChatOnly::Fully(t("Project risks"))),
        Some(brief::Request::Meeting { .. }) => Some(ChatOnly::Fully(t("Meeting brief"))),
        None if meeting_prompt(prompt) == Some("") => Some(ChatOnly::Fully(t("Follow-ups"))),
        None => None,
    }
}

pub(super) fn handle(s: &mut App, prompt: &str) -> bool {
    if Job::repeats(prompt) {
        return false;
    }
    let words = prompt.trim().to_lowercase();
    let wanted = brief::request(&words).is_some()
        || meeting_prompt(prompt) == Some("")
        || weekly_request(&words);
    if wanted && super::bot_requests::turned_off(s, prompt, Builtin::Reports) {
        return true;
    }
    let scope = bot_view::scope(s);
    if let Some(request) = brief::request(&words) {
        let result = s
            .store
            .reader()
            .ok_or_else(changed)
            .and_then(|db| brief::collect(db, scope, &words, request));
        answers(s, prompt, result);
        return true;
    }
    if meeting_prompt(prompt) == Some("") {
        let mut matches = s.store.notes.iter().filter(|note| {
            visible(note, scope) && !note.title.trim().is_empty() && mentions(&words, &note.title)
        });
        let result = match (matches.next(), matches.next()) {
            (Some(note), None) => note_draft(s, note.id),
            _ => Ok(Draft::new(Source::ChooseNote, scope)),
        };
        answer(s, prompt, result);
        return true;
    }
    if weekly_request(&words) {
        let mut projects = s.store.projects.iter().filter(|p| {
            allowed(scope, Some(p.id)) && !p.name.trim().is_empty() && mentions(&words, &p.name)
        });
        let project = match (projects.next(), projects.next()) {
            (Some(p), None) => Some(p.id),
            _ => None,
        };
        let result = match project {
            Some(id) => s
                .store
                .reader()
                .ok_or_else(changed)
                .and_then(|db| Draft::weekly(db, id, scope)),
            None => Ok(Draft::new(Source::ChooseProject, scope)),
        };
        answer(s, prompt, result);
        return true;
    }
    false
}

fn mentions(words: &str, name: &str) -> bool {
    let key = name.trim().to_lowercase();
    !key.is_empty()
        && words.match_indices(&key).any(|(start, _)| {
            !words[..start].ends_with(char::is_alphanumeric)
                && !words[start + key.len()..].starts_with(char::is_alphanumeric)
        })
}

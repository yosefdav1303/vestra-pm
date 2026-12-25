//! Workspace changes the Assistant proposes: shown as a card, written only after Accept, and undoable.

use chrono::{DateTime, Local, TimeZone};
use rune::{El, col, row, text};
use rune_kit::Kit;
use vestra_core::Task;

use super::parts::{Look, btn, face, square_chip};
use super::quickadd;
use crate::App;
use crate::i18n::t;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Create {
        priority: String,
        due: Option<i64>,
        repeat: String,
        #[serde(default)]
        project: Option<i64>,
        /// Also adds a reminder, because a due date alone stays silent.
        #[serde(default)]
        remind: bool,
    },
    Note {
        project: Option<i64>,
        body: String,
    },
    Edit {
        task: i64,
        set: Set,
    },
    Split {
        parent: i64,
        parts: Vec<String>,
    },
    Schedule {
        task: i64,
        due: i64,
    },
    Tidy {
        canvas: i64,
    },
}

/// One change to an existing task.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Set {
    Status(String),
    Priority(String),
    Project(i64),
    Trash,
}

/// Where a proposal stands, with what Undo needs once it is applied.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum State {
    Pending,
    Dismissed,
    Undone,
    Made(Vec<i64>),
    Scheduled {
        due: Option<i64>,
        start: Option<i64>,
        anchor: Option<i64>,
    },
    Tidied(Vec<(i64, f64, f64)>),
    /// The new note.
    Noted(i64),
    /// The new task and the reminder that goes with it.
    Reminded(i64, i64),
    Edited {
        status: String,
        completed: Option<i64>,
        priority: String,
        project: Option<i64>,
        sprint: Option<i64>,
        /// The next task of a repeating one, made when this one was finished.
        next: Option<i64>,
    },
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Act {
    /// The answer in the thread this card sits under.
    pub turn: usize,
    pub title: String,
    pub kind: Kind,
    pub state: State,
}

/// The rest of the words after one of the leads, compared without case.
fn after<'a>(words: &'a str, leads: &[&str]) -> Option<&'a str> {
    let lower = words.to_lowercase();
    if lower.len() != words.len() {
        return None;
    }
    leads
        .iter()
        .find(|lead| lower.starts_with(*lead))
        .map(|lead| words[lead.len()..].trim())
        .filter(|rest| !rest.is_empty())
}

fn create_words(words: &str) -> Option<&str> {
    const VERBS: [&str; 6] = ["buat", "buatkan", "tambah", "tambahkan", "create", "add"];
    if let Some(rest) = after(words, &["/task "]) {
        return Some(rest);
    }
    let (verb, rest) = words.split_once(char::is_whitespace)?;
    if !VERBS.contains(&verb.to_lowercase().as_str()) {
        return None;
    }
    after(rest.trim_start(), &["a task ", "task ", "tugas "])
}

fn split_words(words: &str) -> Option<(&str, Vec<String>)> {
    let rest = after(
        words,
        &["pecah task ", "pecah tugas ", "split task ", "split tugas "],
    )?;
    let lower = rest.to_lowercase();
    let (at, joint) = [" menjadi ", " into "]
        .iter()
        .filter_map(|joint| lower.find(joint).map(|at| (at, joint.len())))
        .min()?;
    let parts: Vec<String> = rest[at + joint..]
        .split([',', ';'])
        .flat_map(|part| part.split(" dan "))
        .flat_map(|part| part.split(" and "))
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .take(6)
        .collect();
    let parent = rest[..at].trim();
    (!parent.is_empty() && parts.len() >= 2).then_some((parent, parts))
}

fn schedule_words(words: &str) -> Option<&str> {
    let rest = after(words, &["jadwalkan ", "schedule "])?;
    Some(after(rest, &["task ", "tugas "]).unwrap_or(rest))
}

fn wants_tidy(words: &str) -> bool {
    let lower = words.to_lowercase();
    if lower.starts_with("/align") {
        return true;
    }
    let has = |any: &[&str]| any.iter().any(|word| lower.contains(word));
    let designs = has(&["buat", "bikin", "create", "make", "generate"])
        && has(&["desain", "design", "mockup", "wireframe"]);
    !designs
        && has(&["rapikan", "bereskan", "tidy", "align", "straighten"])
        && has(&["canvas", "kanvas", "mockup", "desain", "design"])
}

/// The one open task the words name: `#12`, an exact title, or the only title containing them.
fn find<'a>(
    tasks: &'a [Task],
    words: &str,
    children: bool,
    project: Option<i64>,
) -> Option<&'a Task> {
    let needle = words.trim().to_lowercase();
    let open: Vec<&Task> = tasks
        .iter()
        .filter(|task| {
            project.is_none_or(|id| task.project_id == Some(id))
                && !matches!(task.status.as_str(), "cancelled" | "done")
                && (children || task.parent_id.is_none())
        })
        .collect();
    if let Some(id) = needle
        .strip_prefix('#')
        .and_then(|id| id.parse::<i64>().ok())
    {
        return open.into_iter().find(|task| task.id == id);
    }
    let one = |found: Vec<&'a Task>| (found.len() == 1).then(|| found[0]);
    let exact: Vec<&Task> = open
        .iter()
        .copied()
        .filter(|task| task.title.to_lowercase() == needle)
        .collect();
    if !exact.is_empty() {
        return one(exact);
    }
    one(open
        .into_iter()
        .filter(|task| !needle.is_empty() && task.title.to_lowercase().contains(&needle))
        .collect())
}

/// What the Assistant says to a request that changes the workspace, and the change it proposes.
pub fn plan(s: &App, words: &str) -> Option<(String, Option<(String, Kind)>)> {
    plan_at(s, words, Local::now())
}

pub fn plan_at(
    s: &App,
    words: &str,
    now: DateTime<Local>,
) -> Option<(String, Option<(String, Kind)>)> {
    let ready = |say: &str, title: &str, kind: Kind| {
        Some((t(say).to_owned(), Some((title.to_owned(), kind))))
    };
    let project = super::bot_view::scope(s);
    if wants_tidy(words) && project.is_none() {
        return ready(
            "I can tidy the active Canvas layout after your approval. Existing positions are checkpointed first, and nothing has been written yet.",
            t("Tidy active Canvas layout"),
            Kind::Tidy {
                canvas: s.store.canvas,
            },
        );
    }
    if let Some((parent, parts)) = split_words(words) {
        let Some(task) = find(&s.store.tasks, parent, false, project) else {
            let say = t("I could not find an active task matching {0}.").replace("{0}", parent);
            return Some((say, None));
        };
        return ready(
            "I can split this task after your approval. Nothing has been written yet.",
            &task.title,
            Kind::Split {
                parent: task.id,
                parts,
            },
        );
    }
    if let Some(rest) = schedule_words(words) {
        let quick = quickadd::parse(rest, now);
        let name = if quick.title.is_empty() {
            rest
        } else {
            &quick.title
        };
        let (Some(task), Some(due)) = (find(&s.store.tasks, name, true, project), quick.due) else {
            let say = t("I need an active task name and a clear date or time to schedule it.");
            return Some((say.to_owned(), None));
        };
        return ready(
            "I can schedule this task after your approval. Nothing has been written yet.",
            &task.title,
            Kind::Schedule { task: task.id, due },
        );
    }
    let rest = create_words(words)?;
    let quick = quickadd::parse(rest, now);
    ready(
        "I can create this task after your approval. Nothing has been written yet.",
        if quick.title.is_empty() {
            rest
        } else {
            &quick.title
        },
        Kind::Create {
            priority: quick.priority.to_owned(),
            due: quick.due,
            repeat: quick.repeat.to_owned(),
            project: None,
            remind: false,
        },
    )
}

/// Adds the request, the answer and the card of the proposed change to the chat.
pub(super) fn propose(s: &mut App, prompt: &str, say: String, act: Option<(String, Kind)>) {
    s.chat.thread.push((true, prompt.to_owned()));
    s.chat.thread.push((false, say));
    s.chat.plan = Default::default();
    s.chat.used.clear();
    if let Some((title, kind)) = act {
        s.chat.plan = super::assistant_plan::proposing(&kind);
        s.chat.acts.push(Act {
            turn: s.chat.thread.len() - 1,
            title,
            kind,
            state: State::Pending,
        });
    }
    (s.chat.prompt, s.chat.error) = (super::assistant::cleared_prompt(), None);
    super::assistant::save_chats(s);
}

/// Moves a task to a status, through the steps the board allows.
fn move_to(db: &mut rusqlite::Connection, id: i64, to: &str) -> Result<(), String> {
    for step in ["todo", "in_progress"] {
        let from = vestra_core::get_task(db, id)?.status;
        if from == to || vestra_core::transition_allowed(&from, to) {
            break;
        }
        vestra_core::set_task_status(db, id, step.to_owned())?;
    }
    vestra_core::set_task_status(db, id, to.to_owned()).map(|_| ())
}

fn edit(connection: &mut rusqlite::Connection, id: i64, set: &Set) -> Result<State, String> {
    let task = vestra_core::get_task(connection, id)?;
    let newest = |db: &rusqlite::Connection| -> Result<i64, String> {
        db.query_row("SELECT coalesce(max(id),0) FROM tasks", [], |r| r.get(0))
            .map_err(|e| e.to_string())
    };
    let last = newest(connection)?;
    match set {
        Set::Status(to) => move_to(connection, id, to)?,
        Set::Trash => vestra_core::delete_task(connection, id)?,
        Set::Priority(_) | Set::Project(_) => {
            let (priority, project, sprint) = match set {
                Set::Priority(to) => (to.clone(), task.project_id, task.sprint_id),
                // A sprint belongs to the project the task leaves.
                Set::Project(to) => (task.priority.clone(), Some(*to), None),
                _ => return Err("Task not found".to_owned()),
            };
            vestra_core::update_task(
                connection,
                id,
                task.title.clone(),
                task.description.clone(),
                priority,
                task.owner.clone(),
                task.estimate.clone(),
                task.requirement.clone(),
                project,
                sprint,
                task.due_date,
                task.start_date,
                task.recurrence_anchor,
            )?;
        }
    }
    let next = newest(connection)?;
    Ok(State::Edited {
        status: task.status,
        completed: task.completed_at,
        priority: task.priority,
        project: task.project_id,
        sprint: task.sprint_id,
        next: (next > last).then_some(next),
    })
}

/// Saves a task with its due date changed and everything else as it is.
fn reschedule(
    connection: &rusqlite::Connection,
    task: &Task,
    due: Option<i64>,
    start: Option<i64>,
    anchor: Option<i64>,
) -> Result<Task, String> {
    vestra_core::update_task(
        connection,
        task.id,
        task.title.clone(),
        task.description.clone(),
        task.priority.clone(),
        task.owner.clone(),
        task.estimate.clone(),
        task.requirement.clone(),
        task.project_id,
        task.sprint_id,
        due,
        start,
        anchor,
    )
}

/// The loose canvas items flowed into rows, as React's Canvas tool does.
pub fn flow(items: &[(i64, f64, f64, f64, f64)]) -> Vec<(i64, f64, f64)> {
    let mut items = items.to_vec();
    items.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.total_cmp(&b.1)));
    let (mut x, mut y, mut tall) = (40.0, 40.0, 0.0_f64);
    let mut moves = Vec::new();
    for (id, _, _, w, h) in items {
        if x > 40.0 && x + w > 1240.0 {
            (x, y, tall) = (40.0, y + tall + 24.0, 0.0);
        }
        moves.push((id, x, y));
        x += w + 24.0;
        tall = tall.max(h);
    }
    moves
}

fn accept(s: &mut App, at: usize) {
    let Some(act) = s.chat.acts.get(at).cloned() else {
        return;
    };
    if act.state != State::Pending {
        return;
    }
    let project = super::bot_view::scope(s);
    if let Some(id) = project {
        let permitted = match &act.kind {
            Kind::Split { parent: task, .. }
            | Kind::Schedule { task, .. }
            | Kind::Edit { task, .. } => s
                .store
                .task(*task)
                .is_some_and(|task| task.project_id == Some(id)),
            Kind::Tidy { .. } => false,
            Kind::Create { .. } | Kind::Note { .. } => s.store.projects.iter().any(|p| p.id == id),
        } && !matches!(act.kind, Kind::Edit { set: Set::Project(to), .. } if to != id);
        if !permitted {
            s.chat.error = Some(t("This project is unavailable.").into());
            return;
        }
    }
    let done: Result<State, String> = match &act.kind {
        Kind::Create {
            priority,
            due,
            repeat,
            project: home,
            remind,
        } => {
            let project = project.or(*home);
            let remind = due.filter(|_| *remind);
            let words = act.title.clone();
            let (title, priority, due, repeat) =
                (act.title.clone(), priority.clone(), *due, repeat.clone());
            s.store
                .write(move |connection| {
                    let task = vestra_core::create_task(
                        connection,
                        title,
                        t("Created by Vestra Bot after approval.").to_owned(),
                        priority,
                        project,
                        None,
                    )?;
                    if due.is_some() {
                        reschedule(connection, &task, due, None, None)?;
                    }
                    if !repeat.is_empty() {
                        vestra_core::set_task_recurrence(connection, task.id, repeat.clone())?;
                    }
                    Ok(State::Made(vec![task.id]))
                })
                .ok_or(())
                .map_err(|()| s.store.error.clone().unwrap_or_default())
                .map(|state| match (state, remind) {
                    (State::Made(ids), Some(at)) => {
                        match super::notch::remind_about(s, words, at, project) {
                            Some(reminder) => State::Reminded(ids[0], reminder),
                            None => State::Made(ids),
                        }
                    }
                    (state, _) => state,
                })
        }
        Kind::Note {
            project: home,
            body,
        } => {
            let (title, body, project) = (act.title.clone(), body.clone(), project.or(*home));
            s.store
                .write(|db| {
                    let folder = "Inbox".to_owned();
                    vestra_core::create_note(db, title, folder, String::new(), body, None, project)
                })
                .map(|note| State::Noted(note.id))
                .ok_or_else(|| s.store.error.clone().unwrap_or_default())
        }
        Kind::Edit { task, set } => {
            let (id, set) = (*task, set.clone());
            s.store
                .write(move |connection| edit(connection, id, &set))
                .ok_or_else(|| s.store.error.clone().unwrap_or_default())
        }
        Kind::Split { parent, parts } => {
            let (parent, parts) = (*parent, parts.clone());
            s.store
                .write(move |connection| {
                    let mut made = Vec::new();
                    for part in parts {
                        made.push(vestra_core::create_subtask(connection, parent, part)?.id);
                    }
                    Ok(State::Made(made))
                })
                .ok_or(())
                .map_err(|()| s.store.error.clone().unwrap_or_default())
        }
        Kind::Schedule { task, due } => {
            let (id, due) = (*task, *due);
            s.store
                .write(move |connection| {
                    let task = vestra_core::get_task(connection, id)?;
                    reschedule(connection, &task, Some(due), task.start_date, None)?;
                    Ok(State::Scheduled {
                        due: task.due_date,
                        start: task.start_date,
                        anchor: task.recurrence_anchor,
                    })
                })
                .ok_or_else(|| s.store.error.clone().unwrap_or_default())
        }
        Kind::Tidy { canvas } => {
            let canvas = *canvas;
            s.store
                .write(move |connection| {
                    let loose: Vec<_> = vestra_core::list_canvas_items(connection, canvas)?
                        .into_iter()
                        .filter(|item| matches!(item.kind.as_str(), "sticky" | "text" | "shape"))
                        .collect();
                    if loose.is_empty() {
                        return Err(t("No loose Canvas items need alignment.").to_owned());
                    }
                    let places: Vec<_> = loose
                        .iter()
                        .map(|item| (item.id, item.x, item.y, item.w, item.h))
                        .collect();
                    vestra_core::move_canvas_items(connection, &flow(&places))?;
                    Ok(State::Tidied(
                        places.iter().map(|item| (item.0, item.1, item.2)).collect(),
                    ))
                })
                .ok_or_else(|| s.store.error.clone().unwrap_or_default())
        }
    };
    match done {
        Ok(state) => {
            s.chat.acts[at].state = state;
            s.chat.plan = super::assistant_plan::applied(&act.kind);
            (s.chat.said, s.chat.error) = (Some(t("Workspace change applied").to_owned()), None);
            super::assistant::save_chats(s);
        }
        Err(error) => s.chat.error = Some(t(&error).to_owned()),
    }
}

pub fn undo(s: &mut App, at: usize) {
    let Some(act) = s.chat.acts.get(at).cloned() else {
        return;
    };
    let undone = match (act.state, act.kind) {
        (State::Made(ids), _) => s
            .store
            .write(move |connection| {
                for id in ids {
                    vestra_core::archive_task(connection, id)?;
                }
                Ok(())
            })
            .is_some(),
        (State::Reminded(task, reminder), _) => {
            super::notch::remove_reminder(s, reminder);
            s.store.write(move |connection| vestra_core::archive_task(connection, task)).is_some()
        }
        (State::Noted(id), _) => s
            .store
            .write(move |connection| vestra_core::delete_note(connection, id))
            .is_some(),
        (State::Edited { status, completed, priority, project, sprint, next }, Kind::Edit { task, set }) => s
            .store
            .write(move |connection| {
                vestra_core::immediate_write(connection, |tx| {
                    // Only what the card changed goes back. The user may have edited the rest since.
                    let done = match &set {
                        Set::Status(_) => tx.execute(
                            "UPDATE tasks SET status=?1,completed_at=?2,updated_at=unixepoch() WHERE id=?3",
                            rusqlite::params![status, completed, task],
                        ),
                        Set::Priority(_) => tx.execute(
                            "UPDATE tasks SET priority=?1,updated_at=unixepoch() WHERE id=?2",
                            rusqlite::params![priority, task],
                        ),
                        Set::Project(_) => tx.execute(
                            "UPDATE tasks SET project_id=?1,sprint_id=?2,updated_at=unixepoch() WHERE id=?3",
                            rusqlite::params![project, sprint, task],
                        ),
                        Set::Trash => tx.execute(
                            "UPDATE tasks SET deleted_at=NULL,updated_at=unixepoch() WHERE id=?1",
                            [task],
                        ),
                    };
                    done.map_err(|e| e.to_string())?;
                    next.map_or(Ok(()), |id| vestra_core::delete_task(tx, id))
                })
            })
            .is_some(),
        (State::Scheduled { due, start, anchor }, Kind::Schedule { task, .. }) => s
            .store
            .write(move |connection| {
                let task = vestra_core::get_task(connection, task)?;
                reschedule(connection, &task, due, start, anchor)
            })
            .is_some(),
        (State::Tidied(places), _) => s
            .store
            .write(move |connection| vestra_core::move_canvas_items(connection, &places))
            .is_some(),
        _ => return,
    };
    if undone {
        s.chat.acts[at].state = State::Undone;
        s.chat.said = Some(t("Change undone").to_owned());
        super::assistant::save_chats(s);
    }
}

/// The card under an answer that proposed a change.
pub fn card(s: &App, turn: usize, k: &Kit) -> Option<El> {
    let c = &k.c;
    let at = s.chat.acts.iter().position(|act| act.turn == turn)?;
    let act = &s.chat.acts[at];
    let (state, name, rights): (&str, &str, [&str; 2]) = (
        match act.state {
            State::Pending => "Approval required",
            State::Dismissed => "Dismissed",
            State::Undone => "Undone",
            _ => "Applied",
        },
        match act.kind {
            Kind::Create { .. } => "Create a task",
            Kind::Note { .. } => "Create note",
            Kind::Edit {
                set: Set::Trash, ..
            } => "Move to Trash",
            Kind::Edit { .. } => "Change task",
            Kind::Split { .. } => "Split task",
            Kind::Schedule { .. } => "Schedule task",
            Kind::Tidy { .. } => "Canvas tool",
        },
        match act.kind {
            Kind::Create { .. } => ["read workspace", "create task"],
            Kind::Note { .. } => ["read workspace", "create note"],
            Kind::Edit { .. } => ["read workspace", "change task"],
            Kind::Split { .. } => ["read workspace", "create subtasks"],
            Kind::Schedule { .. } => ["read workspace", "update schedule"],
            Kind::Tidy { .. } => ["read canvas", "update canvas layout"],
        },
    );
    let note = |words: String| text(words).font(face(12.0, 400.0)).color(c.text_faint);
    let mut body = col()
        .key(format!("chat-act-{turn}"))
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(12.0)
        .radius(12.0)
        .border(1.0, c.border_muted)
        .fill(crate::ui::sunk(k))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(t(name))
                        .font(face(13.0, 500.0))
                        .color(c.text_muted)
                        .grow(1.0)
                        .w(0.0),
                )
                .child(crate::ui::pill(
                    t(state),
                    match act.state {
                        State::Pending => Some(crate::ui::rgb("#edbe5a")),
                        State::Dismissed | State::Undone => None,
                        _ => Some(crate::ui::rgb("#4fcf8c")),
                    },
                    k,
                )),
        )
        .child(
            text(act.title.clone())
                .font(face(14.0, 500.0))
                .color(c.text_base)
                .wrap(),
        )
        .child(
            rights.iter().fold(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(note(t("Permissions").to_owned())),
                |line, right| line.child(square_chip(t(right).to_owned(), k)),
            ),
        );
    let when = |at: i64| {
        Local
            .timestamp_opt(at, 0)
            .single()
            .map(super::date_picker::stamp)
            .unwrap_or_default()
    };
    match &act.kind {
        Kind::Split { parts, .. } => {
            body = body.child(note(format!("{}: {}", t("Subtasks"), parts.join(" · "))).wrap());
        }
        Kind::Create {
            priority,
            due,
            repeat,
            project,
            remind,
        } => {
            let mut chips = row().gap(5.0).flex_wrap().child(square_chip(
                crate::ui::priority_label(priority).to_owned(),
                k,
            ));
            if let Some(name) = s.store.project_name(*project) {
                chips = chips.child(square_chip(name.to_owned(), k));
            }
            if *remind {
                chips = chips.child(square_chip(t("With a reminder").to_owned(), k));
            }
            if let Some(due) = due {
                chips = chips.child(square_chip(when(*due), k));
            }
            if !repeat.is_empty() {
                chips = chips.child(square_chip(t("Repeats {0}").replace("{0}", repeat), k));
            }
            body = body.child(chips);
        }
        Kind::Schedule { due, .. } => body = body.child(row().child(square_chip(when(*due), k))),
        Kind::Note {
            project,
            body: words,
        } => {
            if let Some(name) = s.store.project_name(*project) {
                body = body.child(row().child(square_chip(name.to_owned(), k)));
            }
            if !words.is_empty() {
                body = body.child(note(words.chars().take(240).collect()).wrap());
            }
        }
        Kind::Edit { set, .. } => {
            let to = match set {
                Set::Status(to) => super::bot_requests::status_words(to).to_owned(),
                Set::Priority(to) => {
                    t("{0} priority").replace("{0}", &crate::ui::priority_label(to).to_lowercase())
                }
                Set::Project(to) => t("project {0}")
                    .replace("{0}", s.store.project_name(Some(*to)).unwrap_or_default()),
                Set::Trash => t("Trash").to_owned(),
            };
            body = body.child(row().child(square_chip(t("Becomes: {0}").replace("{0}", &to), k)));
        }
        Kind::Tidy { .. } => {}
    }
    let foot = match act.state {
        State::Pending => row()
            .gap(6.0)
            .child(
                btn(Some(&crate::ui::CHECK), t("Accept"), Look::Primary, true, k)
                    .key(format!("chat-act-accept-{turn}"))
                    .on_press(move |s: &mut App| accept(s, at)),
            )
            .child(
                btn(None, t("Dismiss"), Look::Outline, true, k)
                    .key(format!("chat-act-dismiss-{turn}"))
                    .on_press(move |s: &mut App| {
                        if let Some(act) = s.chat.acts.get_mut(at) {
                            act.state = State::Dismissed;
                        }
                        super::assistant::save_chats(s);
                    }),
            ),
        State::Dismissed | State::Undone => return Some(body),
        _ => rune::col()
            .w_full()
            .gap(6.0)
            .child(
                row().child(
                    btn(None, t("Undo"), Look::Outline, true, k)
                        .key(format!("chat-act-undo-{turn}"))
                        .on_press(move |s: &mut App| undo(s, at)),
                ),
            )
            .child(
                note(t("Undo restores the prior workspace state where possible.").to_owned())
                    .wrap(),
            ),
    };
    Some(body.child(foot))
}

#[cfg(test)]
pub(super) fn accept_for_review(s: &mut App, at: usize) {
    accept(s, at);
}

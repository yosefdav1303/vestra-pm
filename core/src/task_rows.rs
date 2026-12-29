//! Tasks that arrive as rows of a file. One import writes all its rows in the caller's
//! transaction, and keeps what it needs to take every one of them back.

use rusqlite::{params, Connection, Transaction};

use crate::{
    add_task_activity, get_task, normalized_recurrence, now_unix, set_status_in,
    set_task_recurrence, transition_allowed, update_task, Task,
};

/// The fields of a task that a row holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskRow {
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub owner: String,
    pub estimate: String,
    pub duration_minutes: Option<i64>,
    pub requirement: String,
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
    pub start_date: Option<i64>,
    pub due_date: Option<i64>,
    pub recurrence: String,
}

impl From<&Task> for TaskRow {
    fn from(task: &Task) -> TaskRow {
        TaskRow {
            title: task.title.clone(),
            description: task.description.clone(),
            status: task.status.clone(),
            priority: task.priority.clone(),
            owner: task.owner.clone(),
            estimate: task.estimate.clone(),
            duration_minutes: task.duration_minutes,
            requirement: task.requirement.clone(),
            project_id: task.project_id,
            sprint_id: task.sprint_id,
            start_date: task.start_date,
            due_date: task.due_date,
            recurrence: task.recurrence.clone(),
        }
    }
}

/// What an import made and changed, each task as the import left it.
#[derive(Debug, Default)]
pub struct TaskImport {
    pub made: Vec<Task>,
    /// Each changed task as it was, then as the import left it.
    pub changed: Vec<(Task, Task)>,
    pub projects: Vec<i64>,
    pub sprints: Vec<i64>,
}

pub fn insert_task_row(tx: &Transaction<'_>, row: &TaskRow) -> Result<Task, String> {
    let title = row.title.trim();
    if title.is_empty() {
        return Err("A task needs a title".to_string());
    }
    if !matches!(
        row.status.as_str(),
        "backlog" | "todo" | "in_progress" | "review" | "done" | "cancelled"
    ) {
        return Err("Unsupported task status".to_string());
    }
    let recurrence = normalized_recurrence(&row.recurrence)?;
    let now = now_unix();
    let anchor = (!recurrence.is_empty()).then(|| row.due_date.unwrap_or(now));
    tx.execute(
        "INSERT INTO tasks(title, description, status, priority, owner, estimate, duration_minutes, requirement, project_id, sprint_id, start_date, due_date, recurrence, recurrence_anchor, completed_at, needs_triage, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0, ?16, ?16)",
        params![
            title,
            row.description,
            row.status,
            row.priority,
            row.owner,
            row.estimate,
            row.duration_minutes,
            row.requirement,
            row.project_id,
            row.sprint_id,
            row.start_date,
            row.due_date,
            recurrence,
            anchor,
            (row.status == "done").then_some(now),
            now
        ],
    )
    .map_err(|error| error.to_string())?;
    let id = tx.last_insert_rowid();
    add_task_activity(tx, id, "Task created")?;
    get_task(tx, id)
}

/// Writes the row over `before`, and refuses when the task is no longer as it was then.
pub fn change_task_row(
    tx: &Transaction<'_>,
    before: &Task,
    row: &TaskRow,
) -> Result<Task, String> {
    let id = before.id;
    if get_task(tx, id)? != *before {
        return Err("Task changed. Review it again.".to_string());
    }
    let row = row.clone();
    update_task(
        tx,
        id,
        row.title,
        row.description,
        row.priority,
        row.owner,
        row.estimate,
        row.requirement,
        row.project_id,
        row.sprint_id,
        row.due_date,
        row.start_date,
        None,
    )?;
    tx.execute(
        "UPDATE tasks SET duration_minutes = ?1 WHERE id = ?2",
        params![row.duration_minutes, id],
    )
    .map_err(|error| error.to_string())?;
    if row.recurrence != before.recurrence {
        set_task_recurrence(tx, id, row.recurrence)?;
    }
    if row.status != before.status {
        // A row may name any status. The board reaches some of them in more than one move.
        let mut now = before.status.clone();
        for step in ["todo", "in_progress"] {
            if !transition_allowed(&now, &row.status) && transition_allowed(&now, step) {
                now = set_status_in(tx, id, step.to_string())?.status;
            }
        }
        set_status_in(tx, id, row.status)?;
    }
    add_task_activity(tx, id, "Changed from an Excel file")?;
    get_task(tx, id)
}

/// Takes an import back: new tasks go to Trash and changed ones get their old fields. A task
/// that was changed again since stays as it is. Says how many went back and how many stayed.
pub fn undo_task_import(
    connection: &mut Connection,
    import: &TaskImport,
) -> Result<(usize, usize), String> {
    let tx = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let same = |task: &Task| get_task(&tx, task.id).is_ok_and(|now| now == *task);
    let (mut back, mut left) = (0, 0);
    for task in &import.made {
        if !same(task) {
            left += 1;
            continue;
        }
        tx.execute(
            "UPDATE tasks SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
            params![now_unix(), task.id],
        )
        .map_err(|error| error.to_string())?;
        back += 1;
    }
    for (before, after) in &import.changed {
        if !same(after) {
            left += 1;
            continue;
        }
        if before.status != "done" && after.status == "done" && !after.recurrence.is_empty() {
            // Finishing a repeating task made its next one. An untouched one goes with it.
            tx.execute(
                "UPDATE tasks SET status = 'cancelled', updated_at = ?1 WHERE recurring_parent_id = ?2 AND status IN ('backlog', 'todo') AND created_at >= ?3 AND updated_at = created_at",
                params![
                    now_unix(),
                    after.id,
                    after.completed_at.unwrap_or_default().saturating_sub(2)
                ],
            )
            .map_err(|error| error.to_string())?;
        }
        tx.execute(
            "UPDATE tasks SET title = ?1, description = ?2, status = ?3, priority = ?4, owner = ?5, estimate = ?6, duration_minutes = ?7, requirement = ?8, project_id = ?9, sprint_id = ?10, start_date = ?11, due_date = ?12, recurrence = ?13, recurrence_anchor = ?14, completed_at = ?15, needs_triage = ?16, updated_at = ?17 WHERE id = ?18",
            params![
                before.title,
                before.description,
                before.status,
                before.priority,
                before.owner,
                before.estimate,
                before.duration_minutes,
                before.requirement,
                before.project_id,
                before.sprint_id,
                before.start_date,
                before.due_date,
                before.recurrence,
                before.recurrence_anchor,
                before.completed_at,
                before.needs_triage,
                before.updated_at,
                before.id
            ],
        )
        .map_err(|error| error.to_string())?;
        add_task_activity(&tx, before.id, "Excel import undone")?;
        back += 1;
    }
    for id in &import.sprints {
        tx.execute(
            "DELETE FROM sprints WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM tasks WHERE sprint_id = ?1 AND deleted_at IS NULL)
             AND NOT EXISTS (SELECT 1 FROM file_assets WHERE sprint_id = ?1)",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    }
    for id in &import.projects {
        tx.execute(
            "DELETE FROM projects WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM tasks WHERE project_id = ?1 AND deleted_at IS NULL)
             AND NOT EXISTS (SELECT 1 FROM sprints WHERE project_id = ?1)
             AND NOT EXISTS (SELECT 1 FROM notes WHERE project_id = ?1)
             AND NOT EXISTS (SELECT 1 FROM file_assets WHERE project_id = ?1)",
            params![id],
        )
        .map_err(|error| error.to_string())?;
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok((back, left))
}

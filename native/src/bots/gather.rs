//! What a routine may read from the workspace: everything, or general items and one project when
//! it names that project. A bot limited to a project reads only that project.

use super::err;
use super::routine::Ask;
use chrono::{DateTime, Local, TimeZone};
use rusqlite::{Connection, params};

const TASKS: usize = 40;
const NOTES: usize = 6;
const NOTE: usize = 1200;
const BUDGET: usize = 20_000;

fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= most {
        return text.to_owned();
    }
    format!("{}…", text.chars().take(most).collect::<String>())
}

/// Words long enough to say what a note is about.
fn topics(what: &str) -> Vec<String> {
    const COMMON: &[&str] = &[
        "yang", "untuk", "dengan", "dari", "pada", "tolong", "please", "with", "from", "that",
        "this", "about", "tentang", "saja", "buat", "buatkan", "ringkas", "ringkasan", "summary",
        "summarize", "draft", "write", "tulis", "tugas", "task", "tasks", "catatan", "notes",
        "note", "proyek", "project", "progres", "progress",
    ];
    what.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 3 && !COMMON.contains(word))
        .map(str::to_owned)
        .collect()
}

/// The open tasks, what was finished in the last week, and matching notes as plain data.
/// The second value lists the tasks, so the report can lead back to them.
pub(super) fn read(
    db: &Connection,
    ask: &Ask,
    bot: i64,
    project: Option<i64>,
    now: DateTime<Local>,
) -> Result<(String, Vec<i64>), String> {
    // Only a bot for the whole workspace may add general items.
    let only: bool = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM bots WHERE id=? AND project IS NOT NULL)",
            [bot],
            |r| r.get(0),
        )
        .map_err(err)?;
    let all = ask.all && project.is_none() && !only;
    let limited = "((?3 AND (project_id IS NULL OR project_id IN (SELECT id FROM projects WHERE status<>'archived')))
        OR (project_id IS NULL AND ?2=0) OR project_id=?1)";
    let mut parts = Vec::new();
    let mut ids = Vec::new();
    let tasks: Vec<(i64, String)> = db
        .prepare(&format!(
            "SELECT id,title,status,priority,due_date,substr(description,1,300),
                (SELECT name FROM projects WHERE id=project_id) FROM tasks
             WHERE deleted_at IS NULL AND {limited} AND status<>'cancelled'
               AND (status<>'done' OR coalesce(completed_at,updated_at)>=?4)
             ORDER BY status='done',due_date IS NULL,due_date,updated_at DESC LIMIT {TASKS}"
        ))
        .map_err(err)?
        .query_map(params![project, only, all, now.timestamp() - 7 * 86_400], |r| {
            let title: String = r.get(1)?;
            let (status, priority): (String, String) = (r.get(2)?, r.get(3)?);
            let due = r
                .get::<_, Option<i64>>(4)?
                .and_then(|at| Local.timestamp_opt(at, 0).single())
                .map(|at| format!(", due {}", at.format("%Y-%m-%d")))
                .unwrap_or_default();
            let about = r.get::<_, String>(5)?.replace(['\n', '\r'], " ");
            let about = if about.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", about.trim())
            };
            let title = title.replace(['\n', '\r'], " ");
            let place = r.get::<_, Option<String>>(6)?.map(|name| format!(", project {name}")).unwrap_or_default();
            Ok((r.get(0)?, format!("- {title} ({status}, {priority}{due}{place}){about}")))
        })
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)?;
    if !tasks.is_empty() {
        let lines: Vec<_> = tasks.iter().map(|(_, line)| line.as_str()).collect();
        parts.push(format!("[tasks]\n{}", lines.join("\n")));
        ids.extend(tasks.iter().map(|(id, _)| *id));
    }
    if tasks.len() == TASKS {
        let open: i64 = db
            .query_row(
                &format!("SELECT count(*) FROM tasks WHERE deleted_at IS NULL AND {limited} AND status NOT IN ('done','cancelled')"),
                params![project, only, all],
                |r| r.get(0),
            )
            .map_err(err)?;
        parts.push(format!("[not included] The user has {open} open tasks in all. Only the {TASKS} with the nearest dates are listed."));
    }
    if project.is_none() && !only && !all {
        let (open, late): (i64, i64) = db
            .query_row(
                "SELECT count(*),coalesce(sum(due_date<?),0) FROM tasks WHERE deleted_at IS NULL
                 AND project_id IS NOT NULL AND status NOT IN ('done','cancelled')",
                [now.timestamp()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        if open > 0 {
            // Without this the report could say that nothing is late.
            parts.push(format!(
                "[not included] {open} open tasks belong to projects, {late} of them overdue. This routine may not read them. When you report on tasks, say these numbers and that the user can choose a project in the routine."
            ));
        }
    }
    let topics = topics(&ask.what);
    let mut notes: Vec<(usize, i64, String, String)> = db
        .prepare(&format!(
            "SELECT title,body,updated_at,project_id FROM notes
             WHERE deleted_at IS NULL AND {limited}"
        ))
        .map_err(err)?
        .query_map(params![project, only, all], |r| {
            let (title, body): (String, String) = (r.get(0)?, r.get(1)?);
            // Notes of the project the routine is about count without a matching word.
            let own = project.is_some() && r.get::<_, Option<i64>>(3)?.is_some();
            let text = format!("{title}\n{body}").to_lowercase();
            let hits = topics.iter().filter(|word| text.contains(word.as_str())).count();
            Ok((hits * 2 + usize::from(own), r.get(2)?, title, body))
        })
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)?;
    notes.retain(|note| note.0 > 0);
    notes.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
    for (_, _, title, body) in notes.iter().take(NOTES) {
        parts.push(format!("[note] {title}\n{}", cut(body, NOTE)));
    }
    Ok((cut(&parts.join("\n\n"), BUDGET), ids))
}

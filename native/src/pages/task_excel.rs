//! Tasks as an Excel workbook: a template to fill in, an export that can come back, and an
//! import that shows what it will do before anything is saved.

mod book;
mod cells;
mod dates;
mod plan;
mod shots;
mod view;

use vestra_core::{Project, Sprint, Task};

use crate::App;
use crate::i18n::{self, t};

pub use shots::prepare as excel_shots;
pub use view::{ExcelView, dialog as excel_dialog};
pub(super) use view::{Place, button, notice};

/// The most tasks one file may hold.
const MOST: usize = 5_000;
/// Excel holds 32,767 characters in a cell. A longer description is cut a little before that.
const LONGEST: usize = 32_000;
/// The first cell of the hidden sheet that says where a file came from.
const MARK: &str = "vestra-tasks";
const HIDDEN: &str = "_vestra";
/// The number of this workspace, so the task numbers of another one are never taken for its own.
const WORKSPACE: &str = "excel.workspace";

/// The columns of the sheet, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Id,
    Title,
    Status,
    Priority,
    Project,
    Sprint,
    Owner,
    Start,
    Due,
    Points,
    Duration,
    Repeat,
    Requirement,
    Description,
}

impl Field {
    const ALL: [Field; 14] = [
        Field::Id,
        Field::Title,
        Field::Status,
        Field::Priority,
        Field::Project,
        Field::Sprint,
        Field::Owner,
        Field::Start,
        Field::Due,
        Field::Points,
        Field::Duration,
        Field::Repeat,
        Field::Requirement,
        Field::Description,
    ];

    fn name(self) -> &'static str {
        t(self.source())
    }

    fn source(self) -> &'static str {
        match self {
            Field::Id => "ID",
            Field::Title => "Task",
            Field::Status => "Status",
            Field::Priority => "Priority",
            Field::Project => "Project",
            Field::Sprint => "Sprint",
            Field::Owner => "Owner",
            Field::Start => "Start date",
            Field::Due => "Due date",
            Field::Points => "Points",
            Field::Duration => "Duration (minutes)",
            Field::Repeat => "Repeat",
            Field::Requirement => "Requirement",
            Field::Description => "Description",
        }
    }

    /// Other headings people give the column.
    fn aliases(self) -> &'static [&'static str] {
        match self {
            Field::Id => &["kode", "code", "task id"],
            Field::Title => &["title", "name", "judul", "tugas", "nama tugas", "nama task"],
            Field::Status => &[],
            Field::Priority => &["prioritas"],
            Field::Project => &["proyek"],
            Field::Sprint => &[],
            Field::Owner => &["pic", "assignee", "penanggung jawab"],
            Field::Start => &["start", "mulai"],
            Field::Due => &["due", "deadline", "tenggat"],
            Field::Points => &["story points", "estimate"],
            Field::Duration => &["minutes", "menit"],
            Field::Repeat => &["recurrence", "berulang"],
            Field::Requirement => &["req"],
            Field::Description => &["notes", "body", "catatan"],
        }
    }

    /// The column a heading names, in either language, with or without its star.
    fn of(heading: &str) -> Option<Field> {
        let heading = folded(heading);
        if heading.is_empty() {
            return None;
        }
        Field::ALL.into_iter().find(|field| {
            field.aliases().contains(&heading.as_str())
                || [false, true]
                    .into_iter()
                    .any(|id| i18n::speaking(Some(id), || folded(field.name())) == heading)
        })
    }
}

/// A heading without its star, its unit in brackets and its capitals.
fn folded(heading: &str) -> String {
    plain(heading.split('(').next().unwrap_or_default().trim_matches(['*', ' ']))
}

/// Words as they are compared: small letters with single spaces.
fn plain(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `TSK-007`, the number every task has, also when it shows a requirement code of its own.
fn code(id: i64) -> String {
    format!("TSK-{id:03}")
}

/// The choices of a column, as the key Vestra keeps and the word the file shows.
const STATUSES: [&str; 5] = crate::ui::STATUSES;
const PRIORITIES: [&str; 4] = ["urgent", "high", "medium", "low"];
const REPEATS: [(&str, &str); 4] =
    [("daily", "Daily"), ("weekdays", "Weekdays"), ("weekly", "Weekly"), ("monthly", "Monthly")];

fn repeat_name(key: &str) -> &'static str {
    REPEATS.iter().find(|(name, _)| *name == key).map_or("", |(_, words)| t(words))
}

/// What the workspace holds now, which a file is read against.
#[derive(Clone, Copy)]
struct World<'a> {
    tasks: &'a [Task],
    projects: &'a [Project],
    sprints: &'a [Sprint],
    trash: &'a [i64],
    workspace: &'a str,
}

impl World<'_> {
    fn project(&self, id: Option<i64>) -> &str {
        self.projects.iter().find(|project| Some(project.id) == id).map_or("", |project| project.name.as_str())
    }

    fn sprint(&self, id: Option<i64>) -> &str {
        self.sprints.iter().find(|sprint| Some(sprint.id) == id).map_or("", |sprint| sprint.name.as_str())
    }
}

fn with_world<T>(s: &App, work: impl FnOnce(World<'_>) -> T) -> T {
    let trash: Vec<i64> = s.store.trash.iter().filter(|item| !item.note).map(|item| item.id).collect();
    let workspace = s.store.setting(WORKSPACE).unwrap_or_default();
    work(World {
        tasks: &s.store.tasks,
        projects: &s.store.projects,
        sprints: &s.store.sprints,
        trash: &trash,
        workspace: &workspace,
    })
}

#[cfg(test)]
#[path = "task_excel_tests.rs"]
mod tests;

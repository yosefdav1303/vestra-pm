//! What a workbook would do to the workspace, row by row, before anything is saved.

use std::collections::HashMap;

use chrono::{Local, TimeZone};
use vestra_core::{Task, TaskImport, TaskRow};

use super::cells::{Book, Cell, Sheet};
use super::{Field, HIDDEN, MARK, MOST, PRIORITIES, REPEATS, STATUSES, World, code, dates, plain};
use crate::i18n::{self, t};
use crate::pages::{calendar, date_picker, estimate, planning};
use crate::ui;

/// A row that has something in it, one cell for each field.
pub(super) struct Line {
    pub number: u32,
    cells: Vec<Cell>,
}

/// Which workspace wrote the file, and when each of its tasks had last changed then.
struct Origin {
    workspace: String,
    seen: HashMap<i64, i64>,
}

pub(super) struct File {
    pub lines: Vec<Line>,
    /// The fields that have a column, in the order of `Field::ALL`.
    has: [bool; 14],
    /// Headings that Vestra has no field for.
    pub ignored: Vec<String>,
    origin: Option<Origin>,
    since_1904: bool,
}

fn shown(cell: &Cell) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(words) | Cell::Error(words) => words.trim().to_owned(),
        Cell::Number(number) => number.to_string(),
        Cell::Bool(on) => (if *on { "TRUE" } else { "FALSE" }).to_owned(),
    }
}

/// The columns a row names, when it is the heading row: each field's place, and the rest.
fn heading(line: &super::cells::Line) -> Option<([Option<usize>; 14], Vec<String>)> {
    let mut places = [None; 14];
    let mut other = Vec::new();
    for (place, cell) in &line.cells {
        let words = shown(cell);
        match Field::of(&words) {
            Some(field) if places[field as usize].is_none() => places[field as usize] = Some(*place),
            _ => other.push(words),
        }
    }
    let known = places.iter().flatten().count();
    (places[Field::Title as usize].is_some() && (known > 1 || line.cells.len() == 1)).then_some((places, other))
}

fn origin(sheet: &Sheet) -> Option<Origin> {
    let cell = |line: &super::cells::Line, place: usize| {
        line.cells.iter().find(|(at, _)| *at == place).map(|(_, cell)| cell.clone()).unwrap_or_default()
    };
    if shown(&cell(sheet.lines.first()?, 0)) != MARK {
        return None;
    }
    let workspace = shown(&cell(sheet.lines.get(1)?, 1));
    let seen = sheet.lines.iter().filter_map(|line| match (cell(line, 6), cell(line, 7)) {
        (Cell::Number(id), Cell::Number(at)) => Some((id as i64, at as i64)),
        _ => None,
    });
    Some(Origin { workspace, seen: seen.collect() })
}

/// Finds the task sheet of a workbook: the one whose heading row names the most columns.
pub(super) fn open(book: Book) -> Result<File, String> {
    let origin = book.sheets.iter().find(|sheet| sheet.name == HIDDEN).and_then(origin);
    let mut best: Option<(usize, &Sheet, usize, [Option<usize>; 14], Vec<String>)> = None;
    for sheet in book.sheets.iter().filter(|sheet| sheet.name != HIDDEN) {
        for (at, line) in sheet.lines.iter().take(15).enumerate() {
            if let Some((places, other)) = heading(line) {
                let known = places.iter().flatten().count();
                if best.as_ref().is_none_or(|best| known > best.0) {
                    best = Some((known, sheet, at, places, other));
                }
                break;
            }
        }
    }
    let Some((_, sheet, at, places, ignored)) = best else {
        return Err(t("This file does not follow the Vestra template: no “Task” column was found.").to_owned());
    };
    let lines: Vec<Line> = sheet.lines[at + 1..]
        .iter()
        .map(|line| Line {
            number: line.number,
            cells: places
                .iter()
                .map(|place| {
                    place
                        .and_then(|place| line.cells.iter().find(|(at, _)| *at == place))
                        .map(|(_, cell)| cell.clone())
                        .unwrap_or_default()
                })
                .collect(),
        })
        .filter(|line| line.cells.iter().any(|cell| *cell != Cell::Empty))
        .collect();
    if lines.is_empty() {
        return Err(t("This file has no tasks yet. Fill in one task per row under the headings.").to_owned());
    }
    if lines.len() > MOST {
        return Err(t("This file has {0} rows. Import at most 5,000 at a time.")
            .replace("{0}", &lines.len().to_string()));
    }
    Ok(File {
        lines,
        has: places.map(|place| place.is_some()),
        ignored,
        origin,
        since_1904: book.since_1904,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    New,
    Change,
    Same,
    Error,
}

/// What one row of the file would do.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub line: u32,
    pub title: String,
    pub kind: Kind,
    /// Why the row cannot be saved, or why it waits for a tick.
    pub why: Vec<String>,
    /// Each field with what it held and what the file says.
    pub facts: Vec<(Field, String, String)>,
    /// Whether the row is ticked when the preview opens.
    pub on: bool,
    pub row: TaskRow,
    before: Option<Task>,
    new_project: Option<String>,
    new_sprint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Plan {
    pub items: Vec<Item>,
    /// Projects and sprints that the file names and the workspace does not have.
    pub missing: Vec<String>,
    /// The file came from another workspace, so its task numbers mean nothing here.
    pub foreign: bool,
}

impl Plan {
    pub fn count(&self, kind: Kind) -> usize {
        self.items.iter().filter(|item| item.kind == kind).count()
    }
}

/// One kind of line break, and no space around the whole.
pub(super) fn unlined(words: &str) -> String {
    words.replace("\r\n", "\n").replace('\r', "\n").trim().to_owned()
}

/// The words of a cell, or the old ones when they say the same.
fn kept(cell: &Cell, old: &str) -> String {
    let new = unlined(&shown(cell));
    // A long text was cut on its way into the cell, and still says the same.
    if new == super::book::storable(old) {
        old.to_owned()
    } else {
        new
    }
}

fn day_words(at: Option<i64>, with_time: bool) -> String {
    at.and_then(|at| ui::day_of(at).map(|day| (at, day))).map_or_else(String::new, |(at, day)| {
        let day = format!("{} {}", date_picker::short_day(day), chrono::Datelike::year(&day));
        if with_time { format!("{day}, {}", calendar::clock(at)) } else { day }
    })
}

/// The word of a choice in either language, or its own key.
fn choice<'a>(words: &str, keys: &[&'a str], name: impl Fn(&str) -> String) -> Option<&'a str> {
    let words = plain(&words.replace(['_', '-'], " "));
    keys.iter().copied().find(|key| {
        plain(&key.replace('_', " ")) == words
            || [false, true].into_iter().any(|id| i18n::speaking(Some(id), || plain(&name(key).replace('-', " "))) == words)
    })
}

fn status(words: &str) -> Option<&'static str> {
    const KEYS: [&str; 6] = ["backlog", "todo", "in_progress", "review", "done", "cancelled"];
    choice(words, &KEYS, |key| ui::status_label(key).to_owned()).or_else(|| match plain(words).as_str() {
        "to-do" | "belum" => Some("todo"),
        "doing" | "proses" | "dikerjakan" | "progress" => Some("in_progress"),
        "selesai" | "finished" | "completed" => Some("done"),
        "arsip" | "cancelled" | "canceled" | "batal" => Some("cancelled"),
        _ => None,
    })
}

fn listed(words: impl Iterator<Item = String>) -> String {
    words.collect::<Vec<_>>().join(", ")
}

struct Reader<'a> {
    file: &'a File,
    world: World<'a>,
    make_missing: bool,
    missing: Vec<String>,
}

impl Reader<'_> {
    fn cell<'l>(&self, line: &'l Line, field: Field) -> Option<&'l Cell> {
        self.file.has[field as usize].then(|| &line.cells[field as usize])
    }

    fn task_number(&self, line: &Line) -> Result<Option<i64>, String> {
        let words = match self.cell(line, Field::Id) {
            Some(cell) if *cell != Cell::Empty => shown(cell),
            _ => return Ok(None),
        };
        let number = plain(&words);
        let number = number.strip_prefix("tsk").unwrap_or(&number).trim_start_matches(['-', ' ', '#']);
        match number.parse::<i64>() {
            Ok(id) if id > 0 => Ok(Some(id)),
            _ => Err(t("“{0}” is not a Vestra ID. Leave the ID empty for a new task.").replace("{0}", &words)),
        }
    }

    /// The project a name means: the task's own first, then the one that is not archived.
    fn project(&mut self, name: &str, before: Option<&Task>, why: &mut Vec<String>) -> (Option<i64>, Option<String>) {
        let wanted = plain(name);
        if let Some(own) = before.and_then(|task| task.project_id)
            && plain(self.world.project(Some(own))) == wanted
        {
            return (Some(own), None);
        }
        let named: Vec<_> = self.world.projects.iter().filter(|project| plain(&project.name) == wanted).collect();
        let live: Vec<_> = named.iter().filter(|project| project.status != "archived").collect();
        match (live.as_slice(), named.is_empty()) {
            ([one], _) => return (Some(one.id), None),
            ([_, _, ..], _) => why.push(t("Several projects are named “{0}”. Give them different names first.").replace("{0}", name)),
            ([], false) => why.push(t("Project “{0}” is archived. Restore it first.").replace("{0}", name)),
            ([], true) => {
                self.miss(name);
                if self.make_missing {
                    return (None, Some(name.to_owned()));
                }
                why.push(t("There is no project “{0}” yet.").replace("{0}", name));
            }
        }
        (None, None)
    }

    fn sprint(
        &mut self,
        name: &str,
        before: Option<&Task>,
        project: (Option<i64>, Option<&String>),
        why: &mut Vec<String>,
    ) -> (Option<i64>, Option<String>) {
        let wanted = plain(name);
        if let Some(own) = before.and_then(|task| task.sprint_id)
            && plain(self.world.sprint(Some(own))) == wanted
        {
            return (Some(own), None);
        }
        let named: Vec<_> = self.world.sprints.iter().filter(|sprint| plain(&sprint.name) == wanted).collect();
        let (id, new) = project;
        let own: Vec<_> = named
            .iter()
            .filter(|sprint| match (id, new) {
                (Some(id), _) => sprint.project_id == Some(id),
                // A task without a project may join any sprint, as it may on the Scrum page.
                (None, None) => true,
                (None, Some(_)) => false,
            })
            .collect();
        let shared: Vec<_> = named.iter().filter(|sprint| sprint.project_id.is_none()).collect();
        match (own.as_slice(), shared.as_slice()) {
            ([one], _) | ([], [one]) => return (Some(one.id), None),
            ([], []) => {
                self.miss(name);
                if self.make_missing {
                    return (None, Some(name.to_owned()));
                }
                why.push(t("There is no sprint “{0}” yet.").replace("{0}", name));
            }
            _ => why.push(t("Several sprints are named “{0}”. Give them different names first.").replace("{0}", name)),
        }
        (None, None)
    }

    fn miss(&mut self, name: &str) {
        if !self.missing.iter().any(|other| plain(other) == plain(name)) {
            self.missing.push(name.to_owned());
        }
    }

    fn date(&self, field: Field, cell: &Cell, old: Option<i64>, why: &mut Vec<String>) -> Option<i64> {
        if *cell == Cell::Empty {
            return None;
        }
        let read = dates::read(cell, self.file.since_1904).and_then(|(day, time)| match time {
            Some(time) => {
                let at = Local.from_local_datetime(&day.and_time(time)).earliest()?.timestamp();
                // Excel keeps no seconds here, so the same minute is the same moment.
                Some(old.filter(|old| old.div_euclid(60) == at.div_euclid(60)).unwrap_or(at))
            }
            None => planning::on_date(day, old),
        });
        if read.is_none() {
            why.push(
                t("{0}: “{1}” is not a date Vestra can read. Write it like 2026-12-28 or 28/12/2026.")
                    .replace("{0}", field.name())
                    .replace("{1}", &shown(cell)),
            );
        }
        read
    }

    fn row(&mut self, line: &Line, before: Option<&Task>) -> Item {
        let mut why = Vec::new();
        let mut row = before.map_or_else(
            || TaskRow { status: "backlog".into(), priority: "medium".into(), ..TaskRow::default() },
            TaskRow::from,
        );
        for field in Field::ALL {
            if let Some(Cell::Error(error)) = self.cell(line, field) {
                why.push(t("{0} holds the Excel error {1}.").replace("{0}", field.name()).replace("{1}", error));
            }
        }
        let bad_choice = |field: Field, words: &str, choices: String| {
            t("{0}: “{1}” is not a choice. Use {2}.")
                .replace("{0}", field.name())
                .replace("{1}", words)
                .replace("{2}", &choices)
        };
        let readable = |cell: &&Cell| !matches!(cell, Cell::Error(_));
        let of = |reader: &Self, field: Field| reader.cell(line, field).filter(readable);

        if let Some(cell) = of(self, Field::Title) {
            // A title is one line wherever Vestra shows it.
            let title = kept(cell, &row.title);
            row.title = if title == row.title { title } else { title.split_whitespace().collect::<Vec<_>>().join(" ") };
            if row.title.trim().is_empty() {
                why.push(t("The task has no name.").to_owned());
            }
        }
        if let Some(cell) = of(self, Field::Status).filter(|cell| **cell != Cell::Empty) {
            match status(&shown(cell)) {
                Some(status) => row.status = status.to_owned(),
                None => why.push(bad_choice(
                    Field::Status,
                    &shown(cell),
                    listed(STATUSES.iter().map(|key| ui::status_name(key).to_owned())),
                )),
            }
        }
        if let Some(cell) = of(self, Field::Priority).filter(|cell| **cell != Cell::Empty) {
            match choice(&shown(cell), &PRIORITIES, |key| ui::priority_label(key).to_owned()) {
                Some(priority) => row.priority = priority.to_owned(),
                None => why.push(bad_choice(
                    Field::Priority,
                    &shown(cell),
                    listed(PRIORITIES.iter().map(|key| ui::priority_label(key).to_owned())),
                )),
            }
        }
        let (mut new_project, mut new_sprint) = (None, None);
        if let Some(cell) = of(self, Field::Project) {
            let name = shown(cell);
            (row.project_id, new_project) =
                if name.is_empty() { (None, None) } else { self.project(&name, before, &mut why) };
        }
        if let Some(cell) = of(self, Field::Sprint) {
            let name = shown(cell);
            (row.sprint_id, new_sprint) = if name.is_empty() {
                (None, None)
            } else {
                self.sprint(&name, before, (row.project_id, new_project.as_ref()), &mut why)
            };
        }
        if let Some(cell) = of(self, Field::Owner) {
            row.owner = kept(cell, &row.owner);
        }
        if let Some(cell) = of(self, Field::Requirement) {
            row.requirement = kept(cell, &row.requirement);
        }
        if let Some(cell) = of(self, Field::Description) {
            row.description = kept(cell, &row.description);
        }
        if let Some(cell) = of(self, Field::Start) {
            row.start_date = self.date(Field::Start, cell, row.start_date, &mut why);
        }
        if let Some(cell) = of(self, Field::Due) {
            row.due_date = self.date(Field::Due, cell, row.due_date, &mut why);
        }
        let dates = (row.start_date, row.due_date);
        if let (Some(start), Some(due)) = (dates.0.and_then(ui::day_of), dates.1.and_then(ui::day_of)) {
            if start > due && before.is_none_or(|task| (task.start_date, task.due_date) != dates) {
                why.push(t("The start date is after the due date.").to_owned());
            } else if start == due && dates.0 > dates.1 && before.is_none_or(|task| task.start_date != dates.0) {
                // A start has no time of its own here, so on one day it never passes the due time.
                row.start_date = dates.1;
            }
        }
        if let Some(cell) = of(self, Field::Duration) {
            // Some older tasks keep their duration as words in the estimate.
            let old = before.and_then(estimate::duration);
            let new = match cell {
                Cell::Empty => Some(None),
                Cell::Number(minutes) if minutes.fract() == 0.0 && (1.0..=525_600.0).contains(minutes) => Some(Some(*minutes as i64)),
                Cell::Text(words) => estimate::minutes(words).map(Some),
                _ => None,
            };
            match new {
                Some(new) if new == old => {}
                Some(new) => row.duration_minutes = new,
                None => why.push(
                    t("Duration: “{0}” is not a number of minutes. Write 90 for an hour and a half.")
                        .replace("{0}", &shown(cell)),
                ),
            }
        }
        if let Some(cell) = of(self, Field::Points) {
            let words = shown(cell).replace(',', ".");
            let new = estimate::points(&words);
            if !words.is_empty() && new.is_none() {
                why.push(t("Points: “{0}” is not a number.").replace("{0}", &shown(cell)));
            } else if new != estimate::points(&row.estimate) {
                row.estimate = new.map_or_else(String::new, |points| points.to_string());
            }
        }
        if let Some(cell) = of(self, Field::Repeat) {
            let words = shown(cell);
            let keys = REPEATS.map(|(key, _)| key);
            let never = matches!(plain(&words).as_str(), "" | "-" | "no" | "none" | "tidak" | "does not repeat" | "tidak berulang");
            match choice(&words, &keys, |key| super::repeat_name(key).to_owned()) {
                _ if never => row.recurrence.clear(),
                Some(repeat) => row.recurrence = repeat.to_owned(),
                None => why.push(bad_choice(Field::Repeat, &words, listed(keys.iter().map(|key| super::repeat_name(key).to_owned())))),
            }
        }

        let old = before.map(TaskRow::from).unwrap_or_default();
        let facts = self.facts(&old, &row, new_project.as_deref(), new_sprint.as_deref(), before.is_none());
        let kind = match (why.is_empty(), before) {
            (false, _) => Kind::Error,
            (true, None) => Kind::New,
            (true, Some(_)) if facts.is_empty() && old == row => Kind::Same,
            (true, Some(_)) => Kind::Change,
        };
        let title = if row.title.is_empty() { t("Untitled").to_owned() } else { row.title.clone() };
        Item {
            line: line.number,
            title,
            kind,
            why,
            facts,
            on: matches!(kind, Kind::New | Kind::Change),
            row,
            before: before.cloned(),
            new_project,
            new_sprint,
        }
    }

    /// The fields that differ, in words. A new task shows the ones it fills.
    fn facts(
        &self,
        old: &TaskRow,
        new: &TaskRow,
        new_project: Option<&str>,
        new_sprint: Option<&str>,
        fresh: bool,
    ) -> Vec<(Field, String, String)> {
        let words = |row: &TaskRow, field: Field| match field {
            Field::Id => String::new(),
            Field::Title => row.title.clone(),
            Field::Status if row.status.is_empty() => String::new(),
            Field::Status => ui::status_name(&row.status).to_owned(),
            Field::Priority if row.priority.is_empty() => String::new(),
            Field::Priority => ui::priority_label(&row.priority).to_owned(),
            Field::Project => self.world.project(row.project_id).to_owned(),
            Field::Sprint => self.world.sprint(row.sprint_id).to_owned(),
            Field::Owner => row.owner.clone(),
            Field::Start => day_words(row.start_date, false),
            Field::Due => day_words(row.due_date, true),
            Field::Points => row.estimate.clone(),
            Field::Duration => row.duration_minutes.map(estimate::format_minutes).unwrap_or_default(),
            Field::Repeat => super::repeat_name(&row.recurrence).to_owned(),
            Field::Requirement => row.requirement.clone(),
            Field::Description => row.description.clone(),
        };
        Field::ALL
            .into_iter()
            .filter(|field| !(fresh && *field == Field::Title))
            .filter_map(|field| {
                let before = words(old, field);
                let after = match field {
                    Field::Project if new_project.is_some() => new_project.unwrap_or_default().to_owned(),
                    Field::Sprint if new_sprint.is_some() => new_sprint.unwrap_or_default().to_owned(),
                    _ => words(new, field),
                };
                // Two projects can share a name, so a move between them shows as well.
                let moved = match field {
                    Field::Project => old.project_id != new.project_id,
                    Field::Sprint => old.sprint_id != new.sprint_id,
                    _ => false,
                };
                (before != after || (moved && !fresh)).then_some((field, before, after))
            })
            .collect()
    }
}

/// Reads the file against the workspace. Nothing is written.
pub(super) fn plan(file: &File, world: World<'_>, make_missing: bool) -> Plan {
    let foreign = file.origin.as_ref().is_some_and(|origin| origin.workspace != world.workspace);
    let mut reader = Reader { file, world, make_missing, missing: Vec::new() };
    let tasks: HashMap<i64, &Task> = world.tasks.iter().map(|task| (task.id, task)).collect();
    // Tasks by name and project, to notice a row that is already here or comes twice.
    let mut names: HashMap<(String, String), Vec<(Option<chrono::NaiveDate>, String)>> = HashMap::new();
    for task in world.tasks.iter().filter(|task| task.status != "cancelled") {
        names
            .entry((plain(&task.title), plain(world.project(task.project_id))))
            .or_default()
            .push((task.due_date.and_then(ui::day_of), t("Already in Vestra as {0}.").replace("{0}", &code(task.id))));
    }
    let mut numbers: HashMap<i64, u32> = HashMap::new();
    let mut items = Vec::with_capacity(file.lines.len());
    for line in &file.lines {
        let mut lost = None;
        let mut before = None;
        match reader.task_number(line) {
            Ok(Some(id)) if !foreign => match (numbers.get(&id), tasks.get(&id)) {
                (Some(first), _) => lost = Some(t("{0} is on row {1} as well.").replace("{0}", &code(id)).replace("{1}", &first.to_string())),
                (None, Some(task)) => {
                    numbers.insert(id, line.number);
                    before = Some(*task);
                }
                (None, None) if world.trash.contains(&id) => {
                    lost = Some(t("{0} is in Trash. Restore it first, or empty the ID to add a new task.").replace("{0}", &code(id)));
                }
                (None, None) => lost = Some(t("{0} is not in this workspace. Empty the ID to add a new task.").replace("{0}", &code(id))),
            },
            Ok(_) => {}
            Err(error) => lost = Some(error),
        }
        let mut item = reader.row(line, before);
        if let Some(lost) = lost {
            item.kind = Kind::Error;
            item.on = false;
            item.why.insert(0, lost);
        }
        match item.kind {
            Kind::New => {
                let project = item.new_project.as_deref().unwrap_or_else(|| world.project(item.row.project_id));
                let due = item.row.due_date.and_then(ui::day_of);
                let twins = names.entry((plain(&item.title), plain(project))).or_default();
                if let Some((_, words)) = twins.iter().find(|(day, _)| *day == due || day.is_none() || due.is_none()) {
                    item.why.push(words.clone());
                    item.on = false;
                }
                twins.push((due, t("The same as row {0}.").replace("{0}", &line.number.to_string())));
            }
            Kind::Change => {
                let seen = before.and_then(|task| file.origin.as_ref()?.seen.get(&task.id).map(|seen| *seen < task.updated_at));
                if seen == Some(true) {
                    item.why.push(t("Changed in Vestra after this file was exported. Tick it to use the file's version.").to_owned());
                    item.on = false;
                }
            }
            _ => {}
        }
        items.push(item);
    }
    Plan { items, missing: reader.missing, foreign }
}

/// Saves the ticked rows together: either all of them, or none when one cannot be saved.
pub(super) fn apply(db: &mut rusqlite::Connection, items: &[Item]) -> Result<TaskImport, String> {
    let tx = db.transaction().map_err(|error| error.to_string())?;
    let mut done = TaskImport::default();
    let mut projects: HashMap<String, i64> = HashMap::new();
    let mut sprints: HashMap<(String, Option<i64>), i64> = HashMap::new();
    for item in items {
        let mut row = item.row.clone();
        if let Some(name) = &item.new_project {
            let id = match projects.get(&plain(name)) {
                Some(id) => *id,
                None => {
                    let id = vestra_core::create_project(&tx, name.clone(), String::new(), None)?.id;
                    done.projects.push(id);
                    projects.insert(plain(name), id);
                    id
                }
            };
            row.project_id = Some(id);
        }
        if let Some(name) = &item.new_sprint {
            let key = (plain(name), row.project_id);
            let id = match sprints.get(&key) {
                Some(id) => *id,
                None => {
                    let id = vestra_core::create_sprint(&tx, name.clone(), String::new(), row.project_id)?.id;
                    done.sprints.push(id);
                    sprints.insert(key, id);
                    id
                }
            };
            row.sprint_id = Some(id);
        }
        match &item.before {
            Some(before) => {
                let after = vestra_core::change_task_row(&tx, before, &row)?;
                done.changed.push((before.clone(), after));
            }
            None => done.made.push(vestra_core::insert_task_row(&tx, &row)?),
        }
    }
    tx.commit().map_err(|error| error.to_string())?;
    Ok(done)
}

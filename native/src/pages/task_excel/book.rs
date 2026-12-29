//! Writes the workbook: the task sheet, a guide, and a hidden sheet that remembers where the
//! file came from.

use umya_spreadsheet::{
    Coordinate, DataValidation, DataValidationValues, DataValidations, Pane, PaneStateValues, PaneValues,
    SheetStateValues, SheetView, SheetViews, Style, VerticalAlignmentValues, Workbook, Worksheet,
};
use vestra_core::Task;

use super::plan::unlined;
use super::{Field, HIDDEN, LONGEST, MARK, MOST, PRIORITIES, REPEATS, STATUSES, World, code, dates, repeat_name};
use crate::i18n::{is_indonesian, t};
use crate::pages::estimate;
use crate::ui;

const SHEET: &str = "Tasks";
const FONT: &str = "Calibri";
const HEAD: &str = "FF1F2937";
const QUIET: &str = "FF6B7280";
const BAND: &str = "FFF3F4F6";
const DAY: &str = "yyyy-mm-dd";
const MOMENT: &str = "yyyy-mm-dd hh:mm";
/// Excel's name for "this is text": whatever is typed there stays as typed.
const AS_TEXT: &str = "@";

/// The words as a cell can hold them: no characters XML refuses, and not past Excel's limit.
pub(super) fn storable(words: &str) -> String {
    let words = unlined(words);
    let mut left = LONGEST;
    let kept: String = words
        .chars()
        .filter(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
        .filter(|letter| !matches!(letter, '\u{fffe}' | '\u{ffff}'))
        .take_while(|letter| match left.checked_sub(letter.len_utf16()) {
            Some(rest) => {
                left = rest;
                true
            }
            None => false,
        })
        .collect();
    kept.trim().to_owned()
}

/// Excel reads `_x0041_` as the letter A, so words that look like it get a guard in front.
fn guarded(words: String) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words.as_str();
    while let Some(at) = rest.find("_x") {
        let tail = &rest.as_bytes()[at + 2..];
        let looks = tail.len() > 4 && tail[..4].iter().all(u8::is_ascii_hexdigit) && tail[4] == b'_';
        out.push_str(&rest[..at]);
        out.push_str(if looks { "_x005F_x" } else { "_x" });
        rest = &rest[at + 2..];
    }
    out + rest
}

enum Value {
    Nothing,
    Words(String),
    Number(f64),
}

fn value(task: &Task, field: Field, world: World<'_>) -> Value {
    let words = |words: &str| match storable(words) {
        words if words.is_empty() => Value::Nothing,
        words => Value::Words(words),
    };
    let moment = |at: Option<i64>, with_time: bool| {
        at.and_then(vestra_core::local_datetime)
            .map_or(Value::Nothing, |at| Value::Number(dates::serial(at, with_time)))
    };
    match field {
        Field::Id => Value::Words(code(task.id)),
        Field::Title => words(&task.title),
        Field::Status => words(ui::status_name(&task.status)),
        Field::Priority => words(ui::priority_label(&task.priority)),
        Field::Project => words(world.project(task.project_id)),
        Field::Sprint => words(world.sprint(task.sprint_id)),
        Field::Owner => words(&task.owner),
        Field::Start => moment(task.start_date, false),
        Field::Due => moment(task.due_date, true),
        Field::Points => estimate::points(&task.estimate).map_or(Value::Nothing, Value::Number),
        Field::Duration => estimate::duration(task).map_or(Value::Nothing, |minutes| Value::Number(minutes as f64)),
        Field::Repeat => words(repeat_name(&task.recurrence)),
        Field::Requirement => words(&task.requirement),
        Field::Description => words(&task.description),
    }
}

fn width(field: Field) -> f64 {
    match field {
        Field::Id => 10.0,
        Field::Title => 44.0,
        Field::Description => 60.0,
        Field::Project | Field::Sprint | Field::Owner => 20.0,
        Field::Due | Field::Duration => 18.0,
        Field::Points => 9.0,
        _ => 14.0,
    }
}

fn base() -> Style {
    let mut style = Style::default();
    style.font_mut().set_name(FONT).set_size(11.0);
    style.alignment_mut().set_vertical(VerticalAlignmentValues::Center);
    style
}

fn heading() -> Style {
    let mut style = base();
    style.font_mut().set_bold(true).color_mut().set_argb_str("FFFFFFFF");
    style.set_background_color_solid(HEAD);
    style
}

/// How a column looks, also in the rows that are still empty.
fn look(field: Field) -> Style {
    let mut style = base();
    match field {
        Field::Id => {
            style.font_mut().color_mut().set_argb_str(QUIET);
        }
        // A name like "=A1" or "1/2" stays as typed, and never turns into a formula or a date.
        Field::Title | Field::Project | Field::Sprint | Field::Owner | Field::Requirement => {
            style.number_format_mut().set_format_code(AS_TEXT);
        }
        Field::Start => {
            style.number_format_mut().set_format_code(DAY);
        }
        Field::Due => {
            style.number_format_mut().set_format_code(MOMENT);
        }
        _ => {}
    }
    style
}

fn letter(column: usize) -> char {
    char::from(b'A' + column as u8)
}

fn text(sheet: &mut Worksheet, at: (u32, u32), words: &str, style: Style) {
    sheet.cell_mut(at).set_value_string(guarded(words.to_owned())).set_style(style);
}

/// What the guide and the boxes beside the cells say about a column.
fn about(field: Field) -> &'static str {
    match field {
        Field::Id => t("Leave empty for a new task. Vestra fills it in when you export, and uses it to find the task again."),
        Field::Title => t("Required. The name of the task."),
        Field::Status => t("Choose from the list. Empty means Backlog."),
        Field::Priority => t("Choose from the list. Empty means Medium."),
        Field::Project => t("The name of a project in Vestra. A name that is not there yet can be made during the import."),
        Field::Sprint => t("The name of a sprint in Vestra. Empty means no sprint."),
        Field::Owner => t("Who does it."),
        Field::Start => t("A date like 2026-12-28, 28/12/2026 or 28 Dec 2026. Always write the day before the month."),
        Field::Due => t("A date, with a time if you like: 2026-12-28 17:00. Without a time it becomes 12:00."),
        Field::Points => t("A number from 0, such as 3."),
        Field::Duration => t("How long the work takes, in minutes: 90 is an hour and a half."),
        Field::Repeat => t("Choose from the list. Empty means it does not repeat."),
        Field::Requirement => t("A code of your own, such as REQ-014."),
        Field::Description => t("Anything else about the task."),
    }
}

fn example(field: Field) -> &'static str {
    match field {
        Field::Id => "",
        Field::Title => t("Send the quote to Toko Maju"),
        Field::Status => "To do",
        Field::Priority => ui::priority_label("high"),
        Field::Project => t("Website launch"),
        Field::Sprint => "Sprint 1",
        Field::Owner => "Rina",
        Field::Start => "2027-01-04",
        Field::Due => "2027-01-08 17:00",
        Field::Points => "3",
        Field::Duration => "90",
        Field::Repeat => t("Weekly"),
        Field::Requirement => "REQ-014",
        Field::Description => t("Include delivery to Bandung."),
    }
}

fn choices(field: Field) -> Option<Vec<&'static str>> {
    match field {
        Field::Status => Some(STATUSES.iter().map(|key| ui::status_name(key)).collect()),
        Field::Priority => Some(PRIORITIES.iter().map(|key| ui::priority_label(key)).collect()),
        Field::Repeat => Some(REPEATS.iter().map(|(_, name)| t(name)).collect()),
        _ => None,
    }
}

/// The drop-down lists, and in a template the hints that show when a cell is chosen.
fn rules(world: World<'_>, hints: bool) -> DataValidations {
    let mut all = DataValidations::default();
    for (column, field) in Field::ALL.into_iter().enumerate() {
        let mut rule = DataValidation::default();
        let names = match field {
            Field::Project => Some(('D', live(world).count())),
            Field::Sprint => Some(('E', world.sprints.len())),
            _ => None,
        };
        if let Some(list) = choices(field) {
            rule.set_type(DataValidationValues::List)
                .set_formula1(format!("\"{}\"", list.join(",")))
                .set_show_error_message(true)
                .set_error_title(field.name())
                .set_error_message(t("Choose one of the words in the list, or leave the cell empty."));
        } else if let Some((column, count)) = names.filter(|(_, count)| *count > 0) {
            // Another name may be typed: the import offers to make it.
            rule.set_type(DataValidationValues::List)
                .set_formula1(format!("'{HIDDEN}'!${column}$2:${column}${}", count + 1))
                .set_show_error_message(false);
        } else if !hints {
            continue;
        }
        // A rule that only shows a hint has no type: the library writes `None` as a word that
        // Excel does not know, and Excel would offer to repair the file.
        if hints {
            rule.set_show_input_message(true).set_prompt_title(field.name()).set_prompt(about(field));
        }
        let column = letter(column);
        rule.set_allow_blank(true).sequence_of_references_mut().set_sqref(format!("{column}2:{column}{}", MOST + 1));
        all.add_data_validation_list(rule);
    }
    all
}

fn live<'a>(world: World<'a>) -> impl Iterator<Item = &'a vestra_core::Project> {
    world.projects.iter().filter(|project| project.status != "archived")
}

/// Keeps the headings, the ID and the task name in sight while the rest scrolls.
fn frozen() -> SheetViews {
    let mut corner = Coordinate::default();
    corner.set_coordinate("C2");
    let mut pane = Pane::default();
    pane.set_horizontal_split(2.0)
        .set_vertical_split(1.0)
        .set_top_left_cell(corner)
        .set_active_pane(PaneValues::BottomRight)
        .set_state(PaneStateValues::Frozen);
    let mut view = SheetView::default();
    view.set_workbook_view_id(0).set_tab_selected(true).set_pane(pane);
    let mut views = SheetViews::default();
    views.add_sheet_view_list_mut(view);
    views
}

fn tasks_sheet(sheet: &mut Worksheet, tasks: &[&Task], world: World<'_>, hints: bool) {
    sheet.set_name(SHEET);
    let last = letter(Field::ALL.len() - 1);
    for (column, field) in Field::ALL.into_iter().enumerate() {
        let place = column as u32 + 1;
        let look = look(field);
        sheet
            .column_dimension_by_number_mut(place)
            .set_width(width(field))
            .set_style(look.clone());
        let name = if field == Field::Title { format!("{} *", field.name()) } else { field.name().to_owned() };
        text(sheet, (place, 1), &name, heading());
        for (row, task) in tasks.iter().enumerate() {
            let at = (place, row as u32 + 2);
            match value(task, field, world) {
                Value::Nothing => {}
                Value::Number(number) => {
                    sheet.cell_mut(at).set_value_number(number).set_style(look.clone());
                }
                Value::Words(words) => {
                    let mut look = look.clone();
                    if words.starts_with(['=', '+', '-', '@']) {
                        look.number_format_mut().set_format_code(AS_TEXT);
                    }
                    text(sheet, at, &words, look);
                }
            }
        }
    }
    sheet.row_dimension_mut(1).set_height(24.0);
    sheet.set_auto_filter(format!("A1:{last}{}", tasks.len().max(1) + 1));
    sheet.set_data_validations(rules(world, hints));
    sheet.set_sheets_views(frozen());
}

fn guide_sheet(sheet: &mut Worksheet) {
    let mut wrapped = base();
    wrapped.alignment_mut().set_wrap_text(true);
    wrapped.alignment_mut().set_vertical(VerticalAlignmentValues::Top);
    let mut title = base();
    title.font_mut().set_bold(true).set_size(16.0);
    let mut strong = wrapped.clone();
    strong.font_mut().set_bold(true);
    let mut band = strong.clone();
    band.set_background_color_solid(BAND);
    for (column, width) in [(1, 22.0), (2, 62.0), (3, 34.0), (4, 30.0)] {
        sheet.column_dimension_by_number_mut(column).set_width(width);
    }
    text(sheet, (1, 1), t("How to fill in this file"), title);
    let mut row = 3;
    for (at, step) in [
        t("Open the “Tasks” sheet and write one task per row. Only the task name is required."),
        t("Keep the headings in the first row. You may leave out or move columns."),
        t("Save the file, then choose Excel, Import from Excel on the Tasks page or the board in Vestra."),
        t("Vestra shows what is new, what changes and what needs fixing. Nothing is saved until you press Import."),
    ]
    .into_iter()
    .enumerate()
    {
        text(sheet, (1, row), &format!("{}.", at + 1), strong.clone());
        text(sheet, (2, row), step, wrapped.clone());
        row += 1;
    }
    row += 1;
    for (column, name) in [t("Column"), t("What to write"), t("Choices"), t("Example")].into_iter().enumerate() {
        text(sheet, (column as u32 + 1, row), name, heading());
    }
    for field in Field::ALL {
        row += 1;
        text(sheet, (1, row), field.name(), strong.clone());
        text(sheet, (2, row), about(field), wrapped.clone());
        text(sheet, (3, row), &choices(field).unwrap_or_default().join(", "), wrapped.clone());
        text(sheet, (4, row), example(field), wrapped.clone());
    }
    row += 2;
    text(sheet, (1, row), t("Good to know"), band.clone());
    text(sheet, (2, row), "", band);
    for note in [
        t("In a file you exported, an emptied cell empties that field in Vestra. A missing column changes nothing."),
        t("Deleting a row does not delete the task in Vestra."),
        t("Comments, attachments, subtasks and custom fields stay in Vestra and are not in this file."),
        t("One file holds up to 5,000 tasks."),
    ] {
        row += 1;
        text(sheet, (2, row), note, wrapped.clone());
    }
}

fn hidden_sheet(sheet: &mut Worksheet, tasks: &[&Task], world: World<'_>) {
    let words = |sheet: &mut Worksheet, at: (u32, u32), words: &str| {
        sheet.cell_mut(at).set_value_string(guarded(storable(words)));
    };
    words(sheet, (1, 1), MARK);
    words(sheet, (2, 1), "1");
    words(sheet, (1, 2), "workspace");
    words(sheet, (2, 2), world.workspace);
    words(sheet, (4, 1), "projects");
    words(sheet, (5, 1), "sprints");
    for (row, project) in live(world).enumerate() {
        words(sheet, (4, row as u32 + 2), &project.name);
    }
    for (row, sprint) in world.sprints.iter().enumerate() {
        words(sheet, (5, row as u32 + 2), &sprint.name);
    }
    for (row, task) in tasks.iter().enumerate() {
        let row = row as u32 + 1;
        sheet.cell_mut((7, row)).set_value_number(task.id as f64);
        sheet.cell_mut((8, row)).set_value_number(task.updated_at as f64);
    }
    sheet.set_state(SheetStateValues::Hidden);
}

/// The workbook as the bytes of an .xlsx file. Without tasks it is the template to fill in.
pub(super) fn write(tasks: &[&Task], world: World<'_>, template: bool) -> Result<Vec<u8>, String> {
    let mut book: Workbook = umya_spreadsheet::new_file();
    book.properties_mut().set_creator("Vestra").set_title(if is_indonesian() { "Tugas Vestra" } else { "Vestra tasks" });
    tasks_sheet(book.sheet_mut(0).map_err(|error| error.to_string())?, tasks, world, template);
    guide_sheet(book.new_sheet(t("Guide")).map_err(|error| error.to_string())?);
    hidden_sheet(book.new_sheet(HIDDEN).map_err(|error| error.to_string())?, tasks, world);
    book.set_active_sheet(0);
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

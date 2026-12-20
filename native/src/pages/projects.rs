//! The Projects list, drawn after the React client's project cards and table.

use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::{Project, Task};

use super::project_page::Tab;
use crate::i18n::t;
use crate::ui::{self, day_of};
use crate::{App, Page};

const BLUE: &str = "#6bbfe8";
const AMBER: &str = "#edbe5a";
const RED: &str = "#f2716b";
const OK: &str = "#4fcf8c";

#[derive(Default)]
pub struct ProjectsView {
    pub table: bool,
    pub creating: bool,
    pub open: Option<i64>,
    pub page: super::project_page::Workspace,
}

fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

struct Info<'a> {
    items: Vec<&'a Task>,
    done: usize,
    late: usize,
    target: Option<chrono::NaiveDate>,
}

impl Info<'_> {
    fn percent(&self) -> f32 {
        if self.items.is_empty() {
            0.0
        } else {
            self.done as f32 / self.items.len() as f32
        }
    }
}

fn info(s: &App, id: i64) -> Info<'_> {
    let today = ui::today();
    let items: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.project_id == Some(id) && task.status != "cancelled")
        .collect();
    let due = |task: &&&Task| task.due_date.and_then(day_of);
    Info {
        done: items.iter().filter(|task| task.status == "done").count(),
        late: items
            .iter()
            .filter(|task| task.status != "done" && due(task).is_some_and(|day| day < today))
            .count(),
        target: items.iter().filter_map(|task| due(&task)).max(),
        items,
    }
}

/// The chip's words and ink: late work outranks the project's own status.
fn badge(status: &str, late: usize, k: &Kit) -> (String, Color) {
    if late > 0 {
        return (t("at risk").into(), ui::rgb(RED));
    }
    match status {
        "active" => (t("active").into(), ui::rgb(OK)),
        "planned" => (t("planned").into(), k.c.text_muted),
        "paused" => (t("on hold").into(), k.c.text_muted),
        "done" => (t("done").into(), ui::rgb(BLUE)),
        other => (other.to_owned(), k.c.text_muted),
    }
}

fn chip(label: String, ink: Color) -> El {
    el().h(19.0)
        .px(7.0)
        .center()
        .radius(9.5)
        .fill(ink.alpha(0.14))
        .child(text(label).font(face(10.5, 650.0)).color(ink))
}

/// The one thing on a card that most needs a look.
fn attention(project: &Project, item: &Info) -> String {
    let total = item.items.len();
    if item.late > 0 {
        return format!("{} {}", item.late, t("overdue"));
    }
    if total == 0 {
        return t("No tasks yet").into();
    }
    if item.done == total || project.status == "done" {
        return t("Completed").into();
    }
    item.items
        .iter()
        .filter(|task| task.status != "done" && task.due_date.is_some())
        .min_by_key(|task| task.due_date)
        .map_or_else(
            || format!("{} {}", total - item.done, t("open")),
            |next| format!("{} {}", t("Next:"), next.title),
        )
}

fn small(glyph: &'static Icon, label: &str, on: bool, k: &Kit) -> El {
    let ink = if on { k.c.text_base } else { k.c.text_muted };
    row()
        .h(24.0)
        .px(8.0)
        .gap(6.0)
        .center()
        .radius(7.0)
        .border(
            1.0,
            if on {
                k.c.text_base.alpha(0.16)
            } else {
                Color::TRANSPARENT
            },
        )
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 13.0).color(ink))
        .child(text(label.to_owned()).font(face(11.5, 650.0)).color(ink))
}

fn bar(share: f32, ink: Color, k: &Kit) -> El {
    row()
        .w_full()
        .h(5.0)
        .radius(2.5)
        .fill(k.c.layer_02)
        .clip_corners([2.5; 4])
        .child(el().grow(share).h(5.0).radius(2.5).fill(ink))
        .child(el().grow(1.0 - share))
}

fn open(s: &mut App, id: i64, tab: Tab) {
    super::project_page::open_project(s, id, tab);
}

fn card(s: &App, project: &Project, k: &Kit) -> El {
    let c = &k.c;
    let id = project.id;
    let item = info(s, id);
    let (label, ink) = badge(&project.status, item.late, k);
    let files = s
        .store
        .files
        .iter()
        .filter(|file| file.project_id == Some(id))
        .count();
    let total = item.items.len();
    let noun = if total == 1 { t("task") } else { t("tasks") };
    let muted = |words: String| text(words).font(face(12.0, 400.0)).color(c.text_muted);
    let description = if project.description.is_empty() {
        t("No description yet.").to_owned()
    } else {
        project.description.clone()
    };
    let mut acts = row().gap(5.0).center_y();
    for (glyph, label, tab) in [
        (&ui::LIST_CHECKS, "Plan", Tab::Tasks),
        (&ui::SCRUM, "Board", Tab::Board),
        (&ui::TIMELINE, "Timeline", Tab::Timeline),
        (&ui::FILES, t("Files"), Tab::Files),
    ] {
        acts = acts.child(
            small(glyph, label, true, k)
                .key(label)
                .on_press(move |s: &mut App| open(s, id, tab)),
        );
    }
    col()
        .key(format!("project-{id}"))
        .grow(1.0)
        .w(0.0)
        .min_h(118.0)
        .px(16.0)
        .py(14.0)
        .gap(9.0)
        .radius(12.0)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .hover_border(c.text_base.alpha(0.3))
        .role("button")
        .label(project.name.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| open(s, id, Tab::Overview))
        .child(
            row()
                .w_full()
                .min_h(21.0)
                .gap(8.0)
                .center_y()
                .child(
                    el().size(12.0, 12.0)
                        .radius(4.0)
                        .fill(ui::rgb(&project.color)),
                )
                .child(
                    text(project.name.clone())
                        .font(ui::display(14.0, 700.0))
                        .color(c.text_base)
                        .truncate(),
                )
                .child(el().grow(1.0))
                .child(chip(label, ink)),
        )
        .child(
            text(description)
                .font(face(13.0, 400.0).lh(19.5))
                .color(c.text_muted)
                .wrap(),
        )
        .child(bar(
            item.percent(),
            ui::rgb(if item.late > 0 { AMBER } else { OK }),
            k,
        ))
        .child(
            row()
                .w_full()
                .min_h(18.0)
                .gap(8.0)
                .center_y()
                .child(muted(format!("{} / {total} {noun}", item.done)))
                .child(el().grow(1.0))
                .child(icon(&ui::CALENDAR_PLAIN, 14.0).color(c.text_muted))
                .child(muted(item.target.map_or_else(
                    || "—".to_owned(),
                    |day| super::date_picker::short_day(day),
                ))),
        )
        .child(
            row()
                .w_full()
                .min_h(26.0)
                .pt(8.0)
                .gap(8.0)
                .center_y()
                .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
                .child(
                    text(attention(project, &item))
                        .font(face(12.0, 400.0))
                        .color(if item.late > 0 {
                            ui::rgb(RED)
                        } else {
                            c.text_muted
                        })
                        .truncate(),
                )
                .child(el().grow(1.0))
                .child(icon(&ui::PAPERCLIP, 13.0).color(c.text_muted))
                .child(muted(files.to_string())),
        )
        .child(acts)
}

fn create(s: &mut App, _: &mut Tx) {
    let name = s.new_project.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    if s.store
        .write(|connection| vestra_core::create_project(connection, name, String::new(), None))
        .is_some()
    {
        s.new_project = rune::TextEdit::new("");
        s.projects.creating = false;
    }
}

/// The last cell of the grid: the name form, or the dashed "New project" card.
fn new_card(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let shell = || {
        col()
            .key("new-project")
            .grow(1.0)
            .w(0.0)
            .min_h(118.0)
            .px(16.0)
            .py(14.0)
            .radius(12.0)
            .fill(c.layer_01)
            .border(1.0, c.border_muted)
    };
    if s.projects.creating {
        let filled = !s.new_project.text.trim().is_empty();
        return shell()
            .gap(9.0)
            .child(
                TextInput::new(&s.new_project)
                    .placeholder(t("Project name, then Enter"))
                    .plain()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.new_project)
                    .on_submit(create)
                    .build(k),
            )
            .child(el().grow(1.0))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(el().grow(1.0))
                    .child(
                        small(&ui::CLOSE, t("Cancel"), false, k)
                            .on_press(|s: &mut App| s.projects.creating = false),
                    )
                    .child(
                        row()
                            .h(24.0)
                            .px(8.0)
                            .center()
                            .radius(7.0)
                            .fill(ui::rgb("#e5e5e5"))
                            .opacity(if filled { 1.0 } else { 0.5 })
                            .role("button")
                            .label(t("Create"))
                            .focusable(true)
                            .press_on_return()
                            .child(
                                text(t("Create"))
                                    .font(face(11.5, 650.0))
                                    .color(ui::rgb("#171717")),
                            )
                            .on_press_tx(create),
                    ),
            );
    }
    shell().border_dash(3.0, 3.0).center().child(
        row()
            .gap(5.0)
            .center_y()
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .role("button")
                    .label(t("New project"))
                    .focusable(true)
                    .press_on_return()
                    .child(icon(&ui::PLUS, 14.0).color(c.text_faint))
                    .child(
                        text(t("New project"))
                            .font(face(13.0, 400.0))
                            .color(c.text_faint),
                    )
                    .on_press(|s: &mut App| s.projects.creating = true),
            )
            .child(text(t("or")).font(face(13.0, 400.0)).color(c.text_faint))
            .child(
                el().border_sides([0.0, 0.0, 1.0, 0.0], c.text_base.alpha(0.16))
                    .role("button")
                    .label(t("from a template"))
                    .focusable(true)
                    .press_on_return()
                    .child(
                        text(t("from a template"))
                            .font(face(13.0, 400.0))
                            .color(c.text_base),
                    )
                    .on_press(|s: &mut App| s.page = Page::Templates),
            ),
    )
}

fn table(s: &App, list: &[&Project], k: &Kit) -> El {
    let c = &k.c;
    const WIDTHS: [f32; 4] = [120.0, 160.0, 90.0, 110.0];
    let mut head = row()
        .w_full()
        .h(32.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted);
    for (index, label) in ["Project", "Status", t("Progress"), "Task", "Target"]
        .into_iter()
        .enumerate()
    {
        let cell = el()
            .px(10.0)
            .child(text(label).font(face(11.5, 600.0)).color(c.text_muted));
        head = head.child(if index == 0 {
            cell.grow(1.0)
        } else {
            cell.w(WIDTHS[index - 1])
        });
    }
    let mut body = col().w_full().child(head);
    for project in list {
        let id = project.id;
        let item = info(s, id);
        let (label, ink) = badge(&project.status, item.late, k);
        let muted = |words: String| text(words).font(face(12.5, 400.0)).color(c.text_muted);
        body = body.child(
            row()
                .key(format!("project-{id}"))
                .w_full()
                .h(35.0)
                .center_y()
                .hover_fill(c.hover)
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                .role("button")
                .label(project.name.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| open(s, id, Tab::Overview))
                .child(
                    el().px(10.0).grow(1.0).child(
                        text(project.name.clone())
                            .font(face(12.5, 600.0))
                            .color(c.text_base)
                            .truncate(),
                    ),
                )
                .child(row().px(10.0).w(WIDTHS[0]).child(chip(label, ink)))
                .child(el().px(10.0).w(WIDTHS[1]).child(el().w(120.0).child(bar(
                    item.percent(),
                    ui::rgb(OK),
                    k,
                ))))
                .child(el().px(10.0).w(WIDTHS[2]).child(muted(format!(
                    "{} / {}",
                    item.done,
                    item.items.len()
                ))))
                .child(el().px(10.0).w(WIDTHS[3]).child(
                    muted(
                        item.target.map_or_else(
                            || "—".to_owned(),
                            |day| super::date_picker::short_day(day),
                        ),
                    ),
                )),
        );
    }
    body
}

pub fn projects(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let opened = s
        .projects
        .open
        .and_then(|id| s.store.projects.iter().find(|project| project.id == id));
    if let Some(project) = opened.filter(|project| project.status != "archived") {
        return super::project_page::project_page(s, project, k, layer);
    }
    let list: Vec<&Project> = s
        .store
        .projects
        .iter()
        .filter(|project| project.status != "archived")
        .collect();
    // Counts keep the order the projects are listed in, as the React header does.
    let mut counts: Vec<(String, usize)> = Vec::new();
    for project in &list {
        let (label, _) = badge(&project.status, info(s, project.id).late, k);
        match counts.iter_mut().find(|(name, _)| *name == label) {
            Some((_, count)) => *count += 1,
            None => counts.push((label, 1)),
        }
    }
    let summary = if counts.is_empty() {
        t("no projects yet").to_owned()
    } else {
        counts
            .iter()
            .map(|(name, count)| format!("{count} {name}"))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text("Projects")
                .font(ui::display(22.0, 800.0))
                .color(c.text_base),
        )
        .child(text(summary).font(face(13.0, 400.0)).color(c.text_muted))
        .child(el().grow(1.0))
        .child(
            small(&ui::GRID, t("Cards"), !s.projects.table, k)
                .key("cards")
                .on_press(|s: &mut App| s.projects.table = false),
        )
        .child(
            small(&ui::TASKS, t("Table"), s.projects.table, k)
                .key("table")
                .on_press(|s: &mut App| s.projects.table = true),
        )
        .child(
            row()
                .key("add")
                .h(28.0)
                .px(10.0)
                .gap(6.0)
                .center()
                .radius(7.0)
                .fill(ui::rgb("#e5e5e5"))
                .role("button")
                .label("Project")
                .focusable(true)
                .press_on_return()
                .child(icon(&ui::PLUS, 14.0).color(ui::rgb("#171717")))
                .child(
                    text("Project")
                        .font(face(12.0, 650.0))
                        .color(ui::rgb("#171717")),
                )
                .on_press(|s: &mut App| {
                    s.projects.table = false;
                    s.projects.creating = true;
                }),
        );
    let mut content = col().w_full().gap(12.0);
    if s.projects.table {
        content = content.child(table(s, &list, k));
    } else {
        let mut cells: Vec<El> = list.iter().map(|project| card(s, project, k)).collect();
        cells.push(new_card(s, k));
        let mut cells = cells.into_iter();
        while let Some(first) = cells.next() {
            let second = cells
                .next()
                .unwrap_or_else(|| el().grow(1.0).w(0.0).px(16.0));
            content = content.child(row().w_full().gap(12.0).child(first).child(second));
        }
    }
    let mut page = col()
        .key("page")
        .w_full()
        .h_full()
        .px(28.0)
        .py(22.0)
        .gap(14.0)
        .child(head);
    if list.is_empty() {
        return page.child(content.h(335.0)).child(
            col()
                .w_full()
                .grow(1.0)
                .px(16.0)
                .py(14.0)
                .radius(12.0)
                .fill(c.layer_01)
                .border(1.0, c.border_muted)
                .child(
                    text(t("No projects yet"))
                        .font(ui::display(15.0, 750.0))
                        .color(c.text_base),
                )
                .child(
                    text(t("Create a project to group tasks, sprints, and pages."))
                        .font(face(13.0, 400.0))
                        .color(c.text_muted),
                ),
        );
    }
    page = page.child(
        content
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default()),
    );
    page
}

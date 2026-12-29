//! The Projects list, drawn after the React client's project cards and table.

use rune::{Color, El, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::{Project, Task};

use super::parts::{Look, btn, tool};
use super::project_page::Tab;
use crate::i18n::t;
use crate::ui::{self, Finish, day_of};
use crate::{App, Page, illus};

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

/// The chip's words and tone: late work outranks the project's own status.
fn badge(status: &str, late: usize) -> (String, Option<Color>) {
    if late > 0 {
        return (t("At risk").into(), Some(ui::rgb("#f2716b")));
    }
    match status {
        "active" => (t("On track").into(), Some(ui::rgb("#4fcf8c"))),
        "planned" => (t("Planned").into(), None),
        "paused" => (t("On hold").into(), None),
        "done" => (t("Done").into(), Some(ui::rgb("#6bbfe8"))),
        other => (other.to_owned(), None),
    }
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

/// Done, moving and still waiting, as parts of one bar in the project's colour.
fn parts_bar(item: &Info, tone: Color, k: &Kit) -> El {
    let count = |keep: &dyn Fn(&str) -> bool| {
        item.items.iter().filter(|task| keep(&task.status)).count()
    };
    let parts = [
        (item.done, tone),
        (
            count(&|status| matches!(status, "in_progress" | "review")),
            tone.alpha(0.45),
        ),
        (
            count(&|status| matches!(status, "todo" | "backlog")),
            k.c.layer_02,
        ),
    ];
    let mut bar = row().w_full().h(8.0).gap(3.0);
    if item.items.is_empty() {
        return bar.child(el().grow(1.0).h(8.0).radius(3.0).fill(k.c.layer_02));
    }
    for (share, ink) in parts {
        if share > 0 {
            bar = bar.child(el().grow(share as f32).w(0.0).h(8.0).radius(3.0).fill(ink));
        }
    }
    bar
}

/// The drawing a project wears, picked once by its id.
fn shape_of(id: i64) -> illus::Shape {
    use illus::Shape::{Board, Card, Cube, Sheets, Steps};
    [Card, Steps, Sheets, Cube, Board][(id - 1).max(0) as usize % 5]
}

fn open(s: &mut App, id: i64, tab: Tab) {
    super::project_page::open_project(s, id, tab);
}

fn card(s: &App, project: &Project, k: &Kit) -> El {
    let c = &k.c;
    let id = project.id;
    let item = info(s, id);
    let (label, badge_tone) = badge(&project.status, item.late);
    let tone = ui::project_tone(id, &project.color);
    let total = item.items.len();
    let description = if project.description.is_empty() {
        t("No description yet.").to_owned()
    } else {
        project.description.clone()
    };
    // The project's other pages, one press away on the drawing.
    let mut acts = row().absolute(8.0, 116.0).gap(2.0);
    for (glyph, label, tab) in [
        (&ui::LIST_CHECKS, "Plan", Tab::Tasks),
        (&ui::SCRUM, "Board", Tab::Board),
        (&ui::TIMELINE, "Timeline", Tab::Timeline),
        (&ui::FILES, t("Files"), Tab::Files),
    ] {
        acts = acts.child(
            tool(glyph, label, false, k)
                .key(label)
                .on_press(move |s: &mut App| open(s, id, tab)),
        );
    }
    let files = s
        .store
        .files
        .iter()
        .filter(|file| file.project_id == Some(id))
        .count();
    let mut owners: Vec<&str> = item
        .items
        .iter()
        .map(|task| task.owner.trim())
        .filter(|owner| !owner.is_empty())
        .collect();
    owners.sort_unstable();
    owners.dedup();
    let owners = owners.into_iter().take(3).fold(row().gap(4.0), |line, owner| {
        line.child(ui::avatar(owner, 22.0, k).label(owner.to_owned()))
    });
    ui::bezel(k)
        .key(format!("project-{id}"))
        .grow(1.0)
        .w(0.0)
        .hover_group()
        .hover_border(c.border_strong)
        .role("button")
        .label(project.name.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| open(s, id, Tab::Overview))
        .child(
            illus::stage(shape_of(id), tone, 148.0, k)
                .child(
                    el().absolute(12.0, 12.0)
                        .child(ui::project_tile(project, 28.0)),
                )
                .child(
                    row()
                        .absolute(0.0, 12.0)
                        .w_full()
                        .pr(12.0)
                        .child(el().grow(1.0))
                        .child(ui::pill(label, badge_tone, k)),
                )
                .child(acts),
        )
        .child(
            col()
                .w_full()
                .px(12.0)
                .pt(12.0)
                .pb(8.0)
                .gap(12.0)
                .child(
                    col()
                        .w_full()
                        .child(
                            text(project.name.clone())
                                .font(ui::display(16.0, 500.0))
                                .color(c.text_base)
                                .truncate()
                                .w_full(),
                        )
                        .child(
                            text(description)
                                .font(face(13.0, 400.0).lh(19.0))
                                .color(c.text_muted)
                                .truncate()
                                .w_full(),
                        ),
                )
                .child(parts_bar(&item, ui::solid(tone), k))
                .child(
                    row()
                        .w_full()
                        .child(
                            text(format!("{} {} {total} {}", item.done, t("of"), t("done")))
                                .font(face(13.0, 500.0))
                                .color(c.text_base),
                        )
                        .child(el().grow(1.0))
                        .children(item.target.map(|day| {
                            text(format!("{} {}", t("Due"), super::date_picker::short_day(day)))
                                .font(face(13.0, 400.0))
                                .color(c.text_muted)
                        })),
                )
                .child(
                    row()
                        .w_full()
                        .min_h(32.0)
                        .pt(8.0)
                        .gap(8.0)
                        .center_y()
                        .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
                        .child(
                            text(attention(project, &item))
                                .font(face(13.0, if item.late > 0 { 500.0 } else { 400.0 }))
                                .color(if item.late > 0 {
                                    c.danger.fg
                                } else {
                                    c.text_muted
                                })
                                .truncate()
                                .grow(1.0)
                                .w(0.0),
                        )
                        .children((files > 0).then(|| {
                            row()
                                .gap(4.0)
                                .center_y()
                                .role("img")
                                .label(format!("{files} {}", t("attachments")))
                                .child(icon(&ui::PAPERCLIP, 13.0).color(c.text_faint))
                                .child(
                                    text(files.to_string())
                                        .font(face(12.0, 400.0))
                                        .color(c.text_faint),
                                )
                        }))
                        .child(owners),
                ),
        )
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
            .min_h(148.0)
            .padding(4.0)
            .radius(14.0)
            .border(1.0, c.border_base)
    };
    if s.projects.creating {
        let filled = !s.new_project.text.trim().is_empty();
        return shell()
            .surface(k)
            .padding(12.0)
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
                        btn(None, t("Cancel"), Look::Ghost, true, k)
                            .key("project-cancel")
                            .on_press(|s: &mut App| s.projects.creating = false),
                    )
                    .child(
                        btn(None, t("Create"), Look::Primary, true, k)
                            .opacity(if filled { 1.0 } else { 0.5 })
                            .key("project-create")
                            .on_press_tx(create),
                    ),
            );
    }
    shell().border_dash(4.0, 3.0).center().child(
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
    let mut head = ui::table_head(k);
    for (index, label) in ["Project", "Status", t("Progress"), "Task", "Target"]
        .into_iter()
        .enumerate()
    {
        let cell = el()
            .px(12.0)
            .child(text(label).font(face(12.0, 500.0)).color(c.text_faint));
        head = head.child(if index == 0 {
            cell.grow(1.0)
        } else {
            cell.w(WIDTHS[index - 1])
        });
    }
    let mut body = ui::bezel(k).w_full().child(head);
    for project in list {
        let id = project.id;
        let item = info(s, id);
        let (label, ink) = badge(&project.status, item.late);
        let muted = |words: String| text(words).font(face(13.0, 400.0)).color(c.text_muted);
        body = body.child(
            row()
                .key(format!("project-{id}"))
                .w_full()
                .h(48.0)
                .center_y()
                .hover_fill(c.hover)
                .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
                .role("button")
                .label(project.name.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| open(s, id, Tab::Overview))
                .child(
                    row()
                        .px(12.0)
                        .gap(10.0)
                        .center_y()
                        .grow(1.0)
                        .w(0.0)
                        .child(ui::project_tile(project, 24.0))
                        .child(text(project.name.clone())
                            .font(face(14.0, 500.0))
                            .color(c.text_base)
                            .truncate(),
                    ),
                )
                .child(row().px(12.0).w(WIDTHS[0]).child(ui::pill(label, ink, k)))
                .child(el().px(12.0).w(WIDTHS[1]).child(el().w(120.0).child(parts_bar(
                    &item,
                    ui::solid(ui::project_tone(id, &project.color)),
                    k,
                ))))
                .child(el().px(12.0).w(WIDTHS[2]).child(muted(format!(
                    "{} / {}",
                    item.done,
                    item.items.len()
                ))))
                .child(
                    el().px(12.0).w(WIDTHS[3]).child(muted(
                        item.target
                            .map_or_else(|| "–".to_owned(), |day| super::date_picker::short_day(day)),
                    )),
                ),
        );
    }
    body
}

/// What falls due in the next two weeks, one line for each day and project.
fn coming_up(s: &App, k: &Kit) -> Option<El> {
    let c = &k.c;
    let today = ui::today();
    let last = today + chrono::Duration::days(14);
    let soon = |day: chrono::NaiveDate| day >= today && day <= last;
    // The day, the project and either a sprint's end or the tasks due.
    type Line<'a> = (chrono::NaiveDate, Option<i64>, Option<&'a str>, Vec<&'a Task>);
    let mut lines: Vec<Line> = Vec::new();
    for task in s.store.tasks.iter().filter(|task| ui::is_open(task)) {
        let Some(day) = task.due_date.and_then(day_of).filter(|day| soon(*day)) else {
            continue;
        };
        match lines.iter_mut().find(|(at, project, sprint, _)| {
            *at == day && *project == task.project_id && sprint.is_none()
        }) {
            Some((.., tasks)) => tasks.push(task),
            None => lines.push((day, task.project_id, None, vec![task])),
        }
    }
    for sprint in s.store.sprints.iter().filter(|sprint| sprint.status == "active") {
        if let Some(day) = sprint.ends_at.and_then(day_of).filter(|day| soon(*day)) {
            lines.push((day, sprint.project_id, Some(&sprint.name), Vec::new()));
        }
    }
    if lines.is_empty() {
        return None;
    }
    lines.sort_by_key(|(day, project, ..)| (*day, *project));
    let mut list = ui::bezel(k).w_full().child(
        ui::table_head(k)
            .px(12.0)
            .child(
                text(t("Coming up"))
                    .font(face(13.0, 500.0))
                    .color(c.text_base)
                    .grow(1.0),
            )
            .child(
                text(t("Next two weeks"))
                    .font(face(13.0, 400.0))
                    .color(c.text_faint),
            ),
    );
    for (index, (day, project, sprint, tasks)) in lines.into_iter().take(8).enumerate() {
        let badge = s
            .store
            .projects
            .iter()
            .find(|item| Some(item.id) == project)
            .map_or_else(
                || {
                    if sprint.is_some() {
                        ui::tile(&ui::FLAG, ui::folder_mark("").1, 20.0)
                    } else {
                        ui::task_tile(None, 20.0)
                    }
                },
                |project| ui::project_tile(project, 20.0),
            );
        let (name, about) = match (sprint, tasks.as_slice()) {
            (Some(name), _) => (format!("{name} {}", t("ends")), String::new()),
            (None, [task]) => (task.title.clone(), super::calendar::clock(task.due_date.unwrap_or(0))),
            (None, tasks) => (
                format!("{} {}", tasks.len(), t("tasks due")),
                tasks
                    .iter()
                    .map(|task| task.title.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
        };
        let now = day == today;
        let only = match tasks.as_slice() {
            [task] => Some(task.id),
            _ => None,
        };
        list = list.child(
            ui::line(index == 0, 48.0, k)
                .key(format!("coming-{index}"))
                .role("button")
                .label(name.clone())
                .focusable(true)
                .press_on_return()
                .child(
                    text(if now {
                        t("Today").to_owned()
                    } else {
                        super::calendar::short_label(day)
                    })
                    .font(face(13.0, 500.0))
                    .color(if now { ui::rgb("#ff9f5a") } else { c.text_base })
                    .w(130.0),
                )
                .child(badge)
                .child(
                    text(name)
                        .font(face(14.0, 500.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    text(about)
                        .font(face(13.0, 400.0))
                        .color(c.text_faint)
                        .truncate()
                        .max_w(320.0),
                )
                .on_press(move |s: &mut App| match only {
                    Some(id) => s.edit_task(id),
                    None => {
                        (s.cal.selected, s.month) = (day, day);
                        s.page = Page::Calendar;
                    }
                }),
        );
    }
    Some(list)
}

/// Tasks that went into an archived project are on no project page. This names them and brings
/// the project back.
fn stranded(s: &App, k: &Kit) -> Option<El> {
    let c = &k.c;
    let mut lines = col().w_full().gap(8.0).key("projects-stranded");
    let mut any = false;
    for (id, count) in &s.store.stranded {
        let Some(project) = s.store.projects.iter().find(|project| project.id == *id) else { continue };
        any = true;
        let id = *id;
        let words = if *count == 1 {
            t("“{0}” is archived, but 1 new task is in it.").replace("{0}", &project.name)
        } else {
            t("“{0}” is archived, but {1} new tasks are in it.").replace("{0}", &project.name).replace("{1}", &count.to_string())
        };
        lines = lines.child(
            row()
                .w_full()
                .gap(10.0)
                .px(14.0)
                .py(10.0)
                .radius(12.0)
                .center_y()
                .surface(k)
                .child(ui::project_tile(project, 24.0))
                .child(text(words).font(face(13.0, 400.0)).color(c.text_base).wrap().grow(1.0).w(0.0))
                .child(
                    btn(None, t("Restore project"), Look::Outline, true, k)
                        .key(format!("project-restore-{id}"))
                        .on_press(move |s: &mut App| {
                            s.store.write(|db| vestra_core::restore_project(db, id));
                        }),
                ),
        );
    }
    any.then_some(lines)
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
        let (label, _) = badge(&project.status, info(s, project.id).late);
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
            .map(|(name, count)| format!("{count} {}", name.to_lowercase()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            col()
                .gap(2.0)
                .child(
                    text("Projects")
                        .font(ui::display(26.0, 500.0))
                        .color(c.text_base),
                )
                .child(text(summary).font(face(14.0, 400.0).lh(20.0)).color(c.text_muted)),
        )
        .child(el().grow(1.0))
        .child({
            let look = if s.projects.table { Look::Ghost } else { Look::Outline };
            btn(Some(&ui::GRID), t("Cards"), look, false, k)
                .key("cards")
                .on_press(|s: &mut App| s.projects.table = false)
        })
        .child({
            let look = if s.projects.table { Look::Outline } else { Look::Ghost };
            btn(Some(&ui::TASKS), t("Table"), look, false, k)
                .key("table")
                .on_press(|s: &mut App| s.projects.table = true)
        })
        .child(
            btn(Some(&ui::PLUS), t("New project"), Look::Primary, false, k)
                .key("add")
                .on_press(|s: &mut App| {
                    s.projects.table = false;
                    s.projects.creating = true;
                }),
        );
    let mut content = col().w_full().gap(16.0);
    if s.projects.table {
        content = content.child(table(s, &list, k));
    } else {
        let mut cells: Vec<El> = list.iter().map(|project| card(s, project, k)).collect();
        cells.push(new_card(s, k));
        let mut cells = cells.into_iter();
        while let Some(first) = cells.next() {
            let mut line = row().w_full().gap(16.0).child(first);
            for _ in 0..2 {
                line = line.child(cells.next().unwrap_or_else(|| el().grow(1.0).w(0.0).padding(4.0)));
            }
            content = content.child(line);
        }
    }
    let mut page = col()
        .key("page")
        .w_full()
        .h_full()
        .px(28.0)
        .py(24.0)
        .gap(16.0)
        .child(head);
    page = page.children(stranded(s, k));
    if list.is_empty() {
        return page.child(content.h(335.0)).child(
            col()
                .w_full()
                .grow(1.0)
                .px(16.0)
                .py(14.0)
                .radius(14.0)
                .surface(k)
                .child(
                    text(t("No projects yet"))
                        .font(ui::display(15.0, 500.0))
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
            .children(coming_up(s, k))
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default()),
    );
    page
}

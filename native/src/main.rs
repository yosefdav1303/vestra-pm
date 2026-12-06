//! Vestra on Rune, phase 0: a native shell with Today and Tasks reading the same
//! SQLite workspace as the Tauri app. Run `-- --snap out.png` for a headless still.

mod db;
mod i18n;

use chrono::{Local, TimeZone};
use rune::{AppSpec, Color, Cx, El, Icon, ScrollSpec, col, el, row, text};
use rune_kit::shell::{PaneState, Sidebar, SidebarRow, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, PaletteSeed};

use db::{Task, Workspace};
use i18n::t;

static TODAY: Icon = Icon {
    name: "vestra-today",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.25" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M8 5V8L10 9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#,
};
static TASKS: Icon = Icon {
    name: "vestra-tasks",
    view: 16.0,
    body: r#"<path d="M3 4.5L4.5 6L7 3.5M3 10.5L4.5 12L7 9.5M9.5 5H13M9.5 11H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Today,
    Tasks,
}

struct App {
    sidebar: PaneState,
    page: Page,
    workspace: Workspace,
}

fn init() -> App {
    let page = if rune::extra_args().iter().any(|arg| arg == "tasks") { Page::Tasks } else { Page::Today };
    App { sidebar: PaneState::new(220.0).range(160.0, 360.0), page, workspace: db::load() }
}

fn rgb(value: &str) -> Color {
    rune::color::hex(value).unwrap_or(Color::WHITE)
}

/// Vestra's dark tokens from DESIGN.md: canvas, primary text, neutral accent.
fn kit() -> Kit {
    Kit::from_palette(PaletteSeed { bg: rgb("#08090b"), fg: rgb("#e8eaee"), accent: rgb("#e8eaee") })
}

fn is_open(task: &Task) -> bool {
    !matches!(task.status.as_str(), "done" | "cancelled")
}

fn status_label(status: &str) -> &'static str {
    match status {
        "in_progress" => t("In progress"),
        "blocked" => t("Blocked"),
        "done" => t("Done"),
        "cancelled" => t("Cancelled"),
        _ => t("To do"),
    }
}

fn day_of(timestamp: i64) -> Option<chrono::NaiveDate> {
    Local.timestamp_opt(timestamp, 0).single().map(|moment| moment.date_naive())
}

fn task_row(task: &Task, today: chrono::NaiveDate, k: &Kit) -> El {
    let c = &k.c;
    let dot = match task.status.as_str() {
        "done" => c.success.fg,
        "blocked" => c.danger.fg,
        "in_progress" => c.warning.fg,
        _ => c.icon_faint,
    };
    let due = task.due_date.and_then(day_of);
    let late = is_open(task) && due.is_some_and(|day| day < today);
    let mut line = row()
        .key(format!("task-{}", task.id))
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(k.radius.md)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .child(el().size(8.0, 8.0).radius(4.0).fill(dot))
        .child(
            text(task.title.clone())
                .font(k.ty.ui)
                .color(if is_open(task) { c.text_base } else { c.text_faint })
                .grow(1.0),
        )
        .child(text(task.project.clone().unwrap_or_else(|| t("No project").into())).font(k.ty.small).color(c.text_faint));
    if matches!(task.priority.as_str(), "high" | "urgent") {
        line = line.child(text(task.priority.clone()).font(k.ty.small_medium).color(c.warning.fg));
    }
    if let Some(day) = due {
        line = line.child(
            text(day.format("%d %b").to_string()).font(k.ty.small).color(if late { c.danger.fg } else { c.text_muted }),
        );
    }
    line
}

fn section(title: &str, tasks: &[&Task], today: chrono::NaiveDate, k: &Kit) -> Option<El> {
    if tasks.is_empty() {
        return None;
    }
    let heading = row()
        .gap(8.0)
        .center_y()
        .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base))
        .child(text(tasks.len().to_string()).font(k.ty.small).color(k.c.text_faint));
    let rows = tasks.iter().fold(col().w_full().gap(4.0), |list, task| list.child(task_row(task, today, k)));
    Some(col().key(format!("section-{title}")).w_full().gap(8.0).child(heading).child(rows))
}

fn page_body(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let today = Local::now().date_naive();
    let tasks = &s.workspace.tasks;
    let due_on = |task: &Task| task.due_date.and_then(day_of);
    let pick = |keep: &dyn Fn(&Task) -> bool| tasks.iter().filter(|task| keep(task)).collect::<Vec<_>>();
    let (sections, empty) = match s.page {
        Page::Today => (
            vec![
                (t("Overdue"), pick(&|task| is_open(task) && due_on(task).is_some_and(|day| day < today))),
                (t("Due today"), pick(&|task| is_open(task) && due_on(task) == Some(today))),
                (
                    t("In progress"),
                    pick(&|task| task.status == "in_progress" && !due_on(task).is_some_and(|day| day <= today)),
                ),
            ],
            t("Nothing due today"),
        ),
        Page::Tasks => (
            ["in_progress", "todo", "blocked", "done", "cancelled"]
                .into_iter()
                .map(|status| (status_label(status), pick(&|task| task.status == status)))
                .collect(),
            t("No tasks yet"),
        ),
    };
    let mut body = col().key("page").w_full().padding(24.0).gap(20.0);
    let mut any = false;
    for (title, group) in &sections {
        if let Some(block) = section(title, group, today, k) {
            body = body.child(block);
            any = true;
        }
    }
    if let Some(error) = &s.workspace.error {
        body = body.child(text(error.clone()).font(k.ty.ui).color(c.danger.fg).wrap());
    } else if !any {
        body = body.child(text(empty).font(k.ty.ui).color(c.text_muted));
    }
    body.scroll(ScrollSpec::default()).h_full().min_h(0.0)
}

fn sidebar(s: &App, k: &Kit) -> El {
    let open = s.workspace.tasks.iter().filter(|task| is_open(task)).count();
    let nav = |label: &'static str, icon: &'static Icon, page: Page| {
        SidebarRow::new(label)
            .icon(icon)
            .height(32.0)
            .selected(s.page == page)
            .on_select(move |s: &mut App, _| s.page = page)
            .build(k)
            .key(label)
    };
    let stat = |value: usize, label: &str| {
        text(format!("{value} {label}")).font(k.ty.small).color(k.c.text_faint)
    };
    Sidebar::new()
        .label("Vestra")
        .child(nav("Today", &TODAY, Page::Today))
        .child(nav("Tasks", &TASKS, Page::Tasks))
        .footer(
            col()
                .px(12.0)
                .py(8.0)
                .gap(2.0)
                .child(stat(open, t("open")))
                .child(stat(s.workspace.notes, t("notes")))
                .child(stat(s.workspace.projects, t("projects"))),
        )
        .build(k)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let k = kit();
    let title = match s.page {
        Page::Today => "Today",
        Page::Tasks => "Tasks",
    };
    let reload = Button::new(t("Reload"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(|s: &mut App| s.workspace = db::load())
        .build(&k)
        .key("reload");
    let toolbar = Toolbar::new().title(title).trailing(
        row().gap(12.0).center_y().child(text(t("Read-only preview")).font(k.ty.small).color(k.c.text_faint)).child(reload),
    );
    SplitView::new(page_body(s, &k))
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar(s, &k))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .build(&k)
}

fn main() {
    rune::App::new(AppSpec::new("Vestra", (1180.0, 760.0), init, view)).run();
}

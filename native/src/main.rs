//! Vestra on Rune: a native window over the same SQLite workspace as the Tauri app,
//! through `vestra-core`. Run `-- --snap out.png [page]` for a headless still.

mod i18n;
mod pages;
mod store;
mod ui;

use std::time::Instant;

use chrono::NaiveDate;
use rune::{AppSpec, Cx, El, Icon, TextEdit, Tx, col, text};
use rune_kit::shell::{PaneState, Sidebar, SidebarRow, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, PaletteSeed, Select, SelectOption};

use i18n::t;
use store::Store;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Today,
    Tasks,
    Scrum,
    Projects,
    Calendar,
    Focus,
    Notes,
    Canvas,
    Assistant,
    Files,
    Archive,
    Settings,
}

const PAGES: [(Page, &str, &Icon); 12] = [
    (Page::Today, "Today", &ui::TODAY),
    (Page::Tasks, "Tasks", &ui::TASKS),
    (Page::Scrum, "Scrum", &ui::SCRUM),
    (Page::Projects, "Projects", &ui::PROJECTS),
    (Page::Calendar, "Calendar", &ui::CALENDAR),
    (Page::Focus, "Focus", &ui::FOCUS),
    (Page::Notes, "Notes", &ui::NOTES),
    (Page::Canvas, "Canvas", &ui::CANVAS),
    (Page::Assistant, "Assistant", &ui::ASSISTANT),
    (Page::Files, "Files", &ui::FILES),
    (Page::Archive, "Archive", &ui::ARCHIVE),
    (Page::Settings, "Settings", &ui::SETTINGS),
];

/// The task being edited in the dialog. Nothing is written until Save.
pub struct Detail {
    pub id: i64,
    pub priority: String,
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
    pub due: Option<i64>,
}

pub struct Timer {
    pub minutes: i64,
    pub task: Option<i64>,
    /// When the running session started: the monotonic clock for counting, wall time for the log.
    pub running: Option<(Instant, i64)>,
    pub shown: i64,
}

pub struct App {
    sidebar: PaneState,
    pub page: Page,
    pub store: Store,
    /// Key of the select that is open, if any.
    pub open: Option<String>,
    pub new_task: TextEdit,
    pub project_filter: Option<i64>,
    pub detail: Option<Detail>,
    pub detail_title: TextEdit,
    pub detail_description: TextEdit,
    pub sprint: Option<i64>,
    pub new_sprint: TextEdit,
    pub new_project: TextEdit,
    pub month: NaiveDate,
    pub timer: Timer,
    pub note: Option<i64>,
    pub note_title: TextEdit,
    pub note_body: TextEdit,
    /// When the open note was last edited without being saved.
    pub note_dirty: Option<Instant>,
    pub note_reading: bool,
    pub trash_tab: bool,
    /// The row whose permanent delete waits for a second press.
    pub confirm: Option<String>,
    pub board: pages::Board,
    /// Id of the design preset mockups are drawn with.
    pub preset: String,
    pub chat: pages::Chat,
    /// This window is the Notch, not the workspace.
    pub notch: bool,
    refreshed: Instant,
}

impl App {
    pub fn edit_task(&mut self, id: i64) {
        let Some(task) = self.store.task(id) else { return };
        self.detail_title = TextEdit::new(task.title.clone());
        self.detail_description = TextEdit::new(task.description.clone());
        self.detail = Some(Detail {
            id,
            priority: task.priority.clone(),
            project_id: task.project_id,
            sprint_id: task.sprint_id,
            due: task.due_date,
        });
    }

    pub fn toggle_done(&mut self, id: i64) {
        let Some(task) = self.store.task(id) else { return };
        let next = if task.status == "done" { "todo" } else { "done" };
        self.store.write(|connection| vestra_core::set_task_status(connection, id, next.into()));
    }
}

fn init() -> App {
    let store = Store::open();
    i18n::set_indonesian(match store.setting("native.language").as_deref() {
        Some("id") => true,
        Some(_) => false,
        None => i18n::system_is_indonesian(),
    });
    let wanted = rune::extra_args();
    let page = PAGES
        .iter()
        .find(|(_, name, _)| wanted.iter().any(|arg| arg.eq_ignore_ascii_case(name)))
        .map_or(Page::Today, |(page, _, _)| *page);
    // Notes starts on the most recently edited note.
    let latest = store
        .notes
        .iter()
        .find(|note| note.folder != pages::ARCHIVE_FOLDER)
        .map(|note| (note.id, note.title.clone(), note.body.clone()));
    let preset = vestra_core::design_preset(&store.setting(pages::PRESET_SETTING).unwrap_or_default()).id.to_owned();
    let mut app = App {
        sidebar: PaneState::new(220.0).range(160.0, 360.0),
        page,
        store,
        open: None,
        new_task: TextEdit::new(""),
        project_filter: None,
        detail: None,
        detail_title: TextEdit::new(""),
        detail_description: TextEdit::new(""),
        sprint: None,
        new_sprint: TextEdit::new(""),
        new_project: TextEdit::new(""),
        month: ui::today(),
        timer: Timer { minutes: 25, task: None, running: None, shown: 25 * 60 },
        note: latest.as_ref().map(|note| note.0),
        note_title: TextEdit::new(latest.as_ref().map_or(String::new(), |note| note.1.clone())),
        note_body: TextEdit::new(latest.map_or(String::new(), |note| note.2)),
        note_dirty: None,
        note_reading: wanted.iter().any(|arg| arg == "read"),
        trash_tab: wanted.iter().any(|arg| arg == "trash"),
        confirm: None,
        board: pages::Board::default(),
        preset,
        chat: pages::Chat::default(),
        notch: is_notch(),
        refreshed: Instant::now(),
    };
    // Canvas opens on the newest canvas, where the Assistant puts a design.
    let newest = app.store.canvases.last().map_or(1, |canvas| canvas.id);
    pages::show_canvas(&mut app, newest);
    app
}

/// Vestra's dark tokens from DESIGN.md: canvas, primary text, neutral accent.
fn kit() -> Kit {
    Kit::from_palette(PaletteSeed { bg: ui::rgb("#08090b"), fg: ui::rgb("#e8eaee"), accent: ui::rgb("#e8eaee") })
}

/// A select whose open state lives in `App::open` under `key`.
pub fn select(
    s: &App,
    key: &str,
    options: Vec<SelectOption>,
    current: Option<&str>,
    choose: impl Fn(&mut App, &str) + Clone + 'static,
) -> Select {
    let owned = key.to_owned();
    Select::options(key, options)
        .current(current)
        .open(s.open.as_deref() == Some(key))
        .on_toggle(move |s: &mut App| s.open = if s.open.as_deref() == Some(&owned) { None } else { Some(owned.clone()) })
        .on_close(|s: &mut App| s.open = None)
        .on_choose(move |s: &mut App, value: &str, _: &mut Tx| {
            s.open = None;
            choose(s, value);
        })
}

fn sidebar(s: &App, k: &Kit) -> El {
    let open = s.store.tasks.iter().filter(|task| ui::is_open(task)).count();
    let stat = |value: usize, label: &str| ui::label(format!("{value} {label}"), k);
    let mut bar = Sidebar::new().label("Vestra");
    for (page, name, icon) in PAGES {
        bar = bar.child(
            SidebarRow::new(name)
                .icon(icon)
                .height(32.0)
                .selected(s.page == page)
                .on_select(move |s: &mut App, _| {
                    pages::flush_note(s);
                    s.page = page;
                    s.open = None;
                    s.confirm = None;
                })
                .build(k)
                .key(name),
        );
    }
    bar.footer(
        col()
            .px(12.0)
            .py(8.0)
            .gap(2.0)
            .child(stat(open, t("open")))
            .child(stat(s.store.notes.len(), t("notes")))
            .child(stat(s.store.projects.len(), t("projects"))),
    )
    .build(k)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let k = kit();
    if s.notch {
        return pages::notch(s, &k);
    }
    let mut layer = Vec::new();
    let title = PAGES.iter().find(|(page, _, _)| *page == s.page).map_or("Vestra", |(_, name, _)| *name);
    let mut body = col().key("page").w_full().padding(24.0).gap(20.0);
    if let Some(error) = &s.store.error {
        body = body.child(text(error.clone()).font(k.ty.ui).color(k.c.danger.fg).wrap());
    }
    body = match s.page {
        Page::Today => pages::today(s, &k, body),
        Page::Tasks => pages::tasks(s, &k, &mut layer, body),
        Page::Scrum => pages::scrum(s, &k, &mut layer, body),
        Page::Projects => pages::projects(s, &k, &mut layer, body),
        Page::Calendar => pages::calendar(s, &k, body),
        Page::Focus => pages::focus(s, &k, &mut layer, body),
        Page::Notes => pages::notes(s, &k, body),
        Page::Canvas => pages::canvas(s, &k, &mut layer, body),
        Page::Assistant => pages::assistant(s, &k, &mut layer, body),
        Page::Files => pages::files(s, &k, body),
        Page::Archive => pages::archive(s, &k, body),
        Page::Settings => pages::settings(s, &k, body),
    };
    pages::detail_dialog(s, &k, &mut layer);
    let reload = Button::new(t("Reload"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(|s: &mut App| {
            pages::flush_note(s);
            let store = Store::open();
            // Ids picked in one workspace mean nothing in another.
            if store.root != s.store.root {
                (s.project_filter, s.sprint, s.detail, s.open) = (None, None, None, None);
                (s.timer.task, s.note, s.confirm) = (None, None, None);
            }
            s.store = store;
            // The editor shows what the database holds now, or closes if the note is gone.
            match s.note.and_then(|id| s.store.note(id)) {
                // An edit that could not be saved stays in the editor.
                Some(_) if s.note_dirty.is_some() => {}
                Some(note) => {
                    s.note_title = TextEdit::new(note.title.clone());
                    s.note_body = TextEdit::new(note.body.clone());
                }
                None => s.note = None,
            }
        })
        .build(&k)
        .key("reload");
    let shell = SplitView::new(body.scroll(rune::ScrollSpec::default()).h_full().min_h(0.0))
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar(s, &k))
        .toolbar(Toolbar::new().title(title).trailing(reload))
        .titlebar_inset(cx.titlebar_inset())
        .build(&k);
    rune_kit::root(shell, layer)
}

fn poll(s: &mut App, _: f64, tx: &mut Tx) -> bool {
    let mut changed = pages::poll_chat(s, tx);
    if s.notch {
        if s.refreshed.elapsed() >= pages::NOTCH_REFRESH {
            s.refreshed = Instant::now();
            s.store.reload();
            changed = true;
        }
        tx.wake_after(pages::NOTCH_REFRESH);
    }
    if let Some(edited) = s.note_dirty {
        if edited.elapsed() >= pages::NOTE_SAVE_DELAY {
            pages::flush_note(s);
            changed = true;
        } else {
            tx.wake_after(pages::NOTE_SAVE_DELAY);
        }
    }
    let Some((started, started_at)) = s.timer.running else { return changed };
    let elapsed = started.elapsed().as_secs() as i64;
    let left = (s.timer.minutes * 60 - elapsed).max(0);
    if left == 0 {
        pages::log_focus(s, started_at, elapsed);
        return true;
    }
    tx.wake_after(std::time::Duration::from_millis(250));
    changed |= left != s.timer.shown;
    s.timer.shown = left;
    changed
}

fn save_on_exit(s: &mut App, _: &mut Tx) {
    pages::flush_note(s);
}

fn is_notch() -> bool {
    std::env::args().skip(1).any(|arg| arg == "notch")
}

fn main() {
    if is_notch() {
        let options = rune::WindowOptions { borderless: true, always_on_top: true, resizable: false, ..rune::WindowOptions::default() };
        return rune::App::new(AppSpec { poll: Some(poll), ..AppSpec::new("Vestra Notch", pages::NOTCH_SIZE, init, view) })
            .window_options(options)
            .run();
    }
    rune::App::new(AppSpec { poll: Some(poll), ..AppSpec::new("Vestra", (1180.0, 760.0), init, view) })
        .on_close(save_on_exit)
        .on_quit(save_on_exit)
        .run();
}

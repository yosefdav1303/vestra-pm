#![cfg_attr(all(windows, any(not(debug_assertions), feature = "dev-install")), windows_subsystem = "windows")]
//! Vestra on Rune: a native window over the same SQLite workspace as the Tauri app,
//! through `vestra-core`. Run `-- --snap out.png [page]` for a headless still.

mod acp;
mod autostart;
mod bots;
mod corners;
mod control_fixture;
mod hotkey;
mod desk;
mod i18n;
mod i18n_excel;
mod i18n_hand;
mod i18n_learn;
mod i18n_routines;
mod illus;
mod look;
mod pages;
mod pdf;
mod single_instance;
mod store;
mod tray;
mod ui;
mod update;

use std::time::Instant;

use chrono::NaiveDate;
use rune::{
    AppSpec, Color, Cx, El, Icon, TextEdit, TextStyle, Tx, WindowSpec, col, el, icon, row, spacer,
    text,
};
use rune_kit::{Kit, PaletteSeed, Select, SelectOption};

use i18n::t;
use store::Store;

const APP_TITLE: &str = if cfg!(feature = "dev-install") { "Vestra Dev" } else { "Vestra" };

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Search,
    Home,
    Today,
    Tasks,
    Scrum,
    Timeline,
    Projects,
    Calendar,
    Focus,
    Notes,
    Canvas,
    Assistant,
    Files,
    Archive,
    Templates,
    Settings,
}

/// The desktop app's sidebar: its order, its labels and its groups ("" has no heading).
const PAGES: [(Page, &str, &Icon, &str); 16] = [
    (Page::Search, "Search", &ui::SEARCH, ""),
    (Page::Home, "Home", &ui::HOME, ""),
    (Page::Notes, "Notes", &ui::NOTES, ""),
    (Page::Today, "Today", &ui::TODAY, ""),
    (Page::Assistant, "Vestra Bot", &ui::ASSISTANT, ""),
    (Page::Projects, "Projects", &ui::PROJECTS, "Work"),
    (Page::Tasks, "Tasks", &ui::TASKS, "Work"),
    (Page::Scrum, "Scrum", &ui::SCRUM, "Work"),
    (Page::Timeline, "Timeline", &ui::TIMELINE, "Work"),
    (Page::Calendar, "Calendar", &ui::CALENDAR, "Work"),
    (Page::Canvas, "Canvas", &ui::CANVAS, "Work"),
    (Page::Focus, "Focus", &ui::FOCUS, "Work"),
    (Page::Files, "Files", &ui::FILES, "Library"),
    (Page::Archive, "Archive & Trash", &ui::ARCHIVE, "Library"),
    (Page::Templates, "Templates", &ui::TEMPLATES, "Library"),
    (Page::Settings, "Settings", &ui::SETTINGS, "System"),
];

/// The task being edited in the dialog. Its fields are written when the dialog closes.
pub struct Detail {
    pub id: i64,
    pub priority: String,
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
    pub due: Option<i64>,
}

pub use pages::Timer;

pub struct App {
    pub page: Page,
    pub store: Store,
    /// The page-id and window point of the sidebar's right-click menu, when it is open.
    pub ctx_menu: Option<(i64, f32, f32)>,
    /// Key of the select that is open, if any.
    pub open: Option<String>,
    /// The sidebar folded to a rail of icons.
    pub slim: bool,
    /// The name being typed on the welcome card.
    pub welcome: TextEdit,
    pub new_task: TextEdit,
    /// The clock time Capture's reminder asks for, typed as `14:30`.
    pub remind_time: TextEdit,
    pub query: TextEdit,
    pub project_filter: Option<i64>,
    pub tasks: pages::TaskView,
    pub excel: pages::ExcelView,
    pub scrum: pages::ScrumView,
    pub projects: pages::ProjectsView,
    pub cal: pages::CalendarView,
    pub timeline: pages::TimelineView,
    pub nv: pages::NotesView,
    pub lib: pages::LibraryView,
    pub fv: pages::FilesView,
    pub set: pages::SettingsView,
    pub capture_kind: u8,
    pub palette: pages::PaletteView,
    pub sheet: pages::Sheet,
    pub detail: Option<Detail>,
    pub detail_title: TextEdit,
    pub detail_description: TextEdit,
    pub edits: pages::TaskEdits,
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
    pub blank_note: Option<i64>,
    pub note_reading: bool,
    pub trash_tab: bool,
    /// The row whose permanent delete waits for a second press.
    pub confirm: Option<String>,
    /// What waits for the delete confirm dialog.
    pub delete_ask: Option<pages::PendingDelete>,
    pub board: pages::Board,
    /// Id of the design preset mockups are drawn with.
    pub preset: String,
    pub chat: pages::Chat,
    pub bot_ui: pages::bot_view::BotUi,
    /// This window is the Notch, not the workspace.
    pub notch: bool,
    pub island: pages::Island,
    pub day: pages::Day,
    /// This window is a desktop widget.
    pub widget: Option<pages::Widget>,
    pub wv: pages::WidgetView,
    pub(crate) refreshed: Instant,
    /// Closing was held once because an edit could not be saved.
    warned: bool,
}

impl App {
    pub fn edit_task(&mut self, id: i64) {
        let Some(task) = self.store.task(id) else {
            return;
        };
        self.detail_title = TextEdit::new(task.title.clone());
        self.detail_description = TextEdit::new(task.description.clone());
        self.edits = pages::task_edits(self, task);
        self.detail = Some(Detail {
            id,
            priority: task.priority.clone(),
            project_id: task.project_id,
            sprint_id: task.sprint_id,
            due: task.due_date,
        });
    }

    pub fn toggle_done(&mut self, id: i64) {
        let Some(task) = self.store.task(id) else {
            return;
        };
        let next = if task.status == "done" {
            "todo"
        } else {
            "done"
        };
        self.store
            .write(|connection| vestra_core::set_task_status(connection, id, next.into()));
    }
}

fn init() -> App {
    // `widget today` on the command line draws that desktop widget alone.
    if let Some(widget) = named_widget() {
        let mut app = workspace(true);
        app.widget = Some(widget);
        return app;
    }
    workspace(is_notch())
}

fn named_widget() -> Option<pages::Widget> {
    let mut args = std::env::args().skip(1).skip_while(|arg| arg != "widget");
    args.nth(1).and_then(|id| pages::Widget::named(&id))
}

/// The app over an open workspace, before anything is fetched or started.
fn app_on(store: Store, notch: bool) -> App {
    i18n::set_indonesian(match store.setting("native.language").as_deref() {
        Some("id") => true,
        Some(_) => false,
        None => i18n::system_is_indonesian(),
    });
    let wanted = rune::extra_args();
    // A page is named on the command line by its first word: `canvas`, `archive`, `assistant`.
    let named = |name: &str| {
        name.rsplit(' ')
            .find(|word| *word != "&" && *word != "Trash")
            .unwrap_or(name)
            .to_owned()
    };
    let page = PAGES
        .iter()
        .find(|(_, name, _, _)| {
            wanted
                .iter()
                .any(|arg| arg.eq_ignore_ascii_case(&named(name)))
        })
        .or_else(|| {
            let bot = wanted.iter().any(|arg| arg.eq_ignore_ascii_case("assistant"));
            PAGES.iter().find(|entry| bot && entry.0 == Page::Assistant)
        })
        .map_or(Page::Home, |(page, _, _, _)| *page);
    // Search is the palette over Home, not a page of its own.
    let searching = page == Page::Search;
    let page = if searching { Page::Home } else { page };
    // Notes starts on the most recently edited note.
    let latest = store
        .notes
        .iter()
        .find(|note| note.folder != pages::ARCHIVE_FOLDER)
        .map(|note| (note.id, note.title.clone(), note.body.clone()));
    let preset =
        vestra_core::design_preset(&store.setting(pages::PRESET_SETTING).unwrap_or_default())
            .id
            .to_owned();
    App {
        page,
        store,
        ctx_menu: None,
        open: None,
        new_task: TextEdit::new(""),
        remind_time: TextEdit::new(""),
        query: TextEdit::new(""),
        project_filter: None,
        tasks: pages::TaskView {
            ..Default::default()
        },
        excel: pages::ExcelView::default(),
        slim: false,
        welcome: TextEdit::new(""),
        scrum: pages::ScrumView::default(),
        projects: pages::ProjectsView::default(),
        cal: pages::CalendarView::default(),
        timeline: pages::TimelineView::default(),
        nv: pages::NotesView::default(),
        lib: pages::LibraryView::default(),
        fv: pages::FilesView::default(),
        set: pages::SettingsView::default(),
        capture_kind: 0,
        palette: pages::PaletteView {
            open: searching,
            ..Default::default()
        },
        sheet: pages::Sheet::default(),
        detail: None,
        detail_title: TextEdit::new(""),
        detail_description: TextEdit::new(""),
        edits: pages::TaskEdits::default(),
        sprint: None,
        new_sprint: TextEdit::new(""),
        new_project: TextEdit::new(""),
        month: ui::today(),
        timer: Timer::default(),
        note: latest
            .as_ref()
            .map(|note| note.0)
            .filter(|_| !wanted.iter().any(|arg| arg == "list")),
        note_title: TextEdit::new(latest.as_ref().map_or(String::new(), |note| note.1.clone())),
        note_body: TextEdit::new(latest.map_or(String::new(), |note| note.2)),
        note_dirty: None,
        blank_note: None,
        note_reading: wanted.iter().any(|arg| arg == "read"),
        trash_tab: wanted.iter().any(|arg| arg == "trash"),
        confirm: None,
        delete_ask: None,
        board: pages::Board::default(),
        preset,
        chat: pages::Chat::default(),
        bot_ui: Default::default(),
        notch,
        // `notch open agenda` on the command line draws that tab of the open panel.
        island: pages::Island::shown(wanted),
        day: pages::Day::default(),
        widget: None,
        wv: pages::WidgetView::default(),
        refreshed: Instant::now(),
        warned: false,
    }
}

fn workspace(notch: bool) -> App {
    let mut app = app_on(Store::open(notch), notch);
    let wanted = rune::extra_args();
    if notch {
        if wanted.iter().any(|arg| arg == "traydemo") {
            pages::notch_tray::seed_demo();
        }
        pages::notch_bot::seed_demo(&wanted);
        app.island.shell.prefs = pages::notch_prefs(&app);
        pages::load_ai(&mut app);
        pages::load_skills(&mut app);
        return app;
    }
    // Canvas opens on the newest canvas, where the Assistant puts a design.
    let newest = app.store.canvases.last().map_or(1, |canvas| canvas.id);
    pages::show_canvas(&mut app, newest);
    if app.page == Page::Settings && wanted.iter().any(|arg| arg == "notch-settings") {
        app.set.section = 1;
    }
    pages::load_settings(&mut app);
    pages::bot_view::load(&mut app);
    pages::load_chats(&mut app);
    pages::load_ai(&mut app);
    pages::load_skills(&mut app);
    if let Some(id) = app.note {
        // The page the window starts on reads as any opened page does, pictures included.
        pages::open_note(&mut app, id);
    }
    app
}

/// The desktop app's tokens (`v2.css`), dark or light, with the saved palette applied.
fn palette_colors(name: Option<&str>) -> (&'static str, &'static str) {
    match name.unwrap_or("vestra") {
        "pink" => ("#120e13", ui::PINK_DARK),
        "cursor" => ("#181818", "#88c0d0"),
        "catppuccin" => ("#1e1e2e", "#b4befe"),
        "dracula" => ("#1d1e28", "#bd93f9"),
        "nord" => ("#2e3440", "#88c0d0"),
        "gruvbox" => ("#282828", "#83a598"),
        "tokyonight" => ("#1a1b26", "#7aa2f7"),
        "ayu" => ("#0b0e14", "#39bae6"),
        "one-dark" => ("#282c34", "#61afef"),
        "github" => ("#0d1117", "#58a6ff"),
        _ => ("#08090b", "#e5e5e5"),
    }
}

/// The Notch and the desktop widgets: always the dark they were drawn in, or the widget's light.
fn classic_kit(light: bool, palette: Option<&str>) -> Kit {
    let pink = palette == Some("pink");
    ui::set_theme(ui::Theme {
        light,
        pink,
        ..ui::Theme::CLASSIC
    });
    let (dark_bg, dark_accent) = palette_colors(palette);
    let (bg, fg, muted, faint, accent) = match (light, pink) {
        (true, true) => ("#ffffff", "#242127", "#59545b", "#6a646b", ui::PINK_LIGHT),
        (false, true) => (dark_bg, "#fff6fa", "#c9b6c1", "#ad99a5", dark_accent),
        (true, false) => ("#ffffff", "#1a1a1a", "#5c5c5c", "#666666", "#1c1c1c"),
        (false, false) => (dark_bg, "#fafafa", "#a1a1a1", "#8e8e8e", dark_accent),
    };
    let mut k = Kit::from_palette(PaletteSeed {
        bg: ui::rgb(bg),
        fg: ui::rgb(fg),
        accent: ui::rgb(accent),
    });
    if pink {
        k.c.border_focus = ui::rgb(accent);
        k.c.bg_contrast = ui::rgb(accent);
        k.c.text_contrast = ui::rgb("#171717");
    }
    let tint = |alpha: f32| if light { Color::BLACK } else { Color::WHITE }.alpha(alpha);
    if light || pink || matches!(palette, None | Some("vestra") | Some("troupe")) {
        k.c.layer_01 = ui::rgb("#111112");
        k.c.layer_02 = ui::rgb("#171b23");
    }
    k.c.text_base = ui::rgb(fg);
    k.c.text_muted = ui::rgb(muted);
    k.c.text_faint = ui::rgb(faint);
    k.c.icon_base = k.c.text_base;
    k.c.icon_muted = k.c.text_muted;
    k.c.icon_faint = k.c.text_faint;
    k.c.border_muted = tint(0.10);
    k.c.border_base = tint(if light { 0.42 } else { 0.34 });
    k.c.hover = tint(0.05);
    k.radius.sm = 7.0;
    k.radius.md = 7.0;
    k.radius.lg = 12.0;
    k.ty.ui = TextStyle::new(12.5, 400.0).lh(20.0);
    k.ty.ui_medium = TextStyle::new(12.5, 600.0).lh(20.0);
    k.ty.ui_compact = TextStyle::new(12.5, 400.0).lh(16.0);
    k
}

/// The colours the user chose, as the window draws with them.
pub(crate) fn kit_of(s: &App) -> Kit {
    let light = !s.notch && s.store.setting("native.theme").as_deref() == Some("light");
    let palette = (!s.notch)
        .then(|| s.store.setting("native.palette"))
        .flatten();
    if s.notch || s.widget.is_some() {
        classic_kit(light, palette.as_deref())
    } else {
        kit(light, palette.as_deref())
    }
}

/// The main window: warm paper by day, soft black by night, or the saved palette.
fn kit(light: bool, palette: Option<&str>) -> Kit {
    let mut k = classic_kit(light, palette);
    let pink = palette == Some("pink");
    let hex = |value: &str| rune::color::hex(value).unwrap_or(Color::WHITE);
    let vestra = matches!(palette, None | Some("vestra") | Some("troupe"));
    if light {
        k.c.page = hex(if pink { "#faf1f5" } else { "#f1f0ed" });
        if !pink {
            k.c.text_base = hex("#1e1d1a");
            k.c.text_muted = hex("#5d5b55");
            k.c.text_faint = hex("#75726a");
        }
    } else if vestra {
        k.c.page = hex("#0e0e10");
        k.c.text_base = hex("#f4f4f5");
        k.c.text_muted = hex("#a8a8b0");
        k.c.text_faint = hex("#8a8a93");
    }
    let page = k.c.page;
    k.c.bg_base = page;
    let ink = k.c.text_base;
    let (side, sunk) = match (light, pink) {
        (true, true) => (hex("#fffafc"), hex("#fdf4f8")),
        (true, false) => (hex("#fbfbf9"), hex("#f6f5f2")),
        (false, true) => (hex("#191319"), hex("#2a1f28")),
        _ if vestra => (hex("#141416"), hex("#202024")),
        _ => (ui::blend(page, ink, 0.03), ui::blend(page, ink, 0.075)),
    };
    ui::set_theme(ui::Theme {
        light,
        pink,
        classic: false,
        side,
        sunk,
    });
    if light || pink || vestra {
        k.c.layer_01 = ui::rgb("#111112");
        k.c.layer_02 = ui::rgb("#171b23");
    } else {
        k.c.layer_01 = ui::blend(page, ink, 0.05);
        k.c.layer_02 = ui::blend(page, ink, 0.11);
    }
    let on = [k.c.page, side, sunk, k.c.layer_01, k.c.layer_02];
    k.c.text_muted = ui::legible(k.c.text_muted, k.c.text_base, &on);
    k.c.text_faint = ui::legible(k.c.text_faint, k.c.text_base, &on);
    let tint = |alpha: f32| {
        if light { hex("#201e18") } else { Color::WHITE }.alpha(alpha)
    };
    k.c.icon_base = k.c.text_base;
    k.c.icon_muted = k.c.text_muted;
    k.c.icon_faint = k.c.text_faint;
    k.c.border_muted = tint(if light { 0.08 } else { 0.07 });
    k.c.border_base = tint(if light { 0.13 } else { 0.12 });
    k.c.hover = tint(if light { 0.045 } else { 0.05 });
    for (state, tone) in [
        (&mut k.c.success, "#4fcf8c"),
        (&mut k.c.warning, "#edbe5a"),
        (&mut k.c.danger, "#f2716b"),
        (&mut k.c.info, "#6bbfe8"),
    ] {
        let tone = ui::rgb(tone);
        state.fg = tone;
        state.icon = tone;
        state.bg = ui::blend(k.c.layer_01, tone, if light { 0.10 } else { 0.16 });
        state.border = ui::blend(k.c.layer_01, tone, 0.35);
    }
    if !pink {
        k.c.bg_contrast = ui::rgb("#e5e5e5");
        k.c.text_contrast = ui::rgb("#171717");
    }
    k.radius.sm = 6.0;
    k.radius.md = 8.0;
    k.radius.lg = 14.0;
    k.ty.ui = TextStyle::new(13.0, 400.0).lh(20.0);
    k.ty.ui_medium = TextStyle::new(13.0, 500.0).lh(20.0);
    k.ty.ui_compact = TextStyle::new(13.0, 400.0).lh(16.0);
    k.ty.small = TextStyle::new(12.0, 400.0).lh(16.0);
    k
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
        .on_toggle(move |s: &mut App| {
            s.open = if s.open.as_deref() == Some(&owned) {
                None
            } else {
                Some(owned.clone())
            }
        })
        .on_close(|s: &mut App| s.open = None)
        .on_choose(move |s: &mut App, value: &str, _: &mut Tx| {
            s.open = None;
            choose(s, value);
        })
}

/// The same select as a form's field: as wide as its place, with its own box.
pub fn select_field(
    s: &App,
    key: &str,
    options: Vec<SelectOption>,
    current: Option<&str>,
    choose: impl Fn(&mut App, &str) + Clone + 'static,
) -> Select {
    select(s, key, options, current, choose)
        .appearance(rune_kit::SelectAppearance::Field)
        .fill()
        .match_trigger_width()
}

/// The Pages group: the top-level notes, as the React sidebar lists them.
fn pages_tree(s: &App, k: &Kit, mut nav: El) -> El {
    const LIMIT: usize = 7;
    nav = nav.child(
        row()
            .w_full()
            .px(8.0)
            .pt(16.0)
            .pb(4.0)
            .center_y()
            .child(ui::eyebrow(t("Pages"), k))
            .child(spacer())
            .child(
                row()
                    .key("pages-new")
                    .size(24.0, 24.0)
                    .my(-4.0)
                    .mr(-6.0)
                    .center()
                    .radius(6.0)
                    .hover_fill(k.c.hover)
                    .role("button")
                    .press_on_return()
                    .label(t("New page"))
                    .focusable(true)
                    .child(icon(&ui::PLUS, 12.0).color(k.c.text_faint))
                    .on_press(|s: &mut App| {
                        pages::new_note(s, "Untitled", "", "", "");
                    }),
            ),
    );
    let roots = s.store.notes.iter().filter(|note| {
        note.parent_id.is_none()
            && note.deleted_at.is_none()
            && note.folder != pages::ARCHIVE_FOLDER
    });
    for note in roots.take(LIMIT) {
        let (id, on) = (note.id, s.page == Page::Notes && s.note == Some(note.id));
        let ink = if on { ui::active_ink(k) } else { k.c.text_muted };
        let title = if note.title.is_empty() {
            t("Untitled").to_owned()
        } else {
            note.title.clone()
        };
        let mut item = row()
            .key(format!("page-{id}"))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(7.0)
            .hover_fill(k.c.hover)
            .role("button")
            .press_on_return()
            .label(title.clone())
            .focusable(true)
            .child(icon(&ui::NOTES, 15.0).color(ink))
            .child(
                text(title)
                    .font(TextStyle::new(13.0, 500.0).lh(16.0))
                    .color(ink)
                    .truncate(),
            )
            .on_press(move |s: &mut App| {
                s.page = Page::Notes;
                (s.open, s.confirm) = (None, None);
                pages::open_note(s, id);
            })
            // The Menu key and Shift+F10 open it as well, so the keyboard goes into it.
            .on_secondary_press(move |s: &mut App, point, tx| {
                s.ctx_menu = Some((id, point.x, point.y));
                tx.focus("ctx-open", false);
            });
        if on {
            item = item.fill(k.c.layer_02);
        }
        nav = nav.child(item);
    }
    nav
}

/// `lights` leaves room above the workspace name for macOS's window buttons.
fn sidebar(s: &App, k: &Kit, lights: bool, narrow: bool) -> El {
    let slim = s.slim || narrow;
    let row_for = |page: Page, name: &'static str, glyph: &'static Icon| {
        // Scrum is a view of Tasks, so the Tasks row stays lit on it.
        let on = s.page == page
            || (page == Page::Tasks && matches!(s.page, Page::Scrum | Page::Timeline));
        let ink = if on { ui::active_ink(k) } else { k.c.text_muted };
        let mut item = row()
            .key(name)
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(7.0)
            .hover_fill(k.c.hover)
            .role("button")
            .press_on_return()
            .label(t(name))
            .focusable(true)
            .child(icon(glyph, 15.0).color(ink));
        item = if slim {
            item.px(0.0).center()
        } else {
            item.child(
                text(t(name))
                    .font(TextStyle::new(13.0, 500.0).lh(16.0))
                    .color(ink),
            )
        };
        let mut item = item.on_press_tx(move |s: &mut App, tx: &mut Tx| {
            tx.instant();
            s.bot_ui.fleet.interacted();
            if page == Page::Search {
                return pages::open_palette(s, tx);
            }
            s.palette.open = false;
            // Notes stays on a page whose edit could not be saved, and says so.
            if pages::leave_note(s) && page == Page::Notes {
                pages::discard_untouched_note(s);
                (s.note, s.nv.block) = (None, None);
            }
            if s.projects.open.is_some() {
                pages::close_project(s);
            }
            s.page = page;
            s.open = None;
            s.confirm = None;
        });
        if on {
            item = item.fill(k.c.layer_02);
        }
        item
    };
    let name = if slim {
        t("Expand sidebar")
    } else {
        t("Collapse sidebar")
    };
    let fold = row()
        .key("side-fold")
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .hover_fill(k.c.hover)
        .role("button")
        .press_on_return()
        .label(name)
        .focusable(true)
        .child(icon(&ui::PANEL, 15.0).color(k.c.text_faint))
        .on_press(|s: &mut App| s.slim = !s.slim);
    let kbd = ui::cap("Ctrl K", k);
    // The brand sits above the scrollable nav so it stays put while the menu scrolls.
    let brand = if slim {
        col()
            .w_full()
            .py(5.0)
            .mb(6.0)
            .gap(8.0)
            .items_center()
            .window_drag()
            .child(pages::switcher::button(s, true, k))
            .children((!narrow).then_some(fold))
    } else {
        row()
            .w_full()
            .pr(6.0)
            .py(1.0)
            .mb(10.0)
            .gap(8.0)
            .center_y()
            .window_drag()
            .child(pages::switcher::button(s, false, k))
            .child(spacer())
            .child(fold)
    };
    let mut nav = col()
        .key("nav")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default());
    if slim {
        nav = col()
            .key("nav")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(1.0)
            .scroll(rune::ScrollSpec::default());
    }
    // Open tasks due today or earlier, as the React sidebar counts them.
    let today = ui::today();
    let due = s
        .store
        .tasks
        .iter()
        .filter(|task| {
            !matches!(task.status.as_str(), "done" | "cancelled")
                && task.deleted_at.is_none()
                && task
                    .due_date
                    .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
                    .is_some_and(|at| at.with_timezone(&chrono::Local).date_naive() <= today)
        })
        .count();
    let mut group = "";
    for (page, name, glyph, heading) in PAGES
        .iter()
        .filter(|entry| entry.3 != "System" && !matches!(entry.0, Page::Scrum | Page::Timeline | Page::Assistant))
    {
        if *heading != group && !slim {
            group = heading;
            nav = nav.child(
                row()
                    .px(8.0)
                    .pt(16.0)
                    .pb(4.0)
                    .child(ui::eyebrow(t(heading), k)),
            );
        }
        let mut item = row_for(*page, name, glyph);
        if *page == Page::Search && !slim {
            item = item.child(spacer()).child(kbd.clone());
        }
        if *page == Page::Today && due > 0 && !slim {
            item = item.child(spacer()).child(
                ui::pill(due.to_string(), Some(ui::rgb("#6bbfe8")), k)
                    .h(18.0)
                    .radius(9.0),
            );
        }
        nav = nav.child(item);
        if *page == Page::Today && !slim {
            nav = pages_tree(s, k, nav);
        }
    }
    let mut foot = col()
        .w_full()
        .pt(8.0)
        .gap(2.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted);
    let card = if slim { None } else { pages::update_card(s, k) };
    if !slim
        && card.is_none()
        && let Some(info) = s.set.update.info().filter(|info| info.available)
    {
        let label = format!(
            "v{} · {}",
            info.latest,
            if s.set.update.busy() {
                t("Downloading…")
            } else {
                t("Available")
            }
        );
        foot = foot.child(
            row()
                .key("update-banner")
                .w_full()
                .mb(4.0)
                .px(8.0)
                .py(6.0)
                .gap(7.0)
                .center_y()
                .radius(8.0)
                .fill(k.c.success.fg.alpha(0.14))
                .border(1.0, k.c.success.fg.alpha(0.35))
                .role("button")
                .label(label.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    s.page = Page::Settings;
                    pages::select_settings(s, 7);
                })
                .child(el().size(6.0, 6.0).radius(3.0).fill(k.c.success.fg))
                .child(
                    text(label)
                        .font(TextStyle::new(12.0, 500.0))
                        .color(k.c.success.fg)
                        .grow(1.0)
                        .w(0.0)
                        .truncate(),
                ),
        );
    }
    foot = foot
        .children(card)
        .child(row_for(Page::Settings, "Settings", &ui::SETTINGS));
    // Saving happens by itself, so only a failure is worth a line, also in the narrow sidebar.
    let foot = foot.children(s.store.error.is_some().then(|| {
        let mut line = row()
            .key("not-saved")
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(7.0)
            .center_y()
            .role("status")
            .label(t("Not saved").to_owned())
            .child(el().size(6.0, 6.0).radius(3.0).fill(k.c.danger.fg));
        if slim {
            line = line.px(0.0).center();
        } else {
            line = line.child(text(t("Not saved")).font(TextStyle::new(12.0, 500.0)).color(k.c.danger.fg));
        }
        line
    }));
    col()
        .w(if slim { 52.0 } else { 236.0 })
        .h_full()
        .px(8.0)
        .pb(10.0)
        // The switcher stands at the same height here and in Vestra Bot.
        .pt(if lights { 38.0 } else if slim { 10.0 } else { 6.0 })
        .fill(ui::side())
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
        .child(brand)
        .children(if slim { None } else { pages::switcher::intro(s, k).map(|card| card.mb(8.0)) })
        .child(nav)
        .child(foot)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    // Pages change in place; the Notch keeps the React client's idle motion (bars, weather).
    cx.reduced_motion(!s.notch || cx.system_reduced_motion());
    // The Notch always stays dark.
    let light = !s.notch && s.store.setting("native.theme").as_deref() == Some("light");
    let k = kit_of(s);
    s.island.reduced_motion.set(cx.system_reduced_motion());
    if let Some(widget) = s.widget {
        return pages::widget_view(s, widget, &k);
    }
    if s.notch {
        cx.zoom(s.island.shell.zoom());
        let notch = pages::notch(s, &k);
        if s.island.anchor.is_some() && corners::keyed_notch() {
            return el()
                .w_full()
                .h_full()
                .fill(corners::key_color())
                .child(notch);
        }
        return notch;
    }
    if pages::welcome_due(s) {
        let controls = OWN_CONTROLS.then(|| window_controls(&k, cx.is_maximized()));
        return pages::onboarding(s, &k, controls);
    }
    let mut layer = Vec::new();
    let (title, group) = PAGES
        .iter()
        .find(|entry| entry.0 == s.page)
        .map_or(("Vestra", ""), |entry| (entry.1, entry.3));
    let mut body = col().key("page").w_full().px(28.0).py(22.0).gap(18.0);
    if let Some(error) = &s.store.error {
        body = body.child(
            text(error.clone())
                .font(k.ty.ui)
                .color(k.c.danger.fg)
                .wrap(),
        );
    }
    if !matches!(
        s.page,
        Page::Today
            | Page::Tasks
            | Page::Scrum
            | Page::Timeline
            | Page::Projects
            | Page::Focus
            | Page::Calendar
            | Page::Notes
            | Page::Files
            | Page::Archive
            | Page::Templates
            | Page::Home
            | Page::Assistant
    ) {
        let mut head = row().gap(10.0).child(
            text(t(title))
                .font(ui::display(20.0, 500.0))
                .color(k.c.text_base),
        );
        if s.page == Page::Tasks {
            let count = format!(
                "{} {} · {} {}",
                s.store.tasks.len(),
                t("tasks"),
                s.store.projects.len(),
                t("projects")
            );
            head = head.child(text(count).font(k.ty.ui).color(k.c.text_muted));
        }
        body = body.child(head.center_y());
    }
    // Two menus and a page do not fit beside each other in a small window.
    let narrow = cx.window_size().0 < 900.0;
    let room = cx.window_size().0 - if s.slim || narrow { 52.0 } else { 236.0 };
    if (s.slim || narrow)
        && s.page != Page::Assistant
        && let Some(card) = pages::switcher::intro(s, &k)
    {
        layer.push(ui::Finish::floating(card.w(244.0), &k).absolute(60.0, 8.0));
    }
    body = match s.page {
        Page::Search => pages::home(s, &k, body, room),
        Page::Templates => pages::templates(s, &k, room, &mut layer),
        Page::Home => pages::home(s, &k, body, room),
        Page::Today => body,
        Page::Tasks => body,
        Page::Scrum => body,
        Page::Timeline => pages::timeline(s, &k, &mut layer),
        Page::Projects => body,
        Page::Calendar => pages::calendar(s, &k, &mut layer),
        Page::Focus => pages::focus(s, &k, &mut layer),
        Page::Notes => pages::notes(
            s,
            &k,
            &mut layer,
            cx.window_size(),
            &pages::NoteSpots::read(s, cx),
        ),
        Page::Canvas => pages::canvas(s, &k),
        Page::Assistant => {
            let mut controls = row()
                .h_full()
                .child(el().w((cx.chrome_insets().trailing - 12.0).max(0.0)));
            if OWN_CONTROLS {
                controls = controls.child(window_controls(&k, cx.is_maximized()).mr(-12.0));
            }
            let lead = cx.chrome_insets().leading;
            pages::assistant(s, &k, &mut layer, cx.window_size().0, (lead, controls))
        }
        Page::Files => pages::files(s, &k),
        Page::Archive => pages::archive(s, &k, body),
        Page::Settings => pages::settings(s, &k, room),
    };
    pages::detail_dialog(s, &k, &mut layer, cx.window_size());
    pages::scrum_reopen_dialog(s, &k, &mut layer);
    pages::excel_dialog(s, &k, &mut layer, cx.window_size());
    pages::sheet(s, &k, &mut layer);
    pages::palette(s, &k, &mut layer);
    pages::flow_viewer(s, &k, &mut layer, cx.window_size());
    pages::ctx_menu(s, &k, &mut layer, cx.window_size().1);
    pages::note_delete_dialog(s, &k, &mut layer);
    pages::switcher::menu(s, &k, &mut layer);
    // The top bar's crumbs: the group, then the page.
    let crumb = |words: &str, ink: Color| {
        text(words.to_owned())
            .font(TextStyle::new(13.0, 500.0).lh(16.0))
            .color(ink)
            .truncate()
            .min_w(0.0)
    };
    // Long names give way before the window's buttons do.
    let mut crumbs = row().gap(6.0).center_y().shrink().min_w(0.0);
    if !group.is_empty() && group != "System" {
        crumbs = crumbs
            .child(crumb(t(group), k.c.text_muted))
            .child(icon(&ui::CHEVRON_RIGHT, 13.0).color(k.c.text_faint));
    }
    let title = match s.page {
        Page::Tasks | Page::Scrum | Page::Timeline => {
            crumbs = crumbs
                .child(crumb("Tasks", k.c.text_muted))
                .child(icon(&ui::CHEVRON_RIGHT, 13.0).color(k.c.text_faint));
            if s.page == Page::Scrum {
                let (project, _) = pages::scrum_crumbs(s);
                crumbs = crumbs
                    .child(crumb(&project, k.c.text_muted))
                    .child(icon(&ui::CHEVRON_RIGHT, 13.0).color(k.c.text_faint));
            }
            if s.page == Page::Tasks {
                "List".to_owned()
            } else if s.page == Page::Timeline {
                "Timeline".to_owned()
            } else {
                pages::scrum_crumbs(s).1
            }
        }
        Page::Archive => "Archive & Trash".to_owned(),
        Page::Settings => {
            crumbs = crumbs
                .child(crumb("Settings", k.c.text_muted))
                .child(icon(&ui::CHEVRON_RIGHT, 13.0).color(k.c.text_faint));
            pages::section_name(s).to_owned()
        }
        _ => t(title).to_owned(),
    };
    let notch_hidden = s.store.setting("notch.hidden").as_deref() == Some("true");
    let available = room;
    let compact_notes = s.page == Page::Notes && available < 1110.;
    let top = row()
        .w_full()
        .h(44.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .window_drag()
        .fill(ui::side())
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(if compact_notes {
            el()
        } else {
            crumbs.child(crumb(&title, k.c.text_base))
        })
        .child(spacer())
        .child(pages::notes_actions(s, &k, &mut layer, available))
        .child(if compact_notes || narrow || room < 780.0 {
            el().key("top-search")
                .size(28., 28.)
                .center()
                .radius(7.)
                .hover_fill(k.c.hover)
                .role("button")
                .label(t("Search"))
                .focusable(true)
                .press_on_return()
                .on_press_tx(pages::open_palette)
                .child(icon(&ui::SEARCH, 15.).color(k.c.text_muted))
        } else {
            row()
                .key("top-search")
                .w(230.0)
                .h(28.0)
                .pl(9.0)
                .pr(4.0)
                .gap(8.0)
                .center_y()
                .radius(8.0)
                .fill(ui::sunk(&k))
                .border(1.0, k.c.border_muted)
                .hover_fill(k.c.layer_02)
                .role("button")
                .press_on_return()
                .label(t("Search"))
                .focusable(true)
                .child(icon(&ui::SEARCH, 15.0).color(k.c.text_faint))
                .child(
                    text(t("Search"))
                        .font(TextStyle::new(12.0, 400.0))
                        .color(k.c.text_faint),
                )
                .child(spacer())
                .child(
                    ui::cap("Ctrl K", &k),
                )
                .on_press_tx(pages::open_palette)
        })
        .child(
            row()
                .key("top-notch")
                .size(28.0, 28.0)
                .center()
                .radius(8.0)
                .border(1.0, k.c.border_base)
                .hover_fill(k.c.hover)
                .role("button")
                .press_on_return()
                .label(t(if notch_hidden { "Show notch" } else { "Hide notch" }))
                .focusable(true)
                .child(if notch_hidden {
                    icon(&ui::EYE_OFF, 15.0).color(k.c.text_base)
                } else {
                    icon(&ui::MONITOR, 15.0).color(k.c.text_muted)
                })
                .on_press(toggle_notch),
        )
        .child(
            row()
                .key("top-theme")
                .size(28.0, 28.0)
                .center()
                .radius(8.0)
                .border(1.0, k.c.border_base)
                .hover_fill(k.c.hover)
                .role("button")
                .press_on_return()
                .label(t(if light { "Dark mode" } else { "Light mode" }))
                .focusable(true)
                .child(icon(if light { &ui::MOON } else { &ui::SUN }, 15.0).color(k.c.text_muted))
                .on_press(move |s: &mut App| {
                    let next = if light { "dark" } else { "light" };
                    s.store.write(move |connection| {
                        vestra_core::write_setting(connection, "native.theme", next)
                    });
                }),
        )
        .child(
            row()
                .key("top-new")
                .h(28.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(7.0)
                .fill(ui::rgb("#e5e5e5"))
                .role("button")
                .press_on_return()
                .label(t("New"))
                .focusable(true)
                .child(icon(&ui::PLUS, 15.0).color(ui::rgb("#171717")))
                .child(
                    text(t("New"))
                        .font(TextStyle::new(12.0, 500.0))
                        .color(ui::rgb("#171717")),
                )
                .on_press(|s: &mut App| pages::open_sheet(s, pages::SheetTab::Note, "")),
        )
        // The window's own buttons sit over the bar's trailing edge.
        .child(el().w((cx.chrome_insets().trailing - 16.0 + 4.0).max(0.0)));
    let top = if OWN_CONTROLS {
        top.child(window_controls(&k, cx.is_maximized()))
    } else {
        top
    };
    let body = if s.page == Page::Today {
        pages::today(s, &k, room)
    } else if s.page == Page::Tasks {
        pages::tasks(s, &k, &mut layer)
    } else if s.page == Page::Scrum {
        pages::scrum(s, &k, &mut layer)
    } else if s.page == Page::Projects {
        pages::projects(s, &k, &mut layer)
    } else if matches!(
        s.page,
        Page::Focus
            | Page::Calendar
            | Page::Notes
            | Page::Files
            | Page::Settings
            | Page::Templates
            | Page::Assistant
    ) {
        body
    } else {
        body.scroll(rune::ScrollSpec::default())
    };
    let trouble = matches!(
        s.page,
        Page::Today
            | Page::Tasks
            | Page::Scrum
            | Page::Timeline
            | Page::Projects
            | Page::Focus
            | Page::Notes
            | Page::Canvas
    )
    .then(|| trouble(s, &k))
    .flatten();
    let main = col()
        .key("workspace-main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        // The bot page has a header of its own.
        .children((s.page != Page::Assistant).then_some(top))
        .children(trouble)
        .child(body.grow(1.0).min_h(0.0));
    // Pages and sections change in place: nothing the window gains or loses fades.
    let shell = row()
        .w_full()
        .h_full()
        .fill(k.c.page)
        .instant_changes()
        .on_key_preview(|s: &mut App, key: &rune::KeyEvent, tx: &mut Tx| {
            s.bot_ui.fleet.interacted();
            if matches!(key.key, rune::Key::Escape) && pages::switcher::escape(s) {
                return true;
            }
            if matches!(key.key, rune::Key::Escape) && s.page==Page::Assistant && s.ctx_menu.is_none() && !s.palette.open && s.open.is_none() && !s.sheet.open && s.detail.is_none() && pages::bot_view::escape(s) {return true;}
            if matches!(key.key, rune::Key::Escape)
                && let Some((page, ..)) = s.ctx_menu.take()
            {
                tx.focus(format!("page-{page}"), false);
                return true;
            }
            if key.is_command('s') {
                pages::flush_note(s);
                return true;
            }
            if matches!(key.key, rune::Key::Enter)
                && (key.mods.cmd || key.mods.ctrl)
                && !s.palette.open
                && !s.sheet.open
                && s.board.editing.is_none()
            {
                pages::open_sheet(s, pages::SheetTab::Task, "");
                return true;
            }
            if key.is_command('f') && s.page == Page::Notes && s.note.is_some() && !s.palette.open {
                pages::find_in_note(s, tx);
                return true;
            }
            if !key.is_command('k') {
                return false;
            }
            if s.palette.open {
                s.palette.open = false;
            } else {
                pages::open_palette(s, tx);
            }
            true
        })
        .children((s.page != Page::Assistant).then(|| sidebar(s, &k, cfg!(target_os = "macos"), narrow)))
        .child(main);
    let root = rune_kit::root(shell, layer);
    if s.page == Page::Notes && s.detail.is_none() {
        let width = cx.window_size().0;
        root.on_paste_content(move |s: &mut App, content: &rune::ClipboardContent, _: &mut Tx| {
            pages::paste_note(s, content, width)
        })
    } else if s.page == Page::Canvas && s.detail.is_none() && !s.board.workflow_active() {
        root.on_paste_content(|s: &mut App, content: &rune::ClipboardContent, _: &mut Tx| {
            pages::paste_canvas(s, content)
        })
    } else {
        root
    }
}

/// Why the last change was not saved, under the top bar of the pages with no place of their own
/// for it.
fn trouble(s: &App, k: &Kit) -> Option<El> {
    let error = s.store.error.as_ref()?;
    Some(
        row()
            .key("trouble")
            .w_full()
            .pl(28.0)
            .pr(16.0)
            .py(6.0)
            .gap(12.0)
            .center_y()
            .fill(k.c.danger.bg)
            .role("alert")
            .label(t(error).to_owned())
            .child(
                text(t(error).to_owned())
                    .font(TextStyle::new(13.0, 500.0).lh(18.0))
                    .color(k.c.danger.fg)
                    .wrap()
                    .grow(1.0)
                    .w(0.0),
            )
            .child(
                pages::dismiss_button(k)
                    .key("trouble-close")
                    .on_press(|s: &mut App| s.store.error = None),
            ),
    )
}

fn poll(s: &mut App, _: f64, tx: &mut Tx) -> bool {
    if let Some(widget) = s.widget {
        return pages::desk_widgets::poll(s, widget, tx);
    }
    let mut changed = pages::poll_chat(s, tx);
    if single_instance::take_open_main() {
        show_main(tx);
        changed = true;
    }
    changed |= pages::tick_update(s, tx);
    changed |= pages::notch_tray::tick(s, tx);
    // Settings lives in the main window; the Notch window must not take its answers.
    let moved = s.notch && s.store.location_changed();
    if moved || s.store.stale() {
        if !s.notch {
            pages::flush_note(s);
        }
        s.store.reload();
        if moved {
            s.refreshed = Instant::now();
            s.timer.task = None;
            if s.island.key == "notch" {
                pages::desk_widgets::apply(s);
            }
            s.query = TextEdit::new("");
            s.island.city = rune::TextEdit::new("");
            s.island.city_edit = false;
            s.island.capture_project = None;
            s.island.captured.clear();
            s.island.shell.prefs = pages::notch_prefs(s);
        }
        changed = true;
    }
    if !s.notch {
        changed |= pages::bot_view::poll(s, tx);
        changed |= pages::follow_saved(s);
        if s.page != Page::Notes {
            changed |= pages::discard_untouched_note(s);
        }
        if let Some(jump) = take_notch_jump() {
            refresh_main(s, Some(jump));
            changed = true;
        }
        changed |= pages::canvas_workflow_view::tick(s, tx);
        changed |= pages::pdf_tools::tick(s, tx);
        changed |= pages::tick_zoom(s);
        if s.page == Page::Settings && s.set.section == 1 {
            changed |= pages::tick_preview(s, tx);
        }
        changed |= pages::tick_ai(s, tx);
        changed |= pages::tick_skills(s);
        changed |= pages::tick_usage(s);
        changed |= pages::tick_models(s, tx);
        changed |= pages::tick_whatsapp(s,tx);

        changed |= pages::tick_phone_capture(s, tx);
        pages::notch_bot::share(s);
    }
    pages::tick_backup(s, tx);
    changed |= pages::tick_focus(s, tx);
    if s.notch {
        changed |= pages::tick_notch(s, tx);
        if s.island.key == "notch" {
            changed |= tick_bots_in_tray(s, tx);
        }
        if s.refreshed.elapsed() >= pages::NOTCH_REFRESH {
            s.refreshed = Instant::now();
            if s.store.external_changes() {
                s.store.reload();
            }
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
    let allow_quit = !s.notch || !MAIN_OPEN.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(action) = tray::take_action(allow_quit) {
        match action {
            tray::Action::Open => show_main(tx),
            tray::Action::Quit => quit_on_close(s, tx),
            tray::Action::Reports => open_in_main(NotchJump::Reports, tx),
        }
        changed = true;
    }
    changed |= pages::tick_alerts(s, tx);
    changed |= pages::desk_widgets::tick_note_alerts(s, tx);
    changed
}

/// Checks the bots' schedules from the primary Notch while no main window is there to do it.
fn tick_bots_in_tray(s: &mut App, tx: &mut Tx) -> bool {
    let loaded = !s.bot_ui.fleet.bots.is_empty();
    if MAIN_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        if loaded {
            s.bot_ui = Default::default();
        }
        return false;
    }
    if !loaded {
        pages::bot_view::load(s);
        s.bot_ui.fleet.in_background();
    }
    pages::bot_view::poll(s, tx)
}

/// Saves what is still being typed on any page. False when something could not be saved.
fn keep_edits(s: &mut App) -> bool {
    if s.notch {
        return true;
    }
    pages::save_name(s);
    let note = pages::leave_note(s);
    let canvas = pages::commit_editing(s);
    pages::save_detail(s) && note && canvas
}

fn save_on_exit(s: &mut App, _: &mut Tx) {
    if s.store.root.as_deref().is_some_and(|root|bots::control::next_check(root).is_some() || control_fixture::has_worker(root) || bots::local_fixture::active_for(root)){bots::control::stop_now();}
    keep_edits(s);
    pages::discard_untouched_note(s);
    // A sign-in window must not outlive the app that reads it.
    let closed = look::close();
    tray::stop();
    if let Some(closed) = closed {
        closed.join().ok();
    }
}

/// The desktop app's faces: DM Sans for text, Manrope for headings (both OFL, see `assets/`).
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/DMSans.ttf"),
    include_bytes!("../assets/Manrope.ttf"),
    // One family for the text of a note, headings included: see scripts/notes-font.py.
    include_bytes!("../assets/VestraNotes.ttf"),
    include_bytes!("../assets/VestraNotesHeading.ttf"),
];

fn is_notch() -> bool {
    std::env::args().skip(1).any(|arg| arg == "notch")
}

fn place_notch(state: &mut App, display: &rune::Display) {
    let center = display.position.0 + display.size.0 as i32 / 2;
    state.island.shell.display_width = (f64::from(display.size.0) / display.scale) as f32;
    state.island.anchor = Some((center, display.position.1, display.scale));
}

/// One Notch window at the top centre of `display`. The primary display keeps the key
/// `notch`, so the tray and shortcuts keep finding it; the others count up from `notch-2`.
fn notch_window(display: &rune::Display, key: &str) -> WindowSpec<App> {
    let (width, height) = pages::NOTCH_SIZE;
    let pill = (f64::from(width) * display.scale).round() as i32;
    let position = Some((display.position.0 + (display.size.0 as i32 - pill) / 2, display.position.1));
    let mut state = workspace(true);
    state.island.key = key.to_owned();
    place_notch(&mut state, display);
    let transparent = !corners::keyed_notch() && std::env::var_os("VESTRA_NOTCH_OPAQUE").is_none();
    let options = rune::WindowOptions {
        // An X11 session without a compositor shows nothing of a transparent window, so
        // VESTRA_NOTCH_OPAQUE=1 trades the rounded lower corners for a window that draws.
        transparent,
        borderless: true,
        always_on_top: true,
        resizable: false,
        position,
        min_size: Some((0.0, 0.0)),
        ..rune::WindowOptions::default()
    }
    .windows(rune::WindowsWindowOptions::default().skip_taskbar(true));
    let window = WindowSpec::new(key, spec("Vestra Notch", (width, height)));
    let window = if transparent {
        window
    } else {
        window.cpu_first(rune::CpuFirst::Only)
    };
    window
        .state(state)
        .configured_options(options)
        .resize_anchor(rune::ResizeAnchor::Top)
        .on_window(corners::register_notch)
        .on_window_released(corners::release_notch)
}

/// One desktop widget, where it was last left.
pub fn widget_window(
    widget: pages::Widget,
    store: &store::Store,
    displays: &[rune::Display],
) -> WindowSpec<App> {
    let saved = pages::desk_widgets::saved_place(store, widget);
    let mut state = workspace(true);
    state.widget = Some(widget);
    // As the Notch: native alpha where there is a GPU window, a keyed CPU window on Windows.
    let transparent = !corners::keyed_notch() && std::env::var_os("VESTRA_NOTCH_OPAQUE").is_none();
    let options = rune::WindowOptions {
        transparent,
        borderless: true,
        always_on_top: store.setting("widgets.on_top").as_deref() == Some("true"),
        resizable: false,
        position: pages::desk_widgets::position(widget, saved, displays),
        min_size: Some((0.0, 0.0)),
        ..rune::WindowOptions::default()
    }
    .windows(rune::WindowsWindowOptions::default().skip_taskbar(true));
    let window = WindowSpec::new(widget.key(), spec("Vestra widget", widget.size()));
    let window = if transparent {
        window
    } else {
        window.cpu_first(rune::CpuFirst::Only)
    };
    window
        .state(state)
        .configured_options(options)
        .on_window(pages::desk_widgets::register)
        .on_window_released(pages::desk_widgets::release)
}

fn widget_windows(displays: &[rune::Display]) -> Vec<WindowSpec<App>> {
    let store = store::Store::open(true);
    pages::desk_widgets::parse(&store.setting("widgets.shown").unwrap_or_default())
        .into_iter()
        .map(|widget| widget_window(widget, &store, displays))
        .collect()
}

/// A Notch for every display: the primary first, then the others left to right.
fn notch_displays(displays: &[rune::Display]) -> impl Iterator<Item = (String, &rune::Display)> {
    let mut ordered: Vec<&rune::Display> = displays.iter().collect();
    ordered.sort_by_key(|display| (!display.primary, display.position.0));
    ordered.into_iter().enumerate().map(|(index, display)| {
        let key = if index == 0 {
            "notch".to_owned()
        } else {
            format!("notch-{}", index + 1)
        };
        (key, display)
    })
}

fn notch_display<'a>(displays: &'a [rune::Display], key: &str) -> Option<&'a rune::Display> {
    notch_displays(displays).find_map(|(name, display)| (name == key).then_some(display))
}

fn notch_windows(displays: &[rune::Display]) -> Vec<WindowSpec<App>> {
    notch_displays(displays)
        .map(|(key, display)| notch_window(display, &key))
        .collect()
}

fn toggle_notch(s: &mut App) {
    let displays = rune::displays();
    let hidden = s.store.setting("notch.hidden").as_deref() == Some("true");
    let show = hidden
        || notch_displays(&displays).any(|(key, display)| !corners::notch_visible(&key, display));
    let next = if show { "false" } else { "true" };
    if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
        eprintln!("notch toolbar: hidden={hidden} show={show} displays={}", displays.len());
    }
    if s.store
        .write(|db| vestra_core::write_setting(db, "notch.hidden", next))
        .is_none()
    {
        return;
    }
    if show {
        // A closed window cannot poll the saved setting. A hidden host may be asleep.
        for (key, display) in notch_displays(&displays) {
            if !corners::show_notch(&key) {
                rune::open_window(notch_window(display, &key));
            }
        }
        pages::notch_restored();
    }
    pages::prefs_saved();
}

/// The bar draws the three buttons the frameless React window has, as React did on Windows
/// and Linux. macOS keeps its own.
const OWN_CONTROLS: bool = !cfg!(target_os = "macos");
const BAR_H: f32 = 44.0;

/// The top bar is the titlebar, as in the frameless React window.
fn bar() -> rune::Titlebar {
    rune::Titlebar::new(BAR_H)
        .own_frame(true)
        .controls(!OWN_CONTROLS)
}

fn window_controls(k: &Kit, maximized: bool) -> El {
    let button = |key: &'static str, name: &'static str, glyph: &'static rune::Icon| {
        row()
            .key(key)
            .w(42.0)
            .h(44.0)
            .center()
            .hover_fill(k.c.hover)
            .role("button")
            .label(t(name))
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 13.0).color(k.c.text_faint))
    };
    let (name, glyph) = if maximized {
        ("Restore", &ui::COPY)
    } else {
        ("Maximize", &ui::MAXIMIZE)
    };
    row()
        .ml(4.0)
        .mr(-16.0)
        .child(
            button("win-min", "Minimize", &ui::MINUS)
                .on_press_tx(|_: &mut App, tx: &mut Tx| tx.minimize()),
        )
        .child(
            button("win-max", name, glyph)
                .on_press_tx(|_: &mut App, tx: &mut Tx| tx.toggle_maximized()),
        )
        .child(
            button("win-close", "Close", &ui::CLOSE)
                .hover_fill(ui::rgb("#e5484d"))
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if ask_close(s, tx) == rune::CloseResponse::Close {
                        tx.close_window();
                    }
                }),
        )
}

fn spec(title: &'static str, size: (f32, f32)) -> AppSpec<App> {
    AppSpec {
        poll: Some(poll),
        setup: Some(pages::share_wakes),
        fonts: FONTS,
        families: ("DM Sans", "ui-monospace"),
        ..AppSpec::new(title, size, init, view)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum NotchJump {
    Page(Page),
    Task(i64),
    Note(i64),
    File(i64),
    Settings(usize),
    /// The newest bot report nobody opened yet.
    Reports,
    Report(i64),
    /// The chat of this bot.
    Chat(i64),
    Make(i64,[u8;32]),
    SkillReview(i64,i64),
    SkillPermission(i64,i64),
    WorkflowLaunch(i64,[u8;64]),
    Group,
}

static PENDING_JUMP: std::sync::Mutex<Option<NotchJump>> = std::sync::Mutex::new(None);

fn take_notch_jump() -> Option<NotchJump> {
    PENDING_JUMP.lock().ok().and_then(|mut slot| slot.take())
}

fn refresh_main(s: &mut App, jump: Option<NotchJump>) {
    pages::flush_note(s);
    s.store.refresh_on_focus();
    let Some(jump) = jump else { return };
    match jump {
        NotchJump::Page(Page::Assistant) => pages::bot_view::enter(s, true),
        NotchJump::Page(page) => {
            s.page = page;
        }
        NotchJump::Task(id) => {
            s.page = Page::Tasks;
            s.edit_task(id);
        }
        NotchJump::Note(id) => {
            s.page = Page::Notes;
            pages::open_note(s, id);
        }
        NotchJump::File(id) => {
            s.page = Page::Files;
            s.fv.picked = Some(id);
        }
        NotchJump::Settings(section) => {
            s.page = Page::Settings;
            pages::select_settings(s, section);
        }
        NotchJump::Reports => pages::bot_remind::open_newest(s),
        NotchJump::Report(id) => pages::bot_remind::open_report(s, id),
        NotchJump::Chat(bot) => pages::bot_view::open_chat(s, bot),
        NotchJump::Make(id,root)=>pages::bot_make::open_item(s,id,root),
        NotchJump::SkillReview(bot,id)=>pages::bot_view::open_skill_review(s,bot,id),
        NotchJump::SkillPermission(bot,id)=>pages::bot_view::open_skill_permission(s,bot,id),
        NotchJump::WorkflowLaunch(id,hash)=>pages::canvas_workflow_view::open_trigger_launch(s,pages::canvas_workflow_triggers::LaunchRef{id,digest:String::from_utf8_lossy(&hash).into_owned()}),
        NotchJump::Group=>pages::bot_view::open_group(s),
    }
}

/// Picks up what the Notch saved while the main window was in the background.
fn reread(s: &mut App, focused: bool, _: &mut Tx) {
    s.bot_ui.away = !focused;
    if focused {
        refresh_main(s, take_notch_jump());
    }
    // A window that is minimized next may not poll again before the bot has answered.
    pages::notch_bot::share(s);
}

static MAIN_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn quit_on_close(s: &mut App, tx: &mut Tx) {
    if !s.notch {
        MAIN_OPEN.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    save_on_exit(s, tx);
    tx.quit();
}

/// An Assistant reply still on its way is saved only by this window, so it minimizes instead.
/// Words that could not be saved keep the window open once, with the reason; closing it again
/// closes it.
fn ask_close(s: &mut App, tx: &mut Tx) -> rune::CloseResponse {
    if keep_edits(s) {
        s.warned = false;
    } else if !std::mem::replace(&mut s.warned, true) {
        if s.note_dirty.is_some() && s.detail.is_none() {
            s.page = Page::Notes;
        }
        return rune::CloseResponse::Defer;
    }
    if s.chat.busy() || s.bot_ui.parked.values().any(|chat|chat.busy()) {
        tx.minimize();
        rune::CloseResponse::Defer
    } else {
        rune::CloseResponse::Close
    }
}

/// Closing the main window leaves Vestra running with the Notch and the tray, as in React;
/// the tray's Quit ends it. Without a tray (Linux) closing quits.
fn close_main(s: &mut App, tx: &mut Tx) {
    MAIN_OPEN.store(false, std::sync::atomic::Ordering::Relaxed);
    keep_edits(s);
    pages::notch_bot::left();
    if !cfg!(windows) || cfg!(feature = "dev-install") {
        quit_on_close(s, tx);
    }
}

fn main_window() -> WindowSpec<App> {
    MAIN_OPEN.store(true, std::sync::atomic::Ordering::Relaxed);
    WindowSpec::new("main", spec(APP_TITLE, MAIN_SIZE))
        .centered()
        .titlebar(bar())
        .state(workspace(false))
        .on_window(corners::register_notch)
        .on_focus(reread)
        .on_close_request(ask_close)
        .on_close(close_main)
}

const MAIN_SIZE: (f32, f32) = (1180.0, 760.0);

/// The main window in the exact middle of the primary display's work area, at its normal size.
fn centered_main_window(displays: &[rune::Display]) -> WindowSpec<App> {
    let Some(display) = displays.iter().find(|display| display.primary).or(displays.first()) else {
        return main_window();
    };
    let (left, top) = centered(display.work_area(), display.scale);
    // The position is the frame's corner, and the frame starts one resize border left of what shows.
    let position = (left - resize_border(display.scale), top);
    main_window().options(rune::WindowOptions { position: Some(position), ..rune::WindowOptions::default() })
}

#[cfg(windows)]
fn resize_border(scale: f64) -> i32 {
    use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SM_CXPADDEDBORDER, SM_CXSIZEFRAME};
    let dpi = (scale * 96.0).round() as u32;
    // SAFETY: reads two system metrics.
    unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) }
}

#[cfg(not(windows))]
fn resize_border(_: f64) -> i32 {
    0
}

fn centered(((left, top), (wide, tall)): ((i32, i32), (u32, u32)), scale: f64) -> (i32, i32) {
    let gap = |room: u32, side: f32| ((f64::from(room) - f64::from(side) * scale) / 2.0).max(0.0) as i32;
    (left + gap(wide, MAIN_SIZE.0), top + gap(tall, MAIN_SIZE.1))
}

/// Brings the main window forward, opening it first when the app started without it.
pub fn show_main(tx: &mut Tx) {
    if !MAIN_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        rune::open_window(main_window());
    }
    tx.focus_window("main");
    corners::restore_window("main");
}

/// Focuses the main window and navigates it to a page, task, note, or file chosen in the Notch.
pub fn open_in_main(jump: NotchJump, tx: &mut Tx) {
    if let Ok(mut slot) = PENDING_JUMP.lock() {
        *slot = Some(jump);
    }
    show_main(tx);
}

fn main() {
    if std::env::args_os().nth(1).as_deref()==Some(std::ffi::OsStr::new("--vestra-group-worker")){
        return pages::group_worker_main();
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(control_fixture::WORKER_FLAG)) {
        if let Some(nonce)=std::env::args().nth(2){control_fixture::run_worker(&nonce);}
        return;
    }
    if bots::local_fixture::worker_requested() { std::process::exit(bots::local_fixture::worker()); }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--pdf-worker")) {
        return pdf::run_worker();
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--read-worker")) {
        return look::run_worker();
    }
    bots::local_fixture::pin_self_at_start();
    // The running app's icon for Alt+Tab, the taskbar and window switchers; the
    // installer's icon only covers shortcuts and the executable itself.
    let _ = rune::set_app_icon(include_bytes!("../assets/icon.png").to_vec());
    // Headless stills and other tooling flags drive one window.
    if std::env::args()
        .skip(1)
        .any(|arg| arg.starts_with("--") && arg != autostart::FLAG)
    {
        let size = if let Some(widget) = named_widget() {
            widget.size()
        } else if is_notch() {
            pages::notch_size(&workspace(true))
        } else {
            (1180.0, 760.0)
        };
        return rune::App::new(spec("Vestra", size))
            .titlebar(bar())
            .on_close(save_on_exit)
            .on_quit(save_on_exit)
            .run();
    }
    let at_login = autostart::launched_at_login();
    let claim = single_instance::claim(at_login);
    if matches!(claim, single_instance::Claim::Duplicate) {
        return;
    }
    std::thread::spawn(look::sweep);
    if cfg!(feature = "dev-install") {
        // Its Notch would lie over the one of the installed app, so a test asks for it.
        let notch = std::env::var_os("VESTRA_DEV_NOTCH").is_some();
        return rune::run_windows(move |displays| {
            let mut windows = vec![centered_main_window(displays)];
            windows.extend(notch_windows(displays).into_iter().filter(|_| notch));
            windows
        });
    }
    if at_login {
        if !autostart::allowed() {
            return;
        }
        autostart::wait_for_desktop();
    }
    autostart::enable_once();
    tray::start();
    hotkey::start();
    rune::run_windows(move |displays| {
        // Started at sign-in, only the Notch shows; it opens the main window when asked.
        let mut windows = if at_login {
            Vec::new()
        } else {
            vec![centered_main_window(displays)]
        };
        windows.extend(notch_windows(displays));
        windows.extend(widget_windows(displays));
        windows
    });
    drop(claim);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebar_speaks_of_saving_only_when_it_fails() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path());
        app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
        let mut rt = rune::Runtime::new(app, view, (1280.0, 860.0), rune::Env::new(true, 1.0));
        let shown = |rt: &rune::Runtime<App>| rt.elements().iter().any(|el| el.key.as_deref() == Some("not-saved") && !el.exiting);
        // The narrow sidebar of a small window has no words, so its dot has to say it.
        for width in [1280.0, 760.0] {
            rt.set_viewport((width, 860.0), 1.0);
            rt.state.store.error = None;
            for _ in 0..4 {
                rt.frame(1.0 / 60.0);
            }
            assert!(!shown(&rt), "{width}");
            rt.state.store.error = Some("disk I/O error".into());
            rt.set_viewport((width + 1.0, 860.0), 1.0);
            for _ in 0..4 {
                rt.frame(1.0 / 60.0);
            }
            assert!(shown(&rt), "{width}");
        }
    }

    #[test]
    fn the_main_window_opens_in_the_middle_of_the_work_area() {
        // 1920x1040 above a 40px taskbar, at 100% and at 125%.
        assert_eq!(centered(((0, 0), (1920, 1040)), 1.0), (370, 140));
        assert_eq!(centered(((0, 0), (1920, 1040)), 1.25), (222, 45));
        // A second monitor to the left, and one too small for the window.
        assert_eq!(centered(((-1920, 0), (1920, 1040)), 1.0), (-1550, 140));
        assert_eq!(centered(((0, 0), (1024, 728)), 1.0), (0, 0));
    }

    #[test]
    fn notch_recovery_uses_the_same_keys_after_displays_are_reordered() {
        let display = |x, primary| rune::Display {
            id: None,
            name: None,
            position: (x, 0),
            size: (1920, 1080),
            scale: 1.0,
            primary,
        };
        let screens = [display(1920, false), display(-1920, false), display(0, true)];
        let keys: Vec<_> = notch_displays(&screens)
            .map(|(key, display)| (key, display.position.0))
            .collect();
        assert_eq!(keys, [("notch".into(), 0), ("notch-2".into(), -1920), ("notch-3".into(), 1920)]);

        let remaining = [display(1920, false), display(0, true)];
        assert_eq!(notch_display(&remaining, "notch-2").unwrap().position, (1920, 0));
        assert!(notch_display(&remaining, "notch-3").is_none());
    }

    #[test]
    fn pink_follows_the_window_mode_and_resets_for_the_notch() {
        for (light, accent) in [(true, "#b52461"), (false, "#f3a9c5")] {
            let k = kit(light, Some("pink"));
            assert_eq!(k.c.bg_contrast, ui::rgb(accent));
            assert_eq!(ui::rgb("#e5e5e5"), k.c.bg_contrast);
            assert_eq!(ui::rgb("#171717"), k.c.text_contrast);
        }
        classic_kit(false, None);
        assert_eq!(ui::rgb("#e5e5e5"), rune::color::hex("#e5e5e5").unwrap());
    }

    #[test]
    fn palette_colors_apply_named_palettes_and_default_to_vestra() {
        assert_eq!(palette_colors(None), ("#08090b", "#e5e5e5"));
        assert_eq!(palette_colors(Some("vestra")), ("#08090b", "#e5e5e5"));
        assert_eq!(palette_colors(Some("nord")), ("#2e3440", "#88c0d0"));
        assert_eq!(palette_colors(Some("tokyonight")), ("#1a1b26", "#7aa2f7"));
        assert_eq!(palette_colors(Some("troupe")), ("#08090b", "#e5e5e5"));
        assert_eq!(palette_colors(Some("unknown")), ("#08090b", "#e5e5e5"));
    }

    #[test]
    fn notch_jump_round_trips_through_pending_slot() {
        if let Ok(mut slot) = PENDING_JUMP.lock() {
            *slot = Some(NotchJump::Page(Page::Calendar));
        }
        assert!(take_notch_jump() == Some(NotchJump::Page(Page::Calendar)));
        assert!(take_notch_jump().is_none());
    }
}

/// A workspace of its own in `root`, with nothing started around it.
#[cfg(test)]
pub(crate) fn test_app(root: &std::path::Path) -> App {
    vestra_core::ensure_layout(root).unwrap();
    drop(vestra_core::open_database(&vestra_core::database_path(root)).unwrap());
    app_on(Store::at(Some(root.to_owned()), false), false)
}

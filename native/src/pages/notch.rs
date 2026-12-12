//! Notch: the pill at the top centre of the screen that opens into a panel on hover, as in
//! the desktop app (`notch.tsx`, `notch.css`). It is a second window over the same workspace.

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::focus::clock;
use super::island::{self, Mode, Pill, Shell, Style};
use super::notch_ask;
use super::notch_msg;
use super::notch_desk;
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};

/// The collapsed pill when nothing needs attention.
pub const NOTCH_SIZE: (f32, f32) = (148.0, 36.0);
const PANEL_SIZE: (f32, f32) = (420.0, 390.0);
/// How often the Notch rereads what the main window may have changed.
pub const NOTCH_REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

const TABS: [(&str, &Icon, &str); 11] = [
    ("Today", &ui::SUN, AMBER),
    ("Capture", &ui::PLUS, BLUE),
    ("Focus", &ui::TIMER, AMBER),
    ("Media", &ui::MUSIC, "#b58cf0"),
    ("Agenda", &ui::CALENDAR, OK),
    ("Search", &ui::SEARCH, BLUE),
    ("Reminders", &ui::BELL, "#f5857d"),
    ("Messages", &ui::MESSAGE, "#25D366"),
    ("Ask", &ui::SPARKLES, "#b58cf0"),
    ("Translate", &ui::LANGUAGES, BLUE),
    ("System", &ui::GAUGE, "#b8c0cc"),
];
/// The rail keeps only the daily surfaces visible; less-used tools live behind More,
/// while Messages stays contextual instead of becoming a permanent destination.
const RAIL_CORE: [usize; 6] = [0, 1, 2, 3, 8, 9];
const RAIL_MORE: [usize; 4] = [4, 5, 6, 10];

const PANEL: &str = "#0a0a0c";
pub(super) const INK: &str = "#e6e9f5";
pub(super) const AMBER: &str = "#edbe5a";
const BLUE: &str = "#6bbfe8";
pub(super) const RED: &str = "#f2716b";
pub(super) const OK: &str = "#4fcf8c";
const REMINDERS: &str = "notch.reminders";
pub(super) const CITY: &str = "notch.weather_city";

/// What one Notch window shows, apart from the workspace it shares with the main window.
pub struct Island {
    /// The window's key: `notch` on the primary display, `notch-2`, ... on the others.
    pub key: String,
    /// Where this Notch hangs: its display's top centre in device pixels, and the display's scale.
    pub anchor: Option<(i32, i32, f64)>,
    /// Pill, tucked, stepped aside or open, and the choices from Settings.
    pub shell: Shell,
    pub tab: usize,
    /// What Capture saves: a task, a note or a reminder.
    pub kind: usize,
    /// The Search tab's filter chip.
    pub filter: usize,
    /// The city typed into the weather row.
    pub city: rune::TextEdit,
    /// The weather row is asking for another city.
    pub city_edit: bool,
    /// The song, weather and device as last read.
    pub desk: crate::desk::Desk,
    pub day: Option<NaiveDate>,
    /// What Capture saved last, newest first: its kind and first line.
    pub captured: Vec<(usize, String)>,
    /// The Ask tab's question box, short chat, latest answer, and provider call in flight.
    pub ask_input: rune::TextEdit,
    pub ask_turns: Vec<(String, String)>,
    pub ask_pending: Option<String>,
    pub ask_answer: String,
    pub ask_error: Option<String>,
    pub ask_busy: bool,
    pub ask_inbox: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// The Translate tab's source box, language choices, latest translation, and call in flight.
    pub tr_input: rune::TextEdit,
    /// 0 is automatic; otherwise one more than the language's index in `LANGS`.
    pub tr_source: usize,
    /// Index into the target language list in `notch_ask`.
    pub tr_target: usize,
    pub tr_output: String,
    pub tr_meta: String,
    pub tr_error: Option<String>,
    pub tr_busy: bool,
    pub tr_inbox: Option<std::sync::mpsc::Receiver<Result<(String, String), String>>>,
    /// The newest mirrored notification this window has seen: its Windows id and timestamp.
    pub notif_latest: Option<(u32, i64)>,
    /// The hotkey chord serial this window last answered, and an Ask opening left
    /// waiting for the window to finish unhiding.
    pub summon_seen: u64,
    pub summon_open: bool,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            key: "notch".to_owned(),
            anchor: None,
            shell: Shell::default(),
            tab: 0,
            kind: 0,
            filter: 0,
            city: rune::TextEdit::default(),
            city_edit: false,
            desk: crate::desk::Desk::default(),
            day: None,
            captured: Vec::new(),
            ask_input: rune::TextEdit::default(),
            ask_turns: Vec::new(),
            ask_pending: None,
            ask_answer: String::new(),
            ask_error: None,
            ask_busy: false,
            ask_inbox: None,
            tr_input: rune::TextEdit::default(),
            tr_source: 0,
            tr_target: 1,
            tr_output: String::new(),
            tr_meta: String::new(),
            tr_error: None,
            tr_busy: false,
            tr_inbox: None,
            notif_latest: None,
            summon_seen: 0,
            summon_open: false,
        }
    }
}

impl Island {
    /// The panel state named on the command line: `open`, then a tab name.
    pub fn shown(words: &[String]) -> Self {
        let named = |name: &str| words.iter().any(|word| word.eq_ignore_ascii_case(name));
        let mut shell = Shell::default();
        if named("open") {
            shell.mode = Mode::Open;
        }
        Self {
            shell,
            tab: TABS
                .iter()
                .position(|(name, _, _)| named(name))
                .unwrap_or(0),
            ..Self::default()
        }
    }
}

pub(super) fn ink(alpha: f32) -> Color {
    Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

pub(super) fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh((size * 1.35).round())
}

pub(super) struct Buckets<'a> {
    pub overdue: Vec<&'a Task>,
    pub today: Vec<&'a Task>,
    pub done_today: usize,
    pub open: usize,
}

pub(super) fn buckets(tasks: &[Task]) -> Buckets<'_> {
    let now = ui::today();
    let due = |task: &&Task| task.due_date.and_then(day_of);
    let open = || tasks.iter().filter(|task| is_open(task));
    let mut overdue: Vec<_> = open()
        .filter(|task| due(task).is_some_and(|day| day < now))
        .collect();
    overdue.sort_by_key(|task| task.due_date);
    Buckets {
        overdue,
        today: open().filter(|task| due(task) == Some(now)).collect(),
        done_today: tasks
            .iter()
            .filter(|task| task.completed_at.and_then(day_of) == Some(now))
            .count(),
        open: open().count(),
    }
}

/// How many open tasks are overdue and due today.
pub(super) fn due_counts(s: &App) -> (usize, usize) {
    let found = buckets(&s.store.tasks);
    (found.overdue.len(), found.today.len())
}

/// The size the window should have for what it shows now.
pub fn wanted_size(s: &App) -> (f32, f32) {
    s.island.shell.frame(island::pill(s))
}

/// The open task to do next: in progress first, then the earliest due date.
pub fn next_task(tasks: &[Task]) -> Option<&Task> {
    tasks
        .iter()
        .filter(|task| is_open(task))
        .min_by_key(|task| {
            (
                task.status != "in_progress",
                task.due_date.unwrap_or(i64::MAX),
                task.id,
            )
        })
}

fn capture(s: &mut App, tx: &mut Tx) {
    let title = s.new_task.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let kind = if s.island.tab == 6 {
        2
    } else {
        s.island.kind.min(2)
    };
    save_capture(s);
    if s.new_task.text.is_empty() {
        let first = title.lines().next().unwrap_or_default().to_owned();
        s.island.captured.insert(0, (kind, first));
        s.island.captured.truncate(3);
        // The main window shows what was saved without waiting for its next look.
        super::focus::wake_windows();
        tx.request_poll();
    }
}

fn save_capture(s: &mut App) {
    let title = s.new_task.text.trim().to_owned();
    if s.island.kind == 2 || s.island.tab == 6 {
        return add_reminder(s, None);
    }
    if s.island.kind == 1 {
        let (first, rest) = title.split_once('\n').unwrap_or((&title, ""));
        let (first, rest) = (first.to_owned(), rest.to_owned());
        if s.store
            .write(|connection| {
                vestra_core::create_note(
                    connection,
                    first,
                    String::new(),
                    String::new(),
                    rest,
                    None,
                    None,
                )
            })
            .is_some()
        {
            s.new_task = rune::TextEdit::new("");
        }
        return;
    }
    // Capture reads the sentence like the quick sheet does, and lands in Today
    // unless the text says another day: that is where everyone looks first.
    let quick = super::quickadd::parse(&title, chrono::Local::now());
    if quick.title.is_empty() {
        return;
    }
    let due = quick.due.or_else(|| {
        let noon = chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default();
        let today = chrono::Local::now().date_naive().and_time(noon);
        chrono::Local
            .from_local_datetime(&today)
            .earliest()
            .map(|moment| moment.timestamp())
    });
    let made = s.store.write(|connection| {
        let task = vestra_core::create_task(
            connection,
            quick.title,
            String::new(),
            quick.priority.into(),
            None,
            None,
        )?;
        vestra_core::update_task(
            connection,
            task.id,
            task.title.clone(),
            task.description.clone(),
            task.priority.clone(),
            task.owner.clone(),
            task.estimate.clone(),
            task.requirement.clone(),
            task.project_id,
            task.sprint_id,
            due,
            None,
            None,
        )?;
        Ok(task.id)
    });
    if made.is_some() {
        s.new_task = rune::TextEdit::new("");
    }
}

/// A saved reminder, kept as JSON in the `notch.reminders` setting.
pub fn reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
    let saved = s.store.setting(REMINDERS).unwrap_or_default();
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str(&saved) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            Some((
                item.get("id")?.as_i64()?,
                item.get("text")?.as_str()?.to_owned(),
                item.get("at").and_then(serde_json::Value::as_i64),
            ))
        })
        .collect()
}

fn save_reminders(s: &mut App, items: &[(i64, String, Option<i64>)]) -> bool {
    let value: Vec<_> = items
        .iter()
        .map(|(id, words, at)| serde_json::json!({ "id": id, "text": words, "at": at }))
        .collect();
    let saved = serde_json::Value::Array(value).to_string();
    s.store
        .write(|connection| vestra_core::write_setting(connection, REMINDERS, &saved))
        .is_some()
}

/// A time written as `14:30` in the words, as today's timestamp (tomorrow's once it has passed).
pub fn time_in(words: &str) -> Option<i64> {
    let at = words.split_whitespace().find_map(|word| {
        let (hour, minute) = word.split_once(':')?;
        chrono::NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
    })?;
    let now = Local::now();
    let mut day = now.date_naive();
    if at <= now.time() {
        day += Duration::days(1);
    }
    day.and_time(at)
        .and_local_timezone(Local)
        .single()
        .map(|moment| moment.timestamp())
}

fn add_reminder(s: &mut App, at: Option<i64>) {
    let words = s.new_task.text.trim().to_owned();
    if words.is_empty() {
        return;
    }
    // The little clock field wins over a time written in the sentence itself.
    let typed = time_in(&s.remind_time.text);
    let at = at.or(typed).or_else(|| time_in(&words));
    if add_reminder_at(s, words, at) {
        s.new_task = rune::TextEdit::new("");
        s.remind_time = rune::TextEdit::new("");
    }
}

pub fn add_reminder_at(s: &mut App, words: String, at: Option<i64>) -> bool {
    let mut items = reminders(s);
    let id = items.iter().map(|item| item.0).max().unwrap_or(0) + 1;
    items.push((id, words, at));
    save_reminders(s, &items)
}

pub fn remove_reminder(s: &mut App, id: i64) {
    let mut items = reminders(s);
    items.retain(|item| item.0 != id);
    save_reminders(s, &items);
}

/// The dark surface the pill and the panel share, by the style picked in Settings.
fn surface(shape: El, style: Style, round: f32) -> El {
    match style {
        Style::Bar => shape.corners([0.0, 0.0, round, round]),
        Style::Island => shape.radius(round).border(1.0, ink(0.09)),
        Style::Glass => shape.radius(round).border(1.0, ink(0.2)).linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, ui::rgb("#262830").alpha(0.62)),
                (1.0, ui::rgb("#0e0f13").alpha(0.72)),
            ],
        ),
    }
}

/// One lyric line in the collapsed pill. The equalizer sits only on the left, so the line
/// needs a matching spacer on the right; otherwise the words centre over the space left of
/// the pill, not over the pill itself, and the lyric reads off-centre. The text must fill
/// its flexible slot too: `align` centres inside the text box, not in the pill around it.
fn lyric_line(words: &str) -> El {
    row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(notch_desk::bars())
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(words.to_owned())
                    .font(face(11.5, 650.0))
                    .color(ui::rgb(INK))
                    .w_full()
                    .truncate()
                    .align(rune::Align::Center),
            ),
        )
        .child(el().size(10.0, 11.0))
}

fn pill(s: &App) -> El {
    let found = buckets(&s.store.tasks);
    let strong = |words: String| text(words).font(face(11.5, 650.0)).color(ui::rgb(INK));
    let small = |words: String| text(words).font(face(10.5, 500.0)).color(ink(0.5));
    let mut line = row().w_full().min_w(0.0).gap(8.0).center_y().justify_center();
    match island::pill(s) {
        Pill::Message => {
            if let Some(item) = crate::notif::items().first() {
                let accent = ui::rgb(notch_msg::brand(&item.app));
                let summary = if item.body.is_empty() {
                    format!("{} · {}", item.app_name, item.title)
                } else {
                    format!("{} · {} — {}", item.app_name, item.title, item.body)
                };
                line = line
                    .child(el().size(7.0, 7.0).radius(3.5).fill(accent))
                    .child(
                        el().grow(1.0).min_w(0.0).child(
                            strong(summary).truncate(),
                        ),
                    );
            } else {
                line = line.child(strong(t("Message").to_owned()));
            }
        }
        Pill::Focus => {
            let title = s
                .timer
                .task
                .and_then(|id| s.store.task(id))
                .map_or_else(|| t("Free session").to_owned(), |task| task.title.clone());
            let total = s.timer.total().max(1) as f32;
            let done = 1.0 - s.timer.shown as f32 / total;
            line = line
                .child(icon(&ui::TIMER, 13.0).color(ui::rgb(AMBER)))
                .child(
                    text(clock(s.timer.shown))
                        .font(face(13.0, 700.0))
                        .color(ui::rgb(AMBER)),
                )
                .child(el().grow(1.0).min_w(0.0).child(small(title).truncate()))
                .child(
                    el().size(28.0, 3.0).radius(2.0).fill(ink(0.25)).child(
                        el().size(28.0 * done.clamp(0.0, 1.0), 3.0)
                            .radius(2.0)
                            .fill(ui::rgb(AMBER)),
                    ),
                );
        }
        Pill::Overdue => {
            line = line
                .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(RED)))
                .child(strong(format!("{} {}", found.overdue.len(), t("overdue"))));
            if !found.today.is_empty() {
                line = line.child(small(format!("· {} {}", found.today.len(), t("today"))));
            }
        }
        Pill::Agenda => {
            line = line
                .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(OK)))
                .child(strong(format!(
                    "{} {}",
                    found.today.len(),
                    t(if found.today.len() == 1 {
                        "task today"
                    } else {
                        "tasks today"
                    })
                )));
        }
        Pill::Lyric => {
            let words = s.island.desk.lyric().map_or("", |(_, line, _)| line);
            line = lyric_line(words);
        }
        Pill::Idle | Pill::Sky => {
            let now = Local::now();
            line = line
                .child(strong(now.format("%H:%M").to_string()))
                .child(el().grow(1.0))
                .child(small(now.format("%a").to_string()));
            if let crate::desk::Sky::Known(weather) = &s.island.desk.sky {
                line = line.child(
                    row()
                        .gap(3.0)
                        .center_y()
                        .child(
                            icon(notch_desk::sky_icon(weather.code, weather.day), 12.0)
                                .color(ink(0.75)),
                        )
                        .child(
                            text(format!("{}°", weather.temperature.round() as i64))
                                .font(face(10.5, 500.0))
                                .color(ink(0.75)),
                        ),
                );
            }
        }
    }
    let style = s.island.shell.prefs.style;
    let shape = row().w_full().h(NOTCH_SIZE.1).px(12.0).center();
    let shape = if style == Style::Glass {
        shape
    } else {
        shape.fill(ui::rgb("#000000"))
    };
    let round = if style == Style::Bar { 16.0 } else { 18.0 };
    let shell = surface(shape, style, round);
    let shell = if style == Style::Bar {
        shell.clip_corners([0.0, 0.0, round, round])
    } else {
        shell.clip_corners([round; 4])
    };
    shell
        .role("button")
        .label(t("Open the notch panel"))
        .child(line)
        .on_press_tx(island::toggle_panel)
}

/// The thin line a tucked or stepped-aside Notch leaves; a click brings the pill back.
fn handle() -> El {
    el().w_full()
        .h_full()
        .fill(Color::BLACK.alpha(0.01))
        .child(
            row().w_full().center().child(
                el().size(44.0, 3.0)
                    .corners([0.0, 0.0, 3.0, 3.0])
                    .fill(ink(0.45)),
            ),
        )
        .on_press_tx(island::handle)
}

pub(super) fn kicker(words: impl Into<String>) -> El {
    el().w_full()
        .h(20.0)
        .center()
        .radius(5.0)
        .fill(ink(0.06))
        .border_sides([1.0, 1.0, 2.0, 1.0], ink(0.14))
        .child(text(words.into()).font(face(9.0, 800.0)).color(ink(0.55)))
}

fn link(words: &'static str, target: crate::Page) -> El {
    el().child(hint(format!("{} ↗", t(words))))
        .role("button")
        .label(t(words))
        .focusable(true)
        .press_on_return()
        .on_press_tx(move |_: &mut App, tx| {
            crate::open_in_main(crate::NotchJump::Page(target), tx);
        })
}

/// A bordered field with a leading icon, as the desktop Notch draws its inputs.
pub(super) fn boxed(glyph: &'static Icon, input: TextInput, k: &Kit, tall: f32) -> El {
    row()
        .w_full()
        .h(tall)
        .gap(8.0)
        .px(10.0)
        .center_y()
        .radius(10.0)
        .fill(ink(0.04))
        .border(1.0, ink(0.12))
        .child(icon(glyph, 14.0).color(ink(0.5)))
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .child(input.plain().width(None).build(k)),
        )
}

pub(super) fn hint(words: impl Into<String>) -> El {
    text(words.into()).font(face(10.5, 450.0)).color(ink(0.58))
}

fn empty(first: &'static str, second: &'static str) -> El {
    col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(1.0)
        .child(hint(t(first)))
        .child(hint(t(second)))
}

/// The line under a tab: a note on the left and, where the desktop app has one, a link on the right.
fn foot(left: String, right: Option<(&'static str, crate::Page)>) -> El {
    let mut line = row()
        .w_full()
        .center_y()
        .child(hint(left))
        .child(el().grow(1.0));
    if let Some((words, target)) = right {
        line = line.child(link(words, target).key(words));
    }
    line
}

fn tile(count: usize, name: &'static str, tone: Option<&str>) -> El {
    let late = tone == Some(RED);
    col()
        .grow(1.0)
        .w(0.0)
        .gap(1.0)
        .px(10.0)
        .py(7.0)
        .radius(10.0)
        .fill(if late {
            ui::rgb(RED).alpha(0.12)
        } else {
            ink(0.05)
        })
        .border(
            1.0,
            if late {
                ui::rgb(RED).alpha(0.3)
            } else {
                ink(0.06)
            },
        )
        .child(
            text(count.to_string())
                .font(face(18.0, 800.0).lh(20.0))
                .color(tone.map_or(ink(1.0), ui::rgb)),
        )
        .child(text(t(name)).font(face(10.0, 450.0)).color(ink(0.5)))
}

fn start_focus(s: &mut App, task: Option<i64>, tx: &mut Tx) {
    s.timer.task = task;
    if s.timer.running.is_none() {
        s.timer.start();
    }
    s.island.tab = 2;
    tx.request_poll();
}

fn check(id: i64, title: &str) -> El {
    el().size(14.0, 14.0)
        .radius(4.0)
        .border(1.5, ink(0.35))
        .role("checkbox")
        .label(format!("{}: {title}", t("Mark done")))
        .on_press(move |s: &mut App| s.toggle_done(id))
        .key(format!("notch-done-{id}"))
}

pub(super) fn tool(glyph: &'static Icon, name: String) -> El {
    el().size(22.0, 22.0)
        .radius(6.0)
        .center()
        .hover_fill(ink(0.1))
        .child(icon(glyph, 14.0).color(ink(0.6)))
        .role("button")
        .label(name)
}

fn plate(late: bool) -> El {
    row()
        .w_full()
        .min_h(36.0)
        .gap(9.0)
        .px(10.0)
        .center_y()
        .radius(10.0)
        .fill(if late {
            ui::rgb(RED).alpha(0.12)
        } else {
            ink(0.05)
        })
        .border(
            1.0,
            if late {
                ui::rgb(RED).alpha(0.3)
            } else {
                ink(0.06)
            },
        )
}

fn title_of(words: &str) -> El {
    el().grow(1.0).min_w(0.0).child(
        text(words.to_owned())
            .font(face(12.0, 600.0))
            .color(ui::rgb(INK))
            .truncate(),
    )
}

fn task_row(task: &Task, late: bool) -> El {
    let id = task.id;
    let mut line = plate(late)
        .child(check(id, &task.title))
        .child(title_of(&task.title));
    if late {
        let days = task
            .due_date
            .and_then(day_of)
            .map_or(0, |day| (ui::today() - day).num_days());
        line = line.child(
            text(format!("{days}{}", t("d late")))
                .font(face(10.5, 500.0))
                .color(ui::rgb(RED)),
        );
    }
    line.child(
        tool(&ui::PLAY, format!("{}: {}", t("Start focus"), task.title))
            .on_press_tx(move |s: &mut App, tx| start_focus(s, Some(id), tx))
            .key(format!("notch-play-{id}")),
    )
    .key(format!("notch-task-{id}"))
}

fn today_tab(s: &App, k: &Kit) -> El {
    let found = buckets(&s.store.tasks);
    let weather = notch_desk::weather(s, k);
    let mut body = col()
        .w_full()
        .gap(8.0)
        .child(weather.key("notch-weather"))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(tile(
                    found.overdue.len(),
                    "Overdue",
                    (!found.overdue.is_empty()).then_some(RED),
                ))
                .child(tile(found.today.len(), "Due today", None))
                .child(tile(
                    found.done_today,
                    "Done today",
                    (found.done_today > 0).then_some(OK),
                )),
        );
    if found.overdue.is_empty() && found.today.is_empty() {
        body = body.child(empty(
            "Nothing overdue and nothing due today.",
            "Tasks with a due date show up here.",
        ));
    } else {
        if !found.overdue.is_empty() {
            body = body.child(kicker(t("Overdue")));
        }
        for task in found.overdue.iter().take(2) {
            body = body.child(task_row(task, true));
        }
        if !found.today.is_empty() {
            body = body.child(kicker(t("Today")));
        }
        let room = if found.overdue.is_empty() { 4 } else { 1 };
        for task in found.today.iter().take(room) {
            body = body.child(task_row(task, false));
        }
    }
    let open = if found.open == 1 {
        t("open task")
    } else {
        t("open tasks")
    };
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(body),
        )
        .child(foot(
            format!("{} {open}", found.open),
            Some(("Open Today", crate::Page::Today)),
        ))
}

fn keycap(words: &str) -> El {
    el().h(16.0)
        .px(5.0)
        .center()
        .radius(4.0)
        .border(1.0, ink(0.25))
        .child(
            text(words.to_owned())
                .font(face(9.5, 600.0))
                .color(ink(0.7)),
        )
}

fn capture_tab(s: &App, k: &Kit, accent: Color) -> El {
    const KINDS: [(&str, &str, &Icon); 3] = [
        ("Task", "to Tasks", &ui::SQUARE_CHECK),
        ("Note", "to Notes", &ui::NOTES),
        ("Reminder", "stays here", &ui::BELL),
    ];
    let mut kinds = row().w_full().gap(6.0);
    for (index, (name, where_to, glyph)) in KINDS.into_iter().enumerate() {
        let on = s.island.kind == index;
        kinds = kinds.child(
            row()
                .grow(1.0)
                .w(0.0)
                .gap(8.0)
                .px(9.0)
                .py(7.0)
                .center_y()
                .radius(10.0)
                .fill(if on { accent.alpha(0.14) } else { ink(0.04) })
                .border(1.0, if on { accent.alpha(0.55) } else { ink(0.08) })
                .child(icon(glyph, 14.0).color(if on { accent } else { ink(0.6) }))
                .child(
                    col()
                        .child(text(t(name)).font(face(11.5, 700.0)).color(ink(if on {
                            1.0
                        } else {
                            0.6
                        })))
                        .child(text(t(where_to)).font(face(9.5, 450.0)).color(ink(if on {
                            0.7
                        } else {
                            0.42
                        }))),
                )
                .role("button")
                .label(t(name))
                .on_press(move |s: &mut App| s.island.kind = index)
                .key(format!("notch-kind-{index}")),
        );
    }
    let (placeholder, saved) = [
        ("What needs to be done?", "Saved as a Todo task in Tasks."),
        (
            "Write the note. The first line becomes its title.",
            "Saved as a page in Notes.",
        ),
        (
            "Remind me to… (add 14:30 for a time)",
            "Shown in the Reminders tab of this notch.",
        ),
    ][s.island.kind.min(2)];
    let save = el()
        .h(26.0)
        .px(10.0)
        .center()
        .radius(8.0)
        .fill(ink(if s.new_task.text.trim().is_empty() {
            0.4
        } else {
            1.0
        }))
        .child(
            text(t("Save"))
                .font(face(11.5, 600.0))
                .color(ui::rgb("#000000")),
        )
        .role("button")
        .label(t("Save"))
        .on_press_tx(capture)
        .key("notch-save");
    col()
        .w_full()
        .grow(1.0)
        .gap(8.0)
        .child(kinds)
        .child(
            el().w_full()
                .h(62.0)
                .px(4.0)
                .py(4.0)
                .radius(10.0)
                .fill(ink(0.04))
                .border(1.0, ink(0.12))
                .child(
                    TextInput::new(&s.new_task)
                        .placeholder(t(placeholder))
                        .plain()
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.new_task)
                        .on_submit(capture)
                        .build(k),
                )
                .key("notch-capture"),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(hint(t(saved)).truncate()))
                .children(if s.island.kind == 2 {
                    vec![
                        el().w(64.0)
                            .h(26.0)
                            .px(4.0)
                            .center_y()
                            .radius(8.0)
                            .fill(ink(0.04))
                            .border(1.0, ink(0.12))
                            .child(
                                TextInput::new(&s.remind_time)
                                    .placeholder("14:30")
                                    .plain()
                                    .width(None)
                                    .on_edit(|s: &mut App| &mut s.remind_time)
                                    .on_submit(capture)
                                    .build(k),
                            )
                            .key("notch-remind-time"),
                    ]
                } else {
                    Vec::new()
                })
                .child(save),
        )
        .children(just_captured(s))
        .child(el().grow(1.0))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(keycap("Enter"))
                .child(hint(t("save")))
                .child(keycap("Tab"))
                .child(hint(t("switch type")))
                .child(keycap("Esc"))
                .child(hint(t("close"))),
        )
}

/// The last two things Capture saved, each opening where it went.
fn just_captured(s: &App) -> Vec<El> {
    let mut rows = Vec::new();
    if !s.island.captured.is_empty() {
        rows.push(hint(t("Just captured")));
    }
    for (index, (kind, words)) in s.island.captured.iter().take(2).enumerate() {
        let kind = *kind;
        let glyph = [&ui::SQUARE_CHECK, &ui::NOTES, &ui::BELL][kind.min(2)];
        rows.push(
            row()
                .w_full()
                .h(28.0)
                .px(9.0)
                .gap(8.0)
                .center_y()
                .radius(8.0)
                .fill(ink(0.04))
                .child(icon(glyph, 13.0).color(ink(0.6)))
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text(words.clone())
                            .font(face(11.5, 650.0))
                            .color(ink(1.0))
                            .truncate(),
                    ),
                )
                .child(icon(&ui::ARROW_UP_RIGHT, 12.0).color(ink(0.4)))
                .role("button")
                .label(words.clone())
                .on_press_tx(move |s: &mut App, tx| match kind {
                    0 => crate::open_in_main(crate::NotchJump::Page(crate::Page::Tasks), tx),
                    1 => crate::open_in_main(crate::NotchJump::Page(crate::Page::Notes), tx),
                    _ => s.island.tab = 6,
                })
                .key(format!("notch-captured-{index}")),
        );
    }
    rows
}

fn chip(words: String, on: bool) -> El {
    el().px(8.0)
        .h(19.0)
        .center()
        .radius(9.5)
        .fill(ink(if on { 0.16 } else { 0.06 }))
        .border(1.0, ink(if on { 0.25 } else { 0.0 }))
        .child(
            text(words)
                .font(face(11.0, 600.0))
                .color(ink(if on { 1.0 } else { 0.6 })),
        )
}

fn round(glyph: &'static Icon, name: &'static str) -> El {
    el().size(28.0, 28.0)
        .radius(8.0)
        .center()
        .fill(ink(0.08))
        .child(icon(glyph, 14.0).color(ink(0.92)))
        .role("button")
        .label(t(name))
}

fn focus_tab(s: &App) -> El {
    let running = s.timer.running.is_some();
    let attached = s.timer.task.and_then(|id| s.store.task(id));
    let ring = el()
        .size(112.0, 112.0)
        .radius(56.0)
        .center()
        .border(6.0, if running { ui::rgb(AMBER) } else { ink(0.1) })
        .child(
            text(clock(s.timer.shown))
                .font(ui::display(26.0, 800.0))
                .color(ink(1.0)),
        );
    let start = row()
        .h(28.0)
        .px(10.0)
        .gap(6.0)
        .center()
        .radius(8.0)
        .fill(ink(1.0))
        .child(icon(if running { &ui::PAUSE } else { &ui::PLAY }, 14.0).color(ui::rgb("#000000")))
        .child(
            text(t(if running { "Pause" } else { "Start" }))
                .font(face(11.5, 600.0))
                .color(ui::rgb("#000000")),
        )
        .role("button")
        .label(t(if running {
            "Pause focus timer"
        } else {
            "Start focus timer"
        }))
        .on_press_tx(|s: &mut App, tx| {
            if s.timer.running.is_some() {
                s.timer.pause();
            } else {
                let task = s.timer.task;
                start_focus(s, task, tx);
            }
        })
        .key("notch-toggle");
    let skip = round(&ui::SKIP, "Skip").on_press(|s: &mut App| {
        if let Some((started, started_at)) = s.timer.running {
            super::log_focus(s, started_at, started.elapsed().as_secs() as i64);
        }
    });
    let reset = round(&ui::RESET, "Reset").on_press(|s: &mut App| {
        s.timer.on_break = false;
        s.timer.clear();
    });
    let side = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(kicker(t(if running {
            "Working on"
        } else {
            "Ready to focus"
        })))
        .child(
            text(attached.map_or_else(|| t("Free session").to_owned(), |task| task.title.clone()))
                .font(ui::display(13.5, 750.0))
                .color(ink(1.0))
                .truncate(),
        )
        .child(if attached.is_some() {
            el().child(hint(t("Detach task")))
                .role("button")
                .label(t("Detach task"))
                .on_press(|s: &mut App| s.timer.task = None)
                .key("notch-detach")
        } else {
            hint(t("Pick a task from the Today tab."))
        })
        .child(
            row()
                .gap(6.0)
                .pt(4.0)
                .child(start)
                .child(skip.key("notch-skip"))
                .child(reset.key("notch-reset")),
        );
    let mut lengths = row().w_full().gap(6.0);
    for (work, rest) in [(15, 5), (30, 5), (60, 10)] {
        lengths = lengths.child(
            chip(format!("{work} / {rest}"), s.timer.minutes == work)
                .role("button")
                .label(format!("{work} min"))
                .on_press(move |s: &mut App| {
                    if s.timer.running.is_none() {
                        s.timer.set_preset(work, rest);
                    }
                })
                .key(format!("notch-length-{work}")),
        );
    }
    let mut body = col()
        .w_full()
        .grow(1.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .py(6.0)
                .center_y()
                .child(ring)
                .child(side),
        )
        .child(lengths);
    if let Some(task) =
        next_task(&s.store.tasks).filter(|task| running && Some(task.id) != s.timer.task)
    {
        body = body
            .child(kicker(t("Up next")))
            .child(task_row(task, false));
    }
    let now = ui::today();
    let sessions = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(now))
        .count();
    body.child(el().grow(1.0)).child(foot(
        format!("{sessions} {}", t("sessions done")),
        Some(("Stats", crate::Page::Focus)),
    ))
}

fn agenda_tab(s: &App, accent: Color) -> El {
    let first = ui::today();
    let on_day = |day: NaiveDate| {
        s.store
            .tasks
            .iter()
            .filter(move |task| is_open(task) && task.due_date.and_then(day_of) == Some(day))
    };
    let mut week = row().w_full().gap(5.0);
    for offset in 0..7 {
        let day = first + Duration::days(offset);
        let count = on_day(day).count();
        let on = s.island.day == Some(day);
        let badge = el()
            .min_w(14.0)
            .h(14.0)
            .center()
            .radius(7.0)
            .fill(if count > 0 {
                accent.alpha(0.3)
            } else {
                ink(0.0)
            })
            .child(
                text(if count > 0 {
                    count.to_string()
                } else {
                    String::new()
                })
                .font(face(9.0, 700.0))
                .color(ink(1.0)),
            );
        week = week.child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(1.0)
                .pt(5.0)
                .pb(4.0)
                .center()
                .radius(10.0)
                .fill(if on { accent.alpha(0.18) } else { ink(0.04) })
                .border(
                    1.0,
                    if on {
                        accent.alpha(0.6)
                    } else {
                        ink(if offset == 0 { 0.22 } else { 0.06 })
                    },
                )
                .child(
                    text(day.format("%a").to_string().to_uppercase())
                        .font(face(9.0, 500.0).tracking(0.36))
                        .color(ink(0.55)),
                )
                .child(
                    text(day.day().to_string())
                        .font(face(14.0, 700.0))
                        .color(ink(1.0)),
                )
                .child(badge)
                .role("button")
                .label(day.format("%A %d").to_string())
                .on_press(move |s: &mut App| {
                    s.island.day = (s.island.day != Some(day)).then_some(day);
                })
                .key(format!("notch-day-{offset}")),
        );
    }
    let mut body = col().w_full().grow(1.0).min_h(0.0).gap(8.0).child(week);
    let days: Vec<NaiveDate> = match s.island.day {
        Some(day) => vec![day],
        None => (0..7)
            .map(|offset| first + Duration::days(offset))
            .collect(),
    };
    let mut shown = 0;
    for day in days {
        for task in on_day(day) {
            if shown == 5 {
                break;
            }
            let id = task.id;
            let mut line = plate(false)
                .child(hint(day.format("%-d %b").to_string()).w(52.0))
                .child(title_of(&task.title))
                .child(check(id, &task.title))
                .child(
                    tool(&ui::TIMER, format!("{}: {}", t("Start focus"), task.title))
                        .on_press_tx(move |s: &mut App, tx| start_focus(s, Some(id), tx))
                        .key(format!("notch-agenda-play-{id}")),
                );
            if shown == 0 {
                let blue = ui::rgb(BLUE);
                line = line.fill(blue.alpha(0.12)).border(1.0, blue.alpha(0.4));
            }
            shown += 1;
            body = body.child(line.key(format!("notch-agenda-{id}")));
        }
    }
    if shown == 0 {
        body = body.child(empty(
            if s.island.day.is_some() {
                "Nothing due on this day."
            } else {
                "Nothing due in the next 7 days."
            },
            "Add a task due date or reminder in Calendar.",
        ));
    } else {
        body = body.child(el().grow(1.0));
    }
    body.child(foot(
        format!("{} · {}", t("Next 7 days"), t("tap a day to filter")),
        Some(("Open Calendar", crate::Page::Calendar)),
    ))
}

fn search_tab(s: &App, k: &Kit) -> El {
    const FILTERS: [&str; 4] = ["All", "Task", "Pages", "File"];
    let needle = s.query.text.trim().to_lowercase();
    let input = boxed(
        &ui::SEARCH,
        TextInput::new(&s.query)
            .placeholder(t("Search workspace…"))
            .on_edit(|s: &mut App| &mut s.query),
        k,
        34.0,
    )
    .key("notch-search");
    let mut filters = row().gap(6.0);
    for (index, name) in FILTERS.into_iter().enumerate() {
        filters = filters.child(
            chip(t(name).to_owned(), s.island.filter == index)
                .role("button")
                .label(t(name))
                .on_press(move |s: &mut App| s.island.filter = index)
                .key(format!("notch-filter-{index}")),
        );
    }
    let mut body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(input)
        .child(filters);
    let has = |words: &str| needle.is_empty() || words.to_lowercase().contains(&needle);
    let filter = s.island.filter;
    let tasks = s
        .store
        .tasks
        .iter()
        .filter(|task| !needle.is_empty() && matches!(filter, 0 | 1) && has(&task.title))
        .map(|task| {
            (
                &ui::TASKS,
                task.title.clone(),
                t("Task").to_owned(),
                crate::NotchJump::Task(task.id),
            )
        });
    let notes = s
        .store
        .notes
        .iter()
        .filter(|note| matches!(filter, 0 | 2) && (has(&note.title) || has(&note.body)))
        .map(|note| {
            (
                &ui::NOTES,
                note.title.clone(),
                note.folder.clone(),
                crate::NotchJump::Note(note.id),
            )
        });
    let files = s
        .store
        .files
        .iter()
        .filter(|file| !needle.is_empty() && matches!(filter, 0 | 3) && has(&file.name))
        .map(|file| {
            (
                &ui::FILES,
                file.name.clone(),
                t("File").to_owned(),
                crate::NotchJump::File(file.id),
            )
        });
    let hits: Vec<_> = tasks.chain(notes).chain(files).take(4).collect();
    if needle.is_empty() {
        body = body
            .child(hint(t(
                "Find a note, task, file, or project and open it in Vestra.",
            )))
            .child(kicker(t("Recent pages")));
    } else if hits.is_empty() {
        return body.child(empty("Nothing found.", "Try another word."));
    }
    for (index, (glyph, title, place, jump)) in hits.into_iter().enumerate() {
        body = body.child(
            row()
                .key(format!("notch-hit-{index}"))
                .fill(ink(if index == 0 { 0.05 } else { 0.0 }))
                .border(1.0, ink(if index == 0 { 0.14 } else { 0.0 }))
                .w_full()
                .min_h(36.0)
                .gap(9.0)
                .px(10.0)
                .center_y()
                .radius(10.0)
                .hover_fill(ink(0.09))
                .role("button")
                .label(title.clone())
                .focusable(true)
                .press_on_return()
                .child(icon(glyph, 14.0).color(ink(0.6)))
                .child(title_of(&title))
                .child(hint(place))
                .on_press_tx(move |_: &mut App, tx| crate::open_in_main(jump, tx)),
        );
    }
    body
}

fn reminders_tab(s: &App, k: &Kit) -> El {
    let items = reminders(s);
    let mut quick = row()
        .gap(6.0)
        .center_y()
        .child(hint(t("Remind me")))
        .child(
            el().w(64.0)
                .h(22.0)
                .px(4.0)
                .center_y()
                .radius(7.0)
                .fill(ink(0.04))
                .border(1.0, ink(0.12))
                .child(
                    TextInput::new(&s.remind_time)
                        .placeholder("14:30")
                        .plain()
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.remind_time)
                        .on_submit(|s: &mut App, _| add_reminder(s, None))
                        .build(k),
                )
                .key("notch-remind-clock"),
        );
    let now = Local::now();
    let tomorrow = (now.date_naive() + Duration::days(1))
        .and_hms_opt(9, 0, 0)
        .and_then(|moment| moment.and_local_timezone(Local).single())
        .map_or(0, |moment| moment.timestamp());
    for (index, (name, at)) in [
        ("in 10 min", now.timestamp() + 600),
        ("in 1 hour", now.timestamp() + 3600),
        ("tomorrow 09:00", tomorrow),
    ]
    .into_iter()
    .enumerate()
    {
        quick = quick.child(
            chip(t(name).to_owned(), false)
                .opacity(if s.new_task.text.trim().is_empty() {
                    0.45
                } else {
                    1.0
                })
                .role("button")
                .label(t(name))
                .on_press(move |s: &mut App| add_reminder(s, Some(at)))
                .key(format!("notch-remind-{index}")),
        );
    }
    let mut body = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(
            boxed(
                &ui::PLUS,
                TextInput::new(&s.new_task)
                    .placeholder(t("Remind me… (add 14:30 for a time)"))
                    .on_edit(|s: &mut App| &mut s.new_task)
                    .on_submit(|s: &mut App, _| add_reminder(s, None)),
                k,
                34.0,
            )
            .child(keycap("Enter"))
            .key("notch-reminder"),
        )
        .child(quick)
        .child(kicker(format!("{} · {}", t("Active"), items.len())));
    if items.is_empty() {
        return body.child(
            col()
                .w_full()
                .center()
                .gap(1.0)
                .child(hint(t("Type what to remember, then pick a time above.")))
                .child(hint(t("When it is due, the notch turns red and shows it."))),
        );
    }
    for (id, words, at) in items.into_iter().take(4) {
        let due = at.is_some_and(|at| at <= now.timestamp());
        let when = at
            .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
            .map_or(String::new(), |moment| {
                moment
                    .with_timezone(&Local)
                    .format("%-d %b %H:%M")
                    .to_string()
            });
        body = body.child(
            plate(due)
                .child(icon(&ui::BELL, 14.0).color(ink(0.6)))
                .child(title_of(&words))
                .child(hint(when))
                .child(
                    tool(&ui::CHECK, format!("{}: {words}", t("Mark done")))
                        .on_press(move |s: &mut App| {
                            let mut items = reminders(s);
                            items.retain(|item| item.0 != id);
                            save_reminders(s, &items);
                        })
                        .key(format!("notch-reminder-done-{id}")),
                )
                .key(format!("notch-reminder-{id}")),
        );
    }
    body
}

pub(super) fn stat(glyph: &'static Icon, name: &'static str, value: String, note: String) -> El {
    col()
        .grow(1.0)
        .w(0.0)
        .min_h(62.0)
        .gap(2.0)
        .px(10.0)
        .py(9.0)
        .radius(10.0)
        .child(
            row()
                .gap(5.0)
                .center_y()
                .child(icon(glyph, 12.0).color(ink(0.5)))
                .child(hint(t(name))),
        )
        .child(text(value).font(ui::display(16.0, 800.0)).color(ink(1.0)))
        .child(hint(note))
}

pub(super) fn action(glyph: &'static Icon, name: &'static str, jump: Option<crate::NotchJump>) -> El {
    row()
        .h(28.0)
        .px(10.0)
        .gap(7.0)
        .center()
        .radius(8.0)
        .fill(ink(0.07))
        .border(1.0, ink(0.1))
        .child(icon(glyph, 14.0).color(ink(0.9)))
        .child(text(t(name)).font(face(11.5, 650.0)).color(ink(1.0)))
        .role("button")
        .label(t(name))
        .on_press_tx(move |_: &mut App, tx| match jump {
            Some(jump) => crate::open_in_main(jump, tx),
            None => crate::show_main(tx),
        })
        .key(name)
}

fn mix(over: Color, under: Color, share: f32) -> Color {
    Color {
        r: under.r + (over.r - under.r) * share,
        g: under.g + (over.g - under.g) * share,
        b: under.b + (over.b - under.b) * share,
        a: 1.0,
    }
}

fn rail_button(index: usize, current: usize) -> El {
    let (name, glyph, accent) = TABS[index];
    let accent = ui::rgb(accent);
    let on = index == current;
    col()
        .size(46.0, 42.0)
        .gap(3.0)
        .center()
        .radius(9.0)
        .fill(if on { accent.alpha(0.16) } else { ink(0.0) })
        .child(icon(glyph, 14.0).color(if on { accent } else { ink(0.55) }))
        .child(
            text(t(name))
                .font(face(7.5, 600.0))
                .color(ink(if on { 1.0 } else { 0.55 })),
        )
        .role("tab")
        .label(t(name))
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| {
            s.island.tab = index;
            s.open = None;
        })
        .key(format!("notch-tab-{index}"))
}

fn more_button(current: usize, open: bool) -> El {
    let on = RAIL_MORE.contains(&current);
    let shown = on || open;
    let accent = if on { ui::rgb(TABS[current].2) } else { ink(0.55) };
    col()
        .size(46.0, 42.0)
        .gap(3.0)
        .center()
        .radius(9.0)
        .fill(if shown { accent.alpha(0.16) } else { ink(0.0) })
        .child(
            text("•••")
                .font(face(10.0, 700.0))
                .color(if shown { accent } else { ink(0.55) }),
        )
        .child(
            text(t("More"))
                .font(face(7.5, 600.0))
                .color(ink(if shown { 1.0 } else { 0.55 })),
        )
        .role("button")
        .label(t("More notch tools"))
        .focusable(true)
        .press_on_return()
        .on_press(|s: &mut App| {
            s.open = if s.open.as_deref() == Some("notch-more") {
                None
            } else {
                Some("notch-more".to_owned())
            };
        })
        .key("notch-more")
}

fn more_menu(s: &App) -> El {
    if s.open.as_deref() != Some("notch-more") {
        return el().size(0.0, 0.0);
    }
    let mut list = col().w_full().py(4.0);
    for index in RAIL_MORE {
        let (name, glyph, accent) = TABS[index];
        let accent = ui::rgb(accent);
        let on = index == s.island.tab;
        list = list.child(
            row()
                .w_full()
                .h(30.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .fill(if on { accent.alpha(0.14) } else { ink(0.0) })
                .child(icon(glyph, 13.0).color(if on { accent } else { ink(0.58) }))
                .child(
                    text(t(name))
                        .font(face(10.5, if on { 650.0 } else { 500.0 }))
                        .color(ink(if on { 0.95 } else { 0.72 })),
                )
                .role("button")
                .label(t(name))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    s.island.tab = index;
                    s.open = None;
                })
                .key(format!("notch-more-{index}")),
        );
    }
    el()
        .absolute(0.0, 0.0)
        .size(PANEL_SIZE.0, PANEL_SIZE.1)
        .fill(ink(0.0))
        .role("button")
        .label(t("Close more notch tools"))
        .on_press(|s: &mut App| s.open = None)
        .child(
            el().absolute(250.0, 202.0).child(
                col()
                    .w(158.0)
                    .radius(12.0)
                    .fill(ui::rgb("#111116"))
                    .border(1.0, ink(0.14))
                    .child(list),
            ),
        )
        .key("notch-more-menu")
}

fn panel(s: &App, k: &Kit) -> El {
    let tab = s.island.tab.min(TABS.len() - 1);
    let (name, glyph, accent) = TABS[tab];
    let accent = ui::rgb(accent);
    let found = buckets(&s.store.tasks);
    let subtitle = match tab {
        0 => format!(
            "{} {} · {} {}",
            found.overdue.len(),
            t("overdue"),
            found.today.len(),
            t("today")
        ),
        1 => t("save without opening Vestra").to_owned(),
        2 => format!("{} {}", t("session"), s.timer.rounds + 1),
        3 => match &s.island.desk.media {
            Some(media) if media.artist.is_empty() => "media".to_owned(),
            Some(media) => media.artist.clone(),
            None => t("no media").to_owned(),
        },
        4 => Local::now().format("%A, %-d %B").to_string(),
        5 => t("local workspace").to_owned(),
        6 => format!("{} {}", reminders(s).len(), t("active")),
        7 => t("mirrored notifications").to_owned(),
        8 => t("answers, follow-ups, workspace facts").to_owned(),
        9 => t("free translation, language picker").to_owned(),
        _ => t("device status").to_owned(),
    };
    let panel_fill = ui::rgb(PANEL);
    let head = row()
        .w_full()
        .h(36.0)
        .gap(8.0)
        .px(14.0)
        .center_y()
        .fill(ui::rgb("#000000"))
        .child(icon(glyph, 14.0).color(accent))
        .child(text(t(name)).font(face(11.5, 650.0)).color(ui::rgb(INK)))
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(subtitle)
                    .font(face(9.5, 500.0))
                    .color(ink(0.45))
                    .truncate(),
            ),
        )
        .child(
            text(Local::now().format("%H:%M").to_string())
                .font(face(9.5, 500.0))
                .color(ink(0.45)),
        )
        .child(
            tool(&ui::CHEVRON_UP, t("Close notch").to_owned())
                .on_press_tx(island::handle)
                .key("notch-close"),
        );
    let body = match tab {
        0 => today_tab(s, k),
        1 => capture_tab(s, k, accent),
        2 => focus_tab(s),
        3 => notch_desk::media_tab(s, accent),
        4 => agenda_tab(s, accent),
        5 => search_tab(s, k),
        6 => reminders_tab(s, k),
        7 => notch_msg::messages_tab(s, k, accent),
        8 => notch_ask::ask_tab(s, k, accent),
        9 => notch_ask::translate_tab(s, k, accent),
        _ => notch_desk::system_tab(s),
    };
    let mut rail = row()
        .w_full()
        .h(52.0)
        .px(4.0)
        .center_y()
        .justify_between()
        .border_sides([1.0, 0.0, 0.0, 0.0], ink(0.08));
    for index in RAIL_CORE {
        rail = rail.child(rail_button(index, tab));
    }
    rail = rail.child(more_button(tab, s.open.as_deref() == Some("notch-more")));
    let mut inner = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(14.0)
        .py(12.0)
        .gap(8.0)
        .linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, mix(accent, panel_fill, 0.03)),
                (0.38, panel_fill),
                (1.0, panel_fill),
            ],
        );
    if let Some(error) = &s.store.error {
        inner = inner.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(RED)),
        );
    }
    let style = s.island.shell.prefs.style;
    let shape = col().w_full().h(PANEL_SIZE.1);
    let shape = match style {
        Style::Bar => shape
            .fill(panel_fill)
            .clip_corners([0.0, 0.0, 26.0, 26.0])
            .border_sides([0.0, 1.0, 1.0, 1.0], ink(0.09)),
        Style::Island => shape.fill(panel_fill).clip_corners([26.0; 4]),
        Style::Glass => shape.clip_corners([26.0; 4]),
    };
    surface(shape, style, 26.0)
        .child(head)
        .child(inner.child(body))
        .child(rail)
        .child(more_menu(s))
}

/// The Notch's arrival once, when its window shows, as the React client's `notch-in`.
static ARRIVE: [rune::Beat; 2] = [
    rune::Beat::new(0.0)
        .opacity(0.0)
        .translate(0.0, -6.0)
        .scale(0.97),
    rune::Beat::new(0.22),
];

/// The Notch window: the pill, the thin line it leaves, or the panel, hanging from the top
/// centre of a window that may be wider than it.
pub fn notch(s: &App, k: &Kit) -> El {
    let shell = &s.island.shell;
    let (body, gap) = match shell.mode {
        Mode::Open => (el().w_full().child(panel(s, k)), shell.prefs.gap()),
        Mode::Pill => (pill(s), shell.prefs.gap()),
        Mode::Tucked | Mode::Dodged => (handle(), 0.0),
    };
    let zoom = shell.prefs.zoom;
    let (width, height) = shell.window(island::pill(s));
    island::trace_view(shell.mode, (width, height));
    let shape = el()
        .w(width / zoom)
        .h(height / zoom)
        .pt(gap)
        .child(body)
        .on_hover_change(|s: &mut App, over, tx| {
            if over {
                island::entered(s, tx);
            } else {
                island::left(s, tx);
            }
        });
    row()
        .w_full()
        .h_full()
        .justify_center()
        .child(shape)
        .sequence(rune::Sequence::new(&ARRIVE))
        .key("notch-shell")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: i64, status: &str, due: Option<i64>) -> Task {
        Task {
            id,
            status: status.into(),
            due_date: due,
            ..Task::default()
        }
    }

    #[test]
    fn lyric_glyphs_centre_across_the_whole_pill() {
        fn view(_: &(), _: &mut rune::Cx<()>) -> El {
            row()
                .size(280.0, NOTCH_SIZE.1)
                .px(12.0)
                .center()
                .child(lyric_line("Love of My Life"))
        }

        let mut rt = rune::Runtime::new(
            (),
            view,
            (280.0, NOTCH_SIZE.1),
            rune::Env::new(true, 1.0),
        );
        rt.frame(0.0);
        let glyphs: Vec<[f32; 4]> = rt
            .instances
            .iter()
            .filter(|instance| instance.params[1] == rune::render::KIND_GLYPH)
            .map(|instance| instance.rect)
            .collect();
        assert!(!glyphs.is_empty(), "the lyric draws glyphs");
        let left = glyphs.iter().map(|rect| rect[0]).fold(f32::INFINITY, f32::min);
        let right = glyphs
            .iter()
            .map(|rect| rect[0] + rect[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let centre = (left + right) * 0.5;
        assert!(
            (centre - 140.0).abs() < 1.5,
            "lyric centre {centre} should sit at the pill centre 140.0; glyphs {glyphs:?}"
        );
    }

    #[test]
    fn messages_stay_contextual_instead_of_joining_the_rail() {
        assert!(!RAIL_CORE.contains(&7));
        assert!(!RAIL_MORE.contains(&7));
        assert_eq!(RAIL_CORE, [0, 1, 2, 3, 8, 9]);
        assert_eq!(RAIL_MORE, [4, 5, 6, 10]);
    }

    #[test]
    fn next_task_prefers_work_in_progress_then_the_earliest_due_date() {
        let tasks = [
            task(1, "todo", None),
            task(2, "todo", Some(50)),
            task(3, "done", Some(1)),
            task(4, "todo", Some(20)),
        ];
        assert_eq!(next_task(&tasks).map(|task| task.id), Some(4));
        let tasks = [
            task(1, "todo", Some(5)),
            task(2, "in_progress", None),
            task(3, "cancelled", Some(1)),
        ];
        assert_eq!(next_task(&tasks).map(|task| task.id), Some(2));
        assert!(next_task(&[task(1, "done", None)]).is_none());
    }
}

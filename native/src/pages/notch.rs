//! Notch: the pill at the top centre of the screen that opens into a panel on hover, as in
//! the desktop app (`notch.tsx`, `notch.css`). It is a second window over the same workspace.

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::focus::clock;
use super::island::{self, Mode, Pill, Shell, Style};
use super::notch_ask;
use super::{calendar, notch_desk, notch_style};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};

/// The collapsed pill when nothing needs attention.
pub use island::{PANEL as PANEL_SIZE, PILL as NOTCH_SIZE};
/// How often the Notch rereads what the main window may have changed.
pub const NOTCH_REFRESH: std::time::Duration = std::time::Duration::from_secs(5);

pub(super) const TABS: [(&str, &Icon); 6] = [
    ("Today", &ui::SUN),
    ("Capture", &ui::PLUS),
    ("Focus", &ui::TIMER),
    ("Media", &ui::MUSIC),
    ("Calendar", &ui::CALENDAR),
    ("Ask", &ui::MESSAGE),
];
pub(super) const INK: &str = "#e6e9f5";
pub(super) const AMBER: &str = "#edbe5a";
pub(super) const RED: &str = "#f2716b";
pub(super) const OK: &str = "#4fcf8c";
const REMINDERS: &str = "notch.reminders";
pub(super) const CITY: &str = "notch.weather_city";

#[derive(Clone, Copy, PartialEq)]
pub enum Detail {
    Search,
    Weather,
    Tasks,
}

/// What one Notch window shows, apart from the workspace it shares with the main window.
pub struct Island {
    /// The window's key: `notch` on the primary display, `notch-2`, ... on the others.
    pub key: String,
    /// Where this Notch hangs: its display's top centre in device pixels, and the display's scale.
    pub anchor: Option<(i32, i32, f64)>,
    /// Pill, tucked, stepped aside or open, and the choices from Settings.
    pub shell: Shell,
    pub tab: usize,
    pub detail: Option<Detail>,
    pub frame: usize,
    pub reduced_motion: std::cell::Cell<bool>,
    /// What Capture saves: a task, a note or a reminder.
    pub kind: usize,
    /// Selected workspace search filter.
    pub filter: usize,
    /// The city typed into the weather row.
    pub city: rune::TextEdit,
    /// The weather row is asking for another city.
    pub city_edit: bool,
    /// The song, weather and device as last read.
    pub desk: crate::desk::Desk,
    pub lyric_cues: usize,
    pub day: Option<NaiveDate>,
    /// What Capture saved last, newest first: its kind and first line.
    pub captured: Vec<(usize, String)>,
    /// The Ask tab's question box, latest answer, and the provider call in flight.
    pub ask_input: rune::TextEdit,
    pub ask_turns: Vec<(String, String)>,
    pub ask_pending: Option<String>,
    pub ask_answer: String,
    pub ask_error: Option<String>,
    pub ask_busy: bool,
    pub ask_inbox: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// false shows the Ask chat inside the Ask tab; true shows the free translator.
    pub ask_translate: bool,
    /// The translator's source box, language choices, latest translation, and call in flight.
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
            detail: None,
            frame: 0,
            reduced_motion: Default::default(),
            kind: 0,
            filter: 0,
            city: rune::TextEdit::default(),
            city_edit: false,
            desk: crate::desk::Desk::default(),
            lyric_cues: 0,
            day: None,
            captured: Vec::new(),
            ask_input: rune::TextEdit::default(),
            ask_turns: Vec::new(),
            ask_pending: None,
            ask_answer: String::new(),
            ask_error: None,
            ask_busy: false,
            ask_inbox: None,
            ask_translate: false,
            tr_input: rune::TextEdit::default(),
            tr_source: 0,
            tr_target: 1,
            tr_output: String::new(),
            tr_meta: String::new(),
            tr_error: None,
            tr_busy: false,
            tr_inbox: None,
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
            detail: if named("search") {
                Some(Detail::Search)
            } else if named("weather") {
                Some(Detail::Weather)
            } else {
                None
            },
            ask_translate: named("translate"),
            kind: if named("reminder") {
                2
            } else if named("note") {
                1
            } else {
                0
            },
            tab: TABS.iter().position(|(name, _)| named(name)).unwrap_or(0),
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
    }
}

/// How many open tasks are overdue and due today.
pub(super) fn due_counts(s: &App) -> (usize, usize) {
    let mut overdue = 0;
    let mut today = 0;
    let now = ui::today();
    for task in s.store.tasks.iter().filter(|task| is_open(task)) {
        if let Some(day) = task.due_date.and_then(day_of) {
            overdue += usize::from(day < now);
            today += usize::from(day == now);
        }
    }
    (overdue, today)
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
    let kind = s.island.kind.min(2);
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
    if s.island.kind == 2 {
        return add_reminder(s);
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
        if !quick.repeat.is_empty() {
            vestra_core::set_task_recurrence(connection, task.id, quick.repeat.into())?;
        }
        Ok(task.id)
    });
    if made.is_some() {
        s.new_task = rune::TextEdit::new("");
    }
}

fn claim_alert(db: &rusqlite::Connection, id: i64, now: i64) -> Result<bool, String> {
    db.execute(
        "UPDATE work_blocks SET remind=0 WHERE id=?1 AND remind=1
         AND starts_at BETWEEN ?2 AND ?2+300
         AND task_id IN (SELECT id FROM tasks WHERE deleted_at IS NULL AND status NOT IN ('done','cancelled'))",
        [id, now],
    ).map(|changed| changed == 1).map_err(|e| e.to_string())
}

pub fn tick_alerts(s: &mut App, tx: &mut Tx) -> bool {
    let now = Local::now().timestamp();
    let Some(block) = s.store.planned.iter().find(|b| b.remind && b.start >= now) else {
        return false;
    };
    let wait = block.start - 300 - now;
    if wait > 0 {
        tx.wake_after(std::time::Duration::from_secs(wait as u64));
        return false;
    }
    // Main and all Notch windows can wake for the same session.
    let (id, message) = (block.id, format!("{} · {}", calendar::clock(block.start), block.title));
    if s.store.write(|db| claim_alert(db, id, now)) == Some(true) {
        crate::tray::notify("Vestra Focus", &message);
    }
    true
}

/// A saved reminder, kept as JSON in the `notch.reminders` setting.
pub fn reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
    let mut items = saved_reminders(s);
    items.extend(
        s.store
            .planned
            .iter()
            .filter(|b| b.remind && b.start >= Local::now().timestamp())
            .map(|b| (-b.id, format!("Focus · {}", b.title), Some(b.start - 300))),
    );
    items
}

fn saved_reminders(s: &App) -> Vec<(i64, String, Option<i64>)> {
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

fn add_reminder(s: &mut App) {
    let words = s.new_task.text.trim().to_owned();
    if words.is_empty() {
        return;
    }
    // The little clock field wins over a time written in the sentence itself.
    if invalid_time(&s.remind_time.text) {
        return;
    }
    let typed = time_in(&s.remind_time.text);
    let at = typed.or_else(|| time_in(&words));
    if add_reminder_at(s, words, at) {
        s.new_task = rune::TextEdit::new("");
        s.remind_time = rune::TextEdit::new("");
    }
}

pub fn add_reminder_at(s: &mut App, words: String, at: Option<i64>) -> bool {
    let mut items = saved_reminders(s);
    let id = items.iter().map(|item| item.0).max().unwrap_or(0) + 1;
    items.push((id, words, at));
    save_reminders(s, &items)
}

pub fn remove_reminder(s: &mut App, id: i64) {
    if id < 0 {
        s.store.write(|db| {
            db.execute("UPDATE work_blocks SET remind=0 WHERE id=?1", [-id])
                .map_err(|e| e.to_string())
        });
        return;
    }
    let mut items = saved_reminders(s);
    items.retain(|item| item.0 != id);
    save_reminders(s, &items);
}

/// The dark surface the pill and the panel share, by the style picked in Settings.
pub(super) fn surface(shape: El, prefs: &island::Prefs, round: f32) -> El {
    let shape = notch_style::tint(shape, prefs.theme, prefs.style == Style::Glass);
    match prefs.style {
        Style::Bar => shape.corners([0.0, 0.0, round, round]),
        Style::Island => shape.radius(round).border(1.0, ink(0.09)),
        Style::Glass => shape.radius(round).border(1.0, ink(0.2)),
    }
}

/// One lyric line in the collapsed pill. The equalizer sits only on the left, so the line
/// needs a matching spacer on the right; otherwise the words centre over the space left of
/// the pill, not over the pill itself, and the lyric reads off-centre. The text must fill
/// its flexible slot too: `align` centres inside the text box, not in the pill around it.
fn lyric_line(words: &str, cue: usize) -> El {
    row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(notch_desk::bars())
        .child(notch_desk::roll(
            el().grow(1.0).min_w(0.0).child(
                text(words.to_owned())
                    .font(face(11.5, 650.0))
                    .color(ui::rgb(INK))
                    .w_full()
                    .truncate()
                    .align(rune::Align::Center),
            ),
            cue,
        ))
        .child(el().size(18.0, 14.0))
}

fn level_line(level: crate::desk::levels::Level, motion: bool) -> El {
    use crate::desk::levels::Kind;
    static POP: [rune::Beat; 3] = [
        rune::Beat::new(0.0).scale(0.8),
        rune::Beat::new(0.11).scale(1.15),
        rune::Beat::new(0.24),
    ];
    let (glyph, label, color) = match level.kind {
        Kind::Brightness => (&ui::SUN, t("Brightness"), ui::rgb(AMBER)),
        Kind::Volume if level.muted => (&ui::MUTED, t("Muted"), ink(0.65)),
        Kind::Volume => (&ui::VOLUME, t("Volume"), ui::rgb(INK)),
    };
    let value = if level.muted {
        t("Muted").to_owned()
    } else {
        format!("{}%", level.value)
    };
    let mut symbol = el()
        .size(18.0, 18.0)
        .center()
        .child(icon(glyph, 17.0).color(color));
    if motion {
        symbol = symbol
            .sequence(rune::Sequence::new(&POP))
            .key(label.to_owned());
    }
    row()
        .center_y()
        .gap(9.0)
        .label(format!("{label} · {value}"))
        .child(symbol)
        .child(
            el().size(94.0, 5.0).radius(2.5).fill(ink(0.18)).child(
                el().size(94.0 * level.fraction(motion), 5.0)
                    .radius(2.5)
                    .fill(color),
            ),
        )
        .child(
            text(value)
                .w(44.0)
                .font(face(11.5, 650.0))
                .color(ui::rgb(INK)),
        )
}

fn pill(s: &App) -> El {
    let strong = |words: String| text(words).font(face(11.5, 650.0)).color(ui::rgb(INK));
    let small = |words: String| text(words).font(face(10.5, 500.0)).color(ink(0.5));
    let mut line = row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .justify_center();
    let state = island::pill(s);
    match state {
        Pill::Level => {
            if let Some(level) = s.island.desk.level {
                line = level_line(level, !s.island.reduced_motion.get());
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
            let (overdue, today) = due_counts(s);
            line = line
                .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(RED)))
                .child(strong(format!("{} {}", overdue, t("overdue"))));
            if today > 0 && s.island.shell.prefs.agenda {
                line = line.child(small(format!("· {} {}", today, t("today"))));
            }
        }
        Pill::Agenda => {
            let (_, today) = due_counts(s);
            line = line
                .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(OK)))
                .child(strong(format!(
                    "{} {}",
                    today,
                    t(if today == 1 {
                        "task today"
                    } else {
                        "tasks today"
                    })
                )));
        }
        Pill::Lyric => {
            let words = s.island.desk.lyric().map_or("", |(_, line, _)| line);
            line = lyric_line(words, s.island.lyric_cues);
        }
        Pill::Idle | Pill::Clock | Pill::Sky => {
            let frame = if s.island.reduced_motion.get() {
                0
            } else {
                s.island.frame
            };
            line = line.child(
                text(Local::now().format("%H:%M").to_string())
                    .font(face(14.0, 650.0))
                    .color(ui::rgb(INK)),
            );
            if state == Pill::Idle {
                line = line.child(notch_style::pet(s.island.shell.prefs.pet, frame));
            } else if state == Pill::Sky
                && let crate::desk::Sky::Known(weather) = &s.island.desk.sky
            {
                line = line
                    .child(notch_style::weather(weather.code, weather.day, frame))
                    .child(strong(format!("{}°", weather.temperature.round() as i64)));
            }
        }
    }
    let style = s.island.shell.prefs.style;
    let shape = row()
        .w_full()
        .h(NOTCH_SIZE.1)
        .px(if state.idle() { 8.0 } else { 12.0 })
        .center();
    let round = if style == Style::Bar { 16.0 } else { 18.0 };
    let shell = surface(shape, &s.island.shell.prefs, round);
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
                .child(input.plain().width(None).build(k).key("notch-field")),
        )
}

pub(super) fn hint(words: impl Into<String>) -> El {
    text(words.into()).font(face(12.0, 480.0)).color(ink(0.70))
}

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

fn scroll(body: El) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(body)
}

fn heading(words: &str) -> El {
    text(words.to_owned())
        .font(face(14.0, 650.0))
        .color(ink(0.96))
}

fn action(name: &str) -> El {
    el().h(32.0)
        .px(14.0)
        .center()
        .radius(8.0)
        .fill(ink(0.96))
        .hover_fill(ink(0.85))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(name.to_owned())
                .font(face(12.5, 650.0))
                .color(Color::BLACK),
        )
}

fn separator() -> El {
    el().w_full().h(1.0).fill(ink(0.12))
}

fn start_focus(s: &mut App, task: Option<i64>, tx: &mut Tx) {
    s.island.tab = 2;
    let active = s.timer.running.is_some() || s.timer.paused.is_some();
    if active && (s.timer.on_break || s.timer.task != task) {
        return;
    }
    if s.timer.on_break {
        s.timer.on_break = false;
        s.timer.clear();
    }
    s.timer.task = task;
    if s.timer.running.is_none() {
        s.timer.start();
    }
    tx.request_poll();
}

fn check(id: i64, title: &str) -> El {
    el().size(15.0, 15.0)
        .radius(7.5)
        .focusable(true)
        .press_on_return()
        .border(1.5, ink(0.35))
        .role("checkbox")
        .label(format!("{}: {title}", t("Mark done")))
        .on_press(move |s: &mut App| s.toggle_done(id))
        .key(format!("notch-done-{id}"))
}

pub(super) fn tool(glyph: &'static Icon, name: String) -> El {
    el().size(28.0, 28.0)
        .focusable(true)
        .press_on_return()
        .radius(6.0)
        .center()
        .hover_fill(ink(0.1))
        .child(icon(glyph, 16.0).color(ink(0.76)))
        .role("button")
        .label(name)
}

fn plate() -> El {
    row().w_full().min_h(37.0).gap(10.0).center_y()
}

fn title_of(words: &str) -> El {
    el().grow(1.0).min_w(0.0).child(
        text(words.to_owned())
            .font(face(13.0, 500.0))
            .color(ui::rgb(INK))
            .truncate(),
    )
}

fn task_row(task: &Task, when: String, late: bool) -> El {
    let id = task.id;
    plate()
        .child(check(id, &task.title))
        .child(
            title_of(&task.title)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(task.title.clone())
                .on_press_tx(move |_: &mut App, tx| {
                    crate::open_in_main(crate::NotchJump::Task(id), tx)
                })
                .key(format!("notch-open-task-{id}")),
        )
        .child(hint(when).color(if late { ui::rgb(RED) } else { ink(0.72) }))
        .child(
            tool(&ui::PLAY, format!("{}: {}", t("Start focus"), task.title))
                .on_press_tx(move |s: &mut App, tx| start_focus(s, Some(id), tx))
                .key(format!("notch-play-{id}")),
        )
        .key(format!("notch-task-{id}"))
}

fn reminder_row(id: i64, words: &str, at: Option<i64>, when: String) -> El {
    let due = at.is_some_and(|at| at <= Local::now().timestamp());
    plate()
        .child(icon(&ui::BELL, 15.0).color(ink(0.7)))
        .child(title_of(words))
        .child(hint(when).color(if due { ui::rgb(RED) } else { ink(0.72) }))
        .child(
            tool(&ui::CHECK, format!("{}: {words}", t("Mark done")))
                .on_press(move |s: &mut App| remove_reminder(s, id))
                .key(format!("notch-reminder-done-{id}")),
        )
        .key(format!("notch-reminder-{id}"))
}

fn today_tab(s: &App) -> El {
    let mut found = buckets(&s.store.tasks);
    let mut items = reminders(s);
    let count = found.overdue.len() + found.today.len();
    if count == 0 && items.is_empty() {
        let mut empty = col().w_full().grow(1.0).center().gap(14.0);
        let prefs = s.island.shell.prefs;
        if prefs.idle == notch_style::Idle::Animal {
            empty = empty.child(notch_style::pet(prefs.pet, 0).size(54.0, 40.0));
        }
        return empty.child(heading(t("All caught up for today"))).child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    action(t("Add task"))
                        .on_press(|s: &mut App| {
                            s.island.tab = 1;
                            s.island.kind = 0;
                        })
                        .key("notch-add-task"),
                )
                .child(
                    el().h(32.0)
                        .center()
                        .child(hint(t("View tomorrow")))
                        .role("button")
                        .label(t("View tomorrow"))
                        .focusable(true)
                        .press_on_return()
                        .on_press(|s: &mut App| {
                            s.island.tab = 4;
                            s.island.day = Some(ui::today() + Duration::days(1));
                        })
                        .key("notch-tomorrow"),
                ),
        );
    }
    let mut body = col().w_full().child(
        row()
            .w_full()
            .h(32.0)
            .center_y()
            .child(heading(t("Tasks")))
            .child(el().grow(1.0))
            .child(hint(format!(
                "{} {} {} {}",
                found.done_today,
                t("of"),
                found.done_today + count,
                t("done")
            ))),
    );
    if count == 0 {
        body = body.child(hint(t("All caught up for today")));
    }
    found.today.sort_by_key(|task| task.due_date);
    for task in found.overdue.into_iter().chain(found.today) {
        let Some(at) = task.due_date else { continue };
        let Some(day) = day_of(at) else { continue };
        let days = (ui::today() - day).num_days();
        let late = days > 0;
        let when = if late {
            if days == 1 {
                t("Yesterday").to_owned()
            } else {
                format!("{days}{}", t("d late"))
            }
        } else {
            calendar::clock(at)
        };
        body = body.child(task_row(task, when, late));
    }
    if !items.is_empty() {
        body = body
            .child(el().py(6.0).w_full().child(separator()))
            .child(el().h(30.0).center_y().child(heading(t("Reminders"))));
        items.sort_by_key(|item| item.2.unwrap_or(i64::MAX));
        for (id, words, at) in items {
            let when = at
                .and_then(|at| Local.timestamp_opt(at, 0).single())
                .map_or_else(String::new, |moment| {
                    if moment.date_naive() == ui::today() {
                        moment.format("%H:%M").to_string()
                    } else {
                        moment.format("%-d %b %H:%M").to_string()
                    }
                });
            body = body.child(reminder_row(id, &words, at, when));
        }
    }
    scroll(body.child(el().pt(6.0).child(link("Open Today", crate::Page::Today))))
}

fn calendar_tab(s: &App) -> El {
    let first = ui::today();
    let days = if crate::i18n::is_indonesian() {
        calendar::DAYS_ID
    } else {
        calendar::DAYS_EN
    };
    let range = first..=first + Duration::days(6);
    let selected = s.island.day.filter(|day| range.contains(day));
    let mut events = Vec::new();
    for task in s.store.tasks.iter().filter(|task| is_open(task)) {
        if let Some(at) = task.due_date {
            events.push((at, Some(task), None));
        }
    }
    for (id, words, at) in reminders(s) {
        if let Some(at) = at {
            events.push((at, None, Some((id, words))));
        }
    }
    events.retain(|event| day_of(event.0).is_some_and(|day| range.contains(&day)));
    events.sort_by_key(|event| event.0);
    let mut week = row().w_full().gap(3.0);
    let mut agenda = col().w_full();
    let mut empty = true;
    for offset in 0..7 {
        let day = first + Duration::days(offset);
        let on = selected.unwrap_or(first) == day;
        let mut has_events = false;
        for (at, task, reminder) in events.iter().filter(|event| day_of(event.0) == Some(day)) {
            has_events = true;
            if selected.is_some_and(|pick| pick != day) {
                continue;
            }
            empty = false;
            let when = if selected.is_some() {
                calendar::clock(*at)
            } else {
                format!(
                    "{} {}",
                    day.day(),
                    calendar::month_name(day)
                        .chars()
                        .take(3)
                        .collect::<String>()
                )
            };
            if let Some(task) = task {
                agenda = agenda.child(task_row(task, when, false));
            } else if let Some((id, words)) = reminder {
                agenda = agenda.child(reminder_row(*id, words, Some(*at), when));
            }
        }
        week = week.child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(5.0)
                .center()
                .radius(8.0)
                .hover_fill(ink(0.06))
                .child(hint(days[day.weekday().num_days_from_monday() as usize]))
                .child(
                    el().size(28.0, 28.0)
                        .center()
                        .radius(14.0)
                        .fill(ink(if on { 0.95 } else { 0.0 }))
                        .child(
                            text(day.day().to_string())
                                .font(face(13.0, 600.0))
                                .color(if on { Color::BLACK } else { ink(0.9) }),
                        ),
                )
                .child(
                    el().size(4.0, 4.0)
                        .radius(2.0)
                        .fill(ui::rgb(AMBER).alpha(if has_events { 1.0 } else { 0.0 })),
                )
                .role("button")
                .label(calendar::long_label(day))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    s.island.day = (s.island.day != Some(day)).then_some(day)
                })
                .key(format!("notch-day-{offset}")),
        );
    }
    if empty {
        agenda = agenda.child(hint(t(if selected.is_some() {
            "Nothing due on this day."
        } else {
            "Nothing due in the next 7 days."
        })));
    }
    let label = selected.map_or_else(|| t("Next 7 days").to_owned(), calendar::long_label);
    let toggle = t(if selected.is_some() {
        "All days"
    } else {
        "Today"
    });
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(9.0)
        .child(week)
        .child(separator())
        .child(
            row()
                .w_full()
                .center_y()
                .child(heading(&label))
                .child(el().grow(1.0))
                .child(
                    el().h(24.0)
                        .center()
                        .child(hint(toggle))
                        .role("button")
                        .label(toggle)
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut App| {
                            s.island.day = selected.is_none().then_some(first)
                        })
                        .key("notch-cal-range"),
                ),
        )
        .child(scroll(
            agenda.child(
                el().pt(8.0)
                    .child(link("Open Calendar", crate::Page::Calendar)),
            ),
        ))
}

pub(super) fn segment(name: &str, on: bool) -> El {
    row()
        .grow(1.0)
        .w(0.0)
        .h(31.0)
        .center()
        .radius(8.0)
        .fill(ink(if on { 0.16 } else { 0.035 }))
        .hover_fill(ink(0.12))
        .child(
            text(name.to_owned())
                .font(face(12.5, 600.0))
                .color(ink(if on { 1.0 } else { 0.7 })),
        )
        .role("tab")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return()
}

fn invalid_time(value: &str) -> bool {
    let input = value.trim();
    !input.is_empty() && (input.split_whitespace().count() != 1 || time_in(input).is_none())
}

fn capture_tab(s: &App, k: &Kit) -> El {
    let mut kinds = row().w_full().gap(4.0);
    for (index, name) in ["Task", "Note", "Reminder"].iter().enumerate() {
        kinds = kinds.child(
            segment(t(name), s.island.kind == index)
                .on_press(move |s: &mut App| s.island.kind = index)
                .key(format!("notch-kind-{index}")),
        );
    }
    let input = if s.island.kind == 1 {
        rune_kit::TextArea::new(&s.new_task)
            .placeholder(t("Write the note. The first line becomes its title."))
            .plain()
            .width(None)
            .rows(2)
            .on_edit(|s: &mut App| &mut s.new_task)
            .build(k)
    } else {
        TextInput::new(&s.new_task)
            .placeholder(t(if s.island.kind == 2 {
                "Remind me to… (add 14:30 for a time)"
            } else {
                "What needs to be done?"
            }))
            .plain()
            .width(None)
            .on_edit(|s: &mut App| &mut s.new_task)
            .on_submit(capture)
            .build(k)
    };
    let mut options = row().w_full().center_y().gap(8.0);
    match s.island.kind {
        2 => {
            let invalid = invalid_time(&s.remind_time.text);
            options = options.child(
                el().w(70.0)
                    .h(30.0)
                    .center_y()
                    .px(5.0)
                    .radius(7.0)
                    .border(1.0, if invalid { ui::rgb(RED) } else { ink(0.22) })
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
            );
            if invalid {
                options = options.child(hint(t("Use HH:MM")).color(ui::rgb(RED)));
            } else if let Some(at) =
                time_in(&s.remind_time.text).or_else(|| time_in(&s.new_task.text))
            {
                options = options.child(hint(format!(
                    "{} {}",
                    t(if day_of(at) == Some(ui::today()) {
                        "Today"
                    } else {
                        "Tomorrow"
                    }),
                    calendar::clock(at)
                )));
            } else {
                options = options.child(hint(t("Optional time")));
            }
        }
        1 => {
            options = options
                .child(icon(&ui::NOTES, 15.0).color(ink(0.65)))
                .child(hint("Notes"))
        }
        _ => {
            let quick = super::quickadd::parse(s.new_task.text.trim(), Local::now());
            let due = quick
                .due
                .and_then(|at| Local.timestamp_opt(at, 0).single())
                .map_or_else(
                    || t("Today").to_owned(),
                    |date| date.format("%-d %b %H:%M").to_string(),
                );
            options = options
                .child(icon(&ui::CALENDAR, 15.0).color(ink(0.65)))
                .child(hint(due));
        }
    }
    let ready = !s.new_task.text.trim().is_empty()
        && !(s.island.kind == 2 && invalid_time(&s.remind_time.text));
    options = options.child(el().grow(1.0)).child(
        action(t("Save"))
            .opacity(if ready { 1.0 } else { 0.45 })
            .on_press_tx(capture)
            .key("notch-save"),
    );
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .child(kinds)
        .child(
            col()
                .w_full()
                .px(12.0)
                .py(9.0)
                .gap(7.0)
                .radius(10.0)
                .fill(ink(0.035))
                .border(1.0, ink(0.22))
                .child(input.key("notch-capture"))
                .child(options),
        )
        .child(scroll(col().w_full().gap(6.0).children(just_captured(s))))
}

fn search(s: &App, k: &Kit) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0)
        .child(
            boxed(
                &ui::SEARCH,
                TextInput::new(&s.query)
                    .placeholder(t("Search workspace…"))
                    .on_edit(|s: &mut App| &mut s.query)
                    .on_change(|s: &mut App, _| s.store.search_notch(&s.query.text)),
                k,
                38.0,
            )
            .key("notch-search-box"),
        )
        .child(search_filters(s))
        .child(scroll(col().w_full().children(search_hits(s))))
}

fn search_filters(s: &App) -> El {
    const FILTERS: [&str; 4] = ["All", "Task", "Pages", "File"];
    let mut filters = row().gap(6.0);
    for (index, name) in FILTERS.into_iter().enumerate() {
        filters = filters.child(
            chip(t(name).to_owned(), s.island.filter == index)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(t(name))
                .on_press(move |s: &mut App| s.island.filter = index)
                .key(format!("notch-filter-{index}")),
        );
    }
    filters
}

/// Workspace search across tasks, notes and files.
fn search_hits(s: &App) -> Vec<El> {
    let needle = s.query.text.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let has = |words: &str| words.to_lowercase().contains(&needle);
    let filter = s.island.filter;
    let tasks = s
        .store
        .tasks
        .iter()
        .filter(|task| matches!(filter, 0 | 1) && has(&task.title))
        .map(|task| {
            (
                &ui::TASKS,
                task.title.clone(),
                t("Task").to_owned(),
                crate::NotchJump::Task(task.id),
            )
        });
    let notes = s.store.hits.notes.iter()
        .filter(|_| matches!(filter, 0 | 2))
        .map(|(id, title, folder)| {
            (&ui::NOTES, title.clone(), folder.clone(), crate::NotchJump::Note(*id))
        });
    let files = s.store.hits.files.iter()
        .filter(|_| matches!(filter, 0 | 3))
        .map(|(id, name)| {
            (&ui::FILES, name.clone(), t("File").to_owned(), crate::NotchJump::File(*id))
        });
    let hits: Vec<_> = tasks.chain(notes).chain(files).take(50).collect();
    if hits.is_empty() {
        return vec![hint(t("Nothing found."))];
    }
    hits.into_iter()
        .enumerate()
        .map(|(index, (glyph, title, place, jump))| {
            row()
                .key(format!("notch-hit-{index}"))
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
                .child(hint(place).max_w(110.0).truncate())
                .on_press_tx(move |_: &mut App, tx| crate::open_in_main(jump, tx))
        })
        .collect()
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
                    _ => s.island.tab = 0,
                })
                .key(format!("notch-captured-{index}")),
        );
    }
    rows
}

fn chip(words: String, on: bool) -> El {
    el().px(8.0)
        .h(27.0)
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
        .focusable(true)
        .press_on_return()
        .radius(8.0)
        .center()
        .fill(ink(0.08))
        .child(icon(glyph, 14.0).color(ink(0.92)))
        .role("button")
        .label(t(name))
}

fn task_picker(s: &App) -> El {
    let mut choices = col().w_full();
    let options = std::iter::once((None, t("Free session"))).chain(
        s.store
            .tasks
            .iter()
            .filter(|task| is_open(task))
            .map(|task| (Some(task.id), task.title.as_str())),
    );
    for (id, name) in options {
        let mut item = plate()
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .press_on_return()
            .hover_fill(ink(0.08))
            .child(title_of(name));
        if id == s.timer.task {
            item = item.child(icon(&ui::CHECK, 16.0).color(ui::rgb(OK)));
        }
        choices = choices.child(item.key(format!("notch-attach-{id:?}")).on_press(
            move |s: &mut App| {
                s.timer.task = id;
                s.island.detail = None;
            },
        ));
    }
    scroll(choices)
}

fn focus_tab(s: &App) -> El {
    let timer = &s.timer;
    let running = timer.running.is_some();
    let active = running || timer.paused.is_some() || timer.on_break;
    let tone = ui::rgb(if timer.on_break { OK } else { AMBER });
    let label = if timer.on_break {
        t("Break").to_owned()
    } else if active {
        format!("{} {}", t("Session"), timer.rounds + 1)
    } else {
        t("Focus and break duration").to_owned()
    };
    let mut body = col()
        .w_full()
        .grow(1.0)
        .items_center()
        .gap(10.0)
        .child(hint(label))
        .child(
            text(clock(timer.shown))
                .font(face(50.0, 600.0))
                .color(if active { tone } else { ink(0.98) }),
        );
    if active {
        let progress = 1.0 - timer.shown as f32 / timer.total().max(1) as f32;
        body = body.child(
            el().size(270.0, 4.0).radius(2.0).fill(ink(0.15)).child(
                el().size(270.0 * progress.clamp(0.0, 1.0), 4.0)
                    .radius(2.0)
                    .fill(tone),
            ),
        );
    } else {
        let mut lengths = row().w(298.0).gap(4.0);
        for (work, rest) in [(15, 5), (30, 5), (60, 10)] {
            lengths = lengths.child(
                segment(
                    &format!("{work} / {rest} {}", t("min")),
                    (timer.minutes, timer.rest) == (work, rest),
                )
                .on_press(move |s: &mut App| s.timer.set_preset(work, rest))
                .key(format!("notch-length-{work}")),
            );
        }
        body = body.child(lengths);
    }
    let task = timer
        .task
        .and_then(|id| s.store.task(id))
        .map_or(t("Free session"), |task| task.title.as_str());
    let mut attached = row().h(28.0).gap(7.0).center_y().child(
        text(task.to_owned())
            .font(face(13.0, 550.0))
            .color(ink(0.9))
            .max_w(310.0)
            .truncate(),
    );
    if !active {
        attached = attached
            .child(icon(&ui::CHEVRON_DOWN, 14.0).color(ink(0.75)))
            .role("button")
            .label(t("Choose task"))
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut App| s.island.detail = Some(Detail::Tasks))
            .key("notch-choose-task");
    }
    let button = if running {
        "Pause"
    } else if timer.paused.is_some() {
        "Resume"
    } else if timer.on_break {
        "Start break"
    } else {
        "Start focus"
    };
    let mut controls = row().center_y().gap(14.0);
    if active {
        controls = controls.child(
            round(&ui::RESET, "Reset")
                .on_press(|s: &mut App| {
                    s.timer.on_break = false;
                    s.timer.clear();
                })
                .key("notch-reset"),
        );
    }
    controls = controls.child(
        action(t(button))
            .w(130.0)
            .on_press_tx(|s: &mut App, tx| {
                if s.timer.running.is_some() {
                    s.timer.pause();
                } else {
                    s.timer.start();
                }
                tx.request_poll();
            })
            .key("notch-toggle"),
    );
    if active {
        controls = controls.child(
            round(
                &ui::SKIP,
                if timer.on_break {
                    "Skip break"
                } else {
                    "Skip to break"
                },
            )
            .on_press_tx(super::focus::skip)
            .key("notch-skip"),
        );
    }
    let today = ui::today();
    let sessions = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(today))
        .count();
    body.child(attached)
        .child(controls)
        .child(el().grow(1.0))
        .child(foot(
            format!("{sessions} {}", t("sessions done")),
            Some(("Stats", crate::Page::Focus)),
        ))
}

fn back(s: &mut App) {
    s.island.detail = None;
    s.island.city_edit = false;
    s.open = None;
}

fn header(s: &App, tab: usize) -> El {
    let mut head = row().w_full().h(54.0).gap(8.0).center_y();
    let today = ui::today();
    if let Some(detail) = s.island.detail {
        let name = match detail {
            Detail::Search => "Search",
            Detail::Weather => "Weather",
            Detail::Tasks => "Choose task",
        };
        head = head
            .child(
                tool(&ui::CHEVRON_LEFT, t("Back").to_owned())
                    .on_press(back)
                    .key("notch-back"),
            )
            .child(match s.island.desk.level {
                Some(level) => level_line(level, !s.island.reduced_motion.get()),
                None => heading(t(name)).font(face(17.0, 650.0)),
            })
            .child(el().grow(1.0));
    } else if let Some(level) = s.island.desk.level {
        head = head
            .h(if tab == 0 { 78.0 } else { 54.0 })
            .child(level_line(level, !s.island.reduced_motion.get()))
            .child(el().grow(1.0));
    } else if tab == 0 {
        let mut weather = col().w(104.0).gap(2.0).center();
        if let crate::desk::Sky::Known(sky) = &s.island.desk.sky {
            weather = weather
                .child(
                    row()
                        .center_y()
                        .gap(5.0)
                        .child(notch_style::weather(sky.code, sky.day, s.island.frame))
                        .child(
                            heading(&format!("{}°", sky.temperature.round() as i64))
                                .font(face(17.0, 650.0)),
                        ),
                )
                .child(hint(sky.city.clone()).max_w(102.0).truncate());
        } else {
            weather = weather
                .child(icon(&ui::CLOUD, 19.0).color(ink(0.75)))
                .child(hint(t("Weather")));
        }
        head = head
            .h(78.0)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        heading(&Local::now().format("%H:%M").to_string()).font(face(23.0, 650.0)),
                    )
                    .child(hint(calendar::long_label(today)).truncate()),
            )
            .child(
                weather
                    .role("button")
                    .label(t("Weather"))
                    .focusable(true)
                    .press_on_return()
                    .on_press(|s: &mut App| s.island.detail = Some(Detail::Weather))
                    .key("notch-weather"),
            );
    } else {
        let title = if tab == 4 {
            let day = s
                .island
                .day
                .filter(|day| (today..=today + Duration::days(6)).contains(day))
                .unwrap_or(today);
            format!("{} {}", calendar::month_name(day), day.year())
        } else {
            TABS[tab].0.to_owned()
        };
        head = head
            .child(heading(&title).font(face(17.0, 650.0)))
            .child(el().grow(1.0));
    }
    if s.island.detail != Some(Detail::Search) {
        head = head.child(
            tool(&ui::SEARCH, t("Search").to_owned())
                .on_press_tx(|s: &mut App, tx| {
                    s.open = None;
                    s.island.detail = Some(Detail::Search);
                    tx.focus("notch-field", false);
                })
                .key("notch-open-search"),
        );
    }
    head.child(
        tool(&ui::SETTINGS, t("Settings").to_owned())
            .on_press_tx(|s: &mut App, tx| {
                island::handle(s, tx);
                crate::open_in_main(crate::NotchJump::Settings(1), tx);
            })
            .key("notch-settings"),
    )
    .child(
        tool(&ui::CHEVRON_UP, t("Close notch").to_owned())
            .on_press_tx(island::handle)
            .key("notch-close"),
    )
}

fn panel(s: &App, k: &Kit) -> El {
    let tab = s.island.tab.min(TABS.len() - 1);
    let body = match s.island.detail {
        Some(Detail::Search) => search(s, k),
        Some(Detail::Weather) => scroll(notch_desk::weather(s, k)),
        Some(Detail::Tasks) => task_picker(s),
        None => match tab {
            0 => today_tab(s),
            1 => capture_tab(s, k),
            2 => focus_tab(s),
            3 => notch_desk::media_tab(s),
            4 => calendar_tab(s),
            _ => notch_ask::ask_home(s, k, ui::rgb(AMBER)),
        },
    };
    let mut rail = row()
        .w_full()
        .h(64.0)
        .px(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], ink(0.11));
    for (index, (name, glyph)) in TABS.iter().enumerate() {
        let on = index == tab;
        rail = rail.child(
            col()
                .grow(1.0)
                .w(0.0)
                .h(54.0)
                .gap(5.0)
                .center()
                .radius(9.0)
                .hover_fill(ink(0.06))
                .child(icon(glyph, 17.0).color(if on { ui::rgb(AMBER) } else { ink(0.67) }))
                .child(
                    text(*name)
                        .font(face(10.5, if on { 650.0 } else { 480.0 }))
                        .color(ink(if on { 1.0 } else { 0.7 })),
                )
                .role("tab")
                .label(*name)
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    back(s);
                    s.island.tab = index;
                })
                .key(format!("notch-tab-{index}")),
        );
    }
    let mut inner = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(22.0)
        .py(12.0)
        .gap(6.0);
    if let Some(error) = &s.store.error {
        inner = inner.child(
            text(error.clone())
                .font(face(11.0, 500.0))
                .color(ui::rgb(RED))
                .truncate(),
        );
    }
    let prefs = &s.island.shell.prefs;
    let corners = if prefs.style == Style::Bar {
        [0.0, 0.0, 26.0, 26.0]
    } else {
        [26.0; 4]
    };
    surface(
        col().w_full().h(PANEL_SIZE.1).clip_corners(corners),
        prefs,
        26.0,
    )
    .child(
        col()
            .w_full()
            .px(22.0)
            .child(header(s, tab))
            .child(separator()),
    )
    .child(inner.child(body).key(format!("notch-body-{tab}")))
    .child(rail)
    .on_key_preview(|s: &mut App, key: &rune::KeyEvent, tx| {
        if !matches!(key.key, rune::Key::Escape) {
            return false;
        }
        if s.open.take().is_none() {
            if s.island.detail.is_some() {
                back(s);
            } else {
                island::handle(s, tx);
            }
        }
        true
    })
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
    fn only_one_window_claims_a_session_alert() {
        let db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        db.execute_batch("INSERT INTO tasks(id,title,created_at,updated_at) VALUES (1,'Test',1,1);
            INSERT INTO work_blocks(id,task_id,starts_at,ends_at,remind) VALUES(1,1,1000,2000,1);").unwrap();
        assert!(!claim_alert(&db, 1, 699).unwrap());
        assert!(claim_alert(&db, 1, 700).unwrap());
        assert!(!claim_alert(&db, 1, 701).unwrap());
    }

    #[test]
    fn malformed_reminder_time_cannot_silently_drop_the_alert() {
        for invalid in ["25:00", "17:60", "9pm", "abc 17:30"] {
            assert!(invalid_time(invalid));
        }
        for valid in ["", " 9:15 ", "17:30"] {
            assert!(!invalid_time(valid));
        }
    }

    #[test]
    fn lyric_glyphs_centre_across_the_whole_pill() {
        fn view(_: &(), _: &mut rune::Cx<()>) -> El {
            row()
                .size(280.0, NOTCH_SIZE.1)
                .px(12.0)
                .center()
                .child(lyric_line("Love of My Life", 1))
        }

        let mut rt = rune::Runtime::new((), view, (280.0, NOTCH_SIZE.1), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        let glyphs: Vec<[f32; 4]> = rt
            .instances
            .iter()
            .filter(|instance| instance.params[1] == rune::render::KIND_GLYPH)
            .map(|instance| instance.rect)
            .collect();
        assert!(!glyphs.is_empty(), "the lyric draws glyphs");
        let left = glyphs
            .iter()
            .map(|rect| rect[0])
            .fold(f32::INFINITY, f32::min);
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

//! The Focus page, drawn after the React client's timer and statistics.

use std::collections::HashMap;
use std::time::Instant;

use chrono::{Datelike, Duration, Local, NaiveDate};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SelectOption, TextInput};

use super::parts::{Look, btn};
use crate::i18n::t;
use crate::ui::{self, Finish, day_of, is_open};
use crate::{App, select};

const HOT: &str = "#e8722a";
/// The running clock's own colour, the same amber as in the Notch.
pub(super) const CLOCK: &str = "#edbe5a";
const OK: &str = "#4fcf8c";
/// How many sessions make a full day.
const TARGET: usize = 4;
const PRESETS: [(i64, i64); 3] = [(15, 5), (30, 5), (60, 10)];

/// The focus timer: a focus phase, then a break, counted in rounds.
pub struct Timer {
    /// Focus length in minutes.
    pub minutes: i64,
    /// Break length in minutes.
    pub rest: i64,
    pub on_break: bool,
    pub rounds: u32,
    pub task: Option<i64>,
    /// When the current run started: the monotonic clock for counting, wall time for the log.
    pub running: Option<(Instant, i64)>,
    /// Seconds that were left when the current run started.
    from: i64,
    /// Seconds left while paused; `None` before the phase starts.
    pub paused: Option<i64>,
    /// Wall time the phase first started; a pause does not move it.
    began: Option<i64>,
    pub shown: i64,
    pub focus_text: rune::TextEdit,
    pub rest_text: rune::TextEdit,
    /// Whether the page shows the fields for lengths of its own.
    pub custom: bool,
    /// The phase this window last shared with the other one, and its turn in the shared order.
    shared: Option<(u64, Phase)>,
}

/// What the main window and the Notch must agree on: one timer, shown in both.
#[derive(Clone, Copy, PartialEq)]
struct Phase {
    minutes: i64,
    rest: i64,
    on_break: bool,
    rounds: u32,
    task: Option<i64>,
    running: Option<(Instant, i64)>,
    from: i64,
    paused: Option<i64>,
    began: Option<i64>,
}

static SHARED: std::sync::Mutex<Option<(u64, Phase)>> = std::sync::Mutex::new(None);
static WAKERS: std::sync::Mutex<Vec<rune::Waker>> = std::sync::Mutex::new(Vec::new());

/// Lets a change to the timer in one window wake the other.
pub fn share_wakes(_: &mut App, waker: rune::Waker) {
    if let Ok(mut wakers) = WAKERS.lock() {
        wakers.push(waker);
    }
}

pub fn wake_windows() {
    if let Ok(wakers) = WAKERS.lock() {
        wakers.iter().for_each(|wake| wake());
    }
}

/// Publishes this window's timer when it changed here, or takes the other window's newer one;
/// true when what this window shows changed.
pub fn sync_timer(s: &mut App) -> bool {
    let Ok(mut shared) = SHARED.lock() else {
        return false;
    };
    let mine = s.timer.phase();
    let seen = s.timer.shared.map_or(0, |(turn, _)| turn);
    if s.timer.shared.is_some_and(|(_, last)| last != mine) {
        let turn = shared.map_or(0, |(turn, _)| turn).max(seen) + 1;
        *shared = Some((turn, mine));
        s.timer.shared = Some((turn, mine));
        drop(shared);
        wake_windows();
        return false;
    }
    match *shared {
        Some((turn, theirs)) if turn > seen => {
            s.timer.shared = Some((turn, theirs));
            if theirs == mine {
                return false;
            }
            drop(shared);
            s.timer.take(theirs);
            if theirs.rounds != mine.rounds {
                s.store.reload();
            }
            true
        }
        _ => {
            if s.timer.shared.is_none() {
                s.timer.shared = Some((seen, mine));
            }
            false
        }
    }
}

impl Default for Timer {
    fn default() -> Self {
        Timer {
            minutes: 15,
            rest: 5,
            on_break: false,
            rounds: 0,
            task: None,
            running: None,
            from: 0,
            paused: None,
            began: None,
            shown: 15 * 60,
            focus_text: rune::TextEdit::new("15"),
            rest_text: rune::TextEdit::new("5"),
            custom: false,
            shared: None,
        }
    }
}

impl Timer {
    fn phase(&self) -> Phase {
        Phase {
            minutes: self.minutes,
            rest: self.rest,
            on_break: self.on_break,
            rounds: self.rounds,
            task: self.task,
            running: self.running,
            from: self.from,
            paused: self.paused,
            began: self.began,
        }
    }

    fn take(&mut self, phase: Phase) {
        if (self.minutes, self.rest) != (phase.minutes, phase.rest) {
            self.focus_text = rune::TextEdit::new(phase.minutes.to_string());
            self.rest_text = rune::TextEdit::new(phase.rest.to_string());
        }
        (self.minutes, self.rest) = (phase.minutes, phase.rest);
        (self.on_break, self.rounds, self.task) = (phase.on_break, phase.rounds, phase.task);
        (self.running, self.from) = (phase.running, phase.from);
        (self.paused, self.began) = (phase.paused, phase.began);
        self.shown = self.left();
    }

    pub fn total(&self) -> i64 {
        60 * if self.on_break {
            self.rest
        } else {
            self.minutes
        }
    }

    fn left(&self) -> i64 {
        match self.running {
            Some((started, _)) => (self.from - started.elapsed().as_secs() as i64).max(0),
            None => self.paused.unwrap_or_else(|| self.total()),
        }
    }

    pub fn start(&mut self) {
        let now = Local::now().timestamp();
        if self.paused.is_none() || self.began.is_none() {
            self.began = Some(now);
        }
        self.from = self.paused.take().unwrap_or_else(|| self.total());
        self.running = Some((Instant::now(), now));
        self.shown = self.from;
    }

    /// Holds the time that is left. A phase whose time is up is not paused: the next tick ends
    /// it and logs the session.
    pub fn pause(&mut self) {
        let left = self.left();
        if self.running.is_some() && left > 0 {
            self.running = None;
            self.paused = Some(left);
            self.shown = left;
        }
    }

    /// Back to an unstarted phase of the current kind.
    pub fn clear(&mut self) {
        self.running = None;
        self.paused = None;
        self.began = None;
        self.shown = self.total();
    }

    pub fn set_preset(&mut self, minutes: i64, rest: i64) {
        let before = self.total();
        (self.minutes, self.rest) = (minutes.clamp(1, 240), rest.clamp(1, 240));
        self.focus_text = rune::TextEdit::new(&self.minutes.to_string());
        self.rest_text = rune::TextEdit::new(&self.rest.to_string());
        if self.total() == before {
            return;
        }
        let running = self.running.is_some();
        self.clear();
        if running {
            self.start();
        }
    }
}

/// Logs the focus time spent so far; under a minute is not kept, as in the React client.
fn record(s: &mut App, seconds: i64) {
    let (task, began) = (s.timer.task, s.timer.began);
    if s.timer.on_break || seconds < 60 {
        return;
    }
    if let Some(began) = began {
        s.store
            .write(|connection| vestra_core::add_focus_session(connection, task, began, seconds));
    }
}

pub(super) fn skip(s: &mut App, tx: &mut Tx) {
    let running = s.timer.running.is_some();
    let spent = s.timer.total() - s.timer.left();
    turn(s, spent, running);
    tx.request_poll();
}

/// Ends the phase and moves to the other one.
fn turn(s: &mut App, seconds: i64, keep_running: bool) {
    record(s, seconds);
    if !s.timer.on_break {
        s.timer.rounds += 1;
    }
    s.timer.on_break = !s.timer.on_break;
    s.timer.clear();
    if keep_running {
        s.timer.start();
    }
    if !s
        .timer
        .task
        .and_then(|id| s.store.task(id))
        .is_some_and(is_open)
    {
        s.timer.task = None;
    }
}

#[cfg(windows)]
fn chime() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBeep(utype: u32) -> i32;
    }
    const MB_ICONASTERISK: u32 = 0x0000_0040;
    unsafe {
        MessageBeep(MB_ICONASTERISK);
    }
}

#[cfg(not(windows))]
fn chime() {}

#[cfg(windows)]
fn desktop_locked() -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenInputDesktop(dwflags: u32, finherit: i32, dwdesiredaccess: u32) -> *mut c_void;
        fn GetUserObjectInformationW(
            hobj: *mut c_void,
            nindex: i32,
            pvinfo: *mut c_void,
            nlength: u32,
            lpnlengthneeded: *mut u32,
        ) -> i32;
        fn CloseDesktop(hdesktop: *mut c_void) -> i32;
    }
    const DESKTOP_READOBJECTS: u32 = 0x0001;
    const UOI_NAME: i32 = 2;
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
    if desktop.is_null() {
        return true;
    }
    let mut name = [0u16; 64];
    let mut needed = 0u32;
    let ok = unsafe {
        GetUserObjectInformationW(
            desktop,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            (name.len() * 2) as u32,
            &mut needed,
        )
    };
    unsafe { CloseDesktop(desktop) };
    if ok == 0 {
        return false;
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(0);
    !String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case("Default")
}

#[cfg(not(windows))]
fn desktop_locked() -> bool {
    false
}

fn should_check_lock() -> bool {
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let Ok(mut guard) = LAST.lock() else {
        return false;
    };
    if guard.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(2)) {
        return false;
    }
    *guard = Some(Instant::now());
    true
}

/// Counts the running timer down; true when what is shown changed.
pub fn tick_focus(s: &mut App, tx: &mut Tx) -> bool {
    let taken = sync_timer(s);
    if s.timer.running.is_none() {
        return taken;
    }
    let left = s.timer.left();
    if left > 0 && should_check_lock() && desktop_locked() {
        s.timer.pause();
        sync_timer(s);
        return true;
    }
    if left == 0 {
        // The window that sees the end first logs the session; the other takes its result.
        let was_break = s.timer.on_break;
        let whole = s.timer.total();
        turn(s, whole, false);
        chime();
        if was_break {
            crate::tray::notify("Vestra Focus", t("Break finished. Ready to focus."));
        } else {
            // The tray shows one notification at a time, so what the session held back joins it.
            let held = super::notch::claim_held_alerts(s, Local::now().timestamp());
            let mut words = vec![t("Focus session finished. Time for a break.").to_owned()];
            words.extend(held);
            crate::tray::notify("Vestra Focus", &words.join("\n"));
        }
        sync_timer(s);
        s.store.reload();
        return true;
    }
    tx.wake_after(std::time::Duration::from_millis(250));
    let changed = left != s.timer.shown;
    s.timer.shown = left;
    changed || taken
}

fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

pub(super) fn clock(seconds: i64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(super) fn duration(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// The ring's arc for a share of the phase, in half-percent steps (icons are static).
fn arc(share: f32) -> &'static Icon {
    use std::sync::Mutex;
    static CACHE: Mutex<Vec<Option<&'static Icon>>> = Mutex::new(Vec::new());
    let step = (share.clamp(0.0, 1.0) * 200.0).round() as usize;
    let mut cache = CACHE.lock().unwrap_or_else(|error| error.into_inner());
    if cache.len() < 201 {
        cache.resize(201, None);
    }
    if let Some(found) = cache[step] {
        return found;
    }
    let angle = step as f32 / 200.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let (x, y) = (50.0 + 46.0 * angle.cos(), 50.0 + 46.0 * angle.sin());
    let large = i32::from(step > 100);
    let body: &'static str = match step {
        0 => "",
        200 => {
            r#"<circle cx="50" cy="50" r="46" stroke="currentColor" stroke-width="3" fill="none"/>"#
        }
        _ => Box::leak(
            format!(
                r#"<path d="M50 4A46 46 0 {large} 1 {x:.3} {y:.3}" stroke="currentColor" stroke-width="3" stroke-linecap="round" fill="none"/>"#
            )
            .into_boxed_str(),
        ),
    };
    let made: &'static Icon = Box::leak(Box::new(Icon {
        name: "vestra-focus-arc",
        view: 100.0,
        body,
    }));
    cache[step] = Some(made);
    made
}

fn button(glyph: &'static Icon, label: &str, primary: bool, k: &Kit) -> El {
    let look = if primary {
        Look::Primary
    } else {
        Look::Outline
    };
    btn(Some(glyph), label, look, false, k)
        .h(36.0)
        .px(if primary { 18.0 } else { 14.0 })
}

fn apply_custom(s: &mut App, _: &mut Tx) {
    let read = |words: &str, fallback: i64| {
        words
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| *value > 0.0)
            .map_or(fallback, |value| (value.round() as i64).clamp(1, 240))
    };
    let minutes = read(&s.timer.focus_text.text, s.timer.minutes);
    let rest = read(&s.timer.rest_text.text, s.timer.rest);
    s.timer.set_preset(minutes, rest);
}

fn main_card(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let timer = &s.timer;
    let running = timer.running.is_some();
    let accent = ui::rgb(if timer.on_break { OK } else { CLOCK });
    let total = timer.total();
    let shown = if running || timer.paused.is_some() {
        timer.shown
    } else {
        total
    };
    let state = if running {
        ""
    } else if timer.paused.is_some() {
        t(" · paused")
    } else {
        t(" · ready")
    };
    let chip = ui::pill(
        format!(
            "{} {} · {}{state}",
            t("Session"),
            timer.rounds + 1,
            if timer.on_break {
                t("break")
            } else {
                t("focus")
            }
        ),
        Some(accent),
        k,
    );
    let mut head = row().gap(8.0).center_y().child(chip);
    if running && let Some(end) = Local::now().checked_add_signed(Duration::seconds(shown)) {
        head = head.child(
            text(format!("{} {}", t("ends"), end.format("%H:%M")))
                .font(face(12.0, 400.0))
                .color(c.text_muted),
        );
    }
    let share: f32 = (1.0 - shown as f32 / total.max(1) as f32).clamp(0.0, 1.0);
    let ring = el()
        .size(300.0, 300.0)
        .center()
        .child(icon(arc(1.0), 300.0).absolute(0.0, 0.0).color(c.layer_02))
        .child(icon(arc(share), 300.0).absolute(0.0, 0.0).color(accent))
        .child(
            col()
                .items_center()
                .gap(6.0)
                .child(
                    text(clock(shown))
                        .font(TextStyle {
                            tracking: -2.4,
                            ..ui::display(60.0, 500.0).lh(72.0)
                        })
                        .color(c.text_base),
                )
                .child(
                    text(format!("{} {}", t("of"), clock(total)))
                        .font(face(13.0, 400.0))
                        .color(c.text_muted),
                ),
        );
    let mut tasks = vec![SelectOption::new("", t("No task"))];
    tasks.extend(
        s.store
            .tasks
            .iter()
            .filter(|task| is_open(task))
            .map(|task| SelectOption::new(task.id.to_string(), task.title.clone())),
    );
    let picked = timer.task.map(|id| id.to_string());
    let chosen = timer.task.and_then(|id| s.store.task(id));
    let project = chosen.and_then(|task| {
        s.store
            .projects
            .iter()
            .find(|project| Some(project.id) == task.project_id)
    });
    let mut about: Vec<String> = Vec::new();
    if let Some(task) = chosen {
        about.extend(project.map(|project| project.name.clone()));
        if let Some(day) = super::project_page::due(task) {
            about.push(if day == ui::today() {
                t("due today").to_owned()
            } else {
                format!("{} {}", t("due on"), super::date_picker::short_day(day))
            });
        }
        let steps: Vec<_> = s
            .store
            .tasks
            .iter()
            .filter(|step| step.parent_id == Some(task.id))
            .collect();
        if !steps.is_empty() {
            let done = steps.iter().filter(|step| step.status == "done").count();
            about.push(format!(
                "{done} {} {} {}",
                t("of"),
                steps.len(),
                t("subtasks")
            ));
        }
    }
    if about.is_empty() {
        about.push(t("Pick what this session is for").to_owned());
    }
    let task = row()
        .w_full()
        .max_w(430.0)
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .radius(11.0)
        .fill(ui::sunk(k))
        .border(1.0, c.border_muted)
        .child(match project {
            Some(project) => ui::project_tile(project, 28.0),
            None if picked.is_none() => ui::tile(&ui::TIMER, ui::tone(3), 28.0),
            None => ui::task_tile(None, 28.0),
        })
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .child(
                    select(
                        s,
                        "focus-task",
                        tasks,
                        Some(picked.as_deref().unwrap_or("")),
                        |s, value| s.timer.task = value.parse().ok(),
                    )
                    .label(t("Task"))
                    .build(k, layer)
                    .w_full(),
                )
                .child(
                    text(about.join(" · "))
                        .font(face(12.0, 400.0).lh(16.0))
                        .color(c.text_muted)
                        .truncate()
                        .pl(8.0)
                        .w_full(),
                ),
        );
    let toggle = if running {
        button(&ui::PAUSE, t("Pause"), true, k)
    } else if timer.paused.is_some() {
        button(&ui::PLAY, t("Resume"), true, k)
    } else {
        button(&ui::PLAY, t("Start"), true, k)
    };
    let buttons = row()
        .gap(8.0)
        .center_y()
        .child(
            button(&ui::RESET, t("Reset"), false, k)
                .key("reset")
                .on_press(|s: &mut App| {
                    s.timer.on_break = false;
                    s.timer.clear();
                }),
        )
        .child(
            toggle
                .key("toggle")
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if s.timer.running.is_some() {
                        s.timer.pause();
                    } else {
                        s.timer.start();
                        tx.request_poll();
                    }
                }),
        )
        .child(
            button(
                &ui::SKIP,
                if timer.on_break {
                    t("Skip break")
                } else {
                    t("Skip to break")
                },
                false,
                k,
            )
            .key("skip")
            .on_press_tx(skip),
        );
    let known = PRESETS
        .iter()
        .any(|(minutes, rest)| timer.minutes == *minutes && timer.rest == *rest);
    let choice = |label: String, on: bool| {
        let item = row()
            .h(26.0)
            .px(11.0)
            .center()
            .radius(8.0)
            .hover_fill(c.hover)
            .role("button")
            .label(label.clone())
            .focusable(true)
            .press_on_return()
            .child(text(label).font(face(12.0, 500.0)).color(if on {
                c.text_base
            } else {
                c.text_muted
            }));
        if on { item.raised(k) } else { item }
    };
    let own = timer.custom || !known;
    let mut presets = row().gap(6.0).center_y();
    for (minutes, rest) in PRESETS {
        let on = !own && timer.minutes == minutes && timer.rest == rest;
        presets = presets.child(
            choice(format!("{minutes} / {rest}"), on)
                .key(format!("preset-{minutes}"))
                .on_press(move |s: &mut App| {
                    s.timer.custom = false;
                    s.timer.set_preset(minutes, rest);
                }),
        );
    }
    presets = presets.child(
        choice(t("Custom").to_owned(), own)
            .key("preset-custom")
            .on_press(|s: &mut App| s.timer.custom = !s.timer.custom),
    );
    let number = |edit: &rune::TextEdit, access: fn(&mut App) -> &mut rune::TextEdit| {
        el().w(58.0)
            .h(30.0)
            .radius(7.0)
            .fill(ui::sunk(k))
            .border(1.0, c.border_base)
            .child(
                TextInput::new(edit)
                    .plain()
                    .width(None)
                    .on_edit(access)
                    .on_submit(apply_custom)
                    .build(k),
            )
    };
    let words = |label: &'static str| text(label).font(face(13.0, 400.0)).color(c.text_muted);
    let custom = row()
        .gap(8.0)
        .center_y()
        .child(words(t("Focus")))
        .child(number(&timer.focus_text, |s| &mut s.timer.focus_text))
        .child(words(t("min · Break")))
        .child(number(&timer.rest_text, |s| &mut s.timer.rest_text))
        .child(words(t("min")));
    let held = super::notch::held_count(s);
    let mut quiet = row()
        .w_full()
        .max_w(430.0)
        .pt(14.0)
        .gap(10.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
        .child(icon(&ui::BELL, 15.0).color(c.text_muted))
        .child(
            text(t("Reminders stay silent until the break"))
                .font(face(13.0, 400.0))
                .color(c.text_muted)
                .truncate()
                .grow(1.0)
                .w(0.0),
        );
    if held > 0 {
        quiet = quiet.child(ui::pill(
            format!("{held} {}", t("held")),
            Some(ui::rgb("#35b9cf")),
            k,
        ));
    }
    let mut card = col()
        .key("focus-main")
        .grow(1.0)
        .w(0.0)
        .h_full()
        .px(20.0)
        .center()
        .gap(16.0)
        .radius(16.0)
        .surface(k)
        .child(head)
        .child(ring)
        .child(task)
        .child(buttons)
        .child(presets);
    if own {
        card = card.child(custom);
    }
    card.child(quiet)
}

fn card(k: &Kit) -> El {
    col().px(16.0).py(14.0).radius(14.0).surface(k)
}

fn side(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let today = ui::today();
    let sessions = &s.store.focus;
    let mut per_day: HashMap<NaiveDate, (i64, usize)> = HashMap::new();
    let mut per_task: Vec<(Option<i64>, i64)> = Vec::new();
    for session in sessions {
        if let Some(day) = day_of(session.started_at) {
            let entry = per_day.entry(day).or_default();
            entry.0 += session.seconds;
            entry.1 += 1;
        }
        match per_task
            .iter_mut()
            .find(|(task, _)| *task == session.task_id)
        {
            Some((_, seconds)) => *seconds += session.seconds,
            None => per_task.push((session.task_id, session.seconds)),
        }
    }
    per_task.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
    per_task.truncate(4);
    // A day without a session yet does not break yesterday's streak.
    let mut streak = 0;
    let mut day = if per_day.contains_key(&today) {
        today
    } else {
        today - Duration::days(1)
    };
    while per_day.contains_key(&day) {
        streak += 1;
        day -= Duration::days(1);
    }
    let week: Vec<NaiveDate> = (0..7)
        .map(|back| today - Duration::days(6 - back))
        .collect();
    let of = |day: &NaiveDate| per_day.get(day).copied().unwrap_or_default();
    let (week_seconds, week_count) = week
        .iter()
        .map(of)
        .fold((0, 0), |sum, day| (sum.0 + day.0, sum.1 + day.1));
    let (today_seconds, today_count) = of(&today);
    // The longest run of days with a session, for the line under today's run.
    let mut days: Vec<NaiveDate> = per_day.keys().copied().collect();
    days.sort_unstable();
    let (mut best, mut run) = (0, 0);
    for (index, day) in days.iter().enumerate() {
        run = if index > 0 && days[index - 1] + Duration::days(1) == *day {
            run + 1
        } else {
            1
        };
        best = best.max(run);
    }
    let many = |count: usize| {
        if count == 1 {
            t("session")
        } else {
            t("sessions")
        }
    };
    let days_of = |count: i32| if count == 1 { t("day") } else { t("days") };
    let stats = row()
        .w_full()
        .flex_wrap()
        .gap(12.0)
        .child(ui::stat(
            &ui::TIMER,
            t("Today"),
            duration(today_seconds),
            format!("{today_count} {} {TARGET} {}", t("of"), t("sessions")),
            (today_count > 0).then(|| ui::rgb(OK)),
            k,
        ).min_w(132.0))
        .child(ui::stat(
            &ui::CALENDAR,
            t("This week"),
            duration(week_seconds),
            format!("{week_count} {}", many(week_count)),
            None,
            k,
        ).min_w(132.0))
        .child(ui::stat(
            &ui::ZAP,
            t("In a row"),
            format!("{streak} {}", days_of(streak)),
            format!("{} {best} {}", t("Best was"), days_of(best)),
            None,
            k,
        ).min_w(132.0));
    // One block per session, so a day reads as a count and not as a height.
    let most = week
        .iter()
        .map(|day| of(day).1)
        .max()
        .unwrap_or(0)
        .max(TARGET);
    let block = if most <= TARGET {
        22.0
    } else {
        (88.0 / most as f32 - 4.0).max(3.0)
    };
    let mut bars = row().w_full().h(104.0).gap(12.0).items_end();
    let mut names = row().w_full().gap(12.0).pt(8.0);
    for day in &week {
        let ink = ui::rgb(if *day == today { HOT } else { OK });
        let mut stack = col().grow(1.0).w(0.0).gap(4.0);
        for _ in 0..of(day).1 {
            stack = stack.child(
                el().w_full()
                    .h(block)
                    .radius((block / 4.0).min(5.0))
                    .fill(ui::blend(c.layer_01, ink, 0.16))
                    .border(1.0, ui::blend(c.layer_01, ink, 0.45)),
            );
        }
        if of(day).1 == 0 {
            stack = stack.child(el().w_full().h(1.0).fill(c.border_base));
        }
        bars = bars.child(stack);
        names = names.child(
            row().grow(1.0).w(0.0).center().child(
                text(if crate::i18n::is_indonesian() {
                    super::calendar::DAYS_ID[day.weekday().num_days_from_monday() as usize]
                } else {
                    super::calendar::DAYS_EN[day.weekday().num_days_from_monday() as usize]
                })
                .font(face(12.0, if *day == today { 500.0 } else { 400.0 }))
                .color(if *day == today { ink } else { c.text_faint }),
            ),
        );
    }
    let h2 = |words: &'static str| {
        text(words)
            .font(ui::display(15.0, 500.0))
            .color(c.text_base)
    };
    let chart = card(k)
        .w_full()
        .child(
            row()
                .w_full()
                .center_y()
                .child(h2(t("Last 7 days")))
                .child(el().grow(1.0))
                .child(
                    text(format!("{} {TARGET}", t("sessions, target")))
                        .font(face(12.0, 400.0))
                        .color(c.text_faint),
                ),
        )
        .child(el().h(18.0))
        .child(bars)
        .child(names);
    let mut by_task = card(k)
        .w_full()
        .gap(2.0)
        .child(el().pb(6.0).child(h2(t("Focus by task"))));
    if per_task.is_empty() {
        by_task = by_task.child(
            text(t(
                "No sessions yet. Finish one focus session to start tracking.",
            ))
            .font(face(12.0, 400.0))
            .color(c.text_faint),
        );
    }
    let task_peak = per_task.first().map_or(1, |(_, seconds)| (*seconds).max(1));
    for (task, seconds) in per_task {
        let name = match task {
            None => t("No task").to_owned(),
            Some(id) => s
                .store
                .task(id)
                .map_or_else(|| t("Deleted task").to_owned(), |task| task.title.clone()),
        };
        let share = seconds as f32 / task_peak as f32;
        let project = task
            .and_then(|id| s.store.task(id))
            .and_then(|task| task.project_id)
            .and_then(|id| s.store.projects.iter().find(|project| project.id == id));
        let free = ui::tone(if task.is_some() { 5 } else { 3 });
        let ink: Color =
            ui::solid(project.map_or(free, |project| ui::project_tone(project.id, &project.color)));
        let mark = if task.is_none() {
            ui::tile(&ui::TIMER, free, 20.0)
        } else {
            ui::task_tile(project, 20.0)
        };
        by_task = by_task.child(
            row()
                .key(format!("by-task-{}", task.unwrap_or(0)))
                .w_full()
                .h(36.0)
                .gap(12.0)
                .center_y()
                .child(mark)
                .child(
                    text(name)
                        .font(face(13.0, 500.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    row()
                        .w(160.0)
                        .h(4.0)
                        .radius(2.0)
                        .fill(c.layer_02)
                        .child(el().w(160.0 * share).h(4.0).radius(2.0).fill(ink)),
                )
                .child(
                    row().w(54.0).child(el().grow(1.0)).child(
                        text(duration(seconds))
                            .font(face(13.0, 400.0))
                            .color(c.text_muted),
                    ),
                ),
        );
    }
    let mut logged: Vec<_> = sessions
        .iter()
        .filter(|session| day_of(session.started_at) == Some(today))
        .collect();
    logged.sort_by_key(|session| session.started_at);
    let line = |at: String, name: String, end: El| {
        row()
            .w_full()
            .h(40.0)
            .gap(12.0)
            .center_y()
            .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
            .child(text(at).font(face(13.0, 400.0)).color(c.text_faint).w(40.0))
            .child(
                text(name)
                    .font(face(13.0, 400.0))
                    .color(c.text_base)
                    .truncate()
                    .grow(1.0)
                    .w(0.0),
            )
            .child(end)
    };
    let name = |task: Option<i64>| match task {
        None => t("No task").to_owned(),
        Some(id) => s
            .store
            .task(id)
            .map_or_else(|| t("Deleted task").to_owned(), |task| task.title.clone()),
    };
    let time = |at: i64| {
        chrono::DateTime::from_timestamp(at, 0)
            .map(|at| at.with_timezone(&Local).format("%H:%M").to_string())
            .unwrap_or_default()
    };
    let mut day = card(k)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(
            row()
                .w_full()
                .pb(8.0)
                .center_y()
                .child(h2(t("Today")))
                .child(el().grow(1.0))
                .child(
                    text(format!(
                        "{today_count} {} {TARGET} {}",
                        t("of"),
                        t("sessions")
                    ))
                    .font(face(13.0, 400.0))
                    .color(c.text_muted),
                ),
        );
    for session in &logged {
        day = day.child(line(
            time(session.started_at),
            name(session.task_id),
            text(duration(session.seconds))
                .font(face(13.0, 400.0))
                .color(c.text_muted),
        ));
    }
    if let Some((_, started)) = s.timer.running
        && !s.timer.on_break
    {
        day = day.child(line(
            time(started),
            name(s.timer.task),
            text(t("now")).font(face(13.0, 500.0)).color(ui::rgb(HOT)),
        ));
    } else if logged.is_empty() {
        day = day.child(
            text(t("Your first session today will show here."))
                .font(face(13.0, 400.0))
                .color(c.text_faint)
                .w_full()
                .wrap(),
        );
    }
    col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .gap(14.0)
        .child(stats)
        .child(chart)
        .child(by_task)
        .child(day)
}

pub fn focus(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    row()
        .key("page")
        .w_full()
        .h_full()
        .px(28.0)
        .py(22.0)
        .gap(16.0)
        .child(main_card(s, k, layer))
        .child(side(s, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A timer started `ago` seconds back with `from` seconds on the clock.
    fn started(from: i64, ago: u64) -> Timer {
        let mut timer = Timer {
            paused: Some(from),
            began: Some(1),
            ..Timer::default()
        };
        timer.start();
        let start = Instant::now() - std::time::Duration::from_secs(ago);
        timer.running = Some((start, 1));
        timer
    }

    #[test]
    fn a_pause_after_the_time_is_up_lets_the_session_end() {
        let mut timer = started(5, 60);
        timer.pause();
        assert!(timer.paused.is_none(), "one second was put back on the clock");
        assert!(timer.running.is_some());
    }

    #[test]
    fn a_pause_keeps_what_is_left() {
        let mut timer = started(60, 20);
        timer.pause();
        assert!(timer.running.is_none());
        assert!(matches!(timer.paused, Some(39 | 40)));
    }
}

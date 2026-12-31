//! How the Notch window behaves over other apps, as `notch.tsx` does it: the pill that steps
//! aside or tucks away, the panel that opens from it, and the style and size from Settings.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rune::Tx;

use super::notch_style::{
    ATTACK_FRAME_MS, ATTACK_FRAMES, DEFAULT_THEME, FLOAT_FRAME_MS, FRAME_MS, FRAMES, HEROES, Idle,
    PETS, THEMES, WeatherIcons,
};
use crate::App;

pub const PILL: (f32, f32) = (102.0, 36.0);
/// The open panel: the tab bar and three rows of content, with no empty strip under them.
pub const PANEL: (f32, f32) = (736.0, 178.0);
/// One more row of a list, and how many a longer one may add before it scrolls.
const ROW: f32 = 30.0;
const EXTRA_ROWS: usize = 2;
/// The panel for writing a note and for translating, which use all the height they get.
const ROOMY: f32 = 204.0;
/// The taller open panel an Ask conversation is read in.
pub const ASK_PANEL: (f32, f32) = (PANEL.0, 320.0);
const TUCKED_HEIGHT: f32 = 6.0;
/// The strip at the top edge of the screen that opens the panel.
const TOP_EDGE: f32 = 3.0;
/// The smallest and largest Notch size the Settings slider offers.
pub const ZOOM: (f32, f32) = (0.6, 1.6);
/// The card of a reminder: how wide it is, and how high with one and with two lines of words.
const CARD: (f32, f32, f32) = (540.0, 56.0, 74.0);
/// The line about a reminder under the open panel.
pub const STRIP: f32 = 48.0;
/// The gap a floating island keeps from the top edge.
const GAP: f32 = 8.0;
/// How far the bar's top corners curve out along the screen edge, collapsed and open.
const EAR: (f32, f32) = (9.0, 16.0);
/// The bar's bottom corners, collapsed and open.
const ROUND: (f32, f32) = (15.0, 26.0);
const MARGIN: f32 = 12.0;
/// Seconds the pill takes to grow for a bot.
const GROW: f32 = 0.28;
const TUCK_AFTER: Duration = Duration::from_millis(2500);
const OPEN_AFTER: Duration = Duration::from_millis(350);
const RESUME_TAB_FOR: Duration = Duration::from_secs(30);
const DODGE_CHECK: Duration = Duration::from_millis(150);
const DODGE_PAUSE: Duration = Duration::from_millis(120);
const APPROACH_CHECK: Duration = Duration::from_millis(16);
const OPEN_CHECK: Duration = Duration::from_millis(400);
const PINNED_CLICK_CHECK: Duration = Duration::from_millis(120);
/// How long a dodged pill waits when the pointer cannot be read.
const DODGE_BLIND: Duration = Duration::from_millis(1500);
/// Task counts stay in the pill this long, then leave it to the rest for `REST_TURN`.
const TASK_TURN: Duration = Duration::from_secs(5);
const REST_TURN: Duration = Duration::from_secs(30);

/// Which side of the pill rotation the wall clock is in, and how long until it flips:
/// tasks for `TASK_TURN`, then the rest for `REST_TURN`, repeating since the Unix epoch.
pub fn turn_phase() -> (bool, Duration) {
    let cycle = TASK_TURN + REST_TURN;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let cycle_secs = cycle.as_secs().max(1);
    let at = Duration::from_secs(now.as_secs() % cycle_secs)
        + Duration::from_nanos(u64::from(now.subsec_nanos()));
    if at < TASK_TURN {
        (false, TASK_TURN - at)
    } else {
        (true, cycle - at)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Bar,
    Island,
    Glass,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Behavior {
    Dodge,
    Hide,
    Always,
}

/// The Notch choices made in Settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    pub theme: usize,
    pub pet: usize,
    pub idle: Idle,
    pub idle_text: bool,
    pub weather_icons: WeatherIcons,
    pub style: Style,
    pub behavior: Behavior,
    pub zoom: f32,
    pub first_tab: usize,
    pub overdue: bool,
    pub focus: bool,
    pub agenda: bool,
    /// Vestra Bot's face while it thinks and when it is done.
    pub bot: bool,
    pub lyrics: bool,
    pub lyrics_lock: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self::read(|_| None)
    }
}

impl Prefs {
    pub(super) fn clock_hero(&self) -> Option<usize> {
        if self.idle == Idle::Animal && self.idle_text {
            self.pet.checked_sub(PETS.len())
        } else {
            None
        }
    }

    fn opening_tab(&self, timing: bool, media: Option<&crate::desk::Media>) -> usize {
        if timing {
            2 // Focus
        } else if media.is_some_and(|track| track.playing) {
            3 // Media, including the intro before the first lyric
        } else {
            self.first_tab
        }
    }

    pub fn read(setting: impl Fn(&str) -> Option<String>) -> Self {
        let on = |key: &str| setting(key).as_deref() != Some("false");
        let reminders = on("notch.task_reminders");
        Self {
            theme: setting("notch.theme")
                .and_then(|key| THEMES.iter().position(|entry| entry.0 == key))
                .unwrap_or(DEFAULT_THEME),
            pet: setting("notch.pet")
                .and_then(|key| PETS.iter().chain(&HEROES).position(|entry| entry.0 == key))
                .unwrap_or(0),
            idle_text: on("notch.idle_text"),
            weather_icons: match setting("notch.weather_icons").as_deref() {
                Some("mono") => WeatherIcons::Classic,
                Some("gray") => WeatherIcons::Grayscale,
                _ => WeatherIcons::Color,
            },
            idle: match setting("notch.idle").as_deref() {
                Some("clock") => Idle::Clock,
                Some("weather") => Idle::Weather,
                _ => Idle::Animal,
            },
            style: match setting("notch.style").as_deref() {
                Some("island") => Style::Island,
                Some("glass") => Style::Glass,
                _ => Style::Bar,
            },
            behavior: match setting("notch.behavior").as_deref() {
                Some("hide") => Behavior::Hide,
                Some("always") => Behavior::Always,
                _ => Behavior::Dodge,
            },
            zoom: setting("notch.size")
                .and_then(|size| size.parse::<f32>().ok())
                .filter(|size| size.is_finite())
                .map_or(1.0, |size| size.clamp(ZOOM.0, ZOOM.1)),
            first_tab: setting("notch.default_tab")
                .and_then(|tab| tab.parse().ok())
                .filter(|tab| *tab < super::notch::TABS.len())
                .unwrap_or(0),
            overdue: reminders && on("notch.pill_overdue"),
            focus: on("notch.pill_focus"),
            agenda: reminders && on("notch.pill_agenda"),
            bot: on("notch.pill_bot"),
            lyrics: on("notch.pill_lyrics"),
            lyrics_lock: setting("notch.media_lyrics_lock").as_deref() == Some("true"),
        }
    }

    pub fn gap(&self) -> f32 {
        if self.style == Style::Bar { 0.0 } else { GAP }
    }

    /// How far the bar's top corners curve out along the screen edge, on each side, while the
    /// Notch is `open` this much: 0 is the pill and 1 the panel.
    pub fn ear(&self, open: f32) -> f32 {
        if self.style == Style::Bar {
            EAR.0 + (EAR.1 - EAR.0) * open
        } else {
            0.0
        }
    }

    /// The radius of the bottom corners at the same point, and of every corner off the bar.
    pub fn round(&self, open: f32) -> f32 {
        let round = ROUND.0 + (ROUND.1 - ROUND.0) * open;
        // A floating island is a capsule while collapsed.
        if self.style == Style::Bar {
            round
        } else {
            round.max(PILL.1 / 2.0)
        }
    }
}

/// Extra height below the pill when a thinking status caption is shown (T01/T02).
pub const BOT_CAPTION_HEIGHT: f32 = 24.0;

/// What the pill says, most urgent first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pill {
    /// The card of a reminder or report, which stays until the user closes it; true when its
    /// words take two lines.
    Alert(bool),
    Level,
    Idle,
    Clock,
    Tasks {
        overdue: usize,
        today: usize,
    },
    Focus,
    /// Bots that think, are done or need the user, this many points wide, and whether a status caption hangs below.
    Bot(u16, bool),
    Lyric,
    /// The clock with the weather beside it.
    Sky,
    /// The same, with the hour rain is expected to start in place of the temperature.
    Rain(u8),
    /// The clock with how many of today's tasks are left.
    Left(usize),
}

/// What there is to say in the pill.
#[derive(Clone, Copy, Default)]
pub struct Told {
    /// Something waits to be closed; true when its words are long.
    pub alert: Option<bool>,
    pub level: bool,
    /// How wide the pill is with the bots there are to show.
    pub bot: Option<u16>,
    /// True when a thinking bot has a real status caption to show below the pill.
    pub bot_caption: bool,
    pub overdue: usize,
    pub today: usize,
    pub timing: bool,
    pub lyric: bool,
    pub sky: bool,
    /// The hour rain starts, when the forecast has it coming.
    pub rain: Option<u8>,
}

impl Pill {
    pub fn pick(prefs: &Prefs, told: Told) -> Self {
        if let Some(long) = told.alert {
            Pill::Alert(long)
        } else if told.level {
            Pill::Level
        } else if let Some(wide) = told.bot {
            Pill::Bot(wide, told.bot_caption)
        } else if prefs.overdue && told.overdue > 0 {
            Pill::Tasks {
                overdue: told.overdue,
                today: if prefs.agenda { told.today } else { 0 },
            }
        } else if prefs.focus && told.timing {
            Pill::Focus
        } else if prefs.agenda && told.today > 0 {
            Pill::Tasks {
                overdue: 0,
                today: told.today,
            }
        } else if prefs.lyrics && told.lyric {
            Pill::Lyric
        } else if told.sky && prefs.idle == Idle::Weather {
            told.rain
                .filter(|_| prefs.idle_text)
                .map_or(Pill::Sky, Pill::Rain)
        } else if prefs.idle != Idle::Animal {
            Pill::Clock
        } else {
            Pill::Idle
        }
    }

    /// Nothing but the clock to show, so the pill may tuck away.
    pub(super) fn idle(self) -> bool {
        matches!(
            self,
            Pill::Idle | Pill::Sky | Pill::Rain(_) | Pill::Clock | Pill::Left(_)
        )
    }

    /// Task counts give the pill back to the timer, the lyric or the clock in turns.
    fn takes_turns(self) -> bool {
        matches!(self, Pill::Tasks { .. })
    }

    pub(super) fn width(self, prefs: &Prefs) -> f32 {
        if self.idle() && !prefs.idle_text {
            return 56.0;
        }
        match self {
            Pill::Alert(_) => CARD.0,
            Pill::Idle => PILL.0,
            Pill::Clock => 76.0,
            Pill::Sky => 128.0,
            Pill::Rain(_) => 184.0,
            Pill::Left(_) if prefs.idle == Idle::Animal => 156.0,
            Pill::Left(_) => 124.0,
            Pill::Tasks { .. } => 262.0,
            Pill::Level => 230.0,
            Pill::Focus => 248.0,
            Pill::Bot(wide, _) => f32::from(wide),
            Pill::Lyric => 312.0,
        }
    }

    pub(super) fn height(self) -> f32 {
        match self {
            Pill::Alert(false) => CARD.1,
            Pill::Alert(true) => CARD.2,
            _ => PILL.1,
        }
    }

    /// Extra window height below the pill for the thinking status caption (T01/T02).
    pub(super) fn caption_height(self) -> f32 {
        match self {
            Pill::Bot(_, true) => BOT_CAPTION_HEIGHT,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Pill,
    /// Hidden as a thin line while there is nothing to show.
    Tucked,
    /// Out of the pointer's way, so the click reaches the app underneath.
    Dodged,
    Open,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// The pointer came over the window, this far below the top of the screen when known.
    Entered(Option<f32>),
    Open,
    Summon,
    Left,
    /// The thin line was clicked.
    Handle,
    /// The user clicked the desktop outside the pinned Ask chat.
    OutsideClick,
    /// The pointer as read from the screen: over the pill's place, and over the open panel.
    Pointer {
        near_pill: bool,
        on_panel: bool,
        /// At the very top of the screen, over the pill's place.
        at_edge: bool,
        /// Distance below the top of this display while over the pill.
        pill_depth: Option<f32>,
    },
    Blind,
    Tick,
}

/// The window's mode and how long it has held, the one thing `step` changes.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    pub mode: Mode,
    pub prefs: Prefs,
    /// Logical display width, independent of the user's requested zoom.
    pub display_width: f32,
    transition: Option<Expansion>,
    /// The width a pill grows from when a bot comes into it, and when that began.
    growth: Option<(f32, Instant)>,
    pill_width: f32,
    summoned: bool,
    hovered: bool,
    /// Closest approach to the top edge and when the pointer reached it.
    approach: Option<(f32, Instant)>,
    since: Instant,
    checked: Instant,
    size: (f32, f32),
    /// The open panel's current height, which follows what the tab shows.
    panel_height: f32,
    /// The Ask chat waits for an outside click instead of following the pointer closed.
    pinned: bool,
    /// The card of a reminder shows, until the user closes it, or a bot just stopped thinking.
    /// The pill keeps its place.
    ringing: bool,
    /// The taller height a just-shrunk panel came from, while the pointer is still below the
    /// smaller panel because it clicked a tab in the bottom rail.
    shrunk_from: Option<f32>,
    /// The visible part of the window, the only part that takes the pointer on Windows.
    shape: (f32, f32),
    /// The shape changed in a handler: the next poll draws it before the clip shrinks to it.
    redraw: bool,
    /// The pointer's last enter or leave, applied by the next poll (`tick`), which draws it.
    hover: Option<Event>,
    /// The task counts are giving the pill to the rest in this side of the wall-clock turn.
    resting: bool,
    /// The prefs generation this window last read — each window tracks its own, so every
    /// monitor's Notch rereads the settings instead of one window swallowing the news.
    prefs_version: u64,
    restore_version: u64,
    minimized: bool,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            mode: Mode::Pill,
            prefs: Prefs::default(),
            display_width: f32::INFINITY,
            transition: None,
            growth: None,
            pill_width: 0.0,
            summoned: false,
            hovered: false,
            approach: None,
            since: Instant::now(),
            checked: Instant::now(),
            size: (0.0, 0.0),
            panel_height: PANEL.1,
            pinned: false,
            ringing: false,
            shrunk_from: None,
            shape: (0.0, 0.0),
            redraw: false,
            hover: None,
            resting: false,
            prefs_version: 0,
            restore_version: 0,
            minimized: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Expansion {
    start: Instant,
    from: f32,
    progress: f32,
}

impl Shell {
    fn restore(&mut self) {
        self.minimized = false;
        self.mode = Mode::Pill;
        self.transition = None;
        self.hover = None;
        self.hovered = false;
        self.summoned = false;
        self.approach = None;
        self.since = Instant::now();
        self.size = (0.0, 0.0);
        self.panel_height = PANEL.1;
        self.pinned = false;
        self.shrunk_from = None;
        self.shape = (0.0, 0.0);
        self.redraw = true;
    }

    pub fn zoom(&self) -> f32 {
        self.prefs
            .zoom
            .min((self.display_width - 16.0).max(1.0) / (PANEL.0 + 2.0 * self.prefs.ear(1.0)))
    }

    pub fn panel_height(&self) -> f32 {
        self.panel_height
    }

    /// The bottom of the area that still counts as hovering after the panel shrank under a
    /// rail click. Once the pointer enters the smaller panel or leaves the taller area, the
    /// ordinary bounds take over again.
    pub fn open_bottom(&self, panel_bottom: f32) -> f32 {
        self.shrunk_from.map_or(panel_bottom, |height| {
            panel_bottom.max((height + self.prefs.gap()) * self.zoom())
        })
    }

    pub fn clear_shrink_grace(&mut self) {
        self.shrunk_from = None;
    }

    /// Width leads height on the way out. Closing retraces the same path.
    pub fn expansion(&self) -> f32 {
        match self.transition {
            Some(change) => change.progress,
            None if self.open() => 1.0,
            None => 0.0,
        }
    }

    fn progress(&self, change: Expansion) -> f32 {
        let duration = if self.open() { 0.28 } else { 0.20 };
        let elapsed = change.start.elapsed().as_secs_f32() / duration;
        if self.open() {
            (change.from + elapsed).min(1.0)
        } else {
            (change.from - elapsed).max(0.0)
        }
    }

    /// How far a pill that grows for a bot has come: 1 at its full width.
    fn grown(&self) -> f32 {
        self.growth.map_or(1.0, |(_, at)| (at.elapsed().as_secs_f32() / GROW).min(1.0))
    }

    /// How much of the pill's words shows while it grows.
    pub fn settled(&self) -> f32 {
        ((self.grown() - 0.46) / 0.54).clamp(0.0, 1.0)
    }

    /// Notes how wide the pill is now. Only a bot makes it grow in steps, and only while the
    /// pill is what shows: everything else changes at once, as it always has.
    fn measure(&mut self, pill: Pill, still: bool) {
        let width = pill.width(&self.prefs);
        let from = std::mem::replace(&mut self.pill_width, width);
        if width == from {
            return;
        }
        let grows = matches!(pill, Pill::Bot(..)) && from > 0.0 && width > from;
        let rests = self.mode == Mode::Pill && self.transition.is_none() && !self.minimized;
        self.growth = (grows && rests && !still).then(|| (from, Instant::now()));
    }

    pub fn visible_size(&self, pill: Pill) -> (f32, f32) {
        let t = self.expansion();
        let full = pill.width(&self.prefs);
        let left = (1.0 - self.grown()).powi(3);
        let full = self.growth.map_or(full, |(from, _)| full - (full - from) * left);
        let width = PANEL.0 - (PANEL.0 - full) * (1.0 - t).powi(3);
        let h = ((t - 0.16) / 0.84).clamp(0.0, 1.0);
        let height = pill.height() + (self.panel_height - pill.height()) * h * h * (3.0 - 2.0 * h);
        (width, height)
    }

    fn animate(&mut self, tx: &mut Tx) -> bool {
        let Some(change) = self.transition else {
            return false;
        };
        let t = self.progress(change);
        if (self.open() && t >= 1.0) || (!self.open() && t <= 0.0) {
            self.transition = None;
        } else {
            self.transition = Some(Expansion {
                progress: t,
                ..change
            });
            tx.wake_after(Duration::from_millis(16));
        }
        true
    }

    pub fn open(&self) -> bool {
        self.mode == Mode::Open
    }

    fn tab_on_open(
        &self,
        timing: bool,
        media: Option<&crate::desk::Media>,
        shared: Option<(usize, Instant)>,
    ) -> usize {
        if let Some((tab, _)) = shared.filter(|(_, left)| left.elapsed() < RESUME_TAB_FOR) {
            return tab;
        }
        self.prefs.opening_tab(timing, media)
    }

    fn turn(&mut self, mode: Mode) {
        if self.mode != mode {
            self.approach = None;
            self.summoned = false;
            self.mode = mode;
            self.since = Instant::now();
        }
    }

    fn approach_edge(&mut self, depth: f32) {
        if depth <= TOP_EDGE {
            self.hovered = true;
            self.turn(Mode::Open);
        } else if self.approach.is_none_or(|(last, _)| depth < last) {
            self.approach = Some((depth, Instant::now()));
        }
    }

    /// Moves between modes; `idle` says the pill has nothing but the clock to show.
    pub fn step(&mut self, event: Event, idle: bool) {
        let behavior = self.prefs.behavior;
        // The pointer comes for the buttons of the card, so it neither moves the card aside
        // nor opens the panel over it.
        if self.ringing && !self.open() && !matches!(event, Event::Open | Event::Summon) {
            self.approach = None;
            self.hovered = false;
            return self.turn(Mode::Pill);
        }
        match event {
            Event::Entered(depth) => {
                self.summoned = false;
                self.hovered = true;
                if behavior != Behavior::Dodge {
                    self.since = Instant::now();
                }
                match (behavior, self.mode) {
                    (_, Mode::Open) => {}
                    // Where the screen tells the pointer's place, only the top edge opens.
                    (Behavior::Dodge, Mode::Dodged) => {
                        if depth.is_none_or(|depth| depth <= TOP_EDGE) {
                            self.turn(Mode::Open);
                        }
                    }
                    (Behavior::Dodge, _) => self.approach_edge(depth.unwrap_or(f32::INFINITY)),
                    (_, Mode::Tucked) => self.turn(Mode::Pill),
                    _ => self.turn(Mode::Open),
                }
            }
            Event::Open => self.turn(Mode::Open),
            Event::Summon => {
                self.turn(Mode::Open);
                self.summoned = true;
            }
            Event::Left if self.summoned || self.pinned => {}
            Event::Left => {
                self.approach = None;
                self.hovered = false;
                if self.mode == Mode::Open {
                    self.turn(Mode::Pill);
                }
                self.since = Instant::now();
            }
            Event::Handle | Event::OutsideClick => self.turn(Mode::Pill),
            Event::Pointer {
                near_pill,
                on_panel,
                at_edge,
                pill_depth,
            } => match (self.mode, behavior) {
                (Mode::Dodged, _) if at_edge => {
                    self.hovered = true;
                    self.turn(Mode::Open);
                }
                (Mode::Dodged, _) if !near_pill => self.turn(Mode::Pill),
                (Mode::Open, _) if on_panel => self.summoned = false,
                (Mode::Open, _) if self.pinned => {}
                (Mode::Open, _) if !self.summoned => {
                    self.hovered = false;
                    self.turn(Mode::Pill);
                }
                // A window that changed size under a still pointer hears no enter: the
                // screen's word for where the pointer is stands in for it.
                (Mode::Pill, Behavior::Dodge) if at_edge => {
                    self.hovered = true;
                    self.turn(Mode::Open);
                }
                (Mode::Pill, Behavior::Dodge) => match pill_depth {
                    Some(depth) => self.approach_edge(depth),
                    None => self.approach = None,
                },
                (Mode::Pill, Behavior::Always) if pill_depth.is_some() => {
                    self.hovered = true;
                    self.turn(Mode::Open);
                }
                (Mode::Pill | Mode::Tucked, Behavior::Hide)
                    if pill_depth.is_some() != self.hovered =>
                {
                    self.hovered = pill_depth.is_some();
                    self.since = Instant::now();
                    if self.hovered {
                        self.turn(Mode::Pill);
                    }
                }
                _ => {}
            },
            Event::Blind => {
                if self.mode == Mode::Dodged && self.since.elapsed() >= DODGE_BLIND {
                    self.turn(Mode::Pill);
                }
            }
            Event::Tick => {}
        }
        if behavior != Behavior::Dodge || self.minimized || self.mode != Mode::Pill {
            self.approach = None;
        } else if !matches!(event, Event::Entered(_))
            && self
                .approach
                .is_some_and(|(_, at)| at.elapsed() >= DODGE_PAUSE)
        {
            self.turn(Mode::Dodged);
        }
        if behavior != Behavior::Dodge && self.mode == Mode::Dodged {
            self.turn(Mode::Pill);
        }
        let may_tuck = behavior == Behavior::Hide && idle && !self.hovered;
        match self.mode {
            Mode::Tucked if !may_tuck && !self.hovered => self.turn(Mode::Pill),
            Mode::Pill if may_tuck && self.since.elapsed() >= TUCK_AFTER => self.turn(Mode::Tucked),
            // A pointer that stays on the pill after it came back opens the panel.
            Mode::Pill
                if behavior == Behavior::Hide
                    && self.hovered
                    && self.since.elapsed() >= OPEN_AFTER =>
            {
                self.turn(Mode::Open);
            }
            _ => {}
        }
    }

    /// The window's size in screen points for this mode.
    /// The window's own size. On Windows it stays the open panel's size and only the visible
    /// shape takes the pointer, so changing mode never resizes the window under the pointer.
    pub fn frame(&self, pill: Pill) -> (f32, f32) {
        if cfg!(windows) || self.transition.is_some() {
            let zoom = self.zoom();
            let height = if cfg!(windows) {
                ASK_PANEL.1
            } else {
                self.panel_height
            };
            let width = PANEL.0 + 2.0 * self.prefs.ear(1.0);
            (width * zoom, (height + self.prefs.gap()) * zoom)
        } else {
            self.window(pill)
        }
    }

    pub fn window(&self, pill: Pill) -> (f32, f32) {
        let (zoom, gap) = (self.zoom(), self.prefs.gap());
        let ears = |open| 2.0 * self.prefs.ear(open);
        match self.mode {
            Mode::Open => (
                (PANEL.0 + ears(1.0)) * zoom,
                (self.panel_height + gap) * zoom,
            ),
            Mode::Dodged => (PILL.0 * zoom, TOP_EDGE),
            Mode::Tucked => (PILL.0 * zoom, TUCKED_HEIGHT),
            Mode::Pill => (
                (pill.width(&self.prefs) + ears(0.0)) * zoom,
                (pill.height() + pill.caption_height() + gap) * zoom,
            ),
        }
    }

    /// When the window next needs a look without any input.
    fn wake(&self, idle: bool) -> Option<Duration> {
        match self.mode {
            Mode::Pill if self.approach.is_some() => Some(APPROACH_CHECK),
            Mode::Dodged => Some(DODGE_CHECK),
            Mode::Open if self.pinned => Some(PINNED_CLICK_CHECK),
            Mode::Open => Some(OPEN_CHECK),
            // Windows tells where the pointer is, so the pill looks for it itself.
            Mode::Pill | Mode::Tucked if cfg!(windows) => Some(DODGE_CHECK),
            Mode::Pill if self.prefs.behavior == Behavior::Hide && (idle || self.hovered) => {
                Some(Duration::from_millis(120))
            }
            _ => None,
        }
    }
}

/// Starts at 1 so every window's first tick reads the saved prefs (each window's own
/// `prefs_version` starts at 0). Bumped on every save — never consumed, so a save or the
/// first read reaches the Notch on every monitor, not only the first window to tick.
static PREFS_VERSION: AtomicU64 = AtomicU64::new(1);
static RESTORE_VERSION: AtomicU64 = AtomicU64::new(0);

/// The latest pointer close is shared by the Notch on every monitor.
static POINTER_CLOSE: Mutex<Option<(usize, Instant)>> = Mutex::new(None);

fn remember_pointer_close(tab: usize) {
    if let Ok(mut close) = POINTER_CLOSE.lock() {
        *close = Some((tab, Instant::now()));
    }
}

fn forget_pointer_close() {
    if let Ok(mut close) = POINTER_CLOSE.lock() {
        *close = None;
    }
}

fn take_pointer_close() -> Option<(usize, Instant)> {
    POINTER_CLOSE.lock().ok().and_then(|mut close| close.take())
}

fn record_pointer_close(event: Event, tab: usize) {
    if matches!(
        event,
        Event::Left | Event::OutsideClick | Event::Pointer { .. }
    ) {
        remember_pointer_close(tab);
    } else {
        forget_pointer_close();
    }
}

pub fn notch_restored() {
    RESTORE_VERSION.fetch_add(1, Ordering::Relaxed);
}

/// Says the Notch settings were saved, so the Notch windows reread them at once.
pub fn prefs_saved() {
    PREFS_VERSION.fetch_add(1, Ordering::Relaxed);
    super::focus::wake_windows();
}

#[cfg(windows)]
fn screen_pointer() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: `point` is a valid POINT for the call to fill.
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

#[cfg(not(windows))]
fn screen_pointer() -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
fn primary_click() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    // The low bit reports a press since this process last asked. Reading it every
    // open-panel poll also consumes clicks inside the Notch, so a later move outside
    // cannot mistake an old inside click for the close request.
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) & 1 != 0 }
}

#[cfg(not(windows))]
fn primary_click() -> bool {
    false
}

/// The pointer in this monitor's points, from this Notch window's top centre.
fn pointer(s: &App) -> Option<(f32, f32)> {
    let (center, top, scale) = s.island.anchor?;
    let (x, y) = screen_pointer()?;
    Some((
        (f64::from(x - center) / scale) as f32,
        (f64::from(y - top) / scale) as f32,
    ))
}

fn told(s: &App) -> Told {
    let prefs = &s.island.shell.prefs;
    let (overdue, today) = if prefs.overdue || prefs.agenda {
        super::notch::due_counts(s)
    } else {
        (0, 0)
    };
    let desk = &s.island.desk;
    Told {
        alert: s.island.card.alert().map(super::notch_alert::Alert::long),
        level: desk.level.is_some(),
        bot: super::notch_bot::width(s),
        bot_caption: super::notch_bot::status_caption(s).is_some(),
        overdue,
        today,
        timing: s.timer.running.is_some(),
        lyric: desk.media.as_ref().is_some_and(|media| media.playing) && desk.lyric().is_some(),
        sky: matches!(desk.sky, crate::desk::Sky::Known(_)),
        rain: match &desk.sky {
            crate::desk::Sky::Known(weather) => super::notch_desk::rain_start(weather),
            _ => None,
        },
    }
}

fn pill_of(s: &App) -> Pill {
    let prefs = &s.island.shell.prefs;
    let told = told(s);
    let live = Pill::pick(prefs, told);
    if live.takes_turns() && s.island.shell.resting {
        let rest = Pill::pick(
            prefs,
            Told {
                overdue: 0,
                today: 0,
                ..told
            },
        );
        return if matches!(rest, Pill::Idle | Pill::Clock) && prefs.idle_text {
            // Only what the settings let the pill count.
            let late = if prefs.overdue { told.overdue } else { 0 };
            Pill::Left(late + if prefs.agenda { told.today } else { 0 })
        } else {
            rest
        };
    }
    live
}

pub fn pill(s: &App) -> Pill {
    pill_of(s)
}

/// Logs each shape the Notch view builds, once per change, for the Windows CI shots.
pub fn trace_view(mode: Mode, shape: (f32, f32)) {
    static LAST: Mutex<Option<(Mode, (f32, f32))>> = Mutex::new(None);
    if std::env::var_os("VESTRA_NOTCH_LOG").is_none() {
        return;
    }
    if let Ok(mut last) = LAST.lock()
        && *last != Some((mode, shape))
    {
        *last = Some((mode, shape));
        eprintln!("notch view: {mode:?} {shape:?}");
    }
}

fn trace(s: &App, what: &str) {
    if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
        eprintln!(
            "notch {what}: {:?} {:?} pointer {:?} {:?}",
            s.island.shell.mode,
            s.island.shell.window(pill_of(s)),
            pointer(s),
            s.island.shell.prefs.behavior
        );
    }
}

/// True only for the Ask chat itself: Translate keeps the ordinary hover-close behavior.
fn ask_chat_open(s: &App) -> bool {
    s.island.shell.open()
        && s.island.detail.is_none()
        && s.island.tab == super::notch::TABS.len() - 1
        && !s.island.ask_translate
}

/// The Media tab with its lock on: lyrics alone, no tab bar, open until it is unlocked.
pub(super) fn lyrics_locked(s: &App) -> bool {
    let prefs = &s.island.shell.prefs;
    s.island.shell.open()
        && s.island.detail.is_none()
        && s.island.tab == super::notch::MEDIA_TAB
        && s.island.desk.media.is_some()
        && prefs.lyrics_lock
}

fn apply(s: &mut App, event: Event, tx: &mut Tx, what: &str) {
    let pill = pill_of(s);
    let before = s.island.shell.mode;
    let from = s.island.shell.expansion();
    s.island.shell.pinned = ask_chat_open(s) || lyrics_locked(s);
    s.island.shell.ringing = s.island.card.alert().is_some() || super::notch_bot::fresh(s);
    s.island.shell.step(event, pill.idle());
    if before != s.island.shell.mode {
        let shell = &mut s.island.shell;
        let animate = !s.island.reduced_motion.get()
            && !shell.minimized
            && (shell.open() || (before == Mode::Open && shell.mode == Mode::Pill));
        shell.transition = animate.then(|| Expansion {
            start: Instant::now(),
            from,
            progress: from,
        });
        if animate {
            tx.wake_after(Duration::from_millis(16));
        }
        #[cfg(windows)]
        if before == Mode::Open && !s.island.shell.minimized {
            crate::corners::release_notch_focus(&s.island.key);
        }
        if before == Mode::Open {
            super::notch_tray::leave(s);
            record_pointer_close(event, s.island.tab);
        }
        if s.island.shell.open() {
            s.island.detail = None;
            s.island.city_edit = false;
            s.open = None;
            let shared = take_pointer_close();
            s.island.tab = s.island.shell.tab_on_open(
                s.timer.running.is_some(),
                s.island.desk.media.as_ref(),
                shared,
            );
            s.store.reload();
        }
        trace(s, what);
    }
    fit(s, tx);
}

pub(super) fn open_drop(s: &mut App, tx: &mut Tx) {
    s.island.shell.hover = None;
    if !s.island.shell.open() {
        apply(s, Event::Open, tx, "drop");
    }
}

pub fn entered(s: &mut App, tx: &mut Tx) {
    let depth = pointer(s).map(|(_, y)| y);
    queue(s, Event::Entered(depth), tx);
}

#[cfg(not(windows))]
pub fn moved(s: &mut App, point: rune::PointerEvent, tx: &mut Tx) {
    queue(s, Event::Entered(Some(point.window_y)), tx);
}

/// On Windows a mode changed inside a hover handler is not drawn until the pointer moves
/// again, while one changed in `poll` is: hand the hover to the next poll.
fn queue(s: &mut App, event: Event, tx: &mut Tx) {
    s.island.shell.hover = Some(event);
    tx.request_poll();
    tx.wake_after(Duration::ZERO);
}

pub fn left(s: &mut App, tx: &mut Tx) {
    if s.island.tray.hovering {
        return;
    }
    // Click-through can report a leave under a stationary cursor. The next screen sample
    // cancels the pending dodge if the pointer has actually moved away.
    if cfg!(windows) && s.island.shell.approach.is_some() && pointer(s).is_some() {
        return;
    }
    // Resizing the window under a still pointer reports a leave: the screen says where it is.
    let panel = s.island.shell.window(Pill::Idle);
    let bottom = s.island.shell.open_bottom(panel.1);
    let inside = pointer(s).is_some_and(|(x, y)| x.abs() <= panel.0 / 2.0 && y <= bottom);
    if s.island.shell.open() && inside {
        return;
    }
    queue(s, Event::Left, tx);
}

pub fn handle(s: &mut App, tx: &mut Tx) {
    apply(s, Event::Handle, tx, "handle");
}

/// A deliberate click on the pill itself: opens the panel, or closes it when open. Hover
/// alone has always opened it only tentatively; the click is the user's explicit ask.
pub fn toggle_panel(s: &mut App, tx: &mut Tx) {
    if s.island.shell.open() {
        apply(s, Event::Handle, tx, "toggle");
    } else {
        apply(s, Event::Open, tx, "toggle");
    }
}

/// The row of tabs at the top of the panel, which locked lyrics do without.
pub const RAIL: f32 = 44.0;

/// What the open panel shows, as far as its height goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fill {
    /// An Ask conversation, by how many lines its answers take and how many there are.
    Chat(usize, usize),
    /// Locked lyrics, which have no tab bar above them.
    Lyrics,
    /// A list of this many rows under one line of header.
    Rows(usize),
    /// The search box with this many results under it.
    Hits(usize),
    Roomy,
    Brief,
    Base,
}

fn next_panel_height(open: bool, fill: Fill) -> f32 {
    match fill {
        _ if !open => PANEL.1,
        Fill::Chat(lines, answers) => {
            (188.0 + 20.0 * lines as f32 + 24.0 * answers.max(1) as f32).min(ASK_PANEL.1)
        }
        Fill::Lyrics => PANEL.1 - RAIL,
        Fill::Rows(count) => PANEL.1 + ROW * count.saturating_sub(3).min(EXTRA_ROWS) as f32,
        Fill::Hits(0) => RAIL + 56.0,
        Fill::Hits(count) => RAIL + 61.0 + 28.0 * count.min(5) as f32,
        Fill::Roomy => ROOMY,
        Fill::Brief => ASK_PANEL.1,
        Fill::Base => PANEL.1,
    }
}

fn fill_of(s: &App, lyrics: bool) -> Fill {
    use super::notch::Detail;
    match s.island.detail {
        Some(Detail::Search) => return Fill::Hits(super::notch::search_hits(s).len()),
        Some(Detail::Tasks) => return Fill::Rows(super::notch::pickable(s).count() + 1),
        Some(Detail::MorningBrief | Detail::Workflow | Detail::WhatsAppApproval(..) | Detail::PhoneCaptureApproval(..)) => return Fill::Brief,
        Some(Detail::CaptureProject) => {
            let open = s.store.projects.iter().filter(|p| p.status != "archived");
            return Fill::Rows(open.count() + 1);
        }
        Some(_) => return Fill::Base,
        None => {}
    }
    match s.island.tab {
        0 => {
            let (late, today) = super::notch::due_counts(s);
            let update = usize::from(super::update_notice::news(s).is_some());
            Fill::Rows(late + today + super::notch::today_reminders(s).len() + update)
        }
        1 if s.island.kind == 1 => Fill::Roomy,
        _ if lyrics => Fill::Lyrics,
        tab if tab == super::notch::TABS.len() - 1 => {
            if s.island.ask_translate {
                Fill::Roomy
            } else if super::notch_ask::tall(s) {
                let turns = &s.island.ask_turns;
                // About 100 letters fit a line; a wrong guess only means a little scrolling.
                let told = turns
                    .iter()
                    .flat_map(|(_, said)| said.lines())
                    .map(|line| 1 + line.chars().count() / 100)
                    .sum::<usize>();
                // The question on its way and the answer it is getting.
                let waiting = usize::from(s.island.ask_busy);
                Fill::Chat((told + 2 * waiting).max(1), turns.len() + waiting)
            } else {
                Fill::Base
            }
        }
        _ => Fill::Base,
    }
}

/// Follows the active tab's height. A shrink remembers the taller height as a hover boundary,
/// because the pointer that was low in the taller panel is suddenly below the smaller one.
pub fn sync_panel_height(s: &mut App) -> bool {
    // A closing panel folds from the height it had.
    if !s.island.shell.open() && s.island.shell.transition.is_some() {
        s.island.shell.shrunk_from = None;
        return false;
    }
    let lyrics = lyrics_locked(s);
    let workflow_review=s.island.detail==Some(super::notch::Detail::Workflow)
        && matches!(s.island.card.alert().map(|alert|alert.what),Some(super::notch_alert::What::WorkflowProgress(_)|super::notch_alert::What::WorkflowReview(..)|super::notch_alert::What::WorkflowNotice(_)));
    s.island.shell.pinned = ask_chat_open(s) || lyrics || workflow_review;
    let mut next = next_panel_height(s.island.shell.open(), fill_of(s, lyrics));
    if s.island.shell.open() && super::notch_alert::panel_alert(s).is_some() {
        // The window is as high as the tallest panel, so the page gives way in that one.
        next = (next + STRIP).min(ASK_PANEL.1);
    }
    let shell = &mut s.island.shell;
    let previous = shell.panel_height;
    if next < previous && shell.open() {
        shell.shrunk_from = Some(previous);
    } else if next != previous || !shell.open() {
        shell.shrunk_from = None;
    }
    std::mem::replace(&mut shell.panel_height, next) != next
}

/// Resizes the window when the size setting changed, and shows the shape of the current mode.
pub fn fit(s: &mut App, tx: &mut Tx) {
    // Hidden windows must not resize while invisible. Unhide forces one fit so Linux's
    // zero-size fallback and any settings changed while hidden settle before the next frame.
    if s.island.shell.minimized {
        return;
    }
    sync_panel_height(s);
    let pill = pill_of(s);
    let still = s.island.reduced_motion.get();
    s.island.shell.measure(pill, still);
    let frame = s.island.shell.frame(pill);
    let shell = &s.island.shell;
    let before = shell.shape;
    let shape = if shell.transition.is_some() {
        let (w, h) = shell.visible_size(pill);
        (
            (w + 2.0 * shell.prefs.ear(shell.expansion())) * shell.zoom(),
            (h + shell.prefs.gap()) * shell.zoom(),
        )
    } else {
        shell.window(pill)
    };
    if frame != s.island.shell.size {
        s.island.shell.size = frame;
        tx.resize_window_instant(frame);
        // Look again once the window has its new size, to hang it back on the middle.
        tx.wake_after(Duration::from_millis(60));
    }
    s.island.shell.shape = shape;
    if s.island.shell.transition.is_some() {
        clip(s);
        return;
    }
    if shape != before {
        // Nothing resizes the window any more, so ask for the frame that draws the new shape.
        s.island.shell.redraw = true;
        tx.wake_after(Duration::ZERO);
    }
    // Grow the clip at once; shrink it only once the smaller shape is drawn (`tick`).
    if shape.0 >= before.0 && shape.1 >= before.1 {
        clip(s);
    }
}

fn clip(s: &App) {
    let shell = &s.island.shell;
    // Let clicks reach the app underneath even while Step aside keeps the pill visible.
    let hit_area = if shell.approach.is_some() {
        (shell.shape.0, TOP_EDGE)
    } else {
        shell.shape
    };
    crate::corners::clip_notch(
        &s.island.key,
        shell.size,
        hit_area,
        shell.prefs.style == Style::Glass,
    );
}

/// The Notch's turn in `poll`: rereads saved settings, follows the pointer; true on a change.
pub fn tick(s: &mut App, tx: &mut Tx) -> bool {
    let before = (s.island.shell.mode, s.island.shell.prefs);
    let version = PREFS_VERSION.load(Ordering::Relaxed);
    if version != s.island.shell.prefs_version {
        s.island.shell.prefs_version = version;
        s.island.shell.prefs = Prefs::read(|key| s.store.setting(key));
    }
    // The top bar's Notch button hides every Notch window. Windows/macOS use native
    // concealment so no frame pixels remain; Linux keeps the zero-size fallback alongside
    // Rune's regular hide.
    let hidden = s.store.setting("notch.hidden").as_deref() == Some("true");
    let restore = RESTORE_VERSION.load(Ordering::Relaxed);
    let requested = restore != s.island.shell.restore_version;
    s.island.shell.restore_version = restore;
    if hidden && !s.island.shell.minimized {
        s.island.shell.minimized = true;
        super::notch_tray::leave(s);
        s.island.detail = None;
        let concealed = crate::corners::hide_notch(&s.island.key);
        if !concealed && cfg!(target_os = "linux") {
            tx.resize_window_instant((0.0, 0.0));
        }
    } else if !hidden && (requested || s.island.shell.minimized) {
        let displays = rune::displays();
        if let Some(display) = crate::notch_display(&displays, &s.island.key) {
            crate::place_notch(s, display);
        } else if !displays.is_empty() {
            // The remaining displays have been renumbered after a disconnect.
            tx.close_window();
            return true;
        }
        if !requested {
            crate::corners::show_notch(&s.island.key);
        }
        s.island.shell.restore();
        tx.wake_after(Duration::ZERO);
    }
    // Ctrl+Alt+Space summons the Ask tab from anywhere. Only the primary Notch answers;
    // a hidden window unhides first — the open waits one tick for it — and the others
    // just note the serial so they do not all pop open at once.
    let summon = crate::hotkey::summoned();
    if summon != s.island.summon_seen {
        s.island.summon_seen = summon;
        if summon > 0 && s.island.key == "notch" {
            s.island.summon_open = true;
            if s.store.setting("notch.hidden").as_deref() == Some("true") {
                s.store.write(|connection| {
                    vestra_core::write_setting(connection, "notch.hidden", "false")
                });
            }
        }
    }
    if s.island.summon_open && !s.island.shell.minimized {
        s.island.summon_open = false;
        s.island.shell.hover = None;
        apply(s, Event::Summon, tx, "summon");
        s.island.detail = None;
        s.island.tab = 5;
        s.island.ask_translate = false;
        s.open = None;
        s.island.shell.redraw = true;
        tx.focus_window(&s.island.key);
        crate::corners::restore_window(&s.island.key);
        tx.focus("notch-ask-input", false);
    }
    let card_changed = super::notch_alert::tick(s, tx);
    let bots_changed = super::notch_bot::tick(s, tx);
    let desk = crate::desk::read();
    let desk_changed = desk != s.island.desk;
    if desk_changed {
        s.island.desk = desk;
    }
    match s.island.shell.hover.take() {
        Some(event @ Event::Entered(_)) => apply(s, event, tx, "entered"),
        Some(event) => apply(s, event, tx, "left"),
        None => {}
    }
    let redraw = std::mem::take(&mut s.island.shell.redraw);
    let mut changed = redraw || desk_changed || card_changed || bots_changed;
    if let Some((center, top, _)) = s.island.anchor {
        crate::corners::hang_notch(&s.island.key, center, top);
    }
    if redraw {
        crate::corners::repaint_notch(&s.island.key);
        tx.wake_after(Duration::from_millis(40));
    } else {
        clip(s);
    }
    crate::desk::start(super::focus::wake_windows);
    crate::desk::set_city(&s.store.setting(super::notch::CITY).unwrap_or_default());
    let shell = &s.island.shell;
    if !shell.minimized
        && let Some(level) = s.island.desk.level
    {
        tx.wake_after(level.remaining().unwrap_or_default());
        if level.sliding() && !s.island.reduced_motion.get() {
            tx.wake_after(Duration::from_millis(16));
        }
        changed = true;
    }
    if shell.growth.is_some() {
        if shell.grown() < 1.0 {
            tx.wake_after(Duration::from_millis(16));
        } else {
            s.island.shell.growth = None;
        }
        changed = true;
    }
    let shell = &s.island.shell;
    let show_lyrics = match shell.mode {
        Mode::Open => s.island.tab == 3 && s.island.detail.is_none(),
        Mode::Pill | Mode::Tucked => shell.prefs.lyrics,
        Mode::Dodged => false,
    };
    if show_lyrics && !shell.minimized {
        let (reached, wait) = s.island.desk.lyric_timing();
        changed |= reached != s.island.lyric_cues;
        s.island.lyric_cues = reached;
        if let Some(wait) = wait {
            tx.wake_after(wait);
        }
    }
    if super::notch_ask::poll(s) {
        changed = true;
    }
    // Answers arrive on background threads; keep the frames coming while one is out.
    if s.island.ask_busy || s.island.tr_busy {
        tx.wake_after(Duration::from_millis(150));
    }
    let live = Pill::pick(&s.island.shell.prefs, told(s));
    // The turn runs on wall-clock time, not on a per-window timer: every Notch window on
    // every monitor shows the same side of the rotation at the same moment.
    let (resting, left) = turn_phase();
    if live.takes_turns() {
        if s.island.shell.resting != resting {
            s.island.shell.resting = resting;
            changed = true;
        }
        tx.wake_after(left);
    } else if s.island.shell.resting {
        s.island.shell.resting = false;
        changed = true;
    }
    let screen_point = pointer(s);
    if s.island.shell.open() {
        let panel = s.island.shell.window(Pill::Idle);
        if screen_point.is_some_and(|(_, y)| y <= panel.1) {
            s.island.shell.clear_shrink_grace();
        }
    }
    let shell = s.island.shell;
    let due = match shell.mode {
        Mode::Dodged => shell.checked.elapsed() >= DODGE_CHECK,
        Mode::Open if shell.pinned => shell.checked.elapsed() >= PINNED_CLICK_CHECK,
        Mode::Open => shell.checked.elapsed() >= OPEN_CHECK,
        Mode::Pill if shell.approach.is_some() => cfg!(windows),
        Mode::Pill | Mode::Tucked => cfg!(windows) && shell.checked.elapsed() >= DODGE_CHECK,
    };
    let clicked = due && shell.mode == Mode::Open && primary_click();
    let mut outside_panel = false;
    let event = if !due || s.island.tray.hovering {
        Event::Tick
    } else {
        s.island.shell.checked = Instant::now();
        match screen_point {
            Some((x, y)) => {
                let zoom = shell.zoom();
                // The pill's curved corners are painted, so they count as the pill.
                let pill =
                    (pill_of(s).width(&shell.prefs) / 2.0 + shell.prefs.ear(0.0)) * zoom + MARGIN;
                let panel = shell.window(Pill::Idle);
                // Below the top edge the curved corners are empty, so the panel is its body.
                let half = panel.0 / 2.0 - shell.prefs.ear(1.0) * zoom;
                let open_bottom = shell.open_bottom(panel.1);
                // A pointer above the top edge is on a display stacked over this one.
                let below = y >= 0.0;
                let panel_top = shell.prefs.gap() * zoom;
                outside_panel = !(below && x.abs() <= half && y >= panel_top && y <= panel.1);
                Event::Pointer {
                    near_pill: below
                        && x.abs() <= pill
                        && y <= (pill_of(s).height() + shell.prefs.gap()) * zoom + MARGIN,
                    on_panel: below && x.abs() <= half + MARGIN && y <= open_bottom + MARGIN,
                    at_edge: below && x.abs() <= pill && y <= TOP_EDGE,
                    pill_depth: (below
                        && x.abs() <= pill - MARGIN
                        && y <= shell.window(pill_of(s)).1.max(TOP_EDGE))
                    .then_some(y),
                }
            }
            None => Event::Blind,
        }
    };
    let event = if clicked && ask_chat_open(s) && outside_panel {
        Event::OutsideClick
    } else {
        event
    };
    if s.island.reduced_motion.get() || s.island.shell.minimized {
        changed |= s.island.shell.transition.take().is_some();
    }
    changed |= s.island.shell.animate(tx);
    apply(s, event, tx, "tick");
    crate::corners::pass_clicks(&s.island.key);
    let pill = pill_of(s);
    // Give the next 30-second clock turn a full attack from its first frame.
    if s.island.shell.mode == Mode::Pill && pill.takes_turns() {
        s.island.hero_started = None;
        s.island.attack_frame = None;
    }
    let weather_visible = matches!(s.island.desk.sky, crate::desk::Sky::Known(_))
        && !s.island.city_edit
        && (s.island.detail == Some(super::notch::Detail::Weather)
            || (s.island.tab == 0 && s.island.detail.is_none()));
    let animated = match s.island.shell.mode {
        Mode::Pill => {
            matches!(pill, Pill::Idle | Pill::Sky | Pill::Rain(_))
                || (matches!(pill, Pill::Left(_)) && s.island.shell.prefs.idle == Idle::Animal)
        }
        Mode::Open => weather_visible || agenda_pet_visible(s),
        Mode::Tucked | Mode::Dodged => false,
    };
    if animated && !s.island.shell.minimized {
        let showing_weather = if s.island.shell.open() {
            weather_visible
        } else {
            matches!(pill, Pill::Sky | Pill::Rain(_))
        };
        let classic =
            showing_weather && s.island.shell.prefs.weather_icons == WeatherIcons::Classic;
        let hero =
            if s.island.shell.mode == Mode::Pill && matches!(pill, Pill::Idle | Pill::Left(_)) {
                s.island.shell.prefs.clock_hero()
            } else {
                None
            };
        changed |= tick_art(s, tx, classic, hero);
    }
    if let Some(wait) = s.island.shell.wake(pill.idle()) {
        tx.wake_after(wait);
    }
    changed || before != (s.island.shell.mode, s.island.shell.prefs)
}

// Runtime::new does not run the desktop window's poll callback. Native UI
// tests still exercise the same wall-clock expansion and sizing used by tick,
// without starting desktop media/weather workers or sampling the host pointer.
#[cfg(test)]
pub(super) fn advance_test_animation(s: &mut App, tx: &mut Tx) {
    s.island.shell.animate(tx);
    fit(s, tx);
}

fn agenda_pet_visible(s: &App) -> bool {
    s.island.tab == 0 && s.island.detail.is_none() && s.island.shell.prefs.idle == Idle::Animal
}

pub fn tick_preview(s: &mut App, tx: &mut Tx) -> bool {
    let prefs = super::notch_prefs(s);
    match prefs.idle {
        Idle::Clock => false,
        Idle::Weather if !matches!(crate::desk::read().sky, crate::desk::Sky::Known(_)) => false,
        Idle::Weather => tick_art(s, tx, prefs.weather_icons == WeatherIcons::Classic, None),
        Idle::Animal => tick_art(s, tx, false, prefs.clock_hero()),
    }
}

fn attack_frame(elapsed_ms: u128) -> Option<usize> {
    let frame = (elapsed_ms % 30_000 / ATTACK_FRAME_MS) as usize;
    (frame < ATTACK_FRAMES).then_some(frame)
}

fn tick_art(s: &mut App, tx: &mut Tx, classic_weather: bool, hero: Option<usize>) -> bool {
    let mut attack = None;
    let mut frame = 0;
    if !s.island.reduced_motion.get() {
        let elapsed = if let Some(hero) = hero {
            let (active, start) = s
                .island
                .hero_started
                .get_or_insert_with(|| (hero, Instant::now()));
            if *active != hero {
                *active = hero;
                *start = Instant::now();
            }
            let elapsed = start.elapsed().as_millis();
            attack = attack_frame(elapsed);
            elapsed
        } else {
            s.island.shell.since.elapsed().as_millis()
        };
        let interval = if classic_weather {
            FLOAT_FRAME_MS
        } else {
            FRAME_MS
        };
        frame = (elapsed / interval) as usize % FRAMES;
        let wake = if attack.is_some() {
            ATTACK_FRAME_MS
        } else {
            interval
        };
        tx.wake_after(Duration::from_millis((wake - elapsed % wake) as u64));
    }
    let previous = (s.island.frame, s.island.attack_frame);
    s.island.frame = frame;
    s.island.attack_frame = attack;
    previous != (frame, attack)
}

#[cfg(test)]
#[path = "island_tests.rs"]
mod tests;

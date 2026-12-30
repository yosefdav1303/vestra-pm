//! Desktop widgets: one small window per widget, switched on in Settings.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rune::{El, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Placement, Popover};

use super::parts::face;
use super::settings::{board, head, line, toggle};
use crate::i18n::t;
use crate::{App, ui};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Widget {
    Note,
    Today,
    Capture,
    Focus,
    Calendar,
    Sprint,
}

pub const ALL: [Widget; 6] = [
    Widget::Note,
    Widget::Today,
    Widget::Capture,
    Widget::Focus,
    Widget::Calendar,
    Widget::Sprint,
];

const SHOWN: &str = "widgets.shown";
const ON_TOP: &str = "widgets.on_top";
const WIDTH: f32 = 328.0;
const SMALL: f32 = 156.0;
const TALL: f32 = 328.0;
const GAP: f32 = 16.0;
const RADIUS: f32 = 22.0;
const SETTLE: Duration = Duration::from_millis(600);

impl Widget {
    pub fn id(self) -> &'static str {
        match self {
            Widget::Note => "note",
            Widget::Today => "today",
            Widget::Capture => "capture",
            Widget::Focus => "focus",
            Widget::Calendar => "calendar",
            Widget::Sprint => "sprint",
        }
    }

    pub fn named(id: &str) -> Option<Widget> {
        ALL.into_iter().find(|widget| widget.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Widget::Note => "Fast note",
            Widget::Today => "Today",
            Widget::Capture => "Quick capture",
            Widget::Focus => "Focus",
            Widget::Calendar => "Calendar",
            Widget::Sprint => "Sprint",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Widget::Note => "A sticky note with a reminder time",
            Widget::Today => "Tasks due today, tick them off here",
            Widget::Capture => "Type a task or note without opening Vestra",
            Widget::Focus => "The running focus session",
            Widget::Calendar => "What is planned for today",
            Widget::Sprint => "Progress of the active sprint",
        }
    }

    fn glyph(self) -> &'static rune::Icon {
        match self {
            Widget::Note => &ui::STICKY,
            Widget::Today => &ui::SUN,
            Widget::Capture => &ui::PLUS,
            Widget::Focus => &ui::TIMER,
            Widget::Calendar => &ui::CALENDAR,
            Widget::Sprint => &ui::SCRUM,
        }
    }

    pub fn size(self) -> (f32, f32) {
        match self {
            Widget::Note | Widget::Today => (WIDTH, TALL),
            _ => (WIDTH, SMALL),
        }
    }

    /// Column from the right edge and top offset of the widget's first place, in points.
    fn slot(self) -> (f32, f32) {
        match self {
            Widget::Today => (0.0, 0.0),
            Widget::Calendar => (0.0, TALL + GAP),
            Widget::Note => (1.0, 0.0),
            Widget::Focus => (1.0, TALL + GAP),
            Widget::Capture => (2.0, 0.0),
            Widget::Sprint => (2.0, SMALL + GAP),
        }
    }

    pub fn key(self) -> String {
        format!("widget-{}", self.id())
    }

    fn place(self) -> String {
        format!("widgets.place.{}", self.id())
    }
}

/// What a widget window keeps between frames.
#[derive(Default)]
pub struct WidgetView {
    /// Which Fast note shows.
    pub note: usize,
    /// The Today or Fast note widget is taking a new line.
    pub adding: bool,
    /// The saved Fast note being rewritten.
    pub editing: Option<i64>,
    /// The colour picked for the note in the editor, as its place in the palette.
    pub color: usize,
    /// Where the window was last seen, and since when it has rested there.
    seen: Option<((i32, i32), Instant)>,
    saved: Option<(i32, i32)>,
    pub pet_at: Option<Instant>,
    alerts_at: Option<Instant>,
}

static HANDLES: Mutex<Option<HashMap<String, rune::WindowHandle>>> = Mutex::new(None);

fn handle(key: &str) -> Option<rune::WindowHandle> {
    HANDLES
        .lock()
        .ok()
        .and_then(|map| map.as_ref()?.get(key).cloned())
}

pub fn register(window: &rune::WindowHandle) {
    if let Ok(mut map) = HANDLES.lock() {
        map.get_or_insert_with(HashMap::new)
            .insert(window.key().to_owned(), window.clone());
    }
    crate::corners::key_widget(window);
}

pub fn release(window: &rune::WindowHandle) {
    if let Ok(mut map) = HANDLES.lock()
        && let Some(map) = map.as_mut()
    {
        map.remove(window.key());
    }
}

pub fn parse(raw: &str) -> Vec<Widget> {
    serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_default()
        .iter()
        .filter_map(|id| Widget::named(id))
        .collect()
}

/// The shown list after one widget is switched.
pub fn switched(mut shown: Vec<Widget>, widget: Widget) -> Vec<Widget> {
    match shown.iter().position(|item| *item == widget) {
        Some(at) => {
            shown.remove(at);
        }
        None => shown.push(widget),
    }
    shown
}

pub fn shown(s: &App) -> Vec<Widget> {
    s.store
        .setting(SHOWN)
        .map(|raw| parse(&raw))
        .unwrap_or_default()
}

pub fn on_top(s: &App) -> bool {
    s.store.setting(ON_TOP).as_deref() == Some("true")
}

/// A `x,y` pair as it is saved.
pub fn parse_place(raw: &str) -> Option<(i32, i32)> {
    let (x, y) = raw.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Where the widget goes: its saved place while that is still on a display, else its slot at
/// the top right of the primary display.
pub fn position(
    widget: Widget,
    saved: Option<(i32, i32)>,
    displays: &[rune::Display],
) -> Option<(i32, i32)> {
    let inside = |(x, y): (i32, i32)| {
        displays.iter().any(|display| {
            let (left, top) = display.position;
            let (width, height) = (display.size.0 as i32, display.size.1 as i32);
            x >= left - 40 && y >= top && x < left + width - 40 && y < top + height - 40
        })
    };
    if let Some(place) = saved.filter(|place| inside(*place)) {
        return Some(place);
    }
    let display = displays
        .iter()
        .find(|display| display.primary)
        .or(displays.first())?;
    let (column, down) = widget.slot();
    let points = |length: f32| (f64::from(length) * display.scale).round() as i32;
    let (_, height) = widget.size();
    let x = display.size.0 as i32 - points(24.0 + (column + 1.0) * WIDTH + column * GAP);
    let y = points(72.0 + down);
    // A small or heavily scaled display has no room for every slot: keep the widget on it.
    Some((
        display.position.0 + x.max(0),
        display.position.1 + y.min(display.size.1 as i32 - points(height)).max(0),
    ))
}

fn save_shown(s: &mut App, list: &[Widget]) {
    let ids: Vec<&str> = list.iter().map(|widget| widget.id()).collect();
    if let Ok(raw) = serde_json::to_string(&ids) {
        s.store
            .write(|db| vestra_core::write_setting(db, SHOWN, &raw));
    }
}

/// Opens the windows of shown widgets, closes the rest and pins them as the workspace says.
pub fn apply(s: &App) {
    let list = shown(s);
    let top = on_top(s);
    let displays = rune::displays();
    for widget in ALL {
        let open = handle(&widget.key());
        match (list.contains(&widget), open) {
            (true, None) => {
                rune::open_window(crate::widget_window(widget, &s.store, &displays));
            }
            (false, Some(window)) => window.close(),
            (true, Some(window)) => window.set_always_on_top(top),
            _ => {}
        }
    }
}

fn toggle_widget(s: &mut App, widget: Widget) {
    let next = switched(shown(s), widget);
    save_shown(s, &next);
    apply(s);
}

/// The widget's own close button: off in Settings too.
pub(super) fn hide(s: &mut App, tx: &mut Tx) {
    if let Some(widget) = s.widget {
        let next: Vec<Widget> = shown(s)
            .into_iter()
            .filter(|item| *item != widget)
            .collect();
        save_shown(s, &next);
    }
    tx.close_window();
}

fn toggle_on_top(s: &mut App) {
    let next = !on_top(s);
    s.store
        .write(|db| vestra_core::write_setting(db, ON_TOP, if next { "true" } else { "false" }));
    for widget in ALL {
        if let Some(window) = handle(&widget.key()) {
            window.set_always_on_top(next);
        }
    }
}

pub fn saved_place(store: &crate::store::Store, widget: Widget) -> Option<(i32, i32)> {
    store
        .setting(&widget.place())
        .and_then(|raw| parse_place(&raw))
}

/// Saves where the window rests once a drag has ended.
fn remember_place(s: &mut App, widget: Widget, tx: &mut Tx) {
    let Some(at) = handle(&widget.key())
        .and_then(|window| window.placement())
        .map(|placement| placement.position)
    else {
        return;
    };
    let Some(saved) = s.wv.saved else {
        s.wv.saved = Some(at);
        return;
    };
    if at == saved {
        s.wv.seen = None;
        return;
    }
    match s.wv.seen {
        Some((place, since)) if place == at => {
            if since.elapsed() >= SETTLE {
                let raw = format!("{},{}", at.0, at.1);
                s.store
                    .write(|db| vestra_core::write_setting(db, &widget.place(), &raw));
                s.wv.saved = Some(at);
                s.wv.seen = None;
            } else {
                tx.wake_after(SETTLE);
            }
        }
        _ => {
            s.wv.seen = Some((at, Instant::now()));
            tx.wake_after(SETTLE);
        }
    }
}

/// A widget window's turn: fresh data, the shared timer, its pet and its place.
pub fn poll(s: &mut App, widget: Widget, tx: &mut Tx) -> bool {
    let mut changed = false;
    let moved = s.store.location_changed();
    if s.store.stale() || moved {
        s.store.reload();
        changed = true;
    }
    if moved {
        // A note being rewritten belongs to the workspace that was left: its words stay
        // and are saved as a new note here.
        s.wv.editing = None;
    }
    if s.refreshed.elapsed() >= super::NOTCH_REFRESH {
        s.refreshed = Instant::now();
        if s.store.external_changes() {
            s.store.reload();
        }
        changed = true;
    }
    tx.wake_after(super::NOTCH_REFRESH);
    changed |= super::tick_focus(s, tx);
    changed |= tick_note_alerts(s, tx);
    if widget == Widget::Focus && s.timer.running.is_some() && !s.island.reduced_motion.get() {
        let step = Duration::from_millis(140);
        if s.wv.pet_at.is_none_or(|at| at.elapsed() >= step) {
            s.wv.pet_at = Some(Instant::now());
            s.island.frame = (s.island.frame + 1) % super::notch_style::FRAMES;
            changed = true;
        }
        tx.wake_after(step);
    }
    remember_place(s, widget, tx);
    changed
}

/// Fast notes whose time has come notify once; every window looks, at most once a second.
pub fn tick_note_alerts(s: &mut App, tx: &mut Tx) -> bool {
    let second = Duration::from_secs(1);
    if s.wv.alerts_at.is_some_and(|at| at.elapsed() < second) {
        return false;
    }
    s.wv.alerts_at = Some(Instant::now());
    let now = chrono::Local::now().timestamp();
    let (due, next) = super::notch::unalerted_reminders(s, now);
    if let Some(wait) = next {
        tx.wake_after(Duration::from_secs(wait.clamp(1, 3600) as u64));
    }
    if !due {
        return false;
    }
    if super::notch::holding(s) {
        // The break lets them go: look again soon rather than only at the next reminder.
        tx.wake_after(second);
        return super::notch::hold_reminder_alerts(s, now);
    }
    // The tray shows one notification at a time, so notes due together share it.
    let words = super::notch::claim_reminder_alerts(s, now);
    if !words.is_empty() {
        crate::tray::notify("Vestra", &words.join("\n"));
    }
    true
}

/// Frame preferences are workspace settings; default keeps the existing widget appearance.
fn color_key(widget: Widget) -> String {
    format!("widgets.color.{}", widget.id())
}
pub(super) fn color_choice(s: &App, widget: Widget) -> usize {
    let raw = s.store.setting(&color_key(widget));
    super::desk_widget_cards::TINTS.iter()
        .position(|tint| Some(tint.0) == raw.as_deref())
        .map_or(0, |at| at + 1)
}
pub(super) fn color_override(s: &App, widget: Widget) -> Option<Tint> {
    let index = color_choice(s, widget).checked_sub(1)?;
    super::desk_widget_cards::TINTS.get(index).copied()
}
pub(super) fn save_color(s: &mut App, widget: Widget, choice: usize) {
    let value = match choice {
        0 => "default",
        n => match super::desk_widget_cards::TINTS.get(n - 1) {
            Some(tint) => tint.0,
            None => return,
        },
    };
    s.store.write(|db| vestra_core::write_setting(db, &color_key(widget), value));
    super::wake_windows();
}

fn choice_name(widget: Widget, choice: usize) -> &'static str {
    if choice == 0 {
        t(if widget == Widget::Note { "Note color" } else { "Default" })
    } else {
        t(super::desk_widget_cards::tint_name(choice - 1))
    }
}

fn swatch(s: &App, widget: Widget, choice: usize, k: &Kit) -> El {
    let shade = choice.checked_sub(1)
        .and_then(|n| super::desk_widget_cards::TINTS.get(n))
        .map(|tint| tint.2)
        .unwrap_or(if widget == Widget::Note { super::desk_widget_cards::note_tint(s).2 } else { "#09090b" });
    el().size(14.0, 14.0).radius(7.0).fill(ui::rgb(shade))
        .border(1.0, k.c.border_muted)
}

fn color_control(s: &App, widget: Widget, k: &Kit, layer: &mut Vec<El>) -> El {
    let key = match widget {
        Widget::Note => "widget-color-note",
        Widget::Today => "widget-color-today",
        Widget::Capture => "widget-color-capture",
        Widget::Focus => "widget-color-focus",
        Widget::Calendar => "widget-color-calendar",
        Widget::Sprint => "widget-color-sprint",
    };
    let current = color_choice(s, widget);
    let trigger = row().w(116.0).h(30.0).px(8.0).gap(7.0).center_y()
        .radius(8.0).border(1.0, k.c.border_muted).hover_fill(k.c.hover)
        .key(key).role("button").label(format!("{}: {}: {}", t(widget.name()), t("Widget color"), choice_name(widget, current)))
        .focusable(true).press_on_return()
        .child(swatch(s, widget, current, k))
        .child(text(choice_name(widget, current)).font(face(12.0, 500.0))
            .color(k.c.text_base).grow(1.0).min_w(0.0).truncate())
        .child(icon(&ui::CHEVRON_DOWN, 12.0).color(k.c.text_muted))
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            if s.open.as_deref() == Some(key) { s.open = None; }
            else {
                s.open = Some(key.to_owned());
                tx.focus(format!("{key}-{current}"), false);
            }
        });
    let mut list = col().w_full().role("menu").label(t("Widget color")).focus_group();
    for choice in 0..=super::desk_widget_cards::TINTS.len() {
        let mut item = row().w_full().h(29.0).px(8.0).gap(8.0).center_y()
            .radius(7.0).hover_fill(k.c.hover).focusable(true).press_on_return()
            .key(format!("{key}-{choice}")).role("menuitemradio").label(choice_name(widget, choice))
            .child(swatch(s, widget, choice, k))
            .child(text(choice_name(widget, choice)).font(face(12.0, 500.0))
                .color(k.c.text_base).grow(1.0).min_w(0.0))
            .on_press(move |s: &mut App| {
                save_color(s, widget, choice);
                s.open = None;
            });
        if choice == current { item = item.child(icon(&ui::CHECK, 13.0).color(k.c.text_muted)); }
        list = list.child(item);
    }
    Popover::new(key).trigger(trigger).open(s.open.as_deref() == Some(key))
        .padding(4.0).placement(Placement::BottomStart)
        .on_close(|s: &mut App| s.open = None)
        .label(t("Widget color")).width(152.0).child(list).build(k, layer)
}

/// The Settings section: which widgets sit on the desktop.
pub fn settings(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let list = shown(s);
    let page = col().w_full().child(head(
        t("Widgets"),
        t("Small windows on your desktop. Switch on the ones you want, drag them where you like, and close one with its × button."),
        k,
    ));
    let mut lines = col();
    for widget in ALL {
        let lit = list.contains(&widget);
        let size = if widget.size().1 > SMALL {
            t("Tall")
        } else {
            t("Small")
        };
        let control = row()
            .gap(10.0)
            .center_y()
            .child(color_control(s, widget, k, layer))
            .child(
                text(size.to_owned())
                    .font(face(11.5, 500.0))
                    .color(k.c.text_faint),
            )
            .child(
                toggle(lit, t(widget.name()), k)
                    .key(format!("set-widget-{}", widget.id()))
                    .on_press(move |s: &mut App| toggle_widget(s, widget)),
            );
        lines = lines.child(line(t(widget.name()), t(widget.about()), Some(control), k));
    }
    let top = on_top(s);
    page.child(board(lines, k))
        .child(el().pt(20.0).pb(8.0).child(ui::eyebrow(t("Behavior"), k)))
        .child(board(
            col().child(line(
                t("Keep widgets above other windows"),
                t("Off: widgets sit on the desktop like any window."),
                Some(
                    toggle(top, t("Keep widgets above other windows"), k)
                        .key("set-widget-top")
                        .on_press(toggle_on_top),
                ),
                k,
            )),
            k,
        ))
        .child(el().pt(20.0).pb(8.0).child(ui::eyebrow(t("Preview"), k)))
        .child(super::desk_widget_cards::preview(s))
        .child(spacer())
}

/// The frame every widget shares: the card, its header and the close button.
/// A card colour: its name, the header ink, the border, and the gradient from top to bottom.
pub(super) type Tint = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

pub(super) fn tinted(widget: Widget, note: Option<String>, body: El, tint: Option<Tint>) -> El {
    styled_frame(widget, note, body, tint, false)
}

pub(super) fn styled_frame(widget: Widget, note: Option<String>, body: El, tint: Option<Tint>, preview: bool) -> El {
    let ink = |alpha: f32| rune::Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    };
    let mut head = row()
        .w_full()
        .h(20.0)
        .gap(8.0)
        .center_y()
        .child(icon(widget.glyph(), 14.0).color(tint.map_or(ink(0.62), |tint| ui::rgb(tint.1))))
        .child(
            text(t(widget.name()).to_owned())
                .font(face(12.0, 600.0))
                .color(tint.map_or(ink(0.62), |tint| ui::rgb(tint.1))),
        )
        .child(spacer());
    if let Some(note) = note {
        head = head.child(text(note).font(face(12.0, 400.0)).color(ink(0.42)));
    }
    if !preview { head = head.child(
        el().size(20.0, 20.0)
            .center()
            .radius(6.0)
            .hover_fill(ink(0.1))
            .role("button")
            .label(t("Hide widget"))
            .focusable(true)
            .press_on_return()
            .child(icon(&ui::CLOSE, 11.0).color(ink(0.42)))
            .key("widget-hide")
            .on_press_tx(hide),
    ); }
    let card = col()
        .key(format!("{}-frame-{}", if preview { "preview" } else { "widget" }, widget.id()))
        .w_full()
        .h_full()
        .px(18.0)
        .pt(14.0)
        .pb(16.0)
        .gap(10.0)
        .radius(RADIUS)
        .border(
            1.0,
            tint.map_or(ink(0.09), |tint| ui::rgb(tint.2).alpha(0.22)),
        )
        .child(head)
        .child(body);
    let card = if preview { card } else { card.window_drag() };
    let card = match tint {
        Some(tint) => card.linear_gradient(
            std::f32::consts::PI * 0.9,
            [(0.0, ui::rgb(tint.3)), (0.7, ui::rgb(tint.4))],
        ),
        None => card.fill(ui::rgb("#09090b")),
    };
    // Behind the rounded corners: clear where the window has alpha, the keyed colour on Windows.
    let back = el().w_full().h_full().child(card);
    if !preview && crate::corners::keyed_notch() {
        back.fill(crate::corners::key_color())
    } else {
        back
    }
}

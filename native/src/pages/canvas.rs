//! Canvas: a pannable board of stickies, frames, text, shapes, strokes, connectors and
//! UI mockups, stored in the same rows the React canvas uses.

use rune::icon;
use rune::{
    Color, Drag, El, Phase, Pixels, PixelsWrap, TextEdit, TextStyle, Tx, WheelEvent, col, el,
    row, text,
};
use rune_kit::{Kit, TextArea, TextInput};
use vestra_core::{
    CanvasItem, CanvasPlacement, design_preset, encode_canvas_ui, is_ui_shell, parse_canvas_ui,
};

use super::canvas_link;
use super::canvas_tools::{self as tools, Fly, Tool, Tools};
use super::mockup::mockup;
use super::parts::{Look, btn, face, tool};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, Finish, rgb};

pub const PRESET_SETTING: &str = "canvas.design_preset";
const HUES: [&str; 8] = [
    "amber", "emerald", "red", "blue", "violet", "pink", "orange", "zinc",
];

pub struct Board {
    viewport: (f32, f32),
    pub pan: (f32, f32),
    pan_from: (f32, f32),
    pan_moved: bool,
    pub zoom: f32,
    pub pick: Option<i64>,
    /// Other selected items, used together with the primary pick.
    pub(super) selected: Vec<i64>,
    /// A Shift-drag on empty board space, in board viewport points.
    marquee: Option<((f32, f32), (f32, f32))>,
    /// The item whose inline text editor is open.
    pub editing: Option<i64>,
    /// The item the keyboard stands on.
    pub at: Option<i64>,
    /// The items being dragged and how far, in canvas units.
    grab: Option<(Vec<i64>, f64, f64)>,
    pub name: TextEdit,
    pub words: TextEdit,
    /// The inline editor's draft for the picked item.
    pub draft: TextEdit,
    /// The canvas list is open.
    pub menu: bool,
    /// A press on an item deletes it.
    pub erasing: bool,
    pub tools: Tools,
    // Workflow carries the reviewed plan, runtime and staged trigger form.
    // Keep that optional workspace state off each App/Rune stack slot.
    pub(super) workflow: Box<super::canvas_workflow_view::WorkflowView>,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            viewport: (0.0, 0.0),
            pan: (24.0, 24.0),
            pan_from: (0.0, 0.0),
            pan_moved: false,
            zoom: 1.0,
            pick: None,
            selected: Vec::new(),
            marquee: None,
            editing: None,
            at: None,
            grab: None,
            name: TextEdit::new(""),
            words: TextEdit::new(""),
            draft: TextEdit::new(""),
            menu: false,
            erasing: false,
            tools: Tools::default(),
            workflow: Box::default(),
        }
    }
}

impl Board {
    pub fn workflow_active(&self) -> bool { self.workflow.active }
    pub(super) fn workflow_width(&self) -> f32 { self.viewport.0 }
    pub(super) fn room(&self) -> (f32, f32) {
        // Keep the tool rail, canvas switcher and minimap clear.
        (
            (self.viewport.0 - 104.0).max(120.0),
            (self.viewport.1 - 244.0).max(100.0),
        )
    }
}

pub fn show_canvas(s: &mut App, id: i64) {
    if s.store.canvas == id && s.board.workflow.active { s.board.menu = false; return; }
    if !super::canvas_workflow_view::can_switch(s, id) { return; }
    // Words still being typed belong to the canvas that is open now.
    if !commit_editing(s) {
        return;
    }
    if s.store.canvas != id {
        s.store.canvas = id;
        s.store.reload();
    }
    s.board = Board {
        viewport: s.board.viewport,
        ..Board::default()
    };
    if s.board.viewport.0 > 0.0 {
        fit(s);
    }
}

pub(super) fn fit(s: &mut App) {
    let Some(area) = extent(s) else {
        return;
    };
    let routes = canvas_link::routes(&s.store.canvas_items, canvas_link::bounds);
    let (left, top, right, bottom) = canvas_link::include_routes(&routes, area);
    let (w, h) = s.board.room();
    let zoom = (w / (right - left) as f32)
        .min(h / (bottom - top) as f32)
        .clamp(0.05, 1.5);
    s.board.zoom = zoom;
    s.board.pan = (
        80.0 + (w - (left + right) as f32 * zoom) / 2.0,
        64.0 + (h - (top + bottom) as f32 * zoom) / 2.0,
    );
}

/// Sticky colors as `canvas.tsx` draws them; a model suffix (`amber:round`) is ignored.
/// The colour an item's lines and words wear on the board.
pub(super) fn ink(color: &str) -> Color {
    rgb(match color.split(':').next().unwrap_or("") {
        "emerald" => "#4fcf8c",
        "red" => "#f2716b",
        "blue" => "#6bbfe8",
        "violet" => "#a78bfa",
        "pink" if ui::theme().light => "#c2477f",
        "pink" => "#f472b6",
        "orange" => "#ff9f5a",
        "zinc" | "slate" => "#e5e5e5",
        _ => "#edbe5a",
    })
}

/// Whether an item is drawn plain: on card paper with grey lines.
pub(super) fn neutral(color: &str) -> bool {
    matches!(color.split(':').next().unwrap_or(""), "zinc" | "slate")
}

/// The paper of a sticky note in one of the board's colours, solid in both looks.
fn paper(color: &str, k: &Kit) -> Color {
    let tone = ui::solid(match color.split(':').next().unwrap_or("") {
        "emerald" => 0x57c28b,
        "red" => 0xec6a6f,
        "blue" => 0x4a9be8,
        "violet" => 0x8f78e6,
        "pink" => 0xe27ba4,
        "orange" => 0xf0954e,
        "zinc" | "slate" => 0xa5a299,
        _ => 0xf2c14e,
    });
    if ui::theme().light {
        ui::blend(Color::WHITE, tone, 0.42)
    } else {
        ui::blend(k.c.layer_01, tone, 0.28)
    }
}

/// How round an item's corners are, for its own box and the ring around it when picked.
fn corner(item: &CanvasItem) -> f32 {
    match item.kind.as_str() {
        "sticky" => 4.0,
        "frame" => 14.0,
        "task" => 11.0,
        "shape" if item.text.starts_with("ellipse") => item.w.min(height(item)) as f32 / 2.0,
        _ => 9.0,
    }
}

pub(super) fn ink_hex(color: &str) -> &'static str {
    match color.split(':').next().unwrap_or("") {
        "emerald" => "#34d399",
        "red" => "#f87171",
        "blue" => "#60a5fa",
        "violet" => "#a78bfa",
        "pink" => "#f472b6",
        "orange" => "#fb923c",
        "zinc" | "slate" => "#d4d4d8",
        _ => "#fbbf24",
    }
}

pub(super) fn height(item: &CanvasItem) -> f64 {
    if item.h > 0.0 {
        return item.h;
    }
    match item.kind.as_str() {
        "text" => 36.0,
        "frame" => 110.0,
        _ => 84.0,
    }
}

pub(super) fn segment(from: (f32, f32), to: (f32, f32), thick: f32, color: Color) -> El {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy).max(1.0);
    el().size(length, thick)
        .absolute(
            (from.0 + to.0 - length) / 2.0,
            (from.1 + to.1 - thick) / 2.0,
        )
        .rotate(dy.atan2(dx))
        .radius(thick / 2.0)
        .fill(color)
}

/// The item and, for a frame or an artboard, everything whose center sits inside it.
fn carried(s: &App, id: i64) -> Vec<i64> {
    let items = &s.store.canvas_items;
    let Some(item) = items.iter().find(|item| item.id == id) else {
        return Vec::new();
    };
    let holds = item.kind == "frame"
        || parse_canvas_ui(&item.text)
            .is_some_and(|element| item.kind == "component" && is_ui_shell(&element.kind));
    let inside = |other: &&CanvasItem| {
        let (x, y) = (other.x + other.w / 2.0, other.y + height(other) / 2.0);
        other.id != id
            && other.kind != "connector"
            && x >= item.x
            && x <= item.x + item.w
            && y >= item.y
            && y <= item.y + height(item)
    };
    let mut ids = vec![id];
    if holds {
        ids.extend(items.iter().filter(inside).map(|other| other.id));
    }
    ids
}

/// React's canvas waits for three points of pointer travel before a press becomes a drag.
pub(super) fn past_drag_slop(dx: f32, dy: f32) -> bool {
    dx.abs() + dy.abs() > 3.0
}

pub(super) fn clear_selection(s: &mut App) {
    s.board.pick = None;
    s.board.selected.clear();
}
pub(super) fn selected_ids(s: &App) -> Vec<i64> {
    let mut ids = s.board.selected.clone();
    if let Some(id) = s.board.pick && !ids.contains(&id) { ids.push(id); }
    ids.retain(|id| s.store.canvas_items.iter().any(|item| item.id == *id && item.kind != "connector"));
    ids.sort_unstable();
    ids.dedup();
    ids
}
fn is_selected(s: &App, id: i64) -> bool {
    s.board.pick == Some(id) || s.board.selected.contains(&id)
}
pub(super) fn set_selection(s: &mut App, ids: Vec<i64>) {
    if let Some(first) = ids.first().copied() {
        pick(s, first);
        s.board.selected = ids.into_iter().filter(|id| *id != first).collect();
    } else {
        clear_selection(s);
    }
}
fn select_all(s: &mut App, tx: &mut Tx) {
    if !commit_editing(s) { return; }
    tools::pick_tool(s, Tool::Select);
    let ids = s.store.canvas_items.iter().filter(|item| item.kind != "connector").map(|item| item.id).collect();
    set_selection(s, ids);
    s.board.tools.said = None;
    tx.focus("board", false);
}
fn toggle_item(s: &mut App, id: i64) {
    let mut ids = selected_ids(s);
    if ids.contains(&id) { ids.retain(|held| *held != id); } else { ids.push(id); }
    set_selection(s, ids);
}
fn moving(s: &App, id: i64) -> Vec<i64> {
    if !is_selected(s, id) { return carried(s, id); }
    let mut ids: Vec<_> = selected_ids(s).into_iter().flat_map(|id| carried(s, id)).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}
fn in_marquee(s: &App, from: (f32, f32), to: (f32, f32)) -> Vec<i64> {
    let (left, top, right, bottom) = (from.0.min(to.0), from.1.min(to.1), from.0.max(to.0), from.1.max(to.1));
    let z = s.board.zoom;
    s.store.canvas_items.iter().filter(|item| {
        if item.kind == "connector" { return false; }
        let x = item.x as f32 * z + s.board.pan.0;
        let y = item.y as f32 * z + s.board.pan.1;
        x < right && x + item.w as f32 * z > left && y < bottom && y + height(item) as f32 * z > top
    }).map(|item| item.id).collect()
}

fn drag_item(s: &mut App, id: i64, drag: &mut Drag, tx: &mut Tx) {
    // While its editor is open, presses inside the item belong to the text field.
    if s.board.editing == Some(id) {
        return;
    }
    let zoom = f64::from(s.board.zoom);
    let moved = (f64::from(drag.dx) / zoom, f64::from(drag.dy) / zoom);
    match drag.phase {
        Phase::Down if s.board.erasing => tools::delete(s, id),
        Phase::Down if s.board.tools.tool == Tool::Link => tools::link(s, id),
        Phase::Down => {
            if s.board.editing.is_some_and(|open| open != id) && !commit_editing(s) { return; }
            let mods = drag.press_mods();
            if mods.shift || mods.cmd || mods.ctrl {
                toggle_item(s, id);
            } else if !is_selected(s, id) {
                pick(s, id);
            }
            s.board.tools.said = None;
            tx.focus(format!("item-{id}"), false);
        }
        Phase::Move if s.board.erasing || s.board.tools.tool == Tool::Link => {}
        Phase::Move => {
            if !is_selected(s, id) { return; }
            if s.board.grab.is_none() && !past_drag_slop(drag.dx, drag.dy) { return; }
            let ids = s.board.grab.as_ref().map(|grab| grab.0.clone()).unwrap_or_else(|| moving(s, id));
            s.board.grab = Some((ids, moved.0, moved.1));
            tx.instant();
        }
        Phase::Up => {
            let held = s.board.grab.take();
            if let Some((ids, _, _)) = held && !drag.cancelled() && moved != (0.0, 0.0) {
                // Read again first: the desktop app may have moved or deleted items since.
                s.store.reload();
                let moves: Vec<(i64, f64, f64)> = s
                    .store
                    .canvas_items
                    .iter()
                    .filter(|item| ids.contains(&item.id))
                    .map(|item| {
                        (
                            item.id,
                            (item.x + moved.0).round(),
                            (item.y + moved.1).round(),
                        )
                    })
                    .collect();
                tools::before_move(s, &ids);
                s.store
                    .write(|connection| vestra_core::move_canvas_items(connection, &moves));
            }
        }
    }
}

/// What a screen reader calls an item: its words, or the task it stands for.
fn item_name(s: &App, item: &CanvasItem) -> String {
    let words = if item.kind == "task" {
        item.text
            .trim()
            .parse::<i64>()
            .ok()
            .and_then(|id| s.store.task(id))
            .map(|task| task.title.clone())
    } else {
        editable_words(item)
    };
    words
        .map(|words| words.trim().chars().take(80).collect::<String>())
        .filter(|words| !words.is_empty())
        .unwrap_or_else(|| t("Canvas item").to_owned())
}

/// Selects an item, with its words ready in the bar below.
fn pick(s: &mut App, id: i64) {
    let plain = s
        .store
        .canvas_items
        .iter()
        .find(|item| item.id == id)
        .filter(|item| matches!(item.kind.as_str(), "sticky" | "frame" | "text" | "connector"));
    s.board.words = TextEdit::new(plain.map_or(String::new(), |item| {
        if item.kind == "connector" { item.text.strip_prefix('→').unwrap_or(&item.text).to_owned() }
        else { item.text.clone() }
    }));
    s.board.pick = Some(id);
    s.board.selected.clear();
}

/// Select the native connector itself so its label can be edited or it can be deleted
/// without removing either endpoint. Lines are not movable independently of their nodes.
pub(super) fn pick_connector(s: &mut App, id: i64, tx: &mut Tx) {
    if s.board.tools.tool != Tool::Select || s.board.erasing || !commit_editing(s) { return; }
    if s.store.canvas_items.iter().any(|item| item.id == id && item.kind == "connector") {
        pick(s, id);
        s.board.tools.said = None;
        tx.focus("board", false);
    }
}

fn drag_board(s: &mut App, drag: &mut Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {
            if !commit_editing(s) { return; }
            tx.focus("board", false);
            s.board.pan_from = s.board.pan;
            s.board.pan_moved = false;
            s.board.menu = false;
            (s.board.tools.fly, s.board.tools.link_from) = (None, None);
            s.board.tools.said = None;
            if drag.press_mods().shift && s.board.tools.tool == Tool::Select && !s.board.erasing {
                let point = (drag.x, drag.y);
                s.board.marquee = Some((point, point));
            } else {
                clear_selection(s);
            }
        }
        Phase::Move => {
            if let Some((from, to)) = &mut s.board.marquee {
                *to = (from.0 + drag.dx, from.1 + drag.dy);
                tx.instant();
                return;
            }
            if !s.board.pan_moved && !past_drag_slop(drag.dx, drag.dy) { return; }
            s.board.pan_moved = true;
            s.board.pan = (s.board.pan_from.0 + drag.dx, s.board.pan_from.1 + drag.dy);
            tx.instant();
        }
        Phase::Up => {
            if let Some((from, _)) = s.board.marquee.take() {
                if !drag.cancelled() && past_drag_slop(drag.dx, drag.dy) {
                    let ids = in_marquee(s, from, (from.0 + drag.dx, from.1 + drag.dy));
                    set_selection(s, ids);
                }
            } else if drag.cancelled() {
                s.board.pan = s.board.pan_from;
            }
        }
    }
}

pub(super) fn add(s: &mut App, kind: &str, w: f64, h: f64, words: &str) {
    let zoom = s.board.zoom;
    // Each new item steps down-right so it never hides the one before it.
    let step = (s.store.canvas_items.len() % 8) as f32 * 24.0;
    let (x, y) = (
        f64::from((320.0 + step - s.board.pan.0) / zoom).round(),
        f64::from((180.0 + step - s.board.pan.1) / zoom).round(),
    );
    let placement = CanvasPlacement {
        x,
        y,
        w,
        h,
        text: words.to_owned(),
        color: match kind {
            "task" => String::new(),
            "sticky" => "amber".into(),
            _ => "zinc".into(),
        },
    };
    let canvas = s.store.canvas;
    let (kind, words) = (kind.to_owned(), words.to_owned());
    if let Some(item) = s.store.write(|connection| {
        vestra_core::create_canvas_item(connection, canvas, kind, placement, None, None)
    }) {
        s.board.selected.clear();
        s.board.pick = Some(item.id);
        s.board.words = TextEdit::new(words);
        tools::made(s, item.id);
    }
}

fn add_canvas(s: &mut App, _: &mut Tx) {
    if !super::canvas_workflow_view::can_switch(s, -1) { return; }
    let name = s.board.name.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    if let Some(canvas) = s
        .store
        .write(|connection| vestra_core::create_canvas(connection, &name))
    {
        show_canvas(s, canvas.id);
    }
}

fn save_words(s: &mut App, _: &mut Tx) {
    let Some(item) = s
        .board
        .pick
        .and_then(|id| s.store.canvas_items.iter().find(|item| item.id == id))
    else {
        return;
    };
    let placement = CanvasPlacement {
        x: item.x,
        y: item.y,
        w: item.w,
        h: item.h,
        text: if item.kind == "connector" && item.text.starts_with('→') {
            format!("→{}", s.board.words.text)
        } else {
            s.board.words.text.clone()
        },
        color: item.color.clone(),
    };
    let id = item.id;
    tools::before_set(s, &[id]);
    s.store
        .write(|connection| vestra_core::update_canvas_item(connection, id, placement));
}

/// The editable text a canvas item exposes: the whole body for plain items, the caption for
/// shapes, and the mockup label for generated UI components.
pub(super) fn editable_words(item: &CanvasItem) -> Option<String> {
    match item.kind.as_str() {
        "sticky" | "frame" | "text" => Some(item.text.clone()),
        "shape" => Some(
            item.text
                .split_once('\n')
                .map(|(_, label)| label.to_owned())
                .unwrap_or_default(),
        ),
        "component" => parse_canvas_ui(&item.text).map(|element| element.label),
        _ => None,
    }
}

fn edited_text(kind: &str, old: &str, words: &str) -> Option<String> {
    match kind {
        "sticky" | "frame" | "text" => Some(words.to_owned()),
        "shape" => {
            let shape = old.lines().next().unwrap_or("rect");
            let label = words.trim();
            Some(if label.is_empty() {
                shape.to_owned()
            } else {
                format!("{shape}\n{label}")
            })
        }
        "component" => {
            let mut element = parse_canvas_ui(old)?;
            element.label = words.trim().to_owned();
            Some(encode_canvas_ui(&element))
        }
        _ => None,
    }
}

/// Puts edited text back into the item's storage format.
#[cfg(test)]
pub(super) fn edited_item_text(item: &CanvasItem, words: &str) -> Option<String> {
    edited_text(&item.kind, &item.text, words)
}

fn start_editing(s: &mut App, id: i64, tx: &mut Tx) {
    if s.board.editing == Some(id) {
        return;
    }
    if !commit_editing(s) {
        return;
    }
    let Some(words) = s
        .store
        .canvas_items
        .iter()
        .find(|item| item.id == id)
        .and_then(editable_words)
    else {
        return;
    };
    let mut draft = TextEdit::new(words);
    draft.focused = true;
    s.board.draft = draft;
    s.board.editing = Some(id);
    s.board.selected.clear();
    s.board.pick = Some(id);
    tx.focus(format!("edit-{id}"), false);
}

/// Saves the words being typed on the canvas. False when they could not be saved: the editor
/// then stays open with them.
pub fn commit_editing(s: &mut App) -> bool {
    let Some(id) = s.board.editing.take() else {
        return true;
    };
    let draft = std::mem::take(&mut s.board.draft.text);
    s.board.draft.focused = false;
    let Some((kind, placement, old_text)) = s
        .store
        .canvas_items
        .iter()
        .find(|item| item.id == id)
        .map(|item| {
            (
                item.kind.clone(),
                CanvasPlacement {
                    x: item.x,
                    y: item.y,
                    w: item.w,
                    h: item.h,
                    text: item.text.clone(),
                    color: item.color.clone(),
                },
                item.text.clone(),
            )
        })
    else {
        return true;
    };
    // React removes a text item left empty, so it does not leave an invisible object behind.
    if kind == "text" && draft.trim().is_empty() {
        tools::delete(s, id);
        return true;
    }
    let Some(edited) = edited_text(&kind, &old_text, &draft) else {
        return true;
    };
    if edited == old_text {
        return true;
    }
    tools::before_set(s, &[id]);
    let saved = s.store.write(|connection| {
        vestra_core::update_canvas_item(
            connection,
            id,
            CanvasPlacement {
                text: edited,
                ..placement
            },
        )
    });
    if saved.is_none() {
        s.board.draft.text = draft;
        s.board.editing = Some(id);
    }
    saved.is_some()
}

fn edit_keys(s: &mut App, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if matches!(key.key, rune::Key::Escape) {
        let id = s.board.editing;
        if commit_editing(s)
            && let Some(id) = id
        {
            tx.focus(format!("item-{id}"), false);
        }
        return true;
    }
    false
}

fn canvas_keys(s: &mut App, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    // Text fields own Backspace while they are focused; without a selection it is plain typing.
    if s.board.editing.is_some()
        || s.board.draft.focused
        || s.board.words.focused
        || s.board.name.focused
    {
        return false;
    }
    if key.is_command('a') {
        select_all(s, tx);
        return true;
    }
    if key.is_command('c') {
        super::canvas_clipboard::copy(s, tx);
        return true;
    }
    if matches!(key.key, rune::Key::Escape) && s.board.pick.is_some() {
        clear_selection(s);
        return true;
    }
    let Some(id) = s.board.pick else { return false };
    if matches!(key.key, rune::Key::Backspace | rune::Key::Delete) {
        // Group movement does not implicitly authorize bulk destructive deletion.
        if s.board.selected.is_empty() { tools::delete(s, id); }
        else { s.board.tools.said = Some(t("Select one item to delete it.").to_owned()); }
        return true;
    }
    // The other keys belong to the toolbar when the keyboard stands there.
    if s.board.at != Some(id) && s.board.selected.is_empty() {
        return false;
    }
    let step = match key.key {
        rune::Key::Left => (-1.0, 0.0),
        rune::Key::Right => (1.0, 0.0),
        rune::Key::Up => (0.0, -1.0),
        rune::Key::Down => (0.0, 1.0),
        rune::Key::Escape => {
            clear_selection(s);
            return true;
        }
        rune::Key::Enter => {
            if !s.board.selected.is_empty() { return false; }
            let task = s
                .store
                .canvas_items
                .iter()
                .find(|item| item.id == id && item.kind == "task")
                .and_then(|item| item.text.trim().parse::<i64>().ok());
            match task {
                Some(task) => s.edit_task(task),
                None => start_editing(s, id, tx),
            }
            return true;
        }
        _ => return false,
    };
    nudge(s, id, step, key.mods.shift);
    true
}

/// How far an arrow key moves or stretches the picked item.
const NUDGE: f64 = 8.0;

/// Moves the picked item, with what it carries, one step; with Shift it changes its size.
fn nudge(s: &mut App, id: i64, (x, y): (f64, f64), resize: bool) {
    let Some(item) = s.store.canvas_items.iter().find(|item| item.id == id) else {
        return;
    };
    let (x, y) = (x * NUDGE, y * NUDGE);
    if resize {
        if item.kind == "stroke" || !s.board.selected.is_empty() {
            return;
        }
        let place = CanvasPlacement {
            x: item.x,
            y: item.y,
            w: (item.w + x).max(40.0),
            h: (height(item) + y).max(30.0),
            text: item.text.clone(),
            color: item.color.clone(),
        };
        tools::before_set(s, &[id]);
        s.store
            .write(|connection| vestra_core::update_canvas_item(connection, id, place));
        return;
    }
    let ids = moving(s, id);
    let moves: Vec<(i64, f64, f64)> = s
        .store
        .canvas_items
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(|item| (item.id, item.x + x, item.y + y))
        .collect();
    tools::before_move(s, &ids);
    s.store
        .write(|connection| vestra_core::move_canvas_items(connection, &moves));
}

fn editing_view(s: &App, item: &CanvasItem, k: &Kit) -> El {
    let z = s.board.zoom;
    let (w, h) = (item.w as f32 * z, height(item) as f32 * z);
    let editor = TextArea::new(&s.board.draft)
        .placeholder(t("Write here…"))
        .plain()
        .width(None)
        .auto_grow(1, 5)
        .return_inserts_newline(true)
        .on_edit(|s: &mut App| &mut s.board.draft)
        .on_submit(|s: &mut App, _| {
            commit_editing(s);
        })
        .on_key(edit_keys)
        .on_focus_change(|s: &mut App, focused, _| {
            if !focused {
                commit_editing(s);
            }
        })
        .build(k)
        .key(format!("edit-{}", item.id));
    match item.kind.as_str() {
        "sticky" => col()
            .size(w, h)
            .padding(14.0 * z)
            .radius(4.0 * z)
            .fill(paper(&item.color, k))
            .shadow(2.0, 5.0, Color::BLACK.alpha(if ui::theme().light { 0.14 } else { 0.25 }))
            .child(editor),
        "frame" => col()
            .size(w, h)
            .padding(10.0 * z)
            .radius(14.0 * z)
            .fill(ui::side())
            .border(1.0, k.c.border_base)
            .child(editor),
        "shape" => tools::shape_view_without_caption(item, w, h, z, k).child(
            el().absolute(0.0, 0.0)
                .size(w, h)
                .padding(10.0 * z)
                .center()
                .child(editor),
        ),
        "component" => col()
            .size(w, h)
            .padding(10.0 * z)
            .radius(8.0 * z)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_muted)
            .child(editor),
        _ => col().size(w, h).child(editor),
    }
}

fn item_view(s: &App, item: &CanvasItem, k: &Kit) -> Option<El> {
    if s.board.editing == Some(item.id) && editable_words(item).is_some() {
        return Some(editing_view(s, item, k));
    }
    let z = s.board.zoom;
    let (w, h) = (item.w as f32 * z, height(item) as f32 * z);
    let words = |size: f32, weight: f32, color: Color| {
        text(item.text.clone())
            .font(TextStyle::new(size * z, weight).lh(size * z * 1.4))
            .color(color)
            .wrap()
    };
    let view = match item.kind.as_str() {
        "sticky" => col()
            .size(w, h)
            .padding(14.0 * z)
            .radius(4.0 * z)
            .fill(paper(&item.color, k))
            .shadow(2.0, 5.0, Color::BLACK.alpha(if ui::theme().light { 0.14 } else { 0.25 }))
            .child(words(13.0, 500.0, k.c.text_base)),
        // A task card stores the task's id.
        "task" => {
            let task = item
                .text
                .trim()
                .parse()
                .ok()
                .and_then(|id| s.store.task(id));
            let title = task.map_or(item.text.clone(), |task| task.title.clone());
            let card = col()
                .size(w, h)
                .py(11.0 * z)
                .px(12.0 * z)
                .gap(7.0 * z)
                .radius(11.0 * z)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_base)
                .shadow(1.0, 2.0, Color::BLACK.alpha(if ui::theme().light {
                    0.08
                } else {
                    0.2
                }));
            let title = text(title)
                .font(face(13.0 * z, 500.0).lh(17.0 * z))
                .color(k.c.text_base)
                .w_full()
                .wrap();
            let Some(task) = task else {
                return Some(card.child(title));
            };
            let small = |words: String, weight: f32, ink: Color| {
                text(words).font(face(11.0 * z, weight)).color(ink)
            };
            let head = row()
                .w_full()
                .gap(7.0 * z)
                .center_y()
                .child(
                    icon(ui::status_icon(&task.status), 14.0 * z)
                        .color(ui::status_tone(&task.status)),
                )
                .child(small(format!("TSK-{:03}", task.id), 500.0, k.c.text_faint))
                .child(el().grow(1.0))
                .child(small(
                    ui::priority_label(&task.priority).to_owned(),
                    500.0,
                    ui::priority_tone(&task.priority).unwrap_or(k.c.text_faint),
                ));
            let project = s
                .store
                .projects
                .iter()
                .find(|project| Some(project.id) == task.project_id);
            let due = task.due_date.and_then(ui::day_of);
            let late = ui::is_open(task) && due.is_some_and(|day| day < ui::today());
            let mut foot = row().w_full().gap(7.0 * z).center_y();
            if let Some(project) = project {
                foot = foot
                    .child(
                        el().size(8.0 * z, 8.0 * z)
                            .radius(2.5 * z)
                            .fill(ui::solid(ui::project_tone(project.id, &project.color))),
                    )
                    .child(
                        small(project.name.clone(), 400.0, k.c.text_faint)
                            .truncate()
                            .grow(1.0)
                            .w(0.0),
                    );
            } else {
                foot = foot.child(el().grow(1.0));
            }
            if let Some(day) = due {
                foot = foot.child(small(
                    super::date_picker::short_day(day),
                    500.0,
                    if late {
                        k.c.danger.fg
                    } else {
                        k.c.text_faint
                    },
                ));
            }
            card.child(head)
                .child(title)
                .child(el().grow(1.0))
                .child(foot)
        }
        "frame" => {
            let mut frame = el()
                .size(w, h)
                .radius(14.0 * z)
                .fill(ui::side())
                .border(1.0, k.c.border_base);
            if !item.text.trim().is_empty() {
                let name = item.text.lines().next().unwrap_or("").to_owned();
                frame = frame.child(
                    row()
                        .absolute(12.0 * z, -11.0 * z)
                        .h(22.0 * z)
                        .max_w((w - 24.0 * z).max(24.0))
                        .px(9.0 * z)
                        .gap(6.0 * z)
                        .center_y()
                        .radius(7.0 * z)
                        .fill(k.c.layer_01)
                        .border(1.0, k.c.border_base)
                        .child(
                            el().size(6.0 * z, 6.0 * z)
                                .radius(3.0 * z)
                                .fill(ink(&item.color)),
                        )
                        .child(
                            text(name)
                                .font(face(12.0 * z, 500.0))
                                .color(k.c.text_base)
                                .truncate(),
                        ),
                );
            }
            frame
        }
        "text" => col().size(w, h).child(words(22.0, 500.0, ink(&item.color))),
        "shape" => tools::shape_view(item, w, h, z, k),
        // The item's size wins over the one saved in the payload: a resize only changes the item.
        "component" => {
            let mut element = parse_canvas_ui(&item.text)?;
            if item.w > 0.0 && item.h > 0.0 {
                (element.w, element.h) = (item.w, item.h);
            }
            mockup(&element, design_preset(&s.preset), z)
        }
        "stroke" => {
            let points: Vec<(f32, f32)> =
                serde_json::from_str::<Vec<(f32, f32)>>(&item.text).ok()?;
            let step = points.len().div_ceil(48).max(1);
            let kept: Vec<(f32, f32)> = points
                .iter()
                .step_by(step)
                .chain(points.last())
                .map(|point| (point.0 * z, point.1 * z))
                .collect();
            let mut stroke = el().size(w, h);
            for pair in kept.windows(2) {
                stroke = stroke.child(segment(pair[0], pair[1], 2.0, ink(&item.color)));
            }
            stroke
        }
        _ => return None,
    };
    Some(view)
}

/// Grid steps are snapped to quarter points so one small tile can be reused while panning.
pub(super) fn grid_step(raw: f32) -> (u32, f32) {
    let key = (raw * 4.0).round().max(80.0) as u32;
    (key, key as f32 / 4.0)
}

pub(super) fn grid_tile(key: u32) -> Pixels {
    thread_local! {
        static TILE: std::cell::RefCell<Option<((u32, bool), Pixels)>> = const { std::cell::RefCell::new(None) };
    }
    let light = ui::theme().light;
    let shade = if light { 0 } else { 255 };
    let key_of = (key, light);
    TILE.with(|cached| {
        if let Some((cached_key, tile)) = &*cached.borrow()
            && *cached_key == key_of
        {
            return tile.clone();
        }
        let size = key as usize;
        let mut rgba = vec![0; size * size * 4];
        // The tile draws at a quarter of its raster size, so these six raster pixels
        // land as the same 1.5-point dot the element grid drew.
        let center = 3.0;
        let radius = 3.0;
        for y in 0..size.min(7) {
            for x in 0..size.min(7) {
                let distance = ((x as f32 + 0.5 - center).powi(2)
                    + (y as f32 + 0.5 - center).powi(2))
                .sqrt();
                let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let at = (y * size + x) * 4;
                rgba[at] = shade;
                rgba[at + 1] = shade;
                rgba[at + 2] = shade;
                rgba[at + 3] = (34.0 * coverage).round() as u8;
            }
        }
        let tile = Pixels::from_rgba(key, key, rgba);
        *cached.borrow_mut() = Some((key_of, tile.clone()));
        tile
    })
}

fn board(s: &App, k: &Kit) -> El {
    let z = s.board.zoom;
    let position = |item: &CanvasItem| {
        let (dx, dy) = s
            .board
            .grab
            .as_ref()
            .filter(|grab| grab.0.contains(&item.id))
            .map_or((0.0, 0.0), |grab| (grab.1, grab.2));
        ((item.x + dx) as f32, (item.y + dy) as f32)
    };
    let mut surface = el()
        .key("board")
        .absolute(0.0, 0.0)
        .size(BOARD.0, BOARD.1)
        .focusable(true)
        .on_drag(drag_board)
        .on_wheel(wheel_zoom);
    // The dot grid thins out when zoomed far out. It draws as one repeating tile so
    // panning does not rebuild hundreds of tiny dot elements on every pointer move.
    let mut raw_step = 22.0 * z;
    while raw_step < 20.0 {
        raw_step *= 2.0;
    }
    let (tile_key, step) = grid_step(raw_step);
    let (y0, x0) = (
        s.board.pan.1.rem_euclid(step) - step,
        s.board.pan.0.rem_euclid(step) - step,
    );
    surface = surface.child(
        el().absolute(0.0, 0.0)
            .size(s.board.viewport.0, s.board.viewport.1)
            .pixels_wrap(
                &grid_tile(tile_key),
                [x0, y0, step, step],
                PixelsWrap::Repeat,
            ),
    );
    // Screens sit under the parts placed on them.
    let shell = |item: &&CanvasItem| {
        item.kind == "frame"
            || parse_canvas_ui(&item.text).is_some_and(|part| is_ui_shell(&part.kind))
    };
    let items = &s.store.canvas_items;
    let routes = canvas_link::routes(items, |item| {
        let sized = tools::sized(s, item);
        let item = sized.as_ref().unwrap_or(item);
        let (x, y) = position(item);
        (x, y, item.w as f32, height(item) as f32)
    });
    for item in items.iter().filter(|item| shell(item)).chain(
        items
            .iter()
            .filter(|item| !shell(item) && item.kind != "connector"),
    ) {
        let sized = tools::sized(s, item);
        let item = sized.as_ref().unwrap_or(item);
        let Some(view) = item_view(s, item, k) else {
            continue;
        };
        let (px, py) = position(item);
        let (x, y) = (s.board.pan.0 + px * z, s.board.pan.1 + py * z);
        let id = item.id;
        let mut holder = el()
            .key(format!("item-{id}"))
            .absolute(x, y)
            .role("button")
            .label(item_name(s, item))
            .focusable(true)
            // Tab walks through the items; the one it stands on is the one the keys act on.
            .on_focus_change(move |s: &mut App, focused, tx| {
                if focused {
                    s.board.at = Some(id);
                } else if s.board.at == Some(id) {
                    s.board.at = None;
                }
                if focused && s.board.editing.is_none() && !is_selected(s, id) && tx.focus_visible() {
                    pick(s, id);
                }
            })
            .child(view)
            .on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| drag_item(s, id, drag, tx));
        if editable_words(item).is_some() {
            holder = holder
                .on_double_press_tx(move |s: &mut App, tx: &mut Tx| start_editing(s, id, tx));
        }
        // A task card is a link to the task: one click selects it for moving,
        // a double click opens the details — the drag gesture owns the single press.
        if item.kind == "task" {
            if let Ok(task_id) = item.text.trim().parse::<i64>() {
                holder = holder.on_double_press(move |s: &mut App| s.edit_task(task_id));
            }
        }
        if is_selected(s, id) {
            holder = holder
                .radius(corner(item) * z)
                .border(1.5, k.c.text_base);
        }
        surface = surface.child(holder);
        if s.board.pick == Some(id) && s.board.selected.is_empty() && item.kind != "stroke" {
            let corner = (x + item.w as f32 * z, y + height(item) as f32 * z);
            surface = surface.child(tools::handle(id, corner, k));
        }
    }
    for route in routes {
        surface = surface.children(route.view(s.board.pan, z, k, s.board.pick == Some(route.id),
            s.board.tools.tool == Tool::Select && !s.board.erasing));
    }
    if let Some((from, to)) = s.board.marquee {
        surface = surface.child(el().key("canvas-marquee")
            .absolute(from.0.min(to.0), from.1.min(to.1))
            .size((from.0-to.0).abs().max(1.0), (from.1-to.1).abs().max(1.0))
            .fill(k.alpha(k.c.text_base, 0.07)).border(1.0, k.c.text_base).inert());
    }
    surface
}

/// The tool in hand, in solid ink.
fn hold(glyph: &'static rune::Icon, label: &str, on: bool, k: &Kit) -> El {
    if !on {
        return tool(glyph, label, false, k);
    }
    el().size(28.0, 28.0)
        .center()
        .radius(7.0)
        .fill(k.c.bg_contrast)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 15.0).color(k.c.text_contrast))
}

/// A floating bar over the board.
fn pop(k: &Kit) -> El {
    pop_on(row().center_y(), k)
}

pub(super) fn pop_on(base: El, k: &Kit) -> El {
    base.floating(k)
}

/// A notched mouse wheel zooms, while continuous trackpad, free-wheel and touch pans move
/// the board itself. Windows precision touchpads can arrive as fractional line deltas rather
/// than `precise` pixel deltas, so the continuous-device signal is `!notch` as well. Ctrl keeps
/// pinch/ctrl-wheel zooming even when the platform marks it precise.
pub(super) fn wheel_move(wheel: &WheelEvent) -> ((f32, f32), Option<f32>) {
    if wheel.mods.ctrl {
        return ((0.0, 0.0), Some((wheel.dy * 0.0015).exp()));
    }
    if wheel.precise || wheel.touch || !wheel.notch {
        return ((wheel.dx, wheel.dy), None);
    }
    (
        (wheel.dx, 0.0),
        (wheel.dy != 0.0).then(|| (wheel.dy * 0.0015).exp()),
    )
}

/// The wheel zooms at the pointer as in React, or pans the board on a trackpad.
pub fn wheel_zoom(s: &mut App, wheel: WheelEvent, tx: &mut Tx) -> bool {
    // A stroke being drawn keeps its points on screen until it lands, at the zoom it began at.
    if !s.board.tools.points.is_empty() {
        return true;
    }
    let ((dx, dy), zoom) = wheel_move(&wheel);
    s.board.pan = (s.board.pan.0 + dx, s.board.pan.1 + dy);
    if let Some(factor) = zoom {
        zoom_at(s, factor, (wheel.x, wheel.y));
    }
    tx.instant();
    true
}

/// Zooms by `factor` keeping the point under `at` put.
fn zoom_at(s: &mut App, factor: f32, at: (f32, f32)) {
    let before = s.board.zoom;
    s.board.zoom = (before * factor).clamp(0.05, 3.0);
    let ratio = s.board.zoom / before;
    s.board.pan = (
        at.0 - (at.0 - s.board.pan.0) * ratio,
        at.1 - (at.1 - s.board.pan.1) * ratio,
    );
}

fn zoom_by(s: &mut App, by: f32) {
    let (w, h) = s.board.room();
    zoom_at(s, 1.0 + by / s.board.zoom, (80.0 + w / 2.0, 64.0 + h / 2.0));
}

/// The corners of everything placed, in canvas units.
fn extent(s: &App) -> Option<(f64, f64, f64, f64)> {
    let placed = || {
        s.store
            .canvas_items
            .iter()
            .filter(|item| item.kind != "connector")
    };
    let left = placed().map(|item| item.x).fold(f64::INFINITY, f64::min);
    let top = placed().map(|item| item.y).fold(f64::INFINITY, f64::min);
    let right = placed()
        .map(|item| item.x + item.w.max(30.0))
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = placed()
        .map(|item| item.y + height(item))
        .fold(f64::NEG_INFINITY, f64::max);
    left.is_finite().then_some((left, top, right, bottom))
}

fn recolor(s: &mut App, hue: &'static str) {
    if s.board.pick.is_none() {
        s.board.tools.ink = hue;
        return;
    }
    let Some(item) = s
        .board
        .pick
        .and_then(|id| s.store.canvas_items.iter().find(|item| item.id == id))
    else {
        return;
    };
    let model = item.color.split_once(':').map(|parts| parts.1.to_owned());
    let placement = CanvasPlacement {
        x: item.x,
        y: item.y,
        w: item.w,
        h: item.h,
        text: item.text.clone(),
        color: model.map_or(hue.to_owned(), |model| format!("{hue}:{model}")),
    };
    let id = item.id;
    tools::before_set(s, &[id]);
    s.store
        .write(|connection| vestra_core::update_canvas_item(connection, id, placement));
}

fn minimap(s: &App, k: &Kit) -> Option<El> {
    let (left, top, right, bottom) = extent(s)?;
    let z = f64::from(s.board.zoom);
    // What the board shows, in canvas units.
    let view = (
        f64::from(-s.board.pan.0) / z,
        f64::from(-s.board.pan.1) / z,
        f64::from(s.board.viewport.0) / z,
        f64::from(s.board.viewport.1) / z,
    );
    let (min_x, min_y) = (left.min(view.0), top.min(view.1));
    let (wide, tall) = (
        right.max(view.0 + view.2) - min_x,
        bottom.max(view.1 + view.3) - min_y,
    );
    let pad = 8.0;
    let scale = ((150.0 - pad * 2.0) / wide).min((100.0 - pad * 2.0) / tall);
    let mut map = el()
        .size(150.0, 100.0)
        .radius(12.0)
        .clip_rounded(12.0)
        .floating(k)
        .label(t("Canvas minimap"));
    for item in s
        .store
        .canvas_items
        .iter()
        .filter(|item| item.kind != "connector")
    {
        let fill = match item.kind.as_str() {
            "frame" => k.c.layer_02,
            "task" => k.c.text_faint,
            _ if item.color.is_empty() || neutral(&item.color) => k.c.text_faint,
            _ => ink(&item.color),
        };
        map = map.child(
            el().absolute(
                (pad + (item.x - min_x) * scale) as f32,
                (pad + (item.y - min_y) * scale) as f32,
            )
            .size(
                (item.w.max(30.0) * scale).max(3.0) as f32,
                (height(item).max(24.0) * scale).max(2.0) as f32,
            )
            .radius(2.0)
            .fill(fill),
        );
    }
    Some(
        map.child(
            el().absolute(
                (pad + (view.0 - min_x) * scale) as f32,
                (pad + (view.1 - min_y) * scale) as f32,
            )
            .size((view.2 * scale) as f32, (view.3 * scale) as f32)
            .radius(4.0)
            .fill(k.c.text_base.alpha(0.08))
            .border(1.5, k.c.text_base),
        ),
    )
}

fn switcher(s: &App, k: &Kit) -> El {
    let name = s
        .store
        .canvases
        .iter()
        .find(|canvas| canvas.id == s.store.canvas)
        .map_or(t("Canvas").to_owned(), |canvas| canvas.name.clone());
    let mut side = col().gap(6.0).child(
        pop(k)
            .key("canvas-switch")
            .h(30.0)
            .px(10.0)
            .gap(6.0)
            .radius(9.0)
            .role("button")
            .label(t("Switch canvas"))
            .focusable(true)
            .child(text(name).font(face(13.0, 500.0)).color(k.c.text_base).truncate().max_w(230.0))
            .child(icon(&ui::CHEVRON_DOWN, 14.0).color(k.c.text_muted))
            .on_press(|s: &mut App| s.board.menu = !s.board.menu),
    );
    if s.board.menu {
        let mut list = col().w_full().gap(2.0);
        for canvas in &s.store.canvases {
            let id = canvas.id;
            let mut line = row()
                .key(format!("canvas-{id}"))
                .w_full()
                .h(30.0)
                .px(8.0)
                .center_y()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(canvas.name.clone())
                .focusable(true)
                .press_on_return()
                .child(
                    text(canvas.name.clone())
                        .font(face(13.0, 500.0))
                        .color(k.c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .on_press(move |s: &mut App| show_canvas(s, id));
            if id == s.store.canvas {
                line = line.fill(k.c.layer_02);
            }
            list = list.child(line);
        }
        // The list scrolls when the window is too low for it, so the field below stays in reach.
        let room = (s.board.viewport.1 as f32 - 120.0).max(96.0);
        let rows = s.store.canvases.len() as f32 * 32.0 - 2.0;
        let menu = col()
            .key("canvas-menu")
            .w(280.0)
            .padding(6.0)
            .gap(2.0)
            .radius(11.0)
            .floating(k)
            .child(list.h(rows.clamp(0.0, room)).scroll(rune::ScrollSpec::default()));
        side = side.child(
            menu.child(
                row().w_full().pt(4.0).child(
                    TextInput::new(&s.board.name)
                        .placeholder(t("New canvas name"))
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.board.name)
                        .on_submit(add_canvas)
                        .build(k),
                ),
            ),
        );
    }
    side
}

fn rail(s: &App, k: &Kit) -> El {
    let now = s.board.tools.tool;
    let plain = now == Tool::Select && !s.board.erasing;
    let step = |glyph: &'static rune::Icon, label: &str, ready: bool| {
        tool(glyph, label, false, k).opacity(if ready { 1.0 } else { 0.4 })
    };
    let fly = |which: Fly| {
        move |s: &mut App| {
            let open = s.board.tools.fly == Some(which);
            tools::pick_tool(s, Tool::Select);
            s.board.tools.fly = (!open).then_some(which);
        }
    };
    pop_on(col(), k)
        .padding(5.0)
        .gap(2.0)
        .radius(11.0)
        .child(
            hold(&ui::MOUSE, t("Select (Shift-drag for multiple, Ctrl+A for all)"), plain, k)
                .key("tool-select")
                .on_press(|s: &mut App| tools::pick_tool(s, Tool::Select)),
        )
        .child(
            tool(&ui::STICKY, t("Add sticky"), false, k)
                .key("tool-sticky")
                .on_press(|s: &mut App| add(s, "sticky", 180.0, 120.0, "")),
        )
        .child(
            tool(&ui::FRAME, t("Add frame"), false, k)
                .key("tool-frame")
                .on_press(|s: &mut App| add(s, "frame", 420.0, 280.0, "Frame")),
        )
        .child(
            tool(
                &ui::SQUARE_CHECK,
                t("Add task card"),
                s.board.tools.fly == Some(Fly::Task),
                k,
            )
            .key("tool-task")
            .on_press(fly(Fly::Task)),
        )
        .child(
            tool(&ui::TYPE, t("Text: click the canvas and type"), false, k)
                .key("tool-text")
                .on_press(|s: &mut App| add(s, "text", 220.0, 40.0, "Text")),
        )
        .child(
            hold(&ui::PEN, t("Freehand (pen)"), now == Tool::Pen, k)
                .key("tool-pen")
                .on_press(|s: &mut App| tools::pick_tool(s, Tool::Pen)),
        )
        .child(
            tool(
                &ui::MAXIMIZE,
                t("Add shape"),
                s.board.tools.fly == Some(Fly::Shape),
                k,
            )
            .key("tool-shape")
            .on_press(fly(Fly::Shape)),
        )
        .child(
            tool(
                &ui::ERASER,
                t("Eraser: click or drag across items"),
                s.board.erasing,
                k,
            )
            .key("tool-eraser")
            .on_press(|s: &mut App| {
                let on = !s.board.erasing;
                tools::pick_tool(s, Tool::Select);
                s.board.erasing = on;
            }),
        )
        .child(
            hold(&ui::LINK, t("Connect"), now == Tool::Link, k)
                .key("tool-link")
                .on_press(|s: &mut App| tools::pick_tool(s, Tool::Link)),
        )
        .child(
            step(&ui::UNDO, t("Undo"), !s.board.tools.undo.is_empty())
                .key("tool-undo")
                .on_press(tools::undo),
        )
        .child(
            step(&ui::REDO, t("Redo"), !s.board.tools.redo.is_empty())
                .key("tool-redo")
                .on_press(tools::redo),
        )
}

fn bottom(s: &App, k: &Kit) -> El {
    let pick = s.board.pick
        .filter(|_| s.board.selected.is_empty())
        .and_then(|id| s.store.canvas_items.iter().find(|item| item.id == id));
    let selected = selected_ids(s).len();
    let count = s
        .store
        .canvas_items
        .iter()
        .filter(|item| item.kind != "connector")
        .count();
    let pen = s.board.tools.tool == Tool::Pen;
    let note = match pick {
        _ if s.board.tools.said.is_some() => s.board.tools.said.clone().unwrap_or_default(),
        None if s.board.tools.tool == Tool::Link => t("Click two items to connect them").to_owned(),
        _ if selected > 1 => format!("{selected} {}", t("selected")),
        Some(_) => t("1 selected").to_owned(),
        None if count == 1 => format!("1 {}", t("item")),
        None => format!("{count} {}", t("items")),
    };
    let mut bar = pop(k)
        .py(4.0)
        .px(8.0)
        .gap(6.0)
        .radius(9.0)
        .child(text(note).font(face(12.0, 500.0)).color(k.c.text_faint).max_w(300.0).wrap());
    let tinted =
        pick.filter(|item| matches!(item.kind.as_str(), "sticky" | "text" | "shape" | "stroke"));
    if tinted.is_some() || (pick.is_none() && pen) {
        let now = tinted.map_or(s.board.tools.ink, |item| {
            item.color.split(':').next().unwrap_or("")
        });
        for hue in HUES {
            let mut swatch = el()
                .size(14.0, 14.0)
                .radius(99.0)
                .fill(ink(hue))
                .border(1.0, k.c.border_base);
            if now == hue {
                swatch = swatch.border(2.0, k.c.text_base);
            }
            bar = bar.child(
                el().key(format!("hue-{hue}"))
                    .size(24.0, 24.0)
                    .mx(-5.0)
                    .center()
                    .radius(99.0)
                    .role("button")
                    .label(format!("{} {}", t("Color"), t(hue)))
                    .focusable(true)
                    .press_on_return()
                    .on_press(move |s: &mut App| recolor(s, hue))
                    .child(swatch),
            );
        }
    }
    if pick.is_some_and(|item| matches!(item.kind.as_str(), "sticky" | "frame" | "text" | "connector")) {
        let link = pick.is_some_and(|item| item.kind == "connector");
        bar = bar
            .child(
                row().w(150.0).child(
                    TextInput::new(&s.board.words)
                        .placeholder(if link { t("Connector label") } else { t("Text of the selected item") })
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.board.words)
                        .on_submit(save_words)
                        .build(k).key("canvas-selected-text"),
                ),
            )
            .child(
                btn(None, t("Save text"), Look::Outline, true, k)
                    .key("save-words")
                    .on_press_tx(save_words),
            );
    }
    let id = pick.map(|item| item.id);
    let mut bin = tool(&ui::TRASH, t("Delete selected item"), false, k).key("delete-item");
    bin = match id {
        Some(id) => bin.on_press(move |s: &mut App| tools::delete(s, id)),
        None => bin.opacity(0.4),
    };
    bar.children((selected == 0 && pick.is_none() && count > 0).then(|| {
        btn(None, t("Select all"), Look::Outline, true, k)
            .key("canvas-select-all").on_press_tx(select_all)
    })).child(
        tool(&ui::COPY, t("Copy diagram to Notes or Canvas"), false, k)
            .key("canvas-copy-diagram").opacity(if selected > 0 { 1.0 } else { 0.4 })
            .on_press_tx(super::canvas_clipboard::copy)
    ).child(
        tool(&ui::DOWNLOAD, t("Paste editable diagram"), false, k)
            .key("canvas-paste-diagram").on_press_tx(super::canvas_clipboard::request)
    ).child(
        btn(None, t("Auto layout"), Look::Outline, true, k)
            .key("auto-layout")
            .on_press(tools::auto_layout),
    )
    .child(bin)
}

fn zoom_bar(s: &App, k: &Kit) -> El {
    pop(k)
        .py(4.0)
        .px(6.0)
        .gap(2.0)
        .radius(9.0)
        .child(
            tool(&ui::MINIMIZE, t("Zoom out"), false, k)
                .key("zoom-out")
                .on_press(|s: &mut App| zoom_by(s, -0.15)),
        )
        .child(
            el().w(40.0).center().child(
                text(format!("{:.0}%", s.board.zoom * 100.0))
                    .font(face(12.0, 500.0))
                    .color(k.c.text_base),
            ),
        )
        .child(
            tool(&ui::PLUS, t("Zoom in"), false, k)
                .key("zoom-in")
                .on_press(|s: &mut App| zoom_by(s, 0.15)),
        )
        .child(
            tool(&ui::DOWNLOAD, t("Download PNG"), false, k)
                .key("export-png")
                .on_press_tx(|s: &mut App, tx| tools::export(s, "png", tx)),
        )
        .child(
            el().key("export-svg")
                .size(28.0, 28.0)
                .center()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(t("Download SVG"))
                .focusable(true)
                .press_on_return()
                .on_press_tx(|s: &mut App, tx| tools::export(s, "svg", tx))
                .child(text("SVG").font(face(11.0, 500.0)).color(k.c.text_muted)),
        )
        .child(
            tool(&ui::FIT, t("Fit to screen"), false, k)
                .key("zoom-fit")
                .on_press(fit),
        )
}

/// Room for the board on any window; the page clips it.
pub(super) const BOARD: (f32, f32) = (4000.0, 2400.0);

fn workflow_toggle(s: &App, k: &Kit) -> El {
    row().absolute(0.0, 12.0).w_full().pr(14.0)
        .child(el().grow(1.0))
        .child(btn(None, if s.board.workflow.active {"Diagram"} else {"Workflow"}, Look::Outline, true, k)
            .key("workflow-mode").on_press_tx(super::canvas_workflow_view::toggle))
}
pub fn canvas(s: &App, k: &Kit) -> El {
    if s.board.workflow.active {
        return el().key("canvas-workflow").w_full().h_full().clip_rounded(0.0)
            .on_layout(|s: &mut App, rect| s.board.viewport = (rect[2], rect[3]))
            .child(super::canvas_workflow_view::view(s,k))
            .child(workflow_toggle(s,k))
            .child(el().absolute(14.0,12.0).child(switcher(s,k)));
    }
    let mut right = col().items_end().gap(10.0);
    if let Some(map) = minimap(s, k) {
        right = right.child(map);
    }
    let floor = row()
        .w_full()
        .items_end()
        .child(el().w(150.0))
        .child(col().grow(1.0).items_center().child(bottom(s, k)))
        .child(right.child(zoom_bar(s, k)));
    el().key("canvas")
        .on_key_preview(canvas_keys)
        .on_layout(|s: &mut App, rect| {
            let first = s.board.viewport.0 == 0.0;
            s.board.viewport = (rect[2], rect[3]);
            if first {
                fit(s);
            }
        })
        .w_full()
        .h_full()
        .clip_rounded(0.0)
        .child(board(s, k))
        .children(tools::pen_layer(s))
        .child(
            row()
                .absolute(14.0, 0.0)
                .h_full()
                .center_y()
                .gap(8.0)
                .child(rail(s, k))
                .children(tools::flyout(s, k)),
        )
        .child(
            col()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .px(14.0)
                .pb(14.0)
                .child(el().grow(1.0))
                .child(floor),
        )
        .child(workflow_toggle(s,k))
        // Last, so its open menu lies over the tools.
        .child(el().absolute(14.0, 12.0).child(switcher(s, k)))
}

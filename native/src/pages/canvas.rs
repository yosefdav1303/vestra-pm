//! Canvas: a pannable board of stickies, frames, text, shapes, strokes, connectors and
//! UI mockups, stored in the same rows the React canvas uses.

use rune::{Color, Drag, El, Phase, TextEdit, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SelectOption, TextInput};
use vestra_core::{
    CanvasItem, CanvasPlacement, DESIGN_PRESETS, design_preset, is_ui_shell, parse_canvas_ui,
};

use super::mockup::mockup;
use crate::i18n::t;
use crate::ui::{self, rgb};
use crate::{App, select};

pub const PRESET_SETTING: &str = "canvas.design_preset";
const BOARD_HEIGHT: f32 = 640.0;
const ZOOMS: [f32; 6] = [0.25, 0.4, 0.6, 0.8, 1.0, 1.5];

pub struct Board {
    pub pan: (f32, f32),
    pan_from: (f32, f32),
    pub zoom: f32,
    pub pick: Option<i64>,
    /// The items being dragged and how far, in canvas units.
    grab: Option<(Vec<i64>, f64, f64)>,
    pub name: TextEdit,
    pub words: TextEdit,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            pan: (24.0, 24.0),
            pan_from: (0.0, 0.0),
            zoom: 1.0,
            pick: None,
            grab: None,
            name: TextEdit::new(""),
            words: TextEdit::new(""),
        }
    }
}

/// Shows a canvas from its top-left item, zoomed out far enough to see a whole mockup.
pub fn show_canvas(s: &mut App, id: i64) {
    s.store.canvas = id;
    s.store.reload();
    let placed = || {
        s.store
            .canvas_items
            .iter()
            .filter(|item| item.kind != "connector")
    };
    let left = placed().map(|item| item.x).fold(f64::INFINITY, f64::min);
    let top = placed().map(|item| item.y).fold(f64::INFINITY, f64::min);
    let wide = placed().map(|item| item.x + item.w).fold(0.0, f64::max) - left;
    let zoom = ZOOMS
        .iter()
        .rev()
        .copied()
        .find(|zoom| wide as f32 * zoom <= 900.0)
        .unwrap_or(ZOOMS[0]);
    let pan = if left.is_finite() {
        (24.0 - left as f32 * zoom, 24.0 - top as f32 * zoom)
    } else {
        (24.0, 24.0)
    };
    s.board = Board {
        pan,
        zoom: if left.is_finite() { zoom } else { 1.0 },
        ..Board::default()
    };
}

/// Sticky colors as `canvas.tsx` draws them; a model suffix (`amber:round`) is ignored.
fn ink(color: &str) -> Color {
    rgb(match color.split(':').next().unwrap_or("") {
        "emerald" => "#34d399",
        "red" => "#f87171",
        "blue" => "#60a5fa",
        "violet" => "#a78bfa",
        "pink" => "#f472b6",
        "orange" => "#fb923c",
        "zinc" | "slate" => "#d4d4d8",
        _ => "#fbbf24",
    })
}

fn height(item: &CanvasItem) -> f64 {
    if item.h > 0.0 {
        return item.h;
    }
    match item.kind.as_str() {
        "text" => 36.0,
        "frame" => 110.0,
        _ => 84.0,
    }
}

fn segment(from: (f32, f32), to: (f32, f32), thick: f32, color: Color) -> El {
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

fn drag_item(s: &mut App, id: i64, drag: &mut Drag, tx: &mut Tx) {
    let zoom = f64::from(s.board.zoom);
    let moved = (f64::from(drag.dx) / zoom, f64::from(drag.dy) / zoom);
    match drag.phase {
        Phase::Down => {
            let plain = s
                .store
                .canvas_items
                .iter()
                .find(|item| item.id == id)
                .filter(|item| matches!(item.kind.as_str(), "sticky" | "frame" | "text"));
            s.board.words = TextEdit::new(plain.map_or(String::new(), |item| item.text.clone()));
            s.board.pick = Some(id);
        }
        Phase::Move => {
            s.board.grab = Some((carried(s, id), moved.0, moved.1));
            tx.instant();
        }
        Phase::Up => {
            s.board.grab = None;
            if !drag.cancelled() && moved != (0.0, 0.0) {
                // Read again first: the desktop app may have moved or deleted items since.
                s.store.reload();
                let ids = carried(s, id);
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
                s.store
                    .write(|connection| vestra_core::move_canvas_items(connection, &moves));
            }
        }
    }
}

fn drag_board(s: &mut App, drag: &mut Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {
            s.board.pan_from = s.board.pan;
            s.board.pick = None;
        }
        Phase::Move => {
            s.board.pan = (s.board.pan_from.0 + drag.dx, s.board.pan_from.1 + drag.dy);
            tx.instant();
        }
        Phase::Up if drag.cancelled() => s.board.pan = s.board.pan_from,
        Phase::Up => {}
    }
}

fn add(s: &mut App, kind: &str, w: f64, h: f64, words: &str) {
    let zoom = s.board.zoom;
    let (x, y) = (
        f64::from((80.0 - s.board.pan.0) / zoom).round(),
        f64::from((80.0 - s.board.pan.1) / zoom).round(),
    );
    let placement = CanvasPlacement {
        x,
        y,
        w,
        h,
        text: words.to_owned(),
        color: "amber".into(),
    };
    let canvas = s.store.canvas;
    let (kind, words) = (kind.to_owned(), words.to_owned());
    if let Some(item) = s.store.write(|connection| {
        vestra_core::create_canvas_item(connection, canvas, kind, placement, None, None)
    }) {
        s.board.pick = Some(item.id);
        s.board.words = TextEdit::new(words);
    }
}

fn add_canvas(s: &mut App, _: &mut Tx) {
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
        text: s.board.words.text.clone(),
        color: item.color.clone(),
    };
    let id = item.id;
    s.store
        .write(|connection| vestra_core::update_canvas_item(connection, id, placement));
}

fn item_view(s: &App, item: &CanvasItem, k: &Kit) -> Option<El> {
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
            .padding(10.0 * z)
            .radius(6.0 * z)
            .fill(ink(&item.color))
            .child(words(13.0, 500.0, rgb("#1c1917"))),
        // A task card stores the task's id.
        "task" => {
            let title = item
                .text
                .trim()
                .parse()
                .ok()
                .and_then(|id| s.store.task(id))
                .map_or(item.text.clone(), |task| task.title.clone());
            ui::card(k).size(w, h).padding(10.0 * z).child(
                text(title)
                    .font(TextStyle::new(13.0 * z, 500.0).lh(18.2 * z))
                    .color(k.c.text_base)
                    .wrap(),
            )
        }
        "frame" => col()
            .size(w, h)
            .padding(10.0 * z)
            .radius(8.0 * z)
            .border(1.0, k.c.border_base)
            .child(words(12.0, 600.0, k.c.text_muted)),
        "text" => col().size(w, h).child(words(15.0, 500.0, ink(&item.color))),
        "shape" => {
            let round = if item.text.contains("ellipse") {
                w.min(h) / 2.0
            } else {
                6.0 * z
            };
            el().size(w, h).radius(round).border(2.0, ink(&item.color))
        }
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

fn board(s: &App, k: &Kit) -> El {
    let z = s.board.zoom;
    let at = |item: &CanvasItem| {
        let (dx, dy) = s
            .board
            .grab
            .as_ref()
            .filter(|grab| grab.0.contains(&item.id))
            .map_or((0.0, 0.0), |grab| (grab.1, grab.2));
        (
            s.board.pan.0 + (item.x + dx) as f32 * z,
            s.board.pan.1 + (item.y + dy) as f32 * z,
        )
    };
    let mut surface = el()
        .key("board")
        .w_full()
        .h(BOARD_HEIGHT)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .on_drag(drag_board);
    // Screens sit under the parts placed on them.
    let shell = |item: &&CanvasItem| {
        item.kind == "frame"
            || parse_canvas_ui(&item.text).is_some_and(|part| is_ui_shell(&part.kind))
    };
    let items = &s.store.canvas_items;
    for item in items
        .iter()
        .filter(|item| shell(item))
        .chain(items.iter().filter(|item| !shell(item)))
    {
        if item.kind == "connector" {
            let end = |id: Option<i64>| {
                let other = items.iter().find(|other| Some(other.id) == id)?;
                let (x, y) = at(other);
                Some((
                    x + other.w as f32 * z / 2.0,
                    y + height(other) as f32 * z / 2.0,
                ))
            };
            if let (Some(from), Some(to)) = (end(item.from_id), end(item.to_id)) {
                surface = surface
                    .child(segment(from, to, 1.5, k.c.icon_faint).key(format!("item-{}", item.id)));
            }
            continue;
        }
        let Some(view) = item_view(s, item, k) else {
            continue;
        };
        let (x, y) = at(item);
        let id = item.id;
        let mut holder = el()
            .key(format!("item-{id}"))
            .absolute(x, y)
            .child(view)
            .on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| drag_item(s, id, drag, tx));
        if s.board.pick == Some(id) {
            holder = holder.radius(4.0).border(1.5, k.c.warning.fg);
        }
        surface = surface.child(holder);
    }
    surface
}

pub fn canvas(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    let current = s.store.canvas.to_string();
    let canvases = s
        .store
        .canvases
        .iter()
        .map(|canvas| SelectOption::new(canvas.id.to_string(), canvas.name.clone()))
        .collect();
    let presets = DESIGN_PRESETS
        .iter()
        .map(|preset| SelectOption::new(preset.id, preset.name))
        .collect();
    let button = |name: &'static str, press: fn(&mut App)| {
        Button::new(t(name))
            .variant(ButtonVariant::Outline)
            .on_press(press)
            .build(k)
            .key(name)
    };
    let zoom = |by: isize| {
        move |s: &mut App| {
            let index = ZOOMS
                .iter()
                .position(|zoom| *zoom >= s.board.zoom)
                .unwrap_or(ZOOMS.len() - 1) as isize;
            s.board.zoom = ZOOMS[(index + by).clamp(0, ZOOMS.len() as isize - 1) as usize];
        }
    };
    // A selection only counts while its item is on the canvas being shown.
    let pick = s
        .board
        .pick
        .filter(|id| s.store.canvas_items.iter().any(|item| item.id == *id));
    let mut tools = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            select(s, "canvas", canvases, Some(&current), |s, value| {
                show_canvas(s, value.parse().unwrap_or(1))
            })
            .build(k, layer),
        )
        .child(button("Add sticky", |s| add(s, "sticky", 160.0, 110.0, "")))
        .child(button("Add frame", |s| {
            add(s, "frame", 420.0, 280.0, "Frame")
        }))
        .child(button("Add text", |s| add(s, "text", 220.0, 36.0, "Text")))
        .child(el().grow(1.0))
        .child(ui::label(t("Design preset"), k))
        .child(
            select(s, "preset", presets, Some(&s.preset), |s, value| {
                s.preset = value.to_owned();
                s.store.write(|connection| {
                    vestra_core::write_setting(connection, PRESET_SETTING, value)
                });
            })
            .build(k, layer),
        )
        .child(
            Button::new("−")
                .variant(ButtonVariant::Outline)
                .on_press(zoom(-1))
                .build(k)
                .key("zoom-out"),
        )
        .child(ui::label(format!("{:.0}%", s.board.zoom * 100.0), k))
        .child(
            Button::new("+")
                .variant(ButtonVariant::Outline)
                .on_press(zoom(1))
                .build(k)
                .key("zoom-in"),
        );
    if let Some(id) = pick {
        tools = tools.child(
            Button::new(t("Delete item"))
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut App| {
                    s.store
                        .write(|connection| vestra_core::delete_canvas_item(connection, id));
                    s.board.pick = None;
                })
                .build(k)
                .key("delete-item"),
        );
    }
    let editable = pick
        .and_then(|id| s.store.canvas_items.iter().find(|item| item.id == id))
        .is_some_and(|item| matches!(item.kind.as_str(), "sticky" | "frame" | "text"));
    let second = if editable {
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                row().grow(1.0).child(
                    TextInput::new(&s.board.words)
                        .placeholder(t("Text of the selected item"))
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.board.words)
                        .on_submit(save_words)
                        .build(k),
                ),
            )
            .child(
                Button::new(t("Save text"))
                    .variant(ButtonVariant::Outline)
                    .on_press_tx(save_words)
                    .build(k)
                    .key("save-words"),
            )
    } else {
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                row().grow(1.0).child(
                    TextInput::new(&s.board.name)
                        .placeholder(t("New canvas name"))
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.board.name)
                        .on_submit(add_canvas)
                        .build(k),
                ),
            )
            .child(
                Button::new(t("Add canvas"))
                    .variant(ButtonVariant::Outline)
                    .on_press_tx(add_canvas)
                    .build(k)
                    .key("add-canvas"),
            )
    };
    body.child(tools)
        .child(second)
        .child(board(s, k))
        .child(ui::label(
            t("Drag the board to pan, drag an item to move it"),
            k,
        ))
}

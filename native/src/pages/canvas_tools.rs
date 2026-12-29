//! Canvas tools: pen strokes, connectors, undo and redo, resizing, shapes, auto layout
//! and export.

use std::collections::HashMap;
use std::io::{self, Write};
use std::path::PathBuf;

use super::canvas_layout::{Caption, arrange, sized_node};
use rune::{Drag, El, Phase, Tx, col, el, row, text};
use rune_kit::Kit;
use vestra_core::{CanvasBounds, CanvasItem, CanvasPlacement};

use super::canvas::{BOARD, add, height, ink, ink_hex, neutral, pop_on, segment};
use super::parts::face;
use crate::App;
use crate::i18n::t;
use crate::ui;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pen,
    Link,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fly {
    Shape,
    Task,
}

/// One item as it was, kept so a step can put it back.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub id: i64,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub color: String,
    pub from_id: Option<i64>,
    pub to_id: Option<i64>,
}

/// What undoing does: delete what was made, bring back what was deleted, or write the
/// earlier values.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Create(i64),
    CreateMany(Vec<i64>),
    Move(Vec<(i64, f64, f64)>),
    Delete(Vec<Saved>),
    Set(Vec<Saved>),
    Layout(Vec<CanvasBounds>),
}

pub struct Tools {
    pub tool: Tool,
    pub fly: Option<Fly>,
    pub ink: &'static str,
    /// The stroke being drawn, in board points.
    pub points: Vec<(f32, f32)>,
    pub link_from: Option<i64>,
    /// The item being resized and how much wider and taller, in canvas units.
    pub resize: Option<(i64, f64, f64)>,
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
    pub said: Option<String>,
}

impl Default for Tools {
    fn default() -> Self {
        Tools {
            tool: Tool::Select,
            fly: None,
            ink: "amber",
            points: Vec::new(),
            link_from: None,
            resize: None,
            undo: Vec::new(),
            redo: Vec::new(),
            said: None,
        }
    }
}

fn saved(item: &CanvasItem) -> Saved {
    Saved {
        id: item.id,
        kind: item.kind.clone(),
        x: item.x,
        y: item.y,
        w: item.w,
        h: item.h,
        text: item.text.clone(),
        color: item.color.clone(),
        from_id: item.from_id,
        to_id: item.to_id,
    }
}

fn placement(item: &Saved) -> CanvasPlacement {
    CanvasPlacement {
        x: item.x,
        y: item.y,
        w: item.w,
        h: item.h,
        text: item.text.clone(),
        color: item.color.clone(),
    }
}

/// A restored item gets a new id; every step that named the old one follows it.
pub fn remap(steps: &mut [Step], old: i64, new: i64) {
    let swap = |id: &mut i64| {
        if *id == old {
            *id = new;
        }
    };
    for step in steps {
        match step {
            Step::Create(id) => swap(id),
            Step::CreateMany(ids) => ids.iter_mut().for_each(swap),
            Step::Move(positions) => positions.iter_mut().for_each(|(id, _, _)| swap(id)),
            Step::Layout(nodes) => {
                for node in nodes {
                    swap(&mut node.id);
                }
            }
            Step::Delete(items) | Step::Set(items) => {
                for item in items {
                    swap(&mut item.id);
                    for end in [&mut item.from_id, &mut item.to_id].into_iter().flatten() {
                        swap(end);
                    }
                }
            }
        }
    }
}

fn push(s: &mut App, step: Step) {
    let tools = &mut s.board.tools;
    tools.undo.push(step);
    if tools.undo.len() > 100 {
        tools.undo.remove(0);
    }
    tools.redo.clear();
    tools.said = None;
}

pub fn made(s: &mut App, id: i64) {
    push(s, Step::Create(id));
}
pub(super) fn made_many(s: &mut App, ids: Vec<i64>) {
    if !ids.is_empty() { push(s, Step::CreateMany(ids)); }
}

/// The item and the connectors that go with it when it is deleted.
fn with_links(s: &App, id: i64) -> Vec<Saved> {
    let items = &s.store.canvas_items;
    items
        .iter()
        .filter(|item| item.id == id)
        .chain(
            items.iter().filter(|item| {
                item.id != id && (item.from_id == Some(id) || item.to_id == Some(id))
            }),
        )
        .map(saved)
        .collect()
}

pub fn delete(s: &mut App, id: i64) {
    let gone = with_links(s, id);
    if s.store
        .write(|connection| vestra_core::delete_canvas_item(connection, id))
        .is_some()
    {
        push(s, Step::Delete(gone));
    }
    if s.board.editing == Some(id) {
        s.board.editing = None;
        s.board.draft.focused = false;
    }
    super::canvas::clear_selection(s);
}

/// Call before writing new values to these items.
pub fn before_set(s: &mut App, ids: &[i64]) {
    let now: Vec<Saved> = s
        .store
        .canvas_items
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(saved)
        .collect();
    if !now.is_empty() {
        push(s, Step::Set(now));
    }
}

/// Moving a selection touches positions only, including when undone after a caption
/// or colour changed elsewhere. The bounds and text are never restored from stale snapshots.
pub(super) fn before_move(s: &mut App, ids: &[i64]) {
    let now: Vec<_> = s.store.canvas_items.iter().filter(|item| ids.contains(&item.id))
        .map(|item| (item.id, item.x, item.y)).collect();
    if !now.is_empty() { push(s, Step::Move(now)); }
}
/// Carries a step out and returns the step that reverses it.
fn apply(s: &mut App, step: Step) -> Option<Step> {
    match step {
        Step::Layout(nodes) => restore_layout(s, &nodes),
        Step::Move(positions) => {
            s.store.reload();
            let now: Vec<_> = positions.iter().filter_map(|(id, _, _)| s.store.canvas_items.iter()
                .find(|item| item.id == *id).map(|item| (item.id, item.x, item.y))).collect();
            if now.len() != positions.len() { return None; }
            s.store.write(|db| vestra_core::move_canvas_items(db, &positions))?;
            Some(Step::Move(now))
        }
        Step::Create(id) => {
            let gone = with_links(s, id);
            s.store.write(|connection| vestra_core::delete_canvas_item(connection, id))?;
            super::canvas::clear_selection(s);
            Some(Step::Delete(gone))
        }
        Step::CreateMany(ids) => {
            let gone: Vec<_> = s.store.canvas_items.iter().filter(|item| ids.contains(&item.id)
                || item.from_id.is_some_and(|id| ids.contains(&id)) || item.to_id.is_some_and(|id| ids.contains(&id)))
                .map(saved).collect();
            if gone.is_empty() { return None; }
            s.store.write(|db| {
                let db = db.transaction().map_err(|error| error.to_string())?;
                for item in gone.iter().filter(|item| item.kind == "connector")
                    .chain(gone.iter().filter(|item| item.kind != "connector")) {
                    vestra_core::delete_canvas_item(&db, item.id)?;
                }
                db.commit().map_err(|error| error.to_string())
            })?;
            super::canvas::clear_selection(s);
            Some(Step::Delete(gone))
        }
        Step::Delete(items) => {
            let canvas = s.store.canvas;
            let first = items.first()?.id;
            let count = items.iter().filter(|item| item.kind != "connector").count();
            let ids = s.store.write(|db| {
                let db = db.transaction().map_err(|error| error.to_string())?;
                let mut ids: HashMap<i64, i64> = HashMap::new();
                for item in items.iter().filter(|item| item.kind != "connector")
                    .chain(items.iter().filter(|item| item.kind == "connector")) {
                    let end = |id: Option<i64>| id.map(|id| ids.get(&id).copied().unwrap_or(id));
                    let (from, to) = (end(item.from_id), end(item.to_id));
                    let new = vestra_core::create_canvas_item(&db, canvas, item.kind.clone(), placement(item), from, to)?;
                    ids.insert(item.id, new.id);
                }
                db.commit().map_err(|error| error.to_string())?;
                Ok(ids)
            })?;
            for (old, new) in &ids {
                remap(&mut s.board.tools.undo, *old, *new);
                remap(&mut s.board.tools.redo, *old, *new);
            }
            if count > 1 || count == 0 && ids.len() > 1 {
                Some(Step::CreateMany(ids.values().copied().collect()))
            } else {
                ids.get(&first).copied().map(Step::Create)
            }
        }
        Step::Set(items) => {
            let ids: Vec<i64> = items.iter().map(|item| item.id).collect();
            let now: Vec<Saved> = s
                .store
                .canvas_items
                .iter()
                .filter(|item| ids.contains(&item.id))
                .map(saved)
                .collect();
            for item in &items {
                let (id, place) = (item.id, placement(item));
                s.store
                    .write(|connection| vestra_core::update_canvas_item(connection, id, place));
            }
            Some(Step::Set(now))
        }
    }
}

pub fn undo(s: &mut App) {
    if let Some(step) = s.board.tools.undo.pop() {
        if let Some(back) = apply(s, step.clone()) { s.board.tools.redo.push(back); }
        else { s.board.tools.undo.push(step); }
    }
}

pub fn redo(s: &mut App) {
    if let Some(step) = s.board.tools.redo.pop() {
        if let Some(back) = apply(s, step.clone()) { s.board.tools.undo.push(back); }
        else { s.board.tools.redo.push(step); }
    }
}

pub fn pick_tool(s: &mut App, tool: Tool) {
    if tool != Tool::Select && !s.board.selected.is_empty() { super::canvas::clear_selection(s); }
    let tools = &mut s.board.tools;
    tools.tool = if tools.tool == tool {
        Tool::Select
    } else {
        tool
    };
    (tools.fly, tools.link_from) = (None, None);
    tools.points.clear();
    s.board.erasing = false;
}

/// The first press picks where the connector starts, the second where it ends.
pub fn link(s: &mut App, id: i64) {
    s.board.selected.clear();
    let kind = |id: i64| s.store.canvas_items.iter().find(|item| item.id == id).map(|item| item.kind.as_str());
    // A pen stroke has no edge to tie a line to.
    if matches!(kind(id), Some("stroke" | "connector")) {
        return;
    }
    let Some(from) = s.board.tools.link_from.take() else {
        s.board.tools.link_from = Some(id);
        s.board.pick = Some(id);
        return;
    };
    s.board.pick = None;
    let linked = s.store.canvas_items.iter().any(|item| {
        item.kind == "connector"
            && [(from, id), (id, from)].contains(&(item.from_id.unwrap_or(0), item.to_id.unwrap_or(0)))
    });
    if from == id || linked {
        return;
    }
    let canvas = s.store.canvas;
    let place = CanvasPlacement {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
        text: String::new(),
        color: String::new(),
    };
    if let Some(item) = s.store.write(|connection| {
        vestra_core::create_canvas_item(
            connection,
            canvas,
            "connector".into(),
            place,
            Some(from),
            Some(id),
        )
    }) {
        made(s, item.id);
    }
}

/// Where a stroke sits and its points relative to that box, as the React canvas saves them.
pub fn stroke_box(points: &[(f64, f64)]) -> Option<(f64, f64, f64, f64, String)> {
    if points.len() < 2 {
        return None;
    }
    const PAD: f64 = 4.0;
    let low = |pick: fn(&(f64, f64)) -> f64| points.iter().map(pick).fold(f64::INFINITY, f64::min);
    let high =
        |pick: fn(&(f64, f64)) -> f64| points.iter().map(pick).fold(f64::NEG_INFINITY, f64::max);
    let (left, top) = (low(|point| point.0), low(|point| point.1));
    let inside: Vec<(f64, f64)> = points
        .iter()
        .map(|point| {
            (
                ((point.0 - left + PAD) * 10.0).round() / 10.0,
                ((point.1 - top + PAD) * 10.0).round() / 10.0,
            )
        })
        .collect();
    Some((
        (left - PAD).round(),
        (top - PAD).round(),
        (high(|point| point.0) - left + PAD * 2.0).round(),
        (high(|point| point.1) - top + PAD * 2.0).round(),
        serde_json::to_string(&inside).ok()?,
    ))
}

fn draw(s: &mut App, drag: &mut Drag, tx: &mut Tx) {
    let at = (drag.x, drag.y);
    match drag.phase {
        Phase::Down => {
            s.board.tools.points = vec![at];
            s.board.pick = None;
        }
        Phase::Move => {
            let far = s
                .board
                .tools
                .points
                .last()
                .is_none_or(|last| (last.0 - at.0).hypot(last.1 - at.1) >= 2.0);
            if far {
                s.board.tools.points.push(at);
                tx.instant();
            }
        }
        Phase::Up => {
            let points = std::mem::take(&mut s.board.tools.points);
            if drag.cancelled() {
                return;
            }
            let (pan, zoom) = (s.board.pan, s.board.zoom);
            let placed: Vec<(f64, f64)> = points
                .iter()
                .map(|point| {
                    (
                        f64::from((point.0 - pan.0) / zoom),
                        f64::from((point.1 - pan.1) / zoom),
                    )
                })
                .collect();
            let Some((x, y, w, h, text)) = stroke_box(&placed) else {
                return;
            };
            let place = CanvasPlacement {
                x,
                y,
                w,
                h,
                text,
                color: s.board.tools.ink.to_owned(),
            };
            let canvas = s.store.canvas;
            if let Some(item) = s.store.write(|connection| {
                vestra_core::create_canvas_item(
                    connection,
                    canvas,
                    "stroke".into(),
                    place,
                    None,
                    None,
                )
            }) {
                made(s, item.id);
            }
        }
    }
}

/// Sits over the board while the pen is on, so a stroke can start on top of an item.
pub fn pen_layer(s: &App) -> Option<El> {
    if s.board.tools.tool != Tool::Pen {
        return None;
    }
    let mut layer = el()
        .key("pen-layer")
        .absolute(0.0, 0.0)
        .size(BOARD.0, BOARD.1)
        .on_drag(draw)
        .on_wheel(super::canvas::wheel_zoom);
    let color = ink(s.board.tools.ink);
    for pair in s.board.tools.points.windows(2) {
        layer = layer.child(segment(pair[0], pair[1], 2.5, color));
    }
    Some(layer)
}

/// The item with the size it has while its corner is being dragged.
pub fn sized(s: &App, item: &CanvasItem) -> Option<CanvasItem> {
    let (_, dw, dh) = s.board.tools.resize.filter(|grab| grab.0 == item.id)?;
    Some(CanvasItem {
        id: item.id,
        kind: item.kind.clone(),
        x: item.x,
        y: item.y,
        w: (item.w + dw).max(40.0),
        h: (height(item) + dh).max(24.0),
        text: item.text.clone(),
        color: item.color.clone(),
        from_id: item.from_id,
        to_id: item.to_id,
        updated_at: item.updated_at,
    })
}

fn resize(s: &mut App, id: i64, drag: &mut Drag, tx: &mut Tx) {
    let zoom = f64::from(s.board.zoom);
    match drag.phase {
        Phase::Down => {}
        Phase::Move => {
            s.board.tools.resize = Some((id, f64::from(drag.dx) / zoom, f64::from(drag.dy) / zoom));
            tx.instant();
        }
        Phase::Up => {
            let item = s.store.canvas_items.iter().find(|item| item.id == id);
            let new = item.and_then(|item| sized(s, item));
            s.board.tools.resize = None;
            let Some(new) = new.filter(|_| !drag.cancelled()) else {
                return;
            };
            before_set(s, &[id]);
            let place = CanvasPlacement {
                x: new.x,
                y: new.y,
                w: new.w.round(),
                h: new.h.round(),
                text: new.text,
                color: new.color,
            };
            s.store
                .write(|connection| vestra_core::update_canvas_item(connection, id, place));
        }
    }
}

/// The corner handle of the picked item, at its bottom-right in board points.
pub fn handle(id: i64, corner: (f32, f32), k: &Kit) -> El {
    el().key(format!("resize-{id}"))
        .absolute(corner.0 - 6.0, corner.1 - 6.0)
        .size(12.0, 12.0)
        .radius(3.0)
        .fill(k.c.page)
        .border(1.5, k.c.text_base)
        .role("button")
        .label(t("Resize"))
        .on_drag(move |s: &mut App, drag: &mut Drag, tx: &mut Tx| resize(s, id, drag, tx))
}

pub fn shape_view(item: &CanvasItem, w: f32, h: f32, z: f32, k: &Kit) -> El {
    shape_view_caption(item, w, h, z, k, true)
}

/// The shape without its saved caption, for the inline editor that replaces the caption.
pub fn shape_view_without_caption(item: &CanvasItem, w: f32, h: f32, z: f32, k: &Kit) -> El {
    shape_view_caption(item, w, h, z, k, false)
}

fn shape_view_caption(
    item: &CanvasItem,
    w: f32,
    h: f32,
    z: f32,
    k: &Kit,
    caption: bool,
) -> El {
    let plain = neutral(&item.color);
    let tone = ink(&item.color);
    let (color, fill, edge) = if plain {
        (k.c.text_faint, k.c.layer_01, k.c.border_strong)
    } else {
        (
            tone,
            ui::blend(k.c.layer_01, tone, 0.12),
            ui::blend(k.c.layer_01, tone, 0.45),
        )
    };
    let kind = item.text.lines().next().unwrap_or("rect");
    let label = Caption::shape(item);
    let line = |from: (f32, f32), to: (f32, f32)| segment(from, to, 1.6, color);
    let mut view = el().size(w, h);
    view = match kind {
        "ellipse" => view.child(
            el().size(w, h)
                .radius(w.min(h) / 2.0)
                .fill(fill)
                .border(1.0, edge),
        ),
        "diamond" => {
            let (cx, cy) = (w / 2.0, h / 2.0);
            let corners = [
                (cx, 2.0),
                (w - 2.0, cy),
                (cx, h - 2.0),
                (2.0, cy),
                (cx, 2.0),
            ];
            corners
                .windows(2)
                .fold(view, |view, pair| view.child(line(pair[0], pair[1])))
        }
        "arrow" => {
            let cy = h / 2.0;
            let tip = (w - 4.0, cy);
            view.child(line((4.0, cy), tip))
                .child(line((w - 22.0 * z, cy - 10.0 * z), tip))
                .child(line((w - 22.0 * z, cy + 10.0 * z), tip))
        }
        _ => view.child(
            el().size(w, h)
                .radius(9.0 * z)
                .fill(fill)
                .border(1.0, edge),
        ),
    };
    if !caption || label.lines.is_empty() {
        return view;
    }
    let offset = if kind == "arrow" { -h / 4.0 } else { 0.0 };
    view.child(
        el().absolute(0.0, offset)
            .size(w, h)
            .center()
            .child(label.view(z, if plain { k.c.text_base } else { tone })),
    )
}

/// The shape and task pickers that open beside the rail.
pub fn flyout(s: &App, k: &Kit) -> Option<El> {
    let c = &k.c;
    let line = |key: String, words: String| {
        row()
            .key(key)
            .w_full()
            .h(28.0)
            .px(8.0)
            .center_y()
            .radius(7.0)
            .hover_fill(c.hover)
            .role("button")
            .label(words.clone())
            .focusable(true)
            .press_on_return()
            .child(
                text(words)
                    .font(face(12.0, 500.0))
                    .color(c.text_base)
                    .truncate(),
            )
    };
    let title = |words: &str| {
        el().px(8.0).pb(4.0).child(
            text(words.to_owned())
                .font(face(12.0, 500.0))
                .color(c.text_faint),
        )
    };
    let mut list = pop_on(col(), k).w(210.0).padding(6.0).radius(11.0);
    match s.board.tools.fly? {
        Fly::Shape => {
            list = list.child(title(t("Place a shape on the canvas")));
            for (kind, name, w, h) in [
                ("rect", t("Rectangle"), 140.0, 100.0),
                ("ellipse", t("Ellipse"), 140.0, 100.0),
                ("diamond", t("Diamond"), 140.0, 110.0),
                ("arrow", t("Arrow"), 180.0, 60.0),
            ] {
                list = list.child(line(format!("shape-{kind}"), name.to_owned()).on_press(
                    move |s: &mut App| {
                        s.board.tools.fly = None;
                        add(s, "shape", w, h, kind);
                    },
                ));
            }
        }
        Fly::Task => {
            list = list.child(title(t("Place a task on the canvas")));
            let open: Vec<_> = s
                .store
                .tasks
                .iter()
                .filter(|task| task.status != "done" && task.status != "cancelled")
                .take(10)
                .collect();
            if open.is_empty() {
                list = list.child(
                    el().px(8.0).py(4.0).child(
                        text(t("No open tasks."))
                            .font(face(12.0, 400.0))
                            .color(c.text_muted),
                    ),
                );
            }
            for task in open {
                let id = task.id;
                list = list.child(line(format!("task-{id}"), task.title.clone()).on_press(
                    move |s: &mut App| {
                        s.board.tools.fly = None;
                        add(s, "task", 220.0, 92.0, &id.to_string());
                    },
                ));
            }
        }
    }
    Some(list)
}

fn restore_layout(s: &mut App, bounds: &[CanvasBounds]) -> Option<Step> {
    let ids: std::collections::HashSet<_> = bounds.iter().map(|node| node.id).collect();
    let previous: Vec<_> = s
        .store
        .canvas_items
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(CanvasBounds::from)
        .collect();
    if previous == bounds {
        return None;
    }
    s.store
        .write(|connection| vestra_core::set_canvas_bounds(connection, bounds))?;
    super::canvas::fit(s);
    Some(Step::Layout(previous))
}

pub fn auto_layout(s: &mut App) {
    let items = &s.store.canvas_items;
    let frames: Vec<&CanvasItem> = items.iter().filter(|item| item.kind == "frame").collect();
    let free: Vec<&CanvasItem> = items
        .iter()
        .filter(|item| !matches!(item.kind.as_str(), "frame" | "connector"))
        .collect();
    let framed = free.iter().any(|item| {
        let (x, y) = (item.x + item.w / 2.0, item.y + height(item) / 2.0);
        frames.iter().any(|frame| {
            x >= frame.x && x <= frame.x + frame.w && y >= frame.y && y <= frame.y + height(frame)
        })
    });
    if framed {
        s.board.tools.said =
            Some(t("Auto layout is not available for framed groups yet").to_owned());
        return;
    }
    if free.is_empty() {
        return;
    }
    let mut nodes: Vec<_> = free
        .iter()
        .map(|item| {
            let title = (item.kind == "task")
                .then(|| item.text.trim().parse().ok())
                .flatten()
                .and_then(|id| s.store.task(id))
                .map(|task| task.title.as_str());
            sized_node(item, title)
        })
        .collect();
    let mut gap = (64.0_f64, 64.0_f64);
    let mut edges = Vec::new();
    for item in items.iter().filter(|item| item.kind == "connector") {
        if let (Some(from), Some(to)) = (item.from_id, item.to_id) {
            edges.push((from, to));
            let label = Caption::link(&item.text);
            gap.0 = gap.0.max(label.width as f64 + 48.0);
            gap.1 = gap.1.max(label.height() as f64 + 44.0);
        }
    }
    arrange(&mut nodes, &edges, gap, s.board.room());
    if let Some(step) = restore_layout(s, &nodes) {
        push(s, step);
    } else if s.store.error.is_some() {
        return;
    } else {
        super::canvas::fit(s);
    }
    s.board.tools.said = Some(t("Canvas layout tidied").to_owned());
}

fn escape(words: &str) -> String {
    words
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The canvas as an SVG drawing; `title` gives a task card its task's name.
pub fn svg(items: &[CanvasItem], title: impl Fn(&str) -> Option<String>) -> String {
    let placed = || items.iter().filter(|item| item.kind != "connector");
    let left = placed().map(|item| item.x).fold(f64::INFINITY, f64::min);
    let top = placed().map(|item| item.y).fold(f64::INFINITY, f64::min);
    let right = placed()
        .map(|item| item.x + item.w)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = placed()
        .map(|item| item.y + height(item))
        .fold(f64::NEG_INFINITY, f64::max);
    let routes = super::canvas_link::routes(items, super::canvas_link::bounds);
    let (left, top, right, bottom) =
        super::canvas_link::include_routes(&routes, (left, top, right, bottom));
    let (left, top, wide, tall) = if left.is_finite() {
        (
            left - 40.0,
            top - 40.0,
            right - left + 80.0,
            bottom - top + 80.0,
        )
    } else {
        (0.0, 0.0, 400.0, 300.0)
    };
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{tall}\" viewBox=\"{left} {top} {wide} {tall}\" font-family=\"sans-serif\">\n<rect x=\"{left}\" y=\"{top}\" width=\"{wide}\" height=\"{tall}\" fill=\"#0b0b0c\"/>\n"
    );
    let words = |x: f64, y: f64, size: f64, fill: &str, words: &str, width: f64| {
        let caption = Caption::new(words, size as f32, width as f32);
        caption
            .lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                format!(
                    "<text x=\"{x}\" y=\"{}\" font-size=\"{size}\" fill=\"{fill}\">{}</text>\n",
                    y + size + index as f64 * size * 1.4,
                    escape(line)
                )
            })
            .collect::<String>()
    };
    let frames = items.iter().filter(|item| item.kind == "frame");
    for item in frames.chain(items.iter().filter(|item| item.kind != "frame")) {
        let (x, y, w, h) = (item.x, item.y, item.w, height(item));
        let color = ink_hex(&item.color);
        match item.kind.as_str() {
            "connector" => continue,
            "sticky" => {
                out += &format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"4\" fill=\"{color}\" fill-opacity=\"0.21\" stroke=\"{color}\" stroke-opacity=\"0.45\"/>\n"
                );
                out += &words(x + 14.0, y + 12.0, 12.0, "#f4f4f5", &item.text, w - 28.0);
            }
            "frame" => {
                out += &format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"10\" fill=\"#141416\" stroke=\"#2a2a2e\"/>\n"
                );
                out += &words(x + 10.0, y + 8.0, 12.0, "#a1a1aa", &item.text, w - 20.0);
            }
            "text" => out += &words(x, y, 22.0, color, &item.text, w),
            "task" => {
                out += &format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"10\" fill=\"#111113\" stroke=\"#2a2a2e\"/>\n"
                );
                let name = title(item.text.trim()).unwrap_or_else(|| item.text.clone());
                out += &words(x + 12.0, y + 30.0, 12.5, "#f4f4f5", &name, w - 24.0);
            }
            "stroke" => {
                let Ok(points) = serde_json::from_str::<Vec<(f64, f64)>>(&item.text) else {
                    continue;
                };
                let path: Vec<String> = points
                    .iter()
                    .map(|point| format!("{},{}", x + point.0, y + point.1))
                    .collect();
                out += &format!(
                    "<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n",
                    path.join(" ")
                );
            }
            "shape" => {
                let paint = format!(
                    "fill=\"{color}\" fill-opacity=\"0.13\" stroke=\"{color}\" stroke-width=\"2\""
                );
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                out += &match item.text.lines().next().unwrap_or("rect") {
                    "ellipse" => format!(
                        "<ellipse cx=\"{cx}\" cy=\"{cy}\" rx=\"{}\" ry=\"{}\" {paint}/>\n",
                        w / 2.0 - 2.0,
                        h / 2.0 - 2.0
                    ),
                    "diamond" => format!(
                        "<polygon points=\"{cx},{} {},{cy} {cx},{} {},{cy}\" {paint}/>\n",
                        y + 2.0,
                        x + w - 2.0,
                        y + h - 2.0,
                        x + 2.0
                    ),
                    "arrow" => format!(
                        "<g fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" stroke-linecap=\"round\"><line x1=\"{}\" y1=\"{cy}\" x2=\"{}\" y2=\"{cy}\"/><polyline points=\"{},{} {},{cy} {},{}\"/></g>\n",
                        x + 4.0,
                        x + w - 4.0,
                        x + w - 26.0,
                        cy - 10.0,
                        x + w - 4.0,
                        x + w - 26.0,
                        cy + 10.0
                    ),
                    _ => format!(
                        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" {paint}/>\n",
                        x + 2.0,
                        y + 2.0,
                        w - 4.0,
                        h - 4.0
                    ),
                };
                let center_y = if item.text.starts_with("arrow\n") {
                    cy - h / 4.0
                } else {
                    cy
                };
                caption_svg(&mut out, &Caption::shape(item), cx as f32, center_y as f32);
            }
            // A mockup is drawn as its outline: its parts are not vector shapes.
            _ => {
                out += &format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"8\" fill=\"#141416\" stroke=\"#3f3f46\"/>\n"
                );
            }
        }
    }
    for route in &routes {
        let points = route
            .points
            .iter()
            .map(|(x, y)| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join(" ");
        out += &format!(
            r##"<polyline points="{points}" fill="none" stroke="#8a8a8f" stroke-width="1.5"/>"##
        );
        let &(x, y) = route.points.last().unwrap();
        for (u, v) in route.wings() {
            out += &format!(
                r##"<line x1="{u}" y1="{v}" x2="{x}" y2="{y}" stroke="#8a8a8f" stroke-width="1.5"/>"##
            );
        }
    }
    for route in &routes {
        if route.caption.lines.is_empty() {
            continue;
        }
        let (x, y, w, h) = route.label;
        out += &format!(r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#0b0b0c"/>"##);
        caption_svg(&mut out, &route.caption, x + w / 2.0, y + h / 2.0);
    }
    out + "</svg>\n"
}

fn caption_svg(out: &mut String, caption: &Caption, x: f32, y: f32) {
    let size = caption.size;
    for (i, line) in caption.lines.iter().enumerate() {
        let baseline = y - caption.height() / 2.0 + size * (1.0 + i as f32 * 1.3);
        let escaped = escape(line);
        *out += &format!(
            r##"<text x="{x}" y="{baseline}" text-anchor="middle" font-size="{size}" font-weight="600" fill="#f4f4f5">{escaped}</text>"##
        );
    }
}

fn png(drawing: &str) -> Result<Vec<u8>, String> {
    let mut options = resvg::usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_str(drawing, &options).map_err(|error| error.to_string())?;
    let size = tree.size();
    let scale = (4096.0 / size.width().max(size.height())).min(2.0);
    let mut pixels = resvg::tiny_skia::Pixmap::new(
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    )
    .ok_or("The canvas export failed.")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    pixels.encode_png().map_err(|error| error.to_string())
}

pub fn export(s: &mut App, format: &'static str, tx: &mut Tx) {
    s.board.tools.said = None;
    let drawing = svg(&s.store.canvas_items, |id| {
        let task = s.store.task(id.parse().ok()?)?;
        Some(task.title.clone())
    });
    let mut options = rune::FileDialogOptions::new()
        .add_to_recent(false)
        .filter(format.to_uppercase(), &[format]);
    options.file_name = Some(format!(
        "vestra-canvas-{}.{format}",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    tx.save_file(options, move |s: &mut App, picked, _| {
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(_) => {
                s.store.error = Some(t("The canvas export failed.").into());
                return;
            }
        };
        match save_export(path, format, drawing) {
            Ok(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                s.board.tools.said = Some(format!("{} {name}", t("Canvas exported:")));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                s.store.error =
                    Some(t("That name is already in use. Save with a different name.").into());
            }
            Err(_) => {
                s.store.error = Some(
                    t("Could not save here. Choose a writable folder with enough space.").into(),
                );
            }
        }
    });
}

pub(super) fn save_export(mut path: PathBuf, format: &str, drawing: String) -> io::Result<PathBuf> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(format))
    {
        path.as_mut_os_string().push(format!(".{format}"));
    }
    let bytes = if format == "png" {
        png(&drawing).map_err(io::Error::other)?
    } else {
        drawing.into_bytes()
    };
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
    tmp.write_all(&bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(&path).map_err(|error| error.error)?;
    Ok(path)
}

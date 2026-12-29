//! Editable diagram clipboard. Mermaid is the visible document; a bounded, validated
//! comment holds Vestra-specific geometry and colours for a lossless native round trip.
use super::assistant_make::{NODE_H, NODE_W};
use super::{canvas, canvas_tools, flow_canvas, notes_text};
use crate::{App, Page, i18n::t};
use rune::Tx;
use serde::{Deserialize, Serialize};
use vestra_core::{CanvasItem, CanvasPlacement};

const MARK: &str = "%% vestra-canvas-v1 ";
const MAX_BYTES: usize = 512 * 1024;
const MAX_NODES: usize = 40;
const MAX_EDGES: usize = 200;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Node {
    shape: String,
    label: String,
    color: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Edge {
    from: usize,
    to: usize,
    text: String,
    color: String,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Packet {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}
fn fill_hex(color: &str) -> Option<&'static str> {
    Some(match color {
        "amber" => "#fef3c7",
        "emerald" => "#d1fae5",
        "red" => "#fee2e2",
        "blue" => "#dbeafe",
        "violet" => "#ede9fe",
        "pink" => "#fce7f3",
        "orange" => "#ffedd5",
        _ => return None,
    })
}
fn color_ok(color: &str) -> bool {
    matches!(
        color,
        "amber" | "emerald" | "red" | "blue" | "violet" | "pink" | "orange" | "zinc" | "slate" | ""
    )
}
fn text_ok(text: &str) -> bool {
    text.chars().count() <= 1000
        && !text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
}
fn shape_ok(shape: &str) -> bool {
    matches!(shape, "rect" | "diamond" | "ellipse")
}
impl Packet {
    fn valid(&self) -> bool {
        !self.nodes.is_empty()
            && self.nodes.len() <= MAX_NODES
            && self.edges.len() <= MAX_EDGES
            && self.nodes.iter().all(|node| {
                shape_ok(&node.shape)
                    && color_ok(&node.color)
                    && text_ok(&node.label)
                    && [node.x, node.y]
                        .iter()
                        .all(|x| x.is_finite() && *x >= 0.0 && *x <= 100_000.0)
                    && [node.w, node.h]
                        .iter()
                        .all(|x| x.is_finite() && *x >= 1.0 && *x <= 10_000.0)
            })
            && self.edges.iter().all(|edge| {
                edge.from < self.nodes.len()
                    && edge.to < self.nodes.len()
                    && edge.from != edge.to
                    && text_ok(&edge.text)
                    && color_ok(&edge.color)
            })
    }

    fn selected(items: &[CanvasItem], selected: &[i64]) -> Option<Self> {
        let nodes: Vec<&CanvasItem> = items
            .iter()
            .filter(|item| selected.contains(&item.id))
            .collect();
        if nodes.is_empty()
            || nodes.len() != selected.len()
            || nodes.iter().any(|item| item.kind != "shape")
        {
            return None;
        }
        let left = nodes.iter().map(|n| n.x).fold(f64::INFINITY, f64::min);
        let top = nodes.iter().map(|n| n.y).fold(f64::INFINITY, f64::min);
        let edges = items
            .iter()
            .filter(|item| item.kind == "connector")
            .filter_map(|item| {
                let from = nodes
                    .iter()
                    .position(|node| Some(node.id) == item.from_id)?;
                let to = nodes.iter().position(|node| Some(node.id) == item.to_id)?;
                Some(Edge {
                    from,
                    to,
                    text: item.text.clone(),
                    color: item.color.clone(),
                })
            })
            .collect();
        let nodes = nodes
            .into_iter()
            .map(|item| Node {
                shape: item.text.lines().next().unwrap_or("rect").to_owned(),
                label: item
                    .text
                    .split_once('\n')
                    .map(|(_, label)| label.to_owned())
                    .unwrap_or_default(),
                color: item.color.clone(),
                x: item.x - left,
                y: item.y - top,
                w: item.w,
                h: canvas::height(item),
            })
            .collect();
        let packet = Self { nodes, edges };
        packet.valid().then_some(packet)
    }

    /// Visible Mermaid can be edited independently of the comment. The canonical text
    /// must still match before metadata is reused so stale metadata never overrides edits.
    fn visible(&self) -> String {
        let mut lines = vec!["flowchart TD".to_owned()];
        for (at, node) in self.nodes.iter().enumerate() {
            let label = escape(&node.label);
            let shape = match node.shape.as_str() {
                "diamond" => format!("{{\"{label}\"}}"),
                "ellipse" => format!("((\"{label}\"))"),
                _ => format!("[\"{label}\"]"),
            };
            lines.push(format!("  n{at}{shape}"));
        }
        for edge in &self.edges {
            let arrow = edge.text.starts_with('→');
            let label = escape(edge.text.strip_prefix('→').unwrap_or(&edge.text)).replace('|', "∣");
            let wire = if arrow { "-->" } else { "---" };
            let label = if label.is_empty() {
                String::new()
            } else {
                format!("|{label}|")
            };
            lines.push(format!("  n{} {wire}{label} n{}", edge.from, edge.to));
        }
        for (at, node) in self.nodes.iter().enumerate() {
            let Some(fill) = fill_hex(&node.color) else {
                continue;
            };
            lines.push(format!(
                "  style n{at} fill:{fill},stroke:{},color:#1f2937",
                canvas::ink_hex(&node.color)
            ));
        }
        lines.join("\n")
    }
    fn clipboard(&self) -> Option<String> {
        let visible = self.visible();
        if !super::assistant_flow::draws(&visible) {
            return None;
        }
        let raw = serde_json::to_string(self).ok()?;
        let result = format!("```mermaid\n{visible}\n{MARK}{raw}\n```");
        (result.len() <= MAX_BYTES).then_some(result)
    }
}
fn escape(label: &str) -> String {
    let mut out = String::new();
    for c in label.chars() {
        match c {
            '"' => out.push_str("#quot;"),
            '#' => out.push_str("#35;"),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            ';' => out.push_str("#59;"),
            '\n' => out.push_str("<br/>"),
            '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
/// Exact packet, or a supported ordinary Mermaid diagram converted by the existing
/// renderer/parser. Unsupported source is left on the clipboard and never partially imported.
fn parse(text: &str) -> Option<(Packet, bool)> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim();
    let source = if text.starts_with("```") {
        notes_text::flow_source(text)?
    } else {
        text
    };
    if let Some((visible, raw)) = source.rsplit_once(&format!("\n{MARK}")) {
        if let Ok(packet) = serde_json::from_str::<Packet>(raw) {
            if packet.valid()
                && visible == packet.visible()
                && super::assistant_flow::draws(visible)
            {
                return Some((packet, true));
            }
        }
        // Source may have been edited deliberately. Don't reuse stale geometry or labels;
        // strip the special comment and parse the edited visible diagram instead.
        return basic(visible).map(|packet| (packet, false));
    }
    basic(source).map(|packet| (packet, false))
}
fn basic(source: &str) -> Option<Packet> {
    if source.len() > 128 * 1024 || !super::assistant_flow::draws(source) {
        return None;
    }
    let diagram = flow_canvas::read(source)?;
    let left = diagram
        .nodes
        .iter()
        .map(|node| node.x)
        .fold(f64::INFINITY, f64::min);
    let top = diagram
        .nodes
        .iter()
        .map(|node| node.y)
        .fold(f64::INFINITY, f64::min);
    let nodes = diagram
        .nodes
        .into_iter()
        .map(|node| {
            let color = source
                .lines()
                .find_map(|line| {
                    let tail = line.trim().strip_prefix("style ")?;
                    let (id, style) = tail.split_once(char::is_whitespace)?;
                    if id != node.id {
                        return None;
                    }
                    let fill = style
                        .split(',')
                        .find_map(|value| value.trim().strip_prefix("fill:"))?;
                    let fill = fill.trim();
                    [
                        "amber", "emerald", "red", "blue", "violet", "pink", "orange", "zinc",
                    ]
                    .into_iter()
                    .find(|hue| {
                        canvas::ink_hex(hue).eq_ignore_ascii_case(fill)
                            || fill_hex(hue).is_some_and(|color| color.eq_ignore_ascii_case(fill))
                    })
                })
                .map(str::to_owned)
                .unwrap_or(node.color);
            Node {
                shape: node.shape.to_owned(),
                label: node.label,
                color,
                x: node.x - left,
                y: node.y - top,
                w: NODE_W,
                h: NODE_H,
            }
        })
        .collect();
    let edges = diagram
        .edges
        .into_iter()
        .map(|(from, to, label)| Edge {
            from,
            to,
            text: format!("→{label}"),
            color: "amber".into(),
        })
        .collect();
    let packet = Packet { nodes, edges };
    packet.valid().then_some(packet)
}

pub(super) fn copy(s: &mut App, tx: &mut Tx) {
    if !canvas::commit_editing(s) {
        return;
    }
    let ids = canvas::selected_ids(s);
    let Some(packet) = Packet::selected(&s.store.canvas_items, &ids) else {
        s.board.tools.said = Some(
            t("Select up to 40 rectangle, diamond or ellipse diagram shapes to copy.").to_owned(),
        );
        return;
    };
    let Some(text) = packet.clipboard() else {
        s.board.tools.said = Some(t("This diagram could not be copied safely.").to_owned());
        return;
    };
    let outside = s.store.canvas_items.iter().any(|item| {
        item.kind == "connector"
            && (item.from_id.is_some_and(|id| ids.contains(&id))
                != item.to_id.is_some_and(|id| ids.contains(&id)))
    });
    tx.copy(text);
    s.board.tools.said = Some(
        t(if outside {
            "Diagram copied. Connectors to unselected items were omitted."
        } else {
            "Diagram copied. Paste into Notes or Canvas."
        })
        .to_owned(),
    );
}

fn receiving(s: &App) -> bool {
    s.page == Page::Canvas
        && s.detail.is_none()
        && !s.sheet.open
        && !s.palette.open
        && s.open.is_none()
        && s.board.editing.is_none()
        && !s.board.draft.focused
        && !s.board.name.focused
        && !s.board.words.focused
}
pub fn paste(s: &mut App, content: &rune::ClipboardContent) {
    if !receiving(s) || content.image().is_some() || !content.files().is_empty() {
        return;
    }
    let Some((packet, exact)) = parse(content.text()) else {
        s.board.tools.said = Some(
            t("Clipboard does not contain a supported editable flowchart or mind map.").to_owned(),
        );
        return;
    };
    insert(s, packet, exact);
}
pub(super) fn request(s: &mut App, tx: &mut Tx) {
    if !canvas::commit_editing(s) {
        return;
    }
    tx.focus("board", false);
    let canvas = s.store.canvas;
    tx.read_clipboard(move |s: &mut App, content, _| {
        if s.store.canvas == canvas {
            paste(s, &content);
        }
    });
}
fn insert(s: &mut App, packet: Packet, exact: bool) {
    let canvas_id = s.store.canvas;
    if !s.store.canvases.iter().any(|c| c.id == canvas_id) {
        return;
    }
    // Paste to a free area beside existing items, then show the new diagram.
    let origin_x = s
        .store
        .canvas_items
        .iter()
        .filter(|item| item.kind != "connector")
        .map(|item| item.x + item.w)
        .filter(|x| x.is_finite())
        .reduce(f64::max)
        .map_or(80.0, |x| x + 100.0);
    let origin_y = 80.0;
    let wide = packet.nodes.iter().map(|n| n.x + n.w).fold(0.0, f64::max);
    let tall = packet.nodes.iter().map(|n| n.y + n.h).fold(0.0, f64::max);
    let result = s.store.write(|db| {
        let db = db.transaction().map_err(|error| error.to_string())?;
        let mut nodes = Vec::with_capacity(packet.nodes.len());
        for node in &packet.nodes {
            let item = vestra_core::create_canvas_item(
                &db,
                canvas_id,
                "shape".into(),
                CanvasPlacement {
                    x: origin_x + node.x,
                    y: origin_y + node.y,
                    w: node.w,
                    h: node.h,
                    text: format!("{}\n{}", node.shape, node.label),
                    color: node.color.clone(),
                },
                None,
                None,
            )?;
            nodes.push(item.id);
        }
        let mut all = nodes.clone();
        for edge in &packet.edges {
            let item = vestra_core::create_canvas_item(
                &db,
                canvas_id,
                "connector".into(),
                CanvasPlacement {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0,
                    text: edge.text.clone(),
                    color: edge.color.clone(),
                },
                Some(nodes[edge.from]),
                Some(nodes[edge.to]),
            )?;
            all.push(item.id);
        }
        db.commit().map_err(|e| e.to_string())?;
        Ok((nodes, all))
    });
    let Some((nodes, all)) = result else { return };
    canvas_tools::made_many(s, all);
    canvas::set_selection(s, nodes);
    let (w, h) = s.board.room();
    let zoom = s
        .board
        .zoom
        .min((w / wide as f32).min(h / tall as f32))
        .clamp(0.05, 1.5);
    s.board.zoom = zoom;
    s.board.pan = (
        80.0 + (w - wide as f32 * zoom) / 2.0 - origin_x as f32 * zoom,
        64.0 + (h - tall as f32 * zoom) / 2.0 - origin_y as f32 * zoom,
    );
    s.board.tools.said = Some(if exact {
        t("Editable diagram pasted.").to_owned()
    } else {
        t("Editable diagram pasted. Advanced shapes, styles and line types may be simplified.")
            .to_owned()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    const FLOW: &str = "```mermaid\nflowchart TD\n  a[\"Receive request\"] --> b{\"Approved?\"}\n  b -->|Yes| c((\"Done\"))\n```";

    fn settle(rt: &mut Runtime<App>) {
        // Synthetic setup changes state without dispatching an event. Render that state
        // before sending a user gesture, just as the real window does after navigation.
        rt.invalidate();
        for _ in 0..5 {
            rt.frame(1.0 / 60.0);
        }
    }
    fn key(rt: &mut Runtime<App>, letter: char) {
        rt.key(KeyEvent {
            key: Key::Command(letter),
            mods: Mods {
                cmd: true,
                ..Mods::default()
            },
        });
        settle(rt);
    }
    fn copy_from_ui(rt: &mut Runtime<App>, key: &str) -> String {
        rt.copy_request.take();
        rt.click(key);
        settle(rt);
        rt.copy_request
            .take()
            .expect("real clipboard write")
            .content()
            .text()
            .to_owned()
    }
    fn nodes(s: &App) -> Vec<(i64, f64, f64)> {
        s.store
            .canvas_items
            .iter()
            .filter(|item| item.kind == "shape")
            .map(|item| (item.id, item.x, item.y))
            .collect()
    }
    #[test]
    fn packet_roundtrip_keeps_geometry_color_shape_and_labels_and_rejects_stale_metadata() {
        let (mut flow, exact) = parse(FLOW).unwrap();
        assert!(!exact);
        flow.nodes[1].color = "red".into();
        flow.nodes[1].x = 350.0;
        flow.nodes[1].label = "Ready \"now\" & later".into();
        flow.edges[0].text = "↔".into();
        let copied = flow.clipboard().expect("supported Mermaid");
        let (parsed, exact) = parse(&copied).unwrap();
        assert!(exact);
        assert_eq!(parsed, flow);
        let changed = copied.replacen("Receive request", "Updated request", 1);
        let (parsed, exact) = parse(&changed).unwrap();
        assert!(!exact);
        assert_eq!(parsed.nodes[0].label, "Updated request");
        assert!(parse("ordinary clipboard text").is_none());
        assert!(parse("```mermaid\nsequenceDiagram\nA->>B: hello\n```").is_none());
        assert!(parse("flowchart TD\nA[\"broken\"").is_none());
    }

    #[test]
    fn notes_copy_canvas_paste_group_drag_edit_and_copy_back_to_notes() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        let (note, destination, canvas_id) = app
            .store
            .write(|db| {
                vestra_core::write_setting(db, "native.onboarded", "1")?;
                let original = vestra_core::create_note(
                    db,
                    "Flow".into(),
                    "".into(),
                    "".into(),
                    FLOW.into(),
                    None,
                    None,
                )?;
                let next = vestra_core::create_note(
                    db,
                    "Edited flow".into(),
                    "".into(),
                    "".into(),
                    "".into(),
                    None,
                    None,
                )?;
                let canvas = vestra_core::create_canvas(db, "Editable diagram")?;
                Ok((original.id, next.id, canvas.id))
            })
            .unwrap();
        canvas::show_canvas(&mut app, canvas_id);
        app.page = Page::Notes;
        crate::pages::open_note(&mut app, note);
        let mut rt = Runtime::new(app, crate::view, (1280.0, 900.0), Env::new(true, 1.0));
        settle(&mut rt);
        let copied = copy_from_ui(&mut rt, "note-flow-copy-0");
        assert_eq!(copied, FLOW);
        rt.click("Canvas");
        settle(&mut rt);
        assert!(rt.state.page == Page::Canvas);
        assert_eq!(rt.state.store.canvas, canvas_id);
        assert!(rt.find("board").is_some());
        rt.paste(copied);
        settle(&mut rt);
        assert_eq!(
            nodes(&rt.state).len(),
            3,
            "Canvas {canvas_id}: {:?}; store error {:?}",
            rt.state.board.tools.said,
            rt.state.store.error
        );
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .filter(|i| i.kind == "connector")
                .count(),
            2
        );
        assert_eq!(canvas::selected_ids(&rt.state).len(), 3);
        let before = nodes(&rt.state);
        let first = before[0].0;
        let (x, y) = rt.find(&format!("item-{first}")).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(x + 70.0, y + 35.0);
        settle(&mut rt);
        rt.pointer_up(x + 70.0, y + 35.0);
        settle(&mut rt);
        let after = nodes(&rt.state);
        let dx = after[0].1 - before[0].1;
        let dy = after[0].2 - before[0].2;
        assert!(
            dx.abs() > 15.0 && dy.abs() > 10.0,
            "group did not move: {before:?} -> {after:?}"
        );
        for (a, b) in after.iter().zip(&before) {
            assert!((a.1 - b.1 - dx).abs() < 1.5 && (a.2 - b.2 - dy).abs() < 1.5);
        }
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .filter(|item| item.kind == "connector")
                .count(),
            2
        );
        // Deselect before changing a single item. Actual double-press opens its text editor.
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        let (x, y) = rt.find(&format!("item-{first}")).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert_eq!(rt.state.board.editing, Some(first));
        key(&mut rt, 'a');
        rt.key(KeyEvent {
            key: Key::Text("Reviewed request".to_owned()),
            mods: Mods::default(),
        });
        settle(&mut rt);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(
            rt.state
                .store
                .canvas_items
                .iter()
                .any(|item| item.id == first && item.text.contains("Reviewed request"))
        );
        rt.click("hue-red");
        settle(&mut rt);
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .find(|item| item.id == first)
                .unwrap()
                .color,
            "red"
        );
        let edge_id = rt
            .state
            .store
            .canvas_items
            .iter()
            .find(|item| item.kind == "connector" && item.text == "→Yes")
            .unwrap()
            .id;
        rt.click(&format!("connector-label-{edge_id}"));
        settle(&mut rt);
        assert_eq!(rt.state.board.pick, Some(edge_id));
        rt.click("canvas-selected-text");
        settle(&mut rt);
        key(&mut rt, 'a');
        rt.key(KeyEvent {
            key: Key::Text("Accepted".to_owned()),
            mods: Mods::default(),
        });
        settle(&mut rt);
        rt.click("save-words");
        settle(&mut rt);
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .find(|item| item.id == edge_id)
                .unwrap()
                .text,
            "→Accepted"
        );
        // Focus the board after finishing the connector text input.
        rt.click(&format!("connector-label-{edge_id}"));
        settle(&mut rt);
        key(&mut rt, 'a');
        assert_eq!(canvas::selected_ids(&rt.state).len(), 3);
        let copied = copy_from_ui(&mut rt, "canvas-copy-diagram");
        let (packet, exact) = parse(&copied).unwrap();
        assert!(exact);
        assert!(
            packet
                .nodes
                .iter()
                .any(|node| node.color == "red" && node.label == "Reviewed request")
        );
        assert_eq!(packet.edges.len(), 2);
        assert!(packet.edges.iter().any(|edge| edge.text == "→Accepted"));

        rt.click("Notes");
        settle(&mut rt);
        assert!(rt.state.page == Page::Notes);
        crate::pages::open_note(&mut rt.state, destination);
        settle(&mut rt);
        rt.paste(copied.clone());
        settle(&mut rt);
        assert!(rt.state.note_body.text.contains("Reviewed request"));
        assert!(
            notes_text::parts(&rt.state.note_body.text)
                .iter()
                .any(|part| part.what == notes_text::What::Flow)
        );
        assert_eq!(rt.state.store.note(note).unwrap().body, FLOW);
        crate::pages::flush_note(&mut rt.state);
        // Reopen persisted edited source, then paste on the same canvas. The original nodes
        // remain intact, copied nodes carry exactly their selected geometry and colour.
        rt.click("Canvas");
        canvas::show_canvas(&mut rt.state, canvas_id);
        settle(&mut rt);
        assert!(rt.state.page == Page::Canvas);
        assert!(rt.find("board").is_some());
        rt.paste(copied);
        settle(&mut rt);
        assert_eq!(nodes(&rt.state).len(), 6);
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .filter(|i| i.kind == "connector")
                .count(),
            4
        );
        let packet_again = Packet::selected(
            &rt.state.store.canvas_items,
            &canvas::selected_ids(&rt.state),
        )
        .unwrap();
        assert_eq!(packet_again, packet);
        rt.paste("not a diagram");
        settle(&mut rt);
        assert_eq!(nodes(&rt.state).len(), 6);
        rt.click("tool-undo");
        settle(&mut rt);
        assert_eq!(nodes(&rt.state).len(), 3);
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .filter(|i| i.kind == "connector")
                .count(),
            2
        );
        rt.click("tool-redo");
        settle(&mut rt);
        assert_eq!(nodes(&rt.state).len(), 6);
        assert_eq!(
            rt.state
                .store
                .canvas_items
                .iter()
                .filter(|i| i.kind == "connector")
                .count(),
            4
        );
    }
    #[test]
    fn marquee_at_non_default_zoom_moves_two_nodes_not_the_third_and_blank_drag_pans() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(dir.path());
        let id = app
            .store
            .write(|db| {
                vestra_core::write_setting(db, "native.onboarded", "1")?;
                let canvas = vestra_core::create_canvas(db, "Marquee")?;
                let mut ids = vec![];
                for x in [80.0, 260.0, 720.0] {
                    let item = vestra_core::create_canvas_item(
                        db,
                        canvas.id,
                        "shape".into(),
                        CanvasPlacement {
                            x,
                            y: 140.0,
                            w: 120.0,
                            h: 64.0,
                            text: "rect\nBlock".into(),
                            color: "zinc".into(),
                        },
                        None,
                        None,
                    )?;
                    ids.push(item.id);
                }
                vestra_core::create_canvas_item(
                    db,
                    canvas.id,
                    "connector".into(),
                    CanvasPlacement {
                        x: 0.0,
                        y: 0.0,
                        w: 0.0,
                        h: 0.0,
                        text: "→Link".into(),
                        color: "amber".into(),
                    },
                    Some(ids[0]),
                    Some(ids[1]),
                )?;
                Ok(canvas.id)
            })
            .unwrap();
        app.page = Page::Canvas;
        canvas::show_canvas(&mut app, id);
        let mut rt = Runtime::new(app, crate::view, (1440.0, 900.0), Env::new(true, 1.0));
        settle(&mut rt);
        rt.state.board.zoom = 0.70;
        rt.state.board.pan = (130.0, 90.0);
        settle(&mut rt);
        let before = nodes(&rt.state);
        assert!(rt.find("board").is_some());
        assert_eq!(before.len(), 3);
        let (ax, ay) = rt.find(&format!("item-{}", before[0].0)).unwrap();
        let (bx, by) = rt.find(&format!("item-{}", before[1].0)).unwrap();
        let (x0, y0, x1, y1) = (
            ax.min(bx) - 55.0,
            ay.min(by) - 40.0,
            ax.max(bx) + 55.0,
            ay.max(by) + 40.0,
        );
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods {
            shift: true,
            ..Mods::default()
        }));
        rt.pointer_move(x0, y0);
        rt.pointer_down(x0, y0);
        rt.pointer_move(x1, y1);
        settle(&mut rt);
        assert!(rt.find("canvas-marquee").is_some());
        rt.pointer_up(x1, y1);
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods::default()));
        settle(&mut rt);
        assert_eq!(
            canvas::selected_ids(&rt.state),
            vec![before[0].0, before[1].0]
        );
        rt.pointer_move(ax, ay);
        rt.pointer_down(ax, ay);
        rt.pointer_move(ax + 70.0, ay + 35.0);
        settle(&mut rt);
        rt.pointer_up(ax + 70.0, ay + 35.0);
        settle(&mut rt);
        let after = nodes(&rt.state);
        for at in 0..2 {
            assert!((after[at].1 - before[at].1 - 100.0).abs() <= 1.0);
            assert!((after[at].2 - before[at].2 - 50.0).abs() <= 1.0);
        }
        assert_eq!(after[2], before[2]);
        let link = rt
            .state
            .store
            .canvas_items
            .iter()
            .find(|i| i.kind == "connector")
            .unwrap();
        assert_eq!(
            (link.from_id, link.to_id),
            (Some(before[0].0), Some(before[1].0))
        );
        // Reload from store, then ordinary drag over empty board space must still pan.
        rt.state.store.reload();
        assert_eq!(nodes(&rt.state), after);
        let pan = rt.state.board.pan;
        let (x, y) = (1100.0, 180.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(x + 40.0, y + 30.0);
        settle(&mut rt);
        rt.pointer_up(x + 40.0, y + 30.0);
        settle(&mut rt);
        assert_eq!(rt.state.board.pan, (pan.0 + 40.0, pan.1 + 30.0));
        assert_eq!(nodes(&rt.state), after);
    }
}

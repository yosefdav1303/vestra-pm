//! Flows in a Vestra Bot chat reply. The model writes them as ```mermaid blocks. Each one is
//! drawn between the words of the answer and opens over the whole window, where the user zooms,
//! pans and saves it as a picture.

use rune::{El, Tx, col, el, row, spacer, text};
use rune_kit::mermaid::{self, DiagramStyle};
use rune_kit::{Canvas, Kit, ZoomPan};

use super::assistant_make::{Want, wanted};
use super::assistant_view::tool;
use super::parts::face;
use crate::App;
use crate::i18n::t;
use crate::ui;

/// The drawing that is open over the whole window.
#[derive(Default)]
pub(super) struct Viewer {
    pub open: Option<String>,
    pub zoom: ZoomPan,
}

/// Whether the message asks for a drawing that stands in the answer. One that names Canvas is
/// drawn there, so the user can move its shapes.
pub(super) fn asked(prompt: &str) -> bool {
    wanted(prompt).0 == Want::Diagram && !on_canvas(prompt)
}

pub(super) fn on_canvas(prompt: &str) -> bool {
    let text = prompt.to_lowercase();
    text.split(|c: char| !c.is_alphanumeric()).any(|word| matches!(word, "canvas" | "kanvas" | "canvasnya" | "kanvasnya"))
}

/// Whether the block can be drawn. Any other one stays on screen as it was written.
pub(super) fn draws(source: &str) -> bool {
    mermaid::supported(source)
}

/// The mermaid blocks of an answer.
pub(super) fn sources(words: &str) -> Vec<String> {
    super::assistant_tables::reply_pieces(words)
        .into_iter()
        .filter_map(|piece| match piece {
            super::assistant_tables::Piece::Flow(source) => Some(source),
            _ => None,
        })
        .collect()
}

/// Whether an answer draws at least one flow and every block it has can be drawn.
pub(super) fn drawn(words: &str) -> bool {
    let blocks = words.lines().filter(|line| line.trim_start().to_lowercase().starts_with("```mermaid")).count();
    blocks > 0 && sources(words).len() == blocks
}

/// Takes the flows out of an answer whose words are still checked against the pages, and leaves
/// a mark in each place. The page numbers a model writes into a label say nothing in a picture.
pub(super) fn aside(words: &str) -> (String, Vec<String>) {
    let mut kept = Vec::new();
    let mut out: Vec<String> = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    for line in words.lines() {
        let fence = line.trim();
        match &mut block {
            None if fence.eq_ignore_ascii_case("```mermaid") => block = Some(vec![line]),
            None => out.push(line.replace(MARK, "")),
            Some(lines) => {
                lines.push(line);
                if fence == "```" {
                    let lines = block.take().unwrap_or_default();
                    let source = uncited(&lines[1..lines.len() - 1].join("\n"));
                    if draws(&source) {
                        out.push(format!("{MARK}{}{MARK}", kept.len()));
                        kept.push(format!("```mermaid\n{source}\n```"));
                    } else {
                        out.extend(lines.into_iter().map(str::to_owned));
                    }
                }
            }
        }
    }
    out.extend(block.into_iter().flatten().map(str::to_owned));
    (out.join("\n"), kept)
}

/// Puts the flows back where they stood.
pub(super) fn back(words: String, flows: &[String]) -> String {
    flows.iter().enumerate().fold(words, |words, (at, flow)| words.replace(&format!("{MARK}{at}{MARK}"), flow))
}

const MARK: char = '\u{2}';

/// A label such as `"Kirim [1]"` without the number of its page.
fn uncited(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(" [") {
        let tail = &rest[at + 2..];
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        let cites = digits > 0 && digits < 3 && tail[digits..].starts_with(']');
        out.push_str(&rest[..if cites { at } else { at + 2 }]);
        rest = if cites { &tail[digits + 1..] } else { tail };
    }
    out + rest
}

pub(super) const RULES: &str = "WHEN THE USER ASKS FOR A FLOW, DIAGRAM OR MIND MAP
- You can draw in this chat. Vestra shows every ```mermaid block in your answer as a picture that the user can open full screen and save. Never write the block's name or its code in your words, and never answer with a list of arrows.
- First say in one or two sentences how it goes. Then the drawing. After it only what the drawing cannot show, or nothing. The picture has a button that puts a flowchart or mind map on a canvas, where the user can move its shapes, so never say that you cannot do that.
- A process is `flowchart LR` with at most six steps in a row, and `flowchart TD` when there are more steps or several parties. A choice is a diamond with a label on every way out, and a step that can fail shows the way back. Put the steps of one party, place or system together in a subgraph. Messages between parties over time are a sequenceDiagram, tables of data an erDiagram, ideas around one topic a mindmap.
- Two different things get two drawings, each with one short line in bold above it.
- Short ids without spaces, every label in double quotes and under 8 words, in the language of the user, at most 20 steps in one drawing. No colours, styles, icons, links or comments.
```mermaid
flowchart LR
  a[\"Pesanan masuk\"] --> b{\"Stok ada?\"}
  b -->|Ya| c[\"Kirim barang\"]
  b -->|Tidak| d[\"Pesan ke pemasok\"]
  d --> b
```";

/// Asks for the drawing that an answer leaves out or that cannot be drawn.
pub(super) const AGAIN: &str = "The user asked for a drawing, and that answer has none that Vestra can draw. Write the whole answer again with the drawing in a ```mermaid block: flowchart LR or flowchart TD on its first line, one connection on each line, short ids without spaces, every label in double quotes.";

/// The chat's colours: quiet rounded boxes and thin grey lines on the page itself.
fn style(k: &Kit, width: f32, least: f32) -> DiagramStyle {
    let mut style = DiagramStyle::neutral(k.dark).min_scale(least);
    style.text = k.c.text_base;
    style.muted = k.c.text_muted;
    style.surface = k.c.bg_base;
    style.surface_border = k.c.border_muted;
    style.node_fill = if k.dark { k.c.layer_02 } else { k.c.bg_base };
    style.node_border = k.alpha(k.c.text_base, if k.dark { 0.16 } else { 0.18 });
    style.line = k.alpha(k.c.text_base, 0.45);
    style.cluster_fill = k.alpha(k.c.text_base, if k.dark { 0.035 } else { 0.03 });
    style.note_fill = k.c.warning.bg;
    style.note_border = k.c.warning.border;
    style.font = face(13.0, 450.0).lh(18.0);
    style.max_width = width;
    style
}

pub(super) fn picture(source: &str, room: f32, k: &Kit) -> Option<El> {
    mermaid::try_render_with_hover(
        source,
        &style(k, room.min(700.0), 0.0),
        mermaid::Hover::Off,
        k.c.text_base,
    )
    .ok()
}

/// One drawing in an answer, made small enough to stand there whole. A press opens it over the
/// whole window.
pub(super) fn card(source: &str, index: usize, n: usize, room: f32, k: &Kit) -> Option<El> {
    let picture = picture(source, room, k)?;
    let (open, press, save) = (source.to_owned(), source.to_owned(), source.to_owned());
    // Shapes and lines can be moved there. A sequence or a table of data stays a picture.
    let movable = super::flow_canvas::read(source).is_some();
    Some(
        col()
            .key(format!("chat-flow-{index}-{n}"))
            .w_full()
            .gap(2.0)
            .child(
                row()
                    .w_full()
                    .gap(2.0)
                    .center_y()
                    .child(spacer())
                    .children(movable.then(|| {
                        super::parts::btn(Some(&ui::CANVAS), t("Open in Canvas"), super::parts::Look::Outline, true, k)
                            .key(format!("chat-flow-canvas-{index}-{n}"))
                            .on_press(move |s: &mut App| super::flow_canvas::press(s, index, n))
                    }))
                    .child(
                        tool(&ui::FIT, t("Open full screen"), k)
                            .size(26.0, 26.0)
                            .key(format!("chat-flow-open-{index}-{n}"))
                            .on_press(move |s: &mut App| show(s, &open)),
                    )
                    .child(
                        tool(&ui::DOWNLOAD, t("Save as picture"), k)
                            .size(26.0, 26.0)
                            .key(format!("chat-flow-save-{index}-{n}"))
                            .on_press_tx(move |s: &mut App, tx: &mut Tx| export(s, &save, tx)),
                    ),
            )
            .child(
                el().key(format!("chat-flow-picture-{index}-{n}"))
                    .w_full()
                    .role("figure")
                    .label(t("Flow").to_owned())
                    .description(source.trim().to_owned())
                    .cursor(rune::Cursor::Pointer)
                    .on_press(move |s: &mut App| show(s, &press))
                    .child(picture),
            ),
    )
}

fn show(s: &mut App, source: &str) {
    s.chat.flow = Viewer { open: Some(source.to_owned()), ..Viewer::default() };
}

fn shut(s: &mut App) {
    s.chat.flow = Viewer::default();
}

/// The open drawing over the dimmed app: a cross at the top, and the zoom, fit and save buttons
/// at the bottom.
pub fn viewer(s: &App, k: &Kit, layer: &mut Vec<El>, window: (f32, f32)) {
    let Some(source) = s.chat.flow.open.as_ref().filter(|_| s.page == crate::Page::Assistant) else {
        return;
    };
    // Laid out with room to spare, so a long flow keeps its direction. The view fits it.
    let wide = style(k, 6000.0, 1.0);
    let Ok(drawing) = mermaid::try_render_drawing(source, &wide, mermaid::Hover::Off, k.c.text_base) else {
        return;
    };
    let (w, h) = window;
    let view = Canvas::new(|s: &mut App| &mut s.chat.flow.zoom, drawing.size, drawing.el)
        .key("chat-flow-view")
        .label(t("Flow"))
        .padding(72.0)
        .min_scale(0.1)
        .max_scale(4.0)
        .grows(true)
        .build(&s.chat.flow.zoom, [w, h]);
    let round = |glyph: &'static rune::Icon, label: &str, key: &str| {
        tool(glyph, label, k).size(34.0, 34.0).radius(17.0).key(key.to_owned())
    };
    let save = source.clone();
    let level = format!("{}%", (s.chat.flow.zoom.scale() * 100.0).round());
    let pill = row()
        .key("chat-flow-tools")
        .h(42.0)
        .px(4.0)
        .gap(2.0)
        .center_y()
        .radius(21.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .child(round(&ui::MINUS, t("Zoom out"), "chat-flow-out").on_press_tx(|s: &mut App, tx: &mut Tx| s.chat.flow.zoom.zoom_by(1.0 / rune_kit::zoom_pan::ZOOM_STEP, tx)))
        .child(text(level).font(face(12.0, 500.0)).color(k.c.text_muted).w(44.0).align(rune::Align::Center))
        .child(round(&ui::PLUS, t("Zoom in"), "chat-flow-in").on_press_tx(|s: &mut App, tx: &mut Tx| s.chat.flow.zoom.zoom_by(rune_kit::zoom_pan::ZOOM_STEP, tx)))
        .child(round(&ui::FIT, t("Fit to window"), "chat-flow-fit").on_press_tx(|s: &mut App, tx: &mut Tx| s.chat.flow.zoom.fit(tx)))
        .child(round(&ui::DOWNLOAD, t("Save as picture"), "chat-flow-save").on_press_tx(move |s: &mut App, tx: &mut Tx| export(s, &save, tx)));
    let close = round(&ui::CLOSE, t("Close"), "chat-flow-close")
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
        .on_press(shut);
    let content = el()
        .size(w, h)
        .child(col().absolute(0.0, 0.0).size(w, h).child(view))
        .child(row().absolute(0.0, 16.0).w(w).px(16.0).child(spacer()).child(close))
        .child(row().absolute(0.0, h - 62.0).w(w).child(spacer()).child(pill).child(spacer()));
    rune_kit::headless::Dialog::new("chat-flow-viewer")
        .open(true)
        .modal(true)
        .click_outside(false)
        .label(t("Flow"))
        .scrim(el().fill(k.alpha(k.c.bg_base, 0.94)))
        .layer_box(col())
        .content(content)
        .on_close(shut)
        .build(layer);
}

/// The drawing as an SVG document with its background, as wide as it reads best.
pub(super) fn svg(source: &str, k: &Kit) -> Option<String> {
    mermaid::try_render_svg(source, &style(k, 6000.0, 1.0)).ok()
}

/// Saves the drawing as a PNG where the user chooses.
fn export(s: &mut App, source: &str, tx: &mut Tx) {
    let Some(drawing) = svg(source, &crate::kit_of(s)) else {
        return;
    };
    let mut options = rune::FileDialogOptions::new().add_to_recent(false).filter("PNG", &["png"]);
    options.file_name = Some(format!("vestra-flow-{}.png", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    tx.save_file(options, move |s: &mut App, picked, _| {
        let saved = match picked {
            Ok(Some(path)) => super::canvas_tools::save_export(path, "png", drawing).map_err(|error| error.kind()),
            Ok(None) => return,
            Err(_) => Err(std::io::ErrorKind::Other),
        };
        s.chat.said = Some(match saved {
            Ok(path) => t("Saved as {0}.").replace("{0}", &path.file_name().unwrap_or_default().to_string_lossy()),
            Err(std::io::ErrorKind::AlreadyExists) => t("That name is already in use. Save with a different name.").to_owned(),
            Err(_) => t("Could not save here. Choose a writable folder with enough space.").to_owned(),
        });
    });
}

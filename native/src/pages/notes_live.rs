//! The body of a page: one field over the whole text. Markers are hidden and every block is
//! drawn as it reads, so there is no edit mode; tables, pictures and files sit in the text as
//! what they are. The stored Markdown is the field's own text, so nothing is converted.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use rune::{Color, El, LineFill, LineLayout, Phase, Span, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextArea};

use super::notes::edited;
use super::notes_inline::{BOLD, CODE, ITALIC, LINK, runs};
use super::notes_page::{Font, face};
use super::notes_text::{self as doc, Part, What, parts};
use super::notes_tools as tools;
use crate::i18n::t;
use crate::{App, ui};

/// The field's key, for focus and for what the runtime knows of its caret and selection.
pub const FIELD: &str = "note-body";

/// The family a page is typed in: DM Sans, with the headings' Manrope as its lightest weight,
/// because a field takes one family. `scripts/notes-font.py` makes it.
const FAMILY: &str = "Vestra Notes";
const HEADING_WEIGHT: f32 = 100.0;

/// A text line's height. Larger letters get a taller line in the same proportion.
const LINE: f32 = 24.0;
const SIZE: f32 = 14.0;
/// How far the words of a list item start from its bullet.
const INDENT: f32 = 24.0;
/// Room beside the words in a callout, a quote and a code block.
const PAD: f32 = 14.0;

/// What the page keeps between frames that the note itself doesn't say.
#[derive(Default)]
pub struct Live {
    /// Heights of objects, as layout last measured them.
    heights: HashMap<String, f32>,
    flow_edit: Option<FlowEdit>,
    /// The block under the pointer, whose grip shows.
    pub hover: Option<usize>,
    /// A mouse button is held on the page, so a selection is still being made.
    pressing: bool,
    /// The `/` or `[[` the open menu belongs to.
    pub menu: Option<Range<usize>>,
    /// A `/` that Escape turned back into plain text.
    shut: Option<usize>,
    /// Looks the next typed letters take, from a shortcut with nothing selected.
    pend: u8,
    /// The list of kinds is open from the format bar.
    pub turning: bool,
    /// The block another page opened this one at, and whether it was scrolled to.
    goal: Option<(usize, bool)>,
    /// The chunks of blocks on or near the screen, which are drawn whole.
    near: Option<Range<usize>>,
    /// Where each chunk ends in the window, as last drawn.
    ends: RefCell<Vec<rune::Live<[f32; 4]>>>,
}

struct FlowEdit {
    range: Range<usize>,
    original: String,
    draft: rune::TextEdit,
}

/// Blocks in a chunk. A long page draws only the chunks near the screen, and holds the room
/// of the others open.
const CHUNK: usize = 16;

impl Live {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The chunks near the screen, a screen's worth to begin with.
    fn near(&self, window: f32) -> Range<usize> {
        let fits = (window / LINE) as usize / CHUNK + 1;
        self.near.clone().unwrap_or(0..fits)
    }

    /// Follows a scroll. True when chunks came near that aren't drawn yet.
    fn follow(&mut self, chunks: usize, window: f32) -> bool {
        let ends: Vec<f32> = self
            .ends
            .borrow()
            .iter()
            .take(chunks)
            .map(|end| end.get()[1])
            .collect();
        let within = |margin: f32| {
            let first = ends.partition_point(|end| *end < -margin);
            let last = ends.partition_point(|end| *end < window + margin);
            first..(last + 1).min(chunks)
        };
        let (need, near) = (within(window * 0.5), self.near(window));
        if need.start >= near.start && need.end <= near.end {
            return false;
        }
        self.near = Some(within(window));
        true
    }

    /// Closes what floats over the page.
    pub fn close(&mut self) {
        (self.menu, self.turning) = (None, false);
    }
}

/// Room above and below a block, over the height of its lines.
fn room(what: What) -> [f32; 2] {
    match what {
        What::Head(1) => [16.0, 0.0],
        What::Head(2) => [14.0, 0.0],
        What::Head(_) => [10.0, 1.0],
        What::Callout | What::Quote => [4.0, 4.0],
        What::Code | What::Fence | What::Query => [4.0, 4.0],
        What::Table | What::Flow | What::Picture(_) | What::File(_) => [4.0, 4.0],
        _ => [2.0, 2.0],
    }
}

/// How much of a filled block's box shows above and below its words.
fn lip(what: What) -> f32 {
    match what {
        What::Callout | What::Quote => 11.0,
        what if what.is_code() => 8.0,
        _ => 0.0,
    }
}

/// Whether two blocks in a row share one box.
fn shares(above: What, below: What) -> bool {
    (above.is_code() && below.is_code()) || (above, below) == (What::Quote, What::Quote)
}

fn size_of(level: u8) -> f32 {
    match level {
        1 => 26.0,
        2 => 19.0,
        _ => 15.5,
    }
}

/// A box's hairline, opaque so its strips meet without showing.
fn edge(k: &Kit) -> Color {
    let ink = k.c.border_muted;
    ui::blend(super::notes_page::paper(k), Color { a: 1.0, ..ink }, ink.a)
}

/// Code sits on a plain fill; a callout and a quote have a hairline around them.
fn rimmed(what: What) -> bool {
    matches!(what, What::Callout | What::Quote)
}

/// The strip of a box between two blocks: the end of one, a gap, the start of the next.
/// `past` is how far a box reaches past the words' right edge here.
fn between(above: Option<What>, below: Option<What>, past: f32, k: &Kit) -> El {
    let cap = |what: Option<What>, first: bool| {
        let Some(what) = what.filter(|what| lip(*what) > 0.0) else {
            return el();
        };
        // The rounded end of a taller box, cut off where the lines go on.
        let (high, y) = (lip(what), if first { 0.0 } else { lip(what) - 40.0 });
        el().w_full().h(high).child(
            el().pin(Some(0.0), Some(0.0), Some(-past), None)
                .h(high)
                .clip_rounded(0.0)
                .child(
                    el().absolute(0.0, y)
                        .w_full()
                        .h(40.0)
                        .radius(10.0)
                        .fill(ui::sunk(k))
                        .border(1.0, if rimmed(what) { edge(k) } else { ui::sunk(k) }),
                ),
        )
    };
    col()
        .w_full()
        .preserve_focus_on_press(true)
        .child(cap(above, false))
        .child(rune::spacer())
        .child(cap(below, true))
}

/// The right end of a box beside a block's lines, which the field's own fill stops short of,
/// and its hairlines. The same words, unseen, give it the height they wrap to.
fn sides(body: &str, part: &Part, spans: &[Span], style: TextStyle, k: &Kit) -> El {
    let words = part.words();
    let shift = |byte: usize| byte.clamp(words.start, words.end) - words.start;
    let spans: Vec<Span> = spans
        .iter()
        .filter(|span| (span.start as usize) < words.end && span.end as usize > words.start)
        .map(|span| {
            let mut span = span.clone();
            (span.start, span.end) = (
                shift(span.start as usize) as u32,
                shift(span.end as usize) as u32,
            );
            (span.color, span.bg, span.underline) = (None, None, None);
            span
        })
        .collect();
    let gone = doc::inner_hidden(body, part);
    let line = if rimmed(part.what) {
        edge(k)
    } else {
        ui::sunk(k)
    };
    let shown = if words.is_empty() {
        " "
    } else {
        &body[words.clone()]
    };
    el().pin(Some(0.0), Some(0.0), Some(-PAD), None)
        .pl(inset(part.what))
        .pr(PAD)
        .child(
            rune::rich(shown.to_owned(), spans)
                .conceal(
                    gone.into_iter()
                        .map(|gone| shift(gone.start)..shift(gone.end)),
                )
                .font(style)
                .color(Color::TRANSPARENT)
                .inert()
                .w_full()
                .wrap(),
        )
        .child(
            el().pin(None, Some(0.0), Some(0.0), Some(0.0))
                .w(PAD)
                .fill(ui::sunk(k))
                .border_sides([0.0, 1.0, 0.0, 0.0], line),
        )
        .child(
            el().pin(Some(0.0), Some(0.0), None, Some(0.0))
                .w(1.0)
                .fill(line),
        )
}

/// How far a block's words start from the page's left edge.
fn inset(what: What) -> f32 {
    match what {
        What::Todo(_) | What::Bullet | What::Number(_) => INDENT,
        What::Callout => PAD + 26.0,
        What::Quote | What::Code | What::Fence | What::Query => PAD,
        _ => 0.0,
    }
}

fn gap(above: Option<What>, below: Option<What>) -> f32 {
    if let (Some(above), Some(below)) = (above, below)
        && shares(above, below)
    {
        return 0.0;
    }
    let side = |what: Option<What>, at: usize| what.map_or(0.0, |what| room(what)[at] + lip(what));
    side(above, 1) + side(below, 0)
}

/// Everything the field needs to show Markdown as what it means.
#[derive(Default)]
struct Dress {
    hidden: Vec<Range<usize>>,
    swaps: Vec<(Range<usize>, String)>,
    spans: Vec<Span>,
    strikes: Vec<(usize, usize, Option<Color>)>,
    lines: Vec<LineLayout>,
    fills: Vec<LineFill>,
}

impl Dress {
    fn new(s: &App, all: &[Part], k: &Kit) -> Self {
        let mut made = Self::default();
        for part in all {
            made.block(s, part, k);
        }
        made
    }

    fn block(&mut self, s: &App, part: &Part, k: &Kit) {
        let (c, body) = (&k.c, &s.note_body.text);
        let words = part.words();
        let empty_head = matches!(part.what, What::Head(_)) && words.is_empty();
        if empty_head {
            // Nothing is typed yet, but the caret already has the heading's height.
            self.swaps.push((part.range.clone(), "\u{200b}".to_owned()));
        } else {
            for gone in [part.range.start..words.start, words.end..part.range.end] {
                if !gone.is_empty() {
                    self.hidden.push(gone);
                }
            }
        }
        self.hidden.extend(doc::inner_hidden(body, part));

        let inset = inset(part.what);
        let count = body[part.range.clone()].matches('\n').count() + 1;
        self.lines.extend(std::iter::repeat_n(
            LineLayout {
                first_line_x: inset,
                wrap_x: inset,
                nowrap: false,
            },
            count,
        ));
        if lip(part.what) > 0.0 {
            // An empty line still has a box: its own marker or line break is covered.
            let end = part.range.end.max(part.range.start + 1).min(body.len());
            self.fills.push(
                LineFill::new(part.range.start, end)
                    .bg(ui::sunk(k))
                    .radius(0.0),
            );
        }
        if part.what.is_object() || (words.is_empty() && !empty_head) {
            return;
        }
        if part.what.is_code() {
            return self.code(body, part, k);
        }

        let mut base = Span::new(words.start, words.end);
        match part.what {
            What::Head(level) => {
                base.size = Some(size_of(level));
                base.weight = Some(match s.nv.font {
                    Font::Plain => HEADING_WEIGHT,
                    _ => 600.0,
                });
                base.color = Some(c.text_base);
            }
            What::Todo(true) => {
                base.color = Some(c.text_faint);
                self.strikes.push((words.start, words.end, None));
            }
            What::Quote => base.italic = true,
            What::Page(id) => {
                let found = s
                    .store
                    .note(id)
                    .is_some_and(|note| note.deleted_at.is_none());
                base.color = Some(if found { c.text_base } else { c.text_faint });
                base.underline = found.then_some(c.text_faint);
            }
            _ => {}
        }
        if empty_head {
            (base.start, base.end) = (part.range.start as u32, part.range.end as u32);
            self.spans.push(base);
            return;
        }
        if !part.what.is_prose() {
            self.spans.push(base);
            return;
        }
        let heading = matches!(part.what, What::Head(_));
        let mut at = words.start;
        for (run, look) in runs(&body[words.clone()]) {
            let run = run.start + words.start..run.end + words.start;
            if at < run.start {
                self.push(&base, at..run.start);
            }
            let mut span = base.clone();
            if look & BOLD != 0 && !heading {
                span.weight = Some(600.0);
                if part.what != What::Todo(true) {
                    span.color = Some(c.text_base);
                }
            }
            span.italic |= look & ITALIC != 0;
            if look & CODE != 0 {
                span.mono = true;
                span.weight = Some(400.0);
                span.size = Some(base.size.unwrap_or(SIZE) - 1.0);
                span.bg = Some(c.text_base.alpha(0.08));
                span.bg_pad = 3.0;
            }
            if look & LINK != 0 {
                let known = page_named(s, &body[run.clone()]).is_some();
                span.color = Some(if known { c.text_base } else { c.text_muted });
                span.underline = Some(c.text_faint);
            }
            self.push(&span, run.clone());
            at = run.end;
        }
        if at < words.end {
            self.push(&base, at..words.end);
        }
    }

    fn push(&mut self, like: &Span, range: Range<usize>) {
        let mut span = like.clone();
        (span.start, span.end) = (range.start as u32, range.end as u32);
        self.spans.push(span);
    }

    /// Code in its own face, coloured by the language it names.
    fn code(&mut self, body: &str, part: &Part, k: &Kit) {
        let words = part.words();
        let first = body[part.range.clone()].lines().next().unwrap_or_default();
        let lang = match part.what {
            What::Query => Some("sql"),
            _ => super::notes_code::lang(first),
        };
        let mut base = Span::new(words.start, words.end);
        base.mono = true;
        base.size = Some(13.0);
        let theme = rune_kit::syntax::SyntaxTheme::from_kit(k);
        let colored = lang.map_or(Vec::new(), |lang| {
            theme.spans(
                &rune_kit::syntax::highlight(Some(lang), &body[words.clone()]),
                words.start,
            )
        });
        let mut at = words.start;
        for span in colored {
            let run = (span.start as usize).max(at)..(span.end as usize).min(words.end);
            if run.is_empty() {
                continue;
            }
            if at < run.start {
                self.push(&base, at..run.start);
            }
            let mut like = base.clone();
            (like.color, like.italic) = (span.color, span.italic);
            at = run.end;
            self.push(&like, run);
        }
        if at < words.end {
            self.push(&base, at..words.end);
        }
    }
}

/// The page `[[title]]` means.
fn page_named(s: &App, title: &str) -> Option<i64> {
    s.store
        .notes
        .iter()
        .find(|note| note.title == title && note.deleted_at.is_none())
        .map(|note| note.id)
}

/// The page a byte of the text links to.
fn link_at(s: &App, byte: usize) -> Option<i64> {
    let (body, all) = (&s.note_body.text, parts(&s.note_body.text));
    let part = &all[doc::at(&all, byte)];
    let words = part.words();
    if !words.contains(&byte) {
        return None;
    }
    match part.what {
        What::Page(id) => s
            .store
            .note(id)
            .filter(|note| note.deleted_at.is_none())
            .map(|note| note.id),
        what if what.is_prose() => runs(&body[words.clone()])
            .into_iter()
            .find(|(run, look)| look & LINK != 0 && run.contains(&(byte - words.start)))
            .and_then(|(run, _)| {
                page_named(s, &body[run.start + words.start..run.end + words.start])
            }),
        _ => None,
    }
}

/// The name a block's measured height is kept under.
fn measure_key(what: What, tables: usize, index: usize) -> String {
    match what {
        What::Picture(id) => format!("picture-{id}"),
        What::File(id) => format!("file-{id}"),
        What::Table => format!("table-{tables}"),
        What::Flow => format!("flow-{index}"),
        _ => "line".to_owned(),
    }
}

/// An object over the empty line its Markdown leaves.
fn object(s: &App, part: &Part, line: usize, index: usize, k: &Kit) -> El {
    let body = &s.note_body.text[part.range.clone()];
    match part.what {
        What::Table => {
            let mut table = col().w_full().hover_group();
            for (at, found) in body.split('\n').enumerate() {
                table = table.child(super::notes_table::view(s, line + at, found, k));
            }
            table
        }
        What::Flow => {
            let source = doc::flow_source(body).unwrap_or(body);
            let stored = body.to_owned();
            let original = body.to_owned();
            let range = part.range.clone();
            let shown = super::assistant_flow::picture(source, 700.0, k)
                .map(|picture| {
                    el().key(format!("note-flow-{index}"))
                        .w_full()
                        .role("figure")
                        .label(t("Flow").to_owned())
                        .description(source.to_owned())
                        .child(picture)
                })
                .unwrap_or_else(|| {
                    text(source.to_owned())
                        .font(face(13.0, 400.0))
                        .color(k.c.text_base)
                        .wrap()
                        .w_full()
                });
            col().w_full().gap(2.0)
                .child(
                    row().w_full().gap(2.0).child(rune::spacer()).child(
                        super::assistant_view::tool(&ui::PENCIL, t("Edit"), k)
                            .key(format!("note-flow-edit-{index}"))
                            .on_press(move |s: &mut App| {
                                s.nv.live.flow_edit = Some(FlowEdit {
                                    draft: rune::TextEdit::new(original.clone()),
                                    original: original.clone(),
                                    range: range.clone(),
                                });
                            }),
                    ).child(
                        super::assistant_view::tool(&ui::COPY, t("Copy editable diagram"), k)
                            .key(format!("note-flow-copy-{index}"))
                            .preserve_focus_on_press(true)
                            .on_press_tx(move |_: &mut App, tx: &mut Tx| tx.copy(stored.clone())),
                    ),
                )
                .child(shown)
        }
        What::Picture(id) => super::notes_images::picture(s, body, k)
            .key(format!("note-picture-{id}"))
            .on_press(move |s: &mut App| {
                s.nv.zoom = Some(super::notes_images::Zoom::open(s, id));
            }),
        What::File(_) => super::notes_files::card(s, body, k),
        _ => row()
            .w_full()
            .h(LINE)
            .center_y()
            .child(el().w_full().h(1.0).fill(k.c.border_base)),
    }
}

pub(super) fn flow_editor(s: &App, k: &Kit, layer: &mut Vec<El>, width: f32) {
    use super::parts::{Look, btn};

    let Some(edit) = &s.nv.live.flow_edit else { return };
    let panel = col()
        .w((width - 32.0).clamp(240.0, 640.0))
        .padding(20.0)
        .gap(12.0)
        .radius(12.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(text(t("Flow")).font(face(16.0, 600.0)).color(k.c.text_base))
        .child(
            TextArea::new(&edit.draft)
                .width(None)
                .auto_grow(7, 14)
                .return_inserts_newline(true)
                .on_edit(|s: &mut App| &mut s.nv.live.flow_edit.as_mut().unwrap().draft)
                .build(k)
                .key("note-flow-source"),
        )
        .child(
            row().w_full().gap(8.0).child(rune::spacer())
                .child(btn(None, t("Cancel"), Look::Outline, false, k)
                    .key("note-flow-cancel")
                    .on_press(|s: &mut App| s.nv.live.flow_edit = None))
                .child(btn(None, t("Save"), Look::Primary, false, k)
                    .key("note-flow-save")
                    .on_press_tx(|s: &mut App, tx: &mut Tx| {
                        let Some(edit) = s.nv.live.flow_edit.take() else { return };
                        if s.note_body.text.get(edit.range.clone()) == Some(edit.original.as_str())
                            && edit.original != edit.draft.text
                        {
                            let mut next = s.note_body.text.clone();
                            next.replace_range(edit.range, &edit.draft.text);
                            act(s, tx, |body| doc::rewrite(body, &next));
                        }
                    })),
        );
    rune_kit::headless::Dialog::new("note-flow-editor")
        .open(true)
        .modal(true)
        .click_outside(false)
        .label(t("Flow"))
        .scrim(el().fill(super::quick_sheet::scrim()))
        .layer_box(col().center())
        .content(panel)
        .on_close(|s: &mut App| s.nv.live.flow_edit = None)
        .build(layer);
}

/// What stands in the margin of a block's first line: its bullet, number, box or sign.
fn lead(part: &Part, index: usize, words: &str, font: Font, k: &Kit) -> Option<El> {
    let soft = k.c.text_base.alpha(0.86);
    let sign = |sign: String| {
        text(sign)
            .font(font.on(face(SIZE, 400.0).lh(LINE), true))
            .color(soft)
            .inert()
    };
    let made = match part.what {
        What::Bullet => sign("•".to_owned()).absolute(0.0, 0.0),
        What::Number(count) => sign(format!("{count}.")).absolute(0.0, 0.0),
        What::Todo(done) => ui::tick(done, k)
            .key(format!("block-check-{index}"))
            .label(words.to_owned())
            // The text keeps the keyboard; there Ctrl+Enter ticks the caret's own line.
            .focusable(false)
            .preserve_focus_on_press(true)
            .on_press(move |s: &mut App| {
                doc::tick(&mut s.note_body, index);
                edited(s);
            })
            .absolute(0.0, 4.0),
        What::Callout => el()
            .absolute(PAD, 4.0)
            .child(icon(&ui::INFO, 16.0).color(k.c.warning.fg)),
        _ => return None,
    };
    Some(made)
}

/// The grip beside the block under the pointer: drag it to move the block, press it for more.
fn grip(index: usize, k: &Kit) -> El {
    el().absolute(-24.0, 0.0)
        .w(20.0)
        .h(LINE)
        .center()
        .radius(5.0)
        .hover_fill(k.c.hover)
        .key("block-grip")
        .preserve_focus_on_press(true)
        .label(t("Drag to move, press for more"))
        .role("button")
        .cursor(rune::Cursor::Grab)
        .on_press(move |s: &mut App| {
            let open = s.nv.tools.menu == Some(index);
            s.nv.live.close();
            s.nv.tools.menu = (!open).then_some(index);
        })
        .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
            match drag.phase {
                Phase::Down => {
                    // Held from here on, so the grip stays when the pointer leaves the line.
                    s.nv.tools.spot = drag.window_point();
                    s.nv.tools.grab = Some([index, index]);
                }
                Phase::Move => {
                    s.nv.tools.menu = None;
                    let at = drag.window_point();
                    // The pointer is in the margin; the text it is level with starts further in.
                    tx.text_offset_at(FIELD, at[0] + 60.0, at[1], |s: &mut App, byte, _| {
                        let Some(byte) = byte else { return };
                        let to = doc::at(&parts(&s.note_body.text), byte);
                        if let Some(held) = &mut s.nv.tools.grab {
                            held[1] = to;
                        }
                    });
                    tx.instant();
                }
                Phase::Up => {
                    let Some([from, to]) = s.nv.tools.grab.take() else {
                        return;
                    };
                    if drag.cancelled() || from == to {
                        return;
                    }
                    doc::shift(&mut s.note_body, from, if to > from { to + 1 } else { to });
                    s.nv.live.hover = None;
                    edited(s);
                }
            }
        })
        .child(icon(&ui::GRIP, 14.0).color(k.c.text_faint))
}

/// The page's text, typed in anywhere.
pub fn body(s: &App, k: &Kit, window: f32) -> El {
    let c = &k.c;
    let (edit, live) = (&s.note_body, &s.nv.live);
    let all = parts(&edit.text);
    let dress = Dress::new(s, &all, k);
    let marks = found(s, &dress);
    let (from, to) = edit.range();
    let here = doc::at(&all, edit.focus);
    let on_object = from == to && all[here].what.is_object();

    let style = match s.nv.font {
        Font::Plain => TextStyle {
            family: rune::Family::Named(FAMILY),
            ..TextStyle::new(SIZE, 400.0).lh(LINE)
        },
        font => {
            let style = font.on(face(SIZE, 400.0), true);
            // Line heights follow the size of the letters, so this keeps the page's rhythm.
            style.lh(LINE)
        }
    };
    // Every line widget has the field work out all it was told so far, so they go on first,
    // over the bare text.
    let mut bare = edit.clone();
    bare.clear_concealed();
    bare.clear_replacements();
    let mut field = rune::text_input(&bare, style);

    let chunks = all.len().div_ceil(CHUNK);
    let near = live.near(window);
    let drawn = |chunk: usize| {
        near.contains(&chunk)
            || [from, to, edit.focus]
                .iter()
                .any(|at| doc::at(&all, *at) / CHUNK == chunk)
            || s.nv.tools.menu.is_some_and(|at| at / CHUNK == chunk)
            || live.goal.is_some_and(|(at, _)| at / CHUNK == chunk)
    };
    live.ends
        .borrow_mut()
        .resize_with(chunks, || rune::Live::new([0.0; 4]));
    // Room not given yet, of blocks that aren't drawn.
    let mut owed = 0.0;
    let (mut line, mut tables) = (0, 0);
    for (index, part) in all.iter().enumerate() {
        let what = part.what;
        let words = &edit.text[part.words()];
        let first = line;
        line += edit.text[part.range.clone()].matches('\n').count() + 1;
        let last = index + 1 == all.len() || (index + 1) % CHUNK == 0;
        let end = |strip: El| match last {
            true => strip.drawn_rect_into(&live.ends.borrow()[index / CHUNK]),
            false => strip,
        };
        let next = all.get(index + 1).map(|next| next.what);
        let below = gap(Some(what), next);

        let object_name = what.is_object().then(|| measure_key(what, tables, index));
        tables += usize::from(what == What::Table);
        let known = object_name
            .as_ref()
            .map(|name| live.heights.get(name).copied());
        // An object that was never measured is drawn once wherever it is.
        if !drawn(index / CHUNK) && known != Some(None) {
            if let Some(high) = known.flatten() {
                owed += (high - LINE).max(SLIVER);
            }
            owed += below;
            if last {
                let strip = end(el().opacity(0.0));
                field = field.line_widget(part.range.end, owed.max(SLIVER), strip);
                owed = 0.0;
            }
            continue;
        }

        // Marks beside the first line hang from a sliver under it, so they move with the text.
        let mut hung = el();
        let mut any = false;
        let high = match what {
            What::Head(level) => size_of(level) * LINE / SIZE,
            _ => LINE,
        };
        if lip(what) > 0.0 {
            let sides = sides(&edit.text, part, &dress.spans, style, k);
            (hung, any) = (hung.child(sides), true);
        }
        if let Some(sign) = lead(part, index, words, s.nv.font, k) {
            (hung, any) = (hung.child(sign), true);
        }
        let hint = match what {
            What::Text
                if words.is_empty()
                    && (edit.text.is_empty() || (edit.focused && here == index)) =>
            {
                Some((t("Type / for blocks"), face(SIZE, 400.0).lh(high)))
            }
            What::Head(level) if words.is_empty() => {
                Some((t("Heading"), ui::display(size_of(level), 500.0).lh(high)))
            }
            _ => None,
        };
        if let Some((hint, font)) = hint {
            let hint = text(hint)
                .font(font)
                .color(c.text_faint)
                .inert()
                .absolute(0.0, 0.0);
            (hung, any) = (hung.child(hint), true);
        }
        if live.hover == Some(index) || s.nv.tools.menu == Some(index) {
            (hung, any) = (hung.child(grip(index, k)), true);
        }
        if let Some([from, to]) = s.nv.tools.grab
            && to == index
            && from != to
        {
            let y = if to > from { high + 1.0 } else { -3.0 };
            let line = el()
                .absolute(0.0, y)
                .w_full()
                .h(2.0)
                .radius(1.0)
                .fill(ui::rgb("#3d7eff"));
            (hung, any) = (hung.child(line), true);
        }
        if live.goal.is_some_and(|(at, _)| at == index) {
            let mark = el()
                .absolute(0.0, 0.0)
                .w(1.0)
                .h(high)
                .inert()
                .key("block-goal");
            let mark = mark.on_mount(|s: &mut App, tx: &mut Tx| {
                if let Some((_, came @ false)) = &mut s.nv.live.goal {
                    *came = true;
                    tx.scroll_into_view("block-goal");
                }
            });
            (hung, any) = (hung.child(mark), true);
        }
        let named = matches!(what, What::Head(_)) || s.nv.tools.menu == Some(index);
        if any || named {
            let hung = hung
                .absolute(0.0, -high)
                .w_full()
                .h(high)
                .key(format!("block-{index}"));
            field = field.line_widget(part.range.start, SLIVER, el().child(hung));
        }

        if let Some(name) = object_name {
            let guess = match what {
                What::Table => 34.0 * (line - first) as f32,
                What::Picture(_) | What::Flow => 260.0,
                What::File(_) => 54.0,
                _ => LINE,
            };
            let high = live.heights.get(&name).copied().unwrap_or(guess);
            let chosen = if from == to {
                on_object && here == index && edit.focused
            } else {
                from <= part.range.start && part.range.end <= to
            };
            let ring = el()
                .pin(Some(-4.0), Some(-3.0), Some(-4.0), Some(-3.0))
                .radius(9.0)
                .fill(if chosen {
                    ui::rgb("#3d7eff").alpha(0.14)
                } else {
                    Color::TRANSPARENT
                })
                .border(
                    1.5,
                    if chosen {
                        ui::rgb("#3d7eff").alpha(0.6)
                    } else {
                        Color::TRANSPARENT
                    },
                );
            let shown = col()
                .pin(Some(0.0), Some(-LINE), Some(-PAD), None)
                .key(format!("object-{index}"))
                .on_layout_tx(move |s: &mut App, rect, tx: &mut Tx| {
                    let known = s.nv.live.heights.get(&name).copied().unwrap_or(guess);
                    if (known - rect[3]).abs() > 0.5 {
                        s.nv.live.heights.insert(name.clone(), rect[3]);
                    } else {
                        tx.live_only();
                    }
                })
                .children(chosen.then_some(ring))
                .child(object(s, part, first, index, k));
            field = field.line_widget(part.range.end, (high - LINE).max(SLIVER), el().child(shown));
        }

        let high = below + std::mem::take(&mut owed);
        if high > 0.0 || last {
            let strip = if lip(what) > 0.0 || next.is_some_and(|next| lip(next) > 0.0) {
                between(Some(what), next, PAD, k)
            } else {
                // Invisible, so a press here still lands in the text.
                el().opacity(0.0)
            };
            field = field.line_widget(part.range.end, high.max(SLIVER), end(strip));
        }
    }
    let field = field
        .key(FIELD)
        .label(t("Page text"))
        .w_full()
        .pr(PAD)
        .wrap()
        .color(c.text_base.alpha(0.86))
        .return_inserts_newline(true)
        .line_home_end(true)
        .caret(
            if on_object {
                Color::TRANSPARENT
            } else {
                c.text_base
            },
            ui::rgb("#3d7eff").alpha(0.28),
        )
        .spans(dress.spans.clone())
        .strikes(dress.strikes)
        .replace_ranges(dress.swaps)
        .conceal(dress.hidden)
        .line_layouts(dress.lines)
        .line_fills(dress.fills)
        .text_highlights(marks)
        .on_edit(|s: &mut App| &mut s.note_body)
        .on_input_change(changed)
        .on_input_selection(|s: &mut App, _| moved(s))
        .on_input_key(key)
        .on_input_press(press)
        .on_input_paste(|s: &mut App, content, _| super::notes_page::paste_content(s, content))
        .field_menu(
            super::notes_files::extend_menu,
            super::notes_files::menu_pick,
        );

    let top = all.first().map(|part| part.what);
    col()
        .w_full()
        .on_drawn_layout_tx(move |s: &mut App, _, tx: &mut Tx| {
            if !s.nv.live.follow(chunks, window) {
                tx.live_only();
            }
        })
        .on_pointer_move_local(|s: &mut App, at: rune::PointerEvent, tx: &mut Tx| {
            s.nv.live.pressing = at.pressing;
            if at.pressing || s.nv.tools.menu.is_some() {
                return;
            }
            tx.text_offset_at(
                FIELD,
                at.window_x.max(at.window_x - at.x + 60.0),
                at.window_y,
                |s: &mut App, byte, _| {
                    let over = byte.map(|byte| doc::at(&parts(&s.note_body.text), byte));
                    s.nv.live.hover = over;
                },
            );
        })
        .on_hover_change(|s: &mut App, on: bool, _: &mut Tx| {
            if !on && s.nv.tools.menu.is_none() && s.nv.tools.grab.is_none() {
                s.nv.live.hover = None;
            }
        })
        .child(between(None, top, 0.0, k).h(gap(None, top)))
        .child(field)
}

/// The least height a line widget may have.
const SLIVER: f32 = 0.01;

/// The words Ctrl+F finds, marked where they show: past the markers hidden before them.
fn found(s: &App, dress: &Dress) -> Vec<rune::TextHighlight> {
    let Some(query) = s.nv.source.as_ref().map(|search| search.words()) else {
        return Vec::new();
    };
    if query.is_empty() {
        return Vec::new();
    }
    let mut shown = rune::TextEdit::new(s.note_body.text.clone());
    shown.set_concealed(dress.hidden.iter().cloned());
    shown.set_replacements(dress.swaps.iter().cloned());
    let map = shown.display_map();
    s.note_body
        .text
        .match_indices(query)
        .flat_map(|(at, _)| {
            map.map_range(at, at + query.len())
                .into_iter()
                .map(move |(from, to)| (at, from as usize..to as usize))
        })
        .map(|(at, range)| {
            rune::TextHighlight::new(range, ui::rgb("#edbe5a").alpha(0.35))
                .key(format!("find-{at}"))
        })
        .collect()
}

/// Opens the page at a line of its text, counted from 1, with the caret at the line's end.
pub fn go_to_line(s: &mut App, line: usize) {
    let body = &s.note_body.text;
    let Some(row) = body.split('\n').nth(line.saturating_sub(1)) else {
        return;
    };
    let end = row.as_ptr() as usize - body.as_ptr() as usize + row.len();
    let index = doc::at(&parts(body), end);
    s.note_body.set_caret(end);
    doc::settle(&mut s.note_body);
    (s.note_body.focused, s.nv.titling) = (true, false);
    s.nv.live.goal = Some((index, false));
}

/// After the field changed its text by itself.
fn changed(s: &mut App, tx: &mut Tx) {
    doc::after_typing(&mut s.note_body);
    settled(s, tx);
}

/// After any edit: the menu for a `/` or `[[` opens or closes, and the note is saved soon.
fn settled(s: &mut App, _: &mut Tx) {
    doc::settle(&mut s.note_body);
    edited(s);
    let live = &mut s.nv.live;
    (live.hover, live.turning) = (None, false);
    s.nv.tools.menu = None;
    let asked = doc::command(&s.note_body).or_else(|| doc::linking(&s.note_body));
    let asked = asked.filter(|range| live.shut != Some(range.start));
    if asked.is_none()
        && live
            .shut
            .is_some_and(|at| !s.note_body.text[at.min(s.note_body.text.len())..].starts_with('/'))
    {
        live.shut = None;
    }
    if live.menu.as_ref().map(|range| range.end) != asked.as_ref().map(|range| range.end) {
        s.nv.tools.pick = 0;
    }
    s.nv.live.menu = asked.filter(|range| tools::has_items(s, range));
}

/// After the caret or the selection moved without an edit.
fn moved(s: &mut App) {
    doc::settle(&mut s.note_body);
    (s.nv.block, s.nv.cell) = (None, None);
    s.nv.titling = false;
    let live = &mut s.nv.live;
    live.pend = 0;
    let caret = s.note_body.focus;
    if live.menu.as_ref().is_some_and(|range| range.end != caret) {
        live.menu = None;
    }
    live.turning = false;
    s.nv.tools.menu = None;
}

/// A plain click on a page link opens the page.
fn press(s: &mut App, press: &rune::InputPress, _: &mut Tx) -> bool {
    s.nv.live.close();
    s.nv.tools.menu = None;
    let mods = press.mods();
    if press.clicks() > 1 || mods.shift || mods.alt {
        return false;
    }
    let Some(id) = press.glyph_offset().and_then(|byte| link_at(s, byte)) else {
        return false;
    };
    super::notes::open_note(s, id);
    true
}

/// An edit made here and not by the field.
pub fn act(s: &mut App, tx: &mut Tx, edit: impl FnOnce(&mut rune::TextEdit)) {
    edit(&mut s.note_body);
    settled(s, tx);
}

fn key(s: &mut App, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    let (alt, shift) = (key.mods.alt, key.mods.shift);
    if s.nv.live.menu.is_some() || s.nv.live.turning || s.nv.tools.menu.is_some() {
        match key.key {
            Key::Down if !alt => return tools::step(s, true, tx),
            Key::Up if !alt => return tools::step(s, false, tx),
            Key::Enter | Key::Tab if tools::pick(s, tx) => return true,
            Key::Escape => {
                if let Some(range) = s.nv.live.menu.take() {
                    s.nv.live.shut = Some(range.start);
                }
                s.nv.live.close();
                s.nv.tools.menu = None;
                return true;
            }
            _ => {}
        }
    }
    let here = |s: &App| doc::at(&parts(&s.note_body.text), s.note_body.focus);
    match &key.key {
        Key::Escape if s.nv.source.take().is_some() => true,
        Key::Enter if key.mods.cmd => {
            let at = here(s);
            act(s, tx, |edit| doc::tick(edit, at));
            true
        }
        Key::Enter => {
            act(s, tx, doc::enter);
            true
        }
        Key::Backspace | Key::Delete => {
            let back = key.key == Key::Backspace;
            let before = state(s);
            let done = if back {
                doc::backspace(&mut s.note_body)
            } else {
                doc::delete(&mut s.note_body)
            };
            if before == state(s) {
                return done;
            }
            if !done {
                // The field already chose what to delete, so a caret moved here deletes here.
                doc::delete_letter(&mut s.note_body, back);
            }
            settled(s, tx);
            true
        }
        Key::Up | Key::Down if alt => {
            let at = here(s);
            let to = if key.key == Key::Up {
                at.checked_sub(1)
            } else {
                Some(at + 2)
            };
            let count = parts(&s.note_body.text).len();
            if let Some(to) = to.filter(|to| *to <= count) {
                act(s, tx, |edit| doc::shift(edit, at, to));
            }
            true
        }
        Key::Up if !shift && here(s) == 0 => {
            // From the first line up is the title.
            tx.text_line(FIELD, s.note_body.focus, |s: &mut App, line, _| {
                if line.is_some_and(|line| line.prev.is_none()) {
                    s.note_body.focused = false;
                    s.note_title.focused = true;
                    s.nv.titling = true;
                }
            });
            false
        }
        Key::Tab => {
            let all = parts(&s.note_body.text);
            if !shift && all[doc::at(&all, s.note_body.focus)].what.is_code() {
                act(s, tx, |edit| edit.insert("  "));
                return true;
            }
            false
        }
        Key::Command('b') => look(s, tx, BOLD),
        Key::Command('i') => look(s, tx, ITALIC),
        Key::Command('e') => look(s, tx, CODE),
        Key::Command('d') => {
            let at = here(s);
            act(s, tx, |edit| doc::duplicate(edit, at));
            true
        }
        Key::Command('f') | Key::Command('h') => {
            super::notes_source::open(s, tx);
            true
        }
        Key::Command('x') if s.note_body.range().0 != s.note_body.range().1 => {
            let copied = s.note_body.selected().to_owned();
            if !doc::cut(&mut s.note_body) {
                return false;
            }
            tx.copy(copied);
            settled(s, tx);
            true
        }
        Key::Text(letters) if !key.is_command_chord() => {
            let pend = std::mem::take(&mut s.nv.live.pend);
            if pend != 0 && letters.trim() == letters {
                let letters = letters.clone();
                act(s, tx, |edit| doc::type_styled(edit, &letters, pend));
                return true;
            }
            let before = state(s);
            doc::before_typing(&mut s.note_body);
            if before == state(s) {
                return false;
            }
            let letters = letters.clone();
            act(s, tx, |edit| {
                edit.insert(&letters);
                doc::after_typing(edit);
            });
            true
        }
        _ => false,
    }
}

/// What tells whether an edit changed anything: the text's length and what is selected.
fn state(s: &App) -> (usize, usize, usize) {
    (
        s.note_body.text.len(),
        s.note_body.anchor,
        s.note_body.focus,
    )
}

/// Bold, italic or code for the selection, or for the letters typed next.
pub fn look(s: &mut App, tx: &mut Tx, look: u8) -> bool {
    let (from, to) = s.note_body.range();
    if from != to {
        act(s, tx, |edit| doc::style(edit, look));
    } else if s.nv.live.pend & look != 0 {
        s.nv.live.pend &= !look;
    } else if doc::pend(&mut s.note_body, look) {
        s.nv.live.pend |= look;
    }
    true
}

/// Puts the caret at the end of the text, on an empty line of its own.
pub fn below(s: &mut App, tx: &mut Tx) {
    let all = parts(&s.note_body.text);
    let last = all.last().filter(|part| !part.range.is_empty());
    let end = s.note_body.text.len();
    s.note_body.set_caret(end);
    if last.is_some() {
        s.note_body.insert("\n");
        edited(s);
    }
    moved(s);
    tx.focus(FIELD, false);
}

/// The bar over a selection: the block's kind, bold, italic and code.
pub fn bar(s: &App, picked: &[[f32; 4]], window: (f32, f32), k: &Kit, layer: &mut Vec<El>) {
    let (from, to) = s.note_body.range();
    let live = &s.nv.live;
    let Some(first) = picked.first() else { return };
    if from == to || live.pressing || !s.note_body.focused {
        return;
    }
    let all = parts(&s.note_body.text);
    let which = doc::chosen(&s.note_body, &all);
    if all[which.clone()].iter().all(|part| part.what.is_object()) {
        return;
    }
    let top = picked.iter().map(|rect| rect[1]).fold(f32::MAX, f32::min);
    let end = picked
        .iter()
        .map(|rect| rect[1] + rect[3])
        .fold(0.0, f32::max);
    if end < 60.0 || top > window.1 - 20.0 {
        return;
    }
    // Over the selection, or under it when that would cover the top bar.
    let y = if top - 44.0 > 52.0 {
        top - 44.0
    } else {
        (end + 8.0).min(window.1 - 48.0)
    };
    let x = first[0].min(window.0 - 320.0).max(8.0);
    let kinds = tools::kind_name(&all[which.start]);
    let button = |key: &'static str, label: &'static str, on: bool| {
        row()
            .h(28.0)
            .min_w(28.0)
            .px(7.0)
            .gap(6.0)
            .center()
            .radius(7.0)
            .fill(if on { k.c.hover } else { Color::TRANSPARENT })
            .hover_fill(k.c.hover)
            .key(key)
            .role("button")
            .label(t(label))
    };
    let letter = |sign: &str, weight: f32| {
        text(sign.to_owned())
            .font(face(13.0, weight))
            .color(k.c.text_base)
    };
    let mark = |key, label, sign: El, look: u8| {
        button(key, label, doc::is(&s.note_body, look))
            .child(sign)
            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                self::look(s, tx, look);
            })
    };
    use ui::Finish;
    let mut bar = row()
        .absolute(x, y)
        .h(36.0)
        .px(4.0)
        .gap(2.0)
        .center_y()
        .radius(12.0)
        .floating(k)
        .key("format-bar")
        .preserve_focus_on_press(true)
        .role("toolbar")
        .label(t("Format"))
        .child(
            button("format-kind", "Turn into", live.turning)
                .child(text(t(kinds)).font(face(13.0, 500.0)).color(k.c.text_base))
                .child(icon(&ui::CHEVRON_DOWN, 13.0).color(k.c.text_faint))
                .on_press(|s: &mut App| {
                    s.nv.live.turning = !s.nv.live.turning;
                    s.nv.tools.pick = 0;
                }),
        );
    if !picked.is_empty() {
        bar = bar
            .child(el().w(1.0).h(18.0).mx(4.0).fill(k.c.border_muted))
            .child(mark("format-bold", "Bold", letter("B", 700.0), BOLD))
            .child(mark(
                "format-italic",
                "Italic",
                rune::rich("I", vec![Span::new(0, 1).italic()])
                    .font(face(13.0, 500.0))
                    .color(k.c.text_base),
                ITALIC,
            ))
            .child(mark(
                "format-code",
                "Code",
                icon(&ui::CODE, 14.0).color(k.c.text_base),
                CODE,
            ));
    }
    layer.push(bar);
    if live.turning {
        tools::turn_menu(s, [x, y, 120.0, 36.0], window, k, layer);
    }
}

#[cfg(test)]
#[path = "notes_live_tests.rs"]
mod tests;

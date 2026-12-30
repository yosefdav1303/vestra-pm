//! Tables in a Vestra Bot chat reply: each one scrolls sideways when wide and has its own Copy button.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use rune::{El, Tx, col, el, row, spacer, text};
use rune_kit::{Kit, Markdown};

use super::assistant_view::tool;
use super::parts::{Look, btn, face};
use crate::App;
use crate::i18n::t;
use crate::ui;

/// A piece of a reply: markdown text, or one table.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Piece {
    Text(String),
    Table { source: String, tsv: String },
    /// A mermaid block that can be drawn.
    Flow(String),
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Collects all CommonMark link reference definitions (including `[^1]: ...` footnote-style
/// definitions) in source order so each split piece can still resolve them.
fn reference_definitions(words: &str) -> String {
    let parser = Parser::new_ext(words, options());
    let mut spans: Vec<Range<usize>> = parser
        .reference_definitions()
        .iter()
        .map(|(_, def)| def.span.clone())
        .collect();
    spans.sort_by_key(|range| range.start);
    spans
        .into_iter()
        .map(|range| words[range].trim())
        .collect::<Vec<_>>()
        .join("\n")
}

fn with_defs(piece: &str, defs: &str) -> String {
    if defs.is_empty() {
        piece.to_owned()
    } else {
        format!("{piece}\n\n{defs}")
    }
}

fn has_visible_markdown(slice: &str) -> bool {
    !slice.trim().is_empty() && Parser::new_ext(slice, options()).next().is_some()
}

/// Splits a reply into its top-level tables and the text between them, in order.
/// Nested tables (inside blockquotes or lists) stay inside their surrounding `Piece::Text`
/// and do not get a standalone Copy button.
pub(super) fn reply_pieces(words: &str) -> Vec<Piece> {
    let mut tables = Vec::new();
    let mut flow: Option<(Range<usize>, String)> = None;
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(words, options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    match &tag {
                        Tag::Table(_) => tables.push((range, None)),
                        Tag::CodeBlock(CodeBlockKind::Fenced(kind)) if kind.trim().eq_ignore_ascii_case("mermaid") => {
                            flow = Some((range, String::new()));
                        }
                        _ => {}
                    }
                }
                depth += 1;
            }
            Event::Text(text) => {
                if let Some((_, source)) = &mut flow {
                    source.push_str(&text);
                }
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if let Some((range, source)) = flow.take_if(|_| depth == 0)
                    && super::assistant_flow::draws(&source)
                {
                    tables.push((range, Some(source)));
                }
            }
            _ => {}
        }
    }
    if tables.is_empty() {
        return vec![Piece::Text(words.to_owned())];
    }
    let defs = reference_definitions(words);
    let mut pieces = Vec::new();
    let mut at = 0;
    for (range, flow) in tables {
        let before = &words[at..range.start];
        if has_visible_markdown(before) {
            pieces.push(Piece::Text(with_defs(before, &defs)));
        }
        pieces.push(match flow {
            Some(source) => Piece::Flow(source),
            None => {
                let source = with_defs(words[range.clone()].trim_end(), &defs);
                Piece::Table { tsv: to_tsv(&source), source }
            }
        });
        at = range.end;
    }
    let after = &words[at..];
    if has_visible_markdown(after) {
        pieces.push(Piece::Text(with_defs(after, &defs)));
    }
    pieces
}

/// Every table in a reply, as tab-separated rows (header first), in order.
pub(super) fn tables_tsv(words: &str) -> Vec<String> {
    reply_pieces(words)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Table { tsv, .. } => Some(tsv),
            Piece::Text(_) | Piece::Flow(_) => None,
        })
        .collect()
}

fn is_br_tag(html: &str) -> bool {
    let s = html.trim();
    let Some(inner) = s.strip_prefix('<').and_then(|s| s.strip_suffix('>')) else {
        return false;
    };
    let inner = inner.trim();
    let inner = inner.strip_suffix('/').unwrap_or(inner).trim();
    inner.eq_ignore_ascii_case("br")
}

fn needs_formula_guard(cell: &str) -> bool {
    let mut chars = cell.chars();
    match chars.next() {
        Some('=' | '@') => true,
        Some('+' | '-') => !matches!(chars.next(), Some(c) if c.is_ascii_digit()),
        _ => false,
    }
}

/// A cell without the numbers of its pages, which mean nothing in a spreadsheet.
fn unnumbered(cell: &str) -> String {
    let numbered = |word: &&str| {
        let inner = word.strip_prefix('[').and_then(|rest| rest.strip_suffix(']'));
        !inner.is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    };
    cell.split(' ').filter(numbered).collect::<Vec<_>>().join(" ")
}

fn clean_cell(raw: &str) -> String {
    let clean = unnumbered(raw.trim().replace(['\t', '\n', '\r'], " ").trim());
    if needs_formula_guard(&clean) {
        format!("'{clean}")
    } else {
        clean
    }
}

/// One table's cells as plain text, rows joined by newlines and cells by tabs.
fn to_tsv(table: &str) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cell: Option<String> = None;
    for event in Parser::new_ext(table, options()) {
        match event {
            Event::Start(Tag::TableRow | Tag::TableHead) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => cell = Some(String::new()),
            Event::End(TagEnd::TableCell) => {
                if let (Some(done), Some(row)) = (cell.take(), rows.last_mut()) {
                    row.push(clean_cell(&done));
                }
            }
            Event::Text(text) | Event::Code(text) | Event::InlineMath(text) => {
                if let Some(cell) = cell.as_mut() {
                    cell.push_str(&text);
                }
            }
            Event::InlineHtml(html) | Event::Html(html) if is_br_tag(&html) => {
                if let Some(cell) = cell.as_mut() {
                    cell.push(' ');
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(cell) = cell.as_mut() {
                    cell.push(' ');
                }
            }
            _ => {}
        }
    }
    rows.iter().map(|row| row.join("\t")).collect::<Vec<_>>().join("\n")
}

/// A bot reply in the chat: as before when it has no table, otherwise each table on its own
/// with a Copy button above it. Tables scroll sideways when wider than the chat, whose answers
/// have `room` points.
pub(super) fn reply(words: &str, index: usize, room: f32, k: &Kit) -> El {
    let pieces = reply_pieces(words);
    if pieces.iter().all(|piece| matches!(piece, Piece::Text(_))) {
        return markdown(words, index, 0, k);
    }
    let mut body = col().w_full().gap(8.0);
    let (mut table, mut flow) = (0, 0);
    for (part, piece) in pieces.into_iter().enumerate() {
        body = body.child(match piece {
            Piece::Text(text) => markdown(&text, index, part, k),
            Piece::Flow(source) => {
                flow += 1;
                super::assistant_flow::card(&source, index, flow - 1, room, k)
                    .unwrap_or_else(|| markdown(&format!("```\n{source}\n```"), index, part, k))
            }
            Piece::Table { source, tsv } => {
                let n = table;
                table += 1;
                let shown = match openings(&source) {
                    Some(rows) => compared(rows, index, n, room, k),
                    None => markdown(&source, index, part, k),
                };
                col()
                    .w_full()
                    .gap(2.0)
                    .child(
                        row().w_full().child(spacer()).child(
                            tool(&ui::COPY, t("Copy table"), k)
                                .size(26.0, 26.0)
                                .key(format!("chat-table-copy-{index}-{n}"))
                                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                                    tx.copy(tsv.clone());
                                    s.chat.said = Some(t("Table copied").to_owned());
                                }),
                        ),
                    )
                    .child(shown)
            }
        });
    }
    body
}

/// One row of a comparison of openings.
#[derive(Debug, PartialEq)]
struct Opening {
    name: String,
    place: String,
    /// 3 is the best fit, 1 a weak one.
    fit: u8,
    says: String,
    why: String,
    posted: String,
    /// The page it is from, which Vestra put there itself.
    page: Option<String>,
}

/// The rows of a table that says how well each opening fits. None for any other table.
fn openings(table: &str) -> Option<Vec<Opening>> {
    let mut rows: Vec<Vec<(String, Option<String>)>> = Vec::new();
    let mut quiet = false;
    for event in Parser::new_ext(table, options()) {
        match event {
            Event::Start(Tag::TableRow | Tag::TableHead) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => rows.last_mut()?.push((String::new(), None)),
            Event::Start(Tag::Link { dest_url, .. }) => {
                let cell = rows.last_mut()?.last_mut()?;
                cell.1.get_or_insert_with(|| dest_url.to_string());
                quiet = true;
            }
            Event::End(TagEnd::Link) => quiet = false,
            Event::Text(text) | Event::Code(text) if !quiet => {
                if let Some(cell) = rows.last_mut().and_then(|row| row.last_mut()) {
                    cell.0.push_str(&text);
                }
            }
            _ => {}
        }
    }
    let (head, body) = rows.split_first()?;
    let heads = |at: usize, names: &[&str]| head.get(at).is_some_and(|(cell, _)| names.contains(&cell.trim().to_lowercase().as_str()));
    if head.len() != 4 || !heads(1, &["cocok", "kecocokan", "fit"]) || !heads(3, &["terbit", "posted"]) || body.is_empty() {
        return None;
    }
    let clean = |cell: &(String, Option<String>)| unnumbered(cell.0.trim()).trim().to_owned();
    let when = clean(&head[3]);
    body.iter()
        .map(|row| {
            let [name, fit, why, posted] = row.as_slice() else { return None };
            let says = clean(fit);
            let lower = says.to_lowercase();
            let fits = match () {
                () if ["paling", "best", "sangat"].iter().any(|word| lower.contains(word)) => 3,
                () if ["mungkin", "maybe"].iter().any(|word| lower.contains(word)) => 2,
                () if ["kurang", "weak", "tidak"].iter().any(|word| lower.contains(word)) => 1,
                () => return None,
            };
            let whole = clean(name);
            let (name_only, place) = whole.split_once(", ").map_or((whole.as_str(), ""), |(name, place)| (name, place));
            let page = row.iter().find_map(|(_, page)| page.clone());
            Some(Opening {
                name: name_only.to_owned(),
                place: place.to_owned(),
                fit: fits,
                says,
                why: clean(why),
                // "1 Des 2026" alone does not say what happened that day.
                posted: Some(clean(posted)).filter(|date| !date.is_empty()).map(|date| format!("{when}: {date}")).unwrap_or_default(),
                page: page.or_else(|| name.1.clone()),
            })
        })
        .collect()
}

/// Openings under each other: what it is, how well it fits in three bars and in words, why, and
/// a button to its page.
fn compared(rows: Vec<Opening>, index: usize, table: usize, room: f32, k: &Kit) -> El {
    let c = &k.c;
    let faint = |words: String| text(words).selectable(true).font(face(12.5, 400.0).lh(18.0)).color(c.text_muted).wrap().w_full();
    let last = rows.len() - 1;
    let narrow = room < 520.0;
    let lines = rows.into_iter().enumerate().map(|(n, row_)| {
        let bars = row().gap(2.0).items_end().a11y_hidden().children((1..=3u8).map(|bar| {
            let ink = if bar <= row_.fit { c.text_base } else { c.border_muted };
            el().size(4.0, 5.0 + 3.0 * f32::from(bar)).radius(1.5).fill(ink)
        }));
        let fit = row()
            .gap(7.0)
            .center_y()
            .child(bars)
            .child(text(row_.says).selectable(true).font(face(12.5, 600.0).lh(18.0)).color(c.text_base));
        let page = row_.page.filter(|page| safe(page));
        let go = page.map(|page| {
            btn(Some(&ui::EXTERNAL), t("Open"), Look::Outline, true, k)
                .label(format!("{}: {}", t("Open"), row_.name))
                .key(format!("chat-opening-{index}-{table}-{n}"))
                .on_press_tx(move |_: &mut App, tx: &mut Tx| {
                    tx.open_url(&page).ok();
                })
        });
        let words = col()
            .grow(1.0)
            .w(0.0)
            .gap(2.0)
            .child(text(row_.name.clone()).selectable(true).font(face(14.0, 600.0).lh(20.0)).color(c.text_base).wrap().w_full())
            .children((!row_.place.is_empty()).then(|| faint(row_.place.clone())))
            .children((!row_.why.is_empty()).then(|| faint(row_.why.clone()).color(c.text_base)))
            .children((!row_.posted.is_empty()).then(|| faint(row_.posted.clone())));
        let side = if narrow { row().gap(10.0).center_y().child(fit).children(go) } else { col().gap(8.0).items_end().child(fit).children(go) };
        let line = if narrow {
            col().w_full().gap(8.0).child(row().w_full().child(words)).child(side)
        } else {
            row().w_full().gap(16.0).child(words).child(side)
        };
        let line = line.key(format!("chat-opening-row-{index}-{table}-{n}")).px(14.0).py(12.0);
        if n < last { line.border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted) } else { line }
    });
    col().w_full().radius(12.0).border(1.0, c.border_muted).children(lines)
}

/// Whether an address may be opened with a press.
fn safe(address: &str) -> bool {
    url::Url::parse(address)
        .is_ok_and(|url| matches!(url.scheme(), "https" | "http") && url.username().is_empty() && url.password().is_none())
}

/// The chat's markdown: wide tables keep their natural column widths and scroll sideways.
/// Code blocks keep wrapping, as before.
fn markdown(words: &str, index: usize, part: usize, k: &Kit) -> El {
    let copy_kit = k.clone();
    Markdown::new(words.to_owned())
        .selectable(true)
        .scroll_wide(true)
        .wrap_code(true)
        .code_frame(move |card, code| {
            // Use Rune's raw code source, not syntax-coloured glyphs or a Markdown slice.
            let source = code.source.to_owned();
            col().w_full().gap(2.0)
                .child(row().w_full().child(spacer()).child(
                    tool(&ui::COPY, t("Copy code"), &copy_kit)
                        .size(26.0, 26.0)
                        .key(format!("chat-code-copy-{index}-{part}-{}", code.index))
                        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                            tx.copy(source.clone());
                            s.chat.said = Some(t("Code copied").to_owned());
                        }),
                ))
                .child(card)
        })
        .on_link_tx(|_: &mut App, destination, tx: &mut Tx| {
            if let Ok(url) = url::Url::parse(destination)
                && matches!(url.scheme(), "https" | "http")
                && url.username().is_empty()
                && url.password().is_none()
            {
                tx.open_url(url.as_str()).ok();
            }
        })
        .build(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "| Lowongan | Cocok | Alasan | Terbit |\n|---|---|---|---|\n| **Treasury Dealer**, Bank Satu, Jakarta | Paling cocok | Bidangnya sama [\\[1\\]](https://a.example/dealer) | 1 Des 2026 |\n| **Treasury Sales**, Bank Dua | Kurang cocok | Minta 5 tahun | tidak ada |";

    #[test]
    fn openings_are_told_from_other_tables_and_keep_their_page() {
        let rows = openings(TABLE).unwrap();
        assert_eq!((rows[0].name.as_str(), rows[0].place.as_str(), rows[0].fit), ("Treasury Dealer", "Bank Satu, Jakarta", 3));
        assert_eq!((rows[0].why.as_str(), rows[0].page.as_deref()), ("Bidangnya sama", Some("https://a.example/dealer")));
        assert_eq!((rows[1].fit, rows[1].posted.as_str(), &rows[1].page), (1, "Terbit: tidak ada", &None));
        for other in [
            "| Aplikasi | Cocok | Harga | Catatan |\n|---|---|---|---|\n| Beepos | Toko | Rp1 | - |",
            "| Lowongan | Cocok | Alasan | Terbit |\n|---|---|---|---|\n| Dealer | 80% | - | - |",
            "| A | B |\n|---|---|\n| 1 | 2 |",
        ] {
            assert!(openings(other).is_none(), "{other}");
        }
        assert!(safe("https://a.example/x") && !safe("file:///C:/x") && !safe("https://u:p@a.example/") && !safe("javascript:alert(1)"));
    }
}

#[cfg(test)]
#[path = "assistant_code_copy_tests.rs"]
mod code_copy_tests;

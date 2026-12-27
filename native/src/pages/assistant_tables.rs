//! Tables in a Vestra Bot chat reply: each one scrolls sideways when wide and has its own Copy button.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use rune::{El, Tx, col, row, spacer};
use rune_kit::{Kit, Markdown};

use super::assistant_view::tool;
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
        return markdown(words, k);
    }
    let mut body = col().w_full().gap(8.0);
    let (mut table, mut flow) = (0, 0);
    for piece in pieces {
        body = body.child(match piece {
            Piece::Text(text) => markdown(&text, k),
            Piece::Flow(source) => {
                flow += 1;
                super::assistant_flow::card(&source, index, flow - 1, room, k)
                    .unwrap_or_else(|| markdown(&format!("```\n{source}\n```"), k))
            }
            Piece::Table { source, tsv } => {
                let n = table;
                table += 1;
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
                    .child(markdown(&source, k))
            }
        });
    }
    body
}

/// The chat's markdown: wide tables keep their natural column widths and scroll sideways.
/// Code blocks keep wrapping, as before.
fn markdown(words: &str, k: &Kit) -> El {
    Markdown::new(words.to_owned())
        .scroll_wide(true)
        .wrap_code(true)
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

//! Tables in a Vestra Bot chat reply: each one scrolls sideways when wide and has its own Copy button.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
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
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// Splits a reply into its top-level tables and the text between them, in order.
pub(super) fn reply_pieces(words: &str) -> Vec<Piece> {
    let mut tables = Vec::new();
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(words, options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && matches!(tag, Tag::Table(_)) {
                    tables.push(range);
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    let mut pieces = Vec::new();
    let mut at = 0;
    for range in tables {
        if !words[at..range.start].trim().is_empty() {
            pieces.push(Piece::Text(words[at..range.start].to_owned()));
        }
        let source = words[range.clone()].trim_end().to_owned();
        pieces.push(Piece::Table { tsv: to_tsv(&source), source });
        at = range.end;
    }
    if pieces.is_empty() || !words[at..].trim().is_empty() {
        pieces.push(Piece::Text(words[at..].to_owned()));
    }
    pieces
}

/// Every table in a reply, as tab-separated rows (header first), in order.
pub(super) fn tables_tsv(words: &str) -> Vec<String> {
    reply_pieces(words)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Table { tsv, .. } => Some(tsv),
            Piece::Text(_) => None,
        })
        .collect()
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
                    row.push(done.trim().replace(['\t', '\n', '\r'], " "));
                }
            }
            Event::Text(text) | Event::Code(text) | Event::InlineMath(text) => {
                if let Some(cell) = cell.as_mut() {
                    cell.push_str(&text);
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
/// with a Copy button above it. Tables scroll sideways when wider than the chat.
pub(super) fn reply(words: &str, index: usize, k: &Kit) -> El {
    let pieces = reply_pieces(words);
    if pieces.iter().all(|piece| matches!(piece, Piece::Text(_))) {
        return markdown(words, k);
    }
    let mut body = col().w_full().gap(8.0);
    let mut table = 0;
    for piece in pieces {
        body = body.child(match piece {
            Piece::Text(text) => markdown(&text, k),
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

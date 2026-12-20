//! Tables in a note: each cell is typed in place, and rows and columns are added or removed
//! from the table itself. A table is the run of `|` lines around a row.

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextArea};

use super::notes_page::{lines, set_body};
use super::parts::face;
use crate::i18n::t;
use crate::{App, ui};

pub fn cells(line: &str) -> Vec<String> {
    let inner = line.trim();
    let inner = inner.strip_prefix('|').unwrap_or(inner);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut found = vec![String::new()];
    let mut escaped = false;
    for letter in inner.chars() {
        match letter {
            '|' if escaped => {
                let cell = found.last_mut().expect("starts with one cell");
                cell.pop();
                cell.push('|');
            }
            '|' => found.push(String::new()),
            _ => found.last_mut().expect("starts with one cell").push(letter),
        }
        escaped = letter == '\\';
    }
    found.iter().map(|cell| cell.trim().to_owned()).collect()
}

pub fn line(cells: &[String]) -> String {
    let cells: Vec<String> = cells.iter().map(|cell| cell.replace('|', "\\|")).collect();
    format!("| {} |", cells.join(" | "))
}

/// The `| --- | --- |` line under a table's first row.
pub fn is_rule(line: &str) -> bool {
    cells(line)
        .iter()
        .all(|cell| cell.contains('-') && cell.chars().all(|letter| letter == '-' || letter == ':'))
}

fn in_table(line: &str) -> bool {
    line.starts_with('|')
}

/// The first and last line of the table that holds `index`.
pub fn range(all: &[String], index: usize) -> (usize, usize) {
    let (mut start, mut end) = (index, index);
    while start > 0 && in_table(&all[start - 1]) {
        start -= 1;
    }
    while end + 1 < all.len() && in_table(&all[end + 1]) {
        end += 1;
    }
    (start, end)
}

/// The table's rows without its rule, each as wide as the widest.
fn grid(all: &[String], start: usize, end: usize) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = all[start..=end]
        .iter()
        .filter(|line| !is_rule(line))
        .map(|line| cells(line))
        .collect();
    let wide = rows.iter().map(Vec::len).max().unwrap_or(1);
    for row in &mut rows {
        row.resize(wide, String::new());
    }
    rows
}

/// Which grid row a line is, counting past the rule.
fn row_of(all: &[String], start: usize, index: usize) -> usize {
    all[start..index]
        .iter()
        .filter(|line| !is_rule(line))
        .count()
}

/// The line a grid row lands on once the table is written with its rule.
fn line_of(start: usize, at: usize) -> usize {
    start + at + usize::from(at > 0)
}

/// The table written back as Markdown: first row, rule, the rest.
pub fn written(rows: &[Vec<String>]) -> Vec<String> {
    let mut made = Vec::new();
    for (at, cells) in rows.iter().enumerate() {
        made.push(line(cells));
        if at == 0 {
            made.push(line(&vec!["---".to_owned(); cells.len()]));
        }
    }
    made
}

/// Rewrites the table around `index` and returns its first line.
fn change(s: &mut App, index: usize, edit: impl FnOnce(&mut Vec<Vec<String>>, usize)) -> usize {
    let mut all = lines(s);
    let (start, end) = range(&all, index);
    let mut rows = grid(&all, start, end);
    edit(&mut rows, row_of(&all, start, index));
    let made = match rows.is_empty() {
        true => vec![String::new()],
        false => written(&rows),
    };
    all.splice(start..=end, made);
    set_body(s, &all);
    start
}

pub fn edit_cell(s: &mut App, index: usize, column: usize) {
    let all = lines(s);
    let Some(found) = all
        .get(index)
        .filter(|line| in_table(line) && !is_rule(line))
    else {
        return;
    };
    let cell = cells(found).get(column).cloned().unwrap_or_default();
    s.nv.prefix = String::new();
    s.nv.line = TextEdit::new(cell);
    s.nv.line.focused = true;
    (s.nv.block, s.nv.cell, s.nv.titling) = (Some(index), Some(column), false);
}

/// Writes the typed cell back; false when no cell is being typed.
pub fn typed(s: &mut App) -> bool {
    let (Some(index), Some(column)) = (s.nv.block, s.nv.cell) else {
        return false;
    };
    let mut all = lines(s);
    let Some(found) = all.get_mut(index).filter(|line| in_table(line)) else {
        return false;
    };
    let mut row = cells(found);
    if row.len() <= column {
        row.resize(column + 1, String::new());
    }
    row[column] = s.nv.line.text.replace('\n', " ").trim().to_owned();
    *found = line(&row);
    set_body(s, &all);
    true
}

/// Enter moves down a row, adding one after the last; false when no cell is being typed.
pub fn enter(s: &mut App) -> bool {
    let (Some(index), Some(column)) = (s.nv.block, s.nv.cell) else {
        return false;
    };
    let all = lines(s);
    let (start, end) = range(&all, index);
    let at = row_of(&all, start, index);
    if index == end {
        add_row(s, index);
    } else {
        edit_cell(s, line_of(start, at + 1), column);
    }
    true
}

pub fn add_row(s: &mut App, index: usize) {
    let column = s.nv.cell.unwrap_or(0);
    let mut below = 0;
    let start = change(s, index, |rows, at| {
        let wide = rows.first().map_or(1, Vec::len);
        rows.insert(at + 1, vec![String::new(); wide]);
        below = at + 1;
    });
    edit_cell(s, line_of(start, below), column);
}

pub fn remove_row(s: &mut App, index: usize) {
    change(s, index, |rows, at| {
        rows.remove(at);
    });
    (s.nv.block, s.nv.cell) = (None, None);
}

pub fn add_column(s: &mut App, index: usize) {
    change(s, index, |rows, _| {
        for row in rows {
            row.push(String::new());
        }
    });
    (s.nv.block, s.nv.cell) = (None, None);
}

pub fn remove_column(s: &mut App, index: usize) {
    change(s, index, |rows, _| {
        for row in rows.iter_mut().filter(|row| row.len() > 1) {
            row.pop();
        }
    });
    (s.nv.block, s.nv.cell) = (None, None);
}

fn act(glyph: &'static rune::Icon, words: &str, k: &Kit) -> El {
    el().size(20.0, 20.0)
        .center()
        .radius(5.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .child(icon(glyph, 12.0).color(k.c.text_faint))
}

fn foot(glyph: &'static rune::Icon, words: &str, k: &Kit) -> El {
    row()
        .h(22.0)
        .px(7.0)
        .gap(4.0)
        .center_y()
        .radius(6.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .child(icon(glyph, 11.0).color(k.c.text_faint))
        .child(
            text(words.to_owned())
                .font(face(11.5, 500.0))
                .color(k.c.text_muted),
        )
}

pub fn view(s: &App, index: usize, found: &str, k: &Kit) -> El {
    if is_rule(found) {
        return el();
    }
    let c = &k.c;
    let all = lines(s);
    let (start, end) = range(&all, index);
    let wide = grid(&all, start, end).first().map_or(1, Vec::len);
    let head = index == start;
    let mut row_cells = cells(found);
    row_cells.resize(wide, String::new());
    let mut cols = row()
        .grow(1.0)
        .w(0.0)
        .border_sides([if head { 1.0 } else { 0.0 }, 0.0, 1.0, 1.0], c.border_base);
    for (column, cell) in row_cells.into_iter().enumerate() {
        let typing = s.nv.block == Some(index) && s.nv.cell == Some(column);
        let inner = if typing {
            TextArea::new(&s.nv.line)
                .plain()
                .width(None)
                .rows(1)
                .auto_grow(1, 12)
                .return_inserts_newline(false)
                .on_edit(|s: &mut App| &mut s.nv.line)
                .on_change(|s: &mut App, _| {
                    typed(s);
                })
                .on_submit(|s: &mut App, _: &mut Tx| {
                    enter(s);
                })
                .build(k)
                .key(format!("cell-input-{index}-{column}"))
        } else {
            text(cell)
                .font(
                    s.nv.font
                        .on(face(13.0, if head { 700.0 } else { 400.0 }).lh(19.0), true),
                )
                .color(if head {
                    c.text_base
                } else {
                    c.text_base.alpha(0.86)
                })
                .w_full()
                .wrap()
        };
        cols = cols.child(
            el().key(format!("cell-{index}-{column}"))
                .grow(1.0)
                .w(0.0)
                .min_h(33.0)
                .px(10.0)
                .py(7.0)
                .border_sides([0.0, 1.0, 0.0, 0.0], c.border_base)
                .fill(if typing {
                    c.text_base.alpha(0.03)
                } else {
                    rune::Color::TRANSPARENT
                })
                .role("textbox")
                .label(t("Table cell"))
                .on_press(move |s: &mut App| edit_cell(s, index, column))
                .child(inner),
        );
    }
    let line = row().w_full().gap(4.0).child(cols).child(
        row()
            .pt(6.0)
            .group_opacity(0.0, 1.0)
            .child(
                act(&ui::PLUS, t("Add row below"), k)
                    .key(format!("row-add-{index}"))
                    .on_press(move |s: &mut App| add_row(s, index)),
            )
            .child(
                act(&ui::CLOSE, t("Delete row"), k)
                    .key(format!("row-drop-{index}"))
                    .on_press(move |s: &mut App| remove_row(s, index)),
            ),
    );
    if index != end {
        return line;
    }
    let mut under = row().pt(4.0).pb(4.0).gap(4.0).child(
        foot(&ui::PLUS, t("Row"), k)
            .key(format!("table-row-{index}"))
            .on_press(move |s: &mut App| add_row(s, index)),
    );
    under = under.child(
        foot(&ui::PLUS, t("Column"), k)
            .key(format!("table-col-{index}"))
            .on_press(move |s: &mut App| add_column(s, index)),
    );
    if wide > 1 {
        under = under.child(
            foot(&ui::MINUS, t("Column"), k)
                .key(format!("table-uncol-{index}"))
                .on_press(move |s: &mut App| remove_column(s, index)),
        );
    }
    col().w_full().child(line).child(under)
}

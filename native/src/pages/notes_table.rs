//! Tables in a note: each cell is typed in place, and rows and columns are added or removed
//! from the table itself. A table is the run of `|` lines around a row.

use rune::{El, Phase, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextArea, TextInput};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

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

/// Width metadata stays outside Markdown, scoped to one note and table content and occurrence among identical tables.
/// A changed table is re-keyed by native cell/row/column editing; arbitrary source changes
/// may reset its layout rather than mistakenly resize another table.
#[derive(Default)]
pub(super) struct Widths {
    saved: HashMap<String, Vec<f32>>,
    pixels: HashMap<usize, f32>,
    drag: Option<Resize>,
}
struct Resize {
    id: i64,
    key: String,
    first: usize,
    column: usize,
    base: Vec<f32>,
    shown: Vec<f32>,
    pixels: f32,
}
fn signature(all: &[String], start: usize, end: usize) -> String {
    format!(
        "{:x}",
        Sha256::digest(all[start..=end].join("\n").as_bytes())
    )
}
fn occurrences(all: &[String], signature: &str) -> Vec<usize> {
    let mut matches = Vec::new();
    let mut at = 0;
    while at < all.len() {
        if in_table(&all[at]) {
            let (start, end) = range(all, at);
            if self::signature(all, start, end) == signature {
                matches.push(start);
            }
            at = end + 1;
        } else {
            at += 1;
        }
    }
    matches
}
fn key(all: &[String], start: usize, end: usize) -> String {
    let signature = signature(all, start, end);
    let matches = occurrences(all, &signature);
    let occurrence = matches.iter().position(|at| *at == start).unwrap_or(0);
    // Changing the count invalidates old duplicate identities instead of shifting widths
    // onto a different table. Non-table edits and moving distinct tables keep the same key.
    format!("{signature}:{}:{occurrence}", matches.len())
}
fn present(all: &[String], key: &str) -> bool {
    let mut fields = key.split(':');
    let Some(signature) = fields.next() else {
        return false;
    };
    let Some(count) = fields.next().and_then(|v| v.parse::<usize>().ok()) else {
        return false;
    };
    let Some(ordinal) = fields.next().and_then(|v| v.parse::<usize>().ok()) else {
        return false;
    };
    cardinality(all, signature, count, ordinal)
}
fn cardinality(all: &[String], signature: &str, count: usize, ordinal: usize) -> bool {
    count > ordinal && occurrences(all, signature).len() == count
}
fn setting(id: i64) -> String {
    format!("notes.table-widths.{id}")
}
pub(super) fn load(s: &mut App, id: i64) {
    s.nv.calc=None;
    s.nv.calc_receipt_open=None;
    s.nv.calc_receipts=s.store.setting(&calc_setting(id)).and_then(|raw|serde_json::from_str(&raw).ok()).unwrap_or_default();
    s.nv.widths = Widths {
        saved: s
            .store
            .setting(&setting(id))
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default(),
        ..Widths::default()
    };
}
fn persist(s: &mut App) {
    let Some(id) = s.note else { return };
    if let Ok(raw) = serde_json::to_string(&s.nv.widths.saved) {
        s.store
            .write(|db| vestra_core::write_setting(db, &setting(id), &raw));
    }
}
fn normalize(mut weights: Vec<f32>) -> Vec<f32> {
    let sum = weights.iter().sum::<f32>();
    if sum.is_finite() && sum > 0.0 {
        for w in &mut weights {
            *w /= sum;
        }
    }
    weights
}
fn initial(rows: &[Vec<String>], pixels: f32) -> Vec<f32> {
    let wide = rows.first().map_or(1, Vec::len);
    // Number columns should not consume half the page. Check actual numeric cells too.
    let numeric: Vec<bool> = (0..wide)
        .map(|col| {
            let label = rows
                .first()
                .and_then(|row| row.get(col))
                .map_or("", String::as_str);
            matches!(
                label.to_ascii_lowercase().trim_end_matches('.'),
                "no" | "#" | "number" | "nomor"
            ) && rows
                .iter()
                .skip(1)
                .all(|row| row[col].is_empty() || row[col].parse::<u64>().is_ok())
        })
        .collect();
    let short = numeric.iter().filter(|yes| **yes).count();
    if short == wide || short == 0 {
        return vec![1.0 / wide as f32; wide];
    }
    let narrow = (76.0 / pixels.max(1.0)).min(1.0 / wide as f32);
    let rest = (1.0 - narrow * short as f32) / (wide - short) as f32;
    numeric
        .iter()
        .map(|yes| if *yes { narrow } else { rest })
        .collect()
}
fn fit(mut weights: Vec<f32>, pixels: f32) -> Vec<f32> {
    if weights.is_empty() {
        return weights;
    }
    let min = (52.0 / pixels.max(1.0)).min(1.0 / weights.len() as f32);
    let deficit = weights.iter().map(|w| (min - w).max(0.0)).sum::<f32>();
    let surplus = weights.iter().map(|w| (w - min).max(0.0)).sum::<f32>();
    if deficit > 0.0 && surplus > 0.0 {
        for w in &mut weights {
            *w = if *w < min {
                min
            } else {
                *w - (*w - min) * (deficit / surplus).min(1.0)
            };
        }
    }
    weights
}
fn widths(s: &App, all: &[String], start: usize, end: usize, rows: &[Vec<String>]) -> Vec<f32> {
    let wide = rows.first().map_or(1, Vec::len);
    let pixels = s.nv.widths.pixels.get(&start).copied().unwrap_or(500.0) - 6.0 * (wide - 1) as f32;
    if s.nv.widths.saved.is_empty() && s.nv.widths.drag.is_none() {
        return fit(initial(rows, pixels), pixels);
    }
    let id = key(all, start, end);
    let valid = |weights: &&Vec<f32>| {
        weights.len() == wide && weights.iter().all(|w| w.is_finite() && *w > 0.0)
    };
    if let Some(drag) = &s.nv.widths.drag {
        if drag.first == start && drag.key == id && drag.shown.len() == wide {
            return drag.shown.clone();
        }
    }
    let weights =
        s.nv.widths
            .saved
            .get(&id)
            .filter(valid)
            .map(|w| normalize(w.clone()))
            .unwrap_or_else(|| initial(rows, pixels));
    fit(weights, pixels)
}
fn adjusted(base: &[f32], column: usize, dx: f32, pixels: f32) -> Vec<f32> {
    let mut out = base.to_vec();
    let pair = base[column] + base[column + 1];
    let min = (52.0 / pixels.max(1.0)).min(pair / 2.0);
    let left = (base[column] + dx / pixels.max(1.0)).clamp(min, pair - min);
    (out[column], out[column + 1]) = (left, pair - left);
    out
}
fn resized(s: &mut App, start: usize, column: usize, drag: &mut rune::Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {
            let Some(id) = s.note else { return };
            let all = lines(s);
            if !all.get(start).is_some_and(|line| in_table(line)) {
                return;
            }
            let (first, end) = range(&all, start);
            let rows = grid(&all, first, end);
            let base = widths(s, &all, first, end, &rows);
            if column + 1 >= base.len() {
                return;
            }
            let key = key(&all, first, end);
            let pixels = s.nv.widths.pixels.get(&start).copied().unwrap_or(500.0)
                - 6.0 * (base.len() - 1) as f32;
            s.nv.widths.drag = Some(Resize {
                id,
                first,
                column,
                key,
                shown: base.clone(),
                base,
                pixels,
            });
        }
        Phase::Move => {
            if let Some(active) = &mut s.nv.widths.drag {
                active.shown = adjusted(&active.base, active.column, drag.dx, active.pixels);
                tx.instant();
            }
        }
        Phase::Up => {
            let Some(active) = s.nv.widths.drag.take() else {
                return;
            };
            if drag.cancelled() || drag.dx.abs() < 1.0 || s.note != Some(active.id) {
                return;
            }
            let all = lines(s);
            if !present(&all, &active.key) {
                return;
            }
            s.nv.widths.saved.insert(
                active.key,
                adjusted(&active.base, active.column, drag.dx, active.pixels),
            );
            persist(s);
        }
    }
}
/// Capture persisted placements for an explicit table edit. This can safely track even an
/// identical sibling because we know which old lines were edited and how many were inserted.
fn placements(s: &App, all: &[String]) -> Vec<(usize, usize, Vec<f32>)> {
    if s.nv.widths.saved.is_empty() {
        return vec![];
    }
    let mut found = Vec::new();
    let mut at = 0;
    while at < all.len() {
        if in_table(&all[at]) {
            let (start, end) = range(all, at);
            if let Some(weights) = s.nv.widths.saved.get(&key(all, start, end)) {
                found.push((start, end, weights.clone()));
            }
            at = end + 1;
        } else {
            at += 1;
        }
    }
    found
}
fn rekey(
    s: &mut App,
    prior: Vec<(usize, usize, Vec<f32>)>,
    all: &[String],
    start: usize,
    old_len: usize,
    new_len: usize,
    cols: usize,
) {
    if prior.is_empty() {
        return;
    }
    let mut next = HashMap::new();
    for (first, last, mut weights) in prior {
        let (first, last) = if first == start {
            if cols == 0 {
                continue;
            }
            while weights.len() < cols {
                weights.push(1.0 / cols as f32);
            }
            weights.truncate(cols);
            (start, start + new_len - 1)
        } else if first > start {
            (first - old_len + new_len, last - old_len + new_len)
        } else {
            (first, last)
        };
        if all.get(first).is_some_and(|line| in_table(line)) && last < all.len() {
            next.insert(key(all, first, last), normalize(weights));
        }
    }
    s.nv.widths.saved = next;
    persist(s);
}

/// Clear stale metadata before persisting the note; a changed count of identical tables resets ambiguous widths.
pub(super) fn prune(s: &mut App) {
    if s.nv.widths.saved.is_empty() {
        return;
    }
    let all = lines(s);
    let n = s.nv.widths.saved.len();
    s.nv.widths.saved.retain(|id, _| present(&all, id));
    if n != s.nv.widths.saved.len() {
        persist(s);
    }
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
    let prior = placements(s, &all);
    let mut rows = grid(&all, start, end);
    edit(&mut rows, row_of(&all, start, index));
    let made = match rows.is_empty() {
        true => vec![String::new()],
        false => written(&rows),
    };
    let new_len = made.len();
    let cols = rows.first().map_or(0, Vec::len);
    all.splice(start..=end, made);
    rekey(s, prior, &all, start, end - start + 1, new_len, cols);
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
    if !all.get(index).is_some_and(|line| in_table(line)) {
        return false;
    }
    let (start, end) = range(&all, index);
    let prior = placements(s, &all);
    let Some(found) = all.get_mut(index).filter(|line| in_table(line)) else {
        return false;
    };
    let mut row = cells(found);
    if row.len() <= column {
        row.resize(column + 1, String::new());
    }
    row[column] = s.nv.line.text.replace('\n', " ").trim().to_owned();
    *found = line(&row);
    let cols = grid(&all, start, end).first().map_or(1, Vec::len);
    rekey(
        s,
        prior,
        &all,
        start,
        end - start + 1,
        end - start + 1,
        cols,
    );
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
                .font(face(12.0, 500.0))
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
    let rows = grid(&all, start, end);
    let wide = rows.first().map_or(1, Vec::len);
    let weights = widths(s, &all, start, end, &rows);
    let head = index == start;
    let mut row_cells = cells(found);
    row_cells.resize(wide, String::new());
    let mut cols = row()
        .grow(1.0)
        .w(0.0)
        .border_sides([if head { 1.0 } else { 0.0 }, 0.0, 1.0, 1.0], c.border_base);
    if head {
        cols = cols.on_layout_tx(move |s: &mut App, rect, tx: &mut Tx| {
            let known = s.nv.widths.pixels.get(&start).copied().unwrap_or_default();
            if (known - rect[2]).abs() > 0.5 {
                s.nv.widths.pixels.insert(start, rect[2]);
            } else {
                tx.live_only();
            }
        });
    }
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
                .grow(weights.get(column).copied().unwrap_or(1.0))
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
        if column + 1 < wide {
            let handle = el().w(6.0).h(33.0);
            cols = cols.child(if head {
                handle
                    .key(format!("table-resize-{start}-{column}"))
                    .label(t("Drag to resize column"))
                    .role("separator")
                    .cursor(rune::Cursor::ResizeColumn)
                    .hover_fill(c.text_muted)
                    .preserve_focus_on_press(true)
                    .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
                        resized(s, start, column, drag, tx)
                    })
            } else {
                handle
            });
        }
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
    let mut under = row().pt(4.0).gap(4.0).group_opacity(0.0, 1.0).child(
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
    under=under.child(foot(&ui::CHECK,t("Calculate"),k).key(format!("table-calc-{index}")).on_press(move|s:&mut App|open_calculation(s,start)));
    let mut block=col().w_full().child(line).child(under);
    if s.nv.calc.as_ref().is_some_and(|panel|s.note==Some(panel.note)&&panel.start==start){block=block.child(calc_panel(s,k));}
    if let Some(receipt)=receipt_for(s,&key(&all,start,end)){
        let id=receipt.id.clone();
        block=block.child(foot(&ui::CHECK,t("Calculated by Local Engine: saved snapshot"),k)
            .key(format!("notes-calc-receipt-{start}"))
            .on_press(move|s:&mut App|s.nv.calc_receipt_open=if s.nv.calc_receipt_open.as_deref()==Some(id.as_str()){None}else{Some(id.clone())}));
        if s.nv.calc_receipt_open.as_deref()==Some(receipt.id.as_str()){
            block=block.child(text(receipt.details.clone()).font(face(12.,400.)).color(k.c.text_muted).wrap().w_full());
        }
    }
    block
}


/// A read-only local result; source binding covers the whole current note, including unsaved
/// edits. Insert is explicit and refuses a stale preview. Cancel never changes the note.
pub(super) struct CalcPanel{
 note:i64,start:usize,end:usize,snapshot:String,input:TextEdit,review:Option<super::calc_engine::Review>,error:Option<String>,method:bool,
}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct CalcReceipt{id:String,table_key:String,block:String,details:String}
fn calc_setting(id:i64)->String{format!("notes.calc-receipts.{id}")}
fn receipt_for<'a>(s:&'a App,table_key:&str)->Option<&'a CalcReceipt>{
    s.nv.calc_receipts.iter().rev().find(|r|r.table_key==table_key&&s.note_body.text.contains(&r.block)&&!r.block.is_empty())
}
fn snapshot(s:&App)->String{format!("{:x}",Sha256::digest(s.note_body.text.as_bytes()))}
pub(super) fn open_calculation(s:&mut App,start:usize){
 let Some(note)=s.note else{return;};let all=lines(s);
 if start>=all.len()||!in_table(&all[start]){return;}
 let(start,end)=range(&all,start);let rows=grid(&all,start,end);
 let column=rows.first().and_then(|r|r.first()).map(String::as_str).unwrap_or("");
 s.nv.calc=Some(CalcPanel{note,start,end,snapshot:snapshot(s),input:TextEdit::new(format!("sum | {column}")),review:None,error:None,method:false});
}
fn calc_valid(s:&App,panel:&CalcPanel)->bool{s.note==Some(panel.note)&&snapshot(s)==panel.snapshot}
pub(super) fn preview_calculation(s:&mut App){
 let Some(panel)=s.nv.calc.as_ref()else{return;};
 let result=(||{
  if !calc_valid(s,panel){return Err("Note changed; open Calculate again.".into());}
  let all=lines(s);let mut rows=grid(&all,panel.start,panel.end);
  if rows.len()<2{return Err("Table needs a header and data.".into());}
  let headers=rows.remove(0);let table=super::calc_engine::Table{headers,rows};
  let plan=super::calc_engine::plan(&panel.input.text)?;
  if plan.sheet.is_some(){return Err("Notes calculations use only the selected table.".into());}
  super::calc_engine::calculate(&table,&plan,&format!("Note {:?}, table at lines {}–{} • SHA256 {}",s.note_title.text,panel.start+1,panel.end+1,panel.snapshot))
 })();
 if let Some(panel)=s.nv.calc.as_mut(){match result{Ok(review)=>{panel.review=Some(review);panel.error=None;}Err(error)=>{panel.review=None;panel.error=Some(error);}}}
}
pub(super) fn accept_calculation(s:&mut App){
 let Some(panel)=s.nv.calc.as_ref()else{return;};
 if !calc_valid(s,panel){s.nv.calc.as_mut().unwrap().error=Some("Note changed; no result inserted. Open Calculate again.".into());return;}
 let Some(review)=panel.review.as_ref()else{return;};
 let mut all=lines(s);let at=panel.end+1;
 let block=format!("\n### Local calculation snapshot: {}\n{}\n\n{}\n",review.title,review.result,review.details);
 let table_key=key(&all,panel.start,panel.end);
 let receipt=CalcReceipt{id:format!("{:x}",Sha256::digest(format!("{table_key}\n{block}").as_bytes())),table_key,block:block.clone(),details:review.details.clone()};
 let id=panel.note;
 all.splice(at..at,block.split('\n').map(str::to_owned));
 s.nv.calc=None;set_body(s,&all);
 super::notes::flush_note(s);
 if s.store.note(id).is_some_and(|note|note.body==s.note_body.text&&note.body.contains(&receipt.block)){
    s.nv.calc_receipts.retain(|r|r.id!=receipt.id);
    s.nv.calc_receipts.push(receipt);
    if s.nv.calc_receipts.len()>16{s.nv.calc_receipts.remove(0);}
    if let Ok(raw)=serde_json::to_string(&s.nv.calc_receipts){s.store.write(|db|vestra_core::write_setting(db,&calc_setting(id),&raw));}
 }
}
fn calc_panel(s:&App,k:&Kit)->El{
 let panel=s.nv.calc.as_ref().unwrap();let c=&k.c;
 let mut body=col().w_full().px(8.).py(8.).gap(5.).fill(c.layer_02).radius(6.0)
     .child(text(t("Local calculation: selected table")).font(face(13.,600.)).color(c.text_base))
     .child(text(t("Use operation | exact column | optional cell range | optional other/group column. Examples: sum | Revenue; ratio | Profit | B2:B4 | Revenue. JSON also supports season, horizon and window. Row 1 is the table header.")).font(face(11.,400.)).color(c.text_muted).wrap().w_full())
     .child(TextInput::new(&panel.input).plain().width(None).on_edit(|s:&mut App|&mut s.nv.calc.as_mut().expect("open calculation").input).on_change(|s:&mut App,_|if let Some(panel)=s.nv.calc.as_mut(){panel.review=None;panel.error=None;}).build(k).key("notes-calc-request"))
     .child(row().gap(6.).child(foot(&ui::CHECK,t("Preview calculation"),k).key("notes-calc-preview").on_press(preview_calculation)).child(foot(&ui::CLOSE,t("Cancel"),k).on_press(|s:&mut App|s.nv.calc=None)));
 if let Some(error)=&panel.error{body=body.child(text(error.clone()).font(face(12.,400.)).color(c.danger.fg).wrap().w_full());}
 if let Some(review)=&panel.review{
  body=body.child(text(review.result.clone()).font(face(13.,600.)).color(c.text_base).wrap().w_full())
     .child(foot(&ui::CHECK,t("Calculated by Local Engine: method"),k).key("notes-calc-method").on_press(|s:&mut App|if let Some(panel)=s.nv.calc.as_mut(){panel.method=!panel.method;}));
  if panel.method{body=body.child(text(review.details.clone()).font(face(12.,400.)).color(c.text_muted).wrap().w_full());}
  body=body.child(foot(&ui::PLUS,t("Accept: insert result into note"),k).key("notes-calc-accept").on_press(accept_calculation));
 }
 body
}

#[cfg(test)]
mod calc_tests{
 use super::*;
 #[test]
 fn note_table_preview_is_read_only_and_accept_binds_current_source(){
  let dir=tempfile::tempdir().unwrap();let mut s=crate::test_app(dir.path());
  let source="| Revenue | Cost |\n| --- | --- |\n| 100 | 70 |\n| 120 | 80 |\n\nOriginal text";
  crate::pages::new_note(&mut s,"Synthetic report","","",source);
  let initial=s.note_body.text.clone();let id=s.note.unwrap();
  open_calculation(&mut s,0);preview_calculation(&mut s);
  assert_eq!(s.note_body.text,initial);
  assert!(s.nv.calc.as_ref().unwrap().review.as_ref().unwrap().result.contains("220"));
  s.note_body=rune::TextEdit::new(format!("{source}\nOther edit"));
  let changed=s.note_body.text.clone();
  accept_calculation(&mut s);assert_eq!(s.note_body.text,changed);
  assert!(s.nv.calc.as_ref().unwrap().error.is_some());
  open_calculation(&mut s,0);preview_calculation(&mut s);
  accept_calculation(&mut s);assert!(s.note_body.text.contains("Total Revenue = 220"));
  assert!(s.note_body.text.contains("=SUM(A2:A3)"));
  assert!(s.note_body.text.contains("Original text"));assert!(s.note_body.text.contains("Other edit"));
  super::super::notes::flush_note(&mut s);
  assert!(s.store.note(id).unwrap().body.contains("Total Revenue = 220"));
  load(&mut s,id);let all=lines(&s);let(start,end)=range(&all,0);assert!(receipt_for(&s,&key(&all,start,end)).is_some());
  s.note_body=rune::TextEdit::new(s.note_body.text.replace("| 100 | 70 |","| 101 | 70 |"));
  let all=lines(&s);let(start,end)=range(&all,0);assert!(receipt_for(&s,&key(&all,start,end)).is_none(),"changed source may not show the old result as current");
 }

 #[test]
 fn note_uses_same_30_month_sales_oracle_as_workbook_and_native_chart(){
  let dir=tempfile::tempdir().unwrap();let mut s=crate::test_app(dir.path());
  let table=super::super::bot_pptx::read_sales(include_bytes!("fixtures/company_sales_30m_forecast.xlsx")).unwrap();
  let col=table.headers.iter().position(|h|h=="Omzet_IDR").unwrap();
  let rows=table.rows.iter().map(|r|format!("| {} |",r[col])).collect::<Vec<_>>().join("\n");
  let source=format!("| Omzet_IDR |\n| --- |\n{rows}");
  crate::pages::new_note(&mut s,"Synthetic 30-month sales","","",&source);
  open_calculation(&mut s,0);preview_calculation(&mut s);
  let panel=s.nv.calc.as_ref().unwrap();
  assert!(panel.review.as_ref().unwrap().result.contains("8118700000"));
  assert!(panel.review.as_ref().unwrap().details.contains("=SUM(A2:A31)"));
  let id=s.note.unwrap();assert!(!s.store.note(id).unwrap().body.contains("Local calculation snapshot"));
  accept_calculation(&mut s);
  assert!(s.store.note(id).unwrap().body.contains("Total Omzet_IDR = 8118700000"));
 }
}

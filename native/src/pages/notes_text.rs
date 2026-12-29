//! A note's text as one document: its Markdown stays the text itself, and this reads which
//! block each line is and makes every edit a block needs, each as one undo step.

use std::ops::Range;

use rune::TextEdit;

use super::notes_code::{bare_query, fence};
use super::notes_inline::{hidden, joined, marks, toggle};
use super::notes_page::{Kind, kind, next_prefix};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Text,
    /// Heading 1 to 3.
    Head(u8),
    Todo(bool),
    Bullet,
    /// The number shown, counted from the list's first item.
    Number(usize),
    Callout,
    Quote,
    /// One line of code behind its own marker.
    Code,
    /// Lines of code between two fences.
    Fence,
    /// A pasted query that carries no marker at all.
    Query,
    Divider,
    Table,
    Flow,
    Picture(i64),
    File(i64),
    /// A line that is one link to a page.
    Page(i64),
}

impl What {
    /// Drawn whole, with no text of its own to type in.
    pub fn is_object(self) -> bool {
        matches!(
            self,
            Self::Divider | Self::Table | Self::Flow | Self::Picture(_) | Self::File(_)
        )
    }

    /// Several lines that Enter doesn't split.
    pub fn is_lines(self) -> bool {
        matches!(self, Self::Fence | Self::Query)
    }

    pub fn is_code(self) -> bool {
        matches!(self, Self::Code) || self.is_lines()
    }

    /// Whether `**` and its kind mean anything here.
    pub fn is_prose(self) -> bool {
        !self.is_object() && !self.is_code() && !matches!(self, Self::Page(_))
    }
}

/// One block: its bytes without the line break after it, and the marker bytes at either end.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    pub range: Range<usize>,
    pub what: What,
    pub head: usize,
    pub tail: usize,
}

impl Part {
    /// What is typed in; empty at the end of an object.
    pub fn words(&self) -> Range<usize> {
        self.range.start + self.head..self.range.end - self.tail
    }
}

const BULB: &str = "> 💡";

/// Every block of a note, in order. Joined by line breaks they are the whole text.
pub fn parts(body: &str) -> Vec<Part> {
    let lines: Vec<&str> = body.split('\n').collect();
    let (mut found, mut start, mut at, mut number) = (Vec::new(), 0, 0, 0);
    while at < lines.len() {
        let line = lines[at];
        let (what, head, tail, end) = block(&lines, at);
        number = match what {
            What::Number(_) => number + 1,
            _ => 0,
        };
        let len = lines[at..end].iter().map(|line| line.len()).sum::<usize>() + end - at - 1;
        debug_assert!(head + tail <= len, "{line}");
        found.push(Part {
            range: start..start + len,
            what: match what {
                What::Number(_) => What::Number(number),
                other => other,
            },
            head,
            tail,
        });
        start += len + 1;
        at = end;
    }
    found
}

/// The block that starts at line `at`: its kind, marker bytes, and the line after it.
fn block(lines: &[&str], at: usize) -> (What, usize, usize, usize) {
    let (line, next) = (lines[at], at + 1);
    if let Some(ticks) = fence(line)
        && let Some(more) = lines[next..].iter().position(|row| *row == ticks)
        && more > 0
    {
        let end = next + more + 1;
        if line[ticks.len()..].eq_ignore_ascii_case("mermaid")
            && super::assistant_flow::draws(&lines[next..end - 1].join("\n"))
        {
            let len = lines[at..end].iter().map(|row| row.len() + 1).sum::<usize>() - 1;
            return (What::Flow, len, 0, end);
        }
        return (What::Fence, line.len() + 1, ticks.len() + 1, end);
    }
    if let Some(end) = bare_query(lines, at) {
        return (What::Query, 0, 0, end);
    }
    if line.starts_with('|') {
        let end = next
            + lines[next..]
                .iter()
                .take_while(|row| row.starts_with('|'))
                .count();
        // A lone line that starts with a bar is still being typed.
        if end - at > 1 {
            let len = lines[at..end]
                .iter()
                .map(|row| row.len() + 1)
                .sum::<usize>()
                - 1;
            return (What::Table, len, 0, end);
        }
        return (What::Text, 0, 0, next);
    }
    if let Some((_, id)) = super::notes_images::reference(line) {
        return (What::Picture(id), line.len(), 0, next);
    }
    if let Some((_, id)) = super::notes_files::reference(line) {
        return (What::File(id), line.len(), 0, next);
    }
    if let Some((label, id)) = super::notes_tools::note_reference(line)
        && !label.is_empty()
        && !label.contains(']')
    {
        return (What::Page(id), 1, line.len() - 1 - label.len(), next);
    }
    if let Some(rest) = line.strip_prefix(BULB) {
        let head = BULB.len() + usize::from(rest.starts_with(' '));
        return (What::Callout, head, 0, next);
    }
    let (found, head) = kind(line);
    let what = match found {
        Kind::H1 => What::Head(1),
        Kind::H2 => What::Head(2),
        Kind::H3 => What::Head(3),
        Kind::Todo(done) => What::Todo(done),
        Kind::Bullet => What::Bullet,
        Kind::Number => What::Number(0),
        Kind::Quote => What::Quote,
        // A fence with no space after it has no words yet, or never got its other half.
        Kind::Code if line.contains(' ') => What::Code,
        Kind::Divider => return (What::Divider, line.len(), 0, next),
        _ => return (What::Text, 0, 0, next),
    };
    (what, head, 0, next)
}

pub fn flow_source(block: &str) -> Option<&str> {
    let (first, rest) = block.split_once('\n')?;
    let ticks = fence(first)?;
    let (source, close) = rest.rsplit_once('\n')?;
    (first[ticks.len()..].eq_ignore_ascii_case("mermaid") && close == ticks).then_some(source)
}

/// The block that holds `byte`.
pub fn at(parts: &[Part], byte: usize) -> usize {
    parts
        .partition_point(|part| part.range.start <= byte)
        .saturating_sub(1)
}

/// The markers hidden inside a block's words, in order, as bytes of the note.
pub fn inner_hidden(body: &str, part: &Part) -> Vec<Range<usize>> {
    if !part.what.is_prose() {
        return Vec::new();
    }
    let words = part.words();
    hidden(&marks(&body[words.clone()]))
        .into_iter()
        .map(|gone| gone.start + words.start..gone.end + words.start)
        .collect()
}

/// The whole note is selected, markers and all.
fn is_all(edit: &TextEdit) -> bool {
    edit.range() == (0, edit.text.len()) && !edit.text.is_empty()
}

/// Keeps the caret out of hidden markers, and a selection around the objects it touches.
pub fn settle(edit: &mut TextEdit) {
    if is_all(edit) {
        return;
    }
    let all = parts(&edit.text);
    let clamp = |byte: usize, low: Option<bool>| {
        let part = &all[at(&all, byte)];
        if part.what.is_object() {
            return if low == Some(true) {
                part.range.start
            } else {
                part.range.end
            };
        }
        let words = part.words();
        byte.clamp(words.start, words.end)
    };
    let (anchor, focus) = (edit.anchor, edit.focus);
    let next = if anchor == focus {
        let caret = clamp(focus, None);
        (caret, caret)
    } else {
        (
            clamp(anchor, Some(anchor < focus)),
            clamp(focus, Some(focus < anchor)),
        )
    };
    if next != (anchor, focus) {
        edit.set_selection(next.0, next.1);
    }
}

/// Replaces `range`, leaving the caret after what was put there.
fn put(edit: &mut TextEdit, range: Range<usize>, words: &str) {
    edit.set_selection(range.start, range.end);
    edit.insert(words);
}

fn put_at(edit: &mut TextEdit, range: Range<usize>, words: &str, caret: usize) {
    put(edit, range, words);
    edit.set_caret(caret);
}

/// Swaps the whole text for `next`, touching only the bytes that differ so undo stays small
/// and the caret keeps its place.
pub fn rewrite(edit: &mut TextEdit, next: &str) {
    if edit.text == next {
        return;
    }
    let old = edit.text.clone();
    let mut lead = old
        .bytes()
        .zip(next.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(lead) || !next.is_char_boundary(lead) {
        lead -= 1;
    }
    let most = old.len().min(next.len()) - lead;
    let mut trail = old
        .bytes()
        .rev()
        .zip(next.bytes().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - trail) || !next.is_char_boundary(next.len() - trail) {
        trail -= 1;
    }
    let caret = edit.focus;
    let keep = if caret <= lead {
        caret
    } else if caret >= old.len() - trail {
        next.len() - (old.len() - caret)
    } else {
        next.len() - trail
    };
    edit.undo_group(|edit| {
        put_at(
            edit,
            lead..old.len() - trail,
            &next[lead..next.len() - trail],
            keep,
        );
    });
}

/// Deletes the selection when plain deletion would leave half a marker behind.
/// False when there is no such selection, so the field can delete it by itself.
pub fn cut(edit: &mut TextEdit) -> bool {
    let (from, to) = edit.range();
    if from == to {
        return false;
    }
    if is_all(edit) {
        edit.undo_group(|edit| edit.insert(""));
        return true;
    }
    let all = parts(&edit.text);
    let (first, last) = (&all[at(&all, from)], &all[at(&all, to)]);
    let same = first.range == last.range;
    let from = from.max(match first.what.is_object() {
        true => first.range.start,
        false => first.words().start,
    });
    if !same && (first.what.is_lines() || last.what.is_lines()) {
        // The half of a code block that stays keeps both its fences.
        let close = &edit.text[first.words().end..first.range.end];
        let open = &edit.text[last.range.start..last.words().start];
        let rest = to < last.words().end;
        let gap = if from > first.range.start && rest {
            "\n"
        } else {
            ""
        };
        let made = format!(
            "{}{gap}{}",
            if first.what.is_lines() { close } else { "" },
            if last.what.is_lines() && rest {
                open
            } else {
                ""
            }
        );
        let to = if rest {
            to.max(last.words().start)
        } else {
            last.range.end
        };
        edit.undo_group(|edit| put_at(edit, from..to, &made, from));
        return true;
    }
    if !first.what.is_prose() || !last.what.is_prose() {
        return false;
    }
    let (left, right) = (first.words(), last.words());
    let to = to.clamp(right.start, right.end);
    let made = joined(
        &edit.text[left.clone()],
        from - left.start,
        &edit.text[right.clone()],
        to - right.start,
    );
    let Some((words, caret)) = made else {
        return false;
    };
    edit.undo_group(|edit| {
        put_at(edit, left.start..right.end, &words, left.start + caret);
    });
    true
}

/// Removes the selection, however it falls.
pub fn clear(edit: &mut TextEdit) {
    let (from, to) = edit.range();
    if from != to && !cut(edit) {
        edit.insert("");
    }
}

/// Splits the words at the caret so a marker pair it falls inside closes on both lines.
fn split(edit: &mut TextEdit, part: &Part, between: &str) {
    let (words, caret) = (part.words(), edit.focus);
    let line = edit.text[words.clone()].to_owned();
    let at = caret - words.start;
    let left = joined(&line, at, "", 0).map_or(line[..at].to_owned(), |made| made.0);
    let right = joined("", 0, &line, at).map_or(line[at..].to_owned(), |made| made.0);
    let caret = words.start + left.len() + between.len();
    put_at(edit, words, &format!("{left}{between}{right}"), caret);
}

/// Enter: the next line, of the kind that follows this one.
pub fn enter(edit: &mut TextEdit) {
    edit.undo_group(|edit| {
        clear(edit);
        settle(edit);
        let all = parts(&edit.text);
        let part = &all[at(&all, edit.focus)];
        let (words, caret) = (part.words(), edit.focus);
        match part.what {
            What::Divider | What::Table | What::Flow | What::Picture(_) | What::File(_) => {
                put(edit, part.range.end..part.range.end, "\n");
            }
            What::Page(_) if caret == words.start => {
                put_at(edit, part.range.start..part.range.start, "\n", caret + 1);
            }
            What::Page(_) => put(edit, part.range.end..part.range.end, "\n"),
            What::Fence | What::Query => {
                // A second Enter on the last, empty line leaves the code.
                let last = caret == words.end && edit.text[words.clone()].ends_with('\n');
                if last && part.what == What::Fence {
                    put(edit, words.end - 1..words.end, "");
                    let end = part.range.end - 1;
                    put(edit, end..end, "\n");
                } else {
                    put(edit, caret..caret, "\n");
                }
            }
            _ if words.is_empty() && part.head > 0 => {
                put(edit, part.range.clone(), "");
            }
            What::Text if fence(&edit.text[part.range.clone()]).is_some() => {
                // Three backticks and Enter open a code block.
                let line = &edit.text[part.range.clone()];
                let close = format!("\n\n{}", fence(line).unwrap_or("```"));
                let inside = part.range.end + 1;
                put_at(edit, part.range.end..part.range.end, &close, inside);
            }
            What::Head(_) | What::Quote | What::Callout if caret == words.start => {
                put_at(edit, part.range.start..part.range.start, "\n", caret + 1);
            }
            _ => {
                let next = match part.what {
                    What::Text | What::Head(_) | What::Quote | What::Callout => String::new(),
                    What::Code => edit.text[part.range.start..words.start].to_owned(),
                    _ => next_prefix(&edit.text[part.range.start..words.start]),
                };
                split(edit, part, &format!("\n{next}"));
            }
        }
    });
}

/// Backspace. True when it was handled here; false leaves the letter to the field.
pub fn backspace(edit: &mut TextEdit) -> bool {
    settle(edit);
    let (from, to) = edit.range();
    if from != to {
        return cut(edit);
    }
    let all = parts(&edit.text);
    let index = at(&all, to);
    let part = &all[index];
    let words = part.words();
    if part.what.is_object() {
        edit.undo_group(|edit| put(edit, part.range.clone(), ""));
        return true;
    }
    if to > words.start {
        return backspace_letter(edit, part);
    }
    match part.what {
        What::Fence if words.is_empty() => {
            edit.undo_group(|edit| put(edit, part.range.clone(), ""));
            return true;
        }
        What::Fence => return true,
        What::Page(_) => {
            let label = edit.text[words].to_owned();
            edit.undo_group(|edit| put_at(edit, part.range.clone(), &label, part.range.start));
            return true;
        }
        _ if part.head > 0 => {
            edit.undo_group(|edit| put(edit, part.range.start..words.start, ""));
            return true;
        }
        _ => {}
    }
    let Some(before) = index.checked_sub(1).map(|index| &all[index]) else {
        return true;
    };
    let closed =
        before.what.is_object() || before.what.is_lines() || matches!(before.what, What::Page(_));
    if !closed {
        return false;
    }
    if part.range.is_empty() {
        edit.undo_group(|edit| put(edit, before.range.end..part.range.end, ""));
    }
    edit.set_caret(before.words().end);
    true
}

/// Backspace inside a line: a marker pair goes with the last letter it holds.
fn backspace_letter(edit: &mut TextEdit, part: &Part) -> bool {
    let words = part.words();
    let line = &edit.text[words.clone()];
    if !part.what.is_prose() {
        return false;
    }
    let mut caret = edit.focus - words.start;
    let found = marks(line);
    let gone = hidden(&found);
    while let Some(marker) = gone
        .iter()
        .find(|gone| gone.start < caret && caret <= gone.end)
    {
        caret = marker.start;
    }
    if caret == 0 {
        // Only markers are left of the caret: the line's own rule applies.
        edit.set_caret(words.start);
        return backspace(edit);
    }
    let letter = rune::edit::prev_backspace(line, caret);
    let alone = found
        .iter()
        .find(|mark| mark.inner == (letter..caret))
        .map(|mark| words.start + mark.outer.start..words.start + mark.outer.end);
    if let Some(outer) = alone {
        edit.undo_group(|edit| put(edit, outer, ""));
        return true;
    }
    edit.set_caret(words.start + caret);
    false
}

/// Delete. True when it was handled here; false leaves the letter to the field.
pub fn delete(edit: &mut TextEdit) -> bool {
    settle(edit);
    let (from, to) = edit.range();
    if from != to {
        return cut(edit);
    }
    let all = parts(&edit.text);
    let index = at(&all, to);
    let part = &all[index];
    let words = part.words();
    if part.what.is_object() {
        edit.undo_group(|edit| put(edit, part.range.clone(), ""));
        return true;
    }
    let line = &edit.text[words.clone()];
    let mut caret = to - words.start;
    let found = if part.what.is_prose() {
        marks(line)
    } else {
        Vec::new()
    };
    let gone = hidden(&found);
    while let Some(marker) = gone
        .iter()
        .find(|gone| gone.start <= caret && caret < gone.end)
    {
        caret = marker.end;
    }
    if caret < line.len() {
        let letter = rune::edit::next_char(line, caret);
        if let Some(mark) = found.iter().find(|mark| mark.inner == (caret..letter)) {
            let outer = words.start + mark.outer.start..words.start + mark.outer.end;
            edit.undo_group(|edit| put(edit, outer, ""));
            return true;
        }
        edit.set_caret(words.start + caret);
        return false;
    }
    let Some(next) = all.get(index + 1) else {
        return true;
    };
    if part.range.is_empty() {
        // An empty line goes and what is under it moves up as it is.
        edit.undo_group(|edit| put(edit, part.range.start..next.range.start, ""));
        settle(edit);
        return true;
    }
    if part.what.is_lines() || next.what.is_lines() || matches!(part.what, What::Page(_)) {
        return true;
    }
    if next.what.is_object() || matches!(next.what, What::Page(_)) {
        edit.set_caret(next.range.end);
        settle(edit);
        return true;
    }
    edit.undo_group(|edit| put(edit, words.end..next.words().start, ""));
    true
}

/// Deletes the selection, or the letter before (`back`) or after the caret.
pub fn delete_letter(edit: &mut TextEdit, back: bool) {
    let (from, to) = edit.range();
    let range = match (from == to, back) {
        (false, _) => from..to,
        (true, true) => rune::edit::prev_backspace(&edit.text, to)..to,
        (true, false) => to..rune::edit::next_char(&edit.text, to),
    };
    edit.undo_group(|edit| put(edit, range, ""));
}

/// Makes room for typing: a new line after an object, and a selection's markers closed.
pub fn before_typing(edit: &mut TextEdit) {
    settle(edit);
    let (from, to) = edit.range();
    if from != to {
        cut(edit);
        return;
    }
    let all = parts(&edit.text);
    let index = at(&all, to);
    let part = &all[index];
    if part.what.is_object() {
        match all.get(index + 1) {
            Some(next) if next.range.is_empty() => edit.set_caret(next.range.start),
            _ => edit.undo_group(|edit| put(edit, part.range.end..part.range.end, "\n")),
        }
    }
}

/// What the letters just typed turn a line into, beyond the markers that mean it already.
pub fn after_typing(edit: &mut TextEdit) {
    let caret = edit.focus;
    if edit.anchor != caret {
        return;
    }
    let line = edit.line_range(edit.line_of_byte(caret));
    let typed = &edit.text[line.start..caret];
    let short = [
        ("[] ", "- [ ] "),
        ("[ ] ", "- [ ] "),
        ("[x] ", "- [x] "),
        ("- [] ", "- [ ] "),
        ("* ", "- "),
        ("+ ", "- "),
        ("[]\u{a0}", "- [ ] "),
    ];
    if let Some((_, marker)) = short.iter().find(|(words, _)| *words == typed) {
        edit.undo_group(|edit| put(edit, line.start..caret, marker));
        return;
    }
    if &edit.text[line.clone()] == "---" && caret == line.end {
        let rest = &edit.text[line.end..];
        if rest.starts_with("\n\n") || rest == "\n" {
            edit.set_caret(line.end + 1);
        } else {
            edit.undo_group(|edit| put(edit, line.end..line.end, "\n"));
        }
        return;
    }
    // Letters from an input method land where the caret is: never inside a picture's line.
    let whole = &edit.text[line.clone()];
    if let Some(end) = object_end(whole) {
        let caret = caret.max(line.start + end) + 1;
        let end = line.start + end;
        edit.undo_group(|edit| put_at(edit, end..end, "\n", caret));
    }
}

/// Where a picture's or a file's line should have ended, when words follow it.
fn object_end(line: &str) -> Option<usize> {
    if !line.starts_with("![") && !line.starts_with('[') {
        return None;
    }
    let at = line.find("](vestra-file:")? + "](vestra-file:".len();
    let digits = line[at..].bytes().take_while(u8::is_ascii_digit).count();
    let end = at + digits + 1;
    (digits > 0 && line.as_bytes().get(end - 1) == Some(&b')') && end < line.len()).then_some(end)
}

/// The blocks the selection touches.
pub fn chosen(edit: &TextEdit, all: &[Part]) -> Range<usize> {
    let (from, to) = edit.range();
    let (first, mut last) = (at(all, from), at(all, to));
    // A selection that ends where a line starts doesn't take that line.
    if last > first && to <= all[last].words().start && !all[last].range.is_empty() {
        last -= 1;
    }
    first..last + 1
}

/// Turns the blocks at `which` into the kind `marker` starts, keeping their words.
pub fn turn(edit: &mut TextEdit, which: Range<usize>, marker: &str) {
    let all = parts(&edit.text);
    edit.undo_group(|edit| {
        for part in all[which].iter().rev() {
            let (anchor, focus) = (edit.anchor, edit.focus);
            let words = part.words();
            let made = match part.what {
                what if what.is_object() => continue,
                What::Fence | What::Query => edit.text[words.clone()]
                    .split('\n')
                    .map(|line| format!("{marker}{line}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => format!("{marker}{}", &edit.text[words.clone()]),
            };
            let shift = |byte: usize| {
                if byte < part.range.start {
                    byte
                } else if byte > part.range.end {
                    byte + made.len() - part.range.len()
                } else {
                    let inside = byte.clamp(words.start, words.end) - words.start;
                    (part.range.start + marker.len() + inside).min(part.range.start + made.len())
                }
            };
            let (anchor, focus) = (shift(anchor), shift(focus));
            put(edit, part.range.clone(), &made);
            edit.set_selection(anchor, focus);
        }
    });
}

/// Puts whole lines at the caret: in place of an empty line, or after the block it is in.
/// The caret goes to the line after them.
pub fn insert_lines(edit: &mut TextEdit, made: &[String]) {
    if made.is_empty() {
        return;
    }
    edit.undo_group(|edit| {
        clear(edit);
        settle(edit);
        let all = parts(&edit.text);
        let index = at(&all, edit.focus);
        let part = &all[index];
        let text = made.join("\n");
        let blank = !part.what.is_object() && edit.text[part.range.clone()].trim().is_empty();
        if blank {
            put(edit, part.range.clone(), &text);
        } else {
            put(edit, part.range.end..part.range.end, &format!("\n{text}"));
        }
        let end = edit.focus;
        // Always leave a line to go on typing in.
        let free = all
            .get(index + 1)
            .is_some_and(|next| !next.what.is_object() && !next.what.is_lines());
        if free {
            edit.set_caret(end + 1);
            settle(edit);
        } else {
            put(edit, end..end, "\n");
        }
    });
}

/// Moves the block at `from` so it lands before the block now at `to` (the end when past it).
pub fn shift(edit: &mut TextEdit, from: usize, to: usize) {
    let all = parts(&edit.text);
    if from >= all.len() || to == from || to == from + 1 {
        return;
    }
    let mut texts: Vec<&str> = all
        .iter()
        .map(|part| &edit.text[part.range.clone()])
        .collect();
    let inside = edit
        .focus
        .checked_sub(all[from].range.start)
        .filter(|at| *at <= all[from].range.len());
    let held = texts.remove(from);
    let land = if to > from { to - 1 } else { to }.min(texts.len());
    texts.insert(land, held);
    let start: usize = texts[..land].iter().map(|text| text.len() + 1).sum();
    let next = texts.join("\n");
    rewrite(edit, &next);
    if let Some(inside) = inside {
        edit.set_caret(start + inside);
    }
}

pub fn duplicate(edit: &mut TextEdit, index: usize) {
    let all = parts(&edit.text);
    let Some(part) = all.get(index) else { return };
    let inside = edit
        .focus
        .saturating_sub(part.range.start)
        .min(part.range.len());
    let copy = format!("\n{}", &edit.text[part.range.clone()]);
    let end = part.range.end;
    edit.undo_group(|edit| put_at(edit, end..end, &copy, end + 1 + inside));
}

/// Removes a block and its line.
pub fn remove(edit: &mut TextEdit, index: usize) {
    let all = parts(&edit.text);
    let Some(part) = all.get(index) else { return };
    let range = match (all.get(index + 1), index.checked_sub(1)) {
        (Some(next), _) => part.range.start..next.range.start,
        (None, Some(before)) => all[before].range.end..part.range.end,
        (None, None) => part.range.clone(),
    };
    edit.undo_group(|edit| put(edit, range, ""));
    settle(edit);
}

/// The selected bytes of each prose block.
fn picked(edit: &TextEdit) -> Vec<(Part, Range<usize>)> {
    let (from, to) = edit.range();
    let all = parts(&edit.text);
    all[at(&all, from)..=at(&all, to)]
        .iter()
        .filter(|part| part.what.is_prose())
        .filter_map(|part| {
            let words = part.words();
            let range = from.clamp(words.start, words.end)..to.clamp(words.start, words.end);
            (!range.is_empty()).then(|| (part.clone(), range))
        })
        .collect()
}

/// Whether every selected word has `look`.
pub fn is(edit: &TextEdit, look: u8) -> bool {
    let mut any = false;
    for (part, range) in picked(edit) {
        let start = part.words().start;
        match super::notes_inline::has(
            &edit.text[part.words()],
            range.start - start..range.end - start,
            look,
        ) {
            Some(false) => return false,
            Some(true) => any = true,
            None => {}
        }
    }
    any
}

/// Puts `look` on the selection, or takes it off when all of it has it already.
pub fn style(edit: &mut TextEdit, look: u8) {
    let on = !is(edit, look);
    let flipped = edit.focus < edit.anchor;
    let (from, to) = edit.range();
    let (mut start, mut end) = (from, to);
    let spots = picked(edit);
    edit.undo_group(|edit| {
        for (index, (part, range)) in spots.iter().enumerate().rev() {
            let words = part.words();
            let line = edit.text[words.clone()].to_owned();
            let local = range.start - words.start..range.end - words.start;
            let Some((made, now)) = toggle(&line, local, look, on) else {
                continue;
            };
            put(edit, words.clone(), &made);
            if index + 1 == spots.len() {
                end = words.start + now.end;
            } else {
                end = end + made.len() - line.len();
            }
            if index == 0 {
                start = words.start + now.start;
            }
        }
        let (a, b) = if flipped { (end, start) } else { (start, end) };
        edit.set_selection(a, b);
    });
}

/// Ctrl+B with nothing selected: the next letters typed carry `look`, or stop carrying it.
/// Returns the markers to put around them when the caret is outside such words.
pub fn pend(edit: &mut TextEdit, look: u8) -> bool {
    let all = parts(&edit.text);
    let part = &all[at(&all, edit.focus)];
    if !part.what.is_prose() {
        return false;
    }
    let words = part.words();
    let caret = edit.focus - words.start;
    let found = marks(&edit.text[words.clone()]);
    let holds = found
        .iter()
        .find(|mark| mark.look & look != 0 && mark.inner.start <= caret && caret <= mark.inner.end);
    match holds {
        Some(mark) if caret == mark.inner.end => {
            edit.set_caret(words.start + mark.outer.end);
            false
        }
        Some(_) => false,
        None => true,
    }
}

/// Types `letters` with `look` on them, the caret staying inside so the next ones follow.
pub fn type_styled(edit: &mut TextEdit, letters: &str, look: u8) {
    use super::notes_inline::{BOLD, CODE, ITALIC};
    let mut marker = String::new();
    for (bit, shape) in [(BOLD, "**"), (ITALIC, "*"), (CODE, "`")] {
        if look & bit != 0 {
            marker.push_str(shape);
        }
    }
    let close: String = marker.chars().rev().collect();
    edit.undo_group(|edit| {
        clear(edit);
        let caret = edit.focus + marker.len() + letters.len();
        let here = edit.focus;
        put_at(
            edit,
            here..here,
            &format!("{marker}{letters}{close}"),
            caret,
        );
    });
}

/// Where an open `/` command starts, when the caret is still in it: at the start of a line or
/// after a space, with no space in it yet.
pub fn command(edit: &TextEdit) -> Option<Range<usize>> {
    asked(
        edit,
        "/",
        |before| before.is_empty() || before.ends_with(' '),
        |words| words.contains(' '),
    )
}

/// Where an unfinished `[[` page link starts, up to the caret.
pub fn linking(edit: &TextEdit) -> Option<Range<usize>> {
    asked(edit, "[[", |_| true, |words| words.contains("]]"))
}

fn asked(
    edit: &TextEdit,
    sign: &str,
    opens: impl Fn(&str) -> bool,
    ends: impl Fn(&str) -> bool,
) -> Option<Range<usize>> {
    let caret = edit.focus;
    if edit.anchor != caret {
        return None;
    }
    let all = parts(&edit.text);
    let part = &all[at(&all, caret)];
    let words = part.words();
    if !part.what.is_prose() || caret < words.start || caret > words.end {
        return None;
    }
    let before = &edit.text[words.start..caret];
    let start = before.rfind(sign)?;
    (opens(&before[..start]) && !ends(&before[start + sign.len()..]))
        .then_some(words.start + start..caret)
}

/// Puts plain pasted lines at the caret. They read as Markdown, as typed lines do.
pub fn paste(edit: &mut TextEdit, pasted: &str) {
    let pasted = pasted.replace("\r\n", "\n").replace('\r', "\n");
    edit.undo_group(|edit| {
        before_typing(edit);
        clear(edit);
        settle(edit);
        let all = parts(&edit.text);
        let part = &all[at(&all, edit.focus)];
        let words = part.words();
        if part.what == What::Code {
            let marker = edit.text[part.range.start..words.start].to_owned();
            edit.insert(&pasted.replace('\n', &format!("\n{marker}")));
            return;
        }
        if part.what.is_lines() {
            edit.insert(&pasted);
            return;
        }
        // Whole blocks never start in the middle of a line.
        let first = parts(&pasted);
        let whole = first
            .iter()
            .any(|part| part.what.is_object() || part.what.is_lines());
        if whole && !words.is_empty() {
            let lines = [pasted.clone()];
            if edit.focus < words.end && edit.focus > words.start {
                split(edit, part, "\n");
                edit.set_caret(edit.focus - 1);
            } else if edit.focus == words.start {
                put_at(
                    edit,
                    part.range.start..part.range.start,
                    "\n",
                    part.range.start,
                );
            }
            insert_lines(edit, &lines);
            return;
        }
        // An empty item takes the pasted line's own marker in place of its own.
        if words.is_empty() && part.head > 0 && first[0].head > 0 {
            put(edit, part.range.clone(), "");
        }
        edit.insert(&pasted);
    });
    settle(edit);
}

/// Changes a to-do's box.
pub fn tick(edit: &mut TextEdit, index: usize) {
    let all = parts(&edit.text);
    let Some(part) = all.get(index) else { return };
    let What::Todo(done) = part.what else { return };
    let (anchor, focus) = (edit.anchor, edit.focus);
    let spot = part.range.start + 3;
    edit.undo_group(|edit| {
        put(edit, spot..spot + 1, if done { " " } else { "x" });
        edit.set_selection(anchor, focus);
    });
}

#[cfg(test)]
#[path = "notes_text_tests.rs"]
mod tests;

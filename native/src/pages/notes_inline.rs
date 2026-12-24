//! Inline Markdown in a note: `**bold**`, `*italic*`, `` `code` `` and `[[Page]]` show styled
//! with their markers hidden, and the format bar rewrites a line's markers for a selection.

use std::ops::Range;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const CODE: u8 = 4;
pub const LINK: u8 = 8;

/// One pair of markers: the bytes with them, the bytes between them, and what they mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
    pub look: u8,
}

/// Every closed pair of markers in `line`, outside in, in order.
pub fn marks(line: &str) -> Vec<Mark> {
    let mut found = Vec::new();
    walk(line, 0..line.len(), &mut found);
    found
}

fn tight(words: &str) -> bool {
    !words.is_empty() && !words.starts_with(' ') && !words.ends_with(' ')
}

fn whole_code(words: &str) -> bool {
    words.matches('`').count() % 2 == 0
}

/// Where the `**` that closes a bold run starts, the last pair of a longer run of stars.
fn bold_end(inner: &str) -> Option<usize> {
    let mut at = inner.find("**")?;
    while inner[at + 2..].starts_with('*') {
        at += 1;
    }
    Some(at)
}

/// Where the lone `*` that closes an italic run is, past any `**` pairs inside it.
fn italic_end(inner: &str) -> Option<usize> {
    let mut at = 0;
    while let Some(next) = inner[at..].find('*') {
        at += next;
        if !inner[at..].starts_with("**") {
            return Some(at);
        }
        at += 2;
    }
    None
}

fn walk(line: &str, range: Range<usize>, found: &mut Vec<Mark>) {
    let mut at = range.start;
    while at < range.end {
        let rest = &line[at..range.end];
        let pair = |open: usize, close: Option<usize>, shut: usize, look: u8| {
            let close = close?;
            let words = &rest[open..open + close];
            (tight(words) && (look == CODE || whole_code(words)))
                .then_some((open, close, shut, look))
        };
        let hit = if rest.starts_with('`') {
            pair(1, rest[1..].find('`'), 1, CODE)
        } else if rest.starts_with("[[") {
            pair(2, rest[2..].find("]]"), 2, LINK)
        } else if rest.starts_with("***") {
            pair(3, rest[3..].find("***"), 3, BOLD | ITALIC)
                .or_else(|| pair(2, bold_end(&rest[2..]), 2, BOLD))
        } else if rest.starts_with("**") {
            pair(2, bold_end(&rest[2..]), 2, BOLD)
        } else if rest.starts_with('*') {
            pair(1, italic_end(&rest[1..]), 1, ITALIC)
        } else {
            None
        };
        let Some((open, close, shut, look)) = hit else {
            // An unclosed run of stars is text as a whole, not a shorter run one star later.
            let stars = rest.bytes().take_while(|byte| *byte == b'*').count();
            at += stars.max(rest.chars().next().map_or(1, char::len_utf8));
            continue;
        };
        let inner = at + open..at + open + close;
        let outer = at..inner.end + shut;
        found.push(Mark {
            outer: outer.clone(),
            inner: inner.clone(),
            look,
        });
        if look & (CODE | LINK) == 0 {
            walk(line, inner, found);
        }
        at = outer.end;
    }
}

/// The byte ranges of markers to hide, in order.
pub fn hidden(marks: &[Mark]) -> Vec<Range<usize>> {
    let mut gone: Vec<_> = marks
        .iter()
        .flat_map(|mark| {
            [
                mark.outer.start..mark.inner.start,
                mark.inner.end..mark.outer.end,
            ]
        })
        .collect();
    gone.sort_by_key(|range| range.start);
    gone
}

/// The visible runs of a line that carry a look, flattened so none overlap.
pub fn runs(line: &str) -> Vec<(Range<usize>, u8)> {
    let marks = marks(line);
    let gone = hidden(&marks);
    let mut cuts: Vec<usize> = marks
        .iter()
        .flat_map(|mark| [mark.inner.start, mark.inner.end])
        .chain(gone.iter().flat_map(|range| [range.start, range.end]))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|pair| pair[0]..pair[1])
        .filter(|run| {
            !gone
                .iter()
                .any(|gone| gone.start <= run.start && run.end <= gone.end)
        })
        .map(|run| {
            let look = marks
                .iter()
                .filter(|mark| mark.inner.start <= run.start && run.end <= mark.inner.end)
                .fold(0, |look, mark| look | mark.look);
            (run, look)
        })
        .filter(|(_, look)| *look != 0)
        .collect()
}

/// A line as its visible letters, each with the look it carries.
type Letters = Vec<(char, u8)>;

fn letters(line: &str, part: Range<usize>) -> Letters {
    let marks = marks(line);
    let gone = hidden(&marks);
    line.char_indices()
        .filter(|(at, _)| part.contains(at) && !gone.iter().any(|gone| gone.contains(at)))
        .map(|(at, letter)| {
            let look = marks
                .iter()
                .filter(|mark| mark.inner.contains(&at))
                .fold(0, |look, mark| look | mark.look);
            (letter, look)
        })
        .collect()
}

/// The words of a line without its markers.
pub fn plain(line: &str) -> String {
    letters(line, 0..line.len())
        .into_iter()
        .map(|(letter, _)| letter)
        .collect()
}

/// Markers hug words, so a space only carries what the letters on both its sides carry, or
/// with `bare` nothing at all where they differ.
fn trimmed(letters: &mut Letters, bare: bool) {
    let mut at = 0;
    while at < letters.len() {
        if letters[at].0 != ' ' {
            at += 1;
            continue;
        }
        let start = at;
        while at < letters.len() && letters[at].0 == ' ' {
            at += 1;
        }
        let left = start.checked_sub(1).map_or(0, |before| letters[before].1);
        let right = letters.get(at).map_or(0, |after| after.1);
        let look = if bare && left != right {
            0
        } else {
            left & right
        };
        for letter in &mut letters[start..at] {
            letter.1 = look;
        }
    }
}

/// The Markdown of `letters`, or None when these looks can't be written so they read back.
fn written(letters: Letters) -> Option<String> {
    [false, true].into_iter().find_map(|bare| {
        let mut letters = letters.clone();
        trimmed(&mut letters, bare);
        marked(&letters)
    })
}

fn marked(letters: &Letters) -> Option<String> {
    let shut = |look: u8| match look {
        BOLD => "**",
        ITALIC => "*",
        CODE => "`",
        _ => "]]",
    };
    let (mut made, mut open) = (String::new(), Vec::<u8>::new());
    for at in 0..=letters.len() {
        let want = letters.get(at).map_or(0, |letter| letter.1);
        while open.iter().any(|look| want & look == 0) {
            made.push_str(shut(open.pop()?));
        }
        let Some((letter, _)) = letters.get(at) else {
            break;
        };
        // The look that lasts longest goes outside.
        let mut fresh: Vec<(usize, u8)> = [BOLD, ITALIC, CODE, LINK]
            .into_iter()
            .filter(|look| want & look != 0 && !open.contains(look))
            .map(|look| {
                let run = letters[at..].iter().take_while(|l| l.1 & look != 0).count();
                (run, look)
            })
            .collect();
        fresh.sort_by_key(|(run, look)| (std::cmp::Reverse(*run), *look));
        for (_, look) in fresh {
            made.push_str(if look == LINK { "[[" } else { shut(look) });
            open.push(look);
        }
        made.push(*letter);
    }
    (self::letters(&made, 0..made.len()) == *letters).then_some(made)
}

/// `line` with `look` put on bytes `part`, or taken off when all of it has it, and where the
/// part's words are now.
pub fn toggle(
    line: &str,
    part: Range<usize>,
    look: u8,
    on: bool,
) -> Option<(String, Range<usize>)> {
    let mut all = letters(line, 0..line.len());
    let from = letters(line, 0..part.start).len();
    let to = from + letters(line, part).len();
    for letter in all.get_mut(from..to)? {
        // Code shows its words as they are, so nothing else fits inside it or a page link.
        letter.1 = match (on, look) {
            (false, _) => letter.1 & !look,
            (true, CODE) if letter.1 & LINK == 0 => CODE,
            (true, CODE) => letter.1,
            (true, _) => letter.1 | look,
        };
    }
    let made = written(all)?;
    let range = byte_of(&made, from, true)..byte_of(&made, to, false);
    Some((made, range))
}

/// Whether every visible letter but spaces in `part` has `look`; None when it has none.
pub fn has(line: &str, part: Range<usize>, look: u8) -> Option<bool> {
    let words: Vec<_> = letters(line, part)
        .into_iter()
        .filter(|(letter, _)| *letter != ' ')
        .collect();
    (!words.is_empty()).then(|| words.iter().all(|(_, had)| had & look != 0))
}

/// The byte of the `count`th visible letter; at a marker, past it (`after`) or before it.
fn byte_of(line: &str, count: usize, after: bool) -> usize {
    let gone = hidden(&marks(line));
    let shown: Vec<usize> = line
        .char_indices()
        .map(|(at, _)| at)
        .filter(|at| !gone.iter().any(|gone| gone.contains(at)))
        .collect();
    if after {
        shown.get(count).copied().unwrap_or(line.len())
    } else {
        count
            .checked_sub(1)
            .and_then(|last| shown.get(last))
            .map_or(0, |at| {
                at + line[*at..].chars().next().map_or(0, char::len_utf8)
            })
    }
}

/// `before[..a]` joined to `after[b..]`, with the looks each side keeps closed again, and the
/// byte the two meet at. None when the plain text can simply be joined.
pub fn joined(before: &str, a: usize, after: &str, b: usize) -> Option<(String, usize)> {
    let cuts = |line: &str, at: usize| {
        marks(line)
            .iter()
            .any(|mark| mark.outer.start < at && at < mark.outer.end)
    };
    if !cuts(before, a) && !cuts(after, b) {
        return None;
    }
    let left = letters(before, 0..a);
    let meet = left.len();
    let right = letters(after, b..after.len());
    // Looks that can't stand side by side give way, the ones after the cut first.
    let plain = |all: &Letters| {
        all.iter()
            .map(|(letter, _)| (*letter, 0))
            .collect::<Letters>()
    };
    let made = [
        [left.clone(), right.clone()].concat(),
        [left.clone(), plain(&right)].concat(),
        [plain(&left), plain(&right)].concat(),
    ]
    .into_iter()
    .find_map(written)?;
    let at = byte_of(&made, meet, false);
    Some((made, at))
}

#[cfg(test)]
#[path = "notes_inline_tests.rs"]
mod tests;

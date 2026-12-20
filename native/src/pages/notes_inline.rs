//! Inline Markdown in a note line that is not being edited: `**bold**`, `*italic*` and
//! `` `code` `` show styled, with their markers hidden.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Bold,
    Italic,
    Code,
}

/// The styled byte ranges of `line` and the marker ranges to hide, both in order.
pub fn inline(line: &str) -> (Vec<(Range<usize>, Style)>, Vec<Range<usize>>) {
    let (mut styled, mut hidden) = (Vec::new(), Vec::new());
    let mut at = 0;
    while at < line.len() {
        let rest = &line[at..];
        let found = [
            ("`", Style::Code),
            ("**", Style::Bold),
            ("*", Style::Italic),
        ]
        .into_iter()
        .find(|(marker, _)| rest.starts_with(marker))
        .and_then(|(marker, style)| {
            let inner = &rest[marker.len()..];
            let close = inner.find(marker)?;
            let words = &inner[..close];
            let tight = !words.is_empty() && !words.starts_with(' ') && !words.ends_with(' ');
            (tight && (style == Style::Code || !words.contains('`'))).then_some((
                marker.len(),
                close,
                style,
            ))
        });
        match found {
            Some((width, close, style)) => {
                let (start, end) = (at + width, at + width + close);
                hidden.push(at..start);
                styled.push((start..end, style));
                hidden.push(end..end + width);
                at = end + width;
            }
            None => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    (styled, hidden)
}

#[cfg(test)]
#[path = "notes_inline_tests.rs"]
mod tests;

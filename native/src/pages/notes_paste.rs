//! HTML clipboard paste into note blocks: email and browser copies carry an HTML form whose
//! plain-text form often drops the paragraph breaks, so everything lands in one block and the
//! pictures vanish. The HTML form is authoritative: block tags split lines and `<img>` tags
//! keep their sources for the paste to fetch.

/// A piece of a pasted document: a text line, the source of a picture, or a table's rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Line(String),
    Image(String),
    Table(Vec<Vec<String>>),
}

/// Tags that end the line being gathered, opening or closing.
const BLOCKS: [&str; 14] = [
    "p", "div", "br", "li", "ul", "ol", "h1", "h2", "h3", "h4", "h5", "h6", "tr", "hr",
];

fn entity(mark: &str) -> Option<char> {
    match mark {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" | "#39" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            if let Some(hex) = mark.strip_prefix("#x").or_else(|| mark.strip_prefix("#X")) {
                return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
            }
            mark.strip_prefix('#')
                .and_then(|dec| dec.parse::<u32>().ok())
                .and_then(char::from_u32)
        }
    }
}

/// Decodes the `&…;` entities of copied HTML.
pub fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match after.find(';') {
            Some(end) if end <= 10 && !after[..end].contains([' ', '&']) => {
                match entity(&after[..end]) {
                    Some(c) => {
                        out.push(c);
                        rest = &after[end + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = after;
                    }
                }
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

struct Tag {
    name: String,
    inner: String,
    closing: bool,
    width: usize,
}

/// The tag at the start of `text` (`<…>`), or nothing when the `<` is plain text.
fn tag(text: &str) -> Option<Tag> {
    let end = text.find('>')?;
    let inner = &text[1..end];
    if inner.contains('<') {
        return None;
    }
    let closing = inner.starts_with('/');
    let inner = inner.trim_start_matches('/').trim();
    let name: String = inner
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    if name.is_empty() {
        return None;
    }
    Some(Tag {
        name,
        inner: inner.to_owned(),
        closing,
        width: end + 1,
    })
}

/// The `src` of an `<img>` tag's inner text, decoded.
fn img_src(inner: &str) -> Option<String> {
    let lower = inner.to_lowercase();
    let at = lower.find("src")?;
    let after = inner[at + 3..].trim_start();
    let after = after.strip_prefix('=')?.trim_start();
    let rest = after
        .strip_prefix('"')
        .map(|rest| (rest, '"'))
        .or_else(|| after.strip_prefix('\'').map(|rest| (rest, '\'')));
    let (rest, quote) = rest?;
    let end = rest.find(quote)?;
    let src = entities(rest[..end].trim());
    (!src.is_empty()).then_some(src)
}

fn push_words(line: &mut String, chunk: &str) {
    for word in chunk.split_whitespace() {
        if !line.is_empty() && !line.ends_with(' ') {
            line.push(' ');
        }
        line.push_str(word);
    }
}

fn flush(line: &mut String, pieces: &mut Vec<Piece>) {
    let trimmed = line.trim().to_owned();
    if !trimmed.is_empty() {
        pieces.push(Piece::Line(trimmed));
    }
    line.clear();
}

/// Clipboard fragments copied from the middle of a table are often unbalanced, leaving
/// real data outside any cell; dropping it loses the user's data silently, so it becomes
/// its own cell. Whitespace between rows stays ignored.
fn keep_stray(cell: &mut Option<String>, words: &str) {
    if words.trim().is_empty() {
        return;
    }
    push_words(cell.get_or_insert_with(String::new), words);
}

fn end_cell(cell: &mut Option<String>, row: &mut Option<Vec<String>>) {
    if let Some(text) = cell.take() {
        row.get_or_insert_with(Vec::new).push(text.trim().to_owned());
    }
}

fn end_row(row: &mut Option<Vec<String>>, rows: &mut Vec<Vec<String>>) {
    if let Some(done) = row.take() {
        if done.iter().any(|cell| !cell.is_empty()) {
            rows.push(done);
        }
    }
}

fn end_table(rows: &mut Vec<Vec<String>>, pieces: &mut Vec<Piece>) {
    if rows.is_empty() {
        return;
    }
    let wide = rows.iter().map(Vec::len).max().unwrap_or(1);
    for row in rows.iter_mut() {
        row.resize(wide, String::new());
    }
    pieces.push(Piece::Table(std::mem::take(rows)));
}

/// The lines, pictures and tables of a copied HTML fragment, in order. Whitespace collapses
/// as HTML renders it; scripts and styles are dropped.
pub fn html_pieces(html: &str) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut line = String::new();
    let mut rest = html;
    let mut skipping = false;
    let mut in_table = false;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Option<Vec<String>> = None;
    let mut cell: Option<String> = None;
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            if !skipping {
                let words = entities(rest);
                if let Some(cell) = cell.as_mut() {
                    push_words(cell, &words);
                } else if in_table {
                    keep_stray(&mut cell, &words);
                } else {
                    push_words(&mut line, &words);
                }
            }
            break;
        };
        if at > 0 {
            if !skipping {
                let words = entities(&rest[..at]);
                if let Some(cell) = cell.as_mut() {
                    push_words(cell, &words);
                } else if in_table {
                    keep_stray(&mut cell, &words);
                } else {
                    push_words(&mut line, &words);
                }
            }
            rest = &rest[at..];
            continue;
        }
        if rest.starts_with("<!--") {
            let Some(end) = rest.find("-->") else { break };
            rest = &rest[end + 3..];
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            let Some(end) = rest.find('>') else { break };
            rest = &rest[end + 1..];
            continue;
        }
        let Some(tag) = tag(rest) else {
            // A lone `<` is text, not a tag.
            if !skipping {
                if let Some(cell) = cell.as_mut() {
                    cell.push('<');
                } else if !in_table {
                    line.push('<');
                }
            }
            rest = &rest[1..];
            continue;
        };
        rest = &rest[tag.width..];
        if tag.closing {
            if skipping && matches!(tag.name.as_str(), "script" | "style") {
                skipping = false;
                continue;
            }
            if skipping {
                continue;
            }
            if in_table {
                match tag.name.as_str() {
                    "td" | "th" => end_cell(&mut cell, &mut row),
                    "tr" => {
                        end_cell(&mut cell, &mut row);
                        end_row(&mut row, &mut rows);
                    }
                    "table" => {
                        end_cell(&mut cell, &mut row);
                        end_row(&mut row, &mut rows);
                        end_table(&mut rows, &mut pieces);
                        in_table = false;
                    }
                    _ => {}
                }
                continue;
            }
            if BLOCKS.contains(&tag.name.as_str()) {
                flush(&mut line, &mut pieces);
            }
            continue;
        }
        if skipping {
            continue;
        }
        // Cells copied from Excel arrive without the `<table>` around them.
        if !in_table && matches!(tag.name.as_str(), "table" | "col" | "colgroup" | "tbody" | "tr" | "td" | "th") {
            flush(&mut line, &mut pieces);
            in_table = true;
            rows.clear();
            row = None;
            cell = None;
        }
        if in_table {
            match tag.name.as_str() {
                "tr" => {
                    end_cell(&mut cell, &mut row);
                    end_row(&mut row, &mut rows);
                    row = Some(Vec::new());
                }
                "td" | "th" => {
                    end_cell(&mut cell, &mut row);
                    cell = Some(String::new());
                }
                _ => {}
            }
            continue;
        }
        match tag.name.as_str() {
            "script" | "style" => skipping = true,
            "img" => {
                flush(&mut line, &mut pieces);
                if let Some(src) = img_src(&tag.inner) {
                    pieces.push(Piece::Image(src));
                }
            }
            name if BLOCKS.contains(&name) => flush(&mut line, &mut pieces),
            _ => {}
        }
    }
    end_cell(&mut cell, &mut row);
    end_row(&mut row, &mut rows);
    if in_table {
        end_table(&mut rows, &mut pieces);
    }
    flush(&mut line, &mut pieces);
    pieces
}

/// The Markdown lines of a tab-separated paste, when the text is a spreadsheet range.
pub fn tab_table(text: &str) -> Option<Vec<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.trim_matches('\n').split('\n').collect();
    if lines.is_empty() || !lines.iter().all(|line| line.is_empty() || line.contains('\t')) {
        return None;
    }
    let mut rows: Vec<Vec<String>> = lines
        .into_iter()
        .map(|line| line.split('\t').map(|cell| cell.trim().to_owned()).collect())
        .collect();
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    if wide < 2 {
        return None;
    }
    for row in &mut rows {
        row.resize(wide, String::new());
    }
    Some(super::notes_table::written(&rows))
}

/// Image types a paste keeps, as (mime, extension).
fn image_type(mime: &str) -> Option<(String, String)> {
    let mime = mime.split(';').next().unwrap_or(mime).trim().to_lowercase();
    let ext = match mime.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        _ => return None,
    };
    Some((mime, ext.to_owned()))
}

const MOST_IMAGE_BYTES: u64 = 12 * 1024 * 1024;

/// Downloads or decodes the picture a copied `<img>` points at, as (bytes, mime, extension):
/// data URLs inline, http(s) with a short timeout and a size cap.
pub fn fetch_image(src: &str) -> Option<(Vec<u8>, String, String)> {
    if let Some(data) = src.strip_prefix("data:") {
        let (head, payload) = data.split_once(',')?;
        let mime = head.strip_suffix(";base64")?;
        let (mime, ext) = image_type(mime)?;
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload.trim())
            .ok()?;
        return (!bytes.is_empty()).then_some((bytes, mime, ext));
    }
    if !src.starts_with("https://") && !src.starts_with("http://") {
        return None;
    }
    let response = ureq::get(src)
        .set("User-Agent", "Vestra")
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .ok()?;
    let mime = response
        .header("content-type")
        .unwrap_or_default()
        .to_owned();
    let (mime, ext) = image_type(&mime).or_else(|| {
        let lower = src.split(['?', '#']).next().unwrap_or(src).to_lowercase();
        image_type(&format!(
            "image/{}",
            lower.rsplit('.').next().unwrap_or_default()
        ))
    })?;
    let mut bytes = Vec::new();
    use std::io::Read;
    response
        .into_reader()
        .take(MOST_IMAGE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    (!bytes.is_empty()).then_some((bytes, mime, ext))
}

#[cfg(test)]
#[path = "notes_paste_tests.rs"]
mod tests;

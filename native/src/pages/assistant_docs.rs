//! Text out of the documents the Assistant accepts: PDF, DOCX, Excel and plain text.
//!
//! Coordinate-aware XLSX reading, internal relationship resolution, shared strings,
//! and unverified formula marking are absorbed from PR #355, with limits raised for M1-6 (#370).

use std::io::{Cursor, Read};

use crate::i18n::t;

const LARGEST: usize = 12 * 1024 * 1024;
const UNPACKED: u64 = 32 * 1024 * 1024;

pub const XLSX_INCOMPLETE: &str = "Excel coverage incomplete:";
/// Versioned marker for complete extracts. Old queued text must be reattached, not replayed.
pub const XLSX_COMPLETE: &str = "Vestra XLSX extract v2 (complete within limits; formula results NOT VERIFIED)";
pub const XLSX_MAX_SHEETS: usize = 32;
pub const XLSX_MAX_ROWS: usize = 5_000;
pub const XLSX_MAX_CHARS: usize = 500_000;

type Archive = zip::ZipArchive<Cursor<Vec<u8>>>;

fn unpack(bytes: Vec<u8>) -> Result<Archive, String> {
    if bytes.len() > LARGEST {
        return Err(t("Documents larger than 12 MB are not supported.").to_owned());
    }
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())
}

/// One archive member, refused past the unpacked limit so a small ZIP can't expand without end.
fn member(archive: &mut Archive, name: &str) -> Option<String> {
    let mut xml = String::new();
    let file = archive.by_name(name).ok()?;
    file.take(UNPACKED + 1).read_to_string(&mut xml).ok()?;
    (xml.len() as u64 <= UNPACKED).then_some(xml)
}

fn plain(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut inside = false;
    for letter in xml.chars() {
        match letter {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(letter),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The pieces between each `<tag` … `</tag>` pair, attributes included.
fn pieces<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find(&open) {
        let after = &rest[at + open.len()..];
        if !after.starts_with([' ', '>', '/']) {
            rest = after;
            continue;
        }
        let end = after.find('>').unwrap_or(after.len());
        if after[..end].ends_with('/') {
            found.push(&after[..end]);
            rest = &after[(end + 1).min(after.len())..];
            continue;
        }
        let Some(stop) = after.find(&close) else {
            break;
        };
        found.push(&after[..stop]);
        rest = &after[stop + close.len()..];
    }
    found
}

fn attribute<'a>(piece: &'a str, name: &str) -> Option<&'a str> {
    let head = &piece[..piece.find('>').unwrap_or(piece.len())];
    let value = head.split_once(&format!(" {name}=\""))?.1;
    value.split_once('"').map(|(value, _)| value)
}

fn body(piece: &str) -> &str {
    piece.split_once('>').map(|(_, body)| body).unwrap_or("")
}

pub fn docx(bytes: Vec<u8>) -> Result<String, String> {
    let mut archive = unpack(bytes)?;
    let xml = member(&mut archive, "word/document.xml")
        .ok_or_else(|| t("The DOCX document content was not found.").to_owned())?;
    let xml = xml
        .replace("</w:p>", "\n")
        .replace("<w:br/>", "\n")
        .replace("<w:br />", "\n")
        .replace("<w:tab/>", "\t");
    let text = plain(&xml);
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    Ok(lines.join("\n"))
}

fn coverage(detail: impl std::fmt::Display) -> String {
    format!("{XLSX_INCOMPLETE} {detail}. Split the workbook into complete smaller ranges before analysis or editing.")
}

fn cell_column(reference: &str, row: usize) -> Option<usize> {
    let split = reference.find(|c: char| c.is_ascii_digit())?;
    if reference[split..].parse::<usize>().ok()? != row || split == 0 {
        return None;
    }
    let column = reference[..split].bytes().try_fold(0usize, |n, c| {
        if c.is_ascii_uppercase() {
            n.checked_mul(26)?.checked_add(usize::from(c - b'A' + 1))
        } else {
            None
        }
    })?;
    (column <= 16_384 && column > 0).then_some(column)
}

fn worksheet_path(target: &str) -> Option<String> {
    // OPC targets are relative to xl/workbook.xml, or absolute within the package.
    // Never read an external URI or a path that escapes the package.
    if target.contains(['\\', ':', '?', '#', '%']) {
        return None;
    }
    let mut parts = if target.starts_with('/') {
        Vec::new()
    } else {
        vec!["xl"]
    };
    for part in target.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn field(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

/// Complete, coordinate-aware rows. Formula expressions are included but cached
/// results are never treated as verified calculations. Refuses partial workbooks
/// past the raised M1-6 limits instead of silently truncating.
pub fn xlsx(bytes: Vec<u8>) -> Result<String, String> {
    let mut archive = unpack(bytes)?;
    let workbook = member(&mut archive, "xl/workbook.xml")
        .ok_or_else(|| coverage("missing workbook manifest"))?;
    let rels = member(&mut archive, "xl/_rels/workbook.xml.rels")
        .ok_or_else(|| coverage("missing workbook relationships"))?;
    let sheets = pieces(&workbook, "sheet");
    if sheets.is_empty() {
        return Err(coverage("no worksheet"));
    }
    if sheets.len() > XLSX_MAX_SHEETS {
        return Err(coverage(format!(
            "{} sheets; maximum {XLSX_MAX_SHEETS}",
            sheets.len()
        )));
    }
    let relationships = pieces(&rels, "Relationship");
    let shared: Vec<String> = if let Some(rel) = relationships.iter().find(|rel| {
        attribute(rel, "Type").is_some_and(|kind| kind.ends_with("/sharedStrings"))
    }) {
        if attribute(rel, "TargetMode") == Some("External") {
            return Err(coverage("external shared strings relationship"));
        }
        let path = attribute(rel, "Target")
            .and_then(worksheet_path)
            .ok_or_else(|| coverage("invalid shared strings relationship"))?;
        let xml = member(&mut archive, &path)
            .ok_or_else(|| coverage("shared strings cannot be read"))?;
        pieces(&xml, "si")
            .into_iter()
            .map(|si| plain(body(si)))
            .collect()
    } else {
        Vec::new()
    };
    let mut out = vec![XLSX_COMPLETE.to_owned()];
    let mut length = XLSX_COMPLETE.chars().count() + 1;
    for sheet in sheets {
        let name = attribute(sheet, "name")
            .map(plain)
            .ok_or_else(|| coverage("worksheet has no name"))?;
        let id = attribute(sheet, "r:id")
            .ok_or_else(|| coverage(format!("sheet {name} has no relationship")))?;
        let rel = relationships
            .iter()
            .find(|rel| attribute(rel, "Id") == Some(id))
            .ok_or_else(|| coverage(format!("sheet {name} relationship not found")))?;
        if attribute(rel, "TargetMode") == Some("External")
            || !attribute(rel, "Type").is_some_and(|kind| kind.ends_with("/worksheet"))
        {
            return Err(coverage(format!("sheet {name} is not an internal worksheet")));
        }
        let path = attribute(rel, "Target")
            .and_then(worksheet_path)
            .ok_or_else(|| coverage(format!("sheet {name} has an unsupported relationship target")))?;
        let xml = member(&mut archive, &path)
            .ok_or_else(|| coverage(format!("sheet {name} cannot be read")))?;
        let rows = pieces(&xml, "row");
        if rows.len() > XLSX_MAX_ROWS {
            return Err(coverage(format!(
                "sheet {name} has {} rows; maximum {XLSX_MAX_ROWS}",
                rows.len()
            )));
        }
        let heading = format!("# {}", field(&name));
        length += heading.chars().count() + 1;
        out.push(heading);
        let mut previous = 0;
        for row in rows {
            let number = attribute(row, "r")
                .and_then(|x| x.parse::<usize>().ok())
                .filter(|n| *n > previous && *n <= 1_048_576)
                .ok_or_else(|| coverage(format!("sheet {name} has an invalid or missing row coordinate")))?;
            previous = number;
            let mut cells = Vec::<String>::new();
            let mut past = 0;
            for cell in pieces(row, "c") {
                let reference = attribute(cell, "r")
                    .ok_or_else(|| coverage(format!("sheet {name} row {number} has a missing cell address")))?;
                let column = cell_column(reference, number)
                    .filter(|c| *c > past)
                    .ok_or_else(|| coverage(format!("sheet {name} invalid cell {reference}")))?;
                past = column;
                cells.resize(column, String::new());
                let value = pieces(cell, "v").first().map(|v| plain(body(v)));
                let value = if let Some(formula) = pieces(cell, "f").first() {
                    let expression = plain(body(formula));
                    if expression.is_empty() {
                        format!("[{reference} FORMULA source unavailable (shared or array); result NOT VERIFIED]")
                    } else {
                        format!("[{reference} FORMULA ={expression}; result NOT VERIFIED]")
                    }
                } else {
                    match (attribute(cell, "t"), value) {
                        (Some("s"), Some(at)) => shared
                            .get(
                                at.parse::<usize>()
                                    .map_err(|_| coverage("invalid shared string index"))?,
                            )
                            .cloned()
                            .ok_or_else(|| coverage("shared string missing"))?,
                        (Some("inlineStr"), _) => plain(body(cell)),
                        (_, value) => value.unwrap_or_default(),
                    }
                };
                cells[column - 1] = field(&value);
            }
            let line = format!("Row {number}\t{}", cells.join("\t"));
            length += line.chars().count() + 1;
            if length > XLSX_MAX_CHARS {
                return Err(coverage(format!(
                    "sheet {name}, row {number}: more than {XLSX_MAX_CHARS} characters"
                )));
            }
            out.push(line);
        }
    }
    Ok(out.join("\n"))
}

pub fn pdf(bytes: &[u8]) -> Result<String, String> {
    // pdf-extract panics on some malformed files; a bad attachment must not take the app down.
    let read = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes));
    match read {
        Ok(Ok(text)) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        Ok(Ok(_)) => Err(t("This PDF has no readable text.").to_owned()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err(t("This PDF could not be read.").to_owned()),
    }
}

pub fn text(name: &str, bytes: Vec<u8>) -> Result<String, String> {
    let lower = name.to_lowercase();
    let kind = lower.rsplit_once('.').map(|(_, kind)| kind).unwrap_or("");
    match kind {
        "pdf" => pdf(&bytes),
        "docx" => docx(bytes),
        "xlsx" => xlsx(bytes),
        _ => String::from_utf8(bytes).map_err(|_| {
            t("Supported documents are PDF, DOCX, Excel (.xlsx), Markdown, text, CSV, JSON, HTML, and XML.")
                .to_owned()
        }),
    }
}

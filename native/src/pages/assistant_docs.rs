//! Text out of the documents the Assistant accepts: PDF, DOCX, Excel and plain text.

use std::io::{Cursor, Read};

use crate::i18n::t;

const LARGEST: usize = 12 * 1024 * 1024;
const UNPACKED: u64 = 8 * 1024 * 1024;
pub const XLSX_INCOMPLETE: &str = "Excel coverage incomplete:";
pub const XLSX_COMPLETE: &str = "Vestra XLSX extract v2 (complete within limits; formula results NOT VERIFIED)";
pub const XLSX_MAX_SHEETS: usize = 8;
pub const XLSX_MAX_ROWS: usize = 400;
pub const XLSX_MAX_CHARS: usize = 24_000;
const SHEETS: usize = XLSX_MAX_SHEETS;
const ROWS: usize = XLSX_MAX_ROWS;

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

/// Each sheet as its name and tab-separated rows; dates stay as Excel's serial numbers.
pub fn xlsx(bytes: Vec<u8>) -> Result<String, String> {
    let mut archive = unpack(bytes)?;
    let shared: Vec<String> = member(&mut archive, "xl/sharedStrings.xml")
        .map(|xml| {
            pieces(&xml, "si")
                .into_iter()
                .map(|si| plain(body(si)))
                .collect()
        })
        .unwrap_or_default();
    let names: Vec<String> = member(&mut archive, "xl/workbook.xml")
        .map(|xml| {
            pieces(&xml, "sheet")
                .into_iter()
                .filter_map(|sheet| attribute(sheet, "name").map(plain))
                .collect()
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    for index in 0..SHEETS {
        let path = format!("xl/worksheets/sheet{}.xml", index + 1);
        let Some(xml) = member(&mut archive, &path) else {
            break;
        };
        let name = names.get(index).cloned().unwrap_or_else(|| "Sheet".into());
        out.push(format!("# {name}"));
        for row in pieces(&xml, "row").into_iter().take(ROWS) {
            let cells: Vec<String> = pieces(row, "c")
                .into_iter()
                .map(|cell| {
                    let value = pieces(cell, "v").first().map(|v| plain(body(v)));
                    match (attribute(cell, "t"), value) {
                        (Some("s"), Some(at)) => at
                            .parse()
                            .ok()
                            .and_then(|at: usize| shared.get(at).cloned()),
                        (Some("inlineStr"), _) => Some(plain(body(cell))),
                        (_, value) => value,
                    }
                    .unwrap_or_default()
                })
                .collect();
            let line = cells.join("\t");
            if !line.trim().is_empty() {
                out.push(line.trim_end().to_owned());
            }
        }
    }
    if out.is_empty() {
        return Err(t("The Excel workbook has no readable sheets.").to_owned());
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

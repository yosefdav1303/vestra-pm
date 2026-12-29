//! The cells of an .xlsx workbook, read straight from its XML. A file of the user's own may be
//! broken in any way, so every part that is missing is an answer here and never a panic.

use std::io::{Cursor, Read};

use resvg::usvg::roxmltree::{self, Document, Node, ParsingOptions};

use crate::i18n::t;

const LARGEST: usize = 12 * 1024 * 1024;
const UNPACKED: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Cell {
    #[default]
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    /// What Excel shows for a formula that failed, such as `#REF!`.
    Error(String),
}

pub(super) struct Line {
    /// The row's number in Excel.
    pub number: u32,
    /// Column places from 0, in the order of the file.
    pub cells: Vec<(usize, Cell)>,
}

pub(super) struct Sheet {
    pub name: String,
    pub lines: Vec<Line>,
}

pub(super) struct Book {
    pub sheets: Vec<Sheet>,
    /// Dates count from 1904, as old workbooks made on a Mac do.
    pub since_1904: bool,
}

type Archive = zip::ZipArchive<Cursor<Vec<u8>>>;

fn not_excel() -> String {
    t("This is not an Excel workbook (.xlsx).").to_owned()
}

fn too_big() -> String {
    t("This workbook is too big to read. Split it into smaller files.").to_owned()
}

fn part(archive: &mut Archive, name: &str) -> Result<Option<String>, String> {
    let Ok(file) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.take(UNPACKED + 1).read_to_end(&mut bytes).map_err(|_| not_excel())?;
    if bytes.len() as u64 > UNPACKED {
        return Err(too_big());
    }
    String::from_utf8(bytes).map(Some).map_err(|_| not_excel())
}

fn parse(xml: &str) -> Result<Document<'_>, String> {
    let options = ParsingOptions { nodes_limit: 4_000_000, ..ParsingOptions::default() };
    Document::parse_with_options(xml.trim_start_matches('\u{feff}'), options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => too_big(),
        _ => not_excel(),
    })
}

fn named<'a, 'x: 'a>(node: Node<'a, 'x>, name: &'static str) -> impl Iterator<Item = Node<'a, 'x>> {
    node.children().filter(move |child| child.tag_name().name() == name)
}

/// An attribute whatever its namespace, so `r:id` is found as `id`.
fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|found| found.name() == name).map(|found| found.value())
}

/// `_x000D_` and its like stand for one character that XML cannot hold.
fn decoded(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        let code = rest.get(at + 2..at + 6).filter(|_| rest[at..].as_bytes().get(6) == Some(&b'_'));
        match code.and_then(|code| u32::from_str_radix(code, 16).ok()).and_then(char::from_u32) {
            Some(letter) => {
                out.push(letter);
                rest = &rest[at + 7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[at + 2..];
            }
        }
    }
    out + rest
}

/// The words of a string item, without the reading aids some languages keep beside them.
fn words(node: Node<'_, '_>) -> String {
    let mut out = String::new();
    for child in node.children() {
        match child.tag_name().name() {
            "t" => out.push_str(child.text().unwrap_or_default()),
            "r" => named(child, "t").for_each(|run| out.push_str(run.text().unwrap_or_default())),
            _ => {}
        }
    }
    decoded(&out)
}

/// The column's place in `AB12`, from 0.
fn column(at: &str) -> Option<usize> {
    let letters = at.bytes().take_while(u8::is_ascii_alphabetic);
    let place = letters.take(4).fold(0usize, |sum, letter| sum * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1);
    (1..=16_384).contains(&place).then(|| place - 1)
}

fn cell(node: Node<'_, '_>, shared: &[String]) -> Cell {
    let value = named(node, "v").next().and_then(|value| value.text()).unwrap_or_default();
    let text = |words: String| if words.trim().is_empty() { Cell::Empty } else { Cell::Text(words) };
    match attribute(node, "t") {
        Some("s") => value
            .trim()
            .parse()
            .ok()
            .and_then(|at: usize| shared.get(at).cloned())
            .map_or(Cell::Empty, text),
        Some("inlineStr") => named(node, "is").next().map_or(Cell::Empty, |inner| text(words(inner))),
        Some("str" | "d") => text(decoded(value)),
        Some("b") => Cell::Bool(value.trim() == "1"),
        Some("e") => Cell::Error(value.trim().to_owned()),
        _ if value.trim().is_empty() => Cell::Empty,
        _ => match value.trim().parse::<f64>() {
            Ok(number) if number.is_finite() => Cell::Number(number),
            _ => text(value.to_owned()),
        },
    }
}

fn lines(xml: &str, shared: &[String]) -> Result<Vec<Line>, String> {
    let document = parse(xml)?;
    let mut out = Vec::new();
    let mut number: u32 = 0;
    for data in named(document.root_element(), "sheetData") {
        for row in named(data, "row") {
            number = attribute(row, "r").and_then(|at| at.parse().ok()).unwrap_or(number.saturating_add(1));
            let mut place = 0;
            let mut cells = Vec::new();
            for node in named(row, "c") {
                place = attribute(node, "r").and_then(column).unwrap_or(place);
                let value = cell(node, shared);
                if value != Cell::Empty {
                    cells.push((place, value));
                }
                place += 1;
            }
            if !cells.is_empty() {
                out.push(Line { number, cells });
            }
        }
    }
    Ok(out)
}

pub(super) fn read(bytes: Vec<u8>) -> Result<Book, String> {
    if bytes.len() > LARGEST {
        return Err(t("Documents larger than 12 MB are not supported.").to_owned());
    }
    // The old .xls format, and a workbook that a password locks, are both this other container.
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(t("This is an old .xls file or has a password. Save it as .xlsx without a password first.").to_owned());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| not_excel())?;
    let book = part(&mut archive, "xl/workbook.xml")?.ok_or_else(not_excel)?;
    let links = part(&mut archive, "xl/_rels/workbook.xml.rels")?.ok_or_else(not_excel)?;
    let shared: Vec<String> = match part(&mut archive, "xl/sharedStrings.xml")? {
        Some(xml) => named(parse(&xml)?.root_element(), "si").map(words).collect(),
        None => Vec::new(),
    };
    let links = parse(&links)?;
    let target = |id: &str| {
        let link = links.root_element().children().find(|link| attribute(*link, "Id") == Some(id))?;
        let to = attribute(link, "Target")?;
        Some(match to.strip_prefix('/') {
            Some(whole) => whole.to_owned(),
            None => format!("xl/{}", to.trim_start_matches("./")),
        })
    };
    let book = parse(&book)?;
    let root = book.root_element();
    let since_1904 = named(root, "workbookPr")
        .next()
        .and_then(|about| attribute(about, "date1904"))
        .is_some_and(|on| matches!(on, "1" | "true"));
    let mut sheets = Vec::new();
    for sheet in named(root, "sheets").flat_map(|sheets| named(sheets, "sheet")) {
        let Some(path) = attribute(sheet, "id").and_then(&target) else {
            continue;
        };
        // A chart sheet has no cells.
        let Some(xml) = part(&mut archive, &path)? else {
            continue;
        };
        sheets.push(Sheet {
            name: attribute(sheet, "name").unwrap_or_default().to_owned(),
            lines: lines(&xml, &shared)?,
        });
    }
    if sheets.is_empty() {
        return Err(t("The Excel workbook has no readable sheets.").to_owned());
    }
    Ok(Book { sheets, since_1904 })
}

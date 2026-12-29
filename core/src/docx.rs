//! Ekspor dokumen Markdown (judul, heading, paragraf, daftar, tabel) ke DOCX.
//! DOCX adalah ZIP berisi XML; yang ditulis di sini hanya bagian minimum
//! yang dibutuhkan Word, LibreOffice, dan Google Docs.

use std::io::Write;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

fn styles() -> String {
    let heading = |id: &str, name: &str, size: u32, level: u32| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="280" w:after="120"/><w:outlineLvl w:val="{level}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{size}"/></w:rPr></w:style>"#
        )
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{}{}{}{}</w:styles>"#,
        heading("Title", "Title", 52, 0),
        heading("Heading1", "heading 1", 36, 0),
        heading("Heading2", "heading 2", 28, 1),
        heading("Heading3", "heading 3", 24, 2),
    )
}

fn escape(text: &str) -> String {
    text.chars()
        // Karakter kontrol tidak sah di XML 1.0 dan membuat Word menolak file.
        .filter(|ch| !ch.is_control() || *ch == '\t')
        .map(|ch| match ch {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            other => other.to_string(),
        })
        .collect()
}

fn run(text: &str, bold: bool, italic: bool, code: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut props = String::new();
    if bold {
        props.push_str("<w:b/>");
    }
    if italic {
        props.push_str("<w:i/>");
    }
    if code {
        props.push_str(r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>"#);
    }
    format!(
        r#"<w:r><w:rPr>{props}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
        escape(text)
    )
}

/// `**tebal**`, `*miring*`, dan `` `kode` `` menjadi run berformat; penanda
/// yang tidak berpasangan tetap ditulis apa adanya.
fn runs(text: &str) -> String {
    let mut out = String::new();
    let mut plain = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let found = [
            ("**", true, false, false),
            ("*", false, true, false),
            ("`", false, false, true),
        ]
        .into_iter()
        .find_map(|(mark, bold, italic, code)| {
            let inner = rest.strip_prefix(mark)?;
            let end = inner.find(mark)?;
            let text = &inner[..end];
            // "2 * 3 * 4" bukan penanda: isi tidak boleh diapit spasi.
            (end > 0 && text.trim() == text).then_some((mark.len(), end, bold, italic, code))
        });
        if let Some((mark, end, bold, italic, code)) = found {
            out.push_str(&run(&plain, false, false, false));
            plain.clear();
            out.push_str(&run(&rest[mark..mark + end], bold, italic, code));
            rest = &rest[mark + end + mark..];
        } else {
            let ch = rest.chars().next().unwrap_or_default();
            plain.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out.push_str(&run(&plain, false, false, false));
    out
}

fn paragraph(style: Option<&str>, indent: usize, content: &str) -> String {
    let style = style
        .map(|id| format!(r#"<w:pStyle w:val="{id}"/>"#))
        .unwrap_or_default();
    let indent = if indent > 0 {
        format!(r#"<w:ind w:left="{}" w:hanging="360"/>"#, indent * 360)
    } else {
        String::new()
    };
    format!("<w:p><w:pPr>{style}{indent}</w:pPr>{content}</w:p>")
}

fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|');
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner
        .replace("\\|", "\u{0}")
        .split('|')
        .map(|cell| cell.replace('\u{0}', "|").trim().to_string())
        .collect()
}

fn is_separator(line: &str) -> bool {
    let cells = cells(line);
    !cells.is_empty()
        && cells
            .iter()
            .all(|cell| cell.contains('-') && cell.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

fn table(rows: &[&str]) -> String {
    let border =
        |side: &str| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="999999"/>"#);
    let mut out = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders>{}{}{}{}{}{}</w:tblBorders></w:tblPr>"#,
        border("top"),
        border("left"),
        border("bottom"),
        border("right"),
        border("insideH"),
        border("insideV"),
    );
    // Skema Word mewajibkan daftar kolom sebelum baris pertama.
    let columns = rows.iter().map(|row| cells(row).len()).max().unwrap_or(1);
    out.push_str("<w:tblGrid>");
    for _ in 0..columns.max(1) {
        out.push_str(&format!(r#"<w:gridCol w:w="{}"/>"#, 9000 / columns.max(1)));
    }
    out.push_str("</w:tblGrid>");
    let mut header = true;
    for (index, row) in rows.iter().enumerate() {
        if index == 1 && is_separator(row) {
            continue;
        }
        out.push_str("<w:tr>");
        let mut row_cells = cells(row);
        row_cells.resize(columns, String::new());
        for cell in row_cells {
            let content = if header {
                run(&cell, true, false, false)
            } else {
                runs(&cell)
            };
            out.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"0\" w:type=\"auto\"/></w:tcPr>{}</w:tc>",
                paragraph(None, 0, &content)
            ));
        }
        out.push_str("</w:tr>");
        header = false;
    }
    out.push_str("</w:tbl>");
    // Word mewajibkan paragraf setelah tabel.
    out.push_str(&paragraph(None, 0, ""));
    out
}

/// Isi `word/document.xml` untuk sebuah judul dan isi Markdown.
pub fn document_xml(title: &str, body: &str) -> String {
    let mut out = String::new();
    if !title.trim().is_empty() {
        out.push_str(&paragraph(
            Some("Title"),
            0,
            &run(title.trim(), false, false, false),
        ));
    }
    let lines: Vec<&str> = body.lines().collect();
    let mut index = 0;
    // Hitungan daftar bernomor per tingkat indentasi.
    let mut numbers: Vec<u32> = Vec::new();
    let mut fenced = false;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        let depth = (line.len() - trimmed.len()) / 2;
        // Preserve code and diagram sources literally, including lines that resemble Markdown
        // tables or headings. This also makes the fallback readable outside Vestra.
        if fenced || trimmed.starts_with("```") {
            out.push_str(&paragraph(None, 0, &run(line, false, false, true)));
            if trimmed == "```" && fenced {
                fenced = false;
            } else if !fenced && trimmed.starts_with("```") {
                let marker = trimmed.trim_start_matches("```");
                // A standalone language starts a fenced block; old Notes also has inline code.
                fenced = marker.trim() == marker
                    && !marker.chars().any(char::is_whitespace)
                    && lines[index + 1..].iter().any(|next| next.trim() == "```");
            }
            numbers.clear();
            index += 1;
            continue;
        }
        if trimmed.starts_with('|') {
            let end = lines[index..]
                .iter()
                .position(|row| !row.trim_start().starts_with('|'))
                .map_or(lines.len(), |offset| index + offset);
            out.push_str(&table(&lines[index..end]));
            index = end;
            numbers.clear();
            continue;
        }
        index += 1;
        // "1. " memulai daftar dan "2. ", "3. " melanjutkannya; angka lain
        // di awal paragraf ("2026. ") tetap teks biasa seperti di editor.
        // Baris kosong di antara butir tidak memutus daftar.
        if trimmed.is_empty() {
            continue;
        }
        let current = numbers.get(depth).copied().unwrap_or(0);
        let ordered = trimmed.split_once(". ").filter(|(digits, _)| {
            *digits == "1" || (current > 0 && digits.parse::<u32>().ok() == Some(current + 1))
        });
        if let Some((_, text)) = ordered {
            let number = current + 1;
            numbers.resize(depth + 1, 0);
            numbers[depth] = number;
            out.push_str(&paragraph(
                None,
                depth + 1,
                &runs(&format!("{number}.\t{text}")),
            ));
            continue;
        }
        numbers.truncate(depth);
        let block = if let Some(text) = trimmed.strip_prefix("### ") {
            paragraph(Some("Heading3"), 0, &runs(text))
        } else if let Some(text) = trimmed.strip_prefix("## ") {
            paragraph(Some("Heading2"), 0, &runs(text))
        } else if let Some(text) = trimmed.strip_prefix("# ") {
            paragraph(Some("Heading1"), 0, &runs(text))
        } else if let Some(text) = trimmed.strip_prefix("- [ ] ") {
            paragraph(None, depth + 1, &runs(&format!("☐\t{text}")))
        } else if let Some(text) = trimmed.strip_prefix("- [x] ") {
            paragraph(None, depth + 1, &runs(&format!("☑\t{text}")))
        } else if let Some(text) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            paragraph(None, depth + 1, &runs(&format!("•\t{text}")))
        } else if let Some(text) = trimmed.strip_prefix("> ") {
            paragraph(None, 0, &run(text, false, true, false))
        } else if let Some(text) = trimmed.strip_prefix("``` ") {
            paragraph(None, 0, &run(text, false, false, true))
        } else if trimmed.chars().all(|ch| ch == '-') && trimmed.len() >= 3 {
            continue;
        } else {
            paragraph(None, 0, &runs(trimmed))
        };
        out.push_str(&block);
    }
    wrap_body(&out)
}

fn wrap_body(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    )
}

/// Preserve literal PDF text (including Markdown punctuation) and page boundaries.
pub fn docx_text_pages(pages: &[String]) -> Result<Vec<u8>, String> {
    let mut body = String::new();
    for (index, page) in pages.iter().enumerate() {
        if index > 0 {
            body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
        for line in page.lines() {
            body.push_str(&paragraph(None, 0, &run(line, false, false, false)));
        }
    }
    pack(wrap_body(&body))
}

pub fn docx_bytes(title: &str, body: &str) -> Result<Vec<u8>, String> {
    pack(document_xml(title, body))
}

fn pack(document: String) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let parts = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", RELS.to_string()),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS.to_string()),
        ("word/styles.xml", styles()),
        ("word/document.xml", document),
    ];
    for (name, content) in parts {
        zip.start_file(name, options)
            .map_err(|error| error.to_string())?;
        zip.write_all(content.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    zip.finish()
        .map(std::io::Cursor::into_inner)
        .map_err(|error| error.to_string())
}

/// Nama file yang aman dari sebuah judul.
pub fn file_name(title: &str) -> String {
    let name: String = title
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_control() || r#"\/:*?"<>|"#.contains(ch) {
                ' '
            } else {
                ch
            }
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(80).collect();
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        "Document".to_string()
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn word_body_preserves_editable_tables_headings_format_and_code_sources() {
        let body = "## In scope\n**Critical** decision\n- Action\n| No. | Requirement |\n| --- | --- |\n| 1 | Project |\n| 2 |\n\n```mermaid\nflowchart TD\n  A --> B\n| not | a table |\n```";
        let bytes = docx_bytes("BRD", body).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("BRD"));
        assert!(xml.contains("Heading2"));
        assert!(xml.contains("<w:b/>"));
        assert!(xml.contains("Critical"));
        assert_eq!(xml.matches("<w:tbl>").count(), 1);
        assert_eq!(xml.matches("<w:tc>").count(), 6);
        assert!(xml.contains("  A --&gt; B"));
        assert!(xml.contains("| not | a table |"));
        assert!(archive.by_name("word/styles.xml").is_ok());
    }
}

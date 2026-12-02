//! Ekspor dokumen Markdown (judul, heading, paragraf, daftar, tabel) ke DOCX.
//! DOCX adalah ZIP berisi XML; yang ditulis di sini hanya bagian minimum
//! yang dibutuhkan Word, LibreOffice, dan Google Docs.

use std::io::{Cursor, Read, Write};
use std::path::PathBuf;
use tauri::{AppHandle, Runtime};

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
        for cell in cells(row) {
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
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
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
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim_start();
        let depth = (line.len() - trimmed.len()) / 2;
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
    out.push_str(r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#);
    out
}

pub fn docx_bytes(title: &str, body: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let parts = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", RELS.to_string()),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS.to_string()),
        ("word/styles.xml", styles()),
        ("word/document.xml", document_xml(title, body)),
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

/// Dialog simpan. `VESTRA_SAVE_PATH` (sebuah folder) menggantikan dialog saat
/// pengujian otomatis.
fn save_path<R: Runtime>(app: &AppHandle<R>, name: &str, extension: &str) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;

    if let Ok(folder) = std::env::var("VESTRA_SAVE_PATH") {
        return Some(PathBuf::from(folder).join(name));
    }
    app.dialog()
        .file()
        .set_file_name(name)
        .add_filter(extension.to_uppercase(), &[extension])
        .blocking_save_file()
        .and_then(|path| path.into_path().ok())
}

/// Menyimpan dokumen sebagai DOCX di tempat yang dipilih pengguna. `None`
/// berarti dialognya dibatalkan.
#[tauri::command]
pub async fn export_docx<R: Runtime>(
    app: AppHandle<R>,
    title: String,
    body: String,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let name = format!("{}.docx", file_name(&title));
        let Some(mut path) = save_path(&app, &name, "docx") else {
            return Ok(None);
        };
        if path.extension().is_none() {
            path.set_extension("docx");
        }
        let bytes = docx_bytes(&title, &body)?;
        std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|error| error.to_string())?
}


/// Mengambil teks kasar dari DOCX untuk konteks Assistant. Ini sengaja bukan
/// konverter layout penuh: cukup mempertahankan paragraf agar model dapat
/// membaca isi dokumen tanpa menyalin file keluar workspace.
#[tauri::command]
fn docx_text(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() > 12 * 1024 * 1024 {
        return Err("The document is too large".into());
    }
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|error| error.to_string())?;
    let mut xml = String::new();
    // Batas output dekompresi: ZIP kecil tetap bisa berisi XML bom.
    archive
        .by_name("word/document.xml")
        .map_err(|_| "The DOCX document content was not found".to_string())?
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut xml)
        .map_err(|error| error.to_string())?;
    if xml.len() > 8 * 1024 * 1024 {
        return Err("The DOCX document content is too large".into());
    }
    let xml = xml
        .replace("</w:p>", "\n")
        .replace("<w:br/>", "\n")
        .replace("<w:br />", "\n")
        .replace("</w:tab>", "\t");
    let tags = regex::Regex::new(r"<[^>]+>").map_err(|error| error.to_string())?;
    let text = tags.replace_all(&xml, "");
    let text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    Ok(lines.join("\n"))
}


#[derive(serde::Serialize)]
pub struct DocumentText {
    pub name: String,
    pub text: String,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn local_path(input: &str) -> PathBuf {
    let trimmed = input.trim().trim_matches('"');
    let without_scheme = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    let decoded = percent_decode(without_scheme);
    let normalized = if decoded.len() > 2
        && decoded.starts_with('/')
        && decoded.as_bytes().get(2) == Some(&b':')
    {
        decoded[1..].to_string()
    } else {
        decoded
    };
    PathBuf::from(normalized)
}

fn document_text(name: &str, bytes: Vec<u8>) -> Result<String, String> {
    let ext = PathBuf::from(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "pdf" {
        return pdf_extract::extract_text_from_mem(&bytes).map_err(|error| error.to_string());
    }
    if ext == "docx" {
        return docx_text(bytes);
    }
    if matches!(
        ext.as_str(),
        "txt" | "md" | "markdown" | "csv" | "json" | "log" | "xml" | "html" | "htm"
    ) {
        return String::from_utf8(bytes).map_err(|_| "The document is not valid UTF-8 text".into());
    }
    Err("Supported documents are PDF, DOCX, Markdown, text, CSV, JSON, HTML, and XML".into())
}

/// Membaca file lokal yang disebut user di chat (path Windows/Linux atau
/// file:// URL) menjadi teks konteks. Akses tetap lokal di perangkat user.
#[tauri::command]
pub fn read_local_document(path: String) -> Result<DocumentText, String> {
    let raw = path.trim().trim_matches('"');
    let lower = raw.to_lowercase();
    if raw.starts_with(r"\\") || raw.starts_with("//") || (lower.starts_with("file://") && !lower.starts_with("file:///")) || lower.starts_with("file:////") {
        return Err("Network paths are not supported. Copy the file to this device first.".into());
    }
    let path = local_path(&path);
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("document")
        .to_string();
    let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("The document is too large".into());
    }
    let text = document_text(&name, bytes)?;
    Ok(DocumentText {
        name,
        text: text.chars().take(200_000).collect(),
    })
}

#[tauri::command]
pub fn extract_docx_text(bytes: Vec<u8>) -> Result<String, String> {
    docx_text(bytes)
}

#[tauri::command]
pub fn extract_pdf_text(bytes: Vec<u8>) -> Result<String, String> {
    pdf_extract::extract_text_from_mem(&bytes).map_err(|error| error.to_string())
}

/// Menyimpan gambar diagram (PNG atau JPG) yang sudah dirender di renderer.
#[tauri::command]
pub async fn export_image<R: Runtime>(
    app: AppHandle<R>,
    title: String,
    format: String,
    bytes: Vec<u8>,
) -> Result<Option<String>, String> {
    let (extension, magic): (&str, &[u8]) = match format.as_str() {
        "png" => ("png", b"\x89PNG"),
        "jpg" => ("jpg", b"\xFF\xD8\xFF"),
        _ => return Err("Unsupported image format".into()),
    };
    if !bytes.starts_with(magic) {
        return Err("The image data is not valid".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let name = format!("{}.{extension}", file_name(&title));
        let Some(mut path) = save_path(&app, &name, extension) else {
            return Ok(None);
        };
        if path.extension().is_none() {
            path.set_extension(extension);
        }
        std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "docx_tests.rs"]
mod tests;

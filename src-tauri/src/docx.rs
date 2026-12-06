//! Ekspor dokumen Markdown (judul, heading, paragraf, daftar, tabel) ke DOCX.
//! DOCX adalah ZIP berisi XML; yang ditulis di sini hanya bagian minimum
//! yang dibutuhkan Word, LibreOffice, dan Google Docs.

use std::io::{Cursor, Read};
use std::path::PathBuf;
use tauri::{AppHandle, Runtime};
#[cfg(test)]
use vestra_core::document_xml;
use vestra_core::{docx_bytes, file_name};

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
    if raw.starts_with(r"\\")
        || raw.starts_with("//")
        || (lower.starts_with("file://") && !lower.starts_with("file:///"))
        || lower.starts_with("file:////")
    {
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

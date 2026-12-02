import { call } from "./client";

/** Menyimpan dokumen sebagai DOCX; `null` bila dialog simpan dibatalkan. */
export function exportDocx(
  title: string,
  body: string,
): Promise<string | null> {
  return call<string | null>("export_docx", { title, body });
}

/** Menyimpan gambar PNG/JPG; `null` bila dialog simpan dibatalkan. */
export function exportImage(
  title: string,
  format: "png" | "jpg",
  bytes: Uint8Array,
): Promise<string | null> {
  return call<string | null>("export_image", {
    title,
    format,
    bytes: Array.from(bytes),
  });
}

/** Membaca isi teks DOCX untuk lampiran Assistant. */
export function extractDocxText(bytes: Uint8Array): Promise<string> {
  return call<string>("extract_docx_text", { bytes: Array.from(bytes) });
}

export type LocalDocumentText = { name: string; text: string };

/** Membaca dokumen PDF/DOCX/path lokal menjadi teks konteks Assistant. */
export function readLocalDocument(path: string): Promise<LocalDocumentText> {
  return call<LocalDocumentText>("read_local_document", { path });
}

export function extractPdfText(bytes: Uint8Array): Promise<string> {
  return call<string>("extract_pdf_text", { bytes: Array.from(bytes) });
}

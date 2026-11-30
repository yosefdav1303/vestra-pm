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

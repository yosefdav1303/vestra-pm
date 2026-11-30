import { call } from "./client";

/** Menyimpan dokumen sebagai DOCX; `null` bila dialog simpan dibatalkan. */
export function exportDocx(
  title: string,
  body: string,
): Promise<string | null> {
  return call<string | null>("export_docx", { title, body });
}

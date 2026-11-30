import { t } from "@/renderer/lib/i18n";
import { call, callParsed } from "./client";
import {
  type FileAsset,
  type FilePreview,
  fileAssetSchema,
  filePreviewSchema,
  filesSchema,
} from "./schemas";

export const MAX_IMPORT_BYTES = 50 * 1024 * 1024;

export function listFileAssets(): Promise<FileAsset[]> {
  return callParsed("list_file_assets", (value) => filesSchema.parse(value));
}

export function previewFileAsset(id: number): Promise<FilePreview> {
  return callParsed(
    "preview_file_asset",
    (value) => filePreviewSchema.parse(value),
    { fileId: id },
  );
}

/** Mengembalikan path absolut file yang dibuka dengan aplikasi bawaan OS. */
export function openFileAsset(id: number): Promise<string> {
  return call<string>("open_file_asset", { fileId: id });
}

/** Membuka folder file di pengelola file OS dan menyorot file itu. */
export function revealFileAsset(id: number): Promise<string> {
  return call<string>("reveal_file_asset", { fileId: id });
}

/** Mendaftarkan file yang sudah ada di disk tanpa menyalin byte ke renderer. */
export function registerFileAsset(
  sourcePath: string,
  folder: string,
): Promise<FileAsset> {
  return callParsed(
    "register_file_asset",
    (value) => fileAssetSchema.parse(value),
    { sourcePath, folder },
  );
}

/**
 * Backend menerima `Vec<u8>`, jadi byte dikirim sebagai array angka biasa.
 * Batas 50 MB dijaga di sini agar sama dengan perilaku renderer legacy.
 */
export function importFileBytes(
  name: string,
  mimeType: string,
  bytes: number[],
  folder: string,
): Promise<FileAsset> {
  if (bytes.length > MAX_IMPORT_BYTES) {
    return Promise.reject(
      new Error(t("{0} exceeds the 50 MB limit and was not imported.", name)),
    );
  }

  return callParsed(
    "import_file_bytes",
    (value) => fileAssetSchema.parse(value),
    { name, mimeType, bytes, folder },
  );
}

/** Membaca `File` dari input/drag-drop lalu mengimpornya sebagai array byte. */
export async function importFile(
  file: File,
  folder: string,
): Promise<FileAsset> {
  if (file.size > MAX_IMPORT_BYTES) {
    throw new Error(
      t("{0} exceeds the 50 MB limit and was not imported.", file.name),
    );
  }

  const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
  return importFileBytes(file.name, file.type, bytes, folder);
}

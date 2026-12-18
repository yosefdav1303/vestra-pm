import { t } from "@/renderer/lib/i18n";
import { call, callParsed } from "./client";
import {
  type ClipboardImage,
  clipboardImageSchema,
  type FileAsset,
  type FilePreview,
  fileAssetSchema,
  filePreviewSchema,
  filesSchema,
} from "./schemas";

export const MAX_IMPORT_BYTES = 50 * 1024 * 1024;

/** Project atau sprint tempat file ditautkan. */
export type FileOwner = { projectId?: number | null; sprintId?: number | null };

const ownerArgs = (folder: string, owner: FileOwner) => ({
  folder,
  projectId: owner.projectId ?? null,
  sprintId: owner.sprintId ?? null,
});

/** Membuka dialog pilih file OS; file disalin di disk tanpa batas ukuran. */
export function addFiles(
  folder: string,
  owner: FileOwner = {},
): Promise<FileAsset[]> {
  return callParsed(
    "add_files",
    (value) => filesSchema.parse(value),
    ownerArgs(folder, owner),
  );
}

/** Membuka dialog pilih folder; seluruh isinya disalin dengan subfoldernya. */
export function addFolder(
  folder: string,
  owner: FileOwner = {},
): Promise<FileAsset[]> {
  return callParsed(
    "add_folder",
    (value) => filesSchema.parse(value),
    ownerArgs(folder, owner),
  );
}

/** Path file dari drag yang hanya membawa `text/uri-list` (mis. di Linux). */
export function droppedPaths(data: DataTransfer): string[] {
  if (data.files.length > 0) return [];
  return data
    .getData("text/uri-list")
    .split(/\r?\n/)
    .filter((line) => line.startsWith("file://"))
    .map((line) => {
      const url = new URL(line);
      // Tautan ke komputer lain dilewati: membukanya bisa mengirim login
      // Windows ke server yang tidak dikenal.
      if (url.host) return "";
      const path = decodeURIComponent(url.pathname);
      // Windows: `/C:/a/b` menjadi `C:/a/b`.
      return /^\/[A-Za-z]:\//.test(path) ? path.slice(1) : path;
    })
    .filter((path) => path !== "" && !path.startsWith("//"));
}

/** True bila yang dijatuhkan adalah tautan web, bukan file. */
export function isLinkDrop(data: DataTransfer): boolean {
  return (
    data.files.length === 0 &&
    /^(?!file:)[a-z][a-z0-9+.-]*:/im.test(data.getData("text/uri-list"))
  );
}

/** True bila drag membawa file dari OS. */
export function isFileDrag(data: DataTransfer | null): boolean {
  return (
    !!data &&
    (data.types.includes("Files") || data.types.includes("text/uri-list"))
  );
}

export function addPaths(
  paths: string[],
  folder: string,
  owner: FileOwner = {},
): Promise<FileAsset[]> {
  return callParsed("add_paths", (value) => filesSchema.parse(value), {
    paths,
    ...ownerArgs(folder, owner),
  });
}

export function listFileFolders(): Promise<string[]> {
  return call<string[]>("list_file_folders");
}

export function createFileFolder(folder: string): Promise<string> {
  return call<string>("create_file_folder", { folder });
}

export function deleteFileAsset(id: number): Promise<void> {
  return call<void>("delete_file_asset", { fileId: id });
}

/** Ganti nama dan/atau pindah folder. */
export function moveFileAsset(
  id: number,
  name: string,
  folder: string,
): Promise<FileAsset> {
  return callParsed(
    "move_file_asset",
    (value) => fileAssetSchema.parse(value),
    { fileId: id, name, folder },
  );
}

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
  owner: FileOwner = {},
): Promise<FileAsset> {
  if (bytes.length > MAX_IMPORT_BYTES) {
    return Promise.reject(
      new Error(t("{0} exceeds the 50 MB limit and was not imported.", name)),
    );
  }

  return callParsed(
    "import_file_bytes",
    (value) => fileAssetSchema.parse(value),
    {
      name,
      mimeType,
      bytes,
      folder,
      projectId: owner.projectId ?? null,
      sprintId: owner.sprintId ?? null,
    },
  );
}

/** Membaca `File` dari input/drag-drop lalu mengimpornya sebagai array byte. */
export async function importFile(
  file: File,
  folder: string,
  owner: FileOwner = {},
): Promise<FileAsset> {
  if (file.size > MAX_IMPORT_BYTES) {
    throw new Error(
      t("{0} exceeds the 50 MB limit and was not imported.", file.name),
    );
  }

  const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
  return importFileBytes(file.name, file.type, bytes, folder, owner);
}

/** Membaca gambar clipboard; `null` bila clipboard tanpa gambar atau file gambar. */
export function readClipboardImage(): Promise<ClipboardImage | null> {
  return callParsed("read_clipboard_image", (value) =>
    value === null ? null : clipboardImageSchema.parse(value),
  );
}

/** Menyimpan gambar dari clipboard sistem; `null` bila clipboard tanpa gambar. */
export function importClipboardImage(
  name: string,
  folder: string,
): Promise<FileAsset | null> {
  return callParsed(
    "import_clipboard_image",
    (value) => (value === null ? null : fileAssetSchema.parse(value)),
    { name, folder },
  );
}

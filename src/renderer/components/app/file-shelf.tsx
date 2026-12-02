import {
  ExternalLink,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Image as ImageIcon,
  Plus,
  Sheet,
  Trash2,
} from "lucide-react";
import { type DragEvent, useState } from "react";
import { toast } from "sonner";
import {
  useAddFiles,
  useDeleteFileAsset,
  useFileAssets,
  useImportFile,
  useOpenFileAsset,
  useRevealFileAsset,
} from "@/renderer/hooks/use-files";
import { fileKind, formatSize } from "@/renderer/lib/format";
import { t } from "@/renderer/lib/i18n";
import {
  droppedPaths,
  type FileOwner,
  isFileDrag,
  isLinkDrop,
} from "@/renderer/lib/ipc/files";
import { openWorkspaceFolder } from "@/renderer/lib/ipc/workspace";
import { cn } from "@/renderer/lib/utils";

const kindIcon = {
  text: FileText,
  sheet: Sheet,
  image: ImageIcon,
  pdf: FileText,
  other: FileText,
};

/** Nama yang aman dipakai sebagai nama folder di workspace. */
export function folderSegment(name: string, fallback: string): string {
  const clean = name
    .replace(/[\p{Cc}/\\:*?"<>|]/gu, "")
    .trim()
    .replace(/^\.+|\.+$/g, "");
  return clean || fallback;
}

interface FileShelfProps {
  /** Folder workspace tempat file disimpan, mis. `Projects/Website`. */
  folder: string;
  owner: FileOwner;
  className?: string;
}

/** Daftar file dan folder milik satu project atau sprint. */
export function FileShelf({
  folder: fallback,
  owner,
  className,
}: FileShelfProps) {
  const files = useFileAssets();
  const add = useAddFiles();
  const importFile = useImportFile();
  const openFile = useOpenFileAsset();
  const revealFile = useRevealFileAsset();
  const deleteFile = useDeleteFileAsset();
  const [dropping, setDropping] = useState(false);
  const [confirm, setConfirm] = useState<number | null>(null);

  const mine = (files.data ?? []).filter((file) =>
    owner.sprintId != null
      ? file.sprintId === owner.sprintId
      : file.projectId === owner.projectId,
  );
  // Folder yang sudah dipakai tetap dipakai walau project/sprint berganti
  // nama, supaya file tidak terpecah ke dua folder.
  const folder =
    mine
      .filter((file) => owner.sprintId != null || file.sprintId === null)
      .filter((file) => file.folder.startsWith("Projects/"))
      // Akar project dua tingkat, akar sprint tiga; sisanya subfolder impor.
      .map((file) =>
        file.folder
          .split("/")
          .slice(0, owner.sprintId != null ? 3 : 2)
          .join("/"),
      )[0] ?? fallback;
  // Dikelompokkan per subfolder supaya folder yang ditambahkan tetap terlihat
  // sebagai folder.
  const groups = new Map<string, typeof mine>();
  for (const file of [...mine].sort((a, b) => a.name.localeCompare(b.name))) {
    const inner = file.folder.startsWith(`${folder}/`)
      ? file.folder.slice(folder.length + 1)
      : file.folder === folder
        ? ""
        : file.folder;
    groups.set(inner, [...(groups.get(inner) ?? []), file]);
  }
  const names = [...groups.keys()].sort((a, b) => a.localeCompare(b));

  const onDrop = async (event: DragEvent) => {
    event.preventDefault();
    setDropping(false);
    if (isLinkDrop(event.dataTransfer)) return;
    const paths = droppedPaths(event.dataTransfer);
    if (paths.length > 0)
      return add.mutate({ kind: "files", folder, owner, paths });
    if (event.dataTransfer.files.length === 0) {
      // Sebagian file manager tidak menyerahkan file ke WebView.
      toast.info(
        t("The dropped file could not be read. Pick it here instead."),
      );
      return add.mutate({ kind: "files", folder, owner });
    }
    for (const file of Array.from(event.dataTransfer.files)) {
      await importFile
        .mutateAsync({ file, folder, owner })
        .catch(() => undefined);
    }
  };

  return (
    <section
      className={cn("shelf", dropping && "on", className)}
      aria-label={t("Files")}
      onDragOver={(event) => {
        if (!isFileDrag(event.dataTransfer)) return;
        event.preventDefault();
        setDropping(true);
      }}
      onDragLeave={() => setDropping(false)}
      onDrop={onDrop}
    >
      <div className="row shelf-bar">
        <button
          type="button"
          className="btn sm"
          disabled={add.isPending}
          onClick={() => add.mutate({ kind: "files", folder, owner })}
        >
          <Plus />
          {t("Add files")}
        </button>
        <button
          type="button"
          className="btn sm"
          disabled={add.isPending}
          onClick={() => add.mutate({ kind: "folder", folder, owner })}
        >
          <FolderPlus />
          {t("Add folder")}
        </button>
        <button
          type="button"
          className="btn g sm sp"
          title={t("Open this folder in the file manager")}
          onClick={() =>
            void openWorkspaceFolder(folder).catch((error: Error) =>
              toast.error(error.message),
            )
          }
        >
          <FolderOpen />
          {t("Open folder")}
        </button>
      </div>
      {add.isPending ? <div className="note">{t("Copying…")}</div> : null}
      {mine.length === 0 && !add.isPending ? (
        <div className="note">
          {t("No files yet. Add files or a folder, or drop files here.")}
        </div>
      ) : null}
      {names.map((name) => (
        <div key={name || "."} className="shelf-group">
          {name ? (
            <div className="shelf-dir row">
              <Folder />
              <span className="trunc">{name}</span>
              <span className="dim">{groups.get(name)?.length}</span>
            </div>
          ) : null}
          {groups.get(name)?.map((file) => {
            const Icon = kindIcon[fileKind(file.name, file.mimeType)];
            const missing = file.availability === "missing";
            return (
              <div
                key={file.id}
                className={cn("lr ms shelf-file", name && "in")}
              >
                <button
                  type="button"
                  className="row tl grow"
                  title={missing ? t("Moved or deleted") : file.location}
                  disabled={missing}
                  onClick={() => openFile.mutate(file.id)}
                >
                  <Icon />
                  <span className={cn("trunc", missing && "mut")}>
                    {file.name}
                  </span>
                </button>
                <span className="dim">{formatSize(file.sizeBytes)}</span>
                {confirm === file.id ? (
                  <button
                    type="button"
                    className="btn sm"
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => {
                      setConfirm(null);
                      deleteFile.mutate(file.id);
                    }}
                    onBlur={() => setConfirm(null)}
                  >
                    {t("Delete?")}
                  </button>
                ) : (
                  <>
                    <button
                      type="button"
                      className="ib"
                      title={t("Open")}
                      aria-label={t("Open {0}", file.name)}
                      disabled={missing}
                      onClick={() => openFile.mutate(file.id)}
                    >
                      <ExternalLink />
                    </button>
                    <button
                      type="button"
                      className="ib"
                      title={t("Show in folder")}
                      aria-label={t("Show {0} in folder", file.name)}
                      disabled={missing}
                      onClick={() => revealFile.mutate(file.id)}
                    >
                      <FolderSearch />
                    </button>
                    <button
                      type="button"
                      className="ib"
                      title={t("Delete")}
                      aria-label={t("Delete {0}", file.name)}
                      onClick={() => setConfirm(file.id)}
                    >
                      <Trash2 />
                    </button>
                  </>
                )}
              </div>
            );
          })}
        </div>
      ))}
    </section>
  );
}

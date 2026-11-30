import {
  ArrowUpDown,
  Copy,
  ExternalLink,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Image as ImageIcon,
  LayoutGrid,
  List,
  Search,
  Sheet,
  Trash2,
  TriangleAlert,
  Upload,
  UploadCloud,
} from "lucide-react";
import { type DragEvent, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { Crumbs } from "@/renderer/components/app/topbar";
import {
  useAddFiles,
  useCreateFileFolder,
  useDeleteFileAsset,
  useFileAssets,
  useFileFolders,
  useFilePreview,
  useImportFile,
  useMoveFileAsset,
  useOpenFileAsset,
  useRevealFileAsset,
} from "@/renderer/hooks/use-files";
import { useNotes } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import {
  fileExtension,
  fileKind,
  formatRelative,
  formatSize,
} from "@/renderer/lib/format";
import { t } from "@/renderer/lib/i18n";
import { droppedPaths, isFileDrag, isLinkDrop } from "@/renderer/lib/ipc/files";
import { openWorkspaceFolder } from "@/renderer/lib/ipc/workspace";
import { cn } from "@/renderer/lib/utils";

const kindIcon = {
  text: FileText,
  sheet: Sheet,
  image: ImageIcon,
  pdf: FileText,
  other: FileText,
};

const folders = ["Files", "Projects", "Notes", "Exports"];
const TYPES = [
  { id: "doc", label: t("Documents"), icon: FileText, kinds: ["text", "pdf"] },
  { id: "image", label: t("Images"), icon: ImageIcon, kinds: ["image"] },
  { id: "sheet", label: "Spreadsheet", icon: Sheet, kinds: ["sheet"] },
];
type Sort = "recent" | "name" | "size";
const SORT_LABEL: Record<Sort, string> = {
  recent: t("Newest"),
  name: t("Name"),
  size: "Ukuran",
};
const SORT_NEXT: Record<Sort, Sort> = {
  recent: "name",
  name: "size",
  size: "recent",
};

export function FilesPage() {
  const files = useFileAssets();
  const notes = useNotes();
  const importFile = useImportFile();
  const add = useAddFiles();
  const diskFolders = useFileFolders();
  const createFolder = useCreateFileFolder();
  const deleteFile = useDeleteFileAsset();
  const moveFile = useMoveFileAsset();
  const projects = useProjects();
  const [newFolder, setNewFolder] = useState<string | null>(null);
  const [rename, setRename] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const openFile = useOpenFileAsset();
  const revealFile = useRevealFileAsset();
  const openFolder = (name: string) =>
    void openWorkspaceFolder(name).catch((error: Error) =>
      toast.error(error.message),
    );
  const copyPath = (path: string) =>
    void navigator.clipboard
      .writeText(path)
      .then(() => toast.success(t("Location copied")))
      .catch(() => toast.error(t("The location could not be copied.")));
  const navigate = useNavigate();
  const inputRef = useRef<HTMLInputElement>(null);

  const [term, setTerm] = useState("");
  const [folder, setFolder] = useState("all");
  const [type, setType] = useState<string | null>(null);
  const [sort, setSort] = useState<Sort>("recent");
  const [layout, setLayout] = useState<"list" | "grid">("list");
  const [picked, setPicked] = useState<number | null>(null);
  const [uploading, setUploading] = useState(false);
  const [dropping, setDropping] = useState(false);

  const all = files.data ?? [];
  const visible = useMemo(() => {
    const needle = term.trim().toLowerCase();
    const kinds = TYPES.find((item) => item.id === type)?.kinds;
    return (files.data ?? [])
      .filter((file) =>
        folder === "all"
          ? true
          : file.folder === folder || file.folder.startsWith(`${folder}/`),
      )
      .filter((file) =>
        kinds ? kinds.includes(fileKind(file.name, file.mimeType)) : true,
      )
      .filter((file) =>
        needle
          ? `${file.name} ${file.mimeType}`.toLowerCase().includes(needle)
          : true,
      )
      .sort((a, b) =>
        sort === "name"
          ? a.name.localeCompare(b.name)
          : sort === "size"
            ? b.sizeBytes - a.sizeBytes
            : b.updatedAt - a.updatedAt,
      );
  }, [files.data, term, folder, type, sort]);

  const current = visible.find((file) => file.id === picked) ?? visible[0];
  const preview = useFilePreview(current?.id ?? null);

  const onUpload = async (list: FileList | null) => {
    if (!list?.length) return;
    setUploading(true);
    try {
      for (const file of Array.from(list)) {
        await importFile
          .mutateAsync({ file, folder: folder === "all" ? "Files" : folder })
          .catch(() => undefined);
      }
    } finally {
      setUploading(false);
      if (inputRef.current) inputRef.current.value = "";
    }
  };
  const onDrop = (event: DragEvent) => {
    event.preventDefault();
    setDropping(false);
    if (isLinkDrop(event.dataTransfer)) return;
    const paths = droppedPaths(event.dataTransfer);
    if (paths.length > 0) add.mutate({ kind: "files", folder: target, paths });
    else if (event.dataTransfer.files.length > 0)
      void onUpload(event.dataTransfer.files);
    else {
      // Sebagian file manager tidak menyerahkan file ke WebView.
      toast.info(
        t("The dropped file could not be read. Pick it here instead."),
      );
      add.mutate({ kind: "files", folder: target });
    }
  };

  const totalBytes = all.reduce((sum, file) => sum + file.sizeBytes, 0);
  const usedIn = current
    ? (notes.data ?? [])
        .filter((note) =>
          note.body.toLowerCase().includes(current.name.toLowerCase()),
        )
        .slice(0, 4)
    : [];
  const folderNames = [
    ...new Set([
      ...folders,
      ...(diskFolders.data ?? []),
      ...all.map((file) => file.folder).filter(Boolean),
    ]),
  ].sort((x, y) => x.localeCompare(y));
  const target = folder === "all" ? "Files" : folder;
  const busy = uploading || add.isPending;
  // Project yang diarsipkan tidak punya halaman untuk dituju.
  const owner = (projects.data ?? []).find(
    (project) =>
      project.id === current?.projectId && project.status !== "archived",
  );

  return (
    <div className="files">
      <Crumbs
        items={["Library", "Files", ...(folder === "all" ? [] : [folder])]}
      />
      <div className="files-nav">
        <div className="eyebrow" style={{ padding: "0 8px 6px" }}>
          Folder
        </div>
        <button
          type="button"
          className={cn("ni", folder === "all" && "on")}
          onClick={() => setFolder("all")}
        >
          {folder === "all" ? <FolderOpen /> : <Folder />}
          <span className="grow">{t("All files")}</span>
          <span className="n">{all.length}</span>
        </button>
        {folderNames.map((name) => (
          <button
            key={name}
            type="button"
            className={cn("ni", folder === name && "on")}
            style={{ paddingLeft: 8 + 12 * (name.split("/").length - 1) }}
            title={name}
            onClick={() => setFolder(name)}
          >
            {folder === name ? <FolderOpen /> : <Folder />}
            <span className="grow trunc">{name.split("/").pop()}</span>
            <span className="n">
              {
                all.filter(
                  (file) =>
                    file.folder === name || file.folder.startsWith(`${name}/`),
                ).length
              }
            </span>
          </button>
        ))}
        {newFolder === null ? (
          <button
            type="button"
            className="ni dim"
            onClick={() => setNewFolder("")}
          >
            <FolderPlus />
            {t("New folder")}
          </button>
        ) : (
          <form
            className="files-newdir"
            onSubmit={(event) => {
              event.preventDefault();
              const name = newFolder.trim();
              if (!name) return setNewFolder(null);
              createFolder.mutate(`${target}/${name}`, {
                onSuccess: (created) => {
                  setNewFolder(null);
                  setFolder(created);
                },
              });
            }}
          >
            <input
              // biome-ignore lint/a11y/noAutofocus: kolom ini dibuka untuk langsung mengetik
              autoFocus
              value={newFolder}
              aria-label={t("Folder name")}
              placeholder={t("Folder name, then Enter")}
              onChange={(event) => setNewFolder(event.target.value)}
              onBlur={() => {
                if (!newFolder.trim()) setNewFolder(null);
              }}
              onKeyDown={(event) => {
                if (event.key === "Escape") setNewFolder(null);
              }}
            />
            <span className="note">{t("Inside {0}", target)}</span>
          </form>
        )}
        <div className="eyebrow" style={{ padding: "16px 8px 6px" }}>
          {t("Type")}
        </div>
        {TYPES.map((item) => (
          <button
            key={item.id}
            type="button"
            className={cn("ni", type === item.id && "on")}
            aria-pressed={type === item.id}
            onClick={() => setType(type === item.id ? null : item.id)}
          >
            <item.icon />
            {item.label}
          </button>
        ))}
        <div className="card" style={{ marginTop: 20, padding: 10 }}>
          <div className="row" style={{ fontSize: 11.5 }}>
            <span className="mut">Disk workspace</span>
            <b className="sp">{formatSize(totalBytes)}</b>
          </div>
          <div className="bar" style={{ marginTop: 6 }}>
            <i
              style={{
                width: `${Math.min(100, (totalBytes / (500 * 1024 * 1024)) * 100)}%`,
              }}
            />
          </div>
        </div>
      </div>

      {/* biome-ignore lint/a11y/noStaticElementInteractions: seluruh panel menerima file yang dijatuhkan */}
      <div
        className="col files-main"
        onDragOver={(event) => {
          if (!isFileDrag(event.dataTransfer)) return;
          event.preventDefault();
          setDropping(true);
        }}
        onDragLeave={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node))
            setDropping(false);
        }}
        onDrop={onDrop}
      >
        <div className="row">
          <label className="searchpill" style={{ width: 280 }}>
            <Search />
            <input
              className="inp grow"
              value={term}
              onChange={(event) => setTerm(event.target.value)}
              placeholder={t("Search file names")}
              aria-label={t("Search files")}
            />
          </label>
          <span className="sp row">
            <button
              type="button"
              className="btn sm"
              onClick={() => setSort(SORT_NEXT[sort])}
            >
              <ArrowUpDown />
              {SORT_LABEL[sort]}
            </button>
            <button
              type="button"
              className={cn("ib", layout === "grid" && "b")}
              aria-label={t("Card view")}
              aria-pressed={layout === "grid"}
              onClick={() => setLayout("grid")}
            >
              <LayoutGrid />
            </button>
            <button
              type="button"
              className={cn("ib", layout === "list" && "b")}
              aria-label={t("List view")}
              aria-pressed={layout === "list"}
              onClick={() => setLayout("list")}
            >
              <List />
            </button>
            <input
              ref={inputRef}
              type="file"
              multiple
              hidden
              onChange={(event) => onUpload(event.target.files)}
            />
            <button
              type="button"
              className="btn sm"
              title={t("Open this folder in the file manager")}
              onClick={() => openFolder(target)}
            >
              <FolderOpen />
              {t("Open folder")}
            </button>
            <button
              type="button"
              className="btn sm"
              disabled={busy}
              onClick={() => add.mutate({ kind: "folder", folder: target })}
            >
              <FolderPlus />
              {t("Add folder")}
            </button>
            <button
              type="button"
              className="btn p"
              disabled={busy}
              onClick={() => add.mutate({ kind: "files", folder: target })}
            >
              <Upload />
              {busy ? t("Copying…") : t("Add files")}
            </button>
          </span>
        </div>
        <button
          type="button"
          className={cn("card row dim files-drop", dropping && "on")}
          onClick={() => add.mutate({ kind: "files", folder: target })}
        >
          <UploadCloud />
          {t("Drop files here or click · goes to folder")} {target}
        </button>
        <div className="files-list">
          {files.isPending ? (
            <p className="mut pad">{t("Loading files…")}</p>
          ) : visible.length === 0 ? (
            <p className="mut pad">{t("No files match this filter.")}</p>
          ) : layout === "list" ? (
            <table className="db">
              <thead>
                <tr>
                  <th>{t("Name")}</th>
                  <th>{t("Type")}</th>
                  <th>{t("Size")}</th>
                  <th>{t("Modified")}</th>
                  <th>Folder</th>
                  <th aria-label={t("Actions")} />
                </tr>
              </thead>
              <tbody>
                {visible.map((file) => {
                  const Icon = kindIcon[fileKind(file.name, file.mimeType)];
                  return (
                    <tr
                      key={file.id}
                      className={cn(file.id === current?.id && "sel")}
                    >
                      <td>
                        <button
                          type="button"
                          className="row tl"
                          onClick={() => setPicked(file.id)}
                          onDoubleClick={() => openFile.mutate(file.id)}
                        >
                          <span className="pg-ic">
                            <Icon />
                          </span>
                          <b className="trunc" style={{ fontWeight: 600 }}>
                            {file.name}
                          </b>
                        </button>
                      </td>
                      <td className="mut">
                        {fileExtension(file.name).toUpperCase() || "—"}
                      </td>
                      <td className="mut">{formatSize(file.sizeBytes)}</td>
                      <td className="mut">{formatRelative(file.updatedAt)}</td>
                      <td className="mut trunc" title={file.folder}>
                        {file.folder || "Files"}
                      </td>
                      <td>
                        <span className="row files-acts">
                          <button
                            type="button"
                            className="ib"
                            title={t("Open")}
                            aria-label={t("Open {0}", file.name)}
                            disabled={file.availability === "missing"}
                            onClick={() => openFile.mutate(file.id)}
                          >
                            <ExternalLink />
                          </button>
                          <button
                            type="button"
                            className="ib"
                            title={t("Show in folder")}
                            aria-label={t("Show {0} in folder", file.name)}
                            disabled={file.availability === "missing"}
                            onClick={() => revealFile.mutate(file.id)}
                          >
                            <FolderSearch />
                          </button>
                        </span>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : (
            <div className="files-cards">
              {visible.map((file) => {
                const Icon = kindIcon[fileKind(file.name, file.mimeType)];
                return (
                  <button
                    key={file.id}
                    type="button"
                    className={cn(
                      "card pad col proj-card",
                      file.id === current?.id && "on",
                    )}
                    style={{ minHeight: 0 }}
                    onClick={() => setPicked(file.id)}
                    onDoubleClick={() => openFile.mutate(file.id)}
                  >
                    <span className="pg-ic lg">
                      <Icon />
                    </span>
                    <b className="trunc" style={{ fontWeight: 600 }}>
                      {file.name}
                    </b>
                    <span className="note">
                      {formatSize(file.sizeBytes)} ·{" "}
                      {formatRelative(file.updatedAt)}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <aside className="col files-side">
        {current ? (
          <>
            <div className="card files-preview">
              {preview.isPending ? (
                <span className="note">{t("Loading preview…")}</span>
              ) : preview.error ? (
                <span className="note">{preview.error.message}</span>
              ) : preview.data?.dataUrl ? (
                <img src={preview.data.dataUrl} alt={current.name} />
              ) : preview.data?.text ? (
                <pre>{preview.data.text}</pre>
              ) : (
                <span className="note">
                  {preview.data?.message || t("Preview not available.")}
                </span>
              )}
            </div>
            {rename === null ? (
              <h2 className="h2 wrap" style={{ marginTop: 12 }}>
                {current.name}
              </h2>
            ) : (
              <form
                className="files-newdir"
                style={{ marginTop: 12 }}
                onSubmit={(event) => {
                  event.preventDefault();
                  const name = rename.trim();
                  if (!name || name === current.name) return setRename(null);
                  moveFile.mutate(
                    { id: current.id, name, folder: current.folder },
                    { onSuccess: () => setRename(null) },
                  );
                }}
              >
                <input
                  // biome-ignore lint/a11y/noAutofocus: kolom ini dibuka untuk langsung mengetik
                  autoFocus
                  value={rename}
                  aria-label={t("File name")}
                  onChange={(event) => setRename(event.target.value)}
                  onBlur={() => setRename(null)}
                  onKeyDown={(event) => {
                    if (event.key === "Escape") setRename(null);
                  }}
                />
                <span className="note">
                  {t("Enter to save, Esc to cancel")}
                </span>
              </form>
            )}
            <p className="note">
              {fileExtension(current.name).toUpperCase() || "File"} ·{" "}
              {formatSize(current.sizeBytes)}
              {preview.data?.truncated ? t(" · preview truncated") : ""}
            </p>
            <div style={{ marginTop: 10 }}>
              <div className="prop">
                <span>Folder</span>
                <span>{current.folder || "Files"}</span>
              </div>
              <div className="prop">
                <span>{t("Imported")}</span>
                <span>{formatRelative(current.updatedAt)}</span>
              </div>
              {owner ? (
                <div className="prop">
                  <span>Project</span>
                  <button
                    type="button"
                    className="tl"
                    onClick={() => navigate(`/projects?project=${owner.id}`)}
                  >
                    {owner.name}
                  </button>
                </div>
              ) : null}
            </div>
            <div className="eyebrow" style={{ margin: "14px 0 6px" }}>
              {t("Location on this computer")}
            </div>
            {current.availability === "missing" ? (
              <div className="files-missing row">
                <TriangleAlert />
                {t("This file was moved or deleted outside Vestra.")}
              </div>
            ) : null}
            <div className="files-path row">
              <code className="grow">
                {current.location || current.relativePath}
              </code>
              <button
                type="button"
                className="ib"
                title={t("Copy location")}
                aria-label={t("Copy location")}
                onClick={() =>
                  copyPath(current.location || current.relativePath)
                }
              >
                <Copy />
              </button>
            </div>
            <div className="eyebrow" style={{ margin: "14px 0 6px" }}>
              {t("Used in")}
            </div>
            {usedIn.length === 0 ? (
              <div className="note">{t("Not mentioned on any page yet.")}</div>
            ) : null}
            {usedIn.map((note) => (
              <button
                key={note.id}
                type="button"
                className="lr act ms"
                onClick={() => navigate(`/notes?note=${note.id}`)}
              >
                <span className="pg-ic">
                  <FileText />
                </span>
                <span className="trunc">{note.title}</span>
              </button>
            ))}
            <div className="row files-open">
              <button
                type="button"
                className="btn p grow center"
                disabled={current.availability === "missing"}
                onClick={() => openFile.mutate(current.id)}
              >
                <ExternalLink />
                {t("Open file")}
              </button>
              <button
                type="button"
                className="btn grow center"
                disabled={current.availability === "missing"}
                onClick={() => revealFile.mutate(current.id)}
              >
                <FolderSearch />
                {t("Show in folder")}
              </button>
            </div>
            <div className="row files-open">
              <button
                type="button"
                className="btn sm grow center"
                disabled={current.availability === "missing"}
                onClick={() => setRename(current.name)}
              >
                {t("Rename")}
              </button>
              <button
                type="button"
                className="btn sm grow center"
                onClick={() => {
                  if (!confirmDelete) return setConfirmDelete(true);
                  setConfirmDelete(false);
                  deleteFile.mutate(current.id);
                }}
                onBlur={() => setConfirmDelete(false)}
              >
                <Trash2 />
                {confirmDelete ? t("Delete from disk?") : t("Delete")}
              </button>
            </div>
            <p className="note" style={{ marginTop: 6 }}>
              {t("Tip: double-click a file in the list to open it.")}
            </p>
          </>
        ) : (
          <p className="note">{t("Select a file to preview it.")}</p>
        )}
      </aside>
    </div>
  );
}

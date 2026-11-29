import {
  ArrowUpDown,
  Check,
  FileText,
  Folder,
  FolderOpen,
  Image as ImageIcon,
  LayoutGrid,
  List,
  Search,
  Sheet,
  Upload,
  UploadCloud,
} from "lucide-react";
import { type DragEvent, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Crumbs } from "@/renderer/components/app/topbar";
import {
  useFileAssets,
  useFilePreview,
  useImportFile,
  useOpenFileAsset,
} from "@/renderer/hooks/use-files";
import { useNotes } from "@/renderer/hooks/use-notes";
import {
  fileExtension,
  fileKind,
  formatRelative,
  formatSize,
} from "@/renderer/lib/format";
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
  { id: "doc", label: "Dokumen", icon: FileText, kinds: ["text", "pdf"] },
  { id: "image", label: "Gambar", icon: ImageIcon, kinds: ["image"] },
  { id: "sheet", label: "Spreadsheet", icon: Sheet, kinds: ["sheet"] },
];
type Sort = "recent" | "name" | "size";
const SORT_LABEL: Record<Sort, string> = {
  recent: "Terbaru",
  name: "Nama",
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
  const openFile = useOpenFileAsset();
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
      .filter((file) => (folder === "all" ? true : file.folder === folder))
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
        await importFile.mutateAsync({
          file,
          folder: folder === "all" ? "Files" : folder,
        });
      }
    } finally {
      setUploading(false);
      if (inputRef.current) inputRef.current.value = "";
    }
  };
  const onDrop = (event: DragEvent) => {
    event.preventDefault();
    setDropping(false);
    void onUpload(event.dataTransfer.files);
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
    ...folders,
    ...[...new Set(all.map((file) => file.folder))].filter(
      (name) => name && !folders.includes(name),
    ),
  ];
  const indexChip = (status: string) =>
    status === "indexed" || status === "ready"
      ? { label: "terindeks", tone: "g" }
      : { label: status || "tidak diindeks", tone: "" };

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
          Semua file<span className="n">{all.length}</span>
        </button>
        {folderNames.map((name) => (
          <button
            key={name}
            type="button"
            className={cn("ni", folder === name && "on")}
            onClick={() => setFolder(name)}
          >
            {folder === name ? <FolderOpen /> : <Folder />}
            {name}
            <span className="n">
              {all.filter((file) => file.folder === name).length}
            </span>
          </button>
        ))}
        <div className="eyebrow" style={{ padding: "16px 8px 6px" }}>
          Tipe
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

      <div className="col files-main">
        <div className="row">
          <label className="searchpill" style={{ width: 280 }}>
            <Search />
            <input
              className="inp grow"
              value={term}
              onChange={(event) => setTerm(event.target.value)}
              placeholder="Cari nama file"
              aria-label="Cari file"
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
              aria-label="Tampilan kartu"
              aria-pressed={layout === "grid"}
              onClick={() => setLayout("grid")}
            >
              <LayoutGrid />
            </button>
            <button
              type="button"
              className={cn("ib", layout === "list" && "b")}
              aria-label="Tampilan daftar"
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
              className="btn p"
              disabled={uploading}
              onClick={() => inputRef.current?.click()}
            >
              <Upload />
              {uploading ? "Mengimpor…" : "Impor"}
            </button>
          </span>
        </div>
        <button
          type="button"
          className={cn("card row dim files-drop", dropping && "on")}
          onClick={() => inputRef.current?.click()}
          onDragOver={(event) => {
            event.preventDefault();
            setDropping(true);
          }}
          onDragLeave={() => setDropping(false)}
          onDrop={onDrop}
        >
          <UploadCloud />
          Seret file ke sini atau klik · masuk ke folder{" "}
          {folder === "all" ? "Files" : folder}
        </button>
        <div className="files-list">
          {files.isPending ? (
            <p className="mut pad">Memuat file…</p>
          ) : visible.length === 0 ? (
            <p className="mut pad">Tidak ada file di filter ini.</p>
          ) : layout === "list" ? (
            <table className="db">
              <thead>
                <tr>
                  <th>Nama</th>
                  <th>Tipe</th>
                  <th>Ukuran</th>
                  <th>Diubah</th>
                  <th>Indeks</th>
                </tr>
              </thead>
              <tbody>
                {visible.map((file) => {
                  const Icon = kindIcon[fileKind(file.name, file.mimeType)];
                  const chip = indexChip(file.indexStatus);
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
                      <td>
                        <span className={cn("chip", chip.tone)}>
                          {chip.label}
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
                <span className="note">Memuat pratinjau…</span>
              ) : preview.error ? (
                <span className="note">{preview.error.message}</span>
              ) : preview.data?.text ? (
                <pre>{preview.data.text}</pre>
              ) : (
                <span className="note">
                  {preview.data?.message || "Pratinjau tidak tersedia."}
                </span>
              )}
            </div>
            <h2 className="h2 wrap" style={{ marginTop: 12 }}>
              {current.name}
            </h2>
            <p className="note">
              {fileExtension(current.name).toUpperCase() || "File"} ·{" "}
              {formatSize(current.sizeBytes)}
              {preview.data?.truncated ? " · pratinjau dipotong" : ""}
            </p>
            <div style={{ marginTop: 10 }}>
              <div className="prop">
                <span>Folder</span>
                <span>{current.folder || "Files"}</span>
              </div>
              <div className="prop">
                <span>Diimpor</span>
                <span>{formatRelative(current.updatedAt)}</span>
              </div>
              <div className="prop">
                <span>Indeks</span>
                {indexChip(current.indexStatus).tone === "g" ? (
                  <span className="okc row" style={{ gap: 5 }}>
                    <Check />
                    bisa dicari Assistant
                  </span>
                ) : (
                  <span className="mut">
                    {indexChip(current.indexStatus).label}
                  </span>
                )}
              </div>
            </div>
            <div className="eyebrow" style={{ margin: "14px 0 6px" }}>
              Dipakai di
            </div>
            {usedIn.length === 0 ? (
              <div className="note">Belum disebut di halaman mana pun.</div>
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
            <div className="row" style={{ marginTop: "auto" }}>
              <button
                type="button"
                className="btn grow center"
                onClick={() => openFile.mutate(current.id)}
              >
                Buka
              </button>
              <button
                type="button"
                className="btn grow center"
                onClick={() =>
                  navigate(
                    `/assistant?q=${encodeURIComponent(`Ringkas file ${current.name}`)}`,
                  )
                }
              >
                Tanya Assistant
              </button>
            </div>
          </>
        ) : (
          <p className="note">Pilih file untuk melihat pratinjau.</p>
        )}
      </aside>
    </div>
  );
}

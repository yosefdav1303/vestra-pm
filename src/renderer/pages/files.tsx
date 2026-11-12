import {
  Download,
  ExternalLink,
  Eye,
  FileText,
  FolderOpen,
  Image as ImageIcon,
  Loader2,
  Search,
  Sheet,
  Upload,
} from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/renderer/components/ui/dialog";
import { Input } from "@/renderer/components/ui/input";
import { Label } from "@/renderer/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import {
  useFileAssets,
  useFilePreview,
  useImportFile,
  useOpenFileAsset,
} from "@/renderer/hooks/use-files";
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

export function FilesPage() {
  const files = useFileAssets();
  const importFile = useImportFile();
  const openFile = useOpenFileAsset();
  const inputRef = useRef<HTMLInputElement>(null);

  const [term, setTerm] = useState("");
  const [folder, setFolder] = useState("all");
  const [uploadFolder, setUploadFolder] = useState("Files");
  const [previewId, setPreviewId] = useState<number | null>(null);
  const [uploading, setUploading] = useState(false);
  const preview = useFilePreview(previewId);

  const visible = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return (files.data ?? [])
      .filter((file) => (folder === "all" ? true : file.folder === folder))
      .filter((file) =>
        needle
          ? `${file.name} ${file.mimeType}`.toLowerCase().includes(needle)
          : true,
      )
      .sort((a, b) => b.updatedAt - a.updatedAt);
  }, [files.data, term, folder]);

  const onUpload = async (list: FileList | null) => {
    if (!list?.length) return;
    setUploading(true);
    try {
      for (const file of Array.from(list)) {
        await importFile.mutateAsync({ file, folder: uploadFolder });
      }
    } finally {
      setUploading(false);
      if (inputRef.current) inputRef.current.value = "";
    }
  };

  const totalBytes = (files.data ?? []).reduce(
    (sum, file) => sum + file.sizeBytes,
    0,
  );

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Asset library
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Files
          </h1>
          <p className="mt-1.5 text-[12px] text-muted-foreground">
            {files.data?.length ?? 0} file · {formatSize(totalBytes)} tersimpan
            lokal
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Select value={uploadFolder} onValueChange={setUploadFolder}>
            <SelectTrigger className="h-9 w-[130px] text-[11.5px]">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {folders.map((item) => (
                <SelectItem key={item} value={item}>
                  {item}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <input
            ref={inputRef}
            type="file"
            multiple
            className="hidden"
            onChange={(event) => onUpload(event.target.files)}
          />
          <Button
            size="sm"
            className="h-9 text-[11.5px]"
            disabled={uploading}
            onClick={() => inputRef.current?.click()}
          >
            {uploading ? (
              <Loader2 className="size-3.5 animate-spin" />
            ) : (
              <Upload className="size-3.5" />
            )}
            {uploading ? "Mengimpor…" : "Impor file"}
          </Button>
        </div>
      </header>

      <section className="flex flex-wrap items-center gap-2 rounded-xl border border-border/70 bg-card/40 p-3">
        <div className="relative min-w-[200px] flex-1">
          <Search className="absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            value={term}
            onChange={(event) => setTerm(event.target.value)}
            placeholder="Cari nama atau tipe file…"
            className="h-9 pl-8 text-[12px]"
          />
        </div>
        <div className="flex items-center gap-1.5">
          {["all", ...folders].map((item) => (
            <button
              key={item}
              type="button"
              onClick={() => setFolder(item)}
              className={cn(
                "rounded-full px-2.5 py-1 text-[10px] font-bold transition-colors",
                folder === item
                  ? "bg-foreground text-background"
                  : "bg-secondary text-muted-foreground hover:text-foreground",
              )}
            >
              {item === "all" ? "Semua" : item}
            </button>
          ))}
        </div>
      </section>

      {files.isPending ? (
        <p className="rounded-xl border border-dashed border-border/70 px-4 py-10 text-center text-[12px] text-muted-foreground">
          Memuat file…
        </p>
      ) : visible.length === 0 ? (
        <div className="rounded-xl border border-dashed border-border/70 px-4 py-14 text-center">
          <FolderOpen className="mx-auto size-6 text-muted-foreground" />
          <p className="mt-2 text-[13px] font-bold">
            Belum ada file di filter ini
          </p>
          <p className="mt-1 text-[11.5px] text-muted-foreground">
            Impor file (maks 50 MB per file) untuk menyimpannya di workspace
            lokal.
          </p>
        </div>
      ) : (
        <div className="grid gap-2.5 sm:grid-cols-2 xl:grid-cols-3">
          {visible.map((file) => {
            const kind = fileKind(file.name, file.mimeType);
            const Icon = kindIcon[kind];
            return (
              <article
                key={file.id}
                className="group flex flex-col rounded-xl border border-border/70 bg-card/40 p-3.5 transition-colors hover:border-border"
              >
                <div className="flex items-start gap-2.5">
                  <div className="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-muted-foreground">
                    <Icon className="size-4" />
                  </div>
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[12px] font-bold">
                      {file.name}
                    </p>
                    <p className="mt-0.5 text-[10px] text-muted-foreground">
                      {fileExtension(file.name).toUpperCase()} ·{" "}
                      {formatSize(file.sizeBytes)}
                    </p>
                  </div>
                </div>

                <div className="mt-2.5 flex items-center gap-1.5">
                  <Badge variant="outline" className="h-4.5 text-[9px]">
                    {file.folder}
                  </Badge>
                  <span className="truncate text-[9.5px] text-muted-foreground">
                    {file.relativePath}
                  </span>
                </div>

                <div className="mt-3 flex items-center gap-1.5 border-t border-border/50 pt-2.5">
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 flex-1 text-[10px]"
                    onClick={() => setPreviewId(file.id)}
                  >
                    <Eye className="size-3" /> Preview
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 text-[10px]"
                    onClick={() => openFile.mutate(file.id)}
                  >
                    <ExternalLink className="size-3" /> Buka
                  </Button>
                  <span className="ml-auto shrink-0 text-[9px] text-muted-foreground">
                    {formatRelative(file.updatedAt)}
                  </span>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <Dialog
        open={previewId !== null}
        onOpenChange={(open) => (open ? null : setPreviewId(null))}
      >
        <DialogContent className="sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle className="truncate">
              {preview.data?.name ?? "Preview"}
            </DialogTitle>
            <DialogDescription>
              {preview.data?.relativePath ??
                "Membaca file dari workspace lokal…"}
            </DialogDescription>
          </DialogHeader>

          {preview.isPending ? (
            <p className="py-10 text-center text-[12px] text-muted-foreground">
              Membaca isi file…
            </p>
          ) : preview.error ? (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-[12px] text-destructive">
              {preview.error.message}
            </p>
          ) : preview.data?.text ? (
            <pre className="max-h-[420px] overflow-auto whitespace-pre-wrap rounded-lg border border-border/60 bg-background/60 p-3 text-[11.5px] leading-6">
              {preview.data.text}
            </pre>
          ) : (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-8 text-center text-[12px] text-muted-foreground">
              {preview.data?.message ||
                "Preview teks tidak tersedia untuk file ini."}
            </p>
          )}

          {preview.data?.truncated ? (
            <p className="text-[10px] text-muted-foreground">
              Preview dipotong pada 256 KB pertama.
            </p>
          ) : null}

          <div className="flex justify-end gap-2">
            <Button
              variant="outline"
              onClick={() => previewId !== null && openFile.mutate(previewId)}
            >
              <Download className="size-3.5" /> Buka di aplikasi default
            </Button>
          </div>
        </DialogContent>
      </Dialog>

      <p className="text-[10px] text-muted-foreground">
        Isi file tidak diindeks; pencarian hanya mencocokkan nama dan tipe.
        Preview dibaca saat diminta.
      </p>
      <Label className="sr-only">Folder impor</Label>
    </div>
  );
}

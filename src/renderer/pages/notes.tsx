import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Archive,
  ChevronRight,
  CornerDownRight,
  FilePlus2,
  Filter,
  Loader2,
  Plus,
  Search,
  SquareCheckBig,
  Star,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { BlockEditor } from "@/renderer/components/app/block-editor";
import { Button } from "@/renderer/components/ui/button";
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
  useArchiveNote,
  useConvertNoteToTask,
  useCreateNote,
  useDeleteNote,
  useNotes,
  useSetNoteMeta,
  useUpdateNote,
} from "@/renderer/hooks/use-notes";
import { formatRelative } from "@/renderer/lib/format";
import type { Note } from "@/renderer/lib/ipc/schemas";
import {
  noteAncestors,
  noteDescendantIds,
  noteTree,
} from "@/renderer/lib/notes-tree";
import { findTemplate } from "@/renderer/lib/templates";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const folders = ["Work", "Personal", "Research", "Inbox"];

const AUTOSAVE_MS = 800;

function blankNote(parentId: number | null, folder = "Work"): Note {
  return {
    id: 0,
    title: "",
    folder,
    tags: "",
    body: "",
    updatedAt: 0,
    parentId,
    favorite: false,
    deletedAt: null,
  };
}

function formatClock(date: Date): string {
  return `${String(date.getHours()).padStart(2, "0")}.${String(
    date.getMinutes(),
  ).padStart(2, "0")}`;
}

export function NotesPage() {
  const notes = useNotes();
  const createNote = useCreateNote();
  const updateNote = useUpdateNote();
  const archiveNote = useArchiveNote();
  const deleteNote = useDeleteNote();
  const convert = useConvertNoteToTask();
  const setMeta = useSetNoteMeta();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const [params, setParams] = useSearchParams();

  const [term, setTerm] = useState("");
  const [folder, setFolder] = useState("all");
  const activeId = Number(params.get("note") ?? 0);
  const [draft, setDraft] = useState<Note | null>(null);
  const wantsNew = params.get("new") === "1";

  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const draftRef = useRef<Note | null>(null);
  const dirtyRef = useRef<number | null>(null);
  const versionRef = useRef(0);
  const previousOpenRef = useRef(0);
  const timerRef = useRef<number | undefined>(undefined);
  draftRef.current = draft;

  const visible = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return (notes.data ?? [])
      .filter((note) => note.folder !== "Archive")
      .filter((note) => (folder === "all" ? true : note.folder === folder))
      .filter((note) =>
        needle
          ? `${note.title} ${note.body} ${note.tags}`
              .toLowerCase()
              .includes(needle)
          : true,
      )
      .sort((a, b) => b.updatedAt - a.updatedAt);
  }, [notes.data, term, folder]);

  const active = useMemo(
    () => (notes.data ?? []).filter((note) => note.folder !== "Archive"),
    [notes.data],
  );
  // Tanpa filter, daftar tampil sebagai pohon halaman; dengan filter tampil
  // datar supaya hasil yang induknya tidak cocok tetap terlihat.
  const filtering = term.trim() !== "" || folder !== "all";
  const rows = useMemo(
    () =>
      filtering
        ? visible.map((note) => ({ note, depth: 0 }))
        : noteTree(active),
    [filtering, visible, active],
  );

  // `?new=1` dari sidebar, command palette, atau Templates membuka draft baru.
  useEffect(() => {
    if (!wantsNew) return;
    const parent = Number(params.get("parent") ?? 0) || null;
    const parentNote = active.find((note) => note.id === parent);
    const template = findTemplate(params.get("template") ?? "");
    const latest = draftRef.current;
    if (latest?.id && dirtyRef.current === latest.id) {
      window.clearTimeout(timerRef.current);
      void persistRef.current(latest, versionRef.current);
    }
    previousOpenRef.current = 0;
    setDraft({
      ...blankNote(
        parentNote ? parentNote.id : null,
        template?.folder ?? parentNote?.folder,
      ),
      title: template?.name ?? "",
      tags: template?.tags ?? "",
      body: template?.body ?? "",
    });
    setParams({}, { replace: true });
  }, [wantsNew, params, active, setParams]);

  useEffect(() => {
    setDraft((current) => {
      // Draft baru (id 0) tidak pernah ditimpa efek ini — navigasi React
      // Router dan refresh query bisa tiba dalam urutan apa pun, jadi pose
      // "sedang membuat" harus bertahan sampai disimpan atau diganti lewat
      // aksi eksplisit (klik note lain).
      if (current && current.id === 0) {
        // Draft baru tetap dilindungi saat tidak ada note dipilih, dan saat
        // efek berjalan sesaat dengan note lama yang masih aktif (navigasi
        // React Router selesai asinkron — refresh query bisa tiba di celah
        // itu). Navigasi nyata ke note lain tetap menggantikan draft.
        if (!activeId || activeId === previousOpenRef.current) return current;
      }
      if (!activeId) {
        // Seleksi dikosongkan: flush edit pending lalu tutup.
        if (current?.id && dirtyRef.current === current.id) {
          window.clearTimeout(timerRef.current);
          void persistRef.current(current, versionRef.current);
        }
        return null;
      }
      // Jangan timpa ketikan yang belum tersimpan saat daftar note me-refresh.
      if (dirtyRef.current === activeId) return current;
      // Pindah note lewat sidebar/palette tidak melewati `select`: simpan
      // dulu ketikan note sebelumnya sebelum draft diganti.
      if (current?.id && dirtyRef.current === current.id) {
        window.clearTimeout(timerRef.current);
        void persistRef.current(current, versionRef.current);
      }
      return (notes.data ?? []).find((note) => note.id === activeId) ?? null;
    });
  }, [activeId, notes.data]);

  const persist = useCallback(
    async (note: Note, version: number): Promise<boolean> => {
      if (!note.id) return true;
      setSaving(true);
      try {
        await updateNote.mutateAsync({
          id: note.id,
          input: {
            title: note.title.trim() || "Tanpa judul",
            folder: note.folder,
            tags: note.tags,
            body: note.body,
          },
        });
        // Hanya bersihkan dirty bila tidak ada ketikan baru selama save —
        // kalau user lanjut mengetik, versi sudah naik dan refresh daftar
        // tidak boleh menimpa ketikan itu.
        if (dirtyRef.current === note.id && versionRef.current === version) {
          dirtyRef.current = null;
        }
        setSavedAt(Date.now());
        return true;
      } catch {
        // Save gagal (mis. validasi server): draft tetap dirty dan tidak
        // di-retry otomatis — percobaan berikutnya terjadi saat user mengedit
        // lagi atau menekan Ctrl+S, bukan dalam loop tak berujung.
        return false;
      } finally {
        setSaving(false);
      }
    },
    [updateNote],
  );

  const scheduleAutosave = useCallback(
    (note: Note) => {
      window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => {
        const latest = draftRef.current;
        if (latest?.id === note.id) void persist(latest, versionRef.current);
      }, AUTOSAVE_MS);
    },
    [persist],
  );

  const edit = (next: Note) => {
    versionRef.current += 1;
    setDraft(next);
    if (next.id) {
      dirtyRef.current = next.id;
      scheduleAutosave(next);
    }
  };

  const persistRef = useRef(persist);
  persistRef.current = persist;
  useEffect(
    () => () => {
      window.clearTimeout(timerRef.current);
      const latest = draftRef.current;
      if (latest?.id && dirtyRef.current === latest.id) {
        void persistRef.current(latest, versionRef.current);
      }
    },
    [],
  );

  // Menutup jendela sebelum autosave berjalan: simpan dulu, baru tutup.
  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window))
      return;
    const appWindow = getCurrentWindow();
    const unlisten = appWindow
      .onCloseRequested(async (event) => {
        const latest = draftRef.current;
        if (!latest?.id || dirtyRef.current !== latest.id) return;
        event.preventDefault();
        window.clearTimeout(timerRef.current);
        const saved = await persistRef.current(latest, versionRef.current);
        if (
          !saved &&
          !window.confirm("Note gagal disimpan. Tutup tanpa menyimpan?")
        )
          return;
        await appWindow.destroy();
      })
      .catch(() => undefined);
    return () => {
      unlisten.then((stop) => stop?.()).catch(() => undefined);
    };
  }, []);

  // Ctrl/Cmd+S menyimpan seketika.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key === "s") {
        const latest = draftRef.current;
        if (latest?.id) {
          event.preventDefault();
          window.clearTimeout(timerRef.current);
          void persist(latest, versionRef.current);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [persist]);

  const flushDirty = () => {
    const latest = draftRef.current;
    if (latest?.id && dirtyRef.current === latest.id) {
      window.clearTimeout(timerRef.current);
      void persist(latest, versionRef.current);
    }
  };

  const select = (note: Note) => {
    flushDirty();
    // Draft baru yang belum disimpan digantikan oleh note yang dipilih.
    if (draftRef.current?.id === 0) setDraft(null);
    setParams({ note: String(note.id) });
  };

  const save = async () => {
    if (!draft) return;
    window.clearTimeout(timerRef.current);
    await persist(draft, versionRef.current);
  };

  const openLinkedNote = (title: string) => {
    const target = (notes.data ?? []).find(
      (note) => note.title.toLowerCase() === title.toLowerCase(),
    );
    if (target) select(target);
  };

  // Backlinks ala Notion: note lain yang me-[[link]] ke note aktif.
  const backlinks = useMemo(() => {
    if (!draft?.id || !draft.title.trim()) return [];
    const needle = `[[${draft.title.trim().toLowerCase()}]]`;
    return (notes.data ?? []).filter(
      (note) =>
        note.id !== draft.id && note.body.toLowerCase().includes(needle),
    );
  }, [draft?.id, draft?.title, notes.data]);

  const breadcrumb = useMemo(() => {
    if (!draft) return [];
    if (draft.id) return noteAncestors(active, draft.id);
    const parent = active.find((note) => note.id === draft.parentId);
    return parent ? [...noteAncestors(active, parent.id), parent] : [];
  }, [draft, active]);

  // Induk yang sah: bukan note ini sendiri dan bukan turunannya.
  const parentOptions = useMemo(() => {
    if (!draft) return [];
    const blocked = draft.id
      ? noteDescendantIds(active, draft.id)
      : new Set<number>();
    return noteTree(active).filter(
      ({ note }) => note.id !== draft.id && !blocked.has(note.id),
    );
  }, [draft, active]);

  const children = useMemo(
    () =>
      draft?.id ? active.filter((note) => note.parentId === draft.id) : [],
    [draft?.id, active],
  );

  const changeMeta = (parentId: number | null, favorite: boolean) => {
    if (!draft) return;
    // parentId/favorite disimpan terpisah dari isi, jadi autosave tidak
    // tersentuh dan ketikan yang belum tersimpan tetap aman di draft.
    setDraft({ ...draft, parentId, favorite });
    if (draft.id) setMeta.mutate({ id: draft.id, parentId, favorite });
  };

  const addNote = async () => {
    if (!draft) return;
    const body = draft.body.trim();
    // Judul tidak wajib: ambil baris pertama isi note bila kosong — backend
    // menolak judul kosong, dan pengguna tidak seharusnya menemui tombol mati.
    const title =
      draft.title.trim() ||
      body
        .split("\n")
        .map((line) => {
          // Strip prefix markdown berulang: `- [ ] teks` kehilangan dash lalu
          // checkbox dalam satu pass, sisanya teks bersih untuk judul.
          let cleaned = line;
          for (;;) {
            const next = cleaned.replace(/^(#{1,3}\s+|-\s+|\[[ xX]?\]\s+)/, "");
            if (next === cleaned) break;
            cleaned = next;
          }
          return cleaned.trim();
        })
        .find(Boolean) ||
      "Tanpa judul";
    const created = await createNote.mutateAsync({
      title,
      folder: draft.folder,
      tags: draft.tags,
      body: body || title,
      parentId: draft.parentId,
    });
    setDraft(created);
    setParams({ note: String(created.id) });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Knowledge base
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Notes
          </h1>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={() => openQuickAdd("note")}
          >
            <Plus className="size-3.5" /> Quick add
          </Button>
          <Button
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={() => {
              flushDirty();
              previousOpenRef.current = activeId;
              setParams({});
              setDraft(blankNote(null));
            }}
          >
            <FilePlus2 className="size-3.5" /> Note baru
          </Button>
        </div>
      </header>

      <div className="grid min-h-0 flex-1 grid-cols-1 overflow-hidden rounded-xl border border-border/70 lg:grid-cols-[250px_minmax(0,1fr)]">
        <aside className="flex min-h-[240px] flex-col border-b border-border/60 lg:border-b-0 lg:border-r">
          <div className="border-b border-border/60 p-2.5">
            <div className="relative">
              <Search className="absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
              <Input
                value={term}
                onChange={(event) => setTerm(event.target.value)}
                placeholder="Cari note…"
                className="h-8 pl-8 text-[11.5px]"
              />
            </div>
            <div className="mt-2 flex items-center gap-1 overflow-x-auto pb-0.5 no-scrollbar">
              <Filter className="size-3 shrink-0 text-muted-foreground" />
              {["all", ...folders].map((item) => (
                <button
                  key={item}
                  type="button"
                  onClick={() => setFolder(item)}
                  className={cn(
                    "shrink-0 rounded-full px-2 py-0.5 text-[9.5px] font-bold transition-colors",
                    folder === item
                      ? "bg-foreground text-background"
                      : "bg-secondary text-muted-foreground hover:text-foreground",
                  )}
                >
                  {item === "all" ? "Semua" : item}
                </button>
              ))}
            </div>
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
            {notes.isPending ? (
              <p className="px-3 py-6 text-center text-[11.5px] text-muted-foreground">
                Memuat note…
              </p>
            ) : rows.length === 0 ? (
              <p className="px-3 py-6 text-center text-[11.5px] text-muted-foreground">
                Tidak ada note di filter ini.
              </p>
            ) : (
              <div className="space-y-0.5">
                {rows.map(({ note, depth }) => (
                  <button
                    key={note.id}
                    type="button"
                    onClick={() => select(note)}
                    style={{ paddingLeft: 10 + Math.min(depth, 6) * 14 }}
                    className={cn(
                      "w-full rounded-lg py-2 pr-2.5 text-left transition-colors",
                      note.id === activeId
                        ? "bg-secondary"
                        : "hover:bg-secondary/50",
                    )}
                  >
                    <div className="flex items-center gap-1 text-[11.5px] font-bold">
                      {depth > 0 ? (
                        <CornerDownRight className="size-3 shrink-0 text-muted-foreground/70" />
                      ) : null}
                      <span className="truncate">{note.title}</span>
                      {note.favorite ? (
                        <Star className="size-3 shrink-0 fill-amber-400 text-amber-400" />
                      ) : null}
                    </div>
                    <div className="mt-0.5 truncate text-[9.5px] text-muted-foreground">
                      {note.folder || "Inbox"} ·{" "}
                      {formatRelative(note.updatedAt)}
                    </div>
                  </button>
                ))}
              </div>
            )}
          </div>
        </aside>

        <section className="flex min-h-0 flex-col gap-2.5 overflow-hidden p-3.5">
          {!draft ? (
            <div className="grid min-h-[320px] flex-1 place-items-center px-6 text-center">
              <div>
                <p className="font-display text-[18px] font-extrabold">
                  Pilih satu note
                </p>
                <p className="mt-1.5 max-w-sm text-[12px] leading-6 text-muted-foreground">
                  Semua note tersimpan di SQLite lokal. Pilih dari daftar, atau
                  buat note baru untuk mulai menulis.
                </p>
              </div>
            </div>
          ) : (
            <>
              {breadcrumb.length > 0 ? (
                <div className="flex flex-wrap items-center gap-1 text-[10.5px] text-muted-foreground">
                  {breadcrumb.map((note) => (
                    <span key={note.id} className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => select(note)}
                        className="max-w-[160px] truncate font-semibold hover:text-foreground"
                      >
                        {note.title}
                      </button>
                      <ChevronRight className="size-3" />
                    </span>
                  ))}
                  <span className="truncate font-semibold text-foreground">
                    {draft.title.trim() || "Tanpa judul"}
                  </span>
                </div>
              ) : null}
              <div className="flex flex-wrap items-center gap-2">
                <span className="rounded-full bg-secondary px-2 py-0.5 text-[10px] font-bold text-muted-foreground">
                  {draft.folder || "Inbox"}
                </span>
                <span className="text-[10px] text-muted-foreground">
                  {draft.id ? `#${draft.id}` : "baru"}
                </span>
                {draft.updatedAt ? (
                  <span className="text-[10px] text-muted-foreground">
                    · Diperbarui {formatRelative(draft.updatedAt)}
                  </span>
                ) : null}
                <div className="ml-auto flex items-center gap-1.5">
                  {draft.id ? (
                    <>
                      <Button
                        variant="outline"
                        size="icon"
                        className="size-7"
                        aria-label={
                          draft.favorite
                            ? "Hapus dari favorit"
                            : "Tambah ke favorit"
                        }
                        aria-pressed={draft.favorite}
                        onClick={() =>
                          changeMeta(draft.parentId, !draft.favorite)
                        }
                      >
                        <Star
                          className={cn(
                            "size-3",
                            draft.favorite && "fill-amber-400 text-amber-400",
                          )}
                        />
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-7 text-[10px]"
                        onClick={() => {
                          flushDirty();
                          previousOpenRef.current = activeId;
                          setParams({});
                          setDraft(blankNote(draft.id, draft.folder));
                        }}
                      >
                        <Plus className="size-3" /> Sub-halaman
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-7 text-[10px]"
                        disabled={convert.isPending}
                        onClick={() => convert.mutate(draft.id)}
                      >
                        <SquareCheckBig className="size-3" /> Jadi task
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-7 text-[10px]"
                        onClick={async () => {
                          // Simpan ketikan terakhir sebelum diarsipkan.
                          const pending = dirtyRef.current === draft.id;
                          window.clearTimeout(timerRef.current);
                          if (
                            pending &&
                            !(await persist(draft, versionRef.current))
                          ) {
                            toast.error(
                              "Note gagal disimpan, belum diarsipkan",
                            );
                            return;
                          }
                          archiveNote.mutate(draft.id);
                        }}
                      >
                        <Archive className="size-3" /> Arsip
                      </Button>
                      <Button
                        variant="outline"
                        size="icon"
                        className="size-7"
                        aria-label="Hapus note"
                        onClick={async () => {
                          // Simpan ketikan terakhir dulu supaya versi di
                          // Sampah adalah yang terbaru.
                          const pending = dirtyRef.current === draft.id;
                          window.clearTimeout(timerRef.current);
                          if (
                            pending &&
                            !(await persist(draft, versionRef.current))
                          ) {
                            toast.error("Note gagal disimpan, belum dihapus");
                            return;
                          }
                          setParams({});
                          setDraft(null);
                          deleteNote.mutate(draft.id);
                        }}
                      >
                        <Trash2 className="size-3" />
                      </Button>
                    </>
                  ) : null}
                </div>
              </div>

              <Input
                value={draft.title}
                onChange={(event) =>
                  edit({ ...draft, title: event.target.value })
                }
                placeholder="Judul note"
                className="h-auto border-0 bg-transparent px-0 font-display text-[22px] font-extrabold shadow-none focus-visible:ring-0"
              />

              <div className="grid gap-2.5 sm:grid-cols-3">
                <div className="grid gap-1">
                  <Label
                    htmlFor="note-folder"
                    className="text-[9.5px] uppercase tracking-[0.1em]"
                  >
                    Folder
                  </Label>
                  <Select
                    value={draft.folder || "Inbox"}
                    onValueChange={(value) => edit({ ...draft, folder: value })}
                  >
                    <SelectTrigger
                      id="note-folder"
                      className="h-8 text-[11.5px]"
                    >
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
                </div>
                <div className="grid gap-1">
                  <Label
                    htmlFor="note-tags"
                    className="text-[9.5px] uppercase tracking-[0.1em]"
                  >
                    Tags
                  </Label>
                  <Input
                    id="note-tags"
                    value={draft.tags}
                    onChange={(event) =>
                      edit({ ...draft, tags: event.target.value })
                    }
                    placeholder="pricing, strategy"
                    className="h-8 text-[11.5px]"
                  />
                </div>
                <div className="grid gap-1">
                  <Label
                    htmlFor="note-parent"
                    className="text-[9.5px] uppercase tracking-[0.1em]"
                  >
                    Di dalam
                  </Label>
                  <Select
                    value={
                      draft.parentId !== null &&
                      parentOptions.some(
                        ({ note }) => note.id === draft.parentId,
                      )
                        ? String(draft.parentId)
                        : "none"
                    }
                    onValueChange={(value) =>
                      changeMeta(
                        value === "none" ? null : Number(value),
                        draft.favorite,
                      )
                    }
                  >
                    <SelectTrigger
                      id="note-parent"
                      className="h-8 text-[11.5px]"
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="none">Tingkat teratas</SelectItem>
                      {parentOptions.map(({ note, depth }) => (
                        <SelectItem key={note.id} value={String(note.id)}>
                          {`${"— ".repeat(Math.min(depth, 4))}${note.title}`}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
              </div>

              <div className="min-h-0 flex-1 overflow-y-auto rounded-[9px] border border-border/70 bg-background/60">
                <BlockEditor
                  key={draft.id}
                  value={draft.body}
                  onChange={(body) => edit({ ...draft, body })}
                  placeholder="Tulis konteks, keputusan, atau observasi…"
                  className="min-h-[260px] border-0"
                  onOpenLink={openLinkedNote}
                />
              </div>

              {children.length > 0 ? (
                <div className="rounded-[9px] border border-border/70 bg-background/60 px-3 py-2">
                  <p className="text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                    Sub-halaman
                  </p>
                  <div className="mt-1.5 flex flex-wrap gap-1.5">
                    {children.map((note) => (
                      <button
                        key={note.id}
                        type="button"
                        onClick={() => select(note)}
                        className="rounded-md border border-border bg-secondary/50 px-2 py-1 text-[11px] font-medium hover:bg-secondary"
                      >
                        {note.title}
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}

              {backlinks.length > 0 ? (
                <div className="rounded-[9px] border border-border/70 bg-background/60 px-3 py-2">
                  <p className="text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                    Backlinks — direferensikan oleh
                  </p>
                  <div className="mt-1.5 flex flex-wrap gap-1.5">
                    {backlinks.map((note) => (
                      <button
                        key={note.id}
                        type="button"
                        onClick={() => select(note)}
                        className="rounded-md border border-border bg-secondary/50 px-2 py-1 text-[11px] font-medium hover:bg-secondary"
                      >
                        {note.title}
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}

              <div className="flex items-center justify-between gap-3">
                {draft.id ? (
                  <span className="flex items-center gap-1.5 text-[10.5px] font-semibold text-muted-foreground">
                    <span
                      className={cn(
                        "size-1.5 rounded-full",
                        saving ? "bg-amber-400" : "bg-emerald-400",
                      )}
                    />
                    {saving
                      ? "menyimpan…"
                      : savedAt
                        ? `tersimpan ${formatClock(new Date(savedAt))}`
                        : "otomatis tersimpan"}
                    <span className="text-muted-foreground/60">
                      autosave {AUTOSAVE_MS}ms
                    </span>
                  </span>
                ) : (
                  <span className="text-[10.5px] text-muted-foreground">
                    Note baru disimpan saat kamu menekan buat note.
                  </span>
                )}
                {draft.id ? (
                  <div className="flex items-center gap-1.5">
                    <kbd className="rounded border border-border bg-secondary px-1.5 py-0.5 text-[9px] font-bold text-muted-foreground">
                      Ctrl S
                    </kbd>
                    <Button
                      size="sm"
                      className="h-7 text-[10.5px]"
                      disabled={saving}
                      onClick={save}
                    >
                      {saving ? (
                        <Loader2 className="size-3 animate-spin" />
                      ) : null}
                      Simpan
                    </Button>
                  </div>
                ) : (
                  <Button
                    size="sm"
                    className="h-8 text-[10.5px]"
                    disabled={
                      createNote.isPending ||
                      (!draft.title.trim() && !draft.body.trim())
                    }
                    onClick={addNote}
                  >
                    {createNote.isPending ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <Plus className="size-3" />
                    )}
                    Buat note
                  </Button>
                )}
              </div>
            </>
          )}
        </section>
      </div>
    </div>
  );
}

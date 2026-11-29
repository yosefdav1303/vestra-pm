import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Archive,
  Clock,
  CornerDownRight,
  FilePlus2,
  FileText,
  Folder,
  Hash,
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
import { Crumbs, TopActions } from "@/renderer/components/app/topbar";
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

/** Cadangan ketikan yang gagal tersimpan; kunci "0" untuk draft baru. */
const UNSAVED_KEY = "vestra.notes.unsaved";
type Unsaved = {
  title: string;
  body: string;
  tags: string;
  folder: string;
  at: number;
};

function readUnsaved(): Record<string, Unsaved> {
  try {
    const value = JSON.parse(localStorage.getItem(UNSAVED_KEY) ?? "{}");
    return value && typeof value === "object" ? value : {};
  } catch {
    return {};
  }
}

function stashUnsaved(note: Note) {
  try {
    const all = readUnsaved();
    all[String(note.id)] = {
      title: note.title,
      body: note.body,
      tags: note.tags,
      folder: note.folder,
      at: Date.now(),
    };
    localStorage.setItem(UNSAVED_KEY, JSON.stringify(all));
  } catch {
    // Penyimpanan lokal penuh: tidak ada tempat lain untuk cadangan.
  }
}

function clearUnsaved(id: number) {
  try {
    const all = readUnsaved();
    if (!(String(id) in all)) return;
    delete all[String(id)];
    localStorage.setItem(UNSAVED_KEY, JSON.stringify(all));
  } catch {
    // Diabaikan: cadangan lama hanya akan ditawarkan lagi.
  }
}

const hasContent = (note: Note) =>
  Boolean(note.title.trim() || note.body.trim());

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
  const [tagDraft, setTagDraft] = useState("");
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
  const [, setStashTick] = useState(0);
  const [draftSeq, setDraftSeq] = useState(0);
  const createdDrafts = useRef(new WeakSet<Note>());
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
      leaveSaveRef.current(latest, versionRef.current);
    }
    if (latest) leaveNewRef.current(latest);
    previousOpenRef.current = 0;
    setDraftSeq((value) => value + 1);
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
        // Draft baru yang berisi tidak dibuang: simpan jadi note dulu.
        leaveNewRef.current(current);
      }
      if (!activeId) {
        // Seleksi dikosongkan: flush edit pending lalu tutup.
        if (current?.id && dirtyRef.current === current.id) {
          window.clearTimeout(timerRef.current);
          leaveSaveRef.current(current, versionRef.current);
        }
        return null;
      }
      // Jangan timpa ketikan yang belum tersimpan saat daftar note me-refresh.
      if (dirtyRef.current === activeId && current?.id === activeId)
        return current;
      // Pindah note lewat sidebar/palette tidak melewati `select`: simpan
      // dulu ketikan note sebelumnya sebelum draft diganti.
      if (current?.id && dirtyRef.current === current.id) {
        window.clearTimeout(timerRef.current);
        leaveSaveRef.current(current, versionRef.current);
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
        clearUnsaved(note.id);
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

  // Meninggalkan note: kalau save gagal, ketikan dicadangkan agar bisa
  // dipulihkan, bukan hilang bersama draft yang diganti.
  const leaveSave = (note: Note, version: number) => {
    void persistRef.current(note, version).then((saved) => {
      if (saved) return;
      stashUnsaved(note);
      // Note sudah ditinggalkan: tanda dirty-nya tidak boleh menahan draft
      // note lain saat note ini dibuka lagi.
      if (dirtyRef.current === note.id && draftRef.current?.id !== note.id)
        dirtyRef.current = null;
      toast.error(
        `"${note.title.trim() || "Tanpa judul"}" gagal disimpan. Ketikan terakhir dicadangkan dan bisa dipulihkan saat note dibuka lagi.`,
      );
    });
  };
  const leaveSaveRef = useRef(leaveSave);
  leaveSaveRef.current = leaveSave;

  const createDraft = async (note: Note): Promise<Note | null> => {
    if (createdDrafts.current.has(note)) return null;
    createdDrafts.current.add(note);
    const body = note.body.trim();
    // Judul tidak wajib: ambil baris pertama isi note bila kosong — backend
    // menolak judul kosong, dan pengguna tidak seharusnya menemui tombol mati.
    const title =
      note.title.trim() ||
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
    try {
      const created = await createNote.mutateAsync({
        title,
        folder: note.folder,
        tags: note.tags,
        body: body || title,
        parentId: note.parentId,
      });
      clearUnsaved(0);
      return created;
    } catch {
      createdDrafts.current.delete(note);
      stashUnsaved(note);
      toast.error(
        "Note baru gagal disimpan. Isinya dicadangkan dan bisa dipulihkan dari halaman baru.",
      );
      return null;
    }
  };
  const createDraftRef = useRef(createDraft);
  createDraftRef.current = createDraft;

  // Draft baru yang ditinggalkan tetap disimpan, seperti Notepad yang tidak
  // membuang ketikan.
  const leaveNew = (note: Note) => {
    if (note.id !== 0 || !hasContent(note)) return;
    void createDraftRef.current(note).then((created) => {
      if (created) toast.success(`Draft disimpan sebagai "${created.title}"`);
    });
  };
  const leaveNewRef = useRef(leaveNew);
  leaveNewRef.current = leaveNew;

  useEffect(
    () => () => {
      window.clearTimeout(timerRef.current);
      const latest = draftRef.current;
      if (latest?.id && dirtyRef.current === latest.id) {
        leaveSaveRef.current(latest, versionRef.current);
      }
      if (latest) leaveNewRef.current(latest);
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
        if (!latest) return;
        const isNew = latest.id === 0 && hasContent(latest);
        if (!isNew && (!latest.id || dirtyRef.current !== latest.id)) return;
        event.preventDefault();
        window.clearTimeout(timerRef.current);
        const saved = isNew
          ? (await createDraftRef.current(latest)) !== null
          : await persistRef.current(latest, versionRef.current);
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
        } else if (latest && hasContent(latest)) {
          event.preventDefault();
          void addNoteRef.current();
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
      leaveSave(latest, versionRef.current);
    }
    if (latest) leaveNew(latest);
  };

  const select = (note: Note) => {
    flushDirty();
    // Draft baru sudah disimpan oleh flushDirty bila berisi; lepas dari layar.
    if (draftRef.current?.id === 0) setDraft(null);
    setParams({ note: String(note.id) });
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
    const created = await createDraft(draft);
    if (!created) return;
    setDraft(created);
    setParams({ note: String(created.id) });
  };
  const addNoteRef = useRef(addNote);
  addNoteRef.current = addNote;

  const headings = useMemo(
    () =>
      (draft?.body ?? "")
        .split("\n")
        .map((line, index) => ({ line, index }))
        .filter(({ line }) => /^#{1,3}\s+\S/.test(line))
        .map(({ line, index }) => ({
          index,
          level: line.match(/^#+/)?.[0].length ?? 1,
          text: line.replace(/^#+\s+/, ""),
        })),
    [draft?.body],
  );
  const todos = useMemo(() => {
    const lines = (draft?.body ?? "").split("\n");
    const total = lines.filter((line) => /^(-\s+)?\[[ xX]?\]\s/.test(line));
    const done = total.filter((line) => /^(-\s+)?\[[xX]\]\s/.test(line));
    return { total: total.length, done: done.length };
  }, [draft?.body]);
  const todoPercent = todos.total
    ? Math.round((todos.done / todos.total) * 100)
    : 0;

  const newPage = (parentId: number | null, folderName?: string) => {
    flushDirty();
    previousOpenRef.current = activeId;
    setParams({});
    setDraftSeq((value) => value + 1);
    setDraft(blankNote(parentId, folderName));
  };

  const archiveCurrent = async () => {
    if (!draft) return;
    // Simpan ketikan terakhir sebelum diarsipkan.
    const pending = dirtyRef.current === draft.id;
    window.clearTimeout(timerRef.current);
    if (pending && !(await persist(draft, versionRef.current))) {
      toast.error("Note gagal disimpan, belum diarsipkan");
      return;
    }
    archiveNote.mutate(draft.id);
  };

  const trashCurrent = async () => {
    if (!draft) return;
    // Simpan ketikan terakhir dulu supaya versi di Sampah adalah yang terbaru.
    const pending = dirtyRef.current === draft.id;
    window.clearTimeout(timerRef.current);
    if (pending && !(await persist(draft, versionRef.current))) {
      toast.error("Note gagal disimpan, belum dihapus");
      return;
    }
    setParams({});
    setDraft(null);
    deleteNote.mutate(draft.id);
  };

  if (!draft) {
    return (
      <div className="col" style={{ height: "100%" }}>
        <Crumbs items={["Halaman"]} />
        <TopActions>
          <button
            type="button"
            className="btn sm"
            onClick={() => openQuickAdd("note")}
          >
            <Plus />
            Quick add
          </button>
          <button
            type="button"
            className="btn p sm"
            onClick={() => newPage(null)}
          >
            <FilePlus2 />
            Halaman baru
          </button>
        </TopActions>
        <div style={{ padding: "18px 24px 0" }}>
          <div className="row">
            <h1 className="h1" style={{ fontSize: 22 }}>
              Halaman
            </h1>
            <span className="mut">{active.length} halaman</span>
          </div>
          <div className="row" style={{ marginTop: 12 }}>
            <label className="search grow" style={{ maxWidth: 360 }}>
              <Search />
              <input
                className="inp grow"
                value={term}
                onChange={(event) => setTerm(event.target.value)}
                placeholder="Cari note…"
                aria-label="Cari note"
              />
            </label>
            {["all", ...folders].map((item) => (
              <button
                key={item}
                type="button"
                className={cn("chip", folder === item && "on")}
                aria-pressed={folder === item}
                onClick={() => setFolder(item)}
              >
                {item === "all" ? "Semua" : item}
              </button>
            ))}
          </div>
        </div>
        <div className="db-wrap" style={{ paddingTop: 10 }}>
          {notes.isPending ? (
            <p className="mut pad">Memuat note…</p>
          ) : rows.length === 0 ? (
            <p className="mut pad">Tidak ada note di filter ini.</p>
          ) : (
            rows.map(({ note, depth }) => (
              <button
                key={note.id}
                type="button"
                className="lr act"
                style={{ paddingLeft: 10 + Math.min(depth, 6) * 18 }}
                onClick={() => select(note)}
              >
                <span className="pg-ic">
                  <FileText />
                </span>
                <span className="trunc" style={{ fontWeight: 600 }}>
                  {note.title}
                </span>
                {note.favorite ? <Star className="amber" /> : null}
                <span className="grow trunc dim">
                  {note.body.split("\n").find((line) => line.trim()) ?? ""}
                </span>
                <span className="chip sq">{note.folder || "Inbox"}</span>
                <span className="note">{formatRelative(note.updatedAt)}</span>
              </button>
            ))
          )}
        </div>
      </div>
    );
  }

  const tags = draft.tags
    .split(",")
    .map((tag) => tag.trim())
    .filter(Boolean);
  const addTag = () => {
    const value = tagDraft.trim().replace(/,/g, "");
    setTagDraft("");
    if (!value || tags.includes(value)) return;
    edit({ ...draft, tags: [...tags, value].join(", ") });
  };
  const unsaved = readUnsaved()[String(draft.id)];
  const recoverable =
    unsaved && (unsaved.body !== draft.body || unsaved.title !== draft.title)
      ? unsaved
      : null;
  const status = !draft.id
    ? "Belum disimpan"
    : saving
      ? "Menyimpan…"
      : savedAt
        ? `Tersimpan ${formatClock(new Date(savedAt))}`
        : "Tersimpan otomatis";

  return (
    <div className="notes">
      <Crumbs
        items={[
          ...breadcrumb.map((note) => ({
            label: note.title,
            onClick: () => select(note),
          })),
          draft.title.trim() || "Tanpa judul",
        ]}
      />
      <TopActions>
        <span className="note">{status}</span>
        {draft.id ? (
          <>
            <button
              type="button"
              className="ib"
              aria-label={
                draft.favorite ? "Hapus dari favorit" : "Tambah ke favorit"
              }
              title={draft.favorite ? "Hapus dari favorit" : "Favorit"}
              aria-pressed={draft.favorite}
              onClick={() => changeMeta(draft.parentId, !draft.favorite)}
            >
              <Star className={cn(draft.favorite && "amber fill")} />
            </button>
            <button
              type="button"
              className="ib"
              aria-label="Sub-halaman"
              title="Sub-halaman baru"
              onClick={() => newPage(draft.id, draft.folder)}
            >
              <FilePlus2 />
            </button>
            <button
              type="button"
              className="ib"
              aria-label="Jadi task"
              title="Jadikan task"
              disabled={convert.isPending}
              onClick={() => convert.mutate(draft.id)}
            >
              <SquareCheckBig />
            </button>
            <button
              type="button"
              className="ib"
              aria-label="Arsip"
              title="Arsipkan"
              onClick={archiveCurrent}
            >
              <Archive />
            </button>
            <button
              type="button"
              className="ib"
              aria-label="Hapus note"
              title="Pindahkan ke Sampah"
              onClick={trashCurrent}
            >
              <Trash2 />
            </button>
          </>
        ) : (
          <button
            type="button"
            className="btn p sm"
            disabled={
              createNote.isPending ||
              (!draft.title.trim() && !draft.body.trim())
            }
            onClick={addNote}
          >
            {createNote.isPending ? <Loader2 className="spin" /> : <Plus />}
            Buat note
          </button>
        )}
      </TopActions>

      <div className="notes-main">
        <div className="doc">
          {recoverable ? (
            <div className="card row note-recover" role="alert">
              <span className="grow">
                Ada ketikan yang gagal tersimpan pada{" "}
                {formatClock(new Date(recoverable.at))}.
              </span>
              <button
                type="button"
                className="btn sm p"
                onClick={() => {
                  edit({
                    ...draft,
                    title: recoverable.title,
                    body: recoverable.body,
                    tags: recoverable.tags,
                    folder: recoverable.folder,
                  });
                  clearUnsaved(draft.id);
                  setStashTick((value) => value + 1);
                }}
              >
                Pulihkan
              </button>
              <button
                type="button"
                className="btn sm g"
                onClick={() => {
                  clearUnsaved(draft.id);
                  setStashTick((value) => value + 1);
                }}
              >
                Buang
              </button>
            </div>
          ) : null}
          <div className="pg-ic xl">
            <FileText />
          </div>
          <input
            className="doc-title"
            value={draft.title}
            onChange={(event) => edit({ ...draft, title: event.target.value })}
            placeholder="Judul note"
            aria-label="Judul note"
          />
          <div style={{ margin: "14px 0 6px" }}>
            <div className="prop">
              <span>
                <Folder />
                Folder
              </span>
              <span>
                <span className="chip sq sel-wrap">
                  <select
                    aria-label="Folder"
                    value={draft.folder || "Inbox"}
                    onChange={(event) =>
                      edit({ ...draft, folder: event.target.value })
                    }
                  >
                    {folders.map((item) => (
                      <option key={item} value={item}>
                        {item}
                      </option>
                    ))}
                    {folders.includes(draft.folder || "Inbox") ? null : (
                      <option value={draft.folder}>{draft.folder}</option>
                    )}
                  </select>
                </span>
              </span>
            </div>
            <div className="prop">
              <span>
                <CornerDownRight />
                Di dalam
              </span>
              <span>
                <span className="chip sq sel-wrap">
                  <select
                    aria-label="Di dalam"
                    value={
                      draft.parentId !== null &&
                      parentOptions.some(
                        ({ note }) => note.id === draft.parentId,
                      )
                        ? String(draft.parentId)
                        : "none"
                    }
                    onChange={(event) =>
                      changeMeta(
                        event.target.value === "none"
                          ? null
                          : Number(event.target.value),
                        draft.favorite,
                      )
                    }
                  >
                    <option value="none">Tingkat teratas</option>
                    {parentOptions.map(({ note, depth }) => (
                      <option key={note.id} value={note.id}>
                        {`${"— ".repeat(Math.min(depth, 4))}${note.title}`}
                      </option>
                    ))}
                  </select>
                </span>
              </span>
            </div>
            <div className="prop">
              <span>
                <Hash />
                Tag
              </span>
              <span className="row" style={{ gap: 5 }}>
                {tags.map((tag) => (
                  <button
                    key={tag}
                    type="button"
                    className="chip"
                    title="Klik untuk menghapus tag"
                    aria-label={`Hapus tag ${tag}`}
                    onClick={() =>
                      edit({
                        ...draft,
                        tags: tags.filter((item) => item !== tag).join(", "),
                      })
                    }
                  >
                    {tag}
                  </button>
                ))}
                <input
                  className="inp grow"
                  aria-label="Tambah tag"
                  value={tagDraft}
                  onChange={(event) => setTagDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === ",") {
                      event.preventDefault();
                      addTag();
                    }
                  }}
                  onBlur={addTag}
                  placeholder="+ tambah"
                />
              </span>
            </div>
            <div className="prop">
              <span>
                <Clock />
                Diubah
              </span>
              <span className="mut">
                {draft.updatedAt ? formatRelative(draft.updatedAt) : "baru"}
              </span>
            </div>
          </div>
          <div className="hr" />
          <BlockEditor
            key={`${draft.id}-${draftSeq}`}
            value={draft.body}
            onChange={(body) => {
              // Flush dari editor milik draft yang sudah diganti diabaikan,
              // supaya isi lama tidak muncul lagi di draft baru.
              if (draftRef.current !== draft) return;
              edit({ ...draft, body });
            }}
            placeholder="Tulis konteks, keputusan, atau observasi…"
            className="doc-body"
            onOpenLink={openLinkedNote}
          />
        </div>
      </div>

      <aside className="notes-side col">
        <div className="eyebrow" style={{ marginBottom: 8 }}>
          Daftar isi
        </div>
        <div className="lr hv toc">{draft.title.trim() || "Tanpa judul"}</div>
        {headings.map((heading) => (
          <div
            key={heading.index}
            className="lr mut toc"
            style={{ paddingLeft: 10 + heading.level * 12 }}
          >
            <span className="trunc">{heading.text}</span>
          </div>
        ))}

        {children.length > 0 ? (
          <>
            <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
              Sub-halaman · {children.length}
            </div>
            {children.map((note) => (
              <button
                key={note.id}
                type="button"
                className="lr act bl"
                onClick={() => select(note)}
              >
                <span className="pg-ic">
                  <FileText />
                </span>
                <span className="trunc">{note.title}</span>
              </button>
            ))}
          </>
        ) : null}

        <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
          Backlink · {backlinks.length}
        </div>
        {backlinks.length === 0 ? (
          <div className="note">Belum ada halaman yang menautkan ke sini.</div>
        ) : null}
        {backlinks.map((note) => (
          <button
            key={note.id}
            type="button"
            className="lr act bl"
            onClick={() => select(note)}
          >
            <span className="pg-ic">
              <FileText />
            </span>
            <span className="trunc">{note.title}</span>
          </button>
        ))}

        <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
          To-do di halaman ini · {todos.total}
        </div>
        <div className="row" style={{ marginBottom: 6 }}>
          <span className="mut">
            {todos.done} dari {todos.total} selesai
          </span>
          <b className="sp">{todoPercent}%</b>
        </div>
        <div className="bar g">
          <i style={{ width: `${todoPercent}%` }} />
        </div>

        <div className="note" style={{ marginTop: "auto" }}>
          Ketik <span className="kbd">/</span> untuk blok,{" "}
          <span className="kbd">[[</span> untuk tautan,{" "}
          <span className="kbd">Ctrl S</span> simpan.
        </div>
      </aside>
    </div>
  );
}

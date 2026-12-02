import {
  Archive,
  Briefcase,
  Clock,
  CornerDownRight,
  FilePlus2,
  FileText,
  FileUp,
  Folder,
  Hash,
  History,
  LayoutTemplate,
  Loader2,
  PanelRight,
  Plus,
  Search,
  SquareCheckBig,
  Star,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { BlockEditor } from "@/renderer/components/app/block-editor";
import { Pick } from "@/renderer/components/app/pick";
import { Crumbs, TopActions } from "@/renderer/components/app/topbar";
import {
  useArchiveNote,
  useConvertNoteToTask,
  useCreateNote,
  useDeleteNote,
  useNotes,
  useNoteVersions,
  useRestoreNoteVersion,
  useSetNoteMeta,
  useSetNoteProject,
  useUpdateNote,
} from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { importMarkdown } from "@/renderer/lib/blocks";
import { setCloseGuard } from "@/renderer/lib/close-guard";
import { formatRelative, formatSize } from "@/renderer/lib/format";
import { t } from "@/renderer/lib/i18n";
import { openExternal } from "@/renderer/lib/ipc/integrations";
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

function blankNote(
  parentId: number | null,
  folder = "Work",
  projectId: number | null = null,
): Note {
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
    projectId,
  };
}

function formatClock(date: Date): string {
  return `${String(date.getHours()).padStart(2, "0")}.${String(
    date.getMinutes(),
  ).padStart(2, "0")}`;
}

// Kunci baru: pilihan lama direset supaya semua mulai dari font bawaan.
const FONT_KEY = "vestra.notes.font2";
const SIDE_KEY = "vestra.notes.side";

export function NotesPage() {
  const notes = useNotes();
  const projects = useProjects();
  const createNote = useCreateNote();
  const updateNote = useUpdateNote();
  const archiveNote = useArchiveNote();
  const deleteNote = useDeleteNote();
  const convert = useConvertNoteToTask();
  const setMeta = useSetNoteMeta();
  const setNoteProject = useSetNoteProject();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const [params, setParams] = useSearchParams();
  const navigate = useNavigate();
  const [showSide, setShowSide] = useState(() => {
    try {
      return localStorage.getItem(SIDE_KEY) !== "0";
    } catch {
      return true;
    }
  });
  // Klik daftar isi: gulir ke heading itu (-1 = judul halaman).
  const jumpTo = (order: number) => {
    const target =
      order < 0
        ? document.querySelector<HTMLElement>(".doc-title")
        : // Heading kosong tidak masuk daftar isi, jadi dilewati juga di sini.
          Array.from(
            document.querySelectorAll<HTMLElement>(
              ".doc-body .be-h1, .doc-body .be-h2, .doc-body .be-h3",
            ),
          ).filter((heading) => heading.textContent?.trim())[order];
    if (order < 0) {
      // Judul: gulir wadahnya sampai paling atas, bukan hanya sampai judul.
      let box = target?.parentElement ?? null;
      while (box && box.scrollTop === 0) box = box.parentElement;
      // Sudah paling atas: tidak ada yang perlu digulir.
      box?.scrollTo({ top: 0, behavior: "smooth" });
      return;
    }
    target?.scrollIntoView({ behavior: "smooth", block: "start" });
  };
  const [font, setFont] = useState(() => {
    try {
      return localStorage.getItem(FONT_KEY) ?? "default";
    } catch {
      return "default";
    }
  });

  const [term, setTerm] = useState("");
  const [folder, setFolder] = useState("all");
  const [tagDraft, setTagDraft] = useState("");
  const activeId = Number(params.get("note") ?? 0);
  const [draft, setDraft] = useState<Note | null>(null);
  const wantsNew = params.get("new") === "1";

  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const draftRef = useRef<Note | null>(null);
  const creatingDraftRef = useRef(false);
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
  const projectNames = useMemo(
    () =>
      new Map(
        (projects.data ?? []).map((project) => [project.id, project.name]),
      ),
    [projects.data],
  );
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
    creatingDraftRef.current = true;
    setDraftSeq((value) => value + 1);
    setDraft({
      ...blankNote(
        parentNote ? parentNote.id : null,
        template?.folder ?? (params.get("folder") || parentNote?.folder),
        Number(params.get("project") ?? 0) || parentNote?.projectId || null,
      ),
      title: template?.name ?? "",
      tags: template?.tags ?? "",
      body: template?.body ?? "",
    });
    setParams({}, { replace: true });
  }, [wantsNew, params, active, setParams]);

  useEffect(() => {
    const current = draftRef.current;
    // `?new=1` mengantre draft baru dalam render yang sama; state queued itu
    // belum terlihat di draftRef sampai render berikutnya. Jangan biarkan efek
    // sinkronisasi lama menimpanya dengan null.
    if (creatingDraftRef.current) {
      if (current?.id !== 0) return;
      creatingDraftRef.current = false;
    }
    // Draft baru (id 0) tidak pernah ditimpa efek ini — navigasi React
    // Router dan refresh query bisa tiba dalam urutan apa pun, jadi pose
    // "sedang membuat" harus bertahan sampai disimpan atau diganti lewat
    // aksi eksplisit (klik note lain).
    if (current && current.id === 0) {
      // Draft baru tetap dilindungi saat tidak ada note dipilih, dan saat
      // efek berjalan sesaat dengan note lama yang masih aktif. Navigasi
      // nyata ke note lain tetap menggantikan draft.
      if (!activeId || activeId === previousOpenRef.current) return;
      // Draft baru yang berisi tidak dibuang: simpan jadi note dulu.
      leaveNewRef.current(current);
    }

    let next: Note | null;
    if (!activeId) {
      // Seleksi dikosongkan: flush edit pending lalu tutup.
      if (current?.id && dirtyRef.current === current.id) {
        window.clearTimeout(timerRef.current);
        leaveSaveRef.current(current, versionRef.current);
      }
      next = null;
    } else if (
      current?.id &&
      dirtyRef.current === current.id &&
      current.id !== activeId
    ) {
      // Pindah ke note lain dengan edit yang belum tersimpan: flush dulu —
      // tanpa ini ketikan di note lama hilang saat seleksi berganti.
      window.clearTimeout(timerRef.current);
      leaveSaveRef.current(current, versionRef.current);
      next = (notes.data ?? []).find((note) => note.id === activeId) ?? null;
    } else if (dirtyRef.current === activeId && current?.id === activeId) {
      // Jangan timpa ketikan yang belum tersimpan saat daftar note me-refresh.
      return;
    } else {
      // Pindah note lewat sidebar/palette tidak melewati `select`: simpan
      // dulu ketikan note sebelumnya sebelum draft diganti.
      if (current?.id && dirtyRef.current === current.id) {
        window.clearTimeout(timerRef.current);
        leaveSaveRef.current(current, versionRef.current);
      }
      next = (notes.data ?? []).find((note) => note.id === activeId) ?? null;
    }
    setDraft(next);
  }, [activeId, notes.data]);

  const persist = useCallback(
    async (note: Note, version: number): Promise<boolean> => {
      if (!note.id) return true;
      setSaving(true);
      try {
        await updateNote.mutateAsync({
          id: note.id,
          input: {
            title: note.title.trim() || t("Untitled"),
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
        t(
          '"{0}" could not be saved. Your latest typing was backed up and can be restored when the note is opened again.',
          note.title.trim() || t("Untitled"),
        ),
      );
    });
  };
  const leaveSaveRef = useRef(leaveSave);
  leaveSaveRef.current = leaveSave;

  const createDraft = async (note: Note): Promise<Note | null> => {
    if (createdDrafts.current.has(note)) return null;
    createdDrafts.current.add(note);
    // Hanya baris kosong di tepi yang dibuang: spasi di ujung baris adalah
    // bagian dari blok (mis. bullet kosong "- ").
    const body = note.body.trim() ? note.body.replace(/^\n+|\n+$/g, "") : "";
    // Judul tidak wajib: ambil baris pertama isi note bila kosong — backend
    // menolak judul kosong, dan pengguna tidak seharusnya menemui tombol mati.
    const title =
      note.title.trim() ||
      body
        .split("\n")
        .map((line) => {
          // Strip prefix markdown berulang: `- [ ] teks` kehilangan dash lalu
          // checkbox dalam satu pass, sisanya teks bersih untuk judul.
          let cleaned = line.trimStart();
          for (;;) {
            const next = cleaned.replace(/^(#{1,3}\s+|-\s+|\[[ xX]?\]\s+)/, "");
            if (next === cleaned) break;
            cleaned = next;
          }
          return cleaned.trim();
        })
        .find(Boolean) ||
      t("Untitled");
    try {
      const created = await createNote.mutateAsync({
        title,
        folder: note.folder,
        tags: note.tags,
        body: body || title,
        parentId: note.parentId,
        projectId: note.projectId,
      });
      clearUnsaved(0);
      return created;
    } catch {
      createdDrafts.current.delete(note);
      stashUnsaved(note);
      toast.error(
        t(
          "The new note could not be saved. Its content was backed up and can be restored from a new page.",
        ),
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
      if (created) toast.success(t('Draft saved as "{0}"', created.title));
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

  const adoptRef = useRef((_created: Note) => {});
  adoptRef.current = (created) => {
    setDraft(created);
    setParams({ note: String(created.id) });
  };

  // Menutup jendela sebelum autosave berjalan: simpan dulu, baru tutup.
  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window))
      return;
    setCloseGuard(async () => {
      const latest = draftRef.current;
      if (!latest) return true;
      const isNew = latest.id === 0 && hasContent(latest);
      if (!isNew && (!latest.id || dirtyRef.current !== latest.id)) return true;
      window.clearTimeout(timerRef.current);
      let saved: boolean;
      if (isNew) {
        const created = await createDraftRef.current(latest);
        saved = created !== null;
        // Jendela hanya disembunyikan: draft harus menunjuk note yang baru
        // tersimpan, supaya suntingan berikutnya tidak membuat note kedua.
        if (created) adoptRef.current(created);
      } else {
        saved = await persistRef.current(latest, versionRef.current);
      }
      return (
        saved ||
        window.confirm(t("The note could not be saved. Close without saving?"))
      );
    });
    return () => setCloseGuard(null);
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

  const noteVersions = useNoteVersions(draft?.id ? draft.id : null);
  const restoreNoteVersion = useRestoreNoteVersion();

  const restoreVersion = async (versionId: number) => {
    if (!draft?.id) return;
    if (
      !window.confirm(
        t("Restore this version? The current page is snapshotted first."),
      )
    )
      return;
    if (dirtyRef.current === draft.id) {
      window.clearTimeout(timerRef.current);
      if (!(await persist(draft, versionRef.current))) return;
    }
    const restoreInputVersion = versionRef.current;
    restoreNoteVersion.mutate(
      { id: draft.id, versionId },
      {
        onSuccess: (note) => {
          if (
            versionRef.current !== restoreInputVersion &&
            dirtyRef.current === note.id
          ) {
            // User sudah mengetik lagi selama restore. Draft baru itu yang
            // harus menang dan akan tersimpan oleh autosave berikutnya.
            toast.success(t("Version restored; newer typing was kept"));
            return;
          }
          dirtyRef.current = null;
          setDraft(note);
          setDraftSeq((value) => value + 1);
          toast.success(t("Version restored"));
        },
      },
    );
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

  const importRef = useRef<HTMLInputElement>(null);
  const importFiles = async (files: File[]) => {
    let done = 0;
    for (const file of files) {
      try {
        // Ekspor Notion menamai file "Judul <id 32 heksa>.md".
        const name = file.name
          .replace(/\.(md|markdown|txt)$/i, "")
          .replace(/\s+[0-9a-f]{32}$/i, "");
        const page = importMarkdown(await file.text(), name || t("Untitled"));
        await createNote.mutateAsync({
          title: page.title,
          folder: "",
          tags: "",
          body: page.body || page.title,
          parentId: null,
        });
        done += 1;
      } catch {
        toast.error(t("{0} could not be imported.", file.name));
      }
    }
    if (done > 0) {
      toast.success(
        done === 1 ? t("1 page imported.") : t("{0} pages imported.", done),
      );
    }
  };

  const newPage = (
    parentId: number | null,
    folderName?: string,
    projectId: number | null = null,
  ) => {
    flushDirty();
    previousOpenRef.current = activeId;
    setParams({});
    setDraftSeq((value) => value + 1);
    setDraft(blankNote(parentId, folderName, projectId));
  };

  const archiveCurrent = async () => {
    if (!draft) return;
    // Simpan ketikan terakhir sebelum diarsipkan.
    const pending = dirtyRef.current === draft.id;
    window.clearTimeout(timerRef.current);
    if (pending && !(await persist(draft, versionRef.current))) {
      toast.error(t("The note could not be saved, so it was not archived"));
      return;
    }
    archiveNote.mutate(draft.id, {
      onSuccess: () => {
        setParams({});
        setDraft(null);
      },
    });
  };

  const trashCurrent = async () => {
    if (!draft) return;
    // Simpan ketikan terakhir dulu supaya versi di Sampah adalah yang terbaru.
    const pending = dirtyRef.current === draft.id;
    window.clearTimeout(timerRef.current);
    if (pending && !(await persist(draft, versionRef.current))) {
      toast.error(t("The note could not be saved, so it was not deleted"));
      return;
    }
    setParams({});
    setDraft(null);
    deleteNote.mutate(draft.id);
  };

  if (!draft) {
    return (
      <div className="col" style={{ height: "100%" }}>
        <Crumbs items={["Notes"]} />
        <TopActions>
          <button
            type="button"
            className="btn sm"
            onClick={() => openQuickAdd("note")}
          >
            <Plus />
            Quick add
          </button>
          <input
            ref={importRef}
            type="file"
            accept=".md,.markdown,.txt,text/markdown,text/plain"
            multiple
            hidden
            onChange={(event) => {
              const files = Array.from(event.target.files ?? []);
              event.target.value = "";
              void importFiles(files);
            }}
          />
          <button
            type="button"
            className="btn sm"
            title={t(
              "Import Markdown or text files, such as a Notion export (Export → Markdown & CSV)",
            )}
            onClick={() => importRef.current?.click()}
          >
            <FileUp />
            {t("Import")}
          </button>
          <button
            type="button"
            className="btn sm"
            onClick={() => navigate("/templates")}
          >
            <LayoutTemplate />
            {t("From template")}
          </button>
          <button
            type="button"
            className="btn p sm"
            onClick={() => newPage(null)}
          >
            <FilePlus2 />
            {t("New page")}
          </button>
        </TopActions>
        <div style={{ padding: "18px 24px 0" }}>
          <div className="row">
            <h1 className="h1" style={{ fontSize: 22 }}>
              Notes
            </h1>
            <span className="mut">
              {active.length} {active.length === 1 ? t("page") : t("pages")}
            </span>
          </div>
          <div className="row" style={{ marginTop: 12 }}>
            <label className="search grow" style={{ maxWidth: 360 }}>
              <Search />
              <input
                className="inp grow"
                value={term}
                onChange={(event) => setTerm(event.target.value)}
                placeholder={t("Search notes…")}
                aria-label={t("Search notes")}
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
                {item === "all" ? t("All") : item}
              </button>
            ))}
          </div>
        </div>
        <div className="db-wrap" style={{ paddingTop: 10 }}>
          {notes.isPending ? (
            <p className="mut pad">{t("Loading notes…")}</p>
          ) : rows.length === 0 ? (
            <p className="mut pad">{t("No notes match this filter.")}</p>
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
                {note.projectId ? (
                  <span className="chip sq b">
                    {projectNames.get(note.projectId) ?? t("Project")}
                  </span>
                ) : null}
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
    ? t("Not saved yet")
    : saving
      ? t("Saving…")
      : savedAt
        ? t("Saved {0}", formatClock(new Date(savedAt)))
        : t("Saved automatically");

  return (
    <div className={showSide ? "notes" : "notes no-side"}>
      {notes.isError ? (
        <div className="card pad" style={{ margin: 12 }}>
          <b>{t("Data could not be loaded")}</b>
          <p className="note">{t("Try loading this page again.")}</p>
          <button
            type="button"
            className="btn sm"
            onClick={() => notes.refetch()}
          >
            {t("Try again")}
          </button>
        </div>
      ) : null}
      {notes.isLoading ? (
        <div className="card pad mut" style={{ margin: 12 }}>
          {t("Loading data…")}
        </div>
      ) : null}
      <Crumbs
        items={[
          ...breadcrumb.map((note) => ({
            label: note.title,
            onClick: () => select(note),
          })),
          draft.title.trim() || t("Untitled"),
        ]}
      />
      <TopActions>
        <span className="note">{status}</span>
        <button
          type="button"
          className="ib"
          title={showSide ? t("Hide page panel") : t("Show page panel")}
          aria-label={showSide ? t("Hide page panel") : t("Show page panel")}
          aria-pressed={showSide}
          onClick={() => {
            const next = !showSide;
            setShowSide(next);
            try {
              localStorage.setItem(SIDE_KEY, next ? "1" : "0");
            } catch {
              // Berlaku untuk sesi ini saja.
            }
          }}
        >
          <PanelRight />
        </button>
        <Pick
          className="font-pick"
          aria-label={t("Font")}
          title={t("Font for notes")}
          value={font}
          onChange={(event) => {
            setFont(event.target.value);
            try {
              localStorage.setItem(FONT_KEY, event.target.value);
            } catch {
              // Pilihan tetap berlaku untuk sesi ini.
            }
          }}
        >
          <option value="default">{t("Default font")}</option>
          <option value="serif">Serif</option>
          <option value="mono">Mono</option>
        </Pick>
        {draft.id ? (
          <>
            <button
              type="button"
              className="ib"
              aria-label={
                draft.favorite
                  ? t("Remove from favorites")
                  : t("Add to favorites")
              }
              title={
                draft.favorite ? t("Remove from favorites") : t("Favorites")
              }
              aria-pressed={draft.favorite}
              onClick={() => changeMeta(draft.parentId, !draft.favorite)}
            >
              <Star className={cn(draft.favorite && "amber fill")} />
            </button>
            <button
              type="button"
              className="ib"
              aria-label={t("Subpage")}
              title={t("New subpage")}
              onClick={() => newPage(draft.id, draft.folder, draft.projectId)}
            >
              <FilePlus2 />
            </button>
            <button
              type="button"
              className="ib"
              aria-label={t("To task")}
              title={t("Turn into task")}
              disabled={convert.isPending}
              onClick={() => convert.mutate(draft.id)}
            >
              <SquareCheckBig />
            </button>
            <button
              type="button"
              className="ib"
              aria-label={t("Archive")}
              title={t("Archive")}
              onClick={archiveCurrent}
            >
              <Archive />
            </button>
            <button
              type="button"
              className="ib"
              aria-label={t("Delete note")}
              title={t("Move to Trash")}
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
            {t("Create note")}
          </button>
        )}
      </TopActions>

      <div className="notes-main">
        <div className="doc">
          {recoverable ? (
            <div className="card row note-recover" role="alert">
              <span className="grow">
                {t("Some typing failed to save at")}{" "}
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
                {t("Restore")}
              </button>
              <button
                type="button"
                className="btn sm g"
                onClick={() => {
                  clearUnsaved(draft.id);
                  setStashTick((value) => value + 1);
                }}
              >
                {t("Discard")}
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
            placeholder={t("Note title")}
            aria-label={t("Note title")}
          />
          <div style={{ margin: "14px 0 6px" }}>
            <div className="prop">
              <span>
                <Folder />
                Folder
              </span>
              <span>
                <span className="chip sq sel-wrap">
                  <Pick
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
                  </Pick>
                </span>
              </span>
            </div>
            <div className="prop">
              <span>
                <CornerDownRight />
                {t("Inside")}
              </span>
              <span>
                <span className="chip sq sel-wrap">
                  <Pick
                    aria-label={t("Inside")}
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
                    <option value="none">{t("Top level")}</option>
                    {parentOptions.map(({ note, depth }) => (
                      <option key={note.id} value={note.id}>
                        {`${"— ".repeat(Math.min(depth, 4))}${note.title}`}
                      </option>
                    ))}
                  </Pick>
                </span>
              </span>
            </div>
            <div className="prop">
              <span>
                <Briefcase />
                Project
              </span>
              <span>
                <span className="chip sq sel-wrap">
                  <Pick
                    aria-label={t("Project")}
                    value={draft.projectId ? String(draft.projectId) : "none"}
                    onChange={(event) => {
                      const projectId =
                        event.target.value === "none"
                          ? null
                          : Number(event.target.value);
                      setDraft({ ...draft, projectId });
                      if (draft.id) {
                        setNoteProject.mutate({ id: draft.id, projectId });
                      }
                    }}
                  >
                    <option value="none">{t("No project")}</option>
                    {(projects.data ?? [])
                      .filter((project) => project.status !== "archived")
                      .map((project) => (
                        <option key={project.id} value={project.id}>
                          {project.name}
                        </option>
                      ))}
                  </Pick>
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
                    title={t("Click to remove the tag")}
                    aria-label={t("Remove tag {0}", tag)}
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
                  aria-label={t("Add tag")}
                  value={tagDraft}
                  onChange={(event) => setTagDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === ",") {
                      event.preventDefault();
                      addTag();
                    }
                  }}
                  onBlur={addTag}
                  placeholder={t("+ add")}
                />
              </span>
            </div>
            <div className="prop">
              <span>
                <Clock />
                {t("Modified")}
              </span>
              <span className="mut">
                {draft.updatedAt ? formatRelative(draft.updatedAt) : t("new")}
              </span>
            </div>
          </div>
          <div className="hr" />
          <BlockEditor
            key={`${draft.id}-${draftSeq}`}
            value={draft.body}
            onOpenUrl={(url) => {
              void openExternal(url).catch(() =>
                toast.error(t("The link could not be opened.")),
              );
            }}
            onChange={(body) => {
              // Flush dari editor milik draft yang sudah diganti diabaikan,
              // supaya isi lama tidak muncul lagi di draft baru.
              if (draftRef.current !== draft) return;
              edit({ ...draft, body });
            }}
            placeholder={t("Write context, a decision, or an observation…")}
            className={`doc-body font-${font}`}
            onOpenLink={openLinkedNote}
          />
        </div>
      </div>

      {showSide ? (
        <aside className="notes-side col">
          <div className="eyebrow" style={{ marginBottom: 8 }}>
            {t("Contents")}
          </div>
          <button
            type="button"
            className="lr hv toc"
            onClick={() => jumpTo(-1)}
          >
            <span className="trunc">{draft.title.trim() || t("Untitled")}</span>
          </button>
          {headings.map((heading, order) => (
            <button
              type="button"
              key={heading.index}
              className="lr mut toc"
              style={{ paddingLeft: 10 + heading.level * 12 }}
              onClick={() => jumpTo(order)}
            >
              <span className="trunc">{heading.text}</span>
            </button>
          ))}
          {headings.length === 0 ? (
            <div className="note">
              {t("Headings you add with / appear here.")}
            </div>
          ) : null}

          {children.length > 0 ? (
            <>
              <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
                {t("Subpages ·")} {children.length}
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
            <div className="note">{t("No pages link here yet.")}</div>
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
            <History />
            {t("Version history")} · {noteVersions.data?.length ?? 0}
          </div>
          {(noteVersions.data ?? []).length === 0 ? (
            <div className="note">
              {t("Versions appear after you edit this page.")}
            </div>
          ) : null}
          {(noteVersions.data ?? []).slice(0, 6).map((version) => (
            <div key={version.id} className="version-row">
              <button
                type="button"
                className="lr act bl grow"
                title={version.preview}
                onClick={() =>
                  toast(version.preview || t("No preview available"))
                }
              >
                <span className="trunc">{version.title}</span>
                <span className="dim">
                  {formatRelative(version.createdAt)} ·{" "}
                  {formatSize(version.sizeBytes)}
                </span>
              </button>
              <button
                type="button"
                className="btn sm"
                disabled={restoreNoteVersion.isPending}
                onClick={() => void restoreVersion(version.id)}
              >
                {t("Restore")}
              </button>
            </div>
          ))}

          <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
            {t("To-dos on this page ·")} {todos.total}
          </div>
          <div className="row" style={{ marginBottom: 6 }}>
            <span className="mut">
              {todos.done} {t("of")} {todos.total} {t("done")}
            </span>
            <b className="sp">{todoPercent}%</b>
          </div>
          <div className="bar g">
            <i style={{ width: `${todoPercent}%` }} />
          </div>

          <div className="note" style={{ marginTop: "auto" }}>
            {t("Type", "verb")} <span className="kbd">/</span>{" "}
            {t("for blocks,")} <span className="kbd">[[</span> {t("for links,")}{" "}
            <span className="kbd">Ctrl S</span> {t("to save.")}
          </div>
        </aside>
      ) : null}
    </div>
  );
}

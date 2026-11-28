import {
  Archive,
  FilePlus2,
  Filter,
  Link2,
  Loader2,
  Plus,
  Search,
  SquareCheckBig,
  Trash2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { BlockEditor } from "@/renderer/components/app/block-editor";
import { Badge } from "@/renderer/components/ui/badge";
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
  useLinkNoteTask,
  useNoteBacklinks,
  useNotes,
  useUpdateNote,
} from "@/renderer/hooks/use-notes";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import type { Note } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";

const folders = ["Work", "Personal", "Research", "Inbox", "Daily"];

export function NotesPage() {
  const notes = useNotes();
  const createNote = useCreateNote();
  const updateNote = useUpdateNote();
  const archiveNote = useArchiveNote();
  const deleteNote = useDeleteNote();
  const convert = useConvertNoteToTask();
  const tasks = useTasks();
  const linkTask = useLinkNoteTask();
  const [params, setParams] = useSearchParams();
  const [linkTaskId, setLinkTaskId] = useState("none");

  const [term, setTerm] = useState("");
  const [folder, setFolder] = useState("all");
  const activeId = Number(params.get("note") ?? 0);
  const [draft, setDraft] = useState<Note | null>(null);
  const backlinks = useNoteBacklinks(draft?.id ?? 0);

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

  useEffect(() => {
    // activeId 0 berarti tidak ada note dipilih. Draft baru (id 0) jangan
    // ditimpa — klik "Note baru" mengosongkan params lebih dulu. Sebaliknya
    // note yang sedang terbuka harus ditutup saat seleksi dikosongkan.
    if (!activeId) {
      setDraft((current) => (current && current.id === 0 ? current : null));
      return;
    }
    const found = (notes.data ?? []).find((note) => note.id === activeId);
    setDraft(found ?? null);
  }, [activeId, notes.data]);

  const select = (note: Note) => setParams({ note: String(note.id) });

  const save = async () => {
    if (!draft) return;
    await updateNote.mutateAsync({
      id: draft.id,
      input: {
        title: draft.title.trim() || "Tanpa judul",
        folder: draft.folder,
        tags: draft.tags,
        body: draft.body,
      },
    });
  };

  const addNote = async () => {
    if (!draft) return;
    const created = await createNote.mutateAsync({
      title: draft.title.trim() || "Tanpa judul",
      folder: draft.folder,
      tags: draft.tags,
      body: draft.body,
    });
    setParams({ note: String(created.id) });
  };

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Notes
          </h1>
        </div>
        <div className="flex items-center gap-2">
          <Button
            size="sm"
            className="h-9 text-xs"
            onClick={() => {
              setParams({});
              setDraft({
                id: 0,
                title: "",
                folder: "Work",
                tags: "",
                body: "",
                updatedAt: 0,
              });
            }}
          >
            <FilePlus2 className="size-3.5" /> Note baru
          </Button>
        </div>
      </header>

      <div className="grid gap-4 lg:grid-cols-[320px_minmax(0,1fr)]">
        <aside className="flex max-h-[calc(100vh-190px)] min-h-[300px] flex-col rounded-xl border border-border/70 bg-card/40">
          <div className="border-b border-border/60 p-3">
            <div className="relative">
              <Search className="absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
              <Input
                value={term}
                onChange={(event) => setTerm(event.target.value)}
                placeholder="Cari note…"
                className="h-9 pl-8 text-sm"
              />
            </div>
            <div className="mt-2 flex items-center gap-1.5 overflow-x-auto pb-1 no-scrollbar">
              <Filter className="size-3.5 shrink-0 text-muted-foreground" />
              {["all", ...folders].map((item) => (
                <button
                  key={item}
                  type="button"
                  onClick={() => setFolder(item)}
                  className={cn(
                    "shrink-0 rounded-full px-2.5 py-1 text-xs font-bold transition-colors",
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
              <p className="px-3 py-6 text-center text-sm text-muted-foreground">
                Memuat note…
              </p>
            ) : visible.length === 0 ? (
              <p className="px-3 py-6 text-center text-sm text-muted-foreground">
                Tidak ada note di filter ini.
              </p>
            ) : (
              <div className="space-y-0.5">
                {visible.map((note) => (
                  <button
                    key={note.id}
                    type="button"
                    onClick={() => select(note)}
                    className={cn(
                      "w-full rounded-[10px] px-2.5 py-2 text-left transition-colors",
                      note.id === activeId
                        ? "bg-secondary"
                        : "hover:bg-secondary/50",
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-sm font-bold">
                        {note.title}
                      </span>
                      <span className="shrink-0 text-xs text-muted-foreground">
                        {formatRelative(note.updatedAt)}
                      </span>
                    </div>
                    <div className="mt-1 flex items-center gap-1.5">
                      <span className="rounded-full bg-background px-1.5 py-0.5 text-xs font-bold text-muted-foreground">
                        {note.folder || "Inbox"}
                      </span>
                      <span className="truncate text-xs text-muted-foreground">
                        {note.body.slice(0, 52)}
                      </span>
                    </div>
                  </button>
                ))}
              </div>
            )}
          </div>
        </aside>

        <section className="rounded-xl border border-border/70 bg-card/40 p-4">
          {!draft ? (
            <div className="grid min-h-[320px] place-items-center px-6 text-center">
              <div>
                <p className="font-display text-[18px] font-extrabold">
                  Pilih satu note
                </p>
                <p className="mt-1.5 max-w-sm text-sm leading-6 text-muted-foreground">
                  Semua note tersimpan di SQLite lokal. Pilih dari daftar, atau
                  buat note baru untuk mulai menulis.
                </p>
              </div>
            </div>
          ) : (
            <div className="grid gap-3">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge variant="outline" className="h-5 text-xs">
                    {draft.id ? `#${draft.id}` : "baru"}
                  </Badge>
                  {draft.updatedAt ? (
                    <span className="text-xs text-muted-foreground">
                      Diperbarui {formatRelative(draft.updatedAt)}
                    </span>
                  ) : null}
                </div>
                <div className="flex items-center gap-1.5">
                  {draft.id ? (
                    <>
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-8 text-xs"
                        disabled={convert.isPending}
                        onClick={() => convert.mutate(draft.id)}
                      >
                        <SquareCheckBig className="size-3.5" /> Jadi task
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-8 text-xs"
                        onClick={() => archiveNote.mutate(draft.id)}
                      >
                        <Archive className="size-3.5" /> Arsip
                      </Button>
                      <Button
                        variant="outline"
                        size="icon"
                        className="size-8"
                        aria-label="Hapus note"
                        onClick={() => {
                          if (
                            window.confirm(
                              `Hapus permanen note "${draft.title || "Tanpa judul"}"?`,
                            )
                          ) {
                            deleteNote.mutate(draft.id);
                            setParams({});
                            setDraft(null);
                          }
                        }}
                      >
                        <Trash2 className="size-3.5" />
                      </Button>
                    </>
                  ) : null}
                </div>
              </div>

              <Input
                value={draft.title}
                onChange={(event) =>
                  setDraft({ ...draft, title: event.target.value })
                }
                placeholder="Judul note"
                className="h-auto border-0 bg-transparent px-0 font-display text-[22px] font-extrabold shadow-none focus-visible:ring-0"
              />

              <div className="grid gap-3 sm:grid-cols-2">
                <div className="grid gap-1.5">
                  <Label htmlFor="note-folder">Folder</Label>
                  <Select
                    value={draft.folder || "Inbox"}
                    onValueChange={(value) =>
                      setDraft({ ...draft, folder: value })
                    }
                  >
                    <SelectTrigger id="note-folder" className="h-9 text-sm">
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
                <div className="grid gap-1.5">
                  <Label htmlFor="note-tags">Tags</Label>
                  <Input
                    id="note-tags"
                    value={draft.tags}
                    onChange={(event) =>
                      setDraft({ ...draft, tags: event.target.value })
                    }
                    placeholder="product, decision"
                    className="h-9 text-sm"
                  />
                </div>
              </div>

              <BlockEditor
                value={draft.body}
                onChange={(body) => setDraft({ ...draft, body })}
                placeholder="Tulis konteks, keputusan, atau observasi…"
                className="min-h-[300px]"
              />

              <div className="flex items-center justify-between gap-3">
                <p className="text-xs text-muted-foreground">
                  Perubahan hanya tersimpan saat kamu menekan simpan.
                </p>
                {draft.id ? (
                  <Button
                    size="sm"
                    className="h-9 text-xs"
                    disabled={updateNote.isPending}
                    onClick={save}
                  >
                    {updateNote.isPending ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : null}
                    Simpan note
                  </Button>
                ) : (
                  <Button
                    size="sm"
                    className="h-9 text-xs"
                    disabled={createNote.isPending || !draft.title.trim()}
                    onClick={addNote}
                  >
                    {createNote.isPending ? (
                      <Loader2 className="size-3.5 animate-spin" />
                    ) : (
                      <Plus className="size-3.5" />
                    )}
                    Buat note
                  </Button>
                )}
              </div>

              {draft.tags ? (
                <div className="flex flex-wrap items-center gap-1.5 border-t border-border/60 pt-2.5">
                  {draft.tags
                    .split(",")
                    .map((tag) => tag.trim())
                    .filter(Boolean)
                    .map((tag) => (
                      <span
                        key={tag}
                        className="rounded-full bg-secondary px-2 py-0.5 text-xs font-bold text-muted-foreground"
                      >
                        #{tag}
                      </span>
                    ))}
                </div>
              ) : null}

              {draft.id ? (
                <div className="grid gap-3 border-t border-border/60 pt-3 lg:grid-cols-2">
                  <section>
                    <div className="mb-2 flex items-center gap-2">
                      <Link2 className="size-3.5 text-muted-foreground" />
                      <h3 className="text-sm font-extrabold">Linked tasks</h3>
                    </div>
                    <div className="grid gap-1.5">
                      {(backlinks.data?.tasks ?? []).length === 0 ? (
                        <p className="rounded-lg border border-dashed border-border/70 px-3 py-3 text-xs text-muted-foreground">
                          Belum ada task yang terhubung.
                        </p>
                      ) : (
                        backlinks.data?.tasks.map((task) => (
                          <div
                            key={task.id}
                            className="flex items-center justify-between gap-2 rounded-lg bg-secondary/50 px-2.5 py-2"
                          >
                            <span className="min-w-0 truncate text-xs font-bold">
                              {task.title}
                            </span>
                            <Badge
                              variant="outline"
                              className="h-5 shrink-0 text-xs"
                            >
                              {task.status.replace("_", " ")}
                            </Badge>
                          </div>
                        ))
                      )}
                    </div>
                    <div className="mt-2 flex gap-1.5">
                      <Select value={linkTaskId} onValueChange={setLinkTaskId}>
                        <SelectTrigger className="h-8 text-xs">
                          <SelectValue placeholder="Pilih task" />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="none">Pilih task</SelectItem>
                          {(tasks.data ?? [])
                            .filter((task) => task.status !== "cancelled")
                            .map((task) => (
                              <SelectItem key={task.id} value={String(task.id)}>
                                {task.title} · {task.status.replace("_", " ")}
                                {task.dueAt
                                  ? ` · ${new Date(task.dueAt * 1000).toLocaleDateString("id-ID", { day: "numeric", month: "short" })}`
                                  : ""}
                              </SelectItem>
                            ))}
                        </SelectContent>
                      </Select>
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-8 shrink-0 text-xs"
                        disabled={linkTaskId === "none" || linkTask.isPending}
                        onClick={() => {
                          linkTask.mutate({
                            noteId: draft.id,
                            taskId: Number(linkTaskId),
                          });
                          setLinkTaskId("none");
                        }}
                      >
                        Hubungkan
                      </Button>
                    </div>
                  </section>

                  <section>
                    <div className="mb-2 flex items-center gap-2">
                      <Search className="size-3.5 text-muted-foreground" />
                      <h3 className="text-sm font-extrabold">Backlinks</h3>
                    </div>
                    {(backlinks.data?.notes ?? []).length === 0 ? (
                      <p className="rounded-lg border border-dashed border-border/70 px-3 py-3 text-xs text-muted-foreground">
                        Belum ada note lain yang menyebut judul note ini.
                      </p>
                    ) : (
                      <div className="grid gap-1.5">
                        {backlinks.data?.notes.map((item) => (
                          <button
                            key={item.id}
                            type="button"
                            onClick={() => select(item)}
                            className="rounded-lg bg-secondary/50 px-2.5 py-2 text-left transition-colors hover:bg-secondary"
                          >
                            <span className="block truncate text-xs font-bold">
                              {item.title}
                            </span>
                            <span className="mt-0.5 block truncate text-xs text-muted-foreground">
                              {item.body.slice(0, 90)}
                            </span>
                          </button>
                        ))}
                      </div>
                    )}
                  </section>
                </div>
              ) : null}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}

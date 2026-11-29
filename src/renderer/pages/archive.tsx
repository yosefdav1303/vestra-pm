import {
  Archive as ArchiveIcon,
  NotebookTabs,
  RotateCcw,
  SquareCheckBig,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import {
  useDeleteNote,
  useNotes,
  usePurgeNote,
  useRestoreNote,
  useTrashedNotes,
  useUpdateNote,
} from "@/renderer/hooks/use-notes";
import { useRestoreTask, useTasks } from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";

export function ArchivePage() {
  const notes = useNotes();
  const tasks = useTasks();
  const updateNote = useUpdateNote();
  const deleteNote = useDeleteNote();
  const restoreTask = useRestoreTask();
  const trashed = useTrashedNotes();
  const restoreNote = useRestoreNote();
  const purgeNote = usePurgeNote();
  const [confirmPurge, setConfirmPurge] = useState<number | null>(null);

  const archivedNotes = (notes.data ?? [])
    .filter((note) => note.folder === "Archive")
    .sort((a, b) => b.updatedAt - a.updatedAt);

  const archivedTasks = (tasks.data ?? [])
    .filter((task) => task.status === "cancelled")
    .sort((a, b) => b.updatedAt - a.updatedAt);

  const total = archivedNotes.length + archivedTasks.length;

  return (
    <div className="grid gap-4">
      <header>
        <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
          Recovery
        </p>
        <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
          Archive
        </h1>
        <p className="mt-1.5 max-w-xl text-[12px] leading-6 text-muted-foreground">
          {total} item diarsipkan. Note dikembalikan ke folder Inbox, task
          kembali menjadi Todo dan masuk antrean triage.
        </p>
      </header>

      {total === 0 ? (
        <div className="rounded-xl border border-dashed border-border/70 px-4 py-14 text-center">
          <ArchiveIcon className="mx-auto size-6 text-muted-foreground" />
          <p className="mt-2 text-[13px] font-bold">Archive kosong</p>
          <p className="mt-1 text-[11.5px] text-muted-foreground">
            Note dan task yang diarsipkan akan muncul di sini.
          </p>
        </div>
      ) : (
        <div className="grid gap-4 xl:grid-cols-2">
          <section className="rounded-xl border border-border/70 bg-card/40 p-4">
            <div className="mb-3 flex items-center justify-between">
              <div className="flex items-center gap-2">
                <NotebookTabs className="size-4 text-muted-foreground" />
                <h2 className="text-[13px] font-extrabold">Notes</h2>
              </div>
              <Badge variant="outline" className="text-[9.5px]">
                {archivedNotes.length}
              </Badge>
            </div>

            {archivedNotes.length === 0 ? (
              <p className="px-2 py-6 text-center text-[11.5px] text-muted-foreground">
                Tidak ada note diarsipkan.
              </p>
            ) : (
              <div className="space-y-1">
                {archivedNotes.map((note) => (
                  <div
                    key={note.id}
                    className="flex items-start gap-2 rounded-[10px] px-2 py-2 transition-colors hover:bg-secondary/40"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-[11.5px] font-bold">
                        {note.title}
                      </p>
                      <p className="mt-0.5 truncate text-[10px] text-muted-foreground">
                        {note.body.slice(0, 70)}
                      </p>
                      <p className="mt-0.5 text-[9.5px] text-muted-foreground">
                        {formatRelative(note.updatedAt)}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-7 text-[9.5px]"
                        onClick={() =>
                          updateNote.mutate({
                            id: note.id,
                            input: {
                              title: note.title,
                              folder: "Inbox",
                              tags: note.tags,
                              body: note.body,
                            },
                          })
                        }
                      >
                        <RotateCcw className="size-3" /> Pulihkan
                      </Button>
                      <Button
                        variant="outline"
                        size="icon"
                        className="size-7"
                        aria-label="Hapus note"
                        onClick={() => deleteNote.mutate(note.id)}
                      >
                        <Trash2 className="size-3" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>

          <section className="rounded-xl border border-border/70 bg-card/40 p-4">
            <div className="mb-3 flex items-center justify-between">
              <div className="flex items-center gap-2">
                <SquareCheckBig className="size-4 text-muted-foreground" />
                <h2 className="text-[13px] font-extrabold">Tasks</h2>
              </div>
              <Badge variant="outline" className="text-[9.5px]">
                {archivedTasks.length}
              </Badge>
            </div>

            {archivedTasks.length === 0 ? (
              <p className="px-2 py-6 text-center text-[11.5px] text-muted-foreground">
                Tidak ada task dibatalkan.
              </p>
            ) : (
              <div className="space-y-1">
                {archivedTasks.map((task) => (
                  <div
                    key={task.id}
                    className="flex items-start gap-2 rounded-[10px] px-2 py-2 transition-colors hover:bg-secondary/40"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-[11.5px] font-bold">
                        {task.title}
                      </p>
                      {task.description ? (
                        <p className="mt-0.5 truncate text-[10px] text-muted-foreground">
                          {task.description}
                        </p>
                      ) : null}
                      <p className="mt-0.5 text-[9.5px] text-muted-foreground">
                        cancelled · {formatRelative(task.updatedAt)}
                      </p>
                    </div>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-7 shrink-0 text-[9.5px]"
                      disabled={restoreTask.isPending}
                      onClick={() => restoreTask.mutate(task.id)}
                    >
                      <RotateCcw className="size-3" /> Pulihkan
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      )}

      <section className="rounded-xl border border-border/70 bg-card/40 p-4">
        <h2 className="text-[13px] font-bold">
          Sampah · {trashed.data?.length ?? 0}
        </h2>
        <p className="mt-1 text-[11px] leading-5 text-muted-foreground">
          Note yang dihapus tetap tersimpan di sini sampai kamu menghapusnya
          permanen.
        </p>
        <div className="mt-2 grid gap-1">
          {trashed.error ? (
            <p className="py-3 text-[11.5px] text-destructive">
              {trashed.error.message}
            </p>
          ) : (trashed.data ?? []).length === 0 ? (
            <p className="py-3 text-[11.5px] text-muted-foreground">
              Sampah kosong.
            </p>
          ) : (
            (trashed.data ?? []).map((note) => (
              <div
                key={note.id}
                className="flex items-center gap-2 rounded-lg px-2 py-1.5 hover:bg-secondary/50"
              >
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[12px] font-bold">
                    {note.title}
                  </div>
                  <div className="truncate text-[10.5px] text-muted-foreground">
                    {note.folder} · dihapus{" "}
                    {formatRelative(note.deletedAt ?? note.updatedAt)}
                  </div>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 text-[10.5px]"
                  onClick={() => restoreNote.mutate(note.id)}
                >
                  Pulihkan
                </Button>
                {confirmPurge === note.id ? (
                  <Button
                    variant="destructive"
                    size="sm"
                    className="h-7 text-[10.5px]"
                    onClick={() => {
                      purgeNote.mutate(note.id);
                      setConfirmPurge(null);
                    }}
                  >
                    Yakin hapus permanen?
                  </Button>
                ) : (
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 text-[10.5px]"
                    onClick={() => setConfirmPurge(note.id)}
                  >
                    Hapus permanen
                  </Button>
                )}
              </div>
            ))
          )}
        </div>
      </section>
    </div>
  );
}

import { FileUp, Loader2, NotebookPen, SquareCheckBig } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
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
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@/renderer/components/ui/tabs";
import { Textarea } from "@/renderer/components/ui/textarea";
import { useImportFile } from "@/renderer/hooks/use-files";
import { useCreateNote } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useCreateTask } from "@/renderer/hooks/use-tasks";
import type { QuickAddTab } from "@/renderer/stores/ui-store";
import { useUiStore } from "@/renderer/stores/ui-store";

const noteFolders = ["Work", "Personal", "Research", "Inbox"];

function validTaskDate(value: string) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(`${value}T12:00:00`);
  if (Number.isNaN(date.getTime())) return false;
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}` === value;
}

export function QuickAdd() {
  const open = useUiStore((state) => state.quickAddOpen);
  const close = useUiStore((state) => state.closeQuickAdd);
  const tab = useUiStore((state) => state.quickAddTab);
  const setTab = useUiStore((state) => state.setQuickAddTab);
  const taskDraft = useUiStore((state) => state.taskDraft);
  const projects = useProjects();
  const sprints = useSprints();
  const createNote = useCreateNote();
  const createTask = useCreateTask();
  const importFile = useImportFile();
  const fileInput = useRef<HTMLInputElement>(null);

  const [note, setNote] = useState({
    title: "",
    folder: "Work",
    tags: "",
    body: "",
  });
  const [task, setTask] = useState({
    title: "",
    description: "",
    priority: "medium",
    projectId: "none",
    sprintId: "none",
    dueDate: "",
    recurrence: "none",
  });
  const [fileFolder, setFileFolder] = useState("Files");
  const [uploading, setUploading] = useState(false);
  const visibleSprints = (sprints.data ?? []).filter((sprint) =>
    task.projectId === "none"
      ? true
      : sprint.projectId === null ||
        sprint.projectId === Number(task.projectId),
  );

  useEffect(() => {
    if (!open) return;
    setNote({ title: "", folder: "Work", tags: "", body: "" });
    setTask({
      title: taskDraft?.title ?? "",
      description: taskDraft?.description ?? "",
      priority: "medium",
      projectId: "none",
      sprintId: "none",
      dueDate: "",
      recurrence: "none",
    });
    setFileFolder("Files");
  }, [open, taskDraft]);

  const submitNote = async () => {
    if (!note.title.trim()) return;
    await createNote.mutateAsync({
      title: note.title.trim(),
      folder: note.folder,
      tags: note.tags.trim(),
      body: note.body.trim(),
    });
    close();
  };

  const submitTask = async () => {
    if (!task.title.trim()) return;
    if (task.dueDate && !validTaskDate(task.dueDate)) {
      toast.error("Format deadline harus tanggal valid YYYY-MM-DD");
      return;
    }
    await createTask.mutateAsync({
      title: task.title.trim(),
      description: task.description.trim(),
      priority: task.priority,
      projectId: task.projectId === "none" ? null : Number(task.projectId),
      sprintId: task.sprintId === "none" ? null : Number(task.sprintId),
      dueAt: task.dueDate
        ? Math.floor(new Date(`${task.dueDate}T12:00:00`).getTime() / 1000)
        : null,
      recurrence: task.recurrence as "none" | "daily" | "weekly",
    });
    close();
  };

  const onFiles = async (files: FileList | null) => {
    if (!files?.length) return;
    setUploading(true);
    try {
      for (const file of Array.from(files)) {
        await importFile.mutateAsync({ file, folder: fileFolder });
      }
      close();
    } finally {
      setUploading(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? null : close())}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Quick add</DialogTitle>
          <DialogDescription>
            Semua yang dibuat di sini langsung masuk ke SQLite lokal.
          </DialogDescription>
        </DialogHeader>

        <Tabs
          value={tab}
          onValueChange={(value) => setTab(value as QuickAddTab)}
        >
          <TabsList className="grid w-full grid-cols-3">
            <TabsTrigger value="note" className="gap-1.5 text-sm">
              <NotebookPen className="size-3.5" /> Note
            </TabsTrigger>
            <TabsTrigger value="task" className="gap-1.5 text-sm">
              <SquareCheckBig className="size-3.5" /> Task
            </TabsTrigger>
            <TabsTrigger value="file" className="gap-1.5 text-sm">
              <FileUp className="size-3.5" /> File
            </TabsTrigger>
          </TabsList>

          <TabsContent value="note" className="mt-4 grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="qa-note-title">Judul</Label>
              <Input
                id="qa-note-title"
                value={note.title}
                onChange={(event) =>
                  setNote({ ...note, title: event.target.value })
                }
                placeholder="Apa yang ada di pikiranmu?"
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="grid gap-1.5">
                <Label htmlFor="qa-note-folder">Folder</Label>
                <Select
                  value={note.folder}
                  onValueChange={(value) => setNote({ ...note, folder: value })}
                >
                  <SelectTrigger id="qa-note-folder">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {noteFolders.map((folder) => (
                      <SelectItem key={folder} value={folder}>
                        {folder}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="qa-note-tags">Tags</Label>
                <Input
                  id="qa-note-tags"
                  value={note.tags}
                  onChange={(event) =>
                    setNote({ ...note, tags: event.target.value })
                  }
                  placeholder="product, decision"
                />
              </div>
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="qa-note-body">Isi</Label>
              <Textarea
                id="qa-note-body"
                value={note.body}
                onChange={(event) =>
                  setNote({ ...note, body: event.target.value })
                }
                placeholder="Konteks, keputusan, atau observasi singkat…"
                className="min-h-[120px]"
              />
            </div>
            <Button
              onClick={submitNote}
              disabled={createNote.isPending || !note.title.trim()}
            >
              {createNote.isPending ? (
                <Loader2 className="size-4 animate-spin" />
              ) : null}
              Simpan note
            </Button>
          </TabsContent>

          <TabsContent value="task" className="mt-4 grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="qa-task-title">Judul</Label>
              <Input
                id="qa-task-title"
                value={task.title}
                onChange={(event) =>
                  setTask({ ...task, title: event.target.value })
                }
                placeholder="Apa yang perlu maju?"
              />
            </div>
            <div className="grid grid-cols-3 gap-3">
              <div className="grid gap-1.5">
                <Label htmlFor="qa-task-priority">Prioritas</Label>
                <Select
                  value={task.priority}
                  onValueChange={(value) =>
                    setTask({ ...task, priority: value })
                  }
                >
                  <SelectTrigger id="qa-task-priority">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="low">Low</SelectItem>
                    <SelectItem value="medium">Medium</SelectItem>
                    <SelectItem value="high">High</SelectItem>
                    <SelectItem value="urgent">Urgent</SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="qa-task-project">Project</Label>
                <Select
                  value={task.projectId}
                  onValueChange={(value) =>
                    setTask((current) => ({
                      ...current,
                      projectId: value,
                      sprintId:
                        value === "none" ||
                        (sprints.data ?? []).some(
                          (sprint) =>
                            String(sprint.id) === current.sprintId &&
                            (sprint.projectId === null ||
                              sprint.projectId === Number(value)),
                        )
                          ? current.sprintId
                          : "none",
                    }))
                  }
                >
                  <SelectTrigger id="qa-task-project">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">Tanpa project</SelectItem>
                    {projects.data?.map((project) => (
                      <SelectItem key={project.id} value={String(project.id)}>
                        {project.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="qa-task-sprint">Sprint</Label>
                <Select
                  value={task.sprintId}
                  onValueChange={(value) =>
                    setTask((current) => {
                      const sprint = (sprints.data ?? []).find(
                        (item) => String(item.id) === value,
                      );
                      return {
                        ...current,
                        sprintId: value,
                        projectId: sprint?.projectId
                          ? String(sprint.projectId)
                          : current.projectId,
                      };
                    })
                  }
                >
                  <SelectTrigger id="qa-task-sprint">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">Tanpa sprint</SelectItem>
                    {visibleSprints.map((sprint) => (
                      <SelectItem key={sprint.id} value={String(sprint.id)}>
                        {sprint.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="grid gap-1.5">
                <Label htmlFor="qa-task-due">Deadline</Label>
                <Input
                  id="qa-task-due"
                  type="text"
                  inputMode="numeric"
                  placeholder="YYYY-MM-DD"
                  value={task.dueDate}
                  onChange={(event) =>
                    setTask({ ...task, dueDate: event.target.value })
                  }
                />
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="qa-task-recurrence">Recurring</Label>
                <Select
                  value={task.recurrence}
                  onValueChange={(value) =>
                    setTask({ ...task, recurrence: value })
                  }
                >
                  <SelectTrigger id="qa-task-recurrence">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">Tidak berulang</SelectItem>
                    <SelectItem value="daily">Harian</SelectItem>
                    <SelectItem value="weekly">Mingguan</SelectItem>
                  </SelectContent>
                </Select>
              </div>
            </div>
            <p className="text-xs text-muted-foreground">
              Deadline memakai format tanggal ISO, contoh 2026-12-01.
            </p>
            <div className="grid gap-1.5">
              <Label htmlFor="qa-task-description">Deskripsi</Label>
              <Textarea
                id="qa-task-description"
                value={task.description}
                onChange={(event) =>
                  setTask({ ...task, description: event.target.value })
                }
                placeholder="Definisi selesai, sumber, atau catatan…"
              />
            </div>
            <p className="text-xs text-muted-foreground">
              Tanpa project atau sprint, task masuk Inbox. Kalau salah satu
              sudah dipilih, task langsung tampil di Board.
            </p>
            <Button
              onClick={submitTask}
              disabled={createTask.isPending || !task.title.trim()}
            >
              {createTask.isPending ? (
                <Loader2 className="size-4 animate-spin" />
              ) : null}
              Buat task
            </Button>
          </TabsContent>

          <TabsContent value="file" className="mt-4 grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="qa-file-folder">Folder tujuan</Label>
              <Select value={fileFolder} onValueChange={setFileFolder}>
                <SelectTrigger id="qa-file-folder">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {["Files", "Projects", "Notes", "Exports"].map((folder) => (
                    <SelectItem key={folder} value={folder}>
                      {folder}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <input
              ref={fileInput}
              type="file"
              multiple
              className="hidden"
              onChange={(event) => onFiles(event.target.files)}
            />
            <Button
              variant="outline"
              className="h-24 flex-col gap-2 border-dashed"
              disabled={uploading}
              onClick={() => fileInput.current?.click()}
            >
              {uploading ? (
                <Loader2 className="size-5 animate-spin" />
              ) : (
                <FileUp className="size-5" />
              )}
              <span className="text-sm">
                {uploading ? "Mengimpor…" : "Pilih file (maks 50 MB per file)"}
              </span>
            </Button>
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}

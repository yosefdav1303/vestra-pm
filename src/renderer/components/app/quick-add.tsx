import { FileUp, Loader2, NotebookPen, SquareCheckBig } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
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
import {
  useCreateTask,
  useSetTaskRecurrence,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import { parseQuickAddTask } from "@/renderer/lib/task-quick-add";
import type { QuickAddTab } from "@/renderer/stores/ui-store";
import { useUiStore } from "@/renderer/stores/ui-store";

const noteFolders = ["Work", "Personal", "Research", "Inbox"];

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
  const updateTask = useUpdateTask();
  const setRecurrence = useSetTaskRecurrence();
  const importFile = useImportFile();
  const fileInput = useRef<HTMLInputElement>(null);
  const navigate = useNavigate();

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
  });
  const [fileFolder, setFileFolder] = useState("Files");
  const [uploading, setUploading] = useState(false);

  useEffect(() => {
    if (!open) return;
    setNote({ title: "", folder: "Work", tags: "", body: "" });
    setTask({
      title: taskDraft?.title ?? "",
      description: taskDraft?.description ?? "",
      priority: "medium",
      projectId: "none",
      sprintId: "none",
    });
    setFileFolder("Files");
  }, [open, taskDraft]);

  // Quick add note = capture cepat ala Notion: judul boleh kosong — diambil
  // dari baris pertama isi. Setelah dibuat langsung dibuka di editor agar
  // bisa dilanjutkan dengan block editor penuh.
  const submitNote = async () => {
    const body = note.body.trim();
    const derivedTitle = note.title.trim() || body.split("\n")[0]?.trim() || "";
    if (!derivedTitle) return;
    const created = await createNote.mutateAsync({
      title: derivedTitle.slice(0, 80),
      folder: note.folder,
      tags: note.tags.trim(),
      body: note.body,
    });
    close();
    navigate(`/notes?note=${created.id}`);
  };

  const onNoteKeyDown = (event: React.KeyboardEvent) => {
    if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
      event.preventDefault();
      submitNote();
    }
  };

  const parsedTask = useMemo(() => parseQuickAddTask(task.title), [task.title]);
  const priorityFromText =
    parsedTask.priority !== "medium" ||
    /\b(priority|prioritas|mendesak|penting|p[0-3])\b/i.test(task.title);
  const effectiveTask = {
    ...parsedTask,
    title: parsedTask.title || task.title.trim(),
    priority: priorityFromText ? parsedTask.priority : task.priority,
  };
  const hasParsedDetails =
    parsedTask.title !== task.title.trim() ||
    parsedTask.dueDate !== null ||
    parsedTask.recurrence !== "" ||
    priorityFromText;

  const submitTask = async () => {
    if (!effectiveTask.title) return;
    const created = await createTask.mutateAsync({
      title: effectiveTask.title,
      description: task.description.trim(),
      priority: effectiveTask.priority,
      projectId: task.projectId === "none" ? null : Number(task.projectId),
      sprintId: task.sprintId === "none" ? null : Number(task.sprintId),
    });
    if (effectiveTask.dueDate !== null) {
      await updateTask.mutateAsync({
        id: created.id,
        input: {
          title: created.title,
          description: created.description,
          priority: created.priority,
          owner: created.owner,
          estimate: created.estimate,
          requirement: created.requirement,
          projectId: created.projectId,
          sprintId: created.sprintId,
          dueDate: effectiveTask.dueDate,
          startDate: null,
        },
      });
    }
    if (effectiveTask.recurrence) {
      await setRecurrence.mutateAsync({
        id: created.id,
        recurrence: effectiveTask.recurrence,
      });
    }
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
            {t("Everything created here goes straight into local SQLite.")}
          </DialogDescription>
        </DialogHeader>

        <Tabs
          value={tab}
          onValueChange={(value) => setTab(value as QuickAddTab)}
        >
          <TabsList className="grid w-full grid-cols-3">
            <TabsTrigger value="note" className="gap-1.5 text-[12px]">
              <NotebookPen className="size-3.5" /> Note
            </TabsTrigger>
            <TabsTrigger value="task" className="gap-1.5 text-[12px]">
              <SquareCheckBig className="size-3.5" /> Task
            </TabsTrigger>
            <TabsTrigger value="file" className="gap-1.5 text-[12px]">
              <FileUp className="size-3.5" /> File
            </TabsTrigger>
          </TabsList>

          <TabsContent value="note" className="mt-4 grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="qa-note-title">{t("Title")}</Label>
              <Input
                id="qa-note-title"
                value={note.title}
                onChange={(event) =>
                  setNote({ ...note, title: event.target.value })
                }
                placeholder={t("What's on your mind?")}
                onKeyDown={onNoteKeyDown}
                autoFocus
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
                  placeholder="Product, decision"
                />
              </div>
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="qa-note-body">{t("Body")}</Label>
              <Textarea
                id="qa-note-body"
                value={note.body}
                onChange={(event) =>
                  setNote({ ...note, body: event.target.value })
                }
                placeholder={t("Context, a decision, or a short observation…")}
                className="min-h-[120px]"
                onKeyDown={onNoteKeyDown}
              />
            </div>
            <p className="text-[10px] text-muted-foreground">
              {t(
                "The title can stay empty. Ctrl+Enter saves and opens the note in the editor.",
              )}
            </p>
            <Button
              onClick={submitNote}
              disabled={
                createNote.isPending ||
                (!note.title.trim() && !note.body.trim())
              }
            >
              {createNote.isPending ? (
                <Loader2 className="size-4 animate-spin" />
              ) : null}
              {t("Save note")}
            </Button>
          </TabsContent>

          <TabsContent value="task" className="mt-4 grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="qa-task-title">{t("Title")}</Label>
              <Input
                id="qa-task-title"
                value={task.title}
                onChange={(event) =>
                  setTask({ ...task, title: event.target.value })
                }
                placeholder={t("What needs to move forward?")}
              />
            </div>
            {hasParsedDetails ? (
              <div className="flex flex-wrap gap-1.5 rounded-[9px] border border-border/60 bg-secondary/35 px-2 py-1.5">
                <span className="text-[10px] font-semibold text-muted-foreground">
                  {t("Parsed")}
                </span>
                {effectiveTask.title !== task.title.trim() ? (
                  <span className="chip sq">{effectiveTask.title}</span>
                ) : null}
                {effectiveTask.dueDate !== null ? (
                  <span className="chip sq a">
                    {new Date(
                      effectiveTask.dueDate * 1000,
                    ).toLocaleDateString()}
                  </span>
                ) : null}
                {priorityFromText ? (
                  <span className="chip sq a">{effectiveTask.priority}</span>
                ) : null}
                {effectiveTask.recurrence ? (
                  <span className="chip sq g">
                    {t("Repeats {0}", effectiveTask.recurrence)}
                  </span>
                ) : null}
              </div>
            ) : null}
            <div className="grid grid-cols-3 gap-3">
              <div className="grid gap-1.5">
                <Label htmlFor="qa-task-priority">{t("Priority")}</Label>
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
                    setTask({ ...task, projectId: value })
                  }
                >
                  <SelectTrigger id="qa-task-project">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">{t("No project")}</SelectItem>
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
                    setTask({ ...task, sprintId: value })
                  }
                >
                  <SelectTrigger id="qa-task-sprint">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">{t("No sprint")}</SelectItem>
                    {sprints.data?.map((sprint) => (
                      <SelectItem key={sprint.id} value={String(sprint.id)}>
                        {sprint.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="qa-task-description">{t("Description")}</Label>
              <Textarea
                id="qa-task-description"
                value={task.description}
                onChange={(event) =>
                  setTask({ ...task, description: event.target.value })
                }
                placeholder={t("Definition of done, sources, or notes…")}
              />
            </div>
            <p className="text-[11px] text-muted-foreground">
              {t("New tasks show up in Tasks as Todo.")}
            </p>
            <Button
              onClick={submitTask}
              disabled={createTask.isPending || !effectiveTask.title}
            >
              {createTask.isPending ? (
                <Loader2 className="size-4 animate-spin" />
              ) : null}
              {t("Create task")}
            </Button>
          </TabsContent>

          <TabsContent value="file" className="mt-4 grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="qa-file-folder">{t("Destination folder")}</Label>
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
              <span className="text-[12px]">
                {uploading
                  ? t("Importing…")
                  : t("Choose files (max 50 MB each)")}
              </span>
            </Button>
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}

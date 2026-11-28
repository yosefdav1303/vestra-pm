import {
  Archive,
  ArrowRight,
  CalendarPlus,
  CircleDot,
  FolderPlus,
  Loader2,
  Plus,
  Target,
} from "lucide-react";
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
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
import { Textarea } from "@/renderer/components/ui/textarea";
import { useCreateProject, useProjects } from "@/renderer/hooks/use-projects";
import { useCreateSprint, useSprints } from "@/renderer/hooks/use-sprints";
import {
  useArchiveTask,
  useSetTaskSprint,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import type { TaskStatus } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const columns: Array<{ status: TaskStatus; label: string; tone: string }> = [
  { status: "todo", label: "Todo", tone: "bg-sky-400" },
  { status: "in_progress", label: "In progress", tone: "bg-amber-400" },
  { status: "blocked", label: "Blocked", tone: "bg-rose-400" },
  { status: "done", label: "Done", tone: "bg-emerald-400" },
];

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

/**
 * Backend memvalidasi transisi status. `todo → blocked` tidak diizinkan dan
 * `done` hanya bisa dibuka ke `todo`, jadi tombol di sini mengikuti aturan itu.
 */
const allowed: Record<TaskStatus, TaskStatus[]> = {
  todo: ["in_progress", "done", "cancelled"],
  in_progress: ["done", "blocked", "cancelled"],
  blocked: ["in_progress", "todo", "cancelled"],
  done: ["todo"],
  cancelled: ["todo"],
};

export function ScrumPage() {
  const tasks = useTasks();
  const sprints = useSprints();
  const projects = useProjects();
  const setStatus = useSetTaskStatus();
  const archiveTask = useArchiveTask();
  const setSprint = useSetTaskSprint();
  const createSprint = useCreateSprint();
  const createProject = useCreateProject();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const [dragging, setDragging] = useState<{
    id: number;
    status: TaskStatus;
  } | null>(null);

  const [sprintFilter, setSprintFilter] = useState("all");
  const [sprintOpen, setSprintOpen] = useState(false);
  const [projectOpen, setProjectOpen] = useState(false);
  const [sprintForm, setSprintForm] = useState({
    name: "",
    goal: "",
    projectId: "none",
  });
  const [projectForm, setProjectForm] = useState({ name: "", description: "" });

  const scoped = useMemo(
    () =>
      (tasks.data ?? [])
        .filter((task) => !task.needsTriage)
        .filter((task) =>
          sprintFilter === "all"
            ? true
            : sprintFilter === "none"
              ? task.sprintId === null
              : task.sprintId === Number(sprintFilter),
        ),
    [tasks.data, sprintFilter],
  );

  const inboxCount = (tasks.data ?? []).filter(
    (task) => task.needsTriage,
  ).length;
  const total = scoped.filter((task) => task.status !== "cancelled").length;
  const done = scoped.filter((task) => task.status === "done").length;
  const percent = total ? Math.round((done / total) * 100) : 0;
  const currentSprint = (sprints.data ?? []).find(
    (sprint) => sprint.id === Number(sprintFilter),
  );

  const submitSprint = async () => {
    if (!sprintForm.name.trim()) return;
    await createSprint.mutateAsync({
      name: sprintForm.name.trim(),
      goal: sprintForm.goal.trim(),
      projectId:
        sprintForm.projectId === "none" ? null : Number(sprintForm.projectId),
    });
    setSprintForm({ name: "", goal: "", projectId: "none" });
    setSprintOpen(false);
  };

  const submitProject = async () => {
    if (!projectForm.name.trim()) return;
    await createProject.mutateAsync({
      name: projectForm.name.trim(),
      description: projectForm.description.trim(),
    });
    setProjectForm({ name: "", description: "" });
    setProjectOpen(false);
  };

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 lg:flex-row lg:items-end">
        <div>
          <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Team rhythm
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Scrum board
          </h1>
          <p className="mt-1.5 text-[12px] text-muted-foreground">
            {currentSprint?.goal
              ? `Goal: ${currentSprint.goal}`
              : `${done}/${total} task selesai di filter ini.`}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Select value={sprintFilter} onValueChange={setSprintFilter}>
            <SelectTrigger className="h-9 w-[180px] text-xs">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="all">Semua sprint</SelectItem>
              <SelectItem value="none">Tanpa sprint</SelectItem>
              {sprints.data?.map((sprint) => (
                <SelectItem key={sprint.id} value={String(sprint.id)}>
                  {sprint.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Dialog open={sprintOpen} onOpenChange={setSprintOpen}>
            <DialogTrigger asChild>
              <Button variant="outline" size="sm" className="h-9 text-xs">
                <CalendarPlus className="size-3.5" /> Sprint
              </Button>
            </DialogTrigger>
            <DialogContent className="sm:max-w-md">
              <DialogHeader>
                <DialogTitle>Sprint baru</DialogTitle>
                <DialogDescription>
                  Sprint mengelompokkan task agar progres bisa diukur.
                </DialogDescription>
              </DialogHeader>
              <div className="grid gap-3">
                <div className="grid gap-1.5">
                  <Label htmlFor="sprint-name">Nama</Label>
                  <Input
                    id="sprint-name"
                    value={sprintForm.name}
                    onChange={(event) =>
                      setSprintForm({ ...sprintForm, name: event.target.value })
                    }
                    placeholder="Sprint 12"
                  />
                </div>
                <div className="grid gap-1.5">
                  <Label htmlFor="sprint-goal">Goal</Label>
                  <Textarea
                    id="sprint-goal"
                    value={sprintForm.goal}
                    onChange={(event) =>
                      setSprintForm({ ...sprintForm, goal: event.target.value })
                    }
                    placeholder="Apa yang ingin selesai di sprint ini?"
                  />
                </div>
                <div className="grid gap-1.5">
                  <Label htmlFor="sprint-project">Project</Label>
                  <Select
                    value={sprintForm.projectId}
                    onValueChange={(value) =>
                      setSprintForm({ ...sprintForm, projectId: value })
                    }
                  >
                    <SelectTrigger id="sprint-project">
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
              </div>
              <DialogFooter>
                <Button
                  onClick={submitSprint}
                  disabled={createSprint.isPending || !sprintForm.name.trim()}
                >
                  {createSprint.isPending ? (
                    <Loader2 className="size-4 animate-spin" />
                  ) : null}
                  Buat sprint
                </Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>

          <Dialog open={projectOpen} onOpenChange={setProjectOpen}>
            <DialogTrigger asChild>
              <Button variant="outline" size="sm" className="h-9 text-xs">
                <FolderPlus className="size-3.5" /> Project
              </Button>
            </DialogTrigger>
            <DialogContent className="sm:max-w-md">
              <DialogHeader>
                <DialogTitle>Project baru</DialogTitle>
                <DialogDescription>
                  Project menjadi tujuan triage task dari Inbox.
                </DialogDescription>
              </DialogHeader>
              <div className="grid gap-3">
                <div className="grid gap-1.5">
                  <Label htmlFor="project-name">Nama</Label>
                  <Input
                    id="project-name"
                    value={projectForm.name}
                    onChange={(event) =>
                      setProjectForm({
                        ...projectForm,
                        name: event.target.value,
                      })
                    }
                    placeholder="Vestra mobile"
                  />
                </div>
                <div className="grid gap-1.5">
                  <Label htmlFor="project-desc">Deskripsi</Label>
                  <Textarea
                    id="project-desc"
                    value={projectForm.description}
                    onChange={(event) =>
                      setProjectForm({
                        ...projectForm,
                        description: event.target.value,
                      })
                    }
                    placeholder="Ruang lingkup singkat…"
                  />
                </div>
              </div>
              <DialogFooter>
                <Button
                  onClick={submitProject}
                  disabled={createProject.isPending || !projectForm.name.trim()}
                >
                  {createProject.isPending ? (
                    <Loader2 className="size-4 animate-spin" />
                  ) : null}
                  Buat project
                </Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>

          <Button
            size="sm"
            className="h-9 text-xs"
            onClick={() => openQuickAdd("task")}
          >
            <Plus className="size-3.5" /> Task
          </Button>
        </div>
      </header>

      <section className="flex items-center gap-3 rounded-xl border border-border/70 bg-card/40 px-4 py-3">
        <Target className="size-4 shrink-0 text-muted-foreground" />
        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between text-xs font-bold">
            <span className="truncate">
              {currentSprint?.name ?? "Progres keseluruhan"}
            </span>
            <span className="text-muted-foreground">{percent}%</span>
          </div>
          <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-secondary">
            <div
              className="h-full rounded-full bg-foreground transition-all"
              style={{ width: `${percent}%` }}
            />
          </div>
        </div>
        <span className="shrink-0 text-xs text-muted-foreground">
          {total} task
        </span>
      </section>

      {inboxCount > 0 ? (
        <p className="rounded-lg border border-border/70 bg-card/30 px-3 py-2 text-xs text-muted-foreground">
          {inboxCount} task masih di Inbox dan belum tampil di board.{" "}
          <Link
            to="/inbox"
            className="font-semibold text-foreground underline underline-offset-4"
          >
            Rapikan sekarang
          </Link>
        </p>
      ) : null}

      <section className="overflow-x-auto pb-2">
        <div className="grid min-w-[960px] grid-cols-4 gap-3">
          {columns.map((column) => {
            const items = scoped.filter(
              (task) => task.status === column.status,
            );
            return (
              // biome-ignore lint/a11y/noStaticElementInteractions: kolom adalah drop target drag-and-drop, interaksi keyboard tersedia lewat tombol transisi
              <div
                key={column.status}
                onDragOver={(event) => {
                  if (
                    dragging &&
                    column.status !== dragging.status &&
                    allowed[dragging.status].includes(column.status)
                  ) {
                    event.preventDefault();
                    event.dataTransfer.dropEffect = "move";
                  }
                }}
                onDrop={(event) => {
                  event.preventDefault();
                  if (
                    dragging &&
                    column.status !== dragging.status &&
                    allowed[dragging.status].includes(column.status)
                  ) {
                    setStatus.mutate({
                      id: dragging.id,
                      nextStatus: column.status,
                    });
                  }
                  setDragging(null);
                }}
                className={cn(
                  "flex min-h-[220px] flex-col rounded-xl border border-border/70 bg-card/30 transition-opacity",
                  dragging &&
                    column.status !== dragging.status &&
                    !allowed[dragging.status].includes(column.status) &&
                    "opacity-40",
                )}
              >
                <div className="flex items-center justify-between border-b border-border/50 px-3 py-2.5">
                  <div className="flex items-center gap-2">
                    <span className={cn("size-2 rounded-full", column.tone)} />
                    <span className="text-xs font-bold">{column.label}</span>
                  </div>
                  <span className="text-xs font-bold text-muted-foreground">
                    {items.length}
                  </span>
                </div>

                <div className="flex-1 space-y-2 p-2">
                  {dragging &&
                  column.status !== dragging.status &&
                  allowed[dragging.status].includes(column.status) ? (
                    <div className="rounded-[10px] border border-dashed border-foreground/40 bg-secondary/40 px-2.5 py-3 text-center text-xs font-bold text-muted-foreground">
                      Lepas di sini
                    </div>
                  ) : null}
                  {items.length === 0 ? (
                    <p className="px-2 py-6 text-center text-xs text-muted-foreground">
                      Kosong
                    </p>
                  ) : (
                    items.map((task) => {
                      const project = (projects.data ?? []).find(
                        (item) => item.id === task.projectId,
                      );
                      return (
                        <article
                          key={task.id}
                          draggable
                          onDragStart={(event) => {
                            event.dataTransfer.effectAllowed = "move";
                            event.dataTransfer.setData(
                              "text/plain",
                              String(task.id),
                            );
                            setDragging({ id: task.id, status: task.status });
                          }}
                          onDragEnd={() => setDragging(null)}
                          className={cn(
                            "cursor-grab rounded-[10px] border border-border/60 bg-background/60 p-2.5 transition-opacity active:cursor-grabbing",
                            dragging?.id === task.id && "rotate-1 opacity-50",
                          )}
                        >
                          <div className="flex items-start justify-between gap-2">
                            <p className="text-xs font-semibold leading-5">
                              {task.title}
                            </p>
                            <span
                              className={cn(
                                "shrink-0 rounded-full px-1.5 py-0.5 text-xs font-bold",
                                priorityTone[task.priority] ?? priorityTone.low,
                              )}
                            >
                              {task.priority}
                            </span>
                          </div>

                          {task.description ? (
                            <p className="mt-1 line-clamp-2 text-xs leading-4 text-muted-foreground">
                              {task.description}
                            </p>
                          ) : null}

                          <div className="mt-2 flex flex-wrap items-center gap-1">
                            {task.needsTriage ? (
                              <Badge variant="outline" className="h-5 text-xs">
                                Inbox
                              </Badge>
                            ) : null}
                            {project ? (
                              <span className="rounded-full bg-secondary px-1.5 py-0.5 text-xs font-bold text-muted-foreground">
                                {project.name}
                              </span>
                            ) : null}
                            {task.dueAt ? (
                              <span className="rounded-full bg-amber-500/10 px-1.5 py-0.5 text-xs font-bold text-amber-300">
                                {new Date(task.dueAt * 1000).toLocaleDateString(
                                  "id-ID",
                                  {
                                    day: "numeric",
                                    month: "short",
                                  },
                                )}
                              </span>
                            ) : null}
                            {task.recurrence !== "none" ? (
                              <span className="rounded-full bg-emerald-500/10 px-1.5 py-0.5 text-xs font-bold text-emerald-300">
                                ↻ {task.recurrence}
                              </span>
                            ) : null}
                          </div>

                          <div className="mt-2 flex items-center gap-1 border-t border-border/40 pt-1.5">
                            {allowed[task.status]
                              .filter((next) => next !== "cancelled")
                              .map((next) => (
                                <button
                                  key={next}
                                  type="button"
                                  onClick={() =>
                                    setStatus.mutate({
                                      id: task.id,
                                      nextStatus: next,
                                    })
                                  }
                                  className="flex items-center gap-1 rounded px-1.5 py-0.5 text-xs font-bold text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
                                >
                                  {next.replace("_", " ")}
                                  <ArrowRight className="size-2.5" />
                                </button>
                              ))}
                            <button
                              type="button"
                              onClick={() => {
                                if (
                                  window.confirm(
                                    `Arsipkan task "${task.title}"? Task bisa dipulihkan dari Archive.`,
                                  )
                                ) {
                                  archiveTask.mutate(task.id);
                                }
                              }}
                              className="ml-auto flex items-center gap-1 rounded px-1.5 py-0.5 text-xs font-bold text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
                            >
                              <Archive className="size-2.5" /> Arsipkan
                            </button>
                          </div>

                          {sprints.data?.length ? (
                            <Select
                              value={
                                task.sprintId ? String(task.sprintId) : "none"
                              }
                              onValueChange={(value) =>
                                setSprint.mutate({
                                  id: task.id,
                                  sprintId:
                                    value === "none" ? null : Number(value),
                                })
                              }
                            >
                              <SelectTrigger className="mt-1.5 h-6 w-full border-0 bg-secondary/60 px-1.5 text-xs text-muted-foreground">
                                <SelectValue />
                              </SelectTrigger>
                              <SelectContent>
                                <SelectItem value="none">
                                  Tanpa sprint
                                </SelectItem>
                                {sprints.data?.map((sprint) => (
                                  <SelectItem
                                    key={sprint.id}
                                    value={String(sprint.id)}
                                  >
                                    {sprint.name}
                                  </SelectItem>
                                ))}
                              </SelectContent>
                            </Select>
                          ) : null}
                        </article>
                      );
                    })
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </section>

      <footer className="flex items-center gap-1.5 text-xs text-muted-foreground">
        <CircleDot className="size-3" />
        Drag kartu antar kolom atau gunakan tombol transisi. Transisi status
        divalidasi backend: todo → in_progress → done, dan done hanya bisa
        dibuka ke todo — kolom yang tidak valid diredupkan saat drag.
      </footer>
    </div>
  );
}

import {
  ArrowUpRight,
  Check,
  FileText,
  Plus,
  Sparkles,
  Zap,
} from "lucide-react";
import { Link } from "react-router-dom";
import { Button } from "@/renderer/components/ui/button";
import { useFileAssets } from "@/renderer/hooks/use-files";
import { useNotes } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useSetTaskStatus, useTasks } from "@/renderer/hooks/use-tasks";
import {
  formatRelative,
  formatSize,
  greeting,
  todayLabel,
} from "@/renderer/lib/format";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

function startOfToday(): number {
  const now = new Date();
  now.setHours(0, 0, 0, 0);
  return Math.floor(now.getTime() / 1000);
}

const DAY_SECS = 86400;

function PriorityChip({ priority }: { priority: string }) {
  return (
    <span
      className={cn(
        "inline-flex h-4 items-center rounded-full px-1.5 text-[8.5px] font-bold",
        priorityTone[priority] ?? priorityTone.low,
      )}
    >
      {priority === "medium" ? "med" : priority}
    </span>
  );
}

function FocusItem({
  task,
  onToggle,
  trailing,
}: {
  task: Task;
  onToggle: () => void;
  trailing?: React.ReactNode;
}) {
  const blocked = task.status === "blocked";
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: input checkbox dirender kondisional di dalam label ini
    <label
      className={cn(
        "flex items-center gap-2 rounded-md px-1 py-1 hover:bg-secondary/50",
        blocked ? "cursor-not-allowed" : "cursor-pointer",
      )}
    >
      {blocked ? (
        // Transisi blocked → done ditolak backend — checkbox diganti penanda
        // non-interaktif agar tidak tampak bisa dicentang.
        <span
          className="flex size-[13px] shrink-0 items-center justify-center text-[10px] leading-none text-rose-300"
          title="Task blocked — buka blokirnya di board Scrum"
        >
          ⊘
        </span>
      ) : (
        <input
          type="checkbox"
          className="size-[13px] shrink-0 accent-foreground"
          checked={task.status === "done"}
          onChange={onToggle}
        />
      )}
      <span className="min-w-0 flex-1 truncate text-[11.5px] font-semibold">
        {task.title}
      </span>
      {trailing}
    </label>
  );
}

export function OverviewPage() {
  const notes = useNotes();
  const tasks = useTasks();
  const sprints = useSprints();
  const files = useFileAssets();
  const projects = useProjects();
  const setTaskStatus = useSetTaskStatus();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);

  const activeTasks = (tasks.data ?? []).filter(
    (task) => task.status !== "cancelled",
  );
  const doneTasks = activeTasks.filter((task) => task.status === "done");
  const openTasks = activeTasks.filter((task) => task.status !== "done");
  const percent = activeTasks.length
    ? Math.round((doneTasks.length / activeTasks.length) * 100)
    : 0;
  const triageCount = (tasks.data ?? []).filter(
    (task) => task.needsTriage,
  ).length;

  // Fokus berbasis due date — sesuai design 01-overview.
  const todayStart = startOfToday();
  const todayEnd = todayStart + DAY_SECS;
  const overdue = openTasks
    .filter((task) => task.dueDate !== null && task.dueDate < todayStart)
    .sort((a, b) => (a.dueDate ?? 0) - (b.dueDate ?? 0));
  const dueToday = openTasks.filter(
    (task) =>
      task.dueDate !== null &&
      task.dueDate >= todayStart &&
      task.dueDate < todayEnd,
  );
  const upcoming = openTasks
    .filter((task) => task.dueDate !== null && task.dueDate >= todayEnd)
    .sort((a, b) => (a.dueDate ?? 0) - (b.dueDate ?? 0))
    .slice(0, 4);
  const undated = openTasks
    .filter((task) => task.dueDate === null)
    .slice(0, Math.max(0, 4 - upcoming.length));

  const recentNotes = [...(notes.data ?? [])]
    .filter((note) => note.folder !== "Archive")
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 6);

  const recentFiles = [...(files.data ?? [])]
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 3);

  const activeSprints = (sprints.data ?? []).slice(0, 3);
  const backlogCount = activeTasks.filter(
    (task) => task.sprintId === null,
  ).length;

  // Aktivitas hari ini — diturunkan dari data yang ada.
  const activity = [
    ...doneTasks
      .filter((task) => task.updatedAt >= todayStart)
      .slice(0, 2)
      .map((task) => ({
        tone: "ok" as const,
        text: `${task.title} selesai`,
        time: new Date(task.updatedAt * 1000).toLocaleTimeString("id-ID", {
          hour: "2-digit",
          minute: "2-digit",
        }),
      })),
    ...overdue.slice(0, 1).map((task) => {
      const days = Math.max(
        1,
        Math.floor((todayStart - (task.dueDate ?? todayStart)) / DAY_SECS),
      );
      return {
        tone: "over" as const,
        text: `${task.title} terlambat ${days} hari`,
        time: "—",
      };
    }),
  ];

  const toggle = (task: Task) =>
    setTaskStatus.mutate({
      id: task.id,
      nextStatus: task.status === "done" ? "todo" : "done",
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            {todayLabel()}
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            {greeting()}
          </h1>
          <p className="mt-1.5 text-[12px] text-muted-foreground">
            {dueToday.length} tugas hari ini · {overdue.length} terlambat ·
            fokus {percent}%
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={() => openQuickAdd("task")}
          >
            <Zap className="size-3.5" /> Quick add
          </Button>
          <Button
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={() => openQuickAdd("task")}
          >
            <Plus className="size-3.5" /> Task
          </Button>
        </div>
      </header>

      {/* KPI — sesuai design: tanpa ikon, angka besar + label */}
      <section className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
        {[
          {
            label: "Notes",
            value: (notes.data ?? []).filter(
              (note) => note.folder !== "Archive",
            ).length,
          },
          { label: "Task terbuka", value: openTasks.length },
          { label: "Terlambat", value: overdue.length, danger: true },
          { label: "Perlu triage", value: triageCount },
        ].map((item) => (
          <div
            key={item.label}
            className="rounded-[10px] border border-border/70 bg-card/40 px-3.5 py-3"
          >
            <strong
              className={cn(
                "font-display text-2xl font-extrabold leading-none tracking-tight",
                item.danger && item.value > 0 && "text-rose-300",
              )}
            >
              {item.value}
            </strong>
            <span className="mt-1.5 block text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
              {item.label}
            </span>
          </div>
        ))}
      </section>

      {/* Fokus hari ini — 3 kolom berbasis due date */}
      <section className="rounded-[10px] border border-border/70 bg-card/40 px-3.5 py-3">
        <div className="mb-2.5 flex items-start justify-between gap-2">
          <div>
            <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
              Fokus hari ini
            </p>
            <h2 className="mt-1 text-[15px] font-extrabold">
              Yang benar-benar perlu dikerjakan
            </h2>
          </div>
          <span className="text-[10.5px] text-muted-foreground">
            berbasis due date
          </span>
        </div>
        <div className="grid gap-3 md:grid-cols-3">
          <div className="rounded-lg border border-rose-500/20 bg-rose-500/5 p-2.5">
            <div className="mb-1.5 flex items-center justify-between text-[10.5px] font-bold text-rose-300">
              <span>● Terlambat</span>
              <span>{overdue.length}</span>
            </div>
            {overdue.length === 0 ? (
              <p className="px-1 py-2 text-[10.5px] text-muted-foreground">
                Tidak ada — bagus!
              </p>
            ) : (
              overdue.slice(0, 3).map((task) => (
                <div key={task.id}>
                  <FocusItem task={task} onToggle={() => toggle(task)} />
                  <p className="pl-6 text-[9.5px] text-rose-300/80">
                    terlambat{" "}
                    {Math.max(
                      1,
                      Math.floor(
                        (todayStart - (task.dueDate ?? todayStart)) / DAY_SECS,
                      ),
                    )}{" "}
                    hari{task.owner ? ` · ${task.owner}` : ""}
                  </p>
                </div>
              ))
            )}
          </div>
          <div className="rounded-lg border border-amber-500/20 bg-amber-500/5 p-2.5">
            <div className="mb-1.5 flex items-center justify-between text-[10.5px] font-bold text-amber-300">
              <span>● Hari ini</span>
              <span>{dueToday.length}</span>
            </div>
            {dueToday.length === 0 ? (
              <p className="px-1 py-2 text-[10.5px] text-muted-foreground">
                Tidak ada jatuh tempo hari ini.
              </p>
            ) : (
              dueToday
                .slice(0, 4)
                .map((task) => (
                  <FocusItem
                    key={task.id}
                    task={task}
                    onToggle={() => toggle(task)}
                    trailing={<PriorityChip priority={task.priority} />}
                  />
                ))
            )}
          </div>
          <div className="rounded-lg border border-border/60 bg-secondary/20 p-2.5">
            <div className="mb-1.5 flex items-center justify-between text-[10.5px] font-bold text-muted-foreground">
              <span>● Berikutnya</span>
              <span>{upcoming.length + undated.length}</span>
            </div>
            {upcoming.length + undated.length === 0 ? (
              <p className="px-1 py-2 text-[10.5px] text-muted-foreground">
                Belum ada task berikutnya.
              </p>
            ) : (
              [...upcoming, ...undated].map((task) => (
                <FocusItem
                  key={task.id}
                  task={task}
                  onToggle={() => toggle(task)}
                  trailing={
                    task.dueDate ? (
                      <span className="text-[9.5px] text-muted-foreground">
                        {new Date(task.dueDate * 1000).getDate()}
                      </span>
                    ) : (
                      <PriorityChip priority={task.priority} />
                    )
                  }
                />
              ))
            )}
          </div>
        </div>
      </section>

      {/* Row 2 — 3 panel sesuai proporsi design */}
      <div className="grid min-h-0 flex-1 gap-3 xl:grid-cols-[1.35fr_1fr_1fr]">
        <article className="flex min-h-0 flex-col rounded-[10px] border border-border/70 bg-card/40 px-3.5 py-3">
          <div className="mb-2.5 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Knowledge base
              </p>
              <h2 className="mt-1 text-[15px] font-extrabold">Notes terbaru</h2>
            </div>
            <Button
              asChild
              size="sm"
              variant="outline"
              className="h-7 text-[10px]"
            >
              <Link to="/notes">
                Semua <ArrowUpRight className="size-3" />
              </Link>
            </Button>
          </div>
          {recentNotes.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-[12px] text-muted-foreground">
              Belum ada note.
            </p>
          ) : (
            <div className="grid gap-px overflow-y-auto">
              {recentNotes.map((note) => (
                <Link
                  key={note.id}
                  to={`/notes?note=${note.id}`}
                  className="flex items-start gap-2 rounded-lg px-1.5 py-[7px] transition-colors hover:bg-secondary/50"
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[11.5px] font-bold">
                      {note.title}
                    </div>
                    <div className="mt-[3px] flex items-center gap-1.5">
                      <span className="inline-flex h-4 shrink-0 items-center rounded-full bg-secondary px-1.5 text-[8.5px] font-bold text-muted-foreground">
                        {note.folder || "Inbox"}
                      </span>
                      <span className="truncate text-[10px] text-muted-foreground">
                        {note.body.slice(0, 64)}
                      </span>
                    </div>
                  </div>
                  <span className="shrink-0 text-[9.5px] text-muted-foreground">
                    {formatRelative(note.updatedAt)}
                  </span>
                </Link>
              ))}
            </div>
          )}
        </article>

        <article className="flex min-h-0 flex-col rounded-[10px] border border-border/70 bg-card/40 px-3.5 py-3">
          <div className="mb-2.5 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Team rhythm
              </p>
              <h2 className="mt-1 text-[15px] font-extrabold">Sprint</h2>
            </div>
            <Button
              asChild
              size="sm"
              variant="outline"
              className="h-7 text-[10px]"
            >
              <Link to="/scrum">Board</Link>
            </Button>
          </div>
          {activeSprints.length === 0 && backlogCount === 0 ? (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-[12px] text-muted-foreground">
              Belum ada sprint. Buat di halaman Scrum.
            </p>
          ) : (
            <div className="grid gap-3.5 overflow-y-auto">
              {activeSprints.map((sprint) => {
                const scoped = activeTasks.filter(
                  (task) => task.sprintId === sprint.id,
                );
                const done = scoped.filter(
                  (task) => task.status === "done",
                ).length;
                const sprintPercent = scoped.length
                  ? Math.round((done / scoped.length) * 100)
                  : 0;
                return (
                  <div key={sprint.id}>
                    <div className="flex items-center justify-between gap-2 text-[11px] font-bold">
                      <span className="truncate">{sprint.name}</span>
                      <span className="shrink-0 text-muted-foreground">
                        {sprintPercent}%
                      </span>
                    </div>
                    <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-secondary">
                      <div
                        className="h-full rounded-full bg-foreground transition-all"
                        style={{ width: `${sprintPercent}%` }}
                      />
                    </div>
                    <p className="mt-1 text-[10px] text-muted-foreground">
                      {done}/{scoped.length} task ·{" "}
                      {sprint.goal || "tanpa goal"}
                    </p>
                  </div>
                );
              })}
              <div>
                <div className="flex items-center justify-between gap-2 text-[11px] font-bold">
                  <span>Backlog</span>
                  <span className="shrink-0 text-muted-foreground">
                    {backlogCount}
                  </span>
                </div>
                <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-secondary">
                  <div
                    className="h-full rounded-full bg-foreground transition-all"
                    style={{
                      width: `${Math.min(100, backlogCount * 5)}%`,
                    }}
                  />
                </div>
                <p className="mt-1 text-[10px] text-muted-foreground">
                  belum masuk sprint
                </p>
              </div>
            </div>
          )}
        </article>

        <article className="flex min-h-0 flex-col rounded-[10px] border border-border/70 bg-card/40 px-3.5 py-3">
          <div className="mb-2.5 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Terhubung
              </p>
              <h2 className="mt-1 text-[15px] font-extrabold">Assistant</h2>
            </div>
            <Sparkles className="size-3.5 text-muted-foreground" />
          </div>
          <p className="text-[11.5px] leading-relaxed text-muted-foreground">
            {projects.data?.length ?? 0} project · {triageCount} item menunggu
            konteks. Assistant hanya menjawab dari sumber yang bisa dibuka.
          </p>
          <Button asChild size="sm" className="mt-3 h-8 w-full text-[10.5px]">
            <Link to="/assistant">Tanya assistant</Link>
          </Button>

          <div className="mt-3.5 border-t border-border/60 pt-3">
            <div className="mb-2 flex items-center justify-between text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
              <span>File terbaru</span>
              <Link to="/files" className="text-foreground">
                Semua
              </Link>
            </div>
            {recentFiles.length === 0 ? (
              <p className="text-[11px] text-muted-foreground">
                Belum ada file.
              </p>
            ) : (
              <div className="grid gap-1.5">
                {recentFiles.map((file) => (
                  <div
                    key={file.id}
                    className="flex items-center gap-[7px] text-[11px]"
                  >
                    <FileText className="size-3.5 shrink-0 text-muted-foreground" />
                    <span className="min-w-0 flex-1 truncate">{file.name}</span>
                    <span className="shrink-0 text-[9.5px] text-muted-foreground">
                      {formatSize(file.sizeBytes)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="mt-3 border-t border-border/60 pt-2.5">
            <p className="mb-[7px] text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
              Aktivitas hari ini
            </p>
            {activity.length === 0 ? (
              <p className="text-[10.5px] text-muted-foreground">
                Belum ada aktivitas.
              </p>
            ) : (
              <div className="grid gap-1.5 text-[10.5px] text-muted-foreground">
                {activity.map((item) => (
                  <div key={item.text} className="flex gap-1.5">
                    <span
                      className={cn(
                        item.tone === "ok"
                          ? "text-emerald-400"
                          : "text-rose-300",
                      )}
                    >
                      {item.tone === "ok" ? "✓" : "●"}
                    </span>
                    <span className="min-w-0 flex-1 truncate">{item.text}</span>
                    <span className="shrink-0 text-[9.5px]">{item.time}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        </article>
      </div>

      <footer className="flex flex-col justify-between gap-2 text-[10px] text-muted-foreground sm:flex-row">
        <span>Vestra · Local-first by design</span>
        <span className="flex items-center gap-1.5">
          <Check className="size-3 text-emerald-400" /> SQLite workspace
        </span>
      </footer>
    </div>
  );
}

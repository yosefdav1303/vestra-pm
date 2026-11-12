import {
  ArrowUpRight,
  Check,
  CircleDot,
  FileText,
  Flame,
  FolderOpen,
  Inbox,
  NotebookTabs,
  Plus,
  Sparkles,
} from "lucide-react";
import { Link } from "react-router-dom";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import { useFileAssets } from "@/renderer/hooks/use-files";
import { useNotes } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useSetTaskStatus, useTasks } from "@/renderer/hooks/use-tasks";
import { useWorkspace } from "@/renderer/hooks/use-workspace";
import {
  formatRelative,
  formatSize,
  greeting,
  todayLabel,
} from "@/renderer/lib/format";
import { useUiStore } from "@/renderer/stores/ui-store";

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

export function OverviewPage() {
  const workspace = useWorkspace();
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

  const focus = [...openTasks]
    .sort((a, b) => {
      const rank: Record<string, number> = {
        urgent: 0,
        high: 1,
        medium: 2,
        low: 3,
      };
      return (rank[a.priority] ?? 9) - (rank[b.priority] ?? 9);
    })
    .slice(0, 6);

  const recentNotes = [...(notes.data ?? [])]
    .filter((note) => note.folder !== "Archive")
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 5);

  const recentFiles = [...(files.data ?? [])]
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 4);

  const activeSprints = (sprints.data ?? []).slice(0, 3);

  return (
    <div className="grid gap-5">
      <section className="flex flex-col justify-between gap-4 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            {todayLabel()}
          </p>
          <h1 className="mt-1.5 font-display text-[clamp(26px,3vw,36px)] font-extrabold leading-tight tracking-tight">
            {greeting()}
          </h1>
          <p className="mt-2 max-w-xl text-[13px] leading-6 text-muted-foreground">
            Workspace lokal untuk note, sprint, file, dan ide di antaranya.
          </p>
        </div>
        <div className="flex items-center gap-3 rounded-[14px] border border-border/70 bg-card/40 px-3.5 py-3">
          <div className="grid size-9 place-items-center rounded-[11px] bg-amber-500/15 text-amber-300">
            <Flame className="size-4" />
          </div>
          <div>
            <div className="text-[11px] font-bold">
              {percent >= 60 ? "Ritme kerja terjaga" : "Mulai dari satu task"}
            </div>
            <div className="mt-0.5 text-[10px] text-muted-foreground">
              {workspace.data
                ? `SQLite v${workspace.data.schemaVersion}`
                : "menghubungkan…"}
            </div>
          </div>
        </div>
      </section>

      <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        {[
          {
            label: "Notes",
            value: (notes.data ?? []).filter(
              (note) => note.folder !== "Archive",
            ).length,
            icon: NotebookTabs,
          },
          { label: "Task terbuka", value: openTasks.length, icon: CircleDot },
          { label: "Perlu triage", value: triageCount, icon: Inbox },
          { label: "Files", value: files.data?.length ?? 0, icon: FolderOpen },
        ].map((item) => {
          const Icon = item.icon;
          return (
            <div
              key={item.label}
              className="rounded-xl border border-border/70 bg-card/40 px-4 py-3.5"
            >
              <div className="flex items-center justify-between">
                <strong className="font-display text-2xl font-extrabold leading-none tracking-tight">
                  {item.value}
                </strong>
                <Icon className="size-4 text-muted-foreground" />
              </div>
              <span className="mt-2 block text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                {item.label}
              </span>
            </div>
          );
        })}
      </section>

      <section className="grid gap-5 xl:grid-cols-12">
        <article className="relative overflow-hidden rounded-xl border border-border/70 bg-card/40 p-5 xl:col-span-4">
          <div className="absolute -right-16 -top-16 size-48 rounded-full bg-secondary/60 blur-3xl" />
          <div className="relative flex items-start justify-between gap-4">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Fokus hari ini
              </p>
              <h2 className="mt-1.5 text-[17px] font-extrabold">
                Beri ruang untuk kerja dalam.
              </h2>
              <p className="mt-2 max-w-[190px] text-[11px] leading-5 text-muted-foreground">
                {doneTasks.length} dari {activeTasks.length || 0} task selesai.
              </p>
            </div>
            <div
              className="relative grid size-[104px] shrink-0 place-items-center rounded-full"
              style={{
                background: `conic-gradient(var(--foreground) ${percent}%, #3f3f46 0)`,
              }}
            >
              <div className="absolute inset-2 rounded-full bg-card" />
              <div className="relative text-center">
                <div className="font-display text-[19px] font-extrabold leading-none">
                  {percent}%
                </div>
                <div className="mt-1 text-[8.5px] font-bold uppercase tracking-[0.12em] text-muted-foreground">
                  fokus
                </div>
              </div>
            </div>
          </div>
          {activeTasks.length === 0 ? (
            <Button
              size="sm"
              className="relative mt-5 w-full"
              onClick={() => openQuickAdd("task")}
            >
              <Plus className="size-4" /> Buat task pertama
            </Button>
          ) : null}
        </article>

        <article className="rounded-xl border border-border/70 bg-card/40 p-5 xl:col-span-8">
          <div className="mb-3.5 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Focus list
              </p>
              <h2 className="mt-1 text-[17px] font-extrabold">
                Prioritas hari ini
              </h2>
            </div>
            <Button
              asChild
              size="sm"
              variant="outline"
              className="h-8 text-[10.5px] font-bold"
            >
              <Link to="/scrum">
                Kelola <ArrowUpRight className="size-3.5" />
              </Link>
            </Button>
          </div>

          {focus.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-[12px] text-muted-foreground">
              Belum ada task terbuka. Quick add → Task untuk mulai.
            </p>
          ) : (
            <div className="grid gap-1">
              {focus.map((task) => (
                <label
                  key={task.id}
                  className="flex min-h-[40px] cursor-pointer items-center gap-2.5 rounded-[10px] px-2 py-1.5 transition-colors hover:bg-secondary/50"
                >
                  <input
                    type="checkbox"
                    className="size-[15px] accent-foreground"
                    checked={task.status === "done"}
                    onChange={() =>
                      setTaskStatus.mutate({
                        id: task.id,
                        nextStatus: task.status === "done" ? "todo" : "done",
                      })
                    }
                  />
                  <span className="min-w-0 flex-1 truncate text-[12px] font-semibold">
                    {task.title}
                  </span>
                  {task.needsTriage ? (
                    <Badge
                      variant="outline"
                      className="h-5 shrink-0 text-[9px]"
                    >
                      Inbox
                    </Badge>
                  ) : null}
                  <span
                    className={`shrink-0 rounded-full px-2 py-0.5 text-[9.5px] font-bold ${
                      priorityTone[task.priority] ?? priorityTone.low
                    }`}
                  >
                    {task.priority}
                  </span>
                </label>
              ))}
            </div>
          )}
        </article>
      </section>

      <section className="grid gap-5 xl:grid-cols-12">
        <article className="rounded-xl border border-border/70 bg-card/40 p-5 xl:col-span-5">
          <div className="mb-4 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Knowledge base
              </p>
              <h2 className="mt-1 text-[17px] font-extrabold">Notes terbaru</h2>
            </div>
            <Button
              asChild
              size="sm"
              variant="outline"
              className="h-8 text-[10.5px] font-bold"
            >
              <Link to="/notes">
                Semua <ArrowUpRight className="size-3.5" />
              </Link>
            </Button>
          </div>
          {recentNotes.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-[12px] text-muted-foreground">
              Belum ada note.
            </p>
          ) : (
            <div className="space-y-1">
              {recentNotes.map((note) => (
                <Link
                  key={note.id}
                  to={`/notes?note=${note.id}`}
                  className="block rounded-[10px] px-2.5 py-2 transition-colors hover:bg-secondary/50"
                >
                  <div className="flex items-center justify-between gap-3">
                    <span className="truncate text-[11.5px] font-bold">
                      {note.title}
                    </span>
                    <span className="shrink-0 text-[10px] text-muted-foreground">
                      {formatRelative(note.updatedAt)}
                    </span>
                  </div>
                  <div className="mt-1 flex items-center gap-1.5">
                    <span className="rounded-full bg-secondary px-1.5 py-0.5 text-[9px] font-bold text-muted-foreground">
                      {note.folder || "Inbox"}
                    </span>
                    <span className="truncate text-[10px] text-muted-foreground">
                      {note.body.slice(0, 64)}
                    </span>
                  </div>
                </Link>
              ))}
            </div>
          )}
        </article>

        <article className="rounded-xl border border-border/70 bg-card/40 p-5 xl:col-span-4">
          <div className="mb-4 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Team rhythm
              </p>
              <h2 className="mt-1 text-[17px] font-extrabold">Sprint</h2>
            </div>
            <Button
              asChild
              size="sm"
              variant="outline"
              className="h-8 text-[10.5px] font-bold"
            >
              <Link to="/scrum">Board</Link>
            </Button>
          </div>
          {activeSprints.length === 0 ? (
            <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-[12px] text-muted-foreground">
              Belum ada sprint. Buat di halaman Scrum.
            </p>
          ) : (
            <div className="grid gap-3">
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
            </div>
          )}
        </article>

        <article className="rounded-xl border border-border/70 bg-card/40 p-5 xl:col-span-3">
          <div className="mb-4 flex items-start justify-between gap-3">
            <div>
              <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Terhubung
              </p>
              <h2 className="mt-1 text-[17px] font-extrabold">Assistant</h2>
            </div>
            <Sparkles className="size-4 text-muted-foreground" />
          </div>
          <p className="text-[11.5px] leading-5 text-muted-foreground">
            {projects.data?.length ?? 0} project · {triageCount} item menunggu
            konteks.
          </p>
          <Button asChild size="sm" className="mt-4 w-full">
            <Link to="/assistant">Tanya assistant</Link>
          </Button>

          <div className="mt-5 border-t border-border/60 pt-4">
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
              <div className="space-y-1.5">
                {recentFiles.map((file) => (
                  <div
                    key={file.id}
                    className="flex items-center gap-2 text-[11px]"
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
        </article>
      </section>

      <footer className="flex flex-col justify-between gap-2 py-2 text-[10px] text-muted-foreground sm:flex-row">
        <span>Vestra · Local-first by design</span>
        <span className="flex items-center gap-1.5">
          <Check className="size-3 text-emerald-400" /> SQLite workspace
        </span>
      </footer>
    </div>
  );
}

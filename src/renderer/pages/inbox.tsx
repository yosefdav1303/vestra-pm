import {
  ArrowRight,
  Check,
  Inbox as InboxIcon,
  Loader2,
  Trash2,
  X,
} from "lucide-react";
import { useState } from "react";
import { Button } from "@/renderer/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useArchiveTask,
  useDismissTask,
  useTasks,
  useTriageTask,
} from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import { useUiStore } from "@/renderer/stores/ui-store";

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

/**
 * Legacy menaruh task ke `projects[0]` tanpa bertanya. Di sini pengguna
 * memilih project dan sprint sendiri sebelum task keluar dari Inbox.
 */
export function InboxPage() {
  const tasks = useTasks();
  const projects = useProjects();
  const sprints = useSprints();
  const triage = useTriageTask();
  const archive = useArchiveTask();
  const dismiss = useDismissTask();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);

  const [choices, setChoices] = useState<
    Record<number, { project: string; sprint: string }>
  >({});

  const pending = (tasks.data ?? [])
    .filter((task) => task.needsTriage)
    .sort((a, b) => b.updatedAt - a.updatedAt);

  const readChoice = (id: number) =>
    choices[id] ?? { project: "none", sprint: "none" };

  const updateChoice = (
    id: number,
    patch: Partial<{ project: string; sprint: string }>,
  ) => {
    setChoices((current) => ({
      ...current,
      [id]: { ...readChoice(id), ...patch },
    }));
  };

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Triage queue
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Inbox
          </h1>
          <p className="mt-1.5 max-w-xl text-[12px] leading-6 text-muted-foreground">
            Item di sini belum punya konteks. Pilih project dan sprint supaya
            task masuk ke board yang tepat.
          </p>
        </div>
        <Button
          variant="outline"
          size="sm"
          className="h-9 text-[11.5px]"
          onClick={() => openQuickAdd("task")}
        >
          <InboxIcon className="size-3.5" /> Tambah task
        </Button>
      </header>

      <section className="flex items-center gap-3 rounded-xl border border-border/70 bg-card/40 px-4 py-3">
        <div className="grid size-9 place-items-center rounded-[10px] bg-amber-500/15 text-amber-300">
          <InboxIcon className="size-4" />
        </div>
        <div>
          <p className="text-[12px] font-bold">
            {pending.length} item menunggu triage
          </p>
          <p className="text-[10.5px] text-muted-foreground">
            Task baru dari Quick add dan note yang dikonversi masuk ke sini.
          </p>
        </div>
      </section>

      {tasks.isPending ? (
        <p className="rounded-xl border border-dashed border-border/70 px-4 py-10 text-center text-[12px] text-muted-foreground">
          Memuat inbox…
        </p>
      ) : pending.length === 0 ? (
        <div className="rounded-xl border border-dashed border-border/70 px-4 py-14 text-center">
          <Check className="mx-auto size-6 text-emerald-400" />
          <p className="mt-2 text-[13px] font-bold">Inbox bersih</p>
          <p className="mt-1 text-[11.5px] text-muted-foreground">
            Semua task sudah punya project atau sprint.
          </p>
        </div>
      ) : (
        <div className="grid gap-2.5">
          {pending.map((task) => {
            const choice = readChoice(task.id);
            return (
              <article
                key={task.id}
                className="rounded-xl border border-border/70 bg-card/40 p-3.5"
              >
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <p className="truncate text-[12.5px] font-bold">
                        {task.title}
                      </p>
                      <span
                        className={`shrink-0 rounded-full px-1.5 py-0.5 text-[8.5px] font-bold ${
                          priorityTone[task.priority] ?? priorityTone.low
                        }`}
                      >
                        {task.priority}
                      </span>
                    </div>
                    {task.description ? (
                      <p className="mt-1 line-clamp-2 text-[11px] leading-5 text-muted-foreground">
                        {task.description}
                      </p>
                    ) : null}
                    <p className="mt-1 text-[9.5px] text-muted-foreground">
                      {task.status.replace("_", " ")} ·{" "}
                      {formatRelative(task.updatedAt)}
                    </p>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-7 text-[10px]"
                      onClick={() => archive.mutate(task.id)}
                    >
                      <X className="size-3" /> Arsipkan
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-7 text-[10px]"
                      onClick={() => dismiss.mutate(task.id)}
                    >
                      <Trash2 className="size-3" /> Buang
                    </Button>
                  </div>
                </div>

                <div className="mt-3 flex flex-wrap items-end gap-2 border-t border-border/50 pt-2.5">
                  <div className="min-w-[150px] flex-1">
                    <p className="mb-1 text-[9px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                      Project
                    </p>
                    <Select
                      value={choice.project}
                      onValueChange={(value) =>
                        updateChoice(task.id, { project: value })
                      }
                    >
                      <SelectTrigger className="h-8 text-[11px]">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="none">Tanpa project</SelectItem>
                        {projects.data?.map((project) => (
                          <SelectItem
                            key={project.id}
                            value={String(project.id)}
                          >
                            {project.name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>

                  <div className="min-w-[150px] flex-1">
                    <p className="mb-1 text-[9px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                      Sprint
                    </p>
                    <Select
                      value={choice.sprint}
                      onValueChange={(value) =>
                        updateChoice(task.id, { sprint: value })
                      }
                    >
                      <SelectTrigger className="h-8 text-[11px]">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="none">Tanpa sprint</SelectItem>
                        {sprints.data?.map((sprint) => (
                          <SelectItem key={sprint.id} value={String(sprint.id)}>
                            {sprint.name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>

                  <Button
                    size="sm"
                    className="h-8 text-[10.5px]"
                    disabled={triage.isPending}
                    onClick={() =>
                      triage.mutate({
                        id: task.id,
                        projectId:
                          choice.project === "none"
                            ? null
                            : Number(choice.project),
                        sprintId:
                          choice.sprint === "none"
                            ? null
                            : Number(choice.sprint),
                      })
                    }
                  >
                    {triage.isPending ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <ArrowRight className="size-3" />
                    )}
                    Triage
                  </Button>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <p className="text-[10px] text-muted-foreground">
        Arsipkan → status cancelled dan bisa dipulihkan dari Archive. Buang →
        hanya mengisi dismissed_at, task tetap ada di board.
      </p>
    </div>
  );
}

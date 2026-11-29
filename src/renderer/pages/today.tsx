import { CalendarClock, Inbox, Plus, Timer } from "lucide-react";
import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { PageHeader } from "@/renderer/components/app/page-header";
import { TaskRow } from "@/renderer/components/app/task-row";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Button } from "@/renderer/components/ui/button";
import { useProjects } from "@/renderer/hooks/use-projects";
import {
  useSetTaskStatus,
  useTasks,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import { todayLabel } from "@/renderer/lib/format";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { bucketTasks, DAY_SECS, dayStart } from "@/renderer/lib/planning";
import { taskUpdateInput } from "@/renderer/lib/task-utils";
import { useFocusStore } from "@/renderer/stores/focus-store";
import { useUiStore } from "@/renderer/stores/ui-store";

export function TodayPage() {
  const tasks = useTasks();
  const projects = useProjects();
  const setStatus = useSetTaskStatus();
  const updateTask = useUpdateTask();
  const navigate = useNavigate();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const [openId, setOpenId] = useState<number | null>(null);

  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );

  const all = tasks.data ?? [];
  const buckets = useMemo(() => bucketTasks(tasks.data ?? []), [tasks.data]);
  const start = dayStart();
  const doneToday = all.filter(
    (task) =>
      task.status === "done" &&
      task.completedAt !== null &&
      task.completedAt >= start,
  );
  const inProgress = buckets.unscheduled.filter(
    (task) => task.status === "in_progress",
  );
  const planned = buckets.overdue.length + buckets.today.length;
  const triage = all.filter((task) => task.needsTriage).length;

  // Jatuh tempo disimpan di tengah hari supaya tidak bergeser lintas zona waktu.
  const moveTo = (task: Task, offsetDays: number) =>
    updateTask.mutate({
      id: task.id,
      input: taskUpdateInput(task, {
        dueDate: start + offsetDays * DAY_SECS + DAY_SECS / 2,
      }),
    });

  const startFocus = (task: Task) => {
    const focus = useFocusStore.getState();
    focus.setTask({ id: task.id, title: task.title });
    if (!focus.running) focus.start();
    navigate("/focus");
  };

  const section = (
    label: string,
    items: Task[],
    tone: string,
    action: (task: Task) => { label: string; run: () => void } | null,
  ) =>
    items.length === 0 ? null : (
      <section>
        <h2
          className={`mb-1 px-2.5 text-[10px] font-bold uppercase tracking-[0.12em] ${tone}`}
        >
          {label} · {items.length}
        </h2>
        <div className="rounded-xl border border-border/70 bg-card/40 p-1">
          {items.map((task) => {
            const extra = action(task);
            return (
              <TaskRow
                key={task.id}
                task={task}
                projectName={
                  task.projectId ? projectName.get(task.projectId) : undefined
                }
                onOpen={() => setOpenId(task.id)}
                onComplete={() =>
                  setStatus.mutate({ id: task.id, nextStatus: "done" })
                }
                onFocus={() => startFocus(task)}
                extra={
                  extra ? (
                    <button
                      type="button"
                      onClick={extra.run}
                      className="shrink-0 rounded-md border border-border px-1.5 py-0.5 text-[9.5px] font-bold text-muted-foreground hover:bg-secondary hover:text-foreground"
                    >
                      {extra.label}
                    </button>
                  ) : null
                }
              />
            );
          })}
        </div>
      </section>
    );

  const openTask = all.find((task) => task.id === openId);
  const empty =
    planned === 0 && inProgress.length === 0 && doneToday.length === 0;

  return (
    <div className="grid gap-4">
      <PageHeader
        eyebrow={todayLabel()}
        title="Hari Ini"
        description={`${planned} task direncanakan, ${doneToday.length} selesai hari ini.`}
        actions={
          <>
            <Button
              variant="outline"
              size="sm"
              className="h-8 text-[10.5px]"
              onClick={() => navigate("/focus")}
            >
              <Timer className="size-3.5" /> Focus
            </Button>
            <Button
              size="sm"
              className="h-8 text-[10.5px]"
              onClick={() => openQuickAdd("task")}
            >
              <Plus className="size-3.5" /> Task baru
            </Button>
          </>
        }
      />

      {triage > 0 ? (
        <button
          type="button"
          onClick={() => navigate("/inbox")}
          className="flex items-center gap-2.5 rounded-xl border border-border/70 bg-card/40 px-3.5 py-2.5 text-left text-[12px] hover:bg-card"
        >
          <Inbox className="size-4 text-muted-foreground" />
          <span className="flex-1">{triage} item menunggu triage di Inbox</span>
          <span className="text-[10.5px] font-bold text-muted-foreground">
            Triage sekarang
          </span>
        </button>
      ) : null}

      {tasks.isPending ? (
        <p className="py-10 text-center text-[11.5px] text-muted-foreground">
          Memuat task…
        </p>
      ) : empty ? (
        <div className="rounded-xl border border-dashed border-border/70 px-4 py-14 text-center">
          <CalendarClock className="mx-auto size-6 text-muted-foreground" />
          <p className="mt-2 text-[13px] font-bold">
            Tidak ada yang jatuh tempo hari ini
          </p>
          <p className="mt-1 text-[11.5px] text-muted-foreground">
            Beri jatuh tempo pada task dari Tasks atau Calendar supaya muncul di
            sini.
          </p>
        </div>
      ) : (
        <div className="grid gap-4">
          {section("Terlambat", buckets.overdue, "text-red-300", (task) => ({
            label: "Ke hari ini",
            run: () => moveTo(task, 0),
          }))}
          {section(
            "Jatuh tempo hari ini",
            buckets.today,
            "text-amber-300",
            (task) => ({ label: "Besok", run: () => moveTo(task, 1) }),
          )}
          {section(
            "Sedang dikerjakan, tanpa jatuh tempo",
            inProgress,
            "text-muted-foreground",
            (task) => ({ label: "Hari ini", run: () => moveTo(task, 0) }),
          )}
          {section(
            "Selesai hari ini",
            doneToday,
            "text-emerald-300",
            () => null,
          )}
        </div>
      )}

      {buckets.upcoming.length > 0 ? (
        <section>
          <h2 className="mb-1 px-2.5 text-[10px] font-bold uppercase tracking-[0.12em] text-muted-foreground">
            Berikutnya · {buckets.upcoming.length}
          </h2>
          <div className="rounded-xl border border-border/70 bg-card/40 p-1">
            {buckets.upcoming.slice(0, 8).map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                projectName={
                  task.projectId ? projectName.get(task.projectId) : undefined
                }
                onOpen={() => setOpenId(task.id)}
                onComplete={() =>
                  setStatus.mutate({ id: task.id, nextStatus: "done" })
                }
              />
            ))}
          </div>
        </section>
      ) : null}

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

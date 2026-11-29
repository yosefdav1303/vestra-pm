import { ChevronLeft, ChevronRight, Plus } from "lucide-react";
import { useMemo, useState } from "react";
import { PageHeader } from "@/renderer/components/app/page-header";
import { TaskRow } from "@/renderer/components/app/task-row";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Button } from "@/renderer/components/ui/button";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useSetTaskStatus,
  useTasks,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayKey, dayStart, monthGrid } from "@/renderer/lib/planning";
import { STATUS_DOT, taskUpdateInput } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const WEEKDAYS = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];

export function CalendarPage() {
  const tasks = useTasks();
  const sprints = useSprints();
  const projects = useProjects();
  const updateTask = useUpdateTask();
  const setStatus = useSetTaskStatus();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);

  const now = new Date();
  const todayKey = dayKey(dayStart(now));
  const [cursor, setCursor] = useState({
    year: now.getFullYear(),
    month: now.getMonth(),
  });
  const [selected, setSelected] = useState(todayKey);
  const [openId, setOpenId] = useState<number | null>(null);
  const [dropKey, setDropKey] = useState<string | null>(null);

  const cells = useMemo(
    () => monthGrid(cursor.year, cursor.month),
    [cursor.year, cursor.month],
  );

  const live = useMemo(
    () => (tasks.data ?? []).filter((task) => task.status !== "cancelled"),
    [tasks.data],
  );

  const byDay = useMemo(() => {
    const map = new Map<string, Task[]>();
    for (const task of live) {
      if (task.dueDate === null) continue;
      const key = dayKey(task.dueDate);
      const list = map.get(key);
      if (list) list.push(task);
      else map.set(key, [task]);
    }
    return map;
  }, [live]);

  const sprintEnds = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const sprint of sprints.data ?? []) {
      if (sprint.endsAt === null) continue;
      const key = dayKey(sprint.endsAt);
      map.set(key, [...(map.get(key) ?? []), sprint.name]);
    }
    return map;
  }, [sprints.data]);

  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );

  const shift = (delta: number) => {
    const date = new Date(cursor.year, cursor.month + delta, 1);
    setCursor({ year: date.getFullYear(), month: date.getMonth() });
  };

  const moveTask = (taskId: number, unix: number) => {
    const task = live.find((item) => item.id === taskId);
    if (!task) return;
    const dueDate = unix + DAY_SECS / 2;
    if (task.dueDate !== null && dayKey(task.dueDate) === dayKey(dueDate))
      return;
    updateTask.mutate({
      id: task.id,
      input: taskUpdateInput(task, { dueDate }),
    });
  };

  const title = new Date(cursor.year, cursor.month, 1).toLocaleDateString(
    "id-ID",
    { month: "long", year: "numeric" },
  );
  const selectedTasks = byDay.get(selected) ?? [];
  const selectedSprints = sprintEnds.get(selected) ?? [];
  const unscheduled = live.filter(
    (task) => task.dueDate === null && task.status !== "done",
  );
  const openTask = live.find((task) => task.id === openId);
  const selectedLabel = new Date(`${selected}T12:00:00`).toLocaleDateString(
    "id-ID",
    { weekday: "long", day: "numeric", month: "long" },
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <PageHeader
        eyebrow="Kerja"
        title="Calendar"
        description="Task tampil pada tanggal jatuh temponya. Seret task ke tanggal lain untuk menjadwal ulang."
        actions={
          <>
            <Button
              variant="outline"
              size="icon"
              className="size-8"
              aria-label="Bulan sebelumnya"
              onClick={() => shift(-1)}
            >
              <ChevronLeft className="size-3.5" />
            </Button>
            <span className="min-w-[130px] text-center text-[12.5px] font-bold capitalize">
              {title}
            </span>
            <Button
              variant="outline"
              size="icon"
              className="size-8"
              aria-label="Bulan berikutnya"
              onClick={() => shift(1)}
            >
              <ChevronRight className="size-3.5" />
            </Button>
            <Button
              variant="outline"
              size="sm"
              className="h-8 text-[10.5px]"
              onClick={() => {
                setCursor({ year: now.getFullYear(), month: now.getMonth() });
                setSelected(todayKey);
              }}
            >
              Hari ini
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

      <div className="grid min-h-0 flex-1 gap-3.5 xl:grid-cols-[minmax(0,1fr)_300px]">
        <div className="flex min-h-[520px] flex-col overflow-hidden rounded-xl border border-border/70">
          <div className="grid grid-cols-7 border-b border-border/60 bg-card/40">
            {WEEKDAYS.map((day) => (
              <div
                key={day}
                className="px-2 py-1.5 text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground"
              >
                {day}
              </div>
            ))}
          </div>
          <div className="grid flex-1 grid-cols-7 grid-rows-6">
            {cells.map((cell) => {
              const items = byDay.get(cell.key) ?? [];
              const ends = sprintEnds.get(cell.key) ?? [];
              return (
                // biome-ignore lint/a11y/noStaticElementInteractions: sel hanya target drop; pemilihan tanggal lewat tombol di dalamnya
                <div
                  key={cell.key}
                  onDragOver={(event) => {
                    event.preventDefault();
                    setDropKey(cell.key);
                  }}
                  onDragLeave={() =>
                    setDropKey((key) => (key === cell.key ? null : key))
                  }
                  onDrop={(event) => {
                    event.preventDefault();
                    setDropKey(null);
                    const id = Number(event.dataTransfer.getData("text/plain"));
                    if (id) moveTask(id, cell.unix);
                  }}
                  className={cn(
                    "flex min-h-0 flex-col gap-0.5 overflow-hidden border-b border-r border-border/40 p-1",
                    !cell.inMonth && "bg-black/20",
                    cell.key === selected && "bg-secondary/40",
                    dropKey === cell.key && "bg-sky-500/10",
                  )}
                >
                  <button
                    type="button"
                    onClick={() => setSelected(cell.key)}
                    aria-label={`Pilih tanggal ${cell.key}`}
                    aria-pressed={cell.key === selected}
                    className={cn(
                      "grid size-5 shrink-0 place-items-center rounded-full text-[10.5px] font-bold",
                      cell.key === todayKey
                        ? "bg-foreground text-background"
                        : cell.inMonth
                          ? "text-foreground hover:bg-secondary"
                          : "text-muted-foreground/50 hover:bg-secondary",
                    )}
                  >
                    {cell.day}
                  </button>
                  {ends.map((name) => (
                    <span
                      key={name}
                      className="truncate rounded bg-emerald-500/15 px-1 text-[9.5px] font-bold text-emerald-300"
                    >
                      {name} berakhir
                    </span>
                  ))}
                  {items.slice(0, 3).map((task) => (
                    <button
                      key={task.id}
                      type="button"
                      draggable
                      onDragStart={(event) => {
                        // WebKit (Tauri) butuh setData agar drag benar-benar dimulai.
                        event.dataTransfer.setData(
                          "text/plain",
                          String(task.id),
                        );
                        event.dataTransfer.effectAllowed = "move";
                      }}
                      onClick={() => {
                        setSelected(cell.key);
                        setOpenId(task.id);
                      }}
                      className={cn(
                        "flex items-center gap-1 truncate rounded bg-secondary/70 px-1 py-0.5 text-left text-[10px] font-medium hover:bg-secondary",
                        task.status === "done" &&
                          "text-muted-foreground line-through",
                      )}
                    >
                      <span
                        className={cn(
                          "size-1.5 shrink-0 rounded-full",
                          STATUS_DOT[task.status],
                        )}
                      />
                      <span className="truncate">{task.title}</span>
                    </button>
                  ))}
                  {items.length > 3 ? (
                    <button
                      type="button"
                      onClick={() => setSelected(cell.key)}
                      className="text-left text-[9.5px] font-bold text-muted-foreground hover:text-foreground"
                    >
                      +{items.length - 3} lagi
                    </button>
                  ) : null}
                </div>
              );
            })}
          </div>
        </div>

        <aside className="flex min-h-0 flex-col gap-3.5 overflow-y-auto">
          <section className="rounded-xl border border-border/70 bg-card/40 p-3">
            <h2 className="text-[12.5px] font-bold capitalize">
              {selectedLabel}
            </h2>
            <p className="mt-0.5 text-[10.5px] text-muted-foreground">
              {selectedTasks.length} task
              {selectedSprints.length > 0
                ? ` · ${selectedSprints.join(", ")} berakhir`
                : ""}
            </p>
            <div className="mt-2">
              {selectedTasks.length === 0 ? (
                <p className="py-4 text-center text-[11px] text-muted-foreground">
                  Tidak ada task di tanggal ini.
                </p>
              ) : (
                selectedTasks.map((task) => (
                  <TaskRow
                    key={task.id}
                    task={task}
                    projectName={
                      task.projectId
                        ? projectName.get(task.projectId)
                        : undefined
                    }
                    onOpen={() => setOpenId(task.id)}
                    onComplete={() =>
                      setStatus.mutate({ id: task.id, nextStatus: "done" })
                    }
                    className="px-1"
                  />
                ))
              )}
            </div>
          </section>

          <section className="rounded-xl border border-border/70 bg-card/40 p-3">
            <h2 className="text-[12.5px] font-bold">Belum dijadwalkan</h2>
            <p className="mt-0.5 text-[10.5px] text-muted-foreground">
              Seret ke tanggal, atau klik untuk menjadwal ke tanggal terpilih.
            </p>
            <div className="mt-2 grid gap-1">
              {unscheduled.length === 0 ? (
                <p className="py-4 text-center text-[11px] text-muted-foreground">
                  Semua task terbuka sudah punya jatuh tempo.
                </p>
              ) : (
                unscheduled.slice(0, 30).map((task) => (
                  <button
                    key={task.id}
                    type="button"
                    draggable
                    onDragStart={(event) => {
                      event.dataTransfer.setData("text/plain", String(task.id));
                      event.dataTransfer.effectAllowed = "move";
                    }}
                    onClick={() =>
                      moveTask(
                        task.id,
                        Math.floor(
                          new Date(`${selected}T00:00:00`).getTime() / 1000,
                        ),
                      )
                    }
                    className="flex items-center gap-1.5 truncate rounded-md border border-border/60 px-2 py-1.5 text-left text-[11px] font-medium hover:bg-secondary"
                  >
                    <span
                      className={cn(
                        "size-1.5 shrink-0 rounded-full",
                        STATUS_DOT[task.status],
                      )}
                    />
                    <span className="truncate">{task.title}</span>
                  </button>
                ))
              )}
            </div>
          </section>
        </aside>
      </div>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

import { ChevronLeft, ChevronRight } from "lucide-react";
import { useMemo, useState } from "react";
import { PageHeader } from "@/renderer/components/app/page-header";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Button } from "@/renderer/components/ui/button";
import { Input } from "@/renderer/components/ui/input";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSetSprintDates, useSprints } from "@/renderer/hooks/use-sprints";
import { useTasks } from "@/renderer/hooks/use-tasks";
import type { Task } from "@/renderer/lib/ipc/schemas";
import {
  DAY_SECS,
  dateInputToUnix,
  dayStart,
  formatDay,
  unixToDateInput,
} from "@/renderer/lib/planning";
import { STATUS_DOT } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

const DAYS = 42;
const LABEL_WIDTH = 190;

export function TimelinePage() {
  const tasks = useTasks();
  const sprints = useSprints();
  const projects = useProjects();
  const setDates = useSetSprintDates();
  const [offset, setOffset] = useState(0);
  const [openId, setOpenId] = useState<number | null>(null);

  // Rentang 6 minggu, mulai Senin seminggu sebelum minggu ini.
  const rangeStart = useMemo(() => {
    const now = new Date();
    const monday = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() - ((now.getDay() + 6) % 7) - 7 + offset * 7,
    );
    return dayStart(monday);
  }, [offset]);
  // Hari dihitung lewat kalender, bukan kelipatan 86.400 detik, supaya
  // pergantian jam musim (DST) tidak menggeser kolom.
  const dayAt = (index: number) => {
    const base = new Date(rangeStart * 1000);
    return new Date(
      base.getFullYear(),
      base.getMonth(),
      base.getDate() + index,
    );
  };
  const rangeEnd = dayStart(dayAt(DAYS));
  const today = dayStart();

  const position = (unix: number) =>
    (Math.round((dayStart(new Date(unix * 1000)) - rangeStart) / DAY_SECS) /
      DAYS) *
    100;
  const dayWidth = 100 / DAYS;

  const days = Array.from({ length: DAYS }, (_, index) => {
    const date = dayAt(index);
    return { index, date, unix: dayStart(date) };
  });

  const live = (tasks.data ?? []).filter((task) => task.status !== "cancelled");
  const rows = useMemo(() => {
    const dated = (tasks.data ?? []).filter(
      (task) => task.status !== "cancelled" && task.dueDate !== null,
    );
    const groups: Array<{ id: number | null; name: string; items: Task[] }> = (
      projects.data ?? []
    ).map((project) => ({
      id: project.id,
      name: project.name,
      items: dated.filter((task) => task.projectId === project.id),
    }));
    const known = new Set(groups.map((group) => group.id));
    groups.push({
      id: null,
      name: "Tanpa project",
      items: dated.filter(
        (task) => task.projectId === null || !known.has(task.projectId),
      ),
    });
    return groups.filter((group) => group.items.length > 0);
  }, [tasks.data, projects.data]);

  const grid = (
    <div className="pointer-events-none absolute inset-0">
      {days.map((day) => (
        <div
          key={day.index}
          style={{ left: `${day.index * dayWidth}%`, width: `${dayWidth}%` }}
          className={cn(
            "absolute inset-y-0 border-l border-border/25",
            day.date.getDay() === 1 && "border-border/60",
            (day.date.getDay() === 0 || day.date.getDay() === 6) &&
              "bg-black/20",
            day.unix === today && "bg-amber-400/10",
          )}
        />
      ))}
    </div>
  );

  const openTask = live.find((task) => task.id === openId);
  const sprintList = sprints.data ?? [];

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <PageHeader
        eyebrow="Kerja"
        title="Timeline"
        description="Sprint tampil sebagai batang, task sebagai titik pada jatuh temponya. Isi tanggal sprint di kolom kiri."
        actions={
          <>
            <Button
              variant="outline"
              size="icon"
              className="size-8"
              aria-label="Mundur satu minggu"
              onClick={() => setOffset((value) => value - 1)}
            >
              <ChevronLeft className="size-3.5" />
            </Button>
            <span className="min-w-[150px] text-center text-[12px] font-bold">
              {formatDay(rangeStart)} – {formatDay(dayStart(dayAt(DAYS - 1)))}
            </span>
            <Button
              variant="outline"
              size="icon"
              className="size-8"
              aria-label="Maju satu minggu"
              onClick={() => setOffset((value) => value + 1)}
            >
              <ChevronRight className="size-3.5" />
            </Button>
            <Button
              variant="outline"
              size="sm"
              className="h-8 text-[10.5px]"
              onClick={() => setOffset(0)}
            >
              Minggu ini
            </Button>
          </>
        }
      />

      <div className="min-h-0 flex-1 overflow-auto rounded-xl border border-border/70">
        <div className="min-w-[980px]">
          <div className="sticky top-0 z-10 flex border-b border-border/60 bg-[#111113]">
            <div
              style={{ width: LABEL_WIDTH }}
              className="shrink-0 px-3 py-2 text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground"
            >
              Baris
            </div>
            <div className="relative h-9 flex-1">
              {days.map((day) => (
                <div
                  key={day.index}
                  style={{
                    left: `${day.index * dayWidth}%`,
                    width: `${dayWidth}%`,
                  }}
                  className={cn(
                    "absolute inset-y-0 grid place-items-center text-[9px] font-bold",
                    day.unix === today
                      ? "text-amber-300"
                      : "text-muted-foreground",
                  )}
                >
                  {day.date.getDay() === 1 || day.unix === today
                    ? day.date.getDate()
                    : ""}
                </div>
              ))}
            </div>
          </div>

          <div className="border-b border-border/60 bg-card/40 px-3 py-1.5 text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
            Sprint · {sprintList.length}
          </div>
          {sprintList.length === 0 ? (
            <p className="px-3 py-5 text-[11.5px] text-muted-foreground">
              Belum ada sprint. Buat sprint dari halaman Scrum.
            </p>
          ) : null}
          {sprintList.map((sprint) => {
            const visible =
              sprint.startsAt !== null &&
              sprint.endsAt !== null &&
              sprint.endsAt >= rangeStart &&
              sprint.startsAt < rangeEnd;
            const left =
              sprint.startsAt === null
                ? 0
                : Math.max(0, position(sprint.startsAt));
            const right =
              sprint.endsAt === null
                ? 0
                : Math.min(100, position(sprint.endsAt) + dayWidth);
            return (
              <div key={sprint.id} className="flex border-b border-border/40">
                <div
                  style={{ width: LABEL_WIDTH }}
                  className="shrink-0 px-3 py-2"
                >
                  <div className="truncate text-[11.5px] font-bold">
                    {sprint.name}
                  </div>
                  <div className="mt-1 flex items-center gap-1">
                    <Input
                      type="date"
                      aria-label={`Mulai ${sprint.name}`}
                      value={unixToDateInput(sprint.startsAt)}
                      onChange={(event) =>
                        setDates.mutate({
                          id: sprint.id,
                          startsAt: dateInputToUnix(event.target.value),
                          endsAt: sprint.endsAt,
                        })
                      }
                      className="h-6 w-[82px] px-1 text-[9.5px] [&::-webkit-calendar-picker-indicator]:hidden"
                    />
                    <Input
                      type="date"
                      aria-label={`Selesai ${sprint.name}`}
                      value={unixToDateInput(sprint.endsAt)}
                      onChange={(event) =>
                        setDates.mutate({
                          id: sprint.id,
                          startsAt: sprint.startsAt,
                          endsAt: dateInputToUnix(event.target.value),
                        })
                      }
                      className="h-6 w-[82px] px-1 text-[9.5px] [&::-webkit-calendar-picker-indicator]:hidden"
                    />
                  </div>
                </div>
                <div className="relative min-h-[52px] flex-1">
                  {grid}
                  {visible ? (
                    <div
                      style={{ left: `${left}%`, width: `${right - left}%` }}
                      className="absolute top-1/2 h-6 -translate-y-1/2 truncate rounded-md bg-emerald-500/25 px-2 text-[10px] font-bold leading-6 text-emerald-200 ring-1 ring-emerald-400/40"
                    >
                      {sprint.name}
                    </div>
                  ) : sprint.startsAt === null || sprint.endsAt === null ? (
                    <span className="absolute left-3 top-1/2 -translate-y-1/2 text-[10.5px] text-muted-foreground">
                      Isi tanggal mulai dan selesai untuk menampilkan batang.
                    </span>
                  ) : null}
                </div>
              </div>
            );
          })}

          <div className="border-b border-border/60 bg-card/40 px-3 py-1.5 text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
            Task berjatuh tempo
          </div>
          {rows.length === 0 ? (
            <p className="px-3 py-5 text-[11.5px] text-muted-foreground">
              Belum ada task dengan jatuh tempo.
            </p>
          ) : null}
          {rows.map((row) => (
            <div
              key={row.id ?? "none"}
              className="flex border-b border-border/40"
            >
              <div
                style={{ width: LABEL_WIDTH }}
                className="shrink-0 px-3 py-2"
              >
                <div className="truncate text-[11.5px] font-bold">
                  {row.name}
                </div>
                <div className="text-[10px] text-muted-foreground">
                  {row.items.length} task
                </div>
              </div>
              <div
                className="relative flex-1"
                style={{
                  minHeight:
                    Math.max(
                      1,
                      row.items.filter(
                        (task) =>
                          (task.dueDate ?? 0) >= rangeStart &&
                          (task.dueDate ?? 0) < rangeEnd,
                      ).length,
                    ) *
                      24 +
                    12,
                }}
              >
                {grid}
                {row.items
                  .filter(
                    (task) =>
                      (task.dueDate ?? 0) >= rangeStart &&
                      (task.dueDate ?? 0) < rangeEnd,
                  )
                  .sort((a, b) => (a.dueDate ?? 0) - (b.dueDate ?? 0))
                  .map((task, index) => {
                    const at = position(task.dueDate ?? rangeStart);
                    const flip = at > 70;
                    return (
                      <button
                        key={task.id}
                        type="button"
                        onClick={() => setOpenId(task.id)}
                        style={{
                          top: 6 + index * 24,
                          ...(flip
                            ? { right: `${100 - at - dayWidth}%` }
                            : { left: `${at}%` }),
                        }}
                        className={cn(
                          "absolute flex h-5 max-w-[260px] items-center gap-1.5 rounded-full bg-secondary px-2 text-[10px] font-medium hover:bg-zinc-700",
                          flip && "flex-row-reverse",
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
                    );
                  })}
              </div>
            </div>
          ))}
        </div>
      </div>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

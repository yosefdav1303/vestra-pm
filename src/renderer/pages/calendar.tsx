import { ChevronLeft, ChevronRight, Repeat2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import { Input } from "@/renderer/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { useTasks, useUpdateTaskSchedule } from "@/renderer/hooks/use-tasks";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

function startOfDay(date: Date) {
  const copy = new Date(date);
  copy.setHours(0, 0, 0, 0);
  return copy;
}

function addDays(date: Date, days: number) {
  const copy = new Date(date);
  copy.setDate(copy.getDate() + days);
  return copy;
}

function weekStart(offset: number) {
  const today = startOfDay(new Date());
  const monday = addDays(today, -((today.getDay() + 6) % 7));
  return addDays(monday, offset * 7);
}

function inputDate(timestamp: number | null) {
  if (!timestamp) return "";
  const date = new Date(timestamp * 1000);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function timestampFromInput(value: string) {
  return value
    ? Math.floor(new Date(`${value}T12:00:00`).getTime() / 1000)
    : null;
}

function dayEnd(startSeconds: number) {
  const end = new Date(startSeconds * 1000);
  end.setDate(end.getDate() + 1);
  return Math.floor(end.getTime() / 1000);
}

function validDateInput(value: string) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const timestamp = timestampFromInput(value);
  return timestamp !== null && inputDate(timestamp) === value;
}

function DateTextInput({
  value,
  disabled,
  onCommit,
}: {
  value: number | null;
  disabled?: boolean;
  onCommit: (value: string) => void;
}) {
  const [text, setText] = useState(inputDate(value));

  useEffect(() => {
    setText(inputDate(value));
  }, [value]);

  const commit = () => {
    if (validDateInput(text)) {
      onCommit(text);
    } else {
      setText(inputDate(value));
    }
  };

  return (
    <Input
      value={text}
      placeholder="YYYY-MM-DD"
      className="h-8 text-xs"
      disabled={disabled}
      onChange={(event) => setText(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          commit();
        }
      }}
    />
  );
}

function TaskChip({
  task,
  selected,
  onSelect,
}: {
  task: Task;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      className={cn(
        "w-full rounded-lg px-2 py-1.5 text-left text-xs font-bold",
        priorityTone[task.priority] ?? priorityTone.low,
        task.status === "done" && "opacity-55 line-through",
        selected && "ring-2 ring-foreground/70",
      )}
      title={task.description || task.title}
      onClick={onSelect}
    >
      <div className="flex items-center gap-1.5">
        {task.recurrence !== "none" ? (
          <Repeat2 className="size-3 shrink-0" />
        ) : null}
        <span className="truncate">{task.title}</span>
      </div>
    </button>
  );
}

function ScheduleControls({ task }: { task: Task }) {
  const updateSchedule = useUpdateTaskSchedule();
  return (
    <div className="mt-2 grid grid-cols-[1fr_104px] gap-1.5">
      <DateTextInput
        value={task.dueAt}
        disabled={updateSchedule.isPending}
        onCommit={(value) =>
          updateSchedule.mutate({
            id: task.id,
            dueAt: timestampFromInput(value),
            recurrence: task.recurrence,
          })
        }
      />
      <Select
        value={task.recurrence}
        disabled={updateSchedule.isPending}
        onValueChange={(value) =>
          updateSchedule.mutate({
            id: task.id,
            dueAt: task.dueAt,
            recurrence: value as "none" | "daily" | "weekly",
          })
        }
      >
        <SelectTrigger className="h-8 text-xs">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="none">once</SelectItem>
          <SelectItem value="daily">daily</SelectItem>
          <SelectItem value="weekly">weekly</SelectItem>
        </SelectContent>
      </Select>
    </div>
  );
}

export function CalendarPage() {
  const tasks = useTasks();
  const [offset, setOffset] = useState(0);
  const [selectedTaskId, setSelectedTaskId] = useState<number | null>(null);
  const start = weekStart(offset);
  const days = Array.from({ length: 7 }, (_, index) => addDays(start, index));
  const activeTasks = useMemo(
    () =>
      (tasks.data ?? []).filter(
        (task) =>
          task.status !== "cancelled" &&
          (!task.needsTriage || task.dueAt !== null),
      ),
    [tasks.data],
  );
  const unscheduled = activeTasks.filter(
    (task) => !task.dueAt && task.status !== "done",
  );
  const selectedTask = activeTasks.find((task) => task.id === selectedTaskId);
  const end = addDays(start, 7);
  const endLabel = addDays(end, -1).toLocaleDateString("id-ID", {
    day: "numeric",
    month: "short",
  });

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
            {start.toLocaleDateString("id-ID", {
              month: "long",
              year: "numeric",
            })}
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Calendar
          </h1>
          <p className="mt-1.5 text-sm text-muted-foreground">
            Deadline, recurring task, dan task tanpa tanggal dalam satu view.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="icon"
            className="size-9"
            onClick={() => setOffset(offset - 1)}
          >
            <ChevronLeft className="size-4" />
          </Button>
          <Button
            variant="outline"
            size="sm"
            className="h-9 text-xs"
            onClick={() => setOffset(0)}
          >
            Minggu ini
          </Button>
          <Button
            variant="outline"
            size="icon"
            className="size-9"
            onClick={() => setOffset(offset + 1)}
          >
            <ChevronRight className="size-4" />
          </Button>
        </div>
      </header>

      <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_280px]">
        <section className="overflow-hidden rounded-xl border border-border/70 bg-card/40">
          <div className="grid grid-cols-7 border-b border-border/70 bg-secondary/40">
            {days.map((day) => (
              <div
                key={day.toISOString()}
                className="border-r border-border/60 px-2 py-2 text-center last:border-r-0"
              >
                <div className="text-xs font-bold uppercase text-muted-foreground">
                  {day.toLocaleDateString("id-ID", { weekday: "short" })}
                </div>
                <div className="mt-0.5 text-sm font-extrabold">
                  {day.getDate()}
                </div>
              </div>
            ))}
          </div>
          <div className="grid min-h-[520px] grid-cols-7">
            {days.map((day) => {
              const from = Math.floor(startOfDay(day).getTime() / 1000);
              const to = dayEnd(from);
              const dayTasks = activeTasks
                .filter(
                  (task) =>
                    task.dueAt !== null &&
                    task.dueAt >= from &&
                    task.dueAt < to,
                )
                .sort((a, b) => (a.dueAt ?? 0) - (b.dueAt ?? 0));
              const isToday =
                inputDate(from) === inputDate(Math.floor(Date.now() / 1000));
              return (
                <div
                  key={day.toISOString()}
                  className={cn(
                    "min-w-0 border-r border-border/60 p-2 last:border-r-0",
                    isToday && "bg-secondary/35",
                  )}
                >
                  {dayTasks.length === 0 ? (
                    <p className="pt-4 text-center text-xs text-muted-foreground">
                      —
                    </p>
                  ) : (
                    <div className="grid gap-1.5">
                      {dayTasks.map((task) => (
                        <TaskChip
                          key={task.id}
                          task={task}
                          selected={task.id === selectedTaskId}
                          onSelect={() => setSelectedTaskId(task.id)}
                        />
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </section>

        <aside className="rounded-xl border border-border/70 bg-card/40 p-4">
          <div className="flex items-start justify-between gap-3">
            <div>
              <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Unscheduled
              </p>
              <h2 className="mt-1 text-[17px] font-extrabold">Perlu tanggal</h2>
            </div>
            <Badge variant="outline" className="h-5 text-xs">
              {unscheduled.length}
            </Badge>
          </div>
          <p className="mt-2 text-xs leading-5 text-muted-foreground">
            Klik task di kalender atau pilih tanggal untuk menjadwalkan.
            Recurring dibuat ulang otomatis saat task selesai.
          </p>
          {selectedTask ? (
            <div className="mt-3 rounded-lg border border-foreground/25 bg-secondary/35 p-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="truncate text-xs font-bold">
                  {selectedTask.title}
                </span>
                <span
                  className={cn(
                    "shrink-0 rounded-full px-1.5 py-0.5 text-[10px] font-bold",
                    priorityTone[selectedTask.priority] ?? priorityTone.low,
                  )}
                >
                  {selectedTask.priority}
                </span>
              </div>
              <ScheduleControls task={selectedTask} />
            </div>
          ) : null}
          <div className="mt-3 grid gap-2">
            {unscheduled.length === 0 ? (
              <p className="rounded-lg border border-dashed border-border/70 px-3 py-6 text-center text-sm text-muted-foreground">
                Semua task aktif sudah punya tanggal.
              </p>
            ) : (
              unscheduled.slice(0, 8).map((task) => (
                <div
                  key={task.id}
                  className="rounded-lg border border-border/60 bg-background/30 p-2.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate text-xs font-bold">
                      {task.title}
                    </span>
                    <span
                      className={cn(
                        "shrink-0 rounded-full px-1.5 py-0.5 text-[10px] font-bold",
                        priorityTone[task.priority] ?? priorityTone.low,
                      )}
                    >
                      {task.priority}
                    </span>
                  </div>
                  <ScheduleControls task={task} />
                </div>
              ))
            )}
          </div>
          <div className="mt-4 border-t border-border/60 pt-3 text-xs text-muted-foreground">
            Week:{" "}
            {start.toLocaleDateString("id-ID", {
              day: "numeric",
              month: "short",
            })}{" "}
            — {endLabel}
          </div>
        </aside>
      </div>
    </div>
  );
}

import { useQueryClient } from "@tanstack/react-query";
import { Pause, Play, RotateCcw, SkipForward } from "lucide-react";
import { useEffect, useMemo } from "react";
import { PageHeader } from "@/renderer/components/app/page-header";
import { Button } from "@/renderer/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { useFocusSessions } from "@/renderer/hooks/use-focus-sessions";
import { useFocusTicker } from "@/renderer/hooks/use-focus-ticker";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import {
  focusStats,
  formatDuration,
  formatTimer,
} from "@/renderer/lib/planning";
import { queryKeys } from "@/renderer/lib/query/keys";
import { cn } from "@/renderer/lib/utils";
import {
  FOCUS_RECORDED_EVENT,
  focusDisplay,
  focusTotal,
  useFocusStore,
} from "@/renderer/stores/focus-store";

const PRESETS = [
  { focus: 25, rest: 5 },
  { focus: 50, rest: 10 },
  { focus: 90, rest: 15 },
];

export function FocusPage() {
  const focus = useFocusStore();
  const remaining = useFocusTicker();
  const sessions = useFocusSessions();
  const tasks = useTasks();
  const queryClient = useQueryClient();

  useEffect(() => {
    const refresh = () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.focusSessions });
    window.addEventListener(FOCUS_RECORDED_EVENT, refresh);
    // Sesi yang dicatat dari jendela notch tiba lewat event storage.
    window.addEventListener("storage", refresh);
    return () => {
      window.removeEventListener(FOCUS_RECORDED_EVENT, refresh);
      window.removeEventListener("storage", refresh);
    };
  }, [queryClient]);

  const stats = useMemo(() => focusStats(sessions.data ?? []), [sessions.data]);
  const openTasks = (tasks.data ?? []).filter(
    (task) => task.status !== "done" && task.status !== "cancelled",
  );
  const taskTitle = useMemo(
    () => new Map((tasks.data ?? []).map((task) => [task.id, task.title])),
    [tasks.data],
  );

  const total = focusTotal(focus);
  const shown = focus.running ? remaining : focusDisplay(focus);
  const progress = Math.min(1, Math.max(0, 1 - shown / total));
  const radius = 92;
  const circumference = 2 * Math.PI * radius;
  const peak = Math.max(1, ...stats.week.map((day) => day.seconds));

  return (
    <div className="grid gap-4">
      <PageHeader
        eyebrow="Kerja"
        title="Focus"
        description="Timer ini sama dengan yang ada di Notch. Sesi fokus yang selesai tercatat di SQLite lokal."
      />

      <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <section className="flex flex-col items-center gap-4 rounded-xl border border-border/70 bg-card/40 p-6">
          <div className="relative grid size-[220px] place-items-center">
            <svg
              viewBox="0 0 200 200"
              className="absolute inset-0 -rotate-90"
              aria-hidden="true"
            >
              <circle
                cx="100"
                cy="100"
                r={radius}
                fill="none"
                strokeWidth="8"
                className="stroke-secondary"
              />
              <circle
                cx="100"
                cy="100"
                r={radius}
                fill="none"
                strokeWidth="8"
                strokeLinecap="round"
                strokeDasharray={circumference}
                strokeDashoffset={circumference * (1 - progress)}
                className={cn(
                  "transition-[stroke-dashoffset] duration-1000 ease-linear",
                  focus.phase === "focus"
                    ? "stroke-amber-400"
                    : "stroke-emerald-400",
                )}
              />
            </svg>
            <div className="text-center">
              <div className="font-display text-[44px] font-extrabold tabular-nums tracking-tight">
                {formatTimer(shown)}
              </div>
              <div className="text-[10.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                {focus.phase === "focus" ? "Fokus" : "Istirahat"}
                {focus.running
                  ? ""
                  : focus.pausedRemaining !== null
                    ? " · dijeda"
                    : " · siap"}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <Button
              className="h-9 min-w-[110px] text-[12px] font-bold"
              onClick={focus.toggle}
            >
              {focus.running ? (
                <>
                  <Pause className="size-4" /> Jeda
                </>
              ) : (
                <>
                  <Play className="size-4" /> Mulai
                </>
              )}
            </Button>
            <Button
              variant="outline"
              size="icon"
              className="size-9"
              aria-label="Lewati fase"
              onClick={focus.skip}
            >
              <SkipForward className="size-4" />
            </Button>
            <Button
              variant="outline"
              size="icon"
              className="size-9"
              aria-label="Reset timer"
              onClick={focus.reset}
            >
              <RotateCcw className="size-4" />
            </Button>
          </div>

          <div className="flex items-center gap-1.5">
            {PRESETS.map((preset) => {
              const active =
                focus.focusSeconds === preset.focus * 60 &&
                focus.breakSeconds === preset.rest * 60;
              return (
                <button
                  key={preset.focus}
                  type="button"
                  aria-pressed={active}
                  onClick={() => focus.setPreset(preset.focus, preset.rest)}
                  className={cn(
                    "rounded-full px-2.5 py-1 text-[10.5px] font-bold transition-colors",
                    active
                      ? "bg-foreground text-background"
                      : "bg-secondary text-muted-foreground hover:text-foreground",
                  )}
                >
                  {preset.focus} / {preset.rest}
                </button>
              );
            })}
          </div>

          <div className="w-full max-w-[380px]">
            <label
              htmlFor="focus-task"
              className="mb-1 block text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground"
            >
              Sedang dikerjakan
            </label>
            <Select
              value={
                focus.taskId !== null &&
                openTasks.some((task) => task.id === focus.taskId)
                  ? String(focus.taskId)
                  : "none"
              }
              onValueChange={(value) => {
                const task = openTasks.find(
                  (item) => item.id === Number(value),
                );
                focus.setTask(task ? { id: task.id, title: task.title } : null);
              }}
            >
              <SelectTrigger id="focus-task" className="h-9 w-full text-[12px]">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="none">Sesi bebas (tanpa task)</SelectItem>
                {openTasks.map((task) => (
                  <SelectItem key={task.id} value={String(task.id)}>
                    {task.title}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        </section>

        <div className="grid content-start gap-4">
          <section className="grid grid-cols-3 gap-3">
            {[
              { label: "Hari ini", value: formatDuration(stats.todaySeconds) },
              { label: "Sesi hari ini", value: String(stats.todayCount) },
              { label: "Streak", value: `${stats.streak} hari` },
            ].map((item) => (
              <div
                key={item.label}
                className="rounded-xl border border-border/70 bg-card/40 p-3"
              >
                <div className="text-[9.5px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                  {item.label}
                </div>
                <div className="mt-1 font-display text-[22px] font-extrabold tabular-nums">
                  {item.value}
                </div>
              </div>
            ))}
          </section>

          <section className="rounded-xl border border-border/70 bg-card/40 p-4">
            <div className="flex items-baseline justify-between">
              <h2 className="text-[12.5px] font-bold">7 hari terakhir</h2>
              <span className="text-[10.5px] text-muted-foreground">
                total {formatDuration(stats.totalSeconds)}
              </span>
            </div>
            <div className="mt-3 flex h-[110px] items-end gap-2">
              {stats.week.map((day) => (
                <div
                  key={day.key}
                  className="flex flex-1 flex-col items-center gap-1"
                >
                  <span className="text-[9px] tabular-nums text-muted-foreground">
                    {day.seconds ? formatDuration(day.seconds) : ""}
                  </span>
                  <div
                    style={{
                      height: `${Math.max(3, (day.seconds / peak) * 72)}px`,
                    }}
                    className={cn(
                      "w-full rounded-md",
                      day.seconds ? "bg-amber-400" : "bg-secondary",
                    )}
                  />
                  <span className="text-[9.5px] font-bold text-muted-foreground">
                    {new Date(day.unix * 1000).toLocaleDateString("id-ID", {
                      weekday: "short",
                    })}
                  </span>
                </div>
              ))}
            </div>
          </section>

          <section className="rounded-xl border border-border/70 bg-card/40 p-4">
            <h2 className="text-[12.5px] font-bold">Sesi terakhir</h2>
            <div className="mt-2 grid gap-1">
              {sessions.error ? (
                <p className="py-3 text-[11.5px] text-destructive">
                  {sessions.error.message}
                </p>
              ) : (sessions.data ?? []).length === 0 ? (
                <p className="py-3 text-[11.5px] text-muted-foreground">
                  Belum ada sesi. Sesi tercatat saat fase fokus selesai atau
                  dilewati setelah minimal 1 menit.
                </p>
              ) : (
                (sessions.data ?? []).slice(0, 8).map((session) => (
                  <div
                    key={session.id}
                    className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11.5px] hover:bg-secondary/50"
                  >
                    <span className="size-1.5 rounded-full bg-amber-400" />
                    <span className="min-w-0 flex-1 truncate font-medium">
                      {session.taskId
                        ? (taskTitle.get(session.taskId) ?? "Task dihapus")
                        : "Sesi bebas"}
                    </span>
                    <span className="tabular-nums text-muted-foreground">
                      {formatDuration(session.seconds)}
                    </span>
                    <span className="w-[90px] text-right text-[10.5px] text-muted-foreground">
                      {formatRelative(session.startedAt)}
                    </span>
                  </div>
                ))
              )}
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}

import { useQueryClient } from "@tanstack/react-query";
import { Pause, Play, RotateCcw, SkipForward, SquareCheck } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Pick } from "@/renderer/components/app/pick";
import { Crumbs } from "@/renderer/components/app/topbar";
import { useFocusSessions } from "@/renderer/hooks/use-focus-sessions";
import { useFocusTicker } from "@/renderer/hooks/use-focus-ticker";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { dateLocale, days, t } from "@/renderer/lib/i18n";
import {
  dayKey,
  dayStart,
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
  const [custom, setCustom] = useState({
    focus: String(Math.round(focus.focusSeconds / 60)),
    rest: String(Math.round(focus.breakSeconds / 60)),
  });
  useEffect(() => {
    setCustom({
      focus: String(Math.round(focus.focusSeconds / 60)),
      rest: String(Math.round(focus.breakSeconds / 60)),
    });
  }, [focus.focusSeconds, focus.breakSeconds]);

  const [editingTime, setEditingTime] = useState(false);
  const applyCustom = () => {
    const clamp = (text: string, fallback: number) => {
      const value = Math.round(Number(text));
      return Number.isFinite(value) && value > 0
        ? Math.min(240, Math.max(1, value))
        : fallback;
    };
    const shownFocus = Math.round(focus.focusSeconds / 60);
    const shownRest = Math.round(focus.breakSeconds / 60);
    const minutes = clamp(custom.focus, shownFocus);
    const rest = clamp(custom.rest, shownRest);
    setCustom({ focus: String(minutes), rest: String(rest) });
    // Kolom yang tidak diubah mempertahankan detik yang diatur lewat lingkaran.
    if (minutes !== shownFocus || rest !== shownRest) {
      focus.setPreset(
        minutes === shownFocus ? focus.focusSeconds / 60 : minutes,
        rest === shownRest ? focus.breakSeconds / 60 : rest,
      );
    }
  };
  // Lingkaran menerima "25", "25:30", atau "1:05:00" (jam:menit:detik).
  const [timeText, setTimeText] = useState("");
  const applyTime = () => {
    const parts = timeText
      .trim()
      .split(":")
      .map((part) => Number(part));
    if (
      parts.length === 0 ||
      parts.length > 3 ||
      parts.some((part) => !Number.isFinite(part) || part < 0)
    )
      return;
    const total =
      parts.length === 1
        ? parts[0] * 60
        : parts.reduce((sum, part) => sum * 60 + part, 0);
    const clamped = Math.min(240 * 60, Math.max(5, Math.round(total)));
    if (focus.phase === "focus")
      focus.setPreset(clamped / 60, focus.breakSeconds / 60);
    else focus.setPreset(focus.focusSeconds / 60, clamped / 60);
  };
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
  const circumference = 2 * Math.PI * 46;
  const list = sessions.data ?? [];
  const todayKey = dayKey(dayStart());
  const weekKeys = new Set(stats.week.map((day) => day.key));
  const weekSessions = list.filter((item) =>
    weekKeys.has(dayKey(item.startedAt)),
  );
  const weekSeconds = stats.week.reduce((sum, day) => sum + day.seconds, 0);
  const perDayCount = stats.week.map(
    (day) => list.filter((item) => dayKey(item.startedAt) === day.key).length,
  );
  const peak = Math.max(4, ...perDayCount);
  const perTask = useMemo(() => {
    const map = new Map<number | null, number>();
    for (const item of sessions.data ?? [])
      map.set(item.taskId, (map.get(item.taskId) ?? 0) + item.seconds);
    return [...map.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6);
  }, [sessions.data]);
  const taskPeak = Math.max(1, ...perTask.map(([, seconds]) => seconds));
  const accent = focus.phase === "focus" ? "var(--amber)" : "var(--ok)";
  const selectedTask =
    focus.taskId !== null && openTasks.some((task) => task.id === focus.taskId)
      ? String(focus.taskId)
      : "none";

  return (
    <div className="focus-grid">
      <Crumbs items={["Work", "Focus"]} />
      <div className="card col focus-main">
        <span className={cn("chip", focus.phase === "focus" ? "a" : "g")}>
          {t("Session")} {focus.rounds + 1} ·{" "}
          {focus.phase === "focus" ? t("focus") : t("break")}
          {focus.running
            ? ""
            : focus.pausedRemaining !== null
              ? t(" · paused")
              : t(" · ready")}
        </span>
        <div className="focus-ring">
          <svg viewBox="0 0 100 100" aria-hidden="true">
            <circle
              cx="50"
              cy="50"
              r="46"
              fill="none"
              stroke="oklch(0.269 0 0)"
              strokeWidth="3"
            />
            <circle
              cx="50"
              cy="50"
              r="46"
              fill="none"
              stroke={accent}
              strokeWidth="3"
              strokeLinecap="round"
              strokeDasharray={circumference}
              strokeDashoffset={circumference * (1 - progress)}
            />
          </svg>
          <div style={{ textAlign: "center" }}>
            {editingTime ? (
              <input
                className="display focus-time focus-edit"
                type="text"
                inputMode="numeric"
                // biome-ignore lint/a11y/noAutofocus: opens on click
                autoFocus
                aria-label={t("Time for this session, minutes:seconds")}
                value={timeText}
                onFocus={(event) => event.currentTarget.select()}
                onChange={(event) =>
                  setTimeText(event.target.value.replace(/[^0-9:]/g, ""))
                }
                onBlur={() => {
                  applyTime();
                  setEditingTime(false);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") event.currentTarget.blur();
                  if (event.key === "Escape") setEditingTime(false);
                }}
              />
            ) : (
              <button
                type="button"
                className="display focus-time"
                title={t("Click to set the time")}
                onClick={() => {
                  setTimeText(formatTimer(total));
                  setEditingTime(true);
                }}
              >
                {formatTimer(shown)}
              </button>
            )}
            <div className="mut" style={{ marginTop: 6 }}>
              {editingTime
                ? t("minutes:seconds · Enter to save")
                : `${t("of")} ${formatTimer(total)}`}
            </div>
          </div>
        </div>
        <div className="card row focus-task sel-wrap">
          <SquareCheck className="mut" />
          <Pick
            aria-label={t("Task to focus on")}
            value={selectedTask}
            onChange={(event) => {
              const task = openTasks.find(
                (item) => item.id === Number(event.target.value),
              );
              focus.setTask(task ? { id: task.id, title: task.title } : null);
            }}
          >
            <option value="none">{t("No task")}</option>
            {openTasks.map((task) => (
              <option key={task.id} value={task.id}>
                {task.title}
              </option>
            ))}
          </Pick>
        </div>
        <div className="row">
          <button
            type="button"
            className="btn"
            style={{ height: 36 }}
            onClick={focus.reset}
          >
            <RotateCcw />
            Reset
          </button>
          <button
            type="button"
            className="btn p"
            style={{ height: 36, padding: "0 22px" }}
            onClick={focus.toggle}
          >
            {focus.running ? <Pause /> : <Play />}
            {focus.running
              ? t("Pause")
              : focus.pausedRemaining !== null
                ? t("Resume")
                : t("Start")}
          </button>
          <button
            type="button"
            className="btn"
            style={{ height: 36 }}
            onClick={focus.skip}
          >
            <SkipForward />
            {focus.phase === "focus" ? t("Skip to break") : t("Skip break")}
          </button>
        </div>
        <div className="row note" style={{ gap: 14 }}>
          {PRESETS.map((preset) => {
            const active =
              focus.focusSeconds === preset.focus * 60 &&
              focus.breakSeconds === preset.rest * 60;
            return (
              <button
                key={preset.focus}
                type="button"
                className={cn("preset", active && "on")}
                aria-pressed={active}
                onClick={() => focus.setPreset(preset.focus, preset.rest)}
              >
                {t("Focus")} {preset.focus}
                {t("m · Break")} {preset.rest}m
              </button>
            );
          })}
        </div>
        <form
          className="row focus-custom"
          noValidate
          onSubmit={(event) => {
            event.preventDefault();
            applyCustom();
          }}
        >
          <label htmlFor="focus-minutes">{t("Focus")}</label>
          <input
            id="focus-minutes"
            type="number"
            min={1}
            max={240}
            value={custom.focus}
            onChange={(event) =>
              setCustom({ ...custom, focus: event.target.value })
            }
            onBlur={applyCustom}
          />
          <label htmlFor="break-minutes">{t("min · Break")}</label>
          <input
            id="break-minutes"
            type="number"
            min={1}
            max={240}
            value={custom.rest}
            onChange={(event) =>
              setCustom({ ...custom, rest: event.target.value })
            }
            onBlur={applyCustom}
          />
          <span>{t("min")}</span>
          <button type="submit" hidden />
        </form>
      </div>

      <div className="col" style={{ gap: 16, minHeight: 0 }}>
        <div className="focus-stats">
          <div className="card pad">
            <div className="eyebrow">{t("Today")}</div>
            <div className="display stat">
              {formatDuration(stats.todaySeconds)}
            </div>
            <div className="note">
              {stats.todayCount} {t("sessions")}
            </div>
          </div>
          <div className="card pad">
            <div className="eyebrow">{t("This week")}</div>
            <div className="display stat">{formatDuration(weekSeconds)}</div>
            <div className="note">
              {weekSessions.length} {t("sessions")}
            </div>
          </div>
          <div className="card pad">
            <div className="eyebrow">Streak</div>
            <div className="display stat">{days(stats.streak)}</div>
            <div className="note">
              total {formatDuration(stats.totalSeconds)}
            </div>
          </div>
        </div>
        <div className="card pad">
          <div className="row">
            <h2 className="h2">{t("Last 7 days")}</h2>
            <span className="sp note">{t("sessions per day · target 4")}</span>
          </div>
          <div className="row focus-chart">
            {stats.week.map((day, index) => (
              <div
                key={day.key}
                title={t(
                  "{0} sessions · {1}",
                  perDayCount[index],
                  formatDuration(day.seconds),
                )}
                style={{
                  height: `${(perDayCount[index] / peak) * 100}%`,
                  background:
                    day.key === todayKey
                      ? "var(--amber)"
                      : "oklch(0.83 0.14 84 / 35%)",
                }}
              />
            ))}
          </div>
          <div className="row note" style={{ gap: 14, marginTop: 6 }}>
            {stats.week.map((day) => (
              <span key={day.key} style={{ flex: 1, textAlign: "center" }}>
                {new Date(day.unix * 1000).toLocaleDateString(dateLocale(), {
                  weekday: "short",
                })}
              </span>
            ))}
          </div>
        </div>
        <div className="card pad col grow focus-tasks">
          <h2 className="h2" style={{ marginBottom: 6 }}>
            {t("Focus by task")}
          </h2>
          {sessions.error ? (
            <p className="red">{sessions.error.message}</p>
          ) : perTask.length === 0 ? (
            <p className="note">
              {t(
                "No sessions yet. Finish one focus session to start tracking.",
              )}
            </p>
          ) : (
            perTask.map(([taskId, seconds]) => (
              <div key={taskId ?? 0} className="lr" style={{ padding: 0 }}>
                <span className="grow trunc">
                  {taskId === null
                    ? t("No task")
                    : (taskTitle.get(taskId) ?? t("Deleted task"))}
                </span>
                <div
                  className={cn("bar", taskId !== null && "a")}
                  style={{ width: 140 }}
                >
                  <i
                    style={{
                      width: `${(seconds / taskPeak) * 100}%`,
                      background: taskId === null ? "var(--dim)" : undefined,
                    }}
                  />
                </div>
                <span className="mut" style={{ width: 54, textAlign: "right" }}>
                  {formatDuration(seconds)}
                </span>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

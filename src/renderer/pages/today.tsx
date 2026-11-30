import { Calendar, Check, Moon, Plus, Timer } from "lucide-react";
import { type FormEvent, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { Cb, PriorityChip } from "@/renderer/components/app/v2";
import { useFocusSessions } from "@/renderer/hooks/use-focus-sessions";
import { useFocusTicker } from "@/renderer/hooks/use-focus-ticker";
import {
  useCreateTask,
  useSetTaskStatus,
  useTasks,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import { dateLocale, t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import {
  bucketTasks,
  DAY_SECS,
  dayStart,
  formatTimer,
} from "@/renderer/lib/planning";
import { taskUpdateInput } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { focusRemaining, useFocusStore } from "@/renderer/stores/focus-store";

const ROW_HEIGHT = 66;
const ROWS = 10;
const REMINDERS_KEY = "vestra-notch-reminders";

function hhmm(unix: number): string {
  return new Date(unix * 1000).toLocaleTimeString(dateLocale(), {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

export function TodayPage() {
  const tasks = useTasks();
  const sessions = useFocusSessions();
  const setStatus = useSetTaskStatus();
  const updateTask = useUpdateTask();
  const createTask = useCreateTask();
  const navigate = useNavigate();
  const focus = useFocusStore();
  const now = useFocusTicker();
  const [openId, setOpenId] = useState<number | null>(null);
  const [adding, setAdding] = useState(false);
  const [title, setTitle] = useState("");
  const [closing, setClosing] = useState(false);

  const all = tasks.data ?? [];
  const buckets = useMemo(() => bucketTasks(tasks.data ?? []), [tasks.data]);
  const start = dayStart();
  const doneToday = all
    .filter(
      (task) =>
        task.status === "done" &&
        task.completedAt !== null &&
        task.completedAt >= start,
    )
    .sort((a, b) => (b.completedAt ?? 0) - (a.completedAt ?? 0));
  const open = [...buckets.overdue, ...buckets.today];
  const total = open.length + doneToday.length;
  const percent = total ? Math.round((doneToday.length / total) * 100) : 0;
  const titleOf = useMemo(
    () => new Map((tasks.data ?? []).map((task) => [task.id, task.title])),
    [tasks.data],
  );

  // Jatuh tempo disimpan di tengah hari supaya tidak bergeser lintas zona waktu.
  const moveTo = (task: Task, offsetDays: number) =>
    updateTask.mutateAsync({
      id: task.id,
      input: taskUpdateInput(task, {
        dueDate: start + offsetDays * DAY_SECS + DAY_SECS / 2,
      }),
    });

  const startFocus = (task: Task) => {
    useFocusStore.getState().startTask({ id: task.id, title: task.title });
    navigate("/focus");
  };

  const onAdd = (event: FormEvent) => {
    event.preventDefault();
    const text = title.trim();
    if (!text) return;
    createTask.mutate(
      {
        title: text,
        description: "",
        priority: "medium",
        projectId: null,
        sprintId: null,
      },
      {
        onSuccess: (task) => {
          setTitle("");
          void moveTo(task, 0);
        },
      },
    );
  };

  const closeDay = async () => {
    for (const task of open) await moveTo(task, 1);
    setClosing(false);
    navigate("/notes?new=1");
  };

  const focusing = (task: Task) =>
    focus.taskId === task.id && focus.phase === "focus" && focus.running;

  const card = (task: Task, late: boolean) => (
    <div
      key={task.id}
      className={cn("lr card today-row", focusing(task) && "now")}
    >
      <Cb
        task={task}
        onToggle={() => setStatus.mutate({ id: task.id, nextStatus: "done" })}
      />
      <button
        type="button"
        className="grow trunc tl"
        onClick={() => setOpenId(task.id)}
      >
        <b>{task.title}</b>
      </button>
      {focusing(task) ? (
        <span className="chip a">
          <Timer />
          {t("focus")} {formatTimer(focusRemaining(focus))}
        </span>
      ) : (
        <button
          type="button"
          className="ib hover-only"
          aria-label={t("Start focus: {0}", task.title)}
          onClick={() => startFocus(task)}
        >
          <Timer />
        </button>
      )}
      {late && task.dueDate !== null ? (
        <span className="chip r">
          {Math.max(1, Math.floor((start - task.dueDate) / DAY_SECS))}{" "}
          {t("days")}
        </span>
      ) : (
        <PriorityChip priority={task.priority} />
      )}
      {task.requirement ? (
        <span className="chip sq">{task.requirement}</span>
      ) : null}
      {task.estimate ? (
        <span className="mut">
          {task.estimate} {t("points")}
        </span>
      ) : null}
      {late ? (
        <button
          type="button"
          className="btn sm"
          onClick={() => moveTo(task, 0)}
        >
          <Calendar />
          {t("Reschedule")}
        </button>
      ) : (
        <button
          type="button"
          className="btn sm hover-only"
          onClick={() => moveTo(task, 1)}
        >
          {t("Tomorrow")}
        </button>
      )}
    </div>
  );

  // Jadwal: sesi fokus hari ini di jamnya, plus sesi yang sedang berjalan.
  const nowDate = new Date(now);
  const nowHours = nowDate.getHours() + nowDate.getMinutes() / 60;
  const todaySessions = (sessions.data ?? []).filter(
    (item) => item.startedAt >= start && item.startedAt < start + DAY_SECS,
  );
  const earliest = todaySessions.reduce(
    (min, item) => Math.min(min, (item.startedAt - start) / 3600),
    nowHours,
  );
  const firstHour = Math.max(
    0,
    Math.min(24 - ROWS, Math.floor(Math.min(9, earliest))),
    Math.floor(nowHours) - ROWS + 2,
  );
  const top = (hours: number) => (hours - firstHour) * ROW_HEIGHT;
  const blocks = todaySessions.map((item) => {
    const hours = (item.startedAt - start) / 3600;
    return {
      key: `s${item.id}`,
      top: top(hours) + 2,
      height: Math.max(30, (item.seconds / 3600) * ROW_HEIGHT - 4),
      tone: "ok",
      title:
        (item.taskId && titleOf.get(item.taskId)) ||
        t("Focus session without a task"),
      sub: t(
        "{0} – {1} · done",
        hhmm(item.startedAt),
        hhmm(item.startedAt + item.seconds),
      ),
    };
  });
  if (focus.running && focus.phase === "focus" && focus.startedAt) {
    const startedHours = (focus.startedAt / 1000 - start) / 3600;
    blocks.push({
      key: "live",
      top: top(startedHours) + 2,
      height: Math.max(30, (focus.focusSeconds / 3600) * ROW_HEIGHT - 4),
      tone: "amber",
      title: focus.taskTitle || t("Focus session"),
      sub: t(
        "{0} · {1} left",
        hhmm(focus.startedAt / 1000),
        formatTimer(focusRemaining(focus)),
      ),
    });
  }
  let reminders: Array<{ id: number; text: string }> = [];
  try {
    const value = JSON.parse(localStorage.getItem(REMINDERS_KEY) ?? "[]");
    if (Array.isArray(value)) reminders = value;
  } catch {
    reminders = [];
  }
  const nowTop = top(nowHours);
  const hours = Array.from({ length: ROWS }, (_, index) => firstHour + index);
  const openTask = all.find((task) => task.id === openId);

  return (
    <div className="today">
      <Crumbs items={[t("Today")]} />
      <div className="col today-main">
        <div className="row" style={{ marginBottom: 8 }}>
          <div>
            <div className="eyebrow">
              {new Date().toLocaleDateString(dateLocale(), {
                weekday: "long",
                day: "numeric",
                month: "long",
              })}
            </div>
            <h1 className="h1" style={{ marginTop: 4 }}>
              {t("Today")}
            </h1>
          </div>
          <span className="sp row">
            <span className="mut">
              {doneToday.length} {t("of")} {total} {t("done")}
            </span>
            <div className="bar g" style={{ width: 120 }}>
              <i style={{ width: `${percent}%` }} />
            </div>
          </span>
        </div>

        {buckets.overdue.length > 0 ? (
          <>
            <div className="eyebrow red" style={{ marginTop: 6 }}>
              {t("Overdue")}
            </div>
            {buckets.overdue.map((task) => card(task, true))}
          </>
        ) : null}

        <div className="eyebrow amber" style={{ marginTop: 12 }}>
          {t("Today")}
        </div>
        {buckets.today.map((task) => card(task, false))}
        {adding ? (
          <form className="lr card today-row" onSubmit={onAdd}>
            <Plus className="dim" />
            <input
              // biome-ignore lint/a11y/noAutofocus: baris ini dibuka untuk langsung mengetik
              autoFocus
              className="grow"
              value={title}
              aria-label={t("Task title")}
              placeholder={t("Task title, then Enter")}
              onChange={(event) => setTitle(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape") setAdding(false);
              }}
              onBlur={() => {
                if (!title.trim()) setAdding(false);
              }}
            />
          </form>
        ) : (
          <button
            type="button"
            className="lr dim act"
            onClick={() => setAdding(true)}
          >
            <Plus />
            {t("Add a task for today")}
          </button>
        )}

        {doneToday.length > 0 ? (
          <>
            <div className="eyebrow" style={{ marginTop: 12 }}>
              {t("Done")}
            </div>
            {doneToday.map((task) => (
              <div key={task.id} className="lr mut">
                <Cb
                  task={task}
                  onToggle={() =>
                    setStatus.mutate({ id: task.id, nextStatus: "todo" })
                  }
                />
                <button
                  type="button"
                  className="tl trunc strike"
                  onClick={() => setOpenId(task.id)}
                >
                  {task.title}
                </button>
                <span className="sp note">
                  {task.completedAt ? hhmm(task.completedAt) : ""}
                </span>
              </div>
            ))}
          </>
        ) : null}

        <div className="card pad row" style={{ marginTop: "auto" }}>
          <Moon className="mut" />
          <div className="grow">
            <b>{t("Close the day")}</b>
            <p className="note">
              {t(
                "Move the remaining tasks to tomorrow and write a short note.",
              )}
            </p>
          </div>
          {closing ? (
            <>
              <button
                type="button"
                className="btn g"
                onClick={() => setClosing(false)}
              >
                {t("Cancel")}
              </button>
              <button
                type="button"
                className="btn p"
                disabled={updateTask.isPending}
                onClick={closeDay}
              >
                <Check />
                {t("Move")} {open.length} {t("tasks to tomorrow")}
              </button>
            </>
          ) : (
            <button
              type="button"
              className="btn"
              onClick={() => setClosing(true)}
            >
              {t("Start review")}
            </button>
          )}
        </div>
      </div>

      <aside className="col today-side">
        <div className="row">
          <h2 className="h2">{t("Schedule")}</h2>
          <span className="note sp">{t("focus sessions today")}</span>
        </div>
        <div className="sched">
          {hours.map((hour) => (
            <div key={hour} className="sched-row">
              <span className="note">{String(hour).padStart(2, "0")}:00</span>
            </div>
          ))}
          {blocks.map((block) => (
            <div
              key={block.key}
              className={`sched-block ${block.tone}`}
              style={{ top: block.top, height: block.height }}
            >
              <b className="trunc">{block.title}</b>
              <div className="note">{block.sub}</div>
            </div>
          ))}
          {nowTop >= 0 && nowTop <= ROWS * ROW_HEIGHT ? (
            <div className="sched-now" style={{ top: nowTop }}>
              <i />
            </div>
          ) : null}
        </div>
        {reminders.length > 0 ? (
          <div className="col" style={{ gap: 6, marginTop: 10 }}>
            {reminders.slice(0, 3).map((item) => (
              <div key={item.id} className="sched-block amber static">
                <b className="trunc">
                  {t("Reminder:")} {item.text}
                </b>
              </div>
            ))}
          </div>
        ) : null}
      </aside>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

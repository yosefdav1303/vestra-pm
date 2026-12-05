import { Bell, Calendar, Check, Moon, Plus, Timer, Trash2 } from "lucide-react";
import { type FormEvent, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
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
import { dateLocale, days, t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import {
  bucketTasks,
  DAY_SECS,
  dayStart,
  formatTimer,
} from "@/renderer/lib/planning";
import {
  loadReminders,
  nextReminderAt,
  parseReminderRecurrence,
  REMINDERS_KEY,
  type Reminder,
  type ReminderRecurrence,
} from "@/renderer/lib/reminders";
import { taskUpdateInput } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { focusRemaining, useFocusStore } from "@/renderer/stores/focus-store";

const ROW_HEIGHT = 66;
const ROWS = 10;

function hhmm(unix: number): string {
  return new Date(unix * 1000).toLocaleTimeString(dateLocale(), {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

type ScheduleBlock = {
  key: string;
  top: number;
  height: number;
  tone: string;
  title: string;
  sub: string;
};

type LaidOutScheduleBlock = ScheduleBlock & { lane: number; lanes: number };

function assignScheduleLanes(cluster: ScheduleBlock[]): LaidOutScheduleBlock[] {
  const laneEnds: number[] = [];
  const assigned = cluster.map((block) => {
    let lane = laneEnds.findIndex((end) => end <= block.top);
    if (lane < 0) lane = laneEnds.length;
    laneEnds[lane] = block.top + block.height;
    return { ...block, lane, lanes: 0 };
  });
  return assigned.map((block) => ({ ...block, lanes: laneEnds.length }));
}

/** Sesi yang tumpang-tindih diberi jalur samping, bukan ditumpuk satu sama lain. */
function layoutScheduleBlocks(items: ScheduleBlock[]): LaidOutScheduleBlock[] {
  const sorted = [...items].sort((a, b) => a.top - b.top);
  const out: LaidOutScheduleBlock[] = [];
  let cluster: ScheduleBlock[] = [];
  let clusterEnd = Number.NEGATIVE_INFINITY;
  for (const block of sorted) {
    const end = block.top + block.height;
    if (cluster.length > 0 && block.top >= clusterEnd) {
      out.push(...assignScheduleLanes(cluster));
      cluster = [];
    }
    cluster.push(block);
    clusterEnd = Math.max(clusterEnd, end);
  }
  out.push(...assignScheduleLanes(cluster));
  return out.sort((a, b) => a.top - b.top);
}

export function TodayPage() {
  const tasks = useTasks();
  const sessions = useFocusSessions();
  const setStatus = useSetTaskStatus();
  const updateTask = useUpdateTask();
  const createTask = useCreateTask();
  const navigate = useNavigate();
  const focus = useFocusStore();
  // Dipanggil supaya halaman ikut berdetak selama sesi fokus berjalan.
  useFocusTicker();
  // Garis "sekarang" mengikuti jam, juga saat tidak ada sesi fokus.
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  const [openId, setOpenId] = useState<number | null>(null);
  const [adding, setAdding] = useState(false);
  const [title, setTitle] = useState("");
  const [closing, setClosing] = useState(false);

  // Pengingat dibagi dengan Notch dan Calendar lewat localStorage.
  const [reminders, setReminders] = useState<Reminder[]>(loadReminders);
  const [addingReminder, setAddingReminder] = useState(false);
  const [reminderText, setReminderText] = useState("");
  const [reminderTime, setReminderTime] = useState("");
  const [reminderRepeat, setReminderRepeat] = useState<ReminderRecurrence>("");
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === REMINDERS_KEY) setReminders(loadReminders());
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);
  const saveReminders = (change: (list: Reminder[]) => Reminder[]) => {
    // Baca ulang dulu supaya tambahan dari Notch tidak tertimpa.
    const next = change(loadReminders());
    try {
      localStorage.setItem(REMINDERS_KEY, JSON.stringify(next));
      setReminders(next);
      return true;
    } catch {
      toast.error(t("The reminder could not be saved."));
      return false;
    }
  };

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
    try {
      for (const task of open) await moveTo(task, 1);
      navigate("/notes?new=1");
    } catch (error) {
      toast.error(
        error instanceof Error
          ? error.message
          : t("The day could not be closed."),
      );
    } finally {
      setClosing(false);
    }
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
          disabled={focus.running && focus.phase === "focus"}
          title={
            focus.running && focus.phase === "focus"
              ? t("Finish or pause the active focus session first.")
              : undefined
          }
          onClick={() => startFocus(task)}
        >
          <Timer />
        </button>
      )}
      {late && task.dueDate !== null ? (
        <span className="chip r">
          {days(Math.ceil((start - task.dueDate) / DAY_SECS))}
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
  // Mulai dari sesi paling pagi (paling lambat pukul 9) dan memanjang sampai
  // lewat jam sekarang, supaya sesi pagi tidak hilang saat hari makin sore.
  const firstHour = Math.max(
    0,
    Math.min(24 - ROWS, Math.floor(Math.min(9, earliest))),
  );
  const rows = Math.min(
    24 - firstHour,
    Math.max(ROWS, Math.floor(nowHours) + 2 - firstHour),
  );
  const top = (hours: number) => (hours - firstHour) * ROW_HEIGHT;
  const rawBlocks: ScheduleBlock[] = todaySessions.map((item) => {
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
    rawBlocks.push({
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
  const blocks = layoutScheduleBlocks(rawBlocks);
  // Pengingat hari ini dulu (urut jam), lalu yang tanpa jam.
  const shownReminders = reminders
    .filter(
      (item) =>
        item.at === undefined ||
        (item.at >= start * 1000 && item.at < (start + DAY_SECS) * 1000),
    )
    .sort((a, b) => (a.at ?? Infinity) - (b.at ?? Infinity));
  const upcomingReminders = reminders
    .filter(
      (item) => item.at !== undefined && item.at >= (start + DAY_SECS) * 1000,
    )
    .sort((a, b) => (a.at ?? Infinity) - (b.at ?? Infinity))
    .slice(0, 8);
  const addReminder = (event: FormEvent) => {
    event.preventDefault();
    const text = reminderText.trim();
    if (!text) return;
    const [hour, minute] = reminderTime.split(":").map(Number);
    const first = new Date();
    first.setHours(hour, minute, 0, 0);
    if (!Number.isFinite(first.getTime())) {
      toast.error(t("Choose a time later today for the reminder."));
      return;
    }
    const parsed = parseReminderRecurrence(text);
    const recurrence = reminderRepeat || parsed.recurrence;
    if (!recurrence && first.getTime() <= Date.now()) {
      toast.error(t("Choose a time later today for the reminder."));
      return;
    }
    const at = recurrence
      ? nextReminderAt(first.getTime(), recurrence, first.getTime() - 1)
      : first.getTime();
    if (
      saveReminders((list) => [
        {
          id: Date.now(),
          text: parsed.text || text,
          at,
          anchorAt: at,
          ...(recurrence ? { recurrence } : {}),
        },
        ...list,
      ])
    ) {
      setReminderText("");
      setReminderRepeat("");
      setAddingReminder(false);
      toast.success(t("Reminder set for {0}", hhmm(at / 1000)));
    }
  };
  const nowTop = top(nowHours);
  const hours = Array.from({ length: rows }, (_, index) => firstHour + index);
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
        <div
          className="sched"
          // Sesi menjelang tengah malam melewati baris terakhir; kisi ikut
          // memanjang supaya bloknya utuh tanpa menimpa sesi lain.
          style={{
            minHeight: Math.max(
              0,
              ...blocks.map((block) => block.top + block.height + 2),
            ),
          }}
        >
          {hours.map((hour) => (
            <div key={hour} className="sched-row">
              <span className="note">{String(hour).padStart(2, "0")}:00</span>
            </div>
          ))}
          <div className="sched-blocks">
            {blocks.map((block) => {
              const width = 100 / block.lanes;
              return (
                <div
                  key={block.key}
                  className={cn(
                    "sched-block",
                    block.tone,
                    block.height < 44 && "short",
                  )}
                  style={{
                    top: block.top,
                    height: block.height,
                    left: `${block.lane * width}%`,
                    width: `calc(${width}% - 4px)`,
                  }}
                >
                  <b className="trunc">{block.title}</b>
                  <div className="note trunc">{block.sub}</div>
                </div>
              );
            })}
          </div>
          {nowTop >= 0 && nowTop <= rows * ROW_HEIGHT ? (
            <div className="sched-now" style={{ top: nowTop }}>
              <i />
            </div>
          ) : null}
        </div>
        <div className="row" style={{ marginTop: 14 }}>
          <h2 className="h2">{t("Today's reminders")}</h2>
          <button
            type="button"
            className="btn sm sp"
            onClick={() => setAddingReminder(true)}
          >
            <Bell />
            {t("Add reminder")}
          </button>
        </div>
        {addingReminder ? (
          <form className="card col today-rem-add" onSubmit={addReminder}>
            <input
              // biome-ignore lint/a11y/noAutofocus: form ini dibuka untuk langsung mengetik
              autoFocus
              className="inp"
              maxLength={200}
              value={reminderText}
              aria-label={t("Reminder")}
              placeholder={t("Remind me to…")}
              onChange={(event) => setReminderText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape") setAddingReminder(false);
              }}
            />
            <div className="row" style={{ gap: 8 }}>
              <input
                className="inp cal-time"
                type="time"
                required
                aria-label={t("Time")}
                value={reminderTime}
                onChange={(event) => setReminderTime(event.target.value)}
              />
              <select
                className="inp cal-repeat"
                aria-label={t("Repeat")}
                value={reminderRepeat}
                onChange={(event) =>
                  setReminderRepeat(event.target.value as ReminderRecurrence)
                }
              >
                <option value="">{t("Does not repeat")}</option>
                <option value="daily">{t("Daily")}</option>
                <option value="weekdays">{t("Weekdays")}</option>
                <option value="weekend">{t("Weekends")}</option>
                <option value="weekly">{t("Weekly")}</option>
                <option value="monthly">{t("Monthly")}</option>
              </select>
              <button
                type="button"
                className="btn g sm sp"
                onClick={() => setAddingReminder(false)}
              >
                {t("Cancel")}
              </button>
              <button
                type="submit"
                className="btn p sm"
                disabled={!reminderText.trim()}
              >
                {t("Add")}
              </button>
            </div>
          </form>
        ) : null}
        <div className="col" style={{ gap: 6, marginTop: 8 }}>
          {shownReminders.length === 0 && !addingReminder ? (
            <p className="note">{t("No reminders for today.")}</p>
          ) : null}
          {shownReminders.map((item) => (
            <div key={item.id} className="card row cal-item">
              <Bell className="mut" />
              {item.at !== undefined ? (
                <b className="cal-rem-time">{hhmm(item.at / 1000)}</b>
              ) : null}
              <span className="trunc grow">
                {item.recurrence ? "↻ " : ""}
                {item.text}
              </span>
              <button
                type="button"
                className="ib"
                aria-label={t("Delete reminder {0}", item.text)}
                onClick={() =>
                  saveReminders((list) =>
                    list.filter((entry) => entry.id !== item.id),
                  )
                }
              >
                <Trash2 />
              </button>
            </div>
          ))}
          {upcomingReminders.length > 0 ? (
            <div className="eyebrow" style={{ marginTop: 6 }}>
              {t("Upcoming")}
            </div>
          ) : null}
          {upcomingReminders.map((item) => (
            <div key={item.id} className="card row cal-item">
              <Bell className="mut" />
              {item.at !== undefined ? (
                <b className="cal-rem-time">
                  {new Date(item.at).toLocaleDateString(dateLocale(), {
                    day: "numeric",
                    month: "short",
                  })}{" "}
                  {hhmm(item.at / 1000)}
                </b>
              ) : null}
              <span className="trunc grow">
                {item.recurrence ? "↻ " : ""}
                {item.text}
              </span>
              <button
                type="button"
                className="ib"
                aria-label={t("Delete reminder {0}", item.text)}
                onClick={() =>
                  saveReminders((list) =>
                    list.filter((entry) => entry.id !== item.id),
                  )
                }
              >
                <Trash2 />
              </button>
            </div>
          ))}
        </div>
      </aside>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

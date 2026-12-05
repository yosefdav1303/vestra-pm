import {
  Bell,
  ChevronLeft,
  ChevronRight,
  GripVertical,
  ListFilter,
  Trash2,
} from "lucide-react";
import { type DragEvent, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { Cb, STATUS_TONE } from "@/renderer/components/app/v2";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useCreateTask,
  useSetTaskStatus,
  useTasks,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import { recurrenceOnDay } from "@/renderer/lib/calendar-recurrence";
import { dateLocale, t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayKey, dayStart, monthGrid } from "@/renderer/lib/planning";
import {
  loadReminders,
  nextReminderAt,
  parseReminderRecurrence,
  REMINDERS_KEY,
  type Reminder,
  type ReminderRecurrence,
  reminderAt,
} from "@/renderer/lib/reminders";
import { taskUpdateInput } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { taskCode } from "./tasks";

type View = "month" | "week" | "agenda";
type Entry =
  | {
      kind: "task";
      key: string;
      tone: string;
      label: string;
      task: Task;
      projected: boolean;
    }
  | { kind: "sprint"; key: string; tone: string; label: string };

const WEEKDAYS = [
  t("Mon"),
  t("Tue"),
  t("Wed"),
  t("Thu"),
  t("Fri"),
  t("Sat"),
  t("Sun"),
];

type CalendarReminder = Reminder & {
  projected?: boolean;
  occurrenceAt?: number;
};

export function CalendarPage() {
  const tasks = useTasks();
  const sprints = useSprints();
  const projects = useProjects();
  const updateTask = useUpdateTask();
  const setStatus = useSetTaskStatus();
  const createTask = useCreateTask();

  // Pengingat dibagi dengan Notch lewat localStorage.
  const [reminders, setReminders] = useState<Reminder[]>(loadReminders);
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
  const [add, setAdd] = useState<{
    kind: "task" | "reminder";
    text: string;
    time: string;
    recurrence: ReminderRecurrence;
  }>({ kind: "task", text: "", time: "09:00", recurrence: "" });

  const now = new Date();
  const todayKey = dayKey(dayStart(now));
  const [cursor, setCursor] = useState({
    year: now.getFullYear(),
    month: now.getMonth(),
  });
  const [selected, setSelected] = useState(todayKey);
  const [openId, setOpenId] = useState<number | null>(null);
  const [dropKey, setDropKey] = useState<string | null>(null);
  const [view, setView] = useState<View>("month");
  const [show, setShow] = useState({ task: true, sprint: true });
  const [filterOpen, setFilterOpen] = useState(false);
  const filterRef = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!filterOpen) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setFilterOpen(false);
    };
    const onPointer = (event: PointerEvent) => {
      if (!filterRef.current?.contains(event.target as Node))
        setFilterOpen(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer);
    };
  }, [filterOpen]);

  const cells = useMemo(
    () => monthGrid(cursor.year, cursor.month),
    [cursor.year, cursor.month],
  );

  const live = useMemo(
    () => (tasks.data ?? []).filter((task) => task.status !== "cancelled"),
    [tasks.data],
  );

  const byDay = useMemo(() => {
    const map = new Map<string, Map<number, Task>>();
    const put = (key: string, task: Task) => {
      const list = map.get(key) ?? new Map<number, Task>();
      list.set(task.id, task);
      map.set(key, list);
    };
    for (const task of live) {
      if (task.dueDate === null) continue;
      if (!task.recurrence || task.status === "done") {
        // Occurrence yang sudah selesai tetap terlihat di tanggal aslinya,
        // tetapi tidak ikut memproyeksikan masa depan. Itu tugas successor
        // recurring yang dibuat backend saat completion.
        put(dayKey(task.dueDate), task);
        continue;
      }
      // Instance aktif selalu tampil di due date-nya sendiri. Proyeksi hanya
      // dimulai setelah due date itu supaya successor tidak menumpuk di
      // occurrence lama yang sudah selesai. Daily/weekly memakai due date
      // sebagai fase saat ini; monthly tetap memakai anchor seri supaya
      // tanggal 31 tidak drift setelah bulan pendek.
      const dueKey = dayKey(task.dueDate);
      put(dueKey, task);
      const anchor =
        task.recurrence === "monthly"
          ? (task.recurrenceAnchor ?? task.dueDate)
          : task.dueDate;
      for (const cell of cells) {
        if (cell.key <= dueKey) continue;
        if (recurrenceOnDay(task.recurrence, anchor, cell.key))
          put(cell.key, task);
      }
    }
    return new Map(
      [...map.entries()].map(([key, value]) => [key, [...value.values()]]),
    );
  }, [cells, live]);

  const sprintMarks = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const sprint of sprints.data ?? []) {
      for (const [unix, word] of [
        [sprint.startsAt, t("starts")],
        [sprint.endsAt, t("ends")],
      ] as const) {
        if (unix === null) continue;
        const key = dayKey(unix);
        map.set(key, [...(map.get(key) ?? []), `${sprint.name} ${word}`]);
      }
    }
    return map;
  }, [sprints.data]);

  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );

  const shift = (delta: number) => {
    if (view === "week") {
      // Di mode minggu tombol panah berarti geser seminggu, bukan meloncat
      // sebulan dan meninggalkan tanggal terpilih di luar rentang terlihat.
      const date = new Date(`${selected}T12:00:00`);
      date.setDate(date.getDate() + delta * 7);
      setSelected(dayKey(Math.floor(date.getTime() / 1000)));
      setCursor({ year: date.getFullYear(), month: date.getMonth() });
      return;
    }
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
    dateLocale(),
    { month: "long", year: "numeric" },
  );
  const unscheduled = live.filter(
    (task) => task.dueDate === null && task.status !== "done",
  );
  const openTask = live.find((task) => task.id === openId);
  const selectedLabel = new Date(`${selected}T12:00:00`).toLocaleDateString(
    dateLocale(),
    { weekday: "long", day: "numeric", month: "long" },
  );

  const entries = (key: string): Entry[] => [
    ...(show.sprint
      ? (sprintMarks.get(key) ?? []).map(
          (label): Entry => ({
            kind: "sprint",
            key: `s-${label}`,
            tone: "g",
            label,
          }),
        )
      : []),
    ...(show.task
      ? (byDay.get(key) ?? []).map(
          (task): Entry => ({
            kind: "task",
            key: `t-${task.id}-${key}`,
            projected:
              task.recurrence !== "" && dayKey(task.dueDate ?? 0) !== key,
            tone:
              task.status === "done"
                ? ""
                : task.priority === "urgent" || task.priority === "high"
                  ? "a"
                  : "b",
            label: task.recurrence ? `↻ ${task.title}` : task.title,
            task,
          }),
        )
      : []),
  ];

  // Baris minggu terakhir disembunyikan bila seluruhnya di luar bulan.
  const monthCells = cells.slice(35).some((cell) => cell.inMonth)
    ? cells
    : cells.slice(0, 35);
  const selectedIndex = Math.max(
    0,
    cells.findIndex((cell) => cell.key === selected),
  );
  const weekCells = cells.slice(
    Math.floor(selectedIndex / 7) * 7,
    Math.floor(selectedIndex / 7) * 7 + 7,
  );
  const gridCells = view === "week" ? weekCells : monthCells;
  const remindersByDay = new Map<string, CalendarReminder[]>();
  const putReminder = (
    key: string,
    reminder: Reminder,
    occurrenceAt = reminder.at,
  ) => {
    const list = remindersByDay.get(key) ?? [];
    if (list.some((item) => item.id === reminder.id)) return;
    list.push({
      ...reminder,
      projected: occurrenceAt !== reminder.at,
      occurrenceAt,
    });
    remindersByDay.set(key, list);
  };
  for (const reminder of reminders) {
    if (reminder.at === undefined) continue;
    putReminder(dayKey(Math.floor(reminder.at / 1000)), reminder);
    if (!reminder.recurrence || cells.length === 0) continue;
    const end = cells[cells.length - 1].unix + DAY_SECS;
    const anchorAt = reminder.anchorAt ?? reminder.at;
    let occurrence = reminder.at / 1000;
    // Proyeksikan hanya sampai akhir grid bulan yang sedang tampil.
    for (let guard = 0; guard < 500; guard += 1) {
      occurrence =
        nextReminderAt(anchorAt, reminder.recurrence, occurrence * 1000) / 1000;
      if (occurrence > end) break;
      putReminder(dayKey(Math.floor(occurrence)), reminder, occurrence * 1000);
    }
  }
  const dayReminders = (remindersByDay.get(selected) ?? []).sort(
    (a, b) => (a.occurrenceAt ?? 0) - (b.occurrenceAt ?? 0),
  );
  const clock = (at: number) =>
    new Date(at).toLocaleTimeString(dateLocale(), {
      hour: "2-digit",
      minute: "2-digit",
    });
  const agenda = cells.filter(
    (cell) =>
      cell.inMonth &&
      (entries(cell.key).length > 0 || remindersByDay.has(cell.key)),
  );

  const dragStart = (event: DragEvent, task: Task) => {
    // WebKit (Tauri) butuh setData agar drag benar-benar dimulai.
    event.dataTransfer.setData("text/plain", String(task.id));
    event.dataTransfer.effectAllowed = "move";
  };
  const goToday = () => {
    setCursor({ year: now.getFullYear(), month: now.getMonth() });
    setSelected(todayKey);
  };
  const selectedUnix = Math.floor(
    new Date(`${selected}T00:00:00`).getTime() / 1000,
  );
  const dayEntries = entries(selected);
  const timeConflicts = useMemo(() => {
    const dayEnd = selectedUnix + DAY_SECS;
    const blocks = live.filter(
      (task) =>
        task.status !== "done" &&
        task.startDate !== null &&
        task.dueDate !== null &&
        task.startDate < dayEnd &&
        task.dueDate > selectedUnix,
    );
    const conflicts: string[] = [];
    for (let index = 0; index < blocks.length; index += 1) {
      for (let other = index + 1; other < blocks.length; other += 1) {
        const left = blocks[index];
        const right = blocks[other];
        if (
          (left.startDate ?? 0) < (right.dueDate ?? 0) &&
          (right.startDate ?? 0) < (left.dueDate ?? 0)
        )
          conflicts.push(`${left.title} + ${right.title}`);
      }
    }
    const orderedReminders = (remindersByDay.get(selected) ?? [])
      .filter((item) => item.at !== undefined)
      .sort((a, b) => (a.occurrenceAt ?? 0) - (b.occurrenceAt ?? 0));
    for (let index = 1; index < orderedReminders.length; index += 1) {
      if (
        Math.abs(
          (orderedReminders[index].occurrenceAt ?? 0) -
            (orderedReminders[index - 1].occurrenceAt ?? 0),
        ) <
        30 * 60_000
      )
        conflicts.push(
          `${orderedReminders[index - 1].text} + ${orderedReminders[index].text}`,
        );
    }
    return [...new Set(conflicts)].slice(0, 3);
  }, [live, remindersByDay, selected, selectedUnix]);
  const submitAdd = () => {
    const text = add.text.trim();
    if (!text) return;
    if (add.kind === "reminder") {
      const firstAt = reminderAt(selected, add.time);
      if (firstAt === undefined) {
        toast.error(t("Choose a time for the reminder."));
        return;
      }
      const parsed = parseReminderRecurrence(text);
      const recurrence = add.recurrence || parsed.recurrence;
      const at = recurrence
        ? nextReminderAt(firstAt, recurrence, Math.max(Date.now(), firstAt - 1))
        : firstAt;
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
        setAdd({ ...add, text: "", recurrence: "" });
        toast.success(t("Reminder set for {0}", clock(at)));
      }
      return;
    }
    // Promise, bukan callback per-panggilan: tenggat tetap diisi walau
    // pengguna pindah halaman sebelum task selesai dibuat.
    void createTask
      .mutateAsync({
        title: text,
        description: "",
        priority: "medium",
        projectId: null,
        sprintId: null,
      })
      .then((task) => {
        setAdd((current) => ({ ...current, text: "" }));
        return updateTask.mutateAsync({
          id: task.id,
          input: taskUpdateInput(task, {
            dueDate: selectedUnix + DAY_SECS / 2,
          }),
        });
      })
      .catch((error) => {
        toast.error(
          error instanceof Error
            ? error.message
            : t("The task could not be saved."),
        );
      });
  };
  const repeatLabel = (recurrence: ReminderRecurrence | undefined) => {
    if (recurrence === "daily") return t("Daily");
    if (recurrence === "weekdays") return t("Weekdays");
    if (recurrence === "weekend") return t("Weekends");
    if (recurrence === "weekly") return t("Weekly");
    if (recurrence === "monthly") return t("Monthly");
    return t("Does not repeat");
  };
  const repeatOptions: ReminderRecurrence[] = [
    "",
    "daily",
    "weekdays",
    "weekend",
    "weekly",
    "monthly",
  ];
  const filterLabel =
    [show.task && "Task", show.sprint && "Sprint"]
      .filter(Boolean)
      .join(" · ") || t("None");

  return (
    <div className="cal">
      {tasks.isError ? (
        <div className="card pad" style={{ margin: 12, gridColumn: "1 / -1" }}>
          <b>{t("Data could not be loaded")}</b>
          <p className="note">{t("Try loading this page again.")}</p>
          <button
            type="button"
            className="btn sm"
            onClick={() => tasks.refetch()}
          >
            {t("Try again")}
          </button>
        </div>
      ) : null}
      {tasks.isLoading ? (
        <div
          className="card pad mut"
          style={{ margin: 12, gridColumn: "1 / -1" }}
        >
          {t("Loading data…")}
        </div>
      ) : null}
      <Crumbs items={["Work", "Calendar"]} />
      <div className="col" style={{ minWidth: 0, minHeight: 0 }}>
        <div className="row" style={{ padding: "14px 20px" }}>
          <h1 className="h1" style={{ fontSize: 22 }}>
            {title}
          </h1>
          <button
            type="button"
            className="ib b"
            aria-label={
              view === "week" ? t("Previous week") : t("Previous month")
            }
            onClick={() => shift(-1)}
          >
            <ChevronLeft />
          </button>
          <button
            type="button"
            className="ib b"
            aria-label={view === "week" ? t("Next week") : t("Next month")}
            onClick={() => shift(1)}
          >
            <ChevronRight />
          </button>
          <button type="button" className="btn sm" onClick={goToday}>
            {t("Today")}
          </button>
          <span className="sp row">
            {(
              [
                ["month", t("Month")],
                ["week", t("Week")],
                ["agenda", "Agenda"],
              ] as const
            ).map(([id, name]) => (
              <button
                key={id}
                type="button"
                className={cn("btn sm", view !== id && "g")}
                aria-pressed={view === id}
                onClick={() => {
                  if (
                    id === "week" &&
                    !cells.some((cell) => cell.key === selected)
                  ) {
                    setSelected(cells[0]?.key ?? todayKey);
                  }
                  setView(id);
                }}
              >
                {name}
              </button>
            ))}
            <span className="rel" ref={filterRef}>
              <button
                type="button"
                className="btn sm"
                aria-expanded={filterOpen}
                onClick={() => setFilterOpen((value) => !value)}
              >
                <ListFilter />
                {filterLabel}
              </button>
              {filterOpen ? (
                <div className="pop menu-pop">
                  {(
                    [
                      ["task", "Task"],
                      ["sprint", "Sprint"],
                    ] as const
                  ).map(([id, name]) => (
                    <button
                      key={id}
                      type="button"
                      className="mi"
                      onClick={() =>
                        setShow((value) => ({ ...value, [id]: !value[id] }))
                      }
                    >
                      <span className={cn("cb", show[id] && "done")} />
                      <span className="grow">{name}</span>
                    </button>
                  ))}
                </div>
              ) : null}
            </span>
          </span>
        </div>

        {view === "agenda" ? (
          <div className="cal-agenda">
            {agenda.length === 0 ? (
              <p className="mut pad">{t("Nothing scheduled this month.")}</p>
            ) : null}
            {agenda.map((cell) => (
              <div key={cell.key} className="cal-agenda-day">
                <button
                  type="button"
                  className="eyebrow"
                  onClick={() => setSelected(cell.key)}
                >
                  {new Date(cell.unix * 1000).toLocaleDateString(dateLocale(), {
                    weekday: "short",
                    day: "numeric",
                    month: "short",
                  })}
                </button>
                <div className="col" style={{ gap: 3 }}>
                  {(remindersByDay.get(cell.key) ?? []).map((item) => (
                    <div key={item.id} className="lr cal-rem">
                      <Bell />
                      <span className="trunc">{item.text}</span>
                      <span className="sp note">{clock(item.at ?? 0)}</span>
                    </div>
                  ))}
                  {entries(cell.key).map((entry) =>
                    entry.kind === "task" ? (
                      <button
                        key={entry.key}
                        type="button"
                        className="lr act"
                        onClick={() => setOpenId(entry.task.id)}
                      >
                        <i className={cn("dot", entry.tone)} />
                        <span className="trunc">{entry.label}</span>
                        <span className="sp note">{taskCode(entry.task)}</span>
                      </button>
                    ) : (
                      <div key={entry.key} className="lr">
                        <i className="dot g" />
                        <span className="trunc">{entry.label}</span>
                      </div>
                    ),
                  )}
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div
            className="cal-grid"
            style={{
              gridTemplateRows: `28px repeat(${gridCells.length / 7}, 1fr)`,
            }}
          >
            {WEEKDAYS.map((name) => (
              <div key={name} className="eyebrow cal-head">
                {name}
              </div>
            ))}
            {gridCells.map((cell, index) => {
              const list = entries(cell.key);
              const max = view === "week" ? 12 : 3;
              const dayReminderList = [
                ...(remindersByDay.get(cell.key) ?? []),
              ].sort((a, b) => (a.at ?? 0) - (b.at ?? 0));
              // Total slot bulan dibagi antara task/sprint dan pengingat; tanpa
              // batas sel penuh, tetapi pengingat tidak lagi berhenti di satu.
              const reminderMax =
                view === "week" ? 12 : Math.max(1, max - list.length);
              return (
                // biome-ignore lint/a11y/useSemanticElements: sel berisi tombol task, jadi tidak bisa <button>
                <div
                  key={cell.key}
                  role="button"
                  tabIndex={0}
                  aria-label={t("Date {0}", cell.key)}
                  className={cn(
                    "cal-cell",
                    index % 7 > 4 && "wk",
                    cell.key === selected && "sel",
                    dropKey === cell.key && "drop",
                  )}
                  onClick={() => setSelected(cell.key)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") setSelected(cell.key);
                  }}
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
                >
                  <div className={cn("cal-num", !cell.inMonth && "out")}>
                    {cell.key === todayKey ? (
                      <span className="now">{cell.day}</span>
                    ) : (
                      cell.day
                    )}
                  </div>
                  {list.slice(0, max).map((entry) =>
                    entry.kind === "task" ? (
                      <button
                        key={entry.key}
                        type="button"
                        draggable={!entry.projected}
                        className={cn(
                          "cal-ev trunc",
                          entry.tone || "n",
                          entry.task.status === "done" && "strike",
                        )}
                        onDragStart={(event) => {
                          if (!entry.projected) dragStart(event, entry.task);
                        }}
                        onClick={(event) => {
                          event.stopPropagation();
                          setSelected(cell.key);
                          setOpenId(entry.task.id);
                        }}
                      >
                        {entry.label}
                      </button>
                    ) : (
                      <div key={entry.key} className="cal-ev trunc g">
                        {entry.label}
                      </div>
                    ),
                  )}
                  {list.length > max ? (
                    <div className="note">
                      +{list.length - max} {t("more")}
                    </div>
                  ) : null}
                  {dayReminderList.slice(0, reminderMax).map((item) => (
                    <div key={item.id} className="cal-ev cal-rem trunc">
                      <Bell />
                      {item.recurrence ? "↻ " : ""}
                      {clock(item.occurrenceAt ?? item.at ?? 0)} {item.text}
                    </div>
                  ))}
                  {dayReminderList.length > reminderMax ? (
                    <div className="note">
                      +{dayReminderList.length - reminderMax} {t("more")}
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}
      </div>

      <aside className="cal-side col">
        <div className="eyebrow">{selectedLabel}</div>
        <form
          className="card col cal-add"
          onSubmit={(event) => {
            event.preventDefault();
            submitAdd();
          }}
        >
          <div className="row" style={{ gap: 5 }}>
            {(
              [
                ["task", t("Task")],
                ["reminder", t("Reminder")],
              ] as const
            ).map(([kind, label]) => (
              <button
                key={kind}
                type="button"
                className={cn("chip sq", add.kind === kind && "pick")}
                aria-pressed={add.kind === kind}
                onClick={() => setAdd({ ...add, kind })}
              >
                {label}
              </button>
            ))}
          </div>
          <input
            className="inp"
            aria-label={t("Add to this date")}
            placeholder={
              add.kind === "task"
                ? t("New task due on this date")
                : t("Remind me to…")
            }
            maxLength={200}
            value={add.text}
            onChange={(event) => setAdd({ ...add, text: event.target.value })}
          />
          <div className="row" style={{ gap: 8 }}>
            {add.kind === "reminder" ? (
              <>
                <input
                  className="inp cal-time"
                  type="time"
                  required
                  aria-label={t("Time")}
                  value={add.time}
                  onChange={(event) =>
                    setAdd({ ...add, time: event.target.value })
                  }
                />
                <select
                  className="inp cal-repeat"
                  aria-label={t("Repeat")}
                  value={add.recurrence}
                  onChange={(event) =>
                    setAdd({
                      ...add,
                      recurrence: event.target.value as ReminderRecurrence,
                    })
                  }
                >
                  {repeatOptions.map((recurrence) => (
                    <option key={recurrence || "none"} value={recurrence}>
                      {repeatLabel(recurrence)}
                    </option>
                  ))}
                </select>
              </>
            ) : null}
            <button
              type="submit"
              className="btn p sm sp"
              disabled={!add.text.trim() || createTask.isPending}
            >
              {t("Add")}
            </button>
          </div>
        </form>
        {timeConflicts.length > 0 ? (
          <div className="card pad cal-conflict">
            <b>{t("Possible time conflict")}</b>
            {timeConflicts.map((conflict) => (
              <span key={conflict} className="note trunc">
                {conflict}
              </span>
            ))}
          </div>
        ) : null}
        {dayReminders.length > 0 ? (
          <div className="col" style={{ gap: 6, marginTop: 10 }}>
            {dayReminders.map((reminder) => (
              <div key={reminder.id} className="card row cal-item">
                <Bell className="mut" />
                <b className="cal-rem-time">
                  {clock(reminder.occurrenceAt ?? reminder.at ?? 0)}
                </b>
                <span className="trunc grow">{reminder.text}</span>
                {reminder.recurrence ? (
                  <span className="chip sq blue">
                    {repeatLabel(reminder.recurrence)}
                  </span>
                ) : null}
                <button
                  type="button"
                  className="ib"
                  aria-label={
                    reminder.projected
                      ? t(
                          "Open the first occurrence to delete the reminder series",
                        )
                      : t("Delete reminder {0}", reminder.text)
                  }
                  title={
                    reminder.projected
                      ? t(
                          "Open the first occurrence to delete the reminder series",
                        )
                      : undefined
                  }
                  disabled={reminder.projected}
                  onClick={() =>
                    saveReminders((list) =>
                      list.filter((item) => item.id !== reminder.id),
                    )
                  }
                >
                  <Trash2 />
                </button>
              </div>
            ))}
          </div>
        ) : null}
        <div className="col" style={{ gap: 6, marginTop: 10 }}>
          {dayEntries.length === 0 ? (
            <p className="note">{t("Nothing scheduled on this date.")}</p>
          ) : null}
          {dayEntries.map((entry) =>
            entry.kind === "task" ? (
              <div key={entry.key} className="card cal-item">
                <div className="row">
                  {entry.projected ? (
                    <span
                      className="cb"
                      title={t("Future recurrence preview")}
                    />
                  ) : (
                    <Cb
                      task={entry.task}
                      onToggle={() =>
                        setStatus.mutate({
                          id: entry.task.id,
                          nextStatus:
                            entry.task.status === "done" ? "todo" : "done",
                        })
                      }
                    />
                  )}
                  <button
                    type="button"
                    className="trunc tl"
                    style={{ fontWeight: 700 }}
                    onClick={() => setOpenId(entry.task.id)}
                  >
                    {entry.label}
                  </button>
                  <i className={cn("dot sp", STATUS_TONE[entry.task.status])} />
                </div>
                <div className="note" style={{ marginLeft: 23 }}>
                  Task · {taskCode(entry.task)}
                  {entry.task.estimate
                    ? t(" · {0} points", entry.task.estimate)
                    : ""}
                  {entry.task.projectId
                    ? ` · ${projectName.get(entry.task.projectId) ?? ""}`
                    : ""}
                </div>
              </div>
            ) : (
              <div key={entry.key} className="card cal-item">
                <div className="row">
                  <i className="dot g" />
                  <b>{entry.label}</b>
                </div>
                <div className="note" style={{ marginLeft: 15 }}>
                  Sprint
                </div>
              </div>
            ),
          )}
        </div>
        <div className="cal-nodate">
          <div className="eyebrow">
            {t("Tasks without a due date ·")} {unscheduled.length}
          </div>
          <p className="note" style={{ margin: "4px 0 8px" }}>
            {t(
              "These are not due on the selected date. Drag one onto a date, or click it to make it due on {0}.",
              selectedLabel,
            )}
          </p>
        </div>
        <div className="col cal-unsched">
          {unscheduled.map((task) => (
            <button
              key={task.id}
              type="button"
              draggable
              className="lr card cal-drag"
              onDragStart={(event) => dragStart(event, task)}
              onClick={() => moveTask(task.id, selectedUnix)}
            >
              <GripVertical className="dim" />
              <span className="trunc">{task.title}</span>
            </button>
          ))}
        </div>
        <div className="note" style={{ marginTop: "auto", paddingTop: 10 }}>
          {t(
            "The calendar shows local data: task due dates, sprint ranges, and reminders.",
          )}
        </div>
      </aside>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

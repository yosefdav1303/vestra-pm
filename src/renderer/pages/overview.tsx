import {
  ArrowUp,
  ArrowUpRight,
  File,
  FileText,
  Inbox,
  Plus,
  SlidersHorizontal,
  Sparkles,
  SquareKanban,
  Timer,
} from "lucide-react";
import { type FormEvent, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { Cb, PriorityChip, shortAgo } from "@/renderer/components/app/v2";
import { useFileAssets } from "@/renderer/hooks/use-files";
import { useFocusSessions } from "@/renderer/hooks/use-focus-sessions";
import { useCreateNote, useNotes } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useCreateTask,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import { greeting } from "@/renderer/lib/format";
import { dateLocale, days, plural, t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import {
  bucketTasks,
  DAY_SECS,
  dayStart,
  focusStats,
  formatDay,
  formatDuration,
} from "@/renderer/lib/planning";
import { getName } from "@/renderer/lib/profile";
import { cn } from "@/renderer/lib/utils";
import { useFocusStore } from "@/renderer/stores/focus-store";
import { useUiStore } from "@/renderer/stores/ui-store";

const FOCUS_TARGET = 4;
const REMINDERS_KEY = "vestra-notch-reminders";
const WIDGETS_KEY = "vestra-home-widgets";
const WIDGETS = [
  ["today", t("Today")],
  ["sprint", "Sprint"],
  ["recent", t("Recently opened")],
  ["focus", t("Focus")],
  ["agenda", "Agenda"],
  ["assistant", "Assistant"],
] as const;
type WidgetId = (typeof WIDGETS)[number][0];
type CaptureKind = "task" | "note" | "ingat";

const PROMPTS = [
  t("Summarize the active sprint"),
  t("What needs review?"),
  t("Draft a retro"),
];

function readList<T>(key: string): T[] {
  try {
    const value = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

export function OverviewPage() {
  const [name, setNameState] = useState(getName);
  useEffect(() => {
    const sync = () => setNameState(getName());
    window.addEventListener("vestra:profile", sync);
    return () => window.removeEventListener("vestra:profile", sync);
  }, []);
  const notes = useNotes();
  const tasks = useTasks();
  const sprints = useSprints();
  const files = useFileAssets();
  const projects = useProjects();
  const sessions = useFocusSessions();
  const setTaskStatus = useSetTaskStatus();
  const createTask = useCreateTask();
  const createNote = useCreateNote();
  const navigate = useNavigate();
  const setAssistantSeed = useUiStore((state) => state.setAssistantSeed);
  const [capture, setCapture] = useState("");
  const [kind, setKind] = useState<CaptureKind>("task");
  const [ask, setAsk] = useState("");
  const [openId, setOpenId] = useState<number | null>(null);
  const [widgetMenu, setWidgetMenu] = useState(false);
  const [hidden, setHidden] = useState<WidgetId[]>(() =>
    readList<WidgetId>(WIDGETS_KEY),
  );
  const [reminders, setReminders] = useState(() =>
    readList<{ id: number; text: string }>(REMINDERS_KEY),
  );

  const all = tasks.data ?? [];
  const buckets = useMemo(() => bucketTasks(tasks.data ?? []), [tasks.data]);
  const planned = buckets.overdue.length + buckets.today.length;
  const upcoming = buckets.upcoming.slice(0, 3);
  const undated = all.filter(
    (task) =>
      task.dueDate === null &&
      task.status !== "done" &&
      task.status !== "cancelled",
  ).length;
  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );
  const start = dayStart();

  const sprint =
    (sprints.data ?? []).find((item) => item.status === "active") ??
    (sprints.data ?? [])[0];
  const sprintTasks = sprint
    ? all.filter(
        (task) => task.sprintId === sprint.id && task.status !== "cancelled",
      )
    : [];
  const count = (status: Task["status"]) =>
    sprintTasks.filter((task) => task.status === status).length;
  const sprintDone = count("done");
  const sprintPercent = sprintTasks.length
    ? Math.round((sprintDone / sprintTasks.length) * 100)
    : 0;
  const daysLeft = sprint?.endsAt
    ? Math.ceil((sprint.endsAt - start) / DAY_SECS)
    : null;

  const stats = focusStats(sessions.data ?? []);

  const recent = [
    ...(notes.data ?? [])
      .filter((note) => note.folder !== "Archive")
      .map((note) => ({
        key: `n${note.id}`,
        icon: FileText,
        title: note.title,
        at: note.updatedAt,
        to: `/notes?note=${note.id}`,
      })),
    ...(files.data ?? []).map((file) => ({
      key: `f${file.id}`,
      icon: File,
      title: file.name,
      at: file.updatedAt,
      to: "/files",
    })),
    ...(sprints.data ?? []).map((item) => ({
      key: `s${item.id}`,
      icon: SquareKanban,
      title: `${item.name} — board`,
      at: item.updatedAt,
      to: "/scrum",
    })),
  ]
    .sort((a, b) => b.at - a.at)
    .slice(0, 6);

  const agenda = [
    ...buckets.today.slice(0, 2).map((task) => ({
      key: `t${task.id}`,
      when: t("Today"),
      tone: "b",
      text: task.title,
    })),
    ...reminders.slice(0, 2).map((item) => ({
      key: `r${item.id}`,
      when: t("Reminder"),
      tone: "a",
      text: item.text,
    })),
    ...(sprint?.endsAt
      ? [
          {
            key: "sprint",
            when: formatDay(sprint.endsAt),
            tone: "g",
            text: t("{0} ends", sprint.name),
          },
        ]
      : []),
  ].slice(0, 4);

  const show = (id: WidgetId) => !hidden.includes(id);
  const toggleWidget = (id: WidgetId) => {
    const next = hidden.includes(id)
      ? hidden.filter((item) => item !== id)
      : [...hidden, id];
    setHidden(next);
    localStorage.setItem(WIDGETS_KEY, JSON.stringify(next));
  };

  const toggle = (task: Task) =>
    setTaskStatus.mutate({
      id: task.id,
      nextStatus: task.status === "done" ? "todo" : "done",
    });

  const onCapture = (event: FormEvent) => {
    event.preventDefault();
    let text = capture.trim();
    let target = kind;
    const prefix = text.match(/^\/(task|note|ingat|remind)\s+/);
    if (prefix) {
      target = (prefix[1] === "remind" ? "ingat" : prefix[1]) as CaptureKind;
      text = text.slice(prefix[0].length).trim();
    }
    if (!text) return;
    const done = () => setCapture("");
    if (target === "task") {
      createTask.mutate(
        {
          title: text,
          description: "",
          priority: "medium",
          projectId: null,
          sprintId: null,
        },
        { onSuccess: done },
      );
    } else if (target === "note") {
      createNote.mutate(
        { title: text, folder: "Inbox", tags: "", body: "" },
        { onSuccess: done },
      );
    } else {
      // Pengingat dibagi dengan Notch lewat localStorage yang sama.
      const next = [
        ...readList<{ id: number; text: string }>(REMINDERS_KEY),
        { id: Date.now(), text },
      ];
      localStorage.setItem(REMINDERS_KEY, JSON.stringify(next));
      setReminders(next);
      toast.success(t("Reminder saved"));
      done();
    }
  };

  const onAsk = (prompt: string) => {
    if (!prompt.trim()) return;
    setAssistantSeed(prompt.trim());
    navigate("/assistant");
  };

  const startFocus = () => {
    const state = useFocusStore.getState();
    if (!state.running) {
      // Tombol ini selalu memulai fokus, bukan jeda yang sedang menunggu.
      if (state.phase === "break") state.skip();
      useFocusStore.getState().start();
    }
    navigate("/focus");
  };

  const row = (task: Task, trailing: "priority" | "date") => (
    <div key={task.id} className="lr act">
      <Cb task={task} onToggle={() => toggle(task)} />
      <button
        type="button"
        className="grow trunc tl"
        onClick={() => setOpenId(task.id)}
      >
        {task.title}
      </button>
      {trailing === "date" ? (
        <span className="dim">
          {task.dueDate ? formatDay(task.dueDate) : ""}
        </span>
      ) : (
        <>
          {task.dueDate !== null && task.dueDate < start ? (
            <span className="chip r">
              {days(Math.ceil((start - task.dueDate) / DAY_SECS))}
            </span>
          ) : (
            <PriorityChip priority={task.priority} />
          )}
          {task.projectId && projectName.get(task.projectId) ? (
            <span className="chip sq">{projectName.get(task.projectId)}</span>
          ) : null}
        </>
      )}
    </div>
  );

  const openTask = all.find((task) => task.id === openId);
  const middle = show("sprint") || show("recent");
  const right = show("focus") || show("agenda") || show("assistant");
  const columns = [show("today") && "1.25fr", middle && "1fr", right && "1fr"]
    .filter(Boolean)
    .join(" ");

  return (
    <div className="col home">
      <Crumbs items={["Home"]} />
      <div className="row home-head">
        <div>
          <div className="eyebrow">
            {new Date().toLocaleDateString(dateLocale(), {
              weekday: "long",
              day: "numeric",
              month: "long",
            })}
          </div>
          <h1 className="h1">
            {greeting()}
            {name ? `, ${name}` : ""}
          </h1>
        </div>
        <div className="sp row">
          <button type="button" className="btn" onClick={startFocus}>
            <Timer />
            {t("Start 25m focus")}
          </button>
          <div className="rel">
            <button
              type="button"
              className="btn"
              aria-expanded={widgetMenu}
              onClick={() => setWidgetMenu((value) => !value)}
            >
              <SlidersHorizontal />
              {t("Customize widgets")}
            </button>
            {widgetMenu ? (
              <div className="pop menu-pop">
                {WIDGETS.map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    className="mi"
                    onClick={() => toggleWidget(id)}
                  >
                    <span className={cn("cb", show(id) && "done")} />
                    <span className="grow">{label}</span>
                  </button>
                ))}
              </div>
            ) : null}
          </div>
        </div>
      </div>

      <form className="card row capture" onSubmit={onCapture}>
        <Plus className="dim" />
        <input
          value={capture}
          onChange={(event) => setCapture(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") setCapture("");
          }}
          aria-label={t("Quick capture")}
          placeholder={t(
            "Quick capture: type a task, note, or reminder, then Enter",
          )}
        />
        <span className="sp row">
          {(["task", "note", "ingat"] as const).map((item) => (
            <button
              key={item}
              type="button"
              className={cn("chip sq", kind === item && "sel")}
              aria-pressed={kind === item}
              onClick={() => setKind(item)}
            >
              /{item === "ingat" ? t("remind") : item}
            </button>
          ))}
          <span className="kbd">Enter</span>
        </span>
      </form>

      <div className="home-grid" style={{ gridTemplateColumns: columns }}>
        {show("today") ? (
          <div className="card pad col" style={{ gap: 4 }}>
            <div className="row" style={{ marginBottom: 6 }}>
              <h2 className="h2">{t("Today")}</h2>
              <span className="chip">
                {planned} {plural(planned, "task")}
              </span>
              <button
                type="button"
                className="sp btn g sm"
                onClick={() => navigate("/today")}
              >
                {t("Open Today")}
                <ArrowUpRight />
              </button>
            </div>
            {buckets.overdue.length > 0 ? (
              <>
                <div className="eyebrow red" style={{ margin: "4px 0" }}>
                  {t("Overdue ·")} {buckets.overdue.length}
                </div>
                {buckets.overdue
                  .slice(0, 3)
                  .map((task) => row(task, "priority"))}
              </>
            ) : null}
            {buckets.today.length > 0 ? (
              <>
                <div className="eyebrow amber" style={{ margin: "10px 0 4px" }}>
                  {t("Due today ·")} {buckets.today.length}
                </div>
                {buckets.today.slice(0, 4).map((task) => row(task, "priority"))}
              </>
            ) : null}
            {upcoming.length > 0 ? (
              <>
                <div className="eyebrow" style={{ margin: "10px 0 4px" }}>
                  {t("Up next ·")} {upcoming.length}
                </div>
                {upcoming.map((task) => row(task, "date"))}
              </>
            ) : null}
            {planned === 0 && upcoming.length === 0 ? (
              <p className="mut" style={{ padding: "8px 0" }}>
                {tasks.isPending
                  ? t("Loading tasks…")
                  : t(
                      "No tasks with a due date yet. Set dates from Tasks or Calendar.",
                    )}
              </p>
            ) : null}
            <div className="hr" style={{ marginTop: "auto" }} />
            <div className="row">
              <Inbox className="mut" />
              <span>
                {undated > 0
                  ? t("{0} open tasks have no due date", undated)
                  : t("Every open task has a due date")}
              </span>
              <button
                type="button"
                className="sp btn sm"
                onClick={() => navigate("/tasks")}
              >
                {t("Open Tasks")}
              </button>
            </div>
          </div>
        ) : null}

        {middle ? (
          <div className="col home-col">
            {show("sprint") ? (
              <div className="card pad">
                {sprint ? (
                  <>
                    <div className="row">
                      <h2 className="h2 trunc">{sprint.name}</h2>
                      <span
                        className={cn(
                          "chip",
                          sprint.status === "active" && "g",
                        )}
                      >
                        {sprint.status === "active"
                          ? t("active")
                          : sprint.status}
                      </span>
                      {daysLeft !== null ? (
                        <span className="sp mut">
                          {daysLeft >= 0
                            ? t("{0} days left", daysLeft)
                            : t("{0} days over", -daysLeft)}
                        </span>
                      ) : null}
                    </div>
                    <p className="mut" style={{ margin: "4px 0 12px" }}>
                      Goal: {sprint.goal || t("not set.")}
                    </p>
                    <div className="row" style={{ marginBottom: 6 }}>
                      <span>
                        {sprintDone} {t("of")} {sprintTasks.length}{" "}
                        {plural(sprintTasks.length, "task")}
                      </span>
                      <b className="sp">{sprintPercent}%</b>
                    </div>
                    <div className="bar g">
                      <i style={{ width: `${sprintPercent}%` }} />
                    </div>
                    <div className="row sprint-legend">
                      <span className="row">
                        <i className="dot" />
                        Backlog {count("backlog")}
                      </span>
                      <span className="row">
                        <i className="dot b" />
                        To do {count("todo")}
                      </span>
                      <span className="row">
                        <i className="dot a" />
                        In progress {count("in_progress")}
                      </span>
                      <span className="row">
                        <i className="dot v" />
                        Review {count("review")}
                      </span>
                      <span className="row">
                        <i className="dot g" />
                        Done {sprintDone}
                      </span>
                    </div>
                  </>
                ) : (
                  <>
                    <div className="row">
                      <h2 className="h2">Sprint</h2>
                      <button
                        type="button"
                        className="sp btn sm"
                        onClick={() => navigate("/scrum")}
                      >
                        {t("Create sprint")}
                      </button>
                    </div>
                    <p className="mut" style={{ marginTop: 4 }}>
                      {t(
                        "No sprint yet. Create one in Scrum to see its progress here.",
                      )}
                    </p>
                  </>
                )}
              </div>
            ) : null}
            {show("recent") ? (
              <div className="card pad col grow" style={{ gap: 2 }}>
                <div className="row" style={{ marginBottom: 6 }}>
                  <h2 className="h2">{t("Recently opened")}</h2>
                  <button
                    type="button"
                    className="sp btn g sm"
                    onClick={() => navigate("/notes")}
                  >
                    {t("All")}
                  </button>
                </div>
                {recent.length === 0 ? (
                  <p className="mut">{t("No pages or files yet.")}</p>
                ) : null}
                {recent.map((item) => {
                  const Icon = item.icon;
                  return (
                    <button
                      key={item.key}
                      type="button"
                      className="lr act"
                      onClick={() => navigate(item.to)}
                    >
                      <span className="pg-ic">
                        <Icon />
                      </span>
                      <span className="grow trunc">{item.title}</span>
                      <span className="dim">{shortAgo(item.at)}</span>
                    </button>
                  );
                })}
              </div>
            ) : null}
          </div>
        ) : null}

        {right ? (
          <div className="col home-col">
            {show("focus") ? (
              <div className="card pad">
                <div className="row">
                  <h2 className="h2">{t("Focus")}</h2>
                  <span className="sp mut">
                    target {FOCUS_TARGET} {t("sessions")}
                  </span>
                </div>
                <div className="row" style={{ marginTop: 10, gap: 14 }}>
                  <div className="display focus-big">
                    {formatDuration(stats.todaySeconds)}
                  </div>
                  <div className="mut" style={{ fontSize: 12 }}>
                    {stats.todayCount} {t("sessions done")}
                    <br />
                    streak {days(stats.streak)}
                  </div>
                </div>
                <div className="row focus-pips">
                  {Array.from({ length: FOCUS_TARGET }, (_, index) => (
                    <i
                      // biome-ignore lint/suspicious/noArrayIndexKey: pip statis berurutan
                      key={index}
                      className={cn(index < stats.todayCount && "on")}
                    />
                  ))}
                </div>
              </div>
            ) : null}
            {show("agenda") ? (
              <div className="card pad">
                <div className="row" style={{ marginBottom: 8 }}>
                  <h2 className="h2">Agenda</h2>
                  <button
                    type="button"
                    className="sp btn g sm"
                    onClick={() => navigate("/calendar")}
                  >
                    Calendar
                  </button>
                </div>
                {agenda.length === 0 ? (
                  <p className="mut">{t("Nothing coming up.")}</p>
                ) : null}
                {agenda.map((item) => (
                  <div key={item.key} className="lr" style={{ padding: 0 }}>
                    <span className="dim agenda-when">{item.when}</span>
                    <i className={`dot ${item.tone}`} />
                    <span className="grow trunc">{item.text}</span>
                  </div>
                ))}
              </div>
            ) : null}
            {show("assistant") ? (
              <div className="card pad col grow" style={{ gap: 8 }}>
                <div className="row">
                  <h2 className="h2">Assistant</h2>
                  <Sparkles className="sp mut" />
                </div>
                <p className="mut">
                  {t(
                    "Answers from local notes, tasks, and files. Sources are always shown.",
                  )}
                </p>
                <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
                  {PROMPTS.map((prompt) => (
                    <button
                      key={prompt}
                      type="button"
                      className="chip sq"
                      onClick={() => onAsk(prompt)}
                    >
                      {prompt}
                    </button>
                  ))}
                </div>
                <form
                  className="card row ask"
                  onSubmit={(event) => {
                    event.preventDefault();
                    onAsk(ask);
                  }}
                >
                  <input
                    className="grow"
                    value={ask}
                    onChange={(event) => setAsk(event.target.value)}
                    aria-label={t("Ask Assistant")}
                    placeholder={t("Ask about your workspace…")}
                  />
                  <button type="submit" aria-label={t("Send")} className="row">
                    <ArrowUp className="mut" />
                  </button>
                </form>
              </div>
            ) : null}
          </div>
        ) : null}
      </div>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

import {
  AlarmClock,
  Briefcase,
  Calendar,
  Check,
  CheckCheck,
  ChevronDown,
  ChevronUp,
  FileText,
  Flag,
  Repeat,
  Sparkles,
  User,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { PRIORITY_CHIP, shortAgo } from "@/renderer/components/app/v2";
import { useCreateNote } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useArchiveTask,
  useTasks,
  useTriageTask,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import {
  DAY_SECS,
  dateInputToUnix,
  dayStart,
  unixToDateInput,
} from "@/renderer/lib/planning";
import { taskUpdateInput } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

type Choice = {
  project: string;
  sprint: string;
  priority: string;
  owner: string;
  due: string;
};
type Tab = "triage" | "reminders" | "activity";
type Reminder = { id: number; text: string };

const REMINDERS_KEY = "vestra-notch-reminders";
const PRIORITIES = ["low", "medium", "high", "urgent"];

function readReminders(): Reminder[] {
  try {
    const value = JSON.parse(localStorage.getItem(REMINDERS_KEY) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

/** Task lain yang judulnya berbagi kata penting dengan task ini. */
function similarTask(task: Task, all: Task[]): Task | undefined {
  const words = new Set(
    task.title
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .filter((word) => word.length > 3),
  );
  let best: Task | undefined;
  let bestScore = 1;
  for (const other of all) {
    if (other.id === task.id || other.status === "cancelled") continue;
    const score = other.title
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .filter((word) => words.has(word)).length;
    if (score > bestScore) {
      best = other;
      bestScore = score;
    }
  }
  return best;
}

export function InboxPage() {
  const tasks = useTasks();
  const projects = useProjects();
  const sprints = useSprints();
  const triage = useTriageTask();
  const archive = useArchiveTask();
  const updateTask = useUpdateTask();
  const createNote = useCreateNote();

  const [tab, setTab] = useState<Tab>("triage");
  const [choices, setChoices] = useState<Record<number, Choice>>({});
  const [cursor, setCursor] = useState(0);
  const [triaged, setTriaged] = useState<number[]>([]);
  const [reminders, setReminders] = useState(readReminders);
  const [openId, setOpenId] = useState<number | null>(null);

  const all = tasks.data ?? [];
  const pending = useMemo(
    () =>
      (tasks.data ?? [])
        .filter((task) => task.needsTriage)
        .sort((a, b) => b.updatedAt - a.updatedAt),
    [tasks.data],
  );
  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );
  const start = dayStart();
  const cursorIndex = Math.min(cursor, Math.max(0, pending.length - 1));
  const current = pending[cursorIndex];

  const readChoice = (task: Task): Choice =>
    choices[task.id] ?? {
      project: task.projectId ? String(task.projectId) : "none",
      sprint: task.sprintId ? String(task.sprintId) : "none",
      priority: task.priority,
      owner: task.owner,
      due: unixToDateInput(task.dueDate),
    };
  const updateChoice = (task: Task, patch: Partial<Choice>) =>
    setChoices((value) => ({
      ...value,
      [task.id]: { ...readChoice(task), ...patch },
    }));

  const saveOne = async (task: Task) => {
    // Task yang sudah keluar dari inbox tidak ditriage ulang dengan pilihan lama.
    if (!pending.some((item) => item.id === task.id)) return;
    const choice = readChoice(task);
    try {
      if (choice.priority !== task.priority) {
        await updateTask.mutateAsync({
          id: task.id,
          input: taskUpdateInput(task, { priority: choice.priority }),
        });
      }
      await triage.mutateAsync({
        id: task.id,
        projectId: choice.project === "none" ? null : Number(choice.project),
        sprintId: choice.sprint === "none" ? null : Number(choice.sprint),
        owner: choice.owner.trim() || null,
        dueDate: dateInputToUnix(choice.due),
      });
      setTriaged((value) => [task.id, ...value.filter((id) => id !== task.id)]);
    } catch {
      // Toast error sudah ditampilkan hook mutasi.
    }
  };

  const saveAll = async () => {
    for (const task of pending) await saveOne(task);
  };

  const toNote = (task: Task) =>
    createNote.mutate(
      {
        title: task.title,
        folder: "Inbox",
        tags: "",
        body: task.description,
      },
      { onSuccess: () => archive.mutate(task.id) },
    );

  const saveReminders = (next: Reminder[]) => {
    localStorage.setItem(REMINDERS_KEY, JSON.stringify(next));
    setReminders(next);
  };
  const remind = (task: Task) => {
    saveReminders([...readReminders(), { id: Date.now(), text: task.title }]);
    toast.success(t("Reminder saved, also shown in the Notch"));
  };

  // Triage keyboard: J/K pindah, E atau Enter simpan, X abaikan, N jadi note.
  const keyRef = useRef<(event: KeyboardEvent) => void>(() => {});
  keyRef.current = (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || tab !== "triage")
      return;
    const target = event.target as HTMLElement | null;
    if (
      target?.closest(
        "a, input, textarea, select, button, [contenteditable], [role=dialog], [role=listbox], [role=combobox]",
      )
    )
      return;
    if (!current) return;
    const key = event.key.toLowerCase();
    if (key === "j" || event.key === "ArrowDown") {
      setCursor(Math.min(cursorIndex + 1, pending.length - 1));
    } else if (key === "k" || event.key === "ArrowUp") {
      setCursor(Math.max(cursorIndex - 1, 0));
    } else if (key === "e" || event.key === "Enter") {
      void saveOne(current);
    } else if (key === "x") {
      archive.mutate(current.id);
    } else if (key === "n") {
      toNote(current);
    } else {
      return;
    }
    event.preventDefault();
  };
  useEffect(() => {
    const handler = (event: KeyboardEvent) => keyRef.current(event);
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
  const currentId = current?.id;
  // biome-ignore lint/correctness/useExhaustiveDependencies: gulir hanya saat baris aktif berganti
  useEffect(() => {
    document
      .querySelector("[data-inbox-active=true]")
      ?.scrollIntoView({ block: "nearest" });
  }, [currentId]);

  const triagedTasks = triaged
    .map((id) => all.find((task) => task.id === id))
    .filter((task): task is Task => Boolean(task && !task.needsTriage));
  const activity = all
    .filter((task) => task.updatedAt >= start - 6 * DAY_SECS)
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 30);
  const choice = current ? readChoice(current) : null;
  const dueOptions = [
    [t("Today"), unixToDateInput(start + DAY_SECS / 2)],
    [t("Tomorrow"), unixToDateInput(start + DAY_SECS + DAY_SECS / 2)],
    [
      t("This week"),
      unixToDateInput(
        start + ((7 - new Date().getDay()) % 7) * DAY_SECS + DAY_SECS / 2,
      ),
    ],
  ] as const;
  const similar = current ? similarTask(current, all) : undefined;
  const busy = triage.isPending || updateTask.isPending;
  const openTask = all.find((task) => task.id === openId);

  return (
    <div className="inbox">
      <Crumbs items={["Inbox"]} />
      <div className="col inbox-list">
        <div style={{ padding: "14px 16px 0" }}>
          <div className="row">
            <h1 className="h1" style={{ fontSize: 20 }}>
              Inbox
            </h1>
            <button
              type="button"
              className="sp btn g sm"
              disabled={pending.length === 0 || busy}
              onClick={saveAll}
            >
              <CheckCheck />
              {t("Select all")}
            </button>
          </div>
          <div className="tabs" style={{ marginTop: 8 }}>
            <button
              type="button"
              className={cn("tab", tab === "triage" && "on")}
              onClick={() => setTab("triage")}
            >
              Triage{" "}
              {pending.length > 0 ? (
                <span className="chip r">{pending.length}</span>
              ) : null}
            </button>
            <button
              type="button"
              className={cn("tab", tab === "reminders" && "on")}
              onClick={() => {
                setReminders(readReminders());
                setTab("reminders");
              }}
            >
              {t("Reminder")} <span className="dim">{reminders.length}</span>
            </button>
            <button
              type="button"
              className={cn("tab", tab === "activity" && "on")}
              onClick={() => setTab("activity")}
            >
              {t("Activity")}
            </button>
          </div>
        </div>

        <div className="col inbox-rows">
          {tab === "triage" ? (
            <>
              {pending.map((task, index) => (
                <button
                  key={task.id}
                  type="button"
                  data-inbox-active={index === cursorIndex}
                  className={cn("lr item", index === cursorIndex && "hv")}
                  onClick={() => setCursor(index)}
                >
                  <i className="dot a" />
                  <div className="grow">
                    <b>{task.title}</b>
                    <p className="note">
                      {task.priority} · {shortAgo(task.updatedAt)}
                    </p>
                  </div>
                  {index < 9 && index === cursorIndex ? (
                    <span className="kbd">{index + 1}</span>
                  ) : null}
                </button>
              ))}
              {pending.length === 0 ? (
                <p className="note" style={{ padding: 10 }}>
                  {tasks.isPending
                    ? t("Loading inbox…")
                    : t(
                        "Inbox is clear. New captures from Home or the Notch land here.",
                      )}
                </p>
              ) : null}
              {triagedTasks.length > 0 ? (
                <>
                  <div className="eyebrow" style={{ padding: "14px 10px 4px" }}>
                    {t("Triaged today")}
                  </div>
                  {triagedTasks.map((task) => (
                    <button
                      key={task.id}
                      type="button"
                      className="lr mut act"
                      style={{ padding: "8px 10px" }}
                      onClick={() => setOpenId(task.id)}
                    >
                      <span className="cb done">
                        <Check />
                      </span>
                      <span className="grow trunc">{task.title}</span>
                      <span className="note">
                        →{" "}
                        {(task.projectId && projectName.get(task.projectId)) ||
                          t("No project")}
                      </span>
                    </button>
                  ))}
                </>
              ) : null}
            </>
          ) : tab === "reminders" ? (
            <>
              {reminders.map((item) => (
                <div key={item.id} className="lr item">
                  <i className="dot a" />
                  <div className="grow">
                    <b>{item.text}</b>
                    <p className="note">
                      {t("Reminders ·")} {shortAgo(Math.floor(item.id / 1000))}
                    </p>
                  </div>
                  <button
                    type="button"
                    className="ib"
                    aria-label={t("Delete reminder {0}", item.text)}
                    onClick={() =>
                      saveReminders(
                        readReminders().filter((entry) => entry.id !== item.id),
                      )
                    }
                  >
                    <X />
                  </button>
                </div>
              ))}
              {reminders.length === 0 ? (
                <p className="note" style={{ padding: 10 }}>
                  {t(
                    "No reminders yet. Create one from the Notch, Home (/remind), or the Remind later button.",
                  )}
                </p>
              ) : null}
            </>
          ) : (
            <>
              {activity.map((task) => (
                <button
                  key={task.id}
                  type="button"
                  className="lr act"
                  style={{ padding: "8px 10px" }}
                  onClick={() => setOpenId(task.id)}
                >
                  <span className={cn("cb", task.status === "done" && "done")}>
                    {task.status === "done" ? <Check /> : null}
                  </span>
                  <span className="grow trunc">{task.title}</span>
                  <span className="note">{shortAgo(task.updatedAt)}</span>
                </button>
              ))}
              {activity.length === 0 ? (
                <p className="note" style={{ padding: 10 }}>
                  {t("No activity this week.")}
                </p>
              ) : null}
            </>
          )}
        </div>
        <div className="note row inbox-keys">
          <span className="kbd">J</span>
          <span className="kbd">K</span>
          {t("move")}
          <span className="kbd">E</span>
          {t("save")}
          <span className="kbd">X</span>
          {t("dismiss")}
          <span className="kbd">N</span>
          {t("to note")}
        </div>
      </div>

      {current && choice ? (
        <div className="col inbox-detail">
          <div className="row">
            <span className="chip a">{t("needs triage")}</span>
            <span className="note">
              {cursorIndex + 1} {t("of")} {pending.length}
            </span>
            <button
              type="button"
              className="sp ib b"
              aria-label={t("Previous item")}
              disabled={cursorIndex === 0}
              onClick={() => setCursor(cursorIndex - 1)}
            >
              <ChevronUp />
            </button>
            <button
              type="button"
              className="ib b"
              aria-label={t("Next item")}
              disabled={cursorIndex >= pending.length - 1}
              onClick={() => setCursor(cursorIndex + 1)}
            >
              <ChevronDown />
            </button>
          </div>
          <h1 className="h1" style={{ fontSize: 24 }}>
            {current.title}
          </h1>
          <p className="mut" style={{ fontSize: 13.5 }}>
            {current.description || t("No description.")}
          </p>
          <div className="card pad">
            <div className="eyebrow" style={{ marginBottom: 8 }}>
              {t("Fill in, then save")}
            </div>
            <div className="prop tall">
              <span>
                <Briefcase />
                Project
              </span>
              <span>
                <select
                  className="btn sm"
                  aria-label="Project"
                  value={choice.project}
                  onChange={(event) =>
                    updateChoice(current, { project: event.target.value })
                  }
                >
                  <option value="none">{t("No project")}</option>
                  {projects.data?.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.name}
                    </option>
                  ))}
                </select>
              </span>
            </div>
            <div className="prop tall">
              <span>
                <Repeat />
                Sprint
              </span>
              <span>
                <select
                  className="btn sm"
                  aria-label="Sprint"
                  value={choice.sprint}
                  onChange={(event) =>
                    updateChoice(current, { sprint: event.target.value })
                  }
                >
                  <option value="none">Backlog</option>
                  {sprints.data?.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.name}
                    </option>
                  ))}
                </select>
              </span>
            </div>
            <div className="prop tall">
              <span>
                <Flag />
                {t("Priority")}
              </span>
              <span className="row" style={{ gap: 5 }}>
                {PRIORITIES.map((item) => (
                  <button
                    key={item}
                    type="button"
                    aria-pressed={choice.priority === item}
                    className={cn(
                      "chip",
                      choice.priority === item &&
                        `pick ${PRIORITY_CHIP[item] || "n"}`,
                    )}
                    onClick={() => updateChoice(current, { priority: item })}
                  >
                    {item}
                  </button>
                ))}
              </span>
            </div>
            <div className="prop tall">
              <span>
                <Calendar />
                Due
              </span>
              <span className="row" style={{ gap: 5 }}>
                {dueOptions.map(([label, value]) => (
                  <button
                    key={label}
                    type="button"
                    aria-pressed={choice.due === value}
                    className={cn("chip sq", choice.due === value && "pick n")}
                    onClick={() =>
                      updateChoice(current, {
                        due: choice.due === value ? "" : value,
                      })
                    }
                  >
                    {label}
                  </button>
                ))}
                <input
                  type="date"
                  aria-label={t("Pick a date")}
                  className="chip sq date"
                  value={choice.due}
                  onChange={(event) =>
                    updateChoice(current, { due: event.target.value })
                  }
                />
              </span>
            </div>
            <div className="prop tall">
              <span>
                <User />
                Owner
              </span>
              <span className="row">
                <span className="av">
                  {(choice.owner.trim()[0] ?? "?").toUpperCase()}
                </span>
                <input
                  className="inp"
                  aria-label="Owner"
                  placeholder={t("name")}
                  value={choice.owner}
                  onChange={(event) =>
                    updateChoice(current, { owner: event.target.value })
                  }
                />
              </span>
            </div>
          </div>
          <div className="row">
            <button
              type="button"
              className="btn p"
              disabled={busy}
              onClick={() => saveOne(current)}
            >
              {t("Save as task")} <span className="kbd on-p">E</span>
            </button>
            <button
              type="button"
              className="btn"
              disabled={createNote.isPending}
              onClick={() => toNote(current)}
            >
              <FileText />
              {t("Turn into note")}
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => remind(current)}
            >
              <AlarmClock />
              {t("Remind later")}
            </button>
            <button
              type="button"
              className="btn g sp"
              onClick={() => archive.mutate(current.id)}
            >
              {t("Dismiss")}
            </button>
          </div>
          {similar ? (
            <div className="card pad row mut" style={{ marginTop: "auto" }}>
              <Sparkles />
              <span className="grow">
                {t('Suggestion: similar to "')}
                {similar.title}
                {t('". Merge?')}
              </span>
              <button
                type="button"
                className="btn sm"
                onClick={() => setOpenId(similar.id)}
              >
                {t("View")}
              </button>
            </div>
          ) : null}
        </div>
      ) : (
        <div className="col inbox-detail">
          <h1 className="h1" style={{ fontSize: 24 }}>
            {t("Inbox clear")}
          </h1>
          <p className="mut" style={{ fontSize: 13.5 }}>
            {t(
              "Every capture has a place. Dismissed items can be restored from Archive.",
            )}
          </p>
        </div>
      )}

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

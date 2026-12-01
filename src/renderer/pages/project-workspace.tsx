import { useQueryClient } from "@tanstack/react-query";
import {
  Archive,
  ArrowLeft,
  ChartGantt,
  FileText,
  LayoutDashboard,
  Paperclip,
  Plus,
  SquareCheck,
  SquareKanban,
} from "lucide-react";
import { type FormEvent, useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { FileShelf, folderSegment } from "@/renderer/components/app/file-shelf";
import { Pick } from "@/renderer/components/app/pick";
import {
  ProjectBoard,
  ProjectTimeline,
} from "@/renderer/components/app/project-views";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Cb, Due, PriorityChip, shortAgo } from "@/renderer/components/app/v2";
import { useFileAssets } from "@/renderer/hooks/use-files";
import { useNotes } from "@/renderer/hooks/use-notes";
import {
  useArchiveProject,
  useUpdateProject,
} from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useSetTaskStatus, useTasks } from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import { setProjectStatus } from "@/renderer/lib/ipc/projects";
import type { Project, Task } from "@/renderer/lib/ipc/schemas";
import { createTask, triageTask } from "@/renderer/lib/ipc/tasks";
import {
  DAY_SECS,
  dateInputToUnix,
  dayStart,
  formatDay,
} from "@/renderer/lib/planning";
import { queryKeys } from "@/renderer/lib/query/keys";
import { STATUS_LABEL } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { taskCode } from "./tasks";

type Tab = "overview" | "tasks" | "files" | "notes" | "board" | "timeline";
type Filter = "open" | "done" | "late";

const PROJECT_COLORS = ["#5b9dff", "#ef6b6b", "#5fd08f", "#e5b454", "#b48cff"];
const PROJECT_STATUS = ["planned", "active", "paused", "done"];
const STATUS_NAME: Record<string, string> = {
  planned: "Planned",
  active: "Active",
  paused: "On hold",
  done: "Done",
};

/** Halaman satu project: ringkasan, task, file, dan note di satu tempat. */
export function ProjectWorkspace({
  project,
  onBack,
  initialTab,
}: {
  project: Project;
  onBack: () => void;
  initialTab?: Tab | null;
}) {
  const tasks = useTasks();
  const notes = useNotes();
  const sprints = useSprints();
  const files = useFileAssets();
  const setStatus = useSetTaskStatus();
  const updateProject = useUpdateProject();
  const archiveProject = useArchiveProject();
  const [confirmArchive, setConfirmArchive] = useState(false);
  const queryClient = useQueryClient();
  const navigate = useNavigate();

  const [tab, setTab] = useState<Tab>(initialTab ?? "overview");
  const [filter, setFilter] = useState<Filter>("open");
  const [title, setTitle] = useState("");
  const [due, setDue] = useState("");
  const [adding, setAdding] = useState(false);
  const [openId, setOpenId] = useState<number | null>(null);
  const [draft, setDraft] = useState({
    name: project.name,
    description: project.description,
  });

  const today = dayStart();
  const items = (tasks.data ?? []).filter(
    (task) => task.projectId === project.id && task.status !== "cancelled",
  );
  const isLate = (task: Task) =>
    task.status !== "done" && task.dueDate !== null && task.dueDate < today;
  const byDue = (a: Task, b: Task) =>
    (a.dueDate ?? Number.MAX_SAFE_INTEGER) -
    (b.dueDate ?? Number.MAX_SAFE_INTEGER);
  const open = items.filter((task) => task.status !== "done").sort(byDue);
  const done = items
    .filter((task) => task.status === "done")
    .sort((a, b) => b.updatedAt - a.updatedAt);
  const late = open.filter(isLate);
  const percent = items.length
    ? Math.round((done.length / items.length) * 100)
    : 0;
  const target = items.reduce<number | null>(
    (latest, task) =>
      task.dueDate !== null ? Math.max(latest ?? 0, task.dueDate) : latest,
    null,
  );
  const daysLeft =
    target === null ? null : Math.floor((target - today) / DAY_SECS);
  const milestones = items.filter((task) => task.dueDate !== null).sort(byDue);
  const pages = (notes.data ?? []).filter(
    (note) => note.projectId === project.id && note.folder !== "Archive",
  );
  const fileCount = (files.data ?? []).filter(
    (file) => file.projectId === project.id,
  ).length;
  const sprintName = new Map(
    (sprints.data ?? []).map((sprint) => [sprint.id, sprint.name]),
  );
  const activity = [...items]
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 4);
  const openTask = items.find((task) => task.id === openId);
  const shown = filter === "open" ? open : filter === "done" ? done : late;

  const toggle = (task: Task) =>
    setStatus.mutate({
      id: task.id,
      nextStatus: task.status === "done" ? "todo" : "done",
    });

  const addTask = async (event: FormEvent) => {
    event.preventDefault();
    const name = title.trim();
    if (!name || adding) return;
    setAdding(true);
    try {
      const task = await createTask({
        title: name,
        description: "",
        priority: "medium",
        projectId: project.id,
        sprintId: null,
      });
      // Task yang dibuat di dalam project langsung masuk project itu.
      await triageTask(task.id, project.id, null, null, dateInputToUnix(due));
      setTitle("");
      setDue("");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      setAdding(false);
    }
  };

  const saveDraft = () => {
    const name = draft.name.trim();
    const description = draft.description.trim();
    if (!name) return setDraft({ ...draft, name: project.name });
    if (name === project.name && description === project.description) return;
    updateProject.mutate({ id: project.id, input: { name, description } });
  };

  const changeStatus = (status: string) =>
    void setProjectStatus(project.id, status)
      .then(() =>
        queryClient.invalidateQueries({ queryKey: queryKeys.projects }),
      )
      .catch((error: Error) => toast.error(error.message));

  const addRow = (
    <form className="row pw-add" onSubmit={addTask}>
      <Plus />
      <input
        className="grow"
        value={title}
        aria-label={t("New task")}
        placeholder={t("Add a task, then Enter")}
        onChange={(event) => setTitle(event.target.value)}
      />
      <input
        type="date"
        value={due}
        aria-label={t("Due date")}
        onChange={(event) => setDue(event.target.value)}
      />
      <button type="submit" className="btn sm" disabled={adding}>
        {t("Add")}
      </button>
    </form>
  );

  const taskLine = (task: Task) => (
    <div key={task.id} className="lr ms">
      <Cb task={task} onToggle={() => toggle(task)} />
      <button
        type="button"
        className={cn("tl grow trunc", task.status === "done" && "mut")}
        onClick={() => setOpenId(task.id)}
      >
        {task.title}
      </button>
      <Due task={task} />
    </div>
  );

  const tabs: Array<{ id: Tab; label: string; icon: typeof Plus }> = [
    { id: "overview", label: t("Overview"), icon: LayoutDashboard },
    { id: "tasks", label: `Tasks · ${items.length}`, icon: SquareCheck },
    { id: "files", label: `${t("Files")} · ${fileCount}`, icon: Paperclip },
    { id: "notes", label: `Notes · ${pages.length}`, icon: FileText },
    { id: "board", label: t("Board"), icon: SquareKanban },
    { id: "timeline", label: "Timeline", icon: ChartGantt },
  ];

  return (
    <div className="col pw">
      <div className="row pw-head">
        <button
          type="button"
          className="ib b"
          aria-label={t("Back to projects")}
          title={t("Back to projects")}
          onClick={onBack}
        >
          <ArrowLeft />
        </button>
        <div className="col grow pw-title">
          <input
            className="h1"
            value={draft.name}
            aria-label={t("Project name")}
            onChange={(event) =>
              setDraft({ ...draft, name: event.target.value })
            }
            onBlur={saveDraft}
            onKeyDown={(event) => {
              if (event.key === "Enter") event.currentTarget.blur();
            }}
          />
          <textarea
            className="mut proj-desc"
            rows={Math.min(4, draft.description.split("\n").length)}
            value={draft.description}
            aria-label={t("Project description")}
            placeholder={t("Add a short description")}
            onChange={(event) =>
              setDraft({ ...draft, description: event.target.value })
            }
            onBlur={saveDraft}
          />
        </div>
        <span className="row">
          {PROJECT_COLORS.map((color) => (
            <button
              key={color}
              type="button"
              className="pcolor"
              aria-label={t("Project color {0}", color)}
              aria-pressed={project.color === color}
              style={{
                background: color,
                outline:
                  project.color === color
                    ? "2px solid var(--fg)"
                    : "2px solid transparent",
                outlineOffset: 1,
              }}
              onClick={() =>
                // Memakai draft, bukan cache query: blur input dan klik swatch
                // menulis bersamaan, jadi keduanya harus membawa teks yang sama.
                updateProject.mutate({
                  id: project.id,
                  input: {
                    name: draft.name.trim() || project.name,
                    description: draft.description.trim(),
                    color,
                  },
                })
              }
            />
          ))}
        </span>
        <Pick
          aria-label={t("Project status")}
          value={project.status}
          onChange={(event) => changeStatus(event.target.value)}
        >
          {PROJECT_STATUS.map((key) => (
            <option key={key} value={key}>
              {t(STATUS_NAME[key])}
            </option>
          ))}
        </Pick>
        <button type="button" className="btn p" onClick={() => setTab("tasks")}>
          <Plus />
          {t("Add task")}
        </button>
        {confirmArchive ? (
          <button
            type="button"
            className="btn"
            onClick={() =>
              archiveProject.mutate(project.id, { onSuccess: onBack })
            }
          >
            {t("Archive?")}
          </button>
        ) : (
          <button
            type="button"
            className="ib b"
            aria-label={t("Archive project")}
            title={t("Archive project")}
            onClick={() => setConfirmArchive(true)}
          >
            <Archive />
          </button>
        )}
      </div>

      <div className="tabs">
        {tabs.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            type="button"
            className={cn("tab", tab === id && "on")}
            onClick={() => setTab(id)}
          >
            <Icon />
            {label}
          </button>
        ))}
      </div>

      {tab === "overview" ? (
        <div className="col pw-body">
          <div className="pw-kpi">
            <div className="card">
              <span className="mut">{t("Progress")}</span>
              <b>{percent}%</b>
              <div className="bar g">
                <i style={{ width: `${percent}%` }} />
              </div>
            </div>
            <div className="card">
              <span className="mut">{t("Open tasks")}</span>
              <b>{open.length}</b>
              <span className="dim">
                {t("{0} of {1} done", done.length, items.length)}
              </span>
            </div>
            <div className="card">
              <span className="mut">{t("Overdue")}</span>
              <b className={late.length > 0 ? "red" : undefined}>
                {late.length}
              </b>
              <span className="dim trunc">
                {late[0]?.title ?? t("Nothing overdue")}
              </span>
            </div>
            <div className="card">
              <span className="mut">
                {daysLeft !== null && daysLeft < 0
                  ? t("Days past target")
                  : t("Days left")}
              </span>
              <b>{daysLeft === null ? "—" : Math.abs(daysLeft)}</b>
              <span className="dim">
                {target === null
                  ? t("No due dates yet")
                  : t("Target {0}", formatDay(target))}
              </span>
            </div>
          </div>
          <div className="pw-grid">
            <div className="col">
              <div className="card pad col">
                <div className="row">
                  <span className="eyebrow">{t("Next up")}</span>
                  <button
                    type="button"
                    className="link sp"
                    onClick={() => setTab("tasks")}
                  >
                    {t("All tasks")}
                  </button>
                </div>
                {open.length === 0 ? (
                  <div className="note">{t("No open tasks.")}</div>
                ) : null}
                {open.slice(0, 5).map(taskLine)}
                {addRow}
              </div>
              <div className="card pad col">
                <span className="eyebrow">{t("Milestones")}</span>
                {milestones.length === 0 ? (
                  <div className="note">
                    {t(
                      "Tasks with a due date in this project show up as milestones.",
                    )}
                  </div>
                ) : null}
                {milestones.slice(0, 5).map(taskLine)}
              </div>
            </div>
            <div className="col">
              <div className="card pad col">
                <span className="eyebrow">{t("Files")}</span>
                <FileShelf
                  folder={`Projects/${folderSegment(project.name, `Project ${project.id}`)}`}
                  owner={{ projectId: project.id }}
                />
              </div>
              <div className="card pad col">
                <div className="row">
                  <span className="eyebrow">Notes</span>
                  <button
                    type="button"
                    className="link sp"
                    onClick={() => setTab("notes")}
                  >
                    {t("All notes")}
                  </button>
                </div>
                {pages.length === 0 ? (
                  <div className="note">{t("No notes in this project.")}</div>
                ) : null}
                {pages.slice(0, 4).map((note) => (
                  <button
                    key={note.id}
                    type="button"
                    className="lr ms tl"
                    onClick={() => navigate(`/notes?note=${note.id}`)}
                  >
                    <FileText />
                    <span className="grow trunc">{note.title}</span>
                  </button>
                ))}
              </div>
              <div className="card pad col">
                <span className="eyebrow">{t("Activity")}</span>
                {activity.length === 0 ? (
                  <div className="note">{t("No activity yet.")}</div>
                ) : null}
                {activity.map((task) => (
                  <div key={task.id} className="note">
                    {shortAgo(task.updatedAt)} · {task.title} ·{" "}
                    {STATUS_LABEL[task.status]}
                  </div>
                ))}
              </div>
            </div>
          </div>
        </div>
      ) : null}

      {tab === "tasks" ? (
        <div className="col pw-body">
          <div className="row" style={{ gap: 6 }}>
            {(
              [
                ["open", t("Open"), open.length],
                ["done", t("Done"), done.length],
                ["late", t("Overdue"), late.length],
              ] as Array<[Filter, string, number]>
            ).map(([id, label, count]) => (
              <button
                key={id}
                type="button"
                className={cn("chip sq", filter === id && "sel")}
                onClick={() => setFilter(id)}
              >
                {label} · {count}
              </button>
            ))}
            <button
              type="button"
              className="btn sm sp"
              onClick={() => setTab("board")}
            >
              <SquareKanban />
              {t("Open as board")}
            </button>
          </div>
          <div className="card pw-table">
            <table className="db">
              <thead>
                <tr>
                  <th style={{ width: 34 }} />
                  <th style={{ width: 84 }}>ID</th>
                  <th>Task</th>
                  <th>Status</th>
                  <th>{t("Priority")}</th>
                  <th>{t("Due")}</th>
                  <th>Sprint</th>
                </tr>
              </thead>
              <tbody>
                {shown.map((task) => (
                  <tr key={task.id} onClick={() => setOpenId(task.id)}>
                    <td
                      onClick={(event) => event.stopPropagation()}
                      onKeyDown={(event) => event.stopPropagation()}
                    >
                      <Cb task={task} onToggle={() => toggle(task)} />
                    </td>
                    <td className="dim">{taskCode(task)}</td>
                    <td>
                      <button
                        type="button"
                        className="tl"
                        onClick={() => setOpenId(task.id)}
                      >
                        {task.title}
                      </button>
                    </td>
                    <td>
                      <span className="chip">{STATUS_LABEL[task.status]}</span>
                    </td>
                    <td>
                      <PriorityChip priority={task.priority} />
                    </td>
                    <td>
                      <Due task={task} />
                    </td>
                    <td className="mut">
                      {sprintName.get(task.sprintId ?? 0) ?? "—"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {shown.length === 0 ? (
              <div className="note pad">{t("No tasks here.")}</div>
            ) : null}
            <div className="pw-addrow">{addRow}</div>
          </div>
        </div>
      ) : null}

      {tab === "board" ? (
        <div className="col pw-body">
          <ProjectBoard
            items={items}
            onOpen={setOpenId}
            projectId={project.id}
          />
        </div>
      ) : null}

      {tab === "timeline" ? (
        <div className="col pw-body">
          <ProjectTimeline items={items} onOpen={setOpenId} />
        </div>
      ) : null}

      {tab === "files" ? (
        <div className="col pw-body">
          <div className="card pad col">
            <FileShelf
              folder={`Projects/${folderSegment(project.name, `Project ${project.id}`)}`}
              owner={{ projectId: project.id }}
            />
          </div>
        </div>
      ) : null}

      {tab === "notes" ? (
        <div className="col pw-body">
          <div className="row">
            <span className="mut">{t("Notes in this project.")}</span>
            <button
              type="button"
              className="btn sm sp"
              onClick={() => navigate(`/notes?new=1&project=${project.id}`)}
            >
              <Plus />
              {t("New note")}
            </button>
          </div>
          <div className="card pad col">
            {pages.length === 0 ? (
              <div className="note">{t("No notes in this project.")}</div>
            ) : null}
            {pages.map((note) => (
              <button
                key={note.id}
                type="button"
                className="lr ms tl"
                onClick={() => navigate(`/notes?note=${note.id}`)}
              >
                <FileText />
                <span className="grow trunc">{note.title}</span>
                <span className="dim">{shortAgo(note.updatedAt)}</span>
              </button>
            ))}
          </div>
        </div>
      ) : null}

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

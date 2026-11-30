import { useQueryClient } from "@tanstack/react-query";
import {
  Archive,
  Briefcase,
  Calendar,
  FileText,
  LayoutGrid,
  Plus,
  Repeat,
  SquareCheck,
  Table2,
  User,
} from "lucide-react";
import { type FormEvent, useEffect, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { FileShelf, folderSegment } from "@/renderer/components/app/file-shelf";
import { Pick } from "@/renderer/components/app/pick";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { Cb, shortAgo } from "@/renderer/components/app/v2";
import { useNotes } from "@/renderer/hooks/use-notes";
import {
  useArchiveProject,
  useCreateProject,
  useProjects,
  useUpdateProject,
} from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useSetTaskStatus, useTasks } from "@/renderer/hooks/use-tasks";
import { dateLocale, plural, t } from "@/renderer/lib/i18n";
import { setProjectStatus } from "@/renderer/lib/ipc/projects";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { createTask, triageTask } from "@/renderer/lib/ipc/tasks";
import { dateInputToUnix, dayStart, formatDay } from "@/renderer/lib/planning";
import { queryKeys } from "@/renderer/lib/query/keys";
import { STATUS_LABEL } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

const STATUS: Record<string, { label: string; tone: string }> = {
  active: { label: t("active"), tone: "g" },
  planned: { label: t("planned"), tone: "" },
  paused: { label: t("on hold"), tone: "" },
  done: { label: t("done"), tone: "b" },
  archived: { label: t("archived"), tone: "" },
};

export function ProjectsPage() {
  const projects = useProjects();
  const tasks = useTasks();
  const sprints = useSprints();
  const notes = useNotes();
  const createProject = useCreateProject();
  const updateProject = useUpdateProject();
  const archiveProject = useArchiveProject();
  const setStatus = useSetTaskStatus();
  const navigate = useNavigate();

  const [view, setView] = useState<"cards" | "table">("cards");
  const [params] = useSearchParams();
  const [picked, setPicked] = useState<number | null>(
    Number(params.get("project")) || null,
  );
  const [showDone, setShowDone] = useState(false);
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [draft, setDraft] = useState({ name: "", description: "" });
  const [confirmArchive, setConfirmArchive] = useState(false);
  const queryClient = useQueryClient();
  const [taskTitle, setTaskTitle] = useState("");
  const [taskDue, setTaskDue] = useState("");
  const [adding, setAdding] = useState(false);
  const [openId, setOpenId] = useState<number | null>(null);

  const addTask = async (event: FormEvent, projectId: number) => {
    event.preventDefault();
    const title = taskTitle.trim();
    if (!title || adding) return;
    setAdding(true);
    try {
      const task = await createTask({
        title,
        description: "",
        priority: "medium",
        projectId,
        sprintId: null,
      });
      // Task yang dibuat di dalam project tidak perlu lewat Inbox.
      await triageTask(
        task.id,
        projectId,
        null,
        null,
        dateInputToUnix(taskDue),
      );
      setTaskTitle("");
      setTaskDue("");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      setAdding(false);
    }
  };

  const list = (projects.data ?? []).filter(
    (project) => project.status !== "archived",
  );
  const start = dayStart();
  const stats = useMemo(() => {
    const map = new Map<
      number,
      { items: Task[]; done: number; late: number; target: number | null }
    >();
    for (const task of tasks.data ?? []) {
      if (task.projectId === null || task.status === "cancelled") continue;
      const entry = map.get(task.projectId) ?? {
        items: [],
        done: 0,
        late: 0,
        target: null,
      };
      entry.items.push(task);
      if (task.status === "done") entry.done += 1;
      else if (task.dueDate !== null && task.dueDate < start) entry.late += 1;
      if (task.dueDate !== null)
        entry.target = Math.max(entry.target ?? 0, task.dueDate);
      map.set(task.projectId, entry);
    }
    return map;
  }, [tasks.data, start]);

  const current = list.find((project) => project.id === picked) ?? list[0];
  const currentId = current?.id;
  // biome-ignore lint/correctness/useExhaustiveDependencies: draf diisi ulang hanya saat project berganti
  useEffect(() => {
    setTaskTitle("");
    setTaskDue("");
    setDraft({
      name: current?.name ?? "",
      description: current?.description ?? "",
    });
    setConfirmArchive(false);
  }, [currentId]);

  const info = (id: number) => {
    const entry = stats.get(id);
    const total = entry?.items.length ?? 0;
    return {
      items: entry?.items ?? [],
      total,
      done: entry?.done ?? 0,
      late: entry?.late ?? 0,
      target: entry?.target ?? null,
      percent: total ? Math.round(((entry?.done ?? 0) / total) * 100) : 0,
    };
  };
  const badge = (status: string, late: number) =>
    late > 0
      ? { label: t("at risk"), tone: "r" }
      : (STATUS[status] ?? { label: status, tone: "" });

  const counts = list.reduce<Record<string, number>>((sum, project) => {
    const key = badge(project.status, info(project.id).late).label;
    sum[key] = (sum[key] ?? 0) + 1;
    return sum;
  }, {});

  const onCreate = (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return;
    createProject.mutate(
      { name: name.trim(), description: "" },
      {
        onSuccess: (project) => {
          setName("");
          setCreating(false);
          setPicked(project.id);
        },
      },
    );
  };

  const saveDraft = () => {
    if (!current || !draft.name.trim()) return;
    if (
      draft.name.trim() === current.name &&
      draft.description.trim() === current.description
    )
      return;
    updateProject.mutate({
      id: current.id,
      input: {
        name: draft.name.trim(),
        description: draft.description.trim(),
      },
    });
  };

  const detail = current ? info(current.id) : null;
  const owners = detail?.items.map((task) => task.owner).filter(Boolean) ?? [];
  const lead = [...new Set(owners)].sort(
    (a, b) =>
      owners.filter((item) => item === b).length -
      owners.filter((item) => item === a).length,
  )[0];
  const activeSprint = (sprints.data ?? []).find(
    (sprint) => sprint.projectId === current?.id && sprint.status === "active",
  );
  const milestones = (detail?.items ?? [])
    .filter((task) => task.dueDate !== null)
    .sort((a, b) => (a.dueDate ?? 0) - (b.dueDate ?? 0))
    .slice(0, 4);
  const open = (detail?.items ?? []).filter((task) => task.status !== "done");
  const finished = (detail?.items ?? []).filter(
    (task) => task.status === "done",
  );
  const changeStatus = (id: number, status: string) =>
    void setProjectStatus(id, status)
      .then(() =>
        queryClient.invalidateQueries({ queryKey: queryKeys.projects }),
      )
      .catch((error: Error) => toast.error(error.message));
  const openTask = (tasks.data ?? []).find((task) => task.id === openId);
  const activity = [...(detail?.items ?? [])]
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 3);
  const pageCount = (notes.data ?? []).filter(
    (note) => current && note.folder === current.name,
  ).length;

  return (
    <div className="col" style={{ height: "100%", gap: 14 }}>
      <Crumbs items={["Work", "Projects"]} />
      <div className="row">
        <h1 className="h1" style={{ fontSize: 22 }}>
          Projects
        </h1>
        <span className="mut">
          {Object.entries(counts)
            .map(([key, value]) => `${value} ${key}`)
            .join(" · ") || t("no projects yet")}
        </span>
        <span className="sp row">
          <button
            type="button"
            className={cn("btn sm", view !== "cards" && "g")}
            onClick={() => setView("cards")}
          >
            <LayoutGrid />
            {t("Cards")}
          </button>
          <button
            type="button"
            className={cn("btn sm", view !== "table" && "g")}
            onClick={() => setView("table")}
          >
            <Table2 />
            {t("Table")}
          </button>
          <button
            type="button"
            className="btn p"
            onClick={() => setCreating(true)}
          >
            <Plus />
            Project
          </button>
        </span>
      </div>

      <div className="proj-grid">
        <div className="proj-list">
          {view === "cards" ? (
            <div className="proj-cards">
              {list.map((project) => {
                const item = info(project.id);
                const state = badge(project.status, item.late);
                return (
                  <button
                    key={project.id}
                    type="button"
                    className={cn(
                      "card pad col proj-card",
                      project.id === current?.id && "on",
                    )}
                    onClick={() => setPicked(project.id)}
                  >
                    <div className="row">
                      <span className="pg-ic md">
                        <Briefcase />
                      </span>
                      <b className="display trunc" style={{ fontSize: 14 }}>
                        {project.name}
                      </b>
                      <span className={cn("chip sp", state.tone)}>
                        {state.label}
                      </span>
                    </div>
                    <p className="mut">
                      {project.description || t("No description yet.")}
                    </p>
                    <div className={cn("bar", state.tone === "r" ? "a" : "g")}>
                      <i style={{ width: `${item.percent}%` }} />
                    </div>
                    <div className="row" style={{ fontSize: 12 }}>
                      <span className="mut">
                        {item.done} / {item.total} {plural(item.total, "task")}
                      </span>
                      <span className="sp mut row" style={{ gap: 5 }}>
                        <Calendar />
                        {item.target ? formatDay(item.target) : "—"}
                      </span>
                    </div>
                  </button>
                );
              })}
              {creating ? (
                <form className="card pad col proj-card" onSubmit={onCreate}>
                  <input
                    // biome-ignore lint/a11y/noAutofocus: kartu ini dibuka untuk langsung mengetik
                    autoFocus
                    className="display"
                    style={{ fontSize: 14, fontWeight: 700 }}
                    value={name}
                    aria-label={t("Project name")}
                    placeholder={t("Project name, then Enter")}
                    onChange={(event) => setName(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") setCreating(false);
                    }}
                  />
                  <div className="row" style={{ marginTop: "auto" }}>
                    <button
                      type="button"
                      className="btn g sm sp"
                      onClick={() => setCreating(false)}
                    >
                      {t("Cancel")}
                    </button>
                    <button
                      type="submit"
                      className="btn p sm"
                      disabled={createProject.isPending || !name.trim()}
                    >
                      {t("Create")}
                    </button>
                  </div>
                </form>
              ) : (
                <div className="card pad row dim proj-new">
                  <button
                    type="button"
                    className="row"
                    onClick={() => setCreating(true)}
                  >
                    <Plus />
                    {t("New project")}
                  </button>
                  <span>{t("or")}</span>
                  <button
                    type="button"
                    className="link"
                    onClick={() => navigate("/templates")}
                  >
                    {t("from a template")}
                  </button>
                </div>
              )}
            </div>
          ) : (
            <table className="db">
              <thead>
                <tr>
                  <th>Project</th>
                  <th>Status</th>
                  <th>{t("Progress")}</th>
                  <th>Task</th>
                  <th>Target</th>
                </tr>
              </thead>
              <tbody>
                {list.map((project) => {
                  const item = info(project.id);
                  const state = badge(project.status, item.late);
                  return (
                    <tr
                      key={project.id}
                      className={cn(project.id === current?.id && "sel")}
                    >
                      <td style={{ fontWeight: 600 }}>
                        <button
                          type="button"
                          className="tl"
                          onClick={() => setPicked(project.id)}
                        >
                          {project.name}
                        </button>
                      </td>
                      <td>
                        <span className={cn("chip", state.tone)}>
                          {state.label}
                        </span>
                      </td>
                      <td>
                        <div className="bar g" style={{ width: 120 }}>
                          <i style={{ width: `${item.percent}%` }} />
                        </div>
                      </td>
                      <td className="mut">
                        {item.done} / {item.total}
                      </td>
                      <td className="mut">
                        {item.target ? formatDay(item.target) : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>

        {current && detail ? (
          <div className="card pad col proj-detail">
            <div className="row">
              <span className="pg-ic lg">
                <Briefcase />
              </span>
              <input
                className="h2 grow"
                aria-label={t("Project name")}
                value={draft.name}
                onChange={(event) =>
                  setDraft({ ...draft, name: event.target.value })
                }
                onBlur={saveDraft}
              />
              {detail.late > 0 ? (
                <span className="chip r">{t("at risk")}</span>
              ) : null}
            </div>
            <textarea
              className="mut inp proj-desc"
              aria-label={t("Project description")}
              placeholder={t("Write what this project is for.")}
              rows={2}
              value={draft.description}
              onChange={(event) =>
                setDraft({ ...draft, description: event.target.value })
              }
              onBlur={saveDraft}
            />
            <div>
              <div className="prop">
                <span>
                  <Briefcase />
                  Status
                </span>
                <Pick
                  aria-label={t("Project status")}
                  value={current.status}
                  onChange={(event) =>
                    changeStatus(current.id, event.target.value)
                  }
                >
                  {["planned", "active", "paused", "done"].map((key) => (
                    <option key={key} value={key}>
                      {STATUS[key].label}
                    </option>
                  ))}
                </Pick>
              </div>
              <div className="prop">
                <span>
                  <User />
                  Lead
                </span>
                <span className="row">
                  {lead ? (
                    <>
                      <span className="av">{lead[0].toUpperCase()}</span>
                      {lead}
                    </>
                  ) : (
                    <span className="dim">—</span>
                  )}
                </span>
              </div>
              <div className="prop">
                <span>
                  <Calendar />
                  Target
                </span>
                <span>
                  {detail.target
                    ? new Date(detail.target * 1000).toLocaleDateString(
                        dateLocale(),
                        { day: "numeric", month: "short", year: "numeric" },
                      )
                    : "—"}
                </span>
              </div>
              <div className="prop">
                <span>
                  <Repeat />
                  {t("Active sprint")}
                </span>
                <span>{activeSprint?.name ?? "—"}</span>
              </div>
            </div>
            <div className="hr" style={{ margin: "2px 0" }} />
            <div className="eyebrow">Tasks · {detail.total}</div>
            <form
              className="row proj-add"
              onSubmit={(event) => addTask(event, current.id)}
            >
              <input
                className="grow"
                aria-label={t("New task in this project")}
                placeholder={t("Add a task to this project…")}
                value={taskTitle}
                onChange={(event) => setTaskTitle(event.target.value)}
              />
              <input
                type="date"
                aria-label={t("Due date")}
                value={taskDue}
                onChange={(event) => setTaskDue(event.target.value)}
              />
              <button
                type="submit"
                className="btn p sm"
                disabled={!taskTitle.trim() || adding}
              >
                {t("Add")}
              </button>
            </form>
            {open.map((task) => (
              <div key={task.id} className="lr ms">
                <Cb
                  task={task}
                  onToggle={() =>
                    setStatus.mutate({ id: task.id, nextStatus: "done" })
                  }
                />
                <button
                  type="button"
                  className="tl grow trunc"
                  onClick={() => setOpenId(task.id)}
                >
                  {task.title}
                </button>
                <span className="dim">{STATUS_LABEL[task.status]}</span>
              </div>
            ))}
            {finished.length > 0 ? (
              <button
                type="button"
                className="tl note"
                onClick={() => setShowDone(!showDone)}
              >
                {showDone
                  ? t("Hide done tasks")
                  : t("Show {0} done", finished.length)}
              </button>
            ) : null}
            {showDone
              ? finished.map((task) => (
                  <div key={task.id} className="lr ms">
                    <Cb
                      task={task}
                      onToggle={() =>
                        setStatus.mutate({ id: task.id, nextStatus: "todo" })
                      }
                    />
                    <button
                      type="button"
                      className="tl grow trunc mut"
                      onClick={() => setOpenId(task.id)}
                    >
                      {task.title}
                    </button>
                  </div>
                ))
              : null}
            <div className="hr" style={{ margin: "2px 0" }} />
            <div className="eyebrow">{t("Files")}</div>
            <FileShelf
              folder={`Projects/${folderSegment(current.name, `Project ${current.id}`)}`}
              owner={{ projectId: current.id }}
            />
            <div className="hr" style={{ margin: "2px 0" }} />
            <div className="eyebrow">Milestone</div>
            {milestones.length === 0 ? (
              <div className="note">
                {t(
                  "Tasks with a due date in this project show up as milestones.",
                )}
              </div>
            ) : null}
            {milestones.map((task) => (
              <div key={task.id} className="lr ms">
                <Cb
                  task={task}
                  onToggle={() =>
                    setStatus.mutate({
                      id: task.id,
                      nextStatus: task.status === "done" ? "todo" : "done",
                    })
                  }
                />
                <span
                  className={cn("grow trunc", task.status === "done" && "mut")}
                >
                  {task.title}
                </span>
                <span
                  className={
                    task.status !== "done" &&
                    task.dueDate !== null &&
                    task.dueDate < start + 7 * 86_400
                      ? "amber"
                      : "dim"
                  }
                >
                  {task.dueDate ? formatDay(task.dueDate) : ""}
                </span>
              </div>
            ))}
            <div className="hr" style={{ margin: "2px 0" }} />
            <div className="eyebrow">{t("Connected")}</div>
            <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
              <button
                type="button"
                className="chip sq"
                onClick={() => navigate("/tasks")}
              >
                <SquareCheck />
                {detail.total} {plural(detail.total, "task")}
              </button>
              <button
                type="button"
                className="chip sq"
                onClick={() => navigate("/notes")}
              >
                <FileText />
                {pageCount} {t("pages")}
              </button>
              <span className="chip sq">
                <Repeat />
                {
                  (sprints.data ?? []).filter(
                    (sprint) => sprint.projectId === current.id,
                  ).length
                }{" "}
                sprint
              </span>
            </div>
            <div className="eyebrow" style={{ marginTop: 4 }}>
              {t("Activity")}
            </div>
            {activity.length === 0 ? (
              <div className="note">{t("No activity yet.")}</div>
            ) : null}
            {activity.map((task) => (
              <div key={task.id} className="note trunc">
                {shortAgo(task.updatedAt)} · {task.title} —{" "}
                {STATUS_LABEL[task.status]}
              </div>
            ))}
            <div className="row" style={{ marginTop: "auto" }}>
              <button
                type="button"
                className="btn grow center"
                onClick={() => navigate(`/scrum?project=${current.id}`)}
              >
                {t("Open board")}
              </button>
              <button
                type="button"
                className="btn grow center"
                onClick={() => navigate("/notes")}
              >
                {t("Open page")}
              </button>
              {confirmArchive ? (
                <button
                  type="button"
                  className="btn"
                  onClick={() => archiveProject.mutate(current.id)}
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
          </div>
        ) : (
          <div className="card pad col proj-detail">
            <h2 className="h2">{t("No projects yet")}</h2>
            <p className="mut">
              {projects.isPending
                ? t("Loading projects…")
                : t("Create a project to group tasks, sprints, and pages.")}
            </p>
          </div>
        )}
      </div>
      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

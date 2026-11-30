import {
  ArrowUpDown,
  Calendar,
  CalendarDays,
  ChartGantt,
  Check,
  ChevronDown,
  ChevronRight,
  CircleDot,
  Flag,
  Gauge,
  Hash,
  List,
  ListFilter,
  Plus,
  Repeat,
  Rows3,
  Settings2,
  SquareKanban,
  Table2,
  Type,
  User,
} from "lucide-react";
import { type FormEvent, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Pick } from "@/renderer/components/app/pick";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { Due, PRIORITY_CHIP, STATUS_TONE } from "@/renderer/components/app/v2";
import { WorkTabs } from "@/renderer/components/app/work-tabs";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useArchiveTask,
  useCreateTask,
  useSetTaskSprint,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import { plural, t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import { dayStart } from "@/renderer/lib/planning";
import {
  ALLOWED_STATUS,
  PRIORITY_RANK,
  STATUS_LABEL,
} from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

type SortKey = "due" | "priority" | "updated" | "title";
type StatusFilter = "open" | "all" | "done";
type GroupKey = "project" | "status" | "none";
type View = "table" | "list";
type Column =
  | "id"
  | "status"
  | "priority"
  | "due"
  | "owner"
  | "estimate"
  | "sprint";

const SORTS: Array<[SortKey, string]> = [
  ["due", "Due date"],
  ["priority", t("Priority")],
  ["updated", t("Last modified")],
  ["title", t("Title")],
];
const FILTERS: Array<[StatusFilter, string]> = [
  ["open", t("not done")],
  ["all", t("all")],
  ["done", t("done")],
];
const GROUPS: Array<[GroupKey, string]> = [
  ["project", "Project"],
  ["status", "Status"],
  ["none", t("none")],
];
const COLUMNS: Array<[Column, string]> = [
  ["id", "ID"],
  ["status", "Status"],
  ["priority", t("Priority")],
  ["due", "Due"],
  ["owner", "Owner"],
  ["estimate", t("Estimate")],
  ["sprint", "Sprint"],
];
const STATUS_ORDER: TaskStatus[] = ["in_progress", "todo", "blocked", "done"];

function next<T>(list: Array<[T, string]>, value: T): T {
  const index = list.findIndex(([key]) => key === value);
  return list[(index + 1) % list.length][0];
}
function label<T>(list: Array<[T, string]>, value: T): string {
  return list.find(([key]) => key === value)?.[1] ?? "";
}

function compare(sort: SortKey) {
  return (a: Task, b: Task) => {
    if (sort === "title") return a.title.localeCompare(b.title);
    if (sort === "updated") return b.updatedAt - a.updatedAt;
    if (sort === "priority") {
      return (
        (PRIORITY_RANK[a.priority] ?? 9) - (PRIORITY_RANK[b.priority] ?? 9) ||
        b.updatedAt - a.updatedAt
      );
    }
    // Task tanpa jatuh tempo selalu di bawah.
    if (a.dueDate === null && b.dueDate === null)
      return b.updatedAt - a.updatedAt;
    if (a.dueDate === null) return 1;
    if (b.dueDate === null) return -1;
    return a.dueDate - b.dueDate;
  };
}

export function taskCode(task: Task): string {
  return task.requirement || `TSK-${String(task.id).padStart(3, "0")}`;
}

export function TasksPage() {
  const tasks = useTasks();
  const projects = useProjects();
  const sprints = useSprints();
  const setStatus = useSetTaskStatus();
  const setSprint = useSetTaskSprint();
  const archive = useArchiveTask();
  const createTask = useCreateTask();
  const navigate = useNavigate();

  const [view, setView] = useState<View>("table");
  const [filter, setFilter] = useState<StatusFilter>("open");
  const [sort, setSort] = useState<SortKey>("due");
  const [groupBy, setGroupBy] = useState<GroupKey>("project");
  const [hiddenColumns, setHiddenColumns] = useState<Column[]>([]);
  const [columnMenu, setColumnMenu] = useState(false);
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [openId, setOpenId] = useState<number | null>(null);
  const [addingIn, setAddingIn] = useState<string | null>(null);
  const [title, setTitle] = useState("");

  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );
  const sprintName = useMemo(
    () => new Map((sprints.data ?? []).map((item) => [item.id, item.name])),
    [sprints.data],
  );

  const live = (tasks.data ?? []).filter((task) => task.status !== "cancelled");
  const rows = live
    .filter((task) =>
      filter === "all"
        ? true
        : filter === "done"
          ? task.status === "done"
          : task.status !== "done",
    )
    .sort(compare(sort));

  const groups = useMemo(() => {
    const out: Array<{
      key: string;
      name: string;
      projectId: number | null;
      items: Task[];
    }> = [];
    const push = (key: string, name: string, projectId: number | null) => {
      const items = rows.filter((task) =>
        groupBy === "project"
          ? (task.projectId ?? null) === projectId
          : groupBy === "status"
            ? task.status === key
            : true,
      );
      if (items.length > 0 || groupBy === "none")
        out.push({ key, name, projectId, items });
    };
    if (groupBy === "project") {
      for (const project of projects.data ?? [])
        push(`p${project.id}`, project.name, project.id);
      push("p0", t("No project"), null);
    } else if (groupBy === "status") {
      for (const status of STATUS_ORDER)
        push(status, STATUS_LABEL[status], null);
    } else {
      push("all", t("All tasks"), null);
    }
    return out;
  }, [rows, groupBy, projects.data]);

  const show = (column: Column) =>
    view === "table" && !hiddenColumns.includes(column);
  const columnCount = 3 + COLUMNS.filter(([id]) => show(id)).length;
  const start = dayStart();
  const openEstimate = live
    .filter((task) => task.status !== "done")
    .reduce((sum, task) => sum + (Number.parseFloat(task.estimate) || 0), 0);
  const lateCount = live.filter(
    (task) =>
      task.status !== "done" && task.dueDate !== null && task.dueDate < start,
  ).length;
  const picked = live.filter((task) => selected.has(task.id));

  const toggleSelected = (id: number) =>
    setSelected((value) => {
      const copy = new Set(value);
      if (copy.has(id)) copy.delete(id);
      else copy.add(id);
      return copy;
    });
  const toggleGroup = (key: string) =>
    setClosed((value) => {
      const copy = new Set(value);
      if (copy.has(key)) copy.delete(key);
      else copy.add(key);
      return copy;
    });

  const onAdd = (event: FormEvent, projectId: number | null) => {
    event.preventDefault();
    const text = title.trim();
    if (!text) return;
    createTask.mutate(
      {
        title: text,
        description: "",
        priority: "medium",
        projectId,
        sprintId: null,
      },
      { onSuccess: () => setTitle("") },
    );
  };

  const bulkStatus = (status: TaskStatus) => {
    for (const task of picked) {
      if (ALLOWED_STATUS[task.status].includes(status))
        setStatus.mutate({ id: task.id, nextStatus: status });
    }
  };
  const bulkSprint = (value: string) => {
    for (const task of picked)
      setSprint.mutate({
        id: task.id,
        sprintId: value === "none" ? null : Number(value),
      });
  };
  const bulkArchive = () => {
    for (const task of picked) archive.mutate(task.id);
    setSelected(new Set());
  };

  const openTask = (tasks.data ?? []).find((task) => task.id === openId);

  return (
    <div className="col" style={{ height: "100%" }}>
      <Crumbs items={["Work", "Tasks", "List"]} />
      <WorkTabs flush />
      <div style={{ padding: "18px 24px 0" }}>
        <div className="row">
          <h1 className="h1" style={{ fontSize: 22 }}>
            Tasks
          </h1>
          <span className="mut">
            {live.length} {plural(live.length, "task")} ·{" "}
            {projects.data?.length ?? 0}{" "}
            {plural(projects.data?.length ?? 0, "project")}
          </span>
        </div>
        <div className="tabs" style={{ marginTop: 10 }}>
          <button
            type="button"
            className={cn("tab", view === "table" && "on")}
            onClick={() => setView("table")}
          >
            <Table2 />
            {t("Table")}
          </button>
          <button
            type="button"
            className="tab"
            onClick={() => navigate("/scrum")}
          >
            <SquareKanban />
            Board
          </button>
          <button
            type="button"
            className="tab"
            onClick={() => navigate("/calendar")}
          >
            <CalendarDays />
            {t("Calendar")}
          </button>
          <button
            type="button"
            className="tab"
            onClick={() => navigate("/timeline")}
          >
            <ChartGantt />
            Timeline
          </button>
          <button
            type="button"
            className={cn("tab", view === "list" && "on")}
            onClick={() => setView("list")}
          >
            <List />
            {t("List")}
          </button>
          <span className="sp row" style={{ paddingBottom: 5 }}>
            <button
              type="button"
              className="btn sm"
              onClick={() => setFilter(next(FILTERS, filter))}
            >
              <ListFilter />
              Status: {label(FILTERS, filter)}
            </button>
            <button
              type="button"
              className="btn sm"
              onClick={() => setSort(next(SORTS, sort))}
            >
              <ArrowUpDown />
              {label(SORTS, sort)}
            </button>
            <button
              type="button"
              className="btn sm"
              onClick={() => setGroupBy(next(GROUPS, groupBy))}
            >
              <Rows3 />
              {t("Group:")} {label(GROUPS, groupBy)}
            </button>
            <span className="rel">
              <button
                type="button"
                className="btn g sm"
                aria-expanded={columnMenu}
                onClick={() => setColumnMenu((value) => !value)}
              >
                <Settings2 />
                {t("Properties")}
              </button>
              {columnMenu ? (
                <div className="pop menu-pop">
                  {COLUMNS.map(([id, name]) => (
                    <button
                      key={id}
                      type="button"
                      className="mi"
                      onClick={() =>
                        setHiddenColumns((value) =>
                          value.includes(id)
                            ? value.filter((item) => item !== id)
                            : [...value, id],
                        )
                      }
                    >
                      <span
                        className={cn(
                          "cb",
                          !hiddenColumns.includes(id) && "done",
                        )}
                      />
                      <span className="grow">{name}</span>
                    </button>
                  ))}
                </div>
              ) : null}
            </span>
          </span>
        </div>
      </div>

      <div className="db-wrap">
        <table className="db">
          <thead>
            <tr>
              <th style={{ width: 34 }} />
              {show("id") ? (
                <th style={{ width: 84 }}>
                  <Hash />
                  ID
                </th>
              ) : null}
              <th>
                <Type />
                Task
              </th>
              {show("status") ? (
                <th>
                  <CircleDot />
                  Status
                </th>
              ) : null}
              {show("priority") ? (
                <th>
                  <Flag />
                  {t("Priority")}
                </th>
              ) : null}
              {show("due") ? (
                <th>
                  <Calendar />
                  Due
                </th>
              ) : null}
              {show("owner") ? (
                <th>
                  <User />
                  Owner
                </th>
              ) : null}
              {show("estimate") ? (
                <th>
                  <Gauge />
                  {t("Estimate")}
                </th>
              ) : null}
              {show("sprint") ? (
                <th>
                  <Repeat />
                  Sprint
                </th>
              ) : null}
              <th style={{ width: 40 }}>
                <button
                  type="button"
                  aria-label={t("New task")}
                  onClick={() => setAddingIn(groups[0]?.key ?? null)}
                >
                  <Plus />
                </button>
              </th>
            </tr>
          </thead>
          <tbody>
            {groups.map((group) => (
              <GroupRows key={group.key}>
                {groupBy !== "none" ? (
                  <tr>
                    <td colSpan={columnCount} className="grp">
                      <button
                        type="button"
                        className="row"
                        aria-expanded={!closed.has(group.key)}
                        onClick={() => toggleGroup(group.key)}
                      >
                        {closed.has(group.key) ? (
                          <ChevronRight />
                        ) : (
                          <ChevronDown />
                        )}
                        {group.name}
                        <span className="dim" style={{ fontWeight: 500 }}>
                          {group.items.length}
                        </span>
                      </button>
                    </td>
                  </tr>
                ) : null}
                {closed.has(group.key)
                  ? null
                  : group.items.map((task) => {
                      const on = selected.has(task.id);
                      const allowed = ALLOWED_STATUS[task.status];
                      return (
                        <tr key={task.id} className={cn(on && "sel")}>
                          <td>
                            <button
                              type="button"
                              className={cn("cb", on && "done pick")}
                              aria-label={t("Select {0}", task.title)}
                              aria-pressed={on}
                              onClick={() => toggleSelected(task.id)}
                            >
                              {on ? <Check /> : null}
                            </button>
                          </td>
                          {show("id") ? (
                            <td className="dim">{taskCode(task)}</td>
                          ) : null}
                          <td style={{ fontWeight: 600 }}>
                            <button
                              type="button"
                              className={cn(
                                "tl trunc",
                                task.status === "done" && "strike mut",
                              )}
                              onClick={() => setOpenId(task.id)}
                            >
                              {task.title}
                            </button>
                          </td>
                          {show("status") ? (
                            <td>
                              <span
                                className={cn(
                                  "chip status",
                                  STATUS_TONE[task.status],
                                )}
                              >
                                <i
                                  className={cn(
                                    "dot",
                                    STATUS_TONE[task.status],
                                  )}
                                />
                                <Pick
                                  aria-label={t("Status {0}", task.title)}
                                  value={task.status}
                                  onChange={(event) =>
                                    setStatus.mutate({
                                      id: task.id,
                                      nextStatus: event.target
                                        .value as TaskStatus,
                                    })
                                  }
                                >
                                  <option value={task.status}>
                                    {STATUS_LABEL[task.status]}
                                  </option>
                                  {allowed
                                    .filter((item) => item !== "cancelled")
                                    .map((item) => (
                                      <option key={item} value={item}>
                                        {STATUS_LABEL[item]}
                                      </option>
                                    ))}
                                </Pick>
                              </span>
                            </td>
                          ) : null}
                          {show("priority") ? (
                            <td>
                              <span
                                className={cn(
                                  "chip",
                                  PRIORITY_CHIP[task.priority],
                                )}
                              >
                                {task.priority}
                              </span>
                            </td>
                          ) : null}
                          {show("due") ? (
                            <td>
                              {task.dueDate === null ? (
                                <span className="mut">—</span>
                              ) : (
                                <Due task={task} />
                              )}
                            </td>
                          ) : null}
                          {show("owner") ? (
                            <td>
                              <span className="row" style={{ gap: 6 }}>
                                {task.owner ? (
                                  <>
                                    <span className="av">
                                      {task.owner[0].toUpperCase()}
                                    </span>
                                    {task.owner}
                                  </>
                                ) : (
                                  <span className="dim">—</span>
                                )}
                              </span>
                            </td>
                          ) : null}
                          {show("estimate") ? (
                            <td className="mut">
                              {task.estimate
                                ? t("{0} points", task.estimate)
                                : "—"}
                            </td>
                          ) : null}
                          {show("sprint") ? (
                            <td className="mut">
                              {task.sprintId
                                ? (sprintName.get(task.sprintId) ?? "—")
                                : task.projectId
                                  ? "Backlog"
                                  : "—"}
                            </td>
                          ) : null}
                          <td>
                            {view === "list" && task.projectId ? (
                              <span className="note">
                                {projectName.get(task.projectId)}
                              </span>
                            ) : null}
                          </td>
                        </tr>
                      );
                    })}
                {closed.has(group.key) || groupBy === "status" ? null : (
                  <tr>
                    <td colSpan={columnCount} className="dim">
                      {addingIn === group.key ? (
                        <form
                          className="row"
                          onSubmit={(event) => onAdd(event, group.projectId)}
                        >
                          <Plus />
                          <input
                            // biome-ignore lint/a11y/noAutofocus: baris ini dibuka untuk langsung mengetik
                            autoFocus
                            className="inp grow"
                            value={title}
                            aria-label={t("New task in {0}", group.name)}
                            placeholder={t("Task title, then Enter")}
                            onChange={(event) => setTitle(event.target.value)}
                            onKeyDown={(event) => {
                              if (event.key === "Escape") setAddingIn(null);
                            }}
                            onBlur={() => {
                              if (!title.trim()) setAddingIn(null);
                            }}
                          />
                        </form>
                      ) : (
                        <button
                          type="button"
                          className="row"
                          onClick={() => {
                            setTitle("");
                            setAddingIn(group.key);
                          }}
                        >
                          <Plus />
                          {t("New task")}
                        </button>
                      )}
                    </td>
                  </tr>
                )}
              </GroupRows>
            ))}
          </tbody>
        </table>
        {tasks.isPending ? (
          <p className="note" style={{ padding: 12 }}>
            {t("Loading tasks…")}
          </p>
        ) : null}
      </div>

      <div className="row db-foot">
        {picked.length > 0 ? (
          <>
            <span>
              {picked.length} {t("selected")}
            </span>
            <Pick
              className="btn sm"
              aria-label={t("Change status")}
              value=""
              onChange={(event) => bulkStatus(event.target.value as TaskStatus)}
            >
              <option value="" disabled>
                {t("Change status")}
              </option>
              {STATUS_ORDER.map((status) => (
                <option key={status} value={status}>
                  {STATUS_LABEL[status]}
                </option>
              ))}
            </Pick>
            <Pick
              className="btn sm"
              aria-label={t("Move sprint")}
              value=""
              onChange={(event) => bulkSprint(event.target.value)}
            >
              <option value="" disabled>
                {t("Move sprint")}
              </option>
              <option value="none">Backlog</option>
              {sprints.data?.map((sprint) => (
                <option key={sprint.id} value={sprint.id}>
                  {sprint.name}
                </option>
              ))}
            </Pick>
            <button type="button" className="btn sm" onClick={bulkArchive}>
              {t("Archive")}
            </button>
          </>
        ) : (
          <span>{t("Tick tasks for bulk actions")}</span>
        )}
        <span className="sp">
          {t("Open estimate:")} {openEstimate} {t("points · Overdue:")}{" "}
          {lateCount}
        </span>
      </div>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

function GroupRows({ children }: { children: React.ReactNode }) {
  return <>{children}</>;
}

import { useQueryClient } from "@tanstack/react-query";
import {
  Archive,
  ArrowUpDown,
  Calendar,
  Check,
  ChevronDown,
  ChevronRight,
  CircleDot,
  FileSpreadsheet,
  Flag,
  Gauge,
  Hash,
  List,
  ListFilter,
  Plus,
  Repeat,
  Rows3,
  Save,
  Settings2,
  Table2,
  Trash2,
  Type,
  User,
  Zap,
} from "lucide-react";
import { type FormEvent, useEffect, useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { Pick } from "@/renderer/components/app/pick";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { Due, PRIORITY_CHIP, STATUS_TONE } from "@/renderer/components/app/v2";
import { WorkTabs } from "@/renderer/components/app/work-tabs";
import { useMenuKeys } from "@/renderer/hooks/use-menu-keys";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useArchiveTask,
  useCreateTask,
  useDeleteTask,
  useSetTaskSprint,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import { plural, t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import {
  listTasks,
  restoreTaskState,
  setTaskRecurrence,
  setTaskStatus,
  updateTask,
} from "@/renderer/lib/ipc/tasks";
import { dayStart } from "@/renderer/lib/planning";
import { queryKeys } from "@/renderer/lib/query/keys";
import { exportTasksToExcel } from "@/renderer/lib/task-export";
import { parseQuickAddTask } from "@/renderer/lib/task-quick-add";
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

type SavedView = {
  name: string;
  filter: StatusFilter;
  sort: SortKey;
  groupBy: GroupKey;
  view: View;
};

type BulkPreview = {
  status: TaskStatus;
  tasks: Task[];
  snapshots: Array<{
    id: number;
    status: TaskStatus;
    completedAt: number | null;
    targetStatus: TaskStatus;
    targetCompletedAt: number | null;
  }>;
};

const SAVED_VIEWS_KEY = "vestra.task-saved-views";

function loadSavedViews(): SavedView[] {
  try {
    const value = JSON.parse(localStorage.getItem(SAVED_VIEWS_KEY) ?? "[]");
    return Array.isArray(value) ? (value as SavedView[]) : [];
  } catch {
    return [];
  }
}

const SORTS: Array<[SortKey, string]> = [
  ["due", t("Due date")],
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
  ["due", t("Due")],
  ["owner", t("Owner")],
  ["estimate", t("Estimate")],
  ["sprint", "Sprint"],
];
const STATUS_ORDER: TaskStatus[] = [
  "in_progress",
  "todo",
  "blocked",
  "review",
  "done",
];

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
  const deleteTask = useDeleteTask();
  const createTask = useCreateTask();
  const queryClient = useQueryClient();

  const [params, setParams] = useSearchParams();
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
  const [quickTitle, setQuickTitle] = useState("");
  const [savedViews, setSavedViews] = useState<SavedView[]>(loadSavedViews);
  const [bulkPreview, setBulkPreview] = useState<BulkPreview | null>(null);
  const [taskMenu, setTaskMenu] = useState<{
    id: number;
    x: number;
    y: number;
  } | null>(null);
  const [lastBulkUndo, setLastBulkUndo] = useState<
    BulkPreview["snapshots"] | null
  >(null);

  useEffect(() => {
    if (!taskMenu) return;
    const close = () => setTaskMenu(null);
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("click", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [taskMenu]);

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
    const eligible = picked.filter((task) =>
      ALLOWED_STATUS[task.status].includes(status),
    );
    if (eligible.length === 0) return;
    setBulkPreview({
      status,
      tasks: eligible,
      snapshots: eligible.map((task) => ({
        id: task.id,
        status: task.status,
        completedAt: task.completedAt,
        targetStatus: status,
        targetCompletedAt: null,
      })),
    });
  };

  const undoBulkStatus = async (
    snapshots: BulkPreview["snapshots"],
  ): Promise<void> => {
    try {
      const currentRows = await listTasks();
      let restored = 0;
      let skipped = 0;
      for (const snapshot of snapshots) {
        const current = currentRows.find((task) => task.id === snapshot.id);
        // Undo hanya boleh membalik status yang masih merupakan hasil bulk
        // edit. Perubahan manual sesudah itu tidak boleh ditimpa.
        if (
          !current ||
          current.status !== snapshot.targetStatus ||
          current.completedAt !== snapshot.targetCompletedAt
        ) {
          skipped += 1;
          continue;
        }
        await restoreTaskState(
          snapshot.id,
          snapshot.status,
          snapshot.completedAt,
        );
        restored += 1;
      }
      await queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      setLastBulkUndo(null);
      toast.success(
        skipped
          ? t(
              "Bulk edit undone for {0} tasks; {1} changed later were kept",
              restored,
              skipped,
            )
          : t("Bulk edit undone"),
      );
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  const confirmBulkStatus = async () => {
    const preview = bulkPreview;
    if (!preview) return;
    setBulkPreview(null);
    try {
      const targetCompletedAt = new Map<number, number | null>();
      for (const task of preview.tasks) {
        const updated = await setTaskStatus(task.id, preview.status);
        targetCompletedAt.set(task.id, updated.completedAt);
      }
      const undoSnapshots = preview.snapshots.map((snapshot) => ({
        ...snapshot,
        targetCompletedAt: targetCompletedAt.get(snapshot.id) ?? null,
      }));
      await queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      setSelected(new Set());
      setLastBulkUndo(undoSnapshots);
      toast.success(
        t(
          "{0} tasks updated. Use Undo last bulk edit to revert",
          preview.tasks.length,
        ),
      );
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  const saveCurrentView = () => {
    const name = window.prompt(t("Name this saved view"));
    if (!name?.trim()) return;
    const next = [
      ...savedViews.filter((item) => item.name !== name.trim()),
      { name: name.trim(), filter, sort, groupBy, view },
    ];
    setSavedViews(next);
    try {
      localStorage.setItem(SAVED_VIEWS_KEY, JSON.stringify(next));
    } catch {
      // Saved view bersifat preferensi lokal; gagal penyimpanan tidak memblokir task.
    }
  };

  const quickParsed = useMemo(
    () => parseQuickAddTask(quickTitle),
    [quickTitle],
  );
  const quickAdd = async (event: FormEvent) => {
    event.preventDefault();
    if (!quickParsed.title) return;
    try {
      const task = await createTask.mutateAsync({
        title: quickParsed.title,
        description: "",
        priority: quickParsed.priority,
        projectId: null,
        sprintId: null,
      });
      if (quickParsed.dueDate !== null || quickParsed.recurrence) {
        // due date memakai update_task agar command create tetap kompatibel;
        // recurrence disimpan lewat command khusus task engine.
        await updateTask(task.id, {
          title: task.title,
          description: task.description,
          priority: task.priority,
          owner: task.owner,
          estimate: task.estimate,
          requirement: task.requirement,
          projectId: task.projectId,
          sprintId: task.sprintId,
          dueDate: quickParsed.dueDate,
          startDate: null,
        });
        if (quickParsed.recurrence)
          await setTaskRecurrence(task.id, quickParsed.recurrence);
      }
      await queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      setQuickTitle("");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };
  const bulkSprint = async (value: string) => {
    if (picked.length === 0) return;
    const sprintId = value === "none" ? null : Number(value);
    const results = await Promise.allSettled(
      picked.map((task) => setSprint.mutateAsync({ id: task.id, sprintId })),
    );
    const failed = results.filter(
      (result) => result.status === "rejected",
    ).length;
    await queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    if (failed) {
      toast.error(t("{0} tasks could not be moved", failed));
    } else {
      toast.success(t("{0} tasks moved", picked.length));
    }
  };
  const bulkArchive = async () => {
    if (picked.length === 0) return;
    const results = await Promise.allSettled(
      picked.map((task) => archive.mutateAsync(task.id)),
    );
    const successful = picked.filter(
      (_, index) => results[index].status === "fulfilled",
    );
    const failed = results.length - successful.length;
    await queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    // Task yang gagal tetap terseleksi supaya pengguna bisa mencoba lagi.
    setSelected(
      new Set(
        picked
          .filter((_, index) => results[index].status === "rejected")
          .map((task) => task.id),
      ),
    );
    if (failed) {
      toast.error(t("{0} tasks could not be archived", failed));
    } else if (successful.length) {
      toast.success(t("{0} tasks archived", successful.length));
    }
  };

  const exportExcel = () => {
    try {
      const filename = exportTasksToExcel(rows, projectName, sprintName);
      toast.success(t("Tasks exported to {0}", filename));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  const openTask = (tasks.data ?? []).find((task) => task.id === openId);
  const menuKeysRef = useMenuKeys<HTMLDivElement>(!!taskMenu);
  const menuTask = taskMenu
    ? (tasks.data ?? []).find((task) => task.id === taskMenu.id)
    : undefined;

  useEffect(() => {
    const linked = Number(params.get("task") ?? 0);
    if (linked) setOpenId(linked);
  }, [params]);

  const closeTask = () => {
    setOpenId(null);
    if (!params.get("task")) return;
    const next = new URLSearchParams(params);
    next.delete("task");
    setParams(next, { replace: true });
  };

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
        <form className="quick-add" onSubmit={quickAdd}>
          <Zap />
          <input
            className="grow"
            value={quickTitle}
            aria-label={t("Quick add task")}
            placeholder={t(
              "Try: follow up vendor tomorrow priority high every week",
            )}
            onChange={(event) => setQuickTitle(event.target.value)}
          />
          {quickTitle.trim() ? (
            <span className="quick-preview">
              <span className="chip sq blue">
                {quickParsed.title || t("Untitled")}
              </span>
              {quickParsed.dueDate !== null ? (
                <span className="chip sq amber">
                  {new Date(quickParsed.dueDate * 1000).toLocaleDateString()}
                </span>
              ) : null}
              {quickParsed.priority !== "medium" ? (
                <span className="chip sq red">{quickParsed.priority}</span>
              ) : null}
              {quickParsed.recurrence ? (
                <span className="chip sq g">{quickParsed.recurrence}</span>
              ) : null}
            </span>
          ) : null}
        </form>

        <div
          className="row"
          style={{ marginTop: 10, flexWrap: "wrap", rowGap: 6 }}
        >
          <span className="sp row">
            <button
              type="button"
              className="btn sm"
              disabled={rows.length === 0}
              onClick={exportExcel}
            >
              <FileSpreadsheet />
              {t("Export Excel")}
            </button>
            <button
              type="button"
              className="btn sm"
              aria-pressed={view === "list"}
              onClick={() => setView(view === "table" ? "list" : "table")}
            >
              {view === "table" ? <Table2 /> : <List />}
              {t("Layout:")} {view === "table" ? t("Table") : t("Compact")}
            </button>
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
            <Pick
              className="btn sm"
              aria-label={t("Saved views")}
              value=""
              onChange={(event) => {
                const saved = savedViews.find(
                  (item) => item.name === event.target.value,
                );
                if (!saved) return;
                setFilter(saved.filter);
                setSort(saved.sort);
                setGroupBy(saved.groupBy);
                setView(saved.view);
              }}
            >
              <option value="" disabled>
                {t("Saved views")}
              </option>
              {savedViews.map((saved) => (
                <option key={saved.name} value={saved.name}>
                  {saved.name}
                </option>
              ))}
            </Pick>
            <button type="button" className="btn sm" onClick={saveCurrentView}>
              <Save />
              {t("Save view")}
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
        {tasks.isError ? (
          <div className="card pad">
            <b>{t("Tasks could not be loaded")}</b>
            <p className="note">
              {t("Check the workspace database, then try again.")}
            </p>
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
          <div className="card pad mut">{t("Loading tasks…")}</div>
        ) : null}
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
                  {t("Due")}
                </th>
              ) : null}
              {show("owner") ? (
                <th>
                  <User />
                  {t("Owner")}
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
                        <tr
                          key={task.id}
                          className={cn(on && "sel")}
                          tabIndex={0}
                          onKeyDown={(event) => {
                            if (
                              (event.key === "F10" && event.shiftKey) ||
                              event.key === "ContextMenu"
                            ) {
                              event.preventDefault();
                              const rect =
                                event.currentTarget.getBoundingClientRect();
                              setTaskMenu({
                                id: task.id,
                                x: Math.min(rect.left, window.innerWidth - 210),
                                y: Math.min(
                                  rect.bottom,
                                  window.innerHeight - 150,
                                ),
                              });
                            }
                          }}
                          onContextMenu={(event) => {
                            event.preventDefault();
                            setTaskMenu({
                              id: task.id,
                              x: Math.min(
                                event.clientX,
                                window.innerWidth - 210,
                              ),
                              y: Math.min(
                                event.clientY,
                                window.innerHeight - 150,
                              ),
                            });
                          }}
                        >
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
                            <span className="row" style={{ minWidth: 0 }}>
                              {task.parentId ? (
                                <span
                                  className="chip sq blue"
                                  title={t("Subtask")}
                                >
                                  ↳
                                </span>
                              ) : null}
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
                              {task.recurrence ? (
                                <span
                                  className="chip sq g"
                                  title={t("Repeats {0}", task.recurrence)}
                                >
                                  <Repeat />
                                  {task.recurrence}
                                </span>
                              ) : null}
                              {task.dependsOn.length > 0 ? (
                                <span
                                  className="chip sq amber"
                                  title={t("Blocked by")}
                                >
                                  ⛓ {task.dependsOn.length}
                                </span>
                              ) : null}
                            </span>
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

      {bulkPreview ? (
        <div className="bulk-preview">
          <div className="grow">
            <b>{t("Preview bulk edit")}</b>
            <span className="mut">
              {bulkPreview.tasks.length}{" "}
              {plural(bulkPreview.tasks.length, "task")} →{" "}
              {STATUS_LABEL[bulkPreview.status]}
            </span>
            <span className="dim trunc">
              {bulkPreview.tasks.map((task) => task.title).join(", ")}
            </span>
          </div>
          <button
            type="button"
            className="btn sm"
            onClick={() => setBulkPreview(null)}
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            className="btn sm p"
            onClick={() => void confirmBulkStatus()}
          >
            {t("Apply")}
          </button>
        </div>
      ) : null}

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
        {lastBulkUndo ? (
          <button
            type="button"
            className="btn sm"
            onClick={() => void undoBulkStatus(lastBulkUndo)}
          >
            {t("Undo last bulk edit")}
          </button>
        ) : null}
        <span className="sp">
          {t("Open estimate:")} {openEstimate} {t("points · Overdue:")}{" "}
          {lateCount}
        </span>
      </div>

      {menuTask && taskMenu ? (
        <div
          className="pop ctx"
          role="menu"
          ref={menuKeysRef}
          style={{ left: taskMenu.x, top: taskMenu.y }}
        >
          <button
            type="button"
            role="menuitem"
            className="mi"
            onClick={() => {
              setOpenId(menuTask.id);
              setTaskMenu(null);
            }}
          >
            <CircleDot />
            {t("Open task")}
          </button>
          <div className="ctx-sep" />
          <button
            type="button"
            role="menuitem"
            className="mi"
            onClick={() => {
              if (openId === menuTask.id) setOpenId(null);
              archive.mutate(menuTask.id);
              setTaskMenu(null);
            }}
          >
            <Archive />
            {t("Archive task")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="mi ctx-danger"
            onClick={() => {
              if (openId === menuTask.id) setOpenId(null);
              deleteTask.mutate(menuTask.id);
              setTaskMenu(null);
            }}
          >
            <Trash2 />
            {t("Move to trash")}
          </button>
        </div>
      ) : null}

      {openTask ? <TaskSheet task={openTask} onClose={closeTask} /> : null}
    </div>
  );
}

function GroupRows({ children }: { children: React.ReactNode }) {
  return <>{children}</>;
}

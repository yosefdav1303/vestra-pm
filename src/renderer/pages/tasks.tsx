import { ArrowDownUp, Plus, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { PageHeader } from "@/renderer/components/app/page-header";
import { DueBadge } from "@/renderer/components/app/task-row";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Button } from "@/renderer/components/ui/button";
import { Input } from "@/renderer/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useSetTaskStatus, useTasks } from "@/renderer/hooks/use-tasks";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import {
  ALLOWED_STATUS,
  PRIORITY_RANK,
  priorityClass,
  STATUS_DOT,
  STATUS_LABEL,
} from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

type SortKey = "due" | "priority" | "updated" | "title";

const SORT_LABEL: Record<SortKey, string> = {
  due: "Jatuh tempo",
  priority: "Prioritas",
  updated: "Terakhir diubah",
  title: "Judul",
};

const STATUS_ORDER: TaskStatus[] = ["in_progress", "todo", "blocked", "done"];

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

export function TasksPage() {
  const tasks = useTasks();
  const projects = useProjects();
  const sprints = useSprints();
  const setStatus = useSetTaskStatus();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);

  const [term, setTerm] = useState("");
  const [status, setStatus_] = useState<"open" | "all" | TaskStatus>("open");
  const [project, setProject] = useState("all");
  const [sort, setSort] = useState<SortKey>("due");
  const [grouped, setGrouped] = useState(false);
  const [openId, setOpenId] = useState<number | null>(null);

  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );
  const sprintName = useMemo(
    () => new Map((sprints.data ?? []).map((item) => [item.id, item.name])),
    [sprints.data],
  );

  const rows = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return (tasks.data ?? [])
      .filter((task) => task.status !== "cancelled")
      .filter((task) =>
        status === "all"
          ? true
          : status === "open"
            ? task.status !== "done"
            : task.status === status,
      )
      .filter((task) =>
        project === "all"
          ? true
          : project === "none"
            ? task.projectId === null
            : task.projectId === Number(project),
      )
      .filter((task) =>
        needle
          ? `${task.title} ${task.description} ${task.owner}`
              .toLowerCase()
              .includes(needle)
          : true,
      )
      .sort(compare(sort));
  }, [tasks.data, term, status, project, sort]);

  const groups = grouped
    ? STATUS_ORDER.map((key) => ({
        key,
        label: STATUS_LABEL[key],
        items: rows.filter((task) => task.status === key),
      })).filter((group) => group.items.length > 0)
    : [{ key: "all", label: "", items: rows }];

  const openTask = (tasks.data ?? []).find((task) => task.id === openId);
  const total = (tasks.data ?? []).filter(
    (task) => task.status !== "cancelled",
  ).length;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <PageHeader
        eyebrow="Kerja"
        title="Tasks"
        description={`${rows.length} dari ${total} task. Scrum, Calendar, dan Timeline menampilkan data yang sama.`}
        actions={
          <Button
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={() => openQuickAdd("task")}
          >
            <Plus className="size-3.5" /> Task baru
          </Button>
        }
      />

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative min-w-[200px] flex-1">
          <Search className="absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            value={term}
            onChange={(event) => setTerm(event.target.value)}
            placeholder="Cari judul, deskripsi, atau owner…"
            aria-label="Cari task"
            className="h-8 pl-8 text-[11.5px]"
          />
        </div>
        <Select
          value={status}
          onValueChange={(value) => setStatus_(value as typeof status)}
        >
          <SelectTrigger
            aria-label="Filter status"
            className="h-8 w-[140px] text-[11.5px]"
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="open">Belum selesai</SelectItem>
            <SelectItem value="all">Semua status</SelectItem>
            {STATUS_ORDER.map((key) => (
              <SelectItem key={key} value={key}>
                {STATUS_LABEL[key]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Select value={project} onValueChange={setProject}>
          <SelectTrigger
            aria-label="Filter project"
            className="h-8 w-[160px] text-[11.5px]"
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">Semua project</SelectItem>
            <SelectItem value="none">Tanpa project</SelectItem>
            {(projects.data ?? []).map((item) => (
              <SelectItem key={item.id} value={String(item.id)}>
                {item.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Select
          value={sort}
          onValueChange={(value) => setSort(value as SortKey)}
        >
          <SelectTrigger
            aria-label="Urutkan"
            className="h-8 w-[160px] text-[11.5px]"
          >
            <ArrowDownUp className="size-3.5 text-muted-foreground" />
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(Object.keys(SORT_LABEL) as SortKey[]).map((key) => (
              <SelectItem key={key} value={key}>
                {SORT_LABEL[key]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          variant={grouped ? "default" : "outline"}
          size="sm"
          className="h-8 text-[10.5px]"
          aria-pressed={grouped}
          onClick={() => setGrouped((value) => !value)}
        >
          Kelompokkan status
        </Button>
      </div>

      <div className="min-h-0 flex-1 overflow-auto rounded-xl border border-border/70">
        <table className="w-full min-w-[760px] border-collapse text-left text-[12px]">
          <thead className="sticky top-0 z-10 bg-[#111113] text-[9.5px] uppercase tracking-[0.1em] text-muted-foreground">
            <tr>
              <th className="px-3 py-2 font-bold">Task</th>
              <th className="w-[150px] px-3 py-2 font-bold">Status</th>
              <th className="w-[90px] px-3 py-2 font-bold">Prioritas</th>
              <th className="w-[150px] px-3 py-2 font-bold">Project</th>
              <th className="w-[130px] px-3 py-2 font-bold">Sprint</th>
              <th className="w-[110px] px-3 py-2 font-bold">Owner</th>
              <th className="w-[90px] px-3 py-2 font-bold">Tempo</th>
            </tr>
          </thead>
          {groups.map((group) => (
            <tbody key={group.key}>
              {group.label ? (
                <tr>
                  <td
                    colSpan={7}
                    className="border-t border-border/60 bg-card/40 px-3 py-1.5 text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground"
                  >
                    {group.label} · {group.items.length}
                  </td>
                </tr>
              ) : null}
              {group.items.map((task) => (
                <tr
                  key={task.id}
                  className="border-t border-border/50 hover:bg-secondary/40"
                >
                  <td className="px-3 py-1.5">
                    <button
                      type="button"
                      onClick={() => setOpenId(task.id)}
                      className={cn(
                        "block max-w-[420px] truncate text-left font-semibold hover:underline",
                        task.status === "done" &&
                          "text-muted-foreground line-through",
                      )}
                    >
                      {task.title}
                    </button>
                  </td>
                  <td className="px-3 py-1.5">
                    <Select
                      value={task.status}
                      onValueChange={(value) =>
                        setStatus.mutate({
                          id: task.id,
                          nextStatus: value as TaskStatus,
                        })
                      }
                    >
                      <SelectTrigger
                        aria-label={`Status ${task.title}`}
                        className="h-7 w-full text-[11px]"
                      >
                        <span className="flex items-center gap-1.5">
                          <span
                            className={cn(
                              "size-1.5 rounded-full",
                              STATUS_DOT[task.status],
                            )}
                          />
                          {STATUS_LABEL[task.status]}
                        </span>
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value={task.status}>
                          {STATUS_LABEL[task.status]}
                        </SelectItem>
                        {ALLOWED_STATUS[task.status]
                          .filter((next) => next !== "cancelled")
                          .map((next) => (
                            <SelectItem key={next} value={next}>
                              {STATUS_LABEL[next]}
                            </SelectItem>
                          ))}
                      </SelectContent>
                    </Select>
                  </td>
                  <td className="px-3 py-1.5">
                    <span
                      className={cn(
                        "rounded-full px-1.5 py-0.5 text-[9.5px] font-bold",
                        priorityClass(task.priority),
                      )}
                    >
                      {task.priority}
                    </span>
                  </td>
                  <td className="max-w-[150px] truncate px-3 py-1.5 text-muted-foreground">
                    {task.projectId
                      ? (projectName.get(task.projectId) ?? "—")
                      : "—"}
                  </td>
                  <td className="max-w-[130px] truncate px-3 py-1.5 text-muted-foreground">
                    {task.sprintId
                      ? (sprintName.get(task.sprintId) ?? "—")
                      : "—"}
                  </td>
                  <td className="max-w-[110px] truncate px-3 py-1.5 text-muted-foreground">
                    {task.owner || "—"}
                  </td>
                  <td className="px-3 py-1.5">
                    {task.dueDate === null ? (
                      <span className="text-muted-foreground">—</span>
                    ) : (
                      <DueBadge task={task} />
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          ))}
        </table>
        {tasks.isPending ? (
          <p className="px-3 py-10 text-center text-[11.5px] text-muted-foreground">
            Memuat task…
          </p>
        ) : rows.length === 0 ? (
          <p className="px-3 py-10 text-center text-[11.5px] text-muted-foreground">
            {total === 0
              ? "Belum ada task. Buat yang pertama lewat Task baru."
              : "Tidak ada task yang cocok dengan filter ini."}
          </p>
        ) : null}
      </div>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

import { t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import type { UpdateTaskInput } from "@/renderer/lib/ipc/tasks";

/** Transisi status yang diizinkan backend (lihat `set_task_status`). */
export const ALLOWED_STATUS: Record<TaskStatus, TaskStatus[]> = {
  todo: ["in_progress", "done", "cancelled"],
  in_progress: ["done", "blocked", "cancelled"],
  blocked: ["in_progress", "todo", "done", "cancelled"],
  done: ["todo"],
  cancelled: ["todo"],
};

export const STATUS_LABEL: Record<TaskStatus, string> = {
  todo: "Todo",
  in_progress: "In progress",
  blocked: "Blocked",
  done: "Done",
  cancelled: t("Archived"),
};

export const STATUS_DOT: Record<TaskStatus, string> = {
  todo: "bg-sky-400",
  in_progress: "bg-amber-400",
  blocked: "bg-red-400",
  done: "bg-emerald-400",
  cancelled: "bg-zinc-500",
};

export const PRIORITY_RANK: Record<string, number> = {
  urgent: 0,
  high: 1,
  medium: 2,
  low: 3,
};

export function priorityClass(priority: string): string {
  if (priority === "urgent") return "bg-red-500/15 text-red-300";
  if (priority === "high") return "bg-amber-500/15 text-amber-300";
  if (priority === "medium") return "bg-sky-500/15 text-sky-300";
  return "bg-secondary text-muted-foreground";
}

/** Input `update_task` lengkap dari task yang ada, dengan sebagian diganti. */
export function taskUpdateInput(
  task: Task,
  patch: Partial<UpdateTaskInput> = {},
): UpdateTaskInput {
  return {
    title: task.title,
    description: task.description,
    priority: task.priority,
    owner: task.owner,
    estimate: task.estimate,
    requirement: task.requirement,
    projectId: task.projectId,
    sprintId: task.sprintId,
    dueDate: task.dueDate,
    startDate: task.startDate,
    ...patch,
  };
}

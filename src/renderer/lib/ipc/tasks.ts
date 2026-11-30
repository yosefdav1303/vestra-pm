import { callParsed } from "./client";
import { type Task, type TaskStatus, taskSchema, tasksSchema } from "./schemas";

export type TaskInput = {
  title: string;
  description: string;
  priority: string;
  projectId: number | null;
  sprintId: number | null;
};

export function listTasks(): Promise<Task[]> {
  return callParsed("list_tasks", (value) => tasksSchema.parse(value));
}

export function createTask(input: TaskInput): Promise<Task> {
  return callParsed("create_task", (value) => taskSchema.parse(value), input);
}

export function setTaskStatus(
  id: number,
  nextStatus: TaskStatus,
): Promise<Task> {
  return callParsed("set_task_status", (value) => taskSchema.parse(value), {
    taskId: id,
    nextStatus,
  });
}

export function setTaskSprint(
  id: number,
  sprintId: number | null,
): Promise<Task> {
  return callParsed("set_task_sprint", (value) => taskSchema.parse(value), {
    taskId: id,
    sprintId,
  });
}

export function triageTask(
  id: number,
  projectId: number | null,
  sprintId: number | null,
  owner?: string | null,
  dueDate?: number | null,
): Promise<Task> {
  return callParsed("triage_task", (value) => taskSchema.parse(value), {
    taskId: id,
    projectId,
    sprintId,
    owner: owner ?? null,
    dueDate: dueDate ?? null,
  });
}

export type UpdateTaskInput = {
  title: string;
  description: string;
  priority: string;
  owner: string;
  estimate: string;
  requirement: string;
  projectId: number | null;
  sprintId: number | null;
  dueDate: number | null;
  startDate: number | null;
};

export function updateTask(id: number, input: UpdateTaskInput): Promise<Task> {
  return callParsed("update_task", (value) => taskSchema.parse(value), {
    taskId: id,
    ...input,
  });
}

export function archiveTask(id: number): Promise<Task> {
  return callParsed("archive_task", (value) => taskSchema.parse(value), {
    taskId: id,
  });
}

export function dismissTask(id: number): Promise<Task> {
  return callParsed("dismiss_task", (value) => taskSchema.parse(value), {
    taskId: id,
  });
}

export function restoreTask(id: number): Promise<Task> {
  return callParsed("restore_task", (value) => taskSchema.parse(value), {
    taskId: id,
  });
}

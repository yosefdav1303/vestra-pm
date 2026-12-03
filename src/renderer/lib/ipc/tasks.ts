import { call, callParsed } from "./client";
import {
  type Task,
  type TaskComment,
  type TaskStatus,
  taskCommentSchema,
  taskCommentsSchema,
  taskSchema,
  tasksSchema,
} from "./schemas";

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

export function listTrashedTasks(): Promise<Task[]> {
  return callParsed("list_trashed_tasks", (value) => tasksSchema.parse(value));
}

export type CaptureTaskInput = {
  title: string;
  priority: string;
  dueDate: number | null;
  recurrence: string;
};

export function createCaptureTask(input: CaptureTaskInput): Promise<Task> {
  return callParsed(
    "create_capture_task",
    (value) => taskSchema.parse(value),
    input,
  );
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
  recurrenceAnchor?: number | null;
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

export function deleteTask(id: number): Promise<void> {
  return call<void>("delete_task", { taskId: id });
}

export function purgeTask(id: number): Promise<void> {
  return call<void>("purge_task", { taskId: id });
}

export function createSubtask(parentId: number, title: string): Promise<Task> {
  return callParsed("create_subtask", (value) => taskSchema.parse(value), {
    parentId,
    title,
  });
}

export function listTaskComments(taskId: number): Promise<TaskComment[]> {
  return callParsed(
    "list_task_comments",
    (value) => taskCommentsSchema.parse(value),
    { taskId },
  );
}

export function addTaskComment(
  taskId: number,
  body: string,
): Promise<TaskComment> {
  return callParsed(
    "add_task_comment",
    (value) => taskCommentSchema.parse(value),
    { taskId, body },
  );
}

export function setTaskRecurrence(
  taskId: number,
  recurrence: string,
): Promise<Task> {
  return callParsed("set_task_recurrence", (value) => taskSchema.parse(value), {
    taskId,
    recurrence,
  });
}

export function setTaskDependencies(
  taskId: number,
  dependsOn: number[],
): Promise<Task> {
  return callParsed(
    "set_task_dependencies",
    (value) => taskSchema.parse(value),
    {
      taskId,
      dependsOn,
    },
  );
}

export function setTaskCustomFields(
  taskId: number,
  customFields: Record<string, unknown>,
): Promise<Task> {
  return callParsed(
    "set_task_custom_fields",
    (value) => taskSchema.parse(value),
    {
      taskId,
      customFields: JSON.stringify(customFields),
    },
  );
}

export function restoreTaskState(
  taskId: number,
  status: TaskStatus,
  completedAt: number | null,
): Promise<Task> {
  return callParsed("restore_task_state", (value) => taskSchema.parse(value), {
    taskId,
    status,
    completedAt,
  });
}

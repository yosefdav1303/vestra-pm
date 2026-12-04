import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import {
  addTaskComment,
  archiveTask,
  type CaptureTaskInput,
  createCaptureTask,
  createSubtask,
  createTask,
  deleteTask,
  dismissTask,
  listTaskComments,
  listTasks,
  listTrashedTasks,
  purgeTask,
  restoreTask,
  restoreTaskState,
  setTaskCustomFields,
  setTaskDependencies,
  setTaskRecurrence,
  setTaskSprint,
  setTaskStatus,
  type TaskInput,
  triageTask,
  type UpdateTaskInput,
  updateTask,
} from "@/renderer/lib/ipc/tasks";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useTasks() {
  return useQuery({
    queryKey: queryKeys.tasks,
    queryFn: listTasks,
  });
}

export function useTaskComments(taskId: number | null) {
  return useQuery({
    queryKey: queryKeys.taskComments(taskId ?? 0),
    queryFn: () => listTaskComments(taskId ?? 0),
    enabled: taskId !== null,
  });
}

export function useAddTaskComment() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: number; body: string }) =>
      addTaskComment(id, body),
    onSuccess: (comment) => {
      queryClient.invalidateQueries({
        queryKey: queryKeys.taskComments(comment.taskId),
      });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useCreateCaptureTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: CaptureTaskInput) => createCaptureTask(input),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useCreateTask(options?: { successToast?: boolean }) {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: TaskInput) => createTask(input),
    onSuccess: (task) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      if (options?.successToast !== false) {
        toast.success(t('Task "{0}" created', task.title));
      }
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetTaskStatus() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, nextStatus }: { id: number; nextStatus: TaskStatus }) =>
      setTaskStatus(id, nextStatus),
    onMutate: async ({ id, nextStatus }) => {
      await queryClient.cancelQueries({ queryKey: queryKeys.tasks });
      const previous = queryClient.getQueryData<Task[]>(queryKeys.tasks);
      const completedAt =
        nextStatus === "done" ? Math.floor(Date.now() / 1000) : null;
      queryClient.setQueryData<Task[]>(queryKeys.tasks, (current) =>
        current?.map((task) =>
          task.id === id ? { ...task, status: nextStatus, completedAt } : task,
        ),
      );
      return { previous };
    },
    onSuccess: (task) => {
      queryClient.setQueryData<Task[]>(queryKeys.tasks, (current) =>
        current?.map((item) => (item.id === task.id ? task : item)),
      );
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      queryClient.invalidateQueries({
        queryKey: queryKeys.taskComments(task.id),
      });
    },
    onError: (error, _input, context) => {
      if (context?.previous) {
        queryClient.setQueryData(queryKeys.tasks, context.previous);
      }
      toast.error(error.message);
    },
  });
}

export function useSetTaskSprint() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, sprintId }: { id: number; sprintId: number | null }) =>
      setTaskSprint(id, sprintId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      queryClient.invalidateQueries({ queryKey: queryKeys.sprints });
      toast.success(t("Task sprint updated"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useTriageTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      id,
      projectId,
      sprintId,
      owner,
      dueDate,
    }: {
      id: number;
      projectId: number | null;
      sprintId: number | null;
      owner?: string | null;
      dueDate?: number | null;
    }) => triageTask(id, projectId, sprintId, owner, dueDate),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      toast.success(t("Task triaged"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useUpdateTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, input }: { id: number; input: UpdateTaskInput }) =>
      updateTask(id, input),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useArchiveTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => archiveTask(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      toast.success(t("Task archived"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useDismissTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => dismissTask(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      toast.success(t("Task cancelled"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useRestoreTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => restoreTask(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      queryClient.invalidateQueries({ queryKey: queryKeys.trashedTasks });
      toast.success(t("Task restored"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useTrashedTasks() {
  return useQuery({
    queryKey: queryKeys.trashedTasks,
    queryFn: listTrashedTasks,
  });
}

export function useDeleteTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => deleteTask(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      queryClient.invalidateQueries({ queryKey: queryKeys.trashedTasks });
      toast.success(t("Task moved to Trash"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function usePurgeTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: number) => purgeTask(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      queryClient.invalidateQueries({ queryKey: queryKeys.trashedTasks });
      toast.success(t("Task permanently deleted"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useCreateSubtask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ parentId, title }: { parentId: number; title: string }) =>
      createSubtask(parentId, title),
    onSuccess: (task) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      if (task.parentId !== null) {
        queryClient.invalidateQueries({
          queryKey: queryKeys.taskComments(task.parentId),
        });
      }
      toast.success(t("Subtask created"));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetTaskRecurrence() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, recurrence }: { id: number; recurrence: string }) =>
      setTaskRecurrence(id, recurrence),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetTaskDependencies() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, dependsOn }: { id: number; dependsOn: number[] }) =>
      setTaskDependencies(id, dependsOn),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetTaskCustomFields() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      id,
      customFields,
    }: {
      id: number;
      customFields: Record<string, unknown>;
    }) => setTaskCustomFields(id, customFields),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useRestoreTaskState() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      id,
      status,
      completedAt,
    }: {
      id: number;
      status: TaskStatus;
      completedAt: number | null;
    }) => restoreTaskState(id, status, completedAt),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
  });
}

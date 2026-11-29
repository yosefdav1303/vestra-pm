import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import type { TaskStatus } from "@/renderer/lib/ipc/schemas";
import {
  archiveTask,
  createTask,
  dismissTask,
  listTasks,
  restoreTask,
  setTaskSprint,
  setTaskStatus,
  type TaskInput,
  triageTask,
  updateTask,
  type UpdateTaskInput,
} from "@/renderer/lib/ipc/tasks";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useTasks() {
  return useQuery({
    queryKey: queryKeys.tasks,
    queryFn: listTasks,
  });
}

export function useCreateTask() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: TaskInput) => createTask(input),
    onSuccess: (task) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      toast.success(`Task "${task.title}" dibuat`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetTaskStatus() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ id, nextStatus }: { id: number; nextStatus: TaskStatus }) =>
      setTaskStatus(id, nextStatus),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    },
    onError: (error) => toast.error(error.message),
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
      toast.success("Sprint task diperbarui");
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
      toast.success("Task di-triage");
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
      toast.success("Task diarsipkan");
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
      toast.success("Task dibatalkan");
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
      toast.success("Task dipulihkan");
    },
    onError: (error) => toast.error(error.message),
  });
}

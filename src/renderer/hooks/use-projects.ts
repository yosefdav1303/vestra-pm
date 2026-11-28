import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  archiveProject,
  createProject,
  listProjects,
  restoreProject,
  updateProject,
} from "@/renderer/lib/ipc/projects";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useProjects() {
  return useQuery({
    queryKey: queryKeys.projects,
    queryFn: listProjects,
  });
}

export function useCreateProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      name,
      description,
    }: {
      name: string;
      description: string;
    }) => createProject(name, description),
    onSuccess: (project) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.projects });
      toast.success(`Project "${project.name}" dibuat`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useUpdateProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      id,
      input,
    }: {
      id: number;
      input: { name: string; description: string };
    }) => updateProject(id, input),
    onSuccess: (project) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.projects });
      toast.success(`Project "${project.name}" disimpan`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useArchiveProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => archiveProject(id),
    onSuccess: (project) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.projects });
      toast.success(`Project "${project.name}" diarsipkan`);
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useRestoreProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: number) => restoreProject(id),
    onSuccess: (project) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.projects });
      toast.success(`Project "${project.name}" dikembalikan`);
    },
    onError: (error) => toast.error(error.message),
  });
}

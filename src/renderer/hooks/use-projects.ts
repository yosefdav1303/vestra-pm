import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  archiveProject,
  createProject,
  listProjects,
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
      color,
    }: {
      name: string;
      description: string;
      color?: string;
    }) => createProject(name, description, color),
    onSuccess: (project) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.projects });
      toast.success(t('Project "{0}" created', project.name));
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
      input: { name: string; description: string; color?: string };
    }) => updateProject(id, input),
    onSuccess: (project) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.projects });
      toast.success(t('Project "{0}" saved', project.name));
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
      toast.success(t('Project "{0}" archived', project.name));
    },
    onError: (error) => toast.error(error.message),
  });
}

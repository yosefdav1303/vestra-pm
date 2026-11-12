import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { createProject, listProjects } from "@/renderer/lib/ipc/projects";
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

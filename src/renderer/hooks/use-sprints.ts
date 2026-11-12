import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { createSprint, listSprints } from "@/renderer/lib/ipc/sprints";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useSprints() {
  return useQuery({
    queryKey: queryKeys.sprints,
    queryFn: listSprints,
  });
}

export function useCreateSprint() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      name,
      goal,
      projectId,
    }: {
      name: string;
      goal: string;
      projectId: number | null;
    }) => createSprint(name, goal, projectId),
    onSuccess: (sprint) => {
      queryClient.invalidateQueries({ queryKey: queryKeys.sprints });
      toast.success(`Sprint "${sprint.name}" dibuat`);
    },
    onError: (error) => toast.error(error.message),
  });
}

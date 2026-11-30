import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  createSprint,
  listSprints,
  setSprintDates,
} from "@/renderer/lib/ipc/sprints";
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
      toast.success(t('Sprint "{0}" created', sprint.name));
    },
    onError: (error) => toast.error(error.message),
  });
}

export function useSetSprintDates() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      id,
      startsAt,
      endsAt,
    }: {
      id: number;
      startsAt: number | null;
      endsAt: number | null;
    }) => setSprintDates(id, startsAt, endsAt),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.sprints });
    },
    onError: (error) => toast.error(error.message),
  });
}

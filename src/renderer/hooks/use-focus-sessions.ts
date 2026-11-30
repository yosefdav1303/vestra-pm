import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { addFocusSession, listFocusSessions } from "@/renderer/lib/ipc/focus";
import { queryKeys } from "@/renderer/lib/query/keys";

export function useFocusSessions() {
  return useQuery({
    queryKey: queryKeys.focusSessions,
    queryFn: listFocusSessions,
  });
}

export function useAddFocusSession() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      taskId,
      startedAt,
      seconds,
    }: {
      taskId: number | null;
      startedAt: number;
      seconds: number;
    }) => addFocusSession(taskId, startedAt, seconds),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.focusSessions });
    },
  });
}

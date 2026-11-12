import { useQuery } from "@tanstack/react-query";
import { bootstrapWorkspace } from "@/renderer/lib/ipc/workspace";
import { queryKeys } from "@/renderer/lib/query/keys";

/** Status workspace: path database, versi skema, dan apakah provider aktif. */
export function useWorkspace() {
  return useQuery({
    queryKey: queryKeys.workspace,
    queryFn: bootstrapWorkspace,
  });
}

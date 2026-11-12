import { useQuery } from "@tanstack/react-query";
import { searchWorkspace } from "@/renderer/lib/ipc/search";
import { queryKeys } from "@/renderer/lib/query/keys";

/** Query dijalankan hanya kalau kata kunci tidak kosong. */
export function useSearch(term: string) {
  const query = term.trim();

  return useQuery({
    queryKey: queryKeys.search(query),
    queryFn: () => searchWorkspace(query),
    enabled: query.length > 0,
  });
}

import { callParsed } from "./client";
import { type SearchHit, searchHitsSchema } from "./schemas";

export function searchWorkspace(query: string): Promise<SearchHit[]> {
  return callParsed(
    "search_workspace",
    (value) => searchHitsSchema.parse(value),
    { query },
  );
}

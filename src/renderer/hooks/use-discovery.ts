import { useMutation, useQuery } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  githubSearch,
  openExternal,
  webSearch,
} from "@/renderer/lib/ipc/integrations";

export function useWebSearch(term: string) {
  const query = term.trim();

  return useQuery({
    queryKey: ["web-search", query],
    queryFn: () => webSearch(query),
    enabled: query.length >= 2,
    staleTime: 60_000,
    retry: false,
  });
}

export function useGithubSearch(term: string) {
  const query = term.trim();

  return useQuery({
    queryKey: ["github-search", query],
    queryFn: () => githubSearch(query),
    enabled: query.length >= 2,
    staleTime: 60_000,
    retry: false,
  });
}

export function useOpenExternal() {
  return useMutation({
    mutationFn: (url: string) => openExternal(url),
    onError: (error) => toast.error(error.message),
  });
}

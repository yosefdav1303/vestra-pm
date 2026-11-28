import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  type MediaAction,
  mediaControl,
  mediaNowPlaying,
} from "@/renderer/lib/ipc/integrations";

export const mediaKeys = {
  nowPlaying: ["media", "now-playing"] as const,
};

export function mediaPollingInterval(playing: boolean): number {
  return playing ? 250 : 1000;
}

/**
 * Polling ringan setiap 3 detik. SMTC tidak punya event push yang sederhana,
 * jadi polling adalah cara paling jujur untuk tetap sinkron dengan Spotify.
 */
export function useNowPlaying(enabled = true) {
  return useQuery({
    queryKey: mediaKeys.nowPlaying,
    queryFn: mediaNowPlaying,
    refetchInterval: (query) => {
      if (!enabled) return false;
      return mediaPollingInterval(query.state.data?.playing ?? false);
    },
    retry: false,
    enabled,
  });
}

export function useMediaControl() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (action: MediaAction) => mediaControl(action),
    onSettled: () => {
      window.setTimeout(() => {
        queryClient.invalidateQueries({ queryKey: mediaKeys.nowPlaying });
      }, 400);
    },
  });
}

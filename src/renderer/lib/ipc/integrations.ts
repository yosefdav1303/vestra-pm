import { z } from "zod";
import { call, callParsed } from "./client";

/* ------------------------------------------------------------------ media */

export const mediaInfoSchema = z.object({
  title: z.string(),
  artist: z.string(),
  album: z.string(),
  source: z.string(),
  playing: z.boolean(),
  position: z.number(),
  duration: z.number()
});
export type MediaInfo = z.infer<typeof mediaInfoSchema>;

/** `null` berarti tidak ada sesi media aktif (Spotify belum diputar). */
export function mediaNowPlaying(): Promise<MediaInfo | null> {
  return callParsed("media_now_playing", (value) =>
    mediaInfoSchema.nullable().parse(value)
  );
}

export type MediaAction = "play" | "pause" | "toggle" | "next" | "previous";

export function mediaControl(action: MediaAction): Promise<void> {
  return call<void>("media_control", { action });
}

/* --------------------------------------------------------------- web search */

export const webResultSchema = z.object({
  title: z.string(),
  url: z.string(),
  snippet: z.string()
});
export type WebResult = z.infer<typeof webResultSchema>;

const webResultsSchema = z.array(webResultSchema);

export function webSearch(query: string): Promise<WebResult[]> {
  return callParsed(
    "web_search",
    (value) => webResultsSchema.parse(value),
    { query }
  );
}

/* ----------------------------------------------------------------- github */

export const githubRepoSchema = z
  .object({
    full_name: z.string(),
    description: z.string(),
    html_url: z.string(),
    stars: z.number(),
    language: z.string(),
    updated_at: z.string()
  })
  .transform(({ full_name, html_url, updated_at, ...rest }) => ({
    ...rest,
    fullName: full_name,
    htmlUrl: html_url,
    updatedAt: updated_at
  }));
export type GithubRepo = z.infer<typeof githubRepoSchema>;

const githubReposSchema = z.array(githubRepoSchema);

export function githubSearch(query: string): Promise<GithubRepo[]> {
  return callParsed(
    "github_search",
    (value) => githubReposSchema.parse(value),
    { query }
  );
}

/* ------------------------------------------------------------------ misc */

export function openExternal(url: string): Promise<void> {
  return call<void>("open_external", { url });
}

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
  duration: z.number(),
});
export type MediaInfo = z.infer<typeof mediaInfoSchema>;

/** `null` berarti tidak ada sesi media aktif (Spotify belum diputar). */
export function mediaNowPlaying(): Promise<MediaInfo | null> {
  return callParsed("media_now_playing", (value) =>
    mediaInfoSchema.nullable().parse(value),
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
  snippet: z.string(),
});
export type WebResult = z.infer<typeof webResultSchema>;

const webResultsSchema = z.array(webResultSchema);

export function webSearch(query: string): Promise<WebResult[]> {
  return callParsed("web_search", (value) => webResultsSchema.parse(value), {
    query,
  });
}

/* ----------------------------------------------------------------- github */

export const githubRepoSchema = z
  .object({
    full_name: z.string(),
    description: z.string(),
    html_url: z.string(),
    stars: z.number(),
    language: z.string(),
    updated_at: z.string(),
  })
  .transform(({ full_name, html_url, updated_at, ...rest }) => ({
    ...rest,
    fullName: full_name,
    htmlUrl: html_url,
    updatedAt: updated_at,
  }));
export type GithubRepo = z.infer<typeof githubRepoSchema>;

const githubReposSchema = z.array(githubRepoSchema);

export function githubSearch(query: string): Promise<GithubRepo[]> {
  return callParsed(
    "github_search",
    (value) => githubReposSchema.parse(value),
    { query },
  );
}

/* ------------------------------------------------------------------ misc */

export function openExternal(url: string): Promise<void> {
  return call<void>("open_external", { url });
}

/* ------------------------------------------------------------ system state */

export const systemStatusSchema = z.object({
  battery_percent: z.number().nullable(),
  charging: z.boolean(),
  on_ac: z.boolean(),
  has_audio_output: z.boolean(),
  audio_device: z.string().nullable(),
});
export type SystemStatus = z.infer<typeof systemStatusSchema>;

/** Baterai, listrik, dan perangkat audio aktif. */
export function systemStatus(): Promise<SystemStatus> {
  return callParsed("system_status", (value) =>
    systemStatusSchema.parse(value),
  );
}

/* ----------------------------------------------------------------- weather */

export const weatherSchema = z.object({
  city: z.string(),
  country: z.string(),
  temperature: z.number(),
  feels_like: z.number(),
  humidity: z.number(),
  wind: z.number(),
  code: z.number(),
  is_day: z.boolean(),
  high: z.number().nullable(),
  low: z.number().nullable(),
  rain_chance: z.number().nullable(),
  hours: z.array(
    z.object({
      hour: z.number(),
      temperature: z.number(),
      code: z.number(),
      is_day: z.boolean(),
      rain_chance: z.number().nullable(),
    }),
  ),
});
export type Weather = z.infer<typeof weatherSchema>;

/** Cuaca saat ini dari Open-Meteo. `null` berarti kotanya tidak ditemukan. */
export function fetchWeather(city: string): Promise<Weather | null> {
  return callParsed(
    "fetch_weather",
    (value) => weatherSchema.nullable().parse(value),
    { city },
  );
}

/* ------------------------------------------------------------------ lyrics */

export const lyricLineSchema = z.object({
  time: z.number(),
  text: z.string(),
});
export type LyricLine = z.infer<typeof lyricLineSchema>;

const lyricLinesSchema = z.array(lyricLineSchema);

/** Lirik tersinkron dari LRCLIB. Array kosong berarti lagunya tidak punya lirik. */
export function fetchLyrics(
  artist: string,
  title: string,
  duration?: number,
): Promise<LyricLine[]> {
  return callParsed("fetch_lyrics", (value) => lyricLinesSchema.parse(value), {
    artist,
    title,
    duration: duration ?? null,
  });
}

/** Benar saat layar komputer terkunci (hanya Windows; selain itu selalu false). */
export function sessionLocked(): Promise<boolean> {
  return call<boolean>("session_locked");
}

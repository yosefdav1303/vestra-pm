import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { emit } from "@tauri-apps/api/event";
import {
  getCurrentWebviewWindow,
  WebviewWindow,
} from "@tauri-apps/api/webviewWindow";
import {
  ArrowUpRight,
  Battery,
  BatteryCharging,
  ChevronDown,
  ChevronUp,
  Loader2,
  Music4,
  Pause,
  Play,
  Search,
  SkipBack,
  SkipForward,
  Timer,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import { useMediaControl, useNowPlaying } from "@/renderer/hooks/use-media";
import type { MediaInfo } from "@/renderer/lib/ipc/integrations";
import { fetchLyrics, systemStatus } from "@/renderer/lib/ipc/integrations";
import type { SearchHit } from "@/renderer/lib/ipc/schemas";
import { searchWorkspace } from "@/renderer/lib/ipc/search";
import { cn } from "@/renderer/lib/utils";
import { focusRemaining, useFocusStore } from "@/renderer/stores/focus-store";
import "./styles/globals.css";
import "./styles/notch.css";

const COLLAPSED = 46;
const EXPANDED = 312;

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
});

function clock(): string {
  return new Date().toLocaleTimeString("id-ID", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

function progress(info: MediaInfo): number {
  if (!info.duration) return 0;
  return Math.min(100, Math.max(0, (info.position / info.duration) * 100));
}

function formatTime(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0:00";
  const minutes = Math.floor(value / 60);
  const seconds = Math.floor(value % 60);
  return `${minutes}:${seconds.toString().padStart(2, "0")}`;
}

function NotchApp() {
  const [expanded, setExpanded] = useState(false);
  const [time, setTime] = useState(clock);
  const [term, setTerm] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [searching, setSearching] = useState(false);
  const now = useNowPlaying(true);
  const control = useMediaControl();
  const media = now.data ?? null;
  const focus = useFocusStore();
  const [system, setSystem] = useState<Awaited<
    ReturnType<typeof systemStatus>
  > | null>(null);
  const [lyrics, setLyrics] = useState<Awaited<ReturnType<typeof fetchLyrics>>>(
    [],
  );

  useEffect(() => {
    let cancelled = false;
    systemStatus()
      .then((value) => {
        if (!cancelled) setSystem(value);
      })
      .catch(() => {
        if (!cancelled) setSystem(null);
      });
    const timer = window.setInterval(() => {
      systemStatus()
        .then((value) => {
          if (!cancelled) setSystem(value);
        })
        .catch(() => undefined);
    }, 30_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    if (!media?.artist || !media.title) {
      setLyrics([]);
      return;
    }
    let cancelled = false;
    fetchLyrics(media.artist, media.title, media.duration)
      .then((value) => {
        if (!cancelled) setLyrics(value);
      })
      .catch(() => {
        if (!cancelled) setLyrics([]);
      });
    return () => {
      cancelled = true;
    };
  }, [media?.artist, media?.title, media?.duration]);

  useEffect(() => {
    const timer = window.setInterval(() => setTime(clock()), 15_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const timer = window.setInterval(focus.tick, 1_000);
    return () => window.clearInterval(timer);
  }, [focus.tick]);

  /** Jendela notch ikut membesar ke bawah agar panel tidak terpotong. */
  useEffect(() => {
    const window = getCurrentWebviewWindow();
    const height = expanded ? EXPANDED : COLLAPSED;
    window.setSize(new LogicalSize(420, height)).catch(() => undefined);
  }, [expanded]);

  useEffect(() => {
    const value = term.trim();
    if (value.length < 2) {
      setHits([]);
      return;
    }

    let cancelled = false;
    setSearching(true);
    const timer = window.setTimeout(async () => {
      try {
        const result = await searchWorkspace(value);
        if (!cancelled) setHits(result.slice(0, 5));
      } catch {
        if (!cancelled) setHits([]);
      } finally {
        if (!cancelled) setSearching(false);
      }
    }, 220);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [term]);

  const openInApp = async (route: string) => {
    await emit("vestra:navigate", route);
    const main = await WebviewWindow.getByLabel("main");
    if (main) {
      await main.show();
      await main.unminimize();
      await main.setFocus();
    }
    setExpanded(false);
  };

  const accent = useMemo(() => {
    const name = media?.title ?? "Vestra";
    let hash = 0;
    for (const char of name) hash = (hash * 31 + char.charCodeAt(0)) % 360;
    return `linear-gradient(140deg, hsl(${hash} 62% 52%), hsl(${(hash + 48) % 360} 58% 38%))`;
  }, [media?.title]);

  return (
    // Hover adalah interaksi utama notch; seluruh kontrol di dalamnya sudah
    // button/input sungguhan dengan gaya fokus sendiri.
    // biome-ignore lint/a11y/noStaticElementInteractions: overlay pointer-driven, bukan elemen interaktif
    <div
      className={cn("notch-shell", expanded && "notch-shell--open")}
      onMouseEnter={() => setExpanded(true)}
      onMouseLeave={() => setExpanded(false)}
    >
      <div className="notch-bar" data-tauri-drag-region>
        <div
          className="notch-art"
          style={{ background: accent }}
          data-tauri-drag-region
        >
          {media ? (
            <Music4 className="size-3.5 text-white/90" />
          ) : (
            <span className="font-display text-[11px] font-extrabold text-white/90">
              V
            </span>
          )}
        </div>

        {media ? (
          <div className="notch-meta" data-tauri-drag-region>
            <p className="notch-title">{media.title || "Tanpa judul"}</p>
            <p className="notch-sub">
              {media.artist || "Artis tidak diketahui"}
              {media.album ? ` · ${media.album}` : ""}
            </p>
          </div>
        ) : (
          <div className="notch-meta" data-tauri-drag-region>
            <p className="notch-title">Vestra</p>
            <p className="notch-sub">Tidak ada media · {time}</p>
          </div>
        )}

        <div className="notch-actions">
          {media ? (
            <>
              <button
                type="button"
                aria-label="Sebelumnya"
                className="notch-btn"
                onClick={() => control.mutate("previous")}
              >
                <SkipBack className="size-3.5" />
              </button>
              <button
                type="button"
                aria-label={media.playing ? "Jeda" : "Putar"}
                className="notch-btn notch-btn--primary"
                onClick={() => control.mutate("toggle")}
              >
                {media.playing ? (
                  <Pause className="size-3.5" />
                ) : (
                  <Play className="size-3.5" />
                )}
              </button>
              <button
                type="button"
                aria-label="Berikutnya"
                className="notch-btn"
                onClick={() => control.mutate("next")}
              >
                <SkipForward className="size-3.5" />
              </button>
            </>
          ) : (
            <button
              type="button"
              aria-label="Buka pencarian"
              className="notch-btn"
              onClick={() => setExpanded(true)}
            >
              <Search className="size-3.5" />
            </button>
          )}

          <span className="notch-clock">{time}</span>
          {expanded ? (
            <ChevronUp className="size-3.5 text-white/50" />
          ) : (
            <ChevronDown className="size-3.5 text-white/30" />
          )}
        </div>
      </div>

      {media ? (
        <div className="notch-progress">
          <div
            className="notch-progress-fill"
            style={{ width: `${progress(media)}%` }}
          />
        </div>
      ) : null}

      {expanded ? (
        <div className="notch-panel">
          {media ? (
            <div className="notch-now">
              <div className="notch-art-lg" style={{ background: accent }}>
                <Music4 className="size-6 text-white/90" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="truncate text-[12.5px] font-bold text-white">
                  {media.title || "Tanpa judul"}
                </p>
                <p className="truncate text-[10.5px] text-white/55">
                  {media.artist || "Artis tidak diketahui"}
                </p>
                <div className="mt-2 h-1 overflow-hidden rounded-full bg-white/15">
                  <div
                    className="h-full rounded-full bg-white/80"
                    style={{ width: `${progress(media)}%` }}
                  />
                </div>
                <div className="mt-1 flex justify-between text-[9px] text-white/40">
                  <span>{formatTime(media.position)}</span>
                  <span>{formatTime(media.duration)}</span>
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  aria-label="Sebelumnya"
                  className="notch-btn"
                  onClick={() => control.mutate("previous")}
                >
                  <SkipBack className="size-4" />
                </button>
                <button
                  type="button"
                  aria-label={media.playing ? "Jeda" : "Putar"}
                  className="notch-btn notch-btn--primary notch-btn--lg"
                  onClick={() => control.mutate("toggle")}
                >
                  {media.playing ? (
                    <Pause className="size-4" />
                  ) : (
                    <Play className="size-4" />
                  )}
                </button>
                <button
                  type="button"
                  aria-label="Berikutnya"
                  className="notch-btn"
                  onClick={() => control.mutate("next")}
                >
                  <SkipForward className="size-4" />
                </button>
              </div>
            </div>
          ) : (
            <p className="px-1 text-[10.5px] leading-5 text-white/45">
              Putar musik di Spotify, lalu kontrol playback-nya dari sini.
              Vestra membaca sesi media Windows (SMTC), tanpa login Spotify.
            </p>
          )}

          <div className="notch-tools">
            <button
              type="button"
              className="notch-tool"
              aria-label={
                focus.running ? "Jeda timer fokus" : "Mulai timer fokus"
              }
              onClick={focus.toggle}
            >
              <Timer className="size-3.5" />
              <span>
                {Math.floor(focusRemaining(focus) / 60)
                  .toString()
                  .padStart(2, "0")}
                :{(focusRemaining(focus) % 60).toString().padStart(2, "0")}
              </span>
            </button>
            <button
              type="button"
              className="notch-tool"
              aria-label="Lewati fase timer"
              onClick={focus.skip}
            >
              {system?.charging ? (
                <BatteryCharging className="size-3.5" />
              ) : (
                <Battery className="size-3.5" />
              )}
              <span>
                {system?.battery_percent == null
                  ? "--"
                  : `${system.battery_percent}%`}
              </span>
            </button>
          </div>

          {media && lyrics.length > 0 ? (
            <div className="notch-lyrics" role="status" aria-label="Lirik lagu">
              {lyrics
                .filter((line) => line.time <= media.position + 1)
                .slice(-1)
                .map((line) => (
                  <p key={`${line.time}-${line.text}`}>{line.text}</p>
                ))}
            </div>
          ) : null}

          <div className="notch-search">
            <Search className="size-3.5 shrink-0 text-white/40" />
            <input
              value={term}
              onChange={(event) => setTerm(event.target.value)}
              placeholder="Cari workspace…"
              className="w-full bg-transparent text-[11.5px] text-white outline-none placeholder:text-white/30"
            />
            {searching ? (
              <Loader2 className="size-3 animate-spin text-white/40" />
            ) : null}
          </div>

          <div className="notch-results">
            {hits.length === 0 ? (
              <p className="px-1 py-2 text-[10px] text-white/30">
                {term.trim().length < 2
                  ? "Ketik minimal dua huruf untuk mencari note, task, file, dan project."
                  : searching
                    ? "Mencari…"
                    : "Tidak ada hasil lokal."}
              </p>
            ) : (
              hits.map((hit) => (
                <button
                  key={`${hit.entityType}-${hit.id}`}
                  type="button"
                  className="notch-hit"
                  onClick={() =>
                    openInApp(
                      hit.entityType === "note"
                        ? `/notes?note=${hit.id}`
                        : hit.entityType === "file"
                          ? "/files"
                          : hit.entityType === "task"
                            ? "/scrum"
                            : "/overview",
                    )
                  }
                >
                  <span className="truncate text-[11px] font-semibold text-white/85">
                    {hit.title}
                  </span>
                  <span className="shrink-0 text-[9px] uppercase tracking-wide text-white/35">
                    {hit.entityType}
                  </span>
                  <ArrowUpRight className="size-3 shrink-0 text-white/25" />
                </button>
              ))
            )}
          </div>
        </div>
      ) : null}
    </div>
  );
}

const NOTCH_ROOT_KEY = "__vestraNotchRoot";

type RootContainer = HTMLElement & {
  [NOTCH_ROOT_KEY]?: ReturnType<typeof createRoot>;
};

export function renderNotch(container: HTMLElement): void {
  const rootContainer = container as RootContainer;
  const root = rootContainer[NOTCH_ROOT_KEY] ?? createRoot(container);
  rootContainer[NOTCH_ROOT_KEY] = root;
  root.render(
    <QueryClientProvider client={queryClient}>
      <NotchApp />
    </QueryClientProvider>,
  );
}

const container = document.getElementById("notch-root");
if (!container)
  throw new Error("Elemen #notch-root tidak ditemukan di notch.html");

renderNotch(container);

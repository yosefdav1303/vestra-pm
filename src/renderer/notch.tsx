import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  ArrowUpRight,
  Battery,
  BatteryCharging,
  Bell,
  Check,
  ChevronUp,
  Loader2,
  Music4,
  Pause,
  Play,
  Plus,
  Search,
  SkipBack,
  SkipForward,
  Timer,
  Trash2,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { useMediaControl, useNowPlaying } from "@/renderer/hooks/use-media";
import { useCreateNote } from "@/renderer/hooks/use-notes";
import {
  useCreateTask,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import type { MediaInfo } from "@/renderer/lib/ipc/integrations";
import { fetchLyrics, systemStatus } from "@/renderer/lib/ipc/integrations";
import type { SearchHit, Task } from "@/renderer/lib/ipc/schemas";
import { searchWorkspace } from "@/renderer/lib/ipc/search";
import {
  loadNotchSettings,
  NOTCH_SETTINGS_KEY,
  NOTCH_TABS,
  pillState,
} from "@/renderer/lib/notch-settings";
import {
  bucketTasks,
  DAY_SECS,
  dayStart,
  formatDay,
  formatTimer,
} from "@/renderer/lib/planning";
import { cn } from "@/renderer/lib/utils";
import { focusRemaining, useFocusStore } from "@/renderer/stores/focus-store";
import "./styles/globals.css";
import "./styles/notch.css";

export const COLLAPSED_NOTCH = { width: 148, height: 36 } as const;
export const LYRIC_NOTCH = { width: 280, height: 36 } as const;
export const EXPANDED_NOTCH = { width: 420, height: 390 } as const;

export function collapsedNotchSize(hasLyrics: boolean) {
  return hasLyrics ? LYRIC_NOTCH : COLLAPSED_NOTCH;
}

export function activeLyricIndex(
  position: number,
  lyrics: { time: number }[],
): number {
  let index = 0;
  for (let i = 0; i < lyrics.length; i += 1) {
    if (lyrics[i].time <= position) index = i;
    else break;
  }
  return index;
}

export function fallbackLyrics(lines: string[], duration: number) {
  const clean = lines.map((line) => line.trim()).filter(Boolean);
  const step = clean.length > 1 && duration > 0 ? duration / clean.length : 0;
  return clean.map((text, index) => ({ time: Math.round(index * step), text }));
}

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
});

function clock(): string {
  return new Date().toLocaleTimeString("id-ID", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

function longDate(): string {
  return new Date().toLocaleDateString("id-ID", {
    weekday: "long",
    day: "numeric",
    month: "long",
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
  const [settings, setSettings] = useState(loadNotchSettings);
  const [page, setPage] = useState(settings.defaultTab);
  const [capture, setCapture] = useState<"task" | "note" | "reminder">("task");
  const [captureText, setCaptureText] = useState("");
  const [captureInfo, setCaptureInfo] = useState("");
  const tasks = useTasks();
  const createTask = useCreateTask();
  const setTaskStatus = useSetTaskStatus();
  const [time, setTime] = useState(clock);
  const [term, setTerm] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [searching, setSearching] = useState(false);
  const now = useNowPlaying(true);
  const control = useMediaControl();
  const createNote = useCreateNote();
  const media = now.data ?? null;
  const activeMedia = media?.playing ? media : null;
  const focus = useFocusStore();
  const [system, setSystem] = useState<Awaited<
    ReturnType<typeof systemStatus>
  > | null>(null);
  const [lyrics, setLyrics] = useState<Awaited<ReturnType<typeof fetchLyrics>>>(
    [],
  );
  const [lyricsLoading, setLyricsLoading] = useState(false);
  const [lyricPosition, setLyricPosition] = useState(0);
  const [reminders, setReminders] = useState<{ id: number; text: string }[]>(
    [],
  );
  const [reminderText, setReminderText] = useState("");
  const [noteText, setNoteText] = useState("");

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
    const load = () => {
      setLyricsLoading(true);
      return fetchLyrics(media.artist, media.title, media.duration)
        .then((value) => {
          if (!cancelled) setLyrics(value);
        })
        .catch(() => {
          if (!cancelled) setLyrics([]);
        })
        .finally(() => {
          if (!cancelled) setLyricsLoading(false);
        });
    };
    void load();
    const timer = window.setInterval(load, 30_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [media?.artist, media?.title, media?.duration]);

  useEffect(() => {
    const timer = window.setInterval(() => setTime(clock()), 15_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!media?.playing) {
      setLyricPosition(media?.position ?? 0);
      return;
    }
    const started = performance.now();
    const initial = media.position;
    const timer = window.setInterval(() => {
      setLyricPosition(initial + (performance.now() - started) / 1000);
    }, 100);
    return () => window.clearInterval(timer);
  }, [media?.playing, media?.position]);

  // Pengaturan diubah dari jendela utama dan tiba lewat event storage.
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === NOTCH_SETTINGS_KEY) setSettings(loadNotchSettings());
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  // Jendela utama punya cache sendiri, jadi task di sini disegarkan berkala.
  const refetchTasks = tasks.refetch;
  useEffect(() => {
    const timer = window.setInterval(() => void refetchTasks(), 30_000);
    return () => window.clearInterval(timer);
  }, [refetchTasks]);

  const wasExpanded = useRef(false);
  useEffect(() => {
    if (expanded && !wasExpanded.current) {
      setPage(settings.defaultTab);
      void refetchTasks();
    }
    wasExpanded.current = expanded;
  }, [expanded, settings.defaultTab, refetchTasks]);

  const [, setFocusBeat] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => {
      focus.tick();
      setFocusBeat((value) => value + 1);
    }, 1_000);
    return () => window.clearInterval(timer);
  }, [focus.tick]);

  /** Resize hanya saat mode ukuran berubah, bukan setiap posisi media bergerak. */
  const hasLyrics = Boolean(activeMedia && lyrics.length > 0);
  const buckets = useMemo(() => bucketTasks(tasks.data ?? []), [tasks.data]);
  const pill = pillState({
    settings,
    overdue: buckets.overdue.length,
    dueToday: buckets.today.length,
    focusRunning: focus.running,
    focusPhase: focus.phase,
    focusTimer: formatTimer(focusRemaining(focus)),
    lyric: hasLyrics
      ? (lyrics[activeLyricIndex(lyricPosition, lyrics)]?.text ?? null)
      : null,
    time,
  });
  const wide = pill.kind === "lyric";
  useEffect(() => {
    const size = expanded ? EXPANDED_NOTCH : collapsedNotchSize(wide);
    void invoke("resize_notch", {
      width: size.width,
      height: size.height,
    }).catch(() => undefined);
  }, [expanded, wide]);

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

  useEffect(() => {
    try {
      const saved = JSON.parse(
        localStorage.getItem("vestra-notch-reminders") ?? "[]",
      );
      if (Array.isArray(saved)) setReminders(saved);
    } catch {
      setReminders([]);
    }
  }, []);

  const saveReminders = (next: { id: number; text: string }[]) => {
    setReminders(next);
    localStorage.setItem("vestra-notch-reminders", JSON.stringify(next));
  };

  const notifyMain = () => {
    void emit("vestra:data-changed").catch(() => undefined);
  };

  const completeTask = (task: Task) => {
    setTaskStatus.mutate(
      { id: task.id, nextStatus: "done" },
      { onSuccess: notifyMain },
    );
  };

  const focusOn = (task: Task) => {
    focus.setTask({ id: task.id, title: task.title });
    if (!focus.running) focus.start();
    setPage(2);
  };

  const submitCapture = async () => {
    const text = captureText.trim();
    if (!text || createTask.isPending || createNote.isPending) return;
    try {
      if (capture === "task") {
        await createTask.mutateAsync({
          title: text.slice(0, 120),
          description: text.length > 120 ? text : "",
          priority: "medium",
          projectId: null,
          sprintId: null,
        });
        setCaptureInfo("Task masuk Inbox.");
      } else if (capture === "note") {
        await createNote.mutateAsync({
          title: text.split("\n")[0].slice(0, 60),
          folder: "Work",
          tags: "",
          body: text,
        });
        setCaptureInfo("Note tersimpan di folder Work.");
      } else {
        saveReminders([...reminders, { id: Date.now(), text }]);
        setCaptureInfo("Pengingat ditambahkan.");
      }
      setCaptureText("");
      notifyMain();
    } catch (error) {
      setCaptureInfo(
        error instanceof Error ? error.message : "Gagal menyimpan.",
      );
    }
  };

  const addNote = async () => {
    const body = noteText.trim();
    if (!body || createNote.isPending) return;
    await createNote.mutateAsync({
      title: body.slice(0, 60),
      folder: "Work",
      tags: "",
      body,
    });
    setNoteText("");
    notifyMain();
  };

  const addReminder = () => {
    const text = reminderText.trim();
    if (!text) return;
    saveReminders([...reminders, { id: Date.now(), text }]);
    setReminderText("");
  };

  const accent = useMemo(() => {
    const name = media?.title ?? "Vestra";
    let hash = 0;
    for (const char of name) hash = (hash * 31 + char.charCodeAt(0)) % 360;
    return `linear-gradient(140deg, hsl(${hash} 62% 52%), hsl(${(hash + 48) % 360} 58% 38%))`;
  }, [media?.title]);
  const lyricIndex = activeLyricIndex(lyricPosition, lyrics);
  const activeLyric = lyrics[lyricIndex]?.text;
  const focusSeconds = focusRemaining(focus);
  const todayTasks = [...buckets.overdue, ...buckets.today].slice(0, 6);
  const agendaEnd = dayStart() + 8 * DAY_SECS;
  const agenda = buckets.upcoming
    .filter((task) => (task.dueDate ?? 0) < agendaEnd)
    .slice(0, 6);
  const openCount = (tasks.data ?? []).filter(
    (task) => task.status !== "done" && task.status !== "cancelled",
  ).length;

  return (
    // Hover adalah interaksi utama notch; seluruh kontrol di dalamnya sudah
    // button/input sungguhan dengan gaya fokus sendiri.
    // biome-ignore lint/a11y/noStaticElementInteractions: overlay pointer-driven
    <div
      className={cn("notch-shell", expanded && "notch-shell--open")}
      onMouseEnter={() => setExpanded(true)}
      onMouseLeave={() => setExpanded(false)}
    >
      <div className="notch-bar">
        {expanded ? (
          <div className="notch-art" style={{ background: accent }}>
            {activeMedia ? <Music4 className="size-3.5 text-white/90" /> : null}
          </div>
        ) : null}

        {expanded ? (
          <>
            {activeMedia ? (
              <div className="notch-meta">
                <p className="notch-title">
                  {activeMedia.title || "Tanpa judul"}
                </p>
                <p className="notch-sub">
                  {activeMedia.artist || "Artis tidak diketahui"}
                  {activeMedia.album ? ` · ${activeMedia.album}` : ""}
                </p>
              </div>
            ) : (
              <div className="notch-meta">
                <p className="notch-title">Vestra</p>
                <p className="notch-sub">Tidak ada media</p>
              </div>
            )}
            <div className="notch-actions">
              {activeMedia ? (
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
                    aria-label={activeMedia.playing ? "Jeda" : "Putar"}
                    className="notch-btn notch-btn--primary"
                    onClick={() => control.mutate("toggle")}
                  >
                    {activeMedia.playing ? (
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
              ) : null}
              <span className="notch-clock">{time}</span>
              <button
                type="button"
                aria-label="Tutup notch"
                className="notch-btn"
                onClick={() => setExpanded(false)}
              >
                <ChevronUp className="size-3.5" />
              </button>
            </div>
          </>
        ) : (
          <button
            type="button"
            className="notch-clock notch-lyric-ticker notch-open-button"
            data-pill={pill.kind}
            title={pill.kind === "idle" ? "Buka notch" : pill.text}
            onClick={() => setExpanded(true)}
          >
            {pill.kind === "idle" || pill.kind === "lyric" ? null : (
              <span className="notch-pill-dot" />
            )}
            {pill.text}
          </button>
        )}
      </div>

      {activeMedia ? (
        <div className="notch-progress">
          <div
            className="notch-progress-fill"
            style={{ width: `${progress(activeMedia)}%` }}
          />
        </div>
      ) : null}

      {expanded ? (
        <div className="notch-panel" data-page={page}>
          <div className="notch-overview">
            <div className="notch-mini-card">
              <span>Jam</span>
              <strong>{time}</strong>
              <small>{longDate()}</small>
            </div>
            <div className="notch-mini-card">
              <span>Baterai</span>
              <strong>
                {system?.battery_percent == null
                  ? "--"
                  : `${system.battery_percent}%`}
              </strong>
              <small>{system?.charging ? "sedang cas" : "status sistem"}</small>
            </div>
            <div className="notch-mini-card">
              <span>Media</span>
              <strong>
                {media ? media.title || "Tanpa judul" : "Tidak ada"}
              </strong>
              <small>
                {media
                  ? media.artist || "Artis tidak diketahui"
                  : "media Windows"}
              </small>
            </div>
            <button
              type="button"
              className="notch-mini-card notch-mini-card--button"
              onClick={focus.toggle}
            >
              <span>Fokus</span>
              <strong>
                {Math.floor(focusSeconds / 60)
                  .toString()
                  .padStart(2, "0")}
                :{(focusSeconds % 60).toString().padStart(2, "0")}
              </strong>
              <small>{focus.running ? "klik untuk jeda" : "klik mulai"}</small>
            </button>
          </div>
          <div className="notch-pages" role="tablist" aria-label="Fitur notch">
            {NOTCH_TABS.map((label, index) => (
              <button
                key={label}
                type="button"
                role="tab"
                aria-selected={page === index}
                className={cn(
                  "notch-tab",
                  page === index && "notch-tab--active",
                )}
                onClick={() => setPage(index)}
              >
                {label}
              </button>
            ))}
          </div>
          {page === 3 && media ? (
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
          ) : page === 3 ? (
            <p className="px-1 text-[10.5px] leading-5 text-white/45">
              Tidak ada media aktif. Ringkasan jam, baterai, media, dan fokus
              tetap tersedia di atas; putar musik untuk membuka kontrol playback
              dan lirik di tab ini.
            </p>
          ) : null}

          {page === 0 ? (
            <div className="notch-list">
              {tasks.error ? (
                <p className="notch-empty">{tasks.error.message}</p>
              ) : todayTasks.length === 0 ? (
                <p className="notch-empty">
                  {tasks.isPending
                    ? "Memuat task…"
                    : "Tidak ada task terlambat atau jatuh tempo hari ini."}
                </p>
              ) : null}
              {todayTasks.map((task) => (
                <div className="notch-task" key={task.id}>
                  <button
                    type="button"
                    className="notch-check"
                    aria-label={`Tandai selesai: ${task.title}`}
                    disabled={task.status === "blocked"}
                    onClick={() => completeTask(task)}
                  >
                    <Check className="size-3" />
                  </button>
                  <button
                    type="button"
                    className="notch-task-title"
                    onClick={() => void openInApp("/today")}
                  >
                    {task.title}
                  </button>
                  <span
                    className={cn(
                      "notch-task-meta",
                      (task.dueDate ?? 0) < dayStart() &&
                        "notch-task-meta--late",
                    )}
                  >
                    {(task.dueDate ?? 0) < dayStart()
                      ? "terlambat"
                      : "hari ini"}
                  </span>
                  <button
                    type="button"
                    className="notch-check"
                    aria-label={`Mulai fokus: ${task.title}`}
                    onClick={() => focusOn(task)}
                  >
                    <Timer className="size-3" />
                  </button>
                </div>
              ))}
              <button
                type="button"
                className="notch-link"
                onClick={() => void openInApp("/today")}
              >
                Buka Hari Ini <ArrowUpRight className="size-3" />
              </button>
            </div>
          ) : null}

          {page === 1 ? (
            <div className="notch-capture">
              <div
                className="notch-segment"
                role="radiogroup"
                aria-label="Jenis tangkapan"
              >
                {(
                  [
                    ["task", "Task"],
                    ["note", "Note"],
                    ["reminder", "Pengingat"],
                  ] as const
                ).map(([kind, label]) => (
                  // biome-ignore lint/a11y/useSemanticElements: segmen tombol, bukan input radio
                  <button
                    key={kind}
                    type="button"
                    role="radio"
                    aria-checked={capture === kind}
                    className={cn(
                      "notch-tab",
                      capture === kind && "notch-tab--active",
                    )}
                    onClick={() => {
                      setCapture(kind);
                      setCaptureInfo("");
                    }}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <textarea
                value={captureText}
                aria-label="Isi tangkapan"
                onChange={(event) => setCaptureText(event.target.value)}
                placeholder={
                  capture === "task"
                    ? "Judul task. Masuk ke Inbox untuk di-triage."
                    : capture === "note"
                      ? "Tulis note. Baris pertama jadi judul."
                      : "Apa yang perlu diingat?"
                }
                onKeyDown={(event) => {
                  if (
                    event.key === "Enter" &&
                    (capture !== "note" || event.ctrlKey || event.metaKey)
                  ) {
                    event.preventDefault();
                    void submitCapture();
                  }
                }}
              />
              <div className="notch-capture-foot">
                <span role="status">
                  {captureInfo ||
                    (capture === "note" ? "Ctrl+Enter simpan" : "Enter simpan")}
                </span>
                <button
                  type="button"
                  className="notch-primary"
                  disabled={
                    !captureText.trim() ||
                    createTask.isPending ||
                    createNote.isPending
                  }
                  onClick={() => void submitCapture()}
                >
                  Simpan
                </button>
              </div>
            </div>
          ) : null}

          {page === 2 ? (
            <div className="notch-focus">
              <div className="notch-focus-time">
                <strong>{formatTimer(focusSeconds)}</strong>
                <span>
                  {focus.phase === "focus" ? "Fokus" : "Istirahat"}
                  {focus.running ? "" : " · siap"}
                </span>
              </div>
              <p className="notch-focus-task">
                {focus.taskId !== null && focus.taskTitle
                  ? focus.taskTitle
                  : "Sesi bebas. Pilih task dari tab Hari Ini."}
              </p>
              <div className="notch-tools">
                <button
                  type="button"
                  className="notch-tool"
                  aria-label={
                    focus.running ? "Jeda timer fokus" : "Mulai timer fokus"
                  }
                  onClick={focus.toggle}
                >
                  {focus.running ? (
                    <Pause className="size-3.5" />
                  ) : (
                    <Play className="size-3.5" />
                  )}
                  <span>{focus.running ? "Jeda" : "Mulai"}</span>
                </button>
                <button
                  type="button"
                  className="notch-tool"
                  aria-label="Lewati fase timer"
                  onClick={focus.skip}
                >
                  <SkipForward className="size-3.5" />
                  <span>Lewati</span>
                </button>
                <button
                  type="button"
                  className="notch-tool"
                  aria-label="Reset timer"
                  onClick={focus.reset}
                >
                  <span>Reset</span>
                </button>
                {focus.taskId !== null ? (
                  <button
                    type="button"
                    className="notch-tool"
                    onClick={() => focus.setTask(null)}
                  >
                    <span>Lepas task</span>
                  </button>
                ) : null}
              </div>
              <div className="notch-tools">
                {[
                  [25, 5],
                  [50, 10],
                  [90, 15],
                ].map(([work, rest]) => (
                  <button
                    key={work}
                    type="button"
                    aria-pressed={
                      focus.focusSeconds === work * 60 &&
                      focus.breakSeconds === rest * 60
                    }
                    className={cn(
                      "notch-tool",
                      focus.focusSeconds === work * 60 &&
                        focus.breakSeconds === rest * 60 &&
                        "notch-tool--active",
                    )}
                    onClick={() => focus.setPreset(work, rest)}
                  >
                    <span>
                      {work}/{rest}
                    </span>
                  </button>
                ))}
                <button
                  type="button"
                  className="notch-tool"
                  onClick={() => void openInApp("/focus")}
                >
                  <span>Statistik</span>
                  <ArrowUpRight className="size-3" />
                </button>
              </div>
            </div>
          ) : null}

          {page === 4 ? (
            <div className="notch-list">
              {agenda.length === 0 ? (
                <p className="notch-empty">
                  Tidak ada task berjatuh tempo dalam 7 hari ke depan.
                </p>
              ) : null}
              {agenda.map((task) => (
                <div className="notch-task" key={task.id}>
                  <button
                    type="button"
                    className="notch-check"
                    aria-label={`Tandai selesai: ${task.title}`}
                    disabled={task.status === "blocked"}
                    onClick={() => completeTask(task)}
                  >
                    <Check className="size-3" />
                  </button>
                  <button
                    type="button"
                    className="notch-task-title"
                    onClick={() => void openInApp("/calendar")}
                  >
                    {task.title}
                  </button>
                  <span className="notch-task-meta">
                    {formatDay(task.dueDate ?? 0)}
                  </span>
                  <button
                    type="button"
                    className="notch-check"
                    aria-label={`Mulai fokus: ${task.title}`}
                    onClick={() => focusOn(task)}
                  >
                    <Timer className="size-3" />
                  </button>
                </div>
              ))}
              <button
                type="button"
                className="notch-link"
                onClick={() => void openInApp("/calendar")}
              >
                Buka Calendar <ArrowUpRight className="size-3" />
              </button>
            </div>
          ) : null}

          {page === 7 ? (
            <div className="notch-system">
              <div>
                <span>Baterai</span>
                <strong>
                  {system?.charging ? (
                    <BatteryCharging className="size-3.5" />
                  ) : (
                    <Battery className="size-3.5" />
                  )}
                  {system?.battery_percent == null
                    ? "Tidak terbaca"
                    : `${system.battery_percent}%`}
                </strong>
              </div>
              <div>
                <span>Daya</span>
                <strong>
                  {system == null
                    ? "Tidak terbaca"
                    : system.charging
                      ? "Sedang mengisi"
                      : system.on_ac
                        ? "Listrik AC"
                        : "Baterai"}
                </strong>
              </div>
              <div>
                <span>Audio</span>
                <strong>
                  {system?.has_audio_output
                    ? (system.audio_device ?? "Perangkat aktif")
                    : "Tidak ada output"}
                </strong>
              </div>
              <div>
                <span>Task terbuka</span>
                <strong>{openCount}</strong>
              </div>
              <button
                type="button"
                className="notch-link"
                onClick={() => void openInApp("/settings")}
              >
                Pengaturan Notch <ArrowUpRight className="size-3" />
              </button>
            </div>
          ) : null}

          {page === 3 && media ? (
            <div className="notch-lyrics" role="status" aria-label="Lirik lagu">
              {lyricsLoading ? <p>Mencari lirik...</p> : null}
              {!lyricsLoading && lyrics.length === 0 ? (
                <p>Lirik tidak tersedia untuk lagu ini.</p>
              ) : null}
              {!lyricsLoading && lyrics.length > 0 ? (
                <>
                  <p className="notch-lyrics-muted">
                    {lyrics[lyricIndex - 1]?.text}
                  </p>
                  <p>{activeLyric}</p>
                  <p className="notch-lyrics-muted">
                    {lyrics[lyricIndex + 1]?.text}
                  </p>
                </>
              ) : null}
            </div>
          ) : null}

          {page === 5 && (
            <>
              <div className="notch-quick-note">
                <textarea
                  value={noteText}
                  onChange={(event) => setNoteText(event.target.value)}
                  placeholder="Tulis note cepat..."
                  onKeyDown={(event) => {
                    if (
                      (event.ctrlKey || event.metaKey) &&
                      event.key === "Enter"
                    )
                      void addNote();
                  }}
                />
                <button
                  type="button"
                  aria-label="Simpan note"
                  onClick={() => void addNote()}
                  disabled={!noteText.trim() || createNote.isPending}
                >
                  {createNote.isPending ? "Menyimpan..." : "Simpan note"}
                </button>
              </div>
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
            </>
          )}

          {page === 6 && (
            <div className="notch-reminders">
              <div className="notch-reminder-header">
                <span>
                  <Bell className="size-3" /> Pengingat
                </span>
                <span>{reminders.length}</span>
              </div>
              <div className="notch-reminder-add">
                <input
                  value={reminderText}
                  onChange={(event) => setReminderText(event.target.value)}
                  placeholder="Tambah pengingat..."
                  onKeyDown={(event) => {
                    if (event.key === "Enter") addReminder();
                  }}
                />
                <button
                  type="button"
                  aria-label="Tambah pengingat"
                  onClick={addReminder}
                >
                  <Plus className="size-3.5" />
                </button>
              </div>
              {reminders.length === 0 ? (
                <p className="notch-empty">Belum ada pengingat.</p>
              ) : (
                reminders.map((reminder) => (
                  <div className="notch-reminder-row" key={reminder.id}>
                    <span>{reminder.text}</span>
                    <button
                      type="button"
                      aria-label={`Hapus ${reminder.text}`}
                      onClick={() =>
                        saveReminders(
                          reminders.filter((item) => item.id !== reminder.id),
                        )
                      }
                    >
                      <Trash2 className="size-3" />
                    </button>
                  </div>
                ))
              )}
            </div>
          )}

          {page === 5 && (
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
                              ? "/tasks"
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
          )}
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

if (typeof document !== "undefined") {
  const container = document.getElementById("notch-root");
  if (container) renderNotch(container);
}

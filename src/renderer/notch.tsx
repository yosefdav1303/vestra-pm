import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { cursorPosition } from "@tauri-apps/api/window";
import {
  AppWindow,
  ArrowUpRight,
  Battery,
  BatteryCharging,
  Bell,
  CalendarDays,
  ChevronUp,
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSnow,
  CloudSun,
  Disc3,
  FileText,
  Gauge,
  Headphones,
  Image as ImageIcon,
  ListTodo,
  MessageCircle,
  Moon,
  Music4,
  Pause,
  Pencil,
  Play,
  Plug,
  Plus,
  RotateCcw,
  Search,
  Settings2,
  SkipBack,
  SkipForward,
  SquareCheck,
  Sun,
  SunDim,
  Timer,
  Trash2,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Toaster, toast } from "sonner";
import { useMediaControl, useNowPlaying } from "@/renderer/hooks/use-media";
import { useCreateNote, useNotes } from "@/renderer/hooks/use-notes";
import {
  useCreateTask,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import { dateLocale, days, LANG_KEY, t } from "@/renderer/lib/i18n";
import { isFileDrag } from "@/renderer/lib/ipc/files";
import type { MediaInfo, Weather } from "@/renderer/lib/ipc/integrations";
import {
  fetchLyrics,
  fetchWeather,
  sessionLocked,
  systemStatus,
} from "@/renderer/lib/ipc/integrations";
import type { SearchHit, Task } from "@/renderer/lib/ipc/schemas";
import { searchWorkspace } from "@/renderer/lib/ipc/search";
import {
  loadNotchSettings,
  NOTCH_SETTINGS_KEY,
  NOTCH_TABS,
  type PillState,
  pillState,
  saveNotchSettings,
} from "@/renderer/lib/notch-settings";
import {
  bucketTasks,
  DAY_SECS,
  dayStart,
  formatDay,
  formatTimer,
} from "@/renderer/lib/planning";
import {
  isDue,
  nextReminderAt,
  parseReminder,
  type Reminder,
  SNOOZE_MS,
} from "@/renderer/lib/reminders";
import { cn } from "@/renderer/lib/utils";
import { levelPercent, weatherLook } from "@/renderer/lib/weather";
import {
  focusDisplay,
  focusRemaining,
  useFocusStore,
} from "@/renderer/stores/focus-store";
import "./styles/globals.css";
import "./styles/notch.css";

export const COLLAPSED_NOTCH = { width: 148, height: 36 } as const;
export const LYRIC_NOTCH = { width: 280, height: 36 } as const;
export const EXPANDED_NOTCH = { width: 420, height: 390 } as const;
export const NOTIF_NOTCH = { width: 324, height: 54 } as const;

/** Lebar pil kolaps per keadaan, mengikuti mockup 19. */
export const PILL_WIDTH: Record<string, number> = {
  idle: 148,
  overdue: 236,
  focus: 250,
  break: 250,
  notif: 216,
  agenda: 236,
  lyric: 280,
};

const TAB_ICONS = [
  Sun,
  Plus,
  Timer,
  Music4,
  CalendarDays,
  MessageCircle,
  Search,
  Bell,
  Gauge,
];

type NotifItem = {
  id: number;
  /** Kunci aplikasi dari Rust: whatsapp, telegram, discord, outlook, other. */
  app: string;
  /** AppUserModelId sumber; dipakai untuk membuka aplikasinya. */
  app_id: string;
  app_name: string;
  title: string;
  body: string;
  /** Unix milliseconds. */
  at: number;
  /** `true` = notifikasi baru yang layak tampil sebagai banner. */
  fresh: boolean;
  read: boolean;
};

// Path ikon dari simple-icons.org; warna brand hanya di ikon, permukaan tetap
// monokrom sesuai DESIGN.md.
const APP_ICONS: Record<string, { d: string; color: string }> = {
  whatsapp: {
    d: "M17.472 14.382c-.297-.149-1.758-.867-2.03-.967-.273-.099-.471-.148-.67.15-.197.297-.767.966-.94 1.164-.173.199-.347.223-.644.075-.297-.15-1.255-.463-2.39-1.475-.883-.788-1.48-1.761-1.653-2.059-.173-.297-.018-.458.13-.606.134-.133.298-.347.446-.52.149-.174.198-.298.298-.497.099-.198.05-.371-.025-.52-.075-.149-.669-1.612-.916-2.207-.242-.579-.487-.5-.669-.51-.173-.008-.371-.01-.57-.01-.198 0-.52.074-.792.372-.272.297-1.04 1.016-1.04 2.479 0 1.462 1.065 2.875 1.213 3.074.149.198 2.096 3.2 5.077 4.487.709.306 1.262.489 1.694.625.712.227 1.36.195 1.871.118.571-.085 1.758-.719 2.006-1.413.248-.694.248-1.289.173-1.413-.074-.124-.272-.198-.57-.347m-5.421 7.403h-.004a9.87 9.87 0 01-5.031-1.378l-.361-.214-3.741.982.998-3.648-.235-.374a9.86 9.86 0 01-1.51-5.26c.001-5.45 4.436-9.884 9.888-9.884 2.64 0 5.122 1.03 6.988 2.898a9.825 9.825 0 012.893 6.994c-.003 5.45-4.437 9.884-9.885 9.884m8.413-18.297A11.815 11.815 0 0012.05 0C5.495 0 .16 5.335.157 11.892c0 2.096.547 4.142 1.588 5.945L.057 24l6.305-1.654a11.882 11.882 0 005.683 1.448h.005c6.554 0 11.89-5.335 11.893-11.893a11.821 11.821 0 00-3.48-8.413Z",
    color: "#25D366",
  },
  telegram: {
    d: "M11.944 0A12 12 0 0 0 0 12a12 12 0 0 0 12 12 12 12 0 0 0 12-12A12 12 0 0 0 12 0a12 12 0 0 0-.056 0zm4.962 7.224c.1-.002.321.023.465.14a.506.506 0 0 1 .171.325c.016.093.036.306.02.472-.18 1.898-.962 6.502-1.36 8.627-.168.9-.499 1.201-.82 1.23-.696.065-1.225-.46-1.9-.902-1.056-.693-1.653-1.124-2.678-1.8-1.185-.78-.417-1.21.258-1.91.177-.184 3.247-2.977 3.307-3.23.007-.032.014-.15-.056-.212s-.174-.041-.249-.024c-.106.024-1.793 1.14-5.061 3.345-.48.33-.913.49-1.302.48-.428-.008-1.252-.241-1.865-.44-.752-.245-1.349-.374-1.297-.789.027-.216.325-.437.893-.663 3.498-1.524 5.83-2.529 6.998-3.014 3.332-1.386 4.025-1.627 4.476-1.635z",
    color: "#2AABEE",
  },
  discord: {
    d: "M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z",
    color: "#5865F2",
  },
  outlook: {
    d: "M7.88 12.04q0 .45-.11.87-.1.41-.33.74-.22.33-.58.52-.37.2-.87.2t-.85-.2q-.35-.21-.57-.55-.22-.33-.33-.75-.1-.42-.1-.86t.1-.87q.1-.43.34-.76.22-.34.59-.54.36-.2.87-.2t.86.2q.35.21.57.55.22.34.31.77.1.43.1.88zM24 12v9.38q0 .46-.33.8-.33.32-.8.32H7.13q-.46 0-.8-.33-.32-.33-.32-.8V18H1q-.41 0-.7-.3-.3-.29-.3-.7V7q0-.41.3-.7Q.58 6 1 6h6.5V2.55q0-.44.3-.75.3-.3.75-.3h12.9q.44 0 .75.3.3.3.3.75V10.85l1.24.72h.01q.1.07.18.18.07.12.07.25zm-6-8.25v3h3v-3zm0 4.5v3h3v-3zm0 4.5v1.83l3.05-1.83zm-5.25-9v3h3.75v-3zm0 4.5v3h3.75v-3zm0 4.5v2.03l2.41 1.5 1.34-.8v-2.73zM9 3.75V6h2l.13.01.12.04v-2.3zM5.98 15.98q.9 0 1.6-.3.7-.32 1.19-.86.48-.55.73-1.28.25-.74.25-1.61 0-.83-.25-1.55-.24-.71-.71-1.24t-1.15-.83q-.68-.3-1.55-.3-.92 0-1.64.3-.71.3-1.2.85-.5.54-.75 1.3-.25.74-.25 1.63 0 .85.26 1.56.26.72.74 1.23.48.52 1.17.81.69.3 1.56.3zM7.5 21h12.39L12 16.08V17q0 .41-.3.7-.29.3-.7.3H7.5zm15-.13v-7.24l-5.9 3.54Z",
    color: "#3B9DF5",
  },
};

const APP_NAMES: Record<string, string> = {
  whatsapp: "WhatsApp",
  telegram: "Telegram",
  discord: "Discord",
  outlook: "Outlook",
};

const NOTIF_ALERT_MS = 4_000;
const NOTIF_MAX = 50;

function AppIcon({ app }: { app: string }) {
  const meta = APP_ICONS[app];
  if (!meta) return <Bell />;
  return (
    <svg viewBox="0 0 24 24" fill={meta.color} aria-hidden="true">
      <path d={meta.d} />
    </svg>
  );
}

/** "baru", "5m", "2h", atau tanggal kalau lebih dari sehari. */
function agoText(at: number): string {
  const secs = Math.max(0, (Date.now() - at) / 1000);
  if (secs < 60) return t("now");
  if (secs < 3600) return `${Math.floor(secs / 60)}m`;
  if (secs < 86_400) return `${Math.floor(secs / 3600)}h`;
  return new Date(at).toLocaleDateString(dateLocale(), {
    day: "numeric",
    month: "short",
  });
}
const HIT_ICONS = {
  task: SquareCheck,
  note: FileText,
  file: ImageIcon,
  project: ListTodo,
} as const;
const HIT_FILTERS = [
  ["all", t("All")],
  ["task", "Task"],
  ["note", t("Pages")],
  ["file", "File"],
] as const;
const CAPTURE_TYPES = [
  ["task", "Task", SquareCheck, t("to Tasks")],
  ["note", "Note", FileText, t("to Notes")],
  ["reminder", t("Reminder"), Bell, t("stays here")],
] as const;
type Captured = {
  id: number;
  kind: "task" | "note" | "reminder";
  text: string;
  noteId?: number;
};

/** "in 12 min", "in 3 h", atau jam kalau lebih dari sehari. */
function untilText(at: number, now: number): string {
  const minutes = Math.round((at - now) / 60_000);
  if (minutes <= 0) return t("due now");
  if (minutes < 60) return t("in {0} min", minutes);
  if (minutes < 24 * 60) return t("in {0} h", Math.round(minutes / 60));
  return new Date(at).toLocaleDateString(dateLocale(), {
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Garis tipis di tepi atas saat notch disembunyikan otomatis. */
export const TUCKED_NOTCH = { width: 148, height: 6 } as const;
const ISLAND_GAP = 8;
const TUCK_DELAY_MS = 2500;
const DODGE_MARGIN = 12;
const TOP_EDGE_PX = 3;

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

const WEATHER_ICONS = {
  clear: Sun,
  night: Moon,
  partly: CloudSun,
  cloud: Cloud,
  fog: CloudFog,
  drizzle: CloudDrizzle,
  rain: CloudRain,
  snow: CloudSnow,
  storm: CloudLightning,
} as const;
const WEATHER_REFRESH_MS = 15 * 60_000;
const HUD_MS = 1_800;
const HUD_WIDTH = 250;
const IDLE_WEATHER_WIDTH = 204;

type LevelHud = {
  kind: "volume" | "brightness";
  value: number;
  muted: boolean;
};

const PILL_TASK_MS = 5_000;
const PILL_CLOCK_MS = 30_000;

function clock(): string {
  return new Date().toLocaleTimeString(dateLocale(), {
    hour: "2-digit",
    minute: "2-digit",
  });
}

function longDate(): string {
  return new Date().toLocaleDateString(dateLocale(), {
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
  const createTask = useCreateTask({ successToast: false });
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
  const [reminders, setReminders] = useState<Reminder[]>([]);
  const [reminderText, setReminderText] = useState("");
  const [hitFilter, setHitFilter] = useState<string>("all");
  const [captured, setCaptured] = useState<Captured[]>([]);
  const [agendaDay, setAgendaDay] = useState<number | null>(null);
  const notes = useNotes();
  // Notifikasi Windows yang dimirror Rust: banner singkat di pil, daftar di
  // tab Messages.
  const [notifs, setNotifs] = useState<NotifItem[]>([]);
  const [notifAlert, setNotifAlert] = useState<NotifItem | null>(null);
  const [notifAccess, setNotifAccess] = useState<string | null>(null);
  const [notifFilter, setNotifFilter] = useState("all");

  // Cuaca: diambil saat kota diatur, lalu disegarkan tiap 15 menit.
  const [weather, setWeather] = useState<Weather | null>(null);
  const [weatherState, setWeatherState] = useState<
    "off" | "loading" | "ok" | "missing" | "error"
  >("off");
  const [cityDraft, setCityDraft] = useState("");
  const [cityEdit, setCityEdit] = useState(false);
  const [weatherTry, setWeatherTry] = useState(0);
  const city = settings.weatherCity;
  // Kota dihapus di Settings: kolom isian di sini ikut kosong.
  useEffect(() => {
    setCityDraft(city);
  }, [city]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: weatherTry memicu ambil ulang untuk kota yang sama
  useEffect(() => {
    if (!city) {
      setWeather(null);
      setWeatherState("off");
      return;
    }
    let cancelled = false;
    setWeather(null);
    setWeatherState("loading");
    const load = () =>
      fetchWeather(city)
        .then((value) => {
          if (cancelled) return;
          setWeather(value);
          setWeatherState(value ? "ok" : "missing");
        })
        .catch(() => {
          // Gagal segarkan: data terakhir tetap ditampilkan.
          if (!cancelled)
            setWeatherState((state) => (state === "ok" ? "ok" : "error"));
        });
    void load();
    const timer = window.setInterval(load, WEATHER_REFRESH_MS);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [city, weatherTry]);

  // Volume atau kecerahan berubah: tampilkan animasinya sebentar di Notch.
  const [hud, setHud] = useState<LevelHud | null>(null);
  useEffect(() => {
    let timer = 0;
    const stop = listen<LevelHud>("vestra:system-level", (event) => {
      const { kind, value, muted } = event.payload;
      if (kind !== "volume" && kind !== "brightness") return;
      setHud({ kind, value: levelPercent(value), muted: Boolean(muted) });
      setTucked(false);
      setDodged(false);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setHud(null), HUD_MS);
    });
    return () => {
      window.clearTimeout(timer);
      void stop.then((off) => off()).catch(() => undefined);
    };
  }, []);

  // Mirror notifikasi toast Windows. `fresh` = baru datang → banner sesaat;
  // seed saat startup masuk daftar tanpa menambah unread.
  useEffect(() => {
    let alertTimer = 0;
    const offs = [
      listen<Omit<NotifItem, "read">>("vestra:notif", (event) => {
        const item: NotifItem = {
          ...event.payload,
          read: !event.payload.fresh,
        };
        setNotifs((list) =>
          [item, ...list.filter((n) => n.id !== item.id)].slice(0, NOTIF_MAX),
        );
        if (item.fresh) {
          setTucked(false);
          setDodged(false);
          setNotifAlert(item);
          window.clearTimeout(alertTimer);
          alertTimer = window.setTimeout(
            () => setNotifAlert(null),
            NOTIF_ALERT_MS,
          );
        }
      }),
      listen<{ id: number }>("vestra:notif-removed", (event) => {
        setNotifs((list) => list.filter((n) => n.id !== event.payload.id));
        setNotifAlert((item) => (item?.id === event.payload.id ? null : item));
      }),
      listen<string>("vestra:notif-access", (event) =>
        setNotifAccess(event.payload),
      ),
    ];
    // Event akses bisa tiba sebelum listener React pasang; tanya sekali,
    // dan ambil snapshot notifikasi yang terlewat sebelum listener siap.
    invoke<string>("notification_access")
      .then(setNotifAccess)
      .catch(() => undefined);
    invoke<Omit<NotifItem, "read">[]>("snapshot_notifications")
      .then((items) =>
        setNotifs((list) => {
          const seen = new Set(list.map((n) => n.id));
          const missed = items
            .filter((item) => !seen.has(item.id))
            .map((item) => ({ ...item, read: true }));
          return [...list, ...missed].slice(0, NOTIF_MAX);
        }),
      )
      .catch(() => undefined);
    return () => {
      window.clearTimeout(alertTimer);
      for (const off of offs)
        void off.then((stop) => stop()).catch(() => undefined);
    };
  }, []);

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
      // Bahasa dibaca sekali saat muat, jadi jendela Notch ikut dimuat ulang.
      if (event.key === LANG_KEY) window.location.reload();
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  // Jendela utama punya cache sendiri, jadi task di sini disegarkan berkala.
  const refetchTasks = tasks.refetch;
  const refetchNotes = notes.refetch;
  useEffect(() => {
    const timer = window.setInterval(() => void refetchTasks(), 30_000);
    return () => window.clearInterval(timer);
  }, [refetchTasks]);

  const wasExpanded = useRef(false);
  const reminderAlert = useRef(false);
  useEffect(() => {
    if (expanded && !wasExpanded.current) {
      setPage(
        // Pengingat jatuh tempo didahulukan dari pemberitahuan waktu habis.
        reminderAlert.current
          ? 7
          : useFocusStore.getState().ended
            ? 2
            : settings.defaultTab,
      );
      void refetchTasks();
      void refetchNotes();
    }
    wasExpanded.current = expanded;
  }, [expanded, settings.defaultTab, refetchTasks, refetchNotes]);

  const [, setFocusBeat] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => {
      focus.tick();
      setFocusBeat((value) => value + 1);
    }, 1_000);
    return () => window.clearInterval(timer);
  }, [focus.tick]);

  // Komputer dikunci: timer fokus dijeda, lalu lanjut saat dibuka lagi.
  useEffect(() => {
    const timer = window.setInterval(() => {
      sessionLocked()
        .then((locked) => useFocusStore.getState().setLocked(locked))
        .catch(() => undefined);
    }, 2_000);
    return () => window.clearInterval(timer);
  }, []);

  // Waktu habis: panel terbuka di tab Focus dengan pemberitahuannya.
  const focusEnded = focus.ended;
  useEffect(() => {
    if (!focusEnded) return;
    setTucked(false);
    setDodged(false);
    setExpanded(true);
    // Pengingat yang sedang tampil tidak digeser; lihat efek di bawah.
    if (!reminderAlert.current) setPage(2);
  }, [focusEnded]);

  /** Resize hanya saat mode ukuran berubah, bukan setiap posisi media bergerak. */
  const hasLyrics = Boolean(activeMedia && lyrics.length > 0);
  const buckets = useMemo(() => bucketTasks(tasks.data ?? []), [tasks.data]);
  const unreadNotifs = notifs.reduce(
    (count, item) => count + (item.read ? 0 : 1),
    0,
  );
  const latestUnread = notifs.find((item) => !item.read);
  const notifApps = [...new Set(notifs.map((item) => item.app))];
  const notifChips: [string, string][] = [
    ["all", t("All")],
    ...notifApps.map((app): [string, string] => [
      app,
      APP_NAMES[app] ?? t("Other"),
    ]),
  ];
  const shownNotifs =
    notifFilter === "all"
      ? notifs
      : notifs.filter((item) => item.app === notifFilter);
  const freshNotifs = shownNotifs.filter((item) => !item.read);
  const readNotifs = shownNotifs.filter((item) => item.read);
  // Banner notifikasi menang atas isi pil; HUD volume/kecerahan tetap didahulukan.
  const bannerOn = Boolean(notifAlert) && !hud;
  const pillInput = {
    settings,
    overdue: buckets.overdue.length,
    dueToday: buckets.today.length,
    focusRunning: focus.running,
    focusPhase: focus.phase,
    focusTimer: formatTimer(focusRemaining(focus)),
    unreadNotifs,
    lyric: hasLyrics
      ? (lyrics[activeLyricIndex(lyricPosition, lyrics)]?.text ?? null)
      : null,
    time,
  };
  const livePill = pillState(pillInput);
  // Info task tidak menetap di pil: tampil 5 detik, lalu 30 detik giliran
  // timer fokus, lirik, atau jam, berulang.
  const rotates = livePill.kind === "agenda" || livePill.kind === "overdue";
  const [clockTurn, setClockTurn] = useState(false);
  useEffect(() => {
    if (!rotates) {
      setClockTurn(false);
      return;
    }
    const timer = window.setTimeout(
      () => setClockTurn((value) => !value),
      clockTurn ? PILL_CLOCK_MS : PILL_TASK_MS,
    );
    return () => window.clearTimeout(timer);
  }, [rotates, clockTurn]);
  // Pengingat yang jatuh tempo menang atas isi pil lain sampai ditandai
  // selesai atau ditunda.
  const dueReminder = reminders.find((reminder) => isDue(reminder, Date.now()));
  const pill: PillState = dueReminder
    ? { kind: "agenda", text: dueReminder.text }
    : rotates && clockTurn
      ? pillState({ ...pillInput, overdue: 0, dueToday: 0 })
      : livePill;
  const pillWidth = bannerOn
    ? NOTIF_NOTCH.width
    : hud
      ? HUD_WIDTH
      : pill.kind === "idle" && weather
        ? IDLE_WEATHER_WIDTH
        : (PILL_WIDTH[pill.kind] ?? COLLAPSED_NOTCH.width);
  // Pulau melayang butuh jarak dari tepi atas layar.
  const gap = settings.style === "bar" ? 0 : ISLAND_GAP;
  const zoom = settings.size;

  // Auto-hide: saat idle dan tidak disentuh, notch menyusut jadi garis tipis.
  const [hovered, setHovered] = useState(false);
  const [tucked, setTucked] = useState(false);
  // Mode dodge: pil menyingkir selama kursor berada di areanya.
  const [dodged, setDodged] = useState(false);
  // Pengingat yang baru jatuh tempo membuka panel dan menahannya terbuka
  // sampai ditandai selesai, ditunda, atau ditutup.
  const [alertId, setAlertId] = useState<number | null>(null);
  const alerted = useRef<Set<number>>(new Set());
  // Pengingat yang peringatannya sudah ditutup lewat tombol tutup panel.
  const dismissed = useRef<Set<number>>(new Set());
  const alertRef = useRef(false);
  // Pemberitahuan waktu fokus habis juga menahan panel sampai ditanggapi.
  alertRef.current = alertId !== null || focus.ended !== null;
  reminderAlert.current = alertId !== null;
  // Setelah pengingat ditangani, pemberitahuan waktu habis yang tertunda tampil.
  const reminderShown = alertId !== null;
  useEffect(() => {
    if (!reminderShown && useFocusStore.getState().ended) setPage(2);
  }, [reminderShown]);
  useEffect(() => {
    const check = () => {
      const now = Date.now();
      for (const id of alerted.current) {
        const item = reminders.find((reminder) => reminder.id === id);
        if (!item || !isDue(item, now)) {
          alerted.current.delete(id);
          dismissed.current.delete(id);
        }
      }
      const fresh = reminders.find(
        (reminder) => isDue(reminder, now) && !alerted.current.has(reminder.id),
      );
      if (fresh) {
        alerted.current.add(fresh.id);
        setAlertId(fresh.id);
        setTucked(false);
        setDodged(false);
        setExpanded(true);
        setPage(7);
      }
      // Selama masih ada pengingat jatuh tempo yang belum ditangani, panel
      // tetap ditahan terbuka untuk pengingat itu.
      setAlertId((current) => {
        const due = (id: number) =>
          reminders.some(
            (reminder) => reminder.id === id && isDue(reminder, now),
          );
        if (current === null || due(current)) return current;
        return (
          [...alerted.current].find(
            (id) => due(id) && !dismissed.current.has(id),
          ) ?? null
        );
      });
    };
    check();
    const timer = window.setInterval(check, 5_000);
    return () => window.clearInterval(timer);
  }, [reminders]);
  useEffect(() => {
    if (!dodged) return;
    const started = Date.now();
    const timer = window.setInterval(() => {
      cursorPosition()
        .then((cursor) => {
          const scale = window.devicePixelRatio || 1;
          const x = cursor.x / scale - (window.screenX + window.innerWidth / 2);
          const y = cursor.y / scale - window.screenY;
          const inside =
            Math.abs(x) <= (pillWidth * zoom) / 2 + DODGE_MARGIN &&
            y <= (COLLAPSED_NOTCH.height + gap) * zoom + DODGE_MARGIN;
          if (!inside) setDodged(false);
        })
        .catch(() => {
          // Posisi kursor tidak tersedia: muncul lagi setelah jeda singkat.
          if (Date.now() - started > 1500) setDodged(false);
        });
    }, 150);
    return () => window.clearInterval(timer);
  }, [dodged, pillWidth, gap, zoom]);
  // Elemen yang dihapus tepat di bawah kursor (mis. tombol Done) bisa menelan
  // mouseleave, jadi panel terbuka juga memeriksa posisi kursor sebenarnya.
  useEffect(() => {
    if (!expanded) return;
    const timer = window.setInterval(() => {
      cursorPosition()
        .then((cursor) => {
          const scale = window.devicePixelRatio || 1;
          const x = cursor.x / scale - window.screenX;
          const y = cursor.y / scale - window.screenY;
          const outside =
            x < -DODGE_MARGIN ||
            x > window.innerWidth + DODGE_MARGIN ||
            y > window.innerHeight + DODGE_MARGIN;
          if (outside && !alertRef.current) {
            setHovered(false);
            setExpanded(false);
          }
        })
        .catch(() => undefined);
    }, 400);
    return () => window.clearInterval(timer);
  }, [expanded]);
  useEffect(() => {
    if (settings.behavior !== "dodge") setDodged(false);
  }, [settings.behavior]);
  const canTuck =
    settings.behavior === "hide" &&
    livePill.kind === "idle" &&
    !expanded &&
    !hovered &&
    !hud &&
    !reminders.some((reminder) => isDue(reminder, Date.now()));
  useEffect(() => {
    if (!canTuck) {
      setTucked(false);
      return;
    }
    const timer = window.setTimeout(() => setTucked(true), TUCK_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [canTuck]);
  // Elemen yang dihapus tepat di bawah kursor (mis. tombol Done) tidak memicu
  // mouseleave pada shell, jadi keluarnya kursor dari jendela dipantau juga.
  useEffect(() => {
    const onLeave = () => {
      setHovered(false);
      if (!alertRef.current) setExpanded(false);
    };
    document.documentElement.addEventListener("mouseleave", onLeave);
    return () =>
      document.documentElement.removeEventListener("mouseleave", onLeave);
  }, []);
  // Setelah pil muncul kembali, kursor yang tetap diam di atasnya membuka panel.
  useEffect(() => {
    if (!hovered || tucked || expanded || settings.behavior !== "hide") return;
    const timer = window.setTimeout(() => setExpanded(true), 350);
    return () => window.clearTimeout(timer);
  }, [hovered, tucked, expanded, settings.behavior]);
  useEffect(() => {
    const size = expanded
      ? { width: EXPANDED_NOTCH.width, height: EXPANDED_NOTCH.height + gap }
      : dodged
        ? { width: TUCKED_NOTCH.width, height: TOP_EDGE_PX }
        : tucked
          ? TUCKED_NOTCH
          : {
              width: pillWidth,
              height:
                (bannerOn ? NOTIF_NOTCH.height : COLLAPSED_NOTCH.height) + gap,
            };
    // Garis tipis saat menyingkir/tersembunyi tetap setipis aslinya.
    const thin = dodged || tucked;
    void invoke("resize_notch", {
      width: Math.round(size.width * zoom),
      height: thin && !expanded ? size.height : Math.round(size.height * zoom),
    }).catch(() => undefined);
  }, [expanded, pillWidth, gap, tucked, dodged, zoom, bannerOn]);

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
        if (!cancelled) setHits(result.slice(0, 12));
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
    // Jendela utama dibuat ulang kalau sudah ditutup atau belum pernah
    // dibuka (Vestra dijalankan Windows saat login).
    localStorage.setItem(
      "vestra.pending-route",
      JSON.stringify({ route, at: Date.now() }),
    );
    await invoke("show_main_window").catch(() => undefined);
    await emit("vestra:navigate", route);
    setExpanded(false);
  };

  const openNotif = (item: NotifItem) => {
    setNotifs((list) =>
      list.map((n) => (n.id === item.id ? { ...n, read: true } : n)),
    );
    setNotifAlert((a) => (a?.id === item.id ? null : a));
    if (item.app_id) {
      void invoke("open_notification_app", { appId: item.app_id }).catch(
        () => undefined,
      );
    }
  };

  const dismissNotif = (id: number) => {
    setNotifs((list) => list.filter((n) => n.id !== id));
    setNotifAlert((a) => (a?.id === id ? null : a));
    void invoke("dismiss_notification", { id }).catch(() => undefined);
  };

  const clearNotifs = () => {
    for (const n of notifs)
      void invoke("dismiss_notification", { id: n.id }).catch(() => undefined);
    setNotifs([]);
  };

  // Banner cuma untuk pil kolaps; panel terbuka menutupnya.
  useEffect(() => {
    if (expanded) setNotifAlert(null);
  }, [expanded]);

  // Tab Messages dibuka: semua notifikasi dianggap sudah dilihat.
  useEffect(() => {
    if (!expanded || page !== 5) return;
    setNotifs((list) =>
      list.some((n) => !n.read)
        ? list.map((n) => ({ ...n, read: true }))
        : list,
    );
  }, [expanded, page]);

  // Home dan Inbox juga menulis daftar ini; tanpa event storage Notch
  // menimpa tambahan mereka dengan salinan lamanya.
  useEffect(() => {
    const read = () => {
      try {
        const raw = localStorage.getItem("vestra-notch-reminders") ?? "[]";
        const saved = JSON.parse(raw);
        if (!Array.isArray(saved)) return;
        // Array baru setiap polling memaksa render ulang Notch walau datanya
        // sama; di Windows itu membuat webview kecil ini terlihat tidak responsif.
        setReminders((current) =>
          JSON.stringify(current) === JSON.stringify(saved) ? current : saved,
        );
      } catch {
        setReminders((current) => (current.length === 0 ? current : []));
      }
    };
    read();
    const onStorage = (event: StorageEvent) => {
      if (event.key === "vestra-notch-reminders") read();
    };
    window.addEventListener("storage", onStorage);
    // Event storage tidak selalu sampai antar-webview Tauri; polling ringan
    // memastikan pengingat dari Calendar/Home tetap masuk Agenda Notch.
    const timer = window.setInterval(read, 2_000);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.clearInterval(timer);
    };
  }, []);

  const saveReminders = (next: Reminder[]) => {
    // `next` biasanya berasal dari state yang beberapa detik lebih tua. Gabung
    // dengan storage terbaru supaya Done di Notch tidak menghapus pengingat
    // yang baru saja dibuat Calendar/Home sebelum polling berikutnya.
    let fresh: Reminder[] = [];
    try {
      const saved = JSON.parse(
        localStorage.getItem("vestra-notch-reminders") ?? "[]",
      );
      if (Array.isArray(saved)) fresh = saved;
    } catch {
      fresh = [];
    }
    const baseIds = new Set(reminders.map((reminder) => reminder.id));
    const nextIds = new Set(next.map((reminder) => reminder.id));
    const merged = [
      ...next,
      ...fresh.filter(
        (reminder) => !baseIds.has(reminder.id) && !nextIds.has(reminder.id),
      ),
    ];
    setReminders(merged);
    localStorage.setItem("vestra-notch-reminders", JSON.stringify(merged));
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
    focus.startTask({ id: task.id, title: task.title });
    setPage(2);
  };

  const submitCapture = async () => {
    const text = captureText.trim();
    if (!text || createTask.isPending || createNote.isPending) return;
    let noteId: number | undefined;
    try {
      if (capture === "task") {
        await createTask.mutateAsync({
          title: text.slice(0, 120),
          description: text.length > 120 ? text : "",
          priority: "medium",
          projectId: null,
          sprintId: null,
        });
        setCaptureInfo(t("Task added to Tasks."));
      } else if (capture === "note") {
        const note = await createNote.mutateAsync({
          title: text.split("\n")[0].slice(0, 60),
          folder: "Work",
          tags: "",
          body: text,
        });
        noteId = note.id;
        setCaptureInfo(t("Note saved in the Work folder."));
      } else {
        saveReminders([
          ...reminders,
          { id: Date.now(), ...parseReminder(text, Date.now()) },
        ]);
        setCaptureInfo(t("Reminder added."));
      }
      setCaptured((list) =>
        [{ id: Date.now(), kind: capture, text, noteId }, ...list].slice(0, 3),
      );
      setCaptureText("");
      notifyMain();
    } catch (error) {
      setCaptureInfo(
        error instanceof Error ? error.message : t("Could not save."),
      );
    }
  };

  const taskFromTerm = async () => {
    const title = term.trim();
    if (!title || createTask.isPending) return;
    try {
      await createTask.mutateAsync({
        title: title.slice(0, 120),
        description: "",
        priority: "medium",
        projectId: null,
        sprintId: null,
      });
      setTerm("");
      notifyMain();
    } catch (error) {
      toast.error(
        error instanceof Error
          ? error.message
          : t("The task could not be saved."),
      );
    }
  };

  /** `at` diisi tombol cepat; tanpa itu jam dibaca dari teks ("14:30 …"). */
  const addReminder = (at?: number) => {
    const text = reminderText.trim();
    if (!text) return;
    // Tombol cepat sudah menentukan waktunya; teks disimpan apa adanya.
    saveReminders([
      ...reminders,
      at
        ? { id: Date.now(), text, at }
        : { id: Date.now(), ...parseReminder(text, Date.now()) },
    ]);
    setReminderText("");
  };
  const tomorrowNine = () => {
    const date = new Date();
    date.setDate(date.getDate() + 1);
    date.setHours(9, 0, 0, 0);
    return date.getTime();
  };

  const accent = useMemo(() => {
    const name = media?.title ?? "Vestra";
    let hash = 0;
    for (const char of name) hash = (hash * 31 + char.charCodeAt(0)) % 360;
    return `linear-gradient(140deg, hsl(${hash} 62% 52%), hsl(${(hash + 48) % 360} 58% 38%))`;
  }, [media?.title]);
  const lyricIndex = activeLyricIndex(lyricPosition, lyrics);
  const activeLyric = lyrics[lyricIndex]?.text;
  const focusSeconds = focusDisplay(focus);
  const focusShown = focus.running ? focusRemaining(focus) : focusSeconds;
  const focusFull =
    focus.phase === "focus" ? focus.focusSeconds : focus.breakSeconds;
  const focusPct = Math.min(
    100,
    Math.max(0, (1 - focusShown / Math.max(1, focusFull)) * 100),
  );
  const weekStart = dayStart();
  const week = Array.from({ length: 7 }, (_, index) => {
    const date = new Date(weekStart * 1000);
    date.setDate(date.getDate() + index);
    const start = dayStart(date);
    const dayTasks = [...buckets.today, ...buckets.upcoming].filter(
      (task) => dayStart(new Date((task.dueDate ?? 0) * 1000)) === start,
    );
    const dayReminders = reminders.filter(
      (reminder) =>
        reminder.at !== undefined && dayStart(new Date(reminder.at)) === start,
    );
    return { start, date, tasks: dayTasks, reminders: dayReminders };
  });
  const pickedDay = week.find((day) => day.start === agendaDay);
  const agendaDays = pickedDay ? [pickedDay] : week;
  const agenda = [
    ...agendaDays
      .flatMap((day) => day.tasks)
      .map((task) => ({
        kind: "task" as const,
        task,
        at: (task.dueDate ?? 0) * 1000,
      })),
    ...agendaDays
      .flatMap((day) => day.reminders)
      .map((reminder) => ({
        kind: "reminder" as const,
        reminder,
        at: reminder.at ?? 0,
      })),
  ]
    .sort((a, b) => a.at - b.at)
    .slice(0, 4);
  const doneToday = (tasks.data ?? []).filter(
    (task) => task.status === "done" && (task.completedAt ?? 0) >= weekStart,
  ).length;
  const recentNotes = [...(notes.data ?? [])]
    .filter((note) => note.deletedAt === null)
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .slice(0, 4);
  const openCount = (tasks.data ?? []).filter(
    (task) => task.status !== "done" && task.status !== "cancelled",
  ).length;
  const nextTask = [...buckets.overdue, ...buckets.today].find(
    (task) => task.id !== focus.taskId,
  );
  const shownHits = hits
    .filter((hit) => hitFilter === "all" || hit.entityType === hitFilter)
    .slice(0, 5);
  const daysLate = (task: Task) =>
    Math.max(1, Math.round((dayStart() - (task.dueDate ?? 0)) / DAY_SECS));
  const subtitle = [
    t("{0} overdue · {1} today", buckets.overdue.length, buckets.today.length),
    t("save without opening Vestra"),
    focus.phase === "focus" ? t("session {0}", focus.rounds + 1) : t("break"),
    media ? media.artist || "media" : t("no media"),
    longDate(),
    unreadNotifs > 0 ? t("{0} unread", unreadNotifs) : t("no new messages"),
    t("local workspace"),
    t("{0} active", reminders.length),
    system?.charging ? t("charging") : t("device status"),
  ][page];
  const HeadIcon = TAB_ICONS[page] ?? Sun;

  const notifRow = (item: NotifItem) => (
    <div className="np-row nmsg" key={item.id}>
      <button
        type="button"
        className="grow nmsg-main"
        title={t("Open {0}", item.app_name)}
        onClick={() => openNotif(item)}
      >
        <span className="napp">
          <AppIcon app={item.app} />
        </span>
        <span className="nmsg-txt trunc">
          <b className="trunc">
            {item.title}
            {!item.read ? <i className="ndot" /> : null}
          </b>
          <small className="trunc">{item.body || item.app_name}</small>
        </span>
        <small className="nmsg-t">{agoText(item.at)}</small>
      </button>
      <button
        type="button"
        className="np-ic"
        aria-label={t("Dismiss {0}", item.app_name)}
        onClick={() => dismissNotif(item.id)}
      >
        <X />
      </button>
    </div>
  );

  const taskRow = (task: Task, late: boolean) => (
    <div className={cn("np-row", late && "r")} key={task.id}>
      <button
        type="button"
        className="cb"
        aria-label={t("Mark done: {0}", task.title)}
        disabled={task.status === "blocked"}
        onClick={() => completeTask(task)}
      />
      <button
        type="button"
        className="grow trunc np-title"
        onClick={() => void openInApp("/today")}
      >
        {task.title}
      </button>
      {late ? (
        <span className="sm2" style={{ color: "var(--red)" }}>
          {days(daysLate(task))}
        </span>
      ) : task.priority === "high" ? (
        <span className="chip a" style={{ height: 18 }}>
          high
        </span>
      ) : null}
      <button
        type="button"
        className="np-ic"
        aria-label={t("Start focus: {0}", task.title)}
        onClick={() => focusOn(task)}
      >
        <Play />
      </button>
    </div>
  );

  const look = weather ? weatherLook(weather.code, weather.is_day) : null;
  const WeatherIcon = look ? WEATHER_ICONS[look.icon] : null;
  const saveCity = () => {
    const next = { ...settings, weatherCity: cityDraft.trim() };
    setCityEdit(false);
    // Kota yang sama disimpan lagi (mis. setelah gagal): coba ambil ulang.
    setWeatherTry((value) => value + 1);
    setSettings(next);
    try {
      saveNotchSettings(next);
    } catch {
      // Berlaku sampai Notch dimuat ulang.
    }
  };
  const weatherView =
    weather && look && WeatherIcon && !cityEdit ? (
      <div className="np-wx-card" data-wx={look.icon}>
        <div className="np-wx">
          <span className="np-wx-ic">
            <WeatherIcon />
          </span>
          <b>{Math.round(weather.temperature)}°</b>
          <div className="grow">
            <span className="trunc">
              {look.label} · {weather.city}
            </span>
            <small className="trunc">
              {t("Feels {0}°", Math.round(weather.feels_like))}
              {weather.high !== null && weather.low !== null
                ? ` · ${t("H {0}° L {1}°", Math.round(weather.high), Math.round(weather.low))}`
                : ""}
              {weather.rain_chance !== null
                ? ` · ${t("Rain {0}%", Math.round(weather.rain_chance))}`
                : ""}
              {` · ${t("Humidity {0}%", Math.round(weather.humidity))}`}
            </small>
          </div>
          <button
            type="button"
            className="np-wx-edit"
            title={t("Change city")}
            aria-label={t("Change city")}
            onClick={() => {
              setCityDraft(city);
              setCityEdit(true);
            }}
          >
            <Pencil />
          </button>
        </div>
        {weather.hours.length > 0 ? (
          <div className="np-wx-hours">
            {weather.hours.map((hour) => {
              const hourLook = weatherLook(hour.code, hour.is_day);
              const HourIcon = WEATHER_ICONS[hourLook.icon];
              return (
                <div key={hour.hour} title={hourLook.label}>
                  <span>{String(hour.hour).padStart(2, "0")}:00</span>
                  <HourIcon />
                  <b>{Math.round(hour.temperature)}°</b>
                  <small>
                    {hour.rain_chance !== null
                      ? `${Math.round(hour.rain_chance)}%`
                      : "–"}
                  </small>
                </div>
              );
            })}
          </div>
        ) : null}
      </div>
    ) : weatherState === "loading" && !cityEdit ? (
      <div className="np-wx sm2">{t("Loading weather…")}</div>
    ) : (
      <div className="np-wx-card">
        <form
          className="np-wx np-wx-set"
          onSubmit={(event) => {
            event.preventDefault();
            saveCity();
          }}
        >
          <CloudSun />
          <input
            aria-label={t("Weather city")}
            placeholder={t("Your city for weather, e.g. Jakarta")}
            maxLength={60}
            value={cityDraft}
            onChange={(event) => setCityDraft(event.target.value)}
          />
          <button type="submit" disabled={!cityDraft.trim()}>
            {t("Save")}
          </button>
          {cityEdit ? (
            <button type="button" onClick={() => setCityEdit(false)}>
              {t("Cancel")}
            </button>
          ) : null}
        </form>
        {!cityEdit &&
        (weatherState === "missing" || weatherState === "error") ? (
          <p className="np-wx-err" role="alert">
            {weatherState === "missing"
              ? t(
                  '"{0}" was not found. Try the nearest city, e.g. Jakarta.',
                  city,
                )
              : t(
                  "Could not load the weather. Check the internet connection, then press Save again.",
                )}
          </p>
        ) : null}
      </div>
    );
  const HudIcon = !hud
    ? null
    : hud.kind === "brightness"
      ? hud.value < 40
        ? SunDim
        : Sun
      : hud.muted || hud.value === 0
        ? VolumeX
        : hud.value < 50
          ? Volume1
          : Volume2;
  const hudView =
    hud && HudIcon ? (
      <span className="np-level" data-level={hud.kind}>
        {/* key: ikon berdenyut ulang setiap nilainya berubah. */}
        <span className="np-level-ic" key={`${hud.value}-${hud.muted}`}>
          <HudIcon />
        </span>
        <small>{hud.kind === "volume" ? t("Volume") : t("Brightness")}</small>
        <span className="np-level-bar">
          <i style={{ width: `${hud.muted ? 0 : hud.value}%` }} />
        </span>
        <b>{hud.muted ? t("Muted") : `${hud.value}%`}</b>
      </span>
    ) : null;

  return (
    // Hover adalah interaksi utama notch; seluruh kontrol di dalamnya sudah
    // button/input sungguhan dengan gaya fokus sendiri.
    // biome-ignore lint/a11y/noStaticElementInteractions: overlay pointer-driven
    <div
      className={cn(
        "notch-shell",
        `notch-shell--${settings.style}`,
        expanded && "notch-shell--open",
        (tucked || dodged) && "notch-shell--tucked",
      )}
      style={{ zoom }}
      onMouseEnter={(event) => {
        setHovered(true);
        if (settings.behavior === "dodge") {
          // Kursor di tepi paling atas layar membuka panel; dari arah lain pil
          // menyingkir supaya klik sampai ke aplikasi di bawahnya.
          if (event.clientY <= TOP_EDGE_PX) {
            setDodged(false);
            setExpanded(true);
          } else if (!expanded) {
            setDodged(true);
          }
          return;
        }
        // Dari keadaan tersembunyi, sentuhan pertama hanya memunculkan pil.
        if (tucked) setTucked(false);
        else setExpanded(true);
      }}
      onMouseMove={(event) => {
        // Garis tipis saat menyingkir lebih tinggi dari tepi pemicu, jadi
        // kursor yang naik dari bawah baru membuka panel di tepi layar.
        if (dodged && event.clientY <= TOP_EDGE_PX) {
          setDodged(false);
          setExpanded(true);
        }
      }}
      onMouseLeave={() => {
        setHovered(false);
        if (!alertRef.current) setExpanded(false);
      }}
    >
      {tucked || dodged ? (
        <button
          type="button"
          className="notch-handle"
          aria-label={t("Show notch")}
          onClick={() => {
            setTucked(false);
            setDodged(false);
          }}
        />
      ) : null}
      {expanded ? (
        <div className="np" data-page={page}>
          <div className="np-head">
            <HeadIcon />
            <span>{t(NOTCH_TABS[page])}</span>
            <small className="trunc">{subtitle}</small>
            <span className="sp row" style={{ gap: 8 }}>
              <small>{time}</small>
              <button
                type="button"
                className="np-ic"
                aria-label={t("Close notch")}
                onClick={() => {
                  for (const id of alerted.current) dismissed.current.add(id);
                  // Waktu habis yang tertunda di balik pengingat belum sempat
                  // terlihat, jadi tetap tampil saat panel dibuka lagi.
                  if (!reminderAlert.current) focus.dismissEnded();
                  setAlertId(null);
                  setExpanded(false);
                }}
              >
                <ChevronUp />
              </button>
            </span>
          </div>

          {hud ? <div className="np-hud">{hudView}</div> : null}
          <div className={cn("np-body", page === 0 && "np-scroll")}>
            {page === 0 ? (
              <>
                {weatherView}
                <div className="np-tiles">
                  <div className={cn(buckets.overdue.length > 0 && "r")}>
                    <b>{buckets.overdue.length}</b>
                    <span>{t("Overdue")}</span>
                  </div>
                  <div>
                    <b>{buckets.today.length}</b>
                    <span>{t("Due today")}</span>
                  </div>
                  <div className={cn(doneToday > 0 && "g")}>
                    <b>{doneToday}</b>
                    <span>{t("Done today")}</span>
                  </div>
                </div>
                {buckets.overdue.length + buckets.today.length === 0 ? (
                  <p className="sm2 np-empty">
                    {t("Nothing overdue and nothing due today.")}
                    <br />
                    {t("Tasks with a due date show up here.")}
                  </p>
                ) : null}
                {buckets.overdue.length > 0 ? (
                  <div className="np-k">{t("Overdue")}</div>
                ) : null}
                {buckets.overdue.slice(0, 2).map((task) => taskRow(task, true))}
                {buckets.today.length > 0 ? (
                  <div className="np-k">{t("Today")}</div>
                ) : null}
                {buckets.today
                  .slice(0, buckets.overdue.length > 0 ? 1 : 4)
                  .map((task) => taskRow(task, false))}
                <div className="row sm2 np-foot">
                  <span>
                    {openCount}{" "}
                    {openCount === 1 ? t("open task") : t("open tasks")}
                  </span>
                  <button
                    type="button"
                    className="sp"
                    onClick={() => void openInApp("/today")}
                  >
                    {t("Open Today ↗")}
                  </button>
                </div>
              </>
            ) : null}

            {page === 1 ? (
              <>
                <div className="np-seg">
                  {CAPTURE_TYPES.map(([id, label, Icon, where]) => (
                    <button
                      key={id}
                      type="button"
                      aria-pressed={capture === id}
                      className={cn(capture === id && "on")}
                      onClick={() => setCapture(id)}
                    >
                      <Icon />
                      <span>
                        <b>{label}</b>
                        <small>{where}</small>
                      </span>
                    </button>
                  ))}
                </div>
                <textarea
                  className="np-in np-area"
                  value={captureText}
                  aria-label={t("Quick capture")}
                  placeholder={
                    capture === "task"
                      ? t("What needs to be done?")
                      : capture === "note"
                        ? t("Write the note. The first line becomes its title.")
                        : t("Remind me to… (add 14:30 for a time)")
                  }
                  onChange={(event) => {
                    setCaptureText(event.target.value);
                    setCaptureInfo("");
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.shiftKey) {
                      event.preventDefault();
                      void submitCapture();
                    } else if (event.key === "Tab") {
                      event.preventDefault();
                      const order = CAPTURE_TYPES.map(([id]) => id);
                      setCapture(
                        order[(order.indexOf(capture) + 1) % order.length],
                      );
                    } else if (event.key === "Escape") {
                      setExpanded(false);
                    }
                  }}
                />
                <div className="row" style={{ gap: 6 }}>
                  <span className="sm2 grow trunc" role="status">
                    {captureInfo ||
                      (capture === "task"
                        ? t("Saved as a Todo task in Tasks.")
                        : capture === "note"
                          ? t("Saved as a page in Notes, folder Work.")
                          : t("Shown in the Reminders tab of this notch."))}
                  </span>
                  <button
                    type="button"
                    className="bt p"
                    disabled={
                      !captureText.trim() ||
                      createTask.isPending ||
                      createNote.isPending
                    }
                    onClick={() => void submitCapture()}
                  >
                    {t("Save")}
                  </button>
                </div>
                {captured.length > 0 ? (
                  <div className="np-k">{t("Just captured")}</div>
                ) : null}
                {captured.slice(0, 2).map((item) => {
                  const Icon =
                    item.kind === "task"
                      ? SquareCheck
                      : item.kind === "note"
                        ? FileText
                        : Bell;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      className="np-row np-hit"
                      onClick={() =>
                        item.kind === "reminder"
                          ? setPage(7)
                          : void openInApp(
                              item.kind === "task"
                                ? "/tasks"
                                : item.noteId
                                  ? `/notes?note=${item.noteId}`
                                  : "/notes",
                            )
                      }
                    >
                      <Icon />
                      <span className="grow trunc">
                        <b>{item.text.split("\n")[0]}</b>
                      </span>
                      <ArrowUpRight style={{ opacity: 0.4 }} />
                    </button>
                  );
                })}
                {captured.length < 2 ? (
                  <div className="row sm2 np-foot" style={{ gap: 5 }}>
                    <span className="kbd">Enter</span> {t("save")}
                    <span className="kbd">Tab</span> {t("switch type")}
                    <span className="kbd">Esc</span> {t("close")}
                  </div>
                ) : null}
              </>
            ) : null}

            {page === 2 ? (
              <>
                {focus.ended ? (
                  <div className="np-timeup" role="alert">
                    <Bell />
                    <span className="grow">
                      <b>{t("Time's up")}</b>
                      <span className="sm2">
                        {focus.ended === "focus"
                          ? t("Focus session finished. Take a break?")
                          : t("Break is over. Ready for the next focus?")}
                      </span>
                    </span>
                    <button
                      type="button"
                      className="bt"
                      onClick={focus.dismissEnded}
                    >
                      {t("OK")}
                    </button>
                  </div>
                ) : null}
                <div className="row" style={{ gap: 16, padding: "6px 0" }}>
                  <div
                    className="np-ring"
                    style={{
                      background: `conic-gradient(${focus.phase === "focus" ? "var(--amber)" : "var(--ok)"} 0 ${focusPct}%, oklch(1 0 0 / 10%) 0)`,
                    }}
                  >
                    <div>{formatTimer(focusShown)}</div>
                  </div>
                  <div className="col grow" style={{ gap: 6, minWidth: 0 }}>
                    <span className="np-k">
                      {focus.phase === "focus"
                        ? focus.running
                          ? t("Working on")
                          : t("Ready to focus")
                        : t("Break")}
                    </span>
                    <b className="trunc" style={{ fontSize: 13.5 }}>
                      {focus.taskId !== null && focus.taskTitle
                        ? focus.taskTitle
                        : t("Free session")}
                    </b>
                    {focus.taskId !== null ? (
                      <button
                        type="button"
                        className="sm2 np-link"
                        onClick={() => focus.setTask(null)}
                      >
                        {t("Detach task")}
                      </button>
                    ) : (
                      <span className="sm2">
                        {t("Pick a task from the Today tab.")}
                      </span>
                    )}
                    <div className="row" style={{ gap: 6, marginTop: 4 }}>
                      <button
                        type="button"
                        className="bt p"
                        aria-label={
                          focus.running
                            ? t("Pause focus timer")
                            : t("Start focus timer")
                        }
                        onClick={focus.toggle}
                      >
                        {focus.running ? <Pause /> : <Play />}
                        {focus.running ? t("Pause") : t("Start")}
                      </button>
                      <button
                        type="button"
                        className="bt"
                        aria-label={t("Skip timer phase")}
                        onClick={focus.skip}
                      >
                        <SkipForward />
                      </button>
                      <button
                        type="button"
                        className="bt"
                        aria-label={t("Reset timer")}
                        onClick={focus.reset}
                      >
                        <RotateCcw />
                      </button>
                    </div>
                  </div>
                </div>
                <div className="row" style={{ gap: 6 }}>
                  {[
                    [25, 5],
                    [50, 10],
                    [90, 15],
                  ].map(([work, rest]) => {
                    const on =
                      focus.focusSeconds === work * 60 &&
                      focus.breakSeconds === rest * 60;
                    return (
                      <button
                        key={work}
                        type="button"
                        aria-pressed={on}
                        className={cn("chip sq", on && "pick")}
                        onClick={() => focus.setPreset(work, rest)}
                      >
                        {work} / {rest}
                      </button>
                    );
                  })}
                </div>
                {nextTask ? (
                  <>
                    <div className="np-k" style={{ marginTop: 4 }}>
                      {t("Up next")}
                    </div>
                    <div className="np-row">
                      <span className="grow trunc">
                        <b>{nextTask.title}</b>
                      </span>
                      <button
                        type="button"
                        className="np-ic"
                        aria-label={t("Start focus: {0}", nextTask.title)}
                        onClick={() => focusOn(nextTask)}
                      >
                        <Play />
                      </button>
                    </div>
                  </>
                ) : null}
                <div className="row sm2 np-foot">
                  <span>
                    {focus.rounds} {t("sessions done")}
                  </span>
                  <button
                    type="button"
                    className="sp"
                    onClick={() => void openInApp("/focus")}
                  >
                    {t("Stats ↗")}
                  </button>
                </div>
              </>
            ) : null}

            {page === 3 ? (
              media ? (
                <>
                  <div className="row" style={{ gap: 12 }}>
                    <div className="np-art" style={{ background: accent }}>
                      <Disc3 />
                    </div>
                    <div className="col grow" style={{ gap: 2, minWidth: 0 }}>
                      <b className="trunc" style={{ fontSize: 14 }}>
                        {media.title || t("Untitled")}
                      </b>
                      <span className="sm2 trunc">
                        {media.artist || t("Unknown artist")}
                        {media.album ? ` · ${media.album}` : ""}
                      </span>
                      <div className="row" style={{ gap: 14, marginTop: 8 }}>
                        <button
                          type="button"
                          className="np-ic"
                          aria-label={t("Previous")}
                          onClick={() => control.mutate("previous")}
                        >
                          <SkipBack />
                        </button>
                        <button
                          type="button"
                          className="bt p np-play"
                          aria-label={media.playing ? t("Pause") : t("Play")}
                          onClick={() => control.mutate("toggle")}
                        >
                          {media.playing ? <Pause /> : <Play />}
                        </button>
                        <button
                          type="button"
                          className="np-ic"
                          aria-label={t("Up next")}
                          onClick={() => control.mutate("next")}
                        >
                          <SkipForward />
                        </button>
                      </div>
                    </div>
                  </div>
                  <div className="row sm2">
                    <span>{formatTime(lyricPosition)}</span>
                    <span className="grow np-bar">
                      <i style={{ width: `${progress(media)}%` }} />
                    </span>
                    <span>{formatTime(media.duration)}</span>
                  </div>
                  <div
                    className="col np-lyrics"
                    role="status"
                    aria-label={t("Song lyrics")}
                  >
                    {lyricsLoading && lyrics.length === 0 ? (
                      <span className="sm2">{t("Looking for lyrics…")}</span>
                    ) : lyrics.length === 0 ? (
                      <span className="sm2">
                        {t("No lyrics available for this song.")}
                      </span>
                    ) : (
                      <>
                        <span className="sm2 trunc">
                          {lyrics[lyricIndex - 1]?.text ?? "\u00a0"}
                        </span>
                        <b>{activeLyric}</b>
                        <span className="sm2 trunc">
                          {lyrics[lyricIndex + 1]?.text ?? "\u00a0"}
                        </span>
                      </>
                    )}
                  </div>
                  {system?.has_audio_output ? (
                    <div className="row np-foot">
                      <span className="bt sp" style={{ height: 24 }}>
                        <Headphones />
                        <span className="trunc">
                          {system.audio_device ?? t("Active device")}
                        </span>
                      </span>
                    </div>
                  ) : null}
                </>
              ) : (
                <p className="sm2 np-empty">
                  {t(
                    "Nothing is playing. Play a song in a Windows music app and its controls show up here.",
                  )}
                </p>
              )
            ) : null}

            {page === 4 ? (
              <>
                <div className="np-week">
                  {week.map((day, index) => (
                    <button
                      key={day.start}
                      type="button"
                      aria-pressed={agendaDay === day.start}
                      className={cn(
                        agendaDay === day.start && "on",
                        index === 0 && "now",
                      )}
                      onClick={() =>
                        setAgendaDay(agendaDay === day.start ? null : day.start)
                      }
                    >
                      <small>
                        {day.date.toLocaleDateString(dateLocale(), {
                          weekday: "short",
                        })}
                      </small>
                      <b>{day.date.getDate()}</b>
                      <i
                        className={cn(
                          day.tasks.length + day.reminders.length > 0 && "has",
                        )}
                      >
                        {day.tasks.length + day.reminders.length > 0
                          ? day.tasks.length + day.reminders.length
                          : ""}
                      </i>
                    </button>
                  ))}
                </div>
                {agenda.length === 0 ? (
                  <p className="sm2 np-empty">
                    {pickedDay
                      ? t("Nothing due on this day.")
                      : t("Nothing due in the next 7 days.")}
                    <br />
                    {t("Add a task due date or reminder in Calendar.")}
                  </p>
                ) : null}
                {agenda.map((item, index) =>
                  item.kind === "task" ? (
                    <div
                      className={cn("np-row", index === 0 && "next")}
                      key={`task-${item.task.id}`}
                    >
                      <span className="sm2" style={{ width: 52, flex: "none" }}>
                        {formatDay(item.task.dueDate ?? 0)}
                      </span>
                      <button
                        type="button"
                        className="grow trunc np-title"
                        onClick={() => void openInApp("/calendar")}
                      >
                        {item.task.title}
                      </button>
                      <button
                        type="button"
                        className="cb"
                        aria-label={t("Mark done: {0}", item.task.title)}
                        disabled={item.task.status === "blocked"}
                        onClick={() => completeTask(item.task)}
                      />
                      <button
                        type="button"
                        className="np-ic"
                        aria-label={t("Start focus: {0}", item.task.title)}
                        onClick={() => focusOn(item.task)}
                      >
                        <Timer />
                      </button>
                    </div>
                  ) : (
                    <div
                      className={cn("np-row", index === 0 && "next")}
                      key={`reminder-${item.reminder.id}`}
                    >
                      <span className="sm2" style={{ width: 52, flex: "none" }}>
                        {new Date(item.reminder.at ?? 0).toLocaleTimeString(
                          dateLocale(),
                          { hour: "2-digit", minute: "2-digit" },
                        )}
                      </span>
                      <button
                        type="button"
                        className="grow trunc np-title"
                        onClick={() => void openInApp("/calendar")}
                      >
                        {item.reminder.text}
                      </button>
                      <Bell />
                      <button
                        type="button"
                        className="bt p"
                        style={{ height: 24 }}
                        aria-label={t("Done: {0}", item.reminder.text)}
                        onClick={() =>
                          saveReminders(
                            reminders.filter(
                              (reminder) => reminder.id !== item.reminder.id,
                            ),
                          )
                        }
                      >
                        {t("Done")}
                      </button>
                    </div>
                  ),
                )}
                <div className="row sm2 np-foot">
                  <span>
                    {pickedDay
                      ? pickedDay.date.toLocaleDateString(dateLocale(), {
                          weekday: "long",
                          day: "numeric",
                          month: "short",
                        })
                      : t("Next 7 days · tap a day to filter")}
                  </span>
                  <button
                    type="button"
                    className="sp"
                    onClick={() => void openInApp("/calendar")}
                  >
                    {t("Open Calendar ↗")}
                  </button>
                </div>
              </>
            ) : null}

            {page === 5 ? (
              notifAccess === "denied" ? (
                <>
                  <p className="sm2 np-empty">
                    {t(
                      "Vestra needs permission to read Windows notifications.",
                    )}
                    <br />
                    {t(
                      "Allow it in Windows settings, then messages appear here.",
                    )}
                  </p>
                  <div
                    className="row np-foot"
                    style={{ justifyContent: "center" }}
                  >
                    <button
                      type="button"
                      className="bt p"
                      onClick={() =>
                        void invoke("open_notification_settings").catch(
                          () => undefined,
                        )
                      }
                    >
                      {t("Open Windows settings")}
                    </button>
                  </div>
                </>
              ) : notifAccess === "unsupported" ? (
                <p className="sm2 np-empty">
                  {t("Windows notifications are not available on this device.")}
                </p>
              ) : notifs.length === 0 ? (
                <p className="sm2 np-empty">
                  {t("No notifications yet.")}
                  <br />
                  {t("New messages from your apps appear here.")}
                </p>
              ) : (
                <>
                  {notifApps.length > 1 ? (
                    <div className="row" style={{ gap: 6 }}>
                      {notifChips.map(([id, label]) => (
                        <button
                          key={id}
                          type="button"
                          aria-pressed={notifFilter === id}
                          className={cn(
                            "chip sq",
                            notifFilter === id && "pick",
                          )}
                          onClick={() => setNotifFilter(id)}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  ) : null}
                  <div className="col np-scroll" style={{ gap: 6 }}>
                    {freshNotifs.length > 0 ? (
                      <div className="np-k">{t("New")}</div>
                    ) : null}
                    {freshNotifs.map(notifRow)}
                    {readNotifs.length > 0 ? (
                      <div className="np-k">{t("Earlier")}</div>
                    ) : null}
                    {readNotifs.map(notifRow)}
                  </div>
                  <div className="row sm2 np-foot">
                    <span>
                      {unreadNotifs > 0
                        ? t("{0} unread", unreadNotifs)
                        : t("All read")}
                    </span>
                    <button type="button" className="sp" onClick={clearNotifs}>
                      {t("Clear all")}
                    </button>
                  </div>
                </>
              )
            ) : null}

            {page === 6 ? (
              <>
                <label className="np-in">
                  <Search />
                  <input
                    value={term}
                    onChange={(event) => setTerm(event.target.value)}
                    placeholder={t("Search workspace…")}
                    aria-label={t("Search workspace")}
                    onKeyDown={(event) => {
                      if (
                        (event.ctrlKey || event.metaKey) &&
                        event.key === "Enter"
                      )
                        void taskFromTerm();
                    }}
                  />
                  {term.trim().length >= 2 ? (
                    <span className="sp sm2">
                      {searching
                        ? t("searching…")
                        : t("{0} results", shownHits.length)}
                    </span>
                  ) : null}
                </label>
                <div className="row" style={{ gap: 6 }}>
                  {HIT_FILTERS.map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      aria-pressed={hitFilter === id}
                      className={cn("chip sq", hitFilter === id && "pick")}
                      onClick={() => setHitFilter(id)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                {term.trim().length < 2 ? (
                  <>
                    <p className="sm2">
                      {t(
                        "Find a note, task, file, or project and open it in Vestra.",
                      )}
                    </p>
                    {recentNotes.length > 0 ? (
                      <div className="np-k">{t("Recent pages")}</div>
                    ) : null}
                    {recentNotes.map((note) => (
                      <button
                        key={note.id}
                        type="button"
                        className="np-row np-hit"
                        onClick={() => openInApp(`/notes?note=${note.id}`)}
                      >
                        <FileText />
                        <span className="grow trunc">
                          <b>{note.title || t("Untitled")}</b>
                        </span>
                        <span className="sm2">{note.folder}</span>
                      </button>
                    ))}
                  </>
                ) : null}
                {shownHits.map((hit) => {
                  const Icon = HIT_ICONS[hit.entityType];
                  return (
                    <button
                      key={`${hit.entityType}-${hit.id}`}
                      type="button"
                      className="np-row np-hit"
                      onClick={() =>
                        openInApp(
                          hit.entityType === "note"
                            ? `/notes?note=${hit.id}`
                            : hit.entityType === "file"
                              ? "/files"
                              : hit.entityType === "task"
                                ? "/tasks"
                                : "/projects",
                        )
                      }
                    >
                      <Icon />
                      <span className="grow trunc">
                        <b>{hit.title}</b>
                      </span>
                      <ArrowUpRight style={{ opacity: 0.4 }} />
                    </button>
                  );
                })}
                {term.trim().length >= 2 ? (
                  <button
                    type="button"
                    className="np-row np-hit"
                    disabled={createTask.isPending}
                    onClick={() => void taskFromTerm()}
                  >
                    <Plus />
                    <span className="grow trunc">
                      <b>
                        {t('Create task "')}
                        {term.trim()}"
                      </b>
                    </span>
                    <span className="kbd">Ctrl+Enter</span>
                  </button>
                ) : null}
              </>
            ) : null}

            {page === 7 ? (
              <>
                <label className="np-in">
                  <Plus />
                  <input
                    value={reminderText}
                    onChange={(event) => setReminderText(event.target.value)}
                    placeholder={t("Remind me… (add 14:30 for a time)")}
                    aria-label={t("Add reminder")}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") addReminder();
                    }}
                  />
                  <span className="sp kbd">Enter</span>
                </label>
                <div className="row" style={{ gap: 6 }}>
                  <span className="sm2">{t("Remind me")}</span>
                  {(
                    [
                      [t("in 10 min"), () => Date.now() + 10 * 60_000],
                      [t("in 1 hour"), () => Date.now() + 60 * 60_000],
                      [t("tomorrow 09:00"), tomorrowNine],
                    ] as const
                  ).map(([label, at]) => (
                    <button
                      key={label}
                      type="button"
                      className="chip sq"
                      disabled={!reminderText.trim()}
                      onClick={() => addReminder(at())}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <div className="np-k">
                  {t("Active")} · {reminders.length}
                </div>
                {reminders.length === 0 ? (
                  <p className="sm2 np-empty">
                    {t("Type what to remember, then pick a time above.")}
                    <br />
                    {t("When it is due, the notch turns red and shows it.")}
                  </p>
                ) : null}
                <div className="col np-scroll">
                  {[...reminders]
                    .sort(
                      // Yang sedang berbunyi paling atas, lalu yang sudah jatuh tempo.
                      (a, b) =>
                        Number(b.id === alertId) - Number(a.id === alertId) ||
                        Number(isDue(b, Date.now())) -
                          Number(isDue(a, Date.now())),
                    )
                    .map((reminder) => (
                      <div
                        className={cn(
                          "np-row",
                          isDue(reminder, Date.now()) && "r",
                          reminder.id === alertId && "ring",
                        )}
                        key={reminder.id}
                      >
                        <Bell />
                        <span className="grow trunc">
                          <b>{reminder.text}</b>
                          {reminder.at ? (
                            <span
                              className="sm2"
                              style={
                                isDue(reminder, Date.now())
                                  ? { color: "var(--red)" }
                                  : undefined
                              }
                            >
                              {" · "}
                              {new Date(reminder.at).toLocaleTimeString(
                                dateLocale(),
                                { hour: "2-digit", minute: "2-digit" },
                              )}
                              {" · "}
                              {untilText(reminder.at, Date.now())}
                              {reminder.recurrence ? " · ↻" : ""}
                            </span>
                          ) : null}
                        </span>
                        {isDue(reminder, Date.now()) ? (
                          <button
                            type="button"
                            className="bt"
                            style={{ height: 24 }}
                            aria-label={t("Snooze {0}", reminder.text)}
                            onClick={() =>
                              saveReminders(
                                reminders.map((item) =>
                                  item.id === reminder.id
                                    ? {
                                        ...item,
                                        at: Date.now() + SNOOZE_MS,
                                        anchorAt: item.anchorAt ?? item.at,
                                      }
                                    : item,
                                ),
                              )
                            }
                          >
                            {t("+10 min")}
                          </button>
                        ) : null}
                        <button
                          type="button"
                          className="bt p"
                          style={{ height: 24 }}
                          aria-label={t("Done: {0}", reminder.text)}
                          onClick={() =>
                            saveReminders(
                              reminder.recurrence && reminder.at
                                ? reminders.map((item) =>
                                    item.id === reminder.id
                                      ? {
                                          ...item,
                                          at: nextReminderAt(
                                            item.anchorAt ??
                                              item.at ??
                                              Date.now(),
                                            item.recurrence,
                                            Math.max(Date.now(), item.at ?? 0),
                                          ),
                                          anchorAt: item.anchorAt ?? item.at,
                                        }
                                      : item,
                                  )
                                : reminders.filter(
                                    (item) => item.id !== reminder.id,
                                  ),
                            )
                          }
                        >
                          {t("Done")}
                        </button>
                        <button
                          type="button"
                          className="np-ic"
                          aria-label={t("Delete {0}", reminder.text)}
                          onClick={() =>
                            saveReminders(
                              reminders.filter(
                                (item) => item.id !== reminder.id,
                              ),
                            )
                          }
                        >
                          <Trash2 />
                        </button>
                      </div>
                    ))}
                </div>
              </>
            ) : null}

            {page === 8 ? (
              <>
                <div className="np-grid">
                  <div className="np-row np-stat">
                    <span className="row sm2" style={{ gap: 6 }}>
                      {system?.charging ? <BatteryCharging /> : <Battery />}
                      {t("Battery")}
                    </span>
                    <b>
                      {system?.battery_percent == null
                        ? "—"
                        : `${system.battery_percent}%`}
                    </b>
                    <span className="sm2">
                      {system?.battery_percent == null
                        ? t("unavailable")
                        : system.charging
                          ? t("charging")
                          : t("on battery")}
                    </span>
                  </div>
                  <div className="np-row np-stat">
                    <span className="row sm2" style={{ gap: 6 }}>
                      <Plug />
                      {t("Power")}
                    </span>
                    <b>
                      {system == null
                        ? "—"
                        : system.on_ac
                          ? "AC"
                          : t("Battery")}
                    </b>
                    <span className="sm2">
                      {system == null
                        ? t("unavailable")
                        : t("active power source")}
                    </span>
                  </div>
                  <div className="np-row np-stat">
                    <span className="row sm2" style={{ gap: 6 }}>
                      <Headphones />
                      Audio
                    </span>
                    <b className="trunc">
                      {system?.has_audio_output ? t("Active") : t("None")}
                    </b>
                    <span className="sm2 trunc">
                      {system?.has_audio_output
                        ? (system.audio_device ?? t("active device"))
                        : t("no output")}
                    </span>
                  </div>
                  <div className="np-row np-stat">
                    <span className="row sm2" style={{ gap: 6 }}>
                      <SquareCheck />
                      {t("Open tasks")}
                    </span>
                    <b>{openCount}</b>
                    <span className="sm2">
                      {buckets.overdue.length} {t("overdue")}
                    </span>
                  </div>
                </div>
                <div className="np-k" style={{ marginTop: 4 }}>
                  {t("Quick actions")}
                </div>
                <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="bt"
                    onClick={() => void openInApp("/")}
                  >
                    <AppWindow />
                    {t("Open Vestra")}
                  </button>
                  <button
                    type="button"
                    className="bt"
                    onClick={() => void openInApp("/settings")}
                  >
                    <Settings2 />
                    {t("Notch settings")}
                  </button>
                </div>
                <div className="row sm2 np-foot">
                  <i className="dot g" />
                  {t("Local ·")} {time}
                </div>
              </>
            ) : null}
          </div>

          <div
            className="np-rail"
            role="tablist"
            aria-label={t("Notch features")}
          >
            {NOTCH_TABS.map((label, index) => {
              const Icon = TAB_ICONS[index];
              return (
                <button
                  key={label}
                  type="button"
                  role="tab"
                  title={t(label)}
                  aria-label={t(label)}
                  aria-selected={page === index}
                  className={cn("np-t", page === index && "on")}
                  onClick={() => setPage(index)}
                >
                  <Icon />
                  <span>{t(label)}</span>
                  {index === 0 && page !== 0 && buckets.overdue.length > 0 ? (
                    <em />
                  ) : null}
                  {index === 5 && page !== 5 && unreadNotifs > 0 ? (
                    <em className="cnt">
                      {unreadNotifs > 9 ? "9+" : unreadNotifs}
                    </em>
                  ) : null}
                </button>
              );
            })}
          </div>
        </div>
      ) : bannerOn && notifAlert ? (
        <div
          className="pill notch-pill nban"
          hidden={tucked || dodged}
          role="status"
        >
          <button
            type="button"
            className="nban-main"
            title={t("Open {0}", notifAlert.app_name)}
            onClick={() => openNotif(notifAlert)}
          >
            <span className="napp">
              <AppIcon app={notifAlert.app} />
            </span>
            <span className="nban-txt">
              <b className="trunc">
                {notifAlert.title} <small>· {notifAlert.app_name}</small>
              </b>
              <small className="trunc">
                {notifAlert.body || notifAlert.app_name}
              </small>
            </span>
          </button>
          <button
            type="button"
            className="nban-x"
            aria-label={t("Dismiss")}
            onClick={() => dismissNotif(notifAlert.id)}
          >
            <X />
          </button>
        </div>
      ) : (
        <button
          type="button"
          className="pill notch-pill"
          hidden={tucked || dodged}
          data-pill={hud ? "level" : pill.kind}
          title={pill.kind === "idle" ? t("Open notch") : pill.text}
          onClick={() => setExpanded(true)}
        >
          {hud ? (
            hudView
          ) : pill.kind === "overdue" ? (
            <>
              <i className="dot r" />
              <span>
                {buckets.overdue.length} {t("overdue")}
              </span>
              {buckets.today.length > 0 ? (
                <small>
                  · {buckets.today.length} {t("today")}
                </small>
              ) : null}
            </>
          ) : pill.kind === "focus" || pill.kind === "break" ? (
            <>
              <Timer />
              <span
                style={{
                  color: pill.kind === "focus" ? "var(--amber)" : "var(--ok)",
                }}
              >
                {formatTimer(focusShown)}
              </span>
              <small className="trunc">
                {pill.kind === "break"
                  ? t("Break")
                  : focus.taskTitle || t("Free session")}
              </small>
              <span className="sp np-mini">
                <i style={{ width: `${focusPct}%` }} />
              </span>
            </>
          ) : pill.kind === "notif" ? (
            <>
              <span className="napp sm">
                <AppIcon app={latestUnread?.app ?? ""} />
              </span>
              <span>{pill.text}</span>
              <small className="trunc">
                {latestUnread
                  ? (APP_NAMES[latestUnread.app] ?? latestUnread.app_name)
                  : ""}
              </small>
            </>
          ) : dueReminder ? (
            <>
              <Bell style={{ color: "var(--red)" }} />
              <span className="trunc">{pill.text}</span>
            </>
          ) : pill.kind === "agenda" ? (
            <>
              <CalendarDays />
              <span>{pill.text}</span>
            </>
          ) : pill.kind === "lyric" ? (
            <>
              <span className="eq">
                <i />
                <i />
                <i />
              </span>
              <small className="trunc" style={{ color: "#fff" }}>
                {pill.text}
              </small>
              {/* Penyeimbang lebar ikon supaya lirik tepat di tengah pil. */}
              <span className="eq-pad" />
            </>
          ) : (
            <>
              <span>{time}</span>
              <small className="sp">
                {new Date().toLocaleDateString(dateLocale(), {
                  weekday: "short",
                })}
              </small>
              {weather && WeatherIcon ? (
                <small className="row np-wx-mini">
                  <WeatherIcon />
                  {Math.round(weather.temperature)}°
                </small>
              ) : null}
            </>
          )}
        </button>
      )}
    </div>
  );
}

const NOTCH_ROOT_KEY = "__vestraNotchRoot";

type RootContainer = HTMLElement & {
  [NOTCH_ROOT_KEY]?: ReturnType<typeof createRoot>;
};

// File yang dijatuhkan di luar area drop tidak boleh membuat WebView pindah
// ke file itu dan menggantikan aplikasi.
for (const type of ["dragover", "drop"]) {
  window.addEventListener(type, (event) => {
    if (isFileDrag((event as DragEvent).dataTransfer)) event.preventDefault();
  });
}

export function renderNotch(container: HTMLElement): void {
  const rootContainer = container as RootContainer;
  const root = rootContainer[NOTCH_ROOT_KEY] ?? createRoot(container);
  rootContainer[NOTCH_ROOT_KEY] = root;
  root.render(
    <QueryClientProvider client={queryClient}>
      <NotchApp />
      <Toaster position="top-center" richColors closeButton />
    </QueryClientProvider>,
  );
}

if (typeof document !== "undefined") {
  const container = document.getElementById("notch-root");
  if (container) renderNotch(container);
}

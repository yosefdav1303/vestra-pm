import { t } from "@/renderer/lib/i18n";

export const NOTCH_TABS = [
  "Today",
  "Capture",
  "Focus",
  "Media",
  "Agenda",
  "Messages",
  "Search",
  "Reminders",
  "System",
] as const;

export type NotchSettings = {
  /** Indeks tab yang terbuka saat notch dibentangkan. */
  defaultTab: number;
  pillOverdue: boolean;
  pillFocus: boolean;
  pillAgenda: boolean;
  pillLyrics: boolean;
  /** Jumlah notifikasi belum dibaca di pil kolaps. */
  pillNotifs: boolean;
  /** Bentuk notch: menempel di tepi atas, pulau melayang, atau pulau kaca. */
  style: NotchStyle;
  behavior: NotchBehavior;
  /** Skala ukuran Notch; 1 = ukuran bawaan. */
  size: number;
  /** Kota untuk cuaca di Notch; kosong berarti cuaca dimatikan. */
  weatherCity: string;
};

/**
 * dodge: selalu tampil, menyingkir saat kursor mendekat supaya tidak menutupi
 * aplikasi di bawahnya; panel dibuka dari tepi paling atas layar.
 * hide: menyusut saat idle. always: selalu tampil, hover membuka panel.
 */
export const NOTCH_BEHAVIORS = ["dodge", "hide", "always"] as const;
export type NotchBehavior = (typeof NOTCH_BEHAVIORS)[number];

export const NOTCH_STYLES = ["bar", "island", "glass"] as const;
export type NotchStyle = (typeof NOTCH_STYLES)[number];

export const NOTCH_SIZES = [0.85, 1, 1.2, 1.4] as const;

export const NOTCH_SETTINGS_KEY = "vestra.notch.settings";

export const DEFAULT_NOTCH_SETTINGS: NotchSettings = {
  defaultTab: 0,
  pillOverdue: true,
  pillFocus: true,
  pillAgenda: true,
  pillLyrics: true,
  pillNotifs: true,
  style: "bar",
  behavior: "dodge",
  size: 1,
  weatherCity: "",
};

export function parseNotchSettings(raw: string | null): NotchSettings {
  if (!raw) return { ...DEFAULT_NOTCH_SETTINGS };
  try {
    const value = JSON.parse(raw) as Partial<NotchSettings> & {
      autoHide?: unknown;
    };
    const flag = (input: unknown, fallback: boolean) =>
      typeof input === "boolean" ? input : fallback;
    const tab = value.defaultTab;
    return {
      defaultTab:
        typeof tab === "number" &&
        Number.isInteger(tab) &&
        tab >= 0 &&
        tab < NOTCH_TABS.length
          ? tab
          : 0,
      pillOverdue: flag(value.pillOverdue, true),
      pillFocus: flag(value.pillFocus, true),
      pillAgenda: flag(value.pillAgenda, true),
      pillLyrics: flag(value.pillLyrics, true),
      pillNotifs: flag(value.pillNotifs, true),
      style: NOTCH_STYLES.includes(value.style as NotchStyle)
        ? (value.style as NotchStyle)
        : "bar",
      behavior: NOTCH_BEHAVIORS.includes(value.behavior as NotchBehavior)
        ? (value.behavior as NotchBehavior)
        : // Setelan lama: auto-hide dimatikan berarti notch selalu tampil.
          value.autoHide === false
          ? "always"
          : "dodge",
      size: (NOTCH_SIZES as readonly unknown[]).includes(value.size)
        ? (value.size as number)
        : 1,
      weatherCity:
        typeof value.weatherCity === "string"
          ? value.weatherCity.trim().slice(0, 60)
          : "",
    };
  } catch {
    return { ...DEFAULT_NOTCH_SETTINGS };
  }
}

export function loadNotchSettings(): NotchSettings {
  try {
    return parseNotchSettings(localStorage.getItem(NOTCH_SETTINGS_KEY));
  } catch {
    return { ...DEFAULT_NOTCH_SETTINGS };
  }
}

export function saveNotchSettings(value: NotchSettings): void {
  localStorage.setItem(NOTCH_SETTINGS_KEY, JSON.stringify(value));
}

export type PillState =
  | { kind: "overdue"; text: string }
  | { kind: "focus"; text: string }
  | { kind: "break"; text: string }
  | { kind: "notif"; text: string }
  | { kind: "agenda"; text: string }
  | { kind: "lyric"; text: string }
  | { kind: "idle"; text: string };

/** Isi pil kolaps. Prioritas: terlambat, fokus, pesan baru, agenda, lirik, jam. */
export function pillState(input: {
  settings: NotchSettings;
  overdue: number;
  dueToday: number;
  focusRunning: boolean;
  focusPhase: "focus" | "break";
  focusTimer: string;
  unreadNotifs: number;
  lyric: string | null;
  time: string;
}): PillState {
  const { settings } = input;
  if (settings.pillOverdue && input.overdue > 0) {
    return { kind: "overdue", text: t("{0} overdue", input.overdue) };
  }
  if (settings.pillFocus && input.focusRunning) {
    return input.focusPhase === "focus"
      ? { kind: "focus", text: t("Focus {0}", input.focusTimer) }
      : { kind: "break", text: t("Break {0}", input.focusTimer) };
  }
  if (settings.pillNotifs && input.unreadNotifs > 0) {
    return { kind: "notif", text: t("{0} new", input.unreadNotifs) };
  }
  if (settings.pillAgenda && input.dueToday > 0) {
    return { kind: "agenda", text: t("{0} tasks today", input.dueToday) };
  }
  if (settings.pillLyrics && input.lyric) {
    return { kind: "lyric", text: input.lyric };
  }
  return { kind: "idle", text: input.time };
}

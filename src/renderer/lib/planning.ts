import { dateLocale, t } from "@/renderer/lib/i18n";

export const DAY_SECS = 86_400;

/** Awal hari lokal (detik unix) untuk sebuah momen. */
export function dayStart(date: Date = new Date()): number {
  return Math.floor(
    new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime() /
      1000,
  );
}

/** Kunci `YYYY-MM-DD` di zona waktu lokal. */
export function dayKey(unix: number): string {
  const date = new Date(unix * 1000);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

export function dateInputToUnix(value: string): number | null {
  if (!value) return null;
  const date = new Date(`${value}T12:00:00`);
  return Number.isNaN(date.getTime())
    ? null
    : Math.floor(date.getTime() / 1000);
}

export function unixToDateInput(value: number | null): string {
  return value ? dayKey(value) : "";
}

export function formatDay(unix: number): string {
  return new Date(unix * 1000).toLocaleDateString(dateLocale(), {
    day: "numeric",
    month: "short",
  });
}

type Dated = { status: string; dueDate: number | null };

export type TaskBuckets<T> = {
  overdue: T[];
  today: T[];
  upcoming: T[];
  unscheduled: T[];
};

/** Kelompokkan task yang masih terbuka menurut jatuh tempo. */
export function bucketTasks<T extends Dated>(
  tasks: T[],
  now: Date = new Date(),
): TaskBuckets<T> {
  const start = dayStart(now);
  const end = start + DAY_SECS;
  const open = tasks.filter(
    (task) => task.status !== "done" && task.status !== "cancelled",
  );
  const byDue = (a: T, b: T) => (a.dueDate ?? 0) - (b.dueDate ?? 0);
  return {
    overdue: open
      .filter((task) => task.dueDate !== null && task.dueDate < start)
      .sort(byDue),
    today: open
      .filter(
        (task) =>
          task.dueDate !== null && task.dueDate >= start && task.dueDate < end,
      )
      .sort(byDue),
    upcoming: open
      .filter((task) => task.dueDate !== null && task.dueDate >= end)
      .sort(byDue),
    unscheduled: open.filter((task) => task.dueDate === null),
  };
}

/** 42 sel (6 minggu, mulai Senin) untuk grid bulan. */
export function monthGrid(
  year: number,
  month: number,
): Array<{ unix: number; key: string; day: number; inMonth: boolean }> {
  const first = new Date(year, month, 1);
  const offset = (first.getDay() + 6) % 7;
  return Array.from({ length: 42 }, (_, index) => {
    const date = new Date(year, month, 1 - offset + index);
    const unix = Math.floor(date.getTime() / 1000);
    return {
      unix,
      key: dayKey(unix),
      day: date.getDate(),
      inMonth: date.getMonth() === month,
    };
  });
}

export type FocusStats = {
  todaySeconds: number;
  todayCount: number;
  streak: number;
  /** Tujuh hari terakhir, terlama dulu. */
  week: Array<{ key: string; unix: number; seconds: number }>;
  totalSeconds: number;
};

export function focusStats(
  sessions: Array<{ startedAt: number; seconds: number }>,
  now: Date = new Date(),
): FocusStats {
  const perDay = new Map<string, number>();
  let totalSeconds = 0;
  for (const session of sessions) {
    const key = dayKey(session.startedAt);
    perDay.set(key, (perDay.get(key) ?? 0) + session.seconds);
    totalSeconds += session.seconds;
  }
  const today = dayKey(dayStart(now));
  const dayAt = (back: number) =>
    Math.floor(
      new Date(
        now.getFullYear(),
        now.getMonth(),
        now.getDate() - back,
      ).getTime() / 1000,
    );

  // Hari ini yang belum ada sesinya tidak memutus streak kemarin.
  let streak = 0;
  for (let back = perDay.has(today) ? 0 : 1; back < 3660; back += 1) {
    if (!perDay.has(dayKey(dayAt(back)))) break;
    streak += 1;
  }

  const week = Array.from({ length: 7 }, (_, index) => {
    const unix = dayAt(6 - index);
    const key = dayKey(unix);
    return { key, unix, seconds: perDay.get(key) ?? 0 };
  });

  return {
    todaySeconds: perDay.get(today) ?? 0,
    todayCount: sessions.filter((item) => dayKey(item.startedAt) === today)
      .length,
    streak,
    week,
    totalSeconds,
  };
}

export function formatDuration(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m`;
  const rest = minutes % 60;
  return rest
    ? t("{0}h {1}m", Math.floor(minutes / 60), rest)
    : t("{0}h", minutes / 60);
}

export function formatTimer(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  return `${String(Math.floor(safe / 60)).padStart(2, "0")}:${String(safe % 60).padStart(2, "0")}`;
}

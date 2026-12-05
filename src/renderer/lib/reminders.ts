export type ReminderRecurrence =
  | ""
  | "daily"
  | "weekdays"
  | "weekend"
  | "weekly"
  | "monthly";
export type Reminder = {
  id: number;
  text: string;
  at?: number;
  recurrence?: ReminderRecurrence;
  /** Waktu seri asli; `at` bisa berubah karena snooze/complete. */
  anchorAt?: number;
};

export const SNOOZE_MS = 10 * 60_000;

const RECURRENCES: Array<[RegExp, ReminderRecurrence]> = [
  [/\b(every weekday|tiap hari kerja|setiap hari kerja)\b/i, "weekdays"],
  [
    /\b(every weekend|tiap akhir pekan|setiap akhir pekan|tiap weekend|setiap weekend)\b/i,
    "weekend",
  ],
  [/\b(every day|daily|tiap hari|setiap hari)\b/i, "daily"],
  [/\b(every week|weekly|tiap minggu|setiap minggu|mingguan)\b/i, "weekly"],
  [/\b(every month|monthly|tiap bulan|setiap bulan|bulanan)\b/i, "monthly"],
];

/** Pisahkan frasa recurrence dari teks pengingat. */
export function parseReminderRecurrence(input: string): {
  text: string;
  recurrence: ReminderRecurrence;
} {
  for (const [pattern, recurrence] of RECURRENCES) {
    if (pattern.test(input)) {
      return {
        text: input.replace(pattern, " ").replace(/\s+/g, " ").trim(),
        recurrence,
      };
    }
  }
  return { text: input.trim(), recurrence: "" };
}

function addMonthsClamped(date: Date, months: number) {
  const day = date.getDate();
  date.setDate(1);
  date.setMonth(date.getMonth() + months);
  const last = new Date(date.getFullYear(), date.getMonth() + 1, 0).getDate();
  date.setDate(Math.min(day, last));
}

function localDayIndex(date: Date): number {
  return Math.floor(
    Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000,
  );
}

/** Occurrence berikutnya setelah `from`, dengan jam menit asal dipertahankan. */
export function nextReminderAt(
  at: number,
  recurrence: ReminderRecurrence | undefined,
  from: number,
): number {
  if (!recurrence) return at;
  const anchor = new Date(at);
  const fromDate = new Date(from);
  const dayDiff = localDayIndex(fromDate) - localDayIndex(anchor);

  if (recurrence === "monthly") {
    let months = Math.max(
      0,
      (fromDate.getFullYear() - anchor.getFullYear()) * 12 +
        (fromDate.getMonth() - anchor.getMonth()),
    );
    let candidate = new Date(anchor);
    addMonthsClamped(candidate, months);
    while (candidate.getTime() <= from) {
      months += 1;
      candidate = new Date(anchor);
      addMonthsClamped(candidate, months);
    }
    return candidate.getTime();
  }

  const candidate = new Date(anchor);
  const resetClock = () =>
    candidate.setHours(
      anchor.getHours(),
      anchor.getMinutes(),
      anchor.getSeconds(),
      anchor.getMilliseconds(),
    );
  const addDays = (days: number) => {
    candidate.setDate(candidate.getDate() + days);
    // Jam asal dipasang ulang pada setiap tanggal. Saat spring-forward membuat
    // jam itu tidak ada, browser boleh menggeser occurrence hari itu, tetapi
    // hari berikutnya kembali ke jam seri semula.
    resetClock();
  };
  if (recurrence === "weekly") {
    addDays(Math.max(0, Math.floor(dayDiff / 7)) * 7);
    while (candidate.getTime() <= from) addDays(7);
    return candidate.getTime();
  }

  // setDate bergerak per hari kalender lokal, bukan per 24 jam absolut. Ini
  // menjaga jam dinding tetap saat DST berubah dan hari lokal berdurasi 23/25 jam.
  addDays(Math.max(0, dayDiff));
  while (
    candidate.getTime() <= from ||
    (recurrence === "weekdays" &&
      (candidate.getDay() === 0 || candidate.getDay() === 6)) ||
    (recurrence === "weekend" &&
      candidate.getDay() !== 0 &&
      candidate.getDay() !== 6)
  )
    addDays(1);
  return candidate.getTime();
}

/**
 * "14:30 call the client" → pengingat pukul 14:30. Jam yang sudah lewat hari
 * ini jatuh ke besok. Tanpa jam, pengingat tidak punya waktu.
 */
export function parseReminder(
  input: string,
  now: number,
): Omit<Reminder, "id"> {
  const recurring = parseReminderRecurrence(input);
  const match = recurring.text.match(
    /(?:^|\s)([01]?\d|2[0-3])[:.]([0-5]\d)(?=\s|$)/,
  );
  if (!match)
    return {
      text: recurring.text,
      ...(recurring.recurrence ? { recurrence: recurring.recurrence } : {}),
    };
  const text = recurring.text
    .replace(match[0], " ")
    .replace(/\s+/g, " ")
    .trim();
  const at = new Date(now);
  at.setHours(Number(match[1]), Number(match[2]), 0, 0);
  if (at.getTime() <= now) at.setDate(at.getDate() + 1);
  if (recurring.recurrence === "weekdays") {
    while (at.getDay() === 0 || at.getDay() === 6) at.setDate(at.getDate() + 1);
  }
  if (recurring.recurrence === "weekend") {
    while (at.getDay() !== 0 && at.getDay() !== 6) at.setDate(at.getDate() + 1);
  }
  return {
    text: text || recurring.text || input.trim(),
    at: at.getTime(),
    ...(recurring.recurrence ? { recurrence: recurring.recurrence } : {}),
    anchorAt: at.getTime(),
  };
}

export const isDue = (reminder: Reminder, now: number): boolean =>
  reminder.at !== undefined && reminder.at <= now;

export const REMINDERS_KEY = "vestra-notch-reminders";

/** Daftar pengingat bersama (Notch, Home, Calendar) di localStorage. */
export function loadReminders(): Reminder[] {
  try {
    const value = JSON.parse(localStorage.getItem(REMINDERS_KEY) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

/** Waktu pengingat dari tanggal "YYYY-MM-DD" dan jam "HH:MM" lokal. */
export function reminderAt(day: string, time: string): number | undefined {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || !/^\d{2}:\d{2}$/.test(time))
    return undefined;
  const at = new Date(`${day}T${time}:00`).getTime();
  return Number.isFinite(at) ? at : undefined;
}

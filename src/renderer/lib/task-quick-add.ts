export type QuickAddTask = {
  title: string;
  dueDate: number | null;
  priority: string;
  recurrence: "" | "daily" | "weekdays" | "weekly" | "monthly";
};

const WEEKDAYS: Record<string, number> = {
  sunday: 0,
  minggu: 0,
  monday: 1,
  senin: 1,
  tuesday: 2,
  selasa: 2,
  wednesday: 3,
  rabu: 3,
  thursday: 4,
  kamis: 4,
  friday: 5,
  jumat: 5,
  saturday: 6,
  sabtu: 6,
};

function dayStart(offsetDays: number, now = new Date()): number {
  const date = new Date(now);
  date.setHours(12, 0, 0, 0);
  date.setDate(date.getDate() + offsetDays);
  return Math.floor(date.getTime() / 1000);
}

function nextWeekday(target: number, now = new Date()): number {
  const date = new Date(now);
  date.setHours(12, 0, 0, 0);
  let delta = (target - date.getDay() + 7) % 7;
  if (delta === 0) delta = 7;
  date.setDate(date.getDate() + delta);
  return Math.floor(date.getTime() / 1000);
}

function removePattern(text: string, pattern: RegExp): string {
  return text.replace(pattern, " ").replace(/\s+/g, " ").trim();
}

/** Parser quick-add natural language yang sengaja deterministic dan offline. */
export function parseQuickAddTask(
  input: string,
  now = new Date(),
): QuickAddTask {
  let title = input.trim();
  let dueDate: number | null = null;
  let priority = "medium";
  let recurrence: QuickAddTask["recurrence"] = "";

  const recurrences: Array<[RegExp, QuickAddTask["recurrence"]]> = [
    [/\b(every weekday|tiap hari kerja|setiap hari kerja)\b/i, "weekdays"],
    [/\b(every day|daily|repeat daily|tiap hari|setiap hari)\b/i, "daily"],
    [
      /\b(every week|weekly|repeat weekly|tiap minggu|setiap minggu|mingguan)\b/i,
      "weekly",
    ],
    [
      /\b(every month|monthly|repeat monthly|tiap bulan|setiap bulan|bulanan)\b/i,
      "monthly",
    ],
  ];
  for (const [pattern, value] of recurrences) {
    if (pattern.test(title)) {
      recurrence = value;
      title = removePattern(title, pattern);
      break;
    }
  }

  const priorities: Array<[RegExp, string]> = [
    [/\b(priority urgent|prioritas urgent|urgent|mendesak|p0)\b/i, "urgent"],
    [/\b(priority high|prioritas tinggi|high priority|penting|p1)\b/i, "high"],
    [/\b(priority low|prioritas rendah|low priority|p3)\b/i, "low"],
    [/\b(priority medium|prioritas sedang|medium priority|p2)\b/i, "medium"],
  ];
  for (const [pattern, value] of priorities) {
    if (pattern.test(title)) {
      priority = value;
      title = removePattern(title, pattern);
      break;
    }
  }

  const fixedDates: Array<[RegExp, number]> = [
    [/\b(today|hari ini)\b/i, 0],
    [/\b(tomorrow|besok)\b/i, 1],
    [/\b(day after tomorrow|lusa)\b/i, 2],
    [/\b(next week|minggu depan)\b/i, 7],
  ];
  for (const [pattern, offset] of fixedDates) {
    if (pattern.test(title)) {
      dueDate = dayStart(offset, now);
      title = removePattern(title, pattern);
      break;
    }
  }

  if (dueDate === null) {
    for (const [name, weekday] of Object.entries(WEEKDAYS)) {
      const pattern = new RegExp(`\\b(on )?${name}\\b`, "i");
      if (pattern.test(title)) {
        dueDate = nextWeekday(weekday, now);
        title = removePattern(title, pattern);
        break;
      }
    }
  }

  const timePattern =
    /\b(?:(at|jam)\s+)?([01]?\d|2[0-3])(?:[:.]([0-5]\d))?\s*(am|pm|pagi|sore|malam)?\b/gi;
  let timeMatch: RegExpExecArray | null = null;
  let timeScore = -1;
  for (const match of title.matchAll(timePattern)) {
    const [, prefix, , minuteText, markerText] = match;
    const before = match.index > 0 ? title[match.index - 1] : "";
    const after = title[match.index + match[0].length] ?? "";
    // Angka polos seperti "task 2" bukan jam; harus ada titik dua, at/jam,
    // atau penanda am/pm/pagi/sore/malam. Angka di dalam versi seperti
    // 2.15.0 juga bukan jam. Titik di akhir kalimat ("3pm.") adalah
    // punctuation, bukan lanjutan versi, karena tidak diikuti digit.
    const afterVersionDot =
      after === "." &&
      /^\d/.test(title.slice(match.index + match[0].length + 1));
    const beforeVersionDot =
      before === "." && /\d/.test(title[match.index - 2] ?? "");
    const contextBefore = title
      .slice(Math.max(0, match.index - 24), match.index)
      .toLowerCase();
    const versionContext = /\b(version|versi|v)\s*$/.test(contextBefore);
    if (
      afterVersionDot ||
      beforeVersionDot ||
      versionContext ||
      !(minuteText || prefix || markerText)
    )
      continue;

    // Jangan berhenti di kandidat pertama: "2.15" dalam nomor versi bisa
    // tampak seperti jam, sedangkan "at 3pm" kemudian adalah waktu yang
    // jauh lebih eksplisit. Prefix at/jam dan marker pm/am memberi skor
    // terbesar; angka dotted tanpa konteks tetap kandidat, tetapi lemah.
    const score =
      (prefix ? 100 : 0) +
      (markerText ? 50 : 0) +
      (match[0].includes(":") ? 30 : 0) +
      (minuteText ? 10 : 0);
    if (score > timeScore) {
      timeMatch = match;
      timeScore = score;
    }
  }
  if (timeMatch) {
    const [, , hourText, minuteText, markerText] = timeMatch;
    let hour = Number(hourText);
    const minute = Number(minuteText ?? 0);
    const marker = (markerText ?? "").toLowerCase();
    const afternoon =
      marker === "pm" || marker === "sore" || marker === "malam";
    if (afternoon && hour < 12) hour += 12;
    if ((marker === "am" || marker === "pagi") && hour === 12) hour = 0;
    if (hour <= 23 && minute <= 59) {
      if (dueDate === null) {
        const candidate = new Date(now);
        candidate.setHours(hour, minute, 0, 0);
        if (candidate.getTime() <= now.getTime())
          candidate.setDate(candidate.getDate() + 1);
        dueDate = Math.floor(candidate.getTime() / 1000);
      } else {
        const date = new Date(dueDate * 1000);
        date.setHours(hour, minute, 0, 0);
        dueDate = Math.floor(date.getTime() / 1000);
      }
      // Hapus tepat occurrence yang dipilih. String.replace biasa menghapus
      // kemunculan pertama, sehingga "2.15" di akhir bisa salah memotong
      // versi "2.15.0" di awal kalimat.
      let removeEnd = timeMatch.index + timeMatch[0].length;
      // Titik yang langsung menempel setelah jam adalah punctuation kalimat,
      // jadi ikut dibuang bersama teks waktu.
      if (title[removeEnd] === "." && !/\d/.test(title[removeEnd + 1] ?? ""))
        removeEnd += 1;
      title = `${title.slice(0, timeMatch.index)} ${title.slice(removeEnd)}`
        .replace(/\s+/g, " ")
        .trim();
    }
  }

  return {
    title: title.replace(/^[\s:;-]+|[\s:;-]+$/g, ""),
    dueDate,
    priority,
    recurrence,
  };
}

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

  // Scan jam pada input asli sebelum kata tanggal/prioritas dibuang. Ini
  // menjaga konteks seperti "version" tetap akurat dan memungkinkan kandidat
  // eksplisit ("at 3pm") menang atas angka ambigu di alamat/nomor versi.
  const timePattern =
    /\b(?:(at|jam)\s+)?([01]?\d|2[0-3])(?:[:.]([0-5]\d))?(?:\s*(am|pm|pagi|sore|malam))?\b/gi;
  let timeMatch: RegExpExecArray | null = null;
  let timeScore = -1;
  for (const match of title.matchAll(timePattern)) {
    const [, prefix, , minuteText, markerText] = match;
    const before = match.index > 0 ? title[match.index - 1] : "";
    const after = title[match.index + match[0].length] ?? "";
    const afterVersionDot =
      after === "." &&
      /^\d/.test(title.slice(match.index + match[0].length + 1));
    const beforeVersionDot =
      before === "." && /\d/.test(title[match.index - 2] ?? "");
    const contextBefore = title
      .slice(Math.max(0, match.index - 24), match.index)
      .toLowerCase();
    const versionContext = /\b(version|versi|v)\s*$/.test(contextBefore);
    const timestampContext = /\b(timestamp|time stamp)\s*$/.test(contextBefore);
    const sectionContext = /\b(chapter|section|page|episode|part)\s*$/.test(
      contextBefore,
    );
    const currencyAmount = /^\$|^£|^€/.test(
      title.slice(Math.max(0, match.index - 1), match.index),
    );
    const following = title.slice(match.index + match[0].length);
    const streetContext =
      /^\s+(?:[A-Za-z0-9][\w'.-]*\s+){0,3}(?:street|st|road|rd|avenue|ave|lane|ln|boulevard|blvd|drive|dr)\b/i.test(
        following,
      );
    const playbackOffsetContext =
      /^\s+(?:in|within)\s+(?:the\s+)?(?:recording|video|audio|playback|footage)\b/i.test(
        following,
      );
    const amPmLiteral = /^\s*\/\s*(?:pm|am)\b/i.test(following);
    if (
      afterVersionDot ||
      beforeVersionDot ||
      (versionContext && match[0].includes(".") && !markerText) ||
      timestampContext ||
      currencyAmount ||
      playbackOffsetContext ||
      amPmLiteral ||
      (sectionContext && minuteText && !markerText && !prefix) ||
      (prefix && !minuteText && !markerText && streetContext) ||
      !(minuteText || prefix || markerText) ||
      (minuteText &&
        match[0].includes(".") &&
        !prefix &&
        !markerText &&
        !(
          /^\s*[.!?]?\s*$/.test(following) ||
          /^\s+(today|tomorrow|besok|hari ini|lusa|next week|minggu depan)\b/i.test(
            following,
          )
        ))
    )
      continue;
    // Marker pm/am adalah bukti jam paling kuat. Prefix at/jam pada angka
    // polos sengaja lebih lemah karena bisa berarti alamat ("at 5 Main St").
    const score =
      (markerText ? 100 : 0) +
      (match[0].includes(":") ? 60 : 0) +
      (prefix ? 120 : 0) +
      (minuteText ? 20 : 0);
    if (score >= timeScore) {
      timeMatch = match;
      timeScore = score;
    }
  }

  let parsedHour: number | null = null;
  let parsedMinute = 0;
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
      parsedHour = hour;
      parsedMinute = minute;
      let removeEnd = timeMatch.index + timeMatch[0].length;
      if (title[removeEnd] === "." && !/\d/.test(title[removeEnd + 1] ?? ""))
        removeEnd += 1;
      title = `${title.slice(0, timeMatch.index)} ${title.slice(removeEnd)}`
        .replace(/\s+/g, " ")
        .trim();
    }
  }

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

  if (parsedHour !== null) {
    if (dueDate === null) {
      const candidate = new Date(now);
      candidate.setHours(parsedHour, parsedMinute, 0, 0);
      if (candidate.getTime() <= now.getTime())
        candidate.setDate(candidate.getDate() + 1);
      dueDate = Math.floor(candidate.getTime() / 1000);
    } else {
      const date = new Date(dueDate * 1000);
      date.setHours(parsedHour, parsedMinute, 0, 0);
      dueDate = Math.floor(date.getTime() / 1000);
    }
  }

  return {
    title: title.replace(/^[\s:;,-]+|[\s:;,-]+$/g, ""),
    dueDate,
    priority,
    recurrence,
  };
}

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

function dayStart(offsetDays: number): number {
  const date = new Date();
  date.setHours(12, 0, 0, 0);
  date.setDate(date.getDate() + offsetDays);
  return Math.floor(date.getTime() / 1000);
}

function nextWeekday(target: number): number {
  const date = new Date();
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
  void now;
  let title = input.trim();
  let dueDate: number | null = null;
  let priority = "medium";
  let recurrence: QuickAddTask["recurrence"] = "";

  const recurrences: Array<[RegExp, QuickAddTask["recurrence"]]> = [
    [/\b(every weekday|tiap hari kerja|setiap hari kerja)\b/i, "weekdays"],
    [/\b(every day|daily|tiap hari|setiap hari)\b/i, "daily"],
    [/\b(every week|weekly|tiap minggu|setiap minggu|mingguan)\b/i, "weekly"],
    [/\b(every month|monthly|tiap bulan|setiap bulan|bulanan)\b/i, "monthly"],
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
      dueDate = dayStart(offset);
      title = removePattern(title, pattern);
      break;
    }
  }

  if (dueDate === null) {
    for (const [name, weekday] of Object.entries(WEEKDAYS)) {
      const pattern = new RegExp(`\\b(on )?${name}\\b`, "i");
      if (pattern.test(title)) {
        dueDate = nextWeekday(weekday);
        title = removePattern(title, pattern);
        break;
      }
    }
  }

  return {
    title: title.replace(/^[\s:;,-]+|[\s:;,-]+$/g, ""),
    dueDate,
    priority,
    recurrence,
  };
}

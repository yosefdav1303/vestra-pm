import { DAY_SECS } from "@/renderer/lib/planning";

function utcDay(date: Date): number {
  return Math.floor(
    Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) /
      DAY_SECS /
      1000,
  );
}

/** Apakah seri recurrence punya occurrence pada key "YYYY-MM-DD". */
export function recurrenceOnDay(
  recurrence: string,
  anchorUnix: number,
  key: string,
): boolean {
  const target = new Date(`${key}T12:00:00`);
  const anchor = new Date(anchorUnix * 1000);
  const anchorDay = utcDay(anchor);
  const targetDay = utcDay(target);
  if (targetDay < anchorDay) return false;
  if (recurrence === "daily") return true;
  if (recurrence === "weekdays") {
    const day = target.getDay();
    return day >= 1 && day <= 5;
  }
  if (recurrence === "weekly") return (targetDay - anchorDay) % 7 === 0;
  if (recurrence === "monthly") {
    const last = new Date(
      target.getFullYear(),
      target.getMonth() + 1,
      0,
    ).getDate();
    return target.getDate() === Math.min(anchor.getDate(), last);
  }
  return false;
}

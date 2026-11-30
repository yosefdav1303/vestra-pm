import { Check } from "lucide-react";
import { t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayStart, formatDay } from "@/renderer/lib/planning";
import { cn } from "@/renderer/lib/utils";

/** Warna chip mockup per prioritas. */
export const PRIORITY_CHIP: Record<string, string> = {
  urgent: "r",
  high: "a",
  medium: "b",
  low: "",
};

export const STATUS_TONE: Record<TaskStatus, string> = {
  todo: "b",
  in_progress: "a",
  blocked: "r",
  done: "g",
  cancelled: "",
};

export function PriorityChip({ priority }: { priority: string }) {
  return (
    <span className={cn("chip", PRIORITY_CHIP[priority] ?? "")}>
      {priority}
    </span>
  );
}

/** Kotak centang mockup (`.cb`). Task blocked tidak bisa dicentang. */
export function Cb({
  task,
  onToggle,
}: {
  task: Pick<Task, "status" | "title">;
  onToggle?: () => void;
}) {
  const done = task.status === "done";
  return (
    <button
      type="button"
      className={cn("cb", done && "done")}
      aria-label={
        done ? t("Reopen: {0}", task.title) : t("Mark done: {0}", task.title)
      }
      title={
        task.status === "blocked"
          ? t("Task is blocked — unblock it first")
          : undefined
      }
      disabled={!onToggle || task.status === "blocked"}
      onClick={(event) => {
        event.stopPropagation();
        onToggle?.();
      }}
    >
      {done ? <Check /> : null}
    </button>
  );
}

/** Jatuh tempo: chip merah bila terlambat, kuning bila hari ini. */
export function Due({ task }: { task: Task }) {
  if (task.dueDate === null) return null;
  const start = dayStart();
  const open = task.status !== "done" && task.status !== "cancelled";
  if (open && task.dueDate < start) {
    return (
      <span className="chip r">
        {Math.max(1, Math.floor((start - task.dueDate) / DAY_SECS))} {t("days")}
      </span>
    );
  }
  if (task.dueDate < start + DAY_SECS && task.dueDate >= start) {
    return <span className="chip a">{t("today")}</span>;
  }
  return <span className="dim">{formatDay(task.dueDate)}</span>;
}

/** "12 mnt", "2 jam", "kemarin", lalu tanggal. */
export function shortAgo(unix: number): string {
  const seconds = Math.max(0, Math.floor(Date.now() / 1000) - unix);
  if (seconds < 60) return t("new");
  if (seconds < 3600) return t("{0} min", Math.floor(seconds / 60));
  if (seconds < DAY_SECS) return t("{0} h", Math.floor(seconds / 3600));
  if (seconds < 2 * DAY_SECS) return t("yesterday");
  return formatDay(unix);
}

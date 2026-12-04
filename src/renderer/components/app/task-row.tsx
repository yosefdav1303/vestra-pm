import { Check, Timer } from "lucide-react";
import type { ReactNode } from "react";
import { t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayStart, formatDay } from "@/renderer/lib/planning";
import { priorityClass } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

export function DueBadge({ task }: { task: Task }) {
  if (task.dueDate === null) return null;
  const start = dayStart();
  const open = task.status !== "done" && task.status !== "cancelled";
  const late = open && task.dueDate < start;
  const today = task.dueDate >= start && task.dueDate < start + DAY_SECS;
  return (
    <span
      className={cn(
        "shrink-0 rounded-full px-1.5 py-0.5 text-[9.5px] font-bold",
        late
          ? "bg-red-500/15 text-red-300"
          : today
            ? "bg-amber-500/15 text-amber-300"
            : "text-muted-foreground",
      )}
    >
      {late
        ? t("{0} days", Math.ceil((start - task.dueDate) / DAY_SECS))
        : today
          ? t("today")
          : formatDay(task.dueDate)}
    </span>
  );
}

/** Baris task ringkas: centang selesai, buka detail, mulai fokus. */
export function TaskRow({
  task,
  projectName,
  onOpen,
  onComplete,
  onFocus,
  extra,
  className,
}: {
  task: Task;
  projectName?: string;
  onOpen: () => void;
  onComplete?: () => void;
  onFocus?: () => void;
  extra?: ReactNode;
  className?: string;
}) {
  const done = task.status === "done";
  return (
    <div
      className={cn(
        "group flex items-center gap-2.5 rounded-lg px-2.5 py-2 transition-colors hover:bg-secondary/50",
        className,
      )}
    >
      <button
        type="button"
        aria-label={done ? t("Already done") : t("Mark done: {0}", task.title)}
        disabled={done || !onComplete || task.status === "blocked"}
        onClick={onComplete}
        className={cn(
          "relative grid size-4 shrink-0 place-items-center rounded-[5px] border transition-colors after:absolute after:-inset-1 after:content-['']",
          done
            ? "border-emerald-400 bg-emerald-400 text-background"
            : "border-border hover:border-emerald-400 disabled:opacity-40",
        )}
      >
        {done ? <Check className="size-3" /> : null}
      </button>
      <button
        type="button"
        onClick={onOpen}
        className={cn(
          "min-w-0 flex-1 truncate text-left text-[12.5px] font-medium",
          done && "text-muted-foreground line-through",
        )}
      >
        {task.title}
      </button>
      {task.status === "blocked" ? (
        <span className="shrink-0 rounded-full bg-red-500/15 px-1.5 py-0.5 text-[9.5px] font-bold text-red-300">
          blocked
        </span>
      ) : null}
      <span
        className={cn(
          "shrink-0 rounded-full px-1.5 py-0.5 text-[9.5px] font-bold",
          priorityClass(task.priority),
        )}
      >
        {task.priority}
      </span>
      {projectName ? (
        <span className="hidden max-w-[130px] shrink-0 truncate rounded-full bg-secondary px-1.5 py-0.5 text-[9.5px] font-bold text-muted-foreground md:inline">
          {projectName}
        </span>
      ) : null}
      <DueBadge task={task} />
      {extra}
      {onFocus && !done ? (
        <button
          type="button"
          aria-label={t("Start focus: {0}", task.title)}
          onClick={onFocus}
          className="grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground opacity-0 transition-opacity hover:bg-secondary hover:text-amber-300 focus-visible:opacity-100 group-hover:opacity-100"
        >
          <Timer className="size-3.5" />
        </button>
      ) : null}
    </div>
  );
}

import { TaskBoard } from "@/renderer/components/app/task-board";
import { useCreateTask, useSetTaskStatus } from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayStart, formatDay } from "@/renderer/lib/planning";
import { statusPath } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

type Props = { items: Task[]; onOpen: (id: number) => void };

/** Board satu project: kolom dengan input tetap, seret atau panah untuk memindah. */
export function ProjectBoard({
  items,
  onOpen,
  projectId,
}: Props & { projectId: number | null }) {
  const createTask = useCreateTask();
  const setStatus = useSetTaskStatus();
  return (
    <div className="pw-board">
      <TaskBoard
        items={items}
        onOpen={onOpen}
        adding={createTask.isPending}
        onAdd={(status, text) => {
          createTask.mutate(
            {
              title: text,
              description: "",
              priority: "medium",
              projectId,
              sprintId: null,
            },
            {
              onSuccess: (task) => {
                void (async () => {
                  for (const nextStatus of statusPath("backlog", status).slice(
                    1,
                  )) {
                    await setStatus.mutateAsync({ id: task.id, nextStatus });
                  }
                })().catch(() => undefined);
              },
            },
          );
        }}
      />
    </div>
  );
}

export function ProjectTimeline({ items, onOpen }: Props) {
  const today = dayStart();
  const dated = items
    .filter((task) => task.dueDate !== null || task.startDate !== null)
    .map((task) => {
      const end = task.dueDate ?? task.startDate ?? today;
      const start = Math.min(task.startDate ?? end, end);
      return { task, start, end };
    })
    .sort((a, b) => a.start - b.start);
  const undated = items.filter(
    (task) => task.dueDate === null && task.startDate === null,
  );

  if (dated.length === 0) {
    return (
      <div className="card pad note">
        {t(
          "No dates yet. Give a task a start or due date to see it on the timeline.",
        )}
      </div>
    );
  }

  const from = Math.min(today, ...dated.map((row) => row.start));
  const to = Math.max(today, ...dated.map((row) => row.end)) + DAY_SECS;
  const span = Math.max(to - from, 14 * DAY_SECS);
  const at = (unix: number) => ((unix - from) / span) * 100;

  return (
    <div className="card pw-tl">
      <div className="pw-tl-head note">
        <span />
        <span className="row">
          <span>{formatDay(from)}</span>
          <span className="sp">{formatDay(from + span - DAY_SECS)}</span>
        </span>
      </div>
      {dated.map(({ task, start, end }) => {
        // Terlambat hanya kalau tenggatnya lewat; tanggal mulai bukan tenggat.
        const late =
          task.status !== "done" &&
          task.dueDate !== null &&
          task.dueDate < today;
        return (
          <div key={task.id} className="pw-tl-row">
            <button
              type="button"
              className="tl trunc"
              onClick={() => onOpen(task.id)}
            >
              {task.title}
            </button>
            <div className="pw-tl-track">
              <i className="pw-tl-now" style={{ left: `${at(today)}%` }} />
              <button
                type="button"
                className={cn("pw-tl-bar", `st-${task.status}`, late && "late")}
                style={{
                  left: `${at(start)}%`,
                  width: `${Math.max(1.5, at(end + DAY_SECS) - at(start))}%`,
                }}
                title={`${formatDay(start)} – ${formatDay(end)}`}
                aria-label={`${task.title}: ${formatDay(start)} – ${formatDay(end)}`}
                onClick={() => onOpen(task.id)}
              />
            </div>
          </div>
        );
      })}
      {undated.length > 0 ? (
        <div className="note pad">
          {t("{0} tasks without dates are not shown.", undated.length)}
        </div>
      ) : null}
    </div>
  );
}

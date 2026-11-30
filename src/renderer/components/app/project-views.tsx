import { useState } from "react";
import { Due, PRIORITY_CHIP, STATUS_TONE } from "@/renderer/components/app/v2";
import { useSetTaskStatus } from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayStart, formatDay } from "@/renderer/lib/planning";
import { ALLOWED_STATUS, STATUS_LABEL } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

const COLUMNS: TaskStatus[] = ["todo", "in_progress", "blocked", "done"];

function code(task: Task): string {
  return task.requirement || `TSK-${String(task.id).padStart(3, "0")}`;
}

type Props = { items: Task[]; onOpen: (id: number) => void };

/** Board satu project: task per status, seret kartu untuk mengubah status. */
export function ProjectBoard({ items, onOpen }: Props) {
  const setStatus = useSetTaskStatus();
  const [dragging, setDragging] = useState<Task | null>(null);
  const [over, setOver] = useState<TaskStatus | null>(null);

  const drop = (status: TaskStatus) => {
    setOver(null);
    if (
      dragging &&
      dragging.status !== status &&
      ALLOWED_STATUS[dragging.status].includes(status)
    ) {
      setStatus.mutate({ id: dragging.id, nextStatus: status });
    }
    setDragging(null);
  };

  return (
    <div className="board pw-board">
      {COLUMNS.map((status) => {
        const list = items.filter((task) => task.status === status);
        const denied =
          dragging !== null &&
          dragging.status !== status &&
          !ALLOWED_STATUS[dragging.status].includes(status);
        return (
          // biome-ignore lint/a11y/noStaticElementInteractions: kolom adalah target drop
          <div
            key={status}
            className={cn(
              "kcol",
              over === status && (denied ? "deny" : "over"),
            )}
            onDragOver={(event) => {
              event.preventDefault();
              setOver(status);
            }}
            onDrop={(event) => {
              event.preventDefault();
              drop(status);
            }}
          >
            <div className="row" style={{ padding: "2px 2px 4px" }}>
              <i className={cn("dot", STATUS_TONE[status])} />
              <b>{STATUS_LABEL[status]}</b>
              <span className="dim">{list.length}</span>
            </div>
            {list.map((task) => (
              // biome-ignore lint/a11y/useSemanticElements: kartu draggable berisi teks multi-baris
              <div
                key={task.id}
                role="button"
                tabIndex={0}
                draggable
                className="kcard"
                style={task.status === "done" ? { opacity: 0.6 } : undefined}
                onDragStart={(event) => {
                  // WebKitGTK membatalkan drag yang tidak membawa data.
                  event.dataTransfer.setData("text/plain", String(task.id));
                  event.dataTransfer.effectAllowed = "move";
                  setDragging(task);
                }}
                onDragEnd={() => {
                  setDragging(null);
                  setOver(null);
                }}
                onClick={() => onOpen(task.id)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") onOpen(task.id);
                }}
              >
                <div className="row">
                  <span className="id">{code(task)}</span>
                  <span className={cn("sp chip", PRIORITY_CHIP[task.priority])}>
                    {task.priority}
                  </span>
                </div>
                <p>{task.title}</p>
                <Due task={task} />
              </div>
            ))}
            {list.length === 0 ? (
              <span className="note">{t("No tasks here.")}</span>
            ) : null}
          </div>
        );
      })}
    </div>
  );
}

/** Timeline satu project: tiap task sebagai batang dari tanggal mulai ke tenggat. */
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
                className={cn(
                  "pw-tl-bar",
                  task.status === "done" ? "done" : late && "late",
                )}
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

import { GripVertical, Plus, Trash2 } from "lucide-react";
import { type FormEvent, useId, useState } from "react";
import { PRIORITY_CHIP } from "@/renderer/components/app/v2";
import { Button } from "@/renderer/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/renderer/components/ui/dialog";
import { useArchiveTask, useSetTaskStatus } from "@/renderer/hooks/use-tasks";
import { t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayStart, formatDay } from "@/renderer/lib/planning";
import { ALLOWED_STATUS, STATUS_LABEL } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";

export const BOARD_COLUMNS: TaskStatus[] = [
  "backlog",
  "todo",
  "in_progress",
  "review",
  "done",
];

/** Warna dan nama project yang ditampilkan di kartu, bila board campuran. */
export type CardProject = { color: string; name: string } | null;

type BoardProps = {
  items: Task[];
  onOpen: (id: number) => void;
  /** Dipanggil saat input kolom dikirim; tanpa ini input tidak ditampilkan. */
  onAdd?: (status: TaskStatus, title: string) => void;
  /** Project pemilik kartu (modus semua project); `null` menyembunyikan barisnya. */
  projectOf?: (task: Task) => CardProject;
  adding?: boolean;
};

function code(task: Task): string {
  return task.requirement || `TSK-${String(task.id).padStart(3, "0")}`;
}

// Drag yang sedang berjalan di level modul: tiap TaskBoard punya state
// sendiri, jadi drop di swimlane lain hanya bisa membaca payload ini.
let activeDrag: { id: number; status: TaskStatus; title: string } | null = null;

// Panah memindahkan ke kolom terdekat di arah itu yang transisinya valid;
// kolom yang tidak valid dilompati.
function moveTarget(status: TaskStatus, direction: 1 | -1): TaskStatus | null {
  for (
    let index = BOARD_COLUMNS.indexOf(status) + direction;
    index >= 0 && index < BOARD_COLUMNS.length;
    index += direction
  ) {
    const next = BOARD_COLUMNS[index];
    if (ALLOWED_STATUS[status].includes(next)) return next;
  }
  return null;
}

/** Kartu board: diseret antar kolom atau dipindah dengan panah kiri/kanan. */
function Card({
  task,
  project,
  onOpen,
  onDragEnd,
  onMove,
}: {
  task: Task;
  project: CardProject | undefined;
  onOpen: (id: number) => void;
  onDragEnd: () => void;
  onMove: (
    id: number,
    from: TaskStatus,
    nextStatus: TaskStatus,
    title: string,
  ) => void;
}) {
  const archiveTask = useArchiveTask();
  const start = dayStart();
  const late =
    task.status !== "done" && task.dueDate !== null && task.dueDate < start;
  const today =
    task.status !== "done" &&
    task.dueDate !== null &&
    task.dueDate >= start &&
    task.dueDate < start + DAY_SECS;
  const level =
    task.priority === "urgent" || task.priority === "high"
      ? 3
      : task.priority === "medium"
        ? 2
        : 1;
  return (
    // biome-ignore lint/a11y/useSemanticElements: kartu draggable berisi teks multi-baris
    <div
      role="button"
      tabIndex={0}
      draggable
      className="kcard"
      style={task.status === "done" ? { opacity: 0.6 } : undefined}
      onDragStart={(event) => {
        // WebKitGTK membatalkan drag yang tidak membawa data.
        event.dataTransfer.setData("text/plain", String(task.id));
        event.dataTransfer.effectAllowed = "move";
        activeDrag = { id: task.id, status: task.status, title: task.title };
      }}
      onDragEnd={() => {
        activeDrag = null;
        onDragEnd();
      }}
      onClick={() => onOpen(task.id)}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          onOpen(task.id);
          return;
        }
        // Panah kiri/kanan memindahkan kartu tanpa drag-and-drop.
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        const next = moveTarget(
          task.status,
          event.key === "ArrowRight" ? 1 : -1,
        );
        if (!next) return;
        event.preventDefault();
        onMove(task.id, task.status, next, task.title);
      }}
    >
      <div className="row">
        {project ? (
          <span className="row kcard-proj">
            <span className="pdot" style={{ background: project.color }} />
            {project.name}
          </span>
        ) : null}
        <span className="sp" />
        <button
          type="button"
          className="ib kcard-del"
          aria-label={t("Archive task {0}", task.title)}
          title={t("Archive task")}
          disabled={archiveTask.isPending}
          onClick={(event) => {
            event.stopPropagation();
            archiveTask.mutate(task.id);
          }}
          onKeyDown={(event) => event.stopPropagation()}
        >
          <Trash2 />
        </button>
        <GripVertical className="kcard-grip" aria-hidden />
      </div>
      <p>{task.title}</p>
      <div className="row" style={{ fontSize: 11.5 }}>
        <span className="id">{code(task)}</span>
        <span
          className={cn("kbars", PRIORITY_CHIP[task.priority])}
          role="img"
          aria-label={t("Priority {0}", task.priority)}
          title={task.priority}
        >
          {[1, 2, 3].map((step) => (
            <i key={step} className={step <= level ? "on" : undefined} />
          ))}
        </span>
        <span
          className={cn("row", late ? "red" : today ? "amber" : "mut")}
          style={{ gap: 5 }}
        >
          {task.status === "done" && task.completedAt
            ? t("done {0}", formatDay(task.completedAt))
            : task.dueDate === null
              ? t("no due date")
              : late
                ? t(
                    "{0} days overdue",
                    Math.ceil((start - task.dueDate) / DAY_SECS),
                  )
                : today
                  ? t("today")
                  : formatDay(task.dueDate)}
        </span>
        <span className="sp mut">
          {task.estimate ? t("{0} points", task.estimate) : ""}
        </span>
        {task.owner ? (
          <span className="av">{task.owner[0].toUpperCase()}</span>
        ) : null}
      </div>
    </div>
  );
}

function ColumnInput({
  id,
  status,
  onAdd,
  disabled,
}: {
  id: string;
  status: TaskStatus;
  onAdd: (status: TaskStatus, title: string) => void;
  disabled?: boolean;
}) {
  const [title, setTitle] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const text = title.trim();
    if (!text) return;
    onAdd(status, text);
    setTitle("");
  };
  return (
    <form className="kadd" onSubmit={submit}>
      <Plus aria-hidden />
      <input
        id={id}
        className="inp"
        value={title}
        disabled={disabled}
        aria-label={t("Add task {0}", STATUS_LABEL[status])}
        placeholder={t("Add task")}
        onChange={(event) => setTitle(event.target.value)}
      />
    </form>
  );
}

/** Board lima kolom dengan input tetap di tiap kolom dan drag-and-drop. */
export function TaskBoard({
  items,
  onOpen,
  onAdd,
  projectOf,
  adding,
}: BoardProps) {
  const setStatus = useSetTaskStatus();
  const boardId = useId();
  const [over, setOver] = useState<TaskStatus | null>(null);
  const [showAllDone, setShowAllDone] = useState(false);
  const [reopen, setReopen] = useState<{
    id: number;
    nextStatus: TaskStatus;
    title: string;
  } | null>(null);

  const move = (
    id: number,
    from: TaskStatus,
    nextStatus: TaskStatus,
    title: string,
  ) => {
    if (from === nextStatus || !ALLOWED_STATUS[from].includes(nextStatus)) {
      return;
    }
    if (from === "done") {
      setReopen({ id, nextStatus, title });
      return;
    }
    setStatus.mutate({ id, nextStatus });
  };

  const drop = (status: TaskStatus) => {
    setOver(null);
    if (activeDrag) {
      move(activeDrag.id, activeDrag.status, status, activeDrag.title);
    }
  };

  return (
    <>
      <div className="board">
        {BOARD_COLUMNS.map((status) => {
          const list = items.filter((task) => task.status === status);
          const denied =
            activeDrag !== null &&
            activeDrag.status !== status &&
            !ALLOWED_STATUS[activeDrag.status].includes(status);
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
                <i className={cn("kstat", status)} />
                <b>{STATUS_LABEL[status]}</b>
                <span className="dim">{list.length}</span>
                {status === "in_progress" ? (
                  <span className={cn("chip sp", list.length > 3 && "r")}>
                    {t("Limit {0} / 3", list.length)}
                  </span>
                ) : null}
                {onAdd ? (
                  <button
                    type="button"
                    className={cn(
                      "ib khead-add",
                      status !== "in_progress" && "sp",
                    )}
                    aria-label={t("Add task {0}", STATUS_LABEL[status])}
                    onClick={() =>
                      document.getElementById(`${boardId}-${status}`)?.focus()
                    }
                  >
                    <Plus />
                  </button>
                ) : null}
              </div>
              {(status === "done" && !showAllDone
                ? list.slice(0, 3)
                : list
              ).map((task) => (
                <Card
                  key={task.id}
                  task={task}
                  project={projectOf?.(task)}
                  onOpen={onOpen}
                  onDragEnd={() => setOver(null)}
                  onMove={move}
                />
              ))}
              {status === "done" && list.length > 3 ? (
                <button
                  type="button"
                  className="note"
                  style={{ textAlign: "center", padding: 4, fontSize: 11.5 }}
                  onClick={() => setShowAllDone((value) => !value)}
                >
                  {showAllDone
                    ? t("Compact")
                    : t("+ {0} more done tasks", list.length - 3)}
                </button>
              ) : null}
              {onAdd ? (
                <ColumnInput
                  id={`${boardId}-${status}`}
                  status={status}
                  onAdd={onAdd}
                  disabled={adding}
                />
              ) : null}
            </div>
          );
        })}
      </div>
      <Dialog
        open={reopen !== null}
        onOpenChange={(open) => {
          if (!open) setReopen(null);
        }}
      >
        <DialogContent
          className="sm:max-w-md"
          showCloseButton={false}
          onInteractOutside={(event) => event.preventDefault()}
        >
          <DialogHeader>
            <DialogTitle>{t("Move out of Done?")}</DialogTitle>
            <DialogDescription>
              {t(
                "Warning: this task is already marked done. Moving it will reopen the task and clear its completion date.",
              )}
            </DialogDescription>
          </DialogHeader>
          {reopen?.title ? (
            <div className="rounded-md border bg-secondary/40 px-3 py-2 text-sm font-medium">
              {reopen.title}
            </div>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => setReopen(null)}
            >
              {t("Keep done")}
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={setStatus.isPending}
              onClick={() => {
                if (!reopen) return;
                setStatus.mutate({
                  id: reopen.id,
                  nextStatus: reopen.nextStatus,
                });
                setReopen(null);
              }}
            >
              {reopen
                ? t("Move to {0}", STATUS_LABEL[reopen.nextStatus])
                : t("Move")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

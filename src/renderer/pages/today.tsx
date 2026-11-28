import {
  ArrowUpRight,
  CalendarDays,
  CircleDot,
  Inbox,
  Loader2,
  NotebookPen,
  Plus,
  Repeat2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import { Textarea } from "@/renderer/components/ui/textarea";
import {
  useDailyNote,
  useNotes,
  useUpdateNote,
} from "@/renderer/hooks/use-notes";
import { useSetTaskStatus, useTasks } from "@/renderer/hooks/use-tasks";
import { todayLabel } from "@/renderer/lib/format";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const priorityRank: Record<string, number> = {
  urgent: 0,
  high: 1,
  medium: 2,
  low: 3,
};

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

type View = "today" | "blocked" | "urgent" | "recurring" | "unscheduled";

function dayKey(date = new Date()) {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function startOfToday() {
  const date = new Date();
  date.setHours(0, 0, 0, 0);
  return Math.floor(date.getTime() / 1000);
}

function nextDayStart(startSeconds: number) {
  const end = new Date(startSeconds * 1000);
  end.setDate(end.getDate() + 1);
  return Math.floor(end.getTime() / 1000);
}

function hasDailyTag(tags: string, key: string) {
  return tags
    .split(",")
    .map((tag) => tag.trim())
    .includes(`daily:${key}`);
}

function TaskRow({ task }: { task: Task }) {
  const setStatus = useSetTaskStatus();
  return (
    <label className="flex min-h-[38px] cursor-pointer items-center gap-2.5 rounded-[9px] px-2 py-1.5 transition-colors hover:bg-secondary/50">
      <input
        type="checkbox"
        className="size-[15px] accent-foreground"
        checked={task.status === "done"}
        disabled={setStatus.isPending || task.status === "blocked"}
        onChange={() =>
          setStatus.mutate({
            id: task.id,
            nextStatus: task.status === "done" ? "todo" : "done",
          })
        }
      />
      <span className="min-w-0 flex-1 truncate text-sm font-semibold">
        {task.title}
      </span>
      {task.recurrence !== "none" ? (
        <span className="flex shrink-0 items-center gap-1 rounded-full bg-emerald-500/10 px-2 py-0.5 text-xs font-bold text-emerald-300">
          <Repeat2 className="size-3" /> {task.recurrence}
        </span>
      ) : null}
      <span
        className={cn(
          "shrink-0 rounded-full px-2 py-0.5 text-xs font-bold",
          priorityTone[task.priority] ?? priorityTone.low,
        )}
      >
        {task.priority}
      </span>
    </label>
  );
}

function TaskGroup({
  title,
  tone,
  tasks,
}: {
  title: string;
  tone: string;
  tasks: Task[];
}) {
  return (
    <section className="min-w-0 rounded-xl border border-border/70 bg-background/30 p-3">
      <div className="mb-2 flex items-center justify-between gap-2">
        <span
          className={cn("text-xs font-bold uppercase tracking-[0.1em]", tone)}
        >
          {title}
        </span>
        <span className="text-xs text-muted-foreground">{tasks.length}</span>
      </div>
      {tasks.length === 0 ? (
        <p className="rounded-lg border border-dashed border-border/60 px-2 py-4 text-center text-xs text-muted-foreground">
          Tidak ada task.
        </p>
      ) : (
        <div className="grid gap-0.5">
          {tasks.map((task) => (
            <TaskRow key={task.id} task={task} />
          ))}
        </div>
      )}
    </section>
  );
}

export function TodayPage() {
  const tasks = useTasks();
  const notes = useNotes();
  const dailyNote = useDailyNote();
  const updateNote = useUpdateNote();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const navigate = useNavigate();
  const [view, setView] = useState<View>("today");
  const [dailyBody, setDailyBody] = useState("");

  const key = dayKey();
  const title = new Date().toLocaleDateString("id-ID", {
    day: "numeric",
    month: "long",
    year: "numeric",
  });
  const note = (notes.data ?? []).find((item) => hasDailyTag(item.tags, key));

  useEffect(() => {
    setDailyBody(note?.body ?? "");
  }, [note]);

  const visibleTasks = useMemo(() => {
    const active = (tasks.data ?? []).filter(
      (task) =>
        !["cancelled", "done"].includes(task.status) &&
        (!task.needsTriage || task.dueAt !== null),
    );
    return active.filter((task) => {
      if (view === "blocked") return task.status === "blocked";
      if (view === "urgent")
        return task.priority === "urgent" || task.priority === "high";
      if (view === "recurring") return task.recurrence !== "none";
      if (view === "unscheduled") return !task.dueAt;
      return true;
    });
  }, [tasks.data, view]);

  const start = startOfToday();
  const end = nextDayStart(start);
  const sortTasks = (items: Task[]) =>
    [...items].sort(
      (a, b) =>
        (priorityRank[a.priority] ?? 9) - (priorityRank[b.priority] ?? 9) ||
        (a.dueAt ?? Number.MAX_SAFE_INTEGER) -
          (b.dueAt ?? Number.MAX_SAFE_INTEGER),
    );
  const overdue = sortTasks(
    visibleTasks.filter((task) => task.dueAt !== null && task.dueAt < start),
  );
  const dueToday = sortTasks(
    visibleTasks.filter(
      (task) => task.dueAt !== null && task.dueAt >= start && task.dueAt < end,
    ),
  );
  const next = sortTasks(
    visibleTasks.filter((task) => task.dueAt === null || task.dueAt >= end),
  ).slice(0, 6);
  const triageCount = (tasks.data ?? []).filter(
    (task) => task.needsTriage,
  ).length;
  const recurringCount = (tasks.data ?? []).filter(
    (task) =>
      task.recurrence !== "none" &&
      !["cancelled", "done"].includes(task.status),
  ).length;

  const openDaily = async () => {
    const created =
      note ?? (await dailyNote.mutateAsync({ dateKey: key, title }));
    navigate(`/notes?note=${created.id}`);
  };

  const saveDaily = async () => {
    if (!note) return;
    await updateNote.mutateAsync({
      id: note.id,
      input: {
        title: note.title,
        folder: note.folder,
        tags: note.tags,
        body: dailyBody,
      },
    });
  };

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
            {todayLabel()}
          </p>
          <h1 className="mt-1.5 font-display text-[clamp(24px,2.7vw,34px)] font-extrabold tracking-tight">
            Hari ini
          </h1>
          <p className="mt-1.5 text-sm text-muted-foreground">
            {dueToday.length + overdue.length} task terjadwal · {overdue.length}{" "}
            overdue · {recurringCount} recurring aktif
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            className="h-9 text-xs"
            onClick={() => openQuickAdd("task")}
          >
            <Plus className="size-3.5" /> Task
          </Button>
          <Button asChild size="sm" className="h-9 text-xs">
            <Link to="/calendar">
              <CalendarDays className="size-3.5" /> Calendar
            </Link>
          </Button>
        </div>
      </header>

      <div className="flex flex-wrap items-center gap-1.5">
        {(
          [
            ["today", "Hari ini"],
            ["blocked", "Blocked"],
            ["urgent", "Urgent"],
            ["unscheduled", "Tanpa tanggal"],
            ["recurring", "Recurring"],
          ] as Array<[View, string]>
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => setView(id)}
            className={cn(
              "rounded-full px-3 py-1.5 text-xs font-bold transition-colors",
              view === id
                ? "bg-foreground text-background"
                : "bg-secondary text-muted-foreground hover:text-foreground",
            )}
          >
            {label}
          </button>
        ))}
        {triageCount ? (
          <Link
            to="/inbox"
            className="ml-auto flex items-center gap-1.5 rounded-full bg-rose-500/10 px-3 py-1.5 text-xs font-bold text-rose-300"
          >
            <Inbox className="size-3.5" /> {triageCount} perlu triage
          </Link>
        ) : null}
      </div>

      <section className="rounded-xl border border-border/70 bg-card/40 p-4">
        <div className="mb-3 flex items-center justify-between gap-3">
          <div>
            <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
              Fokus
            </p>
            <h2 className="mt-1 text-[17px] font-extrabold">Urutan kerja</h2>
          </div>
          <Badge variant="outline" className="h-5 text-xs">
            {visibleTasks.length} task dalam view
          </Badge>
        </div>
        <div className="grid gap-3 lg:grid-cols-3">
          <TaskGroup title="Terlambat" tone="text-rose-300" tasks={overdue} />
          <TaskGroup title="Hari ini" tone="text-amber-300" tasks={dueToday} />
          <TaskGroup title="Berikutnya" tone="text-sky-300" tasks={next} />
        </div>
      </section>

      <section className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_280px]">
        <article className="rounded-xl border border-border/70 bg-card/40 p-4">
          <div className="mb-3 flex items-start justify-between gap-3">
            <div>
              <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Daily note
              </p>
              <h2 className="mt-1 text-[17px] font-extrabold">{title}</h2>
            </div>
            <Button
              variant="outline"
              size="sm"
              className="h-8 text-xs"
              disabled={dailyNote.isPending}
              onClick={openDaily}
            >
              {dailyNote.isPending ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <NotebookPen className="size-3.5" />
              )}
              {note ? "Buka" : "Buat"}
            </Button>
          </div>
          {note ? (
            <div className="grid gap-3">
              <Textarea
                value={dailyBody}
                onChange={(event) => setDailyBody(event.target.value)}
                className="min-h-[170px] text-sm leading-7"
                placeholder="Agenda, catatan cepat, keputusan hari ini…"
              />
              <div className="flex items-center justify-between gap-3">
                <p className="text-xs text-muted-foreground">
                  Tersimpan sebagai note harian lokal.
                </p>
                <Button
                  size="sm"
                  className="h-8 text-xs"
                  disabled={updateNote.isPending || dailyBody === note.body}
                  onClick={saveDaily}
                >
                  {updateNote.isPending ? (
                    <Loader2 className="size-3.5 animate-spin" />
                  ) : null}
                  Simpan daily note
                </Button>
              </div>
            </div>
          ) : (
            <button
              type="button"
              onClick={openDaily}
              className="grid min-h-[150px] w-full place-items-center rounded-lg border border-dashed border-border/70 px-4 text-center transition-colors hover:bg-secondary/40"
            >
              <span>
                <span className="block text-sm font-bold">
                  Buat daily note hari ini
                </span>
                <span className="mt-1 block text-xs text-muted-foreground">
                  Template agenda dan catatan cepat dibuat otomatis.
                </span>
              </span>
            </button>
          )}
        </article>

        <article className="rounded-xl border border-border/70 bg-card/40 p-4">
          <p className="text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Ritme
          </p>
          <h2 className="mt-1 text-[17px] font-extrabold">Sinyal minggu ini</h2>
          <div className="mt-4 grid gap-3">
            <div className="flex items-center justify-between rounded-lg bg-secondary/60 px-3 py-2.5">
              <span className="flex items-center gap-2 text-xs font-bold">
                <CircleDot className="size-3.5 text-sky-300" /> Terjadwal
              </span>
              <strong className="text-sm">
                {(tasks.data ?? []).filter((task) => task.dueAt).length}
              </strong>
            </div>
            <div className="flex items-center justify-between rounded-lg bg-secondary/60 px-3 py-2.5">
              <span className="flex items-center gap-2 text-xs font-bold">
                <Repeat2 className="size-3.5 text-emerald-300" /> Recurring
              </span>
              <strong className="text-sm">{recurringCount}</strong>
            </div>
            <Link
              to="/notes"
              className="flex items-center justify-between rounded-lg border border-border/70 px-3 py-2.5 text-xs font-bold transition-colors hover:bg-secondary/50"
            >
              Knowledge base <ArrowUpRight className="size-3.5" />
            </Link>
          </div>
        </article>
      </section>
    </div>
  );
}

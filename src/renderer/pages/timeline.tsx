import { useQueryClient } from "@tanstack/react-query";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Diamond,
  Plus,
  Rows3,
} from "lucide-react";
import { type CSSProperties, type FormEvent, useMemo, useState } from "react";
import { toast } from "sonner";
import { Pick } from "@/renderer/components/app/pick";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { WorkTabs } from "@/renderer/components/app/work-tabs";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSetSprintDates, useSprints } from "@/renderer/hooks/use-sprints";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { dateLocale, t } from "@/renderer/lib/i18n";
import type { Sprint, Task } from "@/renderer/lib/ipc/schemas";
import { createSprint, setSprintDates } from "@/renderer/lib/ipc/sprints";
import { createTask, triageTask } from "@/renderer/lib/ipc/tasks";
import {
  DAY_SECS,
  dateInputToUnix,
  dayStart,
  unixToDateInput,
} from "@/renderer/lib/planning";
import { queryKeys } from "@/renderer/lib/query/keys";
import { cn } from "@/renderer/lib/utils";

type Zoom = "week" | "month" | "quarter";
const ZOOM: Record<Zoom, { weeks: number; label: string }> = {
  week: { weeks: 6, label: t("Week") },
  month: { weeks: 12, label: t("Month") },
  quarter: { weeks: 24, label: t("Quarter") },
};

type Row =
  | {
      kind: "project";
      key: string;
      name: string;
      start: number | null;
      end: number | null;
      percent: number;
      tone: string;
    }
  | { kind: "sprint"; key: string; name: string; sprint: Sprint; tone: string }
  | { kind: "task"; key: string; name: string; task: Task };

const TONE: Record<string, string> = {
  g: "var(--ok)",
  a: "var(--amber)",
  r: "var(--red)",
  b: "var(--blue)",
  v: "var(--violet)",
  n: "oklch(0.6 0 0)",
};

/** Warna task di Timeline sama dengan kolomnya di Board. */
const STATUS_BAR: Record<string, string> = {
  backlog: "n",
  todo: "b",
  in_progress: "a",
  review: "v",
  done: "g",
};

function short(date: Date, withYear = false): string {
  return date.toLocaleDateString(dateLocale(), {
    day: withYear ? undefined : "numeric",
    month: "short",
    year: withYear ? "numeric" : undefined,
  });
}

/** Titik task di timeline: tenggatnya, atau tanggal mulai kalau belum ada tenggat. */
function taskDay(task: Task): number | null {
  return task.dueDate ?? task.startDate;
}

export function TimelinePage() {
  const tasks = useTasks();
  const sprints = useSprints();
  const projects = useProjects();
  const setDates = useSetSprintDates();
  const [offset, setOffset] = useState(0);
  const [zoom, setZoom] = useState<Zoom>("month");
  const [grouped, setGrouped] = useState(true);
  const [milestones, setMilestones] = useState(true);
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [editing, setEditing] = useState<number | null>(null);
  const [openId, setOpenId] = useState<number | null>(null);
  const queryClient = useQueryClient();
  const [adding, setAdding] = useState(false);
  const [saving, setSaving] = useState(false);
  const [form, setForm] = useState({
    kind: "task" as "task" | "sprint",
    title: "",
    projectId: "",
    from: unixToDateInput(dayStart()),
    to: unixToDateInput(dayStart() + 13 * DAY_SECS),
  });

  const add = async (event: FormEvent) => {
    event.preventDefault();
    const title = form.title.trim();
    const from = dateInputToUnix(form.from);
    const to = dateInputToUnix(form.to);
    if (!title || saving) return;
    if (
      from === null ||
      (form.kind === "sprint" && (to === null || to < from))
    ) {
      toast.error(t("Pick valid dates first"));
      return;
    }
    const projectId = form.projectId ? Number(form.projectId) : null;
    setSaving(true);
    try {
      if (form.kind === "task") {
        const task = await createTask({
          title,
          description: "",
          priority: "medium",
          projectId,
          sprintId: null,
        });
        await triageTask(task.id, projectId, null, null, from);
        queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      } else {
        const sprint = await createSprint(title, "", projectId);
        await setSprintDates(sprint.id, from, to);
        queryClient.invalidateQueries({ queryKey: queryKeys.sprints });
      }
      toast.success(t('"{0}" added to the timeline', title));
      setForm({ ...form, title: "" });
      setAdding(false);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
      queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
      queryClient.invalidateQueries({ queryKey: queryKeys.sprints });
    } finally {
      setSaving(false);
    }
  };

  const weeks = ZOOM[zoom].weeks;
  const days = weeks * 7;
  // Rentang mulai Senin, dua minggu sebelum minggu ini.
  const rangeStart = useMemo(() => {
    const now = new Date();
    const monday = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() - ((now.getDay() + 6) % 7) - 14 + offset * 7,
    );
    return dayStart(monday);
  }, [offset]);
  // Hari dihitung lewat kalender, bukan kelipatan 86.400 detik, supaya
  // pergantian jam musim (DST) tidak menggeser kolom.
  const dayAt = (index: number) => {
    const base = new Date(rangeStart * 1000);
    return new Date(
      base.getFullYear(),
      base.getMonth(),
      base.getDate() + index,
    );
  };
  const today = dayStart();
  const dayIndex = (unix: number) =>
    Math.round((dayStart(new Date(unix * 1000)) - rangeStart) / DAY_SECS);
  const position = (unix: number) => (dayIndex(unix) / days) * 100;

  const live = useMemo(
    () => (tasks.data ?? []).filter((task) => task.status !== "cancelled"),
    [tasks.data],
  );

  const rows = useMemo(() => {
    const out: Row[] = [];
    const sprintList = sprints.data ?? [];
    const sprintRow = (sprint: Sprint): Row => {
      const late =
        sprint.endsAt !== null &&
        sprint.endsAt < today &&
        live.some(
          (task) => task.sprintId === sprint.id && task.status !== "done",
        );
      return {
        kind: "sprint",
        key: `s${sprint.id}`,
        name: sprint.name,
        sprint,
        tone: late ? "r" : "n",
      };
    };
    const taskRows = (items: Task[]): Row[] =>
      milestones
        ? items
            .filter((task) => taskDay(task) !== null)
            .sort((a, b) => (taskDay(a) ?? 0) - (taskDay(b) ?? 0))
            .map((task) => ({
              kind: "task",
              key: `t${task.id}`,
              name: task.title,
              task,
            }))
        : [];

    if (!grouped) {
      for (const sprint of sprintList) out.push(sprintRow(sprint));
      out.push(...taskRows(live));
      return out;
    }
    const groups = [
      ...(projects.data ?? []).map((project) => ({
        id: project.id as number | null,
        name: project.name,
      })),
      { id: null, name: t("No project") },
    ];
    for (const group of groups) {
      const items = live.filter(
        (task) => (task.projectId ?? null) === group.id,
      );
      const own = sprintList.filter(
        (sprint) => (sprint.projectId ?? null) === group.id,
      );
      if (items.length === 0 && own.length === 0) continue;
      const points = [
        ...own.flatMap((sprint) => [sprint.startsAt, sprint.endsAt]),
        ...items.map((task) => task.dueDate),
        ...items.map((task) => task.startDate),
      ].filter((value): value is number => value !== null);
      if (points.length === 0 && own.length === 0) continue;
      const done = items.filter((task) => task.status === "done").length;
      const late = items.some(
        (task) =>
          task.status !== "done" &&
          task.dueDate !== null &&
          task.dueDate < today,
      );
      const key = `p${group.id ?? 0}`;
      out.push({
        kind: "project",
        key,
        name: group.name,
        start: points.length ? Math.min(...points) : null,
        end: points.length ? Math.max(...points) : null,
        percent: items.length ? Math.round((done / items.length) * 100) : 0,
        tone: late ? "a" : group.id === null ? "n" : "g",
      });
      if (closed.has(key)) continue;
      for (const sprint of own) out.push(sprintRow(sprint));
      out.push(...taskRows(items));
    }
    return out;
  }, [sprints.data, projects.data, live, grouped, milestones, closed, today]);

  const bar = (
    start: number | null,
    end: number | null,
    tone: string,
    big: boolean,
  ): CSSProperties | null => {
    if (start === null && end === null) return null;
    const from = Math.max(0, dayIndex(start ?? end ?? 0));
    const to = Math.min(days, dayIndex(end ?? start ?? 0) + 1);
    if (to <= 0 || from >= days || to <= from) return null;
    const color = TONE[tone] ?? TONE.n;
    return {
      left: `${(from / days) * 100}%`,
      width: `${((to - from) / days) * 100}%`,
      top: big ? 11 : 9,
      height: big ? 22 : 18,
      background: `color-mix(in oklab, ${color} ${big ? 26 : 22}%, transparent)`,
      border: `1px solid color-mix(in oklab, ${color} 45%, transparent)`,
    };
  };

  const todayIndex = dayIndex(today);
  const openTask = live.find((task) => task.id === openId);
  const rangeLabel = `${short(dayAt(0), true)} – ${short(dayAt(days - 1), true)}`;

  return (
    <div className="col" style={{ height: "100%" }}>
      <Crumbs items={["Work", "Tasks", "Timeline"]} />
      <WorkTabs flush />
      <div className="row" style={{ padding: "14px 20px" }}>
        <h1 className="h1" style={{ fontSize: 22 }}>
          Timeline
        </h1>
        <span className="mut">{rangeLabel}</span>
        <button
          type="button"
          className="ib b"
          aria-label={t("Back")}
          onClick={() => setOffset((value) => value - Math.ceil(weeks / 3))}
        >
          <ChevronLeft />
        </button>
        <button
          type="button"
          className="ib b"
          aria-label={t("Forward")}
          onClick={() => setOffset((value) => value + Math.ceil(weeks / 3))}
        >
          <ChevronRight />
        </button>
        {offset !== 0 ? (
          <button type="button" className="btn sm" onClick={() => setOffset(0)}>
            {t("Today")}
          </button>
        ) : null}
        <span className="sp row">
          {(Object.keys(ZOOM) as Zoom[]).map((id) => (
            <button
              key={id}
              type="button"
              className={cn("btn sm", zoom !== id && "g")}
              aria-pressed={zoom === id}
              onClick={() => setZoom(id)}
            >
              {ZOOM[id].label}
            </button>
          ))}
          <button
            type="button"
            className="btn sm"
            aria-pressed={grouped}
            onClick={() => setGrouped((value) => !value)}
          >
            <Rows3 />
            {t("Group:")} {grouped ? "Project" : t("off")}
          </button>
          <button
            type="button"
            className={cn("btn sm", !milestones && "g")}
            aria-pressed={milestones}
            onClick={() => setMilestones((value) => !value)}
          >
            <Diamond />
            Milestone
          </button>
          <button
            type="button"
            className="btn p sm"
            aria-expanded={adding}
            onClick={() => setAdding((value) => !value)}
          >
            <Plus />
            {t("Add")}
          </button>
        </span>
      </div>

      {adding ? (
        <form className="row tl-add" onSubmit={add}>
          <Pick
            aria-label={t("Type")}
            value={form.kind}
            onChange={(event) =>
              setForm({
                ...form,
                kind: event.target.value as "task" | "sprint",
              })
            }
          >
            <option value="task">{t("Task with a due date")}</option>
            <option value="sprint">Sprint</option>
          </Pick>
          <input
            className="grow"
            // biome-ignore lint/a11y/noAutofocus: the form opens on request
            autoFocus
            aria-label={t("Name")}
            placeholder={
              form.kind === "task" ? t("Task name") : t("Sprint name")
            }
            value={form.title}
            onChange={(event) =>
              setForm({ ...form, title: event.target.value })
            }
          />
          <Pick
            aria-label="Project"
            value={form.projectId}
            onChange={(event) =>
              setForm({ ...form, projectId: event.target.value })
            }
          >
            <option value="">{t("No project")}</option>
            {(projects.data ?? [])
              .filter((project) => project.status !== "archived")
              .map((project) => (
                <option key={project.id} value={project.id}>
                  {project.name}
                </option>
              ))}
          </Pick>
          <input
            type="date"
            aria-label={form.kind === "task" ? t("Due date") : t("Start date")}
            value={form.from}
            onChange={(event) => setForm({ ...form, from: event.target.value })}
          />
          {form.kind === "sprint" ? (
            <input
              type="date"
              aria-label={t("End date")}
              value={form.to}
              onChange={(event) => setForm({ ...form, to: event.target.value })}
            />
          ) : null}
          <button
            type="submit"
            className="btn p sm"
            disabled={!form.title.trim() || saving}
          >
            {t("Add")}
          </button>
          <button
            type="button"
            className="btn g sm"
            onClick={() => setAdding(false)}
          >
            {t("Cancel")}
          </button>
        </form>
      ) : null}

      <div className="tl-wrap">
        <div className="tl-grid">
          <div className="tl-left">
            <div className="tl-head" />
            {rows.map((row) =>
              row.kind === "project" ? (
                <button
                  key={row.key}
                  type="button"
                  className="row tl-row p"
                  aria-expanded={!closed.has(row.key)}
                  onClick={() =>
                    setClosed((value) => {
                      const copy = new Set(value);
                      if (copy.has(row.key)) copy.delete(row.key);
                      else copy.add(row.key);
                      return copy;
                    })
                  }
                >
                  {closed.has(row.key) ? <ChevronRight /> : <ChevronDown />}
                  <span className="trunc">{row.name}</span>
                </button>
              ) : row.kind === "sprint" ? (
                editing === row.sprint.id ? (
                  <div key={row.key} className="row tl-row tl-edit">
                    <input
                      type="date"
                      aria-label={t("Start {0}", row.name)}
                      value={unixToDateInput(row.sprint.startsAt)}
                      onChange={(event) =>
                        setDates.mutate({
                          id: row.sprint.id,
                          startsAt: dateInputToUnix(event.target.value),
                          endsAt: row.sprint.endsAt,
                        })
                      }
                    />
                    <input
                      type="date"
                      aria-label={t("End {0}", row.name)}
                      value={unixToDateInput(row.sprint.endsAt)}
                      onChange={(event) =>
                        setDates.mutate({
                          id: row.sprint.id,
                          startsAt: row.sprint.startsAt,
                          endsAt: dateInputToUnix(event.target.value),
                        })
                      }
                    />
                    <button
                      type="button"
                      className="btn g sm"
                      onClick={() => setEditing(null)}
                    >
                      OK
                    </button>
                  </div>
                ) : (
                  <button
                    key={row.key}
                    type="button"
                    className="row tl-row"
                    title={t("Click to set the sprint dates")}
                    onClick={() => setEditing(row.sprint.id)}
                  >
                    <span className="trunc">{row.name}</span>
                    {row.sprint.startsAt === null ||
                    row.sprint.endsAt === null ? (
                      <span className="sp note">{t("set dates")}</span>
                    ) : null}
                  </button>
                )
              ) : (
                <button
                  key={row.key}
                  type="button"
                  className="row tl-row"
                  onClick={() => setOpenId(row.task.id)}
                >
                  <Diamond />
                  <span
                    className={cn(
                      "trunc",
                      row.task.status === "done" && "strike",
                    )}
                  >
                    {row.name}
                  </span>
                </button>
              ),
            )}
          </div>

          <div className="rel">
            <div
              className="tl-head tl-weeks"
              style={{ gridTemplateColumns: `repeat(${weeks}, 1fr)` }}
            >
              {Array.from({ length: weeks }, (_, index) =>
                dayAt(index * 7),
              ).map((date, index) => (
                <div key={date.getTime()} className="note">
                  {zoom !== "quarter" || index % 2 === 0 ? short(date) : ""}
                </div>
              ))}
            </div>
            <div
              className="tl-lines"
              style={{ gridTemplateColumns: `repeat(${weeks}, 1fr)` }}
            >
              {Array.from({ length: weeks }, (_, index) =>
                dayAt(index * 7),
              ).map((date) => (
                <div key={date.getTime()} />
              ))}
            </div>
            {todayIndex >= 0 && todayIndex < days ? (
              <div
                className="tl-now"
                style={{ left: `${((todayIndex + 0.5) / days) * 100}%` }}
              >
                <span>{t("Today")}</span>
              </div>
            ) : null}
            {rows.map((row) => {
              if (row.kind === "task") {
                const at = taskDay(row.task) ?? 0;
                const index = dayIndex(at);
                const inRange = index >= 0 && index < days;
                // Task dengan tanggal mulai tampil sebagai rentang mulai–tenggat.
                const span =
                  row.task.startDate !== null &&
                  row.task.startDate < (row.task.dueDate ?? 0)
                    ? bar(
                        row.task.startDate,
                        row.task.dueDate,
                        STATUS_BAR[row.task.status] ?? "n",
                        false,
                      )
                    : null;
                return (
                  <div key={row.key} className="tl-lane">
                    {span ? <div className="tl-bar" style={span} /> : null}
                    {inRange ? (
                      <button
                        type="button"
                        className="tl-ms"
                        style={{ left: `${position(at)}%` }}
                        onClick={() => setOpenId(row.task.id)}
                      >
                        <i
                          className={cn(
                            `st-${row.task.status}`,
                            row.task.status !== "done" &&
                              row.task.dueDate !== null &&
                              row.task.dueDate < today &&
                              "late",
                          )}
                        />
                        <span className="mut">{row.name}</span>
                      </button>
                    ) : null}
                  </div>
                );
              }
              const big = row.kind === "project";
              const style =
                row.kind === "project"
                  ? bar(row.start, row.end, row.tone, true)
                  : bar(
                      row.sprint.startsAt,
                      row.sprint.endsAt,
                      row.tone,
                      false,
                    );
              return (
                <div key={row.key} className={cn("tl-lane", big && "p")}>
                  {style ? (
                    <div className="tl-bar" style={style}>
                      {row.kind === "project" ? (
                        <>
                          <i
                            style={{
                              width: `${row.percent}%`,
                              background: `color-mix(in oklab, ${TONE[row.tone]} 35%, transparent)`,
                            }}
                          />
                          <span>{row.percent}%</span>
                        </>
                      ) : null}
                    </div>
                  ) : row.kind === "sprint" &&
                    (row.sprint.startsAt === null ||
                      row.sprint.endsAt === null) ? (
                    <span className="note tl-hint">
                      {t("No dates yet. Click the sprint name on the left.")}
                    </span>
                  ) : null}
                </div>
              );
            })}
          </div>
        </div>
        {rows.length === 0 ? (
          <p className="mut pad">
            {t(
              "Nothing here yet. Use Add to put a task or sprint on the timeline.",
            )}
          </p>
        ) : null}
      </div>

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

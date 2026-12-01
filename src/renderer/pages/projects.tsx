import {
  Calendar,
  ChartGantt,
  FolderOpen,
  LayoutGrid,
  ListChecks,
  Paperclip,
  Plus,
  SquareKanban,
  Table2,
} from "lucide-react";
import { type FormEvent, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Crumbs } from "@/renderer/components/app/topbar";
import { useFileAssets } from "@/renderer/hooks/use-files";
import { useCreateProject, useProjects } from "@/renderer/hooks/use-projects";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { plural, t } from "@/renderer/lib/i18n";
import type { Task } from "@/renderer/lib/ipc/schemas";
import { dayStart, formatDay } from "@/renderer/lib/planning";
import { cn } from "@/renderer/lib/utils";
import { ProjectWorkspace } from "./project-workspace";

const STATUS: Record<string, { label: string; tone: string }> = {
  active: { label: t("active"), tone: "g" },
  planned: { label: t("planned"), tone: "" },
  paused: { label: t("on hold"), tone: "" },
  done: { label: t("done"), tone: "b" },
  archived: { label: t("archived"), tone: "" },
};

export function ProjectsPage() {
  const projects = useProjects();
  const tasks = useTasks();
  const files = useFileAssets();
  const createProject = useCreateProject();
  const navigate = useNavigate();

  const [view, setView] = useState<"cards" | "table">("cards");
  // Project yang terbuka ada di URL, jadi klik "Projects" di sidebar kembali ke daftar.
  const [params, setParams] = useSearchParams();
  const picked = Number(params.get("project")) || null;
  const setPicked = (id: number | null) =>
    setParams(id === null ? {} : { project: String(id) });
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");

  const list = (projects.data ?? []).filter(
    (project) => project.status !== "archived",
  );
  const start = dayStart();
  const stats = useMemo(() => {
    const map = new Map<
      number,
      { items: Task[]; done: number; late: number; target: number | null }
    >();
    for (const task of tasks.data ?? []) {
      if (task.projectId === null || task.status === "cancelled") continue;
      const entry = map.get(task.projectId) ?? {
        items: [],
        done: 0,
        late: 0,
        target: null,
      };
      entry.items.push(task);
      if (task.status === "done") entry.done += 1;
      else if (task.dueDate !== null && task.dueDate < start) entry.late += 1;
      if (task.dueDate !== null)
        entry.target = Math.max(entry.target ?? 0, task.dueDate);
      map.set(task.projectId, entry);
    }
    return map;
  }, [tasks.data, start]);

  const info = (id: number) => {
    const entry = stats.get(id);
    const total = entry?.items.length ?? 0;
    return {
      items: entry?.items ?? [],
      total,
      done: entry?.done ?? 0,
      late: entry?.late ?? 0,
      target: entry?.target ?? null,
      percent: total ? Math.round(((entry?.done ?? 0) / total) * 100) : 0,
    };
  };
  const badge = (status: string, late: number) =>
    late > 0
      ? { label: t("at risk"), tone: "r" }
      : (STATUS[status] ?? { label: status, tone: "" });

  const counts = list.reduce<Record<string, number>>((sum, project) => {
    const key = badge(project.status, info(project.id).late).label;
    sum[key] = (sum[key] ?? 0) + 1;
    return sum;
  }, {});

  const onCreate = (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return;
    createProject.mutate(
      { name: name.trim(), description: "" },
      {
        onSuccess: (project) => {
          setName("");
          setCreating(false);
          setPicked(project.id);
        },
      },
    );
  };

  const fileCounts = new Map<number, number>();
  for (const file of files.data ?? []) {
    if (file.projectId !== null)
      fileCounts.set(file.projectId, (fileCounts.get(file.projectId) ?? 0) + 1);
  }
  /** Satu baris di kartu: hal yang paling perlu diperhatikan di project itu. */
  const attention = (status: string, item: ReturnType<typeof info>) => {
    if (item.late > 0) return t("{0} overdue", item.late);
    if (item.total === 0) return t("No tasks yet");
    if (item.done === item.total || status === "done") return t("Completed");
    const next = item.items
      .filter((task) => task.status !== "done" && task.dueDate !== null)
      .sort((x, y) => (x.dueDate ?? 0) - (y.dueDate ?? 0))[0];
    return next
      ? t("Next: {0}", next.title)
      : t("{0} open", item.total - item.done);
  };

  const opened = list.find((project) => project.id === picked);
  if (opened) {
    return (
      <div className="col" style={{ height: "100%" }}>
        <Crumbs items={["Work", "Projects", opened.name]} />
        <ProjectWorkspace
          key={`${opened.id}-${params.get("tab") ?? ""}`}
          project={opened}
          onBack={() => setPicked(null)}
          initialTab={
            (["overview", "tasks", "files", "notes", "board", "timeline"].find(
              (tab) => tab === params.get("tab"),
            ) ?? null) as
              | "overview"
              | "tasks"
              | "files"
              | "notes"
              | "board"
              | "timeline"
              | null
          }
        />
      </div>
    );
  }

  return (
    <div className="col" style={{ height: "100%", gap: 14 }}>
      <Crumbs items={["Work", "Projects"]} />
      <div className="row">
        <h1 className="h1" style={{ fontSize: 22 }}>
          Projects
        </h1>
        <span className="mut">
          {Object.entries(counts)
            .map(([key, value]) => `${value} ${key}`)
            .join(" · ") || t("no projects yet")}
        </span>
        <span className="sp row">
          <button
            type="button"
            className={cn("btn sm", view !== "cards" && "g")}
            onClick={() => setView("cards")}
          >
            <LayoutGrid />
            {t("Cards")}
          </button>
          <button
            type="button"
            className={cn("btn sm", view !== "table" && "g")}
            onClick={() => setView("table")}
          >
            <Table2 />
            {t("Table")}
          </button>
          <button
            type="button"
            className="btn p"
            onClick={() => {
              // Form project baru ada di tampilan kartu.
              setView("cards");
              setCreating(true);
            }}
          >
            <Plus />
            Project
          </button>
        </span>
      </div>

      <div className="proj-grid">
        <div className="proj-list">
          {view === "cards" ? (
            <div className="proj-cards">
              {list.map((project) => {
                const item = info(project.id);
                const state = badge(project.status, item.late);
                return (
                  <button
                    key={project.id}
                    type="button"
                    className={cn("card pad col proj-card")}
                    onClick={() => setPicked(project.id)}
                  >
                    <div className="row">
                      <span
                        className="pdot"
                        style={{
                          background: project.color || "var(--dim)",
                          width: 12,
                          height: 12,
                          borderRadius: 4,
                        }}
                      />
                      <b className="display trunc" style={{ fontSize: 14 }}>
                        {project.name}
                      </b>
                      <span className={cn("chip sp", state.tone)}>
                        {state.label}
                      </span>
                    </div>
                    <p className="mut">
                      {project.description || t("No description yet.")}
                    </p>
                    <div className={cn("bar", state.tone === "r" ? "a" : "g")}>
                      <i style={{ width: `${item.percent}%` }} />
                    </div>
                    <div className="row" style={{ fontSize: 12 }}>
                      <span className="mut">
                        {item.done} / {item.total} {plural(item.total, "task")}
                      </span>
                      <span className="sp mut row" style={{ gap: 5 }}>
                        <Calendar />
                        {item.target ? formatDay(item.target) : "—"}
                      </span>
                    </div>
                    <div className="row proj-foot">
                      <span className={item.late > 0 ? "red" : "mut"}>
                        {attention(project.status, item)}
                      </span>
                      <span className="sp mut row" style={{ gap: 5 }}>
                        <Paperclip />
                        {fileCounts.get(project.id) ?? 0}
                      </span>
                    </div>
                    {/* Satu klik ke bagian project tanpa membuka Overview dulu. */}
                    {/* biome-ignore lint/a11y/noStaticElementInteractions: pembatas klik agar tidak membuka kartu */}
                    <div
                      className="row proj-acts"
                      onClick={(event) => event.stopPropagation()}
                      onKeyDown={(event) => event.stopPropagation()}
                    >
                      {(
                        [
                          ["overview", ListChecks, "Plan"],
                          ["board", SquareKanban, "Board"],
                          ["timeline", ChartGantt, "Timeline"],
                          ["files", FolderOpen, t("Files")],
                        ] as const
                      ).map(([tab, Icon, label]) => (
                        <button
                          key={tab}
                          type="button"
                          className="btn sm"
                          onClick={() =>
                            setParams({
                              project: String(project.id),
                              tab,
                            })
                          }
                        >
                          <Icon />
                          {label}
                        </button>
                      ))}
                    </div>
                  </button>
                );
              })}
              {creating ? (
                <form className="card pad col proj-card" onSubmit={onCreate}>
                  <input
                    // biome-ignore lint/a11y/noAutofocus: kartu ini dibuka untuk langsung mengetik
                    autoFocus
                    className="display"
                    style={{ fontSize: 14, fontWeight: 700 }}
                    value={name}
                    aria-label={t("Project name")}
                    placeholder={t("Project name, then Enter")}
                    onChange={(event) => setName(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") setCreating(false);
                    }}
                  />
                  <div className="row" style={{ marginTop: "auto" }}>
                    <button
                      type="button"
                      className="btn g sm sp"
                      onClick={() => setCreating(false)}
                    >
                      {t("Cancel")}
                    </button>
                    <button
                      type="submit"
                      className="btn p sm"
                      disabled={createProject.isPending || !name.trim()}
                    >
                      {t("Create")}
                    </button>
                  </div>
                </form>
              ) : (
                <div className="card pad row dim proj-new">
                  <button
                    type="button"
                    className="row"
                    onClick={() => setCreating(true)}
                  >
                    <Plus />
                    {t("New project")}
                  </button>
                  <span>{t("or")}</span>
                  <button
                    type="button"
                    className="link"
                    onClick={() => navigate("/templates")}
                  >
                    {t("from a template")}
                  </button>
                </div>
              )}
            </div>
          ) : (
            <table className="db">
              <thead>
                <tr>
                  <th>Project</th>
                  <th>Status</th>
                  <th>{t("Progress")}</th>
                  <th>Task</th>
                  <th>Target</th>
                </tr>
              </thead>
              <tbody>
                {list.map((project) => {
                  const item = info(project.id);
                  const state = badge(project.status, item.late);
                  return (
                    <tr
                      key={project.id}
                      style={{ cursor: "pointer" }}
                      onClick={() => setPicked(project.id)}
                    >
                      <td style={{ fontWeight: 600 }}>
                        <button
                          type="button"
                          className="tl"
                          onClick={() => setPicked(project.id)}
                        >
                          {project.name}
                        </button>
                      </td>
                      <td>
                        <span className={cn("chip", state.tone)}>
                          {state.label}
                        </span>
                      </td>
                      <td>
                        <div className="bar g" style={{ width: 120 }}>
                          <i style={{ width: `${item.percent}%` }} />
                        </div>
                      </td>
                      <td className="mut">
                        {item.done} / {item.total}
                      </td>
                      <td className="mut">
                        {item.target ? formatDay(item.target) : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>

        {list.length === 0 ? (
          <div className="card pad col">
            <h2 className="h2">{t("No projects yet")}</h2>
            <p className="mut">
              {projects.isPending
                ? t("Loading projects…")
                : t("Create a project to group tasks, sprints, and pages.")}
            </p>
          </div>
        ) : null}
      </div>
    </div>
  );
}

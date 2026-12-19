import {
  Briefcase,
  History,
  Layers,
  List,
  Paperclip,
  Plus,
  Rows3,
  SquareKanban,
  User,
} from "lucide-react";
import { type FormEvent, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { FileShelf, folderSegment } from "@/renderer/components/app/file-shelf";
import { Pick } from "@/renderer/components/app/pick";
import { TaskBoard } from "@/renderer/components/app/task-board";
import { TaskSheet } from "@/renderer/components/app/task-sheet";
import { Crumbs } from "@/renderer/components/app/topbar";
import { PRIORITY_CHIP } from "@/renderer/components/app/v2";
import { WorkTabs } from "@/renderer/components/app/work-tabs";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useCreateSprint, useSprints } from "@/renderer/hooks/use-sprints";
import {
  useCreateTask,
  useSetTaskSprint,
  useSetTaskStatus,
  useTasks,
} from "@/renderer/hooks/use-tasks";
import { plural, t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import { DAY_SECS, dayStart, formatDay } from "@/renderer/lib/planning";
import { PRIORITY_RANK, statusPath } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { taskCode } from "./tasks";

type Tab = "board" | "backlog" | "files" | "past";

function points(items: Task[]): number {
  return items.reduce(
    (sum, task) => sum + (Number.parseFloat(task.estimate) || 0),
    0,
  );
}

export function ScrumPage() {
  const tasks = useTasks();
  const sprints = useSprints();
  const projects = useProjects();
  const setStatus = useSetTaskStatus();
  const setSprint = useSetTaskSprint();
  const createSprint = useCreateSprint();
  const createTask = useCreateTask();

  const [tab, setTab] = useState<Tab>("board");
  const [picked, setPicked] = useState<number | null>(null);
  const [owner, setOwner] = useState("all");
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const [project, setProject] = useState(params.get("project") ?? "all");
  const [swimlane, setSwimlane] = useState(false);
  const [openId, setOpenId] = useState<number | null>(null);
  const [sprintForm, setSprintForm] = useState<{
    name: string;
    goal: string;
  } | null>(null);

  const all = useMemo(
    () => (tasks.data ?? []).filter((task) => task.status !== "cancelled"),
    [tasks.data],
  );
  const sprintList = sprints.data ?? [];
  // Saat board disaring ke satu project, sprint bawaannya dari project itu.
  const ownSprints = sprintList.filter(
    (item) => String(item.projectId ?? 0) === project,
  );
  const candidates = ownSprints.length > 0 ? ownSprints : sprintList;
  const sprint =
    sprintList.find((item) => item.id === picked) ??
    candidates.find((item) => item.status === "active") ??
    candidates[0];
  const start = dayStart();
  const owners = [...new Set(all.map((task) => task.owner).filter(Boolean))];
  const projectName = useMemo(
    () => new Map((projects.data ?? []).map((item) => [item.id, item.name])),
    [projects.data],
  );

  const inSprint = all.filter((task) =>
    sprint ? task.sprintId === sprint.id : true,
  );
  const visible = inSprint.filter(
    (task) =>
      (owner === "all" || task.owner === owner) &&
      (project === "all" || String(task.projectId ?? 0) === project),
  );
  const done = inSprint.filter((task) => task.status === "done");
  const percent = inSprint.length
    ? Math.round((done.length / inSprint.length) * 100)
    : 0;
  const daysLeft = sprint?.endsAt
    ? Math.ceil((sprint.endsAt - start) / DAY_SECS)
    : null;
  const backlog = all
    .filter(
      (task) =>
        task.sprintId === null &&
        task.status !== "done" &&
        // Backlog mengikuti saringan project dan owner, sama seperti board.
        (owner === "all" || task.owner === owner) &&
        (project === "all" || String(task.projectId ?? 0) === project),
    )
    .sort(
      (a, b) =>
        (PRIORITY_RANK[a.priority] ?? 9) - (PRIORITY_RANK[b.priority] ?? 9) ||
        a.id - b.id,
    );
  const past = sprintList.filter((item) => item.id !== sprint?.id);

  // Input tetap di tiap kolom: task dibuat lalu langsung dipindah ke kolom itu.
  const onAddTask = (status: TaskStatus, text: string) => {
    createTask.mutate(
      {
        title: text,
        description: "",
        priority: "medium",
        // Task baru masuk ke project yang sedang ditampilkan board.
        projectId:
          project === "0"
            ? null
            : project !== "all"
              ? Number(project)
              : (sprint?.projectId ?? null),
        sprintId: sprint?.id ?? null,
      },
      {
        onSuccess: (task) => {
          void (async () => {
            for (const nextStatus of statusPath("backlog", status).slice(1)) {
              await setStatus.mutateAsync({ id: task.id, nextStatus });
            }
          })().catch(() => undefined);
        },
      },
    );
  };

  const submitSprint = async (event: FormEvent) => {
    event.preventDefault();
    if (!sprintForm?.name.trim()) return;
    const created = await createSprint.mutateAsync({
      name: sprintForm.name.trim(),
      goal: sprintForm.goal.trim(),
      projectId: project === "all" || project === "0" ? null : Number(project),
    });
    setSprintForm(null);
    setPicked(created.id);
  };

  const lanes = swimlane
    ? [...new Set(visible.map((task) => task.projectId ?? 0))].map((id) => ({
        key: id,
        name: projectName.get(id) ?? t("No project"),
        items: visible.filter((task) => (task.projectId ?? 0) === id),
      }))
    : [{ key: -1, name: "", items: visible }];
  const openTask = (tasks.data ?? []).find((task) => task.id === openId);

  // Project yang sedang tampil: dari saringan, atau project milik sprint ini.
  const openProject =
    project === "0"
      ? t("No project")
      : project !== "all"
        ? (projectName.get(Number(project)) ?? t("All projects"))
        : sprint?.projectId
          ? (projectName.get(sprint.projectId) ?? t("All projects"))
          : t("All projects");

  return (
    <div className="col" style={{ height: "100%", gap: 14 }}>
      {tasks.isError ? (
        <div className="card pad" style={{ margin: 12 }}>
          <b>{t("Data could not be loaded")}</b>
          <p className="note">{t("Try loading this page again.")}</p>
          <button
            type="button"
            className="btn sm"
            onClick={() => tasks.refetch()}
          >
            {t("Try again")}
          </button>
        </div>
      ) : null}
      {tasks.isLoading ? (
        <div className="card pad mut" style={{ margin: 12 }}>
          {t("Loading data…")}
        </div>
      ) : null}
      <Crumbs
        items={["Work", "Tasks", openProject, sprint?.name ?? t("All tasks")]}
      />
      <WorkTabs />
      <div className="row board-head" style={{ alignItems: "flex-start" }}>
        <div>
          <div className="row">
            <Pick
              className="h1 sprint-pick"
              aria-label={t("Choose sprint")}
              value={sprint?.id ?? ""}
              onChange={(event) => setPicked(Number(event.target.value))}
            >
              {sprintList.length === 0 ? (
                <option value="">{t("No sprint yet")}</option>
              ) : null}
              {sprintList.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name}
                </option>
              ))}
            </Pick>
            <span
              className="chip sq b board-project"
              title={`${t("Project shown on this board")}: ${openProject}`}
            >
              <Briefcase />
              <span className="trunc">{openProject}</span>
            </span>
            {sprint ? (
              <span className={cn("chip", sprint.status === "active" && "g")}>
                {sprint.status === "active" ? t("active") : sprint.status}
              </span>
            ) : null}
            {sprint?.startsAt && sprint.endsAt ? (
              <span className="mut">
                {formatDay(sprint.startsAt)} – {formatDay(sprint.endsAt)}
                {daysLeft !== null
                  ? daysLeft >= 0
                    ? t(" · {0} days left", daysLeft)
                    : t(" · {0} days over", -daysLeft)
                  : ""}
              </span>
            ) : null}
          </div>
          <p className="mut" style={{ marginTop: 3 }}>
            Goal: {sprint?.goal || t("not set.")}
          </p>
        </div>
        <div className="sp row">
          <div style={{ width: 190 }}>
            <div className="row" style={{ fontSize: 12, marginBottom: 5 }}>
              <span className="mut">
                {done.length} / {inSprint.length}{" "}
                {plural(inSprint.length, "task")} · {points(done)} /{" "}
                {points(inSprint)} {t("points")}
              </span>
              <b className="sp">{percent}%</b>
            </div>
            <div className="bar g">
              <i style={{ width: `${percent}%` }} />
            </div>
          </div>
          <button
            type="button"
            className="btn"
            onClick={() => setSprintForm({ name: "", goal: "" })}
          >
            <Plus />
            {t("New sprint")}
          </button>
        </div>
      </div>

      {sprintForm ? (
        <form className="card row capture" onSubmit={submitSprint}>
          <input
            // biome-ignore lint/a11y/noAutofocus: form ini dibuka untuk langsung mengetik
            autoFocus
            style={{ flex: "0 0 180px" }}
            aria-label={t("Sprint name")}
            placeholder={t("Sprint name")}
            value={sprintForm.name}
            onChange={(event) =>
              setSprintForm({ ...sprintForm, name: event.target.value })
            }
          />
          <input
            aria-label={t("Sprint goal")}
            placeholder={t("Goal: what should get done?")}
            value={sprintForm.goal}
            onChange={(event) =>
              setSprintForm({ ...sprintForm, goal: event.target.value })
            }
          />
          <button
            type="button"
            className="btn g sm"
            onClick={() => setSprintForm(null)}
          >
            {t("Cancel")}
          </button>
          <button
            type="submit"
            className="btn p sm"
            disabled={createSprint.isPending || !sprintForm.name.trim()}
          >
            {t("Create sprint")}
          </button>
        </form>
      ) : null}

      <div className="prow ribbon-scroll">
        {[
          { key: "all", name: t("All projects"), color: "" },
          ...(projects.data ?? [])
            .filter((item) => item.status !== "archived")
            .map((item) => ({
              key: String(item.id),
              name: item.name,
              color: item.color,
            })),
        ].map((item) => {
          const open = all.filter(
            (task) =>
              task.status !== "done" &&
              (item.key === "all" || String(task.projectId ?? "") === item.key),
          ).length;
          return (
            <button
              key={item.key}
              type="button"
              className={cn("pt2", project === item.key && "on")}
              aria-pressed={project === item.key}
              onClick={() => setProject(item.key)}
            >
              {item.color ? (
                <span className="pdot" style={{ background: item.color }} />
              ) : (
                <Layers />
              )}
              <span className="trunc">{item.name}</span>
              <small>{t("{0} open", open)}</small>
            </button>
          );
        })}
        <button
          type="button"
          className={cn("pt2", project === "0" && "on")}
          aria-pressed={project === "0"}
          onClick={() => setProject("0")}
        >
          <span
            className="pdot"
            style={{
              background: "transparent",
              border: "1.5px dashed var(--dim)",
            }}
          />
          <span className="trunc">{t("No project")}</span>
        </button>
        <button
          type="button"
          className="pt2"
          onClick={() => navigate("/projects")}
        >
          <Plus /> {t("New project")}
        </button>
      </div>
      <div className="tabs board-tabs">
        <button
          type="button"
          className={cn("tab", tab === "board" && "on")}
          onClick={() => setTab("board")}
        >
          <SquareKanban />
          Board
        </button>
        <button
          type="button"
          className={cn("tab", tab === "backlog" && "on")}
          onClick={() => setTab("backlog")}
        >
          <List />
          Backlog <span className="dim">{backlog.length}</span>
        </button>
        <button
          type="button"
          className={cn("tab", tab === "files" && "on")}
          onClick={() => setTab("files")}
        >
          <Paperclip />
          {t("Files")}
        </button>
        <button
          type="button"
          className={cn("tab", tab === "past" && "on")}
          onClick={() => setTab("past")}
        >
          <History />
          {t("Other sprints")}
        </button>
        <span className="sp row" style={{ paddingBottom: 5 }}>
          <span className="btn sm sel-wrap">
            <User />
            <Pick
              aria-label={t("Filter by owner")}
              value={owner}
              onChange={(event) => setOwner(event.target.value)}
            >
              <option value="all">{t("All owners")}</option>
              {owners.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </Pick>
          </span>

          <button
            type="button"
            className="btn sm"
            aria-pressed={swimlane}
            onClick={() => setSwimlane((value) => !value)}
          >
            <Rows3 />
            Swimlane: {swimlane ? "project" : t("off")}
          </button>
        </span>
      </div>

      {tab === "board" ? (
        <div className={cn("board-scroll", swimlane && "swimlanes")}>
          {lanes.map((lane) => (
            <div
              key={lane.key}
              className={cn("col", !swimlane && "grow", swimlane && "swimlane")}
              style={{ gap: 8 }}
            >
              {swimlane ? <div className="eyebrow">{lane.name}</div> : null}
              <TaskBoard
                items={lane.items}
                onOpen={setOpenId}
                onAdd={onAddTask}
                adding={createTask.isPending}
                projectOf={
                  project === "all"
                    ? (task) => {
                        const proj = (projects.data ?? []).find(
                          (item) => item.id === task.projectId,
                        );
                        return proj
                          ? { color: proj.color, name: proj.name }
                          : null;
                      }
                    : undefined
                }
              />
            </div>
          ))}
        </div>
      ) : tab === "files" ? (
        sprint ? (
          <div className="card pad col" style={{ maxWidth: 720 }}>
            <div className="note">
              {t("Files and folders for {0}.", sprint.name)}
            </div>
            <FileShelf
              folder={`Projects/${folderSegment(
                projectName.get(sprint.projectId ?? 0) ?? "",
                "Sprints",
              )}/${folderSegment(sprint.name, `Sprint ${sprint.id}`)}`}
              owner={{ projectId: sprint.projectId, sprintId: sprint.id }}
            />
          </div>
        ) : (
          <p className="mut">{t("Create a sprint to attach files to it.")}</p>
        )
      ) : tab === "backlog" ? (
        <div className="card list-card">
          {backlog.length === 0 ? (
            <p className="mut pad">{t("Backlog is empty.")}</p>
          ) : null}
          {backlog.map((task) => (
            <div key={task.id} className="lr act">
              <span className="id dim">{taskCode(task)}</span>
              <button
                type="button"
                className="grow trunc tl"
                onClick={() => setOpenId(task.id)}
              >
                {task.title}
              </button>
              <span className={cn("chip", PRIORITY_CHIP[task.priority])}>
                {task.priority}
              </span>
              {task.projectId ? (
                <span className="chip sq">
                  {projectName.get(task.projectId)}
                </span>
              ) : null}
              {sprint ? (
                <button
                  type="button"
                  className="btn sm"
                  onClick={() =>
                    setSprint.mutate({ id: task.id, sprintId: sprint.id })
                  }
                >
                  {t("To")} {sprint.name}
                </button>
              ) : null}
            </div>
          ))}
        </div>
      ) : (
        <div className="card list-card">
          {past.length === 0 ? (
            <p className="mut pad">{t("No other sprints yet.")}</p>
          ) : null}
          {past.map((item) => {
            const items = all.filter((task) => task.sprintId === item.id);
            const finished = items.filter((task) => task.status === "done");
            return (
              <button
                key={item.id}
                type="button"
                className="lr act"
                onClick={() => {
                  setPicked(item.id);
                  setTab("board");
                }}
              >
                <b>{item.name}</b>
                <span className="grow trunc mut">{item.goal}</span>
                <span className="mut">
                  {finished.length} / {items.length}{" "}
                  {plural(items.length, "task")}
                </span>
                <span className="chip">{item.status}</span>
              </button>
            );
          })}
        </div>
      )}

      {openTask ? (
        <TaskSheet task={openTask} onClose={() => setOpenId(null)} />
      ) : null}
    </div>
  );
}

import { useQueryClient } from "@tanstack/react-query";
import {
  BookOpen,
  CalendarCheck,
  FileText,
  FlaskConical,
  FolderKanban,
  ListChecks,
  Loader2,
  Plus,
  RotateCcw,
  Timer,
  Trash2,
  Users,
  X,
} from "lucide-react";
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { Pick } from "@/renderer/components/app/pick";
import { Crumbs } from "@/renderer/components/app/topbar";
import { useNotes } from "@/renderer/hooks/use-notes";
import { plural, t } from "@/renderer/lib/i18n";
import { createProject } from "@/renderer/lib/ipc/projects";
import { createSprint, setSprintDates } from "@/renderer/lib/ipc/sprints";
import { createTask } from "@/renderer/lib/ipc/tasks";
import { queryKeys } from "@/renderer/lib/query/keys";
import {
  BUILTIN_TEMPLATES,
  loadCustomTemplates,
  type NoteTemplate,
  saveCustomTemplates,
} from "@/renderer/lib/templates";
import { cn } from "@/renderer/lib/utils";
import {
  SPRINT_DAYS,
  WORK_TEMPLATES,
  type WorkTemplate,
} from "@/renderer/lib/work-templates";

const ICONS: Record<string, typeof FileText> = {
  meeting: Users,
  daily: CalendarCheck,
  prd: BookOpen,
  retro: RotateCcw,
  research: FlaskConical,
  checklist: ListChecks,
};

const taskCount = (template: WorkTemplate) =>
  `${template.tasks.length} ${plural(template.tasks.length, "task")}`;

/** Miniatur struktur template: satu balok per baris isi. */
function Thumb({ body }: { body: string }) {
  const lines = body
    .split("\n")
    .filter((line) => line.trim())
    .slice(0, 6);
  return (
    <div className="col tpl-thumb" aria-hidden="true">
      {lines.map((line, index) => {
        const key = index;
        if (/^#{1,3}\s/.test(line)) return <i key={key} className="h" />;
        if (/^(-\s+)?\[[ xX]?\]/.test(line))
          return (
            <span key={key} className="row c">
              <i />
              <b />
            </span>
          );
        if (line.startsWith(">")) return <i key={key} className="q" />;
        return <i key={key} className="p" />;
      })}
    </div>
  );
}

export function TemplatesPage() {
  const notes = useNotes();
  const navigate = useNavigate();
  const [custom, setCustom] = useState<NoteTemplate[]>(loadCustomTemplates);
  const [source, setSource] = useState("none");
  const [tab, setTab] = useState<"all" | "builtin" | "custom" | "work">("all");
  const queryClient = useQueryClient();
  const [creating, setCreating] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [preview, setPreview] = useState<NoteTemplate | null>(null);

  const candidates = (notes.data ?? []).filter(
    (note) => note.folder !== "Archive",
  );

  const persist = (next: NoteTemplate[]) => {
    try {
      saveCustomTemplates(next);
      setCustom(next);
      return true;
    } catch {
      toast.error(t("The template could not be saved: local storage is full."));
      return false;
    }
  };

  const addFromNote = () => {
    const note = candidates.find((item) => item.id === Number(source));
    if (!note) return;
    const saved = persist([
      ...custom,
      {
        id: `custom-${Date.now()}`,
        name: note.title,
        description: t('From note "{0}"', note.title),
        folder: note.folder || "Work",
        tags: note.tags,
        body: note.body,
        builtin: false,
      },
    ]);
    if (saved) {
      setSource("none");
      setAdding(false);
      setTab("custom");
      toast.success(t('Template "{0}" saved', note.title));
    }
  };

  const use = (template: NoteTemplate) =>
    navigate(`/notes?new=1&template=${encodeURIComponent(template.id)}`);
  // Template project membuat project + sprint pertama; template sprint
  // hanya membuat sprint. Task awalnya masuk ke sprint itu.
  const applyWork = async (template: WorkTemplate) => {
    if (creating) return;
    setCreating(template.id);
    try {
      const name = t(template.name);
      const project =
        template.kind === "project"
          ? await createProject(name, t(template.description))
          : null;
      const sprint = await createSprint(
        project ? t("{0}: sprint 1", name) : name,
        t(template.goal),
        project?.id ?? null,
      );
      // Mulai dari awal hari ini supaya "N days left" sama dengan panjang sprint.
      const start = Math.floor(new Date().setHours(0, 0, 0, 0) / 1000);
      await setSprintDates(
        sprint.id,
        start,
        start + (SPRINT_DAYS[template.id] ?? 14) * 86400,
      );
      for (const task of template.tasks) {
        await createTask({
          title: t(task.title),
          description: "",
          priority: task.priority,
          projectId: project?.id ?? null,
          sprintId: sprint.id,
        });
      }
      toast.success(t('"{0}" created with {1}', name, taskCount(template)));
      navigate(project ? "/projects" : "/scrum");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      for (const key of [
        queryKeys.projects,
        queryKeys.sprints,
        queryKeys.tasks,
      ]) {
        queryClient.invalidateQueries({ queryKey: key });
      }
      setCreating(null);
    }
  };

  const pages = [...custom, ...BUILTIN_TEMPLATES];
  const all = pages;
  const shown =
    tab === "custom"
      ? custom
      : tab === "builtin"
        ? BUILTIN_TEMPLATES
        : tab === "work"
          ? []
          : pages;
  const showWork = tab === "all" || tab === "work";
  const tabs: Array<[typeof tab, string, number]> = [
    ["all", t("All"), all.length + WORK_TEMPLATES.length],
    ["builtin", t("Built-in"), BUILTIN_TEMPLATES.length],
    ["custom", t("Mine"), custom.length],
    ["work", t("Projects and sprints"), WORK_TEMPLATES.length],
  ];

  return (
    <div className="col" style={{ height: "100%", gap: 14 }}>
      <Crumbs
        items={[
          { label: "Notes", onClick: () => navigate("/notes") },
          "Templates",
        ]}
      />
      <div className="row">
        <h1 className="h1" style={{ fontSize: 22 }}>
          Templates
        </h1>
        <span className="mut">
          {t("Start a page from a ready-made structure")}
        </span>
        {adding ? (
          <span className="sp row">
            <Pick
              className="btn tpl-sel"
              aria-label={t("Choose source page")}
              value={source}
              onChange={(event) => setSource(event.target.value)}
            >
              <option value="none">{t("Choose a page…")}</option>
              {candidates.map((note) => (
                <option key={note.id} value={note.id}>
                  {note.title}
                </option>
              ))}
            </Pick>
            <button
              type="button"
              className="btn p"
              disabled={source === "none"}
              onClick={addFromNote}
            >
              {t("Save template")}
            </button>
            <button
              type="button"
              className="ib"
              aria-label={t("Cancel")}
              onClick={() => setAdding(false)}
            >
              <X />
            </button>
          </span>
        ) : (
          <button
            type="button"
            className="sp btn"
            onClick={() => setAdding(true)}
          >
            <Plus />
            {t("Save page as template")}
          </button>
        )}
      </div>
      <div className="tabs">
        {tabs.map(([id, label, count]) => (
          <button
            key={id}
            type="button"
            className={cn("tab", tab === id && "on")}
            onClick={() => setTab(id)}
          >
            {label} <span className="dim">{count}</span>
          </button>
        ))}
      </div>
      {shown.length === 0 && tab === "custom" ? (
        <p className="mut">
          {t(
            "You have no templates of your own yet. Save a page as a template with the button at the top right.",
          )}
        </p>
      ) : null}
      <div className="tpl-grid">
        {shown.map((template) => {
          const Icon = ICONS[template.id] ?? FileText;
          return (
            <div key={template.id} className="card row tpl-card">
              <Thumb body={template.body} />
              <div className="col grow tpl-body">
                <div className="row">
                  <span className="pg-ic">
                    <Icon />
                  </span>
                  <b className="display trunc" style={{ fontSize: 13.5 }}>
                    {template.name}
                  </b>
                  <span className="chip sq sp">{template.folder}</span>
                </div>
                <p className="mut tpl-desc">{template.description}</p>
                <div className="row" style={{ marginTop: "auto" }}>
                  <button
                    type="button"
                    className="btn sm"
                    onClick={() => use(template)}
                  >
                    {t("Use")}
                  </button>
                  <button
                    type="button"
                    className="btn g sm"
                    onClick={() => setPreview(template)}
                  >
                    {t("Preview")}
                  </button>
                  {template.builtin ? null : (
                    <button
                      type="button"
                      className="ib sp"
                      aria-label={t("Delete template {0}", template.name)}
                      onClick={() =>
                        persist(
                          custom.filter((item) => item.id !== template.id),
                        )
                      }
                    >
                      <Trash2 />
                    </button>
                  )}
                </div>
              </div>
            </div>
          );
        })}
        {showWork
          ? WORK_TEMPLATES.map((template) => {
              const Icon = template.kind === "project" ? FolderKanban : Timer;
              return (
                <div key={template.id} className="card row tpl-card">
                  <div className="tpl-thumb tpl-work" aria-hidden="true">
                    {template.tasks.slice(0, 5).map((task) => (
                      <span key={task.title} className="tpl-task">
                        <i />
                        <b />
                      </span>
                    ))}
                  </div>
                  <div className="col grow tpl-body">
                    <div className="row">
                      <span className="pg-ic">
                        <Icon />
                      </span>
                      <b className="display trunc" style={{ fontSize: 13.5 }}>
                        {t(template.name)}
                      </b>
                      <span className="chip sq sp">
                        {template.kind === "project" ? "Project" : "Sprint"}
                      </span>
                    </div>
                    <p className="mut tpl-desc">{t(template.description)}</p>
                    <div className="row" style={{ marginTop: "auto" }}>
                      <button
                        type="button"
                        className="btn sm"
                        disabled={creating !== null}
                        onClick={() => applyWork(template)}
                      >
                        {creating === template.id ? (
                          <Loader2 className="animate-spin" />
                        ) : null}
                        {t("Use")}
                      </button>
                      <span className="note">{taskCount(template)}</span>
                    </div>
                  </div>
                </div>
              );
            })
          : null}
      </div>
      {preview ? (
        // biome-ignore lint/a11y/noStaticElementInteractions: klik latar menutup pratinjau, tombol Tutup tersedia untuk keyboard
        <div
          className="tpl-scrim"
          role="presentation"
          onClick={() => setPreview(null)}
        >
          <div
            className="pop col tpl-preview"
            role="dialog"
            aria-label={t("Preview {0}", preview.name)}
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => {
              if (event.key === "Escape") setPreview(null);
            }}
          >
            <div className="row">
              <h2 className="h2">{preview.name}</h2>
              <span className="chip sq">{preview.folder}</span>
              <button
                type="button"
                className="ib sp"
                aria-label={t("Close preview")}
                // biome-ignore lint/a11y/noAutofocus: fokus masuk ke dialog saat dibuka
                autoFocus
                onClick={() => setPreview(null)}
              >
                <X />
              </button>
            </div>
            <p className="mut">{preview.description}</p>
            <pre>{preview.body || t("Empty template.")}</pre>
            <div className="row">
              <button
                type="button"
                className="btn p sp"
                onClick={() => use(preview)}
              >
                {t("Use template")}
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

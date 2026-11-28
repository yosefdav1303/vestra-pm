import {
  Archive,
  ArchiveRestore,
  Briefcase,
  Loader2,
  Pencil,
  Plus,
  Target,
} from "lucide-react";
import { useState } from "react";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/renderer/components/ui/dialog";
import { Input } from "@/renderer/components/ui/input";
import { Label } from "@/renderer/components/ui/label";
import { Textarea } from "@/renderer/components/ui/textarea";
import {
  useArchiveProject,
  useCreateProject,
  useProjects,
  useRestoreProject,
  useUpdateProject,
} from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import type { Project } from "@/renderer/lib/ipc/schemas";

export function ProjectsPage() {
  const projects = useProjects();
  const tasks = useTasks();
  const sprints = useSprints();
  const createProject = useCreateProject();
  const updateProject = useUpdateProject();
  const archiveProject = useArchiveProject();
  const restoreProject = useRestoreProject();
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Project | null>(null);
  const [form, setForm] = useState({ name: "", description: "" });

  const active = (projects.data ?? []).filter(
    (project) => project.status !== "archived",
  );
  const archived = (projects.data ?? []).filter(
    (project) => project.status === "archived",
  );

  const openCreate = () => {
    setEditing(null);
    setForm({ name: "", description: "" });
    setOpen(true);
  };

  const openEdit = (project: Project) => {
    setEditing(project);
    setForm({ name: project.name, description: project.description });
    setOpen(true);
  };

  const submit = async () => {
    const input = {
      name: form.name.trim(),
      description: form.description.trim(),
    };
    if (!input.name) return;
    if (editing) {
      await updateProject.mutateAsync({ id: editing.id, input });
    } else {
      await createProject.mutateAsync(input);
    }
    setOpen(false);
    setEditing(null);
    setForm({ name: "", description: "" });
  };

  const saving = createProject.isPending || updateProject.isPending;

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Projects
          </h1>
          <p className="mt-1.5 text-sm text-muted-foreground">
            Kelola tujuan besar, lalu hubungkan task dan sprint dari board.
          </p>
        </div>
        <Button size="sm" className="h-9 text-xs" onClick={openCreate}>
          <Plus className="size-3.5" /> Project baru
        </Button>
      </header>

      {projects.isPending ? (
        <p className="rounded-xl border border-border/70 bg-card/40 px-4 py-8 text-center text-sm text-muted-foreground">
          Memuat project…
        </p>
      ) : active.length === 0 ? (
        <section className="grid min-h-[280px] place-items-center rounded-xl border border-dashed border-border/70 bg-card/30 px-6 text-center">
          <div>
            <Briefcase className="mx-auto size-8 text-muted-foreground" />
            <h2 className="mt-3 font-display text-[18px] font-extrabold">
              Belum ada project
            </h2>
            <p className="mx-auto mt-1.5 max-w-sm text-sm leading-6 text-muted-foreground">
              Project membantu mengelompokkan task, sprint, dan prioritas. Buat
              project pertama untuk mulai merapikan workspace.
            </p>
            <Button size="sm" className="mt-4" onClick={openCreate}>
              <Plus className="size-4" /> Buat project
            </Button>
          </div>
        </section>
      ) : (
        <section className="grid gap-3 lg:grid-cols-2 xl:grid-cols-3">
          {active.map((project) => {
            const scoped = (tasks.data ?? []).filter(
              (task) =>
                task.projectId === project.id && task.status !== "cancelled",
            );
            const done = scoped.filter((task) => task.status === "done").length;
            const percent = scoped.length
              ? Math.round((done / scoped.length) * 100)
              : 0;
            const sprintCount = (sprints.data ?? []).filter(
              (sprint) => sprint.projectId === project.id,
            ).length;
            return (
              <article
                key={project.id}
                className="flex min-h-[190px] flex-col rounded-xl border border-border/70 bg-card/40 p-4"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <h2 className="truncate text-[15px] font-extrabold">
                        {project.name}
                      </h2>
                      <Badge variant="outline" className="h-5 shrink-0 text-xs">
                        {project.status}
                      </Badge>
                    </div>
                    <p className="mt-1.5 line-clamp-2 min-h-8 text-xs leading-4 text-muted-foreground">
                      {project.description || "Belum ada deskripsi."}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      variant="outline"
                      size="icon"
                      className="size-8"
                      aria-label={`Edit ${project.name}`}
                      onClick={() => openEdit(project)}
                    >
                      <Pencil className="size-3.5" />
                    </Button>
                    <Button
                      variant="outline"
                      size="icon"
                      className="size-8"
                      aria-label={`Arsipkan ${project.name}`}
                      disabled={archiveProject.isPending}
                      onClick={() => {
                        if (
                          window.confirm(
                            `Arsipkan project "${project.name}"? Project disembunyikan dari daftar aktif, tetapi bisa dikembalikan.`,
                          )
                        ) {
                          archiveProject.mutate(project.id);
                        }
                      }}
                    >
                      <Archive className="size-3.5" />
                    </Button>
                  </div>
                </div>

                <div className="mt-auto pt-4">
                  <div className="flex items-center justify-between text-xs font-bold">
                    <span className="flex items-center gap-1.5">
                      <Target className="size-3 text-muted-foreground" />
                      {done}/{scoped.length} task
                    </span>
                    <span className="text-muted-foreground">{percent}%</span>
                  </div>
                  <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-secondary">
                    <div
                      className="h-full rounded-full bg-foreground transition-all"
                      style={{ width: `${percent}%` }}
                    />
                  </div>
                  <div className="mt-2.5 flex items-center justify-between text-xs text-muted-foreground">
                    <span>{sprintCount} sprint</span>
                    <span>update {formatRelative(project.updatedAt)}</span>
                  </div>
                </div>
              </article>
            );
          })}
        </section>
      )}

      {archived.length > 0 ? (
        <section className="rounded-xl border border-border/70 bg-card/30 p-4">
          <h2 className="text-sm font-extrabold">Project diarsipkan</h2>
          <div className="mt-3 grid gap-2">
            {archived.map((project) => (
              <div
                key={project.id}
                className="flex items-center justify-between gap-3 rounded-lg border border-border/60 px-3 py-2"
              >
                <div className="min-w-0">
                  <p className="truncate text-sm font-bold">{project.name}</p>
                  <p className="text-xs text-muted-foreground">
                    update {formatRelative(project.updatedAt)}
                  </p>
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  className="h-8 shrink-0 text-xs"
                  disabled={restoreProject.isPending}
                  onClick={() => restoreProject.mutate(project.id)}
                >
                  <ArchiveRestore className="size-3.5" /> Kembalikan
                </Button>
              </div>
            ))}
          </div>
        </section>
      ) : null}

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>
              {editing ? "Edit project" : "Project baru"}
            </DialogTitle>
            <DialogDescription>
              Project menjadi tujuan triage task dari Inbox dan pengelompok
              sprint.
            </DialogDescription>
          </DialogHeader>
          <div className="grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="project-name">Nama</Label>
              <Input
                id="project-name"
                value={form.name}
                onChange={(event) =>
                  setForm({ ...form, name: event.target.value })
                }
                placeholder="Vestra mobile"
              />
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="project-description">Deskripsi</Label>
              <Textarea
                id="project-description"
                value={form.description}
                onChange={(event) =>
                  setForm({ ...form, description: event.target.value })
                }
                placeholder="Ruang lingkup singkat…"
              />
            </div>
          </div>
          <DialogFooter>
            <Button onClick={submit} disabled={saving || !form.name.trim()}>
              {saving ? <Loader2 className="size-4 animate-spin" /> : null}
              {editing ? "Simpan project" : "Buat project"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}

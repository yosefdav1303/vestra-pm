import { ArrowRight, Check, Loader2, Plus, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/renderer/components/ui/button";
import { Input } from "@/renderer/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useArchiveTask,
  useDismissTask,
  useTasks,
  useTriageTask,
} from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const priorityTone: Record<string, string> = {
  urgent: "bg-rose-500/15 text-rose-300",
  high: "bg-amber-500/15 text-amber-300",
  medium: "bg-sky-500/15 text-sky-300",
  low: "bg-secondary text-muted-foreground",
};

interface Choice {
  project: string;
  sprint: string;
  owner: string;
  due: string;
}

function unixToDateInput(value: number | null): string {
  if (!value) return "";
  const date = new Date(value * 1000);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function dueToUnix(value: string): number | null {
  if (!value) return null;
  const date = new Date(`${value}T12:00:00`);
  return Number.isNaN(date.getTime())
    ? null
    : Math.floor(date.getTime() / 1000);
}

/**
 * Triage queue sesuai design 07-inbox: tiap item punya pemilih project,
 * sprint, owner, dan due inline; centang beberapa untuk aksi massal.
 */
export function InboxPage() {
  const tasks = useTasks();
  const projects = useProjects();
  const sprints = useSprints();
  const triage = useTriageTask();
  const archive = useArchiveTask();
  const dismiss = useDismissTask();
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);

  const [choices, setChoices] = useState<Record<number, Choice>>({});
  const [selected, setSelected] = useState<Set<number>>(new Set());

  const pending = (tasks.data ?? [])
    .filter((task) => task.needsTriage)
    .sort((a, b) => b.updatedAt - a.updatedAt);

  const seedChoice = (id: number): Choice => {
    const task = (tasks.data ?? []).find((item) => item.id === id);
    return {
      project: task?.projectId ? String(task.projectId) : "none",
      sprint: task?.sprintId ? String(task.sprintId) : "none",
      owner: task?.owner ?? "",
      due: unixToDateInput(task?.dueDate ?? null),
    };
  };

  const readChoice = (id: number) => choices[id] ?? seedChoice(id);

  const updateChoice = (id: number, patch: Partial<Choice>) => {
    setChoices((current) => ({
      ...current,
      [id]: { ...readChoice(id), ...patch },
    }));
  };

  const toggleSelected = (id: number) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const allSelected = pending.length > 0 && selected.size === pending.length;

  const toggleAll = () => {
    setSelected(allSelected ? new Set() : new Set(pending.map((t) => t.id)));
  };

  const triageOne = (id: number) => {
    // Task yang sudah diarsip/dibuang/ditriage tidak lagi ada di inbox —
    // jangan kirim ulang pilihan lama yang bisa menimpa assignment tersimpan.
    if (!pending.some((task) => task.id === id)) return;
    const choice = readChoice(id);
    triage.mutate(
      {
        id,
        projectId: choice.project === "none" ? null : Number(choice.project),
        sprintId: choice.sprint === "none" ? null : Number(choice.sprint),
        owner: choice.owner.trim() || null,
        dueDate: dueToUnix(choice.due),
      },
      {
        onSuccess: () =>
          setSelected((current) => {
            const next = new Set(current);
            next.delete(id);
            return next;
          }),
      },
    );
  };

  // Aksi massal: pakai pilihan per-item bila ada, fallback ke pilihan bersama.
  const triageSelected = () => {
    for (const id of selected) triageOne(id);
  };

  // Triage keyboard: J/K pindah, Enter triage, E arsip, X pilih.
  const [cursor, setCursor] = useState(0);
  const keyRef = useRef<(event: KeyboardEvent) => void>(() => {});
  const cursorIndex = Math.min(cursor, Math.max(0, pending.length - 1));
  keyRef.current = (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const target = event.target as HTMLElement | null;
    if (
      target?.closest(
        "a, input, textarea, select, button, [contenteditable], [role=dialog], [role=listbox], [role=combobox]",
      )
    )
      return;
    const task = pending[cursorIndex];
    if (!task) return;
    const key = event.key.toLowerCase();
    if (key === "j" || event.key === "ArrowDown") {
      setCursor(Math.min(cursorIndex + 1, pending.length - 1));
    } else if (key === "k" || event.key === "ArrowUp") {
      setCursor(Math.max(cursorIndex - 1, 0));
    } else if (event.key === "Enter") {
      triageOne(task.id);
    } else if (key === "e") {
      archive.mutate(task.id);
    } else if (key === "x") {
      toggleSelected(task.id);
    } else {
      return;
    }
    event.preventDefault();
  };
  useEffect(() => {
    const handler = (event: KeyboardEvent) => keyRef.current(event);
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);
  const cursorId = pending[cursorIndex]?.id;
  // biome-ignore lint/correctness/useExhaustiveDependencies: gulir hanya saat baris aktif berganti
  useEffect(() => {
    document
      .querySelector("[data-inbox-active=true]")
      ?.scrollIntoView({ block: "nearest" });
  }, [cursorId]);

  const fieldLabel =
    "mb-1 block text-[9px] font-bold uppercase tracking-[0.1em] text-muted-foreground";

  const renderSelectors = (id: number, compact = false) => {
    const choice = readChoice(id);
    return (
      <>
        <div className="min-w-[130px] flex-1">
          <span className={fieldLabel}>Project</span>
          <Select
            value={choice.project}
            onValueChange={(value) => updateChoice(id, { project: value })}
          >
            <SelectTrigger className="h-8 text-[11px]">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="none">Tanpa project</SelectItem>
              {projects.data?.map((project) => (
                <SelectItem key={project.id} value={String(project.id)}>
                  {project.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="min-w-[130px] flex-1">
          <span className={fieldLabel}>Sprint</span>
          <Select
            value={choice.sprint}
            onValueChange={(value) => updateChoice(id, { sprint: value })}
          >
            <SelectTrigger className="h-8 text-[11px]">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="none">Tanpa sprint</SelectItem>
              {sprints.data?.map((sprint) => (
                <SelectItem key={sprint.id} value={String(sprint.id)}>
                  {sprint.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        <div className="w-[110px]">
          <span className={fieldLabel}>Owner</span>
          <Input
            value={choice.owner}
            onChange={(event) =>
              updateChoice(id, { owner: event.target.value })
            }
            placeholder="nama"
            className="h-8 text-[11px]"
          />
        </div>
        <div className="w-[130px]">
          <span className={fieldLabel}>Due</span>
          <Input
            type="date"
            value={choice.due}
            onChange={(event) => updateChoice(id, { due: event.target.value })}
            className="h-8 text-[11px]"
          />
        </div>
        {!compact ? (
          <Button
            size="sm"
            className="h-8 text-[10.5px]"
            disabled={triage.isPending}
            onClick={() => triageOne(id)}
          >
            {triage.isPending ? (
              <Loader2 className="size-3 animate-spin" />
            ) : (
              <ArrowRight className="size-3" />
            )}
            Triage
          </Button>
        ) : null}
      </>
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3.5">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Triage queue
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Inbox
          </h1>
          <p className="mt-1.5 max-w-xl text-[12px] leading-6 text-muted-foreground">
            Item di sini belum punya konteks. Pilih project &amp; sprint supaya
            masuk board yang tepat.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={toggleAll}
            disabled={pending.length === 0}
          >
            <Check className="size-3.5" />
            {allSelected ? "Batal pilih" : "Pilih semua"}
          </Button>
          <Button
            size="sm"
            className="h-8 text-[10.5px]"
            onClick={() => openQuickAdd("task")}
          >
            <Plus className="size-3.5" /> Tambah task
          </Button>
        </div>
      </header>

      <section className="flex items-center gap-2.5 rounded-[10px] border border-border/70 bg-card/40 px-3.5 py-2.5">
        <div className="grid size-8 place-items-center rounded-[9px] bg-amber-500/15 text-[13px] text-amber-300">
          ▽
        </div>
        <div>
          <p className="text-[12px] font-bold">
            {pending.length} item menunggu triage
          </p>
          <p className="text-[10.5px] text-muted-foreground">
            Task dari Quick add dan note hasil konversi masuk ke sini.
          </p>
        </div>
        <span className="ml-auto text-[10.5px] text-muted-foreground">
          J/K pindah · Enter triage · E arsip · X pilih
        </span>
      </section>

      {selected.size > 0 ? (
        <section className="flex flex-wrap items-center gap-2 rounded-[10px] border border-amber-500/30 bg-amber-500/5 px-3.5 py-2.5">
          <span className="text-[11px] font-bold">{selected.size} dipilih</span>
          <span className="text-[10.5px] text-muted-foreground">
            — triage massal memakai pilihan project/sprint/owner/due di tiap
            baris
          </span>
          <Button
            size="sm"
            className="ml-auto h-7 text-[10px]"
            disabled={triage.isPending}
            onClick={triageSelected}
          >
            {triage.isPending ? (
              <Loader2 className="size-3 animate-spin" />
            ) : (
              <ArrowRight className="size-3" />
            )}
            Triage {selected.size} item
          </Button>
        </section>
      ) : null}

      {tasks.isPending ? (
        <p className="rounded-xl border border-dashed border-border/70 px-4 py-10 text-center text-[12px] text-muted-foreground">
          Memuat inbox…
        </p>
      ) : pending.length === 0 ? (
        <div className="rounded-xl border border-dashed border-border/70 px-4 py-14 text-center">
          <Check className="mx-auto size-6 text-emerald-400" />
          <p className="mt-2 text-[13px] font-bold">Inbox bersih</p>
          <p className="mt-1 text-[11.5px] text-muted-foreground">
            Semua task sudah punya project atau sprint.
          </p>
        </div>
      ) : (
        <div className="grid gap-2.5">
          {pending.map((task, index) => (
            <article
              key={task.id}
              data-inbox-active={index === cursorIndex}
              onPointerDown={() => setCursor(index)}
              className={cn(
                index === cursorIndex && "ring-1 ring-foreground/40",
                "rounded-[10px] border border-border/70 bg-card/40 p-3.5 transition-colors",
                selected.has(task.id) && "border-amber-500/40 bg-amber-500/5",
              )}
            >
              <div className="flex items-start gap-2.5">
                <input
                  type="checkbox"
                  className="mt-1 size-[15px] shrink-0 accent-foreground"
                  checked={selected.has(task.id)}
                  onChange={() => toggleSelected(task.id)}
                  aria-label={`Pilih ${task.title}`}
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-[7px]">
                    <p className="truncate text-[12.5px] font-bold">
                      {task.title}
                    </p>
                    <span
                      className={`shrink-0 rounded-full px-1.5 py-0.5 text-[8.5px] font-bold ${
                        priorityTone[task.priority] ?? priorityTone.low
                      }`}
                    >
                      {task.priority}
                    </span>
                  </div>
                  {task.description ? (
                    <p className="mt-1 line-clamp-2 text-[11px] leading-relaxed text-muted-foreground">
                      {task.description}
                    </p>
                  ) : null}
                  <p className="mt-1 text-[9.5px] text-muted-foreground">
                    {task.status.replace("_", " ")} ·{" "}
                    {formatRelative(task.updatedAt)}
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-[5px]">
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 text-[10px]"
                    onClick={() => archive.mutate(task.id)}
                  >
                    <X className="size-3" /> Arsip
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 text-[10px]"
                    onClick={() => dismiss.mutate(task.id)}
                  >
                    <Trash2 className="size-3" /> Buang
                  </Button>
                </div>
              </div>

              <div className="mt-2.5 flex flex-wrap items-end gap-2 border-t border-border/50 pt-2.5 pl-6">
                {renderSelectors(task.id)}
              </div>
            </article>
          ))}
        </div>
      )}

      <p className="text-[10px] text-muted-foreground">
        Arsipkan → status cancelled dan bisa dipulihkan dari Archive. Buang →
        hanya mengisi dismissed_at, task tetap ada di board.
      </p>
    </div>
  );
}

import { Loader2, MessageSquare, Send, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/renderer/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/renderer/components/ui/dropdown-menu";
import { Input } from "@/renderer/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { Textarea } from "@/renderer/components/ui/textarea";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useSprints } from "@/renderer/hooks/use-sprints";
import {
  useAddTaskComment,
  useCreateSubtask,
  useSetTaskCustomFields,
  useSetTaskDependencies,
  useSetTaskRecurrence,
  useSetTaskStatus,
  useTaskComments,
  useTasks,
  useUpdateTask,
} from "@/renderer/hooks/use-tasks";
import { dateLocale, t } from "@/renderer/lib/i18n";
import type { Task, TaskStatus } from "@/renderer/lib/ipc/schemas";
import { ALLOWED_STATUS } from "@/renderer/lib/task-utils";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

function customFieldsText(value: Record<string, unknown>): string {
  return Object.entries(value)
    .map(([key, item]) => `${key}: ${String(item)}`)
    .join("\n");
}

function parseCustomFieldsText(text: string): Record<string, unknown> {
  const result: Record<string, unknown> = {};
  for (const line of text.split("\n")) {
    const index = line.indexOf(":");
    if (index <= 0) continue;
    const key = line.slice(0, index).trim();
    const value = line.slice(index + 1).trim();
    if (key) result[key] = value;
  }
  return result;
}

const STATUS_OPTIONS: Array<{ value: TaskStatus; label: string }> = [
  { value: "todo", label: "Todo" },
  { value: "in_progress", label: "In progress" },
  { value: "blocked", label: "Blocked" },
  { value: "done", label: "Done" },
];

const PRIORITY_OPTIONS = ["low", "medium", "high", "urgent"];

function unixToDateInput(value: number | null): string {
  if (!value) return "";
  const date = new Date(value * 1000);
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function dateInputToUnix(
  value: string,
  preserveTimeFrom: number | null = null,
): number | null {
  if (!value) return null;
  const date = new Date(`${value}T12:00:00`);
  if (Number.isNaN(date.getTime())) return null;
  if (
    preserveTimeFrom !== null &&
    unixToDateInput(preserveTimeFrom) === value
  ) {
    const original = new Date(preserveTimeFrom * 1000);
    date.setHours(
      original.getHours(),
      original.getMinutes(),
      original.getSeconds(),
      0,
    );
  }
  return Math.floor(date.getTime() / 1000);
}

interface Draft {
  title: string;
  originalTitle: string;
  description: string;
  priority: string;
  owner: string;
  estimate: string;
  requirement: string;
  projectId: string;
  sprintId: string;
  due: string;
  start: string;
  status: TaskStatus;
}

function inverted(draft: Draft): boolean {
  return draft.start !== "" && draft.due !== "" && draft.start > draft.due;
}

/** Rentang terbalik: tanggal yang tidak sedang diedit mengikuti yang diedit. */
function settled(draft: Draft, edited: "start" | "due"): Draft {
  if (!inverted(draft)) return draft;
  return edited === "start"
    ? { ...draft, due: draft.start }
    : { ...draft, start: draft.due };
}

function draftFromTask(task: Task): Draft {
  return {
    title: task.title,
    originalTitle: task.title,
    description: task.description,
    priority: task.priority,
    owner: task.owner,
    estimate: task.estimate,
    requirement: task.requirement,
    projectId: task.projectId ? String(task.projectId) : "none",
    sprintId: task.sprintId ? String(task.sprintId) : "none",
    due: unixToDateInput(task.dueDate),
    start: unixToDateInput(task.startDate),
    status: task.status,
  };
}

/**
 * Sheet detail task ala design 03-task-detail: panel overlay di kanan board,
 * semua field bisa diedit dengan autosave (debounce) — Esc menutup.
 * Edit yang belum sempat terkirim di-flush saat sheet ditutup.
 */
export function TaskSheet({
  task,
  onClose,
}: {
  task: Task;
  onClose: () => void;
}) {
  const projects = useProjects();
  const sprints = useSprints();
  const tasks = useTasks();
  const updateTask = useUpdateTask();
  const setTaskStatus = useSetTaskStatus();
  const createSubtask = useCreateSubtask();
  const comments = useTaskComments(task.id);
  const addComment = useAddTaskComment();
  const setRecurrence = useSetTaskRecurrence();
  const setDependencies = useSetTaskDependencies();
  const setCustomFields = useSetTaskCustomFields();

  const [draft, setDraft] = useState<Draft>(() => draftFromTask(task));
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const timerRef = useRef<number | undefined>(undefined);
  const dirtyRef = useRef(false);
  const draftRef = useRef(draft);
  const asideRef = useRef<HTMLElement>(null);
  const taskRef = useRef(task);
  const editVersionRef = useRef(0);
  const dateFieldRef = useRef<"start" | "due">("due");
  const lastTaskIdRef = useRef(task.id);
  draftRef.current = draft;
  taskRef.current = task;

  const persist = (draftToSave: Draft, taskId?: number) => {
    const next = settled(draftToSave, dateFieldRef.current);
    const versionAtFire = editVersionRef.current;
    const fireTaskId = taskId ?? taskRef.current.id;
    updateTask.mutate(
      {
        id: taskId ?? taskRef.current.id,
        input: {
          // Judul kosong tidak valid di backend — pertahankan judul asli task
          // pemilik draft agar field lain tetap tersimpan daripada dibuang.
          title: next.title.trim() ? next.title : next.originalTitle,
          description: next.description,
          priority: next.priority,
          owner: next.owner,
          estimate: next.estimate,
          requirement: next.requirement,
          projectId: next.projectId === "none" ? null : Number(next.projectId),
          sprintId: next.sprintId === "none" ? null : Number(next.sprintId),
          dueDate: dateInputToUnix(next.due, taskRef.current.dueDate),
          startDate: dateInputToUnix(next.start, taskRef.current.startDate),
        },
      },
      {
        onSuccess: () => {
          setSavedAt(Date.now());
          // Fallback judul kosong mengikuti judul yang benar-benar tersimpan —
          // tanpa ini judul pra-rename bisa tertulis ulang di save berikutnya.
          const savedTitle = next.title.trim()
            ? next.title
            : next.originalTitle;
          // Hanya terapkan bila save ini milik task yang sedang tampil — flush
          // saat ganti task milik task lama dan draft sudah di-reset ke task baru.
          if (fireTaskId === taskRef.current.id)
            setDraft((current) => ({ ...current, originalTitle: savedTitle }));
          // Bersihkan dirty hanya bila tidak ada edit baru selama mutasi —
          // dengan begitu sheet bisa mengadopsi perubahan eksternal berikutnya
          // dan flush saat tutup tidak menimpa assignment dari board.
          if (editVersionRef.current === versionAtFire)
            dirtyRef.current = false;
        },
      },
    );
  };

  const edit = (patch: Partial<Draft>, immediate = false) => {
    const next = { ...draftRef.current, ...patch };
    setDraft(next);
    dirtyRef.current = true;
    editVersionRef.current += 1;
    window.clearTimeout(timerRef.current);
    if (immediate) {
      persist(next);
    } else {
      timerRef.current = window.setTimeout(() => persist(next), 700);
    }
  };

  // Tanggal yang diketik bisa sesaat melewati tanggal satunya (mis. baru
  // sebagian angka): rentang terbalik tidak disimpan sampai kolomnya
  // ditinggalkan, baru tanggal satunya ikut digeser.
  const editDate = (field: "start" | "due", value: string) => {
    dateFieldRef.current = field;
    const next = { ...draftRef.current, [field]: value };
    if (!inverted(next)) {
      edit({ [field]: value }, true);
      return;
    }
    setDraft(next);
    dirtyRef.current = true;
    editVersionRef.current += 1;
    window.clearTimeout(timerRef.current);
  };
  const settleDates = () => {
    const current = draftRef.current;
    if (!inverted(current)) return;
    const next = settled(current, dateFieldRef.current);
    edit({ start: next.start, due: next.due }, true);
  };

  // Flush edit yang masih dalam debounce saat sheet ditutup — tanpa ini
  // edit terakhir bisa hilang atau menimpa data segar saat sheet dibuka ulang.
  const persistRef = useRef(persist);
  persistRef.current = persist;
  useEffect(() => {
    return () => {
      window.clearTimeout(timerRef.current);
      if (dirtyRef.current) persistRef.current(draftRef.current);
    };
  }, []);

  // Task berganti (sheet dipakai untuk task lain): flush edit yang masih
  // pending ke task LAMA dulu — tanpa ini timer debounce menulis draft task
  // pertama ke task kedua — baru reset penuh.
  // biome-ignore lint/correctness/useExhaustiveDependencies: reset sengaja hanya saat task.id berubah
  useEffect(() => {
    if (lastTaskIdRef.current !== task.id) {
      window.clearTimeout(timerRef.current);
      if (dirtyRef.current)
        persistRef.current(draftRef.current, lastTaskIdRef.current);
      lastTaskIdRef.current = task.id;
      setDraft(draftFromTask(task));
      dirtyRef.current = false;
    }
  }, [task.id]);

  // Sinkron ulang saat data server berubah DAN user belum mengetik apa pun
  // sejak sheet dibuka — mencegah draft basi menimpa hasil autosave.
  // biome-ignore lint/correctness/useExhaustiveDependencies: draftFromTask stabil untuk task yang sama
  useEffect(() => {
    if (!dirtyRef.current) setDraft(draftFromTask(task));
  }, [task.updatedAt]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // Command palette menangani Esc-nya sendiri — jangan ikut menutup sheet.
      if (useUiStore.getState().commandOpen) return;
      onClose();
    };
    // Capture phase: handler ini jalan SEBELUM listener Esc milik palette
    // (document-level) — saat itu commandOpen masih true sehingga sheet tidak
    // ikut tertutup saat palette menangani Esc.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  // Fokus masuk ke sheet saat dibuka.
  useEffect(() => {
    asideRef.current?.querySelector<HTMLElement>("textarea")?.focus();
  }, []);

  const focusEdge = (edge: "first" | "last") => {
    const aside = asideRef.current;
    if (!aside) return;
    const focusables = Array.from(
      aside.querySelectorAll<HTMLElement>(
        'textarea, input, select, button, [tabindex]:not([tabindex="-1"])',
      ),
    ).filter((el) => !el.hasAttribute("disabled") && !el.dataset.focusSentinel);
    if (focusables.length === 0) return;
    (edge === "first"
      ? focusables[0]
      : focusables[focusables.length - 1]
    ).focus();
  };

  const childTasks = (tasks.data ?? []).filter(
    (item) => item.parentId === task.id && item.status !== "cancelled",
  );
  const parentTask = (tasks.data ?? []).find(
    (item) => item.id === task.parentId,
  );
  const dependencyTasks = task.dependsOn
    .map((id) => (tasks.data ?? []).find((item) => item.id === id))
    .filter((item): item is Task => Boolean(item));
  const openDependencies = dependencyTasks.filter(
    (item) => item.status !== "done" && item.status !== "cancelled",
  );
  const dependencyOptions = (tasks.data ?? [])
    .filter(
      (item) =>
        item.id !== task.id &&
        item.parentId !== task.id &&
        item.status !== "cancelled",
    )
    .slice(0, 80);

  const submitSubtask = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = event.currentTarget;
    const input = form.elements.namedItem("subtask") as HTMLInputElement | null;
    const title = input?.value.trim() ?? "";
    if (!title) return;
    createSubtask.mutate(
      { parentId: task.id, title },
      { onSuccess: () => form.reset() },
    );
  };

  const submitComment = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const form = event.currentTarget;
    const input = form.elements.namedItem(
      "comment",
    ) as HTMLTextAreaElement | null;
    const body = input?.value.trim() ?? "";
    if (!body) return;
    addComment.mutate({ id: task.id, body }, { onSuccess: () => form.reset() });
  };

  const fieldLabel =
    "mb-1 block text-[11px] font-semibold text-muted-foreground";

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-background/60 p-6 backdrop-blur-[2px]">
      {/* biome-ignore lint/a11y/noStaticElementInteractions lint/a11y/useKeyWithClickEvents: backdrop visual, Esc ditangani window listener */}
      <div className="absolute inset-0" onClick={onClose} />
      <aside
        ref={asideRef}
        className="relative flex max-h-full flex-col overflow-hidden rounded-2xl border border-border bg-card shadow-2xl"
        style={{ width: "min(1080px, 100%)" }}
      >
        {/* Sentinel awal: Shift+Tab dari elemen pertama mendarat di sini lalu dilempar ke elemen terakhir. */}
        <button
          type="button"
          tabIndex={0}
          data-focus-sentinel="start"
          aria-label=" "
          className="size-px overflow-hidden border-0 p-0 opacity-0"
          onFocus={() => focusEdge("last")}
        />
        <div
          className="sheet-strip mx-4 mt-3"
          style={{
            background:
              (projects.data ?? []).find(
                (project) => String(project.id) === draft.projectId,
              )?.color ?? "transparent",
          }}
          aria-hidden
        />
        <div className="flex items-start gap-2 border-b border-border/60 px-4 pb-3 pt-1">
          <div className="min-w-0 flex-1">
            <div className="mb-1.5 flex gap-1.5">
              <span className="inline-flex h-5 items-center rounded-full bg-secondary px-2 text-[9px] font-bold text-muted-foreground">
                TASK-{task.id}
              </span>
              {task.requirement ? (
                <span className="inline-flex h-5 items-center rounded-full bg-secondary px-2 text-[9px] font-bold text-muted-foreground">
                  {task.requirement}
                </span>
              ) : null}
            </div>
            <Textarea
              value={draft.title}
              onChange={(event) => edit({ title: event.target.value })}
              rows={2}
              className="resize-none border-0 bg-transparent px-0 text-[15px] font-extrabold leading-snug shadow-none focus-visible:ring-0"
            />
            {!draft.title.trim() ? (
              <p className="mt-0.5 text-[9.5px] font-semibold text-rose-300">
                {t(
                  "A title is required — the previous title is kept when saving",
                )}
              </p>
            ) : null}
          </div>
          <Button
            variant="ghost"
            size="sm"
            className="size-[26px] shrink-0 p-0"
            onClick={onClose}
            aria-label={t("Close")}
          >
            <X className="size-3.5" />
          </Button>
        </div>

        <div className="flex min-h-0 flex-1">
          <div className="grid flex-1 content-start gap-3.5 overflow-y-auto px-4 py-3.5">
            {parentTask ? (
              <div className="rounded-lg border border-border/60 bg-secondary/30 px-2.5 py-2 text-[10.5px] text-muted-foreground">
                {t("Subtask of")}{" "}
                <b className="text-foreground">{parentTask.title}</b>
              </div>
            ) : null}

            <div className="grid grid-cols-2 gap-2.5">
              <div>
                <span className={fieldLabel}>{t("Repeat")}</span>
                <Select
                  value={task.recurrence || "none"}
                  onValueChange={(value) =>
                    setRecurrence.mutate({
                      id: task.id,
                      recurrence: value === "none" ? "" : value,
                    })
                  }
                >
                  <SelectTrigger className="h-8 text-[11px]">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">{t("Does not repeat")}</SelectItem>
                    <SelectItem value="daily">{t("Daily")}</SelectItem>
                    <SelectItem value="weekdays">{t("Weekdays")}</SelectItem>
                    <SelectItem value="weekly">{t("Weekly")}</SelectItem>
                    <SelectItem value="monthly">{t("Monthly")}</SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div>
                <span className={fieldLabel}>{t("Blocked by")}</span>
                <select
                  multiple
                  value={task.dependsOn.map(String)}
                  onChange={(event) =>
                    setDependencies.mutate({
                      id: task.id,
                      dependsOn: Array.from(event.target.selectedOptions).map(
                        (option) => Number(option.value),
                      ),
                    })
                  }
                  className="min-h-[64px] w-full rounded-md border border-input bg-transparent px-2 py-1 text-[10.5px]"
                >
                  {dependencyOptions.map((item) => (
                    <option key={item.id} value={item.id}>
                      #{item.id} {item.title}
                    </option>
                  ))}
                </select>
                {openDependencies.length > 0 ? (
                  <p className="mt-1 text-[9.5px] font-semibold text-amber-300">
                    {t(
                      "Waiting on {0}",
                      openDependencies.map((item) => `#${item.id}`).join(", "),
                    )}
                  </p>
                ) : null}
              </div>
            </div>

            <div className="rounded-lg border border-border/60 p-2.5">
              <div className="mb-2 flex items-center justify-between">
                <span className={cn(fieldLabel, "mb-0")}>{t("Subtasks")}</span>
                <span className="text-[10px] text-muted-foreground">
                  {childTasks.filter((item) => item.status === "done").length}/
                  {childTasks.length}
                </span>
              </div>
              <div className="space-y-1.5">
                {childTasks.map((item) => (
                  <div
                    key={item.id}
                    className="flex items-center gap-2 text-[11px]"
                  >
                    <button
                      type="button"
                      className={cn(
                        "size-3.5 rounded-full border",
                        item.status === "done"
                          ? "border-emerald-400 bg-emerald-400"
                          : "border-muted-foreground/50",
                      )}
                      aria-label={t("Toggle {0}", item.title)}
                      onClick={() =>
                        setTaskStatus.mutate({
                          id: item.id,
                          nextStatus: item.status === "done" ? "todo" : "done",
                        })
                      }
                    />
                    <span
                      className={cn(
                        "min-w-0 flex-1 truncate",
                        item.status === "done" && "line-through opacity-60",
                      )}
                    >
                      {item.title}
                    </span>
                  </div>
                ))}
                {childTasks.length === 0 ? (
                  <p className="text-[10px] text-muted-foreground">
                    {t("No subtasks yet")}
                  </p>
                ) : null}
              </div>
              <form className="mt-2 flex gap-1.5" onSubmit={submitSubtask}>
                <Input
                  name="subtask"
                  placeholder={t("Add subtask")}
                  className="h-7 text-[10.5px]"
                />
                <Button
                  type="submit"
                  size="sm"
                  className="h-7 px-2 text-[10.5px]"
                >
                  {t("Add")}
                </Button>
              </form>
            </div>

            <div>
              <span className={fieldLabel}>{t("Custom fields")}</span>
              <Textarea
                key={`${task.id}-${task.updatedAt}`}
                defaultValue={customFieldsText(task.customFields)}
                rows={2}
                placeholder={t("One per line: client: Acme")}
                className="text-[11px] leading-relaxed"
                onBlur={(event) =>
                  setCustomFields.mutate({
                    id: task.id,
                    customFields: parseCustomFieldsText(event.target.value),
                  })
                }
              />
              <p className="mt-1 text-[9.5px] text-muted-foreground">
                {t("Saved as structured portable JSON.")}
              </p>
            </div>

            <div className="order-last">
              <span className={fieldLabel}>{t("Description")}</span>
              <Textarea
                value={draft.description}
                onChange={(event) => edit({ description: event.target.value })}
                rows={3}
                placeholder={t("Context, scenarios, recovery path…")}
                className="text-[11.5px] leading-relaxed"
              />
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div>
                <span className={fieldLabel}>{t("Move to")}</span>
                <div className="flex flex-wrap gap-1 pt-0.5">
                  {STATUS_OPTIONS.map((option) => {
                    const active = draft.status === option.value;
                    const allowed =
                      active ||
                      ALLOWED_STATUS[draft.status].includes(option.value);
                    return (
                      <button
                        key={option.value}
                        type="button"
                        disabled={!allowed}
                        aria-pressed={active}
                        title={
                          allowed
                            ? option.label
                            : t("Not a valid move from {0}", draft.status)
                        }
                        className={cn(
                          "h-7 rounded-md border border-border px-2 text-[10.5px]",
                          active
                            ? "border-primary/60 bg-primary/15 text-foreground"
                            : allowed
                              ? "text-muted-foreground hover:bg-muted"
                              : "cursor-not-allowed text-muted-foreground/35",
                        )}
                        onClick={() => {
                          // Chip status yang sedang aktif bukan perpindahan.
                          if (active) return;
                          const nextStatus = option.value;
                          setDraft({ ...draftRef.current, status: nextStatus });
                          // Transisi status tervalidasi backend — tidak lewat update_task.
                          setTaskStatus.mutate(
                            { id: task.id, nextStatus },
                            {
                              onError: () =>
                                // Transisi ditolak: kembalikan tampilan ke status
                                // sebenarnya.
                                setDraft((current) => ({
                                  ...current,
                                  status: taskRef.current.status,
                                })),
                            },
                          );
                        }}
                      >
                        {option.label}
                      </button>
                    );
                  })}
                </div>
              </div>
              <div>
                <span className={fieldLabel}>Priority</span>
                <Select
                  value={draft.priority}
                  onValueChange={(value) => edit({ priority: value }, true)}
                >
                  <SelectTrigger className="h-8 text-[11px]">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {PRIORITY_OPTIONS.map((option) => (
                      <SelectItem key={option} value={option}>
                        {option}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div>
                <span className={fieldLabel}>Start date</span>
                <Input
                  type="date"
                  value={draft.start}
                  onChange={(event) => editDate("start", event.target.value)}
                  onBlur={settleDates}
                  className="h-8 text-[11px]"
                />
              </div>
              <div>
                <span className={fieldLabel}>Due date</span>
                <Input
                  type="date"
                  value={draft.due}
                  onChange={(event) => editDate("due", event.target.value)}
                  onBlur={settleDates}
                  className={cn(
                    "h-8 text-[11px]",
                    task.dueDate !== null &&
                      task.dueDate < Math.floor(Date.now() / 1000) &&
                      task.status !== "done" &&
                      "text-rose-300",
                  )}
                />
              </div>
              <div>
                <span className={fieldLabel}>Owner</span>
                <Input
                  value={draft.owner}
                  onChange={(event) => edit({ owner: event.target.value })}
                  placeholder={t("not set")}
                  className="h-8 text-[11px]"
                />
              </div>
              <div>
                <span className={fieldLabel}>Project</span>
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <button
                      type="button"
                      className="flex h-8 w-full items-center gap-2 rounded-md border border-input bg-transparent px-2 text-[11px]"
                    >
                      {(() => {
                        const current = (projects.data ?? []).find(
                          (project) => String(project.id) === draft.projectId,
                        );
                        return (
                          <>
                            <span
                              className="pdot"
                              style={
                                current
                                  ? { background: current.color }
                                  : {
                                      background: "transparent",
                                      border: "1.5px dashed var(--dim)",
                                    }
                              }
                            />
                            <span className="min-w-0 flex-1 truncate text-left">
                              {current?.name ?? t("No project")}
                            </span>
                          </>
                        );
                      })()}
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="start" className="w-64">
                    <DropdownMenuRadioGroup
                      value={draft.projectId}
                      onValueChange={(value) =>
                        edit({ projectId: value }, true)
                      }
                    >
                      {(projects.data ?? [])
                        .filter((project) => project.status !== "archived")
                        .map((project) => {
                          const open = (tasks.data ?? []).filter(
                            (task) =>
                              task.projectId === project.id &&
                              task.status !== "done" &&
                              task.status !== "cancelled",
                          ).length;
                          return (
                            <DropdownMenuRadioItem
                              key={project.id}
                              value={String(project.id)}
                            >
                              <span className="proj-pick-item">
                                <span
                                  className="pdot"
                                  style={{ background: project.color }}
                                />
                                <span className="min-w-0 flex-1 truncate">
                                  {project.name}
                                </span>
                                <span className="n">
                                  {open} {t("open")}
                                </span>
                              </span>
                            </DropdownMenuRadioItem>
                          );
                        })}
                      <DropdownMenuRadioItem
                        value="none"
                        className="proj-pick-empty"
                      >
                        <span className="proj-pick-item">
                          <span
                            className="pdot"
                            style={{
                              background: "transparent",
                              border: "1.5px dashed var(--dim)",
                            }}
                          />
                          <span className="min-w-0 flex-1 truncate">
                            {t("No project")}
                          </span>
                        </span>
                      </DropdownMenuRadioItem>
                    </DropdownMenuRadioGroup>
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
              <div>
                <span className={fieldLabel}>Sprint</span>
                <Select
                  value={draft.sprintId}
                  onValueChange={(value) => edit({ sprintId: value }, true)}
                >
                  <SelectTrigger className="h-8 text-[11px]">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="none">{t("No sprint")}</SelectItem>
                    {sprints.data?.map((sprint) => (
                      <SelectItem key={sprint.id} value={String(sprint.id)}>
                        {sprint.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div>
                <span className={fieldLabel}>Estimate</span>
                <Input
                  value={draft.estimate}
                  onChange={(event) => edit({ estimate: event.target.value })}
                  placeholder={t("5 hours")}
                  className="h-8 text-[11px]"
                />
              </div>
              <div>
                <span className={fieldLabel}>Requirement</span>
                <Input
                  value={draft.requirement}
                  onChange={(event) =>
                    edit({ requirement: event.target.value })
                  }
                  placeholder="REQ-014"
                  className="h-8 text-[11px]"
                />
              </div>
            </div>
          </div>

          <section
            className="flex w-[320px] shrink-0 flex-col border-l border-border/60 bg-secondary/10"
            aria-label={t("Comments")}
          >
            <div className="flex items-center gap-2 border-b border-border/60 px-3 py-2.5">
              <MessageSquare className="size-3.5 text-muted-foreground" />
              <b className="text-[12px]">{t("Comments")}</b>
              <span className="ml-auto text-[10px] text-muted-foreground">
                {comments.data?.length ?? 0}
              </span>
            </div>
            <div className="min-h-0 flex-1 space-y-2.5 overflow-y-auto px-3 py-3">
              {(comments.data ?? []).length === 0 ? (
                <p className="text-[10.5px] text-muted-foreground">
                  {t(
                    "No comments yet. Write progress, blockers, or decisions here.",
                  )}
                </p>
              ) : null}
              {(comments.data ?? []).map((comment) => (
                <article
                  key={comment.id}
                  className={cn(
                    "rounded-lg border px-2.5 py-2",
                    comment.kind === "activity"
                      ? "border-border/50 bg-secondary/30"
                      : "border-border bg-card",
                  )}
                >
                  <p className="whitespace-pre-wrap text-[11px] leading-relaxed">
                    {comment.body}
                  </p>
                  <time className="mt-1 block text-[9.5px] font-semibold text-muted-foreground">
                    {new Date(comment.createdAt * 1000).toLocaleString(
                      dateLocale(),
                      {
                        day: "2-digit",
                        month: "short",
                        hour: "2-digit",
                        minute: "2-digit",
                      },
                    )}
                    {comment.kind === "activity" ? ` · ${t("Activity")}` : ""}
                  </time>
                </article>
              ))}
            </div>
            <form
              className="border-t border-border/60 p-2.5"
              onSubmit={submitComment}
            >
              <Textarea
                name="comment"
                rows={2}
                placeholder={t("Write a progress comment…")}
                className="resize-none text-[11px]"
              />
              <div className="mt-1.5 flex justify-end">
                <Button
                  type="submit"
                  size="sm"
                  className="h-7 gap-1 px-2.5 text-[10.5px]"
                  disabled={addComment.isPending}
                >
                  <Send className="size-3" />
                  {t("Post")}
                </Button>
              </div>
            </form>
          </section>
        </div>

        <div className="flex items-center justify-between border-t border-border/60 px-4 py-2.5">
          <span className="flex items-center gap-1.5 text-[10px] font-semibold text-muted-foreground">
            <span
              className={cn(
                "size-1.5 rounded-full",
                updateTask.isPending ? "bg-amber-400" : "bg-emerald-400",
              )}
            />
            {updateTask.isPending
              ? t("saving…")
              : savedAt
                ? t(
                    "saved {0}",
                    new Date(savedAt).toLocaleTimeString(dateLocale(), {
                      hour: "2-digit",
                      minute: "2-digit",
                    }),
                  )
                : t("autosave on")}
          </span>
          <div className="flex items-center gap-1.5">
            <Button
              size="sm"
              className="h-7 px-3 text-[11.5px]"
              onClick={onClose}
            >
              {t("Done")}
            </Button>
            {updateTask.isPending ? (
              <Loader2 className="size-3 animate-spin text-muted-foreground" />
            ) : null}
          </div>
        </div>
        {/* Sentinel akhir: Tab dari elemen terakhir dilempar kembali ke awal sheet. */}
        <button
          type="button"
          tabIndex={0}
          data-focus-sentinel="end"
          aria-label=" "
          className="size-px overflow-hidden border-0 p-0 opacity-0"
          onFocus={() => focusEdge("first")}
        />
      </aside>
    </div>
  );
}

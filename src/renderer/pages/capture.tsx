import {
  Bell,
  FileText,
  ListChecks,
  SendHorizonal,
  Trash2,
  Zap,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { Crumbs } from "@/renderer/components/app/topbar";
import { PRIORITY_CHIP } from "@/renderer/components/app/v2";
import { useCreateNote } from "@/renderer/hooks/use-notes";
import { useCreateCaptureTask, useTasks } from "@/renderer/hooks/use-tasks";
import { dateLocale, t } from "@/renderer/lib/i18n";
import { loadReminders, REMINDERS_KEY } from "@/renderer/lib/reminders";
import {
  parseQuickAddTask,
  type QuickAddTask,
} from "@/renderer/lib/task-quick-add";
import { cn } from "@/renderer/lib/utils";
import { taskCode } from "./tasks";

type CaptureMode = "task" | "note" | "reminder";
type QueuedCapture = {
  id: number;
  mode: CaptureMode;
  text: string;
  at: number;
  /** Hasil parse saat capture dibuat, supaya "tomorrow" tidak bergeser saat retry. */
  parsedTask?: QuickAddTask;
};

const DRAFT_KEY = "vestra-capture-draft";
const QUEUE_KEY = "vestra-capture-queue";

function readQueue(): QueuedCapture[] {
  try {
    const value = JSON.parse(localStorage.getItem(QUEUE_KEY) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

function writeQueue(items: QueuedCapture[]) {
  localStorage.setItem(QUEUE_KEY, JSON.stringify(items));
}

export function CapturePage() {
  const navigate = useNavigate();
  const tasks = useTasks();
  const createCaptureTask = useCreateCaptureTask();
  const createNote = useCreateNote();
  const [mode, setMode] = useState<CaptureMode>("task");
  const [text, setText] = useState(() => localStorage.getItem(DRAFT_KEY) ?? "");
  const [queue, setQueue] = useState<QueuedCapture[]>(readQueue);
  const [busy, setBusy] = useState(false);
  const syncingQueue = useRef(false);

  useEffect(() => {
    localStorage.setItem(DRAFT_KEY, text);
  }, [text]);

  const parsed = useMemo(() => parseQuickAddTask(text), [text]);
  const today = new Date().toLocaleDateString(dateLocale(), {
    weekday: "long",
    day: "numeric",
    month: "long",
  });
  const todayTasks = useMemo(() => {
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    const end = new Date(start);
    end.setDate(end.getDate() + 1);
    return (tasks.data ?? [])
      .filter(
        (task) =>
          task.status !== "done" &&
          task.status !== "cancelled" &&
          task.dueDate !== null &&
          task.dueDate * 1000 >= start.getTime() &&
          task.dueDate * 1000 < end.getTime(),
      )
      .slice(0, 5);
  }, [tasks.data]);

  const saveTask = async (
    source: string,
    parsedTask = parseQuickAddTask(source),
  ) => {
    // Satu command backend atomik: task, tanggal, dan recurrence ditulis dalam
    // satu insert. Kalau aplikasi/interaksi terputus, retry outbox tidak
    // membuat duplikat dari task yang sudah sempat ter-insert sebagian.
    await createCaptureTask.mutateAsync({
      title: parsedTask.title || source.trim(),
      priority: parsedTask.priority,
      dueDate: parsedTask.dueDate,
      recurrence: parsedTask.recurrence,
    });
  };

  const saveOne = async (
    captureMode: CaptureMode,
    source: string,
    parsedTask = parseQuickAddTask(source),
  ) => {
    if (captureMode === "note") {
      const lines = source.trim().split("\n");
      await createNote.mutateAsync({
        title: lines[0]?.slice(0, 80) || t("Quick capture"),
        folder: "Inbox",
        tags: "capture",
        body: source.trim(),
        parentId: null,
      });
      return;
    }
    if (captureMode === "reminder") {
      const parsedReminder = parsedTask;
      if (parsedReminder.dueDate === null)
        throw new Error(t("Add a date or time for the reminder."));
      const next = [
        {
          id: Date.now(),
          text: parsedReminder.title || source.trim(),
          at: parsedReminder.dueDate * 1000,
          ...(parsedReminder.recurrence
            ? { recurrence: parsedReminder.recurrence }
            : {}),
        },
        ...loadReminders(),
      ];
      localStorage.setItem(REMINDERS_KEY, JSON.stringify(next));
      return;
    }
    await saveTask(source, parsedTask);
  };

  const save = async () => {
    const source = text.trim();
    if (!source || busy) return;
    // Simpan dulu di outbox lokal sebelum request dimulai. Kalau app ditutup
    // saat save offline menggantung, capture tetap bisa di-retry; saat save
    // sukses item ini dibuang lagi dari antrean.
    const parsedCapture = parseQuickAddTask(source);
    if (mode === "reminder" && parsedCapture.dueDate === null) {
      toast.error(t("Add a date or time for the reminder."));
      return;
    }
    const queued = {
      id: Date.now(),
      mode,
      text: source,
      at: Date.now(),
      parsedTask: parsedCapture,
    };
    // Basis penulisan selalu storage terbaru: tab/jendela lain bisa menambah
    // capture selama halaman ini terbuka.
    const withPending = [queued, ...readQueue()];
    setQueue(withPending);
    writeQueue(withPending);
    localStorage.removeItem(DRAFT_KEY);
    setBusy(true);
    const clearQueued = () => {
      // Jangan bergantung pada setState/React component lifecycle: save bisa
      // selesai setelah halaman Capture unmount, tetapi item outbox tetap
      // harus terhapus dari localStorage agar tidak di-sync ulang.
      const next = readQueue().filter((item) => item.id !== queued.id);
      writeQueue(next);
      setQueue(next);
    };
    try {
      await saveOne(mode, source, parsedCapture);
      clearQueued();
      setText((current) => (current.trim() === source ? "" : current));
      toast.success(t("Capture saved"));
    } catch (error) {
      setText((current) => (current.trim() === source ? "" : current));
      toast.error(
        error instanceof Error ? error.message : t("Capture queued for retry."),
      );
    } finally {
      setBusy(false);
    }
  };

  const removeQueued = (id: number) => {
    // Saat sync sedang menyalin/memproses batch, penghapusan tidak bisa
    // membatalkan request yang sudah berjalan. Kunci aksi ini sampai sync
    // selesai; item tetap bisa dihapus begitu queue idle lagi.
    if (syncingQueue.current) return;
    const next = readQueue().filter((item) => item.id !== id);
    writeQueue(next);
    setQueue(next);
  };

  const flushQueue = async () => {
    const currentQueue = readQueue();
    setQueue(currentQueue);
    if (currentQueue.length === 0 || busy) return;
    syncingQueue.current = true;
    setBusy(true);
    const failed: QueuedCapture[] = [];
    for (const item of [...currentQueue].reverse()) {
      try {
        await saveOne(item.mode, item.text, item.parsedTask);
      } catch {
        failed.unshift(item);
      }
    }
    // Item yang ditambahkan tab lain selama flush tidak ikut terhapus.
    const processed = new Set(currentQueue.map((item) => item.id));
    const next = [
      ...failed,
      ...readQueue().filter((item) => !processed.has(item.id)),
    ];
    setQueue(next);
    writeQueue(next);
    syncingQueue.current = false;
    setBusy(false);
    if (failed.length === 0) toast.success(t("Capture queue synced"));
    else toast.error(t("Some captures are still queued."));
  };

  return (
    <div className="capture-page">
      <Crumbs items={["Home", "Capture"]} />
      <section className="capture-hero">
        <div>
          <p className="eyebrow">{today}</p>
          <h1 className="h1 display">{t("Quick capture")}</h1>
          <p className="mut">
            {t(
              "Capture first; Vestra parses dates, priority, and recurrence before saving.",
            )}
          </p>
        </div>
        <span className={cn("chip sq", queue.length > 0 ? "a" : "g")}>
          {queue.length > 0
            ? t("{0} queued", queue.length)
            : t("Local draft safe")}
        </span>
      </section>

      <section className="card pad capture-input-card">
        <div
          className="capture-modes"
          role="tablist"
          aria-label={t("Capture type")}
        >
          {(
            [
              ["task", ListChecks, t("Task")],
              ["note", FileText, t("Note")],
              ["reminder", Bell, t("Reminder")],
            ] as const
          ).map(([key, Icon, label]) => (
            <button
              key={key}
              type="button"
              role="tab"
              aria-selected={mode === key}
              className={cn("capture-mode", mode === key && "on")}
              onClick={() => setMode(key)}
            >
              <Icon />
              {label}
            </button>
          ))}
        </div>
        <textarea
          // biome-ignore lint/a11y/noAutofocus: halaman ini memang dibuka untuk capture cepat
          autoFocus
          value={text}
          onChange={(event) => setText(event.target.value)}
          placeholder={t(
            "Tomorrow 09:00 follow up invoice, high priority, repeat weekly…",
          )}
          onKeyDown={(event) => {
            if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
              event.preventDefault();
              void save();
            }
          }}
        />
        {mode !== "note" && text.trim() ? (
          <div className="capture-parse">
            <span className="note">{t("Parse preview")}</span>
            <span className="chip sq b trunc">
              {parsed.title || text.trim()}
            </span>
            {parsed.dueDate !== null ? (
              <span className="chip sq a">
                {new Date(parsed.dueDate * 1000).toLocaleString(dateLocale())}
              </span>
            ) : null}
            {parsed.priority !== "medium" ? (
              <span className={cn("chip sq", PRIORITY_CHIP[parsed.priority])}>
                {parsed.priority}
              </span>
            ) : null}
            {parsed.recurrence ? (
              <span className="chip sq g">
                {t("Repeats {0}", parsed.recurrence)}
              </span>
            ) : null}
          </div>
        ) : null}
        <div className="row">
          <button
            type="button"
            className="btn p"
            disabled={busy || !text.trim()}
            onClick={() => void save()}
          >
            <SendHorizonal />
            {busy ? t("Saving…") : t("Save capture")}
          </button>
          <span className="note">{t("Ctrl+Enter saves instantly")}</span>
        </div>
      </section>

      <div className="capture-grid">
        <section className="card pad">
          <div className="row" style={{ marginBottom: 8 }}>
            <h2 className="h2">{t("Today glance")}</h2>
            <button
              type="button"
              className="btn sm sp"
              onClick={() => navigate("/today")}
            >
              {t("Open today")}
            </button>
          </div>
          {todayTasks.length === 0 ? (
            <p className="mut">{t("No tasks due today.")}</p>
          ) : (
            todayTasks.map((task) => (
              <div key={task.id} className="capture-task">
                <span className="id dim">{taskCode(task)}</span>
                <span className="trunc grow">{task.title}</span>
                <span className={cn("chip sq", PRIORITY_CHIP[task.priority])}>
                  {task.priority}
                </span>
              </div>
            ))
          )}
        </section>
        <section className="card pad">
          <div className="row" style={{ marginBottom: 8 }}>
            <h2 className="h2">{t("Offline queue")}</h2>
            <button
              type="button"
              className="btn sm sp"
              disabled={busy || queue.length === 0}
              onClick={() => void flushQueue()}
            >
              <Zap />
              {t("Sync queue")}
            </button>
          </div>
          {queue.length === 0 ? (
            <p className="mut">
              {t(
                "Queue is empty. Failed captures are stored here before retry.",
              )}
            </p>
          ) : (
            queue.map((item) => (
              <div key={item.id} className="capture-task">
                <span className="chip sq">{item.mode}</span>
                <span className="trunc grow">{item.text}</span>
                <button
                  type="button"
                  className="ib"
                  aria-label={t("Remove queued capture")}
                  title={t("Remove queued capture")}
                  disabled={busy}
                  onClick={() => removeQueued(item.id)}
                >
                  <Trash2 />
                </button>
              </div>
            ))
          )}
        </section>
      </div>
    </div>
  );
}

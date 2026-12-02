import { t } from "@/renderer/lib/i18n";
import { createNote } from "@/renderer/lib/ipc/notes";

const DRAFT_KEY = "vestra-capture-draft";
const QUEUE_KEY = "vestra-capture-queue";
const RECENT_KEY = "vestra-capture-recent";

type LegacyQueuedCapture = {
  mode?: unknown;
  text?: unknown;
  at?: unknown;
  parsedTask?: {
    dueDate?: unknown;
    priority?: unknown;
    recurrence?: unknown;
  };
};

function readLegacyQueue(): LegacyQueuedCapture[] {
  try {
    const value = JSON.parse(localStorage.getItem(QUEUE_KEY) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

function cleanupLegacyKeys() {
  try {
    localStorage.removeItem(DRAFT_KEY);
    localStorage.removeItem(QUEUE_KEY);
    localStorage.removeItem(RECENT_KEY);
  } catch {
    // Kalau storage tidak bisa ditulis, data lama dibiarkan agar recovery bisa retry.
  }
}

async function recoverNow() {
  let draft = "";
  try {
    draft = localStorage.getItem(DRAFT_KEY) ?? "";
  } catch {
    return;
  }
  const queue = readLegacyQueue();
  const sections: string[] = [];
  if (draft.trim()) {
    sections.push(`## ${t("Unsaved draft")}\n\n${draft.trim()}`);
  }
  for (const item of queue) {
    const text = typeof item.text === "string" ? item.text.trim() : "";
    if (!text) continue;
    const mode = typeof item.mode === "string" ? item.mode : "capture";
    const when =
      typeof item.at === "number"
        ? new Date(item.at).toLocaleString()
        : t("unknown time");
    const details: string[] = [];
    const schedulingApplies = mode === "task" || mode === "reminder";
    const dueDate = item.parsedTask?.dueDate;
    if (
      schedulingApplies &&
      typeof dueDate === "number" &&
      Number.isFinite(dueDate)
    ) {
      details.push(
        `${t("Resolved deadline")}: ${new Date(dueDate * 1000).toLocaleString()}`,
      );
    }
    if (
      schedulingApplies &&
      typeof item.parsedTask?.recurrence === "string" &&
      item.parsedTask.recurrence
    ) {
      details.push(`${t("Recurrence")}: ${item.parsedTask.recurrence}`);
    }
    if (
      mode === "task" &&
      typeof item.parsedTask?.priority === "string" &&
      item.parsedTask.priority &&
      item.parsedTask.priority !== "medium"
    ) {
      details.push(`${t("Priority")}: ${item.parsedTask.priority}`);
    }
    const detailBlock = details.length ? `${details.join("\n")}\n\n` : "";
    sections.push(
      `## ${t("Queued {0} at {1}", mode, when)}\n\n${detailBlock}${text}`,
    );
  }

  if (sections.length > 0) {
    await createNote({
      title: t("Recovered Capture items"),
      folder: "Inbox",
      tags: "capture-recovery",
      body: `${t(
        "The Capture menu was removed. These unsaved items were recovered automatically.",
      )}\n\n${sections.join("\n\n---\n\n")}`,
      parentId: null,
    });
  }
  cleanupLegacyKeys();
}

let recoveryPromise: Promise<void> | null = null;

/**
 * Capture page lama menyimpan draft/outbox hanya di localStorage. Setelah page
 * dihapus, isi yang belum sempat tersimpan dipindahkan sekali ke Notes/Inbox
 * supaya tidak menjadi yatim di storage.
 */
export async function recoverLegacyCaptureData(): Promise<void> {
  if (!recoveryPromise) recoveryPromise = recoverNow();
  try {
    await recoveryPromise;
  } catch {
    // Gagal membuat note recovery: key lama sengaja tidak dihapus sehingga
    // startup berikutnya bisa mencoba lagi tanpa kehilangan isi capture.
    recoveryPromise = null;
  }
}

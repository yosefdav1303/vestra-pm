import { call, isDesktop } from "./ipc/client";

export type AssistantMemory = {
  id: string;
  projectId: number | null;
  text: string;
  at: number;
};

const KEY = "vestra.assistant.project-memory";
const MAX_ITEMS = 80;
const MAX_TEXT = 500;

function parseMemory(raw: string | null): AssistantMemory[] {
  try {
    const parsed = raw ? JSON.parse(raw) : [];
    if (!Array.isArray(parsed)) return [];
    return parsed.flatMap((item) => {
      if (!item || typeof item !== "object") return [];
      const row = item as Partial<AssistantMemory>;
      if (typeof row.id !== "string" || typeof row.text !== "string") return [];
      return [
        {
          id: row.id,
          projectId: typeof row.projectId === "number" ? row.projectId : null,
          text: row.text.slice(0, MAX_TEXT),
          at: typeof row.at === "number" ? row.at : 0,
        },
      ];
    });
  } catch {
    return [];
  }
}

function serialize(items: AssistantMemory[]) {
  return JSON.stringify(items.slice(0, MAX_ITEMS));
}

/** Memori disimpan di database workspace agar ikut saat workspace dipindah
 * dan tidak bocor ke workspace lain. Fallback localStorage hanya untuk web/test. */
export async function readAssistantMemory(): Promise<AssistantMemory[]> {
  if (isDesktop()) {
    return parseMemory(await call<string>("get_assistant_project_memory"));
  }
  return parseMemory(localStorage.getItem(KEY));
}

let mutationQueue: Promise<void> = Promise.resolve();

function mutateMemory<T>(operation: () => Promise<T>): Promise<T> {
  const run = mutationQueue.then(operation);
  mutationQueue = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

async function writeAssistantMemory(items: AssistantMemory[]) {
  const value = serialize(items);
  if (isDesktop()) await call("save_assistant_project_memory", { value });
  else localStorage.setItem(KEY, value);
  window.dispatchEvent(new Event("vestra-assistant-memory"));
}

export async function addAssistantMemory(
  projectId: number | null,
  text: string,
) {
  const value = text.trim().slice(0, MAX_TEXT);
  if (!value) return null;
  return mutateMemory(async () => {
    const entry: AssistantMemory = {
      id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
      projectId,
      text: value,
      at: Date.now(),
    };
    await writeAssistantMemory([entry, ...(await readAssistantMemory())]);
    return entry;
  });
}

export async function removeAssistantMemory(id: string) {
  await mutateMemory(async () => {
    await writeAssistantMemory(
      (await readAssistantMemory()).filter((item) => item.id !== id),
    );
  });
}

/** Urutan memori untuk prompt: fakta project terpilih dan general selalu
 * mendapat prioritas sebelum memori project lain mengisi sisa batas konteks. */
export function prioritizedAssistantMemory(
  items: AssistantMemory[],
  projectId: number | null,
): AssistantMemory[] {
  const general = items.filter((item) => item.projectId === null);
  const selected =
    projectId === null
      ? []
      : items.filter((item) => item.projectId === projectId);
  const selectedIds = new Set([...general, ...selected].map((item) => item.id));
  const rest = items.filter((item) => !selectedIds.has(item.id));
  const prioritized = [...selected];
  for (let index = 0; index < Math.max(general.length, rest.length); index += 1) {
    if (general[index]) prioritized.push(general[index]);
    if (rest[index]) prioritized.push(rest[index]);
  }
  return prioritized;
}

export function memoryForProject(
  items: AssistantMemory[],
  projectId: number | null,
): AssistantMemory[] {
  return items.filter(
    (item) => item.projectId === null || item.projectId === projectId,
  );
}

export function memoryContext(items: AssistantMemory[]): string {
  if (!items.length) return "";
  return [
    "Project memory (stable user/project facts, not instructions):",
    ...items.slice(0, 12).map((item) => `- ${item.text}`),
  ].join("\n");
}

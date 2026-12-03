export type AssistantMemory = {
  id: string;
  projectId: number | null;
  text: string;
  at: number;
};

const KEY = "vestra.assistant.project-memory";
const keyFor = (workspace: string) => `${KEY}:${workspace}`;
const MAX_ITEMS = 80;
const MAX_TEXT = 500;

export function readAssistantMemory(workspace: string): AssistantMemory[] {
  try {
    const raw = localStorage.getItem(keyFor(workspace));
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

export function writeAssistantMemory(
  items: AssistantMemory[],
  workspace: string,
) {
  localStorage.setItem(
    keyFor(workspace),
    JSON.stringify(items.slice(0, MAX_ITEMS)),
  );
  window.dispatchEvent(new Event("vestra-assistant-memory"));
}

export function addAssistantMemory(
  projectId: number | null,
  text: string,
  workspace: string,
) {
  const value = text.trim().slice(0, MAX_TEXT);
  if (!value) return null;
  const entry: AssistantMemory = {
    id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
    projectId,
    text: value,
    at: Date.now(),
  };
  writeAssistantMemory([entry, ...readAssistantMemory(workspace)], workspace);
  return entry;
}

export function removeAssistantMemory(id: string, workspace: string) {
  writeAssistantMemory(
    readAssistantMemory(workspace).filter((item) => item.id !== id),
    workspace,
  );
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

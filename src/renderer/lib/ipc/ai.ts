import { z } from "zod";
import { call, callParsed } from "./client";

export const AI_PROVIDERS = ["chatgpt", "claude", "antigravity"] as const;
export type AiProvider = (typeof AI_PROVIDERS)[number];
export type AiVia = "subscription" | "key";

const connectionSchema = z
  .object({
    id: z.enum(AI_PROVIDERS),
    installed: z.boolean(),
    detected: z.boolean(),
    installing: z.boolean(),
    signing_in: z.boolean(),
    supported: z.boolean(),
    needs_node: z.boolean(),
    has_key: z.boolean(),
  })
  .transform(({ has_key, needs_node, signing_in, ...rest }) => ({
    ...rest,
    signingIn: signing_in,
    needsNode: needs_node,
    hasKey: has_key,
  }));
export type AiConnection = z.infer<typeof connectionSchema>;

export const AI_INFO: Record<
  AiProvider,
  {
    name: string;
    /** Agen ACP resmi untuk jalur langganan, dan kira-kira ukuran unduhannya. */
    app: string;
    size: string;
    keyLabel: string;
    keyUrl: string;
    model: string;
  }
> = {
  chatgpt: {
    name: "ChatGPT",
    app: "Codex",
    size: "450 MB",
    keyLabel: "OpenAI API key",
    keyUrl: "https://platform.openai.com/api-keys",
    model: "gpt-4o-mini",
  },
  claude: {
    name: "Claude",
    app: "Claude Agent",
    size: "460 MB",
    keyLabel: "Anthropic API key",
    keyUrl: "https://console.anthropic.com/settings/keys",
    model: "claude-sonnet-4-5",
  },
  antigravity: {
    name: "Antigravity",
    app: "Google Antigravity",
    size: "830 MB",
    keyLabel: "Gemini API key",
    keyUrl: "https://aistudio.google.com/apikey",
    model: "gemini-2.5-flash",
  },
};

export function aiConnections(): Promise<AiConnection[]> {
  return callParsed("ai_connections", (value) =>
    z.array(connectionSchema).parse(value),
  );
}

/** Key langsung masuk penyimpanan kredensial OS; tidak pernah dibaca balik. */
export function aiSaveKey(provider: AiProvider, key: string): Promise<void> {
  return call<void>("ai_save_key", { provider, key });
}

export function aiDeleteKey(provider: AiProvider): Promise<void> {
  return call<void>("ai_delete_key", { provider });
}

/** Memasang agen ACP resmi penyedia ke folder data Vestra. */
export function aiInstall(provider: AiProvider): Promise<void> {
  return call<void>("ai_install", { provider });
}

/** Membuka halaman login penyedia di browser; selesai saat login tersimpan. */
export function aiLogin(provider: AiProvider): Promise<void> {
  return call<void>("ai_login", { provider });
}

export function aiCancelLogin(provider: AiProvider): Promise<void> {
  return call<void>("ai_cancel_login", { provider });
}

const statusSchema = z
  .object({
    signed_in: z.boolean(),
    models: z.array(z.object({ id: z.string(), name: z.string() })),
    current: z.string(),
  })
  .transform(({ signed_in, ...rest }) => ({ ...rest, signedIn: signed_in }));
export type AiStatus = z.infer<typeof statusSchema>;

export const aiStatusKey = (provider: AiProvider) => ["ai-status", provider];

export function aiStatus(provider: AiProvider): Promise<AiStatus> {
  return callParsed("ai_status", (value) => statusSchema.parse(value), {
    provider,
  });
}

export type AiChoice = { provider: AiProvider; via: AiVia; model: string };

export function aiAsk(
  choice: AiChoice,
  system: string,
  prompt: string,
): Promise<string> {
  return call<string>("ai_ask", { ...choice, system, prompt });
}

const CHOICE_KEY = "vestra.ai.choice";
const choiceSchema = z.object({
  provider: z.enum(AI_PROVIDERS),
  via: z.enum(["subscription", "key"]),
  model: z.string(),
});

/** Pilihan penyedia untuk Assistant. Bukan rahasia: hanya nama dan model. */
export function readAiChoice(): AiChoice | null {
  try {
    const raw = window.localStorage.getItem(CHOICE_KEY);
    return raw ? choiceSchema.parse(JSON.parse(raw)) : null;
  } catch {
    return null;
  }
}

export function writeAiChoice(choice: AiChoice | null) {
  if (choice) window.localStorage.setItem(CHOICE_KEY, JSON.stringify(choice));
  else window.localStorage.removeItem(CHOICE_KEY);
}

const KEY_MODELS = "vestra.ai.keyModels";

/** Model yang dipakai dengan API key tiap penyedia. */
export function readKeyModel(provider: AiProvider): string {
  try {
    const saved = JSON.parse(window.localStorage.getItem(KEY_MODELS) ?? "{}");
    const model = saved?.[provider];
    return typeof model === "string" && model.trim()
      ? model
      : AI_INFO[provider].model;
  } catch {
    return AI_INFO[provider].model;
  }
}

export function writeKeyModel(provider: AiProvider, model: string) {
  let saved: Record<string, string> = {};
  try {
    saved = JSON.parse(window.localStorage.getItem(KEY_MODELS) ?? "{}") ?? {};
  } catch {
    saved = {};
  }
  saved[provider] = model;
  window.localStorage.setItem(KEY_MODELS, JSON.stringify(saved));
}

/** Pilihan masih bisa dipakai dengan sambungan yang ada sekarang. */
export function choiceUsable(
  choice: AiChoice | null,
  connections: AiConnection[] | undefined,
): choice is AiChoice {
  const connection = connections?.find((item) => item.id === choice?.provider);
  if (!choice || !connection) return false;
  return choice.via === "subscription"
    ? connection.installed
    : connection.hasKey && choice.model.trim().length > 0;
}

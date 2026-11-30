import { z } from "zod";
import { call, callParsed } from "./client";

export const AI_PROVIDERS = ["chatgpt", "claude", "antigravity"] as const;
export type AiProvider = (typeof AI_PROVIDERS)[number];
export type AiVia = "subscription" | "key";

const connectionSchema = z
  .object({
    id: z.enum(AI_PROVIDERS),
    cli: z.string().nullable(),
    subscription: z.boolean(),
    has_key: z.boolean(),
  })
  .transform(({ has_key, ...rest }) => ({ ...rest, hasKey: has_key }));
export type AiConnection = z.infer<typeof connectionSchema>;

export const AI_INFO: Record<
  AiProvider,
  {
    name: string;
    /** Program resmi untuk jalur langganan. */
    app: string;
    install: string;
    login: string;
    keyLabel: string;
    keyUrl: string;
    model: string;
  }
> = {
  chatgpt: {
    name: "ChatGPT",
    app: "Codex CLI",
    install: "npm install -g @openai/codex",
    login: "codex login",
    keyLabel: "OpenAI API key",
    keyUrl: "https://platform.openai.com/api-keys",
    model: "gpt-4o-mini",
  },
  claude: {
    name: "Claude",
    app: "Claude Code",
    install: "npm install -g @anthropic-ai/claude-code",
    login: "claude",
    keyLabel: "Anthropic API key",
    keyUrl: "https://console.anthropic.com/settings/keys",
    model: "claude-sonnet-4-5",
  },
  antigravity: {
    name: "Antigravity",
    app: "Antigravity",
    install: "",
    login: "",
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

/** Pilihan masih bisa dipakai dengan sambungan yang ada sekarang. */
export function choiceUsable(
  choice: AiChoice | null,
  connections: AiConnection[] | undefined,
): choice is AiChoice {
  const connection = connections?.find((item) => item.id === choice?.provider);
  if (!choice || !connection) return false;
  return choice.via === "subscription"
    ? connection.subscription && connection.cli !== null
    : connection.hasKey && choice.model.trim().length > 0;
}

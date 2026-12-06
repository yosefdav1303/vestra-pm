import { listen } from "@tauri-apps/api/event";
import { z } from "zod";
import { call, callParsed, isDesktop } from "./client";

export const AI_PROVIDERS = ["chatgpt", "claude", "antigravity"] as const;
export type AiProvider = (typeof AI_PROVIDERS)[number];
export type AiVia = "subscription" | "key";

const connectionSchema = z
  .object({
    id: z.enum(AI_PROVIDERS),
    installed: z.boolean(),
    detected: z.boolean(),
    installing: z.boolean(),
    install_percent: z.number().nullable().optional(),
    signing_in: z.boolean(),
    supported: z.boolean(),
    needs_node: z.boolean(),
    has_key: z.boolean(),
  })
  .transform(
    ({ has_key, needs_node, signing_in, install_percent, ...rest }) => ({
      ...rest,
      installPercent: install_percent ?? null,
      signingIn: signing_in,
      needsNode: needs_node,
      hasKey: has_key,
    }),
  );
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
    // Arsip resmi Google: 105 MB di Windows, 274 MB di Linux.
    size: navigator.userAgent.includes("Windows") ? "105 MB" : "275 MB",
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

export function aiFinishSignIn(provider: AiProvider): Promise<void> {
  return call<void>("ai_finish_sign_in", { provider });
}

export function aiSignInWaiting(provider: AiProvider): Promise<boolean> {
  return call<boolean>("ai_sign_in_waiting", { provider });
}

export type AiSignInPrompt = { waiting: boolean; url: string | null };

export function aiSignInPrompt(provider: AiProvider): Promise<AiSignInPrompt> {
  return call<AiSignInPrompt>("ai_sign_in_prompt", { provider });
}

export function aiDeliverAuthRedirect(url: string): Promise<number> {
  return call<number>("ai_deliver_auth_redirect", { url });
}

const statusSchema = z
  .object({
    signed_in: z.boolean(),
    models: z.array(z.object({ id: z.string(), name: z.string() })),
    current: z.string(),
  })
  .transform(({ signed_in, ...rest }) => ({ ...rest, signedIn: signed_in }));
export type AiStatus = z.infer<typeof statusSchema>;

const STATUS_CACHE_KEY = "vestra.ai.statusCache";
const STATUS_CACHE_TTL_MS = 24 * 60 * 60 * 1000;
const cachedStatusSchema = z.object({
  signedIn: z.boolean(),
  models: z.array(z.object({ id: z.string(), name: z.string() })),
  current: z.string(),
  at: z.number(),
});

/** Cache daftar model di localStorage supaya picker tidak kosong saat ACP startup. */
function readStatusCache(): Record<string, unknown> {
  try {
    const parsed: unknown = JSON.parse(
      window.localStorage.getItem(STATUS_CACHE_KEY) ?? "{}",
    );
    return typeof parsed === "object" &&
      parsed !== null &&
      !Array.isArray(parsed)
      ? (parsed as Record<string, unknown>)
      : {};
  } catch {
    return {};
  }
}

export function readCachedAiStatus(provider: AiProvider): AiStatus | undefined {
  try {
    const all = readStatusCache();
    const parsed = cachedStatusSchema.safeParse(all?.[provider]);
    if (!parsed.success) return undefined;
    if (Date.now() - parsed.data.at > STATUS_CACHE_TTL_MS) return undefined;
    const { at: _, ...status } = parsed.data;
    return status;
  } catch {
    return undefined;
  }
}

export function writeCachedAiStatus(
  provider: AiProvider,
  status: AiStatus,
): void {
  try {
    const all = readStatusCache();
    if (!status.signedIn) {
      delete all[provider];
    } else {
      all[provider] = { ...status, at: Date.now() };
    }
    window.localStorage.setItem(STATUS_CACHE_KEY, JSON.stringify(all));
  } catch {
    // Abaikan kegagalan storage.
  }
}

export const aiStatusKey = (provider: AiProvider) => ["ai-status", provider];

export async function aiStatus(provider: AiProvider): Promise<AiStatus> {
  const status = await callParsed(
    "ai_status",
    (value) => statusSchema.parse(value),
    { provider },
  );
  writeCachedAiStatus(provider, status);
  return status;
}

export type AiChoice = { provider: AiProvider; via: AiVia; model: string };

const answerSchema = z.object({
  text: z.string(),
  tokens: z.number().nullable(),
  used: z.number().nullable(),
  size: z.number().nullable(),
});
export type AiAnswerMeta = {
  provider: string;
  model: string;
  tokens: number | null;
  used: number | null;
  size: number | null;
  seconds: number;
  /** true bila usage diperkirakan lokal karena provider tidak melaporkan context window. */
  estimated?: boolean;
};

let lastMeta: AiAnswerMeta | null = null;
/** Angka pemakaian dari jawaban terakhir; dibaca sekali oleh pemanggilnya. */
export function takeAnswerMeta(): AiAnswerMeta | null {
  const meta = lastMeta;
  lastMeta = null;
  return meta;
}

const TALLY_KEY = "vestra.ai.tally";
const tallySchema = z.object({
  month: z.string(),
  providers: z.record(
    z.string(),
    z.object({ chats: z.number(), tokens: z.number() }),
  ),
});
export type AiTally = z.infer<typeof tallySchema>;
export const AI_TALLY_EVENT = "vestra-ai-tally";

function thisMonth() {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

/** Jumlah jawaban dan token bulan ini per penyedia; hanya di komputer ini. */
export function readAiTally(): AiTally {
  try {
    const raw = window.localStorage.getItem(TALLY_KEY);
    const saved = raw ? tallySchema.parse(JSON.parse(raw)) : null;
    if (saved?.month === thisMonth()) return saved;
  } catch {
    // Catatan rusak dimulai lagi dari nol.
  }
  return { month: thisMonth(), providers: {} };
}

function addToTally(provider: AiProvider, tokens: number | null) {
  const tally = readAiTally();
  const row = tally.providers[provider] ?? { chats: 0, tokens: 0 };
  tally.providers[provider] = {
    chats: row.chats + 1,
    tokens: row.tokens + (tokens ?? 0),
  };
  window.localStorage.setItem(TALLY_KEY, JSON.stringify(tally));
  window.dispatchEvent(new Event(AI_TALLY_EVENT));
}

export type AiChunkKind = "phase" | "thought" | "text";
export type AiChunk = { kind: AiChunkKind; text: string };
export type AiChunkHandler = (chunk: AiChunk) => void;

export type AiAskImage = {
  mimeType: string;
  data: string;
};

export async function aiAsk(
  choice: AiChoice,
  system: string,
  prompt: string,
  onChunk?: AiChunkHandler,
  images: AiAskImage[] = [],
  reasoning = "off",
): Promise<string> {
  const started = Date.now();
  const streamId = `ai-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  const unlisten =
    onChunk && isDesktop()
      ? await listen<{ id: string; text: string; kind?: AiChunkKind }>(
          "vestra-ai-chunk",
          (event) => {
            if (event.payload.id === streamId) {
              onChunk({
                kind: event.payload.kind ?? "text",
                text: event.payload.text,
              });
            }
          },
        )
      : null;
  let answer: z.infer<typeof answerSchema>;
  try {
    answer = await callParsed("ai_ask", (value) => answerSchema.parse(value), {
      ...choice,
      system,
      prompt,
      streamId,
      images,
      reasoning,
    });
  } finally {
    unlisten?.();
  }
  lastMeta = {
    provider: choice.provider,
    model: choice.model,
    tokens: answer.tokens,
    used: answer.used,
    size: answer.size,
    seconds: Math.round((Date.now() - started) / 1000),
  };
  addToTally(choice.provider, answer.tokens);
  return answer.text;
}

/** Warm pool ala Troupe: proses + satu sesi ACP disiapkan sebelum user kirim. */
export function aiPrewarm(choice: AiChoice, reasoning = "off"): Promise<void> {
  return call<void>("ai_prewarm", {
    provider: choice.provider,
    model: choice.model,
    reasoning,
  });
}

const usageSchema = z
  .object({
    status: z.enum(["ok", "signed_out", "unavailable", "error"]),
    plan: z.string().nullable(),
    windows: z.array(
      z.object({
        label: z.string(),
        percent: z.number(),
        resets_at: z.string().nullable(),
      }),
    ),
    message: z.string().nullable(),
  })
  .transform(({ windows, ...rest }) => ({
    ...rest,
    windows: windows.map(({ resets_at, ...window }) => ({
      ...window,
      // ChatGPT mengirim detik epoch, yang lain waktu ISO.
      resetsAt: resets_at
        ? /^\d+$/.test(resets_at)
          ? Number(resets_at) * 1000
          : Date.parse(resets_at) || null
        : null,
    })),
  }));
export type AiUsage = z.infer<typeof usageSchema>;

export const aiUsageKey = (provider: AiProvider) => ["ai-usage", provider];

/** Batas langganan (persen terpakai, waktu reset) dari program penyedia. */
export function aiUsage(provider: AiProvider): Promise<AiUsage> {
  return callParsed("ai_usage", (value) => usageSchema.parse(value), {
    provider,
  });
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

export function aiCustomSaveKey(key: string): Promise<void> {
  return call<void>("ai_custom_save_key", { key });
}

export function aiCustomKey(): Promise<string | null> {
  return call<string | null>("ai_custom_key");
}

export function aiCustomDeleteKey(): Promise<void> {
  return call<void>("ai_custom_delete_key");
}

export function aiCustomModels(
  kind: string,
  url: string,
  key?: string,
): Promise<string[]> {
  return callParsed(
    "ai_custom_models",
    (value) => z.array(z.string()).parse(value),
    { kind, url, key },
  );
}

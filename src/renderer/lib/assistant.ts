import { t } from "@/renderer/lib/i18n";
import agentInstructions from "./assistant-agent.md?raw";
import {
  type AiAskImage,
  type AiChoice,
  type AiChunkHandler,
  aiAsk,
} from "./ipc/ai";
import type { WebResult } from "./ipc/integrations";
import type { ProviderSettings, SearchHit } from "./ipc/schemas";

const SYSTEM_PROMPT = agentInstructions.trim();

export function providerReady(
  provider: ProviderSettings | null,
  apiKey: string,
): boolean {
  if (!provider?.model || !provider.url) return false;
  return provider.kind === "ollama" || apiKey.length > 0;
}

function providerEndpoint(provider: ProviderSettings, apiKey: string): string {
  const url = new URL(provider.url);
  if (!["http:", "https:"].includes(url.protocol)) {
    throw new Error(t("Provider URL must use HTTP or HTTPS."));
  }
  const base = url.toString().replace(/\/+$/, "");
  if (provider.kind === "anthropic") {
    return `${base.endsWith("/v1") ? base : `${base}/v1`}/messages`;
  }
  if (provider.kind === "google") {
    return `${base}/models/${encodeURIComponent(provider.model)}:generateContent?key=${encodeURIComponent(apiKey)}`;
  }
  if (provider.kind === "ollama") return `${base}/api/chat`;
  return `${base}/chat/completions`;
}

function openAiText(content: unknown): string {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return content
    .map((item) => {
      if (typeof item !== "object" || item === null) return "";
      const part = item as { text?: unknown; content?: unknown };
      if (typeof part.text === "string") return part.text;
      if (typeof part.content === "string") return part.content;
      return "";
    })
    .filter(Boolean)
    .join("\n");
}

function openAiFinishReason(data: unknown): string {
  if (typeof data !== "object" || data === null) return "";
  const choices = (data as { choices?: Array<{ finish_reason?: unknown }> })
    .choices;
  const reason = choices?.[0]?.finish_reason;
  return typeof reason === "string" ? reason : "";
}

function openAiReasoningText(data: unknown): string {
  if (typeof data !== "object" || data === null) return "";
  const choices = (
    data as { choices?: Array<{ message?: { reasoning_content?: unknown } }> }
  ).choices;
  return openAiText(choices?.[0]?.message?.reasoning_content);
}

function exactJsonObject(text: string): string {
  const trimmed = text.trim();
  if (!trimmed.startsWith("{") || !trimmed.endsWith("}")) return "";
  try {
    const parsed: unknown = JSON.parse(trimmed);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed))
      return "";
    // Fallback reasoning hanya dipakai untuk output diagram. JSON valid yang
    // bukan diagram tidak boleh bocor mentah ke percakapan.
    const nodes = (parsed as { nodes?: unknown }).nodes;
    return Array.isArray(nodes) && nodes.length > 0 ? trimmed : "";
  } catch {
    return "";
  }
}

function providerText(data: unknown, kind: ProviderSettings["kind"]): string {
  if (typeof data !== "object" || data === null) return "";
  const record = data as Record<string, unknown>;

  if (kind === "anthropic") {
    const content = record.content as Array<{ text?: string }> | undefined;
    return (content ?? [])
      .map((item) => item.text)
      .filter(Boolean)
      .join("\n");
  }
  if (kind === "google") {
    const candidates = record.candidates as
      | Array<{ content?: { parts?: Array<{ text?: string }> } }>
      | undefined;
    return (candidates?.[0]?.content?.parts ?? [])
      .map((item) => item.text)
      .filter(Boolean)
      .join("\n");
  }
  if (kind === "ollama") {
    const message = record.message as { content?: string } | undefined;
    return message?.content ?? "";
  }

  const choices = record.choices as
    | Array<{ message?: { content?: unknown } }>
    | undefined;
  return openAiText(choices?.[0]?.message?.content);
}

export type ChatTurn = { role: "user" | "assistant"; text: string };

export type ReasoningEffort = "off" | "low" | "medium" | "high";

export function readReasoningEffort(): ReasoningEffort {
  const saved = window.localStorage.getItem("vestra.assistant.reasoning");
  return saved === "low" || saved === "medium" || saved === "high"
    ? saved
    : "off";
}

export type AiImage = {
  name: string;
  mimeType: string;
  dataUrl: string;
};

function imagePayload(image: AiImage): { mimeType: string; data: string } {
  const [, data = ""] = image.dataUrl.split(",", 2);
  return { mimeType: image.mimeType || "image/png", data };
}

/** Potong teks panjang dengan menjaga awal dan akhir. Bagian tengah diberi
 * penanda agar model tahu ada kompresi, bukan dokumen yang memang selesai. */
export function fitTextBudget(text: string, maxChars: number): string {
  const clean = text.trim();
  if (clean.length <= maxChars) return clean;
  const head = Math.floor(maxChars * 0.58);
  const tail = Math.floor(maxChars * 0.28);
  const omitted = clean.length - head - tail;
  return `${clean.slice(0, head)}\n\n[... ${omitted} characters compressed ...]\n\n${clean.slice(-tail)}`;
}

const HISTORY_BUDGET = 4_000;
const WORKSPACE_CONTEXT_BUDGET = 6_000;
const WEB_CONTEXT_BUDGET = 3_000;

/** Riwayat pendek ala handoff Troupe: intent user pertama dipertahankan,
 * lalu hanya turn terbaru yang masuk budget. Bukan replay transcript penuh. */
export function buildChatHistory(turns: ChatTurn[]): string {
  const clean = turns.filter((turn) => turn.text.trim());
  if (!clean.length) return "";
  const firstUser = clean.find((turn) => turn.role === "user");
  const recent = clean.slice(-6);
  const rows: string[] = [];
  if (firstUser && !recent.includes(firstUser)) {
    rows.push(
      `Original user intent: ${firstUser.text.replace(/\s+/g, " ").trim().slice(0, 500)}`,
    );
    rows.push("[... older turns compressed ...]");
  }
  rows.push(
    ...recent.map((turn) => {
      const collapsed = turn.text.replace(/\s+/g, " ").trim();
      const text = fitTextBudget(collapsed, 900);
      return `${turn.role === "user" ? "User" : "Assistant"}: ${text}`;
    }),
  );
  return fitTextBudget(
    `Recent conversation (use it to resolve follow-up references):\n${rows.join("\n")}`,
    HISTORY_BUDGET,
  );
}

export function buildContext(hits: SearchHit[]): string {
  if (!hits.length) return "No matching local source was found.";
  const text = hits
    .map(
      (hit) =>
        `[${hit.entityType}] ${hit.title}\n${fitTextBudget(hit.snippet || "No snippet available.", 1200)}`,
    )
    .join("\n\n");
  return fitTextBudget(text, WORKSPACE_CONTEXT_BUDGET);
}

/** Bertanya lewat sambungan AI (langganan atau API key di backend). */
export function askConnection(
  choice: AiChoice,
  question: string,
  hits: SearchHit[],
  task?: AiTask,
  web: WebResult[] = [],
  history = "",
  onChunk?: AiChunkHandler,
  images: AiImage[] = [],
  reasoning: ReasoningEffort = "off",
): Promise<string> {
  const { system, user } = task ?? chatTask(question, hits, web, history);
  const payload: AiAskImage[] = images.flatMap((image) => {
    const [, data = ""] = image.dataUrl.split(",", 2);
    return data ? [{ mimeType: image.mimeType, data }] : [];
  });
  return aiAsk(choice, system, user, onChunk, payload, reasoning);
}

/** Satu permintaan ke model: instruksi, isi, dan batas panjang jawaban. */
export type AiTask = {
  system: string;
  user: string;
  maxTokens: number;
  jsonResponse?: boolean;
  /** false untuk artefak seperti dokumen: jangan menempelkan notice chat ke hasil. */
  outputLimitNotice?: boolean;
  images?: AiImage[];
};

const REASONING_TOKEN_ALLOWANCE = 1024;

function isReasoningRouter(provider: ProviderSettings): boolean {
  const host = provider.url.toLowerCase();
  return (
    host.includes("brandkamu") ||
    host.includes("sumorouter") ||
    host.includes("larasrouter")
  );
}

function needsLowReasoning(provider: ProviderSettings): boolean {
  return (
    provider.model.toLowerCase().includes("deepseek") ||
    isReasoningRouter(provider)
  );
}

function chatTask(
  question: string,
  hits: SearchHit[],
  web: WebResult[] = [],
  history = "",
): AiTask {
  const evidence: string[] = [];
  if (history) evidence.push(history);
  if (hits.length > 0) {
    evidence.push(`Workspace context:\n${buildContext(hits)}`);
  }
  if (web.length > 0) {
    evidence.push(`Web search results:\n${buildWebContext(web)}`);
  }
  return {
    system: SYSTEM_PROMPT,
    user: `${evidence.length ? `${evidence.join("\n\n")}\n\n` : ""}Question: ${question}`,
    maxTokens: 1600,
  };
}

const LIVE_WEB_TOPICS = [
  "ihsg",
  "idx composite",
  "stock price",
  "share price",
  "harga saham",
  "harga emas",
  "gold price",
  "bitcoin",
  "crypto",
  "exchange rate",
  "kurs",
  "berita terkini",
  "latest news",
  "breaking news",
  "market cap",
  "pasar saham",
  "stock market",
];
const PRICE_WEB_WORDS = ["harga", "price", "saham", "stock", "market"];
const CURRENT_WEB_WORDS = [
  "sekarang",
  "saat ini",
  "hari ini",
  "terkini",
  "current",
  "today",
  "now",
  "latest",
  "live",
  "real-time",
];
const PRIVATE_WEB_WORDS = [
  "my",
  "saya",
  "aku",
  "task",
  "tasks",
  "tugas",
  "project",
  "proyek",
  "meeting",
  "rapat",
  "note",
  "notes",
  "catatan",
  "document",
  "dokumen",
  "email",
  "password",
  "token",
  "credential",
];
const CHAT_FILLER = new Set([
  "bro",
  "masbro",
  "dong",
  "dongh",
  "kok",
  "kog",
  "sih",
  "tolong",
]);

function hasWord(text: string, needle: string): boolean {
  return text.split(/[^\p{L}\p{N}]+/u).some((word) => word === needle);
}

function mentionsPhrase(text: string, phrase: string): boolean {
  if (phrase.includes(" ") || phrase.includes("-"))
    return text.includes(phrase);
  return hasWord(text, phrase);
}

function wantsCurrentWebSearch(question: string): boolean {
  const text = question.toLowerCase();
  if (
    PRIVATE_WEB_WORDS.some((word) => hasWord(text, word)) ||
    text.includes("api key")
  ) {
    return false;
  }
  if (LIVE_WEB_TOPICS.some((topic) => mentionsPhrase(text, topic))) {
    return true;
  }
  return (
    PRICE_WEB_WORDS.some((word) => hasWord(text, word)) &&
    CURRENT_WEB_WORDS.some((current) => mentionsPhrase(text, current))
  );
}

/** Permintaan eksplisit atau fakta publik terkini yang memang butuh data web/live. */
export function wantsWebSearch(question: string): boolean {
  const text = question.toLowerCase();
  const explicit =
    /\b(web search|search the web|search online|search the internet|internet search|cari di web|cari di internet|cari online|pencarian web|pencarian internet)\b/.test(
      text,
    );
  return explicit || wantsCurrentWebSearch(question);
}

/** Query publik dibaca mesin pencari lebih baik tanpa filler chat dan shorthand. */
export function webSearchQuery(question: string): string {
  const parts = question.split(/\s+/).filter(Boolean);
  const cleaned = parts
    .map((part) =>
      part.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "").toLowerCase(),
    )
    .filter((part, index) => {
      if (part.length === 0) return false;
      const vocative = (part === "bro" || part === "masbro") && index === 0;
      const particle =
        CHAT_FILLER.has(part) &&
        part !== "bro" &&
        part !== "masbro" &&
        part !== "tolong";
      return !vocative && !particle && !(part === "tolong" && index === 0);
    })
    .map((part) => (part === "brp" ? "berapa" : part));
  return cleaned.length > 0 ? cleaned.join(" ") : question.trim();
}

export function buildWebContext(results: WebResult[]): string {
  return fitTextBudget(
    results
      .slice(0, 5)
      .map(
        (result, index) =>
          `[${index + 1}] ${result.title}\n${result.snippet || "No snippet available."}\n${result.url}`,
      )
      .join("\n\n"),
    WEB_CONTEXT_BUDGET,
  );
}

export function safeWebText(text: string): string {
  // Snippet/judul adalah data publisher. Kurung siku diganti supaya isi hasil
  // pencarian tidak bisa menyisipkan tautan Markdown terselubung ke jawaban.
  return text.replace(/\[/g, "(").replace(/\]/g, ")");
}

/** Jawaban mode lokal saat pengguna meminta web search tanpa model AI. */
export function localWebAnswer(question: string, results: WebResult[]): string {
  if (!results.length) {
    return t(
      "I found no web results for “{0}”. Try more specific keywords.",
      question,
    );
  }
  const lines = results
    .slice(0, 5)
    .map(
      (result, index) =>
        `${index + 1}. **${safeWebText(result.title)}** — ${safeWebText(result.snippet || t("No snippet available."))}`,
    );
  return [
    `## ${t("Web results for “{0}”:", question)}`,
    "",
    ...lines,
    "",
    t(
      "Open a result from Answer sources for the exact current figure. Connect an AI provider if you want these results summarized.",
    ),
  ].join("\n");
}

export async function callProvider(
  provider: ProviderSettings,
  apiKey: string,
  question: string,
  hits: SearchHit[],
  task?: AiTask,
  web: WebResult[] = [],
  history = "",
  images: AiImage[] = [],
  reasoning: ReasoningEffort = "off",
): Promise<string> {
  if (!providerReady(provider, apiKey)) {
    throw new Error(t("Set up a provider and API key in Settings first."));
  }

  const { system, user, maxTokens } =
    task ?? chatTask(question, hits, web, history);
  const taskImages = task?.images ?? images;
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
  };
  let body: Record<string, unknown>;

  if (provider.kind === "anthropic") {
    headers["x-api-key"] = apiKey;
    headers["anthropic-version"] = "2023-06-01";
    body = {
      model: provider.model,
      max_tokens: maxTokens,
      system,
      messages: [
        {
          role: "user",
          content:
            taskImages.length > 0
              ? [
                  { type: "text", text: user },
                  ...taskImages.map((image) => ({
                    type: "image",
                    source: {
                      type: "base64",
                      media_type: imagePayload(image).mimeType,
                      data: imagePayload(image).data,
                    },
                  })),
                ]
              : user,
        },
      ],
    };
  } else if (provider.kind === "google") {
    body = {
      contents: [
        {
          role: "user",
          parts: [
            {
              text: `${system}\n\n${user}`,
            },
            ...taskImages.map((image) => ({
              inline_data: {
                mime_type: imagePayload(image).mimeType,
                data: imagePayload(image).data,
              },
            })),
          ],
        },
      ],
      generationConfig: { temperature: 0.2, maxOutputTokens: maxTokens },
    };
  } else if (provider.kind === "ollama") {
    body = {
      model: provider.model,
      stream: false,
      messages: [
        { role: "system", content: system },
        {
          role: "user",
          content: user,
          images:
            taskImages.length > 0
              ? taskImages.map((image) => imagePayload(image).data)
              : undefined,
        },
      ],
    };
  } else {
    headers.Authorization = `Bearer ${apiKey}`;
    body = {
      model: provider.model,
      temperature: 0.2,
      messages: [
        { role: "system", content: system },
        {
          role: "user",
          content:
            taskImages.length > 0
              ? [
                  { type: "text", text: user },
                  ...taskImages.map((image) => ({
                    type: "image_url",
                    image_url: { url: image.dataUrl },
                  })),
                ]
              : user,
        },
      ],
    };
    if (needsLowReasoning(provider)) {
      // Sumo/Laras Router mengaktifkan reasoning DeepSeek secara default.
      // Reasoning dihitung sebagai output, jadi cadangan token mengikuti mode
      // yang dipilih user; mode off mematikan thinking bila upstream mendukung.
      const baseAllowance =
        reasoning === "high"
          ? REASONING_TOKEN_ALLOWANCE * 4
          : reasoning === "medium"
            ? REASONING_TOKEN_ALLOWANCE * 2
            : REASONING_TOKEN_ALLOWANCE;
      const allowance = task?.jsonResponse ? baseAllowance * 2 : baseAllowance;
      if (isReasoningRouter(provider)) {
        body.max_completion_tokens = maxTokens + allowance;
      } else {
        body.max_tokens = maxTokens + allowance;
      }
      body.reasoning_effort = reasoning === "off" ? "low" : reasoning;
      if (
        provider.model.toLowerCase().includes("deepseek") &&
        reasoning === "off"
      ) {
        body.thinking = { type: "disabled" };
      }
      // Jangan memakai response_format JSON saat reasoning aktif: beberapa
      // DeepSeek menaruh seluruh JSON di reasoning_content dan mengosongkan
      // content final. Instruksi JSON tetap ada di prompt dan divalidasi Vestra.
    }
  }

  const endpoint = providerEndpoint(provider, apiKey);
  const post = () =>
    fetch(endpoint, {
      method: "POST",
      headers,
      body: JSON.stringify(body),
    });
  let response = await post();
  let data = await response.json().catch(() => ({}));
  if (!response.ok && body.thinking) {
    // Beberapa proxy OpenAI-compatible menolak field DeepSeek thinking; ulangi
    // dengan reasoning_effort low saja daripada menggagalkan pertanyaan user.
    delete body.thinking;
    response = await post();
    data = await response.json().catch(() => ({}));
  }

  if (!response.ok) {
    const record = data as { error?: { message?: string } | string };
    const message =
      typeof record.error === "string" ? record.error : record.error?.message;
    throw new Error(
      message || t("Provider returned HTTP {0}", response.status),
    );
  }

  let answer = providerText(data, provider.kind);
  if (!answer && provider.kind === "openai" && task?.jsonResponse) {
    answer = exactJsonObject(openAiReasoningText(data));
  }
  if (!answer) throw new Error(t("Provider returned no text."));
  if (provider.kind === "openai" && openAiFinishReason(data) === "length") {
    const canUseChatNotice =
      !task?.jsonResponse && task?.outputLimitNotice !== false;
    if (canUseChatNotice) {
      const messages = Array.isArray(body.messages) ? body.messages : [];
      const continuation = {
        ...body,
        messages: [
          ...messages,
          { role: "assistant", content: answer },
          {
            role: "user",
            content:
              "Continue the answer exactly where it stopped. Do not repeat earlier text.",
          },
        ],
      };
      const continuedResponse = await fetch(endpoint, {
        method: "POST",
        headers,
        body: JSON.stringify(continuation),
      });
      const continuedData = await continuedResponse.json().catch(() => ({}));
      if (continuedResponse.ok) {
        const more = providerText(continuedData, provider.kind);
        if (more) answer = `${answer}${more}`;
        if (openAiFinishReason(continuedData) !== "length") return answer;
      }
    }
    if (!canUseChatNotice) {
      throw new Error(
        t("Provider reached the output limit before finishing the answer."),
      );
    }
    return `${answer}\n\n${t("Answer reached the provider output limit. Ask “continue” for the rest.")}`;
  }
  return answer;
}

export function localAnswer(question: string, hits: SearchHit[]): string {
  if (!hits.length) {
    return t(
      "I found no local source for “{0}”. Try other keywords, or configure a provider in Settings for model answers.",
      question,
    );
  }

  const lines = hits
    .slice(0, 4)
    .map(
      (hit) =>
        `• [${hit.entityType}] ${hit.title} — ${hit.snippet || t("no snippet")}`,
    );

  return [
    t("From the local workspace:"),
    ...lines,
    "",
    t(
      "This summary only uses the sources above. No model is configured, so nothing is made up.",
    ),
  ].join("\n");
}

export function keywords(question: string): string[] {
  const words = question
    .toLowerCase()
    .split(/[^a-z0-9]+/i)
    .map((word) => word.trim())
    .filter((word) => word.length > 4);

  return [...new Set(words)].slice(0, 4);
}

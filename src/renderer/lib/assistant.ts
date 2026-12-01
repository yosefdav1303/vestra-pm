import { t } from "@/renderer/lib/i18n";
import agentInstructions from "./assistant-agent.md?raw";
import { type AiChoice, aiAsk } from "./ipc/ai";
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
    | Array<{ message?: { content?: string } }>
    | undefined;
  return choices?.[0]?.message?.content ?? "";
}

export type ChatTurn = { role: "user" | "assistant"; text: string };

/** Riwayat pendek untuk model: cukup menjawab lanjutan seperti "buat diagramnya". */
export function buildChatHistory(turns: ChatTurn[]): string {
  const recent = turns.slice(-8).filter((turn) => turn.text.trim());
  if (!recent.length) return "";
  const lines = recent.map((turn) => {
    const text = turn.text.replace(/\s+/g, " ").trim().slice(0, 1400);
    return `${turn.role === "user" ? "User" : "Assistant"}: ${text}`;
  });
  return `Recent conversation (use it to resolve follow-up references):\n${lines.join("\n")}`;
}

export function buildContext(hits: SearchHit[]): string {
  if (!hits.length) return "No matching local source was found.";
  return hits
    .map(
      (hit) =>
        `[${hit.entityType}] ${hit.title}\n${hit.snippet || "No snippet available."}`,
    )
    .join("\n\n");
}

/** Bertanya lewat sambungan AI (langganan atau API key di backend). */
export function askConnection(
  choice: AiChoice,
  question: string,
  hits: SearchHit[],
  task?: AiTask,
  web: WebResult[] = [],
  history = "",
): Promise<string> {
  const { system, user } = task ?? chatTask(question, hits, web, history);
  return aiAsk(choice, system, user);
}

/** Satu permintaan ke model: instruksi, isi, dan batas panjang jawaban. */
export type AiTask = { system: string; user: string; maxTokens: number };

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
    maxTokens: 700,
  };
}

/** Permintaan yang jelas butuh data web/live, bukan hanya workspace lokal. */
export function wantsWebSearch(question: string): boolean {
  const text = question.toLowerCase();
  return (
    /\b(web search|search the web|search online|search the internet|internet search|cari di web|cari di internet|cari online|pencarian web|pencarian internet)\b/.test(
      text,
    ) ||
    (/\b(harga|price|stock|saham|ihsg|crypto|kurs|exchange rate)\b/.test(
      text,
    ) &&
      /\b(sekarang|skrng|saat ini|hari ini|today|current|now|live|terbaru|latest)\b/.test(
        text,
      )) ||
    (/\b(weather|cuaca)\b/.test(text) &&
      /\b(sekarang|saat ini|hari ini|today|current|now)\b/.test(text)) ||
    /\b(berita terbaru|latest news|current news)\b/.test(text)
  );
}

export function buildWebContext(results: WebResult[]): string {
  return results
    .slice(0, 5)
    .map(
      (result, index) =>
        `[${index + 1}] ${result.title}\n${result.snippet || "No snippet available."}\n${result.url}`,
    )
    .join("\n\n");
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
): Promise<string> {
  if (!providerReady(provider, apiKey)) {
    throw new Error(t("Set up a provider and API key in Settings first."));
  }

  const { system, user, maxTokens } = task ?? chatTask(question, hits, web, history);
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
          content: user,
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
          content: user,
        },
      ],
    };
  }

  const response = await fetch(providerEndpoint(provider, apiKey), {
    method: "POST",
    headers,
    body: JSON.stringify(body),
  });
  const data = await response.json().catch(() => ({}));

  if (!response.ok) {
    const record = data as { error?: { message?: string } | string };
    const message =
      typeof record.error === "string" ? record.error : record.error?.message;
    throw new Error(
      message || t("Provider returned HTTP {0}", response.status),
    );
  }

  const answer = providerText(data, provider.kind);
  if (!answer) throw new Error(t("Provider returned no text."));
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

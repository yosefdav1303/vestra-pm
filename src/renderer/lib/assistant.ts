import { t } from "@/renderer/lib/i18n";
import { type AiChoice, aiAsk } from "./ipc/ai";
import type { ProviderSettings, SearchHit } from "./ipc/schemas";

const SYSTEM_PROMPT =
  "You are Vestra Assistant. Answer clearly and briefly. Use the supplied workspace context when relevant. Never claim a task, note, or file action was saved. Say when evidence is insufficient.";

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
): Promise<string> {
  const { system, user } = task ?? chatTask(question, hits);
  return aiAsk(choice, system, user);
}

/** Satu permintaan ke model: instruksi, isi, dan batas panjang jawaban. */
export type AiTask = { system: string; user: string; maxTokens: number };

function chatTask(question: string, hits: SearchHit[]): AiTask {
  return {
    system: SYSTEM_PROMPT,
    user: `Workspace context:\n${buildContext(hits)}\n\nQuestion: ${question}`,
    maxTokens: 700,
  };
}

export async function callProvider(
  provider: ProviderSettings,
  apiKey: string,
  question: string,
  hits: SearchHit[],
  task?: AiTask,
): Promise<string> {
  if (!providerReady(provider, apiKey)) {
    throw new Error(t("Set up a provider and API key in Settings first."));
  }

  const { system, user, maxTokens } = task ?? chatTask(question, hits);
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

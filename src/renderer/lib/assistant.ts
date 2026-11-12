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
    throw new Error("URL provider harus memakai HTTP atau HTTPS.");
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

export async function callProvider(
  provider: ProviderSettings,
  apiKey: string,
  question: string,
  hits: SearchHit[],
): Promise<string> {
  if (!providerReady(provider, apiKey)) {
    throw new Error("Konfigurasikan provider dan API key di Settings dulu.");
  }

  const context = buildContext(hits);
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
  };
  let body: Record<string, unknown>;

  if (provider.kind === "anthropic") {
    headers["x-api-key"] = apiKey;
    headers["anthropic-version"] = "2023-06-01";
    body = {
      model: provider.model,
      max_tokens: 700,
      system: SYSTEM_PROMPT,
      messages: [
        {
          role: "user",
          content: `Workspace context:\n${context}\n\nQuestion: ${question}`,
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
              text: `${SYSTEM_PROMPT}\n\nWorkspace context:\n${context}\n\nQuestion: ${question}`,
            },
          ],
        },
      ],
      generationConfig: { temperature: 0.2, maxOutputTokens: 700 },
    };
  } else if (provider.kind === "ollama") {
    body = {
      model: provider.model,
      stream: false,
      messages: [
        { role: "system", content: SYSTEM_PROMPT },
        {
          role: "user",
          content: `Workspace context:\n${context}\n\nQuestion: ${question}`,
        },
      ],
    };
  } else {
    headers.Authorization = `Bearer ${apiKey}`;
    body = {
      model: provider.model,
      temperature: 0.2,
      messages: [
        { role: "system", content: SYSTEM_PROMPT },
        {
          role: "user",
          content: `Workspace context:\n${context}\n\nQuestion: ${question}`,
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
      message || `Provider mengembalikan HTTP ${response.status}`,
    );
  }

  const answer = providerText(data, provider.kind);
  if (!answer) throw new Error("Provider tidak mengembalikan teks.");
  return answer;
}

export function localAnswer(question: string, hits: SearchHit[]): string {
  if (!hits.length) {
    return `Saya tidak menemukan sumber lokal untuk “${question}”. Coba kata kunci lain, atau konfigurasikan provider di Settings untuk jawaban dari model.`;
  }

  const lines = hits
    .slice(0, 4)
    .map(
      (hit) =>
        `• [${hit.entityType}] ${hit.title} — ${hit.snippet || "tanpa cuplikan"}`,
    );

  return [
    "Dari workspace lokal:",
    ...lines,
    "",
    "Ringkasan ini hanya memakai sumber di atas. Belum ada model yang dikonfigurasi, jadi tidak ada jawaban yang dikarang.",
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

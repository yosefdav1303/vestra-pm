import { describe, expect, it, vi } from "vitest";
import {
  buildContext,
  buildWebContext,
  callProvider,
  keywords,
  localAnswer,
  localWebAnswer,
  providerReady,
  wantsWebSearch,
  webSearchQuery,
} from "@/renderer/lib/assistant";
import {
  fileExtension,
  fileKind,
  formatCount,
  formatRelative,
  formatSize,
} from "@/renderer/lib/format";
import {
  readCachedAiStatus,
  writeCachedAiStatus,
} from "@/renderer/lib/ipc/ai";
import {
  githubRepoSchema,
  mediaInfoSchema,
  webResultSchema,
} from "@/renderer/lib/ipc/integrations";
import type { SearchHit } from "@/renderer/lib/ipc/schemas";
import { ALLOWED_STATUS, statusPath } from "@/renderer/lib/task-utils";

const hit = (overrides: Partial<SearchHit> = {}): SearchHit => ({
  entityType: "note",
  id: 1,
  title: "Keputusan arsitektur",
  snippet: "Renderer dipisah dari backend",
  ...overrides,
});

describe("format", () => {
  it("membulatkan ukuran byte ke satuan yang masuk akal", () => {
    expect(formatSize(512)).toBe("512 B");
    expect(formatSize(2048)).toBe("2 KB");
    expect(formatSize(5 * 1024 * 1024)).toBe("5.0 MB");
  });

  it("tidak menampilkan NaN untuk angka rusak", () => {
    expect(formatSize(Number.NaN)).toBe("—");
  });

  it("memakai pemisah ribuan sesuai bahasa aktif", () => {
    expect(formatCount(1234567)).toBe("1,234,567");
  });

  it("menampilkan waktu relatif tanpa nilai negatif", () => {
    const now = Math.floor(Date.now() / 1000);
    expect(formatRelative(now + 60)).toBe("just now");
    expect(formatRelative(now - 120)).toBe("2 min ago");
    expect(formatRelative(now - 7200)).toBe("2 h ago");
  });

  it("mengenali jenis file dari ekstensi dan mime", () => {
    expect(fileExtension("Laporan Final.PDF")).toBe("pdf");
    expect(fileExtension(".gitconfig")).toBe("file");
    expect(fileExtension("folder\\archive.tar.gz")).toBe("gz");
    expect(fileExtension("README.")).toBe("file");
    expect(fileKind("catatan.md")).toBe("text");
    expect(fileKind("data.CSV")).toBe("sheet");
    expect(fileKind("foto.PNG")).toBe("image");
    expect(fileKind("dokumen", "application/pdf")).toBe("pdf");
    expect(fileKind("arsip.zip")).toBe("other");
  });
});

describe("task status flow", () => {
  it("mengizinkan backlog diprioritaskan atau diselesaikan langsung", () => {
    expect(ALLOWED_STATUS.backlog).toContain("todo");
    expect(ALLOWED_STATUS.backlog).toContain("done");
  });

  it("mengizinkan task selesai dibuka ulang ke kolom aktif", () => {
    expect(ALLOWED_STATUS.done).toEqual([
      "backlog",
      "todo",
      "in_progress",
      "review",
    ]);
    expect(ALLOWED_STATUS.done).not.toContain("cancelled");
  });

  it("menjangkau review lewat in progress untuk task baru", () => {
    expect(statusPath("backlog", "review")).toEqual([
      "backlog",
      "in_progress",
      "review",
    ]);
    expect(statusPath("todo", "review")).toEqual([
      "todo",
      "in_progress",
      "review",
    ]);
    expect(statusPath("in_progress", "review")).toEqual([
      "in_progress",
      "review",
    ]);
  });
});

describe("assistant grounding", () => {
  it("menolak provider tanpa model atau URL", () => {
    expect(
      providerReady(
        { kind: "openai", name: "x", model: "", url: "https://x" },
        "key",
      ),
    ).toBe(false);
    expect(
      providerReady({ kind: "openai", name: "x", model: "m", url: "" }, "key"),
    ).toBe(false);
  });

  it("mewajibkan API key kecuali Ollama", () => {
    const openai = {
      kind: "openai" as const,
      name: "x",
      model: "m",
      url: "https://x",
    };
    const ollama = {
      kind: "ollama" as const,
      name: "x",
      model: "m",
      url: "http://l",
    };

    expect(providerReady(openai, "")).toBe(false);
    expect(providerReady(openai, "sk-1")).toBe(true);
    expect(providerReady(ollama, "")).toBe(true);
  });

  it("menyusun konteks dari sumber lokal", () => {
    expect(buildContext([])).toBe("No matching local source was found.");
    expect(buildContext([hit({ snippet: "" })])).toContain(
      "No snippet available.",
    );
    expect(buildContext([hit()])).toContain("[note] Keputusan arsitektur");
  });

  it("mengambil kata kunci unik yang cukup panjang", () => {
    expect(keywords("Apa keputusan arsitektur terakhir?")).toEqual([
      "keputusan",
      "arsitektur",
      "terakhir",
    ]);
    expect(keywords("ini itu")).toEqual([]);
  });

  it("menjawab hanya dari sumber dan mengaku bila kosong", () => {
    const empty = localAnswer("apa itu", []);
    expect(empty).toContain("found no local source");

    const grounded = localAnswer("arsitektur", [hit()]);
    expect(grounded).toContain("[note] Keputusan arsitektur");
    expect(grounded).toContain("nothing is made up");
  });

  it("mengenali permintaan yang butuh web search", () => {
    expect(wantsWebSearch("coba web search")).toBe(true);
    expect(wantsWebSearch("harga IHSG sekarang berapa")).toBe(true);
    expect(wantsWebSearch("bro harga saham sekarang brp")).toBe(true);
    expect(wantsWebSearch("Search the internet for Rust documentation")).toBe(
      true,
    );
    expect(wantsWebSearch("What is the weather in Jakarta today?")).toBe(false);
    expect(wantsWebSearch("apa itu inflasi")).toBe(false);
    expect(wantsWebSearch("tell me what you know")).toBe(false);
    expect(wantsWebSearch("harga saham untuk project saya")).toBe(false);
  });

  it("membersihkan filler chat dari query web", () => {
    expect(webSearchQuery("bro harga saham sekarang brp?")).toBe(
      "harga saham sekarang berapa",
    );
    expect(webSearchQuery("arti kata bro")).toBe("arti kata bro");
  });

  it("menyusun dan menjawab hasil web tanpa mengarang", () => {
    const results = [
      {
        title: "IHSG hari ini",
        url: "https://example.com/ihsg",
        snippet: "IHSG berada di 7.000",
      },
    ];
    expect(buildWebContext(results)).toContain("[1] IHSG hari ini");
    const answer = localWebAnswer("harga IHSG sekarang", results);
    expect(answer).toContain("Web results");
    expect(answer).toContain("**IHSG hari ini**");
    expect(answer).not.toContain("https://example.com/ihsg");
    expect(localWebAnswer("kosong", [])).toContain("found no web results");
  });

  it("membatasi reasoning DeepSeek dan membaca content array OpenAI-compatible", async () => {
    const fetchMock = vi.fn(
      async () =>
        new Response(
          JSON.stringify({
            choices: [
              {
                message: {
                  content: [{ type: "text", text: '{"title":"RTGS"}' }],
                },
              },
            ],
          }),
          { status: 200 },
        ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const answer = await callProvider(
      {
        kind: "openai",
        name: "Sumo Router",
        model: "deepseek-v4.1-flash",
        url: "https://ai.brandkamu.id/v1",
      },
      "key",
      "buat diagram",
      [],
      { system: "system", user: "user", maxTokens: 3200, jsonResponse: true },
    );
    await callProvider(
      {
        kind: "openai",
        name: "DeepSeek",
        model: "deepseek-flash",
        url: "https://api.deepseek.com/v1",
      },
      "key",
      "buat diagram",
      [],
      { system: "system", user: "user", maxTokens: 3200, jsonResponse: true },
    );
    vi.unstubAllGlobals();

    expect(answer).toBe('{"title":"RTGS"}');
    const calls = fetchMock.mock.calls as unknown as Array<
      [string, RequestInit]
    >;
    const init = calls[0][1];
    const body = JSON.parse(String(init.body)) as Record<string, unknown>;
    expect(body.max_completion_tokens).toBe(5248);
    expect(body.max_tokens).toBeUndefined();
    expect(body.reasoning_effort).toBe("low");
    expect(body.thinking).toEqual({ type: "disabled" });
    expect(body.response_format).toBeUndefined();

    const nativeBody = JSON.parse(String(calls[1][1].body)) as Record<
      string,
      unknown
    >;
    expect(nativeBody.max_tokens).toBe(5248);
    expect(nativeBody.max_completion_tokens).toBeUndefined();
    expect(nativeBody.reasoning_effort).toBe("low");
    expect(nativeBody.thinking).toEqual({ type: "disabled" });
  });

  it("memakai JSON utuh dari reasoning_content sebagai fallback diagram", async () => {
    const fetchMock = vi.fn(
      async () =>
        new Response(
          JSON.stringify({
            choices: [
              {
                message: {
                  content: "",
                  reasoning_content:
                    '{"title":"RTGS","nodes":[{"id":"a","label":"Mulai"}]}',
                },
                finish_reason: "stop",
              },
            ],
          }),
          { status: 200 },
        ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const answer = await callProvider(
      {
        kind: "openai",
        name: "Sumo Router",
        model: "deepseek-v4.1-flashnight",
        url: "https://ai.brandkamu.id/v1",
      },
      "key",
      "buat diagram",
      [],
      { system: "system", user: "user", maxTokens: 3200, jsonResponse: true },
    );
    vi.unstubAllGlobals();

    expect(answer).toBe(
      '{"title":"RTGS","nodes":[{"id":"a","label":"Mulai"}]}',
    );
  });
  it("menolak JSON reasoning yang bukan diagram", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(
        async () =>
          new Response(
            JSON.stringify({
              choices: [
                {
                  message: {
                    content: "",
                    reasoning_content: '{"answer":"bukan diagram"}',
                  },
                },
              ],
            }),
            { status: 200 },
          ),
      ),
    );

    await expect(
      callProvider(
        {
          kind: "openai",
          name: "Sumo Router",
          model: "deepseek-v4.1-flashnight",
          url: "https://ai.brandkamu.id/v1",
        },
        "key",
        "buat diagram",
        [],
        { system: "system", user: "user", maxTokens: 3200, jsonResponse: true },
      ),
    ).rejects.toThrow("Provider returned no text");
    vi.unstubAllGlobals();
  });
});

describe("skema integrasi", () => {
  it("memetakan repo GitHub ke camelCase", () => {
    const parsed = githubRepoSchema.parse({
      full_name: "tauri-apps/tauri",
      description: "Build smaller",
      html_url: "https://github.com/tauri-apps/tauri",
      stars: 80000,
      language: "Rust",
      updated_at: "2026-11-12T00:00:00Z",
    });

    expect(parsed.fullName).toBe("tauri-apps/tauri");
    expect(parsed.htmlUrl).toBe("https://github.com/tauri-apps/tauri");
    expect(parsed.updatedAt).toBe("2026-11-12T00:00:00Z");
  });

  it("menolak hasil web tanpa url", () => {
    expect(() => webResultSchema.parse({ title: "x", snippet: "y" })).toThrow();
  });

  it("menerima media info dari SMTC", () => {
    const parsed = mediaInfoSchema.parse({
      title: "Love of My Life",
      artist: "Queen",
      album: "A Night At The Opera",
      source: "Spotify",
      playing: true,
      position: 12.5,
      duration: 213,
    });

    expect(parsed.playing).toBe(true);
    expect(parsed.duration).toBe(213);
  });
});

it("release notes markdown diubah menjadi bagian informatif", async () => {
  const { parseReleaseNotes } = await import("@/renderer/lib/release-notes");
  expect(
    parseReleaseNotes(
      `## Fixes\n- **Notch** no longer freezes\n- Notes copy works across lines\n\n## Enhancements\n1. ClickUp-style task detail\n[Release page](https://example.com)`,
    ),
  ).toEqual([
    {
      title: "Fixes",
      items: ["Notch no longer freezes", "Notes copy works across lines"],
    },
    {
      title: "Enhancements",
      items: ["ClickUp-style task detail", "Release page"],
    },
  ]);
  expect(
    parseReleaseNotes(
      "## Notes\n````\n```\ncode\n```\nhidden\n````\n- visible after fence",
    ),
  ).toEqual([{ title: "Notes", items: ["visible after fence"] }]);
});

it("calendar monthly recurrence memakai anchor seri setelah bulan pendek", async () => {
  const { recurrenceOnDay } = await import(
    "@/renderer/lib/calendar-recurrence"
  );
  const jan31 = Math.floor(new Date(2026, 0, 31, 12).getTime() / 1000);
  expect(recurrenceOnDay("monthly", jan31, "2026-02-28")).toBe(true);
  expect(recurrenceOnDay("monthly", jan31, "2026-03-31")).toBe(true);
  expect(recurrenceOnDay("monthly", jan31, "2026-03-28")).toBe(false);
});

describe("cache status AI", () => {
  const status = {
    signedIn: true,
    models: [{ id: "gemini-2.5-flash", name: "Gemini 2.5 Flash" }],
    current: "gemini-2.5-flash",
  };

  it("menyimpan model terakhir untuk tampilan awal picker", () => {
    window.localStorage.clear();
    writeCachedAiStatus("antigravity", status);

    expect(readCachedAiStatus("antigravity")).toEqual(status);
  });

  it("menghapus cache provider yang signed out dan mengabaikan cache kedaluwarsa", () => {
    window.localStorage.clear();
    writeCachedAiStatus("antigravity", status);
    writeCachedAiStatus("antigravity", { ...status, signedIn: false });
    expect(readCachedAiStatus("antigravity")).toBeUndefined();

    window.localStorage.setItem(
      "vestra.ai.statusCache",
      JSON.stringify({
        antigravity: { ...status, at: Date.now() - 25 * 60 * 60 * 1000 },
      }),
    );
    expect(readCachedAiStatus("antigravity")).toBeUndefined();
  });

  it("tidak rusak saat cache bukan objek", () => {
    window.localStorage.setItem("vestra.ai.statusCache", JSON.stringify("rusak"));
    expect(readCachedAiStatus("antigravity")).toBeUndefined();
    writeCachedAiStatus("antigravity", status);
    expect(readCachedAiStatus("antigravity")).toEqual(status);
    window.localStorage.clear();
  });
});

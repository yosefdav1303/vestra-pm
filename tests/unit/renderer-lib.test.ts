import { describe, expect, it } from "vitest";
import {
  buildContext,
  buildWebContext,
  isWorkspaceQuery,
  keywords,
  localAnswer,
  localWebAnswer,
  providerReady,
  wantsWebSearch,
} from "@/renderer/lib/assistant";
import {
  fileExtension,
  fileKind,
  formatCount,
  formatRelative,
  formatSize,
} from "@/renderer/lib/format";
import {
  githubRepoSchema,
  mediaInfoSchema,
  webResultSchema,
} from "@/renderer/lib/ipc/integrations";
import type { SearchHit } from "@/renderer/lib/ipc/schemas";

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
    expect(fileKind("catatan.md")).toBe("text");
    expect(fileKind("data.CSV")).toBe("sheet");
    expect(fileKind("foto.PNG")).toBe("image");
    expect(fileKind("dokumen", "application/pdf")).toBe("pdf");
    expect(fileKind("arsip.zip")).toBe("other");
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
    expect(wantsWebSearch("Search the internet for Rust documentation")).toBe(
      true,
    );
    expect(wantsWebSearch("What is the weather in Jakarta today?")).toBe(true);
    expect(wantsWebSearch("apa itu inflasi")).toBe(false);
    expect(isWorkspaceQuery("bandingkan dengan notes saya")).toBe(true);
    expect(isWorkspaceQuery("web search harga IHSG sekarang")).toBe(false);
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
    expect(answer).toContain("https://example.com/ihsg");
    expect(localWebAnswer("kosong", [])).toContain("found no web results");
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

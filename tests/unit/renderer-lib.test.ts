import { describe, expect, it } from "vitest";
import {
  buildContext,
  keywords,
  localAnswer,
  providerReady,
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
  needsTriage: false,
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

  it("memakai pemisah ribuan locale Indonesia", () => {
    expect(formatCount(1234567)).toBe("1.234.567");
  });

  it("menampilkan waktu relatif tanpa nilai negatif", () => {
    const now = Math.floor(Date.now() / 1000);
    expect(formatRelative(now + 60)).toBe("baru saja");
    expect(formatRelative(now - 120)).toBe("2 menit lalu");
    expect(formatRelative(now - 7200)).toBe("2 jam lalu");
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
    expect(empty).toContain("tidak menemukan sumber lokal");

    const grounded = localAnswer("arsitektur", [hit()]);
    expect(grounded).toContain("[note] Keputusan arsitektur");
    expect(grounded).toContain("tidak ada jawaban yang dikarang");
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

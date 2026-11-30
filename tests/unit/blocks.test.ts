import { describe, expect, it } from "vitest";
import {
  detectLanguage,
  detectShortcut,
  extractLinks,
  lineFor,
  parseBlocks,
  parseInline,
  parseLine,
  serializeBlocks,
  tableCells,
  tableRow,
} from "@/renderer/lib/blocks";

describe("parseLine", () => {
  it("mengenali heading levels", () => {
    expect(parseLine("# Judul")).toEqual({ type: "h1", text: "Judul" });
    expect(parseLine("## Sub")).toEqual({ type: "h2", text: "Sub" });
    expect(parseLine("### Kecil")).toEqual({ type: "h3", text: "Kecil" });
  });

  it("mengenali todo open dan done", () => {
    expect(parseLine("- [ ] belum")).toEqual({
      type: "todo",
      checked: false,
      text: "belum",
    });
    expect(parseLine("- [x] sudah")).toEqual({
      type: "todo",
      checked: true,
      text: "sudah",
    });
    expect(parseLine("- [X] sudah")).toEqual({
      type: "todo",
      checked: true,
      text: "sudah",
    });
  });

  it("mengenali bullet dan quote", () => {
    expect(parseLine("- item")).toEqual({ type: "bullet", text: "item" });
    expect(parseLine("> kutipan")).toEqual({ type: "quote", text: "kutipan" });
  });

  it("baris biasa menjadi text", () => {
    expect(parseLine("halo dunia")).toEqual({
      type: "text",
      text: "halo dunia",
    });
    expect(parseLine("")).toEqual({ type: "text", text: "" });
  });
});

describe("round trip", () => {
  it("serialize(parse(body)) lossless untuk dokumen campuran", () => {
    const body = [
      "# Sprint Planning",
      "",
      "Minggu ini fokus migrasi.",
      "## Goals",
      "- [x] Migrasi Open Bill",
      "- [ ] SIT noise reduction",
      "- riset printer",
      "> catatan penting",
    ].join("\n");
    expect(serializeBlocks(parseBlocks(body))).toBe(body);
  });

  it("body kosong menjadi nol blok", () => {
    expect(parseBlocks("")).toEqual([]);
  });
});

describe("lineFor", () => {
  it("menulis prefix sesuai tipe", () => {
    expect(lineFor({ type: "h1", text: "A" })).toBe("# A");
    expect(lineFor({ type: "todo", text: "B", checked: true })).toBe("- [x] B");
    expect(lineFor({ type: "todo", text: "B", checked: false })).toBe(
      "- [ ] B",
    );
    expect(lineFor({ type: "bullet", text: "C" })).toBe("- C");
    expect(lineFor({ type: "quote", text: "D" })).toBe("> D");
    expect(lineFor({ type: "text", text: "E" })).toBe("E");
  });
});

describe("detectShortcut", () => {
  it("mengonversi heading dari blok text", () => {
    expect(detectShortcut("text", "# Halo")).toEqual({
      type: "h1",
      text: "Halo",
    });
    expect(detectShortcut("text", "## Halo")).toEqual({
      type: "h2",
      text: "Halo",
    });
    expect(detectShortcut("text", "### Halo")).toEqual({
      type: "h3",
      text: "Halo",
    });
  });

  it("mengonversi todo lewat [] dan - [ ]", () => {
    expect(detectShortcut("bullet", "[ ] belum")).toEqual({
      type: "todo",
      checked: false,
      text: "belum",
    });
    expect(detectShortcut("text", "- [ ] belum")).toEqual({
      type: "todo",
      checked: false,
      text: "belum",
    });
  });

  it("mengonversi bullet dari text", () => {
    expect(detectShortcut("text", "- item")).toEqual({
      type: "bullet",
      text: "item",
    });
  });

  it("mengonversi '- ' langsung menjadi bullet kosong (mencegah dash ganda)", () => {
    // Regresi: sebelumnya '- ' baru dikonversi setelah karakter ketiga,
    // tapi parseLine sudah menganggapnya bullet — membuat dash tersimpan ganda.
    expect(detectShortcut("text", "- ")).toEqual({ type: "bullet", text: "" });
    expect(detectShortcut("text", "- item")).toEqual({
      type: "bullet",
      text: "item",
    });
  });

  it("state ketik bertahap stabil terhadap round trip", () => {
    // simulasi mengetik '- ' lalu 'x': tiap langkah serialize->parse harus konsisten
    const step1 = detectShortcut("text", "- ");
    if (!step1) throw new Error("shortcut tidak terdeteksi");
    const roundTrip = parseBlocks(serializeBlocks([step1]));
    expect(roundTrip[0]).toEqual(step1);
  });

  it("tidak mengonversi blok non-text non-bullet", () => {
    expect(detectShortcut("h1", "# lagi")).toBeNull();
  });

  it("tidak mengonversi text biasa", () => {
    expect(detectShortcut("text", "halo")).toBeNull();
  });
});

describe("divider", () => {
  it("parses --- as divider and round-trips", () => {
    expect(parseLine("---")).toEqual({ type: "divider", text: "" });
    expect(serializeBlocks([{ type: "divider", text: "" }])).toBe("---");
  });

  it("detectShortcut converts --- typed in a text block", () => {
    expect(detectShortcut("text", "---")).toEqual({
      type: "divider",
      text: "",
    });
  });
});

describe("parseInline", () => {
  it("parses bold, italic, code, and links", () => {
    const segments = parseInline("halo **tebal** *miring* `kode` [[Target]]");
    expect(segments).toEqual([
      { text: "halo " },
      { text: "tebal", bold: true },
      { text: " " },
      { text: "miring", italic: true },
      { text: " " },
      { text: "kode", code: true },
      { text: " " },
      { text: "Target", link: "Target" },
    ]);
  });

  it("passes plain text through unchanged", () => {
    expect(parseInline("biasa saja")).toEqual([{ text: "biasa saja" }]);
  });
});

describe("extractLinks", () => {
  it("extracts unique [[link]] targets", () => {
    expect(extractLinks("lihat [[A]] dan [[B]] lagi [[A]]")).toEqual([
      "A",
      "B",
    ]);
  });
});

describe("code blocks", () => {
  it("keeps indentation and markdown-looking text through a round trip", () => {
    const body = "``` SELECT *\n```   FROM notes\n``` # not a heading\n```";
    const blocks = parseBlocks(body);
    expect(blocks.map((block) => block.type)).toEqual([
      "code",
      "code",
      "code",
      "code",
    ]);
    expect(blocks[1].text).toBe("  FROM notes");
    expect(blocks[2].text).toBe("# not a heading");
    expect(serializeBlocks(blocks)).toBe(
      "``` SELECT *\n```   FROM notes\n``` # not a heading\n``` ",
    );
  });

  it("leaves ordinary text and fenced language markers alone", () => {
    expect(parseLine("```sql").type).toBe("text");
    expect(parseLine("plain ``` text").type).toBe("text");
  });

  it("tells a query from program code", () => {
    expect(detectLanguage("SELECT id FROM tasks WHERE done = 0")).toBe("SQL");
    expect(detectLanguage("const total = items.length;")).toBe("JavaScript");
    expect(detectLanguage("def run():\n    print('x')")).toBe("Python");
    expect(detectLanguage('{ "name": "vestra" }')).toBe("JSON");
    expect(detectLanguage("just some words")).toBe("Code");
  });
});

describe("tabel", () => {
  const body = "Intro\n| Nama | Kota |\n| --- | --- |\n| Ana | Solo |\nAkhir";

  it("membaca tabel Markdown tanpa menyimpan baris pemisah sebagai blok", () => {
    expect(parseBlocks(body)).toEqual([
      { type: "text", text: "Intro" },
      { type: "table", text: "| Nama | Kota |" },
      { type: "table", text: "| Ana | Solo |" },
      { type: "text", text: "Akhir" },
    ]);
  });

  it("menulis ulang isi yang sama persis", () => {
    expect(serializeBlocks(parseBlocks(body))).toBe(body);
  });

  it("merapikan tabel rapat dan menjaga garis tegak di dalam sel", () => {
    expect(parseBlocks("|a|b|\n|:--|--:|\n|1|2|")).toEqual([
      { type: "table", text: "| a | b |" },
      { type: "table", text: "| 1 | 2 |" },
    ]);
    const row = tableRow(["a|b", ""]);
    expect(row).toBe("| a\\|b |  |");
    expect(tableCells(row)).toEqual(["a|b", ""]);
  });

  it("baris data berisi tanda hubung tidak dianggap pemisah", () => {
    const dashes = "| A | B |\n| --- | --- |\n| - | - |\n| --- | --- |";
    expect(parseBlocks(dashes)).toHaveLength(3);
    expect(serializeBlocks(parseBlocks(dashes))).toBe(dashes);
  });

  it("tidak mengubah teks biasa yang memuat garis tegak", () => {
    expect(parseLine("a | b")).toEqual({ type: "text", text: "a | b" });
    expect(parseLine("|")).toEqual({ type: "text", text: "|" });
  });
});

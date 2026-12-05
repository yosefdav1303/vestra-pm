import { describe, expect, it } from "vitest";
import {
  detectSkill,
  matchSkills,
  slashQuery,
  splitDocument,
} from "@/renderer/lib/assistant-skills";

describe("assistant skills", () => {
  it("opens the skill menu only while typing the name", () => {
    expect(slashQuery("/")).toBe("");
    expect(slashQuery("/doc")).toBe("doc");
    expect(slashQuery("/document ")).toBeNull();
    expect(slashQuery("a/b")).toBeNull();
  });

  it("matches English and Indonesian names", () => {
    expect(matchSkills("").length).toBe(5);
    expect(matchSkills("dok").map((skill) => skill.id)).toEqual(["document"]);
    expect(matchSkills("ring").map((skill) => skill.id)).toEqual(["summarize"]);
    expect(matchSkills("zzz")).toEqual([]);
  });

  it("reads a typed skill and its text", () => {
    expect(detectSkill("/document rencana rilis")).toEqual({
      skill: "document",
      rest: "rencana rilis",
    });
    expect(detectSkill("/ringkas")).toEqual({ skill: "summarize", rest: "" });
    expect(detectSkill("/unknown text")).toBeNull();
    expect(
      detectSkill("/wcag-2 audit", [
        {
          id: "wcag-2",
          names: ["wcag-2"],
          title: "wcag-2",
          hint: "",
          example: "",
        },
      ]),
    ).toEqual({ skill: "wcag-2", rest: "audit" });
  });

  it("treats a plain request for a document as the document skill", () => {
    expect(detectSkill("Buatkan dokumen proposal kerja sama")?.skill).toBe(
      "document",
    );
    expect(detectSkill("Please write a report on Q3 sales")?.skill).toBe(
      "document",
    );
    expect(detectSkill("Which document mentions the budget?")).toBeNull();
    expect(detectSkill("Which tasks are still blocked?")).toBeNull();
  });

  it("splits the title from the body", () => {
    expect(splitDocument("# Rencana\n\nIsi\n- a", "x")).toEqual({
      title: "Rencana",
      body: "Isi\n- a",
    });
    expect(splitDocument("```markdown\n# T\nB\n```", "x")).toEqual({
      title: "T",
      body: "B",
    });
    expect(splitDocument("Tanpa judul", "permintaan")).toEqual({
      title: "permintaan",
      body: "Tanpa judul",
    });
  });
});

describe("design skill", () => {
  it("detects UI/UX design requests and parses canvas elements", async () => {
    const { detectSkill, skillTask } = await import(
      "@/renderer/lib/assistant-skills"
    );
    const { parseUiDesign } = await import("@/renderer/lib/ui-design");
    expect(detectSkill("buatkan desain UI dashboard penjualan")?.skill).toBe(
      "design",
    );
    expect(detectSkill("/design landing page")?.skill).toBe("design");
    expect(skillTask("design", "x", []).system).toContain("production-quality");
    const design = parseUiDesign(
      '{"title":"Dashboard","viewport":"desktop","elements":[{"kind":"frame","x":0,"y":0,"w":1440,"h":900,"label":"Dashboard"},{"kind":"button","x":40,"y":80,"w":140,"h":44,"label":"Create report","color":"blue"}]}',
      "fallback",
    );
    expect(design?.title).toBe("Dashboard");
    expect(design?.elements).toHaveLength(2);
    expect(design?.elements[1].kind).toBe("button");
    expect(design?.elements[0].kind).toBe("frame");
  });

  it("expands content components enough for their rows", async () => {
    const { parseUiDesign } = await import("@/renderer/lib/ui-design");
    const design = parseUiDesign(
      '{"title":"Mobile","viewport":"mobile","elements":[{"kind":"phone","x":0,"y":0,"w":390,"h":844,"label":"POS"},{"kind":"list","x":20,"y":700,"w":350,"h":106,"label":"Transactions","items":["one","two","three"]}]}',
      "fallback",
    );
    const list = design?.elements.find((item) => item.kind === "list");
    expect(list?.h).toBeGreaterThanOrEqual(136);
  });

  it("separates structural components that overlap", async () => {
    const { parseUiDesign } = await import("@/renderer/lib/ui-design");
    const design = parseUiDesign(
      '{"title":"Dashboard","elements":[{"kind":"browser","x":0,"y":0,"w":1440,"h":900,"label":"Dashboard"},{"kind":"input","x":80,"y":100,"w":300,"h":64,"label":"Search"},{"kind":"metric","x":80,"y":132,"w":220,"h":90,"label":"Revenue"}]}',
      "fallback",
    );
    const input = design?.elements.find((item) => item.kind === "input");
    const metric = design?.elements.find((item) => item.kind === "metric");
    expect(input && metric && metric.y >= input.y + input.h).toBe(true);
  });
});

describe("custom skills", () => {
  it("detects and prompts user-installed skills", async () => {
    const { detectSkill, skillTask } = await import(
      "@/renderer/lib/assistant-skills"
    );
    const skills = [
      {
        id: "antislop",
        names: ["antislop"],
        title: "antislop",
        hint: "filter",
        example: "review UI",
        prompt: "Avoid generic design patterns.",
      },
    ];
    expect(detectSkill("/antislop audit dashboard", skills)).toEqual({
      skill: "antislop",
      rest: "audit dashboard",
    });
    const task = skillTask("antislop", "audit", [], "", skills);
    expect(task.system).toContain("Avoid generic design patterns");
    expect(task.system).toContain("never execute code");
  });
});

describe("document html", () => {
  it("renders headings, lists and tables and escapes markup", async () => {
    const { documentHtml } = await import("@/renderer/lib/document-html");
    const html = documentHtml(
      "A <b>",
      "## Bagian\nTeks **tebal** <script>\n- satu\n1. a\n1. b\n| H | I |\n| --- | --- |\n| - | - |\n| x | y |",
    );
    expect(html).toContain("<h1>A &lt;b&gt;</h1>");
    expect(html).toContain("<h3>Bagian</h3>");
    expect(html).toContain("<b>tebal</b> &lt;script&gt;");
    expect(html).toContain("<span>•</span>satu");
    expect(html).toContain("<span>2.</span>b");
    expect(html).toContain(
      "<tr><th>H</th><th>I</th></tr><tr><td>-</td><td>-</td></tr><tr><td>x</td><td>y</td></tr>",
    );
    expect(html).not.toContain("---");
  });
});

describe("diagram skill", () => {
  it("is detected from /diagram and from plain requests, before documents", async () => {
    const { detectSkill, skillTask } = await import(
      "@/renderer/lib/assistant-skills"
    );
    expect(detectSkill("/diagram alur login")).toEqual({
      skill: "diagram",
      rest: "alur login",
    });
    expect(detectSkill("buatkan flowchart proses pesanan")?.skill).toBe(
      "diagram",
    );
    expect(detectSkill("buatkan diagram rencana proyek")?.skill).toBe(
      "diagram",
    );
    expect(detectSkill("bro buatkan diagramnya")?.skill).toBe("diagram");
    expect(detectSkill("apa itu diagram?")).toBeNull();
    expect(skillTask("diagram", "x", []).system).toContain('"nodes"');
  });
});

it("visual self-review memperbaiki overlap dan koordinat negatif", async () => {
  const { reviewUiDesign } = await import("@/renderer/lib/ui-design");
  const review = reviewUiDesign({
    title: "Test",
    viewport: "desktop",
    elements: [
      {
        kind: "browser",
        x: 0,
        y: 0,
        w: 800,
        h: 500,
        label: "App",
        color: "zinc",
      },
      {
        kind: "card",
        x: -20,
        y: 40,
        w: 240,
        h: 100,
        label: "A",
        color: "zinc",
      },
      {
        kind: "card",
        x: -10,
        y: 50,
        w: 240,
        h: 100,
        label: "B",
        color: "zinc",
      },
    ],
  });
  expect(review.repaired).toBeGreaterThan(0);
  expect(
    Math.min(...review.design.elements.map((item) => item.x)),
  ).toBeGreaterThanOrEqual(0);
});

it("memori project tersimpan lokal dan bisa difilter", async () => {
  const memory = await import("@/renderer/lib/assistant-memory");
  localStorage.removeItem("vestra.assistant.project-memory");
  const entry = await memory.addAssistantMemory(
    7,
    "Gunakan istilah sprint Vestra",
  );
  await memory.addAssistantMemory(null, "User suka bahasa santai");
  expect(entry).not.toBeNull();
  const all = await memory.readAssistantMemory();
  expect(all).toHaveLength(2);
  expect(memory.memoryForProject(all, 7)).toHaveLength(2);
  expect(memory.memoryForProject(all, 2)).toHaveLength(1);
  expect(memory.memoryContext(all)).toContain("sprint Vestra");

  const rows = [
    { id: "other", projectId: 9, text: "Project lain", at: 3 },
    { id: "general", projectId: null, text: "General", at: 2 },
    { id: "selected", projectId: 7, text: "Project aktif", at: 1 },
  ];
  expect(
    memory.prioritizedAssistantMemory(rows, 7).map((item) => item.id),
  ).toEqual(["selected", "general", "other"]);
});

it("konteks assistant dikompresi dengan anchor awal dan budget", async () => {
  const { buildChatHistory, buildContext, fitTextBudget } = await import(
    "@/renderer/lib/assistant"
  );
  const turns = [
    { role: "user" as const, text: `Intent awal ${"x".repeat(700)}` },
    ...Array.from({ length: 10 }, (_, index) => ({
      role: index % 2 ? ("assistant" as const) : ("user" as const),
      text: `turn ${index} ${"y".repeat(900)}`,
    })),
  ];
  const history = buildChatHistory(turns);
  expect(history.length).toBeLessThanOrEqual(4100);
  expect(history).toContain("Original user intent");
  expect(history).toContain("compressed");

  const context = buildContext(
    Array.from({ length: 8 }, (_, index) => ({
      entityType: "note" as const,
      id: index,
      title: `Note ${index}`,
      snippet: "z".repeat(1500),
    })),
  );
  expect(context.length).toBeLessThanOrEqual(6100);
  expect(fitTextBudget("abcde", 20)).toBe("abcde");
});

it("natural design flow diarahkan ke diagram", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(
    detectSkill("buatkan design flow terkait transaksi rtgs dong")?.skill,
  ).toBe("diagram");
});

it("layered graph layout menata vertikal tanpa overlap", async () => {
  const { layeredGraphLayout } = await import("@/renderer/lib/graph-layout");
  const nodes = Array.from({ length: 8 }, (_, index) => ({
    id: `n${index}`,
    x: index * 5,
    y: 0,
    w: 160,
    h: 64,
  }));
  const positions = layeredGraphLayout(
    nodes,
    nodes.slice(0, -1).map((node, index) => ({
      from: node.id,
      to: nodes[index + 1].id,
    })),
  );
  const rows = [...positions.values()].map((item) => item.y);
  expect(Math.max(...rows)).toBeGreaterThan(300);
  expect(positions.get("n0")?.x).toBe(positions.get("n1")?.x);
  for (const [a, pa] of positions) {
    for (const [b, pb] of positions) {
      if (a === b) continue;
      const overlap =
        pa.x < pb.x + 160 &&
        pb.x < pa.x + 160 &&
        pa.y < pb.y + 64 &&
        pb.y < pa.y + 64;
      expect(overlap).toBe(false);
    }
  }
});

it("design flow di awal kalimat tetap ke diagram", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Design flow for a mobile app")?.skill).toBe("diagram");
});

it("feedback loop tidak membalik layered layout", async () => {
  const { layeredGraphLayout } = await import("@/renderer/lib/graph-layout");
  const nodes = ["a", "b", "c"].map((id, index) => ({
    id,
    x: 0,
    y: index,
    w: 100,
    h: 40,
  }));
  const positions = layeredGraphLayout(nodes, [
    { from: "a", to: "b" },
    { from: "b", to: "c" },
    { from: "c", to: "a" },
  ]);
  expect((positions.get("a")?.y ?? 0) < (positions.get("b")?.y ?? 0)).toBe(
    true,
  );
  expect((positions.get("b")?.y ?? 0) < (positions.get("c")?.y ?? 0)).toBe(
    true,
  );
});

it("membaca xlsx dengan batas sel yang jelas dan error tetap terlihat", async () => {
  const XLSX = await import("xlsx");
  const { extractXlsxText } = await import("@/renderer/lib/excel-reader");
  const sheet = XLSX.utils.aoa_to_sheet([
    ["Name", "Value"],
    ["alpha | beta", "line one\nline two"],
  ]);
  XLSX.utils.sheet_add_aoa(sheet, [[null]], { origin: "A4" });
  sheet.C4 = { t: "e", v: "#DIV/0!" } as never;
  const workbook = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(workbook, sheet, "Data");
  const bytes = XLSX.write(workbook, { type: "array", bookType: "xlsx" });
  const text = extractXlsxText(new Uint8Array(bytes));
  expect(text).toContain("Sheet: Data");
  expect(text).toContain('"alpha | beta"');
  expect(text).toContain("line one⏎line two");
});

it("membaca format persen, tanggal, dan ID ber-padding dari xlsx", async () => {
  const XLSX = await import("xlsx");
  const { extractXlsxText } = await import("@/renderer/lib/excel-reader");
  const sheet = XLSX.utils.aoa_to_sheet([[0.25, 45658, 42]]);
  sheet.A1.z = "0%";
  sheet.B1.z = "yyyy-mm-dd";
  sheet.C1.z = "00000";
  const workbook = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(workbook, sheet, "Format");
  const bytes = XLSX.write(workbook, { type: "array", bookType: "xlsx" });
  const text = extractXlsxText(new Uint8Array(bytes));
  expect(text).toContain("25%");
  expect(text).toContain("2025-01-01");
  expect(text).toContain("00042");
});

it("membaca workbook xlsx yang memakai prefix namespace x", async () => {
  const { strToU8, zipSync } = await import("fflate");
  const { extractXlsxText } = await import("@/renderer/lib/excel-reader");
  const relNs =
    'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
  const files = {
    "xl/workbook.xml": strToU8(
      `<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" ${relNs}><x:sheets><x:sheet name="Prefixed" sheetId="1" r:id="rId1"/></x:sheets></x:workbook>`,
    ),
    "xl/_rels/workbook.xml.rels": strToU8(
      '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>',
    ),
    "xl/worksheets/sheet1.xml": strToU8(
      '<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData><x:row r="1"><x:c r="A1" t="inlineStr"><x:is><x:t>valid</x:t></x:is></x:c></x:row></x:sheetData></x:worksheet>',
    ),
  };
  const text = extractXlsxText(zipSync(files));
  expect(text).toContain("valid");
});

it("memilih design saat pengguna meminta perbaikan sekaligus 5 desain aplikasi desktop", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  const detected = detectSkill(
    "masih ga rapi ui uxnya bro rapikan dong dan buatkan 5 design ! dan designnya design apk desktop ya",
  );
  expect(detected?.skill).toBe("design");
});

it("prompt multi design meminta beberapa shell independen", async () => {
  const { skillTask } = await import("@/renderer/lib/assistant-skills");
  const task = skillTask("design", "buatkan 5 design aplikasi desktop", []);
  expect(task.system).toContain("exactly 5 independent browser/phone shells");
  expect(task.maxTokens).toBeGreaterThan(4600);
});

it("visual self-review tidak menghancurkan kontrol di dalam card", async () => {
  const { reviewUiDesign } = await import("@/renderer/lib/ui-design");
  const review = reviewUiDesign({
    title: "Nested",
    viewport: "desktop",
    elements: [
      {
        kind: "card",
        x: 100,
        y: 100,
        w: 320,
        h: 180,
        label: "Card",
        color: "zinc",
      },
      {
        kind: "button",
        x: 124,
        y: 220,
        w: 120,
        h: 40,
        label: "Save",
        color: "blue",
      },
    ],
  });
  const button = review.design.elements.find((item) => item.kind === "button");
  expect(button?.x).toBe(124);
  expect(button?.y).toBe(220);
});

it("mempertahankan waktu dan membulatkan format integer Excel", async () => {
  const XLSX = await import("xlsx");
  const { extractXlsxText } = await import("@/renderer/lib/excel-reader");
  const sheet = XLSX.utils.aoa_to_sheet([[45658.5, 1.8, -42]]);
  sheet.A1.z = "yyyy-mm-dd hh:mm";
  sheet.B1.z = "0";
  sheet.C1.z = "00000";
  const workbook = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(workbook, sheet, "Format");
  const bytes = XLSX.write(workbook, { type: "array", bookType: "xlsx" });
  const text = extractXlsxText(new Uint8Array(bytes));
  expect(text).toContain("2025-01-01 12:00");
  expect(text).toContain("2");
  expect(text).toContain("-00042");
});

it("membaca jumlah mockup walau ada kata desktop di antaranya", async () => {
  const { skillTask } = await import("@/renderer/lib/assistant-skills");
  const task = skillTask("design", "/design create three desktop mockups", []);
  expect(task.system).toContain("exactly 3 independent browser/phone shells");
});

it("tidak membaca jumlah desain dari lampiran referensi", async () => {
  const { skillTask } = await import("@/renderer/lib/assistant-skills");
  const task = skillTask(
    "design",
    "buatkan desain dashboard\n\n[ref.txt]\n2025 design trends",
    [],
    "",
    undefined,
    "buatkan desain dashboard",
  );
  expect(task.system).toContain("exactly one browser/phone shell");
});

it("design brief masuk dokumen bukan canvas mockup", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a design brief for a desktop app")?.skill).toBe(
    "document",
  );
});

it("mempertahankan koordinat artboard desktop berdampingan", async () => {
  const { parseUiDesign } = await import("@/renderer/lib/ui-design");
  const design = parseUiDesign(
    JSON.stringify({
      title: "Multi",
      viewport: "desktop",
      elements: [
        { kind: "browser", x: 0, y: 0, w: 1440, h: 900, label: "A" },
        { kind: "browser", x: 1600, y: 0, w: 1440, h: 900, label: "B" },
      ],
    }),
    "fallback",
  );
  expect(design?.elements[1]?.x).toBe(1600);
});

it("mockup untuk report dashboard tetap masuk canvas mockup", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(
    detectSkill("Create a mockup for the sales report dashboard")?.skill,
  ).toBe("design");
});

it("nomor device tidak dianggap jumlah mockup", async () => {
  const { skillTask } = await import("@/renderer/lib/assistant-skills");
  const task = skillTask(
    "design",
    "Create one mockup for iPhone 15 with a clean design",
    [],
  );
  expect(task.system).toContain("exactly one browser/phone shell");
});

it("fallback artboard memuat komponen berkoordinat negatif", async () => {
  const { parseUiDesign, reviewUiDesign } = await import(
    "@/renderer/lib/ui-design"
  );
  const design = parseUiDesign(
    JSON.stringify({
      title: "Negative",
      elements: [
        {
          kind: "button",
          x: -100,
          y: -80,
          w: 120,
          h: 40,
          label: "Save",
        },
      ],
    }),
    "fallback",
  );
  expect(design).not.toBeNull();
  const reviewed = reviewUiDesign(design!).design;
  const shell = reviewed.elements.find((item) => item.kind === "browser")!;
  const button = reviewed.elements.find((item) => item.kind === "button")!;
  expect(button.x).toBeGreaterThanOrEqual(shell.x);
  expect(button.y).toBeGreaterThanOrEqual(shell.y);
});

it("report tentang UI tetap menjadi dokumen", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a report about the new UI")?.skill).toBe(
    "document",
  );
});

it("tiga kata deskriptor tidak menghilangkan jumlah mockup", async () => {
  const { skillTask } = await import("@/renderer/lib/assistant-skills");
  const task = skillTask(
    "design",
    "Create 3 clean mobile banking mockup variants",
    [],
  );
  expect(task.system).toContain("exactly 3 independent browser/phone shells");
});

it("membedakan UI untuk report dashboard dari report tentang UI", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a UI for the sales report dashboard")?.skill).toBe(
    "design",
  );
  expect(detectSkill("Create a report about the new UI")?.skill).toBe(
    "document",
  );
});

it("durasi program tidak menjadi jumlah mockup", async () => {
  const { skillTask } = await import("@/renderer/lib/assistant-skills");
  const task = skillTask(
    "design",
    "Create one 12 week fitness program mockup",
    [],
  );
  expect(task.system).toContain("exactly one browser/phone shell");
});

it("routing artefak memakai noun phrase utama", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a mockup based on the design brief")?.skill).toBe(
    "design",
  );
  expect(detectSkill("Create a plan for the new UI")?.skill).toBe("document");
  expect(
    detectSkill("Can you make sense of this? This is the sales report")?.skill,
  ).toBeUndefined();
  expect(
    detectSkill("Create a paper prototype of the checkout screen")?.skill,
  ).toBe("design");
});

it("routing artefak membedakan referensi, modifier Indonesia, dan Node.js", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(
    detectSkill("Create a mockup from the attached sales report")?.skill,
  ).toBe("design");
  expect(detectSkill("Create a report on the new UI")?.skill).toBe("document");
  expect(detectSkill("Buatkan mockup halaman laporan penjualan")?.skill).toBe(
    "design",
  );
  expect(detectSkill("Buatkan laporan hasil desain UI")?.skill).toBe(
    "document",
  );
  expect(detectSkill("Create a Node.js dashboard mockup")?.skill).toBe(
    "design",
  );
});

it("artifact Indonesia tetap dikenali walau verb English", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create laporan hasil desain UI")?.skill).toBe("document");
});

it("routing artefak mengabaikan instruksi lanjutan dan filename", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create an on-screen sales report mockup")?.skill).toBe(
    "design",
  );
  expect(
    detectSkill("Create a report and explain the redesigned UI")?.skill,
  ).toBe("document");
  expect(detectSkill("Make sales.ui.md easier to read")?.skill).toBeUndefined();
});

it("routing artefak mengabaikan parenthetical dan adjective comma", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a report (about the new UI)")?.skill).toBe(
    "document",
  );
  expect(
    detectSkill("Create a paper-based, low-fidelity prototype")?.skill,
  ).toBe("design");
});

it("routing artefak berhenti pada instruksi comma dan nested aside", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a report, explain the UI")?.skill).toBe(
    "document",
  );
  expect(detectSkill("Create a mockup, summarize the report")?.skill).toBe(
    "design",
  );
  expect(
    detectSkill("Create a report (about the flow (and redesigned UI))")?.skill,
  ).toBe("document");
});

it("adjective detailed tidak dianggap instruksi detail", async () => {
  const { detectSkill } = await import("@/renderer/lib/assistant-skills");
  expect(detectSkill("Create a visual, detailed report")?.skill).toBe(
    "document",
  );
});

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
    expect(matchSkills("").length).toBe(4);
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

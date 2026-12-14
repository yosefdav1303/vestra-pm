import { describe, expect, it } from "vitest";
import {
  importMarkdown,
  normalizeOrdered,
  numberAt,
  parseBlocks,
  parseInline,
  serializeBlocks,
} from "@/renderer/lib/blocks";

describe("notion-style blocks", () => {
  it("round-trips numbered, nested and callout blocks", () => {
    const body = [
      "1. one",
      "  - nested",
      "  - [x] done",
      "1. two",
      "> 💡 tip",
    ].join("\n");
    const blocks = parseBlocks(body);
    expect(blocks.map((block) => block.type)).toEqual([
      "numbered",
      "bullet",
      "todo",
      "numbered",
      "callout",
    ]);
    expect(blocks[1].indent).toBe(1);
    expect(serializeBlocks(blocks)).toBe(body);
    expect(numberAt(blocks, 0)).toBe(1);
    expect(numberAt(blocks, 3)).toBe(2);
  });

  it("parses strike, markdown links and bare urls", () => {
    expect(
      parseInline("~~old~~ [site](https://a.b/c) see https://x.y/z."),
    ).toEqual([
      { text: "old", strike: true },
      { text: " " },
      { text: "site", href: "https://a.b/c" },
      { text: " see " },
      { text: "https://x.y/z", href: "https://x.y/z" },
      { text: "." },
    ]);
  });

  it("imports a Notion markdown export", () => {
    const page = importMarkdown(
      [
        "# Meeting notes",
        "",
        "Intro",
        "",
        "- a",
        "    - b",
        "1. first",
        "2. second",
        "```sql",
        "select 1",
        "",
        "# not a heading",
        "```",
        "<aside>",
        "💡 remember",
        "</aside>",
        "#### deep",
      ].join("\n"),
      "file",
    );
    expect(page.title).toBe("Meeting notes");
    expect(page.body.split("\n")).toEqual([
      "Intro",
      "- a",
      "  - b",
      "1. first",
      "1. second",
      "``` select 1",
      "``` ",
      "``` # not a heading",
      "> 💡 remember",
      "### deep",
    ]);
    expect(importMarkdown("plain", "file").title).toBe("file");
  });

  it("removes Vestra archive metadata only in the export header", () => {
    const marker = "<!-- vestra-note 0123456789ABCDEF0123456789ABCDEF:42 -->";
    const source = ["# Meeting", marker, "", "Decision", marker].join("\r\n");
    expect(importMarkdown(source, "file")).toEqual({
      title: "Meeting",
      body: `Decision\n${marker}`,
    });
    expect(importMarkdown(marker, "file").body).toBe(marker);
  });

  it("keeps other leading numbers as text", () => {
    expect(parseBlocks("2026. Review")[0]).toEqual({
      type: "text",
      text: "2026. Review",
    });
  });

  it("keeps balanced parentheses in links", () => {
    expect(parseInline("(https://a.b/x_(y)) [w](https://a.b/x_(y))")).toEqual([
      { text: "(" },
      { text: "https://a.b/x_(y)", href: "https://a.b/x_(y)" },
      { text: ") " },
      { text: "w", href: "https://a.b/x_(y)" },
    ]);
  });

  it("keeps exact URLs in angle-bracket link destinations", () => {
    expect(parseInline("[source](<https://a.b/x_(y)>)")).toEqual([
      { text: "source", href: "https://a.b/x_(y)" },
    ]);
    expect(parseInline("[source](<https://a.b/x](y)>)")).toEqual([
      { text: "source", href: "https://a.b/x](y)" },
    ]);
  });

  it("imports 2-space nesting and nested fences", () => {
    const page = importMarkdown(
      [
        "- a",
        "  - b",
        "    - c",
        "- d",
        "````md",
        "```",
        "x",
        "```",
        "````",
      ].join("\n"),
      "f",
    );
    expect(page.body.split("\n")).toEqual([
      "- a",
      "  - b",
      "    - c",
      "- d",
      "``` ```",
      "``` x",
      "``` ```",
    ]);
  });

  it("normalizes pasted ordered lists only", () => {
    expect(normalizeOrdered(["1. a", "2. b", "3) c", "2026. Review"])).toEqual([
      "1. a",
      "1. b",
      "1. c",
      "2026. Review",
    ]);
  });

  it("drops sentence punctuation from bare links", () => {
    expect(parseInline("(See https://example.com/docs.)")[1]).toEqual({
      text: "https://example.com/docs",
      href: "https://example.com/docs",
    });
  });

  it("keeps nesting after an indented continuation", () => {
    const page = importMarkdown(["- a", "    more", "    - b"].join("\n"), "f");
    expect(page.body.split("\n")).toEqual(["- a", "    more", "  - b"]);
  });

  it("keeps a Notion table as a table", () => {
    const page = importMarkdown(
      ["# T", "", "| A | B |", "| --- | --- |", "| 1 | 2 |"].join("\n"),
      "f",
    );
    expect(parseBlocks(page.body)).toEqual([
      { type: "table", text: "| A | B |" },
      { type: "table", text: "| 1 | 2 |" },
    ]);
  });
});

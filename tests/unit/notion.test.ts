import { describe, expect, it } from "vitest";
import {
  importMarkdown,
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
});

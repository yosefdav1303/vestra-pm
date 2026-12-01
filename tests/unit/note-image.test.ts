import { describe, expect, it } from "vitest";
import {
  imageLine,
  imageRef,
  parseBlocks,
  serializeBlocks,
} from "@/renderer/lib/blocks";

describe("note image blocks", () => {
  it("round-trips an image line without changing the note body", () => {
    const body = `Before\n${imageLine("shot [1].png", 12)}\nAfter`;
    const blocks = parseBlocks(body);
    expect(blocks.map((block) => block.type)).toEqual([
      "text",
      "image",
      "text",
    ]);
    expect(imageRef(blocks[1].text)).toEqual({
      name: "shot  1 .png",
      fileId: 12,
    });
    expect(serializeBlocks(blocks)).toBe(body);
  });

  it("leaves ordinary Markdown images and links as text", () => {
    expect(parseBlocks("![a](https://x.test/a.png)")[0].type).toBe("text");
  });
});

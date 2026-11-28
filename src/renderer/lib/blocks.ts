export type BlockType =
  | "text"
  | "h1"
  | "h2"
  | "h3"
  | "todo"
  | "bullet"
  | "quote";

export interface Block {
  type: BlockType;
  text: string;
  checked?: boolean;
}

const PREFIX: Record<Exclude<BlockType, "text">, string> = {
  h1: "# ",
  h2: "## ",
  h3: "### ",
  todo: "- [ ] ",
  bullet: "- ",
  quote: "> ",
};

export function lineFor(block: Block): string {
  if (block.type === "text") return block.text;
  if (block.type === "todo") {
    return `- [${block.checked ? "x" : " "}] ${block.text}`;
  }
  return `${PREFIX[block.type]}${block.text}`;
}

export function serializeBlocks(blocks: Block[]): string {
  return blocks.map(lineFor).join("\n");
}

export function parseLine(rawLine: string): Block {
  const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
  if (line.startsWith("### ")) return { type: "h3", text: line.slice(4) };
  if (line.startsWith("## ")) return { type: "h2", text: line.slice(3) };
  if (line.startsWith("# ")) return { type: "h1", text: line.slice(2) };
  const todo = /^\s*- \[( |x|X)\] (.*)$/.exec(line);
  if (todo) {
    return {
      type: "todo",
      checked: todo[1].toLowerCase() === "x",
      text: todo[2],
    };
  }
  if (line.startsWith("- ")) return { type: "bullet", text: line.slice(2) };
  if (line.startsWith("> ")) return { type: "quote", text: line.slice(2) };
  return { type: "text", text: line };
}

export function parseBlocks(body: string): Block[] {
  if (!body) return [];
  return body.split("\n").map(parseLine);
}

/**
 * Shortcut ala Notion: saat pengguna mengetik prefix di awal blok teks,
 * blok dikonversi ke tipe itu dan prefix-nya hilang dari isi.
 * Mengembalikan null bila tidak ada shortcut yang cocok.
 */
export function detectShortcut(
  currentType: BlockType,
  text: string,
): Block | null {
  if (currentType !== "text" && currentType !== "bullet") return null;
  if (currentType === "text") {
    if (text.startsWith("### ")) return { type: "h3", text: text.slice(4) };
    if (text.startsWith("## ")) return { type: "h2", text: text.slice(3) };
    if (text.startsWith("# ")) return { type: "h1", text: text.slice(2) };
    if (text.startsWith("> ")) return { type: "quote", text: text.slice(2) };
  }
  const todoOpen = /^\[\s?\] (.*)$/.exec(text) ?? /^- \[ \] (.*)$/.exec(text);
  if (todoOpen) return { type: "todo", checked: false, text: todoOpen[1] };
  const todoDone = /^\[x\] (.*)$/i.exec(text) ?? /^- \[x\] (.*)$/i.exec(text);
  if (todoDone) return { type: "todo", checked: true, text: todoDone[1] };
  if (currentType === "text" && text.startsWith("- ")) {
    return { type: "bullet", text: text.slice(2) };
  }
  return null;
}

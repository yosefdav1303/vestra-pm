export type BlockType =
  | "text"
  | "h1"
  | "h2"
  | "h3"
  | "todo"
  | "bullet"
  | "quote"
  | "divider";

export interface Block {
  type: BlockType;
  text: string;
  checked?: boolean;
}

const PREFIX: Record<Exclude<BlockType, "text" | "divider">, string> = {
  h1: "# ",
  h2: "## ",
  h3: "### ",
  todo: "- [ ] ",
  bullet: "- ",
  quote: "> ",
};

export function lineFor(block: Block): string {
  if (block.type === "text") return block.text;
  if (block.type === "divider") return "---";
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
  if (/^-{3,}\s*$/.test(line)) return { type: "divider", text: "" };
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
  if (currentType === "text" && /^-{3,}$/.test(text.trim())) {
    return { type: "divider", text: "" };
  }
  if (currentType !== "text" && currentType !== "bullet") return null;
  if (currentType === "text") {
    if (text.startsWith("### ")) return { type: "h3", text: text.slice(4) };
    if (text.startsWith("## ")) return { type: "h2", text: text.slice(3) };
    if (text.startsWith("# ")) return { type: "h1", text: text.slice(2) };
    if (text.startsWith("> ")) return { type: "quote", text: text.slice(2) };
  }
  // Toleran indentasi seperti parseLine — tempelkan todo menjorok tetap
  // dikenali sebagai checkbox, bukan teks polos.
  const todoOpen =
    /^\s*\[\s?\] (.*)$/.exec(text) ?? /^\s*- \[ \] (.*)$/.exec(text);
  if (todoOpen) return { type: "todo", checked: false, text: todoOpen[1] };
  const todoDone =
    /^\s*\[x\] (.*)$/i.exec(text) ?? /^\s*- \[x\] (.*)$/i.exec(text);
  if (todoDone) return { type: "todo", checked: true, text: todoDone[1] };
  if (currentType === "text" && text.startsWith("- ")) {
    return { type: "bullet", text: text.slice(2) };
  }
  return null;
}

/**
 * Segmen inline untuk rendering kaya ala Notion: **bold**, *italic*,
 * `code`, dan [[link halaman]]. Blok tetap disimpan sebagai teks mentah —
 * segmentasi hanya dipakai saat menampilkan (bukan saat mengedit).
 */
export interface InlineSegment {
  text: string;
  bold?: boolean;
  italic?: boolean;
  code?: boolean;
  link?: string;
}

const INLINE_PATTERN = /(\[\[[^\]]+\]\]|\*\*[^*]+\*\*|\*[^*\n]+\*|`[^`]+`)/g;

export function parseInline(text: string): InlineSegment[] {
  const segments: InlineSegment[] = [];
  let last = 0;
  for (const match of text.matchAll(INLINE_PATTERN)) {
    const index = match.index ?? 0;
    if (index > last) segments.push({ text: text.slice(last, index) });
    const token = match[0];
    if (token.startsWith("[[")) {
      const target = token.slice(2, -2).trim();
      segments.push({ text: target, link: target });
    } else if (token.startsWith("**")) {
      segments.push({ text: token.slice(2, -2), bold: true });
    } else if (token.startsWith("*")) {
      segments.push({ text: token.slice(1, -1), italic: true });
    } else {
      segments.push({ text: token.slice(1, -1), code: true });
    }
    last = index + token.length;
  }
  if (last < text.length) segments.push({ text: text.slice(last) });
  return segments;
}

/** Mengambil semua target [[link]] dari sebuah body note. */
export function extractLinks(body: string): string[] {
  const links = new Set<string>();
  for (const match of body.matchAll(/\[\[([^\]]+)\]\]/g)) {
    const target = match[1].trim();
    if (target) links.add(target);
  }
  return [...links];
}

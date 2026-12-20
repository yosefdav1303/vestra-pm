export type BlockType =
  | "text"
  | "h1"
  | "h2"
  | "h3"
  | "todo"
  | "bullet"
  | "numbered"
  | "quote"
  | "callout"
  | "code"
  | "divider"
  /** Satu baris tabel Markdown: `| a | b |`. Baris berurutan = satu tabel. */
  | "table"
  /** Gambar yang disimpan di Files: `![nama](vestra-file:12)`. */
  | "image";

export interface Block {
  type: BlockType;
  text: string;
  checked?: boolean;
  /** Tingkat menjorok untuk butir daftar (0–4). */
  indent?: number;
}

export const MAX_INDENT = 4;
const CALLOUT = "> 💡 ";

export function isListType(type: BlockType): boolean {
  return type === "bullet" || type === "todo" || type === "numbered";
}

const PREFIX: Record<
  Exclude<BlockType, "text" | "divider" | "table" | "image">,
  string
> = {
  h1: "# ",
  h2: "## ",
  h3: "### ",
  todo: "- [ ] ",
  bullet: "- ",
  numbered: "1. ",
  quote: "> ",
  callout: CALLOUT,
  // Satu baris kode per blok; spasi di depan (indentasi) ikut tersimpan.
  code: "``` ",
};

const IMAGE_LINE = /^!\[([^\]\n]*)\]\(vestra-file:(\d+)\)$/;

export function imageLine(name: string, fileId: number): string {
  return `![${name.replace(/[[\]\n]/g, " ")}](vestra-file:${fileId})`;
}

/** Nama dan id file dari blok gambar. */
export function imageRef(
  text: string,
): { name: string; fileId: number } | null {
  const match = IMAGE_LINE.exec(text.trim());
  return match ? { name: match[1], fileId: Number(match[2]) } : null;
}

export function lineFor(block: Block): string {
  if (block.type === "text" || block.type === "table" || block.type === "image")
    return block.text;
  if (block.type === "divider") return "---";
  const pad = isListType(block.type) ? "  ".repeat(block.indent ?? 0) : "";
  if (block.type === "todo") {
    return `${pad}- [${block.checked ? "x" : " "}] ${block.text}`;
  }
  return `${pad}${PREFIX[block.type]}${block.text}`;
}

/** Isi sel sebuah baris tabel; `\|` di dalam sel adalah garis tegak biasa. */
export function tableCells(text: string): string[] {
  const inner = text.trim().replace(/^\|/, "").replace(/\|$/, "");
  return inner
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim().replace(/\\\|/g, "|"));
}

export function tableRow(cells: string[]): string {
  return `| ${cells.map((cell) => cell.replace(/\|/g, "\\|")).join(" | ")} |`;
}

/** Baris pemisah header Markdown: `| --- | :---: |`. */
export function isTableSeparator(text: string): boolean {
  const cells = tableCells(text);
  return cells.length > 0 && cells.every((cell) => /^:?-+:?$/.test(cell));
}

/**
 * Baris pemisah header tidak disimpan sebagai blok: ditulis otomatis setelah
 * baris pertama tiap tabel supaya isi note tetap Markdown yang sah.
 */
export function serializeBlocks(blocks: Block[]): string {
  const lines: string[] = [];
  blocks.forEach((block, index) => {
    lines.push(lineFor(block));
    if (block.type === "table" && blocks[index - 1]?.type !== "table") {
      const columns = tableCells(block.text).length;
      lines.push(tableRow(Array.from({ length: columns }, () => "---")));
    }
  });
  return lines.join("\n");
}

export function parseLine(rawLine: string): Block {
  const line = rawLine.endsWith("\r") ? rawLine.slice(0, -1) : rawLine;
  if (/^-{3,}\s*$/.test(line)) return { type: "divider", text: "" };
  if (IMAGE_LINE.test(line.trim())) return { type: "image", text: line.trim() };
  if (/^\s*\|.*\|\s*$/.test(line) && line.trim().length > 1) {
    return { type: "table", text: tableRow(tableCells(line)) };
  }
  if (line.startsWith("### ")) return { type: "h3", text: line.slice(4) };
  if (line.startsWith("## ")) return { type: "h2", text: line.slice(3) };
  if (line.startsWith("# ")) return { type: "h1", text: line.slice(2) };
  const list = /^([ \t]*)(- \[( |x|X)\] |- |1\. )(.*)$/.exec(line);
  if (list) {
    const width = list[1].replace(/\t/g, "  ").length;
    const level = Math.min(MAX_INDENT, Math.floor(width / 2));
    const indent = level > 0 ? { indent: level } : {};
    if (list[3] !== undefined) {
      return {
        type: "todo",
        checked: list[3].toLowerCase() === "x",
        text: list[4],
        ...indent,
      };
    }
    return {
      type: list[2] === "- " ? "bullet" : "numbered",
      text: list[4],
      ...indent,
    };
  }
  if (line.startsWith(CALLOUT)) {
    return { type: "callout", text: line.slice(CALLOUT.length) };
  }
  if (line.startsWith("> ")) return { type: "quote", text: line.slice(2) };
  if (line.startsWith("``` ")) return { type: "code", text: line.slice(4) };
  // Baris kode kosong yang spasi ujungnya terpangkas.
  if (line === "```") return { type: "code", text: "" };
  return { type: "text", text: line };
}

export function parseBlocks(body: string): Block[] {
  if (!body) return [];
  const blocks: Block[] = [];
  // Hanya baris tepat di bawah header yang boleh dianggap pemisah.
  let afterHeader = false;
  for (const line of body.split("\n")) {
    const block = parseLine(line);
    if (afterHeader && block.type === "table" && isTableSeparator(block.text)) {
      afterHeader = false;
      continue;
    }
    afterHeader =
      block.type === "table" && blocks[blocks.length - 1]?.type !== "table";
    blocks.push(block);
  }
  return blocks;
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
    if (text.startsWith("``` ")) return { type: "code", text: text.slice(4) };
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
  const numbered = currentType === "text" ? /^1[.)] (.*)$/.exec(text) : null;
  if (numbered) return { type: "numbered", text: numbered[1] };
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
  strike?: boolean;
  link?: string;
  /** Tautan web (https://…), dibuka di browser. */
  href?: string;
}

const INLINE_PATTERN =
  /(\[\[[^\]]+\]\]|\[[^\]\n]+\]\((?:<https?:\/\/[^\s<>]+>|https?:\/\/(?:[^\s()]|\([^\s()]*\))+)\)|\*\*[^*]+\*\*|\*[^*\n]+\*|~~[^~\n]+~~|`[^`]+`|https?:\/\/[^\s<>"']+[^\s<>"'.,;:!?])/g;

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
    } else if (token.startsWith("[")) {
      const split = token.indexOf("](");
      const rawHref = token.slice(split + 2, -1);
      segments.push({
        text: token.slice(1, split),
        href:
          rawHref.startsWith("<") && rawHref.endsWith(">")
            ? rawHref.slice(1, -1)
            : rawHref,
      });
    } else if (token.startsWith("http")) {
      // ")" penutup kalimat bukan bagian tautan, kecuali ada "(" pasangannya.
      let url = token;
      while (
        /[.,;:!?]$/.test(url) ||
        (url.endsWith(")") && url.split(")").length > url.split("(").length)
      ) {
        url = url.slice(0, -1);
      }
      segments.push({ text: url, href: url });
      last = index + url.length;
      continue;
    } else if (token.startsWith("~~")) {
      segments.push({ text: token.slice(2, -2), strike: true });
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

const SQL =
  /\b(select\s.+\sfrom|insert\s+into|update\s+\w+\s+set|delete\s+from|create\s+(table|index|view)|alter\s+table|drop\s+table|group\s+by|order\s+by|inner\s+join|left\s+join|where\s)/i;

/** Tebakan bahasa sebuah blok kode, untuk label di editor. */
export function detectLanguage(code: string): string {
  const text = code.trim();
  if (!text) return "Code";
  if (/^[[{][\s\S]*[\]}]$/.test(text) && /"\s*:/.test(text)) return "JSON";
  if (SQL.test(text)) return "SQL";
  if (
    /^\s*<(!doctype|html|div|span|p|a|ul|section|script|style)\b/im.test(text)
  )
    return "HTML";
  if (
    /^\s*(\$ |sudo |npm |bun |git |cd |ls |curl |pip |docker |cargo )/m.test(
      text,
    )
  )
    return "Shell";
  if (
    /^\s*(def \w+\(|import \w+$|from \w[\w.]* import |print\(|elif |class \w+.*:$)/m.test(
      text,
    )
  )
    return "Python";
  if (/\b(fn \w+\(|let mut |impl |pub fn |println!)/.test(text)) return "Rust";
  if (
    /\b(public|private) (static )?(class|void|int|String)\b|System\.out\./.test(
      text,
    )
  )
    return "Java";
  if (
    /\b(const|let|var) \w+\s*=|=>|function \w*\(|console\.log\(|import .+ from ['"]/.test(
      text,
    )
  )
    return "JavaScript";
  return "Code";
}

/** Nomor yang ditampilkan untuk butir bernomor pada posisi `index`. */
export function numberAt(blocks: Block[], index: number): number {
  const level = blocks[index]?.indent ?? 0;
  let count = 1;
  for (let i = index - 1; i >= 0; i -= 1) {
    const block = blocks[i];
    const other = block.indent ?? 0;
    if (isListType(block.type) && other > level) continue;
    if (block.type !== "numbered" || other < level) break;
    count += 1;
  }
  return count;
}

/**
 * Mengubah Markdown hasil ekspor Notion (atau file .md/.txt lain) menjadi
 * judul dan isi note Vestra. Judul diambil dari heading pertama.
 */
export function importMarkdown(
  source: string,
  fallbackTitle: string,
): { title: string; body: string } {
  const lines = source.replace(/^\uFEFF/, "").split(/\r?\n/);
  if (
    lines[0]?.startsWith("# ") &&
    /^<!-- vestra-note [0-9a-f]{32}:\d+ -->$/i.test(lines[1] ?? "")
  ) {
    lines.splice(1, 1);
  }
  const out: string[] = [];
  let title = "";
  // Panjang pagar pembuka; penutup harus sama panjang atau lebih.
  let fence = 0;
  let inCallout = false;
  // Lebar indentasi tiap tingkat daftar yang sedang terbuka.
  let widths: number[] = [];
  for (const raw of lines) {
    const ticks = /^\s*(`{3,})(.*)$/.exec(raw);
    if (ticks && fence === 0) {
      fence = ticks[1].length;
      continue;
    }
    if (ticks && ticks[1].length >= fence && !ticks[2].trim()) {
      fence = 0;
      continue;
    }
    if (fence > 0) {
      out.push(`\`\`\` ${raw}`);
      continue;
    }
    const line = raw.replace(/\s+$/, "");
    if (/^<aside>\s*$/i.test(line)) {
      inCallout = true;
      continue;
    }
    if (/^<\/aside>\s*$/i.test(line)) {
      inCallout = false;
      continue;
    }
    if (!line.trim()) continue;
    if (!title && out.length === 0 && line.startsWith("# ")) {
      title = line.slice(2).trim();
      continue;
    }
    if (inCallout) {
      out.push(`${CALLOUT}${line.trim().replace(/^💡\s*/u, "")}`);
      continue;
    }
    const list = /^([ \t]*)([-*+] |\d+[.)] )(.*)$/.exec(line);
    if (list) {
      // Tingkat dihitung dari indentasi butir di atasnya, berapa pun
      // lebarnya (Notion 4 spasi, editor lain 2).
      const width = list[1].replace(/\t/g, "    ").length;
      widths = widths.filter((other) => other < width);
      const level = Math.min(MAX_INDENT, widths.length);
      widths.push(width);
      const marker = /\d/.test(list[2]) ? "1. " : "- ";
      out.push(`${"  ".repeat(level)}${marker}${list[3]}`);
      continue;
    }
    // Paragraf lanjutan yang menjorok masih bagian dari butir di atasnya.
    if (!/^( {2,}|\t)/.test(raw)) widths = [];
    // Heading 4–6 tidak ada di Vestra: jadikan heading 3.
    out.push(line.replace(/^#{4,6} /, "### "));
  }
  return { title: title || fallbackTitle, body: out.join("\n") };
}

/**
 * Daftar bernomor yang ditempel ("1. a", "2. b", …) disimpan sebagai butir
 * "1. " semua; nomor tampil dihitung ulang. Angka lain di awal baris yang
 * bukan lanjutan urutan (mis. "2026. Review") dibiarkan apa adanya.
 */
export function normalizeOrdered(lines: string[]): string[] {
  let expected = new Map<string, number>();
  return lines.map((line) => {
    const match = /^([ \t]*)(\d+)[.)] (.*)$/.exec(line);
    if (!match) {
      if (!/^\s/.test(line)) expected = new Map();
      return line;
    }
    const value = Number(match[2]);
    if (value !== 1 && expected.get(match[1]) !== value) return line;
    expected.set(match[1], value + 1);
    return `${match[1]}1. ${match[3]}`;
  });
}

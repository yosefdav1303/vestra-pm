import { type Block, parseBlocks, parseInline, tableCells } from "./blocks";

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function inline(text: string): string {
  return parseInline(text)
    .map((segment) => {
      const value = escapeHtml(segment.text);
      if (segment.bold) return `<b>${value}</b>`;
      if (segment.italic) return `<i>${value}</i>`;
      if (segment.code) return `<code>${value}</code>`;
      if (segment.strike) return `<s>${value}</s>`;
      return value;
    })
    .join("");
}

function listItem(block: Block, number: number): string {
  const mark =
    block.type === "numbered"
      ? `${number}.`
      : block.type === "todo"
        ? block.checked
          ? "☑"
          : "☐"
        : "•";
  const left = 18 * (block.indent ?? 0);
  return `<p class="li" style="margin-left:${left}px"><span>${mark}</span>${inline(block.text)}</p>`;
}

const STYLE = `
  @page { margin: 0; }
  body { font: 11pt/1.55 Calibri, "Segoe UI", Arial, sans-serif; color: #111; margin: 0; padding: 18mm 16mm; }
  h1 { font-size: 22pt; margin: 0 0 14pt; }
  h2 { font-size: 16pt; margin: 18pt 0 6pt; }
  h3 { font-size: 13pt; margin: 14pt 0 4pt; }
  h4 { font-size: 11.5pt; margin: 12pt 0 4pt; }
  p { margin: 0 0 7pt; }
  .li { display: flex; gap: 8px; margin-bottom: 3pt; }
  .li span { flex: none; min-width: 14px; }
  blockquote { margin: 0 0 7pt; padding-left: 10px; border-left: 3px solid #bbb; color: #444; }
  pre { margin: 0; font: 10pt Consolas, monospace; background: #f3f3f3; padding: 2px 8px; white-space: pre-wrap; }
  code { font: 10pt Consolas, monospace; }
  table { border-collapse: collapse; width: 100%; margin: 6pt 0 10pt; }
  th, td { border: 1px solid #999; padding: 4px 8px; text-align: left; vertical-align: top; }
  hr { border: 0; border-top: 1px solid #bbb; margin: 12pt 0; }
  h1, h2, h3, h4 { break-after: avoid; }
  tr { break-inside: avoid; }
`;

/** Halaman HTML siap cetak (PDF lewat dialog cetak) untuk sebuah dokumen. */
export function documentHtml(title: string, body: string): string {
  const blocks = parseBlocks(body);
  const out: string[] = [];
  // Nomor per tingkat indentasi, supaya anak daftar mulai dari 1 lagi.
  let numbers: number[] = [];
  for (let index = 0; index < blocks.length; index += 1) {
    const block = blocks[index];
    const level = block.indent ?? 0;
    const inList =
      block.type === "numbered" ||
      block.type === "bullet" ||
      block.type === "todo";
    if (!inList) numbers = [];
    else numbers.length = Math.min(numbers.length, level + 1);
    if (block.type === "table") {
      let end = index;
      while (blocks[end + 1]?.type === "table") end += 1;
      const rows = blocks.slice(index, end + 1).map((row, at) => {
        const tag = at === 0 ? "th" : "td";
        const cells = tableCells(row.text)
          .map((cell) => `<${tag}>${inline(cell)}</${tag}>`)
          .join("");
        return `<tr>${cells}</tr>`;
      });
      out.push(`<table>${rows.join("")}</table>`);
      index = end;
    } else if (block.type === "h1") out.push(`<h2>${inline(block.text)}</h2>`);
    else if (block.type === "h2") out.push(`<h3>${inline(block.text)}</h3>`);
    else if (block.type === "h3") out.push(`<h4>${inline(block.text)}</h4>`);
    else if (block.type === "numbered") {
      numbers[level] = (numbers[level] ?? 0) + 1;
      out.push(listItem(block, numbers[level]));
    } else if (block.type === "bullet" || block.type === "todo") {
      // Butir biasa memutus daftar bernomor di tingkat yang sama.
      numbers.length = Math.min(numbers.length, level);
      out.push(listItem(block, 0));
    } else if (block.type === "quote" || block.type === "callout") {
      out.push(`<blockquote>${inline(block.text)}</blockquote>`);
    } else if (block.type === "code")
      out.push(`<pre>${escapeHtml(block.text)}</pre>`);
    else if (block.type === "divider") out.push("<hr>");
    else if (block.type === "image") continue;
    else if (block.text.trim()) out.push(`<p>${inline(block.text)}</p>`);
  }
  const heading = title.trim() ? `<h1>${escapeHtml(title.trim())}</h1>` : "";
  return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title><style>${STYLE}</style></head><body>${heading}${out.join("")}</body></html>`;
}

/** Membuka dialog cetak untuk sebuah halaman HTML; "Save as PDF" ada di sana. */
export function printHtml(html: string): void {
  const frame = document.createElement("iframe");
  frame.setAttribute("aria-hidden", "true");
  frame.style.cssText =
    "position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden";
  frame.srcdoc = html;
  frame.onload = () => {
    const view = frame.contentWindow;
    if (!view) return;
    view.onafterprint = () => frame.remove();
    view.focus();
    view.print();
  };
  document.body.appendChild(frame);
}

export function printDocument(title: string, body: string): void {
  printHtml(documentHtml(title, body));
}

/** Halaman cetak berisi satu gambar SVG (diagram) di bawah judulnya. */
export function svgHtml(title: string, svg: string): string {
  const safe = escapeHtml(title);
  return `<!doctype html><html><head><meta charset="utf-8"><title>${safe}</title><style>@page{margin:15mm}body{margin:0;font:11pt Calibri,"Segoe UI",Arial,sans-serif;color:#111}h1{font-size:18pt;margin:0 0 12pt}svg{max-width:100%;height:auto}</style></head><body><h1>${safe}</h1>${svg}</body></html>`;
}

import type { ReactNode } from "react";
import {
  type Block,
  parseBlocks,
  parseInline,
  tableCells,
} from "@/renderer/lib/blocks";
import { openExternal } from "@/renderer/lib/ipc/integrations";
import { cn } from "@/renderer/lib/utils";

function Inline({ text }: { text: string }) {
  return (
    <>
      {parseInline(text).map((segment, index) => {
        const key = `${index}-${segment.text}`;
        let node: ReactNode = segment.text;
        if (segment.bold) node = <strong>{segment.text}</strong>;
        if (segment.italic) node = <em>{node}</em>;
        if (segment.strike) node = <s>{node}</s>;
        if (segment.code) node = <code>{segment.text}</code>;
        if (segment.href && /^https?:\/\//i.test(segment.href)) {
          const href = segment.href;
          node = (
            <a
              href={href}
              onClick={(event) => {
                event.preventDefault();
                void openExternal(href);
              }}
            >
              {segment.text}
            </a>
          );
        }
        return <span key={key}>{node}</span>;
      })}
    </>
  );
}

function ListBlock({ block, number }: { block: Block; number: number }) {
  const mark =
    block.type === "numbered"
      ? `${number}.`
      : block.type === "todo"
        ? block.checked
          ? "☑"
          : "☐"
        : "•";
  return (
    <div className="asst-li" style={{ marginLeft: 18 * (block.indent ?? 0) }}>
      <span>{mark}</span>
      <div>
        <Inline text={block.text} />
      </div>
    </div>
  );
}

function normalizeAnswerMarkdown(text: string): string {
  const lines: string[] = [];
  let fence: { mark: string; length: number } | null = null;
  for (const line of text.split("\n")) {
    // Parser note Vestra menyimpan kode sebagai baris ber-prefix ```. Ubah
    // fence Markdown biasa ke bentuk itu supaya indentasi, nomor, dan karakter
    // `#` di dalam contoh kode tidak ditafsirkan sebagai heading/list.
    const marker = line.trimStart().match(/^([`~]{3,})/)?.[1];
    if (marker) {
      const closes =
        fence !== null &&
        marker[0] === fence.mark &&
        marker.length >= fence.length;
      if (!fence || closes) {
        // Dua fence yang berdempetan tetap punya pemisah blok, supaya renderer
        // tidak menggabungkan dua contoh kode berbeda menjadi satu snippet.
        if (closes) lines.push("");
        fence = fence ? null : { mark: marker[0], length: marker.length };
        continue;
      }
      // Fence yang lebih pendek di dalam fence panjang adalah isi contoh,
      // bukan penutup. Ini mempertahankan nested Markdown fence apa adanya.
    }
    if (fence) {
      lines.push(`\`\`\` ${line}`);
    } else {
      lines.push(line.replace(/^(\s*)\d+\. /, "$11. "));
    }
  }
  return lines.join("\n");
}

/** Renderer Markdown ringan untuk jawaban Assistant: struktur seperti chat
 * modern tanpa mengimpor runtime markdown besar. Tautan eksternal selalu
 * dibuka lewat browser sistem, bukan webview aplikasi. */
export function AssistantMarkdown({ text }: { text: string }) {
  // Editor note memang hanya memakai `1.` sebagai penanda daftar; jawaban AI
  // sering menulis 1/2/3 eksplisit. Normalisasi khusus tampilan chat supaya
  // semuanya tetap menjadi daftar rapi tanpa mengubah format note.
  const blocks = parseBlocks(normalizeAnswerMarkdown(text));
  const out: ReactNode[] = [];
  let numbers: number[] = [];

  for (let index = 0; index < blocks.length; index += 1) {
    const block = blocks[index];
    const level = block.indent ?? 0;
    const inList =
      block.type === "numbered" ||
      block.type === "bullet" ||
      block.type === "todo";
    const blank = block.type === "text" && !block.text.trim();
    if (!blank) {
      if (!inList) numbers = [];
      else numbers.length = Math.min(numbers.length, level + 1);
    }

    if (block.type === "code") {
      let end = index;
      while (blocks[end + 1]?.type === "code") end += 1;
      out.push(
        <pre key={`code-${index}`}>
          {blocks
            .slice(index, end + 1)
            .map((row) => row.text)
            .join("\n")}
        </pre>,
      );
      index = end;
    } else if (block.type === "table") {
      let end = index;
      while (blocks[end + 1]?.type === "table") end += 1;
      const rows = blocks.slice(index, end + 1).map((row, at) => {
        const Cell = at === 0 ? "th" : "td";
        return (
          // biome-ignore lint/suspicious/noArrayIndexKey: tabel jawaban statis dan tidak disusun ulang
          <tr key={`${index}-${at}`}>
            {tableCells(row.text).map((cell, cellIndex) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: sel jawaban statis dan tidak disusun ulang
              <Cell key={cellIndex}>
                <Inline text={cell} />
              </Cell>
            ))}
          </tr>
        );
      });
      out.push(
        <table key={`table-${index}`}>
          <tbody>{rows}</tbody>
        </table>,
      );
      index = end;
    } else if (block.type === "h1") {
      out.push(
        <h3 key={index}>
          <Inline text={block.text} />
        </h3>,
      );
    } else if (block.type === "h2") {
      out.push(
        <h4 key={index}>
          <Inline text={block.text} />
        </h4>,
      );
    } else if (block.type === "h3") {
      out.push(
        <h5 key={index}>
          <Inline text={block.text} />
        </h5>,
      );
    } else if (block.type === "numbered") {
      numbers[level] = (numbers[level] ?? 0) + 1;
      out.push(<ListBlock key={index} block={block} number={numbers[level]} />);
    } else if (block.type === "bullet" || block.type === "todo") {
      numbers.length = Math.min(numbers.length, level);
      out.push(<ListBlock key={index} block={block} number={0} />);
    } else if (block.type === "quote" || block.type === "callout") {
      out.push(
        <blockquote key={index}>
          <Inline text={block.text} />
        </blockquote>,
      );
    } else if (block.type === "divider") {
      out.push(<hr key={index} />);
    } else if (block.type === "image") {
      // Gambar lokal note tidak dirender di balon chat.
    } else if (block.text.trim()) {
      out.push(
        <p key={index}>
          <Inline text={block.text} />
        </p>,
      );
    }
  }

  return <div className={cn("asst-md")}>{out}</div>;
}

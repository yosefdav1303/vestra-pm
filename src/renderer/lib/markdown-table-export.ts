import * as XLSX from "xlsx";

/** true bila markdown mengandung tabel GFM (baris pemisah `|---|`). */
export function hasMarkdownTable(markdown: string): boolean {
  return /^\s*\|?[\s:|-]*-{3,}[\s:|-]*\|?\s*$/m.test(markdown);
}

function splitRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\||\|$/g, "")
    .split("|")
    .map((cell) => cell.trim());
}

/**
 * Ekspor semua tabel markdown menjadi workbook Excel (satu sheet per tabel)
 * lewat unduhan browser. Mengembalikan nama file, atau `null` bila tidak ada
 * tabel sama sekali.
 */
export function exportTablesToExcel(
  markdown: string,
  base: string,
): string | null {
  const lines = markdown.split("\n");
  const tables: string[][][] = [];
  const separator = /^\s*\|?[\s:|-]*-{3,}[\s:|-]*\|?\s*$/;
  for (let i = 0; i < lines.length - 1; i++) {
    if (!lines[i].includes("|") || separator.test(lines[i])) continue;
    if (!separator.test(lines[i + 1])) continue;
    const rows: string[][] = [splitRow(lines[i])];
    let j = i + 2;
    while (j < lines.length && lines[j].includes("|") && lines[j].trim()) {
      rows.push(splitRow(lines[j]));
      j += 1;
    }
    tables.push(rows);
    i = j;
  }
  if (tables.length === 0) return null;
  const book = XLSX.utils.book_new();
  tables.forEach((rows, index) => {
    const sheet = XLSX.utils.aoa_to_sheet(rows);
    const name = tables.length > 1 ? `Table ${index + 1}` : "Table";
    XLSX.utils.book_append_sheet(book, sheet, name);
  });
  const slug =
    base
      .replace(/[^\w-]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 50) || "vestra-export";
  const filename = `${slug}.xlsx`;
  XLSX.writeFile(book, filename);
  return filename;
}

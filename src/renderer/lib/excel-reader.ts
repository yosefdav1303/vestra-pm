import { unzipSync } from "fflate";
import { t } from "@/renderer/lib/i18n";

const MAX_XLSX_BYTES = 12 * 1024 * 1024;
const MAX_XML_BYTES = 6 * 1024 * 1024;
const MAX_ROWS = 200;
const MAX_COLUMNS = 24;
const MAX_SHEETS = 5;
const XML_NSA_REL =
  "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const decoder = new TextDecoder();

function parseXml(bytes: Uint8Array | undefined, label: string): Document {
  if (!bytes) throw new Error(t("The Excel workbook is missing {0}.", label));
  const document = new DOMParser().parseFromString(
    decoder.decode(bytes),
    "application/xml",
  );
  if (document.getElementsByTagName("parsererror").length > 0) {
    throw new Error(t("The Excel workbook could not be parsed."));
  }
  return document;
}

function unzipBounded(data: Uint8Array, wanted: (name: string) => boolean) {
  return unzipSync(data, {
    filter: (file) =>
      wanted(file.name) &&
      (file.originalSize ?? 0) > 0 &&
      (file.originalSize ?? 0) <= MAX_XML_BYTES,
  });
}

function normalizeTarget(target: string): string {
  const path = target.startsWith("/") ? target.slice(1) : `xl/${target}`;
  const parts: string[] = [];
  for (const part of path.split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") parts.pop();
    else parts.push(part);
  }
  return parts.join("/");
}

function columnIndex(reference: string): number {
  const letters = /^[A-Z]+/i.exec(reference)?.[0]?.toUpperCase() ?? "";
  let value = 0;
  for (const letter of letters) value = value * 26 + letter.charCodeAt(0) - 64;
  return value;
}

function textNodes(node: Element): string {
  return Array.from(node.getElementsByTagName("t"))
    .map((item) => item.textContent ?? "")
    .join("");
}

function escapeCell(value: string): string {
  const clean = value.replace(/\r?\n/g, "⏎").trim();
  return /[|"]/.test(clean) ? `"${clean.replace(/"/g, '""')}"` : clean;
}

function cellValue(cell: Element, sharedStrings: string[]): string {
  const type = cell.getAttribute("t") ?? "";
  const raw = cell.getElementsByTagName("v")[0]?.textContent ?? "";
  if (type === "s") return sharedStrings[Number(raw)] ?? "";
  if (type === "inlineStr") return textNodes(cell);
  if (type === "b") return raw === "1" ? "TRUE" : "FALSE";
  // Error cells intentionally keep #DIV/0!, #REF!, #N/A, and friends.
  return raw;
}

/** Parser XLSX terbatas dan read-only. Tidak memakai SheetJS untuk input tak
 * tepercaya, tidak mengeksekusi formula, dan hanya mengambil sampel awal. */
export function extractXlsxText(data: Uint8Array): string {
  if (data.byteLength > MAX_XLSX_BYTES) {
    throw new Error(t("Excel files larger than 12 MB are not supported."));
  }
  const meta = unzipBounded(
    data,
    (name) =>
      name === "xl/workbook.xml" ||
      name === "xl/_rels/workbook.xml.rels" ||
      name === "xl/sharedStrings.xml",
  );
  const workbook = parseXml(meta["xl/workbook.xml"], "workbook.xml");
  const relationships = parseXml(
    meta["xl/_rels/workbook.xml.rels"],
    "workbook relationships",
  );
  const targets = new Map<string, string>();
  for (const relationship of Array.from(
    relationships.getElementsByTagName("Relationship"),
  )) {
    const id = relationship.getAttribute("Id");
    const target = relationship.getAttribute("Target");
    if (id && target) targets.set(id, normalizeTarget(target));
  }
  const sheets = Array.from(workbook.getElementsByTagName("sheet"))
    .map((sheet) => {
      const rel =
        sheet.getAttributeNS(XML_NSA_REL, "id") ?? sheet.getAttribute("r:id");
      return {
        name: sheet.getAttribute("name") || "Sheet",
        path: rel ? targets.get(rel) : undefined,
      };
    })
    .filter((sheet) => sheet.path)
    .slice(0, MAX_SHEETS);
  if (!sheets.length) {
    throw new Error(t("The Excel workbook has no readable sheets."));
  }

  const sharedDocument = meta["xl/sharedStrings.xml"]
    ? parseXml(meta["xl/sharedStrings.xml"], "shared strings")
    : null;
  const sharedStrings = sharedDocument
    ? Array.from(sharedDocument.getElementsByTagName("si")).map(textNodes)
    : [];
  const sheetFiles = unzipBounded(data, (name) =>
    sheets.some((sheet) => sheet.path === name),
  );

  return sheets
    .map((sheet) => {
      const document = parseXml(
        sheetFiles[sheet.path as string],
        `${sheet.name} worksheet`,
      );
      const lines: string[] = [];
      for (const row of Array.from(document.getElementsByTagName("row"))) {
        const cells = Array.from(row.getElementsByTagName("c"))
          .map((cell) => ({
            column: columnIndex(cell.getAttribute("r") ?? ""),
            value: escapeCell(cellValue(cell, sharedStrings)),
          }))
          .filter((cell) => cell.column > 0 && cell.column <= MAX_COLUMNS)
          .sort((a, b) => a.column - b.column);
        if (!cells.some((cell) => cell.value)) continue;
        const values = Array.from({ length: MAX_COLUMNS }, (_, index) => {
          const cell = cells.find((item) => item.column === index + 1);
          return cell?.value ?? "";
        });
        while (values.length > 0 && values[values.length - 1] === "")
          values.pop();
        lines.push(values.join(" | "));
        if (lines.length >= MAX_ROWS) break;
      }
      return `Sheet: ${sheet.name}\n${lines.join("\n")}`;
    })
    .join("\n\n");
}

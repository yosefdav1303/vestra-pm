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

function elements(root: Document | Element, localName: string): Element[] {
  return Array.from(root.getElementsByTagName("*")).filter(
    (item) => item.localName === localName,
  );
}

function parseXml(bytes: Uint8Array | undefined, label: string): Document {
  if (!bytes) throw new Error(t("The Excel workbook is missing {0}.", label));
  const source = decoder.decode(bytes);
  if (/<!doctype|<!entity/i.test(source)) {
    throw new Error(t("The Excel workbook could not be parsed."));
  }
  const document = new DOMParser().parseFromString(source, "application/xml");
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
  return elements(node, "t")
    .map((item) => item.textContent ?? "")
    .join("");
}

function escapeCell(value: string): string {
  const clean = value.replace(/\r?\n/g, "⏎").trim();
  return /[|"]/.test(clean) ? `"${clean.replace(/"/g, '""')}"` : clean;
}

type ExcelStyle = { format: string };

const BUILTIN_FORMATS: Record<number, string> = {
  1: "0",
  2: "0.00",
  3: "#,##0",
  4: "#,##0.00",
  9: "0%",
  10: "0.00%",
  14: "yyyy-mm-dd",
  15: "yyyy-mm-dd",
  16: "yyyy-mm-dd",
  17: "yyyy-mm-dd",
  20: "hh:mm",
  21: "hh:mm:ss",
  22: "yyyy-mm-dd hh:mm",
};

function cleanFormat(format: string): string {
  return format
    .split(";")[0]
    .replace(/"(?:[^"]|"")*"/g, "")
    .replace(/\[[^\]]*\]/g, "")
    .trim();
}

function readStyles(bytes: Uint8Array | undefined): ExcelStyle[] {
  if (!bytes) return [];
  const document = parseXml(bytes, "styles.xml");
  const custom = new Map<number, string>();
  for (const item of elements(document, "numFmt")) {
    const id = Number(item.getAttribute("numFmtId"));
    const format = item.getAttribute("formatCode");
    if (Number.isFinite(id) && format) custom.set(id, cleanFormat(format));
  }
  const xfs = elements(document, "cellXfs")[0];
  if (!xfs) return [];
  return Array.from(xfs.children)
    .filter((item) => item.localName === "xf")
    .map((xf) => {
      const id = Number(xf.getAttribute("numFmtId") ?? 0);
      return { format: custom.get(id) ?? BUILTIN_FORMATS[id] ?? "" };
    });
}

function excelTime(value: number): string {
  const fraction = value - Math.floor(value);
  const seconds = Math.round(fraction * 86_400);
  const hour = Math.floor(seconds / 3600) % 24;
  const minute = Math.floor((seconds % 3600) / 60);
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}

function excelDate(
  value: number,
  date1904: boolean,
  withTime: boolean,
): string {
  // Workbook 1904 berjarak 1.462 hari dari sistem default 1900. Pada sistem
  // 1900, serial >= 60 dikoreksi satu hari karena bug tanggal 29 Februari 1900
  // yang sengaja dipertahankan Excel untuk kompatibilitas.
  const shifted = date1904 ? value + 1462 : value;
  const whole = Math.floor(shifted);
  const serial = whole >= 60 ? whole - 1 : whole;
  const utc =
    Date.UTC(1899, 11, 31) +
    serial * 86_400_000 +
    Math.round((shifted - whole) * 86_400_000);
  const date = new Date(utc);
  const day = date.toISOString().slice(0, 10);
  if (!withTime) return day;
  const time = date.toISOString().slice(11, 16);
  return time === "00:00" ? day : `${day} ${time}`;
}

function formatNumeric(
  raw: string,
  style: ExcelStyle | undefined,
  date1904: boolean,
): string {
  const value = Number(raw);
  if (!raw || !Number.isFinite(value) || !style?.format) return raw;
  const format = style.format;
  const lower = format.toLowerCase();
  if (lower.includes("%")) {
    const decimals = /0\.(0+)%/.exec(lower)?.[1]?.length ?? 0;
    return `${(value * 100).toFixed(decimals)}%`;
  }
  if (/[dy]/.test(lower)) {
    return excelDate(value, date1904, /h/.test(lower));
  }
  if (/h/.test(lower)) return excelTime(value);
  if (/^-?0+$/.test(format)) {
    const negative = value < 0;
    const digits = String(Math.round(Math.abs(value))).padStart(
      format.replace("-", "").length,
      "0",
    );
    return negative ? `-${digits}` : digits;
  }
  const decimals = /0\.(0+)/.exec(lower)?.[1]?.length;
  if (decimals !== undefined) return value.toFixed(decimals);
  return raw;
}

function cellValue(
  cell: Element,
  sharedStrings: string[],
  styles: ExcelStyle[],
  date1904: boolean,
): string {
  const type = cell.getAttribute("t") ?? "";
  const raw = elements(cell, "v")[0]?.textContent ?? "";
  if (type === "s") {
    const value = sharedStrings[Number(raw)];
    if (value === undefined) {
      throw new Error(
        t("The Excel shared-string table is too large or invalid."),
      );
    }
    return value;
  }
  if (type === "inlineStr") return textNodes(cell);
  if (type === "b") return raw === "1" ? "TRUE" : "FALSE";
  // Error cells intentionally keep #DIV/0!, #REF!, #N/A, and friends.
  if (type === "e") return raw;
  const styleIndex = Number(cell.getAttribute("s") ?? -1);
  return formatNumeric(raw, styles[styleIndex], date1904);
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
      name === "xl/sharedStrings.xml" ||
      name === "xl/styles.xml",
  );
  const workbook = parseXml(meta["xl/workbook.xml"], "workbook.xml");
  const workbookPr = elements(workbook, "workbookPr")[0];
  const date1904 = /^(1|true)$/i.test(
    workbookPr?.getAttribute("date1904") ?? "",
  );
  const relationships = parseXml(
    meta["xl/_rels/workbook.xml.rels"],
    "workbook relationships",
  );
  const targets = new Map<string, string>();
  for (const relationship of elements(relationships, "Relationship")) {
    const id = relationship.getAttribute("Id");
    const target = relationship.getAttribute("Target");
    if (id && target) targets.set(id, normalizeTarget(target));
  }
  const sheets = elements(workbook, "sheet")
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
    ? elements(sharedDocument, "si").map(textNodes)
    : [];
  const styles = readStyles(meta["xl/styles.xml"]);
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
      for (const row of elements(document, "row")) {
        const cells = elements(row, "c")
          .map((cell) => ({
            column: columnIndex(cell.getAttribute("r") ?? ""),
            value: escapeCell(cellValue(cell, sharedStrings, styles, date1904)),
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

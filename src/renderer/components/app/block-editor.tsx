import { useQuery } from "@tanstack/react-query";
import {
  Check,
  Code2,
  Copy,
  GripVertical,
  Heading1,
  Heading2,
  Heading3,
  Lightbulb,
  Link2,
  List,
  ListOrdered,
  ListTodo,
  Minus,
  Plus,
  Quote,
  Table,
  Trash2,
  Type,
  X,
} from "lucide-react";
import {
  type ClipboardEvent,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { toast } from "sonner";
import {
  type Block,
  type BlockType,
  detectLanguage,
  detectShortcut,
  imageLine,
  imageRef,
  isListType,
  isTableSeparator,
  lineFor,
  MAX_INDENT,
  normalizeOrdered,
  numberAt,
  parseBlocks,
  parseInline,
  parseLine,
  serializeBlocks,
  tableCells,
  tableRow,
} from "@/renderer/lib/blocks";
import { t } from "@/renderer/lib/i18n";
import {
  importClipboardImage,
  importFile,
  previewFileAsset,
} from "@/renderer/lib/ipc/files";
import { cn } from "@/renderer/lib/utils";

interface BlockEditorProps {
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  className?: string;
  onOpenLink?: (title: string) => void;
  onOpenUrl?: (url: string) => void;
}

const textSize: Record<BlockType, string> = {
  h1: "be-h1",
  h2: "be-h2",
  h3: "be-h3",
  todo: "be-t",
  bullet: "be-t",
  numbered: "be-t",
  quote: "be-t",
  callout: "be-t",
  code: "be-t be-mono",
  text: "be-t",
  divider: "be-t",
  image: "be-t",
  table: "be-t",
};

interface SlashItem {
  type: BlockType;
  label: string;
  hint: string;
  keywords: string;
  icon: ReactNode;
}

const SLASH_ITEMS: SlashItem[] = [
  {
    type: "text",
    label: t("Text"),
    hint: t("Plain paragraph"),
    keywords: "text teks paragraf plain",
    icon: <Type className="size-4" />,
  },
  {
    type: "h1",
    label: "Heading 1",
    hint: t("Large heading"),
    keywords: "h1 heading judul besar title",
    icon: <Heading1 className="size-4" />,
  },
  {
    type: "h2",
    label: "Heading 2",
    hint: t("Medium heading"),
    keywords: "h2 heading judul sedang subtitle",
    icon: <Heading2 className="size-4" />,
  },
  {
    type: "h3",
    label: "Heading 3",
    hint: t("Small heading"),
    keywords: "h3 heading judul kecil",
    icon: <Heading3 className="size-4" />,
  },
  {
    type: "todo",
    label: "To-do",
    hint: t("List with checkboxes"),
    keywords: "todo checkbox task tugas cek",
    icon: <ListTodo className="size-4" />,
  },
  {
    type: "bullet",
    label: "Bullet list",
    hint: t("Bulleted list"),
    keywords: "bullet list daftar poin ul",
    icon: <List className="size-4" />,
  },
  {
    type: "numbered",
    label: "Numbered list",
    hint: t("List with numbers"),
    keywords: "numbered number nomor angka ol ordered list daftar",
    icon: <ListOrdered className="size-4" />,
  },
  {
    type: "callout",
    label: "Callout",
    hint: t("Highlighted note"),
    keywords: "callout info catatan penting sorot tip",
    icon: <Lightbulb className="size-4" />,
  },
  {
    type: "quote",
    label: "Quote",
    hint: t("Quotation"),
    keywords: "quote kutipan blockquote",
    icon: <Quote className="size-4" />,
  },
  {
    type: "code",
    label: "Code",
    hint: t("Program code or a query"),
    keywords: "code kode sql query program script mono",
    icon: <Code2 className="size-4" />,
  },
  {
    type: "table",
    label: t("Table"),
    hint: t("Rows and columns"),
    keywords: "table tabel grid kolom baris column row",
    icon: <Table className="size-4" />,
  },
  {
    type: "divider",
    label: "Divider",
    hint: t("Dividing line"),
    keywords: "divider pembatas garis hr rule separator",
    icon: <Minus className="size-4" />,
  },
];

const TURN_INTO_TYPES: BlockType[] = [
  "text",
  "h1",
  "h2",
  "h3",
  "todo",
  "bullet",
  "numbered",
  "quote",
  "callout",
  "code",
  "divider",
];

function NoteImage({ fileId, name }: { fileId: number; name: string }) {
  const preview = useQuery({
    queryKey: ["note-image", fileId],
    queryFn: () => previewFileAsset(fileId),
    staleTime: Number.POSITIVE_INFINITY,
    // Tidak disimpan setelah note ditutup: file bisa dihapus dari Files.
    gcTime: 0,
    retry: false,
  });
  if (preview.data?.dataUrl) {
    return (
      <img
        src={preview.data.dataUrl}
        alt={name}
        title={name}
        draggable={false}
        className="be-img"
      />
    );
  }
  return (
    <span className="be-img-missing">
      {preview.isLoading
        ? t("Loading image…")
        : preview.isError
          ? t("Image not found: {0}", name)
          : preview.data?.message || t("Image not found: {0}", name)}
    </span>
  );
}

/** Bahasa ditebak dari seluruh rangkaian baris kode yang berurutan. */
function codeLanguage(blocks: Block[], start: number): string {
  let end = start;
  while (blocks[end + 1]?.type === "code") end += 1;
  return detectLanguage(
    blocks
      .slice(start, end + 1)
      .map((block) => block.text)
      .join("\n"),
  );
}

function labelFor(type: BlockType): string {
  return SLASH_ITEMS.find((item) => item.type === type)?.label ?? t("Text");
}

function InlineText({
  text,
  onOpenLink,
  onOpenUrl,
}: {
  text: string;
  onOpenLink?: (title: string) => void;
  onOpenUrl?: (url: string) => void;
}) {
  const segments = parseInline(text);
  return (
    <>
      {segments.map((segment, i) => {
        if (segment.link || segment.href) {
          return (
            // biome-ignore lint/a11y/useSemanticElements: link inline di dalam tombol blok — anchor bersarang tidak valid
            <span
              // biome-ignore lint/suspicious/noArrayIndexKey: segmen posisional
              key={i}
              role="link"
              tabIndex={-1}
              onClick={(event) => {
                event.stopPropagation();
                if (segment.href) onOpenUrl?.(segment.href);
                else onOpenLink?.(segment.link ?? "");
              }}
              onKeyDown={() => {}}
              className="cursor-pointer font-medium text-foreground underline decoration-muted-foreground/50 underline-offset-2 hover:decoration-foreground"
            >
              {segment.text}
            </span>
          );
        }
        return (
          <span
            // biome-ignore lint/suspicious/noArrayIndexKey: segmen posisional
            key={i}
            className={cn(
              segment.bold && "font-bold",
              segment.italic && "italic",
              segment.strike && "line-through",
              segment.code &&
                "rounded bg-muted px-1 py-0.5 font-mono text-[0.9em]",
            )}
          >
            {segment.text}
          </span>
        );
      })}
    </>
  );
}

/** Editor selalu bekerja dengan minimal satu blok — body kosong = satu blok teks kosong. */
/** Awal dan akhir tabel yang memuat baris `index`. */
function tableRange(blocks: Block[], index: number): [number, number] {
  let start = index;
  let end = index;
  while (blocks[start - 1]?.type === "table") start -= 1;
  while (blocks[end + 1]?.type === "table") end += 1;
  return [start, end];
}

/** Satu baris tabel: tiap sel langsung bisa diketik, tanpa mode edit. */
function TableRowEditor({
  blocks,
  index,
  onChange,
}: {
  blocks: Block[];
  index: number;
  onChange: (next: Block[]) => void;
}) {
  const [start, end] = tableRange(blocks, index);
  const columns = Math.max(
    1,
    ...blocks.slice(start, end + 1).map((row) => tableCells(row.text).length),
  );
  const cells = tableCells(blocks[index].text);
  while (cells.length < columns) cells.push("");
  const rowRef = useRef<HTMLDivElement>(null);
  // Sel yang sedang diketik: spasi di ujung tidak ikut tersimpan, jadi
  // ketikan aslinya ditahan di sini sampai fokus pindah.
  const [draft, setDraft] = useState<{ column: number; value: string } | null>(
    null,
  );

  const mapRows = (change: (row: string[]) => string[]) =>
    blocks.map((block, i) => {
      if (i < start || i > end) return block;
      const row = tableCells(block.text);
      while (row.length < columns) row.push("");
      return { ...block, text: tableRow(change(row)) };
    });
  const setCell = (column: number, value: string) => {
    const next = [...cells];
    next[column] = value.replace(/\n/g, " ");
    onChange(
      blocks.map((block, i) =>
        i === index ? { ...block, text: tableRow(next) } : block,
      ),
    );
  };
  const addRow = () => {
    const next = [...blocks];
    next.splice(index + 1, 0, {
      type: "table",
      text: tableRow(Array.from({ length: columns }, () => "")),
    });
    onChange(next);
  };
  const removeRow = () => {
    const next = blocks.filter((_, i) => i !== index);
    onChange(next.length > 0 ? next : [{ type: "text", text: "" }]);
  };
  const focusCell = (row: Element | null | undefined, column: number) => {
    row?.querySelectorAll<HTMLInputElement>("input")[column]?.focus();
  };

  return (
    <div className="be-trow" ref={rowRef}>
      <div
        className="be-tcells"
        style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}
      >
        {cells.map((cell, column) => (
          <input
            // biome-ignore lint/suspicious/noArrayIndexKey: sel bersifat posisional
            key={column}
            value={
              // Draf hanya berlaku selama masih cocok dengan isi tersimpan
              // (mis. setelah Undo, isi tersimpan yang tampil).
              draft?.column === column && draft.value.trim() === cell
                ? draft.value
                : cell
            }
            aria-label={t("Table cell")}
            onChange={(event) => {
              setDraft({ column, value: event.target.value });
              setCell(column, event.target.value);
            }}
            onBlur={() => setDraft(null)}
            onKeyDown={(event) => {
              if (event.key !== "Enter") return;
              event.preventDefault();
              const wrapper = rowRef.current?.closest(".be-table");
              if (index === end) {
                addRow();
                window.setTimeout(
                  () => focusCell(wrapper?.nextElementSibling, column),
                  0,
                );
              } else {
                focusCell(wrapper?.nextElementSibling, column);
              }
            }}
          />
        ))}
      </div>
      <div className="be-tact">
        <button
          type="button"
          aria-label={t("Add row below")}
          title={t("Add row below")}
          onClick={addRow}
        >
          <Plus />
        </button>
        <button
          type="button"
          aria-label={t("Delete row")}
          title={t("Delete row")}
          onClick={removeRow}
        >
          <X />
        </button>
      </div>
      {index === end ? (
        <div className="be-tfoot">
          <button type="button" onClick={addRow}>
            <Plus /> {t("Row")}
          </button>
          <button
            type="button"
            onClick={() => onChange(mapRows((row) => [...row, ""]))}
          >
            <Plus /> {t("Column")}
          </button>
          {columns > 1 ? (
            <button
              type="button"
              onClick={() => onChange(mapRows((row) => row.slice(0, -1)))}
            >
              <Minus /> {t("Column")}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function normalizeBlocks(parsed: Block[]): Block[] {
  return parsed.length > 0 ? parsed : [{ type: "text", text: "" }];
}

/**
 * Editor blok per-baris ala Notion: slash menu (`/`), drag reorder lewat
 * handle ⋮⋮, menu turn-into/duplicate/delete, inline formatting (**bold**,
 * *italic*, `code`, [[link]]), undo/redo (Ctrl+Z / Ctrl+Shift+Z).
 * Syntax tersimpan sebagai markdown ringan di `body`, kompatibel data lama.
 */
export function BlockEditor({
  value,
  onChange,
  placeholder,
  className,
  onOpenLink,
  onOpenUrl,
}: BlockEditorProps) {
  const blocks = useMemo(() => normalizeBlocks(parseBlocks(value)), [value]);
  const [editing, setEditing] = useState<number | null>(null);
  const [editText, setEditText] = useState("");
  const [slashQuery, setSlashQuery] = useState<string | null>(null);
  const [slashIndex, setSlashIndex] = useState(0);
  const [slashUp, setSlashUp] = useState(false);
  const [menuFor, setMenuFor] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<number | null>(null);
  const inputRefs = useRef(new Map<number, HTMLTextAreaElement>());
  const boundaryColumnRef = useRef<{ index: number; column: number } | null>(
    null,
  );
  const dragFrom = useRef<number | null>(null);

  // Undo/redo: snapshot serialized value pada tiap commit.
  const pastRef = useRef<string[]>([]);
  const futureRef = useRef<string[]>([]);

  // Semua mutasi membaca state terbaru lewat ref ini, bukan `blocks` dari
  // render cycle — keystroke berikutnya bisa tiba sebelum parent selesai
  // round-trip, dan membangun dari snapshot basi membatalkan konversi tipe
  // (mis. hasil slash menu hilang lagi saat pengguna lanjut mengetik).
  const committedRef = useRef<Block[]>(blocks);
  // Nilai yang terakhir kita tulis ke parent. Render dengan value basi (state
  // parent belum round-trip) tidak boleh menimpa state sinkron ini — hanya
  // value yang BEDA dari tulisan terakhir berarti perubahan eksternal.
  const lastWrittenRef = useRef(value);
  if (value !== lastWrittenRef.current) {
    committedRef.current = blocks;
    lastWrittenRef.current = value;
  }

  const commit = (next: Block[]) => {
    const serialized = serializeBlocks(next);
    const previous = serializeBlocks(committedRef.current);
    if (serialized === previous) return;
    committedRef.current = next;
    lastWrittenRef.current = serialized;
    // Snapshot pertama memakai body parent apa adanya supaya format impor
    // yang tidak direpresentasikan blok (mis. alignment tabel Markdown) bisa
    // dipulihkan persis. Snapshot berikutnya memakai state editor terakhir,
    // bukan prop `value` yang bisa tertinggal satu render saat mengetik cepat.
    pastRef.current.push(pastRef.current.length === 0 ? value : previous);
    if (pastRef.current.length > 100) pastRef.current.shift();
    futureRef.current = [];
    onChange(serialized);
  };

  // Gambar dari clipboard disimpan ke Files, lalu note menyimpan rujukannya.
  // Tempelan yang juga membawa teks (mis. dari Excel) tetap diperlakukan teks.
  const pasteImage = (event: ClipboardEvent) => {
    const data = event.clipboardData;
    if (data.getData("text/plain")) return;
    const file = Array.from(data.files).find((item) =>
      item.type.startsWith("image/"),
    );
    // Tanpa teks dan tanpa file: tanyakan clipboard sistem, karena sebagian
    // WebView tidak menyertakan gambar di event paste (atau hanya mengiklankan
    // "Files" tanpa isinya).
    if (file) event.preventDefault();
    const at = editingRef.current;
    const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-");
    const extension = file?.type.split("/")[1]?.split("+")[0] || "png";
    const name =
      file?.name && file.name !== "image.png"
        ? file.name
        : `pasted-${stamp}.${extension}`;
    (file
      ? importFile(new File([file], name, { type: file.type }), "Notes")
      : importClipboardImage(name, "Notes")
    )
      .then((asset) => {
        if (!asset) return;
        // Impor selesai belakangan: pakai commit dan ketikan terbaru, bukan
        // closure saat tempel, supaya ketikan sesudahnya tidak membatalkannya.
        const now = editingRef.current;
        // Baris tabel menyimpan selnya sendiri; editText di sana basi.
        if (now !== null && committedRef.current[now]?.type !== "table")
          latestRef.current.flushEdit(now);
        const next = [...committedRef.current];
        const index = Math.min(at ?? next.length - 1, next.length - 1);
        const block: Block = { type: "image", text: imageLine(name, asset.id) };
        // Blok teks kosong yang sedang disunting digantikan gambarnya.
        const empty =
          next[index]?.type === "text" && next[index].text.trim() === "";
        next.splice(empty ? index : index + 1, empty ? 1 : 0, block);
        const after = (empty ? index : index + 1) + 1;
        if (!next[after]) next.push({ type: "text", text: "" });
        latestRef.current.commit(next);
        // Fokus pindah ke blok sesudah gambar supaya ketikan dan tempelan
        // berikutnya tetap masuk ke note.
        const follow = next[after];
        setSlashQuery(null);
        if (["image", "divider", "table"].includes(follow.type)) {
          setEditing(null);
        } else {
          setEditing(after);
          setEditText(follow.text);
        }
      })
      .catch((error) => toast.error(String(error)));
  };

  const undo = () => {
    const previous = pastRef.current.pop();
    if (previous === undefined) return;
    futureRef.current.push(serializeBlocks(committedRef.current));
    committedRef.current = normalizeBlocks(parseBlocks(previous));
    lastWrittenRef.current = previous;
    onChange(previous);
    setEditing(null);
    setSlashQuery(null);
  };

  const redo = () => {
    const nextValue = futureRef.current.pop();
    if (nextValue === undefined) return;
    pastRef.current.push(serializeBlocks(committedRef.current));
    committedRef.current = normalizeBlocks(parseBlocks(nextValue));
    lastWrittenRef.current = nextValue;
    onChange(nextValue);
    setEditing(null);
    setSlashQuery(null);
  };

  const caretTarget = useRef<number | null>(null);
  const editingRef = useRef<number | null>(null);
  editingRef.current = editing;

  // Backend dapat memangkas baris kosong di ujung body — blok yang sedang
  // diedit bisa hilang setelah refresh autosave. Reset editing bila indexnya
  // sudah di luar jangkauan, kalau tidak editor macet (fokus hilang dan
  // addTrailingBlock menolak menambah blok).
  useEffect(() => {
    if (editing !== null && editing >= blocks.length) {
      setEditing(null);
      setSlashQuery(null);
    }
  }, [editing, blocks.length]);

  useEffect(() => {
    if (editing === null) return;
    const input = inputRefs.current.get(editing);
    if (input) {
      input.focus();
      const caret = caretTarget.current ?? input.value.length;
      caretTarget.current = null;
      input.setSelectionRange(caret, caret);
    }
  }, [editing]);

  useEffect(() => {
    if (editing === null) return;
    const input = inputRefs.current.get(editing);
    if (!input) return;
    const resizeInput = () => {
      input.style.height = "0px";
      input.style.height = `${input.scrollHeight}px`;
    };
    resizeInput();
    window.addEventListener("resize", resizeInput);
    return () => window.removeEventListener("resize", resizeInput);
  }, [editing, editText]);

  const startEdit = (index: number) => {
    setMenuFor(null);
    // Slash menu milik blok lama tidak berlaku di blok baru — kalau tidak,
    // Enter bisa menjalankan perintah divider pada blok yang baru dipilih.
    setSlashQuery(null);
    setEditing(index);
    setEditText(blocks[index]?.text ?? "");
  };

  const applyEdit = (index: number, raw: string): Block[] => {
    const next = committedRef.current.map((block, i) =>
      i === index ? { ...block, text: raw } : block,
    );
    const current = next[index];
    const shortcut = detectShortcut(current.type, raw);
    if (shortcut) {
      next[index] =
        current.indent && isListType(shortcut.type)
          ? { ...shortcut, indent: current.indent }
          : shortcut;
    }
    return next;
  };

  const flushEdit = (index: number) => {
    commit(applyEdit(index, editText));
  };

  const latestRef = useRef({ commit, flushEdit });
  latestRef.current = { commit, flushEdit };

  const handleChange = (index: number, raw: string) => {
    setEditText(raw);
    // Slash menu aktif bila teks diawali "/" — query = sisanya. Di blok kode
    // "/" adalah isi kode biasa (mis. komentar //).
    if (raw.startsWith("/") && committedRef.current[index]?.type !== "code") {
      setSlashQuery(raw.slice(1));
      setSlashIndex(0);
      // Dekat tepi bawah jendela, menu dibuka ke atas agar tidak terpotong.
      const box = inputRefs.current.get(index)?.getBoundingClientRect();
      // Ke atas hanya kalau di bawah sempit dan di atas memang lebih lega.
      const below = box ? window.innerHeight - box.bottom : 340;
      setSlashUp(box ? below < 340 && box.top > below : false);
    } else {
      setSlashQuery(null);
    }
    const current = committedRef.current[index];
    const shortcut = current ? detectShortcut(current.type, raw) : null;
    if (shortcut) {
      if (current?.indent && isListType(shortcut.type)) {
        shortcut.indent = current.indent;
      }
      const next = committedRef.current.map((block, i) =>
        i === index ? shortcut : block,
      );
      if (shortcut.type === "divider") {
        // Divider tidak punya input — sisipkan blok teks baru di bawahnya dan
        // pindahkan fokus ke sana, ala Notion. Kalau tidak, editing menggantung
        // di blok tanpa input dan blok baru tidak bisa dibuat.
        next.splice(index + 1, 0, { type: "text", text: "" });
        commit(next);
        setSlashQuery(null);
        setEditing(index + 1);
        setEditText("");
      } else {
        commit(next);
        setEditText(shortcut.text);
      }
    } else {
      const next = committedRef.current.map((block, i) =>
        i === index ? { ...block, text: raw } : block,
      );
      commit(next);
    }
  };

  const filteredSlash = useMemo(() => {
    if (slashQuery === null) return [];
    const query = slashQuery.toLowerCase();
    return SLASH_ITEMS.filter(
      (item) =>
        item.label.toLowerCase().includes(query) ||
        item.keywords.includes(query),
    );
  }, [slashQuery]);

  useEffect(() => {
    setSlashIndex((current) =>
      Math.min(current, Math.max(0, filteredSlash.length - 1)),
    );
  }, [filteredSlash.length]);

  const applySlash = (index: number, item: SlashItem) => {
    const remainder = editText.startsWith("/")
      ? editText.slice(1 + (slashQuery?.length ?? 0)).replace(/^ +/, "")
      : editText;
    const converted: Block =
      item.type === "todo"
        ? {
            type: "todo",
            text: remainder,
            checked: committedRef.current[index]?.checked,
          }
        : { type: item.type, text: remainder };
    const level = committedRef.current[index]?.indent;
    if (level && isListType(item.type)) converted.indent = level;
    const next = committedRef.current.map((block, i) =>
      i === index ? converted : block,
    );
    if (item.type === "table") {
      const empty = tableRow(["", "", ""]);
      next.splice(
        index,
        1,
        { type: "table", text: empty },
        { type: "table", text: empty },
        { type: "table", text: empty },
        { type: "text", text: remainder },
      );
      commit(next);
      setSlashQuery(null);
      setEditing(null);
      return;
    }
    if (item.type === "divider") {
      // Divider tidak punya teks — lanjutkan ke blok baru di bawahnya.
      // Array final dibangun SEBELUM commit tunggal: splice setelah commit
      // mengubah array yang sudah tercatat di ref dan commit kedua selalu di-drop.
      next.splice(index + 1, 0, { type: "text", text: "" });
      commit(next);
      setSlashQuery(null);
      setEditing(index + 1);
      setEditText("");
    } else {
      commit(next);
      setSlashQuery(null);
      setEditText(remainder);
    }
  };

  const insertAfter = (index: number) => {
    const next = applyEdit(index, editText);
    const current = next[index];
    const isList =
      current?.type === "bullet" ||
      current?.type === "todo" ||
      current?.type === "numbered" ||
      current?.type === "code";
    const level = current?.indent ?? 0;
    const carry = level > 0 ? { indent: level } : {};
    // Enter di butir kosong keluar dari daftar: butir menjorok naik satu
    // tingkat dulu, butir paling luar jadi teks biasa.
    if (isList && current.text === "") {
      next[index] =
        level > 0
          ? { ...current, indent: level - 1 }
          : { type: "text", text: "" };
      commit(next);
      setSlashQuery(null);
      return;
    }
    // Baris kode baru mewarisi indentasi baris sebelumnya.
    const indent =
      current?.type === "code" ? (/^\s*/.exec(current.text)?.[0] ?? "") : "";
    // Daftar berlanjut ke baris berikutnya dengan jenis yang sama.
    next.splice(
      index + 1,
      0,
      current?.type === "todo"
        ? { type: "todo", text: "", checked: false, ...carry }
        : current?.type === "code"
          ? { type: "code", text: indent }
          : current?.type === "numbered"
            ? { type: "numbered", text: "", ...carry }
            : isList
              ? { type: "bullet", text: "", ...carry }
              : { type: "text", text: "" },
    );
    commit(next);
    setSlashQuery(null);
    caretTarget.current = indent.length;
    setEditing(index + 1);
    setEditText(indent);
  };

  const removeAt = (index: number) => {
    const filtered = blocks.filter((_, i) => i !== index);
    // Backend menolak body kosong — blok terakhir direset jadi teks kosong,
    // bukan dihapus, agar penghapusan benar-benar tersimpan.
    const next: Block[] =
      filtered.length > 0 ? filtered : [{ type: "text", text: "" }];
    commit(next);
    setMenuFor(null);
    const previous = next[index - 1]?.type;
    // Gambar dan divider tidak punya input; jangan tinggalkan mode edit di sana.
    if (index > 0 && previous !== "image" && previous !== "divider") {
      setEditing(index - 1);
      setEditText(next[index - 1]?.text ?? "");
    } else {
      setEditing(null);
    }
  };

  const duplicateAt = (index: number) => {
    const next = [...blocks];
    next.splice(index + 1, 0, { ...blocks[index] });
    commit(next);
    setMenuFor(null);
  };

  const turnInto = (index: number, type: BlockType) => {
    const converted: Block =
      type === "todo"
        ? { type, text: blocks[index].text, checked: false }
        : { type, text: type === "divider" ? "" : blocks[index].text };
    if (isListType(type) && blocks[index].indent) {
      converted.indent = blocks[index].indent;
    }
    commit(blocks.map((block, i) => (i === index ? converted : block)));
    setMenuFor(null);
    if (editing === index) {
      setEditText(converted.text);
    }
  };

  const toggleTodo = (index: number) => {
    commit(
      blocks.map((block, i) =>
        i === index ? { ...block, checked: !block.checked } : block,
      ),
    );
  };

  const moveBlock = (from: number, to: number) => {
    if (from === to) return;
    const next = [...blocks];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    commit(next);
  };

  const addTrailingBlock = () => {
    // Hanya tolak bila masih benar-benar mengedit blok yang ada — editing
    // yang menunjuk blok hilang (dipangkas backend) tidak boleh menghalangi.
    if (editing !== null && editing < blocks.length) return;
    const next = [...blocks, { type: "text" as const, text: "" }];
    commit(next);
    setEditing(next.length - 1);
    setEditText("");
  };

  const containerRef = useRef<HTMLDivElement>(null);
  const undoRef = useRef(undo);
  undoRef.current = undo;
  const redoRef = useRef(redo);
  redoRef.current = redo;

  // Undo menutup mode edit (fokus hilang dari input) — handler harus tetap
  // menangkap Ctrl+Z berikutnya, jadi dipasang di window dan hanya aktif bila
  // fokus di dalam editor atau tidak di mana-mana (body).
  const visibleBlockText = (block: Block | undefined, text: string) => {
    if (!block || text === "") return "";
    if (block.type === "code") return text;
    return parseInline(text)
      .map((segment) => segment.text)
      .join("");
  };

  const offsetInContent = (
    content: Element,
    node: Node,
    offset: number,
  ): number => {
    try {
      const range = document.createRange();
      range.selectNodeContents(content);
      range.setEnd(node, offset);
      return range.toString().length;
    } catch {
      return 0;
    }
  };

  const selectAllBlocks = () => {
    const rows = Array.from(
      containerRef.current?.querySelectorAll("[data-block-row]") ?? [],
    );
    if (rows.length === 0) return;
    const range = document.createRange();
    range.setStartBefore(rows[0]);
    range.setEndAfter(rows[rows.length - 1]);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);
  };

  const editorSelection = (): {
    startIndex: number;
    endIndex: number;
    startOffset: number;
    endOffset: number;
  } | null => {
    const selection = window.getSelection();
    const container = containerRef.current;
    if (
      !selection ||
      selection.rangeCount === 0 ||
      selection.isCollapsed ||
      !container
    )
      return null;
    const range = selection.getRangeAt(0);
    const rows = Array.from(
      container.querySelectorAll<HTMLElement>("[data-block-row]"),
    ).filter((row) => {
      try {
        return range.intersectsNode(row);
      } catch {
        return false;
      }
    });
    if (rows.length === 0) return null;
    const first = rows[0];
    const last = rows[rows.length - 1];
    const firstContent = first.querySelector("[data-block-content]");
    const lastContent = last.querySelector("[data-block-content]");
    const startIndex = Number(first.dataset.blockIndex);
    const endIndex = Number(last.dataset.blockIndex);
    if (!Number.isInteger(startIndex) || !Number.isInteger(endIndex))
      return null;
    const startOffset =
      firstContent?.contains(range.startContainer) === true
        ? offsetInContent(firstContent, range.startContainer, range.startOffset)
        : 0;
    const endOffset =
      lastContent?.contains(range.endContainer) === true
        ? offsetInContent(lastContent, range.endContainer, range.endOffset)
        : visibleBlockText(
            committedRef.current[endIndex],
            editingRef.current === endIndex
              ? editText
              : (committedRef.current[endIndex]?.text ?? ""),
          ).length;
    if (startIndex === endIndex && startOffset === endOffset) return null;
    return { startIndex, endIndex, startOffset, endOffset };
  };

  // Hapus seleksi lintas-blok ala editor teks biasa. Konten yang dirender
  // adalah teks tampilan, jadi baris batas yang mengandung markdown inline
  // dapat kehilangan penanda formatnya; blok yang tidak tersentuh tetap utuh.
  const eraseSelectedBlocks = (): boolean => {
    const selected = editorSelection();
    const container = containerRef.current;
    if (!selected || !container) return false;
    const structural = (block: Block | undefined) =>
      !block || ["table", "image", "divider"].includes(block.type);
    const textAt = (index: number) => {
      const block = committedRef.current[index];
      return visibleBlockText(
        block,
        editingRef.current === index ? editText : (block?.text ?? ""),
      );
    };
    const startText = textAt(selected.startIndex);
    const endText = textAt(selected.endIndex);
    const prefix = startText.slice(0, selected.startOffset);
    const suffix = endText.slice(selected.endOffset);
    const before = committedRef.current.slice(0, selected.startIndex);
    const after = committedRef.current.slice(selected.endIndex + 1);
    const first = committedRef.current[selected.startIndex];
    const last = committedRef.current[selected.endIndex];
    const kept: Block[] = [];
    if (selected.startIndex === selected.endIndex) {
      if (!structural(first)) {
        const merged = prefix + suffix;
        if (merged !== "") kept.push({ ...first, text: merged } as Block);
      }
    } else if (!structural(first)) {
      const merged = prefix + (structural(last) ? "" : suffix);
      if (merged !== "") kept.push({ ...first, text: merged } as Block);
    } else if (!structural(last) && suffix !== "") {
      kept.push({ ...last, text: suffix } as Block);
    }
    const next = [...before, ...kept, ...after];
    const finalBlocks: Block[] = next.length
      ? next
      : [{ type: "text", text: "" }];
    commit(finalBlocks);
    window.getSelection()?.removeAllRanges();
    setSlashQuery(null);
    setEditing(null);
    return true;
  };

  const copySelectedBlocks = (event: ClipboardEvent) => {
    const selected = editorSelection();
    if (!selected) return;
    const textAt = (index: number) =>
      editingRef.current === index
        ? editText
        : (committedRef.current[index]?.text ?? "");
    const visibleAt = (index: number) => {
      const block = committedRef.current[index];
      return visibleBlockText(
        block,
        editingRef.current === index ? editText : (block?.text ?? ""),
      );
    };
    const boundaryText = (
      index: number,
      startOffset: number,
      endOffset: number,
    ) => {
      const visible = visibleAt(index);
      // Bila batas seleksi memang mencakup seluruh blok, pakai sumber
      // Markdown mentah supaya link/format tidak rontok. Pemotongan parsial
      // memakai teks tampilan karena offset DOM juga teks tampilan.
      if (startOffset === 0 && endOffset === visible.length)
        return textAt(index);
      return visible.slice(startOffset, endOffset);
    };
    const lineAt = (index: number, text: string) => {
      const block = committedRef.current[index];
      if (!block) return text;
      if (["table", "image", "divider"].includes(block.type))
        return lineFor(block);
      return lineFor({ ...block, text });
    };
    let copied = "";
    if (selected.startIndex === selected.endIndex) {
      copied = visibleAt(selected.startIndex).slice(
        selected.startOffset,
        selected.endOffset,
      );
    } else {
      const lines = [
        lineAt(
          selected.startIndex,
          boundaryText(
            selected.startIndex,
            selected.startOffset,
            visibleAt(selected.startIndex).length,
          ),
        ),
      ];
      for (
        let index = selected.startIndex + 1;
        index < selected.endIndex;
        index += 1
      ) {
        lines.push(lineAt(index, textAt(index)));
      }
      lines.push(
        lineAt(
          selected.endIndex,
          boundaryText(selected.endIndex, 0, selected.endOffset),
        ),
      );
      copied = lines.join("\n");
    }
    if (!copied) return;
    event.preventDefault();
    event.clipboardData.setData("text/plain", copied);
  };

  const selectAllRef = useRef(selectAllBlocks);
  selectAllRef.current = selectAllBlocks;
  const eraseSelectionRef = useRef(eraseSelectedBlocks);
  eraseSelectionRef.current = eraseSelectedBlocks;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      const active = document.activeElement;
      const inside =
        active !== null && containerRef.current?.contains(active) === true;
      const nowhere = active === document.body || active === null;

      if (
        (event.ctrlKey || event.metaKey) &&
        key === "a" &&
        (inside || nowhere)
      ) {
        const input =
          (active instanceof HTMLInputElement ||
            active instanceof HTMLTextAreaElement) &&
          containerRef.current?.contains(active)
            ? active
            : null;
        // Seperti Notion: Ctrl+A pertama memilih input aktif, Ctrl+A kedua
        // memilih seluruh note. Input kosong langsung memilih seluruh note.
        const inputAlreadyAll = input
          ? input.value === "" ||
            (input.selectionStart === 0 &&
              input.selectionEnd === input.value.length)
          : true;
        if (inputAlreadyAll) {
          event.preventDefault();
          selectAllRef.current();
        }
        return;
      }

      if (
        (event.key === "Backspace" || event.key === "Delete") &&
        editingRef.current === null &&
        (inside || nowhere) &&
        eraseSelectionRef.current()
      ) {
        event.preventDefault();
        return;
      }

      if (!(event.ctrlKey || event.metaKey)) return;
      if (key !== "z" && key !== "y") return;
      if (!inside && !nowhere) return;
      event.preventDefault();
      if (key === "z" && event.shiftKey) redoRef.current();
      else if (key === "z") undoRef.current();
      else redoRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div
      ref={containerRef}
      onPaste={pasteImage}
      onCopy={copySelectedBlocks}
      className={cn(
        "rounded-md border border-input bg-transparent px-3 py-2",
        className,
      )}
    >
      {blocks.map((block, index) => {
        const isEditing = editing === index;
        const isDivider = block.type === "divider";
        const image = block.type === "image" ? imageRef(block.text) : null;
        return (
          // biome-ignore lint/a11y/noStaticElementInteractions: drop target drag reorder
          <div
            // biome-ignore lint/suspicious/noArrayIndexKey: blok adalah baris teks posisional
            key={index}
            data-block-row
            data-block-index={index}
            className={cn(
              "group relative flex items-start gap-1.5 rounded px-1 py-0.5",
              block.type === "h1" && "mt-2",
              (block.type === "h2" || block.type === "h3") && "mt-1.5",
              block.type === "quote" && "be-quote",
              block.type === "callout" && "be-callout",
              block.type === "code" && "be-code",
              block.type === "table" && "be-table",
              block.type === "table" &&
                blocks[index - 1]?.type !== "table" &&
                "be-table-head",
              block.type === "code" &&
                blocks[index - 1]?.type !== "code" &&
                "be-code-first",
              block.type === "code" &&
                blocks[index + 1]?.type !== "code" &&
                "be-code-last",
              dropTarget === index &&
                "before:absolute before:inset-x-0 before:-top-0.5 before:h-0.5 before:rounded before:bg-amber-400 before:content-['']",
            )}
            style={
              block.indent && isListType(block.type)
                ? { marginLeft: block.indent * 24 }
                : undefined
            }
            onDragOver={(event) => {
              if (dragFrom.current === null) return;
              event.preventDefault();
              setDropTarget(index);
            }}
            onDrop={(event) => {
              event.preventDefault();
              if (dragFrom.current !== null) moveBlock(dragFrom.current, index);
              dragFrom.current = null;
              setDropTarget(null);
            }}
            onDragLeave={() => {
              if (dropTarget === index) setDropTarget(null);
            }}
          >
            <button
              type="button"
              aria-label={t("Block menu")}
              draggable
              onDragStart={(event) => {
                dragFrom.current = index;
                event.dataTransfer.setData("text/plain", String(index));
                event.dataTransfer.effectAllowed = "move";
              }}
              onDragEnd={() => {
                dragFrom.current = null;
                setDropTarget(null);
              }}
              onClick={() => setMenuFor(menuFor === index ? null : index)}
              className="mt-1 shrink-0 cursor-grab rounded p-0.5 text-muted-foreground/0 transition-colors hover:bg-muted group-hover:text-muted-foreground/50 active:cursor-grabbing"
            >
              <GripVertical className="size-3.5" />
            </button>

            {menuFor === index ? (
              <div className="absolute left-6 top-7 z-30 w-48 overflow-hidden rounded-md border border-border bg-popover shadow-lg">
                {image ? null : (
                  <div className="px-2.5 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
                    {t("Turn into")}
                  </div>
                )}
                {TURN_INTO_TYPES.filter(
                  (type) => !image && type !== block.type,
                ).map((type) => (
                  <button
                    key={type}
                    type="button"
                    onClick={() => turnInto(index, type)}
                    className="flex w-full items-center gap-2 px-2.5 py-1 text-left text-[12px] hover:bg-muted"
                  >
                    {labelFor(type)}
                  </button>
                ))}
                <div className="my-1 border-t border-border" />
                <button
                  type="button"
                  onClick={() => duplicateAt(index)}
                  className="flex w-full items-center gap-2 px-2.5 py-1 text-left text-[12px] hover:bg-muted"
                >
                  <Copy className="size-3.5" /> {t("Duplicate")}
                </button>
                <button
                  type="button"
                  onClick={() => removeAt(index)}
                  className="flex w-full items-center gap-2 px-2.5 py-1 pb-2 text-left text-[12px] text-red-400 hover:bg-muted"
                >
                  <Trash2 className="size-3.5" /> {t("Delete")}
                </button>
              </div>
            ) : null}

            {block.type === "code" && blocks[index - 1]?.type !== "code" ? (
              <span className="be-lang" aria-hidden>
                {codeLanguage(blocks, index)}
              </span>
            ) : null}
            {block.type === "todo" ? (
              <button
                type="button"
                aria-label={block.checked ? t("Not done") : t("Done")}
                onClick={() => toggleTodo(index)}
                className={cn("cb be-cb", block.checked && "done")}
              >
                {block.checked ? <Check className="size-3" /> : null}
              </button>
            ) : block.type === "bullet" ? (
              <span className="mt-[11px] size-1.5 shrink-0 rounded-full bg-foreground/70" />
            ) : block.type === "numbered" ? (
              <span className="be-num">{numberAt(blocks, index)}.</span>
            ) : block.type === "callout" ? (
              <span className="be-callout-ic" aria-hidden>
                💡
              </span>
            ) : null}

            {block.type === "table" ? (
              <TableRowEditor blocks={blocks} index={index} onChange={commit} />
            ) : image ? (
              <NoteImage fileId={image.fileId} name={image.name} />
            ) : isDivider ? (
              // Divider tidak punya teks — tidak masuk mode edit (input akan
              // membuang ketikan karena lineFor tidak menyimpan teks divider).
              // Hapus/ubah lewat menu handle ⋮⋮.
              <div aria-hidden className="flex w-full items-center py-1.5">
                <span className="h-px w-full bg-border" />
              </div>
            ) : isEditing ? (
              <div className="relative w-full">
                <textarea
                  rows={1}
                  ref={(node) => {
                    if (node) inputRefs.current.set(index, node);
                    else inputRefs.current.delete(index);
                  }}
                  value={editText}
                  onChange={(event) => handleChange(index, event.target.value)}
                  onBlur={() => {
                    // Tunda sedikit agar klik item slash/menu sempat terproses.
                    window.setTimeout(() => {
                      // Bila pengguna sudah pindah ke blok lain, editText kini
                      // milik blok baru — flush/clear hanya bila masih di blok ini.
                      if (editingRef.current !== index) return;
                      flushEdit(index);
                      setEditing(null);
                      setSlashQuery(null);
                    }, 150);
                  }}
                  onPaste={(event) => {
                    const pasted = event.clipboardData.getData("text/plain");
                    if (!pasted.includes("\n")) return;
                    event.preventDefault();
                    const input = event.currentTarget;
                    const start = input.selectionStart ?? editText.length;
                    const end = input.selectionEnd ?? editText.length;
                    const before = editText.slice(0, start);
                    const after = editText.slice(end);
                    const pastedLines = pasted.split(/\r?\n/);
                    // Di blok kode, angka di awal baris adalah isi kode.
                    const lines =
                      committedRef.current[index]?.type === "code"
                        ? pastedLines
                        : normalizeOrdered(pastedLines);
                    const next = applyEdit(index, before + lines[0]);
                    // Parse dari baris MENTAH: baris terakhir digabung dengan
                    // sisa teks SEBELUM di-parse. Versi lama me-parse ulang teks
                    // yang sudah di-strip — prefix markdown baris terakhir
                    // (## / - [ ]) hilang permanen.
                    const rawLines = lines.slice(1);
                    // Di dalam blok kode, tempelan tetap kode apa adanya
                    // (tanpa menafsirkan "# " atau "- " sebagai markdown).
                    const asBlock = (line: string): Block =>
                      next[index]?.type === "code"
                        ? { type: "code", text: line.replace(/\r$/, "") }
                        : parseLine(line);
                    const inserted: Block[] = rawLines
                      .slice(0, -1)
                      .map((line) => asBlock(line));
                    if (rawLines.length > 0) {
                      inserted.push(
                        asBlock(rawLines[rawLines.length - 1] + after),
                      );
                    }
                    // Baris pemisah header tabel Markdown bukan baris data.
                    // Baris pertama tempelan bisa jadi header tabelnya.
                    if (next[index]?.type === "text") {
                      const first = parseLine(next[index].text);
                      if (first.type === "table") next[index] = first;
                    }
                    // Baris pemisah tepat di bawah header bukan baris data.
                    // Tempelan bisa memuat lebih dari satu tabel.
                    const kept = next.slice(0, index + 1);
                    const base = kept.length;
                    const isHeader = (at: number) =>
                      kept[at]?.type === "table" &&
                      kept[at - 1]?.type !== "table";
                    // Hanya satu baris tepat di bawah header yang dibuang.
                    let afterHeader = isHeader(kept.length - 1);
                    for (const block of inserted) {
                      if (
                        afterHeader &&
                        block.type === "table" &&
                        isTableSeparator(block.text)
                      ) {
                        afterHeader = false;
                        continue;
                      }
                      kept.push(block);
                      afterHeader = isHeader(kept.length - 1);
                    }
                    inserted.splice(0, inserted.length, ...kept.slice(base));
                    // Paste berakhir divider → tambahkan blok teks lanjutan,
                    // karena divider tidak punya input untuk difokuskan.
                    if (inserted[inserted.length - 1]?.type === "divider") {
                      inserted.push({ type: "text", text: "" });
                    }
                    next.splice(index + 1, 0, ...inserted);
                    commit(next);
                    const target = index + inserted.length;
                    // Caret tepat setelah konten yang ditempel, sebelum teks
                    // yang dipertahankan di ujung blok.
                    caretTarget.current = Math.max(
                      0,
                      (next[target]?.text ?? "").length - after.length,
                    );
                    // Baris tabel punya input per sel, bukan mode edit blok.
                    setEditing(next[target]?.type === "table" ? null : target);
                    setEditText(next[target]?.text ?? "");
                  }}
                  onKeyDown={(event) => {
                    if (
                      (event.ctrlKey || event.metaKey) &&
                      event.key.toLowerCase() === "a"
                    ) {
                      const input = event.currentTarget;
                      const alreadyAll =
                        input.value === "" ||
                        (input.selectionStart === 0 &&
                          input.selectionEnd === input.value.length);
                      event.preventDefault();
                      event.stopPropagation();
                      if (alreadyAll) selectAllBlocks();
                      else input.setSelectionRange(0, input.value.length);
                      return;
                    }
                    if (
                      (event.key === "Backspace" || event.key === "Delete") &&
                      eraseSelectedBlocks()
                    ) {
                      event.preventDefault();
                      return;
                    }
                    if (
                      slashQuery !== null &&
                      editText.startsWith("/") &&
                      filteredSlash.length > 0
                    ) {
                      if (event.key === "ArrowDown") {
                        event.preventDefault();
                        setSlashIndex((slashIndex + 1) % filteredSlash.length);
                        return;
                      }
                      if (event.key === "ArrowUp") {
                        event.preventDefault();
                        setSlashIndex(
                          (slashIndex - 1 + filteredSlash.length) %
                            filteredSlash.length,
                        );
                        return;
                      }
                      if (event.key === "Enter" || event.key === "Tab") {
                        event.preventDefault();
                        applySlash(
                          index,
                          filteredSlash[slashIndex] ?? filteredSlash[0],
                        );
                        return;
                      }
                      if (event.key === "Escape") {
                        setSlashQuery(null);
                        return;
                      }
                    }
                    if (
                      (event.key === "ArrowUp" || event.key === "ArrowDown") &&
                      !event.shiftKey &&
                      !event.altKey &&
                      !event.ctrlKey &&
                      !event.metaKey
                    ) {
                      const step = event.key === "ArrowUp" ? -1 : 1;
                      let target = index + step;
                      while (
                        blocks[target]?.type === "divider" ||
                        blocks[target]?.type === "image"
                      )
                        target += step;
                      if (!blocks[target]) return;
                      const input = event.currentTarget;
                      const column = input.selectionStart ?? editText.length;
                      const moveToTarget = (targetColumn = column) => {
                        flushEdit(index);
                        const text = committedRef.current[target]?.text ?? "";
                        caretTarget.current = Math.min(
                          targetColumn,
                          text.length,
                        );
                        setSlashQuery(null);
                        setEditing(target);
                        setEditText(text);
                      };
                      const lineHeight =
                        Number.parseFloat(
                          window.getComputedStyle(input).lineHeight,
                        ) || 28;
                      const wrapped = input.scrollHeight > lineHeight * 1.5;
                      if (wrapped) {
                        const start = input.selectionStart ?? 0;
                        const end = input.selectionEnd ?? start;
                        window.setTimeout(() => {
                          const activeInput = inputRefs.current.get(index);
                          if (editingRef.current !== index || !activeInput)
                            return;
                          const nextStart = activeInput.selectionStart ?? 0;
                          const nextEnd = activeInput.selectionEnd ?? nextStart;
                          const unchanged =
                            nextStart === start && nextEnd === end;
                          const atBoundary =
                            event.key === "ArrowUp"
                              ? nextStart === 0
                              : nextEnd === activeInput.value.length;
                          if (!unchanged) {
                            boundaryColumnRef.current = atBoundary
                              ? { index, column }
                              : null;
                            return;
                          }
                          const pending = boundaryColumnRef.current;
                          boundaryColumnRef.current = null;
                          moveToTarget(
                            pending?.index === index ? pending.column : column,
                          );
                        }, 0);
                        return;
                      }
                      event.preventDefault();
                      moveToTarget();
                      return;
                    }
                    if (event.key === "Tab" && isListType(block.type)) {
                      event.preventDefault();
                      const level = block.indent ?? 0;
                      const previous = blocks[index - 1];
                      // Paling dalam satu tingkat di bawah butir sebelumnya.
                      const limit =
                        previous && isListType(previous.type)
                          ? Math.min(MAX_INDENT, (previous.indent ?? 0) + 1)
                          : 0;
                      const target = event.shiftKey
                        ? Math.max(0, level - 1)
                        : Math.min(limit, level + 1);
                      if (target !== level) {
                        commit(
                          applyEdit(index, editText).map((item, i) =>
                            i === index ? { ...item, indent: target } : item,
                          ),
                        );
                      }
                      return;
                    }
                    const wrap =
                      (event.ctrlKey || event.metaKey) && block.type !== "code"
                        ? event.shiftKey
                          ? { s: "~~", x: "~~" }[event.key.toLowerCase()]
                          : { b: "**", i: "*", e: "`" }[event.key.toLowerCase()]
                        : undefined;
                    if (wrap) {
                      event.preventDefault();
                      const input = event.currentTarget;
                      const start = input.selectionStart ?? 0;
                      const end = input.selectionEnd ?? start;
                      handleChange(
                        index,
                        `${editText.slice(0, start)}${wrap}${editText.slice(start, end)}${wrap}${editText.slice(end)}`,
                      );
                      window.requestAnimationFrame(() =>
                        input.setSelectionRange(
                          start + wrap.length,
                          end + wrap.length,
                        ),
                      );
                      return;
                    }
                    if (event.key === "Tab" && block.type === "code") {
                      event.preventDefault();
                      const input = event.currentTarget;
                      const at = input.selectionStart ?? editText.length;
                      handleChange(
                        index,
                        `${editText.slice(0, at)}  ${editText.slice(at)}`,
                      );
                      window.requestAnimationFrame(() =>
                        input.setSelectionRange(at + 2, at + 2),
                      );
                      return;
                    }
                    if (event.key === "Enter") {
                      event.preventDefault();
                      insertAfter(index);
                    } else if (
                      event.key === "Backspace" &&
                      event.currentTarget.selectionStart === 0 &&
                      event.currentTarget.selectionEnd === 0 &&
                      block.type !== "text" &&
                      block.type !== "code"
                    ) {
                      // Backspace di awal baris melepas format dulu (bullet,
                      // to-do, heading): butir menjorok naik satu tingkat,
                      // sisanya jadi teks biasa. Teksnya tetap.
                      event.preventDefault();
                      const level = block.indent ?? 0;
                      const next = applyEdit(index, editText);
                      next[index] =
                        level > 0
                          ? { ...next[index], indent: level - 1 }
                          : { type: "text", text: editText };
                      commit(next);
                      setSlashQuery(null);
                    } else if (event.key === "Backspace" && editText === "") {
                      event.preventDefault();
                      removeAt(index);
                    } else if (event.key === "Escape") {
                      setEditing(null);
                    }
                  }}
                  placeholder={
                    block.type === "todo"
                      ? "To-do"
                      : t("Type '/' for commands…")
                  }
                  className={cn(
                    "w-full resize-none overflow-hidden bg-transparent leading-7 outline-none placeholder:text-muted-foreground/50",
                    block.type === "code" && "whitespace-pre-wrap",
                    textSize[block.type],
                  )}
                />
                {slashQuery !== null && filteredSlash.length > 0 ? (
                  <div className={cn("pop be-slash", slashUp && "up")}>
                    <div className="eyebrow" style={{ padding: "6px 8px" }}>
                      {t("Basic blocks")}
                    </div>
                    {filteredSlash.map((item, itemIndex) => (
                      <button
                        key={item.type}
                        type="button"
                        onMouseDown={(event) => {
                          event.preventDefault();
                          applySlash(index, item);
                        }}
                        onMouseEnter={() => setSlashIndex(itemIndex)}
                        ref={
                          itemIndex === slashIndex
                            ? (node) =>
                                node?.scrollIntoView({ block: "nearest" })
                            : undefined
                        }
                        className={cn("mi", itemIndex === slashIndex && "on")}
                      >
                        <span className="pg-ic">{item.icon}</span>
                        <span className="grow">{item.label}</span>
                        <span className="note trunc">{item.hint}</span>
                      </button>
                    ))}
                  </div>
                ) : null}
              </div>
            ) : (
              // biome-ignore lint/a11y/useSemanticElements: teks harus bisa diseleksi lintas blok; button native menghalangi seleksi
              <div
                role="button"
                tabIndex={0}
                data-block-content={index}
                onClick={() => {
                  const selection = window.getSelection();
                  if (selection && !selection.isCollapsed) return;
                  startEdit(index);
                }}
                onKeyDown={(event) => {
                  if (event.key !== "Enter" && event.key !== " ") return;
                  event.preventDefault();
                  startEdit(index);
                }}
                className={cn(
                  "be-view w-full cursor-text text-left leading-7",
                  textSize[block.type],
                  block.type === "todo" &&
                    block.checked &&
                    "text-muted-foreground line-through",
                  !block.text && "text-muted-foreground/50",
                )}
              >
                {block.type === "code" ? (
                  block.text || "\u00a0"
                ) : block.text ? (
                  <InlineText
                    text={block.text}
                    onOpenLink={onOpenLink}
                    onOpenUrl={onOpenUrl}
                  />
                ) : block.type === "todo" ? (
                  t("Empty to-do")
                ) : index === 0 && blocks.length === 1 && placeholder ? (
                  placeholder
                ) : (
                  // Baris kosong tetap kosong; petunjuk hanya di baris aktif.
                  "\u00a0"
                )}
              </div>
            )}
          </div>
        );
      })}

      {blocks.length > 0 ? (
        <button
          type="button"
          onClick={addTrailingBlock}
          className="flex h-6 w-full cursor-text items-center gap-1 text-left text-[11px] text-muted-foreground/0 transition-colors hover:text-muted-foreground/70"
        >
          <Link2 className="size-3" />{" "}
          {t("+ new block. Type “/” for the command menu")}
        </button>
      ) : null}
    </div>
  );
}

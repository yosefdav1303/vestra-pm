import { Check, GripVertical } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  type Block,
  detectShortcut,
  parseBlocks,
  parseLine,
  serializeBlocks,
} from "@/renderer/lib/blocks";
import { cn } from "@/renderer/lib/utils";

interface BlockEditorProps {
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  className?: string;
}

const textSize: Record<Block["type"], string> = {
  h1: "text-[21px] font-extrabold tracking-tight",
  h2: "text-[17px] font-bold tracking-tight",
  h3: "text-[14.5px] font-bold",
  todo: "text-[13px]",
  bullet: "text-[13px]",
  quote: "text-[13px] italic text-muted-foreground",
  text: "text-[13px]",
};

/**
 * Editor blok per-baris ala Notion. Baris dirender sesuai tipenya; klik untuk
 * mengedit, Enter membuat blok baru, Backspace di blok kosong menghapusnya.
 * Checkbox todo bisa diklik langsung tanpa masuk mode edit. Syntax tersimpan
 * sebagai markdown ringan di `body`, jadi kompatibel dengan data lama.
 */
export function BlockEditor({
  value,
  onChange,
  placeholder,
  className,
}: BlockEditorProps) {
  const blocks = useMemo(() => {
    const parsed = parseBlocks(value);
    return parsed.length > 0 ? parsed : [{ type: "text" as const, text: "" }];
  }, [value]);
  const [editing, setEditing] = useState<number | null>(null);
  const [editText, setEditText] = useState("");
  const inputRefs = useRef(new Map<number, HTMLInputElement>());

  const commit = (next: Block[]) => onChange(serializeBlocks(next));

  const caretTarget = useRef<number | null>(null);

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

  const startEdit = (index: number) => {
    setEditing(index);
    setEditText(blocks[index]?.text ?? "");
  };

  const applyEdit = (index: number, raw: string): Block[] => {
    const next = blocks.map((block, i) =>
      i === index ? { ...block, text: raw } : block,
    );
    const current = next[index];
    const shortcut = detectShortcut(current.type, raw);
    if (shortcut) next[index] = shortcut;
    return next;
  };

  const flushEdit = (index: number) => {
    commit(applyEdit(index, editText));
  };

  const handleChange = (index: number, raw: string) => {
    setEditText(raw);
    const current = blocks[index];
    const shortcut = current ? detectShortcut(current.type, raw) : null;
    if (shortcut) {
      const next = blocks.map((block, i) => (i === index ? shortcut : block));
      commit(next);
      setEditText(shortcut.text);
    } else {
      const next = blocks.map((block, i) =>
        i === index ? { ...block, text: raw } : block,
      );
      commit(next);
    }
  };

  const insertAfter = (index: number) => {
    const next = applyEdit(index, editText);
    next.splice(index + 1, 0, { type: "text", text: "" });
    commit(next);
    setEditing(index + 1);
    setEditText("");
  };

  const removeAt = (index: number) => {
    const next = blocks.filter((_, i) => i !== index);
    commit(next);
    if (index > 0) {
      setEditing(index - 1);
      setEditText(next[index - 1]?.text ?? "");
    } else {
      setEditing(null);
    }
  };

  const toggleTodo = (index: number) => {
    commit(
      blocks.map((block, i) =>
        i === index ? { ...block, checked: !block.checked } : block,
      ),
    );
  };

  const addTrailingBlock = () => {
    if (editing !== null) return;
    const next = [...blocks, { type: "text" as const, text: "" }];
    commit(next);
    setEditing(next.length - 1);
    setEditText("");
  };

  return (
    <div
      className={cn(
        "rounded-md border border-input bg-transparent px-3 py-2",
        className,
      )}
    >
      {blocks.map((block, index) => {
        const isEditing = editing === index;
        return (
          <div
            // biome-ignore lint/suspicious/noArrayIndexKey: blok adalah baris teks posisional
            key={index}
            className={cn(
              "group flex items-start gap-1.5 rounded px-1 py-0.5",
              block.type === "h1" && "mt-2",
              (block.type === "h2" || block.type === "h3") && "mt-1.5",
              block.type === "quote" && "border-l-2 border-border pl-2",
            )}
          >
            <GripVertical className="mt-1.5 size-3.5 shrink-0 text-muted-foreground/0 transition-colors group-hover:text-muted-foreground/50" />

            {block.type === "todo" ? (
              <button
                type="button"
                aria-label={block.checked ? "Belum selesai" : "Selesai"}
                onClick={() => toggleTodo(index)}
                className={cn(
                  "mt-1 grid size-4 shrink-0 place-items-center rounded border transition-colors",
                  block.checked
                    ? "border-emerald-500 bg-emerald-500 text-background"
                    : "border-muted-foreground/50 hover:border-foreground",
                )}
              >
                {block.checked ? <Check className="size-3" /> : null}
              </button>
            ) : block.type === "bullet" ? (
              <span className="mt-[9px] size-1.5 shrink-0 rounded-full bg-foreground/70" />
            ) : null}

            {isEditing ? (
              <input
                ref={(node) => {
                  if (node) inputRefs.current.set(index, node);
                  else inputRefs.current.delete(index);
                }}
                value={editText}
                onChange={(event) => handleChange(index, event.target.value)}
                onBlur={() => {
                  flushEdit(index);
                  setEditing(null);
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
                  const lines = pasted.split(/\r?\n/);
                  const next = applyEdit(index, before + lines[0]);
                  const inserted = lines
                    .slice(1)
                    .map((line) => parseLine(line));
                  if (inserted.length > 0) {
                    // Gabungkan sisa teks lalu parse ulang, agar prefix markdown
                    // yang terbentuk tidak tersimpan sebagai teks literal.
                    const lastIndex = inserted.length - 1;
                    const combined = inserted[lastIndex].text + after;
                    inserted[lastIndex] = parseLine(combined);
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
                  setEditing(target);
                  setEditText(next[target]?.text ?? "");
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    insertAfter(index);
                  } else if (event.key === "Backspace" && editText === "") {
                    event.preventDefault();
                    removeAt(index);
                  } else if (event.key === "Escape") {
                    setEditing(null);
                  }
                }}
                placeholder={block.type === "todo" ? "To-do" : "Ketik blok…"}
                className={cn(
                  "w-full bg-transparent leading-7 outline-none placeholder:text-muted-foreground/50",
                  textSize[block.type],
                )}
              />
            ) : (
              <button
                type="button"
                onClick={() => startEdit(index)}
                className={cn(
                  "w-full cursor-text text-left leading-7",
                  textSize[block.type],
                  block.type === "todo" &&
                    block.checked &&
                    "text-muted-foreground line-through",
                  !block.text && "text-muted-foreground/50",
                )}
              >
                {block.text ||
                  (block.type === "todo"
                    ? "To-do kosong"
                    : index === 0 && blocks.length === 1 && placeholder
                      ? placeholder
                      : "Ketik untuk mengisi…")}
              </button>
            )}
          </div>
        );
      })}

      {blocks.length > 0 ? (
        <button
          type="button"
          onClick={addTrailingBlock}
          className="block h-6 w-full cursor-text text-left text-[11px] text-muted-foreground/0 transition-colors hover:text-muted-foreground/70"
        >
          + blok baru — coba “# ”, “- ”, “[] ”, atau “&gt; ”
        </button>
      ) : null}
    </div>
  );
}

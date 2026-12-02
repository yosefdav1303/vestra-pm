import { Check, ChevronDown, Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  useCanvases,
  useCreateCanvas,
  useDeleteCanvas,
  useRenameCanvas,
} from "@/renderer/hooks/use-canvas";
import { plural, t } from "@/renderer/lib/i18n";
import { cn } from "@/renderer/lib/utils";

/** Pemilih canvas di pojok kiri atas: pindah, buat, ganti nama, hapus. */
export function CanvasSwitcher({
  activeId,
  onSelect,
}: {
  activeId: number;
  onSelect: (id: number) => void;
}) {
  const canvases = useCanvases();
  const createCanvas = useCreateCanvas();
  const renameCanvas = useRenameCanvas();
  const deleteCanvas = useDeleteCanvas();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<{
    id: number | null;
    name: string;
  } | null>(null);
  const [confirmId, setConfirmId] = useState<number | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);

  const list = canvases.data ?? [];
  const active = list.find((canvas) => canvas.id === activeId);

  // Canvas aktif yang sudah dihapus kembali ke canvas utama.
  useEffect(() => {
    if (canvases.data && !active) onSelect(1);
  }, [canvases.data, active, onSelect]);

  useEffect(() => {
    if (!open) {
      setDraft(null);
      setConfirmId(null);
      return;
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    const onPointer = (event: PointerEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer);
    };
  }, [open]);

  const submitDraft = () => {
    if (!draft) return;
    const name = draft.name.trim();
    if (!name) return;
    if (draft.id === null) {
      createCanvas.mutate(name, {
        onSuccess: (canvas) => {
          onSelect(canvas.id);
          setOpen(false);
        },
      });
    } else {
      renameCanvas.mutate({ id: draft.id, name });
    }
    setDraft(null);
  };

  return (
    <div
      ref={rootRef}
      className="cv-switch"
      onPointerDown={(event) => event.stopPropagation()}
    >
      <button
        type="button"
        className="pop row cv-switch-btn"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <b className="trunc">{active?.name ?? t("Main canvas")}</b>
        <ChevronDown />
      </button>
      {open ? (
        <div className="pop cv-switch-menu" role="menu">
          {list.map((canvas) =>
            draft?.id === canvas.id ? (
              <input
                key={canvas.id}
                className="inp"
                // biome-ignore lint/a11y/noAutofocus: input muncul atas aksi pengguna
                autoFocus
                value={draft.name}
                aria-label={t("Canvas name")}
                onChange={(event) =>
                  setDraft({ id: canvas.id, name: event.target.value })
                }
                onKeyDown={(event) => {
                  if (event.key === "Enter") submitDraft();
                  if (event.key === "Escape") setDraft(null);
                }}
                onBlur={submitDraft}
              />
            ) : confirmId === canvas.id ? (
              <div key={canvas.id} className="row cv-switch-confirm">
                <span className="grow sm2">
                  {t(
                    "Delete this canvas and its {0}?",
                    `${canvas.items} ${plural(canvas.items, "item")}`,
                  )}
                </span>
                <button
                  type="button"
                  className="bt"
                  onClick={() => setConfirmId(null)}
                >
                  {t("Cancel")}
                </button>
                <button
                  type="button"
                  className="bt danger"
                  onClick={() => {
                    deleteCanvas.mutate(canvas.id);
                    if (canvas.id === activeId) onSelect(1);
                    setConfirmId(null);
                  }}
                >
                  {t("Delete")}
                </button>
              </div>
            ) : (
              <div
                key={canvas.id}
                className={cn(
                  "mi cv-switch-row",
                  canvas.id === activeId && "on",
                )}
              >
                <button
                  type="button"
                  role="menuitem"
                  className="row grow cv-switch-open"
                  onClick={() => {
                    onSelect(canvas.id);
                    setOpen(false);
                  }}
                >
                  <span className="cv-switch-check">
                    {canvas.id === activeId ? <Check /> : null}
                  </span>
                  <span className="grow trunc">{canvas.name}</span>
                  <span className="note">{canvas.items}</span>
                </button>
                <button
                  type="button"
                  className="ib"
                  aria-label={t("Rename {0}", canvas.name)}
                  onClick={() => setDraft({ id: canvas.id, name: canvas.name })}
                >
                  <Pencil />
                </button>
                {canvas.id !== 1 ? (
                  <button
                    type="button"
                    className="ib"
                    aria-label={t("Delete {0}", canvas.name)}
                    onClick={() => setConfirmId(canvas.id)}
                  >
                    <Trash2 />
                  </button>
                ) : null}
              </div>
            ),
          )}
          <div className="ctx-sep" />
          {draft?.id === null ? (
            <input
              className="inp"
              // biome-ignore lint/a11y/noAutofocus: input muncul atas aksi pengguna
              autoFocus
              value={draft.name}
              placeholder={t("Canvas name")}
              aria-label={t("Canvas name")}
              onChange={(event) =>
                setDraft({ id: null, name: event.target.value })
              }
              onKeyDown={(event) => {
                if (event.key === "Enter") submitDraft();
                if (event.key === "Escape") setDraft(null);
              }}
            />
          ) : (
            <button
              type="button"
              role="menuitem"
              className="mi"
              onClick={() => setDraft({ id: null, name: "" })}
            >
              <Plus /> {t("New canvas")}
            </button>
          )}
        </div>
      ) : null}
    </div>
  );
}

import { ChevronRight, FileText, Plus, Star } from "lucide-react";
import { useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useNotes } from "@/renderer/hooks/use-notes";
import { noteTree } from "@/renderer/lib/notes-tree";
import { cn } from "@/renderer/lib/utils";

const heading =
  "px-2 text-[9.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground";

/** Favorit dan pohon halaman (note bersarang) di sidebar. */
export function SidebarPages() {
  const notes = useNotes();
  const navigate = useNavigate();
  const location = useLocation();
  const [open, setOpen] = useState<Set<number>>(new Set());

  const active = useMemo(
    () => (notes.data ?? []).filter((note) => note.folder !== "Archive"),
    [notes.data],
  );
  const tree = useMemo(() => noteTree(active), [active]);
  const parents = useMemo(
    () =>
      new Set(
        active
          .map((note) => note.parentId)
          .filter((id): id is number => id !== null),
      ),
    [active],
  );
  const favorites = active.filter((note) => note.favorite);
  const currentId =
    location.pathname === "/notes"
      ? Number(new URLSearchParams(location.search).get("note") ?? 0)
      : 0;

  // Baris tampil hanya bila semua leluhurnya terbuka.
  const rows = useMemo(() => {
    const out: typeof tree = [];
    let hiddenBelow: number | null = null;
    for (const row of tree) {
      if (hiddenBelow !== null && row.depth > hiddenBelow) continue;
      hiddenBelow = null;
      out.push(row);
      if (parents.has(row.note.id) && !open.has(row.note.id)) {
        hiddenBelow = row.depth;
      }
    }
    return out;
  }, [tree, parents, open]);

  const toggle = (id: number) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const item =
    "flex min-h-[30px] w-full items-center gap-1.5 rounded-[9px] pr-2 text-left text-[12px] font-medium transition-colors";

  return (
    <>
      {favorites.length > 0 ? (
        <div>
          <div className={cn(heading, "mb-1.5")}>Favorit</div>
          <div className="space-y-0.5">
            {favorites.map((note) => (
              <button
                key={note.id}
                type="button"
                onClick={() => navigate(`/notes?note=${note.id}`)}
                className={cn(
                  item,
                  "pl-2.5",
                  note.id === currentId
                    ? "bg-secondary text-foreground"
                    : "text-muted-foreground hover:bg-secondary/60 hover:text-foreground",
                )}
              >
                <Star className="size-3.5 shrink-0 fill-amber-400 text-amber-400" />
                <span className="truncate">{note.title}</span>
              </button>
            ))}
          </div>
        </div>
      ) : null}

      <div>
        <div className="mb-1.5 flex items-center justify-between pr-1">
          <span className={heading}>Halaman</span>
          <button
            type="button"
            aria-label="Halaman baru"
            onClick={() => navigate("/notes?new=1")}
            className="grid size-5 place-items-center rounded-md text-muted-foreground hover:bg-secondary hover:text-foreground"
          >
            <Plus className="size-3.5" />
          </button>
        </div>
        {rows.length === 0 ? (
          <p className="px-2 text-[11px] leading-5 text-muted-foreground">
            {notes.isPending ? "Memuat…" : "Belum ada halaman."}
          </p>
        ) : (
          <div className="max-h-[230px] space-y-0.5 overflow-y-auto pr-2.5">
            {rows.map(({ note, depth }) => (
              <div
                key={note.id}
                style={{ paddingLeft: Math.min(depth, 5) * 12 }}
                className="group flex items-center"
              >
                {parents.has(note.id) ? (
                  <button
                    type="button"
                    aria-label={
                      open.has(note.id)
                        ? `Tutup ${note.title}`
                        : `Buka ${note.title}`
                    }
                    aria-expanded={open.has(note.id)}
                    onClick={() => toggle(note.id)}
                    className="grid size-5 shrink-0 place-items-center rounded text-muted-foreground hover:bg-secondary hover:text-foreground"
                  >
                    <ChevronRight
                      className={cn(
                        "size-3 transition-transform",
                        open.has(note.id) && "rotate-90",
                      )}
                    />
                  </button>
                ) : (
                  <span className="size-5 shrink-0" />
                )}
                <button
                  type="button"
                  onClick={() => navigate(`/notes?note=${note.id}`)}
                  className={cn(
                    item,
                    "min-w-0 flex-1 pl-1",
                    note.id === currentId
                      ? "bg-secondary text-foreground"
                      : "text-muted-foreground hover:bg-secondary/60 hover:text-foreground",
                  )}
                >
                  <FileText className="size-3.5 shrink-0" />
                  <span className="truncate">{note.title}</span>
                </button>
                <button
                  type="button"
                  aria-label={`Sub-halaman baru di ${note.title}`}
                  onClick={() => {
                    setOpen((current) => new Set(current).add(note.id));
                    navigate(`/notes?new=1&parent=${note.id}`);
                  }}
                  className="grid size-5 shrink-0 place-items-center rounded text-muted-foreground opacity-0 hover:bg-secondary hover:text-foreground focus-visible:opacity-100 group-hover:opacity-100"
                >
                  <Plus className="size-3" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </>
  );
}

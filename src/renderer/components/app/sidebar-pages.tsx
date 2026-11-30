import { ChevronDown, ChevronRight, FileText, Plus, Star } from "lucide-react";
import { useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useNotes } from "@/renderer/hooks/use-notes";
import { t } from "@/renderer/lib/i18n";
import { noteTree } from "@/renderer/lib/notes-tree";
import { cn } from "@/renderer/lib/utils";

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
  const childCount = useMemo(() => {
    const counts = new Map<number, number>();
    for (const note of active) {
      if (note.parentId !== null) {
        counts.set(note.parentId, (counts.get(note.parentId) ?? 0) + 1);
      }
    }
    return counts;
  }, [active]);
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
      if (childCount.has(row.note.id) && !open.has(row.note.id)) {
        hiddenBelow = row.depth;
      }
    }
    return out;
  }, [tree, childCount, open]);

  const toggle = (id: number) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  return (
    <>
      {favorites.length > 0 ? (
        <>
          <div className="nl">Favorites</div>
          {favorites.map((note) => (
            <button
              key={note.id}
              type="button"
              onClick={() => navigate(`/notes?note=${note.id}`)}
              className={cn("ni", note.id === currentId && "on")}
            >
              <Star />
              <span className="trunc">{note.title}</span>
            </button>
          ))}
        </>
      ) : null}

      <div className="nl">
        <button type="button" onClick={() => navigate("/notes")}>
          Pages
        </button>
        <button
          type="button"
          aria-label={t("New page")}
          className="nl-add"
          onClick={() => navigate("/notes?new=1")}
        >
          <Plus />
        </button>
      </div>
      {rows.length === 0 ? (
        <p className="note" style={{ padding: "2px 8px" }}>
          {notes.isPending ? t("Loading…") : t("No pages yet.")}
        </p>
      ) : (
        <div className="pages">
          {rows.map(({ note, depth }) => {
            const children = childCount.get(note.id) ?? 0;
            const expanded = open.has(note.id);
            return (
              <div
                key={note.id}
                className={cn("ni pg", note.id === currentId && "on")}
                style={{ paddingLeft: 8 + Math.min(depth, 5) * 18 }}
              >
                {children > 0 ? (
                  <button
                    type="button"
                    className="pg-chev"
                    aria-label={
                      expanded
                        ? t("Close {0}", note.title)
                        : t("Open {0}", note.title)
                    }
                    aria-expanded={expanded}
                    onClick={() => toggle(note.id)}
                  >
                    {expanded ? (
                      <ChevronDown className="chev" />
                    ) : (
                      <ChevronRight className="chev" />
                    )}
                  </button>
                ) : null}
                <button
                  type="button"
                  className="pg-open"
                  onClick={() => navigate(`/notes?note=${note.id}`)}
                >
                  <FileText />
                  <span className="trunc">{note.title}</span>
                </button>
                <button
                  type="button"
                  className="pg-add"
                  aria-label={t("New subpage in {0}", note.title)}
                  onClick={() => {
                    setOpen((current) => new Set(current).add(note.id));
                    navigate(`/notes?new=1&parent=${note.id}`);
                  }}
                >
                  <Plus />
                </button>
                {children > 0 && !expanded ? (
                  <span className="n">{children}</span>
                ) : null}
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}

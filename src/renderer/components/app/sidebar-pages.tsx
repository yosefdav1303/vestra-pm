import {
  Archive,
  ChevronDown,
  ChevronRight,
  FileText,
  Plus,
  SquareArrowOutUpRight,
  Star,
  Trash2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useMenuKeys } from "@/renderer/hooks/use-menu-keys";
import {
  useArchiveNote,
  useDeleteNote,
  useNotes,
  useSetNoteMeta,
} from "@/renderer/hooks/use-notes";
import { t } from "@/renderer/lib/i18n";
import { noteTree } from "@/renderer/lib/notes-tree";
import { cn } from "@/renderer/lib/utils";

/** Jumlah baris halaman sebelum daftar dipotong dengan "Show more". */
const PAGE_LIMIT = 7;
const PAGES_OPEN_KEY = "vestra.sidebar.pages";

/** Favorit dan pohon halaman (note bersarang) di sidebar. */
export function SidebarPages() {
  const notes = useNotes();
  const navigate = useNavigate();
  const location = useLocation();
  const [open, setOpen] = useState<Set<number>>(new Set());
  const [sectionOpen, setSectionOpen] = useState(
    () => localStorage.getItem(PAGES_OPEN_KEY) !== "closed",
  );
  const [showAll, setShowAll] = useState(false);
  const [menu, setMenu] = useState<{ id: number; x: number; y: number } | null>(
    null,
  );
  const setMeta = useSetNoteMeta();
  const archive = useArchiveNote();
  const remove = useDeleteNote();

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("click", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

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

  // Halaman yang sedang dibuka selalu ikut tampil walau daftar dipotong.
  const visible = useMemo(() => {
    if (showAll || rows.length <= PAGE_LIMIT) return rows;
    const head = rows.slice(0, PAGE_LIMIT);
    const current = rows.find((row) => row.note.id === currentId);
    return current && !head.includes(current) ? [...head, current] : head;
  }, [rows, showAll, currentId]);
  const hiddenCount = rows.length - visible.length;
  const menuNote = menu
    ? active.find((note) => note.id === menu.id)
    : undefined;

  const menuKeysRef = useMenuKeys<HTMLDivElement>(!!menu);
  const openMenuKeys = (event: React.KeyboardEvent, id: number) => {
    if ((event.key !== "F10" || !event.shiftKey) && event.key !== "ContextMenu")
      return;
    event.preventDefault();
    const rect = event.currentTarget.getBoundingClientRect();
    setMenu({
      id,
      x: Math.min(rect.left, window.innerWidth - 200),
      y: Math.min(rect.bottom, window.innerHeight - 212),
    });
  };
  const openMenu = (event: React.MouseEvent, id: number) => {
    event.preventDefault();
    setMenu({
      id,
      x: Math.min(event.clientX, window.innerWidth - 200),
      y: Math.min(event.clientY, window.innerHeight - 212),
    });
  };
  // Tinggalkan editor dulu supaya ketikan terakhir tersimpan sebelum dipindah.
  const leaveIfOpen = (id: number) => {
    if (id === currentId) navigate("/notes");
  };
  const toggleSection = () =>
    setSectionOpen((current) => {
      localStorage.setItem(PAGES_OPEN_KEY, current ? "closed" : "open");
      return !current;
    });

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
              onContextMenu={(event) => openMenu(event, note.id)}
              onKeyDown={(event) => openMenuKeys(event, note.id)}
              className={cn("ni", note.id === currentId && "on")}
            >
              <Star />
              <span className="trunc">{note.title}</span>
            </button>
          ))}
        </>
      ) : null}

      <div className="nl">
        <button
          type="button"
          className="nl-fold"
          aria-expanded={sectionOpen}
          onClick={toggleSection}
        >
          Pages
          {sectionOpen ? <ChevronDown /> : <ChevronRight />}
          {sectionOpen ? null : <span className="nl-n">{active.length}</span>}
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
      {!sectionOpen ? null : rows.length === 0 ? (
        <p className="note" style={{ padding: "2px 8px" }}>
          {notes.isPending ? t("Loading…") : t("No pages yet.")}
        </p>
      ) : (
        <div className="pages">
          {visible.map(({ note, depth }) => {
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
                  onContextMenu={(event) => openMenu(event, note.id)}
                  onKeyDown={(event) => openMenuKeys(event, note.id)}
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
          {hiddenCount > 0 || showAll ? (
            <button
              type="button"
              className="ni pg-more"
              onClick={() => setShowAll((current) => !current)}
            >
              {showAll ? <ChevronDown /> : <ChevronRight />}
              <span>
                {showAll ? t("Show less") : t("{0} more pages", hiddenCount)}
              </span>
            </button>
          ) : null}
        </div>
      )}

      {menu && menuNote ? (
        <div
          className="pop ctx"
          role="menu"
          ref={menuKeysRef}
          style={{ left: menu.x, top: menu.y }}
        >
          <button
            type="button"
            role="menuitem"
            className="mi"
            onClick={() => navigate(`/notes?note=${menuNote.id}`)}
          >
            <SquareArrowOutUpRight />
            {t("Open")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="mi"
            onClick={() => {
              setOpen((current) => new Set(current).add(menuNote.id));
              navigate(`/notes?new=1&parent=${menuNote.id}`);
            }}
          >
            <Plus />
            {t("New subpage")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="mi"
            onClick={() =>
              setMeta.mutate({
                id: menuNote.id,
                parentId: menuNote.parentId,
                favorite: !menuNote.favorite,
              })
            }
          >
            <Star />
            {menuNote.favorite
              ? t("Remove from favorites")
              : t("Add to favorites")}
          </button>
          <div className="ctx-sep" />
          <button
            type="button"
            role="menuitem"
            className="mi"
            onClick={() => {
              leaveIfOpen(menuNote.id);
              archive.mutate(menuNote.id);
            }}
          >
            <Archive />
            {t("Archive")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="mi ctx-danger"
            onClick={() => {
              leaveIfOpen(menuNote.id);
              remove.mutate(menuNote.id);
            }}
          >
            <Trash2 />
            {t("Move to Trash")}
          </button>
        </div>
      ) : null}
    </>
  );
}

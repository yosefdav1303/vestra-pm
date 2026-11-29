import { ArrowRight, FileText, FolderOpen, Plus, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { navItems } from "@/renderer/app/nav";
import {
  Dialog,
  DialogContent,
  DialogTitle,
} from "@/renderer/components/ui/dialog";
import { useSearch } from "@/renderer/hooks/use-search";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

const entityRoute: Record<string, string> = {
  note: "/notes",
  task: "/tasks",
  file: "/files",
  project: "/projects",
};

export function CommandPalette() {
  const open = useUiStore((state) => state.commandOpen);
  const setOpen = useUiStore((state) => state.setCommandOpen);
  const navigate = useNavigate();
  const [term, setTerm] = useState("");
  const search = useSearch(term);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setOpen(!useUiStore.getState().commandOpen);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setOpen]);

  useEffect(() => {
    if (!open) setTerm("");
  }, [open]);

  const pages = navItems.filter((item) =>
    item.label.toLowerCase().includes(term.trim().toLowerCase()),
  );

  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const needle = term.trim().toLowerCase();
  const actions = [
    { label: "Note baru", run: () => navigate("/notes?new=1") },
    { label: "Task baru", run: () => openQuickAdd("task") },
    { label: "Tangkap cepat (Quick add)", run: () => openQuickAdd("note") },
    { label: "Mulai fokus", run: () => navigate("/focus") },
    { label: "Triage Inbox", run: () => navigate("/inbox") },
  ].filter((action) => action.label.toLowerCase().includes(needle));

  const go = (route: string, noteId?: number) => {
    navigate(noteId ? `${route}?note=${noteId}` : route);
    setOpen(false);
  };

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent className="top-[12%] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-xl">
        <DialogTitle className="sr-only">Command palette</DialogTitle>
        <div className="flex items-center gap-2.5 border-b border-border/70 px-4">
          <Search className="size-4 shrink-0 text-muted-foreground" />
          <input
            autoFocus
            value={term}
            onChange={(event) => setTerm(event.target.value)}
            placeholder="Cari halaman, note, task, atau file…"
            className="h-12 w-full bg-transparent text-[13px] outline-none placeholder:text-muted-foreground"
          />
          <kbd className="rounded border border-border bg-secondary px-1.5 py-0.5 text-[9px] font-bold text-muted-foreground">
            ESC
          </kbd>
        </div>

        <div className="max-h-[380px] overflow-y-auto p-2">
          {pages.length ? (
            <div className="mb-2">
              <p className="px-2 py-1.5 text-[9.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Halaman
              </p>
              {pages.map((item) => {
                const Icon = item.icon;
                return (
                  <button
                    key={item.to}
                    type="button"
                    onClick={() => go(item.to)}
                    className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] font-medium transition-colors hover:bg-secondary"
                  >
                    <Icon className="size-4 text-muted-foreground" />
                    <span className="flex-1">{item.label}</span>
                    <ArrowRight className="size-3.5 text-muted-foreground" />
                  </button>
                );
              })}
            </div>
          ) : null}

          {actions.length > 0 ? (
            <div>
              <p className="px-2 py-1.5 text-[9.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Aksi
              </p>
              {actions.map((action) => (
                <button
                  key={action.label}
                  type="button"
                  onClick={() => {
                    setOpen(false);
                    action.run();
                  }}
                  className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] font-medium transition-colors hover:bg-secondary"
                >
                  <Plus className="size-4 text-muted-foreground" />
                  <span className="flex-1">{action.label}</span>
                </button>
              ))}
            </div>
          ) : null}

          {term.trim().length >= 2 ? (
            <div>
              <p className="px-2 py-1.5 text-[9.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
                Workspace
              </p>
              {search.isPending ? (
                <p className="px-2.5 py-2 text-[12px] text-muted-foreground">
                  Mencari…
                </p>
              ) : null}
              {search.error ? (
                <p className="px-2.5 py-2 text-[12px] text-destructive">
                  {search.error.message}
                </p>
              ) : null}
              {search.data?.length === 0 ? (
                <p className="px-2.5 py-2 text-[12px] text-muted-foreground">
                  Tidak ada hasil lokal.
                </p>
              ) : null}
              {search.data?.map((hit) => (
                <button
                  key={`${hit.entityType}-${hit.id}`}
                  type="button"
                  onClick={() =>
                    go(
                      entityRoute[hit.entityType] ?? "/overview",
                      hit.entityType === "note" ? hit.id : undefined,
                    )
                  }
                  className={cn(
                    "flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors hover:bg-secondary",
                  )}
                >
                  {hit.entityType === "file" ? (
                    <FolderOpen className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                  ) : (
                    <FileText className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                  )}
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[12.5px] font-semibold">
                      {hit.title}
                    </span>
                    <span className="mt-0.5 block truncate text-[11px] text-muted-foreground">
                      {hit.entityType} · {hit.snippet || "tanpa cuplikan"}
                    </span>
                  </span>
                </button>
              ))}
            </div>
          ) : null}
        </div>
      </DialogContent>
    </Dialog>
  );
}

import { listen } from "@tauri-apps/api/event";
import {
  MonitorPlay,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Search,
} from "lucide-react";
import { useEffect, useState } from "react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { navGroups, navItems, pageTitles } from "@/renderer/app/nav";
import { CommandPalette } from "@/renderer/components/app/command-palette";
import { QuickAdd } from "@/renderer/components/app/quick-add";
import { Button } from "@/renderer/components/ui/button";
import { useNotes } from "@/renderer/hooks/use-notes";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { useWorkspace } from "@/renderer/hooks/use-workspace";
import { toggleNotchWindow } from "@/renderer/lib/notch-window";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

export function AppShell() {
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
  const setCommandOpen = useUiStore((state) => state.setCommandOpen);
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const location = useLocation();
  const navigate = useNavigate();
  const workspace = useWorkspace();
  const notes = useNotes();
  const tasks = useTasks();
  const [notchBusy, setNotchBusy] = useState(false);
  const [notchVisible, setNotchVisible] = useState(false);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window))
      return;

    let active = true;
    const unlisten = listen<string>("vestra:navigate", (event) => {
      if (active) navigate(event.payload);
    }).catch(() => undefined);

    return () => {
      active = false;
      unlisten.then((stop) => stop?.()).catch(() => undefined);
    };
  }, [navigate]);

  const activeNotes =
    notes.data?.filter((note) => note.folder !== "Archive").length ?? 0;
  const triageCount =
    tasks.data?.filter((task) => task.needsTriage).length ?? 0;

  const onToggleNotch = async () => {
    setNotchBusy(true);
    try {
      const state = await toggleNotchWindow();
      setNotchVisible(state === "shown");
      toast.success(
        state === "shown" ? "Notch ditampilkan" : "Notch disembunyikan",
      );
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setNotchBusy(false);
    }
  };

  return (
    <div className="flex min-h-screen bg-background text-foreground">
      <aside
        className={cn(
          "sticky top-0 flex h-screen shrink-0 flex-col border-r border-border/60 bg-[#0b0b0d] px-3 py-4 transition-[width] duration-200",
          collapsed ? "w-[74px]" : "w-[232px]",
        )}
      >
        <div
          className={cn(
            "mb-6 flex items-center gap-2.5",
            collapsed ? "justify-center" : "px-1.5",
          )}
        >
          <div className="grid size-9 shrink-0 place-items-center rounded-[12px] bg-foreground font-display text-sm font-extrabold text-background">
            V
          </div>
          {collapsed ? null : (
            <div className="min-w-0">
              <div className="font-display text-[15px] font-extrabold tracking-[-0.04em]">
                vestra
              </div>
              <div className="text-xs font-semibold text-muted-foreground">
                workspace lokal
              </div>
            </div>
          )}
        </div>

        {collapsed ? null : (
          <button
            type="button"
            aria-label="Buka workspace settings"
            onClick={() => navigate("/settings")}
            className="mb-5 flex w-full items-center gap-2.5 rounded-[12px] border border-border/70 bg-card/50 p-2.5 text-left transition-colors hover:border-border hover:bg-card"
          >
            <div className="grid size-8 shrink-0 place-items-center rounded-[10px] bg-secondary text-xs font-bold">
              VW
            </div>
            <div className="min-w-0 flex-1">
              <div className="truncate text-xs font-bold">Workspace lokal</div>
              <div className="truncate text-xs text-muted-foreground">
                {workspace.data
                  ? `SQLite v${workspace.data.schemaVersion}`
                  : "menghubungkan…"}
              </div>
            </div>
          </button>
        )}

        <nav className="flex flex-1 flex-col gap-5 overflow-y-auto">
          {navGroups.map((group) => {
            const items = navItems.filter((item) => item.group === group.id);
            if (!items.length) return null;
            return (
              <div key={group.id}>
                {collapsed ? null : (
                  <div className="mb-1.5 px-2 text-xs font-bold uppercase tracking-[0.14em] text-muted-foreground">
                    {group.label}
                  </div>
                )}
                <div className="space-y-0.5">
                  {items.map((item) => {
                    const Icon = item.icon;
                    const badge =
                      item.to === "/notes"
                        ? activeNotes
                        : item.to === "/inbox" && triageCount > 0
                          ? triageCount
                          : null;
                    return (
                      <NavLink
                        key={item.to}
                        to={item.to}
                        title={collapsed ? item.label : undefined}
                        className={({ isActive }) =>
                          cn(
                            "flex min-h-[38px] items-center gap-2.5 rounded-[10px] px-2.5 text-sm font-semibold transition-colors",
                            collapsed && "justify-center px-0",
                            isActive
                              ? "bg-secondary text-foreground"
                              : "text-muted-foreground hover:bg-secondary/60 hover:text-foreground",
                          )
                        }
                      >
                        <Icon className="size-[17px] shrink-0" />
                        {collapsed ? null : (
                          <>
                            <span className="flex-1 truncate">
                              {item.label}
                            </span>
                            {badge ? (
                              <span className="rounded-full bg-background px-1.5 py-0.5 text-xs font-bold text-muted-foreground">
                                {badge}
                              </span>
                            ) : null}
                          </>
                        )}
                      </NavLink>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </nav>

        <button
          type="button"
          onClick={toggleSidebar}
          className="mt-3 flex min-h-[34px] items-center justify-center gap-2 rounded-[9px] text-xs font-semibold text-muted-foreground transition-colors hover:bg-secondary/60 hover:text-foreground"
          aria-label={collapsed ? "Perluas sidebar" : "Ciutkan sidebar"}
        >
          {collapsed ? (
            <PanelLeftOpen className="size-4" />
          ) : (
            <>
              <PanelLeftClose className="size-4" />
              Ciutkan
            </>
          )}
        </button>
      </aside>

      <div className="min-w-0 flex-1">
        <header className="sticky top-0 z-20 flex items-center justify-between gap-4 border-b border-border/50 bg-background/85 px-7 py-3 backdrop-blur-xl">
          <div className="flex min-w-0 items-center gap-2 text-xs font-semibold text-muted-foreground">
            <span className="hidden truncate sm:inline">Local workspace</span>
            <span className="hidden text-muted-foreground/50 sm:inline">/</span>
            <span className="truncate text-foreground">
              {pageTitles[location.pathname] ?? "Overview"}
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              className="hidden h-9 min-w-[210px] justify-start gap-2 font-normal text-muted-foreground md:flex"
              onClick={() => setCommandOpen(true)}
            >
              <Search className="size-4" />
              <span className="flex-1 text-left text-sm">Cari workspace…</span>
              <kbd className="rounded border border-border bg-secondary px-1.5 py-0.5 text-xs font-bold">
                Ctrl K
              </kbd>
            </Button>
            <Button
              size="sm"
              className="h-9 gap-1.5 text-sm font-bold"
              onClick={() => openQuickAdd("note")}
            >
              <Plus className="size-4" />
              <span className="hidden sm:inline">Quick add</span>
            </Button>
            <Button
              variant="outline"
              size="icon"
              className="size-9"
              aria-label={
                notchVisible ? "Sembunyikan notch" : "Tampilkan notch"
              }
              disabled={notchBusy}
              onClick={onToggleNotch}
            >
              <MonitorPlay className="size-4" />
            </Button>
          </div>
        </header>

        <main className="mx-auto w-full max-w-[1400px] px-7 py-6">
          <Outlet />
        </main>
      </div>

      <CommandPalette />
      <QuickAdd />
    </div>
  );
}

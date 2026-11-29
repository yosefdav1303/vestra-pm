import { useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import {
  Bell,
  ChevronsUpDown,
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
import { SidebarPages } from "@/renderer/components/app/sidebar-pages";
import { Button } from "@/renderer/components/ui/button";
import { useFocusTicker } from "@/renderer/hooks/use-focus-ticker";
import { useNotes } from "@/renderer/hooks/use-notes";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { useWorkspace } from "@/renderer/hooks/use-workspace";
import { toggleNotchWindow } from "@/renderer/lib/notch-window";
import { bucketTasks } from "@/renderer/lib/planning";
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
  const queryClient = useQueryClient();
  // Timer fokus tetap berjalan walau notch disembunyikan.
  useFocusTicker();

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window))
      return;

    let active = true;
    const unlisten = listen<string>("vestra:navigate", (event) => {
      if (active) navigate(event.payload);
    }).catch(() => undefined);
    // Notch punya cache sendiri; ia memberi tahu saat membuat/mengubah data.
    const unlistenData = listen("vestra:data-changed", () => {
      if (active) void queryClient.invalidateQueries();
    }).catch(() => undefined);

    return () => {
      active = false;
      unlisten.then((stop) => stop?.()).catch(() => undefined);
      unlistenData.then((stop) => stop?.()).catch(() => undefined);
    };
  }, [navigate, queryClient]);

  const activeNotes =
    notes.data?.filter((note) => note.folder !== "Archive").length ?? 0;
  const triageCount =
    tasks.data?.filter((task) => task.needsTriage).length ?? 0;
  const buckets = bucketTasks(tasks.data ?? []);
  const todayCount = buckets.overdue.length + buckets.today.length;

  const onToggleNotch = async () => {
    setNotchBusy(true);
    try {
      const state = await toggleNotchWindow();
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
          collapsed ? "w-[74px]" : "w-[208px]",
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
              <div className="text-[10px] font-semibold text-muted-foreground">
                productivity OS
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
            <div className="grid size-8 shrink-0 place-items-center rounded-[10px] bg-secondary text-[10px] font-bold">
              VW
            </div>
            <div className="min-w-0 flex-1">
              <div className="truncate text-[11px] font-bold">
                Local workspace
              </div>
              <div className="truncate text-[10px] text-muted-foreground">
                {workspace.data
                  ? `SQLite v${workspace.data.schemaVersion}`
                  : "menghubungkan…"}
              </div>
            </div>
            <ChevronsUpDown className="size-4 shrink-0 text-muted-foreground" />
          </button>
        )}

        <nav className="flex flex-1 flex-col gap-5 overflow-y-auto">
          {navGroups.map((group) => {
            const items = navItems.filter((item) => item.group === group.id);
            if (!items.length) return null;
            return (
              <div key={group.id} className="contents">
                <div>
                  {collapsed || !group.label ? null : (
                    <div className="mb-1.5 px-2 text-[9.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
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
                            : item.to === "/today" && todayCount > 0
                              ? todayCount
                              : null;
                      return (
                        <NavLink
                          key={item.to}
                          to={item.to}
                          title={collapsed ? item.label : undefined}
                          className={({ isActive }) =>
                            cn(
                              "flex min-h-[34px] items-center gap-2.5 rounded-[10px] px-2.5 text-[12.5px] font-semibold transition-colors",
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
                                <span className="rounded-full bg-background px-1.5 py-0.5 text-[9.5px] font-bold text-muted-foreground">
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
                {group.id === "main" && !collapsed ? <SidebarPages /> : null}
              </div>
            );
          })}
        </nav>

        {collapsed ? null : (
          <div className="mt-4 rounded-[12px] border border-border/70 bg-card/50 p-3">
            <div className="mb-1.5 flex items-center justify-between">
              <span className="text-[10px] font-bold text-muted-foreground">
                Local storage
              </span>
              <span className="text-[10px] font-bold text-emerald-400">
                SQLite
              </span>
            </div>
            <div className="h-1.5 overflow-hidden rounded-full bg-secondary">
              <div className="h-full w-[42%] rounded-full bg-emerald-400" />
            </div>
            <div className="mt-1.5 flex justify-between text-[10px] text-muted-foreground">
              <span>Workspace</span>
              <span>Lokal</span>
            </div>
          </div>
        )}

        <button
          type="button"
          onClick={toggleSidebar}
          className="mt-3 flex min-h-[34px] items-center justify-center gap-2 rounded-[9px] text-[11px] font-semibold text-muted-foreground transition-colors hover:bg-secondary/60 hover:text-foreground"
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

      <div className="flex h-screen min-w-0 flex-1 flex-col overflow-hidden">
        <header className="sticky top-0 z-20 flex items-center justify-between gap-4 border-b border-border/50 bg-background/85 px-7 py-3 backdrop-blur-xl">
          <div className="flex min-w-0 items-center gap-2 text-[11px] font-semibold text-muted-foreground">
            <span className="hidden truncate sm:inline">Local workspace</span>
            <span className="hidden text-muted-foreground/50 sm:inline">/</span>
            <span className="truncate text-foreground">
              {pageTitles[location.pathname] ?? "Home"}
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
              <span className="flex-1 text-left text-[12px]">
                Cari workspace…
              </span>
              <kbd className="rounded border border-border bg-secondary px-1.5 py-0.5 text-[9px] font-bold">
                Ctrl K
              </kbd>
            </Button>
            <Button
              size="sm"
              className="h-9 gap-1.5 text-[12px] font-bold"
              onClick={() => openQuickAdd("note")}
            >
              <Plus className="size-4" />
              <span className="hidden sm:inline">Quick add</span>
            </Button>
            <Button
              variant="outline"
              size="icon"
              className="size-9"
              aria-label="Tampilkan notch"
              disabled={notchBusy}
              onClick={onToggleNotch}
            >
              <MonitorPlay className="size-4" />
            </Button>
            <Button
              variant="outline"
              size="icon"
              className="size-9"
              aria-label="Notifikasi"
              onClick={() => navigate("/inbox")}
            >
              <Bell className="size-4" />
            </Button>
            <div className="grid size-9 place-items-center rounded-full bg-gradient-to-br from-amber-200 to-rose-300 text-[11px] font-bold text-rose-900">
              V
            </div>
          </div>
        </header>

        <main className="flex w-full min-w-0 flex-1 flex-col gap-3.5 overflow-y-auto px-[22px] pb-[22px] pt-[18px]">
          <Outlet />
        </main>
      </div>

      <CommandPalette />
      <QuickAdd />
    </div>
  );
}

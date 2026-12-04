import { useQueryClient } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ChevronsUpDown,
  MonitorPlay,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Search,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import { toast } from "sonner";
import {
  type NavItem,
  navGroups,
  navItems,
  pageTitles,
} from "@/renderer/app/nav";
import { CommandPalette } from "@/renderer/components/app/command-palette";
import { Onboarding } from "@/renderer/components/app/onboarding";
import { QuickAdd } from "@/renderer/components/app/quick-add";
import { SidebarPages } from "@/renderer/components/app/sidebar-pages";
import { TopbarProvider } from "@/renderer/components/app/topbar";
import { VestraMark } from "@/renderer/components/app/vestra-mark";
import { WindowControls } from "@/renderer/components/app/window-controls";
import { WORK_PATHS } from "@/renderer/components/app/work-tabs";
import { useFocusTicker } from "@/renderer/hooks/use-focus-ticker";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { readReasoningEffort } from "@/renderer/lib/assistant";
import { mayClose } from "@/renderer/lib/close-guard";
import { dateLocale, t } from "@/renderer/lib/i18n";
import { aiConnections, aiPrewarm, readAiChoice } from "@/renderer/lib/ipc/ai";
import { isDesktop } from "@/renderer/lib/ipc/client";
import { checkUpdateIfDue } from "@/renderer/lib/ipc/updates";
import { toggleNotchWindow } from "@/renderer/lib/notch-window";
import { bucketTasks } from "@/renderer/lib/planning";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

/** Halaman yang mengatur padding sendiri (mockup `data-flush`). */
const FLUSH = new Set([
  "/notes",
  "/tasks",
  "/calendar",
  "/timeline",
  "/canvas",
  "/files",
  "/assistant",
  "/today",
  "/settings",
]);

function clock(time: number): string {
  return new Date(time).toLocaleTimeString(dateLocale(), {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/** Jam terakhir sebuah perubahan berhasil disimpan ke SQLite. */
function useSavedAt(): number {
  const queryClient = useQueryClient();
  const [savedAt, setSavedAt] = useState(() => Date.now());
  useEffect(
    () =>
      queryClient.getMutationCache().subscribe((event) => {
        if (event.type === "updated" && event.action.type === "success") {
          setSavedAt(Date.now());
        }
      }),
    [queryClient],
  );
  return savedAt;
}

export function AppShell() {
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
  const setCommandOpen = useUiStore((state) => state.setCommandOpen);
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const location = useLocation();
  const navigate = useNavigate();
  const navigateRef = useRef(navigate);
  navigateRef.current = navigate;
  const tasks = useTasks();
  const [notchBusy, setNotchBusy] = useState(false);
  const queryClient = useQueryClient();
  const savedAt = useSavedAt();
  // Timer fokus tetap berjalan walau notch disembunyikan.
  useFocusTicker();

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window))
      return;

    let active = true;
    // Jendela yang baru dibuat ulang dari Notch belum mendengarkan saat
    // event dikirim, jadi tujuan terakhir juga dititipkan di localStorage.
    try {
      const pending = JSON.parse(
        localStorage.getItem("vestra.pending-route") ?? "null",
      );
      localStorage.removeItem("vestra.pending-route");
      if (
        typeof pending?.route === "string" &&
        Date.now() - Number(pending.at) < 15000
      )
        navigateRef.current(pending.route);
    } catch {
      // Titipan rusak diabaikan.
    }
    const unlisten = listen<string>("vestra:navigate", (event) => {
      localStorage.removeItem("vestra.pending-route");
      if (active) navigateRef.current(event.payload);
    }).catch(() => undefined);
    // Tutup = sembunyikan, setelah halaman aktif selesai menyimpan.
    const appWindow = getCurrentWindow();
    const unlistenClose = appWindow
      .onCloseRequested(async (event) => {
        event.preventDefault();
        if (await mayClose()) await appWindow.hide();
      })
      .catch(() => undefined);
    // Notch punya cache sendiri; ia memberi tahu saat membuat/mengubah data.
    const unlistenData = listen("vestra:data-changed", () => {
      if (active) void queryClient.invalidateQueries();
    }).catch(() => undefined);
    // Tray Quit melewati penjaga yang sama seperti tombol tutup, supaya
    // ketikan Notes sempat disimpan sebelum proses benar-benar berhenti.
    const unlistenQuit = listen("vestra:quit-requested", () => {
      void mayClose().then((allowed) => {
        if (allowed) void invoke("quit_app");
      });
    }).catch(() => undefined);

    return () => {
      active = false;
      unlisten.then((stop) => stop?.()).catch(() => undefined);
      unlistenClose.then((stop) => stop?.()).catch(() => undefined);
      unlistenData.then((stop) => stop?.()).catch(() => undefined);
      unlistenQuit.then((stop) => stop?.()).catch(() => undefined);
    };
  }, [queryClient]);

  // Cek versi baru sekali saat aplikasi dibuka. Pemasangan dilakukan dari
  // Settings, supaya halaman Notes sempat menyimpan ketikan terakhir.
  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window))
      return;
    let active = true;
    checkUpdateIfDue()
      .then((info) => {
        if (!active || !info?.available) return;
        toast(t("Vestra {0} is available", info.latest), {
          duration: 15_000,
          action: {
            label: t("View update"),
            onClick: () => navigateRef.current("/settings?section=updates"),
          },
        });
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  // Hangatkan agen ACP langganan di background setelah startup selesai merender,
  // supaya pertanyaan pertama di Assistant tidak terkena cold-start ~39 detik.
  useEffect(() => {
    if (!isDesktop()) return;
    const choice = readAiChoice();
    if (choice?.via !== "subscription") return;
    let active = true;
    const timer = window.setTimeout(() => {
      if (!active) return;
      const reasoning = readReasoningEffort();
      void aiConnections()
        .then((connections) => {
          if (!active) return;
          const match = connections.find((item) => item.id === choice.provider);
          if (match?.installed) {
            void aiPrewarm(choice, reasoning).catch(() => {});
          }
        })
        .catch(() => {});
    }, 1200);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, []);

  const buckets = bucketTasks(tasks.data ?? []);
  const todayCount = buckets.overdue.length + buckets.today.length;

  const onToggleNotch = async () => {
    setNotchBusy(true);
    try {
      const state = await toggleNotchWindow();
      toast.success(state === "shown" ? t("Notch shown") : t("Notch hidden"));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setNotchBusy(false);
    }
  };

  const link = (item: NavItem) => {
    const Icon = item.icon;
    const count = item.to === "/today" ? todayCount : 0;
    return (
      <NavLink
        key={item.to}
        to={item.to}
        title={collapsed ? item.label : undefined}
        className={({ isActive }) =>
          cn(
            "ni",
            (isActive ||
              (item.to === "/tasks" &&
                WORK_PATHS.includes(location.pathname))) &&
              "on",
          )
        }
      >
        <Icon />
        {collapsed ? null : (
          <>
            <span className="trunc">{item.label}</span>
            {count > 0 ? <span className="n">{count}</span> : null}
          </>
        )}
      </NavLink>
    );
  };
  const group = (id: NavItem["group"]) =>
    navItems.filter((item) => item.group === id).map(link);

  return (
    <TopbarProvider>
      {(slots) => (
        <div className={cn("shell", collapsed && "is-collapsed")}>
          <aside className="side">
            <div className="ws" data-tauri-drag-region>
              <VestraMark className="ws-mark" />
              {collapsed ? null : (
                <>
                  <b>Vestra</b>
                  <ChevronsUpDown />
                </>
              )}
              <button
                type="button"
                className="sp side-toggle"
                onClick={toggleSidebar}
                aria-label={
                  collapsed ? t("Expand sidebar") : t("Collapse sidebar")
                }
              >
                {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
              </button>
            </div>
            <nav className="side-scroll">
              <button
                type="button"
                className="ni"
                onClick={() => setCommandOpen(true)}
                title={collapsed ? t("Search") : undefined}
              >
                <Search />
                {collapsed ? null : (
                  <>
                    <span className="trunc">{t("Search")}</span>
                    <span className="n">
                      <span className="kbd">Ctrl K</span>
                    </span>
                  </>
                )}
              </button>
              {group("main")}
              {collapsed ? null : <SidebarPages />}
              {navGroups
                .filter(
                  (entry) => entry.id === "work" || entry.id === "library",
                )
                .map((entry) => (
                  <div key={entry.id} className="contents">
                    {collapsed ? null : <div className="nl">{entry.label}</div>}
                    {group(entry.id)}
                  </div>
                ))}
            </nav>
            <div className="side-foot">
              {group("system")}
              {collapsed ? null : (
                <div className="sync">
                  <i />
                  {t("Local · saved")} {clock(savedAt)}
                </div>
              )}
            </div>
          </aside>

          <div className="main">
            <header className="top" data-tauri-drag-region>
              <div className="crumbs" ref={slots.crumbs}>
                <b className="crumb-fallback">
                  {pageTitles[location.pathname] ?? "Home"}
                </b>
              </div>
              <span className="sp top-drag" data-tauri-drag-region />
              <div className="top-actions" ref={slots.actions} />
              <button
                type="button"
                className="searchpill"
                onClick={() => setCommandOpen(true)}
              >
                <Search />
                <span>{t("Search or run a command")}</span>
                <span className="sp kbd">Ctrl K</span>
              </button>
              <button
                type="button"
                className="ib b"
                title="Notch"
                aria-label={t("Show notch")}
                disabled={notchBusy}
                onClick={onToggleNotch}
              >
                <MonitorPlay />
              </button>
              <button
                type="button"
                className="btn p"
                onClick={() => openQuickAdd("note")}
              >
                <Plus />
                {t("New")}
              </button>
              <WindowControls />
            </header>
            <main
              className={cn("content", FLUSH.has(location.pathname) && "flush")}
            >
              <Outlet />
            </main>
          </div>

          <CommandPalette />
          <QuickAdd />
          <Onboarding />
        </div>
      )}
    </TopbarProvider>
  );
}

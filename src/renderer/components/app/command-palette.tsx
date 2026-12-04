import {
  Briefcase,
  FileText,
  Image,
  type LucideIcon,
  Plus,
  Search,
  Sparkles,
  SquareCheck,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useLocation, useNavigate } from "react-router-dom";
import { navItems } from "@/renderer/app/nav";
import { useSearch } from "@/renderer/hooks/use-search";
import { t } from "@/renderer/lib/i18n";
import { isOnboarded } from "@/renderer/lib/profile";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

type Scope = "all" | "note" | "task" | "file";
type Entry = {
  key: string;
  group: string;
  icon: LucideIcon;
  label: string;
  hint?: string;
  kbd?: string;
  run: () => void;
};

const SCOPES: Array<{ id: Scope; label: string }> = [
  { id: "all", label: t("All") },
  { id: "note", label: t("Pages") },
  { id: "task", label: "Task" },
  { id: "file", label: "File" },
];

const HIT: Record<
  string,
  { group: string; icon: LucideIcon; route: string; hint: string }
> = {
  task: { group: "Task", icon: SquareCheck, route: "/tasks", hint: "Task" },
  note: {
    group: t("Pages"),
    icon: FileText,
    route: "/notes",
    hint: t("Pages"),
  },
  file: { group: "File", icon: Image, route: "/files", hint: "File" },
  project: {
    group: "Project",
    icon: Briefcase,
    route: "/projects",
    hint: "Project",
  },
};

export function CommandPalette() {
  const open = useUiStore((state) => state.commandOpen);
  const setOpen = useUiStore((state) => state.setCommandOpen);
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);
  const setAssistantSeed = useUiStore((state) => state.setAssistantSeed);
  const navigate = useNavigate();
  const [term, setTerm] = useState("");
  const [scope, setScope] = useState<Scope>("all");
  const [index, setIndex] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const search = useSearch(term);
  const needle = term.trim();

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (!isOnboarded()) return;
        setOpen(!useUiStore.getState().commandOpen);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setOpen]);

  // Sidebar tetap bisa diklik saat palette terbuka; pindah menu menutupnya.
  const { pathname, search: query } = useLocation();
  // biome-ignore lint/correctness/useExhaustiveDependencies: the location is the trigger
  useEffect(() => {
    setOpen(false);
  }, [pathname, query, setOpen]);

  useEffect(() => {
    if (!open) {
      setTerm("");
      setScope("all");
    }
  }, [open]);

  const entries = useMemo(() => {
    const out: Entry[] = [];
    const lower = needle.toLowerCase();
    for (const hit of search.data ?? []) {
      const meta = HIT[hit.entityType];
      if (!meta) continue;
      if (scope !== "all" && scope !== hit.entityType) continue;
      out.push({
        key: `${hit.entityType}-${hit.id}`,
        group: meta.group,
        icon: meta.icon,
        label: hit.title,
        hint: hit.snippet ? hit.snippet.slice(0, 28) : meta.hint,
        run: () =>
          navigate(
            hit.entityType === "note" ? `/notes?note=${hit.id}` : meta.route,
          ),
      });
    }
    out.sort(
      (a, b) =>
        ["Task", t("Pages"), "File", "Project"].indexOf(a.group) -
        ["Task", t("Pages"), "File", "Project"].indexOf(b.group),
    );
    if (scope === "all") {
      const quoted = needle ? ` "${needle}"` : "";
      const commands: Entry[] = [
        {
          key: "cmd-task",
          group: t("Commands"),
          icon: Plus,
          label: t("Create task{0}", quoted),
          kbd: "Ctrl Enter",
          run: () =>
            openQuickAdd(
              "task",
              needle ? { title: needle, description: "" } : undefined,
            ),
        },
        {
          key: "cmd-note",
          group: t("Commands"),
          icon: FileText,
          label: t("New page"),
          run: () => navigate("/notes?new=1"),
        },
        {
          key: "cmd-ask",
          group: t("Commands"),
          icon: Sparkles,
          label: needle
            ? t('Ask Assistant about "{0}"', needle)
            : t("Ask Assistant"),
          kbd: "Tab",
          run: () => {
            setAssistantSeed(needle);
            navigate("/assistant");
          },
        },
      ];
      out.push(...commands);
      for (const item of navItems) {
        if (lower && !item.label.toLowerCase().includes(lower)) continue;
        out.push({
          key: `nav-${item.to}`,
          group: t("Open"),
          icon: item.icon,
          label: t("Open {0}", item.label),
          run: () => navigate(item.to),
        });
      }
    }
    return out;
  }, [needle, scope, search.data, navigate, openQuickAdd, setAssistantSeed]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: pilihan kembali ke atas saat hasil berubah
  useEffect(() => setIndex(0), [needle, scope]);

  useEffect(() => {
    listRef.current
      ?.querySelector(".mi.on")
      ?.scrollIntoView({ block: "nearest" });
  });

  if (!open) return null;

  const run = (entry: Entry | undefined) => {
    if (!entry) return;
    setOpen(false);
    entry.run();
  };
  const byKey = (key: string) => entries.find((entry) => entry.key === key);

  let lastGroup = "";
  return createPortal(
    <div
      className={cn("palette", collapsed && "is-collapsed")}
      role="dialog"
      aria-label="Command palette"
    >
      <button
        type="button"
        className="scrim"
        aria-label={t("Close")}
        onClick={() => setOpen(false)}
      />
      <div className="pop palette-pop">
        <div className="palette-in">
          <Search className="mut" />
          <input
            // biome-ignore lint/a11y/noAutofocus: palette dibuka untuk langsung mengetik
            autoFocus
            value={term}
            placeholder={t("Search or run a command")}
            onChange={(event) => setTerm(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") setOpen(false);
              else if (event.key === "ArrowDown") {
                event.preventDefault();
                setIndex((value) => Math.min(entries.length - 1, value + 1));
              } else if (event.key === "ArrowUp") {
                event.preventDefault();
                setIndex((value) => Math.max(0, value - 1));
              } else if (event.key === "Enter") {
                event.preventDefault();
                run(event.ctrlKey ? byKey("cmd-task") : entries[index]);
              } else if (event.key === "Tab") {
                event.preventDefault();
                run(byKey("cmd-ask"));
              }
            }}
          />
          {SCOPES.map((item) => (
            <button
              key={item.id}
              type="button"
              className={cn("chip sq", scope !== item.id && "off")}
              onClick={() => setScope(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>
        <div className="palette-list" ref={listRef}>
          {entries.map((entry, position) => {
            const Icon = entry.icon;
            const heading = entry.group !== lastGroup ? entry.group : null;
            lastGroup = entry.group;
            const active = position === index;
            return (
              <div key={entry.key} className="contents">
                {heading ? <div className="eyebrow">{heading}</div> : null}
                <button
                  type="button"
                  className={cn("mi", active && "on")}
                  onMouseMove={() => setIndex(position)}
                  onClick={() => run(entry)}
                >
                  <span className="pg-ic">
                    <Icon />
                  </span>
                  <span className="grow trunc">
                    {active ? <b>{entry.label}</b> : entry.label}
                  </span>
                  {entry.hint ? (
                    <span className="note trunc">{entry.hint}</span>
                  ) : null}
                  {active ? (
                    <span className="kbd">Enter</span>
                  ) : entry.kbd ? (
                    <span className="kbd">{entry.kbd}</span>
                  ) : null}
                </button>
              </div>
            );
          })}
        </div>
        <div className="row note palette-foot">
          <span className="row">
            <span className="kbd">↑</span>
            <span className="kbd">↓</span>
            {t("select")}
          </span>
          <span className="row">
            <span className="kbd">Enter</span>
            {t("open")}
          </span>
          <span className="row">
            <span className="kbd">Tab</span>
            {t("ask")}
          </span>
          <span className="row">
            <span className="kbd">Esc</span>
            {t("close")}
          </span>
          <span className="sp">
            {needle.length >= 2 && search.isPending
              ? t("searching…")
              : t("{0} results · local", entries.length)}
          </span>
        </div>
      </div>
    </div>,
    document.body,
  );
}

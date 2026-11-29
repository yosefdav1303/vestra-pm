import {
  Archive,
  Briefcase,
  CalendarDays,
  ChartGantt,
  Compass,
  FolderOpen,
  House,
  Inbox,
  LayoutTemplate,
  type LucideIcon,
  Settings2,
  Shapes,
  Sparkles,
  SquareKanban,
  Sun,
  Table2,
  Timer,
} from "lucide-react";

export type NavItem = {
  to: string;
  label: string;
  icon: LucideIcon;
  group: "main" | "work" | "library" | "system";
  /** Menu yang baru ada di v2; ditandai lencana BARU seperti mockup. */
  isNew?: boolean;
};

export const navItems: NavItem[] = [
  { to: "/overview", label: "Home", icon: House, group: "main" },
  { to: "/inbox", label: "Inbox", icon: Inbox, group: "main" },
  { to: "/today", label: "Hari Ini", icon: Sun, group: "main" },
  { to: "/assistant", label: "Assistant", icon: Sparkles, group: "main" },
  { to: "/projects", label: "Projects", icon: Briefcase, group: "work" },
  { to: "/tasks", isNew: true, label: "Tasks", icon: Table2, group: "work" },
  { to: "/scrum", label: "Scrum", icon: SquareKanban, group: "work" },
  {
    to: "/calendar",
    isNew: true,
    label: "Calendar",
    icon: CalendarDays,
    group: "work",
  },
  {
    to: "/timeline",
    isNew: true,
    label: "Timeline",
    icon: ChartGantt,
    group: "work",
  },
  { to: "/canvas", label: "Canvas", icon: Shapes, group: "work" },
  { to: "/focus", isNew: true, label: "Focus", icon: Timer, group: "work" },
  { to: "/files", label: "Files", icon: FolderOpen, group: "library" },
  {
    to: "/templates",
    isNew: true,
    label: "Templates",
    icon: LayoutTemplate,
    group: "library",
  },
  { to: "/discover", label: "Discover", icon: Compass, group: "library" },
  { to: "/archive", label: "Archive", icon: Archive, group: "library" },
  { to: "/settings", label: "Settings", icon: Settings2, group: "system" },
];

/** Grup `main` tampil tanpa judul; pohon halaman disisipkan setelahnya. */
export const navGroups: Array<{ id: NavItem["group"]; label: string }> = [
  { id: "main", label: "" },
  { id: "work", label: "Kerja" },
  { id: "library", label: "Library" },
  { id: "system", label: "System" },
];

export const pageTitles: Record<string, string> = {
  ...Object.fromEntries(navItems.map((item) => [item.to, item.label])),
  "/notes": "Halaman",
};

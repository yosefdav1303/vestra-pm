import {
  Archive,
  Briefcase,
  CalendarDays,
  ChartGantt,
  FileText,
  FolderOpen,
  House,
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
  { to: "/notes", label: "Notes", icon: FileText, group: "main" },
  { to: "/today", label: "Today", icon: Sun, group: "main" },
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
  { to: "/archive", label: "Archive", icon: Archive, group: "library" },
  { to: "/settings", label: "Settings", icon: Settings2, group: "system" },
];

/** Grup `main` tampil tanpa judul; pohon halaman disisipkan setelahnya. */
export const navGroups: Array<{ id: NavItem["group"]; label: string }> = [
  { id: "main", label: "" },
  { id: "work", label: "Work" },
  { id: "library", label: "Library" },
  { id: "system", label: "System" },
];

export const pageTitles: Record<string, string> = {
  ...Object.fromEntries(navItems.map((item) => [item.to, item.label])),
  "/templates": "Templates",
};

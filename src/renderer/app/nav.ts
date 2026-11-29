import {
  Archive,
  Briefcase,
  CalendarDays,
  Compass,
  FolderOpen,
  GanttChart,
  House,
  Inbox,
  LayoutTemplate,
  ListChecks,
  type LucideIcon,
  NotebookTabs,
  Settings2,
  Shapes,
  Sparkles,
  SquareKanban,
  Sun,
  Timer,
} from "lucide-react";

export type NavItem = {
  to: string;
  label: string;
  icon: LucideIcon;
  group: "main" | "work" | "library" | "system";
};

export const navItems: NavItem[] = [
  { to: "/overview", label: "Home", icon: House, group: "main" },
  { to: "/inbox", label: "Inbox", icon: Inbox, group: "main" },
  { to: "/today", label: "Hari Ini", icon: Sun, group: "main" },
  { to: "/notes", label: "Notes", icon: NotebookTabs, group: "main" },
  { to: "/assistant", label: "Assistant", icon: Sparkles, group: "main" },
  { to: "/projects", label: "Projects", icon: Briefcase, group: "work" },
  { to: "/tasks", label: "Tasks", icon: ListChecks, group: "work" },
  { to: "/scrum", label: "Scrum", icon: SquareKanban, group: "work" },
  { to: "/calendar", label: "Calendar", icon: CalendarDays, group: "work" },
  { to: "/timeline", label: "Timeline", icon: GanttChart, group: "work" },
  { to: "/canvas", label: "Canvas", icon: Shapes, group: "work" },
  { to: "/focus", label: "Focus", icon: Timer, group: "work" },
  { to: "/files", label: "Files", icon: FolderOpen, group: "library" },
  {
    to: "/templates",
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

export const pageTitles: Record<string, string> = Object.fromEntries(
  navItems.map((item) => [item.to, item.label]),
);

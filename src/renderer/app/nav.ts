import {
  Archive,
  Briefcase,
  CalendarDays,
  Compass,
  FolderOpen,
  Inbox,
  LayoutDashboard,
  type LucideIcon,
  NotebookTabs,
  Settings2,
  Sparkles,
  SquareKanban,
} from "lucide-react";

export type NavItem = {
  to: string;
  label: string;
  icon: LucideIcon;
  group: "workspace" | "library" | "system";
};

export const navItems: NavItem[] = [
  { to: "/today", label: "Today", icon: LayoutDashboard, group: "workspace" },
  {
    to: "/calendar",
    label: "Calendar",
    icon: CalendarDays,
    group: "workspace",
  },
  { to: "/inbox", label: "Inbox", icon: Inbox, group: "workspace" },
  { to: "/notes", label: "Notes", icon: NotebookTabs, group: "workspace" },
  { to: "/projects", label: "Projects", icon: Briefcase, group: "workspace" },
  { to: "/scrum", label: "Board", icon: SquareKanban, group: "workspace" },
  { to: "/files", label: "Files", icon: FolderOpen, group: "workspace" },
  { to: "/assistant", label: "Assistant", icon: Sparkles, group: "workspace" },
  { to: "/archive", label: "Archive", icon: Archive, group: "library" },
  { to: "/discover", label: "Discover", icon: Compass, group: "library" },
  { to: "/settings", label: "Settings", icon: Settings2, group: "system" },
];

export const navGroups: Array<{ id: NavItem["group"]; label: string }> = [
  { id: "workspace", label: "Workspace" },
  { id: "library", label: "Library" },
  { id: "system", label: "System" },
];

export const pageTitles: Record<string, string> = {
  "/today": "Today",
  "/calendar": "Calendar",
  "/overview": "Overview",
  "/notes": "Notes",
  "/scrum": "Board",
  "/projects": "Projects",
  "/files": "Files",
  "/assistant": "Assistant",
  "/discover": "Discover",
  "/inbox": "Inbox",
  "/archive": "Archive",
  "/settings": "Settings",
};

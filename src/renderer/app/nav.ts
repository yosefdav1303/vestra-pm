import {
  Archive,
  Briefcase,
  Compass,
  FolderOpen,
  Inbox,
  LayoutDashboard,
  type LucideIcon,
  NotebookTabs,
  Settings2,
  Shapes,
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
  {
    to: "/overview",
    label: "Overview",
    icon: LayoutDashboard,
    group: "workspace",
  },
  { to: "/notes", label: "Notes", icon: NotebookTabs, group: "workspace" },
  { to: "/scrum", label: "Scrum", icon: SquareKanban, group: "workspace" },
  { to: "/canvas", label: "Canvas", icon: Shapes, group: "workspace" },
  { to: "/projects", label: "Projects", icon: Briefcase, group: "workspace" },
  { to: "/files", label: "Files", icon: FolderOpen, group: "workspace" },
  { to: "/assistant", label: "Assistant", icon: Sparkles, group: "workspace" },
  { to: "/discover", label: "Discover", icon: Compass, group: "workspace" },
  { to: "/inbox", label: "Inbox", icon: Inbox, group: "library" },
  { to: "/archive", label: "Archive", icon: Archive, group: "library" },
  { to: "/settings", label: "Settings", icon: Settings2, group: "system" },
];

export const navGroups: Array<{ id: NavItem["group"]; label: string }> = [
  { id: "workspace", label: "Workspace" },
  { id: "library", label: "Library" },
  { id: "system", label: "System" },
];

export const pageTitles: Record<string, string> = {
  "/overview": "Overview",
  "/notes": "Notes",
  "/scrum": "Scrum",
  "/canvas": "Canvas",
  "/projects": "Projects",
  "/files": "Files",
  "/assistant": "Assistant",
  "/discover": "Discover",
  "/inbox": "Inbox",
  "/archive": "Archive",
  "/settings": "Settings",
};

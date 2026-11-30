import { ChartGantt, SquareKanban, Table2 } from "lucide-react";
import { NavLink } from "react-router-dom";
import { t } from "@/renderer/lib/i18n";
import { cn } from "@/renderer/lib/utils";

const views = [
  { to: "/tasks", label: "List", icon: Table2 },
  { to: "/scrum", label: "Board", icon: SquareKanban },
  { to: "/timeline", label: "Timeline", icon: ChartGantt },
];

/** Halaman yang tampil sebagai satu menu "Tasks" di sidebar. */
export const WORK_PATHS = views.map((view) => view.to);

/** Pindah antara tiga tampilan task: daftar, board sprint, dan timeline. */
export function WorkTabs({ flush = false }: { flush?: boolean }) {
  return (
    <nav
      className="seg"
      aria-label={t("Task views")}
      style={flush ? { margin: "14px 24px 0" } : undefined}
    >
      {views.map(({ to, label, icon: Icon }) => (
        <NavLink
          key={to}
          to={to}
          className={({ isActive }) => cn("seg-i", isActive && "on")}
        >
          <Icon />
          {t(label)}
        </NavLink>
      ))}
    </nav>
  );
}

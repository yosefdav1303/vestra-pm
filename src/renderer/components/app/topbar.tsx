import { ChevronRight } from "lucide-react";
import {
  createContext,
  Fragment,
  type ReactNode,
  useContext,
  useEffect,
  useState,
} from "react";
import { createPortal } from "react-dom";

type Slots = { crumbs: HTMLElement | null; actions: HTMLElement | null };

const TopbarContext = createContext<Slots>({ crumbs: null, actions: null });

/** Dipasang shell: menyediakan dua slot topbar untuk diisi halaman aktif. */
export function TopbarProvider({
  children,
}: {
  children: (refs: {
    crumbs: (node: HTMLElement | null) => void;
    actions: (node: HTMLElement | null) => void;
  }) => ReactNode;
}) {
  const [crumbs, setCrumbs] = useState<HTMLElement | null>(null);
  const [actions, setActions] = useState<HTMLElement | null>(null);
  return (
    <TopbarContext.Provider value={{ crumbs, actions }}>
      {children({ crumbs: setCrumbs, actions: setActions })}
    </TopbarContext.Provider>
  );
}

export type Crumb = string | { label: string; onClick: () => void };

/** Breadcrumb halaman, mis. `["Kerja", "Tasks"]`. Item terakhir ditebalkan. */
export function Crumbs({ items }: { items: Crumb[] }) {
  const { crumbs } = useContext(TopbarContext);
  const [mounted, setMounted] = useState(false);
  useEffect(() => setMounted(true), []);
  if (!crumbs || !mounted) return null;
  return createPortal(
    items.map((item, index) => {
      const label = typeof item === "string" ? item : item.label;
      if (index === items.length - 1) {
        return (
          <b key={label} className="trunc">
            {label}
          </b>
        );
      }
      return (
        <Fragment key={label}>
          {typeof item === "string" ? (
            <span className="trunc">{label}</span>
          ) : (
            <button type="button" className="trunc" onClick={item.onClick}>
              {label}
            </button>
          )}
          <ChevronRight />
        </Fragment>
      );
    }),
    crumbs,
  );
}

/** Aksi khusus halaman, tampil di kiri kolom cari pada topbar. */
export function TopActions({ children }: { children: ReactNode }) {
  const { actions } = useContext(TopbarContext);
  if (!actions) return null;
  return createPortal(children, actions);
}

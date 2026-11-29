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

/** Breadcrumb halaman, mis. `["Kerja", "Tasks"]`. Item terakhir ditebalkan. */
export function Crumbs({ items }: { items: string[] }) {
  const { crumbs } = useContext(TopbarContext);
  const [mounted, setMounted] = useState(false);
  useEffect(() => setMounted(true), []);
  if (!crumbs || !mounted) return null;
  return createPortal(
    items.map((item, index) =>
      index === items.length - 1 ? (
        <b key={`${index}-${item}`} className="trunc">
          {item}
        </b>
      ) : (
        <Fragment key={`${index}-${item}`}>
          <span className="trunc">{item}</span>
          <ChevronRight />
        </Fragment>
      ),
    ),
    crumbs,
  );
}

/** Aksi khusus halaman, tampil di kiri kolom cari pada topbar. */
export function TopActions({ children }: { children: ReactNode }) {
  const { actions } = useContext(TopbarContext);
  if (!actions) return null;
  return createPortal(children, actions);
}

import { useEffect, useRef } from "react";

/**
 * Pola keyboard untuk menu `role="menu"` versi Vestra: fokus pindah ke item
 * pertama saat menu terbuka, ArrowUp/ArrowDown berpindah antar item, dan fokus
 * dikembalikan ke elemen pemicu bila menu tertutup tanpa ada yang mengambil
 * alih fokus. Escape/outside-click tetap diurus pemanggil seperti sebelumnya.
 */
export function useMenuKeys<T extends HTMLElement = HTMLDivElement>(
  open: boolean,
) {
  const ref = useRef<T>(null);

  useEffect(() => {
    if (!open) return;
    const menu = ref.current;
    if (!menu) return;
    const trigger = document.activeElement as HTMLElement | null;
    const items = () =>
      Array.from(
        menu.querySelectorAll<HTMLElement>('[role="menuitem"]'),
      ).filter((item) => !item.hasAttribute("disabled"));
    items()[0]?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
      event.preventDefault();
      const list = items();
      if (list.length === 0) return;
      const index = list.indexOf(document.activeElement as HTMLElement);
      const step = event.key === "ArrowDown" ? 1 : -1;
      list[(index + step + list.length) % list.length]?.focus();
    };
    menu.addEventListener("keydown", onKeyDown);
    return () => {
      menu.removeEventListener("keydown", onKeyDown);
      if (
        document.activeElement === document.body &&
        trigger &&
        trigger.isConnected
      ) {
        trigger.focus();
      }
    };
  }, [open]);

  return ref;
}

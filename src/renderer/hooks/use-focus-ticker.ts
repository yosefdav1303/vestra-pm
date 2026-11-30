import { useEffect, useState } from "react";
import { focusRemaining, useFocusStore } from "@/renderer/stores/focus-store";

/** Menjalankan timer fokus tiap detik dan mengembalikan sisa detiknya. */
export function useFocusTicker(): number {
  const tick = useFocusStore((state) => state.tick);
  const running = useFocusStore((state) => state.running);
  const endsAt = useFocusStore((state) => state.endsAt);
  const [, setBeat] = useState(0);

  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => {
      tick();
      setBeat((value) => value + 1);
    }, 1_000);
    return () => window.clearInterval(timer);
  }, [running, tick]);

  return focusRemaining({ running, endsAt });
}

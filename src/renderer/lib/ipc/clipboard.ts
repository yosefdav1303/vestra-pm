import { call, isDesktop } from "./client";

/** Clipboard OS lewat backend desktop; fallback browser untuk dev web. */
export async function writeClipboardText(text: string): Promise<void> {
  if (isDesktop()) return call<void>("copy_text", { text });
  await navigator.clipboard.writeText(text);
}

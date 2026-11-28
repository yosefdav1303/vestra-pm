import { call } from "./ipc/client";

/** Notch dibuat lazy dari Rust, lalu ditutup permanen saat disembunyikan. */
export async function toggleNotchWindow(): Promise<"shown" | "hidden"> {
  return call<"shown" | "hidden">("toggle_notch_window");
}

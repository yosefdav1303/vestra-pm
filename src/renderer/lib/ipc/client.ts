import { invoke } from "@tauri-apps/api/core";
import { t } from "@/renderer/lib/i18n";

/** Error seragam untuk semua perintah IPC. Pesan asli dari Rust dipertahankan. */
export class AppError extends Error {
  readonly command: string;

  constructor(message: string, command: string, cause?: unknown) {
    super(message);
    this.name = "AppError";
    this.command = command;
    if (cause !== undefined) this.cause = cause;
  }
}

export const isDesktop = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function describe(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return JSON.stringify(error);
}

/** Panggil perintah Tauri dan ubah penolakan menjadi AppError. */
export async function call<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!isDesktop()) {
    throw new AppError(
      t(
        'Command "{0}" is only available in the desktop app. Run `bun run dev`.',
        command,
      ),
      command,
    );
  }

  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new AppError(describe(error), command, error);
  }
}

/**
 * Seperti `call`, tetapi hasilnya divalidasi dan dipetakan lewat parser.
 * Semua data yang masuk ke React harus melewati fungsi ini agar tipe
 * di sisi TypeScript benar-benar cocok dengan isi Rust.
 */
export async function callParsed<T>(
  command: string,
  parse: (value: unknown) => T,
  args?: Record<string, unknown>,
): Promise<T> {
  const raw = await call<unknown>(command, args);
  try {
    return parse(raw);
  } catch (error) {
    throw new AppError(
      t('Response "{0}" does not match the expected schema.', command),
      command,
      error,
    );
  }
}

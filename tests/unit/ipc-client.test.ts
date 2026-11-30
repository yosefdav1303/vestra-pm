import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  AppError,
  call,
  callParsed,
  isDesktop,
} from "@/renderer/lib/ipc/client";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));

function setDesktop(active: boolean) {
  if (active) {
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      value: {},
      configurable: true,
    });
    return;
  }

  Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
}

beforeEach(() => {
  invokeMock.mockReset();
  setDesktop(true);
});

describe("isDesktop", () => {
  it("mendeteksi jembatan Tauri", () => {
    expect(isDesktop()).toBe(true);
    setDesktop(false);
    expect(isDesktop()).toBe(false);
  });
});

describe("call", () => {
  it("meneruskan nama perintah dan argumen apa adanya", async () => {
    invokeMock.mockResolvedValue({ ok: true });

    const result = await call<{ ok: boolean }>("create_note", {
      title: "Judul",
    });

    expect(result).toEqual({ ok: true });
    expect(invokeMock).toHaveBeenCalledWith("create_note", { title: "Judul" });
  });

  it("membungkus penolakan Rust menjadi AppError", async () => {
    invokeMock.mockRejectedValue("Unsupported provider type");

    const failure = call("save_provider_settings");

    await expect(failure).rejects.toBeInstanceOf(AppError);
    await expect(failure).rejects.toMatchObject({
      message: "Unsupported provider type",
      command: "save_provider_settings",
    });
  });

  it("menolak perintah saat berjalan di browser", async () => {
    setDesktop(false);

    await expect(call("list_notes")).rejects.toMatchObject({
      name: "AppError",
      command: "list_notes",
    });
    expect(invokeMock).not.toHaveBeenCalled();
  });
});

describe("callParsed", () => {
  it("mengembalikan hasil parser, bukan payload mentah", async () => {
    invokeMock.mockResolvedValue({ id: 1, title: "Catatan" });

    const result = await callParsed(
      "get_note",
      (value) => (value as { title: string }).title,
      { noteId: 1 },
    );

    expect(result).toBe("Catatan");
  });

  it("menandai respons yang tidak cocok schema", async () => {
    invokeMock.mockResolvedValue({ id: "bukan-angka" });

    const failure = callParsed("list_notes", () => {
      throw new Error("bentuk salah");
    });

    await expect(failure).rejects.toBeInstanceOf(AppError);
    await expect(failure).rejects.toThrow(/does not match the expected schema/);
  });
});

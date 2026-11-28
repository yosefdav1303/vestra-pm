import { describe, expect, it } from "vitest";
import {
  COLLAPSED_NOTCH,
  collapsedNotchSize,
  EXPANDED_NOTCH,
} from "@/renderer/notch";

describe("notch layout", () => {
  it("memakai kapsul pendek saat idle dan panel lebih lega saat hover", () => {
    expect(COLLAPSED_NOTCH).toEqual({ width: 148, height: 36 });
    expect(EXPANDED_NOTCH).toEqual({ width: 420, height: 390 });
  });

  it("hanya memanjang saat ada lyrics aktif", () => {
    expect(collapsedNotchSize(false)).toEqual(COLLAPSED_NOTCH);
    expect(collapsedNotchSize(true)).toEqual({ width: 280, height: 36 });
  });
});

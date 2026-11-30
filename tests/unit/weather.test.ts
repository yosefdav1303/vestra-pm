import { describe, expect, it } from "vitest";
import { parseNotchSettings } from "@/renderer/lib/notch-settings";
import { levelPercent, weatherLook } from "@/renderer/lib/weather";

describe("weatherLook", () => {
  it("memetakan kode WMO ke ikon", () => {
    expect(weatherLook(0, true).icon).toBe("clear");
    expect(weatherLook(0, false).icon).toBe("night");
    expect(weatherLook(3, true).icon).toBe("cloud");
    expect(weatherLook(63, true).icon).toBe("rain");
    expect(weatherLook(81, false).icon).toBe("rain");
    expect(weatherLook(95, true).icon).toBe("storm");
    expect(weatherLook(999, true).icon).toBe("storm");
    expect(weatherLook(10, true).icon).toBe("cloud");
  });
});

describe("levelPercent", () => {
  it("membatasi 0–100", () => {
    expect(levelPercent(-4)).toBe(0);
    expect(levelPercent(41.6)).toBe(42);
    expect(levelPercent(180)).toBe(100);
  });
});

describe("weatherCity", () => {
  it("kosong secara bawaan dan dipangkas", () => {
    expect(parseNotchSettings(null).weatherCity).toBe("");
    expect(parseNotchSettings('{"weatherCity":"  Bandung "}').weatherCity).toBe(
      "Bandung",
    );
    expect(parseNotchSettings('{"weatherCity":5}').weatherCity).toBe("");
  });
});

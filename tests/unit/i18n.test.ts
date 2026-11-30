import { describe, expect, it } from "vitest";
import { getLang, t } from "@/renderer/lib/i18n";
import { ID } from "@/renderer/lib/i18n-id";

describe("i18n", () => {
  it("defaults to English and fills placeholders", () => {
    expect(getLang()).toBe("en");
    expect(t("Save")).toBe("Save");
    expect(t("{0} overdue · {1} today", 2, 3)).toBe("2 overdue · 3 today");
  });

  it("keeps placeholders intact in every Indonesian entry", () => {
    for (const [en, id] of Object.entries(ID)) {
      const want = (en.match(/\{\d+\}/g) ?? []).sort().join();
      const got = (id.match(/\{\d+\}/g) ?? []).sort().join();
      expect(got, en).toBe(want);
    }
  });
});

import { describe, expect, it } from "vitest";
import { mediaPollingInterval } from "@/renderer/hooks/use-media";

describe("media polling", () => {
  it("uses a short interval while media is playing", () => {
    expect(mediaPollingInterval(true)).toBe(250);
  });

  it("uses a calmer interval when media is paused", () => {
    expect(mediaPollingInterval(false)).toBe(1000);
  });
});

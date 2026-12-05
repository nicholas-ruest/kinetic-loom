import { describe, expect, it } from "vitest";
import { distance, metricTone, percent } from "./format";

describe("display formatting", () => {
  it("formats bounded metrics", () => {
    expect(percent(0.736)).toBe("74%");
    expect(distance(0.314)).toBe("3.14 m");
  });

  it("assigns meaningful metric tones", () => {
    expect(metricTone(0.9)).toBe("high");
    expect(metricTone(0.55)).toBe("mid");
    expect(metricTone(0.2)).toBe("low");
  });
});

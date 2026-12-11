import { describe, expect, it } from "vitest";
import { modelPresets, toMono } from "./audio";

describe("toMono", () => {
  it("averages channels", () => {
    const mono = toMono([
      new Float32Array([1, 0, 0.5]),
      new Float32Array([0, 0, 0.5]),
    ]);
    expect(Array.from(mono)).toEqual([0.5, 0, 0.5]);
  });

  it("uses the shortest channel and handles no channels", () => {
    expect(
      toMono([new Float32Array([1, 1]), new Float32Array([1])]).length,
    ).toBe(1);
    expect(toMono([]).length).toBe(0);
  });
});

describe("modelPresets", () => {
  it("downloads over https into plain file names", () => {
    for (const preset of modelPresets) {
      expect(preset.url.startsWith("https://")).toBe(true);
      expect(preset.file).toMatch(/^[A-Za-z0-9][A-Za-z0-9._-]*$/);
      expect(preset.url.endsWith(preset.file)).toBe(true);
    }
  });
});

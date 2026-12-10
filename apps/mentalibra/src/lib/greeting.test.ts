import { describe, expect, it } from "vitest";
import { greeting } from "./greeting";

const at = (h: number) => new Date(2026, 11, 10, h, 0, 0);

describe("greeting", () => {
  it("passt sich der Tageszeit an", () => {
    expect(greeting(at(3))).toBe("Gute Nacht");
    expect(greeting(at(7))).toBe("Guten Morgen");
    expect(greeting(at(14))).toBe("Guten Tag");
    expect(greeting(at(20))).toBe("Guten Abend");
  });
});

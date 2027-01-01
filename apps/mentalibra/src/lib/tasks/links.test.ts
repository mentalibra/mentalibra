import { describe, expect, it } from "vitest";
import { hostOf, splitNotes } from "./links";

const links = (notes: string) =>
  splitNotes(notes).flatMap(({ address }) => address ?? []);

describe("splitNotes", () => {
  it("keeps every character", () => {
    const notes =
      "Size 31, see https://example.org/boots?a=1&b=2.\nOr (http://example.com)!";
    const parts = splitNotes(notes);
    expect(parts.map(({ text }) => text).join("")).toBe(notes);
    expect(parts.filter(({ address }) => address).map((p) => p.text)).toEqual([
      "https://example.org/boots?a=1&b=2",
      "http://example.com",
    ]);
    expect(splitNotes("")).toEqual([]);
    expect(splitNotes("Size 31")).toEqual([{ text: "Size 31", address: null }]);
  });

  it("keeps brackets that belong to the address", () => {
    expect(links("https://example.org/Boot_(shoe)")).toEqual([
      "https://example.org/Boot_(shoe)",
    ]);
    expect(links("[https://example.org/a].")).toEqual([
      "https://example.org/a",
    ]);
  });

  it("opens nothing but pages on the web", () => {
    for (const notes of [
      "javascript:alert(1)",
      "file:///etc/passwd",
      "intent://example.org#Intent;end",
      "mailto:a@example.org",
      "tel:123",
      "xhttps://example.org",
      "https://",
      "example.org",
    ]) {
      expect(links(notes), notes).toEqual([]);
    }
  });

  it("shows where a link really leads", () => {
    const [pretends] = links("https://my-bank.example@evil.example/login");
    expect(hostOf(pretends!)).toBe("evil.example");
    // A letter from another alphabet that looks like an a.
    const [foreign] = links("https://ex\u0430mple.org");
    expect(foreign).toMatch(/^https:\/\/xn--/);
  });
});

import { describe, expect, it } from "vitest";
import {
  keepChecked,
  suggestItems,
  toggled,
  type ItemGroup,
  type ItemRow,
} from "./lists.ts";

const row = (text: string, task: ItemRow["task"] = null): ItemRow => ({
  key: { item_id: text, is_private: false },
  list_name: "Drugstore",
  draft: { text, store: null, urgency: null },
  task,
});

const group = (store: string | null, texts: string): ItemGroup => ({
  store,
  items: [...texts].map((text) => row(text)),
});

const shown = (groups: ItemGroup[]) =>
  groups.map(({ store, items }) => [
    store,
    items.map(({ draft }) => draft.text).join(""),
  ]);

describe("suggestItems", () => {
  const done = [
    row("Hand soap"),
    row("Shampoo"),
    row("hand soap"),
    row("Soap dish"),
    row("Soap for shoes", "Open"),
    row("Soapstone"),
    row("Old soap"),
  ];
  const suggest = (typed: string) =>
    suggestItems(typed, done).map(({ draft }) => draft.text);

  it("finds at most three things that were on the list before, once each", () => {
    expect(suggest(" SOAP ")).toEqual(["Hand soap", "Soap dish", "Soapstone"]);
  });

  it("waits for the second letter", () => {
    expect(suggest("s ")).toEqual([]);
    expect(suggest("sha")).toEqual(["Shampoo"]);
  });
});

describe("keepChecked", () => {
  const before = [group("Aldi", "AB"), group("Rewe", "C"), group(null, "DEF")];

  it("leaves what was checked off where it was", () => {
    const after = [group("Aldi", "A"), group(null, "DF")];
    const kept = keepChecked(before, after, new Set(["B", "C", "E"]));
    expect(shown(kept)).toEqual([
      ["Aldi", "AB"],
      ["Rewe", "C"],
      [null, "DEF"],
    ]);
  });

  it("drops what somebody else checked off, and shows what is new", () => {
    const after = [group("Aldi", "AX"), group(null, "DEF")];
    const kept = keepChecked(before, after, new Set());
    expect(shown(kept)).toEqual(shown(after));
  });

  it("does not show anything twice", () => {
    const kept = keepChecked(before, before, new Set(["A"]));
    expect(shown(kept)).toEqual(shown(before));
  });
});

describe("toggled", () => {
  it("adds and removes one key and leaves the old set alone", () => {
    const before = new Set(["a"]);
    expect([...toggled(before, "b")]).toEqual(["a", "b"]);
    expect([...toggled(before, "a")]).toEqual([]);
    expect([...before]).toEqual(["a"]);
  });
});

import { describe, expect, it } from "vitest";
import {
  groupByKind,
  kindText,
  mostLikely,
  type SizeKind,
  type SizeRow,
} from "./sizes.ts";

const row = (value: string, is_latest: boolean): SizeRow => ({
  size_id: value,
  kind: { kind: "Shoes" },
  value,
  measured_on: "2026-12-24",
  is_latest,
  is_from_answer: false,
});

const person = (person_id: string, is_member: boolean) => ({
  person_id,
  name: person_id,
  is_member,
  is_me: false,
});

describe("sizes", () => {
  it("name what they are for", () => {
    const text = (kind: SizeKind) => kindText("de", kind);
    expect(text({ kind: "Shoes" })).toBe("Schuhe");
    expect(text({ kind: "Other", value: "Helm" })).toBe("Helm");
  });

  it("stand together by kind, the latest first", () => {
    const rows = [row("31", true), row("30", false), row("122", true)];
    const values = groupByKind(rows).map((group) => group.map((r) => r.value));
    expect(values).toEqual([["31", "30"], ["122"]]);
    expect(groupByKind([])).toEqual([]);
  });

  it("are mostly for whoever is cared for", () => {
    const adults = [person("a", true), person("b", true)];
    expect(mostLikely([...adults, person("c", false)])).toBe("c");
    expect(mostLikely(adults)).toBe("a");
    expect(mostLikely([])).toBe("");
  });
});

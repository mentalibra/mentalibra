import { describe, expect, it } from "vitest";
import {
  detailsText,
  fitRows,
  fitSheet,
  pictureOf,
  symbolNames,
  weekOf,
  type WeekPlanDay,
  type WeekPlanRow,
} from "./weekplan";

const row = (change: Partial<WeekPlanRow> = {}): WeekPlanRow => ({
  target: { kind: "Event", value: "1" },
  title: "Swimming",
  symbol: null,
  time: "15:30:00",
  every_weeks: 1,
  person_names: ["Mia"],
  ...change,
});

const rows = (count: number) => Array.from({ length: count }, () => row());

/** A day with so many boxes in each part. */
const day = (morning: number, afternoon = 0, evening = 0): WeekPlanDay => ({
  morning: rows(morning),
  afternoon: rows(afternoon),
  evening: rows(evening),
});

describe("fitSheet", () => {
  it("has large boxes for children if there is room", () => {
    const size = fitSheet([day(1, 2, 1), day(0)], "Children");
    expect(size).toEqual({
      boxHeight: 36,
      slots: { morning: 1, afternoon: 2, evening: 1 },
    });
    expect(fitSheet([day(1)], "Adults").boxHeight).toBe(15);
  });

  it("makes the boxes smaller, but never too small to read", () => {
    const heights = [4, 5, 6, 10, 13, 18, 19, 50].map(
      (count) => fitSheet([day(count - 2, 1, 1)], "Children").boxHeight,
    );
    expect(heights).toEqual([36, 28, 24, 15, 12, 9, 9, 9]);
  });

  it("takes room from the fullest part only", () => {
    const { slots } = fitSheet([day(2, 30, 1), day(1, 3, 3)], "Adults");
    expect(slots).toEqual({ morning: 2, afternoon: 13, evening: 3 });
  });
});

describe("fitRows", () => {
  it("shows everything that fits", () => {
    expect(fitRows(rows(3), 3)).toEqual({ shown: rows(3), more: 0 });
  });

  it("says how many are left out", () => {
    const { shown, more } = fitRows(rows(5), 3);
    expect([shown.length, more]).toEqual([2, 3]);
  });
});

describe("pictureOf", () => {
  it("has a picture for every name and a name for every picture", () => {
    const pictures = Object.keys(import.meta.glob("./pictures/*.svg"));
    const names = Object.keys(symbolNames);
    expect(names.map((name) => `./pictures/${name}.svg`).sort()).toEqual(
      pictures.sort(),
    );
    expect(names.filter((name) => pictureOf(name) === null)).toEqual([]);
  });

  it("shows none for what only a newer app knows", () => {
    expect(pictureOf("spaceship")).toBeNull();
    expect(pictureOf("../pictures/school")).toBeNull();
    expect(pictureOf(null)).toBeNull();
  });
});

describe("detailsText", () => {
  it("has what is chosen", () => {
    const all = { times: true, names: true };
    expect(detailsText("en", row(), all)).toBe("15:30 · Mia");
    expect(detailsText("en", row({ every_weeks: 2 }), all)).toBe(
      "15:30 · every 2 weeks · Mia",
    );
    expect(detailsText("en", row(), { times: false, names: false })).toBe("");
    expect(detailsText("en", row({ time: null }), all)).toBe("Mia");
  });
});

describe("weekOf", () => {
  it("goes from Monday to Sunday", () => {
    for (const day of ["2026-12-28", "2026-12-31", "2027-01-03"]) {
      const { monday, sunday } = weekOf(day);
      const text = [monday, sunday].map((date) => date.toDateString());
      expect(text, day).toEqual(["Mon Dec 28 2026", "Sun Jan 03 2027"]);
    }
  });
});

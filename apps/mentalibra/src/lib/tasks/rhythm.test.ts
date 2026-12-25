import { describe, expect, it } from "vitest";
import {
  firstDate,
  isPossibleEvery,
  rhythmText,
  weekdayOf,
  type Rhythm,
} from "./rhythm";

const weeks = (every: number, ...weekdays: number[]): Rhythm => ({
  every,
  unit: "Weeks",
  weekdays,
});

describe("rhythmText", () => {
  it("reads like a sentence", () => {
    const days = (every: number): Rhythm => ({
      every,
      unit: "Days",
      weekdays: [],
    });
    expect(rhythmText("en", days(1))).toBe("every day");
    expect(rhythmText("de", days(3))).toBe("alle 3 Tage");
    expect(rhythmText("en", weeks(1, 1))).toBe("every week on Monday");
    expect(rhythmText("de", weeks(2, 4, 1))).toBe(
      "alle 2 Wochen am Montag und Donnerstag",
    );
  });
});

describe("isPossibleEvery", () => {
  it("takes whole numbers from 1 to 999", () => {
    expect([1, 999].every(isPossibleEvery)).toBe(true);
    expect([null, 0, -1, 1.5, 1000].some(isPossibleEvery)).toBe(false);
  });
});

describe("firstDate", () => {
  it("knows the weekday", () => {
    expect(weekdayOf("2026-12-28")).toBe(1);
    expect(weekdayOf("2026-12-27")).toBe(7);
  });

  it("is the day itself or the next one that fits", () => {
    // A Thursday.
    expect(firstDate("2026-12-31", weeks(1, 4))).toBe("2026-12-31");
    expect(firstDate("2026-12-31", weeks(1, 1, 7))).toBe("2027-01-03");
    expect(firstDate("2026-12-31", weeks(2, 1))).toBe("2027-01-11");
  });

  it("is the day itself without weekdays", () => {
    expect(firstDate("2026-12-31", weeks(1))).toBe("2026-12-31");
    const monthly: Rhythm = { every: 2, unit: "Months", weekdays: [] };
    expect(firstDate("2026-12-31", monthly)).toBe("2026-12-31");
  });
});

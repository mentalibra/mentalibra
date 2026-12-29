import { describe, expect, it } from "vitest";
import type { Page } from "../household/setup";
import { pageBefore, tabs, type FramedPageName } from "./navigation";

const framed: Record<FramedPageName, true> = {
  today: true,
  tasks: true,
  calendar: true,
  lists: true,
  more: true,
  responsibilities: true,
  routines: true,
  weekPlan: true,
  birthdays: true,
  sizes: true,
  settings: true,
  household: true,
  private: true,
  vault: true,
  pairing: true,
  newSheet: true,
  feeds: true,
  background: true,
  wake: true,
  backup: true,
};
const framedNames = Object.keys(framed) as FramedPageName[];

describe("pageBefore", () => {
  it("leads out of the app in at most three steps from every page", () => {
    for (const start of framedNames) {
      let name: FramedPageName | null = start;
      let steps = 0;
      while (name !== null && steps < 4) {
        name = pageBefore(name);
        steps += 1;
      }
      expect(name, start).toBeNull();
      expect(steps, start).toBeLessThanOrEqual(3);
    }
  });

  it("leaves the app only from today", () => {
    expect(framedNames.filter((name) => pageBefore(name) === null)).toEqual([
      "today",
    ]);
  });

  it("leads from every other tab to today", () => {
    for (const tab of tabs.slice(1)) expect(pageBefore(tab)).toBe("today");
  });

  it("leads from a page behind “More” back to it", () => {
    expect(pageBefore("private")).toBe("more");
    expect(pageBefore("newSheet")).toBe("more");
    expect(pageBefore("backup")).toBe("more");
  });

  it("has nowhere to go while setting up or unlocking", () => {
    const names: Page["name"][] = [
      "setup",
      "unlock",
      "join",
      "recoverySheet",
      "wakeStep",
    ];
    for (const name of names) expect(pageBefore(name)).toBeNull();
  });
});

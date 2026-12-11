import { describe, expect, it } from "vitest";
import {
  deviationMinutes,
  FIRST_ID,
  planTestReminders,
  reminderStatus,
} from "./reminders";

const at = (h: number, m: number, s = 0) =>
  new Date(2026, 11, 11, h, m, s).getTime();

describe("planTestReminders", () => {
  it("starts at the next whole minute and covers 24 h", () => {
    const plan = planTestReminders(at(10, 0, 30));
    expect(plan.map((r) => r.id)).toEqual([
      FIRST_ID,
      FIRST_ID + 1,
      FIRST_ID + 2,
      FIRST_ID + 3,
    ]);
    expect(plan[0].at).toBe(at(10, 3));
    expect(plan[1].at).toBe(at(10, 31));
    expect(plan[2].at).toBe(at(18, 1));
    expect(plan[3].at).toBe(at(10, 1) + 24 * 3_600_000);
    expect(plan[3].label).toBe("24 h");
  });

  it("keeps an exact minute as start", () => {
    expect(planTestReminders(at(9, 0))[0].at).toBe(at(9, 2));
  });
});

describe("reminderStatus", () => {
  const reminder = { id: 1, at: at(12, 0), label: "x" };
  it("is waiting while pending before its time", () => {
    expect(reminderStatus(reminder, [1], at(11, 0))).toBe("waiting");
  });
  it("is due once its time has passed", () => {
    expect(reminderStatus(reminder, [], at(12, 1))).toBe("due");
    expect(reminderStatus(reminder, [1], at(12, 1))).toBe("due");
  });
  it("is missing if Android dropped it before its time", () => {
    expect(reminderStatus(reminder, [2], at(11, 0))).toBe("missing");
  });
});

describe("deviationMinutes", () => {
  it("rounds to minutes, negative when early", () => {
    expect(deviationMinutes(at(12, 0), at(12, 3, 20))).toBe(3);
    expect(deviationMinutes(at(12, 0), at(11, 59))).toBe(-1);
    expect(deviationMinutes(at(12, 0), at(12, 0, 20))).toBe(0);
  });
});

import { describe, expect, it } from "vitest";
import {
  emptyTemplate,
  newRoutine,
  routineTemplates,
} from "./routineTemplates.ts";
import { moved, stepsText, typedMinutes, weekdaysText } from "./routines.ts";

const persons = [
  { person_id: "a", name: "Alex", is_member: true, is_me: false },
  { person_id: "b", name: "Sam", is_member: true, is_me: true },
  { person_id: "c", name: "Mia", is_member: false, is_me: false },
];

describe("newRoutine", () => {
  it("takes the texts of the language and whoever creates it", () => {
    const [evening] = routineTemplates;
    const routine = newRoutine("de", evening!, persons);
    expect(routine.title).toBe("Abend");
    expect(routine.steps.map(({ title }) => title)).toContain("Kochen");
    expect(routine.steps.map(({ is_break }) => is_break)).toEqual([
      false,
      false,
      true,
      false,
      false,
    ]);
    expect(routine.member_ids).toEqual(["b"]);
    expect(routine.person_ids).toEqual([]);
  });

  it("can begin with nothing", () => {
    const routine = newRoutine("en", emptyTemplate, persons);
    expect([routine.title, routine.steps]).toEqual(["", []]);
  });
});

describe("moved", () => {
  it("moves one item by one place", () => {
    expect(moved(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
    expect(moved(["a", "b", "c"], 2, -1)).toEqual(["a", "c", "b"]);
  });

  it("stops at both ends", () => {
    expect(moved(["a", "b"], 0, -1)).toEqual(["a", "b"]);
    expect(moved(["a", "b"], 1, 1)).toEqual(["a", "b"]);
  });
});

describe("typedMinutes", () => {
  it("refuses what is no number of minutes", () => {
    expect([30, null, 0, -5, 2.5, 70_000].map(typedMinutes)).toEqual([
      30, 0, 0, 0, 0, 0,
    ]);
  });
});

describe("texts", () => {
  it("name the days in the order of the week", () => {
    expect(weekdaysText("en", [5, 1])).toBe("Mon and Fri");
    expect(weekdaysText("de", [1, 2, 3, 4, 5, 6, 7])).toBe("Jeden Tag");
    expect(weekdaysText("en", [])).toBe("");
  });

  it("name the steps with their minutes", () => {
    const step = { step_id: null, is_break: false };
    const steps = [
      { ...step, title: "Cook", minutes: 30 },
      { ...step, title: "Eat", minutes: 40 },
    ];
    expect(stepsText(steps)).toBe("Cook (30), Eat (40)");
  });
});

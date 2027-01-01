import { describe, expect, it } from "vitest";
import {
  emptyTemplate,
  newRoutine,
  routineTemplates,
} from "./routineTemplates.ts";
import {
  moved,
  stepsText,
  suggestionText,
  typedMinutes,
  weekdaysText,
  withSuggestion,
  type Suggestion,
} from "./routines.ts";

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

describe("suggestions", () => {
  const draft = {
    ...newRoutine("en", emptyTemplate, persons),
    goal_time: "20:00:00",
    steps: [
      { step_id: "1", title: "Cook", minutes: 30, is_break: false },
      { step_id: "2", title: "Eat", minutes: 40, is_break: false },
    ],
  };
  const suggested = (suggestion: Suggestion | null) =>
    withSuggestion({
      routine_id: "r",
      title: "Evening",
      starts_at: "18:50:00",
      other_time_zone: null,
      person_names: [],
      paused_until: null,
      draft,
      other_steps: [],
      is_readable: true,
      suggestion,
    });

  it("change one step", () => {
    const longer: Suggestion = {
      kind: "LongerStep",
      value: {
        step_id: "2",
        title: "Eat",
        minutes: 55,
        starts_at: "18:35:00",
      },
    };
    expect(suggestionText("en", longer)).toBe(
      "Eat usually takes about 55 minutes. Shall I plan more time for it? Then it begins at 18:35.",
    );
    const [cook, eat] = draft.steps;
    const steps = [cook, { ...eat, minutes: 55 }];
    expect(suggested(longer)).toEqual({ ...draft, steps });
  });

  it("move the goal", () => {
    const later: Suggestion = {
      kind: "LaterStart",
      value: { usual_start: "19:15:00", goal_time: "20:25:00" },
    };
    expect(suggestionText("de", later)).toBe(
      "Meist geht es gegen 19:15 los. Passt euch 20:25 als Ziel besser?",
    );
    expect(suggested(later)).toEqual({ ...draft, goal_time: "20:25:00" });
    expect(suggested(null)).toBe(draft);
  });
});

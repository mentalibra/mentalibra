import { describe, expect, it } from "vitest";
import type { SizeKind } from "../sizes/sizes.ts";
import {
  adSteps,
  daysText,
  newTaskFields,
  toAfter,
  toAfterFields,
  toFields,
  toSteps,
  type NextStep,
  type NextTask,
  type Question,
} from "./nextSteps.ts";

const task = (changes: Partial<NextTask> = {}): NextStep => ({
  kind: "CreateTask",
  value: {
    step_id: "aa",
    title: "Extend the ad",
    after_days: 50,
    repeat_every_days: 50,
    ends_after_days: 200,
    question: null,
    next_steps: [],
    ...changes,
  },
});

describe("the fields of what follows", () => {
  it("give back the steps they began with", () => {
    const steps: NextStep[] = [
      task(),
      task({
        ends_after_days: null,
        repeat_every_days: null,
        next_steps: [task(), { kind: "EndGroup" }],
      }),
      { kind: "EndSeries" },
    ];
    expect(toSteps(toFields(steps))).toEqual(steps);
    expect(toSteps(toFields([]))).toEqual([]);
  });

  it("give back every question", () => {
    const size = (size: SizeKind): Question => ({
      kind: "Size",
      value: { person_id: "aa", size, on_new: [task()] },
    });
    for (const question of [
      { kind: "YesNo", value: { on_yes: [task()], on_no: [] } } as Question,
      size({ kind: "Shoes" }),
      size({ kind: "Other", value: "Helmet" }),
    ]) {
      const given = toAfter(toAfterFields(question, []));
      expect(given).toEqual({ question, next_steps: [] });
      const later = [task({ question, next_steps: [] })];
      expect(toSteps(toFields(later))).toEqual(later);
    }
  });

  it("know that the end of all is also the end of one", () => {
    const [series, group] = [{ kind: "EndSeries" }, { kind: "EndGroup" }] as [
      NextStep,
      NextStep,
    ];
    expect(toFields([series, group]).ending).toBe("EndGroup");
    expect(toFields([group, series]).ending).toBe("EndGroup");
  });

  it("make days that are missing or odd something the app refuses", () => {
    const [step] = toSteps({
      ending: "",
      tasks: [{ ...newTaskFields(), after_days: null, repeat_every_days: 0 }],
    });
    expect(step).toMatchObject({
      value: { after_days: 1000, repeat_every_days: 1000 },
    });
    for (const after_days of [-1, 1.5, 70000]) {
      const tasks = [{ ...newTaskFields(), after_days }];
      const [step] = toSteps({ ending: "", tasks });
      expect(step).toMatchObject({ value: { after_days: 1000 } });
    }
  });

  it("have no end without coming back", () => {
    const tasks = [{ ...newTaskFields(), ends_after_days: 9 }];
    const [step] = toSteps({ ending: "", tasks });
    expect(step).toMatchObject({
      value: { repeat_every_days: null, ends_after_days: null },
    });
  });
});

it("asks whether it is sold, and then all of it is over", () => {
  const steps = toSteps(adSteps("en"));
  expect(steps).toHaveLength(3);
  expect(steps[0]).toMatchObject({
    value: {
      repeat_every_days: 7,
      question: { kind: "YesNo", value: { on_yes: [{ kind: "EndGroup" }] } },
    },
  });
  expect(steps[1]).toMatchObject({
    value: { question: { value: { on_yes: [{ kind: "CreateTask" }] } } },
  });
});

it("says in short when a next task is due", () => {
  const text = (after_days: number | null, repeat_every_days: number | null) =>
    daysText("en", { ...newTaskFields(), after_days, repeat_every_days });
  expect(text(7, null)).toBe("7 days later");
  expect(text(1, 1)).toBe("1 day later, then every day");
  expect(text(0, 50)).toBe("0 days later, then every 50 days");
  expect(text(null, null)).toBe("");
  expect(text(7, 0)).toBe("");
});

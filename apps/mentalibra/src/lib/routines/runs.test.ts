import { describe, expect, it } from "vitest";
import {
  currentStep,
  goalText,
  nextStep,
  type RunStepState,
  type RunSummary,
} from "./runs.ts";

const run = (
  states: RunStepState[],
  other: Partial<RunSummary> = {},
): RunSummary => ({
  key: { routine_id: "1", day: "2027-01-07" },
  title: "Evening",
  state: "Running",
  steps: states.map((state, index) => ({
    step: {
      step_id: String(index),
      title: `Step ${index}`,
      begins: "18:00:00",
      minutes: 30,
      is_break: false,
    },
    extra_minutes: 0,
    state,
  })),
  goal_time: "20:00:00",
  expected_time: null,
  spare_minutes: null,
  other_time_zone: null,
  ...other,
});

describe("the big button", () => {
  const next = (states: RunStepState[]) => nextStep(run(states))?.step.step_id;

  it("begins the step after the current one", () => {
    expect(next(["Ahead", "Ahead"])).toBe("0");
    expect(next(["Done", "Current", "Ahead", "Ahead"])).toBe("2");
    expect(next(["LeftOut", "Current", "Ahead"])).toBe("2");
    expect(next(["Done", "Current"])).toBeUndefined();
  });

  it("can go on after somebody finished too early", () => {
    expect(next(["Done", "LeftOut"])).toBe("1");
  });
});

it("knows the current step", () => {
  expect(currentStep(run(["Done", "Current"]))?.step.step_id).toBe("1");
  expect(currentStep(run(["Ahead"]))).toBeNull();
});

describe("goalText", () => {
  const say = (other: Partial<RunSummary>) =>
    goalText("en", run(["Current"], other));

  it("names the goal, or the new one", () => {
    expect(say({})).toBe("Done by 20:00");
    expect(say({ expected_time: "20:30:00" })).toBe("Then done by 20:30");
    expect(say({ spare_minutes: 10 })).toBe(
      "Done by 20:00 · 10 minutes to spare",
    );
  });

  it("says when it is over", () => {
    expect(say({ state: "Finished" })).toBe("Done for today.");
    expect(say({ state: "Skipped" })).toBe("Not today.");
  });
});

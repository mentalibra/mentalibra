/** Calls of the interactions with a run and what the page makes of them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale } from "../i18n.ts";
import { fieldTime } from "../tasks/tasks.ts";
import type { StepRow } from "./routines.ts";

/** A routine on one day. */
export type RunKey = { routine_id: string; day: string };

export type RunState = "Planned" | "Running" | "Finished" | "Skipped";
export type RunStepState = "Ahead" | "Current" | "Done" | "LeftOut";

export type RunStepRow = {
  step: StepRow;
  extra_minutes: number;
  state: RunStepState;
};

export type RunSummary = {
  key: RunKey;
  title: string;
  state: RunState;
  steps: RunStepRow[];
  /** On the clock of the routine, like all times here. */
  goal_time: string;
  /** Null unless it is going to take noticeably longer. */
  expected_time: string | null;
  /** Null unless there is noticeably more time than needed. */
  spare_minutes: number | null;
  /** Null if this device has the same. */
  other_time_zone: string | null;
};

/** Missing: the routine is gone, or its plan does not know the step. */
export type ChangeRunOutcome = "Saved" | "Missing";

/** Null if the routine is gone. */
export const showRun = (key: RunKey) =>
  invoke<RunSummary | null>("show_run", { key });

// All of these reject if the change could not be saved.

export const startStep = (key: RunKey, stepId: string) =>
  invoke<ChangeRunOutcome>("start_step", { key, stepId });

export const undoStep = (key: RunKey, stepId: string) =>
  invoke<ChangeRunOutcome>("undo_step", { key, stepId });

/** All additional minutes together. Two who tap at once add them once. */
export const extendStep = (key: RunKey, stepId: string, minutes: number) =>
  invoke<ChangeRunOutcome>("extend_step", { key, stepId, minutes });

export const finishRun = (key: RunKey) =>
  invoke<ChangeRunOutcome>("finish_run", { key });

export const skipRun = (key: RunKey) =>
  invoke<ChangeRunOutcome>("skip_run", { key });

export const MOST_EXTRA_MINUTES = 240;

export const extensions = [10, 20, 30];

export const currentStep = (run: RunSummary) =>
  run.steps.find(({ state }) => state === "Current") ?? null;

/** What the big button begins: the first step after the last one that began. */
export function nextStep(run: RunSummary): RunStepRow | null {
  const last = run.steps.findLastIndex(
    ({ state }) => state === "Current" || state === "Done",
  );
  return run.steps[last + 1] ?? null;
}

/** Like "Done by 20:00", or what became of it. Never that somebody is late. */
export function goalText(locale: Locale, run: RunSummary): string {
  if (run.state === "Finished") return t(locale, "runFinished");
  if (run.state === "Skipped") return t(locale, "runSkipped");
  if (run.expected_time !== null) {
    return t(locale, "runExpected").replace("{time}", () =>
      fieldTime(run.expected_time),
    );
  }
  const goal = t(locale, "runGoal").replace("{time}", () =>
    fieldTime(run.goal_time),
  );
  if (run.spare_minutes === null) return goal;
  const spare = t(locale, "runSpare").replace("{minutes}", () =>
    String(run.spare_minutes),
  );
  return `${goal} · ${spare}`;
}

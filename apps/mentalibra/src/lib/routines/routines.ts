/** Calls of the routine interactions and what the pages make of them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale } from "../i18n.ts";
import { weekdayNames } from "../tasks/rhythm.ts";
import type { PersonName } from "../tasks/tasks.ts";

export type RoutineFilter = "Active" | "Trash";

export type StepInput = {
  /** Null for a new one. */
  step_id: string | null;
  title: string;
  minutes: number;
  is_break: boolean;
};

export type RoutineInput = {
  title: string;
  /** On the clock of its time zone. */
  goal_time: string;
  /** Null for a new one: it gets the one of this device. */
  time_zone: string | null;
  /** 1 for Monday. */
  weekdays: number[];
  steps: StepInput[];
  /** Who carries it out. */
  member_ids: string[];
  /** Whom it is for. */
  person_ids: string[];
  lead_minutes: number;
  holds_back: boolean;
  paused_until: string | null;
};

export type RoutineRow = {
  routine_id: string;
  title: string;
  /** On the clock of its time zone. Null if it cannot be calculated. */
  starts_at: string | null;
  /** Null if this device has the same. */
  other_time_zone: string | null;
  person_names: string[];
  /** Null unless it is paused. */
  paused_until: string | null;
  draft: RoutineInput;
  /** What somebody else made of the steps at the same time. */
  other_steps: StepInput[];
  is_readable: boolean;
};

export type RoutinesSummary = {
  filter: RoutineFilter;
  rows: RoutineRow[];
  persons: PersonName[];
};

export type StepRow = {
  step_id: string;
  title: string;
  begins: string;
  minutes: number;
  is_break: boolean;
};

export type RoutineProblem =
  | "TitleMissing"
  | "TitleTooLong"
  | "NoWeekday"
  | "NoStep"
  | "TooManySteps"
  | "StepTitleMissing"
  | "MinutesOutOfRange"
  | "TooLong"
  | "LeadOutOfRange"
  | "NoMember";

export type PreviewRoutineOutcome =
  | { kind: "Planned"; value: StepRow[] }
  | { kind: "Invalid"; value: RoutineProblem };

export type CreateRoutineOutcome =
  { kind: "Saved" } | { kind: "Invalid"; value: RoutineProblem };

/** Missing: gone. Outdated: somebody changed it since the page showed it. */
export type ChangeRoutineOutcome =
  CreateRoutineOutcome | { kind: "Missing" } | { kind: "Outdated" };

export const showRoutines = (filter: RoutineFilter) =>
  invoke<RoutinesSummary>("show_routines", { filter });

/** When each step begins. Saves nothing. */
export const previewRoutine = (input: RoutineInput) =>
  invoke<PreviewRoutineOutcome>("preview_routine", { input });

// All of these reject if the change could not be saved.

export const createRoutine = (input: RoutineInput) =>
  invoke<CreateRoutineOutcome>("create_routine", { input });

export const editRoutine = (
  { routine_id, draft }: Pick<RoutineRow, "routine_id" | "draft">,
  after: RoutineInput,
) =>
  invoke<ChangeRoutineOutcome>("edit_routine", {
    input: { routine_id, before: draft, after },
  });

export const deleteRoutine = (routineId: string) =>
  invoke<ChangeRoutineOutcome>("delete_routine", { routineId });

export const restoreRoutine = (routineId: string) =>
  invoke<ChangeRoutineOutcome>("restore_routine", { routineId });

/** An empty or odd number becomes one that is refused. */
export const typedMinutes = (minutes: number | null) =>
  minutes !== null && Number.isInteger(minutes) && minutes > 0 && minutes < 1000
    ? minutes
    : 0;

/** The items with the one at `index` one place up or down. */
export function moved<T>(items: T[], index: number, by: 1 | -1): T[] {
  const target = index + by;
  if (target < 0 || target >= items.length) return items;
  const others = items.filter((_, position) => position !== index);
  return [
    ...others.slice(0, target),
    items[index] as T,
    ...others.slice(target),
  ];
}

/** Like "Every day" or "Mon, Tue and Fri". */
export function weekdaysText(locale: Locale, weekdays: number[]): string {
  const names = weekdayNames(locale, "short")
    .filter(({ day }) => weekdays.includes(day))
    .map(({ name }) => name);
  return names.length === 7
    ? t(locale, "routineDaily")
    : new Intl.ListFormat(locale).format(names);
}

/** Like "Cook (30), Eat (40)". */
export const stepsText = (steps: StepInput[]) =>
  steps.map(({ title, minutes }) => `${title} (${minutes})`).join(", ");

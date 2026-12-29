/** What follows once a task is done, as the form shows it. */
import { t, type Locale } from "../i18n.ts";

export type NextTask = {
  /** Missing if the step is new. */
  step_id: string | null;
  title: string;
  /** Counted from the day the task before is done, like the end. */
  after_days: number;
  repeat_every_days: number | null;
  ends_after_days: number | null;
  next_steps: NextStep[];
};

/** What ends once the task is done: only it, or all that began with it. */
export type Ending = "EndSeries" | "EndGroup";

export type NextStep =
  { kind: "CreateTask"; value: NextTask } | { kind: Ending };

/** The steps of one task, as the fields need them. */
export type StepFields = { tasks: TaskFields[]; ending: Ending | "" };

/** A number field that was emptied has no number. */
export type TaskFields = {
  step_id: string | null;
  title: string;
  after_days: number | null | undefined;
  repeat_every_days: number | null | undefined;
  ends_after_days: number | null | undefined;
  next: StepFields;
};

export const mostSteps = 5;

/** Days nobody can plan with, so that the app refuses them. */
const impossibleDays = 1000;

const typedDays = (days: number | null | undefined, least: number) =>
  Number.isInteger(days) && days! >= least && days! < impossibleDays
    ? days!
    : impossibleDays;

/** Without a number there is none, but an odd one is refused. */
const optionalDays = (days: number | null | undefined, least: number) =>
  days === null || days === undefined ? null : typedDays(days, least);

export const newTaskFields = (): TaskFields => ({
  step_id: null,
  title: "",
  after_days: 7,
  repeat_every_days: null,
  ends_after_days: null,
  next: { tasks: [], ending: "" },
});

export function toFields(steps: NextStep[]): StepFields {
  const fields: StepFields = { tasks: [], ending: "" };
  for (const step of steps) {
    if (step.kind === "CreateTask")
      fields.tasks.push({
        ...step.value,
        next: toFields(step.value.next_steps),
      });
    // All that began together includes the task itself.
    else if (fields.ending !== "EndGroup") fields.ending = step.kind;
  }
  return fields;
}

/** An end counts only for something that comes back. */
export function toSteps({ tasks, ending }: StepFields): NextStep[] {
  const steps = tasks.map((task): NextStep => {
    const every = optionalDays(task.repeat_every_days, 1);
    return {
      kind: "CreateTask",
      value: {
        step_id: task.step_id,
        title: task.title,
        after_days: typedDays(task.after_days, 0),
        repeat_every_days: every,
        ends_after_days: every && optionalDays(task.ends_after_days, 0),
        next_steps: toSteps(task.next),
      },
    };
  });
  return ending ? [...steps, { kind: ending }] : steps;
}

/** When the task is due and how often, in short. Empty while that is odd. */
export function daysText(locale: Locale, task: TaskFields): string {
  const after = typedDays(task.after_days, 0);
  const every = optionalDays(task.repeat_every_days, 1);
  if (after === impossibleDays || every === impossibleDays) return "";
  const first = t(locale, after === 1 ? "nextDayLater" : "nextDaysLater");
  const again = every
    ? t(locale, every === 1 ? "nextEveryDay" : "nextThenEvery")
    : "";
  return (
    first.replace("{days}", String(after)) +
    again.replace("{days}", String(every))
  );
}

/** What to think of once something for sale is online. */
export function adSteps(locale: Locale): StepFields {
  return {
    ending: "",
    tasks: [
      {
        ...newTaskFields(),
        title: t(locale, "nextAdSold"),
        repeat_every_days: 7,
        next: { tasks: [], ending: "EndGroup" },
      },
      {
        ...newTaskFields(),
        title: t(locale, "nextAdCheaper"),
        after_days: 21,
      },
      {
        ...newTaskFields(),
        title: t(locale, "nextAdExtend"),
        after_days: 50,
        repeat_every_days: 50,
      },
    ],
  };
}

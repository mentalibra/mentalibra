/** What follows once a task is done, as the form shows it. */
import { t, type Locale } from "../i18n.ts";
import type { SizeKind } from "../sizes/sizes.ts";

export type NextTask = {
  /** Missing if the step is new. */
  step_id: string | null;
  title: string;
  /** Counted from the day the task before is done, like the end. */
  after_days: number;
  repeat_every_days: number | null;
  ends_after_days: number | null;
  question: Question | null;
  next_steps: NextStep[];
};

/** What a task asks. The words are its title. */
export type Question =
  | { kind: "YesNo"; value: { on_yes: NextStep[]; on_no: NextStep[] } }
  /** Whether a size still fits. */
  | {
      kind: "Size";
      value: { person_id: string; size: SizeKind; on_new: NextStep[] };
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
  after: AfterFields;
};

/** Everything about what follows, also what is not chosen right now. */
export type AfterFields = {
  asks: Question["kind"] | "";
  /** Without a question. */
  done: StepFields;
  yes: StepFields;
  no: StepFields;
  /** Whose size, of what, and what a new one leads to. */
  personId: string;
  size: SizeKind["kind"];
  label: string;
  newSize: StepFields;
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

const noSteps = (): StepFields => ({ tasks: [], ending: "" });

export const newAfterFields = (): AfterFields => ({
  asks: "",
  done: noSteps(),
  yes: noSteps(),
  no: noSteps(),
  personId: "",
  size: "Shoes",
  label: "",
  newSize: noSteps(),
});

export const newTaskFields = (): TaskFields => ({
  step_id: null,
  title: "",
  after_days: 7,
  repeat_every_days: null,
  ends_after_days: null,
  after: newAfterFields(),
});

export function toFields(steps: NextStep[]): StepFields {
  const fields = noSteps();
  for (const step of steps) {
    if (step.kind === "CreateTask")
      fields.tasks.push({
        ...step.value,
        after: toAfterFields(step.value.question, step.value.next_steps),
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
        ...toAfter(task.after),
      },
    };
  });
  return ending ? [...steps, { kind: ending }] : steps;
}

export function toAfterFields(
  question: Question | null,
  steps: NextStep[],
): AfterFields {
  const fields = { ...newAfterFields(), done: toFields(steps) };
  if (!question) return fields;
  if (question.kind === "YesNo") {
    const { on_yes, on_no } = question.value;
    const [yes, no] = [toFields(on_yes), toFields(on_no)];
    return { ...fields, asks: "YesNo", yes, no };
  }
  const { person_id, size, on_new } = question.value;
  return {
    ...fields,
    asks: "Size",
    personId: person_id,
    size: size.kind,
    label: size.kind === "Other" ? size.value : "",
    newSize: toFields(on_new),
  };
}

/** Either a question or what follows without one. */
export function toAfter(fields: AfterFields): {
  question: Question | null;
  next_steps: NextStep[];
} {
  const { asks, personId, size, label } = fields;
  if (!asks) return { question: null, next_steps: toSteps(fields.done) };
  const question: Question =
    asks === "YesNo"
      ? {
          kind: asks,
          value: { on_yes: toSteps(fields.yes), on_no: toSteps(fields.no) },
        }
      : {
          kind: asks,
          value: {
            person_id: personId,
            size:
              size === "Other" ? { kind: size, value: label } : { kind: size },
            on_new: toSteps(fields.newSize),
          },
        };
  return { question, next_steps: [] };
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
  const task = (title: string, changes: Partial<TaskFields>): TaskFields => ({
    ...newTaskFields(),
    title,
    ...changes,
  });
  const cheaper = task(t(locale, "nextAdLower"), { after_days: 0 });
  return {
    ending: "",
    tasks: [
      task(t(locale, "nextAdSold"), {
        repeat_every_days: 7,
        after: {
          ...newAfterFields(),
          asks: "YesNo",
          yes: { tasks: [], ending: "EndGroup" },
        },
      }),
      task(t(locale, "nextAdCheaper"), {
        after_days: 21,
        after: {
          ...newAfterFields(),
          asks: "YesNo",
          yes: { tasks: [cheaper], ending: "" },
        },
      }),
      // An ad usually runs for 60 days and can be extended in the last 8.
      task(t(locale, "nextAdExtend"), {
        after_days: 56,
        repeat_every_days: 59,
      }),
    ],
  };
}

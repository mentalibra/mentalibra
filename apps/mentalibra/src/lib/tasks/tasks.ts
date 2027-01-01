/** Calls of the task interactions and what the page makes of them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale, type MessageKey } from "../i18n.ts";
import type { ListKey } from "../lists/lists.ts";
import type { SizeProblem } from "../sizes/sizes.ts";
import type { OfferKind } from "../offers/offers.ts";
import type { NextStep, Question } from "./nextSteps.ts";
import type { Rhythm } from "./rhythm.ts";

export const taskFilters = ["Mine", "All", "Private", "Done"] as const;

/** The trash has a link of its own under the list. */
export type TaskFilter = (typeof taskFilters)[number] | "Trash";

/** In the order the page shows them. */
export const taskGroups = [
  "StillOpen",
  "Today",
  "ThisWeek",
  "Later",
  "WithoutDate",
] as const;

export type TaskGroup = (typeof taskGroups)[number];

export type PersonName = {
  person_id: string;
  name: string;
  is_member: boolean;
  is_me: boolean;
};

export type TaskRow = {
  task_id: string;
  /** Which occurrence of the task it is. */
  number: number;
  title: string;
  is_private: boolean;
  group: TaskGroup;
  /** Like 2026-12-24. */
  date: string | null;
  /** Like 17:30:00. */
  time: string | null;
  /** Who takes care of this occurrence. */
  assignee: string | null;
  /** Somebody other than usual does, only this time. */
  is_substituted: boolean;
  is_recurring: boolean;
  /** Then it stays where the task before is: private or shared. */
  follows_task: boolean;
  /** What the form begins with. */
  draft: TaskInput;
  assignee_name: string | null;
  person_names: string[];
  has_unreadable_due: boolean;
  has_unreadable_question: boolean;
  /** Known by now, if the task asks for a size. */
  latest_size: string | null;
  dispute: AnswerDispute | null;
  /** The list it comes from. */
  list: { key: ListKey; name: string } | null;
  /** Only for what was done. */
  completion: {
    /** Like 2026-12-24. */
    on: string;
    completed_by: string | null;
    answer: Answer | null;
    can_reopen: boolean;
  } | null;
  /** Only if I am part of it. */
  offer: TaskOffer | null;
  /** Everything I can do about who takes care of it. */
  choices: AssignmentChoice[];
};

export type TaskOffer = {
  offer_id: string;
  kind: OfferKind;
  scope: AssignmentScope;
  /** Null if they do not belong to the household any more. */
  other_name: string | null;
  note: string;
  is_urgent: boolean;
  /** What they said to it. Null while it waits. */
  refusal: string | null;
  /** They have had enough time to answer. */
  is_unanswered: boolean;
};

/** Somebody I can give a task to, and how it goes. */
export type AssignmentChoice = {
  scope: AssignmentScope;
  /** Null for nobody. */
  assignee: string | null;
  /** Null for nobody and for me. */
  assignee_name: string | null;
  /** Whoever is asked first. Null if it happens at once. */
  asked_name: string | null;
};

export type TasksSummary = {
  filter: TaskFilter;
  rows: TaskRow[];
  persons: PersonName[];
  is_private_area_open: boolean;
};

export type TaskInput = {
  title: string;
  visibility: "Shared" | "Private";
  /** Then whoever does what belongs to it takes care of the task. */
  responsibility_id: string | null;
  /** Somebody else is asked first. */
  assignee: string | null;
  /** What is known already. Links in it can be opened. */
  notes: string;
  person_ids: string[];
  due: { date: string; time: string | null; rhythm: Rhythm | null } | null;
  /** Then it is answered instead of ticked off. */
  question: Question | null;
  next_steps: NextStep[];
};

export type Answer =
  | { kind: "Yes" }
  | { kind: "No" }
  | { kind: "SizeFits" }
  | { kind: "NewSize"; value: string };

/** Different answers to the same question. */
export type AnswerDispute = {
  number: number;
  answers: {
    device_id: string;
    answered_at: string;
    answered_by: string | null;
    answer: Answer;
    next_titles: string[];
  }[];
};

export type AnswerOutcome =
  | { kind: "Saved" }
  | { kind: "Invalid"; value: SizeProblem }
  | { kind: "OutOfDate" }
  | { kind: "Missing" };

export type AssignmentScope = "OnlyThisTime" | "FromNowOn";

export type TaskProblem =
  | "TitleMissing"
  | "TitleTooLong"
  | "NotesTooLong"
  /** Somebody else has it, or whoever is asked would not hear of it. */
  | "CannotAsk"
  | "AssignedToSomeoneElse"
  | "DateUnreadable"
  | "NoWeekday"
  | "EveryOutOfRange"
  | "DateOutOfRange"
  | "TooManySteps"
  | "StepTitleUnusable"
  | "StepDaysOutOfRange"
  | "SizeLabelUnusable"
  | "SizeQuestionPrivate"
  /** It stays as private or shared as the task before. */
  | "FollowsAnother";

export type CreateTaskOutcome =
  | { kind: "Saved" }
  | { kind: "Invalid"; value: TaskProblem }
  | { kind: "PrivateAreaLocked" }
  /** What it should belong to is in the trash by now. */
  | { kind: "ResponsibilityMissing" };

export type EditTaskOutcome = CreateTaskOutcome | { kind: "Missing" };

/** Missing: gone, private and locked by now, or no longer as shown. */
export type ChangeTaskOutcome = "Saved" | "Missing";

/** NotAvailable: this device cannot keep it yet. */
export type PostponeTaskOutcome = ChangeTaskOutcome | "NotAvailable";

/** Offered: it stays as it is until somebody agrees. */
export type AssignTaskOutcome = ChangeTaskOutcome | "Offered";

export const filterLabels: Record<(typeof taskFilters)[number], MessageKey> = {
  Mine: "filterMine",
  All: "filterAll",
  Private: "filterPrivate",
  Done: "filterDone",
};

export const groupLabels: Record<TaskGroup, MessageKey> = {
  StillOpen: "groupStillOpen",
  Today: "groupToday",
  ThisWeek: "groupThisWeek",
  Later: "groupLater",
  WithoutDate: "groupWithoutDate",
};

/** What the time field has, which knows no seconds. */
export const fieldTime = (time: string | null | undefined) =>
  time?.slice(0, 5) ?? "";

/** Whoever leaves the field alone changes nothing, not even the seconds. */
export const typedTime = (field: string, before: string | null | undefined) =>
  before && field === fieldTime(before) ? before : field || null;

export const showTasks = (filter: TaskFilter) =>
  invoke<TasksSummary>("show_tasks", { filter });

/** Rejects if the task could not be saved. */
export const createTask = (input: TaskInput) =>
  invoke<CreateTaskOutcome>("create_task", { input });

/** What the form of a new task begins with. */
export const newDraft = (
  persons: PersonName[],
  visibility: TaskInput["visibility"],
): TaskInput => ({
  title: "",
  visibility,
  responsibility_id: null,
  assignee: persons.find((person) => person.is_me)?.person_id ?? null,
  notes: "",
  person_ids: [],
  due: null,
  question: null,
  next_steps: [],
});

/** What the app needs to find exactly this row again. */
const keyOf = ({ task_id, number, is_private }: TaskRow) => ({
  task_id,
  number,
  is_private,
});

/** Rejects if the change could not be saved. */
export const editTask = (row: TaskRow, before: TaskInput, after: TaskInput) =>
  invoke<EditTaskOutcome>("edit_task", {
    input: { key: keyOf(row), before, after },
  });

/** Rejects if the change could not be saved. */
export const deleteTask = (row: TaskRow) =>
  invoke<ChangeTaskOutcome>("delete_task", { key: keyOf(row) });

/** Rejects if the change could not be saved. */
export const restoreTask = (row: TaskRow) =>
  invoke<ChangeTaskOutcome>("restore_task", { key: keyOf(row) });

/** Rejects if the change could not be saved. */
export const completeTask = (row: TaskRow) =>
  invoke<ChangeTaskOutcome>("complete_task", { key: keyOf(row) });

/** Rejects if the change could not be saved. */
export const reopenTask = (row: TaskRow) =>
  invoke<ChangeTaskOutcome>("reopen_task", { key: keyOf(row) });

/** It cannot be ticked off, because something depends on the answer. */
export const isQuestion = (row: TaskRow) =>
  row.draft.question !== null ||
  row.has_unreadable_question ||
  row.dispute !== null;

/** Answers the question as it was shown. Rejects if it could not be saved. */
export const answerTask = (row: TaskRow, answer: Answer) =>
  invoke<AnswerOutcome>("answer_task", {
    input: { key: keyOf(row), shown: row.draft.question, answer },
  });

/**
 * Says which of the different answers is right. Rejects if it could not be
 * saved.
 */
export const chooseAnswer = (row: TaskRow, device_id: string) =>
  invoke<AnswerOutcome>("choose_answer", {
    input: {
      key: { ...keyOf(row), number: row.dispute?.number ?? row.number },
      device_id,
      shown:
        row.dispute?.answers.map(({ device_id, answered_at }) => ({
          device_id,
          answered_at,
        })) ?? [],
    },
  });

export function answerText(locale: Locale, answer: Answer): string {
  if (answer.kind === "NewSize") return answer.value;
  const keys = {
    Yes: "answerYes",
    No: "answerNo",
    SizeFits: "answerFits",
  } as const;
  return t(locale, keys[answer.kind]);
}

/**
 * Asks again about it later. Nobody else sees that. Rejects if it could not be
 * saved.
 */
export const postponeTask = (row: TaskRow) =>
  invoke<PostponeTaskOutcome>("postpone_task", { key: keyOf(row) });

/** Rejects if the change could not be saved. */
export const assignTask = (
  row: TaskRow,
  { assignee, scope }: AssignmentChoice,
  note = "",
  is_urgent = false,
) =>
  invoke<AssignTaskOutcome>("assign_task", {
    input: { key: keyOf(row), assignee, scope, note, is_urgent },
  });

const offerKeyOf = (row: TaskRow, { offer_id }: TaskOffer) => ({
  key: keyOf(row),
  offer_id,
});

/** Answers the offer that was shown. Rejects if it could not be saved. */
export const answerTaskOffer = (
  row: TaskRow,
  offer: TaskOffer,
  is_accepted: boolean,
  note: string,
) =>
  invoke<ChangeTaskOutcome>("answer_task_offer", {
    input: { offer: offerKeyOf(row, offer), is_accepted, note },
  });

/** Takes back my own offer. Rejects if it could not be saved. */
export const withdrawTaskOffer = (row: TaskRow, offer: TaskOffer) =>
  invoke<ChangeTaskOutcome>("withdraw_task_offer", {
    key: offerKeyOf(row, offer),
  });

/** What an offer is about, in a sentence. */
export function taskOfferText(
  locale: Locale,
  { is_recurring }: Pick<TaskRow, "is_recurring">,
  { kind, scope, other_name, refusal, is_unanswered }: TaskOffer,
): string {
  const key: MessageKey =
    refusal !== null
      ? "taskOfferDeclined"
      : kind === "OfferedToMe"
        ? "taskOfferedToMe"
        : kind === "AskedOfMe"
          ? "taskAskedOfMe"
          : is_unanswered
            ? "taskOfferUnanswered"
            : "taskOfferWaiting";
  const name = other_name ?? t(locale, "somebody");
  const text = t(locale, key).replace("{name}", () => name);
  // Only then there is another time.
  return is_recurring
    ? `${text} (${t(locale, scope === "OnlyThisTime" ? "onlyThisTime" : "fromNowOn")})`
    : text;
}

/**
 * How I take it on without asking anybody. Of a task that comes back only this
 * occurrence.
 */
export const findTakingOn = (
  { choices }: Pick<TaskRow, "choices">,
  persons: PersonName[],
) => {
  const me = persons.find((person) => person.is_me)?.person_id;
  return choices.find(
    ({ assignee, asked_name }) => assignee === me && asked_name === null,
  );
};

/**
 * Whoever is asked first when somebody else is chosen on the form: the one who
 * should take it on, or the one I would like to take it from.
 */
export function findAsked(
  persons: PersonName[],
  before: string | null,
  after: string | null,
): PersonName | undefined {
  if (before === after || after === null) return undefined;
  const others = persons.filter((person) => person.is_member && !person.is_me);
  const find = (id: string | null) =>
    others.find((person) => person.person_id === id);
  return find(after) ?? find(before);
}

/** Tells occurrences of the same task apart. */
export const rowKey = (row: TaskRow) => `${row.task_id}:${row.number}`;

/** A row that was just completed, and where it was. */
export type CompletedRow = { row: TaskRow; index: number };

/**
 * The open rows and, where they were, those just completed: they stay until
 * the page changes, so that a slip can be undone.
 */
export function withCompleted(
  rows: TaskRow[],
  completed: CompletedRow[],
): TaskRow[] {
  const open = new Set(rows.map(rowKey));
  const all = [...rows];
  completed
    .filter(({ row }) => !open.has(rowKey(row)))
    .sort((one, other) => one.index - other.index)
    .forEach(({ row, index }) => all.splice(index, 0, row));
  return all;
}

/**
 * Private rows disappear the moment the private area is locked, before
 * anything is read again.
 */
export const visibleRows = (rows: TaskRow[], privateOpen: boolean) =>
  rows.filter((row) => privateOpen || !row.is_private);

/** The groups that have rows. */
export function groupRows(visible: TaskRow[]) {
  return taskGroups
    .map((group) => ({
      group,
      rows: visible.filter((row) => row.group === group),
    }))
    .filter(({ rows }) => rows.length > 0);
}

/** Day and time as the language writes them, with the year if it is another. */
export function dueText(
  locale: Locale,
  { date, time }: Pick<TaskRow, "date" | "time">,
  now: Date,
): string | null {
  if (date === null) return null;
  const at = new Date(`${date}T${time ?? "00:00:00"}`);
  return new Intl.DateTimeFormat(locale, {
    weekday: "short",
    day: "numeric",
    month: "short",
    ...(at.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
    ...(time === null ? {} : { hour: "2-digit", minute: "2-digit" }),
  }).format(at);
}

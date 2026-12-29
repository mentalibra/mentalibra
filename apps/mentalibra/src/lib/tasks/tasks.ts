/** Calls of the task interactions and what the page makes of them. */
import { invoke } from "@tauri-apps/api/core";
import type { Locale, MessageKey } from "../i18n.ts";
import type { ListKey } from "../lists/lists.ts";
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
  /** What the form begins with. */
  draft: TaskInput;
  assignee_name: string | null;
  person_names: string[];
  has_unreadable_due: boolean;
  /** The list it comes from. */
  list: { key: ListKey; name: string } | null;
  /** Only for what was done. */
  completion: {
    /** Like 2026-12-24. */
    on: string;
    completed_by: string | null;
    can_reopen: boolean;
  } | null;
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
  assignee: string | null;
  person_ids: string[];
  due: { date: string; time: string | null; rhythm: Rhythm | null } | null;
};

export type AssignmentScope = "OnlyThisTime" | "FromNowOn";

export type TaskProblem =
  | "TitleMissing"
  | "TitleTooLong"
  | "AssignedToSomeoneElse"
  | "DateUnreadable"
  | "NoWeekday"
  | "EveryOutOfRange"
  | "DateOutOfRange";

export type CreateTaskOutcome =
  | { kind: "Saved" }
  | { kind: "Invalid"; value: TaskProblem }
  | { kind: "PrivateAreaLocked" }
  /** What it should belong to is in the trash by now. */
  | { kind: "ResponsibilityMissing" };

export type EditTaskOutcome = CreateTaskOutcome | { kind: "Missing" };

/** Missing: gone, private and locked by now, or no longer as shown. */
export type ChangeTaskOutcome = "Saved" | "Missing";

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
  person_ids: [],
  due: null,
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

/** Rejects if the change could not be saved. */
export const assignTask = (
  row: TaskRow,
  assignee: string | null,
  scope: AssignmentScope,
) =>
  invoke<ChangeTaskOutcome>("assign_task", {
    input: { key: keyOf(row), assignee, scope },
  });

/**
 * Whoever opens the form for a task of somebody else mostly wants to take it
 * on. With an own one, the other member is the likely choice if there is
 * exactly one.
 */
export function suggestAssignee(
  row: Pick<TaskRow, "assignee">,
  persons: PersonName[],
): string {
  const members = persons.filter((person) => person.is_member);
  const me = members.find((person) => person.is_me)?.person_id ?? "";
  if (row.assignee !== me) return me;
  const others = members.filter((person) => !person.is_me);
  return others.length === 1 ? others[0].person_id : me;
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

/**
 * For how long somebody usually takes on a task. Whoever is responsible for
 * its topic does it again next time, whatever happens to this one.
 */
export const usualScope = ({
  is_recurring,
  draft,
}: Pick<TaskRow, "is_recurring" | "draft">): AssignmentScope =>
  is_recurring || draft.responsibility_id !== null
    ? "OnlyThisTime"
    : "FromNowOn";

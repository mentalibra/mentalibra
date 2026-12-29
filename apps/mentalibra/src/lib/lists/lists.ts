/** Calls of the list interactions and what the pages make of them. */
import { invoke } from "@tauri-apps/api/core";
import type { TaskFilter, TaskInput, TaskProblem } from "../tasks/tasks.ts";

export type ListKind = "Topic" | "Shopping";
export type Urgency = "Soon" | "SomeTime";
export type ListFilter = "Active" | "Trash";

/** What the app needs to find exactly this list again. */
export type ListKey = { list_id: string; is_private: boolean };
export type ItemKey = { item_id: string; is_private: boolean };

export type ListInput = {
  name: string;
  kind: ListKind;
  visibility: "Shared" | "Private";
};

export type ItemInput = {
  text: string;
  /** Null if it does not matter where to buy it. */
  store: string | null;
  urgency: Urgency | null;
};

export type ListRow = {
  key: ListKey;
  name: string;
  kind: ListKind;
  first_items: string[];
};

export type ListsSummary = {
  filter: ListFilter;
  rows: ListRow[];
  is_private_area_open: boolean;
};

/** What became of the task an entry was turned into. */
export type ItemTask = "Open" | "Done" | "Trash" | "OutOfSight";

export type ItemRow = {
  key: ItemKey;
  list_name: string;
  draft: ItemInput;
  /** Null unless it was turned into a task. */
  task: ItemTask | null;
};

export type ListSummary = {
  key: ListKey;
  name: string;
  kind: ListKind;
  open_items: ItemRow[];
  /** Checked off or turned into a task. */
  done_items: ItemRow[];
  known_stores: string[];
};

/** Rows to buy in one store, or null if any will do. */
export type ItemGroup = { store: string | null; items: ItemRow[] };

export type ShoppingSummary = { stores: string[]; groups: ItemGroup[] };

export type ListProblem =
  | "NameMissing"
  | "TextMissing"
  | "TextTooLong"
  /** To copy it. */
  | "TooManyItems";

export type CreateListOutcome =
  | { kind: "Saved"; value: ListKey }
  | { kind: "Invalid"; value: ListProblem }
  | { kind: "PrivateAreaLocked" };

/** Missing: gone, in the trash, or private and locked by now. */
export type ChangeListOutcome =
  | { kind: "Saved" }
  | { kind: "Invalid"; value: ListProblem }
  | { kind: "Missing" };

/** Handed back to undo it. */
export type ListReset = {
  reset_id: string;
  items: { item_id: string; done_at: number; done_by: string }[];
};

export type ResetListOutcome =
  { kind: "Reset"; value: ListReset } | { kind: "Missing" };

export type CopyListOutcome =
  | { kind: "Saved"; value: ListKey }
  | { kind: "Invalid"; value: ListProblem }
  | { kind: "Missing" };

export type TurnIntoTaskOutcome =
  | { kind: "Saved" }
  | { kind: "Invalid"; value: TaskProblem }
  | { kind: "Missing" }
  | { kind: "TaskElsewhere" };

export const showLists = (filter: ListFilter) =>
  invoke<ListsSummary>("show_lists", { filter });

/** Null if the list is gone, in the trash, or private and locked. */
export const showList = (key: ListKey) =>
  invoke<ListSummary | null>("show_list", { key });

/** Everything open on all shopping lists, or what one store may have. */
export const showShopping = (store: string | null) =>
  invoke<ShoppingSummary>("show_shopping", { filter: { store } });

// All of these reject if the change could not be saved.

export const createList = (input: ListInput) =>
  invoke<CreateListOutcome>("create_list", { input });

export const renameList = (key: ListKey, name: string) =>
  invoke<ChangeListOutcome>("rename_list", { key, name });

export const deleteList = (key: ListKey) =>
  invoke<ChangeListOutcome>("delete_list", { key });

export const restoreList = (key: ListKey) =>
  invoke<ChangeListOutcome>("restore_list", { key });

/** Opens everything that was checked off. */
export const resetList = (key: ListKey) =>
  invoke<ResetListOutcome>("reset_list", { key });

/** What somebody has touched since stays as it is. */
export const undoListReset = (key: ListKey, reset: ListReset) =>
  invoke<ChangeListOutcome>("undo_list_reset", { key, reset });

/** A new list with the same entries, all open. */
export const copyList = (key: ListKey, name: string) =>
  invoke<CopyListOutcome>("copy_list", { key, name });

export const addListItem = (key: ListKey, input: ItemInput) =>
  invoke<ChangeListOutcome>("add_list_item", { key, input });

export const editListItem = (
  key: ItemKey,
  before: ItemInput,
  after: ItemInput,
) =>
  invoke<ChangeListOutcome>("edit_list_item", {
    input: { key, before, after },
  });

export const checkOffListItem = (key: ItemKey) =>
  invoke<ChangeListOutcome>("check_off_list_item", { key });

export const uncheckListItem = (key: ItemKey) =>
  invoke<ChangeListOutcome>("uncheck_list_item", { key });

export const removeListItem = (key: ItemKey) =>
  invoke<ChangeListOutcome>("remove_list_item", { key });

export const turnItemIntoTask = (key: ItemKey, input: TaskInput) =>
  invoke<TurnIntoTaskOutcome>("turn_item_into_task", { key, input });

export const itemKey = (row: ItemRow) => row.key.item_id;

/** Checked off if it was not, and the other way round. */
export const toggled = (
  checked: ReadonlySet<string>,
  key: string,
): ReadonlySet<string> =>
  new Set(
    checked.has(key)
      ? [...checked].filter((other) => other !== key)
      : [...checked, key],
  );

/** Where the task of an entry is on the task page. */
export const taskFilterOf: Record<
  Exclude<ItemTask, "OutOfSight">,
  TaskFilter
> = {
  Open: "All",
  Done: "Done",
  Trash: "Trash",
};

/** From this many letters on, what was typed is looked up. */
const MIN_LOOKUP = 2;
const MAX_SUGGESTIONS = 3;

/** What was on the list before and fits what is typed. */
export function suggestItems(typed: string, done: ItemRow[]): ItemRow[] {
  const wanted = typed.trim().toLowerCase();
  if (wanted.length < MIN_LOOKUP) return [];
  const found = new Map<string, ItemRow>();
  for (const row of done) {
    const text = row.draft.text.toLowerCase();
    if (row.task === null && text.includes(wanted) && !found.has(text)) {
      found.set(text, row);
    }
  }
  return [...found.values()].slice(0, MAX_SUGGESTIONS);
}

/**
 * The new groups with the rows that were just checked off where they were:
 * otherwise the next one would slip under the finger.
 */
export function keepChecked(
  before: ItemGroup[],
  after: ItemGroup[],
  checked: ReadonlySet<string>,
): ItemGroup[] {
  const groups = after.map(({ store, items }) => ({
    store,
    items: [...items],
  }));
  const present = new Set(groups.flatMap(({ items }) => items.map(itemKey)));
  before.forEach(({ store, items }, position) => {
    const isKept = (row: ItemRow) =>
      checked.has(itemKey(row)) && !present.has(itemKey(row));
    if (!items.some(isKept)) return;
    let group = groups.find((group) => group.store === store);
    if (!group) {
      group = { store, items: [] };
      groups.splice(position, 0, group);
    }
    const target = group.items;
    items.forEach((row, index) => {
      if (isKept(row)) target.splice(index, 0, row);
    });
  });
  return groups;
}

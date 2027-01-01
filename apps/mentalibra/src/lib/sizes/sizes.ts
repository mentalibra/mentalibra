/** The calls behind the page of the sizes and the words for them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale } from "../i18n.ts";
import type { PersonName } from "../tasks/tasks.ts";

export type SizeKind =
  { kind: "Shoes" } | { kind: "Clothes" } | { kind: "Other"; value: string };

export type SizeRow = {
  size_id: string;
  kind: SizeKind;
  value: string;
  /** Like 2026-12-24. */
  measured_on: string;
  /** Then it goes with the answer to a question. */
  is_from_answer: boolean;
  /** The one to buy. */
  is_latest: boolean;
};

export type PersonSizes = { person_id: string; name: string; rows: SizeRow[] };

export type SizesSummary = {
  today: string;
  /** Only persons with a size. */
  sizes: PersonSizes[];
  persons: PersonName[];
};

export type SizeInput = {
  person_id: string;
  kind: SizeKind;
  value: string;
  measured_on: string;
};

export type SizeProblem =
  | "PersonMissing"
  | "LabelMissing"
  | "LabelTooLong"
  | "ValueMissing"
  | "ValueTooLong"
  | "DateInFuture";

export type SaveSizeOutcome =
  { kind: "Saved" } | { kind: "Invalid"; value: SizeProblem };

export type RemoveSizeOutcome = "Saved" | "Missing";

export const showSizes = () => invoke<SizesSummary>("show_sizes");

/** Rejects if the size could not be saved. */
export const saveSize = (input: SizeInput) =>
  invoke<SaveSizeOutcome>("save_size", { input });

/** Rejects if the change could not be saved. */
export const removeSize = (sizeId: string) =>
  invoke<RemoveSizeOutcome>("remove_size", { sizeId });

export const kindText = (locale: Locale, kind: SizeKind) =>
  kind.kind === "Other" ? kind.value : t(locale, `size${kind.kind}`);

/** Those of a kind together. The rows come sorted that way. */
export function groupByKind(rows: SizeRow[]): SizeRow[][] {
  const groups: SizeRow[][] = [];
  for (const row of rows) {
    if (row.is_latest || groups.length === 0) groups.push([row]);
    else groups.at(-1)?.push(row);
  }
  return groups;
}

/** Sizes are mostly for those who grow. */
export const mostLikely = (persons: PersonName[]) =>
  (persons.find((person) => !person.is_member) ?? persons[0])?.person_id ?? "";

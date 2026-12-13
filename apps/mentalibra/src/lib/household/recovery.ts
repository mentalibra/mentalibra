/** Calls of the recovery sheet interactions and what the page needs of them. */
import { invoke } from "@tauri-apps/api/core";

export type CodeLine = { line_number: number; digits: string };

export type RecoverySheet = {
  household_name: string;
  sheet_id: string;
  created_at: { unix_millis: number };
  lines: CodeLine[];
};

export type VerifyOutcome =
  { kind: "Verified" } | { kind: "Typo"; value: number } | { kind: "Mismatch" };

export const createRecoverySheet = () =>
  invoke<RecoverySheet>("create_recovery_sheet");

/** Rejects if the confirmed sheet could not be saved. */
export const verifyTestLine = (line: CodeLine) =>
  invoke<VerifyOutcome>("verify_test_line", { line });

/** Digits in groups of four, which are easier to copy. */
export const inGroups = (digits: string) =>
  digits.match(/.{1,4}/g)?.join(" ") ?? "";

/** Enough of the identifier to tell two printed sheets apart. */
export const shortSheetId = (sheetId: string) =>
  sheetId.slice(0, 8).toUpperCase();

/** Android's WebView has no print dialog: the sheet is copied by hand there. */
export const canPrint = (userAgent: string) => !/android/i.test(userAgent);

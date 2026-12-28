/** Calls of the recovery sheet interactions and what the page needs of them. */
import { invoke } from "@tauri-apps/api/core";
import type { MessageKey } from "#lib/i18n.ts";
import type { DeviceSummary } from "./pairing.ts";

/** Lines of digits on every recovery sheet. */
export const SHEET_LINES = 5;

export type CodeLine = { line_number: number; digits: string };

/** The recovery sheet of the household or the personal sheet of somebody. */
export type RecoverySheet = {
  household_name: string;
  /** Only on a personal sheet. */
  person_name: string | null;
  sheet_id: string;
  created_at: { unix_millis: number };
  lines: CodeLine[];
};

export type VerifyOutcome =
  | { kind: "Verified" }
  | { kind: "Typo"; value: number }
  | { kind: "Mismatch" }
  /** This device may not replace the sheet now. */
  | { kind: "Unavailable" };

export const adviseNewSheet = () => invoke<boolean>("advise_new_sheet");

type JoinedDevice = {
  device_id: string;
  device_name: string;
  member_name: string;
};

/** What is new about the recovery sheet on this device. */
export type RecoveryNotices = {
  sheet_joins: JoinedDevice[];
  /** Left because the device that let them in was removed. */
  dropped_devices: DeviceSummary[];
  sheet_replaced: boolean;
  sheet_id: string | null;
};

export const showRecoveryNotices = () =>
  invoke<RecoveryNotices>("show_recovery_notices");

/** The notices shown were read. Whatever arrived since stays new. */
export const dismissRecoveryNotices = (read: RecoveryNotices) =>
  invoke<void>("dismiss_recovery_notices", {
    sheetJoins: read.sheet_joins.map((joined) => joined.device_id),
    droppedDevices: read.dropped_devices.map((device) => device.device_id),
    sheetId: read.sheet_id,
  });

export const createRecoverySheet = () =>
  invoke<RecoverySheet>("create_recovery_sheet");

/** Rejects if the confirmed sheet could not be saved. */
export const verifyTestLine = (line: CodeLine) =>
  invoke<VerifyOutcome>("verify_test_line", { line });

/** What the page says about a line that was not accepted. */
export function problemAfterLine(outcome: VerifyOutcome): MessageKey | null {
  switch (outcome.kind) {
    case "Verified":
      return null;
    case "Typo":
      return "lineTypo";
    case "Mismatch":
      return "lineMismatch";
    case "Unavailable":
      return "sheetNotAllowed";
  }
}

/** Digits in groups of four, which are easier to copy. */
export const inGroups = (digits: string) =>
  digits.match(/.{1,4}/g)?.join(" ") ?? "";

/** Enough of the identifier to tell two printed sheets apart. */
export const shortSheetId = (sheetId: string) =>
  sheetId.slice(0, 8).toUpperCase();

/** Android's WebView has no print dialog: the sheet is copied by hand there. */
export const canPrint = (userAgent: string) => !/android/i.test(userAgent);

export type RestoreOutcome =
  /** The answer carries the same identifier. */
  | { kind: "Waiting"; value: string }
  | { kind: "Typos"; value: number[] }
  | { kind: "NotReachable" };

/** The answer comes later as a `join-answer` event, as after an invitation. */
export const restoreFamilyArea = (
  lines: string[],
  personName: string,
  deviceName: string,
) =>
  invoke<RestoreOutcome>("restore_family_area", {
    lines,
    personName,
    deviceName,
  });

export const cancelRestoring = () => invoke<void>("cancel_restoring");

/** What the page says, or null while it waits for the household. */
export function problemAfterRestore(
  outcome: RestoreOutcome,
): MessageKey | null {
  switch (outcome.kind) {
    case "Waiting":
      return null;
    case "Typos":
      return "linesTypo";
    case "NotReachable":
      return "restoreNotReachable";
  }
}

/** Calls of the backup interactions and what the pages need of them. */
import { invoke } from "@tauri-apps/api/core";
import type { HouseholdSummary, InputProblem } from "#lib/household/setup.ts";
import { t, type Locale, type MessageKey } from "#lib/i18n.ts";

type Timestamp = { unix_millis: number };

export type BackupProblem =
  | "NoSheet"
  | "FolderGone"
  | "NoSpace"
  | "NotWritable"
  | "TooLarge"
  | "Damaged"
  | "WouldNotOpen";

export type BackupStatus = {
  /** Null until somebody chose one on this device. */
  folder_name: string | null;
  last_saved_at: Timestamp | null;
  /** Without one no backup could be opened. */
  has_usable_sheet: boolean;
  /** The last day another device told of a backup, as `2026-12-27`. */
  household_saved_on: string | null;
  is_notice_due: boolean;
  problem: BackupProblem | null;
};

export type ChooseFolderOutcome =
  | { kind: "Chosen"; value: BackupStatus }
  | { kind: "Cancelled" }
  /** The folder counts, but the first backup failed. */
  | { kind: "Failed"; value: BackupProblem };

export type BackUpOutcome =
  | { kind: "Saved"; value: BackupStatus }
  | { kind: "Failed"; value: BackupProblem };

export type BackupMember = { member_id: string; name: string };

/** What is in a backup, before anything is restored. */
export type BackupPreview = {
  household_name: string;
  saved_at: Timestamp;
  saved_by_device: string;
  saved_by_member: string;
  members: BackupMember[];
};

export type OpenBackupOutcome =
  | { kind: "Opened"; value: BackupPreview }
  | { kind: "Typos"; value: number[] }
  | { kind: "OtherSheet" }
  | { kind: "Unreadable"; value: "NoBackup" | "NewerFormat" | "Damaged" };

export type RestoreHouseholdOutcome =
  | { kind: "Restored"; value: HouseholdSummary }
  | { kind: "Invalid"; value: InputProblem[] }
  /** The app was closed meanwhile, or there is a household here already. */
  | { kind: "Outdated" };

export type RestoreDraft = { former_member_id: string; device_name: string };

export const showBackupStatus = () =>
  invoke<BackupStatus>("show_backup_status");

/** Rejects if the folder could not be remembered. */
export const chooseBackupFolder = () =>
  invoke<ChooseFolderOutcome>("choose_backup_folder");

export const backUpNow = () => invoke<BackUpOutcome>("back_up_now");

export const dismissBackupNotice = () => invoke<void>("dismiss_backup_notice");

export const openBackup = (bytes: Uint8Array, lines: string[]) =>
  invoke<OpenBackupOutcome>("open_backup", { bytes: Array.from(bytes), lines });

export const closeBackup = () => invoke<void>("close_backup");

/** Rejects if the household could not be saved. */
export const restoreHousehold = (draft: RestoreDraft, pin: string) =>
  invoke<RestoreHouseholdOutcome>("restore_household", { draft, pin });

/** No backup is larger. Anything else is not even read. */
export const MAX_BACKUP_BYTES = 64 * 1024 * 1024;

/** So far only the app for Windows can write to a folder. */
export const canBackUp = (userAgent: string) => /windows/i.test(userAgent);

const problemTexts: Record<BackupProblem, MessageKey> = {
  NoSheet: "backupNoSheet",
  FolderGone: "backupFolderGone",
  NoSpace: "backupNoSpace",
  NotWritable: "backupNotWritable",
  TooLarge: "backupTooLarge",
  Damaged: "backupCopyDamaged",
  WouldNotOpen: "backupWouldNotOpen",
};

export const backupProblemKey = (problem: BackupProblem) =>
  problemTexts[problem];

/** What the page says about a backup that did not open, or null. */
export function problemAfterOpen(
  outcome: OpenBackupOutcome,
): MessageKey | null {
  switch (outcome.kind) {
    case "Opened":
      return null;
    case "Typos":
      return "linesTypo";
    case "OtherSheet":
      return "backupOtherSheet";
    case "Unreadable":
      return unreadableTexts[outcome.value];
  }
}

const unreadableTexts = {
  NoBackup: "backupNoBackup",
  NewerFormat: "backupNewerFormat",
  Damaged: "backupDamaged",
} as const satisfies Record<string, MessageKey>;

const inWords = (locale: Locale, at: Date, timeZone?: string) =>
  at.toLocaleString(locale, {
    dateStyle: "medium",
    ...(timeZone ? { timeZone } : { timeStyle: "short" }),
  });

export const momentText = (locale: Locale, at: Timestamp) =>
  inWords(locale, new Date(at.unix_millis));

/** When this device and the others saved last. */
export function savedTexts(locale: Locale, status: BackupStatus): string[] {
  const { last_saved_at: own, household_saved_on: others } = status;
  const texts = [
    own
      ? `${t(locale, "backupLastSaved")} ${momentText(locale, own)}`
      : t(locale, "backupNeverSaved"),
  ];
  if (others) {
    const day = inWords(locale, new Date(`${others}T00:00:00Z`), "UTC");
    texts.push(`${t(locale, "backupOthersSaved")} ${day}`);
  }
  return texts;
}

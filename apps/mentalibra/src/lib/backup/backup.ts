/** Calls of the backup interactions and what the pages need of them. */
import { invoke } from "@tauri-apps/api/core";
import type { HouseholdSummary, InputProblem } from "#lib/household/setup.ts";
import {
  shortSheetId,
  type CodeLine,
  type RecoverySheet,
} from "#lib/household/recovery.ts";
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
  /** Null too if the private area was not open here since the sheet was made. */
  personal_sheet_id: string | null;
  /** Whether the last backup of this device has a private part. */
  includes_private_area: boolean;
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
  saved_by_member_id: string;
  /** The private area of whoever saved it. */
  has_private_part: boolean;
  /** The household had not agreed whether that device still belongs to it. */
  is_disputed: boolean;
  members: BackupMember[];
};

export type OpenBackupOutcome =
  | { kind: "Opened"; value: BackupPreview }
  | { kind: "Typos"; value: number[] }
  | { kind: "OtherSheet" }
  | { kind: "Unreadable"; value: "NoBackup" | "NewerFormat" | "Damaged" };

export type CreatePersonalSheetOutcome =
  { kind: "Drawn"; value: RecoverySheet } | { kind: "PrivateAreaLocked" };

export type VerifyPersonalSheetOutcome =
  | { kind: "Verified"; value: BackupStatus }
  | { kind: "Typo"; value: number }
  | { kind: "Mismatch" }
  | { kind: "PrivateAreaLocked" };

export type OpenPrivatePartOutcome =
  | { kind: "Opened" }
  | { kind: "Typos"; value: number[] }
  | { kind: "OtherSheet" }
  | { kind: "OtherPerson" }
  | { kind: "Damaged" }
  /** The app was closed meanwhile. */
  | { kind: "Outdated" };

export type RecoverEntriesOutcome =
  /** How many entries were missing. */
  | { kind: "Recovered"; value: number }
  | { kind: "Locked" }
  /** Whoever saved the backup is not known to be the same person. */
  | { kind: "OtherPerson" }
  /** The app was closed meanwhile. */
  | { kind: "Outdated" };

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

export const createPersonalSheet = () =>
  invoke<CreatePersonalSheetOutcome>("create_personal_sheet");

/** Rejects if the confirmed sheet could not be saved. */
export const verifyPersonalSheet = (line: CodeLine) =>
  invoke<VerifyPersonalSheetOutcome>("verify_personal_sheet", { line });

/** Needs an opened backup. */
export const openPrivatePart = (formerMemberId: string, lines: string[]) =>
  invoke<OpenPrivatePartOutcome>("open_private_part", {
    formerMemberId,
    lines,
  });

/** Needs an opened private part. Rejects if the entries could not be saved. */
export const recoverPrivateEntries = () =>
  invoke<RecoverEntriesOutcome>("recover_private_entries");

export const dismissBackupNotice = () => invoke<void>("dismiss_backup_notice");

/** Rejects if the file cannot be read. */
export async function openBackup(file: Blob, lines: string[]) {
  const content = await readBase64(file);
  return invoke<OpenBackupOutcome>("open_backup", { content, lines });
}

/**
 * As text, because the bytes would reach the app as a list of numbers, many
 * times as large.
 */
const readBase64 = (file: Blob) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error);
    // Begins with the kind of file, up to the first comma.
    reader.onload = () => {
      const url = String(reader.result);
      resolve(url.slice(url.indexOf(",") + 1));
    };
    reader.readAsDataURL(file);
  });

export const closeBackup = () => invoke<void>("close_backup");

/** Rejects if the household could not be saved. */
export const restoreHousehold = (draft: RestoreDraft, pin: string) =>
  invoke<RestoreHouseholdOutcome>("restore_household", { draft, pin });

/** No backup is larger. Anything else is not even read. */
export const MAX_BACKUP_BYTES = 64 * 1024 * 1024;

/** Only these systems let the app write to a folder of one's choice. */
export const canBackUp = (userAgent: string) =>
  /windows|android/i.test(userAgent);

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

/** What the page says about a line that was not accepted, or null. */
export function problemAfterPersonalLine(
  outcome: VerifyPersonalSheetOutcome,
): MessageKey | null {
  switch (outcome.kind) {
    case "Verified":
      return null;
    case "Typo":
      return "lineTypo";
    case "Mismatch":
      return "lineMismatch";
    case "PrivateAreaLocked":
      return "personalSheetLocked";
  }
}

/** What the page says about a private part that did not open, or null. */
export function problemAfterPrivatePart(
  outcome: OpenPrivatePartOutcome,
): MessageKey | null {
  switch (outcome.kind) {
    case "Opened":
      return null;
    case "Typos":
      return "linesTypo";
    case "OtherSheet":
      return "privatePartOtherSheet";
    case "OtherPerson":
      return "privatePartMissing";
    case "Damaged":
      return "backupDamaged";
    case "Outdated":
      return "backupOutdated";
  }
}

/** What the page says about entries that did not come back, or null. */
export function problemAfterRecovery(
  outcome: RecoverEntriesOutcome,
): MessageKey | null {
  switch (outcome.kind) {
    case "Recovered":
      return null;
    case "Locked":
      return "recoverPrivateLocked";
    case "OtherPerson":
      return "recoverPrivateOtherPerson";
    case "Outdated":
      return "backupOutdated";
  }
}

/** How many entries came back. */
export function recoveredText(locale: Locale, count: number): string {
  if (count === 0) return t(locale, "recoveredNothing");
  if (count === 1) return t(locale, "recoveredOne");
  return t(locale, "recoveredCount").replace("{count}", String(count));
}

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

/** Whether the private area is in the backups of this device. */
export function privateText(locale: Locale, status: BackupStatus): string {
  if (!status.personal_sheet_id) return t(locale, "privateNotBackedUp");
  const key = status.includes_private_area
    ? "privateBackedUp"
    : "privateBackedUpNext";
  const sheet = shortSheetId(status.personal_sheet_id);
  return t(locale, key).replace("{sheet}", sheet);
}

/** Whose private area is in the backup. */
export const privatePartText = (locale: Locale, preview: BackupPreview) =>
  preview.has_private_part
    ? t(locale, "backupHasPrivatePart").replace(
        "{person}",
        preview.saved_by_member,
      )
    : t(locale, "backupNoPrivatePart");

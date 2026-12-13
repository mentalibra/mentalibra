/** Calls of the setup interactions and the page each outcome leads to. */
import { invoke } from "@tauri-apps/api/core";

export type HouseholdDraft = {
  household_name: string;
  member_name: string;
  device_name: string;
};

export type HouseholdSummary = {
  household_name: string;
  member_names: string[];
};

export type InputProblem =
  | "HouseholdNameMissing"
  | "MemberNameMissing"
  | "DeviceNameMissing"
  | "PinTooShort";

export type StoreProblem = {
  kind:
    | "KeystoreUnavailable"
    | "KeyringDamaged"
    | "AreaMissing"
    | "AreaDamaged"
    | "UnknownFormat";
};

type Unreadable = { kind: "Unreadable"; value: StoreProblem };

export type StartOutcome =
  { kind: "Locked" } | { kind: "NoHousehold" } | Unreadable;

export type CreateOutcome =
  | { kind: "Created"; value: HouseholdSummary }
  | { kind: "Invalid"; value: InputProblem[] };

export type UnlockOutcome =
  | { kind: "Ready"; value: HouseholdSummary }
  | { kind: "SheetMissing"; value: HouseholdSummary }
  | { kind: "WrongPin" }
  | Unreadable;

export type Page =
  | { name: "starting" }
  | { name: "setup" }
  | { name: "unlock" }
  | { name: "storageProblem"; problem: StoreProblem }
  | { name: "today"; household: HouseholdSummary; sheetMissing: boolean };

export const startApp = () => invoke<StartOutcome>("start_app");

/** Rejects if the household could not be saved. */
export const createHousehold = (draft: HouseholdDraft, pin: string) =>
  invoke<CreateOutcome>("create_household", { draft, pin });

export const unlockApp = (pin: string) =>
  invoke<UnlockOutcome>("unlock_app", { pin });

export function pageAfterStart(outcome: StartOutcome): Page {
  switch (outcome.kind) {
    case "Locked":
      return { name: "unlock" };
    case "NoHousehold":
      return { name: "setup" };
    case "Unreadable":
      return { name: "storageProblem", problem: outcome.value };
  }
}

/** The next page, or null to stay and show what is wrong with the input. */
export function pageAfterCreate(outcome: CreateOutcome): Page | null {
  // The recovery sheet page comes with issue #24. Until then, Today says that
  // the sheet is missing.
  return outcome.kind === "Created"
    ? { name: "today", household: outcome.value, sheetMissing: true }
    : null;
}

/** The next page, or null to stay because the PIN was wrong. */
export function pageAfterUnlock(outcome: UnlockOutcome): Page | null {
  switch (outcome.kind) {
    case "Ready":
      return { name: "today", household: outcome.value, sheetMissing: false };
    case "SheetMissing":
      return { name: "today", household: outcome.value, sheetMissing: true };
    case "WrongPin":
      return null;
    case "Unreadable":
      return { name: "storageProblem", problem: outcome.value };
  }
}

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
    | "DeviceLogMissing"
    | "DeviceLogDamaged"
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
  | { kind: "Wait"; value: number }
  | Unreadable;

export type Page =
  | { name: "starting" }
  | { name: "setup" }
  | { name: "join" }
  | { name: "restore" }
  | { name: "unlock" }
  | { name: "storageProblem"; problem: StoreProblem }
  | { name: "recoverySheet"; household: HouseholdSummary }
  | { name: "today"; household: HouseholdSummary }
  | { name: "private"; household: HouseholdSummary }
  | { name: "vault"; household: HouseholdSummary }
  | { name: "pairing"; household: HouseholdSummary };

export const startApp = () => invoke<StartOutcome>("start_app");

/** Rejects if the household could not be saved. */
export const createHousehold = (draft: HouseholdDraft, pin: string) =>
  invoke<CreateOutcome>("create_household", { draft, pin });

/** Rejects if the attempt could not be saved. */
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
  return outcome.kind === "Created"
    ? { name: "recoverySheet", household: outcome.value }
    : null;
}

/** The next page, or null to stay because the PIN was wrong or too many were. */
export function pageAfterUnlock(outcome: UnlockOutcome): Page | null {
  switch (outcome.kind) {
    case "Ready":
      return { name: "today", household: outcome.value };
    case "SheetMissing":
      return { name: "recoverySheet", household: outcome.value };
    case "WrongPin":
    case "Wait":
      return null;
    case "Unreadable":
      return { name: "storageProblem", problem: outcome.value };
  }
}

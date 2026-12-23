/** Calls of the pairing interactions and the events the network brings. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { MessageKey } from "#lib/i18n.ts";
import type { HouseholdSummary, InputProblem } from "./setup.ts";

export type DeviceSummary = {
  device_id: string;
  device_name: string;
  member_name: string;
  is_this_device: boolean;
  /** Joined with the recovery sheet, without anybody confirming it. */
  joined_with_sheet_at: { unix_millis: number } | null;
};

export type QrImage = { size: number; modules: boolean[] };

export type Invitation = {
  invitation_code: string;
  qr_image: QrImage;
  expires_at: { unix_millis: number };
};

export type JoinRequestSummary = {
  request_id: number;
  device_name: string;
  /** Missing if it is another device of the same member. */
  person_name: string | null;
};

export type JoinOutcome =
  { kind: "RequestSent" } | { kind: "InvalidCode" } | { kind: "NotReachable" };

export type ConfirmOutcome =
  { kind: "Confirmed"; value: DeviceSummary[] } | { kind: "PrivateAreaLocked" };

export type JoinAnswer =
  | { kind: "Approved"; value: HouseholdSummary }
  | { kind: "Rejected" }
  /** Only with the recovery sheet: nobody of the household called in time. */
  | { kind: "NotReachable" };

export type FinishOutcome =
  | { kind: "Finished"; value: HouseholdSummary }
  | { kind: "Invalid"; value: InputProblem[] }
  /** The household shown is not the one approved now. Nothing was saved. */
  | { kind: "Outdated" };

export const showDevices = () => invoke<DeviceSummary[]>("show_devices");

export type RemoveOutcome =
  | { kind: "Removed"; value: DeviceSummary[] }
  | { kind: "RecoveryCodeRequired" }
  | { kind: "WrongRecoveryCode" };

export const removeDevice = (
  deviceId: string,
  recoveryLines: string[] | null,
) => invoke<RemoveOutcome>("remove_device", { deviceId, recoveryLines });

export const inviteOwnDevice = () => invoke<Invitation>("invite_own_device");

export const invitePerson = (name: string) =>
  invoke<Invitation>("invite_person", { name });

export const joinWithCode = (invitationCode: string, deviceName: string) =>
  invoke<JoinOutcome>("join_with_code", { invitationCode, deviceName });

/** Rejects if the new device could not be saved. It was turned away then. */
export const confirmJoin = (requestId: number) =>
  invoke<ConfirmOutcome>("confirm_join", { requestId });

export const rejectJoin = (requestId: number) =>
  invoke<void>("reject_join", { requestId });

/** Rejects if the household could not be saved. */
/** `household` is the one the page showed: only that one is saved. */
export const finishJoining = (pin: string, household: HouseholdSummary) =>
  invoke<FinishOutcome>("finish_joining", { pin, household });

export const onJoinRequest = (handle: (request: JoinRequestSummary) => void) =>
  listen<JoinRequestSummary>("join-request", ({ payload }) => handle(payload));

export const onJoinAnswer = (handle: (answer: JoinAnswer) => void) =>
  listen<JoinAnswer>("join-answer", ({ payload }) => handle(payload));

/** What is wrong with the code, or null if somebody decides now. */
export function problemAfterJoin(outcome: JoinOutcome): MessageKey | null {
  switch (outcome.kind) {
    case "RequestSent":
      return null;
    case "InvalidCode":
      return "invalidCode";
    case "NotReachable":
      return "inviterNotReachable";
  }
}

/** The dark modules as an SVG path, one unit per module. */
export function qrPath({ size, modules }: QrImage): string {
  return modules
    .map((dark, i) =>
      dark ? `M${i % size} ${Math.floor(i / size)}h1v1h-1z` : "",
    )
    .join("");
}

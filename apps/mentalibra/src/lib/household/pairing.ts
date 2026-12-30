/** Calls of the pairing interactions and the events the network brings. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { MessageKey } from "#lib/i18n.ts";
import type { HouseholdSummary, InputProblem } from "./setup.ts";

export type DeviceSummary = {
  device_id: string;
  device_name: string;
  /** The same for every device of one person. */
  member_id: string;
  member_name: string;
  is_this_device: boolean;
  /** Missing for the first device of the household. */
  added_by: string | null;
  added_at: { unix_millis: number };
  /** Joined with the recovery sheet, without anybody confirming it. */
  joined_with_sheet_at: { unix_millis: number } | null;
};

export type QrImage = { size: number; modules: boolean[] };

export type Invitation = {
  /** The requests for it carry the same. */
  invitation_id: number;
  invitation_code: string;
  qr_image: QrImage;
  expires_at: { unix_millis: number };
};

export type JoinRequestSummary = {
  request_id: number;
  invitation_id: number;
  /** Afterwards the device is turned away. */
  expires_at: { unix_millis: number };
  device_name: string;
  /** Missing if it is another device of the same member. */
  person_name: string | null;
};

/** Who the inviting device lets this one join as. */
export type JoiningAs = "OwnDevice" | "NewPerson";

export type JoinOutcome =
  /** Nothing is sent before somebody agrees. */
  | { kind: "Offered"; value: JoiningAs }
  | { kind: "InvalidCode" }
  | { kind: "NotReachable" };

export type AgreeOutcome =
  /** Somebody has to type this number on the other device now. */
  | { kind: "Number"; value: { digits: string; approval_id: string } }
  /** Another device was faster, or the invitation has ended. */
  | { kind: "TurnedAway" }
  /** The other device did not keep to the rules. */
  | { kind: "Untrusted" }
  | { kind: "NotReachable" };

/** The device that was let in, and all devices by now. */
export type AddedDevice = { device_id: string; devices: DeviceSummary[] };

export type ConfirmOutcome =
  | { kind: "Confirmed"; value: AddedDevice }
  /** The device is in the household, but the answer did not reach it. */
  | { kind: "Unheard"; value: AddedDevice }
  | { kind: "PrivateAreaLocked" }
  /** How many tries are left. */
  | { kind: "WrongNumber"; value: number }
  /** The other device was turned away. */
  | { kind: "TooManyTries" }
  /**
   * This device may not let anybody in, or the invitation is too old. The
   * other device was turned away.
   */
  | { kind: "Unavailable" }
  /** Decided already, or a new invitation replaced it. Nothing was changed. */
  | { kind: "Outdated" };

/** The page hands `approval_id` back with the PIN. */
export type ApprovedJoin = { household: HouseholdSummary; approval_id: string };

/** Without an approval, the value is the identifier of the attempt. */
export type JoinAnswer =
  | { kind: "Approved"; value: ApprovedJoin }
  | { kind: "Rejected"; value: string }
  /** Only with the recovery sheet: nobody of the household called in time. */
  | { kind: "NotReachable"; value: string };

export type AcceptOutcome = { kind: "Accepted" } | { kind: "Outdated" };

export type FinishOutcome =
  | { kind: "Finished"; value: HouseholdSummary }
  | { kind: "Invalid"; value: InputProblem[] }
  /** The approval shown is not the one held now. Nothing was saved. */
  | { kind: "Outdated" };

export const showDevices = () => invoke<DeviceSummary[]>("show_devices");

export type RemoveOutcome =
  | { kind: "Removed"; value: DeviceSummary[] }
  /** One of them is gone already, or this device was removed itself. */
  | { kind: "Unavailable" };

/** All or none. Rejects if that could not be saved. */
export const removeDevices = (deviceIds: string[]) =>
  invoke<RemoveOutcome>("remove_devices", { deviceIds });

export const inviteOwnDevice = () => invoke<Invitation>("invite_own_device");

export const invitePerson = (name: string) =>
  invoke<Invitation>("invite_person", { name });

/** Not possible if the person has a device again. */
export type InviteFormerOutcome =
  { kind: "Invited"; value: Invitation } | { kind: "Unavailable" };

/** Invites somebody who lost every device, as the same person. */
export const inviteFormerMember = (memberId: string) =>
  invoke<InviteFormerOutcome>("invite_former_member", { memberId });

export const joinWithCode = (invitationCode: string, deviceName: string) =>
  invoke<JoinOutcome>("join_with_code", { invitationCode, deviceName });

/** Agrees to the offer shown last. The answer comes as a `join-answer`. */
export const agreeToOffer = () => invoke<AgreeOutcome>("agree_to_offer");

/** Rejects if the new device could not be saved. It was turned away then. */
export const confirmJoin = (requestId: number, typedNumber: string) =>
  invoke<ConfirmOutcome>("confirm_join", { requestId, typedNumber });

export const rejectJoin = (requestId: number) =>
  invoke<void>("reject_join", { requestId });

/** Breaks the attempt off. Nothing was saved yet. */
export const cancelJoining = () => invoke<void>("cancel_joining");

/** The person saw the other device name this one as let in. */
export const acceptJoinApproval = (approvalId: string) =>
  invoke<AcceptOutcome>("accept_join_approval", { approvalId });

/** Rejects if the household could not be saved. */
/** Saves only the approval the page showed. */
export const finishJoining = (pin: string, approvalId: string) =>
  invoke<FinishOutcome>("finish_joining", { pin, approvalId });

export const onJoinRequest = (handle: (request: JoinRequestSummary) => void) =>
  listen<JoinRequestSummary>("join-request", ({ payload }) => handle(payload));

export const onJoinAnswer = (handle: (answer: JoinAnswer) => void) =>
  listen<JoinAnswer>("join-answer", ({ payload }) => handle(payload));

/**
 * The answer to this attempt. It may arrive before the page knows the attempt,
 * and one to an earlier attempt may still be on its way.
 */
export const findAnswer = (
  answers: JoinAnswer[],
  attemptId: string,
): JoinAnswer | undefined =>
  answers.find(
    ({ kind, value }) =>
      (kind === "Approved" ? value.approval_id : value) === attemptId,
  );

/** What went wrong, or null if joining goes on. */
export function problemAfterJoin(
  outcome: JoinOutcome | AgreeOutcome,
): MessageKey | null {
  switch (outcome.kind) {
    case "Offered":
    case "Number":
      return null;
    case "InvalidCode":
      return "invalidCode";
    case "NotReachable":
      return "inviterNotReachable";
    case "TurnedAway":
      return "otherDeviceFaster";
    case "Untrusted":
      return "inviterUntrusted";
  }
}

/** In two groups, easier to read out and to type. */
export const groupDigits = (digits: string): string =>
  `${digits.slice(0, 3)} ${digits.slice(3)}`;

/** Whether six digits were typed. Spaces and hyphens do not count. */
export const isNumberComplete = (typed: string): boolean =>
  /^\d{6}$/.test(typed.replace(/[\s-]/g, ""));

/** What somebody agrees to on the new device. */
export const offerText = (joiningAs: JoiningAs): MessageKey =>
  joiningAs === "OwnDevice" ? "offerOwnDevice" : "offerNewPerson";

/** The dark modules as an SVG path, one unit per module. */
export function qrPath({ size, modules }: QrImage): string {
  return modules
    .map((dark, i) =>
      dark ? `M${i % size} ${Math.floor(i / size)}h1v1h-1z` : "",
    )
    .join("");
}

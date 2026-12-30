/** Calls of the household interactions and what the page makes of them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale } from "../i18n.ts";

export type MemberSummary = {
  member_id: string;
  name: string;
  is_me: boolean;
  device_count: number;
};

export type HouseholdMembersSummary = {
  household_name: string;
  members: MemberSummary[];
  cared_for_persons: CaredForPerson[];
};

export type CaredForPerson = {
  person_id: string;
  name: string;
  /** Like 2019-05-04. */
  birth_date: string | null;
};

export type CaredForPersonDraft = Omit<CaredForPerson, "person_id">;

export type PersonProblem = "NameMissing" | "BirthDateInFuture";

export type AddPersonOutcome =
  { kind: "Saved" } | { kind: "Invalid"; value: PersonProblem };

export type EditPersonOutcome = AddPersonOutcome | { kind: "Missing" };

/** Not possible if one of them got or lost a device in the meantime. */
export type MergeMembersOutcome =
  { kind: "Merged"; value: HouseholdMembersSummary } | { kind: "Unavailable" };

/** Those who lost every device, and those who have one. */
export function splitMembers(members: MemberSummary[]) {
  const hasDevice = (member: MemberSummary) => member.device_count > 0;
  return {
    present: members.filter(hasDevice),
    absent: members.filter((member) => !hasDevice(member)),
  };
}

export const showHousehold = () =>
  invoke<HouseholdMembersSummary>("show_household");

/** Gives everything of the former member to the other one, for good. Rejects
 * if it could not be saved. */
export const mergeMembers = (formerMemberId: string, memberId: string) =>
  invoke<MergeMembersOutcome>("merge_members", { formerMemberId, memberId });

/** Rejects if the person could not be saved. */
export const addCaredForPerson = (draft: CaredForPersonDraft) =>
  invoke<AddPersonOutcome>("add_cared_for_person", { draft });

/** Rejects if the person could not be saved. */
export const editCaredForPerson = (
  personId: string,
  draft: CaredForPersonDraft,
) => invoke<EditPersonOutcome>("edit_cared_for_person", { personId, draft });

export const deviceCountText = (locale: Locale, count: number): string =>
  count === 1
    ? t(locale, "oneDevice")
    : t(locale, "deviceCount").replace("{count}", String(count));

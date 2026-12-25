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
};

export const showHousehold = () =>
  invoke<HouseholdMembersSummary>("show_household");

export const deviceCountText = (locale: Locale, count: number): string =>
  count === 1
    ? t(locale, "oneDevice")
    : t(locale, "deviceCount").replace("{count}", String(count));

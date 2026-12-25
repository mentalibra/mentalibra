/** Removals that contradict each other, and what the person says about them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale } from "../i18n.ts";
import type { DeviceSummary } from "./pairing.ts";

export type DisputedRemoval = {
  entry_id: string;
  removed_by: DeviceSummary;
  removed_devices: DeviceSummary[];
  /** Missing while nobody answered on this device. */
  counts: boolean | null;
};

/** The chosen answers by entry. */
export type Answers = Record<string, boolean | null>;

export const showDisputedRemovals = () =>
  invoke<DisputedRemoval[]>("show_disputed_removals");

/** Only for this device. Rejects if the answers could not be saved. */
export const decideRemovals = (removals: DisputedRemoval[], answers: Answers) =>
  invoke<DisputedRemoval[]>("decide_removals", {
    decisions: removals.flatMap(({ entry_id }) => {
      const counts = answers[entry_id] ?? null;
      return counts === null ? [] : [{ entry_id, counts }];
    }),
  });

/** The answers given so far. Nothing is chosen for the person. */
export const givenAnswers = (removals: DisputedRemoval[]): Answers =>
  Object.fromEntries(
    removals.map(({ entry_id, counts }) => [entry_id, counts]),
  );

export const isAnswered = (removals: DisputedRemoval[], answers: Answers) =>
  removals.every(({ entry_id }) => (answers[entry_id] ?? null) !== null);

/** Two devices may have the same name, so the person and the day tell more. */
export function describeDevice(locale: Locale, device: DeviceSummary): string {
  const person = device.member_name || t(locale, "unknownMember");
  const day = new Date(device.added_at.unix_millis).toLocaleDateString(locale);
  const mark = device.is_this_device ? `, ${t(locale, "thisDeviceMark")}` : "";
  return `${device.device_name} (${person}, ${t(locale, "deviceSince")} ${day}${mark})`;
}

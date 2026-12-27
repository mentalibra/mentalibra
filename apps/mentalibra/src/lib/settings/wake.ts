/** The calls behind the page about waking this phone, and its texts. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { HouseholdSummary, Page } from "../household/setup.ts";
import type { MessageKey } from "../i18n.ts";

export type WakeState =
  | "PeriodicOnly"
  /** The app has not sent an address yet. */
  | "Registering"
  | "On"
  /** Somebody has removed the chosen app. */
  | "DistributorMissing";

/** An app that passes signals on, for example ntfy. */
export type Distributor = { distributor_id: string; name: string };

export type WakeSettings = {
  state: WakeState;
  distributors: Distributor[];
  chosen_distributor_id: string | null;
};

export type WakeMethod =
  { kind: "PeriodicOnly" } | { kind: "Distributor"; value: string };

/** Null on a computer: while it runs, it is connected anyway. */
export const showWakeSettings = () =>
  invoke<WakeSettings | null>("show_wake_settings");

/** Rejects if it could not be saved. */
export const chooseWakeMethod = (method: WakeMethod) =>
  invoke<"Chosen" | "NoDistributor">("choose_wake_method", { method });

/** Shows ntfy in a store, outside of the app. */
export const openWakeAppStore = (isGooglePlay: boolean) =>
  invoke<void>("open_wake_app_store", { isGooglePlay });

/** This phone can be woken from now on, or not any more. */
export const onWakeEndpointUpdated = (handle: () => void) =>
  listen("wake-endpoint-updated", handle);

export const wakeStateText = (state: WakeState): MessageKey =>
  (
    ({
      PeriodicOnly: "wakeOff",
      Registering: "wakeRegistering",
      On: "wakeOn",
      DistributorMissing: "wakeAppMissing",
    }) as const
  )[state];

/** The apps to choose from: one that is in use already is not offered. */
export const offeredApps = (settings: WakeSettings): Distributor[] =>
  settings.distributors.filter(
    ({ distributor_id }) => distributor_id !== settings.chosen_distributor_id,
  );

/** Setting up a phone ends with an offer to wake it, unless it is on already. */
export async function pageAfterSetup(
  household: HouseholdSummary,
): Promise<Page> {
  const settings = await showWakeSettings().catch(() => null);
  const isOffered = settings?.state === "PeriodicOnly";
  return { name: isOffered ? "wakeStep" : "today", household };
}

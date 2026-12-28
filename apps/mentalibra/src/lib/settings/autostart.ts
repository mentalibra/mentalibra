/** Starting with Windows, and what goes on without a window. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type AutostartState = "On" | "Off" | "NotAvailable";

export const showBackgroundSettings = () =>
  invoke<{ autostart: AutostartState }>("show_background_settings");

export const saveAutostart = (isOn: boolean) =>
  invoke<"Saved" | "NotAllowed">("save_autostart", { isOn });

type Notes = Pick<Storage, "getItem" | "setItem">;

const OFFER = "autostart-offer";
const TOLD = "tray-told";

/**
 * Called when something was saved that comes at its time: only then is it
 * worth offering. "Today" offers it once.
 */
export function noteAutostartReason(notes: Notes = localStorage) {
  if (!notes.getItem(OFFER)) notes.setItem(OFFER, "due");
}

export async function isAutostartOfferDue(notes: Notes = localStorage) {
  if (notes.getItem(OFFER) !== "due") return false;
  return (await showBackgroundSettings()).autostart === "Off";
}

/** Whatever the answer was, nobody is asked again. */
export const closeAutostartOffer = (notes: Notes = localStorage) =>
  notes.setItem(OFFER, "answered");

/** The window is gone, but the app goes on next to the clock. */
export const onWindowHidden = (handle: () => void) =>
  listen("window-hidden", handle);

/** Says so the first time, or it would look as if the app had ended. */
export async function tellAboutTray(notes: Notes = localStorage) {
  if (notes.getItem(TOLD)) return;
  notes.setItem(TOLD, "yes");
  await invoke<void>("tell_about_tray");
}

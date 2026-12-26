/** The calls behind the settings page. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, type Locale } from "../i18n.ts";

/** Times are like 07:00:00. */
export type ReminderPreferences = {
  is_push_on: boolean;
  /** Null without a morning summary. */
  morning_summary_at: string | null;
  /** There are no quiet hours if both are the same. */
  quiet_from: string;
  quiet_until: string;
  event_lead_minutes: number;
};

/** Whether this device lets the app remind. */
export type NotificationAccess = "Allowed" | "Inexact" | "NotAllowed";

export type ReminderSettings = {
  preferences: ReminderPreferences;
  is_silent: boolean;
  access: NotificationAccess;
};

export type ReminderSettingsEdit = Omit<ReminderSettings, "access">;

export type ReminderProblem =
  "MorningSummaryInQuietHours" | "LeadTimeOutOfRange";

export type SaveSettingsOutcome =
  { kind: "Saved" } | { kind: "Invalid"; value: ReminderProblem };

export const showReminderSettings = () =>
  invoke<ReminderSettings>("show_reminder_settings");

/** Rejects if the settings could not be saved. */
export const saveReminderSettings = (edit: ReminderSettingsEdit) =>
  invoke<SaveSettingsOutcome>("save_reminder_settings", { edit });

/** Somebody has tapped on a reminder. */
export const onReminderOpened = (handle: () => void) =>
  listen("reminder-opened", handle);

/** Asks whoever uses the device and waits for the answer. */
export const allowNotifications = () =>
  invoke<NotificationAccess>("allow_notifications");

export const scheduleTestReminder = () =>
  invoke<"Scheduled" | "NotAllowed">("schedule_test_reminder");

/** The usual lead times, and the one that was chosen elsewhere. */
export const leadChoices = (current: number) =>
  [...new Set([0, 10, 15, 30, 60, 120, current])].sort((a, b) => a - b);

export function leadText(locale: Locale, minutes: number): string {
  if (minutes === 0) return t(locale, "leadNone");
  const isHours = minutes % 60 === 0;
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: isHours ? "hour" : "minute",
    unitDisplay: "long",
  }).format(isHours ? minutes / 60 : minutes);
}

const ASKED = "reminders-asked";

/**
 * Called when something with a time was saved: only then does the question of
 * Android make sense. Asks once; after that the settings page helps.
 */
export async function askForReminders(
  storage: Pick<Storage, "getItem" | "setItem"> = localStorage,
) {
  if (storage.getItem(ASKED)) return;
  try {
    const { access, is_silent } = await showReminderSettings();
    if (access !== "NotAllowed" || is_silent) return;
    storage.setItem(ASKED, "yes");
    await allowNotifications();
  } catch {
    // The settings page says what is wrong.
  }
}

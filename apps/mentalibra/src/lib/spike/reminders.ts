/** One reminder of the idle test. */
export type TestReminder = { id: number; at: number; label: string };

/** Delays of the idle test: short ones to check the setup, 24 h for the spike. */
export const testDelays = [
  { minutes: 2, label: "2 min" },
  { minutes: 30, label: "30 min" },
  { minutes: 8 * 60, label: "8 h" },
  { minutes: 24 * 60, label: "24 h" },
] as const;

/** First notification id of the test; ids stay below 2^31 for Android. */
export const FIRST_ID = 4100;

/** Plans the test reminders from `now` (ms since epoch), rounded to whole minutes. */
export function planTestReminders(now: number): TestReminder[] {
  const minute = 60_000;
  const start = Math.ceil(now / minute) * minute;
  return testDelays.map((delay, index) => ({
    id: FIRST_ID + index,
    at: start + delay.minutes * minute,
    label: delay.label,
  }));
}

/** Status of a reminder given the ids Android still has pending. */
export function reminderStatus(
  reminder: TestReminder,
  pendingIds: number[],
  now: number,
): "waiting" | "due" | "missing" {
  if (pendingIds.includes(reminder.id))
    return reminder.at > now ? "waiting" : "due";
  return reminder.at > now ? "missing" : "due";
}

/** Delay of an observed notification in whole minutes (negative = early). */
export function deviationMinutes(
  plannedAt: number,
  observedAt: number,
): number {
  return Math.round((observedAt - plannedAt) / 60_000);
}

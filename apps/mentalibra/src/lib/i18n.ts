/**
 * Minimal translations. English is the source language; German is the first
 * translation. A proper i18n library can replace this once the UI grows.
 */
export const messages = {
  en: {
    night: "Good night",
    morning: "Good morning",
    day: "Good afternoon",
    evening: "Good evening",
    nothingToday: "Nothing to do today. Mentalibra is still being built.",
    version: "Version",
    reminderTest: "Reminder test",
    reminderTestIntro:
      "Test for developers: schedules four local reminders (2 min, 30 min, 8 h, 24 h). Leave the phone untouched and note when each one arrives.",
    allowNotifications: "Allow notifications",
    notificationsBlocked: "Notifications are not allowed.",
    startTest: "Start test",
    cancelTest: "Cancel test",
    plannedFor: "planned for",
    statusWaiting: "waiting",
    statusDue: "due – check the notification time",
    statusMissing: "missing – Android dropped it",
    reminderTitle: "Mentalibra test reminder",
    back: "Back",
  },
  de: {
    night: "Gute Nacht",
    morning: "Guten Morgen",
    day: "Guten Tag",
    evening: "Guten Abend",
    nothingToday: "Heute ist nichts zu tun. Mentalibra entsteht gerade.",
    version: "Version",
    reminderTest: "Erinnerungs-Test",
    reminderTestIntro:
      "Test für Entwickler: plant vier lokale Erinnerungen (2 Min., 30 Min., 8 Std., 24 Std.). Das Handy liegen lassen und notieren, wann jede ankommt.",
    allowNotifications: "Benachrichtigungen erlauben",
    notificationsBlocked: "Benachrichtigungen sind nicht erlaubt.",
    startTest: "Test starten",
    cancelTest: "Test abbrechen",
    plannedFor: "geplant für",
    statusWaiting: "wartet",
    statusDue: "fällig – Zeit der Benachrichtigung prüfen",
    statusMissing: "fehlt – von Android verworfen",
    reminderTitle: "Mentalibra-Testerinnerung",
    back: "Zurück",
  },
} as const;

export type Locale = keyof typeof messages;
export type MessageKey = keyof (typeof messages)["en"];

/** Picks a supported locale from a BCP 47 language tag, falling back to English. */
export function pickLocale(languageTag: string | undefined): Locale {
  const base = (languageTag ?? "").toLowerCase().split("-")[0];
  return base in messages ? (base as Locale) : "en";
}

export function t(locale: Locale, key: MessageKey): string {
  return messages[locale][key];
}

/** Greeting key for the time of day. */
export function greetingKey(date: Date): MessageKey {
  const hour = date.getHours();
  if (hour < 5) return "night";
  if (hour < 11) return "morning";
  if (hour < 18) return "day";
  return "evening";
}

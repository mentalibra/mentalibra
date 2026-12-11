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
    wakeTest: "Wake test",
    wakeTestIntro:
      "Test for developers: wakes this phone through UnifiedPush (for example the ntfy app) with an empty signal. No household data is sent.",
    receiveOnThisPhone: "Receive on this phone",
    registerPush: "Register",
    unregisterPush: "Unregister",
    distributor: "Distributor",
    endpoint: "Endpoint",
    receivedSignals: "Received signals",
    sendFromThisDevice: "Send from this device",
    endpointOfPhone: "Endpoint of the phone",
    sendSignal: "Send wake signal",
    sentAt: "Sent at",
    refresh: "Refresh",
    copy: "Copy",
    back: "Back",
  },
  de: {
    night: "Gute Nacht",
    morning: "Guten Morgen",
    day: "Guten Tag",
    evening: "Guten Abend",
    nothingToday: "Heute ist nichts zu tun. Mentalibra entsteht gerade.",
    version: "Version",
    wakeTest: "Weck-Test",
    wakeTestIntro:
      "Test für Entwickler: weckt dieses Handy über UnifiedPush (zum Beispiel die App ntfy) mit einem leeren Signal. Es werden keine Haushaltsdaten gesendet.",
    receiveOnThisPhone: "Auf diesem Handy empfangen",
    registerPush: "Registrieren",
    unregisterPush: "Abmelden",
    distributor: "Verteiler",
    endpoint: "Endpunkt",
    receivedSignals: "Empfangene Signale",
    sendFromThisDevice: "Von diesem Gerät senden",
    endpointOfPhone: "Endpunkt des Handys",
    sendSignal: "Wecksignal senden",
    sentAt: "Gesendet um",
    refresh: "Aktualisieren",
    copy: "Kopieren",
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

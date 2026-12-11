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
    syncTest: "Sync test",
    syncTestIntro:
      "Test for developers: syncs one test entry with another device. Do not enter personal data.",
    thisDevice: "This device",
    copy: "Copy",
    copied: "Copied",
    entry: "Test entry",
    save: "Save",
    otherDevice: "ID of the other device",
    syncNow: "Sync now",
    syncing: "Syncing …",
    connectTime: "Connected after",
    totalTime: "In sync after",
    path: "Path",
    pathDirect: "direct",
    pathRelay: "via relay",
    pathUnknown: "unknown",
    receivedChanges: "Received changes",
    yes: "yes",
    no: "no",
    changedByPeer: "Updated by another device",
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
    scanTest: "Scan test",
    scanTestIntro:
      "Test for developers: measures how fast this device finds a document in a photo. Nothing is stored or sent.",
    runBenchmark: "Measure 20 frames",
    measuring: "Measuring …",
    loadTime: "Model loaded in",
    perFrame: "Per frame (min / median / max)",
    cpuThreads: "CPU threads",
    pickPhoto: "Try a photo",
    documentArea: "Document area",
    noDocument: "No document found",
    back: "Back",
  },
  de: {
    night: "Gute Nacht",
    morning: "Guten Morgen",
    day: "Guten Tag",
    evening: "Guten Abend",
    nothingToday: "Heute ist nichts zu tun. Mentalibra entsteht gerade.",
    version: "Version",
    syncTest: "Abgleich-Test",
    syncTestIntro:
      "Test für Entwickler: gleicht einen Testeintrag mit einem anderen Gerät ab. Keine persönlichen Daten eingeben.",
    thisDevice: "Dieses Gerät",
    copy: "Kopieren",
    copied: "Kopiert",
    entry: "Testeintrag",
    save: "Speichern",
    otherDevice: "ID des anderen Geräts",
    syncNow: "Jetzt abgleichen",
    syncing: "Gleiche ab …",
    connectTime: "Verbunden nach",
    totalTime: "Abgeglichen nach",
    path: "Weg",
    pathDirect: "direkt",
    pathRelay: "über Relay",
    pathUnknown: "unbekannt",
    receivedChanges: "Änderungen erhalten",
    yes: "ja",
    no: "nein",
    changedByPeer: "Von einem anderen Gerät aktualisiert",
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
    scanTest: "Scan-Test",
    scanTestIntro:
      "Test für Entwickler: misst, wie schnell dieses Gerät ein Dokument auf einem Foto findet. Es wird nichts gespeichert oder gesendet.",
    runBenchmark: "20 Bilder messen",
    measuring: "Messe …",
    loadTime: "Modell geladen in",
    perFrame: "Pro Bild (min / Median / max)",
    cpuThreads: "CPU-Threads",
    pickPhoto: "Foto ausprobieren",
    documentArea: "Dokumentfläche",
    noDocument: "Kein Dokument gefunden",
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

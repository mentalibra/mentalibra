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
    aiTest: "AI test",
    aiTestIntro:
      "Test for developers: measures local language models and German speech recognition on this device. Nothing leaves the device.",
    thisBuild: "This build",
    languageModel: "Language model",
    speechRecognition: "Speech recognition",
    available: "available",
    notInBuild: "not in this build",
    cpuThreads: "CPU threads",
    memoryUse: "Memory use",
    models: "Models on this device",
    none: "none",
    download: "Download",
    downloading: "Downloading …",
    customModel: "Other model (https URL and file name)",
    model: "Model",
    prompt: "Prompt",
    maxTokens: "Max. tokens",
    repeatFiveMinutes: "Repeat for 5 minutes (battery test)",
    run: "Run",
    running: "Running …",
    loadTime: "Model loaded in",
    promptSpeed: "Prompt (tokens/s)",
    generationSpeed: "Generation (tokens/s)",
    battery: "Battery",
    runs: "Runs",
    record: "Record",
    stop: "Stop and transcribe",
    heard: "Heard",
    errorRate: "Word error rate",
    realTime: "Time / audio length",
    average: "Average",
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
    aiTest: "KI-Test",
    aiTestIntro:
      "Test für Entwickler: misst lokale Sprachmodelle und deutsche Spracherkennung auf diesem Gerät. Nichts verlässt das Gerät.",
    thisBuild: "Dieser Build",
    languageModel: "Sprachmodell",
    speechRecognition: "Spracherkennung",
    available: "verfügbar",
    notInBuild: "nicht in diesem Build",
    cpuThreads: "CPU-Threads",
    memoryUse: "Speicherverbrauch",
    models: "Modelle auf diesem Gerät",
    none: "keine",
    download: "Herunterladen",
    downloading: "Lade herunter …",
    customModel: "Anderes Modell (https-URL und Dateiname)",
    model: "Modell",
    prompt: "Eingabe",
    maxTokens: "Max. Tokens",
    repeatFiveMinutes: "5 Minuten wiederholen (Akkutest)",
    run: "Starten",
    running: "Läuft …",
    loadTime: "Modell geladen in",
    promptSpeed: "Eingabe (Tokens/s)",
    generationSpeed: "Erzeugung (Tokens/s)",
    battery: "Akku",
    runs: "Durchläufe",
    record: "Aufnehmen",
    stop: "Stoppen und erkennen",
    heard: "Erkannt",
    errorRate: "Wortfehlerrate",
    realTime: "Zeit / Audiolänge",
    average: "Durchschnitt",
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

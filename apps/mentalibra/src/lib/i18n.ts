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

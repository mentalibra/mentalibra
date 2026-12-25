/** How a task comes back, and how the page says it. */
import { t, type Locale, type MessageKey } from "../i18n.ts";

export const rhythmUnits = ["Days", "Weeks", "Months", "Years"] as const;

export type RhythmUnit = (typeof rhythmUnits)[number];

export type Rhythm = {
  every: number;
  unit: RhythmUnit;
  /** Only for weeks, 1 for Monday. */
  weekdays: number[];
};

const DAY_MILLIS = 24 * 60 * 60 * 1000;

const texts: Record<RhythmUnit, [one: MessageKey, many: MessageKey]> = {
  Days: ["everyDay", "everyDays"],
  Weeks: ["everyWeek", "everyWeeks"],
  Months: ["everyMonth", "everyMonths"],
  Years: ["everyYear", "everyYears"],
};

/** A number field can also be empty or have a fraction. */
export const isPossibleEvery = (every: number | null) =>
  every !== null && Number.isInteger(every) && every >= 1 && every <= 999;

/** Midnight UTC, so that no clock change gets in between. */
const toUtc = (date: string) => new Date(`${date}T00:00:00Z`);

/** 1 for Monday. */
export const weekdayOf = (date: string) => toUtc(date).getUTCDay() || 7;

/** The seven days as the language names them, 1 for Monday. */
export function weekdayNames(
  locale: Locale,
  weekday: "short" | "long",
): { day: number; name: string }[] {
  const format = new Intl.DateTimeFormat(locale, { weekday, timeZone: "UTC" });
  return [1, 2, 3, 4, 5, 6, 7].map((day) => ({
    day,
    // January 1, 2024 is a Monday.
    name: format.format(new Date(Date.UTC(2024, 0, day))),
  }));
}

/** Like "every 2 weeks on Monday and Thursday". */
export function rhythmText(
  locale: Locale,
  { every, unit, weekdays }: Rhythm,
): string {
  const names = weekdayNames(locale, "long")
    .filter(({ day }) => weekdays.includes(day))
    .map(({ name }) => name);
  const days = new Intl.ListFormat(locale).format(names);
  return t(locale, texts[unit][every === 1 ? 0 : 1])
    .replace("{count}", () => String(every))
    .replace("{days}", () => days);
}

/**
 * The first day from `date` on that fits, for the preview only. The week of
 * `date` counts as the first one, from Monday to Sunday.
 */
export function firstDate(date: string, rhythm: Rhythm): string {
  if (rhythm.unit !== "Weeks" || rhythm.weekdays.length === 0) return date;
  const start = toUtc(date).getTime();
  const offset = weekdayOf(date) - 1;
  for (let days = 0; ; days++) {
    const week = Math.floor((offset + days) / 7);
    const weekday = ((offset + days) % 7) + 1;
    if (week % rhythm.every === 0 && rhythm.weekdays.includes(weekday)) {
      return new Date(start + days * DAY_MILLIS).toISOString().slice(0, 10);
    }
  }
}

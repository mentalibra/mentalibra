/** Calls of the interactions with the week plan and what the page makes of
    them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale, type MessageKey } from "../i18n.ts";
import { fieldTime, type PersonName } from "../tasks/tasks.ts";

export type WeekPlanChoice = {
  /** Everybody if there are none. */
  person_ids: string[];
  /** Also what is for nobody in particular. */
  with_unassigned: boolean;
  /** Any day of the week to show. The usual week without one. */
  week_of: string | null;
};

export type SymbolTarget =
  { kind: "Event"; value: string } | { kind: "Routine"; value: string };

/** A box of the plan. */
export type WeekPlanRow = {
  target: SymbolTarget;
  title: string;
  symbol: string | null;
  /** Null if it takes all day. */
  time: string | null;
  /** More than one if it does not take place every week. */
  every_weeks: number;
  person_names: string[];
};

export const dayParts = ["morning", "afternoon", "evening"] as const;

export type DayPart = (typeof dayParts)[number];

export type WeekPlanDay = Record<DayPart, WeekPlanRow[]>;

export type WeekPlanSummary = {
  persons: PersonName[];
  today: string;
  /** From Monday on. */
  days: WeekPlanDay[];
};

/** Missing: it is gone or private by now. */
export type ChooseSymbolOutcome = "Saved" | "Missing";

export type PrintOutcome = "Opened" | "NotAvailable";

export const showWeekPlan = (choice: WeekPlanChoice) =>
  invoke<WeekPlanSummary>("show_week_plan", { choice });

/** Rejects if the picture could not be saved. */
export const chooseSymbol = (target: SymbolTarget, symbol: string | null) =>
  invoke<ChooseSymbolOutcome>("choose_symbol", { choice: { target, symbol } });

/** Opens the print dialog of the system, or that of the browser. */
export async function printPage(title: string): Promise<void> {
  const outcome = await invoke<PrintOutcome>("print_week_plan", { title });
  if (outcome === "NotAvailable") window.print();
}

export const partNames: Record<DayPart, MessageKey> = {
  morning: "planMorning",
  afternoon: "planAfternoon",
  evening: "planEvening",
};

/** The pictures of this app, in the order in which they are offered. */
export const symbolNames = {
  school: "symbolSchool",
  bag: "symbolBag",
  homework: "symbolHomework",
  play: "symbolPlay",
  playground: "symbolPlayground",
  puzzle: "symbolPuzzle",
  football: "symbolFootball",
  swimming: "symbolSwimming",
  running: "symbolRunning",
  cycling: "symbolCycling",
  dancing: "symbolDancing",
  riding: "symbolRiding",
  music: "symbolMusic",
  art: "symbolArt",
  read: "symbolRead",
  television: "symbolTelevision",
  nature: "symbolNature",
  dog: "symbolDog",
  breakfast: "symbolBreakfast",
  eat: "symbolEat",
  cook: "symbolCook",
  shopping: "symbolShopping",
  broom: "symbolBroom",
  bath: "symbolBath",
  shower: "symbolShower",
  teeth: "symbolTeeth",
  sleep: "symbolSleep",
  doctor: "symbolDoctor",
  dentist: "symbolDentist",
  visit: "symbolVisit",
  grandparents: "symbolGrandparents",
  gift: "symbolGift",
  bus: "symbolBus",
  car: "symbolCar",
  work: "symbolWork",
} satisfies Record<string, MessageKey>;

const pictures = import.meta.glob<string>("./pictures/*.svg", {
  eager: true,
  query: "?url&no-inline",
  import: "default",
});

/** Null without a picture, also if only a newer app has it. */
export const pictureOf = (symbol: string | null): string | null =>
  pictures[`./pictures/${symbol}.svg`] ?? null;

export type PlanLook = "Children" | "Adults";

/** The small line of a box, like "15:00 · every 2 weeks · Mia". */
export function detailsText(
  locale: Locale,
  row: WeekPlanRow,
  showing: { times: boolean; names: boolean },
): string {
  const everyWeeks = t(locale, "planEveryWeeks").replace("{weeks}", () =>
    String(row.every_weeks),
  );
  return [
    showing.times && fieldTime(row.time),
    row.every_weeks > 1 && everyWeeks,
    showing.names && row.person_names.join(", "),
  ]
    .filter(Boolean)
    .join(" · ");
}

/** How high the boxes of the sheet are and how many fit into each part. */
export type SheetSize = { boxHeight: number; slots: Record<DayPart, number> };

/** In millimetres: what A4 in landscape leaves for the boxes. */
const ROOM = 162;

/** From here on the picture is above the text. */
export const TALL_BOX = 24;

/** In millimetres. Smaller boxes than the last one could not be read. */
const boxHeights: Record<PlanLook, number[]> = {
  Children: [36, 28, TALL_BOX, 15, 12, 9],
  Adults: [15, 12, 9],
};

/**
 * The largest boxes with which everything fits on one sheet. If even the
 * smallest are too many, the fullest part gives way.
 */
export function fitSheet(days: WeekPlanDay[], look: PlanLook): SheetSize {
  const heights = boxHeights[look];
  const slots = Object.fromEntries(
    dayParts.map((part) => [
      part,
      Math.max(1, ...days.map((day) => day[part].length)),
    ]),
  ) as Record<DayPart, number>;
  const count = () => dayParts.reduce((sum, part) => sum + slots[part], 0);
  const fitting = heights.find((height) => count() * height <= ROOM);
  if (fitting) return { boxHeight: fitting, slots };
  const boxHeight = Math.min(...heights);
  while (count() * boxHeight > ROOM) {
    const fullest = dayParts.reduce((a, b) => (slots[b] > slots[a] ? b : a));
    slots[fullest] -= 1;
  }
  return { boxHeight, slots };
}

/** What a part of a day shows, and how many boxes are left out. */
export const fitRows = (
  rows: WeekPlanRow[],
  slots: number,
): { shown: WeekPlanRow[]; more: number } => {
  // Saying that there is more takes the place of a box.
  const shown = rows.length > slots ? rows.slice(0, slots - 1) : rows;
  return { shown, more: rows.length - shown.length };
};

/** Monday to Sunday of the week with this day, like 2027-01-05. */
export function weekOf(day: string): { monday: Date; sunday: Date } {
  const shift = (days: number) => {
    const date = new Date(`${day}T12:00:00`);
    date.setDate(date.getDate() + days);
    return date;
  };
  const sinceMonday = (shift(0).getDay() + 6) % 7;
  return { monday: shift(-sinceMonday), sunday: shift(6 - sinceMonday) };
}

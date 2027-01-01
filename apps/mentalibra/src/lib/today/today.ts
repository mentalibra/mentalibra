/** The call behind the page of today and what the page makes of it. */
import { invoke } from "@tauri-apps/api/core";
import type { CalendarRow } from "../calendar/calendar.ts";
import type { ResponsibilityRow } from "../responsibilities/responsibilities.ts";
import type { RunSummary } from "../routines/runs.ts";
import {
  visibleRows,
  withCompleted,
  type CompletedRow,
  type PersonName,
  type TaskRow,
} from "../tasks/tasks.ts";

export type TodaySummary = {
  /** Like 2026-12-24. */
  date: string;
  /** Mine that are running or about to begin. */
  routines: RunSummary[];
  /** Those somebody asks me about, or answered me about. */
  offers: ResponsibilityRow[];
  /** The same for single tasks. */
  task_offers: TaskRow[];
  /** Mine that have waited for long. Somebody could relieve me. */
  follow_ups: TaskRow[];
  events: CalendarRow[];
  /** Mine. */
  due_today: TaskRow[];
  /** Mine, from earlier days. */
  still_open: TaskRow[];
  /** Due by now, and nobody takes care of them yet. */
  unassigned: TaskRow[];
  first_event_tomorrow: CalendarRow | null;
  persons: PersonName[];
  is_private_area_open: boolean;
};

export const showToday = () => invoke<TodaySummary>("show_today");

/** In the order the page shows them. */
export const taskSections = ["due_today", "still_open", "unassigned"] as const;

export type TaskSection = (typeof taskSections)[number];

/** What was completed here and is still shown, by section. */
export type CompletedToday = Record<TaskSection, CompletedRow[]>;

export const nothingCompleted = (): CompletedToday => ({
  due_today: [],
  still_open: [],
  unassigned: [],
});

/**
 * What may be on the screen: what is private disappears the moment the
 * private area is locked, before anything is read again.
 */
export function visibleToday(
  today: TodaySummary,
  completed: CompletedToday,
  privateOpen: boolean,
) {
  const isVisible = ({ subject }: CalendarRow) =>
    privateOpen || subject.kind === "Busy" || !subject.value.key.is_private;
  const events = today.events.filter(isVisible);
  const tomorrow = today.first_event_tomorrow;
  const sections = taskSections
    .map((section) => ({
      section,
      rows: visibleRows(
        withCompleted(today[section], completed[section]),
        privateOpen,
      ),
    }))
    .filter(({ rows }) => rows.length > 0);
  return {
    events,
    sections,
    tomorrow: tomorrow && isVisible(tomorrow) ? tomorrow : null,
    isEmpty:
      today.routines.length === 0 &&
      today.offers.length === 0 &&
      today.task_offers.length === 0 &&
      today.follow_ups.length === 0 &&
      events.length === 0 &&
      sections.length === 0,
  };
}

/** How long this day still lasts, on the clock of this device. */
export function millisUntilTomorrow(now: Date): number {
  const tomorrow = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + 1,
  );
  return tomorrow.getTime() - now.getTime();
}

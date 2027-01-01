import { describe, expect, it } from "vitest";
import type { CalendarRow, EventSummary } from "../calendar/calendar";
import type { TaskRow } from "../tasks/tasks";
import {
  millisUntilTomorrow,
  nothingCompleted,
  visibleToday,
  type TodaySummary,
} from "./today";

const task = (title: string, is_private = false) =>
  ({ task_id: title, number: 1, title, is_private }) as TaskRow;

const event = (event_id: string, is_private = false): CalendarRow => ({
  start: null,
  end: null,
  is_notice: false,
  subject: {
    kind: "Event",
    value: { key: { event_id, is_private } } as EventSummary,
  },
});

const busy: CalendarRow = {
  start: null,
  end: null,
  is_notice: false,
  subject: {
    kind: "Busy",
    value: { name: "Robin", is_me: false, label: null },
  },
};

const empty: TodaySummary = {
  date: "2026-12-24",
  routines: [],
  offers: [],
  task_offers: [],
  follow_ups: [],
  events: [],
  due_today: [],
  still_open: [],
  unassigned: [],
  first_event_tomorrow: null,
  persons: [],
  is_private_area_open: true,
};

const titles = ({ sections }: ReturnType<typeof visibleToday>) =>
  sections.map(({ section, rows }) => [section, rows.map((row) => row.title)]);

describe("visibleToday", () => {
  it("leaves out empty sections", () => {
    const today = {
      ...empty,
      still_open: [task("shoes")],
      unassigned: [task("cake")],
    };
    const shown = visibleToday(today, nothingCompleted(), true);
    expect(titles(shown)).toEqual([
      ["still_open", ["shoes"]],
      ["unassigned", ["cake"]],
    ]);
    expect(shown.isEmpty).toBe(false);
  });

  it("is empty if only tomorrow has something", () => {
    const nothing = visibleToday(empty, nothingCompleted(), true);
    expect(nothing.isEmpty).toBe(true);
    const today = { ...empty, first_event_tomorrow: event("trip") };
    const shown = visibleToday(today, nothingCompleted(), true);
    expect(shown.isEmpty).toBe(true);
    expect(shown.tomorrow).toEqual(event("trip"));
    const withEvent = { ...empty, events: [busy] };
    expect(visibleToday(withEvent, nothingCompleted(), true).isEmpty).toBe(
      false,
    );
  });

  it("is not empty while it asks about a task", () => {
    const today = { ...empty, follow_ups: [task("shoes")] };
    expect(visibleToday(today, nothingCompleted(), true).isEmpty).toBe(false);
  });

  it("is not empty while somebody waits for an answer", () => {
    const today = { ...empty, task_offers: [task("shoes")] };
    expect(visibleToday(today, nothingCompleted(), true).isEmpty).toBe(false);
  });

  it("shows nothing private once the private area is locked", () => {
    const today = {
      ...empty,
      events: [event("exam", true), event("school"), busy],
      due_today: [task("present", true)],
      first_event_tomorrow: event("trip", true),
    };
    const completed = nothingCompleted();
    completed.still_open.push({ row: task("ring", true), index: 0 });
    const open = visibleToday(today, completed, true);
    expect(open.events).toHaveLength(3);
    expect(open.sections).toHaveLength(2);
    expect(open.tomorrow).not.toBeNull();
    const locked = visibleToday(today, completed, false);
    expect(locked.events).toEqual([event("school"), busy]);
    expect(locked.sections).toEqual([]);
    expect(locked.tomorrow).toBeNull();
  });

  it("keeps what was just completed where it was", () => {
    const today = { ...empty, due_today: [task("a"), task("c")] };
    const completed = nothingCompleted();
    completed.due_today.push({ row: task("b"), index: 1 });
    expect(titles(visibleToday(today, completed, true))).toEqual([
      ["due_today", ["a", "b", "c"]],
    ]);
  });
});

describe("millisUntilTomorrow", () => {
  it("counts until midnight, also at the end of a year", () => {
    const at = (...time: [number, number, number]) =>
      millisUntilTomorrow(new Date(2026, 11, 31, ...time));
    expect(at(23, 59, 0)).toBe(60_000);
    expect(at(0, 0, 0)).toBe(24 * 60 * 60 * 1000);
  });
});

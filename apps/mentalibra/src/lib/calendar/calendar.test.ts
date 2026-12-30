import { describe, expect, it } from "vitest";
import {
  busyReasons,
  busyText,
  dayKeyOf,
  dayToBegin,
  draftOfDay,
  draftOfRest,
  hasSingleDays,
  scopeDays,
  scopesOf,
  hoursText,
  hoursThere,
  moveEnd,
  newEvent,
  periodName,
  reasonText,
  shiftDate,
  startOf,
  turnPage,
  noticesOf,
  type BusyLabel,
  type CalendarDay,
  type CalendarRow,
  type EventInput,
  type EventScope,
  type EventSummary,
  type EventTime,
} from "./calendar";

const days = (...dates: string[]): CalendarDay[] =>
  dates.map((date) => ({ date, rows: [] }));

describe("turnPage", () => {
  it("turns to the week or month before and after", () => {
    const week = { view: "Week", date: "2026-12-30" } as const;
    expect(turnPage(week, 1)).toBe("2027-01-06");
    expect(turnPage(week, -1)).toBe("2026-12-23");
    // Not to March, although February has no 31.
    const month = { view: "Month", date: "2027-01-31" } as const;
    expect(turnPage(month, 1)).toBe("2027-02-01");
    expect(turnPage(month, -1)).toBe("2026-12-01");
  });
});

describe("periodName", () => {
  it("names the month or the days of the week", () => {
    const shown = days("2027-01-04", "2027-01-10");
    const month = { view: "Month", date: "2027-01-05", days: shown } as const;
    expect(periodName("de", month)).toBe("Januar 2027");
    const week = { ...month, view: "Week" } as const;
    expect(periodName("de", week)).toBe("04.–10.01.2027");
  });
});

describe("hoursText", () => {
  it("shows only what is on this day", () => {
    const text = (start: string | null, end: string | null) =>
      hoursText("de", { start, end });
    expect(text("15:00:00", "16:30:00")).toBe("15:00 – 16:30");
    expect(text("15:00:00", "15:00:00")).toBe("15:00");
    expect(text("22:00:00", null)).toBe("22:00 –");
    expect(text(null, "02:00:00")).toBe("– 02:00");
    expect(text(null, null)).toBe("");
  });
});

describe("hoursThere", () => {
  const time: EventTime = {
    kind: "Timed",
    start: "2027-01-05",
    start_time: "09:00:00",
    end: "2027-01-05",
    end_time: "10:00:00",
    time_zone: "America/New_York",
  };

  it("names the clock there only if it shows something else", () => {
    const there = hoursThere("de", { start: "15:00:00" }, time);
    expect(there).toBe("09:00 – 10:00 (New York)");
    expect(hoursThere("de", { start: "09:00:00" }, time)).toBeNull();
    expect(hoursThere("de", { start: null }, time)).toBeNull();
    const whole: EventTime = {
      kind: "AllDay",
      first_day: "2027-01-05",
      last_day: "2027-01-05",
    };
    expect(hoursThere("de", { start: null }, whole)).toBeNull();
  });
});

describe("dayToBegin", () => {
  it("is today if the page is about it", () => {
    const shown = {
      date: "2027-01-08",
      today: "2027-01-05",
      days: days("2027-01-05", "2027-01-08"),
    };
    expect(dayToBegin({ ...shown, view: "Week" })).toBe("2027-01-05");
    expect(dayToBegin({ ...shown, view: "Month" })).toBe("2027-01-05");
    // Only at the edge of the next month.
    const next = { ...shown, date: "2027-02-01" };
    expect(dayToBegin({ ...next, view: "Month" })).toBe("2027-02-01");
    const other = { ...shown, today: "2026-01-01" };
    expect(dayToBegin({ ...other, view: "Week" })).toBe("2027-01-08");
  });
});

describe("newEvent", () => {
  it("lasts an hour, also over midnight", () => {
    const { time } = newEvent("2026-12-31", 23, "Europe/Berlin");
    expect(time).toEqual({
      kind: "Timed",
      start: "2026-12-31",
      start_time: "23:00:00",
      end: "2027-01-01",
      end_time: "00:00:00",
      time_zone: "Europe/Berlin",
    });
  });
});

describe("moveEnd", () => {
  const at = (date: string, time: string) => ({ date, time });
  const start = at("2027-01-05", "15:00:00");
  const end = at("2027-01-05", "16:30:00");

  it("keeps how long the event lasts", () => {
    const later = at("2027-01-05", "23:00");
    expect(moveEnd(start, end, later)).toEqual(at("2027-01-06", "00:30:00"));
  });

  it("leaves the end alone while something is missing or wrong", () => {
    for (const odd of [at("", "15:00"), at("2027-01-05", "")]) {
      expect(moveEnd(start, end, odd)).toBe(end);
      expect(moveEnd(odd, end, start)).toBe(end);
    }
    expect(moveEnd(end, start, at("2028-01-01", "10:00"))).toBe(start);
    expect(moveEnd(start, end, at("9999-12-31", "23:00"))).toBe(end);
  });
});

describe("noticesOf", () => {
  const row = (title: string, is_notice: boolean) =>
    ({
      start: null,
      end: null,
      is_notice,
      subject: { kind: "Event", value: { draft: { title } } },
    }) as CalendarRow;

  it("names only what is not worth a row", () => {
    const rows = [row("Holidays", true), row("Doctor", false), row("", true)];
    expect(noticesOf("en", rows)).toEqual(["Holidays", "untitled"]);
  });
});

describe("busyText", () => {
  const doctor: BusyLabel = { kind: "Category", value: "Doctor" };
  const title: BusyLabel = { kind: "Text", value: "$& Teeth" };
  const text = (
    label: BusyLabel | null,
    name: string | null = "Robin",
    is_me = false,
  ) => busyText("en", { name, is_me, label });

  it("names the person and only the reason they tell", () => {
    expect(text(null)).toBe("Robin is busy");
    expect(text(doctor)).toBe("Robin: Doctor");
    expect(text(title)).toBe("Robin: $& Teeth");
    expect(text(null, null)).toBe("Somebody is busy");
    expect(text(doctor, "Alex", true)).toBe("You: Doctor");
    expect(text(null, "Alex", true)).toBe("You are busy");
  });

  it("shows a reason of a newer app as busy", () => {
    const unknown: BusyLabel = { kind: "Category", value: "Unknown" };
    expect(text(unknown)).toBe("Robin is busy");
  });
});

describe("reasonText", () => {
  it("says what the others see, and nothing unless it is chosen", () => {
    const texts = busyReasons.map((reason) =>
      reasonText("en", reason, "Teeth"),
    );
    expect(texts).toEqual([
      "busy",
      "Work",
      "Doctor",
      "Sport",
      "Travelling",
      "Meeting up",
      "Teeth",
    ]);
    expect(newEvent("2027-01-05", 9, "UTC").busy_reason).toEqual(
      busyReasons[0],
    );
  });
});

describe("single days of an event that repeats", () => {
  const first: EventTime = {
    kind: "Timed",
    start: "2027-03-23",
    start_time: "23:00:00",
    end: "2027-03-24",
    end_time: "01:00:00",
    time_zone: "Europe/Berlin",
  };
  const time = { ...first, start: "2027-03-30", end: "2027-03-31" };
  const draft: EventInput = {
    ...newEvent("2027-03-23", 23, "Europe/Berlin"),
    title: "Choir",
    time: first,
    rhythm: {
      rhythm: { every: 1, unit: "Weeks", weekdays: [2] },
      last_date: null,
    },
  };
  const event: EventSummary = {
    key: { event_id: "1", is_private: false },
    draft,
    time,
    is_recurring: true,
    has_unknown_days: false,
    can_edit: true,
    person_names: [],
    feed_name: null,
  };

  it("begins with everything of the series but its rhythm", () => {
    expect(draftOfDay(event)).toEqual({ ...draft, time, rhythm: null });
    expect(dayKeyOf(event)).toEqual({ event: event.key, day: "2027-03-30" });
    const wholeDay: EventTime = {
      kind: "AllDay",
      first_day: "2027-03-30",
      last_day: "2027-03-31",
    };
    expect(startOf(wholeDay)).toBe("2027-03-30");
  });

  it("offers what follows only after the first day", () => {
    expect(draftOfRest(event)).toEqual({ ...draft, time });
    expect(scopesOf(event)).toEqual(["OnlyThis", "FromHereOn", "All"]);
    const first = { ...event, time: draft.time };
    expect(scopesOf(first)).toEqual(["OnlyThis", "All"]);
  });

  it("says which days a change is about", () => {
    const ending = {
      ...event,
      draft: {
        ...draft,
        rhythm: draft.rhythm && { ...draft.rhythm, last_date: "2027-04-27" },
      },
    };
    const days = (scope: EventScope, of: EventSummary) =>
      scopeDays("de", scope, of);
    expect(days("All", ending)).toBe("23.03.2027 bis 27.04.2027");
    expect(days("All", event)).toBe("ab 23.03.2027");
    expect(days("OnlyThis", ending)).toBe("Dienstag, 30. März 2027");
    expect(days("FromHereOn", event)).toBe("ab Dienstag, 30. März 2027");
    expect(days("FromHereOn", ending)).toBe(
      "Dienstag, 30. März 2027 bis Dienstag, 27. April 2027",
    );
  });

  it("can only be changed if this app knows them", () => {
    expect(hasSingleDays(event)).toBe(true);
    expect(hasSingleDays({ ...event, is_recurring: false })).toBe(false);
    expect(hasSingleDays({ ...event, can_edit: false })).toBe(false);
    expect(hasSingleDays({ ...event, has_unknown_days: true })).toBe(false);
  });

  it("moves the dates along, also over a clock change", () => {
    const shift = (date: string) => shiftDate(date, "2027-03-23", "2027-03-30");
    expect(shift("2027-03-24")).toBe("2027-03-31");
    expect(shift("2027-03-31")).toBe("2027-04-07");
    expect(shift("")).toBe("");
  });
});

/** Calls of the calendar interactions and what the page makes of them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale, type MessageKey } from "../i18n.ts";
import type { Rhythm } from "../tasks/rhythm.ts";
import type { PersonName } from "../tasks/tasks.ts";

export const calendarViews = ["Week", "Month"] as const;

export type CalendarView = (typeof calendarViews)[number];

/** In the order the form shows them. */
export const eventVisibilities = ["Shared", "BusyOnly", "Private"] as const;

export type EventVisibility = (typeof eventVisibilities)[number];

/** Unknown was written by a newer app. */
export type BusyCategory =
  "Work" | "Doctor" | "Sport" | "Travel" | "Meeting" | "Unknown";

/** What the others may know of why I am busy. */
export type BusyReason =
  | { kind: "BusyOnly" }
  | { kind: "Category"; value: BusyCategory }
  | { kind: "Title" };

/** In the order the form shows them. */
export const busyReasons: BusyReason[] = [
  { kind: "BusyOnly" },
  { kind: "Category", value: "Work" },
  { kind: "Category", value: "Doctor" },
  { kind: "Category", value: "Sport" },
  { kind: "Category", value: "Travel" },
  { kind: "Category", value: "Meeting" },
  { kind: "Title" },
];

/** Why somebody is busy, as the others see it. */
export type BusyLabel =
  { kind: "Category"; value: BusyCategory } | { kind: "Text"; value: string };

/** Dates are like 2027-01-05, times like 15:00:00. */
export type EventTime =
  | { kind: "AllDay"; first_day: string; last_day: string }
  | {
      kind: "Timed";
      start: string;
      start_time: string;
      end: string;
      end_time: string;
      time_zone: string;
    };

export type EventInput = {
  title: string;
  place: string | null;
  time: EventTime;
  rhythm: { rhythm: Rhythm; last_date: string | null } | null;
  person_ids: string[];
  visibility: EventVisibility;
  /** Counts only if the others see that I am busy. */
  busy_reason: BusyReason;
};

export type EventKey = { event_id: string; is_private: boolean };

/** One day of an event that repeats, on the clock of its time zone. */
export type EventDayKey = { event: EventKey; day: string };

/** Where an event that repeats was ended, to undo that. */
export type SeriesRemoval = { key: EventDayKey; removed_at: number };

/** In the order the page shows them. */
export const eventScopes = ["OnlyThis", "FromHereOn", "All"] as const;

/** What of an event that repeats a change is about. */
export type EventScope = (typeof eventScopes)[number];

export type EventSummary = {
  key: EventKey;
  /** What the form begins with. Its time is the first one. */
  draft: EventInput;
  /** This time, where the event takes place. */
  time: EventTime;
  is_recurring: boolean;
  has_unknown_days: boolean;
  can_edit: boolean;
  person_names: string[];
  /** The subscribed calendar it comes from. */
  feed_name: string | null;
};

export type CalendarRow = {
  /** On the clock of this device, if it starts on this day. */
  start: string | null;
  end: string | null;
  /** Good to know, but nothing to do, like holidays. */
  is_notice: boolean;
  subject:
    | { kind: "Event"; value: EventSummary }
    | { kind: "Busy"; value: BusySummary };
};

export type BusySummary = {
  /** Missing if the person does not belong to the household any more. */
  name: string | null;
  is_me: boolean;
  /** Missing if nobody says why. */
  label: BusyLabel | null;
};

export type CalendarDay = { date: string; rows: CalendarRow[] };

export type CalendarSummary = {
  view: CalendarView;
  date: string;
  today: string;
  /** Whole weeks from Monday on. */
  days: CalendarDay[];
  persons: PersonName[];
  is_private_area_open: boolean;
  time_zone: string;
};

export type EventProblem =
  | "TitleMissing"
  | "TitleTooLong"
  | "PlaceTooLong"
  | "EndBeforeStart"
  | "NoWeekday"
  | "EveryOutOfRange"
  | "LastDateBeforeStart"
  | "SeriesGoesOn"
  | "TooLongToRepeat"
  | "DateOutOfRange";

export type CreateEventOutcome =
  | { kind: "Saved" }
  /** Saved, but the others do not see yet that I am busy. */
  | { kind: "BlockMissing" }
  | { kind: "Invalid"; value: EventProblem }
  | { kind: "PrivateAreaLocked" };

export type EditEventOutcome =
  Exclude<CreateEventOutcome, { kind: "BlockMissing" }> | { kind: "Missing" };

export type DeleteRestOutcome =
  | { kind: "Deleted"; value: SeriesRemoval }
  | { kind: "Missing" }
  | { kind: "PrivateAreaLocked" };

/** Missing: gone, private and locked by now, or no longer as shown. */
export type ChangeEventOutcome = "Saved" | "Missing";

export const visibilityLabels: Record<
  EventVisibility,
  [name: MessageKey, hint: MessageKey]
> = {
  Shared: ["eventShared", "eventSharedHint"],
  BusyOnly: ["eventBusyOnly", "eventBusyOnlyHint"],
  Private: ["eventPrivate", "eventPrivateHint"],
};

const categoryNames: Record<BusyCategory, MessageKey> = {
  Work: "busyWork",
  Doctor: "busyDoctor",
  Sport: "busySport",
  Travel: "busyTravel",
  Meeting: "busyMeeting",
  Unknown: "busyShort",
};

/** Like "busy", "Doctor" or the title. */
export function labelText(locale: Locale, label: BusyLabel | null): string {
  if (label?.kind === "Text") return label.value;
  return t(locale, label ? categoryNames[label.value] : "busyShort");
}

/** What the others see of an event with this reason. */
export function reasonText(
  locale: Locale,
  reason: BusyReason,
  title: string,
): string {
  if (reason.kind === "BusyOnly") return labelText(locale, null);
  return labelText(
    locale,
    reason.kind === "Title" ? { kind: "Text", value: title } : reason,
  );
}

/** Like "Robin is busy" or "Robin: Doctor". */
export function busyText(
  locale: Locale,
  { name, is_me, label }: BusySummary,
): string {
  const person = name ?? t(locale, "somebody");
  if (label && !(label.kind === "Category" && label.value === "Unknown")) {
    return `${is_me ? t(locale, "you") : person}: ${labelText(locale, label)}`;
  }
  return is_me
    ? t(locale, "busyMe")
    : t(locale, "busyPerson").replace("{name}", () => person);
}

/** Without a date it is today. */
export const showCalendar = (view: CalendarView, date: string | null) =>
  invoke<CalendarSummary>("show_calendar", { period: { view, date } });

export const showDeletedEvents = () =>
  invoke<EventSummary[]>("show_deleted_events");

/** Rejects if the event could not be saved. */
export const createEvent = (input: EventInput) =>
  invoke<CreateEventOutcome>("create_event", { input });

/** Rejects if the change could not be saved. */
export const editEvent = (
  key: EventKey,
  before: EventInput,
  after: EventInput,
) => invoke<EditEventOutcome>("edit_event", { input: { key, before, after } });

/** Rejects if the change could not be saved. */
export const editEventDay = (
  key: EventDayKey,
  before: EventInput,
  after: EventInput,
) =>
  invoke<EditEventOutcome>("edit_event_day", { input: { key, before, after } });

/** Rejects if the change could not be saved. */
export const deleteEventDay = (key: EventDayKey) =>
  invoke<EditEventOutcome>("delete_event_day", { key });

/** Rejects if the change could not be saved. */
export const restoreEventDay = (key: EventDayKey) =>
  invoke<EditEventOutcome>("restore_event_day", { key });

/** Rejects if the change could not be saved. */
export const editEventRest = (
  key: EventDayKey,
  before: EventInput,
  after: EventInput,
) =>
  invoke<EditEventOutcome>("edit_event_rest", {
    input: { key, before, after },
  });

/** Rejects if the change could not be saved. */
export const deleteEventRest = (key: EventDayKey) =>
  invoke<DeleteRestOutcome>("delete_event_rest", { key });

/** Rejects if the change could not be saved. */
export const restoreEventRest = (removal: SeriesRemoval) =>
  invoke<EditEventOutcome>("restore_event_rest", { removal });

/** Rejects if the change could not be saved. */
export const deleteEvent = (key: EventKey) =>
  invoke<ChangeEventOutcome>("delete_event", { key });

/** Rejects if the change could not be saved. */
export const restoreEvent = (key: EventKey) =>
  invoke<ChangeEventOutcome>("restore_event", { key });

/** The day an event begins on. */
export const startOf = (time: EventTime) =>
  time.kind === "Timed" ? time.start : time.first_day;

export const dayKeyOf = ({ key, time }: EventSummary): EventDayKey => ({
  event: key,
  day: startOf(time),
});

/** Whether a single day of it can be changed. */
export const hasSingleDays = (event: EventSummary) =>
  event.is_recurring && event.can_edit && !event.has_unknown_days;

/** What the form begins with to change only this day. */
export const draftOfDay = ({ draft, time }: EventSummary): EventInput => ({
  ...draft,
  time,
  rhythm: null,
});

/** What the form begins with to change this day and all that follow. */
export const draftOfRest = ({ draft, time }: EventSummary): EventInput => ({
  ...draft,
  time,
});

/** What a change can be about. From the first day on, that would be all. */
export const scopesOf = (event: EventSummary): EventScope[] =>
  eventScopes.filter(
    (scope) =>
      scope !== "FromHereOn" || startOf(event.draft.time) < startOf(event.time),
  );

/** Which days that is, like "from January 12, 2027 until March 30, 2027". */
export function scopeDays(
  locale: Locale,
  scope: EventScope,
  { draft, time }: EventSummary,
): string {
  const dayName = (day: string) =>
    formatDay(locale, day, { dateStyle: scope === "All" ? "medium" : "full" });
  if (scope === "OnlyThis") return dayName(startOf(time));
  const first = startOf(scope === "All" ? draft.time : time);
  const last = draft.rhythm?.last_date;
  return t(locale, last ? "scopeFromUntil" : "scopeFrom")
    .replace("{day}", () => dayName(first))
    .replace("{last}", () => dayName(last ?? ""));
}

/** The same day so much later as `to` is after `from`. */
export function shiftDate(date: string, from: string, to: string): string {
  const days = (toUtc(to).getTime() - toUtc(from).getTime()) / DAY_MILLIS;
  return date && Number.isFinite(days) ? addDays(date, days) : date;
}

const DAY_MILLIS = 24 * 60 * 60 * 1000;

/** As if it were UTC, so that no clock change gets in between. */
const toUtc = (date: string, time = "00:00") => new Date(`${date}T${time}Z`);

const addDays = (date: string, days: number) => {
  const moved = toUtc(date);
  moved.setUTCDate(moved.getUTCDate() + days);
  return moved.toISOString().slice(0, 10);
};

/** The same place in the period before or after this one. */
export function turnPage(
  { view, date }: Pick<CalendarSummary, "view" | "date">,
  pages: -1 | 1,
): string {
  if (view === "Week") return addDays(date, 7 * pages);
  const first = toUtc(`${date.slice(0, 7)}-01`);
  first.setUTCMonth(first.getUTCMonth() + pages);
  return first.toISOString().slice(0, 10);
}

/** Like "January 2027" or "Jan 4 – 10, 2027". */
export function periodName(
  locale: Locale,
  { view, date, days }: Pick<CalendarSummary, "view" | "date" | "days">,
): string {
  const [first, last] = [days.at(0), days.at(-1)];
  if (view === "Month" || !first || !last) {
    const month = { month: "long", year: "numeric" } as const;
    return formatDay(locale, date, month);
  }
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeZone: "UTC",
  }).formatRange(toUtc(first.date), toUtc(last.date));
}

export const formatDay = (
  locale: Locale,
  date: string,
  format: Intl.DateTimeFormatOptions,
) =>
  new Intl.DateTimeFormat(locale, { ...format, timeZone: "UTC" }).format(
    toUtc(date),
  );

const formatTime = (locale: Locale, time: string) =>
  new Intl.DateTimeFormat(locale, {
    timeStyle: "short",
    timeZone: "UTC",
  }).format(toUtc("2000-01-01", time));

/** Like "15:00 – 16:00". Only what is on this day. Empty for whole days. */
export function hoursText(
  locale: Locale,
  { start, end }: Pick<CalendarRow, "start" | "end">,
): string {
  const [from, until] = [start, end].map((time) =>
    time === null ? "" : formatTime(locale, time),
  );
  return from === until ? (from ?? "") : `${from} – ${until}`.trim();
}

/**
 * The hours where the event takes place, if the clock shows others there than
 * here. Like "09:00 – 10:00 (New York)".
 */
export function hoursThere(
  locale: Locale,
  { start }: Pick<CalendarRow, "start">,
  time: EventTime,
): string | null {
  if (time.kind !== "Timed" || !start || start === time.start_time) return null;
  const hours = { start: time.start_time, end: time.end_time };
  return `${hoursText(locale, hours)} (${placeOf(time.time_zone)})`;
}

/** What to call it. Other calendars have events without a title. */
export const titleOf = (locale: Locale, { draft }: EventSummary) =>
  draft.title || t(locale, "untitledEvent");

/** The names of holidays and the like, which are not worth a row. */
export const noticesOf = (locale: Locale, rows: CalendarRow[]): string[] =>
  rows.flatMap(({ is_notice, subject }) =>
    is_notice && subject.kind === "Event"
      ? [titleOf(locale, subject.value)]
      : [],
  );

/** When it is on this day, here and, if that differs, where it takes place. */
export function hoursOf(
  locale: Locale,
  row: Pick<CalendarRow, "start" | "end">,
  time: EventTime,
): string[] {
  const here = hoursText(locale, row) || t(locale, "wholeDay");
  const there = hoursThere(locale, row, time);
  return there ? [here, there] : [here];
}

/** Like "New York" for "America/New_York". */
export const placeOf = (timeZone: string) =>
  timeZone.slice(timeZone.lastIndexOf("/") + 1).replaceAll("_", " ");

/** The day a new event begins with: today, if the page shows it. */
export const dayToBegin = ({
  view,
  date,
  today,
  days,
}: Pick<CalendarSummary, "view" | "date" | "today" | "days">) => {
  const isShown = days.some((day) => day.date === today);
  const isThisMonth = date.slice(0, 7) === today.slice(0, 7);
  return isShown && (view === "Week" || isThisMonth) ? today : date;
};

/** What the form of a new event begins with: an hour, on a full one. */
export const newEvent = (
  date: string,
  startHour: number,
  timeZone: string,
): EventInput => {
  const start_time = `${String(startHour).padStart(2, "0")}:00:00`;
  const begin = { date, time: start_time };
  const end = moveEnd(begin, { date, time: "00:00:00" }, begin, 60);
  return {
    title: "",
    place: null,
    time: {
      kind: "Timed",
      start: date,
      start_time,
      end: end.date,
      end_time: end.time,
      time_zone: timeZone,
    },
    rhythm: null,
    person_ids: [],
    visibility: "Shared",
    busy_reason: { kind: "BusyOnly" },
  };
};

export type Moment = { date: string; time: string };

const MINUTE_MILLIS = 60 * 1000;

const isComplete = ({ date, time }: Moment) =>
  !Number.isNaN(toUtc(date, time).getTime());

/**
 * Whoever moves the start wants the event to last as long as before. While a
 * field is empty or the end is before the start, the end stays.
 */
export function moveEnd(
  before: Moment,
  end: Moment,
  start: Moment,
  minutes?: number,
): Moment {
  if (![before, end, start].every(isComplete)) return end;
  const at = ({ date, time }: Moment) => toUtc(date, time).getTime();
  const lasts =
    minutes === undefined ? at(end) - at(before) : minutes * MINUTE_MILLIS;
  const moved = new Date(at(start) + lasts);
  // Years with five digits have another form.
  if (lasts < 0 || moved.getUTCFullYear() > 9999) return end;
  const [date = "", time = ""] = moved.toISOString().split("T");
  return { date, time: time.slice(0, 8) };
}

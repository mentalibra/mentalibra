import { describe, expect, it } from "vitest";
import {
  dueText,
  fieldTime,
  groupRows,
  suggestAssignee,
  typedTime,
  usualScope,
  visibleRows,
  withCompleted,
  type TaskGroup,
  type TaskRow,
} from "./tasks";

const row = (title: string, group: TaskGroup, is_private = false): TaskRow => ({
  task_id: title,
  number: 1,
  title,
  is_private,
  group,
  date: null,
  time: null,
  assignee: null,
  is_substituted: false,
  is_recurring: false,
  draft: {
    title,
    visibility: is_private ? "Private" : "Shared",
    assignee: null,
    responsibility_id: null,
    person_ids: [],
    due: null,
  },
  assignee_name: null,
  person_names: [],
  has_unreadable_due: false,
  completion: null,
  list: null,
});

describe("suggestAssignee", () => {
  const person = (person_id: string, is_member = true) => ({
    person_id,
    name: person_id,
    is_member,
    is_me: person_id === "me",
  });
  const two = [person("me"), person("robin"), person("child", false)];

  it("takes on what somebody else or nobody does", () => {
    expect(suggestAssignee({ assignee: "robin" }, two)).toBe("me");
    expect(suggestAssignee({ assignee: null }, two)).toBe("me");
  });

  it("hands an own task to the only other member", () => {
    expect(suggestAssignee({ assignee: "me" }, two)).toBe("robin");
    const three = [...two, person("kim")];
    expect(suggestAssignee({ assignee: "me" }, three)).toBe("me");
  });
});

describe("usualScope", () => {
  const scopeOf = (is_recurring: boolean, responsibility_id: string | null) =>
    usualScope({
      is_recurring,
      draft: { ...row("shoes", "Today").draft, responsibility_id },
    });

  it("is for good only if nothing else decides who comes next", () => {
    expect(scopeOf(false, null)).toBe("FromNowOn");
    expect(scopeOf(true, null)).toBe("OnlyThisTime");
    expect(scopeOf(false, "a")).toBe("OnlyThisTime");
  });
});

describe("groupRows", () => {
  const rows = [
    row("shoes", "Today"),
    row("present", "Today", true),
    row("cellar", "WithoutDate"),
    row("letter", "StillOpen", true),
  ];
  const titles = (privateOpen: boolean) =>
    groupRows(visibleRows(rows, privateOpen)).map(({ group, rows }) => [
      group,
      rows.map((row) => row.title),
    ]);

  it("shows only groups with rows, in order", () => {
    expect(titles(true)).toEqual([
      ["StillOpen", ["letter"]],
      ["Today", ["shoes", "present"]],
      ["WithoutDate", ["cellar"]],
    ]);
  });

  it("hides private rows as soon as the private area is locked", () => {
    expect(titles(false)).toEqual([
      ["Today", ["shoes"]],
      ["WithoutDate", ["cellar"]],
    ]);
  });
});

describe("withCompleted", () => {
  const [a, b, c] = ["a", "b", "c"].map((title) => row(title, "Today"));

  it("keeps completed rows where they were", () => {
    const completed = [
      { row: c, index: 2 },
      { row: a, index: 0 },
    ];
    expect(withCompleted([b], completed)).toEqual([a, b, c]);
  });

  it("shows the next occurrence beside the completed one", () => {
    const next = { ...a, number: 2 };
    expect(withCompleted([next], [{ row: a, index: 0 }])).toEqual([a, next]);
  });

  it("shows a row once if it was reopened meanwhile", () => {
    expect(withCompleted([a, b], [{ row: a, index: 0 }])).toEqual([a, b]);
  });
});

describe("dueText", () => {
  const now = new Date(2026, 11, 1);

  it("writes day and time in the language", () => {
    const due = { date: "2026-12-24", time: "17:30:00" };
    expect(dueText("de", due, now)).toBe("Do., 24. Dez., 17:30");
    expect(dueText("en", due, now)).toMatch(/^Thu, Dec 24, 05:30\sPM$/);
    expect(dueText("de", { ...due, time: null }, now)).toBe("Do., 24. Dez.");
  });

  it("names the year if it is another one", () => {
    const due = { date: "2027-01-04", time: null };
    expect(dueText("de", due, now)).toBe("Mo., 4. Jan. 2027");
  });

  it("has nothing to say without a date", () => {
    expect(dueText("de", { date: null, time: null }, now)).toBeNull();
  });
});

describe("typedTime", () => {
  it("keeps the seconds of a time nobody touched", () => {
    expect(fieldTime("08:15:30")).toBe("08:15");
    expect(typedTime("08:15", "08:15:30")).toBe("08:15:30");
    expect(typedTime("08:16", "08:15:30")).toBe("08:16");
  });

  it("is null without a time", () => {
    expect(fieldTime(null)).toBe("");
    expect(typedTime("", "08:15:30")).toBeNull();
    expect(typedTime("", undefined)).toBeNull();
  });
});

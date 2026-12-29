import { describe, expect, it } from "vitest";
import {
  dueText,
  fieldTime,
  findAsked,
  findTakingOn,
  groupRows,
  taskOfferText,
  typedTime,
  visibleRows,
  withCompleted,
  type AssignmentChoice,
  type TaskGroup,
  type TaskOffer,
  type TaskRow,
  answerText,
  isQuestion,
} from "./tasks";
import type { Question } from "./nextSteps.ts";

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
  follows_task: false,
  draft: {
    title,
    visibility: is_private ? "Private" : "Shared",
    assignee: null,
    responsibility_id: null,
    notes: "",
    person_ids: [],
    due: null,
    question: null,
    next_steps: [],
  },
  assignee_name: null,
  person_names: [],
  has_unreadable_due: false,
  has_unreadable_question: false,
  latest_size: null,
  dispute: null,
  completion: null,
  list: null,
  offer: null,
  choices: [],
});

const person = (person_id: string, is_member = true) => ({
  person_id,
  name: person_id,
  is_member,
  is_me: person_id === "me",
});

const persons = [person("me"), person("robin"), person("child", false)];

describe("findTakingOn", () => {
  const choice = (
    scope: AssignmentChoice["scope"],
    assignee: string | null,
    asked_name: string | null = null,
  ) => ({ scope, assignee, assignee_name: null, asked_name });

  it("takes on the first time that needs no answer", () => {
    const once = choice("OnlyThisTime", "me");
    const choices = [
      choice("OnlyThisTime", "robin", "Robin"),
      once,
      choice("FromNowOn", "me"),
    ];
    expect(findTakingOn({ choices }, persons)).toEqual(once);
  });

  it("does not ask anybody by the way", () => {
    const choices = [
      choice("FromNowOn", "me", "Robin"),
      choice("FromNowOn", null),
    ];
    expect(findTakingOn({ choices }, persons)).toBeUndefined();
  });
});

describe("findAsked", () => {
  const ask = (before: string | null, after: string | null) =>
    findAsked(persons, before, after)?.person_id;

  it("is always the other side", () => {
    expect(ask("me", "robin")).toBe("robin");
    expect(ask(null, "robin")).toBe("robin");
    expect(ask("robin", "me")).toBe("robin");
  });

  it("is nobody if it concerns nobody else", () => {
    expect(ask("robin", "robin")).toBeUndefined();
    expect(ask(null, "me")).toBeUndefined();
    expect(ask("me", null)).toBeUndefined();
    expect(ask("child", "me")).toBeUndefined();
  });
});

describe("taskOfferText", () => {
  const offer: TaskOffer = {
    offer_id: "a",
    kind: "OfferedToMe",
    scope: "OnlyThisTime",
    other_name: "Robin",
    note: "",
    is_urgent: false,
    refusal: null,
    is_unanswered: false,
  };
  const text = (changes: Partial<TaskOffer>, is_recurring = false) =>
    taskOfferText("en", { is_recurring }, { ...offer, ...changes });

  it("says who wants what", () => {
    expect(text({})).toBe("Robin asks whether you would do this.");
    expect(text({ kind: "AskedOfMe" })).toBe(
      "Robin would like to do this for you.",
    );
    expect(text({ kind: "WaitingForOther" })).toMatch(/^You have asked Robin/);
    expect(text({ kind: "WaitingForOther", refusal: "" })).toBe(
      "Robin would rather not right now.",
    );
    expect(text({ other_name: null })).toMatch(/^Somebody asks/);
  });

  it("says that an answer is missing", () => {
    const waiting = { kind: "WaitingForOther", is_unanswered: true } as const;
    expect(text(waiting)).toContain("No answer yet");
    expect(text({ ...waiting, refusal: "" })).toMatch(/rather not/);
  });

  it("says for how long if there is another time", () => {
    expect(text({}, true)).toMatch(/\(Only this time\)$/);
    expect(text({ scope: "FromNowOn" }, true)).toMatch(/\(From now on\)$/);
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

describe("questions", () => {
  it("cannot be ticked off, whatever tells that they are one", () => {
    const question: Question = {
      kind: "YesNo",
      value: { on_yes: [], on_no: [] },
    };
    const task = row("Sold?", "Today");
    expect(isQuestion(task)).toBe(false);
    for (const asking of [
      { ...task, draft: { ...task.draft, question } },
      { ...task, has_unreadable_question: true },
      { ...task, dispute: { number: 1, answers: [] } },
    ]) {
      expect(isQuestion(asking)).toBe(true);
    }
  });

  it("say what was answered", () => {
    expect(answerText("en", { kind: "Yes" })).toBe("Yes");
    expect(answerText("de", { kind: "SizeFits" })).toBe("Passt noch");
    expect(answerText("de", { kind: "NewSize", value: "32" })).toBe("32");
  });
});

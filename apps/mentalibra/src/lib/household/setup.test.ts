import { describe, expect, it } from "vitest";
import {
  pageAfterCreate,
  pageAfterStart,
  pageAfterUnlock,
  type StoreProblem,
} from "./setup";

const household = {
  household_name: "Sample household",
  member_names: ["Alex"],
};
const problem: StoreProblem = { kind: "KeyringDamaged" };

describe("pageAfterStart", () => {
  it("asks for the PIN, offers the setup or reports the problem", () => {
    expect(pageAfterStart({ kind: "Locked" })).toEqual({ name: "unlock" });
    expect(pageAfterStart({ kind: "NoHousehold" })).toEqual({ name: "setup" });
    expect(pageAfterStart({ kind: "Unreadable", value: problem })).toEqual({
      name: "storageProblem",
      problem,
    });
  });
});

describe("pageAfterUnlock", () => {
  it("stays after a wrong PIN and while waiting", () => {
    expect(pageAfterUnlock({ kind: "WrongPin" })).toBeNull();
    expect(pageAfterUnlock({ kind: "Wait", value: 30 })).toBeNull();
  });
});

describe("pageAfterCreate", () => {
  it("goes on with the recovery sheet", () => {
    expect(pageAfterCreate({ kind: "Created", value: household })).toEqual({
      name: "recoverySheet",
      household,
    });
  });

  it("stays on invalid input", () => {
    expect(
      pageAfterCreate({ kind: "Invalid", value: ["PinTooShort"] }),
    ).toBeNull();
  });
});

describe("pageAfterUnlock", () => {
  it("opens the household and knows whether the recovery sheet is missing", () => {
    expect(pageAfterUnlock({ kind: "Ready", value: household })).toEqual({
      name: "today",
      household,
    });
    expect(pageAfterUnlock({ kind: "SheetMissing", value: household })).toEqual(
      {
        name: "recoverySheet",
        household,
      },
    );
  });

  it("stays on a wrong PIN and reports unreadable data", () => {
    expect(pageAfterUnlock({ kind: "WrongPin" })).toBeNull();
    expect(pageAfterUnlock({ kind: "Unreadable", value: problem })).toEqual({
      name: "storageProblem",
      problem,
    });
  });
});

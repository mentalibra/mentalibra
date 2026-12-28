import { describe, expect, it } from "vitest";
import {
  findAnswer,
  groupDigits,
  isNumberComplete,
  offerText,
  problemAfterJoin,
  qrPath,
} from "./pairing";

describe("problemAfterJoin", () => {
  it("tells a wrong code from a device that cannot be reached", () => {
    const offered = { kind: "Offered", value: "NewPerson" } as const;
    expect(problemAfterJoin(offered)).toBeNull();
    const number = {
      kind: "Number",
      value: { digits: "012345", approval_id: "a" },
    } as const;
    expect(problemAfterJoin(number)).toBeNull();
    expect(problemAfterJoin({ kind: "InvalidCode" })).toBe("invalidCode");
    expect(problemAfterJoin({ kind: "NotReachable" })).toBe(
      "inviterNotReachable",
    );
  });

  it("says why a request was not held", () => {
    expect(problemAfterJoin({ kind: "TurnedAway" })).toBe("otherDeviceFaster");
    expect(problemAfterJoin({ kind: "Untrusted" })).toBe("inviterUntrusted");
  });
});

describe("findAnswer", () => {
  it("leaves out answers to other attempts", () => {
    const household = { household_name: "Birkenweg", member_names: ["Alex"] };
    const approved = {
      kind: "Approved",
      value: { household, approval_id: "b" },
    } as const;
    const rejected = { kind: "Rejected", value: "a" } as const;
    const late = { kind: "NotReachable", value: "c" } as const;
    const answers = [rejected, approved, late];
    expect(findAnswer(answers, "a")).toBe(rejected);
    expect(findAnswer(answers, "b")).toBe(approved);
    expect(findAnswer(answers, "c")).toBe(late);
    expect(findAnswer(answers, "d")).toBeUndefined();
  });
});

describe("groupDigits", () => {
  it("keeps leading zeros", () => {
    expect(groupDigits("012045")).toBe("012 045");
  });
});

describe("isNumberComplete", () => {
  it("counts digits only", () => {
    for (const typed of ["012345", "012 345", " 012-345 "]) {
      expect(isNumberComplete(typed)).toBe(true);
    }
    for (const typed of ["", "01234", "0123456", "01234a"]) {
      expect(isNumberComplete(typed)).toBe(false);
    }
  });
});

describe("offerText", () => {
  it("says who this device joins as", () => {
    expect(offerText("OwnDevice")).toBe("offerOwnDevice");
    expect(offerText("NewPerson")).toBe("offerNewPerson");
  });
});

describe("qrPath", () => {
  it("draws the dark modules row by row", () => {
    const image = { size: 2, modules: [false, true, true, false] };
    expect(qrPath(image)).toBe("M1 0h1v1h-1zM0 1h1v1h-1z");
  });
});

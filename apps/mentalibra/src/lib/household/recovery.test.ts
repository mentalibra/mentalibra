import { describe, expect, it } from "vitest";
import {
  canPrint,
  inGroups,
  problemAfterLine,
  problemAfterRestore,
  shortSheetId,
} from "./recovery";

describe("problemAfterLine", () => {
  it("says why a line was not accepted", () => {
    expect(problemAfterLine({ kind: "Verified" })).toBeNull();
    expect(problemAfterLine({ kind: "Typo", value: 2 })).toBe("lineTypo");
    expect(problemAfterLine({ kind: "Mismatch" })).toBe("lineMismatch");
    expect(problemAfterLine({ kind: "Unavailable" })).toBe("sheetNotAllowed");
  });
});

describe("inGroups", () => {
  it("splits a line into groups of four", () => {
    expect(inGroups("1234567890123456")).toBe("1234 5678 9012 3456");
    expect(inGroups("12345")).toBe("1234 5");
    expect(inGroups("")).toBe("");
  });
});

describe("shortSheetId", () => {
  it("shows the beginning", () => {
    expect(shortSheetId("0a1b2c3d4e5f60718293a4b5c6d7e8f9")).toBe("0A1B2C3D");
  });
});

describe("canPrint", () => {
  it("is false on Android only", () => {
    expect(
      canPrint("Mozilla/5.0 (Linux; Android 15; Test phone) Chrome/140"),
    ).toBe(false);
    expect(canPrint("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/140")).toBe(
      true,
    );
  });
});

describe("problemAfterRestore", () => {
  it("waits quietly and names typos and an unreachable start", () => {
    expect(problemAfterRestore({ kind: "Waiting", value: "a" })).toBeNull();
    expect(problemAfterRestore({ kind: "Typos", value: [2, 4] })).toBe(
      "linesTypo",
    );
    expect(problemAfterRestore({ kind: "NotReachable" })).toBe(
      "restoreNotReachable",
    );
  });
});

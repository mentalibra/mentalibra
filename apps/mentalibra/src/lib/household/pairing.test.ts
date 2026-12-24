import { describe, expect, it } from "vitest";
import { offerText, problemAfterJoin, qrPath } from "./pairing";

describe("problemAfterJoin", () => {
  it("tells a wrong code from a device that cannot be reached", () => {
    const offered = { kind: "Offered", value: "NewPerson" } as const;
    expect(problemAfterJoin(offered)).toBeNull();
    expect(problemAfterJoin({ kind: "RequestSent" })).toBeNull();
    expect(problemAfterJoin({ kind: "InvalidCode" })).toBe("invalidCode");
    expect(problemAfterJoin({ kind: "NotReachable" })).toBe(
      "inviterNotReachable",
    );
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

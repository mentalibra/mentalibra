import { describe, expect, it } from "vitest";
import { pageAfterSync, syncNoticeText } from "./sync.ts";

describe("pageAfterSync", () => {
  const before = { household_name: "Sample", member_names: ["Alex"] };
  const after = { household_name: "Sample", member_names: ["Alex", "Robin"] };

  it("shows the new household on the open page", () => {
    expect(
      pageAfterSync({ name: "pairing", household: before }, after),
    ).toEqual({ name: "pairing", household: after });
  });

  it("leaves a locked app locked", () => {
    expect(pageAfterSync({ name: "unlock" }, after)).toEqual({
      name: "unlock",
    });
  });
});

describe("syncNoticeText", () => {
  it("names the device", () => {
    const text = syncNoticeText("en", {
      kind: "InvalidChanges",
      device_name: "$& phone",
    });
    expect(text).toContain("“$& phone”");
  });

  it("has a text for a device that is not known", () => {
    const text = syncNoticeText("de", {
      kind: "UnusableKey",
      device_name: null,
    });
    expect(text).toContain("„unbekanntes Gerät“");
  });

  it("asks for an update without naming a device", () => {
    const text = syncNoticeText("de", {
      kind: "AppUpdateNeeded",
      device_name: null,
    });
    expect(text).toContain("aktualisiere Mentalibra");
  });
});

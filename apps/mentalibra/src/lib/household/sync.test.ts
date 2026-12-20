import { describe, expect, it } from "vitest";
import { pageAfterSync } from "./sync.ts";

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

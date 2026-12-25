import { describe, expect, it } from "vitest";
import { deviceCountText } from "./members";

describe("deviceCountText", () => {
  it("counts one device apart from none and many", () => {
    expect(deviceCountText("en", 0)).toBe("0 devices");
    expect(deviceCountText("en", 1)).toBe("1 device");
    expect(deviceCountText("de", 2)).toBe("2 Geräte");
  });
});

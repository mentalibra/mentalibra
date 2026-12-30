import { describe, expect, it } from "vitest";
import { deviceCountText, splitMembers } from "./members";

describe("deviceCountText", () => {
  it("counts one device apart from none and many", () => {
    expect(deviceCountText("en", 0)).toBe("0 devices");
    expect(deviceCountText("en", 1)).toBe("1 device");
    expect(deviceCountText("de", 2)).toBe("2 Geräte");
  });
});

describe("splitMembers", () => {
  it("tells apart who has a device and who lost them all", () => {
    const [alex, robin, mia] = [1, 0, 2].map((device_count, index) => ({
      member_id: String(index),
      name: "Sample",
      is_me: index === 0,
      device_count,
    }));
    expect(splitMembers([alex, robin, mia])).toEqual({
      present: [alex, mia],
      absent: [robin],
    });
  });
});

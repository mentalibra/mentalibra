import { describe, expect, it } from "vitest";
import {
  describeDevice,
  givenAnswers,
  isAnswered,
  type DisputedRemoval,
} from "./disputes.ts";
import type { DeviceSummary } from "./pairing.ts";

const device = (id: string): DeviceSummary => ({
  device_id: id,
  device_name: `Device ${id}`,
  member_id: "1",
  member_name: "Alex",
  is_this_device: false,
  added_by: null,
  added_at: { unix_millis: Date.UTC(2026, 11, 24, 12) },
  joined_with_sheet_at: null,
});

const removal = (
  entry_id: string,
  counts: boolean | null,
): DisputedRemoval => ({
  entry_id,
  removed_by: device("a"),
  removed_devices: [device("b")],
  counts,
});

describe("answers", () => {
  it("chooses nothing for the person", () => {
    const removals = [removal("1", null), removal("2", false)];
    expect(givenAnswers(removals)).toEqual({ 1: null, 2: false });
  });

  it("asks about every removal", () => {
    const removals = [removal("1", null), removal("2", null)];
    expect(isAnswered(removals, {})).toBe(false);
    expect(isAnswered(removals, { 1: true, 2: null })).toBe(false);
    expect(isAnswered(removals, { 1: true, 2: false })).toBe(true);
  });
});

describe("describeDevice", () => {
  it("tells devices of the same name apart", () => {
    expect(describeDevice("de", device("a"))).toBe(
      "Device a (Alex, seit 24.12.2026)",
    );
  });

  it("marks this device and an unknown person", () => {
    const own = { ...device("a"), member_name: "", is_this_device: true };
    expect(describeDevice("de", own)).toBe(
      "Device a (unbekannte Person, seit 24.12.2026, dieses Gerät)",
    );
  });
});

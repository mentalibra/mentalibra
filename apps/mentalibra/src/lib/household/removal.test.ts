import { describe, expect, it } from "vitest";
import type { DeviceSummary } from "./pairing.ts";
import { devicesOfPerson, findCompanions } from "./removal.ts";

const device = (
  id: string,
  member: string,
  addedBy: string | null,
  addedAt = 0,
): DeviceSummary => ({
  device_id: id,
  device_name: id,
  member_id: member,
  member_name: member,
  is_this_device: id === "this",
  added_by: addedBy,
  added_at: { unix_millis: addedAt },
  joined_with_sheet_at: null,
});

const names = (devices: DeviceSummary[]) => devices.map((d) => d.device_id);

describe("findCompanions", () => {
  const phone = device("phone", "Robin", null);

  it("finds nothing for a device that let nobody in", () => {
    const other = device("other", "Robin", "this");
    expect(findCompanions([phone, other], phone)).toEqual({
      own: [],
      others: [],
    });
  });

  it("follows the devices over several steps", () => {
    const devices = [
      device("tablet", "Robin", "laptop"),
      device("laptop", "Robin", "phone"),
      phone,
    ];
    expect(names(findCompanions(devices, phone).own)).toEqual([
      "laptop",
      "tablet",
    ]);
  });

  it("lists devices of others separately, the newest first", () => {
    const devices = [
      phone,
      device("sam", "Sam", "phone", 1),
      device("kim", "Kim", "phone", 3),
      device("sam-2", "Sam", "sam", 2),
      device("laptop", "Robin", "phone", 4),
    ];
    const companions = findCompanions(devices, phone);
    expect(names(companions.own)).toEqual(["laptop"]);
    expect(names(companions.others)).toEqual(["kim", "sam-2", "sam"]);
  });

  it("does not take a device as own that somebody else let in", () => {
    const devices = [
      phone,
      device("sam", "Sam", "phone"),
      device("odd", "Robin", "sam"),
    ];
    expect(findCompanions(devices, phone).own).toEqual([]);
  });

  it("leaves out this device and whatever it let in", () => {
    const devices = [
      phone,
      device("this", "Alex", "phone"),
      device("laptop", "Alex", "this"),
    ];
    expect(findCompanions(devices, phone).others).toEqual([]);
  });
});

describe("devicesOfPerson", () => {
  it("names every device of the person but this one", () => {
    const devices = [
      device("this", "Alex", null),
      device("laptop", "Alex", "this"),
      device("robin", "Robin", "this"),
      device("old", "Alex", "this"),
    ];
    expect(names(devicesOfPerson(devices, devices[1]))).toEqual([
      "laptop",
      "old",
    ]);
  });
});

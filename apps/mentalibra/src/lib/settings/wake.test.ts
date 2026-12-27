import { invoke } from "@tauri-apps/api/core";
import { beforeEach, expect, it, vi } from "vitest";
import { offeredApps, pageAfterSetup, type WakeSettings } from "./wake";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const household = { household_name: "Home", member_names: ["Alex"] };
const ntfy = { distributor_id: "io.heckel.ntfy", name: "ntfy" };
const other = { distributor_id: "org.example", name: "Other" };

const settings = (state: WakeSettings["state"]): WakeSettings => ({
  state,
  distributors: [ntfy, other],
  chosen_distributor_id: state === "PeriodicOnly" ? null : "io.heckel.ntfy",
});

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

it("offers every app but the one in use", () => {
  expect(offeredApps(settings("PeriodicOnly"))).toEqual([ntfy, other]);
  expect(offeredApps(settings("On"))).toEqual([other]);
});

it("ends the setup of a phone with an offer", async () => {
  vi.mocked(invoke).mockResolvedValue(settings("PeriodicOnly"));
  expect(await pageAfterSetup(household)).toEqual({
    name: "wakeStep",
    household,
  });
});

it.each([null, settings("On"), settings("Registering")])(
  "goes straight to today if there is nothing to offer",
  async (shown) => {
    vi.mocked(invoke).mockResolvedValue(shown);
    expect((await pageAfterSetup(household)).name).toBe("today");
  },
);

it("does not get stuck if the settings cannot be read", async () => {
  vi.mocked(invoke).mockRejectedValue("broken");
  expect((await pageAfterSetup(household)).name).toBe("today");
});

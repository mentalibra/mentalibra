import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  closeAutostartOffer,
  isAutostartOfferDue,
  noteAutostartReason,
  tellAboutTray,
} from "./autostart";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function storage() {
  const entries = new Map<string, string>();
  return {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => void entries.set(key, value),
  };
}

const answer = (autostart: string) =>
  vi.mocked(invoke).mockResolvedValue({ autostart });

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

describe("the offer to start with Windows", () => {
  it("comes only once there is a reason, and only once", async () => {
    answer("Off");
    const notes = storage();
    expect(await isAutostartOfferDue(notes)).toBe(false);
    noteAutostartReason(notes);
    expect(await isAutostartOfferDue(notes)).toBe(true);
    closeAutostartOffer(notes);
    noteAutostartReason(notes);
    expect(await isAutostartOfferDue(notes)).toBe(false);
  });

  it("does not come where it is on already or not possible", async () => {
    const notes = storage();
    noteAutostartReason(notes);
    for (const state of ["On", "NotAvailable"]) {
      answer(state);
      expect(await isAutostartOfferDue(notes)).toBe(false);
    }
  });
});

describe("tellAboutTray", () => {
  it("says it the first time", async () => {
    const notes = storage();
    await tellAboutTray(notes);
    await tellAboutTray(notes);
    expect(vi.mocked(invoke).mock.calls).toEqual([["tell_about_tray"]]);
  });
});

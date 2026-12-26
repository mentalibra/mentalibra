import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { askForReminders, leadChoices, leadText } from "./settings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

describe("leadChoices", () => {
  it("keeps what was chosen elsewhere", () => {
    expect(leadChoices(30)).toEqual([0, 10, 15, 30, 60, 120]);
    expect(leadChoices(45)).toEqual([0, 10, 15, 30, 45, 60, 120]);
  });
});

describe("leadText", () => {
  it("says it in minutes or hours", () => {
    expect(leadText("de", 0)).toBe("zum Beginn");
    expect(leadText("de", 30)).toBe("30 Minuten");
    expect(leadText("en", 60)).toBe("1 hour");
    expect(leadText("de", 120)).toBe("2 Stunden");
    expect(leadText("en", 90)).toBe("90 minutes");
  });
});

describe("askForReminders", () => {
  const calls = () => vi.mocked(invoke).mock.calls.map(([name]) => name);
  const answer = (access: string, is_silent = false) =>
    vi
      .mocked(invoke)
      .mockImplementation((name) =>
        Promise.resolve(
          name === "show_reminder_settings" ? { access, is_silent } : access,
        ),
      );

  function storage() {
    const entries = new Map<string, string>();
    return {
      getItem: (key: string) => entries.get(key) ?? null,
      setItem: (key: string, value: string) => void entries.set(key, value),
    };
  }

  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it("asks once", async () => {
    answer("NotAllowed");
    const asked = storage();
    await askForReminders(asked);
    await askForReminders(asked);
    expect(calls()).toEqual(["show_reminder_settings", "allow_notifications"]);
  });

  it("asks only if something is in the way", async () => {
    answer("Allowed");
    const asked = storage();
    await askForReminders(asked);
    answer("NotAllowed", true);
    await askForReminders(asked);
    expect(calls()).not.toContain("allow_notifications");
    // Not counted as asked.
    answer("NotAllowed");
    await askForReminders(asked);
    expect(calls()).toContain("allow_notifications");
  });

  it("never disturbs what was saved", async () => {
    vi.mocked(invoke).mockImplementation(() =>
      Promise.reject(new Error("broken")),
    );
    await askForReminders(storage());
    expect(calls()).toEqual(["show_reminder_settings"]);
  });
});

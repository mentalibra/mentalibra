import { describe, expect, it } from "vitest";
import {
  backupProblemKey,
  canBackUp,
  problemAfterOpen,
  savedTexts,
  type BackupStatus,
} from "./backup";

const status: BackupStatus = {
  folder_name: "Backups",
  last_saved_at: null,
  has_usable_sheet: true,
  household_saved_on: null,
  is_notice_due: false,
  problem: null,
};

describe("problemAfterOpen", () => {
  it("says why a backup did not open", () => {
    const value = {
      household_name: "Example",
      saved_at: { unix_millis: 0 },
      saved_by_device: "Laptop",
      saved_by_member: "Alex",
      is_disputed: false,
      members: [],
    };
    expect(problemAfterOpen({ kind: "Opened", value })).toBeNull();
    expect(problemAfterOpen({ kind: "Typos", value: [1] })).toBe("linesTypo");
    expect(problemAfterOpen({ kind: "OtherSheet" })).toBe("backupOtherSheet");
    expect(problemAfterOpen({ kind: "Unreadable", value: "NoBackup" })).toBe(
      "backupNoBackup",
    );
    expect(problemAfterOpen({ kind: "Unreadable", value: "NewerFormat" })).toBe(
      "backupNewerFormat",
    );
    expect(problemAfterOpen({ kind: "Unreadable", value: "Damaged" })).toBe(
      "backupDamaged",
    );
  });
});

describe("backupProblemKey", () => {
  it("tells a missing folder from a full one", () => {
    expect(backupProblemKey("FolderGone")).toBe("backupFolderGone");
    expect(backupProblemKey("NoSpace")).toBe("backupNoSpace");
  });
});

describe("canBackUp", () => {
  it("is true on Windows only", () => {
    expect(canBackUp("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/140")).toBe(
      true,
    );
    expect(
      canBackUp("Mozilla/5.0 (Linux; Android 15; Test phone) Chrome/140"),
    ).toBe(false);
  });
});

describe("savedTexts", () => {
  it("says so if there was never a backup", () => {
    expect(savedTexts("en", status)).toEqual([
      "This device has not made a backup yet.",
    ]);
  });

  it("names the day of the others whatever the time zone", () => {
    const [own, others] = savedTexts("en", {
      ...status,
      last_saved_at: { unix_millis: Date.UTC(2026, 11, 20, 12) },
      household_saved_on: "2026-12-24",
    });
    expect(own).toContain("Dec 20, 2026");
    expect(others).toContain("Dec 24, 2026");
  });
});

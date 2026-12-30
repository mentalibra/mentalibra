import { describe, expect, it } from "vitest";
import {
  backupProblemKey,
  canBackUp,
  privatePartText,
  privateText,
  problemAfterOpen,
  problemAfterPersonalLine,
  problemAfterPrivatePart,
  problemAfterRecovery,
  recoveredText,
  savedTexts,
  type BackupPreview,
  type BackupStatus,
} from "./backup";

const status: BackupStatus = {
  folder_name: "Backups",
  last_saved_at: null,
  has_usable_sheet: true,
  household_saved_on: null,
  is_notice_due: false,
  problem: null,
  personal_sheet_id: null,
  includes_private_area: false,
};

const preview: BackupPreview = {
  household_name: "Example",
  saved_at: { unix_millis: 0 },
  saved_by_device: "Laptop",
  saved_by_member: "Alex",
  saved_by_member_id: "01",
  has_private_part: false,
  is_disputed: false,
  members: [],
};

describe("problemAfterOpen", () => {
  it("says why a backup did not open", () => {
    expect(problemAfterOpen({ kind: "Opened", value: preview })).toBeNull();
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
  it("is true where the app can write to a folder", () => {
    for (const [userAgent, expected] of [
      ["Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/140", true],
      ["Mozilla/5.0 (Linux; Android 15; Test phone) Chrome/140", true],
      ["Mozilla/5.0 (X11; Linux x86_64) Chrome/140", false],
    ] as const) {
      expect(canBackUp(userAgent)).toBe(expected);
    }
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

describe("problemAfterPersonalLine", () => {
  it("asks for the PIN if the private area was locked meanwhile", () => {
    const problem = problemAfterPersonalLine;
    expect(problem({ kind: "Verified", value: status })).toBeNull();
    expect(problem({ kind: "Typo", value: 2 })).toBe("lineTypo");
    expect(problem({ kind: "Mismatch" })).toBe("lineMismatch");
    expect(problem({ kind: "PrivateAreaLocked" })).toBe("personalSheetLocked");
  });
});

describe("problemAfterPrivatePart", () => {
  it("says why the private area stays closed", () => {
    const problem = problemAfterPrivatePart;
    expect(problem({ kind: "Opened" })).toBeNull();
    expect(problem({ kind: "Typos", value: [1] })).toBe("linesTypo");
    expect(problem({ kind: "OtherSheet" })).toBe("privatePartOtherSheet");
    expect(problem({ kind: "OtherPerson" })).toBe("privatePartMissing");
    expect(problem({ kind: "Damaged" })).toBe("backupDamaged");
    expect(problem({ kind: "Outdated" })).toBe("backupOutdated");
  });
});

describe("problemAfterRecovery", () => {
  it("says why no entries came back", () => {
    const problem = problemAfterRecovery;
    expect(problem({ kind: "Recovered", value: 0 })).toBeNull();
    expect(problem({ kind: "Locked" })).toBe("recoverPrivateLocked");
    expect(problem({ kind: "OtherPerson" })).toBe("recoverPrivateOtherPerson");
    expect(problem({ kind: "Outdated" })).toBe("backupOutdated");
  });
});

describe("recoveredText", () => {
  it("counts what came back", () => {
    expect(recoveredText("en", 0)).toContain("Nothing was missing");
    expect(recoveredText("en", 1)).toContain("One private entry");
    expect(recoveredText("de", 12)).toContain("12 private Einträge");
  });
});

describe("privateText", () => {
  it("tells whether the last backup has the private area", () => {
    expect(privateText("en", status)).toContain("a sheet of your own");
    const personal_sheet_id = "0a1b2c3d4e5f";
    const next = privateText("en", { ...status, personal_sheet_id });
    expect(next).toContain("Open it once on this device");
    expect(next).toContain("personal sheet 0A1B2C3D opens");
    const includes_private_area = true;
    expect(
      privateText("en", {
        ...status,
        personal_sheet_id,
        includes_private_area,
      }),
    ).toContain("is in the backup");
  });
});

describe("privatePartText", () => {
  it("names whose private area it is", () => {
    expect(privatePartText("en", preview)).toBe("It has no private area.");
    expect(
      privatePartText("en", { ...preview, has_private_part: true }),
    ).toContain("private area of Alex");
  });
});

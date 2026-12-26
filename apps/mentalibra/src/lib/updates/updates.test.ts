import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  installProblem,
  installUpdate,
  isWorthMentioning,
  saveUpdatePreferences,
  statusText,
  type UpdateProgress,
} from "./updates";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const ready: UpdateProgress = { kind: "Ready", value: "0.2.0" };
const available: UpdateProgress = { kind: "Available", value: "0.2.0" };
const failed = (
  value: "NotReachable" | "NotGenuine" | "NotInstalled" | "NothingFound",
): UpdateProgress => ({ kind: "Failed", value });

describe("statusText", () => {
  it("names the version that is waiting", () => {
    expect(statusText("en", ready)).toBe("New version ready: 0.2.0");
    expect(statusText("de", available)).toBe("Neue Version: 0.2.0");
  });

  it("says why there is none", () => {
    expect(statusText("en", { kind: "UpToDate" })).toBe(
      "Mentalibra is up to date.",
    );
    expect(statusText("de", failed("NotGenuine"))).toContain(
      "nicht vom Mentalibra-Projekt",
    );
    expect(statusText("en", failed("NothingFound"))).toBe(
      "Mentalibra is up to date.",
    );
    expect(statusText("en", { kind: "NotSupported" })).toContain(
      "does not update itself",
    );
  });
});

describe("isWorthMentioning", () => {
  it("leaves the pages alone while all is well", () => {
    expect(isWorthMentioning({ kind: "UpToDate" })).toBe(false);
    expect(isWorthMentioning({ kind: "NotSupported" })).toBe(false);
  });

  it("mentions what somebody can do something about", () => {
    expect(isWorthMentioning(ready)).toBe(true);
    expect(isWorthMentioning(available)).toBe(true);
    expect(isWorthMentioning(failed("NotGenuine"))).toBe(true);
    expect(isWorthMentioning(failed("NotInstalled"))).toBe(true);
    expect(isWorthMentioning(failed("NotReachable"))).toBe(true);
  });
});

describe("installProblem", () => {
  it("is silent while the system takes over", () => {
    expect(installProblem({ kind: "Installing" })).toBeNull();
    expect(installProblem({ kind: "Asking" })).toBeNull();
  });

  it("tells what is missing", () => {
    expect(installProblem({ kind: "NotAllowed" })).toBe("updateNotAllowed");
    expect(installProblem({ kind: "OpenTwice" })).toBe("updateOpenTwice");
    expect(installProblem({ kind: "NeedsAnswer" })).toBe("updateNotInstalled");
    expect(installProblem({ kind: "Failed", value: "NotReachable" })).toBe(
      "updateNotReachable",
    );
  });
});

describe("the calls", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());

  it("use the names of the commands", () => {
    void installUpdate();
    void saveUpdatePreferences({ is_automatic: false });
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ["install_update"],
      ["save_update_preferences", { preferences: { is_automatic: false } }],
    ]);
  });
});

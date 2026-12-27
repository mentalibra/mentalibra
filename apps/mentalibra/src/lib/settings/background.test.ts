import { invoke } from "@tauri-apps/api/core";
import { describe, expect, it, vi } from "vitest";
import {
  lastSuccessText,
  nextRunText,
  requestJob,
  stateText,
  type BackgroundRow,
} from "./background";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const NOON = Date.UTC(2027, 0, 5, 12);

const row: BackgroundRow = {
  job_id: "07",
  name: "Club",
  last_success_at: { unix_millis: NOON },
  device_name: "Laptop",
  next_run_at: { unix_millis: NOON + 12 * 3_600_000 },
  state: { kind: "Fine" },
};

describe("stateText", () => {
  it("is silent if everything is fine", () => {
    expect(stateText("en", { kind: "Fine" })).toBeNull();
    const cancelled = {
      kind: "Problem",
      value: { kind: "Cancelled" },
    } as const;
    expect(stateText("en", cancelled)).toBeNull();
  });

  it("says what is wrong", () => {
    const text = (state: BackgroundRow["state"]) => stateText("en", state);
    expect(
      text({
        kind: "Problem",
        value: { kind: "Failed", value: { kind: "Refused", status: 410 } },
      }),
    ).toContain("(410)");
    const unreadable = (value: number) =>
      text({ kind: "Problem", value: { kind: "Succeeded", value } });
    expect(unreadable(1)).toContain("One event");
    expect(unreadable(20)).toContain("20 events");
    expect(text({ kind: "Waiting", value: "MainsPower" })).toContain("plugged");
    expect(text({ kind: "Waiting", value: "Unknown" })).toBe(
      text({ kind: "UnknownKind" }),
    );
  });
});

describe("the times of a job", () => {
  const plain = (text: string) => text.replace(/\s/g, " ");

  it("says when and where it last worked", () => {
    expect(plain(lastSuccessText("en", row, "UTC"))).toBe(
      "Last fetched: Jan 5, 2027, 12:00 PM (Laptop)",
    );
    const never = { ...row, last_success_at: null };
    expect(lastSuccessText("en", never)).toBe("Not fetched yet");
  });

  it("says when it is up again", () => {
    expect(plain(nextRunText("de", row, NOON, "UTC"))).toBe(
      "Nächstes Mal: 06.01.2027, 00:00",
    );
    expect(nextRunText("en", row, row.next_run_at.unix_millis)).toBe(
      "Next time: soon",
    );
  });

  it("survives a number that is no time", () => {
    const wrong = { ...row, next_run_at: { unix_millis: 9e18 } };
    expect(nextRunText("en", wrong, NOON)).toBe("Next time: ?");
  });
});

it("asks for one job", async () => {
  await requestJob("07");
  expect(invoke).toHaveBeenCalledWith("request_job", { jobId: "07" });
});

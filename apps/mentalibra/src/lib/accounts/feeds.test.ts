import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  previewFeed,
  previewText,
  removeFeed,
  saveFeed,
  serverProblemText,
  showFeeds,
  type FeedPreview,
} from "./feeds";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const preview: FeedPreview = {
  suggested_name: "Club",
  event_count: 12,
  next_title: "Training {day}",
  next_day: "2027-01-05",
};

describe("previewText", () => {
  it("names the next event", () => {
    expect(previewText("en", preview)).toBe(
      "12 events. Next: Training {day}, Jan 5, 2027",
    );
    const one = { ...preview, event_count: 1, next_title: "" };
    expect(previewText("de", one)).toBe(
      "1 Termin. Als Nächstes: ohne Titel, 05.01.2027",
    );
  });

  it("says if there is nothing to come", () => {
    const over = { ...preview, next_title: null, next_day: null };
    expect(previewText("en", over)).toBe("12 events. None is still to come.");
    expect(previewText("en", { ...over, event_count: 0 })).toBe(
      "This calendar has no events right now.",
    );
  });
});

describe("serverProblemText", () => {
  it("names what the server answered", () => {
    const refused = { kind: "Refused", status: 404 } as const;
    expect(serverProblemText("en", refused)).toContain("(404)");
    expect(serverProblemText("de", { kind: "NotReachable" })).toContain(
      "nicht erreichbar",
    );
  });
});

describe("the calls", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());

  it("pass on what the commands expect", async () => {
    const draft = {
      feed_id: null,
      visibility: "Private" as const,
      name: "Club",
      url: "https://example.org/a.ics",
      person_ids: [],
      is_reminding: false,
    };
    await showFeeds();
    await previewFeed(draft.url);
    await saveFeed(draft);
    await removeFeed("07");
    expect(vi.mocked(invoke).mock.calls).toEqual([
      ["show_feeds"],
      ["preview_feed", { address: draft.url }],
      ["save_feed", { draft }],
      ["remove_feed", { feedId: "07" }],
    ]);
  });
});

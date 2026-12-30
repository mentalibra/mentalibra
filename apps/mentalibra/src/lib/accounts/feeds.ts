/** The calls behind the page about subscribed calendars. */
import { invoke } from "@tauri-apps/api/core";
import { formatDay } from "../calendar/calendar.ts";
import { t, type Locale, type MessageKey } from "../i18n.ts";
import type { PersonName } from "../tasks/tasks.ts";

/** Everybody in the household, or only me. */
export type FeedVisibility = "Shared" | "Private";

export type FeedSummary = {
  feed_id: string;
  visibility: FeedVisibility;
  name: string;
  /** Where it comes from. The link itself stays secret. */
  host: string | null;
  person_ids: string[];
  is_reminding: boolean;
};

export type FeedsSummary = {
  feeds: FeedSummary[];
  persons: PersonName[];
  /** Otherwise there may be private ones that do not show. */
  is_private_area_open: boolean;
};

export type FeedDraft = {
  /** Null for a new one. */
  feed_id: string | null;
  /** Cannot change once it is there. */
  visibility: FeedVisibility;
  name: string;
  /** Empty to keep the one an existing feed has. */
  url: string;
  person_ids: string[];
  is_reminding: boolean;
};

/** Why nothing could be fetched from a server. */
export type ServerProblem =
  | {
      kind:
        | "NotReachable"
        | "WrongPassword"
        | "NotSecure"
        | "AddressNotAllowed"
        | "TooLarge"
        | "Unreadable";
    }
  | { kind: "Refused"; status: number };

export type FeedPreview = {
  suggested_name: string | null;
  event_count: number;
  next_title: string | null;
  next_day: string | null;
};

export type PreviewFeedOutcome =
  | { kind: "Readable"; value: FeedPreview }
  | { kind: "Problem"; value: ServerProblem };

export type FeedProblem =
  | "NameMissing"
  | "NameTooLong"
  | "AddressNotAllowed"
  | "AlreadyThere"
  | "TooMany";

export type SaveFeedOutcome =
  | { kind: "Saved" }
  | { kind: "Invalid"; value: FeedProblem }
  /** Somebody removed it in the meantime. */
  | { kind: "Missing" }
  /** The app PIN opens it, then the page tries again. */
  | { kind: "PrivateAreaLocked" };

export const showFeeds = () => invoke<FeedsSummary>("show_feeds");

/** Asks the server and takes up to half a minute. */
export const previewFeed = (address: string) =>
  invoke<PreviewFeedOutcome>("preview_feed", { address });

/** Rejects if the feed could not be saved. */
export const saveFeed = (draft: FeedDraft) =>
  invoke<SaveFeedOutcome>("save_feed", { draft });

/** Rejects if the change could not be saved. */
export const removeFeed = (feedId: string) =>
  invoke<"Removed" | "Missing" | "PrivateAreaLocked">("remove_feed", {
    feedId,
  });

const serverProblems: Record<ServerProblem["kind"], MessageKey> = {
  NotReachable: "serverNotReachable",
  WrongPassword: "serverWrongPassword",
  NotSecure: "serverNotSecure",
  AddressNotAllowed: "serverAddressNotAllowed",
  TooLarge: "serverTooLarge",
  Unreadable: "serverUnreadable",
  Refused: "serverRefused",
};

export const serverProblemText = (locale: Locale, problem: ServerProblem) =>
  t(locale, serverProblems[problem.kind]).replace(
    "{status}",
    problem.kind === "Refused" ? String(problem.status) : "",
  );

/** Like "12 events. Next: Training, Jan 5, 2027". */
export function previewText(locale: Locale, preview: FeedPreview): string {
  const { event_count, next_title, next_day } = preview;
  if (event_count === 0) return t(locale, "feedEmpty");
  const count = t(
    locale,
    event_count === 1 ? "oneEvent" : "countEvents",
  ).replace("{count}", String(event_count));
  if (next_day === null) return `${count}. ${t(locale, "feedNothingAhead")}`;
  const day = formatDay(locale, next_day, { dateStyle: "medium" });
  const title = next_title || t(locale, "untitledEvent");
  return `${count}. ${t(locale, "feedNext")
    .replace("{day}", () => day)
    .replace("{title}", () => title)}`;
}

/** Which pages have the frame around them, and where "back" leads. */
import type { Page } from "../household/setup.ts";

/** The pages that are always one tap away. */
export const tabs = ["today", "tasks", "calendar", "lists"] as const;

export type Tab = (typeof tabs)[number];

export type FramedPageName =
  | Tab
  | "more"
  | "responsibilities"
  | "routines"
  | "weekPlan"
  | "birthdays"
  | "sizes"
  | "settings"
  | "household"
  | "private"
  | "vault"
  | "pairing"
  | "newSheet"
  | "feeds"
  | "background"
  | "wake"
  | "backup";

/** From "today", back leaves the app. */
const before: Record<FramedPageName, FramedPageName | null> = {
  today: null,
  tasks: "today",
  calendar: "today",
  lists: "today",
  more: "today",
  responsibilities: "more",
  routines: "more",
  weekPlan: "more",
  birthdays: "more",
  sizes: "more",
  settings: "more",
  household: "more",
  private: "more",
  vault: "more",
  pairing: "more",
  newSheet: "more",
  feeds: "more",
  background: "more",
  wake: "more",
  backup: "more",
};

/**
 * The page that "back" leads to, or null to leave the app. Setting up,
 * unlocking and joining have no page to go back to.
 */
export const pageBefore = (name: Page["name"]): FramedPageName | null =>
  name in before ? before[name as FramedPageName] : null;

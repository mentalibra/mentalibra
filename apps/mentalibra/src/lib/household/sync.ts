/** What the sync in the background brings to the open page. */
import { listen } from "@tauri-apps/api/event";
import type { HouseholdSummary, Page } from "./setup.ts";

export const onSynced = (handle: (household: HouseholdSummary) => void) =>
  listen<HouseholdSummary>("household-synced", ({ payload }) =>
    handle(payload),
  );

/** The same page with the new household. Pages without one stay as they are. */
export const pageAfterSync = (page: Page, household: HouseholdSummary): Page =>
  "household" in page ? { ...page, household } : page;

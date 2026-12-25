/** What the sync in the background brings to the open page. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, type Locale } from "../i18n.ts";
import type { HouseholdSummary, Page } from "./setup.ts";

export const onSynced = (handle: (household: HouseholdSummary) => void) =>
  listen<HouseholdSummary>("household-synced", ({ payload }) =>
    handle(payload),
  );

/** The same page with the new household. Pages without one stay as they are. */
export const pageAfterSync = (page: Page, household: HouseholdSummary): Page =>
  "household" in page ? { ...page, household } : page;

export type SyncNotice = {
  kind:
    | "AppUpdateNeeded"
    | "InvalidChanges"
    | "HistoryRepaired"
    | "UnusableKey"
    | "NewerEntries"
    | "ManyEntries"
    | "ThisDeviceRemoved"
    | "UnusableSheet";
  device_name: string | null;
};

/** What keeps the devices from staying in sync right now. */
export const listSyncNotices = () => invoke<SyncNotice[]>("list_sync_notices");

/** What the page says about a notice. */
export const syncNoticeText = (locale: Locale, notice: SyncNotice): string =>
  t(locale, `notice${notice.kind}`).replace(
    "{device}",
    // A function, as "$&" in a name would be a pattern.
    () => notice.device_name ?? t(locale, "noticeUnknownDevice"),
  );

/** The calls behind the page about the work in the background. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { serverProblemText, type ServerProblem } from "../accounts/feeds.ts";
import { t, type Locale } from "../i18n.ts";

type Timestamp = { unix_millis: number };

export type JobOutcome =
  /** How many entries could not be read. */
  | { kind: "Succeeded"; value: number }
  | { kind: "Cancelled" }
  | { kind: "Failed"; value: ServerProblem };

export type BackgroundState =
  | { kind: "Fine" }
  /** For a device that can do this. */
  | { kind: "Waiting"; value: "MainsPower" | "Unknown" }
  | { kind: "Problem"; value: JobOutcome }
  /** A newer app wrote it. */
  | { kind: "UnknownKind" };

export type BackgroundRow = {
  job_id: string;
  name: string | null;
  last_success_at: Timestamp | null;
  /** Which device tried it last. */
  device_name: string | null;
  next_run_at: Timestamp;
  state: BackgroundState;
};

export const showBackgroundWork = () =>
  invoke<{ rows: BackgroundRow[] }>("show_background_work");

/** Returns at once. The work follows. */
export const requestJob = (jobId: string) =>
  invoke<void>("request_job", { jobId });

/** This device has looked for work, and done what there was. */
export const onBackgroundWorkDone = (handle: () => void) =>
  listen("background-work-done", handle);

/** What somebody should know, or null if everything is fine. */
export function stateText(
  locale: Locale,
  state: BackgroundState,
): string | null {
  if (state.kind === "UnknownKind") return t(locale, "jobUnknownKind");
  if (state.kind === "Waiting") {
    const isPower = state.value === "MainsPower";
    return t(locale, isPower ? "jobWaitsForPower" : "jobUnknownKind");
  }
  if (state.kind === "Fine" || state.value.kind === "Cancelled") return null;
  if (state.value.kind === "Failed") {
    return serverProblemText(locale, state.value.value);
  }
  const count = state.value.value;
  return t(
    locale,
    count === 1 ? "oneEventUnreadable" : "eventsUnreadable",
  ).replace("{count}", String(count));
}

/** Like "Last fetched: Jan 5, 2027, 3:00 PM (Laptop)". */
export function lastSuccessText(
  locale: Locale,
  { last_success_at, device_name }: BackgroundRow,
  timeZone?: string,
): string {
  if (!last_success_at) return t(locale, "jobNeverDone");
  const text = t(locale, "jobLastDone").replace("{time}", () =>
    formatMoment(locale, last_success_at, timeZone),
  );
  return device_name ? `${text} (${device_name})` : text;
}

/** When it is up again. In the past, the next device to look does it. */
export function nextRunText(
  locale: Locale,
  { next_run_at }: BackgroundRow,
  now: number,
  timeZone?: string,
): string {
  if (next_run_at.unix_millis <= now) return t(locale, "jobSoon");
  return t(locale, "jobNext").replace("{time}", () =>
    formatMoment(locale, next_run_at, timeZone),
  );
}

/** Another device can have written any number. */
function formatMoment(
  locale: Locale,
  { unix_millis }: Timestamp,
  timeZone?: string,
): string {
  const moment = new Date(unix_millis);
  if (Number.isNaN(moment.getTime())) return "?";
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
    timeZone,
  }).format(moment);
}

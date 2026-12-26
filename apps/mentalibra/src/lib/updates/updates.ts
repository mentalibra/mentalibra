/** The calls behind everything that shows updates. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, type Locale, type MessageKey } from "../i18n.ts";

export type UpdatePreferences = { is_automatic: boolean };

export type UpdateProblem =
  "NotReachable" | "NotGenuine" | "NotInstalled" | "NothingFound";

export type UpdateProgress =
  | { kind: "NotSupported" }
  | { kind: "UpToDate" }
  /** The value is the version. */
  | { kind: "Available" | "Ready"; value: string }
  | { kind: "Failed"; value: UpdateProblem };

export type UpdateStatus = {
  running_version: string;
  preferences: UpdatePreferences;
  progress: UpdateProgress;
  last_success_at: { unix_millis: number } | null;
};

export type InstallOutcome =
  | { kind: "Installing" | "Asking" }
  | { kind: "NotAllowed" }
  | { kind: "NeedsAnswer" }
  | { kind: "OpenTwice" }
  | { kind: "Failed"; value: UpdateProblem };

export const showUpdateStatus = () =>
  invoke<UpdateStatus>("show_update_status");

export const checkForUpdates = () => invoke<UpdateStatus>("check_for_updates");

/** If it works, the app ends before there is an answer. */
export const installUpdate = () => invoke<InstallOutcome>("install_update");

/** Rejects if they could not be saved. */
export const saveUpdatePreferences = (preferences: UpdatePreferences) =>
  invoke<void>("save_update_preferences", { preferences });

/** Something was downloaded in the background. */
export const onUpdateReady = (handle: () => void) =>
  listen("update-ready", handle);

const problems: Record<UpdateProblem, MessageKey> = {
  NotReachable: "updateNotReachable",
  NotGenuine: "updateNotGenuine",
  NotInstalled: "updateNotInstalled",
  NothingFound: "upToDate",
};

export function statusText(locale: Locale, progress: UpdateProgress): string {
  switch (progress.kind) {
    case "NotSupported":
      return t(locale, "updateNotSupported");
    case "UpToDate":
      return t(locale, "upToDate");
    case "Failed":
      return t(locale, problems[progress.value]);
    default:
      return t(
        locale,
        progress.kind === "Ready" ? "updateReady" : "updateAvailable",
      ).replace("{version}", () => progress.value);
  }
}

/** Whether it belongs on a page that is about something else. */
export const isWorthMentioning = ({ kind }: UpdateProgress) =>
  kind !== "UpToDate" && kind !== "NotSupported";

/** Whether there is anything to install right now. */
export const canInstall = (progress: UpdateProgress) =>
  progress.kind === "Ready" ||
  progress.kind === "Available" ||
  (progress.kind === "Failed" && progress.value === "NotInstalled");

/** Null while the system takes over. */
export function installProblem(outcome: InstallOutcome): MessageKey | null {
  switch (outcome.kind) {
    case "Installing":
    case "Asking":
      return null;
    case "NotAllowed":
      return "updateNotAllowed";
    case "OpenTwice":
      return "updateOpenTwice";
    case "NeedsAnswer":
      return problems.NotInstalled;
    case "Failed":
      return problems[outcome.value];
  }
}

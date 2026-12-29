/** Calls of the responsibility interactions and what the pages make of them. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale, type MessageKey } from "../i18n.ts";
import type { OfferKind } from "../offers/offers.ts";
import type { PersonName, TaskRow } from "../tasks/tasks.ts";

export type ResponsibilityFilter = "Active" | "Trash";

/** Remembering it, and doing it. */
export type OwnerPart = "Remembering" | "Doing";

export type PartOwnerInput =
  { kind: "Member"; value: string } | { kind: "Mentalibra" | "Nobody" };

export type PartOwnerName =
  { kind: "Other"; value: string } | { kind: "Me" | "Mentalibra" | "Nobody" };

export type ResponsibilityInput = {
  title: string;
  /** Whom it is for. */
  person_ids: string[];
  /** Both count only for a new one. After that it is handed over. */
  remembering: PartOwnerInput;
  doing: PartOwnerInput;
  knowledge: string;
  follow_up_days: number;
};

export type OfferSummary = {
  offer_id: string;
  kind: OfferKind;
  parts: OwnerPart[];
  /** Null if they do not belong to the household any more. */
  other_name: string | null;
  note: string;
  /** What they said to it. Null unless they would rather not. */
  refusal: string | null;
  /** They have had enough time to answer. */
  is_unanswered: boolean;
};

export type ResponsibilityRow = {
  responsibility_id: string;
  title: string;
  remembering: PartOwnerName;
  doing: PartOwnerName;
  person_names: string[];
  open_task_count: number;
  /** Two devices assigned it at the same time. One of them counts. */
  has_conflict: boolean;
  /** Null if I am not part of it. */
  offer: OfferSummary | null;
  /** Somebody else's offer is answered before mine. */
  has_later_offer: boolean;
};

export type ResponsibilityGroupKind =
  | { kind: "Remembers" | "Does"; value: PartOwnerName }
  | { kind: "Open" | "Trash" };

export type ResponsibilityGroup = {
  kind: ResponsibilityGroupKind;
  rows: ResponsibilityRow[];
};

export type ResponsibilitiesSummary = {
  filter: ResponsibilityFilter;
  /** One can be in several groups. */
  groups: ResponsibilityGroup[];
  /** Those with an offer that needs me. */
  offers: ResponsibilityRow[];
  persons: PersonName[];
  /** Other members who can be asked. */
  askable_ids: string[];
  /** There was never one. From then on, older apps cannot take part. */
  is_first: boolean;
};

export type HandOverChoice = {
  parts: OwnerPart[];
  to: PartOwnerInput;
  to_name: PartOwnerName;
  /** Whoever is asked first. Null if it happens at once. */
  asked_name: string | null;
};

export type ResponsibilityDetails = {
  row: ResponsibilityRow;
  draft: ResponsibilityInput;
  tasks: TaskRow[];
  hand_overs: HandOverChoice[];
  /** Null if I do not do it, or if this device cannot keep the answer. */
  relief: ReliefSummary | null;
};

/** Whom Mentalibra may ask in my name. Only my own devices know. */
export type ReliefSummary = {
  /** Null if nobody is to be asked. */
  member_id: string | null;
  choices: { member_id: string; name: string }[];
};

/** NotAvailable: this device cannot keep it yet. */
export type AgreeOnReliefOutcome = "Saved" | "NotAllowed" | "NotAvailable";

export type ShowResponsibilityOutcome =
  { kind: "Found"; value: ResponsibilityDetails } | { kind: "Missing" };

export type ResponsibilityProblem =
  | "TitleMissing"
  | "TitleTooLong"
  | "KnowledgeTooLong"
  | "FollowUpOutOfRange"
  | "MentalibraCannotDo";

/** CannotAsk: for two others, or for somebody who hears of nothing. */
export type CreateResponsibilityOutcome =
  | { kind: "Saved" | "CannotAsk" }
  | { kind: "Invalid"; value: ResponsibilityProblem };

/** Missing: gone. Outdated: no longer as the page showed it. */
export type ChangeResponsibilityOutcome =
  | { kind: "Saved" | "Missing" | "Outdated" }
  | { kind: "Invalid"; value: ResponsibilityProblem };

export type HandOverOutcome =
  "HandedOver" | "Offered" | "NotAllowed" | "Missing";

export const showResponsibilities = (filter: ResponsibilityFilter) =>
  invoke<ResponsibilitiesSummary>("show_responsibilities", { filter });

export const showResponsibility = (responsibilityId: string) =>
  invoke<ShowResponsibilityOutcome>("show_responsibility", {
    responsibilityId,
  });

// All of these reject if the change could not be saved.

export const createResponsibility = (input: ResponsibilityInput) =>
  invoke<CreateResponsibilityOutcome>("create_responsibility", { input });

export const editResponsibility = (
  responsibility_id: string,
  before: ResponsibilityInput,
  after: ResponsibilityInput,
) =>
  invoke<ChangeResponsibilityOutcome>("edit_responsibility", {
    input: { responsibility_id, before, after },
  });

export const deleteResponsibility = (responsibilityId: string) =>
  invoke<ChangeResponsibilityOutcome>("delete_responsibility", {
    responsibilityId,
  });

export const restoreResponsibility = (responsibilityId: string) =>
  invoke<ChangeResponsibilityOutcome>("restore_responsibility", {
    responsibilityId,
  });

export const handOver = (
  responsibility_id: string,
  { parts, to }: Pick<HandOverChoice, "parts" | "to">,
  note: string,
) =>
  invoke<HandOverOutcome>("hand_over_responsibility", {
    input: { responsibility_id, parts, to, note },
  });

/** Names the offer that was shown, so that nobody answers another one. */
const keyOf = (responsibility_id: string, { offer_id }: OfferSummary) => ({
  responsibility_id,
  offer_id,
});

export const answerOffer = (
  responsibilityId: string,
  offer: OfferSummary,
  is_accepted: boolean,
  note: string,
) =>
  invoke<ChangeResponsibilityOutcome>("answer_offer", {
    input: { key: keyOf(responsibilityId, offer), is_accepted, note },
  });

export const withdrawOffer = (responsibilityId: string, offer: OfferSummary) =>
  invoke<ChangeResponsibilityOutcome>("withdraw_offer", {
    key: keyOf(responsibilityId, offer),
  });

export const agreeOnRelief = (
  responsibility_id: string,
  member_id: string | null,
) =>
  invoke<AgreeOnReliefOutcome>("agree_on_relief", {
    input: { responsibility_id, member_id },
  });

/** What the form of a new one begins with. */
export function newResponsibility(persons: PersonName[]): ResponsibilityInput {
  const me = persons.find((person) => person.is_me)?.person_id;
  const owner: PartOwnerInput = me
    ? { kind: "Member", value: me }
    : { kind: "Nobody" };
  return {
    title: "",
    person_ids: [],
    remembering: owner,
    doing: owner,
    knowledge: "",
    follow_up_days: 3,
  };
}

/** Each once, by title, however many groups it is in. */
export function listOnce(groups: ResponsibilityGroup[]): ResponsibilityRow[] {
  const rows = groups.flatMap((group) => group.rows);
  const once = new Map(rows.map((row) => [row.responsibility_id, row]));
  return [...once.values()].sort((a, b) => a.title.localeCompare(b.title));
}

const withName = (locale: Locale, key: MessageKey, name: string) =>
  t(locale, key).replace("{name}", () => name);

const ownerTexts: Record<
  OwnerPart,
  Record<PartOwnerName["kind"], MessageKey>
> = {
  Remembering: {
    Me: "iRemember",
    Other: "otherRemembers",
    Mentalibra: "mentalibraRemembers",
    Nobody: "nobodyRemembers",
  },
  // The app never does anything itself.
  Doing: {
    Me: "iDo",
    Other: "otherDoes",
    Mentalibra: "nobodyDoes",
    Nobody: "nobodyDoes",
  },
};

export const ownerText = (
  locale: Locale,
  part: OwnerPart,
  owner: PartOwnerName,
) =>
  withName(
    locale,
    ownerTexts[part][owner.kind],
    owner.kind === "Other" ? owner.value : "",
  );

/** Like "You remember it · Alex does it". */
export const ownersText = (
  locale: Locale,
  { remembering, doing }: Pick<ResponsibilityRow, "remembering" | "doing">,
) =>
  [
    ownerText(locale, "Remembering", remembering),
    ownerText(locale, "Doing", doing),
  ].join(" · ");

export function groupText(locale: Locale, group: ResponsibilityGroupKind) {
  switch (group.kind) {
    case "Remembers":
    case "Does": {
      const part = group.kind === "Remembers" ? "Remembering" : "Doing";
      return ownerText(locale, part, group.value);
    }
    case "Open":
      return t(locale, "responsibilitiesOpen");
    case "Trash":
      return t(locale, "responsibilityTrash");
  }
}

export const partsText = (locale: Locale, parts: OwnerPart[]) =>
  t(
    locale,
    parts.length > 1
      ? "rememberAndDo"
      : parts[0] === "Remembering"
        ? "remember"
        : "do",
  );

export function offerText(locale: Locale, offer: OfferSummary): string {
  const key: MessageKey =
    offer.refusal !== null
      ? "offerDeclined"
      : offer.kind === "OfferedToMe"
        ? "offeredToMe"
        : offer.kind === "AskedOfMe"
          ? "askedOfMe"
          : offer.is_unanswered
            ? "offerUnanswered"
            : "offerWaiting";
  const name = offer.other_name ?? t(locale, "somebody");
  return withName(locale, key, name).replace("{parts}", () =>
    partsText(locale, offer.parts),
  );
}

/** Which parts can be handed over at all, each once. */
export const listParts = (choices: HandOverChoice[]): OwnerPart[][] =>
  choices
    .map(({ parts }) => parts)
    .filter(
      (parts, index, all) =>
        all.findIndex((other) => other.join() === parts.join()) === index,
    );

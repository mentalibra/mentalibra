/** The calls behind the page of the birthdays and what it sends. */
import { invoke } from "@tauri-apps/api/core";
import { t, type Locale } from "../i18n.ts";

export type BirthdayRow = {
  person_id: string;
  name: string;
  /** Like 2019-03-01. */
  birth_date: string;
  /** It is in the calendar already. */
  is_added: boolean;
};

export type YearlyDate = {
  day: number;
  month: number;
  /** Null if nobody knows it. */
  year: number | null;
};

export type BirthdayInput = {
  /** Null if somebody typed it. */
  person_id: string | null;
  name: string;
  birthday: YearlyDate;
  title: string;
  gift: { title: string; days_before: number } | null;
};

export type BirthdayProblem =
  | "PersonMissing"
  | "NameMissing"
  | "NameTooLong"
  | "NoSuchDate"
  | "LeadOutOfRange";

export type AddBirthdaysOutcome =
  { kind: "Saved" } | { kind: "Invalid"; value: BirthdayProblem };

export const showCandidates = () =>
  invoke<BirthdayRow[]>("show_birthday_candidates");

/** Adds all or none. Rejects if they could not be saved. */
export const addBirthdays = (inputs: BirthdayInput[]) =>
  invoke<AddBirthdaysOutcome>("add_birthdays", { inputs });

/** What somebody typed as a number, or zero, which nothing here can be. */
export function wholeNumber(text: string, max: number): number {
  const number = Number(text);
  return Number.isInteger(number) && number > 0 && number <= max ? number : 0;
}

/** The titles are in the language of whoever adds the birthday. */
export function toInput(
  locale: Locale,
  person: { person_id: string | null; name: string },
  birthday: YearlyDate,
  giftDays: number | null,
): BirthdayInput {
  const { person_id, name } = person;
  const title = (key: "birthdayOf" | "giftFor") =>
    t(locale, key).replace("{name}", () => name.trim());
  return {
    person_id,
    name,
    birthday,
    title: title("birthdayOf"),
    gift:
      giftDays === null
        ? null
        : { title: title("giftFor"), days_before: giftDays },
  };
}

export function toYearlyDate(date: string): YearlyDate {
  const [year = 0, month = 0, day = 0] = date.split("-").map(Number);
  return { day, month, year };
}

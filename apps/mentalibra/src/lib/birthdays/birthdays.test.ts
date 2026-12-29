import { describe, expect, it } from "vitest";
import { toInput, toYearlyDate, wholeNumber } from "./birthdays.ts";

describe("toInput", () => {
  const birthday = toYearlyDate("2019-03-01");

  it("names the event and the gift", () => {
    const person = { person_id: "3", name: " Mia $& " };
    expect(toInput("de", person, birthday, 14)).toEqual({
      person_id: "3",
      name: " Mia $& ",
      birthday: { day: 1, month: 3, year: 2019 },
      title: "Geburtstag: Mia $&",
      gift: { title: "Geschenk für Mia $&", days_before: 14 },
    });
  });

  it("leaves the gift out if nobody wants to think of one", () => {
    const person = { person_id: null, name: "Kim" };
    const input = toInput("en", person, birthday, null);
    expect([input.title, input.gift]).toEqual(["Birthday: Kim", null]);
  });
});

describe("wholeNumber", () => {
  it("is zero for anything that is none", () => {
    const numbers = ["", "x", "-1", "1.5", "32", "31", " 7 "];
    expect(numbers.map((text) => wholeNumber(text, 31))).toEqual([
      0, 0, 0, 0, 0, 31, 7,
    ]);
  });
});

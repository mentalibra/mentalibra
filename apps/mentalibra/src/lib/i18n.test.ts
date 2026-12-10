import { describe, expect, it } from "vitest";
import { greetingKey, messages, pickLocale, t } from "./i18n";

const at = (h: number) => new Date(2026, 11, 10, h, 0, 0);

describe("greetingKey", () => {
  it("follows the time of day", () => {
    expect(greetingKey(at(3))).toBe("night");
    expect(greetingKey(at(7))).toBe("morning");
    expect(greetingKey(at(14))).toBe("day");
    expect(greetingKey(at(20))).toBe("evening");
  });
});

describe("pickLocale", () => {
  it("uses the base language and falls back to English", () => {
    expect(pickLocale("de-DE")).toBe("de");
    expect(pickLocale("en-GB")).toBe("en");
    expect(pickLocale("fr")).toBe("en");
    expect(pickLocale(undefined)).toBe("en");
  });
});

describe("messages", () => {
  it("has every key in every language", () => {
    const keys = Object.keys(messages.en).sort();
    for (const locale of Object.keys(messages) as (keyof typeof messages)[]) {
      expect(Object.keys(messages[locale]).sort()).toEqual(keys);
    }
    expect(t("de", "morning")).toBe("Guten Morgen");
  });
});

import { describe, expect, it } from "vitest";
import {
  groupText,
  listOnce,
  listParts,
  newResponsibility,
  offerText,
  ownersText,
  type HandOverChoice,
  type OfferSummary,
  type ResponsibilityRow,
} from "./responsibilities.ts";

const row = (title: string): ResponsibilityRow => ({
  responsibility_id: title,
  title,
  remembering: { kind: "Mentalibra" },
  doing: { kind: "Other", value: "Alex" },
  person_names: [],
  open_task_count: 0,
  has_conflict: false,
  offer: null,
  has_later_offer: false,
});

const offer = (changes: Partial<OfferSummary>): OfferSummary => ({
  offer_id: "o",
  kind: "OfferedToMe",
  parts: ["Remembering", "Doing"],
  other_name: "Alex",
  note: "",
  refusal: null,
  is_unanswered: false,
  ...changes,
});

describe("newResponsibility", () => {
  it("begins with whoever creates it", () => {
    const me = { person_id: "a", name: "Sam", is_member: true, is_me: true };
    const { remembering, doing } = newResponsibility([me]);
    expect([remembering, doing]).toEqual([
      { kind: "Member", value: "a" },
      { kind: "Member", value: "a" },
    ]);
    expect(newResponsibility([]).doing).toEqual({ kind: "Nobody" });
  });
});

describe("listOnce", () => {
  it("has each one once by title", () => {
    const groups = [
      { kind: { kind: "Open" as const }, rows: [row("Shoes"), row("Car")] },
      { kind: { kind: "Trash" as const }, rows: [row("Shoes")] },
    ];
    expect(listOnce(groups).map(({ title }) => title)).toEqual([
      "Car",
      "Shoes",
    ]);
  });
});

describe("listParts", () => {
  it("has each choice of parts once", () => {
    const choice = (parts: HandOverChoice["parts"]): HandOverChoice => ({
      parts,
      to: { kind: "Nobody" },
      to_name: { kind: "Nobody" },
      asked_name: null,
    });
    const choices = [choice(["Remembering"]), choice(["Doing"])];
    expect(listParts([...choices, choice(["Doing"])])).toEqual([
      ["Remembering"],
      ["Doing"],
    ]);
  });
});

describe("texts", () => {
  it("name who takes care", () => {
    expect(ownersText("de", row("Shoes"))).toBe(
      "Mentalibra denkt daran · Alex erledigt es",
    );
    const mine = { kind: "Does", value: { kind: "Me" } } as const;
    expect(groupText("en", mine)).toBe("You do it");
    expect(groupText("en", { kind: "Open" })).toBe("Still open");
  });

  it("say what an offer is about", () => {
    const asked = offer({});
    expect(offerText("en", asked)).toBe(
      "Alex asks whether you would take this on: Remembering it and doing it",
    );
    const left = offer({ kind: "WaitingForOther", other_name: null });
    expect(offerText("en", left)).toContain("Somebody");
    const declined = { kind: "WaitingForOther", refusal: "" } as const;
    expect(offerText("de", offer(declined))).toContain("sagt gerade nein");
  });

  it("say that an answer is missing", () => {
    const waiting = offer({ kind: "WaitingForOther", is_unanswered: true });
    expect(offerText("en", waiting)).toContain("No answer yet");
  });

  it("take a name as it is", () => {
    const odd = offer({ other_name: "$& {parts}", parts: ["Doing"] });
    expect(offerText("en", odd)).toContain("$& ");
  });
});

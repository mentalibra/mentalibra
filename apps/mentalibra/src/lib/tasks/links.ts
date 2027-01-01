/** Finds what can be opened in notes. */

export type NotePart = {
  text: string;
  /** The whole address. Null if it is only text. */
  address: string | null;
};

/** Nothing else is ever opened: other schemes start apps or run scripts. */
const LINK = /\bhttps?:\/\/[^\s<>"“”„]+/giu;

/** What ends the sentence and not the link. */
const AFTER_LINK = /[.,;:!?'’*_]+$/u;

/** A bracket that begins before the link also ends after it. */
function trimLink(link: string): string {
  const trimmed = link.replace(AFTER_LINK, "");
  const count = (character: string) => trimmed.split(character).length;
  const isOpen =
    (trimmed.endsWith(")") && count(")") > count("(")) ||
    (trimmed.endsWith("]") && count("]") > count("["));
  return isOpen ? trimLink(trimmed.slice(0, -1)) : trimmed;
}

/** As the browser would open it, with foreign letters made visible. */
function readAddress(link: string): string | null {
  const address = URL.parse(link);
  const isWeb = address && ["http:", "https:"].includes(address.protocol);
  return isWeb ? address.href : null;
}

/** All of the text in order, split where links begin and end. */
export function splitNotes(notes: string): NotePart[] {
  const parts: NotePart[] = [];
  let end = 0;
  for (const { 0: match, index } of notes.matchAll(LINK)) {
    const text = trimLink(match);
    const address = readAddress(text);
    if (address === null) continue;
    if (index > end) {
      parts.push({ text: notes.slice(end, index), address: null });
    }
    parts.push({ text, address });
    end = index + text.length;
  }
  if (end < notes.length) parts.push({ text: notes.slice(end), address: null });
  return parts;
}

/** Whom it really belongs to: the rest of an address can pretend anything. */
export const hostOf = (address: string) => new URL(address).host;

// How judgments and laws are cited.

import { toNepaliDigits } from "./nepali.ts";
import { plainNumber, t } from "./strings.ts";

interface Named {
  number: number | null;
  year: number | null;
  issue: string;
  sides: [string, string];
  subject?: string;
}
export type Style = "ne" | "en";

/** ने.का.प. २०७२, अङ्क ५, निर्णय नं. ९४०८ */
export function reference(c: Omit<Named, "sides">, style: Style = "ne"): string {
  if (style === "en")
    return [c.year && `NKP ${c.year}`, c.issue && `Issue ${c.issue}`, c.number && `Decision No. ${c.number}`]
      .filter(Boolean)
      .join(", ");
  return [
    c.year && `ने.का.प. ${toNepaliDigits(c.year)}`,
    c.issue && `अङ्क ${toNepaliDigits(c.issue)}`,
    c.number && `निर्णय नं. ${toNepaliDigits(c.number)}`,
  ]
    .filter(Boolean)
    .join(", ");
}

export const parties = (c: Named, style: Style = "ne") => {
  const joined = c.sides.filter(Boolean).join(style === "ne" ? " विरुद्ध " : " v. ");
  return joined || c.subject?.trim() || reference(c, style);
};

export function citation(c: Named, pin?: number | null, style: Style = "ne"): string {
  const ref = reference(c, style);
  const at = pin ? (style === "ne" ? `, प्रकरण नं. ${toNepaliDigits(pin)}` : `, para ${pin}`) : "";
  const who = c.sides.filter(Boolean).join(style === "ne" ? " विरुद्ध " : " v. ");
  return who ? `${who}, ${ref}${at}` : `${ref}${at}`;
}

export const lawName = (l: { title: string; year: number | null }) =>
  l.year ? `${l.title}, ${toNepaliDigits(l.year)}` : l.title;
export const isConstitution = (l: { title: string }) => /संविधान/.test(l.title) && !/ऐन|नियम/.test(l.title);
export const sectionName = (l: { title: string }, no: string) =>
  t(isConstitution(l) ? "article" : "section", { n: plainNumber(no) });

/** A match with whole words either side of it. */
export function around(text: string, start: number, stop: number, room = 90) {
  const from = start <= room ? 0 : start - room - /\S*$/.exec(text.slice(0, start - room))![0].length;
  const to = stop + room >= text.length ? text.length : stop + room + text.slice(stop + room).search(/\s|$/);
  const lead = from ? "… " : "";
  return {
    text: lead + text.slice(from, to) + (to < text.length ? " …" : ""),
    start: start - from + lead.length,
    stop: stop - from + lead.length,
  };
}

// Bikram Sambat. Month lengths follow the published calendar; there is no formula.

import calendar from "../engine/data/calendar.txt?raw";

const YEARS = calendar
  .trim()
  .split("\n")
  .filter((l) => !l.startsWith("#"))
  .map((l) => l.split(" ").map(Number).slice(1));
const START = Date.UTC(1943, 3, 14); // 1 Baisakh 2000
export const FIRST = 2000;
export const LAST = FIRST + YEARS.length - 1;
const DAY = 86_400_000;

export interface Bs {
  y: number;
  m: number;
  d: number;
}

export function valid({ y, m, d }: Bs): boolean {
  const days = YEARS[y - FIRST]?.[m - 1];
  return days !== undefined && d >= 1 && d <= days;
}

/** Days since 1 Baisakh 2000. */
const ordinal = ({ y, m, d }: Bs) =>
  [...YEARS.slice(0, y - FIRST).flat(), ...YEARS[y - FIRST]!.slice(0, m - 1)].reduce((a, b) => a + b, d - 1);
function fromOrdinal(n: number): Bs | null {
  if (n < 0) return null;
  for (const [y, months] of YEARS.entries()) {
    for (const [m, days] of months.entries()) {
      if (n < days) return { y: y + FIRST, m: m + 1, d: n + 1 };
      n -= days;
    }
  }
  return null;
}

export const toAd = (date: Bs): Date | null => (valid(date) ? new Date(START + ordinal(date) * DAY) : null);
/** From the date in UTC. */
export const toBs = (date: Date): Bs | null => fromOrdinal(Math.floor((date.getTime() - START) / DAY));
export const addDays = (date: Bs, days: number): Bs | null => (valid(date) ? fromOrdinal(ordinal(date) + days) : null);

// Each year's calendar is settled only the year before. A month is never shorter than this.
const SHORTEST = [30, 31, 31, 31, 31, 30, 29, 29, 29, 29, 29, 30];

/** Same day of the month n months on, or the last day if that month is shorter. */
export function addMonths(date: Bs, months: number): Bs {
  const total = date.y * 12 + date.m - 1 + months;
  const y = Math.floor(total / 12);
  const m = (total % 12) + 1;
  return { y, m, d: Math.min(date.d, YEARS[y - FIRST]?.[m - 1] ?? SHORTEST[m - 1]!) };
}

/** 0 is Sunday. null past the last settled calendar. */
export const weekday = (date: Bs): number | null => (valid(date) ? (ordinal(date) + 3) % 7 : null); // 14 April 1943 was a Wednesday

/** Reads 2081-01-04. */
export function parseBs(iso: string | null): Bs | null {
  const m = iso?.match(/^(\d+)-(\d+)-(\d+)$/);
  return m ? { y: +m[1]!, m: +m[2]!, d: +m[3]! } : null;
}

export type Unit = "day" | "month" | "year";
/** The last day of a limitation period: देवानी कार्यविधि संहिता s. 62. Days count from the day after; months and years go by the calendar. */
export const deadline = (from: Bs, amount: number, unit: Unit): Bs | null =>
  unit === "day" ? addDays(from, amount) : addMonths(from, amount * (unit === "year" ? 12 : 1));

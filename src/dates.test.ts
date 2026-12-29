import { expect, test } from "vitest";
import { addDays, addMonths, deadline, parseBs, toAd, toBs, valid, weekday } from "./dates.ts";

test.each([
  ["2081-01-01", "2024-04-13"],
  ["2082-01-01", "2025-04-14"],
  ["2083-01-01", "2026-04-14"],
  ["2072-06-03", "2015-09-20"], // the day the Constitution was promulgated
  ["2063-01-11", "2006-04-24"],
])("%s is %s", (bs, ad) => {
  const date = parseBs(bs)!;
  expect(toAd(date)!.toISOString().slice(0, 10)).toBe(ad);
  expect(toBs(new Date(ad))).toEqual(date);
});

test("counting days and months", () => {
  expect(addDays({ y: 2081, m: 1, d: 1 }, 35)).toEqual({ y: 2081, m: 2, d: 5 });
  expect(addMonths({ y: 2081, m: 11, d: 29 }, 3)).toEqual({ y: 2082, m: 2, d: 29 });
  expect(weekday({ y: 2072, m: 6, d: 3 })).toBe(0); // a Sunday
  expect(valid({ y: 2081, m: 13, d: 1 })).toBe(false);
});

test("limitation runs from the next day, and months are calendar months", () => {
  expect(deadline({ y: 2081, m: 1, d: 1 }, 35, "day")).toEqual({ y: 2081, m: 2, d: 5 });
  expect(deadline({ y: 2081, m: 1, d: 15 }, 6, "month")).toEqual({ y: 2081, m: 7, d: 15 });
  expect(deadline({ y: 2081, m: 1, d: 15 }, 2, "year")).toEqual({ y: 2083, m: 1, d: 15 });
});

// "इति संवत् २०६२ साल जेठ ३१ गते": Jestha 2062 had no 32nd day.
test("Jestha 2062 is 31 days", () =>
  expect([valid({ y: 2062, m: 2, d: 31 }), valid({ y: 2062, m: 2, d: 32 })]).toEqual([true, false]));

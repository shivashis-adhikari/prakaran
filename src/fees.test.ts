import { expect, test } from "vitest";
import { courtFee } from "./fees.ts";

test.each([
  [20_000, 500],
  [25_000, 500],
  [50_000, 1_750],
  [100_000, 3_500],
  [500_000, 11_500],
  [2_500_000, 41_500],
  [10_000_000, 116_500],
])("the fee on a claim of %i is %i", (claim, fee) => expect(courtFee(claim).filing).toBe(fee));

test("an appeal costs 15 percent of the filing fee and a review 10", () => {
  expect(courtFee(100_000, "appeal").later).toBe(525);
  expect(courtFee(100_000, "review").later).toBe(350);
});

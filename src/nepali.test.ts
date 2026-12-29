import { expect, test } from "vitest";
import { loose } from "./nepali.ts";

test.each([
  ["नजीर", "यो नजिर हो"],
  ["संबन्ध", "सम्बन्ध विच्छेद"],
  ["वहस", "बहस जिकिर"],
  ["दर्ता बदर", "दर्ता  वदर"],
  ["s. 3(1)", "under s. 3(1)"],
])("%s is found in %s", (q, text) => expect(text.search(loose(q))).toBeGreaterThanOrEqual(0));
test("and other words are not", () => expect("नजर".search(loose("नजिर"))).toBe(-1));

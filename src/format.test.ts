import { expect, it } from "vitest";
import { around, citation, isConstitution, parties, reference, sectionName } from "./format.ts";
import { setLanguage } from "./strings.ts";

it("cuts excerpts between words", () => {
  const text = "प्रत्यर्थीको जिकिर दूषित दर्ता बदर गर्न हदम्याद नलाग्ने देखिन्छ";
  const start = text.indexOf("दर्ता");
  const stop = start + "दर्ता बदर".length;
  for (const room of [0, 3, 9, 14, 200]) {
    const x = around(text, start, stop, room);
    expect(x.text.slice(x.start, x.stop)).toBe("दर्ता बदर");
    for (const w of x.text.split(" ")) expect(["…", ...text.split(" ")]).toContain(w);
  }
  expect(around(text, start, stop, 200).text).toBe(text);
});

it("handles missing year or empty party names cleanly", () => {
  expect(reference({ number: 9408, year: null, issue: "" }, "en")).toBe("Decision No. 9408");
  expect(reference({ number: 9408, year: null, issue: "" }, "ne")).toBe("निर्णय नं. ९४०८");
  const empty = { number: 9408, year: 2072, issue: "5", sides: ["", ""] as [string, string], subject: "उत्प्रेषण" };
  expect(parties(empty, "ne")).toBe("उत्प्रेषण");
  expect(citation(empty, 4, "ne")).toBe("ने.का.प. २०७२, अङ्क ५, निर्णय नं. ९४०८, प्रकरण नं. ४");
  expect(citation(empty, 4, "en")).toBe("NKP 2072, Issue 5, Decision No. 9408, para 4");
});

it("distinguishes Constitution articles from Act sections", () => {
  expect(isConstitution({ title: "नेपालको संविधान" })).toBe(true);
  expect(isConstitution({ title: "संविधान सभा सदस्य निर्वाचन ऐन" })).toBe(false);
  setLanguage("en");
  expect(sectionName({ title: "नेपालको संविधान" }, "133")).toBe("art. 133");
  expect(sectionName({ title: "संविधान सभा सदस्य निर्वाचन ऐन" }, "5")).toBe("s. 5");
  setLanguage("ne");
  expect(sectionName({ title: "नेपालको संविधान" }, "133")).toBe("धारा १३३");
  expect(sectionName({ title: "प्रमाण ऐन" }, "9")).toBe("दफा ९");
  setLanguage("en");
});

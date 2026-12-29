// Court fees under मुलुकी देवानी कार्यविधि संहिता, २०७४, sections 69, 70, 73 and 74.

/** Section 69: [up to, percent]. The first 25,000 is a flat 500. */
const BANDS: [upTo: number, percent: number][] = [
  [50_000, 5],
  [100_000, 3.5],
  [500_000, 2],
  [2_500_000, 1.5],
  [Infinity, 1],
];
const FLAT = 500;

export type Stage = "filing" | "appeal" | "review";

export interface Fee {
  rows: { from: number; to: number; percent: number | null; amount: number }[];
  filing: number;
  /** Due on appeal, 15% of the filing fee (section 73), or on review or revision, 10% (section 74). */
  later: number;
}

export function courtFee(claim: number, stage: Stage = "filing"): Fee {
  const rows: Fee["rows"] = [{ from: 0, to: Math.min(claim, 25_000), percent: null, amount: FLAT }];
  let from = 25_000;
  for (const [upTo, percent] of BANDS) {
    if (claim <= from) break;
    const to = Math.min(claim, upTo);
    rows.push({ from, to, percent, amount: ((to - from) * percent) / 100 });
    from = upTo;
  }
  const filing = rows.reduce((s, r) => s + r.amount, 0);
  return { rows, filing, later: stage === "appeal" ? filing * 0.15 : stage === "review" ? filing * 0.1 : 0 };
}

/** Section 70: suits charged one sum whatever the property is worth. */
export const FIXED: { amount: number; section: string; kinds: string[] }[] = [
  {
    amount: 500,
    section: "७०(१)",
    kinds: [
      "जग्गा दर्ता, नामसारी वा त्यसको बदर",
      "रसिद तथा भरपाई",
      "लिखत, भाखापत्र, जमानीपत्र, कबुलियत फट्टा",
      "घर वा जग्गाबाट उठाउने",
      "बाँध, पैनी वा कुलो",
      "निकास, झ्याल, ढोका, कौशी",
      "निषेधाज्ञा वा आदेशात्मक आदेश",
      "सक्षमता निर्धारण",
      "सम्बन्ध विच्छेद",
      "नाता कायम",
      "मृत्युको न्यायिक घोषणा",
      "दामासाही",
      "गुठी सञ्चालक नियुक्ति वा बदर",
      "संरक्षक नियुक्ति वा बदर",
      "माथवर नियुक्ति वा बदर",
      "फलोपभोग",
      "सुविधाभार",
    ],
  },
  { amount: 1000, section: "७०(२)", kinds: ["अंश", "लिखत वा कागज बदर"] },
  { amount: 1000, section: "७१(२)", kinds: ["बिगो नखुलेको अन्य मुद्दा"] },
  { amount: 2500, section: "७०(३)", kinds: ["बिगो नखुलेको करारको विवाद"] },
];

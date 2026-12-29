import { parseBs, toBs } from "./dates.ts";
import { toNepaliDigits } from "./nepali.ts";
import type { Finding } from "./types.ts";

export type Language = "en" | "ne";

const S = {
  // navigation
  research: ["Research", "अनुसन्धान"],
  new: ["New research", "नयाँ अनुसन्धान"],
  open: ["Search", "खोज"],
  decisions: ["Decisions", "नजिर"],
  laws: ["Laws", "कानून"],
  drafts: ["Drafts", "मस्यौदा"],
  tools: ["Tools", "औजार"],
  matters: ["Case files", "मुद्दा फाइल"],
  matter: ["Case file", "मुद्दा फाइल"],
  recent: ["Recent", "हालका"],
  settings: ["Settings", "सेटिङ"],
  back: ["Back", "पछाडि"],
  forward: ["Forward", "अगाडि"],
  close: ["Close", "बन्द"],
  more: ["More", "थप"],

  // actions
  copy: ["Copy", "कपी"],
  copied: ["Copied", "कपी भयो"],
  copyCite: ["Copy citation", "उद्धरण कपी"],
  copyWithCite: ["Copy with citation", "उद्धरणसहित कपी"],
  save: ["Save", "सुरक्षित"],
  saveTo: ["Save to", "यसमा राख्ने"],
  saved: ["Saved to {name}", "{name} मा राखियो"],
  remove: ["Remove", "हटाउने"],
  delete: ["Delete", "मेटाउने"],
  deleteMatter: ["Delete {name} and everything saved to it?", "{name} र यसमा राखिएका सबै मेटाउने?"],
  rename: ["Rename", "नाम बदल्ने"],
  moveTo: ["Move to", "सार्ने"],
  newMatter: ["New case file", "नयाँ फाइल"],
  savedItems: ["Items", "सामग्री"],
  export: ["Export", "निर्यात"],
  exported: ["Exported", "निर्यात भयो"],
  show: ["Show", "देखाउने"],
  expand: ["Full page", "पूरा खोल्ने"],
  website: ["nkp.gov.np", "nkp.gov.np"],
  pdf: ["Official PDF", "आधिकारिक PDF"],
  cancel: ["Cancel", "रद्द"],
  stop: ["Stop", "रोक्ने"],
  find: ["Find in text", "पाठमा खोज"],
  addNote: ["Add note", "टिपोट"],
  closeMatter: ["Close file", "फाइल बन्द गर्ने"],
  reopen: ["Reopen", "फेरि खोल्ने"],
  closed: ["Closed", "बन्द"],
  deleteThread: ["Delete this research?", "यो अनुसन्धान मेटाउने?"],
  deleteDraft: ["Delete this draft?", "यो मस्यौदा जाँच मेटाउने?"],
  notFound: ["Not found.", "भेटिएन ।"],
  sort: ["Sort", "क्रम"],
  kind: ["Kind", "प्रकार"],
  preamble: ["Preamble", "प्रस्तावना"],

  // research
  ask: ["Question or decision number", "प्रश्न वा नजिर नम्बर"],
  followUp: ["Follow-up question", "थप प्रश्न"],
  searching: ["Searching", "खोज्दै"],
  reading: ["Reading {done} of {of}", "पढ्दै {done}/{of}"],
  checking: ["Checking for conflicts", "बाझिने नजिर हेर्दै"],
  writing: ["Writing", "लेख्दै"],
  searchedAs: ["Searched: {q}", "खोजिएको: {q}"],
  nothing: ["Nothing found.", "केही भेटिएन ।"],
  noAnswer: ["These sources don't answer the question directly.", "यी स्रोतले प्रश्नको सीधा उत्तर दिँदैनन् ।"],
  struck: ["{n} sentence removed", "{n} वाक्य हटाइयो"],
  struckMany: ["{n} sentences removed", "{n} वाक्य हटाइए"],
  why_uncited: ["no source", "स्रोत छैन"],
  why_citation: ["cites a case not in the sources", "स्रोतमा नभएको मुद्दा"],
  why_number: ["number not in the source", "स्रोतमा नभएको अङ्क"],
  why_quote: ["quoted words not in the source", "स्रोतमा नभएको उद्धृत अंश"],
  why_off_topic: ["source is about something else", "स्रोत अर्कै विषयको"],
  why_unsupported: ["source doesn't say this", "स्रोतले यसो भन्दैन"],
  why_overtaken: ["the section in force says otherwise", "हालको दफामा अर्कै व्यवस्था"],
  oldLaw: ["Old law", "पुरानो कानून"],
  appliedOld: ["Applied {law}, no longer in force", "{law} लागू भएको, हाल लागू छैन"],
  yes: ["Supports", "पक्षमा"],
  no: ["Against", "विपक्षमा"],
  conflicts: ["Conflicts", "बाझिएका"],
  opposed: ["{a} and {b} state opposite rules", "{a} र {b} का सिद्धान्त विपरीत छन्"],
  isOverruled: ["{a} was overruled by {by}", "{a} लाई {by} ले अमान्य गरेको"],
  isDoubted: ["{by} disagreed with {a}", "{a} सँग {by} असहमत"],
  isRepealed: ["{a} is no longer in force. In its place: {by}", "{a} अब लागू छैन, यसको सट्टा {by}"],

  // decisions
  searchDecisions: ["Words, number, party or judge", "शब्द, नम्बर, पक्ष वा न्यायाधीश"],
  number: ["No.", "नि.नं."],
  results: ["{n} decisions", "{n} नजिर"],
  result: ["1 decision", "१ नजिर"],
  bench: ["Bench", "इजलास"],
  field: ["Type", "प्रकार"],
  inYear: ["Year", "साल"],
  years: ["Years", "वर्ष"],
  judge: ["Judge", "न्यायाधीश"],
  from: ["From", "देखि"],
  to: ["To", "सम्म"],
  sort_relevance: ["Relevance", "सान्दर्भिक"],
  sort_newest: ["Newest", "नयाँ"],
  sort_cited: ["Most cited", "धेरै उद्धृत"],
  clear: ["Clear", "हटाउने"],
  loadMore: ["More", "थप"],
  alsoSearched: ["Also: {list}", "यो पनि: {list}"],
  single: ["Single bench", "एकल इजलास"],
  joint: ["Joint bench", "संयुक्त इजलास"],
  full: ["Full bench", "पूर्ण इजलास"],
  larger: ["Larger full bench", "बृहत् पूर्ण इजलास"],
  special: ["Special bench", "विशेष इजलास"],
  constitutional: ["Constitutional bench", "संवैधानिक इजलास"],
  writ: ["Writ", "रिट"],
  civil: ["Civil", "देवानी"],
  criminal: ["Criminal", "फौजदारी"],
  revenue: ["Revenue", "राजस्व"],

  // reader
  text: ["Text", "पाठ"],
  headnotes: ["Headnotes", "प्रतिपादित सिद्धान्त"],
  citedBy: ["Cited by", "उद्धृत गर्ने"],
  cites: ["Cites", "उद्धृत नजिर"],
  head: ["", ""],
  facts: ["Facts and arguments", "तथ्य र जिकिर"],
  reasoning: ["Decision", "ठहर"],
  separate: ["Separate opinion", "छुट्टै राय"],
  close_part: ["", ""],
  notCited: ["Not cited in the library.", "उद्धृत भएको भेटिएन ।"],
  noCites: ["Cites no reported decision.", "कुनै नजिर उद्धृत छैन ।"],
  repaired: ["Broken characters in the official text were corrected.", "आधिकारिक पाठका बिग्रेका अक्षर मिलाइएका छन् ।"],
  overruled: ["Overruled", "अमान्य"],
  disagreed: ["Doubted", "असहमति"],
  referred: ["Referred to a full bench", "पूर्ण इजलासमा पठाइएको"],
  distinguished: ["Distinguished", "फरक"],
  followed: ["Followed", "अनुसरण"],
  cited: ["Cited", "उद्धृत"],
  argued: ["Argued by a party", "पक्षको जिकिर"],
  para: ["para {n}", "प्र.नं. {n}"],

  // laws
  searchLaws: ["Act, or words in a section", "ऐन वा दफाका शब्द"],
  act: ["Acts", "ऐन"],
  rule: ["Rules", "नियमावली"],
  old: ["No text", "पाठ नभएका"],
  repealed: ["Not in force", "लागू छैन"],
  repealedBy: ["Repealed by {by}", "{by} द्वारा खारेज"],
  replacedBy: ["Replaced by {by}", "यसको सट्टा अहिले {by} लागू"],
  sections: ["Sections", "दफा"],
  section: ["s. {n}", "दफा {n}"],
  article: ["art. {n}", "धारा {n}"],
  applied: ["{n} decisions", "{n} नजिर"],
  appliedTitle: ["Decisions on {s}", "{s} सम्बन्धी नजिर"],
  noText: ["No text in the library.", "पाठ उपलब्ध छैन ।"],
  amendedTo: ["Amended to {date}", "{date} सम्म संशोधित"],
  doubtful: ["Some characters may be wrong. Check the official PDF.", "केही अक्षर गलत हुन सक्छन् । आधिकारिक PDF हेर्नुहोस् ।"],
  schedules: ["Schedules", "अनुसूची"],
  contents: ["Contents", "विषयसूची"],

  // drafts
  drop: ["Word, PDF or text file", "Word, PDF वा text फाइल"],
  choose: ["Choose file", "फाइल छान्ने"],
  paste: ["Or paste text", "वा पाठ टाँस्नुहोस्"],
  date: ["Date", "मिति"],
  check: ["Check", "जाँच्ने"],
  recheck: ["Check again", "फेरि जाँच्ने"],
  noCitations: ["No citations found.", "कुनै उद्धरण भेटिएन ।"],
  citations: ["Citations", "उद्धरण"],
  problems: ["Problems", "समस्या"],
  all: ["All", "सबै"],
  nearest: ["Nearest passage", "नजिकको अंश"],
  fits: ["Could be any of", "यीमध्ये कुनै"],

  // tools
  limitation: ["Limitation", "हदम्याद"],
  courtFee: ["Court fee", "अदालती शुल्क"],
  dates: ["Dates", "मिति"],
  preeti: ["Preeti", "प्रीति"],
  quotation: ["Find quotation", "उद्धृत अंश खोज"],
  lastDay: ["Last day", "अन्तिम दिन"],
  startDate: ["Start date", "सुरु मिति"],
  subject: ["Subject", "विषय"],
  day: ["days", "दिन"],
  month: ["months", "महिना"],
  year: ["years", "वर्ष"],
  noLimit: ["No time limit", "हदम्याद नलाग्ने"],
  claim: ["Amount claimed", "बिगो"],
  filing: ["Filing", "फिराद"],
  appeal: ["Appeal", "पुनरावेदन"],
  review: ["Review", "पुनरावलोकन / दोहोर्‍याउने"],
  first: ["First {n}", "पहिलो {n}"],
  next: ["{a} to {b}", "{a} देखि {b}"],
  filingFee: ["Filing fee", "फिराद दर्ता शुल्क"],
  appealFee: ["On appeal, 15% of that (s. 73)", "पुनरावेदनमा, त्यसको १५% (दफा ७३)"],
  reviewFee: ["On review, 10% of that (s. 74)", "पुनरावलोकनमा, त्यसको १०% (दफा ७४)"],
  holiday: [
    "If the last day is a public holiday, file the day court reopens (Civil Procedure Code, s. 51).",
    "अन्तिम दिन सार्वजनिक बिदा परे अदालत खुलेको दिन दर्ता गर्नुहोस् (देवानी कार्यविधि संहिता, दफा ५१) ।",
  ],
  latin: ["Preeti has no English letters.", "प्रीतिमा अङ्ग्रेजी अक्षर हुँदैन ।"],
  fixedFees: ["Fixed fees", "एकमुष्ट शुल्क"],
  bs: ["BS", "वि.सं."],
  ad: ["AD", "ई.सं."],
  daysLater: ["Add days", "दिन थप्ने"],
  pasteQuote: ["Quoted words", "उद्धृत शब्द"],
  exact: ["Exact", "हुबहु"],
  spelling: ["Spelling differs", "हिज्जे फरक"],
  changed: ["Words differ", "शब्द फरक"],

  // settings
  general: ["General", "सामान्य"],
  language: ["Language", "भाषा"],
  theme: ["Theme", "रूप"],
  light: ["Light", "उज्यालो"],
  dark: ["Dark", "अँध्यारो"],
  system: ["System", "सिस्टम"],
  citeStyle: ["Citation style", "उद्धरण शैली"],
  textSize: ["Text size", "अक्षरको आकार"],
  small: ["Small", "सानो"],
  medium: ["Medium", "मध्यम"],
  large: ["Large", "ठूलो"],
  largest: ["Largest", "सबैभन्दा ठूलो"],
  answers: ["Written answers (AI)", "लिखित उत्तर (AI)"],
  model: ["Model", "मोडेल"],
  provider: ["Service", "सेवा"],
  none: ["None", "छैन"],
  custom: ["Other", "अन्य"],
  address: ["Address", "ठेगाना"],
  apiKey: ["API key", "API key"],
  keySaved: ["Saved", "राखिएको छ"],
  test: ["Test", "जाँच्ने"],
  works: ["Connected", "जोडियो"],
  library: ["Library", "पुस्तकालय"],
  libraryCount: ["{d} decisions, {l} laws, {from}–{to}", "{d} नजिर, {l} कानून, {from}–{to}"],
  update: ["Check for new decisions", "नयाँ नजिर हेर्ने"],
  updating: ["Downloading {n}", "{n} डाउनलोड"],
  updated: ["{n} added", "{n} थपिए"],
  upToDate: ["Up to date", "अद्यावधिक छ"],
  version: ["Version", "संस्करण"],

  // errors
  e_key: ["The API key was rejected.", "API key मिलेन ।"],
  e_credit: ["The AI account is out of credit.", "AI खातामा रकम छैन ।"],
  e_busy: ["The AI service is busy. Try again shortly.", "AI सेवा व्यस्त छ । केही बेरमा प्रयास गर्नुहोस् ।"],
  e_offline: ["Couldn't reach the AI service.", "AI सेवासँग सम्पर्क भएन ।"],
  e_missing: ["The service has no model by that name.", "त्यो नामको मोडेल छैन ।"],
  e_refused: ["The AI service rejected the request.", "AI सेवाले अनुरोध अस्वीकार गर्‍यो ।"],
  e_address: ["The address must start with https:// or be local.", "ठेगाना https:// वा स्थानीय हुनुपर्छ ।"],
  e_gone: ["The file has been moved or deleted.", "फाइल सारिएको वा मेटाइएको छ ।"],
  e_other: ["Something went wrong.", "समस्या आयो ।"],
  e_type: ["Only .docx, .pdf and .txt files can be read.", ".docx, .pdf र .txt फाइल मात्र पढिन्छ ।"],
  e_doc: ["Save the .doc file as .docx first.", ".doc लाई .docx मा सेभ गर्नुहोस् ।"],
  e_long: ["The PDF has more than 400 pages.", "PDF मा ४०० भन्दा बढी पृष्ठ छन् ।"],
  e_size: ["The file is over 60 MB.", "फाइल ६० MB भन्दा ठूलो छ ।"],
  e_empty: ["No text in this file. A scan needs OCR first.", "फाइलमा पाठ छैन । स्क्यान भए पहिले OCR गर्नुहोस् ।"],
  e_damaged: [
    "This PDF can't be read fully, so citations may be missing. Check the Word file instead.",
    "यो PDF पूरा पढिएन, केही उद्धरण छुटेका हुन सक्छन् । Word फाइल जाँच्नुहोस् ।",
  ],
  e_broken: ["The file is damaged.", "फाइल बिग्रिएको छ ।"],
  e_network: ["Couldn't reach nkp.gov.np.", "nkp.gov.np सँग सम्पर्क भएन ।"],
} satisfies Record<string, [string, string]>;
export type Key = keyof typeof S;

let language: Language = "en";
export const setLanguage = (l: Language) => (language = l);
export const lang = () => language;

type Values = Record<string, string | number | null | undefined>;
export const n = (v: string | number | null | undefined) =>
  language === "ne"
    ? toNepaliDigits(typeof v === "number" ? v.toLocaleString("en-IN") : (v ?? ""))
    : typeof v === "number"
      ? v.toLocaleString("en-IN")
      : (v ?? "");
export const plainNumber = (v: string | number | null | undefined) =>
  language === "ne" ? toNepaliDigits(v ?? "") : String(v ?? "");
export function t(key: Key, values: Values = {}): string {
  return S[key][language === "ne" ? 1 : 0].replace(/\{(\w+)\}/g, (_, k: string) =>
    typeof values[k] === "number" ? n(values[k]) : String(values[k] ?? ""),
  );
}
export const has = (key: string): key is Key => key in S;
/** A word from a small fixed list, such as a bench or a treatment. */
export const label = (key: string | null | undefined) => (key && has(key) ? t(key) : "");
export const problem = (code: string) => t(has(`e_${code}`) ? (`e_${code}` as Key) : "e_other");

const MONTHS_NE = ["वैशाख", "जेठ", "असार", "साउन", "भदौ", "असोज", "कात्तिक", "मंसिर", "पुस", "माघ", "फागुन", "चैत"];
const MONTHS_EN = [
  "Baisakh",
  "Jestha",
  "Asar",
  "Saun",
  "Bhadau",
  "Asoj",
  "Kartik",
  "Mangsir",
  "Pus",
  "Magh",
  "Fagun",
  "Chait",
];
const DAYS_NE = ["आइतबार", "सोमबार", "मङ्गलबार", "बुधबार", "बिहीबार", "शुक्रबार", "शनिबार"];
const DAYS_EN = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
export const dayNames = () => (language === "ne" ? DAYS_NE : DAYS_EN);
export const monthNames = () => (language === "ne" ? MONTHS_NE : MONTHS_EN);
export function date(iso: string | null): string {
  const d = parseBs(iso);
  return d
    ? language === "ne"
      ? `${toNepaliDigits(d.y)} ${MONTHS_NE[d.m - 1]} ${toNepaliDigits(d.d)}`
      : `${d.d} ${MONTHS_EN[d.m - 1]} ${d.y}`
    : "";
}

/** The day something was done here: "9 Pus". */
export function day(at: string | number): string {
  const x = new Date(at);
  const d = toBs(new Date(Date.UTC(x.getFullYear(), x.getMonth(), x.getDate())));
  if (!d) return x.toLocaleDateString(language === "ne" ? "ne-NP" : "en-GB", { day: "numeric", month: "short" });
  return language === "ne" ? `${MONTHS_NE[d.m - 1]} ${toNepaliDigits(d.d)}` : `${d.d} ${MONTHS_EN[d.m - 1]}`;
}

/** One line for each finding in a draft report. */
export function finding(f: Finding): string {
  const v = f.values;
  const num = (k: string) => {
    const x = v[k];
    return plainNumber(typeof x === "boolean" ? "" : x);
  };
  const art = v.article === true;
  const unitEn = art ? "art." : "s.";
  const unitNe = art ? "धारा" : "दफा";
  const byEn = f.by
    ? [
        f.by.number ? String(f.by.number) : "",
        f.by.year ? `(${f.by.year}${f.by.bench ? `, ${label(f.by.bench)}` : ""})` : "",
      ]
        .filter(Boolean)
        .join(" ")
    : "";
  const byNe = f.by
    ? [
        f.by.number ? `नि.नं. ${plainNumber(f.by.number)}` : "",
        f.by.year ? `(${plainNumber(f.by.year)}${f.by.bench ? `, ${label(f.by.bench)}` : ""})` : "",
      ]
        .filter(Boolean)
        .join(" ")
    : "";
  const en: Record<Finding["code"], string> = {
    missing: `No decision ${v.number} in the library.`,
    number_year: `Decision ${v.number} can't be from ${v.year}: that number belongs to ${v.actual}.`,
    too_new: `Decision ${v.number} is newer than the library, which ends at ${v.last}.`,
    year: `Decision ${v.number} was reported in ${v.actual}, not ${v.year}.`,
    issue: `The issue is ${v.actual}, not ${v.issue}.`,
    parties: `Different parties. This decision is ${v.actual}.${v.number ? ` Decision ${v.number} (${v.year}) has the parties named here.` : ""}`,
    pin: `No para ${v.pin}. The last is ${v.last}.`,
    overruled: `Overruled by ${byEn}.`,
    disagreed: `${byEn} disagreed with it.`,
    referred: `A bench doubted it and sent the point to the full bench in ${byEn}.`,
    distinguished: `Distinguished by ${byEn}.`,
    ambiguous: `Decision number ${v.number} was used more than once.`,
    no_number: "No decision number, so it can't be matched.",
    quote_exact: v.pin ? `Quotation matches para ${v.pin}.` : "Quotation matches.",
    quote_spelling: v.pin
      ? `Quotation matches para ${v.pin} apart from spelling.`
      : "Quotation matches apart from spelling.",
    quote_changed: v.pin ? `Quotation differs from para ${v.pin}.` : "Quotation differs from the text.",
    quote_missing: v.section
      ? v.actual
        ? `The quoted words are in ${unitEn} ${v.actual}, not ${unitEn} ${v.section}.`
        : `The quoted words aren't in ${unitEn} ${v.section} as it stands now.`
      : `The quoted words aren't in decision ${v.number}.`,
    quote_elsewhere: `The quoted words are from decision ${v.number} (${v.year})${v.pin ? `, para ${v.pin}` : ""}.`,
    quote_argument: "The quoted words are from the facts or a party's argument, not the court's decision.",
    quote_separate: "The quoted words are from a separate opinion.",
    quote_pin: `The quoted words are in para ${v.actual}, not ${v.pin}.`,
    quote_source: `Quoted without a citation. From decision ${v.number}${v.pin ? `, para ${v.pin}` : ""}.`,
    law_unknown: "Not in the library.",
    law_year: `The library has this title from ${v.actual}, not ${v.year}.`,
    law_repealed: v.section ? `Repealed by ${v.by}, ${unitEn} ${v.section}.` : `Replaced by ${v.by}.`,
    section_missing: `No ${unitEn} ${v.section}. The last is ${v.last}.`,
    section_changed: `Quotation differs from ${unitEn} ${v.section}.`,
    section_unread: `The library has no text for ${unitEn} ${v.section}.`,
  };
  if (language === "en") return en[f.code];
  const ne: Record<Finding["code"], string> = {
    missing: `नि.नं. ${num("number")} पुस्तकालयमा छैन ।`,
    number_year: `नि.नं. ${num("number")} ${num("year")} को हुन सक्दैन, त्यो नम्बर ${num("actual")} को हो ।`,
    too_new: `नि.नं. ${num("number")} पुस्तकालयभन्दा नयाँ छ (अन्तिम ${num("last")}) ।`,
    year: `नि.नं. ${num("number")} ${num("actual")} मा प्रकाशित हो, ${num("year")} मा होइन ।`,
    issue: `अङ्क ${num("actual")} हो, ${num("issue")} होइन ।`,
    parties: `पक्ष फरक छन् । यो नजिर ${v.actual} को हो ।${v.number ? ` यहाँ लेखिएका पक्षको नजिर नि.नं. ${num("number")} (${num("year")}) हो ।` : ""}`,
    pin: `प्रकरण ${num("pin")} छैन, अन्तिम ${num("last")} हो ।`,
    overruled: `${byNe} ले अमान्य गरेको ।`,
    disagreed: `${byNe} असहमत ।`,
    referred: `यसमा असहमत भई ${byNe} को पूर्ण इजलासमा पठाइएको ।`,
    distinguished: `${byNe} ले फरक मानेको ।`,
    ambiguous: `नि.नं. ${num("number")} एकभन्दा बढी नजिरको छ ।`,
    no_number: "निर्णय नम्बर नभएकोले मिलाउन सकिएन ।",
    quote_exact: v.pin ? `उद्धृत अंश प्रकरण ${num("pin")} सँग मिल्छ ।` : "उद्धृत अंश मिल्छ ।",
    quote_spelling: v.pin ? `हिज्जेबाहेक प्रकरण ${num("pin")} सँग मिल्छ ।` : "हिज्जेबाहेक मिल्छ ।",
    quote_changed: v.pin ? `उद्धृत अंश प्रकरण ${num("pin")} भन्दा फरक छ ।` : "उद्धृत अंश फरक छ ।",
    quote_missing: v.section
      ? v.actual
        ? `उद्धृत शब्द ${unitNe} ${num("actual")} का हुन्, ${unitNe} ${num("section")} का होइनन् ।`
        : `उद्धृत शब्द हालको ${unitNe} ${num("section")} मा छैनन् ।`
      : `उद्धृत शब्द नि.नं. ${num("number")} मा छैनन् ।`,
    quote_elsewhere: `उद्धृत शब्द नि.नं. ${num("number")} (${num("year")})${v.pin ? `, प्रकरण ${num("pin")}` : ""} का हुन् ।`,
    quote_argument: "उद्धृत अंश तथ्य वा पक्षको जिकिरबाट लिइएको छ, अदालतको ठहरबाट होइन ।",
    quote_separate: "उद्धृत अंश फरक रायको हो ।",
    quote_pin: `उद्धृत अंश प्रकरण ${num("actual")} मा छ, ${num("pin")} मा होइन ।`,
    quote_source: `उद्धरणबिनाको अंश । नि.नं. ${num("number")}${v.pin ? `, प्रकरण ${num("pin")}` : ""} बाट ।`,
    law_unknown: "पुस्तकालयमा छैन ।",
    law_year: `पुस्तकालयमा यो ${num("actual")} सालको छ, ${num("year")} को छैन ।`,
    law_repealed: v.section
      ? `${num("by")} को ${unitNe} ${num("section")} द्वारा खारेज ।`
      : `यसको सट्टा अहिले ${num("by")} लागू छ ।`,
    section_missing: `${unitNe} ${num("section")} छैन, अन्तिम ${num("last")} हो ।`,
    section_changed: `उद्धृत अंश ${unitNe} ${num("section")} भन्दा फरक छ ।`,
    section_unread: `${unitNe} ${num("section")} को पाठ पुस्तकालयमा छैन ।`,
  };
  return ne[f.code];
}

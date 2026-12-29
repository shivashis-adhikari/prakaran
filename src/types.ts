// What the engine sends. Kept in step with the structs in engine/src by hand. Offsets count UTF-16 units.

export type Mark = [start: number, stop: number];
export type Treatment = "overruled" | "disagreed" | "referred" | "distinguished" | "followed" | "cited" | "argued";
export type Part = "note" | "facts" | "reasoning" | "separate" | "close" | "head";

// library.rs

export interface Card {
  id: number;
  number: number | null;
  year: number | null;
  issue: string;
  month: string;
  decided: string | null;
  bench: string | null;
  field: string;
  subject: string;
  sides: [string, string];
  judges: string[];
  cited: number;
  trouble: Treatment | null;
}
export interface Passage {
  slot: Part;
  idx: number;
  n: number | null;
  text: string;
  marks: Mark[];
}
export interface Hit extends Card {
  passages: Passage[];
}
export interface Filters {
  bench?: string[];
  field?: string[];
  from?: number;
  to?: number;
  judge?: string;
  sort?: "relevance" | "newest" | "cited";
}
export interface Results {
  total: number;
  hits: Hit[];
  terms: { label: string; also: string[] }[];
  facets: { bench: Record<string, number>; field: Record<string, number> };
}
export interface Link {
  start: number;
  stop: number;
  kind: "decision" | "law";
  id: number | null;
  section?: string;
  treatment?: Treatment;
}
/** A later judgment, with the sentence in which it cites or applies something. */
export interface Citing extends Card {
  treatment: Treatment;
  para: number;
  n: number | null;
  sentence: string;
  marks: Mark[];
}
export interface FullDecision extends Card {
  volume?: number | null;
  caseNo?: string;
  repaired: boolean;
  headnotes: { pin?: number; text: string; links: Link[] }[];
  laws: { text: string; links: Link[] }[];
  paras: { n: number | null; part: Part; text: string; links: Link[] }[];
  cites: (Card & { treatment: Treatment; para: number })[];
  citedBy: Citing[];
  source: string;
}
export interface LawCard {
  id: number;
  title: string;
  year: number | null;
  kind: string | null;
  cited: number;
  hasText: boolean;
  repealed: { id: number; title: string; year: number | null; section: string | null } | null;
}
export interface Section {
  no: string;
  title: string;
  chapter: string;
  text: string;
  uses: number;
}
export interface FullLaw extends LawCard {
  page: string | null;
  certain: number;
  amended: string | null;
  preamble?: string;
  schedules: string;
  sections: Section[];
}
export interface SectionHit {
  law: LawCard;
  no: string;
  title: string;
  text: string;
  marks: Mark[];
}
export interface Stats {
  decisions: number;
  laws: number;
  from: number;
  to: number;
}

// align.rs

export interface Piece {
  op: "same" | "missing" | "added";
  text: string;
}
export interface Found {
  start: number;
  stop: number;
  match: "exact" | "spelling" | "changed";
  diff: Piece[];
}
export interface Traced {
  card: Card;
  slot: Part;
  idx: number;
  n: number | null;
  text: string;
  found: Found;
}

// limits.rs

export interface Limit {
  law: LawCard;
  no: string;
  chapter: string;
  text: string;
  at: Mark;
  amount: number;
  unit: "day" | "month" | "year" | "any";
}

// draft.rs

export type Level = "bad" | "warn" | "note" | "ok";
export type Counts = Record<Level, number>;
export type Code =
  | "missing"
  | "number_year"
  | "too_new"
  | "year"
  | "issue"
  | "parties"
  | "pin"
  | "overruled"
  | "disagreed"
  | "referred"
  | "distinguished"
  | "ambiguous"
  | "no_number"
  | "quote_exact"
  | "quote_spelling"
  | "quote_changed"
  | "quote_missing"
  | "quote_elsewhere"
  | "quote_argument"
  | "quote_separate"
  | "quote_pin"
  | "quote_source"
  | "law_unknown"
  | "law_year"
  | "law_repealed"
  | "section_missing"
  | "section_changed"
  | "section_unread";
export interface Finding {
  code: Code;
  level: Level;
  values: Record<string, string | number | boolean | null>;
  by?: Citing;
  source?: Omit<Traced, "card" | "slot"> & { card: Card | null; slot: Part | null };
}
export interface Checked {
  start: number;
  stop: number;
  text: string;
  level: Level;
  card?: Card;
  options?: Card[];
  law?: LawCard;
  section?: { no: string };
  quote?: { start: number; stop: number };
  quotes?: { start: number; stop: number }[];
  support?: Passage;
  findings: Finding[];
}
export interface Report {
  text: string;
  items: Checked[];
  counts: Counts;
  /** The file's text is scrambled, so citations may have been missed. */
  damaged: boolean;
}

// research.rs

export interface Line {
  text: string;
  cites: number[];
  /** Rests on law since replaced. */
  old?: boolean;
}
export interface Excerpt extends Passage {
  /** From 1. Statutes are numbered from 101. */
  n: number;
  pin: number | null;
  card: Card;
  stance: "yes" | "no" | "rule";
  bad: Citing | null;
  /** The law it applied, if that has since gone. `no`: only this section went. */
  old?: {
    title: string;
    year: number | null;
    no: string | null;
    by: { title: string; year: number | null } | null;
  } | null;
}
export interface Statute {
  n: number;
  law: number;
  title: string;
  year: number | null;
  no: string;
  heading: string;
  repealed: string | null;
}
export interface Conflict {
  kind: "overruled" | "disagreed" | "opposed" | "repealed";
  a: number;
  b?: number[];
  by?: Citing;
  note?: string;
}
export interface Answer {
  question: string;
  asked: string;
  lines: Line[];
  struck: (Line & { why: "uncited" | "number" | "quote" | "off_topic" | "unsupported" | "citation" | "overtaken" })[];
  excerpts: Excerpt[];
  statutes: Statute[];
  conflicts: Conflict[];
  model: { name: string; problem: string | null } | null;
  /** The lines leave the question itself open. */
  indirect?: boolean;
}
export interface Step {
  step: "search" | "read" | "check" | "write";
  done?: number;
  of?: number;
}

// user.rs

export interface Matter {
  id: number;
  name: string;
  note: string;
  closed: string | null;
  items: number;
}
export interface Thread {
  id: number;
  title: string;
  matter: number | null;
}
export interface Keep {
  matter: number | null;
  kind: "decision" | "section";
  ref: number;
  place: string;
  text: string;
  note: string;
}
export type Saved = Keep & { id: number };
export interface DraftInfo {
  id: number;
  title: string;
  matter: number | null;
  created: string;
  counts: Counts;
}
export interface Draft extends Omit<DraftInfo, "counts"> {
  path: string | null;
  report: Report;
}

/** A piece of text on a PDF page, as pdf.js finds it. */
export interface PdfPiece {
  text: string;
  font: string;
  y: number;
  end: boolean;
}

/** The calls in engine/src/app.rs. */
export interface Engine {
  stats(): Stats;
  search(q: string, filters: Filters, offset: number, limit: number): Results;
  direct(q: string): Card[];
  decision(id: number): FullDecision | null;
  judges(q: string): { key: string; name: string; n: number }[];
  laws(q: string): LawCard[];
  law(id: number): FullLaw | null;
  sections(q: string): SectionHit[];
  applying(law: number, section: string): Citing[];
  trace(quote: string): Traced[];
  limits(q: string): Limit[];
  preeti(text: string, back: boolean): string;
  recent(): Card[];

  ask(question: string, thread: number | null, matter: number | null): { thread: number };
  stop(): void;
  threads(): Thread[];
  thread(id: number): { id: number; answer: Answer }[];
  renameThread(id: number, title: string): void;
  moveThread(id: number, matter: number | null): void;
  deleteThread(id: number): void;

  matters(): Matter[];
  addMatter(name: string): number;
  editMatter(id: number, name: string, note: string): void;
  closeMatter(id: number, closed: boolean): void;
  deleteMatter(id: number): void;
  saved(matter: number): (Saved & { card: Card | null; law: Pick<LawCard, "id" | "title" | "year"> | null })[];
  savedFor(kind: Keep["kind"], id: number): Saved[];
  save(item: Keep): number;
  annotate(id: number, note: string): void;
  unsave(id: number): void;

  drafts(): DraftInfo[];
  draft(id: number): Draft | null;
  checkFile(path: string, pages: PdfPiece[][] | null, matter: number | null): number;
  checkText(text: string, matter: number | null): number;
  recheck(id: number, pages: PdfPiece[][] | null): void;
  moveDraft(id: number, matter: number | null): void;
  deleteDraft(id: number): void;

  saveAnswer(path: string, message: number): void;
  saveMatter(path: string, matter: number): void;
  saveReport(path: string, draft: number, wording: string[][]): void;

  settings(): Record<string, string>;
  set(key: string, value: string): void;
  models(url: string): string[];
  tryModel(): boolean;
  updateLibrary(): number;
}

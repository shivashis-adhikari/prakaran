import { useSyncExternalStore } from "react";
import { api, codeOf, on, shell } from "./api.ts";
import type { Style } from "./format.ts";
import { type Language, setLanguage, t } from "./strings.ts";
import type { Filters, LawCard, Matter, Step, Thread } from "./types.ts";

export type Route =
  | { view: "new"; matter?: number | null }
  | { view: "thread"; id: number }
  | { view: "decisions"; q: string; filters: Filters }
  | { view: "decision"; id: number; at?: Place }
  | { view: "laws"; q: string }
  | { view: "law"; id: number; no?: string }
  | { view: "drafts" }
  | { view: "draft"; id: number }
  | { view: "matters" }
  | { view: "matter"; id: number }
  | { view: "tools"; tool: Tool }
  | { view: "settings" };
export type Tool = "limitation" | "fee" | "dates" | "preeti" | "quotation";

/** Where to land in a judgment. */
export interface Place {
  slot?: string;
  idx?: number;
  find?: string;
  words?: string[];
}
export type Side =
  | { kind: "decision"; id: number; at?: Place }
  | { kind: "applying"; law: Pick<LawCard, "id" | "title" | "year">; no: string }
  | { kind: "section"; law: number; no: string };

export interface Prefs {
  language: Language;
  theme: "light" | "dark" | "system";
  style: Style;
  size: number;
  split: number; // share of the width the side panel takes
}
export interface PendingAsk {
  question: string;
  thread: number | null;
  matter: number | null;
  step: Step;
}
export interface UpdateState {
  busy: boolean;
  count: number;
  text: string;
  error: string;
}
interface State {
  past: Route[];
  route: Route;
  future: Route[];
  side: Side[];
  palette: boolean;
  toast: { text: string; path?: string; at: number } | null;
  prefs: Prefs;
  model: string;
  threads: Thread[];
  matters: Matter[];
  pending: PendingAsk | null;
  askError: string;
  threadSerial: number;
  draftBusy: boolean;
  updating: UpdateState;
}

const DEFAULT_PREFS: Prefs = {
  language: navigator.language.startsWith("ne") ? "ne" : "en",
  theme: "light",
  style: "ne",
  size: 17,
  split: 0.46,
};

let state: State = {
  past: [],
  route: { view: "new" },
  future: [],
  side: [],
  palette: false,
  toast: null,
  model: "",
  threads: [],
  matters: [],
  prefs: DEFAULT_PREFS,
  pending: null,
  askError: "",
  threadSerial: 0,
  draftBusy: false,
  updating: { busy: false, count: 0, text: "", error: "" },
};
const listeners = new Set<() => void>();
export function set(change: Partial<State>) {
  state = { ...state, ...change };
  for (const l of listeners) l();
}
const subscribe = (l: () => void) => (listeners.add(l), () => void listeners.delete(l));
export const useStore = <T>(pick: (s: State) => T): T => useSyncExternalStore(subscribe, () => pick(state));
export const get = () => state;

export function go(route: Route) {
  set({ past: [...state.past.slice(-40), state.route], route, future: [], side: [], palette: false });
}
/** Change where we are without adding a step to go back through. */
export const replace = (route: Route) => set({ route });
export function back() {
  const route = state.past.at(-1);
  if (route) set({ past: state.past.slice(0, -1), route, future: [state.route, ...state.future], side: [] });
}
export function forward() {
  const [route, ...future] = state.future;
  if (route) set({ past: [...state.past, state.route], route, future, side: [] });
}
export const peek = (side: Side) => set({ side: [...state.side.slice(-20), side] });
export const openDecision = (id: number, at?: Place) => peek({ kind: "decision", id, at });
export const sideBack = () => set({ side: state.side.slice(0, -1) });
export const sideClose = () => set({ side: [] });
export const closePalette = () => set({ palette: false });

let hide: ReturnType<typeof setTimeout>;
export function toast(text: string, path?: string) {
  set({ toast: { text, path, at: Date.now() } });
  clearTimeout(hide);
  hide = setTimeout(() => set({ toast: null }), path ? 6000 : 2200);
}

const dark = matchMedia("(prefers-color-scheme: dark)");
const applyTheme = () => {
  const { theme } = state.prefs;
  document.documentElement.dataset.theme = theme === "system" ? (dark.matches ? "dark" : "light") : theme;
};
dark.addEventListener("change", applyTheme);

export function setPrefs(change: Partial<Prefs>, persist = true) {
  const prefs = { ...state.prefs, ...change };
  setLanguage(prefs.language);
  document.documentElement.lang = prefs.language;
  document.documentElement.style.setProperty("--reading", `${prefs.size}px`);
  if (change.theme) shell.theme(prefs.theme);
  if (change.language) shell.language(prefs.language);
  set({ prefs });
  applyTheme();
  if (persist) void api.set("prefs", JSON.stringify(prefs)).catch(() => {});
}

export const refresh = async () => set({ threads: await api.threads(), matters: await api.matters() });
export const readModel = async () => {
  const s = await api.settings();
  set({ model: s.modelUrl && s.modelName ? s.modelName : "" });
};

let wired = false;
function wireEvents() {
  if (wired) return;
  wired = true;
  on("step", (step) => {
    if (state.pending) set({ pending: { ...state.pending, step } });
  });
  on("update", (count) => {
    if (state.updating.busy) set({ updating: { ...state.updating, count } });
  });
}

export async function startAsk(question: string, thread: number | null, matter: number | null = null) {
  wireEvents();
  set({ askError: "", pending: { question, thread, matter, step: { step: "search" } } });
  try {
    const r = await api.ask(question, thread, matter);
    await refresh();
    const now = state.route;
    // they may have gone elsewhere while waiting
    const stillHere = thread === null ? now.view === "new" : now.view === "thread" && now.id === thread;
    set({ pending: null, threadSerial: state.threadSerial + 1 });
    if (stillHere) go({ view: "thread", id: r.thread });
  } catch (e) {
    const code = codeOf(e);
    set({ pending: null, askError: code === "stopped" ? "" : code });
  }
}

export async function startUpdateLibrary() {
  if (state.updating.busy) return;
  wireEvents();
  set({ updating: { busy: true, count: 0, text: "", error: "" } });
  try {
    const added = await api.updateLibrary();
    set({ updating: { busy: false, count: 0, text: added ? t("updated", { n: added }) : t("upToDate"), error: "" } });
  } catch (e) {
    set({ updating: { busy: false, count: 0, text: "", error: codeOf(e) } });
  }
}

export async function start() {
  wireEvents();
  const s = await api.settings();
  let saved: Partial<Prefs> = {};
  if (s.prefs) {
    try {
      const parsed = JSON.parse(s.prefs);
      if (parsed && typeof parsed === "object") saved = parsed as Partial<Prefs>;
    } catch {
      saved = {};
    }
  }
  setPrefs({ ...DEFAULT_PREFS, ...saved }, false);
  await Promise.all([refresh(), readModel()]);
}

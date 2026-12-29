import { AlertTriangle, Bookmark, Check, ChevronDown, Copy, FolderPlus } from "lucide-react";
import {
  Component,
  type ComponentProps,
  type ComponentType,
  type ReactNode,
  type RefObject,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { api, codeOf, shell } from "./api.ts";
import { citation, reference } from "./format.ts";
import { get, refresh, toast, useStore } from "./store.ts";
import { label, n, plainNumber, problem, t } from "./strings.ts";
import type { Card, Keep, Mark, Treatment } from "./types.ts";

export type Icon = ComponentType<{ size?: number; strokeWidth?: number }>;

/** Runs a call when its inputs change and keeps the last answer on screen until the next one arrives. */
export function useLoad<T>(
  call: () => Promise<T>,
  inputs: unknown[],
): { data: T | null; error: string; reload: () => void } {
  const [state, setState] = useState<{ data: T | null; error: string }>({ data: null, error: "" });
  const [again, setAgain] = useState(0);
  useEffect(() => {
    let live = true;
    call().then(
      (data) => live && setState({ data, error: "" }),
      (e) => live && setState({ data: null, error: codeOf(e) }),
    );
    return () => void (live = false);
  }, [...inputs, again]);
  return { ...state, reload: useCallback(() => setAgain((x) => x + 1), []) };
}

export function useDebounced<T>(value: T, ms: number): T {
  const [late, setLate] = useState(value);
  useEffect(() => {
    const id = setTimeout(() => setLate(value), ms);
    return () => clearTimeout(id);
  }, [value, ms]);
  return late;
}

export function IconButton({
  icon: I,
  title,
  onClick,
  active,
  disabled,
}: {
  icon: Icon;
  title: string;
  onClick: () => void;
  active?: boolean;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className={`icon ${active ? "on" : ""}`}
      title={title}
      aria-label={title}
      disabled={disabled}
      onClick={onClick}
    >
      <I size={17} strokeWidth={1.75} />
    </button>
  );
}

/** A text field as tall as what's in it. */
export function Area({
  field,
  ...rest
}: ComponentProps<"textarea"> & { field?: RefObject<HTMLTextAreaElement | null> }) {
  const own = useRef<HTMLTextAreaElement>(null);
  const ref = field ?? own;
  useLayoutEffect(() => {
    if (CSS.supports("field-sizing", "content")) return; // styles.css does it
    ref.current!.style.height = "auto";
    ref.current!.style.height = `${ref.current!.scrollHeight + 2}px`;
  }, [rest.value]);
  return <textarea ref={ref} {...rest} />;
}

export function Menu({
  trigger,
  title,
  className = "icon",
  children,
  side = "end",
}: {
  trigger: ReactNode;
  title?: string;
  className?: string;
  children: ReactNode;
  side?: "start" | "end";
}) {
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  // CSS anchors would do this, but the webviews of 2024 don't have them
  const place = () => {
    const at = button.current!.getBoundingClientRect();
    const { offsetWidth: w, offsetHeight: h, style } = menu.current!;
    style.left = `${Math.max(8, Math.min(innerWidth - w - 8, side === "end" ? at.right - w : at.left))}px`;
    style.top = `${at.bottom + 4 + h < innerHeight - 8 ? at.bottom + 4 : Math.max(8, at.top - 4 - h)}px`;
  };
  useEffect(() => {
    const hide = (e: Event) => {
      if (!menu.current?.matches(":popover-open")) return;
      if (e.type === "scroll" && menu.current.contains(e.target as Node)) return;
      menu.current.hidePopover();
    };
    window.addEventListener("resize", hide);
    document.addEventListener("scroll", hide, true);
    return () => (window.removeEventListener("resize", hide), document.removeEventListener("scroll", hide, true));
  }, []);
  return (
    <>
      <button ref={button} type="button" className={className} popoverTarget={id} title={title} aria-label={title}>
        {trigger}
      </button>
      <div
        ref={menu}
        id={id}
        popover="auto"
        className="menu"
        onToggle={(e) => (e.newState === "open" ? place() : e.currentTarget.removeAttribute("style"))}
        onClick={(e) => (e.target as Element).closest("[data-close], .item") && e.currentTarget.hidePopover()}
      >
        {children}
      </div>
    </>
  );
}
export const Item = ({
  icon: I,
  children,
  onClick,
  danger,
  checked,
}: {
  icon?: Icon;
  children: ReactNode;
  onClick: () => void;
  danger?: boolean;
  checked?: boolean;
}) => (
  <button type="button" className={`item ${danger ? "danger" : ""}`} onClick={onClick}>
    {I && <I size={16} strokeWidth={1.75} />}
    <span>{children}</span>
    {checked && <Check size={15} />}
  </button>
);

export function Segments<T extends string>({
  value,
  options,
  onChange,
  name,
}: {
  value: T;
  options: [T, string][];
  onChange: (v: T) => void;
  name: string;
}) {
  return (
    <div className="segments" role="radiogroup" aria-label={name}>
      {options.map(([v, text]) => (
        <button type="button" key={v} role="radio" aria-checked={v === value} onClick={() => onChange(v)}>
          {text}
        </button>
      ))}
    </div>
  );
}

export function Tabs<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: [T, string, number?][];
  onChange: (v: T) => void;
}) {
  return (
    <div className="tabs" role="tablist">
      {options.map(([v, text, count]) => (
        <button type="button" key={v} role="tab" aria-selected={v === value} onClick={() => onChange(v)}>
          {text}
          {count ? <small>{n(count)}</small> : null}
        </button>
      ))}
    </div>
  );
}

export function Select({
  value,
  options,
  onChange,
  name,
}: {
  value: string;
  options: [string, string][];
  onChange: (v: string) => void;
  name: string;
}) {
  return (
    <span className="select">
      <select value={value} aria-label={name} onChange={(e) => onChange(e.target.value)}>
        {options.map(([v, text]) => (
          <option key={v} value={v}>
            {text}
          </option>
        ))}
      </select>
      <ChevronDown size={14} />
    </span>
  );
}

interface Span {
  start: number;
  stop: number;
  className?: string;
  onClick?: () => void;
  title?: string;
}
/** Text with overlapping highlights and links. */
export function Rich({ text, spans }: { text: string; spans: Span[] }) {
  const cuts = [...new Set([0, text.length, ...spans.flatMap((s) => [s.start, s.stop])])]
    .filter((c) => c >= 0 && c <= text.length)
    .sort((a, b) => a - b);
  return cuts.slice(0, -1).map((from, i) => {
    const piece = text.slice(from, cuts[i + 1]);
    const over = spans.filter((s) => s.start <= from && s.stop >= cuts[i + 1]!);
    if (!over.length) return piece;
    const className = over
      .map((s) => s.className)
      .filter(Boolean)
      .join(" ");
    const link = over.find((s) => s.onClick);
    return link ? (
      <a
        key={from}
        className={className}
        title={link.title}
        role="button"
        tabIndex={0}
        onClick={link.onClick}
        onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), link.onClick!())}
      >
        {piece}
      </a>
    ) : (
      <span key={from} className={className}>
        {piece}
      </span>
    );
  });
}
export const marked = (marks: Mark[], className = "hit"): Span[] =>
  marks.map(([start, stop]) => ({ start, stop, className }));

export function Treated({ kind }: { kind: Treatment | null }) {
  if (kind !== "overruled" && kind !== "disagreed") return null;
  return <span className={`tag ${kind === "overruled" ? "bad" : "warn"}`}>{label(kind)}</span>;
}

export const useStyle = () => useStore((s) => s.prefs.style);

export function Meta({ card, pin, cited = true }: { card: Card; pin?: number | null; cited?: boolean }) {
  const style = useStyle();
  return (
    <span className="meta">
      <span className="ref">{reference(card, style)}</span>
      {pin ? <span>{t("para", { n: plainNumber(pin) })}</span> : null}
      {card.bench && <span>{label(card.bench)}</span>}
      {cited && card.cited > 0 && (
        <span>
          {t("citedBy")} {n(card.cited)}
        </span>
      )}
      <Treated kind={card.trouble} />
    </span>
  );
}

export async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast(t("copied"));
  } catch (e) {
    toast(problem(codeOf(e)));
  }
}
export const copyCitation = (card: Card, pin?: number | null) => copy(citation(card, pin, get().prefs.style));

export async function saveItem(item: Omit<Keep, "note">) {
  try {
    await api.save({ ...item, note: "" });
    await refresh();
    toast(t("saved", { name: get().matters.find((m) => m.id === item.matter)?.name ?? "" }));
  } catch (e) {
    toast(problem(codeOf(e)));
  }
}

/** Pick a matter, or start one. */
export function MatterItems({ onPick, current }: { onPick: (id: number) => void; current?: number | null }) {
  const matters = useStore((s) => s.matters);
  return (
    <>
      {matters
        .filter((m) => !m.closed)
        .map((m) => (
          <Item key={m.id} checked={m.id === current} onClick={() => onPick(m.id)}>
            {m.name}
          </Item>
        ))}
      <Item
        icon={FolderPlus}
        onClick={async () => {
          const name = await askName(t("newMatter"));
          if (!name) return;
          const id = await api.addMatter(name);
          await refresh();
          onPick(id);
        }}
      >
        {t("newMatter")}
      </Item>
    </>
  );
}
export function SaveMenu({
  kind,
  id,
  place = "",
  text = "",
  onSaved,
  button,
}: {
  kind: "decision" | "section";
  id: number;
  place?: string;
  text?: string;
  onSaved?: () => void;
  button?: boolean;
}) {
  return (
    <Menu
      className={button ? "second" : "icon"}
      side={button ? "start" : "end"}
      trigger={
        button ? (
          <>
            {t("saveTo")} <ChevronDown size={14} />
          </>
        ) : (
          <Bookmark size={16} strokeWidth={1.75} />
        )
      }
      title={t("saveTo")}
    >
      <MatterItems onPick={(matter) => void saveItem({ matter, kind, ref: id, place, text }).then(onSaved)} />
    </Menu>
  );
}
export const CopyButton = ({ onClick }: { onClick: () => void }) => (
  <IconButton icon={Copy} title={t("copyCite")} onClick={onClick} />
);

export function Problem({ code, children }: { code: string; children?: ReactNode }) {
  return (
    <p className="problem" role="alert">
      <AlertTriangle size={16} />
      <span>{problem(code)}</span>
      {children}
    </p>
  );
}

/** Keeps a fault in one view from taking the window with it. Going somewhere else (`at`) clears it. */
export class Guard extends Component<{ at: unknown; children: ReactNode }, { broken: boolean }> {
  state = { broken: false };
  static getDerivedStateFromError = () => ({ broken: true });
  componentDidUpdate(before: { at: unknown }) {
    if (this.state.broken && before.at !== this.props.at) this.setState({ broken: false });
  }
  render() {
    return this.state.broken ? (
      <div className="column">
        <Problem code="other" />
      </div>
    ) : (
      this.props.children
    );
  }
}

// --- a dialog, asked from anywhere: for a name, or whether to go ahead ---

interface Question {
  title: string;
  /** The button. */
  act: string;
  field?: string;
}
let answer: (name: string | null) => void = () => {};
let show: (q: Question | null) => void = () => {};
const pose = (q: Question) => (show(q), new Promise<string | null>((done) => (answer = done)));
export const askName = (title: string, value = "") => pose({ title, act: t("save"), field: value });
export const askSure = async (title: string, act: string) => (await pose({ title, act })) !== null;

export function Dialog() {
  const [q, setQ] = useState<Question | null>(null);
  const ref = useRef<HTMLDialogElement>(null);
  show = setQ;
  useEffect(() => void (q && ref.current?.showModal()), [q]);
  if (!q) return null;
  const end = (name: string | null) => {
    ref.current?.close();
    setQ(null);
    answer(name);
  };
  return (
    <dialog ref={ref} className="ask" onCancel={() => end(null)} onClick={(e) => e.target === ref.current && end(null)}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          const name = String(new FormData(e.currentTarget).get("name") ?? "").trim();
          end(q.field !== undefined ? name || null : "");
        }}
      >
        {q.field !== undefined ? <label htmlFor="ask-name">{q.title}</label> : <p className="ask-title">{q.title}</p>}
        {q.field !== undefined && (
          <input id="ask-name" name="name" defaultValue={q.field} autoFocus onFocus={(e) => e.target.select()} />
        )}
        <div className="ends">
          <button type="button" className="second" onClick={() => end(null)}>
            {t("cancel")}
          </button>
          <button type="submit" className="main">
            {q.act}
          </button>
        </div>
      </form>
    </dialog>
  );
}

export function Toast() {
  const value = useStore((s) => s.toast);
  if (!value) return null;
  return (
    <div className="toast" role="status" key={value.at}>
      {value.text}
      {value.path && (
        <button type="button" onClick={() => shell.reveal(value.path!)}>
          {t("show")}
        </button>
      )}
    </div>
  );
}

export async function exportTo(name: string, write: (path: string) => Promise<unknown>) {
  try {
    const path = await shell.saveAs(`${name}.docx`);
    if (!path) return;
    await write(path);
    toast(t("exported"), path);
  } catch (e) {
    toast(problem(codeOf(e)));
  }
}

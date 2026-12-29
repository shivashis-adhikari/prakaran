import { ChevronDown, ExternalLink, X } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { api, shell } from "../api.ts";
import {
  copy,
  copyCitation,
  IconButton,
  marked,
  MatterItems,
  Menu,
  Meta,
  Problem,
  Rich,
  SaveMenu,
  saveItem,
  Tabs,
  Treated,
  useDebounced,
  useLoad,
  useStyle,
} from "../bits.tsx";
import { citation, parties, reference } from "../format.ts";
import { loose, toNepaliDigits } from "../nepali.ts";
import { go, openDecision, peek, type Place, useStore } from "../store.ts";
import { date, label, n, plainNumber, t } from "../strings.ts";
import type { Citing, FullDecision, Link, Saved } from "../types.ts";

type Tab = "text" | "citedBy" | "cites" | "laws";

const follow = (l: Link) => {
  if (l.kind === "decision" && l.id) openDecision(l.id);
  else if (l.kind === "law" && l.id)
    l.section ? peek({ kind: "section", law: l.id, no: l.section }) : go({ view: "law", id: l.id });
};
const links = (list: Link[]) =>
  list
    .filter((l) => l.id)
    .map((l) => ({
      start: l.start,
      stop: l.stop,
      className: l.treatment === "overruled" || l.treatment === "disagreed" ? "link bad" : "link",
      onClick: () => follow(l),
    }));

const at = (text: string, part: string) => {
  const start = text.indexOf(part);
  return start < 0 ? [] : [{ start, stop: start + part.length }];
};
const every = (text: string, parts: string[]) =>
  [...new Set(parts)].flatMap((p) =>
    [...text.matchAll(new RegExp(p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "g"))].map((m) => ({
      start: m.index,
      stop: m.index + p.length,
    })),
  );

/** Where to scroll to. A saved passage has only its words to go by. */
function resolvePlace(d: FullDecision, place?: Place): { slot: "note" | "para"; idx: number } | null {
  if (!place) return null;
  if (place.idx !== undefined && place.slot) {
    if (place.slot === "note" && place.idx >= 0 && place.idx < d.headnotes.length)
      return { slot: "note", idx: place.idx };
    if (place.slot !== "note" && place.idx >= 0 && place.idx < d.paras.length) return { slot: "para", idx: place.idx };
  }
  if (place.find) {
    const snippet = place.find.trim();
    const headIdx = d.headnotes.findIndex((h) => h.text.includes(snippet));
    if (headIdx >= 0) return { slot: "note", idx: headIdx };
    const paraIdx = d.paras.findIndex((p) => p.text.includes(snippet));
    if (paraIdx >= 0) return { slot: "para", idx: paraIdx };
    const short = snippet.slice(0, 40);
    if (short.length >= 12) {
      const h2 = d.headnotes.findIndex((h) => h.text.includes(short));
      if (h2 >= 0) return { slot: "note", idx: h2 };
      const p2 = d.paras.findIndex((p) => p.text.includes(short));
      if (p2 >= 0) return { slot: "para", idx: p2 };
    }
  }
  if (d.headnotes.length > 0 && place.idx !== undefined && place.idx < 0) return { slot: "note", idx: 0 };
  return null;
}

export function Reader({ id, at: place, tools, full }: { id: number; at?: Place; tools?: ReactNode; full?: boolean }) {
  const { data: d, error } = useLoad(() => api.decision(id), [id]);
  const { data: saved, reload } = useLoad(() => api.savedFor("decision", id), [id]);
  const [tab, setTab] = useState<Tab>("text");
  const [find, setFind] = useState<string | null>(null);
  const wanted = useDebounced((find ?? "").trim(), 120);
  const style = useStyle();
  const body = useRef<HTMLDivElement>(null);
  const resolved = useMemo(() => (d ? resolvePlace(d, place) : null), [d, place]);

  useEffect(() => {
    const open = () => (setTab("text"), setFind((f) => f ?? ""));
    window.addEventListener("find", open);
    return () => window.removeEventListener("find", open);
  }, []);
  useEffect(() => {
    if (!d || !resolved) return;
    const target = document.getElementById(`${resolved.slot === "note" ? "h" : "p"}${id}-${resolved.idx}`);
    const mark = target?.querySelector(".target") ?? target;
    if (!mark) return;
    const box = mark.getBoundingClientRect();
    if (box.top < 60 || box.bottom > innerHeight - 40)
      mark.scrollIntoView({ block: mark === target ? "start" : "center" });
  }, [d, id, resolved]);

  if (!d) {
    return (
      <div className="reader">
        <header className="bar">
          <span className="acts">{tools}</span>
        </header>
        {error && (
          <div className="column">
            <Problem code={error} />
          </div>
        )}
      </div>
    );
  }
  const trouble = d.citedBy.find(
    (c) => c.treatment === d.trouble && (c.treatment === "overruled" || c.treatment === "disagreed"),
  );
  const tabs: [Tab, string, number?][] = [
    ["text", t("text")],
    ["citedBy", t("citedBy"), d.cited],
    ["cites", t("cites"), d.cites.length],
    ["laws", t("laws"), d.laws.length],
  ];

  return (
    <div className="reader">
      <header className="bar">
        <Tabs value={tab} options={tabs} onChange={setTab} />
        <span className="acts">{tools}</span>
      </header>
      {find !== null && tab === "text" && <FindBar value={find} wanted={wanted} onChange={setFind} body={body} />}
      <div className="scroll" ref={body}>
        <div className="column paper">
          <h1 lang="ne">{parties(d, style)}</h1>
          <p className="paper-ref">
            {reference(d, style)}
            {d.bench && <span>{label(d.bench)}</span>}
            {d.decided && <span>{date(d.decided)}</span>}
            {d.caseNo && <span lang="ne">{d.caseNo}</span>}
          </p>
          <div className="row-acts">
            <button type="button" className="second" onClick={() => void copyCitation(d)}>
              {t("copyCite")}
            </button>
            <SaveMenu button kind="decision" id={id} onSaved={reload} />
            {!full && (
              <button type="button" className="second" onClick={() => go({ view: "decision", id, at: place })}>
                {t("expand")}
              </button>
            )}
            <button type="button" className="second" onClick={() => shell.link(d.source)}>
              {t("website")} <ExternalLink size={13} />
            </button>
          </div>
          {trouble && (
            <button
              type="button"
              className={`trouble ${trouble.treatment}`}
              onClick={() => openDecision(trouble.id, { slot: "reasoning", idx: trouble.para, find: trouble.sentence })}
            >
              <span>
                {t(trouble.treatment === "overruled" ? "isOverruled" : "isDoubted", {
                  a: plainNumber(d.number),
                  by: `${reference(trouble, style)}${trouble.bench ? ` (${label(trouble.bench)})` : ""}`,
                })}
              </span>
              <q lang="ne">{trouble.sentence}</q>
            </button>
          )}
          {tab === "text" && (
            <Text d={d} place={place} resolved={resolved} saved={saved ?? []} wanted={wanted} onSaved={reload} />
          )}
          {tab === "citedBy" && <CitedBy list={d.citedBy} />}
          {tab === "cites" &&
            (d.cites.length ? (
              d.cites.map((c) => <CiteRow key={`${c.id}-${c.para}`} c={c} />)
            ) : (
              <p className="aside">{t("noCites")}</p>
            ))}
          {tab === "laws" && (
            <ul className="law-list" lang="ne">
              {d.laws.map((l, i) => (
                <li key={`${i}-${l.text.slice(0, 24)}`}>
                  <Rich text={l.text} spans={links(l.links)} />
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

function FindBar({
  value,
  wanted,
  onChange,
  body,
}: {
  value: string;
  wanted: string;
  onChange: (v: string | null) => void;
  body: React.RefObject<HTMLDivElement | null>;
}) {
  const [now, setNow] = useState(0);
  const [count, setCount] = useState(0);
  useEffect(() => {
    const all = body.current?.querySelectorAll(".found") ?? [];
    setCount(all.length);
    const i = all.length ? ((now % all.length) + all.length) % all.length : 0;
    all.forEach((e, k) => e.classList.toggle("now", k === i));
    if (all.length) all[i]?.scrollIntoView({ block: "center" });
  }, [wanted, now, body]);
  return (
    <div className="find-bar">
      <input
        autoFocus
        value={value}
        placeholder={t("find")}
        aria-label={t("find")}
        onChange={(e) => (onChange(e.target.value), setNow(0))}
        onKeyDown={(e) =>
          e.key === "Enter"
            ? setNow(now + (e.shiftKey ? -1 : 1))
            : e.key === "Escape" && (e.stopPropagation(), onChange(null))
        }
      />
      <span>
        {value.trim() ? `${plainNumber(count ? (((now % count) + count) % count) + 1 : 0)}/${plainNumber(count)}` : ""}
      </span>
      <IconButton icon={X} title={t("close")} onClick={() => onChange(null)} />
    </div>
  );
}

function Text({
  d,
  place,
  resolved,
  saved,
  wanted,
  onSaved,
}: {
  d: FullDecision;
  place?: Place;
  resolved: { slot: "note" | "para"; idx: number } | null;
  saved: Saved[];
  wanted: string;
  onSaved: () => void;
}) {
  const pattern = useMemo(() => (wanted.length > 1 ? loose(wanted) : null), [wanted]);
  /** The words that were looked for. Highlighting all of a paragraph says nothing, so that gets a bar beside it instead. */
  const targets = (text: string, slot: "note" | "para", idx: number) => {
    if (!resolved || resolved.slot !== slot || resolved.idx !== idx) return { whole: false, marks: [] };
    const marks = place?.find ? at(text, place.find) : every(text, place?.words ?? []);
    const whole = marks.some((m) => m.stop - m.start > text.length * 0.9);
    return { whole, marks: whole ? [] : marks };
  };
  const spans = (text: string, slot: "note" | "para", idx: number, own: Link[]) => [
    ...links(own),
    ...targets(text, slot, idx).marks.map((s) => ({ ...s, className: "target" })),
    ...saved.flatMap((s) => (s.text ? at(text, s.text).map((x) => ({ ...x, className: "kept", title: s.note })) : [])),
    ...(pattern
      ? [...text.matchAll(pattern)].map((m) => ({ start: m.index, stop: m.index + m[0].length, className: "found" }))
      : []),
  ];
  const whole = (text: string, slot: "note" | "para", idx: number) => (targets(text, slot, idx).whole ? "whole" : "");
  let part = "";
  return (
    <div className="body" lang="ne">
      <Selection d={d} onSaved={onSaved} />
      {d.headnotes.length > 0 && (
        <section className="notes">
          <h2>{t("headnotes")}</h2>
          {d.headnotes.map((h, i) => (
            <div className={`para ${whole(h.text, "note", i)}`} key={i} id={`h${d.id}-${i}`} data-n={h.pin ?? ""}>
              {h.pin ? (
                <button
                  type="button"
                  className="pin"
                  onClick={() =>
                    document
                      .querySelector(`[id^="p${d.id}-"][data-first="${h.pin}"]`)
                      ?.scrollIntoView({ block: "start", behavior: "smooth" })
                  }
                >
                  {toNepaliDigits(h.pin)}
                </button>
              ) : (
                <span />
              )}
              <p>
                <Rich text={h.text} spans={spans(h.text, "note", i, h.links)} />
              </p>
            </div>
          ))}
        </section>
      )}
      {d.judges.length > 0 && <p className="judges">{d.judges.join(" · ")}</p>}
      {d.paras.map((p, i) => {
        const heading = p.part !== part && label(p.part === "close" ? "close_part" : p.part);
        part = p.part;
        return (
          <div key={i}>
            {heading && <h2>{heading}</h2>}
            <div
              className={`para ${p.part} ${whole(p.text, "para", i)}`}
              id={`p${d.id}-${i}`}
              data-first={p.n ?? ""}
              data-n={number(d, i) ?? ""}
            >
              <span className="pin">{p.n ? toNepaliDigits(p.n) : ""}</span>
              <p>
                <Rich text={p.text} spans={spans(p.text, "para", i, p.links)} />
              </p>
            </div>
          </div>
        );
      })}
      {d.repaired && <p className="aside">{t("repaired")}</p>}
    </div>
  );
}

const number = (d: FullDecision, i: number) => {
  while (i >= 0 && !d.paras[i]!.n) i--;
  return i < 0 ? null : d.paras[i]!.n;
};

/** Copy, save or trace the words selected in the judgment. */
function Selection({ d, onSaved }: { d: FullDecision; onSaved: () => void }) {
  const [here, setHere] = useState<{ x: number; y: number; text: string; n: number | null } | null>(null);
  const style = useStore((s) => s.prefs.style);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const look = (e: Event) => {
      if (box.current?.contains(e.target as Node)) return;
      setTimeout(() => {
        const s = getSelection();
        const text = s?.toString().replace(/\s+/g, " ").trim() ?? "";
        const anchor = s?.anchorNode instanceof Element ? s.anchorNode : s?.anchorNode?.parentElement;
        const from = anchor?.closest<HTMLElement>(".para");
        if (!s || s.isCollapsed || text.length < 6 || !from || !from.id.includes(`${d.id}-`)) return setHere(null);
        const r = s.getRangeAt(0).getBoundingClientRect();
        setHere({
          x: Math.min(innerWidth - 250, Math.max(10, r.left + r.width / 2 - 110)),
          y: r.top > 70 ? r.top - 46 : r.bottom + 8,
          text,
          n: Number(from.dataset.n) || null,
        });
      });
    };
    const hide = (e: Event) => {
      if (box.current?.contains(e.target as Node)) return;
      setHere(null);
    };
    document.addEventListener("mouseup", look);
    document.addEventListener("keyup", look);
    document.addEventListener("scroll", hide, true);
    return () => (
      document.removeEventListener("mouseup", look),
      document.removeEventListener("keyup", look),
      document.removeEventListener("scroll", hide, true)
    );
  }, [d.id]);
  if (!here) return null;
  const done = () => (getSelection()?.empty(), setHere(null));
  return (
    <div ref={box} className="selection" lang={undefined} style={{ left: here.x, top: here.y }}>
      <button
        type="button"
        className="second"
        onClick={() => (void copy(`“${here.text}” (${citation(d, here.n, style)})`), done())}
      >
        {t("copyWithCite")}
      </button>
      <Menu
        className="second"
        side="start"
        trigger={
          <>
            {t("saveTo")} <ChevronDown size={14} />
          </>
        }
      >
        <MatterItems
          onPick={(matter) =>
            void saveItem({
              matter,
              kind: "decision",
              ref: d.id,
              place: here.n ? String(here.n) : "",
              text: here.text,
            }).then(() => (onSaved(), done()))
          }
        />
      </Menu>
      <button
        type="button"
        className="second"
        onClick={() => (sessionStorage.setItem("quote", here.text), go({ view: "tools", tool: "quotation" }))}
      >
        {t("quotation")}
      </button>
    </div>
  );
}

const ORDER = ["overruled", "disagreed", "referred", "distinguished", "followed", "cited", "argued"];

export function CitingRow({ c }: { c: Citing }) {
  const style = useStyle();
  return (
    <div className="citing">
      <button
        type="button"
        className="title"
        lang="ne"
        onClick={() => openDecision(c.id, { slot: "reasoning", idx: c.para, find: c.sentence })}
      >
        {parties(c, style)}
      </button>
      <Meta card={c} pin={c.n} cited={false} />
      <button
        type="button"
        className="passage"
        lang="ne"
        onClick={() => openDecision(c.id, { slot: "reasoning", idx: c.para, find: c.sentence })}
      >
        <Rich text={c.sentence} spans={marked(c.marks, "strong")} />
      </button>
    </div>
  );
}

function CitedBy({ list }: { list: Citing[] }) {
  if (!list.length) return <p className="aside">{t("notCited")}</p>;
  return ORDER.map((kind) => {
    const some = list.filter((c) => c.treatment === kind);
    return some.length ? (
      <section key={kind}>
        <h2 className={kind}>
          {label(kind)} <small>{n(some.length)}</small>
        </h2>
        {some.map((c) => (
          <CitingRow key={`${c.id}-${c.para}`} c={c} />
        ))}
      </section>
    ) : null;
  });
}

function CiteRow({ c }: { c: FullDecision["cites"][number] }) {
  const style = useStyle();
  return (
    <div className="citing">
      <button type="button" className="title" lang="ne" onClick={() => openDecision(c.id)}>
        {parties(c, style)}
      </button>
      <Meta card={c} />
      {c.treatment !== "cited" && (
        <p className="aside">
          {c.treatment === "overruled" || c.treatment === "disagreed" ? (
            <Treated kind={c.treatment} />
          ) : (
            label(c.treatment)
          )}
        </p>
      )}
    </div>
  );
}

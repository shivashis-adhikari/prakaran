import { useState } from "react";
import { api } from "../api.ts";
import { Area, copy, Meta, Rich, Segments, Select, Tabs, useDebounced, useLoad, useStyle } from "../bits.tsx";
import { addDays, type Bs, deadline, FIRST, LAST, toAd, toBs, valid, weekday } from "../dates.ts";
import { courtFee, FIXED, type Stage } from "../fees.ts";
import { around, lawName, parties, sectionName } from "../format.ts";
import { toAsciiDigits } from "../nepali.ts";
import { openDecision, peek, replace, type Tool } from "../store.ts";
import { date, dayNames, type Key, lang, monthNames, n, plainNumber, t } from "../strings.ts";
import type { Limit } from "../types.ts";
import { Diff } from "./drafts.tsx";

const TOOLS: [Tool, Key][] = [
  ["limitation", "limitation"],
  ["fee", "courtFee"],
  ["dates", "dates"],
  ["preeti", "preeti"],
  ["quotation", "quotation"],
];

export function ToolsView({ tool }: { tool: Tool }) {
  return (
    <div className="scroll">
      <div className="column">
        <Tabs
          value={tool}
          options={TOOLS.map(([k, name]) => [k, t(name)])}
          onChange={(k) => replace({ view: "tools", tool: k })}
        />
        <div className="panel tool">
          {tool === "limitation" && <Limitation />}
          {tool === "fee" && <CourtFee />}
          {tool === "dates" && <Dates />}
          {tool === "preeti" && <Preeti />}
          {tool === "quotation" && <Quotation />}
        </div>
      </div>
    </div>
  );
}

const today = (): Bs => toBs(new Date(Date.now() + 345 * 60_000)) ?? { y: LAST, m: 12, d: 30 }; // Nepal is UTC+5:45
const dayName = (d: Bs) => dayNames()[weekday(d)!]!;
const show = (d: Bs) => `${date(`${d.y}-${d.m}-${d.d}`)}, ${dayName(d)}`;

function BsInput({ value, onChange, name }: { value: Bs; onChange: (d: Bs) => void; name: string }) {
  const years = Array.from({ length: LAST - FIRST + 1 }, (_, i) => LAST - i);
  const days = Array.from({ length: 32 }, (_, i) => i + 1).filter((d) => valid({ ...value, d }));
  const put = (change: Partial<Bs>) => {
    const next = { ...value, ...change };
    while (!valid(next) && next.d > 28) next.d--;
    onChange(next);
  };
  return (
    <fieldset className="date" aria-label={name}>
      <Select
        name={t("year")}
        value={String(value.y)}
        options={years.map((y) => [String(y), plainNumber(y)])}
        onChange={(y) => put({ y: +y })}
      />
      <Select
        name={t("month")}
        value={String(value.m)}
        options={monthNames().map((m, i) => [String(i + 1), m])}
        onChange={(m) => put({ m: +m })}
      />
      <Select
        name={t("day")}
        value={String(value.d)}
        options={days.map((d) => [String(d), plainNumber(d)])}
        onChange={(d) => put({ d: +d })}
      />
    </fieldset>
  );
}

/** The calendar for that year isn't settled yet, but the count of days is. */
const inAd = (from: Bs, days: number) =>
  new Date(toAd(from)!.getTime() + days * 86_400_000).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "short",
    year: "numeric",
    timeZone: "UTC",
  });

function Limitation() {
  const [from, setFrom] = useState(today);
  const [q, setQ] = useState("");
  const late = useDebounced(q, 160);
  const { data } = useLoad(() => api.limits(late), [late]);
  return (
    <>
      <div className="form">
        <label>
          <span>{t("startDate")}</span>
          <BsInput name={t("startDate")} value={from} onChange={setFrom} />
        </label>
        <label>
          <span>{t("subject")}</span>
          <input value={q} onChange={(e) => setQ(e.target.value)} />
        </label>
      </div>
      <p className="aside">{t("holiday")}</p>
      {data && data.length > 0 && (
        <table className="table">
          <thead>
            <tr>
              <th>{t("sections")}</th>
              <th>{t("limitation")}</th>
              <th>{t("lastDay")}</th>
            </tr>
          </thead>
          <tbody>
            {data.map((l) => (
              <LimitRow key={`${l.law.id}:${l.no}:${l.at[0]}:${l.text.length}`} l={l} from={from} />
            ))}
          </tbody>
        </table>
      )}
      {data && !data.length && <p className="aside">{t("nothing")}</p>}
    </>
  );
}

function LimitRow({ l, from }: { l: Limit; from: Bs }) {
  const end = l.unit === "any" ? null : deadline(from, l.amount, l.unit);
  const open = () => peek({ kind: "section", law: l.law.id, no: l.no });
  return (
    <tr>
      <td>
        <button type="button" className="title" lang="ne" onClick={open}>
          {lawName(l.law)}, {sectionName(l.law, l.no)}
        </button>
        {l.chapter && (
          <p className="subject" lang="ne">
            {l.chapter}
          </p>
        )}
        <p className="passage" lang="ne">
          <Rich text={l.text} spans={[{ start: l.at[0], stop: l.at[1], className: "hit" }]} />
        </p>
      </td>
      <td className="fit">{l.unit === "any" ? t("noLimit") : `${n(l.amount)} ${t(l.unit)}`}</td>
      <td className="fit">
        {l.unit !== "any" && <b>{end ? date(`${end.y}-${end.m}-${end.d}`) : inAd(from, l.amount)}</b>}
        {end && weekday(end) !== null && <div className={weekday(end) === 6 ? "warn" : ""}>{dayName(end)}</div>}
      </td>
    </tr>
  );
}

function CourtFee() {
  const [text, setText] = useState("");
  const [stage, setStage] = useState<Stage>("filing");
  const claim = Number(toAsciiDigits(text).replace(/[^\d.]/g, ""));
  const fee = claim > 0 ? courtFee(claim, stage) : null;
  const rs = (v: number) => `${lang() === "ne" ? "रु" : "Rs"} ${n(Math.round(v * 100) / 100)}`;
  const law = () => peekCode("69");
  return (
    <>
      <div className="form">
        <label>
          <span>{t("claim")}</span>
          <input inputMode="decimal" value={text} onChange={(e) => setText(e.target.value)} />
        </label>
        <Segments
          name={t("courtFee")}
          value={stage}
          options={[
            ["filing", t("filing")],
            ["appeal", t("appeal")],
            ["review", t("review")],
          ]}
          onChange={setStage}
        />
      </div>
      {fee && (
        <table className="table">
          <tbody>
            {fee.rows.map((r) => (
              <tr key={r.from}>
                <td>{r.percent === null ? t("first", { n: n(r.to) }) : t("next", { a: n(r.from), b: n(r.to) })}</td>
                <td className="fit num">{r.percent === null ? "" : `${plainNumber(r.percent)}%`}</td>
                <td className="fit num">{rs(r.amount)}</td>
              </tr>
            ))}
            <tr className={fee.later ? "" : "total"}>
              <td colSpan={2}>{t("filingFee")}</td>
              <td className="fit num">{rs(fee.filing)}</td>
            </tr>
            {fee.later > 0 && (
              <tr className="total">
                <td colSpan={2}>{t(stage === "appeal" ? "appealFee" : "reviewFee")}</td>
                <td className="fit num">{rs(fee.later)}</td>
              </tr>
            )}
          </tbody>
        </table>
      )}
      <h2>{t("fixedFees")}</h2>
      <table className="table">
        <tbody lang="ne">
          {FIXED.map((f) => (
            <tr key={f.section}>
              <td>{f.kinds.join(" · ")}</td>
              <td className="fit">दफा {f.section}</td>
              <td className="fit num">{rs(f.amount)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <button type="button" className="link" onClick={law}>
        मुलुकी देवानी कार्यविधि संहिता, २०७४, दफा ६९
      </button>
    </>
  );
}
async function peekCode(no: string) {
  const law = (await api.laws("मुलुकी देवानी कार्यविधि संहिता"))[0];
  if (law) peek({ kind: "section", law: law.id, no });
}

function Dates() {
  const [bs, setBs] = useState(today);
  const [days, setDays] = useState("35");
  const ad = toAd(bs)!;
  const delta = Number(toAsciiDigits(days)) || 0;
  const later = addDays(bs, delta);
  const signed = `${delta >= 0 ? "+" : "−"}${plainNumber(Math.abs(delta))} ${t("day")}`;
  return (
    <>
      <div className="form">
        <label>
          <span>{t("bs")}</span>
          <BsInput name={t("bs")} value={bs} onChange={setBs} />
        </label>
        <label>
          <span>{t("ad")}</span>
          <input
            type="date"
            min="1943-04-14"
            max="2027-04-13"
            value={ad.toISOString().slice(0, 10)}
            onChange={(e) => e.target.valueAsDate && setBs(toBs(e.target.valueAsDate) ?? bs)}
          />
        </label>
        <label>
          <span>{t("daysLater")}</span>
          <input className="short" inputMode="numeric" value={days} onChange={(e) => setDays(e.target.value)} />
        </label>
      </div>
      <p className="big">
        {show(bs)}
        <small>
          {ad.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" })}
        </small>
      </p>
      <p className="big">
        {later ? show(later) : inAd(bs, delta)}
        <small>{signed}</small>
      </p>
    </>
  );
}

function Preeti() {
  const [text, setText] = useState("");
  const [back, setBack] = useState(false);
  const late = useDebounced(text, 100);
  const { data } = useLoad(() => (late ? api.preeti(late, back) : Promise.resolve("")), [late, back]);
  const out = data ?? "";
  return (
    <>
      <div className="form">
        <Segments
          name={t("preeti")}
          value={back ? "to" : "from"}
          options={[
            ["from", "Preeti → Unicode"],
            ["to", "Unicode → Preeti"],
          ]}
          onChange={(v) => (setBack(v === "to"), setText(out || text))}
        />
      </div>
      {back && /[A-Za-z]/.test(text) && <p className="aside">{t("latin")}</p>}
      <div className="two">
        <textarea
          rows={12}
          value={text}
          aria-label={back ? "Unicode" : "Preeti"}
          placeholder={back ? "Unicode" : "Preeti"}
          onChange={(e) => setText(e.target.value)}
        />
        <div className="out">
          <textarea
            rows={12}
            readOnly
            value={out}
            aria-label={back ? "Preeti" : "Unicode"}
            placeholder={back ? "Preeti" : "Unicode"}
          />
          {out && (
            <button type="button" className="second" onClick={() => void copy(out)}>
              {t("copy")}
            </button>
          )}
        </div>
      </div>
    </>
  );
}

function Quotation() {
  const [text, setText] = useState(() => {
    const kept = sessionStorage.getItem("quote") ?? "";
    sessionStorage.removeItem("quote");
    return kept;
  });
  const late = useDebounced(text.trim(), 300);
  const { data } = useLoad(async () => (late.length > 10 ? api.trace(late) : null), [late]);
  const style = useStyle();
  return (
    <>
      <Area
        rows={4}
        lang="ne"
        value={text}
        placeholder={t("pasteQuote")}
        aria-label={t("pasteQuote")}
        onChange={(e) => setText(e.target.value)}
      />
      {data && data.length > 0 && (
        <table className="table">
          <tbody>
            {data.map((x) => {
              const near = around(x.text, x.found.start, x.found.stop);
              return (
                <tr key={`${x.card.id}:${x.slot}:${x.idx}`}>
                  <td>
                    <button
                      type="button"
                      className="title"
                      lang="ne"
                      onClick={() =>
                        openDecision(x.card.id, {
                          slot: x.slot,
                          idx: x.idx,
                          find: x.text.slice(x.found.start, x.found.stop),
                        })
                      }
                    >
                      {parties(x.card, style)}
                    </button>
                    <Meta card={x.card} pin={x.n} />
                    {x.found.match === "changed" ? (
                      <Diff diff={x.found.diff} after={x.text.slice(x.found.stop)} />
                    ) : (
                      <p className="passage" lang="ne">
                        <Rich text={near.text} spans={[{ start: near.start, stop: near.stop, className: "hit" }]} />
                      </p>
                    )}
                  </td>
                  <td className="fit">
                    <span className={`tag ${x.found.match === "changed" ? "warn" : "for"}`}>{t(x.found.match)}</span>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {data && !data.length && <p className="aside">{t("nothing")}</p>}
    </>
  );
}

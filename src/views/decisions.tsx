import { ChevronDown, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../api.ts";
import { marked, Menu, Problem, Rich, Select, Treated, useDebounced, useLoad, useStyle } from "../bits.tsx";
import { parties } from "../format.ts";
import { toAsciiDigits } from "../nepali.ts";
import { get, openDecision, replace, type Route, useStore } from "../store.ts";
import { type Key, label, n, plainNumber, t } from "../strings.ts";
import type { Filters, Hit } from "../types.ts";

const PAGE = 25;
const BENCHES = ["joint", "full", "larger", "special", "constitutional", "single"];
const FIELDS = ["civil", "criminal", "writ", "revenue"];

export function SearchBox({
  value,
  placeholder,
  onChange,
}: {
  value: string;
  placeholder: string;
  onChange: (v: string) => void;
}) {
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    field.current?.focus();
    const focus = () => {
      if (get().side.length > 0) return; // the open judgment takes Cmd+F
      field.current?.select();
    };
    window.addEventListener("find", focus);
    return () => window.removeEventListener("find", focus);
  }, []);
  return (
    <label className="search">
      <Search size={16} strokeWidth={1.75} />
      <input
        ref={field}
        value={value}
        placeholder={placeholder}
        aria-label={placeholder}
        onChange={(e) => onChange(e.target.value)}
      />
      {value && (
        <button
          type="button"
          className="icon"
          title={t("clear")}
          aria-label={t("clear")}
          onClick={() => (onChange(""), field.current?.focus())}
        >
          <X size={15} />
        </button>
      )}
    </label>
  );
}

function Pick({
  name,
  options,
  counts,
  value,
  onChange,
}: {
  name: Key;
  options: string[];
  counts: Record<string, number>;
  value: string[];
  onChange: (v: string[]) => void;
}) {
  const text = value.length ? value.map(label).join(", ") : t(name);
  return (
    <Menu
      side="start"
      className={`filter ${value.length ? "on" : ""}`}
      trigger={
        <>
          <span className="cut">{text}</span>
          <ChevronDown size={14} />
        </>
      }
      title={t(name)}
    >
      {options.map((o) => (
        <label key={o} className="tick">
          <input
            type="checkbox"
            checked={value.includes(o)}
            onChange={(e) => onChange(e.target.checked ? [...value, o] : value.filter((x) => x !== o))}
          />
          <span>{label(o)}</span>
          <small>{n(counts[o] ?? 0)}</small>
        </label>
      ))}
    </Menu>
  );
}

function Years({ filters, onChange }: { filters: Filters; onChange: (f: Partial<Filters>) => void }) {
  const { from, to } = filters;
  const [fromText, setFromText] = useState(from ? plainNumber(from) : "");
  const [toText, setToText] = useState(to ? plainNumber(to) : "");
  useEffect(() => {
    setFromText(from ? plainNumber(from) : "");
    setToText(to ? plainNumber(to) : "");
  }, [from, to]);
  const read = (s: string) => Number(toAsciiDigits(s)) || undefined;
  const apply = () => {
    const nextFrom = read(fromText);
    const nextTo = read(toText);
    if (nextFrom !== from || nextTo !== to) onChange({ from: nextFrom, to: nextTo });
  };
  const field = (name: "from" | "to", text: string, set: (v: string) => void) => (
    <input
      inputMode="numeric"
      maxLength={4}
      value={text}
      placeholder={t(name)}
      aria-label={`${t("years")}: ${t(name)}`}
      onChange={(e) => set(e.target.value)}
      onBlur={apply}
    />
  );
  return (
    <form
      className="years"
      onSubmit={(e) => {
        e.preventDefault();
        apply();
      }}
    >
      {t("years")}
      {field("from", fromText, setFromText)}–{field("to", toText, setToText)}
      <button type="submit" hidden />
    </form>
  );
}

function Judge({ value, onChange }: { value?: string; onChange: (key?: string) => void }) {
  const [q, setQ] = useState("");
  const [name, setName] = useState("");
  const { data } = useLoad(() => api.judges(q), [q]);
  const { data: all } = useLoad(() => (value && !name ? api.judges("") : Promise.resolve(null)), [value, name]);
  const labelName = value ? name || all?.find((j) => j.key === value)?.name || t("judge") : t("judge");
  return (
    <Menu
      side="start"
      className={`filter ${value ? "on" : ""}`}
      trigger={
        <>
          <span className="cut">{labelName}</span>
          <ChevronDown size={14} />
        </>
      }
      title={t("judge")}
    >
      <input
        className="menu-find"
        value={q}
        placeholder={t("open")}
        aria-label={t("open")}
        onChange={(e) => setQ(e.target.value)}
      />
      {value && (
        <button type="button" className="item" onClick={() => (setName(""), onChange())}>
          {t("clear")}
        </button>
      )}
      {data?.map((j) => (
        <button type="button" className="item" key={j.key} onClick={() => (setName(j.name), onChange(j.key))}>
          <span lang="ne">{j.name}</span>
          <small>{n(j.n)}</small>
        </button>
      ))}
    </Menu>
  );
}

export function DecisionsView({ route }: { route: Extract<Route, { view: "decisions" }> }) {
  const [q, setQ] = useState(route.q);
  const [pages, setPages] = useState(1);
  const synced = useRef(route.q);
  const { filters } = route;
  const late = useDebounced(q, 160);
  // Cmd+K and Back change the search from outside
  useEffect(() => {
    if (route.q !== synced.current) {
      synced.current = route.q;
      setQ(route.q);
      setPages(1);
    }
  }, [route.q]);
  const change = (f: Partial<Filters>) => (setPages(1), replace({ ...route, q, filters: { ...filters, ...f } }));
  const { data, error } = useLoad(
    () => api.search(late, filters, 0, PAGE * pages),
    [late, JSON.stringify(filters), pages],
  );
  const open = useStore((s) => s.side.at(-1));
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (late !== synced.current) {
      synced.current = late;
      replace({ ...route, q: late });
    }
    list.current?.scrollTo(0, 0);
  }, [late]);
  const also = [...new Set(data?.terms.flatMap((x) => x.also) ?? [])].slice(0, 8);
  const active = !!(filters.bench?.length || filters.field?.length || filters.from || filters.to || filters.judge);
  const sortValue = late
    ? (filters.sort ?? "relevance")
    : filters.sort === "relevance" || !filters.sort
      ? "newest"
      : filters.sort;

  return (
    <div className="scroll" ref={list}>
      <div className="column">
        <SearchBox value={q} placeholder={t("searchDecisions")} onChange={(v) => (setQ(v), setPages(1))} />
        <div className="filters">
          <Years filters={filters} onChange={change} />
          <Pick
            name="field"
            options={FIELDS}
            counts={data?.facets.field ?? {}}
            value={filters.field ?? []}
            onChange={(field) => change({ field })}
          />
          <Pick
            name="bench"
            options={BENCHES}
            counts={data?.facets.bench ?? {}}
            value={filters.bench ?? []}
            onChange={(bench) => change({ bench })}
          />
          <Judge value={filters.judge} onChange={(judge) => change({ judge })} />
          {active && (
            <button
              type="button"
              className="link"
              onClick={() => replace({ ...route, q, filters: { sort: filters.sort } })}
            >
              {t("clear")}
            </button>
          )}
        </div>
        {error && <Problem code={error} />}
        {data && (
          <div className="count">
            <span>{data.total === 1 ? t("result") : t("results", { n: data.total })}</span>
            {also.length > 0 && (
              <span lang="ne" className="cut">
                {t("alsoSearched", { list: also.join(", ") })}
              </span>
            )}
            <Select
              name={t("sort")}
              value={sortValue}
              options={[
                ...(late ? [["relevance", t("sort_relevance")] as [string, string]] : []),
                ["newest", t("sort_newest")],
                ["cited", t("sort_cited")],
              ]}
              onChange={(sort) => change({ sort: sort as Filters["sort"] })}
            />
          </div>
        )}
        {data && data.hits.length > 0 && (
          <table className="table">
            <thead>
              <tr>
                <th className="num">{t("number")}</th>
                <th>{t("decisions")}</th>
                <th>{t("inYear")}</th>
                <th className="roomy">{t("bench")}</th>
                <th className="num">{t("citedBy")}</th>
              </tr>
            </thead>
            <tbody>
              {data.hits.map((h) => (
                <HitRow key={h.id} h={h} active={open?.kind === "decision" && open.id === h.id} />
              ))}
            </tbody>
          </table>
        )}
        {data && data.hits.length < data.total && (
          <button type="button" className="second more" onClick={() => setPages(pages + 1)}>
            {t("loadMore")}
          </button>
        )}
      </div>
    </div>
  );
}

function HitRow({ h, active }: { h: Hit; active: boolean }) {
  const name = parties(h, useStyle());
  return (
    <tr className={active ? "on" : ""}>
      <td className="fit num">{plainNumber(h.number)}</td>
      <td>
        <button type="button" className="title" lang="ne" onClick={() => openDecision(h.id)}>
          {name}
        </button>{" "}
        <Treated kind={h.trouble} />
        {h.subject.trim() !== name && (
          <p className="subject" lang="ne">
            {h.subject}
          </p>
        )}
        {h.passages.slice(0, 2).map((p) => (
          <button
            type="button"
            key={`${p.slot}${p.idx}`}
            className="passage"
            lang="ne"
            onClick={() =>
              openDecision(h.id, { slot: p.slot, idx: p.idx, words: p.marks.map(([a, z]) => p.text.slice(a, z)) })
            }
          >
            {p.n && <span className="pin">{plainNumber(p.n)}</span>}
            <Rich text={p.text} spans={marked(p.marks)} />
          </button>
        ))}
      </td>
      <td className="fit">{plainNumber(h.year)}</td>
      <td className="fit roomy">{label(h.bench)}</td>
      <td className="fit num">{h.cited ? n(h.cited) : ""}</td>
    </tr>
  );
}

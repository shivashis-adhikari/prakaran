import { BookText, Folder, Gavel, MessageSquare, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "./api.ts";
import { type Icon, useDebounced, useLoad, useStyle } from "./bits.tsx";
import { lawName, parties, reference } from "./format.ts";
import { loose } from "./nepali.ts";
import { closePalette, go, openDecision, useStore } from "./store.ts";
import { t } from "./strings.ts";

interface Row {
  key: string;
  icon: Icon;
  text: string;
  note?: string;
  run: () => void;
}

/** Everything reachable by typing: decisions by number, party or words, laws, case files, past questions. */
export function Palette() {
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const late = useDebounced(q.trim(), 90);
  const style = useStyle();
  const threads = useStore((s) => s.threads);
  const matters = useStore((s) => s.matters);
  const list = useRef<HTMLDivElement>(null);
  const { data } = useLoad(async () => {
    if (!late) return { cards: await api.recent(), laws: [] };
    const [direct, found, laws] = await Promise.all([api.direct(late), api.search(late, {}, 0, 5), api.laws(late)]);
    const cards = [...direct, ...found.hits].filter((c, i, all) => all.findIndex((x) => x.id === c.id) === i);
    return { cards: cards.slice(0, 6), laws: laws.slice(0, 4) };
  }, [late]);

  const like = (s: string) => loose(late).test(s);
  const rows: Row[] = [
    ...(late
      ? matters
          .filter((m) => like(m.name))
          .slice(0, 3)
          .map((m) => ({ key: `m${m.id}`, icon: Folder, text: m.name, run: () => go({ view: "matter", id: m.id }) }))
      : []),
    ...(data?.cards ?? []).map((c) => ({
      key: `d${c.id}`,
      icon: Gavel,
      text: parties(c, style),
      note: reference(c, style),
      run: () => openDecision(c.id),
    })),
    ...(data?.laws ?? []).map((l) => ({
      key: `l${l.id}`,
      icon: BookText,
      text: lawName(l),
      run: () => go({ view: "law", id: l.id }),
    })),
    ...(late
      ? threads
          .filter((x) => like(x.title))
          .slice(0, 4)
          .map((x) => ({
            key: `t${x.id}`,
            icon: MessageSquare,
            text: x.title,
            run: () => go({ view: "thread", id: x.id }),
          }))
      : []),
    ...(late
      ? [
          {
            key: "all",
            icon: Search,
            text: `${t("decisions")}: ${late}`,
            run: () => go({ view: "decisions", q: late, filters: {} }),
          },
        ]
      : []),
  ];
  const chosen = Math.min(at, rows.length - 1);
  useEffect(() => void list.current?.children[chosen]?.scrollIntoView({ block: "nearest" }), [chosen]); // returns a promise in newer Chromium
  const run = (r?: Row) => {
    if (!r) return;
    closePalette();
    r.run();
  };
  return (
    <div className="veil" onMouseDown={(e) => e.target === e.currentTarget && closePalette()}>
      <div className="palette" role="dialog" aria-modal="true" aria-label={t("open")}>
        <label className="search">
          <Search size={16} strokeWidth={1.75} />
          <input
            autoFocus
            value={q}
            placeholder={t("open")}
            aria-label={t("open")}
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-rows"
            aria-activedescendant={rows[chosen]?.key}
            onChange={(e) => (setQ(e.target.value), setAt(0))}
            onKeyDown={(e) => {
              const move = { ArrowDown: 1, ArrowUp: -1 }[e.key];
              if (move && rows.length) (e.preventDefault(), setAt((chosen + move + rows.length) % rows.length));
              else if (e.key === "Enter" && !e.nativeEvent.isComposing) run(rows[chosen]);
              else if (e.key === "Escape") closePalette();
            }}
          />
        </label>
        <div ref={list} id="palette-rows" role="listbox">
          {rows.map((r, i) => (
            <button
              type="button"
              role="option"
              id={r.key}
              key={r.key}
              tabIndex={-1}
              aria-selected={i === chosen}
              onMouseMove={() => i !== chosen && setAt(i)}
              onClick={() => run(r)}
            >
              <r.icon size={16} strokeWidth={1.75} />
              <span className="cut">{r.text}</span>
              {r.note && <small>{r.note}</small>}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

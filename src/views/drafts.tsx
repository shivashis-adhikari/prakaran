import { Ban, CheckCircle2, ChevronDown, Ellipsis, Info, Trash2, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, codeOf, on, shell } from "../api.ts";
import {
  Area,
  askSure,
  exportTo,
  Item,
  marked,
  MatterItems,
  Menu,
  Problem,
  Rich,
  Segments,
  useLoad,
  useStyle,
} from "../bits.tsx";
import { citation, lawName, sectionName } from "../format.ts";
import { get, go, openDecision, peek, set, toast, useStore } from "../store.ts";
import { day, finding, n, plainNumber, problem, t } from "../strings.ts";
import type { Checked, Counts as Tally, Finding, Level, Piece } from "../types.ts";

export async function openDraft(path?: string | null) {
  if (get().draftBusy) return;
  path ??= await shell.open();
  if (!path) return;
  set({ draftBusy: true });
  try {
    await run(async (matter) => api.checkFile(path, await pagesOf(path), matter));
  } finally {
    set({ draftBusy: false });
  }
}
/** The interface opens PDFs, the engine everything else. */
async function pagesOf(path: string | null) {
  if (!path || !/\.pdf$/i.test(path)) return null;
  const { readPages } = await import("../pdf.ts");
  return readPages(await shell.readPdf(path));
}
async function run(check: (matter: number | null) => Promise<number>) {
  const { route } = get();
  try {
    go({ view: "draft", id: await check(route.view === "matter" ? route.id : null) });
  } catch (e) {
    toast(problem(codeOf(e)));
  }
}

const ICON: Record<Level, typeof Ban> = { bad: Ban, warn: TriangleAlert, note: Info, ok: CheckCircle2 };
function Counts({ counts }: { counts: Tally }) {
  return (
    <span className="counts">
      {(["bad", "warn", "note", "ok"] as const).map((l) => {
        const I = ICON[l];
        return counts[l] ? (
          <span key={l} className={l}>
            <I size={14} strokeWidth={2} />
            {n(counts[l])}
          </span>
        ) : null;
      })}
    </span>
  );
}

export function DraftsView() {
  const { data, error, reload } = useLoad(() => api.drafts(), []);
  const draftBusy = useStore((s) => s.draftBusy);
  const matters = useStore((s) => s.matters);
  const [text, setText] = useState("");
  const [over, setOver] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => on("drop", (state) => setOver(state === true)), []);
  const check = async () => {
    setBusy(true);
    await run((matter) => api.checkText(text, matter));
    setBusy(false);
  };
  return (
    <div className="scroll">
      <div className="column">
        <div className={`panel new-draft ${over ? "over" : ""}`}>
          <div className="head">
            <button type="button" className="main" disabled={draftBusy} onClick={() => void openDraft()}>
              {t("choose")}
            </button>
            {draftBusy ? <span className="spinner" /> : <span>{t("drop")}</span>}
          </div>
          <Area
            value={text}
            placeholder={t("paste")}
            aria-label={t("paste")}
            rows={4}
            onChange={(e) => setText(e.target.value)}
          />
          {text.trim() && (
            <div className="ends">
              <button type="button" className="main" disabled={busy || draftBusy} onClick={() => void check()}>
                {t("check")}
              </button>
            </div>
          )}
        </div>
        {error && <Problem code={error} />}
        {data && data.length > 0 && (
          <table className="table">
            <thead>
              <tr>
                <th>{t("drafts")}</th>
                <th>{t("matter")}</th>
                <th>{t("date")}</th>
                <th>{t("citations")}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {data.map((d) => (
                <tr key={d.id}>
                  <td>
                    <button type="button" className="link" lang="ne" onClick={() => go({ view: "draft", id: d.id })}>
                      {d.title}
                    </button>
                  </td>
                  <td className="fit">{matters.find((m) => m.id === d.matter)?.name}</td>
                  <td className="fit">{day(d.created)}</td>
                  <td className="fit">
                    <Counts counts={d.counts} />
                  </td>
                  <td className="menu-cell">
                    <Menu trigger={<Ellipsis size={16} />} title={t("more")}>
                      <Item
                        icon={Trash2}
                        danger
                        onClick={async () => {
                          if (!(await askSure(t("deleteDraft"), t("delete")))) return;
                          await api.deleteDraft(d.id).then(reload);
                        }}
                      >
                        {t("delete")}
                      </Item>
                      <h3>{t("moveTo")}</h3>
                      <MoveTo id={d.id} matter={d.matter} done={reload} />
                    </Menu>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

function MoveTo({ id, matter, done }: { id: number; matter: number | null; done: () => void }) {
  return <MatterItems current={matter} onPick={(m) => void api.moveDraft(id, m === matter ? null : m).then(done)} />;
}

export function DraftView({ id }: { id: number }) {
  const { data: d, error: loadError, reload } = useLoad(() => api.draft(id), [id]);
  const [only, setOnly] = useState<"problems" | "all">("problems");
  const [at, setAt] = useState(-1);
  const [error, setError] = useState("");
  const [rechecking, setRechecking] = useState(false);
  const pick = (i: number, from: "text" | "list") => {
    setAt(i);
    if (from === "text") setOnly((o) => (d?.report.items[i]?.level === "ok" ? "all" : o));
    setTimeout(() =>
      document
        .getElementById(from === "text" ? `item-${i}` : `mark-${i}`)
        ?.scrollIntoView({ block: "center", behavior: "smooth" }),
    );
  };
  if (loadError)
    return (
      <div className="scroll">
        <div className="column">
          <Problem code={loadError} />
        </div>
      </div>
    );
  if (!d) return null;
  const { items, counts, text } = d.report;
  const recheck = async () => {
    if (rechecking) return;
    setRechecking(true);
    try {
      // a PDF that's gone is checked as it was
      const pages = await pagesOf(d.path).catch((e) => (e === "gone" ? null : Promise.reject(e)));
      await api.recheck(id, pages);
      setError("");
      reload();
    } catch (e) {
      setError(codeOf(e));
    } finally {
      setRechecking(false);
    }
  };
  const save = () =>
    exportTo(d.title, (path) =>
      api.saveReport(
        path,
        id,
        items.map((i) => i.findings.map(finding)),
      ),
    );
  const shown = items.map((item, i) => ({ item, i })).filter(({ item }) => only === "all" || item.level !== "ok");
  return (
    <div className="draft">
      <header className="bar">
        <b lang="ne">{d.title}</b>
        <span className="acts">
          {rechecking && <span className="spinner" />}
          <button type="button" className="second" disabled={rechecking} onClick={() => void recheck()}>
            {t("recheck")}
          </button>
          <button type="button" className="second" onClick={() => void save()}>
            {t("export")}
          </button>
          <Menu
            className="second"
            trigger={
              <>
                {t("moveTo")} <ChevronDown size={14} />
              </>
            }
          >
            <MoveTo id={id} matter={d.matter} done={reload} />
          </Menu>
        </span>
      </header>
      {error && <Problem code={error} />}
      {d.report.damaged && <Problem code="damaged" />}
      <div className="draft-parts">
        <Page text={text} items={items} at={at} onPick={(i) => pick(i, "text")} />
        <div className="findings scroll">
          {items.length === 0 ? (
            <p className="aside">{t("noCitations")}</p>
          ) : (
            <Segments
              name={t("show")}
              value={only}
              options={[
                ["problems", `${t("problems")} ${n(items.length - counts.ok)}`],
                ["all", `${t("all")} ${n(items.length)}`],
              ]}
              onChange={setOnly}
            />
          )}
          {shown.map(({ item, i }) => (
            <FindingCard key={i} item={item} index={i} active={i === at} onPick={() => pick(i, "list")} />
          ))}
        </div>
      </div>
    </div>
  );
}

function Page({
  text,
  items,
  at,
  onPick,
}: {
  text: string;
  items: Checked[];
  at: number;
  onPick: (i: number) => void;
}) {
  // One span per item, plus spans for quotations that stand apart from their citation. Overlaps go to the earlier.
  const spans = items
    .flatMap((item, i) => {
      const qs = item.quotes?.length ? item.quotes : item.quote ? [item.quote] : [];
      return [
        { start: item.start, stop: item.stop, i, first: true },
        ...qs.filter((q) => q.start !== item.start).map((q) => ({ ...q, i, first: false })),
      ];
    })
    .sort((a, b) => a.start - b.start);
  const out: React.ReactNode[] = [];
  let from = 0;
  for (const s of spans) {
    if (s.start < from) continue;
    out.push(text.slice(from, s.start));
    out.push(
      <a
        key={s.start}
        id={s.first ? `mark-${s.i}` : undefined}
        role="button"
        tabIndex={0}
        className={`${items[s.i]!.level} ${s.first ? "" : "quoted"} ${at === s.i ? "now" : ""}`}
        onClick={() => onPick(s.i)}
        onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onPick(s.i))}
      >
        {text.slice(s.start, s.stop)}
      </a>,
    );
    from = s.stop;
  }
  out.push(text.slice(from));
  return (
    <div className="page scroll" lang="ne">
      <div>{out}</div>
    </div>
  );
}

function FindingCard({
  item,
  index,
  active,
  onPick,
}: {
  item: Checked;
  index: number;
  active: boolean;
  onPick: () => void;
}) {
  const style = useStyle();
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => void (active && ref.current?.scrollIntoView({ block: "nearest" })), [active]);
  const name = item.card
    ? citation(item.card, null, style)
    : item.law
      ? `${lawName(item.law)}${item.section ? `, ${sectionName(item.law, item.section.no)}` : ""}`
      : item.text;
  const open = () => {
    onPick();
    if (item.card) openDecision(item.card.id);
    else if (item.law)
      item.section
        ? peek({ kind: "section", law: item.law.id, no: item.section.no })
        : go({ view: "law", id: item.law.id });
  };
  return (
    <div ref={ref} id={`item-${index}`} className={`finding ${active ? "now" : ""}`}>
      <button type="button" className="title" lang="ne" onClick={open}>
        {name}
      </button>
      {item.findings.map((f, k) => (
        <One key={`${f.code}-${k}`} f={f} />
      ))}
      {item.options && (
        <p className="aside">
          {t("fits")}:{" "}
          {item.options.map((c) => (
            <button type="button" className="link" key={c.id} onClick={() => openDecision(c.id)}>
              {citation(c, null, style)}
            </button>
          ))}
        </p>
      )}
      {item.support && item.card && (
        <button
          type="button"
          className="passage"
          lang="ne"
          onClick={() => openDecision(item.card!.id, { slot: item.support!.slot, idx: item.support!.idx })}
        >
          <small>
            {t("nearest")}
            {item.support.n ? `, ${t("para", { n: plainNumber(item.support.n) })}` : ""}
          </small>
          <Rich text={item.support.text} spans={marked(item.support.marks)} />
        </button>
      )}
    </div>
  );
}

function One({ f }: { f: Finding }) {
  const I = ICON[f.level];
  const goes = f.by
    ? () => openDecision(f.by!.id, { slot: "reasoning", idx: f.by!.para, find: f.by!.sentence })
    : f.source?.card
      ? () =>
          openDecision(f.source!.card!.id, {
            slot: f.source!.slot ?? undefined,
            idx: f.source!.idx,
            find: f.source!.text.slice(f.source!.found.start, f.source!.found.stop),
          })
      : undefined;
  return (
    <div className={`one ${f.level}`}>
      <I size={15} strokeWidth={2} />
      <div>
        {goes ? (
          <button type="button" className="text" onClick={goes}>
            {finding(f)}
          </button>
        ) : (
          <span>{finding(f)}</span>
        )}
        {f.by && <q lang="ne">{f.by.sentence}</q>}
        {f.source && f.code !== "quote_exact" && f.source.found.match === "changed" && (
          <Diff diff={f.source.found.diff} after={f.source.text.slice(f.source.found.stop)} />
        )}
      </div>
    </div>
  );
}

/** The judgment's words, with what the draft left out and put in. */
export function Diff({ diff, after = "" }: { diff: Piece[]; after?: string }) {
  return (
    <p className="diff" lang="ne">
      {diff.map((d, i) =>
        d.op === "same" ? (
          <span key={i}>{d.text} </span>
        ) : d.op === "added" ? (
          <del key={i}>{d.text} </del>
        ) : (
          <ins key={i}>{d.text} </ins>
        ),
      )}
      <span className="rest">{after.trim().split(/\s+/).slice(0, 6).join(" ")}</span>
    </p>
  );
}

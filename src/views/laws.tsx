import { type ReactNode, useEffect, useRef, useState } from "react";
import { api, shell } from "../api.ts";
import { copy, CopyButton, marked, Problem, Rich, SaveMenu, Segments, useDebounced, useLoad } from "../bits.tsx";
import { isConstitution, lawName, sectionName } from "../format.ts";
import { loose, toAsciiDigits, toNepaliDigits } from "../nepali.ts";
import { get, go, peek, replace } from "../store.ts";
import { n, plainNumber, t } from "../strings.ts";
import type { FullLaw, LawCard, Section } from "../types.ts";
import { SearchBox } from "./decisions.tsx";
import { CitingRow } from "./reader.tsx";

export { sectionName };

type Kind = "act" | "rule" | "old";
const kindOf = (l: LawCard): Kind => (!l.hasText ? "old" : l.kind === "rules" || l.kind === "rule" ? "rule" : "act");
const LAW_PAGE = 150;

export function LawsView({ q: first }: { q: string }) {
  const [q, setQ] = useState(first);
  const [kind, setKind] = useState<Kind>("act");
  const [limit, setLimit] = useState(LAW_PAGE);
  const synced = useRef(first);
  const late = useDebounced(q, 160);
  useEffect(() => {
    if (first !== synced.current) {
      synced.current = first;
      setQ(first);
      setLimit(LAW_PAGE);
    }
  }, [first]);
  const { data: laws, error } = useLoad(() => api.laws(late), [late]);
  const { data: sections } = useLoad(async () => (late.trim().length > 2 ? api.sections(late) : []), [late]);
  useEffect(() => {
    if (late !== synced.current) {
      synced.current = late;
      replace({ view: "laws", q: late });
    }
  }, [late]);
  const list = laws?.filter((l) => late || kindOf(l) === kind) ?? [];
  const visible = late ? list.slice(0, 12) : list.slice(0, limit);
  const status = (l: LawCard) => l.repealed && <span className="tag bad">{t("repealed")}</span>;
  return (
    <div className="scroll">
      <div className="column">
        <SearchBox value={q} placeholder={t("searchLaws")} onChange={(v) => (setQ(v), setLimit(LAW_PAGE))} />
        <div className="filters">
          {!late && (
            <Segments
              name={t("kind")}
              value={kind}
              options={[
                ["act", t("act")],
                ["rule", t("rule")],
                ["old", t("old")],
              ]}
              onChange={(k) => (setKind(k), setLimit(LAW_PAGE))}
            />
          )}
        </div>
        {error && <Problem code={error} />}
        {visible.length > 0 && (
          <table className="table">
            <thead>
              <tr>
                <th>{t("laws")}</th>
                <th />
                <th className="num">{t("decisions")}</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((l) => (
                <tr key={l.id}>
                  <td>
                    <button type="button" className="link" lang="ne" onClick={() => go({ view: "law", id: l.id })}>
                      {lawName(l)}
                    </button>
                  </td>
                  <td className="fit">{status(l)}</td>
                  <td className="fit num">{l.cited ? n(l.cited) : ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {!late && visible.length < list.length && (
          <button type="button" className="second more" onClick={() => setLimit(limit + LAW_PAGE)}>
            {t("loadMore")}
          </button>
        )}
        {sections && sections.length > 0 && (
          <table className="table">
            <thead>
              <tr>
                <th>{t("sections")}</th>
              </tr>
            </thead>
            <tbody>
              {sections.map((s) => (
                <tr key={`${s.law.id}:${s.no}`}>
                  <td>
                    <button
                      type="button"
                      className="title"
                      lang="ne"
                      onClick={() => go({ view: "law", id: s.law.id, no: s.no })}
                    >
                      {lawName(s.law)}, {sectionName(s.law, s.no)}
                    </button>{" "}
                    {status(s.law)}
                    <p className="subject" lang="ne">
                      {s.title}
                    </p>
                    <button
                      type="button"
                      className="passage"
                      lang="ne"
                      onClick={() => go({ view: "law", id: s.law.id, no: s.no })}
                    >
                      <Rich text={s.text} spans={marked(s.marks)} />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {late && laws && sections && !list.length && !sections.length && <p className="aside">{t("nothing")}</p>}
      </div>
    </div>
  );
}

function SectionText({ law, s }: { law: Pick<LawCard, "id" | "title" | "year">; s: Section }) {
  return (
    <section className="section" id={`s-${s.no}`}>
      <header>
        <h3 lang="ne">
          <span className="pin">{toNepaliDigits(s.no)}</span>
          {s.title}
        </h3>
        <span className="acts">
          <CopyButton
            onClick={() =>
              void copy(`${lawName(law)}, ${isConstitution(law) ? "धारा" : "दफा"} ${toNepaliDigits(s.no)}`)
            }
          />
          <SaveMenu kind="section" id={law.id} place={s.no} text={s.text} />
        </span>
      </header>
      {s.text.split("\n").map((line, i) => (
        <p key={i} lang="ne" className={/^\([क-ह०-९\d]/.test(line) ? "sub" : ""}>
          {line}
        </p>
      ))}
      {s.uses > 0 && (
        <button
          type="button"
          className="uses"
          onClick={() => peek({ kind: "applying", law: { id: law.id, title: law.title, year: law.year }, no: s.no })}
        >
          {t("applied", { n: s.uses })}
        </button>
      )}
    </section>
  );
}

export function LawView({ id, no }: { id: number; no?: string }) {
  const { data: law, error } = useLoad(() => api.law(id), [id]);
  const [q, setQ] = useState("");
  const [openSchedules, setOpenSchedules] = useState(false);
  const findInput = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const focus = () => {
      if (get().side.length > 0) return;
      findInput.current?.focus();
      findInput.current?.select();
    };
    window.addEventListener("find", focus);
    return () => window.removeEventListener("find", focus);
  }, []);
  useEffect(() => {
    if (law && no) document.getElementById(`s-${no}`)?.scrollIntoView({ block: "start" });
  }, [law, no]);
  if (error)
    return (
      <div className="scroll">
        <div className="column">
          <Problem code={error} />
        </div>
      </div>
    );
  if (!law) return null;
  const wanted = q.trim();
  const shown = wanted
    ? law.sections.filter((s) => s.no === toAsciiDigits(wanted) || `${s.title} ${s.text}`.search(loose(wanted)) >= 0)
    : law.sections;
  const jump = (targetNo: string) => {
    if (q) setQ("");
    setTimeout(() => document.getElementById(`s-${targetNo}`)?.scrollIntoView({ block: "start" }));
  };
  const bigSchedules = law.schedules.length > 4000;
  return (
    <div className="law">
      {law.sections.length > 6 && <Contents law={law} onJump={jump} />}
      <div className="scroll">
        <div className="column paper">
          <h1 lang="ne">{lawName(law)}</h1>
          <p className="paper-ref">
            {law.amended && <span>{t("amendedTo", { date: plainNumber(law.amended) })}</span>}
            {law.cited > 0 && <span>{t("applied", { n: law.cited })}</span>}
            {law.page && (
              <button type="button" className="link" onClick={() => shell.link(law.page!)}>
                {t("pdf")}
              </button>
            )}
          </p>
          {law.repealed && (
            <button
              type="button"
              className="trouble overruled"
              onClick={() => go({ view: "law", id: law.repealed!.id, no: law.repealed!.section ?? undefined })}
            >
              {t(law.repealed.section ? "repealedBy" : "replacedBy", {
                by: `${lawName(law.repealed)}${law.repealed.section ? `, ${sectionName(law.repealed, law.repealed.section)}` : ""}`,
              })}
            </button>
          )}
          {law.hasText && law.certain < 0.98 && <p className="aside">{t("doubtful")}</p>}
          {law.preamble && !wanted && (
            <details className="fold">
              <summary>{t("preamble")}</summary>
              <section className="section">
                {law.preamble.split("\n").map((line, i) => (
                  <p key={i} lang="ne">
                    {line}
                  </p>
                ))}
              </section>
            </details>
          )}
          {!law.hasText && <OldSections law={law} />}
          {law.sections.length > 6 && (
            <input
              ref={findInput}
              className="within"
              value={q}
              placeholder={t("find")}
              aria-label={t("find")}
              onChange={(e) => setQ(e.target.value)}
            />
          )}
          {shown.map((s, i) => (
            <div key={s.no + i}>
              {s.chapter && s.chapter !== shown[i - 1]?.chapter && <h2 lang="ne">{s.chapter}</h2>}
              <SectionText law={law} s={s} />
            </div>
          ))}
          {law.schedules &&
            !wanted &&
            (bigSchedules ? (
              <details className="fold" open={openSchedules} onToggle={(e) => setOpenSchedules(e.currentTarget.open)}>
                <summary>{t("schedules")}</summary>
                {openSchedules && (
                  <section className="section">
                    {law.schedules.split("\n").map((line, i) => (
                      <p key={i} lang="ne">
                        {line}
                      </p>
                    ))}
                  </section>
                )}
              </details>
            ) : (
              <section className="section">
                <h2>{t("schedules")}</h2>
                {law.schedules.split("\n").map((line, i) => (
                  <p key={i} lang="ne">
                    {line}
                  </p>
                ))}
              </section>
            ))}
        </div>
      </div>
    </div>
  );
}

/** An old law with no text here still has the decisions that applied it. */
function OldSections({ law }: { law: FullLaw }) {
  const { data } = useLoad(() => api.applying(law.id, ""), [law.id]);
  return (
    <>
      <p className="aside">{t("noText")}</p>
      {data?.map((c) => (
        <CitingRow key={`${c.id}-${c.para}`} c={c} />
      ))}
    </>
  );
}

function Contents({ law, onJump }: { law: FullLaw; onJump: (no: string) => void }) {
  return (
    <nav className="contents" aria-label={t("contents")} lang="ne">
      {law.sections.map((s, i) => (
        <div key={s.no + i}>
          {s.chapter && s.chapter !== law.sections[i - 1]?.chapter && <h3>{s.chapter}</h3>}
          <button type="button" onClick={() => onJump(s.no)}>
            <span className="pin">{toNepaliDigits(s.no)}</span>
            <span>{s.title}</span>
          </button>
        </div>
      ))}
    </nav>
  );
}

export function Applying({
  law,
  no,
  tools,
}: {
  law: Pick<LawCard, "id" | "title" | "year">;
  no: string;
  tools: ReactNode;
}) {
  const { data } = useLoad(() => api.applying(law.id, no), [law.id, no]);
  return (
    <div className="reader">
      <header className="bar">
        <b lang="ne">{t("appliedTitle", { s: `${lawName(law)}, ${sectionName(law, no)}` })}</b>
        <span className="acts">{tools}</span>
      </header>
      <div className="scroll">
        <div className="column paper">
          {data?.map((c) => (
            <CitingRow key={`${c.id}-${c.para}`} c={c} />
          ))}
          {data && !data.length && <p className="aside">{t("nothing")}</p>}
        </div>
      </div>
    </div>
  );
}

export function SectionPeek({ law: id, no, tools }: { law: number; no: string; tools: ReactNode }) {
  const { data: law, error } = useLoad(() => api.law(id), [id]);
  if (!law) {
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
  const s = law.sections.find((x) => x.no === no);
  const hasContent = Boolean(s && (s.text || s.title));
  return (
    <div className="reader">
      <header className="bar">
        <b lang="ne">{lawName(law)}</b>
        <span className="acts">
          <button type="button" className="link" onClick={() => go({ view: "law", id, no })}>
            {t("expand")}
          </button>
          {tools}
        </span>
      </header>
      <div className="scroll">
        <div className="column paper">
          {law.repealed && (
            <p className="trouble overruled">
              {t(law.repealed.section ? "repealedBy" : "replacedBy", { by: lawName(law.repealed) })}
            </p>
          )}
          {hasContent && s ? <SectionText law={law} s={s} /> : <Bare law={law} no={no} />}
        </div>
      </div>
    </div>
  );
}
function Bare({ law, no }: { law: FullLaw; no: string }) {
  const { data } = useLoad(() => api.applying(law.id, no), [law.id, no]);
  return (
    <>
      <p className="aside">
        {sectionName(law, no)} · {t("noText")} {data ? n(data.length) : ""}
      </p>
      {data?.map((c) => (
        <CitingRow key={`${c.id}-${c.para}`} c={c} />
      ))}
    </>
  );
}

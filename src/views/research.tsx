import { Ellipsis, Pencil, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../api.ts";
import {
  Area,
  askName,
  askSure,
  copy,
  copyCitation,
  CopyButton,
  exportTo,
  Item,
  marked,
  MatterItems,
  Menu,
  Meta,
  Problem,
  Rich,
  SaveMenu,
  useDebounced,
  useLoad,
  useStyle,
} from "../bits.tsx";
import { citation, lawName, parties, reference, sectionName } from "../format.ts";
import { get, go, openDecision, peek, refresh, startAsk, useStore } from "../store.ts";
import { type Key, label, plainNumber, t } from "../strings.ts";
import type { Answer, Card, Conflict, Excerpt, Line, Statute, Step, Thread } from "../types.ts";

const direct = async (q: string): Promise<Card[]> => (/[०-९\d]/.test(q) && q.length < 90 ? api.direct(q) : []);

function Composer({
  placeholder,
  busy = false,
  onSend,
}: {
  placeholder: string;
  busy?: boolean;
  onSend: (q: string) => void;
}) {
  const [text, setText] = useState("");
  const style = useStyle();
  const field = useRef<HTMLTextAreaElement>(null);
  const typed = useDebounced(text, 120);
  // "९४०८" or "ने.का.प. २०७२ नि.नं. ९४०८" names a decision: offer to open it
  const { data: named } = useLoad(() => direct(typed), [typed]);
  const send = async () => {
    const q = text.trim();
    if (!q || busy) return;
    setText("");
    // Enter can come before the list does
    const list = typed === text ? named : await direct(q);
    if (list?.length === 1) openDecision(list[0]!.id);
    else onSend(q);
  };
  useEffect(() => field.current?.focus(), []);
  return (
    <div>
      <div className="query">
        <Area
          field={field}
          rows={1}
          value={text}
          placeholder={placeholder}
          aria-label={placeholder}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <button type="button" className="main" disabled={busy || !text.trim()} onClick={send}>
          {t("open")}
        </button>
      </div>
      {named && named.length > 0 && text && (
        <div className="named">
          {named.slice(0, 4).map((c) => (
            <button type="button" key={c.id} onClick={() => (openDecision(c.id), setText(""))}>
              <span className="ref">{reference(c, style)}</span>
              <span className="cut">{parties(c, style)}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

const STEPS: Record<Step["step"], Key> = { search: "searching", read: "reading", check: "checking", write: "writing" };
const Progress = ({ step }: { step: Step }) => (
  <div className="panel progress" role="status">
    <span className="spinner" />
    {t(STEPS[step.step], { done: step.done, of: step.of })}
    <button type="button" className="second" onClick={() => void api.stop()}>
      {t("stop")}
    </button>
  </div>
);

export function NewView({ matter }: { matter: number | null }) {
  const pending = useStore((s) => (s.pending && s.pending.thread === null ? s.pending : null));
  const error = useStore((s) => s.askError);
  const threads = useStore((s) => s.threads);
  const matters = useStore((s) => s.matters);
  const nameOf = (id: number | null) => matters.find((m) => m.id === id)?.name;
  if (pending) {
    return (
      <div className="scroll">
        <div className="column">
          <div className="head">
            <h1>{pending.question}</h1>
          </div>
          <Progress step={pending.step} />
        </div>
      </div>
    );
  }
  return (
    <div className="scroll">
      <div className="column">
        {nameOf(matter) && (
          <div className="head">
            <h1>{nameOf(matter)}</h1>
          </div>
        )}
        <div className="panel">
          <Composer placeholder={t("ask")} onSend={(q) => void startAsk(q, null, matter)} />
          {error && <Problem code={error} />}
        </div>
        {!matter && threads.length > 0 && (
          <table className="table">
            <thead>
              <tr>
                <th>{t("recent")}</th>
                <th className="fit">{t("matter")}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {threads.map((x) => (
                <tr key={x.id}>
                  <td>
                    <button type="button" className="link" onClick={() => go({ view: "thread", id: x.id })}>
                      {x.title}
                    </button>
                  </td>
                  <td className="fit">{nameOf(x.matter)}</td>
                  <td className="menu-cell">
                    <ThreadMenu thread={x} />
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

function ThreadMenu({ thread }: { thread: Thread }) {
  return (
    <Menu trigger={<Ellipsis size={16} />} title={t("more")}>
      <Item
        icon={Pencil}
        onClick={async () => {
          const name = await askName(t("rename"), thread.title);
          if (name) await api.renameThread(thread.id, name).then(refresh);
        }}
      >
        {t("rename")}
      </Item>
      <Item
        icon={Trash2}
        danger
        onClick={async () => {
          if (await askSure(t("deleteThread"), t("delete"))) await api.deleteThread(thread.id).then(refresh);
        }}
      >
        {t("delete")}
      </Item>
      <h3>{t("moveTo")}</h3>
      <MatterItems
        current={thread.matter}
        onPick={(m) => void api.moveThread(thread.id, m === thread.matter ? null : m).then(refresh)}
      />
    </Menu>
  );
}

export function ThreadView({ id }: { id: number }) {
  const serial = useStore((s) => s.threadSerial);
  const { data, error: loadError } = useLoad(() => api.thread(id), [id, serial]);
  const pending = useStore((s) => (s.pending && s.pending.thread === id ? s.pending : null));
  const error = useStore((s) => s.askError);
  const end = useRef<HTMLDivElement>(null);
  const count = data?.length ?? 0;
  useEffect(() => {
    if (pending) end.current?.scrollIntoView({ block: "end", behavior: "smooth" });
  }, [pending?.question]);
  useEffect(() => {
    if (count > 1) document.querySelector(".message:last-of-type")?.scrollIntoView({ block: "start" });
  }, [count]);
  if (loadError)
    return (
      <div className="scroll">
        <div className="column">
          <Problem code={loadError} />
        </div>
      </div>
    );
  if (!data) return null;
  if (!data.length && !pending)
    return (
      <div className="scroll">
        <div className="column">
          <p className="aside">{t("notFound")}</p>
        </div>
      </div>
    );
  return (
    <>
      <div className="scroll">
        <div className="column">
          {data.map((m) => (
            <Message key={m.id} answer={m.answer} message={m.id} />
          ))}
          {pending && (
            <article className="message">
              <div className="head">
                <h1>{pending.question}</h1>
              </div>
              <Progress step={pending.step} />
            </article>
          )}
          {error && <Problem code={error} />}
          <div ref={end} />
        </div>
      </div>
      <div className="dock">
        <div className="column">
          <Composer placeholder={t("followUp")} busy={!!pending} onSend={(q) => void startAsk(q, id)} />
        </div>
      </div>
    </>
  );
}

const openExcerpt = (e: Excerpt) => openDecision(e.card.id, { slot: e.slot, idx: e.idx, find: e.text });
const openStatute = (s: Statute) => peek({ kind: "section", law: s.law, no: s.no });

function Cites({ line, answer }: { line: Line; answer: Answer }) {
  return line.cites.map((n) => {
    const e = answer.excerpts[n - 1];
    const s = answer.statutes.find((x) => x.n === n);
    if (!e && !s) return null;
    return (
      <button
        type="button"
        key={n}
        className={`chip ${e?.bad?.treatment === "overruled" || s?.repealed ? "bad" : ""}`}
        title={e ? citation(e.card, e.pin, get().prefs.style) : section(s!)}
        onClick={() => (e ? openExcerpt(e) : openStatute(s!))}
      >
        {e ? plainNumber(n) : sectionName(s!, s!.no)}
      </button>
    );
  });
}

const section = (s: Statute) => `${lawName(s)}, ${sectionName(s, s.no)}`;

function asText(a: Answer) {
  const source = (n: number) => {
    const e = a.excerpts[n - 1];
    const s = a.statutes.find((x) => x.n === n);
    return e ? `(${citation(e.card, e.pin, get().prefs.style)})` : s ? `(${section(s)})` : "";
  };
  const say = (l: Line) => [l.text, ...l.cites.map(source)].filter(Boolean).join(" ");
  const old = a.lines.filter((l) => l.old).map(say);
  return [...a.lines.filter((l) => !l.old).map(say), ...(old.length ? [t("oldLaw"), ...old] : [])].join("\n\n");
}

function Message({ answer: a, message }: { answer: Answer; message: number }) {
  const empty = !a.excerpts.length && !a.statutes.length;
  const now = a.lines.filter((l) => !l.old);
  const old = a.lines.filter((l) => l.old);
  const say = (l: Line, i: number) => (
    <p key={`${i}-${l.text.slice(0, 24)}`} className="said">
      {l.text}
      <Cites line={l} answer={a} />
    </p>
  );
  return (
    <article className="message">
      <div className="head">
        <h1>{a.question}</h1>
        {a.lines.length > 0 && (
          <button type="button" className="second" onClick={() => void copy(asText(a))}>
            {t("copy")}
          </button>
        )}
        <button
          type="button"
          className="second"
          onClick={() => void exportTo(a.question, (path) => api.saveAnswer(path, message))}
        >
          {t("export")}
        </button>
      </div>
      {a.asked !== a.question && <p className="aside">{t("searchedAs", { q: a.asked })}</p>}
      {a.model?.problem && <Problem code={a.model.problem} />}
      {a.model && !a.model.problem && !empty && (a.indirect || !a.lines.length) && (
        <p className="aside">{t("noAnswer")}</p>
      )}
      {empty && <p className="aside">{t("nothing")}</p>}
      {now.length + a.struck.length > 0 && (
        <section className="panel">
          {now.map(say)}
          {a.struck.length > 0 && (
            <details className="struck">
              <summary>{t(a.struck.length === 1 ? "struck" : "struckMany", { n: a.struck.length })}</summary>
              {a.struck.map((l, i) => (
                <p key={`${i}-${l.text.slice(0, 24)}`}>
                  <s>{l.text}</s> <span className="why">{t(`why_${l.why}`)}</span>
                </p>
              ))}
            </details>
          )}
        </section>
      )}
      {old.length > 0 && (
        <section className="panel">
          <h2>{t("oldLaw")}</h2>
          {old.map(say)}
        </section>
      )}
      {a.conflicts.length > 0 && (
        <section className="panel">
          <h2>{t("conflicts")}</h2>
          {a.conflicts.map((c) => (
            <ConflictRow key={`${c.kind}${c.a}`} c={c} a={a} />
          ))}
        </section>
      )}
      {a.statutes.length > 0 && (
        <section className="panel">
          <h2>{t("laws")}</h2>
          {a.statutes.map((s) => (
            <button type="button" className="statute" key={s.n} onClick={() => openStatute(s)}>
              <b lang="ne">{section(s)}</b>
              <span lang="ne">{s.heading}</span>
              {s.repealed && <span className="tag bad">{t("repealed")}</span>}
            </button>
          ))}
        </section>
      )}
      {a.excerpts.length > 0 && (
        <section className="panel">
          <h2>{t("decisions")}</h2>
          {a.excerpts.map((e, i) => (
            <ExcerptRow key={e.n} e={e} again={a.excerpts[i - 1]?.card.id === e.card.id} />
          ))}
        </section>
      )}
    </article>
  );
}

function ConflictRow({ c, a }: { c: Conflict; a: Answer }) {
  const style = useStyle();
  const chip = (n: number) => `[${plainNumber(n)}]`;
  if (c.kind === "repealed") {
    const s = a.statutes.find((x) => x.n === c.a)!;
    return (
      <button type="button" className="conflict" onClick={() => openStatute(s)}>
        {t("isRepealed", { a: lawName(s), by: plainNumber(c.note) })}
      </button>
    );
  }
  if (c.kind === "opposed") {
    return (
      <p className="conflict">
        {t("opposed", { a: chip(c.a), b: c.b!.map(chip).join(", ") })}
        {[c.a, ...c.b!].map((n) => (
          <button type="button" key={n} onClick={() => openExcerpt(a.excerpts[n - 1]!)}>
            {chip(n)} {reference(a.excerpts[n - 1]!.card, style)}
          </button>
        ))}
      </p>
    );
  }
  const by = c.by!;
  return (
    <button
      type="button"
      className="conflict"
      onClick={() => openDecision(by.id, { slot: "reasoning", idx: by.para, find: by.sentence })}
    >
      {t(c.kind === "overruled" ? "isOverruled" : "isDoubted", {
        a: chip(c.a),
        by: `${reference(by, style)}${by.bench ? ` (${label(by.bench)})` : ""}`,
      })}
      <q lang="ne">{by.sentence}</q>
    </button>
  );
}

/** again: another passage from the judgment above it, so its name isn't repeated. */
function ExcerptRow({ e, again }: { e: Excerpt; again: boolean }) {
  const style = useStyle();
  return (
    <div className={`excerpt ${again ? "again" : ""}`}>
      <span className="n">{plainNumber(e.n)}</span>
      <div>
        <div className="excerpt-head">
          {again ? (
            <span className="meta">{e.pin ? t("para", { n: plainNumber(e.pin) }) : t("headnotes")}</span>
          ) : (
            <button type="button" className="title" lang="ne" onClick={() => openExcerpt(e)}>
              {parties(e.card, style)}
            </button>
          )}
          {e.stance !== "rule" && (
            <span className={`tag ${e.stance === "yes" ? "for" : "against"}`}>{t(e.stance)}</span>
          )}
          {e.slot === "separate" && <span className="tag">{t("separate")}</span>}
          {e.old && (
            <span
              className="tag"
              title={t("appliedOld", {
                law: `${lawName(e.old)}${e.old.no ? `, ${sectionName(e.old, e.old.no)}` : ""}`,
              })}
            >
              {t("oldLaw")}
            </span>
          )}
          <span className="acts">
            <CopyButton onClick={() => void copyCitation(e.card, e.pin)} />
            <SaveMenu kind="decision" id={e.card.id} place={e.pin ? String(e.pin) : ""} text={e.text} />
          </span>
        </div>
        {!again && <Meta card={e.card} pin={e.pin} />}
        <button type="button" className="passage" lang="ne" onClick={() => openExcerpt(e)}>
          <Rich text={e.text} spans={marked(e.marks)} />
        </button>
      </div>
    </div>
  );
}

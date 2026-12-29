import { Archive, ArchiveRestore, ChevronDown, Pencil, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api.ts";
import {
  Area,
  askName,
  askSure,
  copyCitation,
  CopyButton,
  exportTo,
  Item,
  IconButton,
  Menu,
  Meta,
  useLoad,
  useStyle,
} from "../bits.tsx";
import { lawName, parties, sectionName } from "../format.ts";
import { go, openDecision, peek, refresh, useStore } from "../store.ts";
import { n, t } from "../strings.ts";

export function MattersView() {
  const matters = useStore((s) => s.matters);
  const add = async () => {
    const name = await askName(t("newMatter"));
    if (!name) return;
    const id = await api.addMatter(name);
    await refresh();
    go({ view: "matter", id });
  };
  return (
    <div className="scroll">
      <div className="column">
        <div className="head">
          <button type="button" className="main" onClick={() => void add()}>
            {t("newMatter")}
          </button>
        </div>
        {matters.length > 0 && (
          <table className="table">
            <thead>
              <tr>
                <th>{t("matter")}</th>
                <th />
                <th className="num">{t("savedItems")}</th>
              </tr>
            </thead>
            <tbody>
              {[...matters]
                .sort((a, b) => Number(!!a.closed) - Number(!!b.closed))
                .map((m) => (
                  <tr key={m.id}>
                    <td>
                      <button type="button" className="link" onClick={() => go({ view: "matter", id: m.id })}>
                        {m.name}
                      </button>
                    </td>
                    <td className="fit">{m.closed && <span className="tag">{t("closed")}</span>}</td>
                    <td className="fit num">{m.items ? n(m.items) : ""}</td>
                  </tr>
                ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

export function MatterView({ id }: { id: number }) {
  const matter = useStore((s) => s.matters.find((m) => m.id === id));
  const threads = useStore((s) => s.threads).filter((x) => x.matter === id);
  const { data: items, reload } = useLoad(() => api.saved(id), [id, matter?.items]);
  const { data: drafts } = useLoad(() => api.drafts(), [id]);
  const [note, setNote] = useState(matter?.note ?? "");
  useEffect(() => setNote(matter?.note ?? ""), [matter?.id]);
  if (!matter)
    return (
      <div className="scroll">
        <div className="column">
          <p className="aside">{t("notFound")}</p>
        </div>
      </div>
    );
  const decisions = items?.filter((i) => i.card) ?? [];
  const laws = items?.filter((i) => i.law) ?? [];
  const change = async (call: Promise<unknown>) => (await call, await refresh());
  return (
    <div className="scroll">
      <div className="column file">
        <header className="head">
          <h1>{matter.name}</h1>
          {matter.closed && <span className="tag">{t("closed")}</span>}
          <span className="acts">
            <button type="button" className="second" onClick={() => go({ view: "new", matter: id })}>
              {t("new")}
            </button>
            {items && items.length > 0 && (
              <button
                type="button"
                className="second"
                onClick={() => void exportTo(matter.name, (path) => api.saveMatter(path, id))}
              >
                {t("export")}
              </button>
            )}
            <Menu
              className="second"
              trigger={
                <>
                  {t("more")} <ChevronDown size={14} />
                </>
              }
            >
              <Item
                icon={Pencil}
                onClick={async () => {
                  const name = await askName(t("rename"), matter.name);
                  if (name) await change(api.editMatter(id, name, matter.note));
                }}
              >
                {t("rename")}
              </Item>
              <Item
                icon={matter.closed ? ArchiveRestore : Archive}
                onClick={() => void change(api.closeMatter(id, !matter.closed))}
              >
                {t(matter.closed ? "reopen" : "closeMatter")}
              </Item>
              <Item
                icon={Trash2}
                danger
                onClick={async () => {
                  if (items?.length && !(await askSure(t("deleteMatter", { name: matter.name }), t("delete")))) return;
                  await change(api.deleteMatter(id));
                  go({ view: "matters" });
                }}
              >
                {t("delete")}
              </Item>
            </Menu>
          </span>
        </header>
        <Note
          value={note}
          onChange={setNote}
          onSave={() => note !== matter.note && void change(api.editMatter(id, matter.name, note))}
        />
        <Links
          name={t("research")}
          rows={threads.map((x) => [x.id, x.title, () => go({ view: "thread", id: x.id })])}
        />
        <Links
          name={t("drafts")}
          rows={(drafts ?? [])
            .filter((d) => d.matter === id)
            .map((d) => [d.id, d.title, () => go({ view: "draft", id: d.id })])}
        />
        {(
          [
            ["decisions", decisions],
            ["laws", laws],
          ] as const
        ).map(
          ([name, list]) =>
            list.length > 0 && (
              <section key={name}>
                <h2>{t(name)}</h2>
                <table className="table">
                  <tbody>
                    {list.map((s) => (
                      <Kept key={s.id} s={s} onChange={() => void refresh().then(reload)} />
                    ))}
                  </tbody>
                </table>
              </section>
            ),
        )}
      </div>
    </div>
  );
}

function Links({ name, rows }: { name: string; rows: [id: number, text: string, open: () => void][] }) {
  if (!rows.length) return null;
  return (
    <section>
      <h2>{name}</h2>
      <table className="table">
        <tbody>
          {rows.map(([id, text, open]) => (
            <tr key={id}>
              <td>
                <button type="button" className="link" onClick={open}>
                  {text}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function Note({ value, onChange, onSave }: { value: string; onChange: (v: string) => void; onSave: () => void }) {
  return (
    <Area
      className="jot"
      rows={1}
      value={value}
      placeholder={t("addNote")}
      aria-label={t("addNote")}
      onChange={(e) => onChange(e.target.value)}
      onBlur={onSave}
    />
  );
}

function Kept({ s, onChange }: { s: Awaited<ReturnType<typeof api.saved>>[number]; onChange: () => void }) {
  const style = useStyle();
  const [note, setNote] = useState(s.note);
  useEffect(() => setNote(s.note), [s.id, s.note]);
  const open = () =>
    s.card
      ? openDecision(s.card.id, s.text ? { slot: "reasoning", find: s.text } : undefined)
      : peek({ kind: "section", law: s.ref, no: s.place });
  return (
    <tr>
      <td>
        <div className="excerpt-head">
          <button type="button" className="title" lang="ne" onClick={open}>
            {s.card ? parties(s.card, style) : `${lawName(s.law!)}, ${sectionName(s.law!, s.place)}`}
          </button>
          <span className="acts">
            {s.card && <CopyButton onClick={() => void copyCitation(s.card!, Number(s.place) || null)} />}
            <IconButton icon={Trash2} title={t("remove")} onClick={() => void api.unsave(s.id).then(onChange)} />
          </span>
        </div>
        {s.card && <Meta card={s.card} pin={Number(s.place) || null} />}
        {s.text && (
          <button type="button" className="passage" lang="ne" onClick={open}>
            {s.text}
          </button>
        )}
        <Note
          value={note}
          onChange={setNote}
          onSave={() => note !== s.note && void api.annotate(s.id, note).then(onChange)}
        />
      </td>
    </tr>
  );
}

import { useEffect, useState } from "react";
import { api, codeOf, shell } from "../api.ts";
import { Problem, Segments, Select, useLoad } from "../bits.tsx";
import { reference } from "../format.ts";
import { readModel, setPrefs, startUpdateLibrary, useStore } from "../store.ts";
import { n, plainNumber, t } from "../strings.ts";

const PROVIDERS: Record<string, { name: string; url: string; key: boolean; model: string }> = {
  deepseek: { name: "DeepSeek", url: "https://api.deepseek.com/v1", key: true, model: "deepseek-flash" },
  openai: { name: "OpenAI", url: "https://api.openai.com/v1", key: true, model: "" },
  openrouter: {
    name: "OpenRouter",
    url: "https://openrouter.ai/api/v1",
    key: true,
    model: "deepseek/deepseek-v4.1-flash",
  },
  ollama: { name: "Ollama", url: "http://localhost:11434/v1", key: false, model: "" },
  lmstudio: { name: "LM Studio", url: "http://localhost:1234/v1", key: false, model: "" },
};
const providerOf = (url?: string) =>
  !url ? "none" : (Object.keys(PROVIDERS).find((k) => PROVIDERS[k]!.url === url) ?? "custom");

export function SettingsView() {
  const prefs = useStore((s) => s.prefs);
  const { data: version } = useLoad(() => shell.version(), []);
  const example = { number: 9408, year: 2072, issue: "5" };
  return (
    <div className="scroll">
      <div className="column settings">
        <section className="panel">
          <h2>{t("general")}</h2>
          <Row name={t("language")}>
            <Segments
              name={t("language")}
              value={prefs.language}
              options={[
                ["en", "English"],
                ["ne", "नेपाली"],
              ]}
              onChange={(language) => setPrefs({ language })}
            />
          </Row>
          <Row name={t("theme")}>
            <Segments
              name={t("theme")}
              value={prefs.theme}
              options={[
                ["light", t("light")],
                ["dark", t("dark")],
                ["system", t("system")],
              ]}
              onChange={(theme) => setPrefs({ theme })}
            />
          </Row>
          <Row name={t("textSize")}>
            <Segments
              name={t("textSize")}
              value={String(prefs.size)}
              options={[
                ["15", t("small")],
                ["17", t("medium")],
                ["19", t("large")],
                ["21", t("largest")],
              ]}
              onChange={(s) => setPrefs({ size: Number(s) })}
            />
          </Row>
          <Row name={t("citeStyle")}>
            <Segments
              name={t("citeStyle")}
              value={prefs.style}
              options={[
                ["ne", reference(example, "ne")],
                ["en", reference(example, "en")],
              ]}
              onChange={(style) => setPrefs({ style })}
            />
          </Row>
        </section>
        <ModelRows />
        <section className="panel">
          <h2>{t("library")}</h2>
          <LibraryRows />
          <Row name={t("version")}>{plainNumber(version)}</Row>
        </section>
      </div>
    </div>
  );
}

const Row = ({ name = "", children }: { name?: string; children: React.ReactNode }) => (
  <div className="setting">
    <span>{name}</span>
    <div>{children}</div>
  </div>
);

function ModelRows() {
  const { data, reload } = useLoad(() => api.settings(), []);
  const [provider, setProvider] = useState("");
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");
  const [key, setKey] = useState("");
  const [kept, setKept] = useState(false);
  const [names, setNames] = useState<string[]>([]);
  const [state, setState] = useState<"" | "busy" | "works">("");
  const [error, setError] = useState("");
  useEffect(() => {
    if (!data) return;
    setProvider((now) => (now === "custom" && !data.modelUrl ? now : providerOf(data.modelUrl))); // "custom" has no address until one is typed
    setUrl(data.modelUrl ?? "");
    setName(data.modelName ?? "");
    void shell.hasKey().then(setKept);
  }, [data]);
  const store = async (change: { modelUrl?: string; modelName?: string }) => {
    try {
      for (const [k, v] of Object.entries(change)) await api.set(k, v);
      await readModel();
      setState("");
      setError("");
      return true;
    } catch (e) {
      setError(codeOf(e));
      return false;
    }
  };
  const list = (at: string) => api.models(at).then(setNames, () => setNames([]));
  useEffect(
    () => void (url && provider !== "none" && (kept || !PROVIDERS[provider]?.key) && list(url)),
    [url, provider, kept],
  );
  if (!data) return null;
  // one service's key is never sent to another
  const forget = async () => {
    await shell.key(null);
    setKept(false);
    setKey("");
    setState("");
  };
  const saveKey = async () => {
    const trimmed = key.trim();
    if (!trimmed) return;
    await shell.key(trimmed);
    setKey("");
    setKept(true);
    setState("");
    setError("");
    if (url.trim()) void list(url.trim());
  };
  const saveUrl = async () => {
    const trimmed = url.trim();
    if (trimmed === (data.modelUrl ?? "")) return true;
    if (kept && data.modelUrl) await forget();
    const ok = await store({ modelUrl: trimmed });
    if (ok) reload();
    return ok;
  };
  const saveName = async () => {
    const trimmed = name.trim();
    if (trimmed === (data.modelName ?? "")) return true;
    const ok = await store({ modelName: trimmed });
    if (ok) reload();
    return ok;
  };
  const needsKey = provider !== "none" && (PROVIDERS[provider]?.key ?? true);
  return (
    <section className="panel">
      <h2>{t("answers")}</h2>
      <Row name={t("provider")}>
        <Select
          name={t("provider")}
          value={provider}
          options={[
            ["none", t("none")],
            ...Object.entries(PROVIDERS).map(([k, p]) => [k, p.name] as [string, string]),
            ["custom", t("custom")],
          ]}
          onChange={async (v) => {
            const p = PROVIDERS[v];
            setProvider(v);
            setNames([]);
            setUrl(p?.url ?? "");
            setName(p?.model ?? "");
            await forget();
            await store({ modelUrl: p?.url ?? "", modelName: p?.model ?? "" });
            reload();
          }}
        />
      </Row>
      {provider === "custom" && (
        <Row name={t("address")}>
          <input
            aria-label={t("address")}
            value={url}
            placeholder="https://…/v1"
            spellCheck={false}
            onChange={(e) => setUrl(e.target.value)}
            onBlur={() => void saveUrl()}
            onKeyDown={(e) => e.key === "Enter" && void saveUrl()}
          />
        </Row>
      )}
      {needsKey && (
        <Row name={t("apiKey")}>
          <input
            type="password"
            aria-label={t("apiKey")}
            value={key}
            placeholder={kept ? t("keySaved") : ""}
            autoComplete="off"
            onChange={(e) => setKey(e.target.value)}
            onBlur={() => void saveKey()}
            onKeyDown={(e) => e.key === "Enter" && void saveKey()}
          />
          {kept && !key && (
            <button type="button" className="second" onClick={() => void forget()}>
              {t("remove")}
            </button>
          )}
        </Row>
      )}
      {provider !== "none" && (
        <Row name={t("model")}>
          <input
            list="models"
            aria-label={t("model")}
            value={name}
            spellCheck={false}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => void saveName()}
            onKeyDown={(e) => e.key === "Enter" && void saveName()}
          />
          <datalist id="models">
            {names.map((m) => (
              <option key={m} value={m} />
            ))}
          </datalist>
        </Row>
      )}
      {provider !== "none" && name.trim() && (
        <Row>
          <button
            type="button"
            className="second"
            disabled={state === "busy"}
            onClick={async () => {
              setState("busy");
              setError("");
              try {
                if (provider === "custom" && !(await saveUrl())) {
                  setState("");
                  return;
                }
                if (key.trim()) await saveKey();
                if (!(await saveName())) {
                  setState("");
                  return;
                }
                const ok = await api.tryModel();
                setState(ok ? "works" : "");
                if (!ok) setError("missing");
              } catch (e) {
                setState("");
                setError(codeOf(e));
              }
            }}
          >
            {t("test")}
          </button>
          {state === "busy" && <span className="spinner" />}
          {state === "works" && <span className="ok">{t("works")}</span>}
        </Row>
      )}
      {error && <Problem code={error} />}
    </section>
  );
}

function LibraryRows() {
  const state = useStore((s) => s.updating);
  const { data, reload } = useLoad(() => api.stats(), [state.text]);
  return (
    <>
      <Row>
        {data &&
          t("libraryCount", {
            d: n(data.decisions),
            l: n(data.laws),
            from: plainNumber(data.from),
            to: plainNumber(data.to),
          })}
      </Row>
      <Row>
        <button
          type="button"
          className="second"
          disabled={state.busy}
          onClick={() => void startUpdateLibrary().then(reload)}
        >
          {state.busy && state.count ? t("updating", { n: state.count }) : t("update")}
        </button>
        {state.busy && <span className="spinner" />}
        {state.text && <span className="ok">{state.text}</span>}
      </Row>
      {state.error && <Problem code={state.error} />}
    </>
  );
}

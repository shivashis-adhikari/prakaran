import { isTauri } from "@tauri-apps/api/core";
import { ArrowLeft, ArrowRight, Search, Settings, X } from "lucide-react";
import { useEffect } from "react";
import { MAC, on, shell } from "./api.ts";
import { Dialog, Guard, IconButton, Toast } from "./bits.tsx";
import { Logo } from "./logo.tsx";
import { Palette } from "./palette.tsx";
import { back, forward, get, go, type Route, set, setPrefs, sideBack, sideClose, useStore } from "./store.ts";
import { type Key, t } from "./strings.ts";
import { DecisionsView } from "./views/decisions.tsx";
import { DraftsView, DraftView, openDraft } from "./views/drafts.tsx";
import { Applying, LawsView, LawView, SectionPeek } from "./views/laws.tsx";
import { MattersView, MatterView } from "./views/matter.tsx";
import { Reader } from "./views/reader.tsx";
import { NewView, ThreadView } from "./views/research.tsx";
import { SettingsView } from "./views/settings.tsx";
import { ToolsView } from "./views/tools.tsx";

export const COMMANDS: Record<string, () => void> = {
  new: () => go({ view: "new" }),
  research: () => go({ view: "new" }),
  decisions: () => go({ view: "decisions", q: "", filters: {} }),
  laws: () => go({ view: "laws", q: "" }),
  drafts: () => go({ view: "drafts" }),
  tools: () => go({ view: "tools", tool: "limitation" }),
  matters: () => go({ view: "matters" }),
  settings: () => go({ view: "settings" }),
  "open-draft": () => void openDraft(),
  palette: () => set({ palette: !get().palette }),
  find: () => window.dispatchEvent(new Event("find")),
  back,
  forward,
};

// By key position (e.code), so they work with Caps Lock on or a Nepali keyboard.
const SHORTCUTS: Record<string, string> = {
  "Mod+KeyN": "new",
  "Mod+KeyO": "open-draft",
  "Mod+KeyK": "palette",
  "Mod+KeyF": "find",
  "Mod+Comma": "settings",
  "Alt+ArrowLeft": "back",
  "Alt+ArrowRight": "forward",
  "Mod+BracketLeft": "back",
  "Mod+BracketRight": "forward",
  "Mod+Digit1": "new",
  "Mod+Digit2": "decisions",
  "Mod+Digit3": "laws",
  "Mod+Digit4": "drafts",
  "Mod+Digit5": "tools",
};

function View() {
  const route = useStore((s) => s.route);
  switch (route.view) {
    case "new":
      return <NewView matter={route.matter ?? null} />;
    case "thread":
      return <ThreadView key={route.id} id={route.id} />;
    case "decisions":
      return <DecisionsView route={route} />;
    case "decision":
      return <Reader key={route.id} id={route.id} at={route.at} full />;
    case "laws":
      return <LawsView q={route.q} />;
    case "law":
      return <LawView key={route.id} id={route.id} no={route.no} />;
    case "drafts":
      return <DraftsView />;
    case "draft":
      return <DraftView key={route.id} id={route.id} />;
    case "matters":
      return <MattersView />;
    case "matter":
      return <MatterView key={route.id} id={route.id} />;
    case "tools":
      return <ToolsView tool={route.tool} />;
    case "settings":
      return <SettingsView />;
  }
}

function SidePanel() {
  const side = useStore((s) => s.side);
  const split = useStore((s) => s.prefs.split);
  const top = side.at(-1);
  useEffect(() => {
    if (!top) return;
    const close = (e: KeyboardEvent) =>
      e.key === "Escape" && !document.querySelector("dialog[open], :popover-open") && sideClose();
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [top]);
  if (!top) return null;

  const drag = (e: React.PointerEvent) => {
    e.preventDefault();
    const target = e.currentTarget;
    target.setPointerCapture?.(e.pointerId);
    const area = document.querySelector(".stage")!.getBoundingClientRect();
    const move = (m: PointerEvent) =>
      set({ prefs: { ...get().prefs, split: Math.min(0.68, Math.max(0.3, (area.right - m.clientX) / area.width)) } });
    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      setPrefs({});
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };
  const tools = (
    <>
      {side.length > 1 && <IconButton icon={ArrowLeft} title={t("back")} onClick={sideBack} />}
      <IconButton icon={X} title={t("close")} onClick={sideClose} />
    </>
  );
  return (
    <aside className="side" style={{ flexBasis: `${split * 100}%` }}>
      <div className="grip" onPointerDown={drag} />
      {top.kind === "decision" ? (
        <Reader key={`${top.id}:${JSON.stringify(top.at)}`} id={top.id} at={top.at} tools={tools} />
      ) : top.kind === "applying" ? (
        <Applying key={`${top.law.id}:${top.no}`} law={top.law} no={top.no} tools={tools} />
      ) : (
        <SectionPeek key={`${top.law}:${top.no}`} law={top.law} no={top.no} tools={tools} />
      )}
    </aside>
  );
}

const SECTIONS: [command: string, name: Key, views: Route["view"][]][] = [
  ["research", "research", ["new", "thread"]],
  ["decisions", "decisions", ["decisions", "decision"]],
  ["laws", "laws", ["laws", "law"]],
  ["drafts", "drafts", ["drafts", "draft"]],
  ["tools", "tools", ["tools"]],
  ["matters", "matters", ["matters", "matter"]],
];

function Top() {
  const { view } = useStore((s) => s.route);
  const canBack = useStore((s) => s.past.length > 0);
  const canForward = useStore((s) => s.future.length > 0);
  return (
    <header className="top" data-tauri-drag-region>
      <IconButton icon={ArrowLeft} title={t("back")} disabled={!canBack} onClick={back} />
      <IconButton icon={ArrowRight} title={t("forward")} disabled={!canForward} onClick={forward} />
      <span className="brand">
        <Logo size={24} /> Prakaran
      </span>
      <nav>
        {SECTIONS.map(([command, name, views]) => (
          <button
            type="button"
            key={command}
            aria-current={views.includes(view) ? "page" : undefined}
            onClick={COMMANDS[command]}
          >
            {t(name)}
          </button>
        ))}
      </nav>
      <span className="end">
        <IconButton icon={Search} title={t("open")} onClick={COMMANDS.palette!} />
        <IconButton icon={Settings} title={t("settings")} active={view === "settings"} onClick={COMMANDS.settings!} />
      </span>
    </header>
  );
}

export function App() {
  const palette = useStore((s) => s.palette);
  const route = useStore((s) => s.route);
  const side = useStore((s) => s.side);
  useStore((s) => s.prefs.language); // every word on screen changes with it
  useEffect(shell.ready, []); // the window stays hidden until now
  useEffect(() => on("go", (command) => COMMANDS[command]?.()), []);
  useEffect(() => on("drop", (path) => typeof path === "string" && void openDraft(path)), []); // anywhere
  useEffect(() => {
    if (MAC && isTauri()) return; // the menu bar has these
    const press = (e: KeyboardEvent) => {
      if (e.shiftKey) return;
      const mod = MAC ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      const prefix = mod ? "Mod+" : e.altKey && !e.ctrlKey && !e.metaKey ? "Alt+" : "";
      if (!prefix) return;
      const command = SHORTCUTS[prefix + e.code];
      if (command) (e.preventDefault(), COMMANDS[command]!());
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, []);

  return (
    <div className="app">
      <Top />
      <div className="stage">
        <main>
          <Guard at={route}>
            <View />
          </Guard>
        </main>
        <Guard at={side}>
          <SidePanel />
        </Guard>
      </div>
      <Guard at={palette}>{palette && <Palette />}</Guard>
      <Dialog />
      <Toast />
    </div>
  );
}

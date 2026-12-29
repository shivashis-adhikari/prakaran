import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { type EventCallback, listen } from "@tauri-apps/api/event";
import type { Host } from "./api.ts";

function hear<T>(name: string, handler: EventCallback<T>) {
  const stop = listen<T>(name, handler);
  return () => void stop.then((f) => f());
}

export const tauri: Host = {
  call: (method, args) => invoke("engine", { method, args }),
  on(event, handler) {
    if (event !== "drop") return hear(event, (e) => handler(e.payload as never));
    const stops = [
      hear("tauri://drag-enter", () => handler(true as never)),
      hear("tauri://drag-leave", () => handler(false as never)),
      hear<{ paths: string[] }>("tauri://drag-drop", (e) => handler((e.payload.paths[0] ?? false) as never)),
    ];
    return () => stops.forEach((stop) => stop());
  },
  shell: {
    open: () => invoke("open_draft"),
    saveAs: (name) => invoke("save_as", { name }),
    readPdf: (path) => invoke("read_pdf", { path }),
    reveal: (path) => void invoke("reveal", { path }),
    link: (url) => void invoke("link", { url }),
    theme: (mode) => void invoke("theme", { mode }),
    language: (code) => void invoke("language", { code }),
    key: (value) => invoke("set_key", { value }),
    hasKey: () => invoke("has_key"),
    version: getVersion,
    ready: () => void invoke("ready"),
  },
};

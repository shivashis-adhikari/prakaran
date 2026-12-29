// Stands in for the desktop shell while working on the interface in a browser. File pickers become prompts for a path.

import type { Events, Host } from "./api.ts";

async function post(method: string, args: unknown[]) {
  const { value, problem } = await (
    await fetch(`/api/${method}`, { method: "POST", body: JSON.stringify(args) })
  ).json();
  if (problem) throw problem;
  return value;
}

const listeners = new Set<(event: string, data: unknown) => void>();
setInterval(async () => {
  if (!listeners.size) return;
  for (const { event, data } of await (await fetch("/api/events")).json()) for (const l of listeners) l(event, data);
}, 500);

export const browser: Host = {
  call: post,
  on<K extends keyof Events>(event: K, handler: (data: Events[K]) => void) {
    const listen = (name: string, data: unknown) => name === event && handler(data as Events[K]);
    listeners.add(listen);
    return () => void listeners.delete(listen);
  },
  shell: {
    open: async () => prompt("Path of a file to check"),
    saveAs: async (name) => prompt("Save as", `/tmp/${name}`),
    readPdf: () => Promise.reject("type"),
    reveal: () => {},
    link: (url) => void window.open(url, "_blank", "noreferrer"),
    theme: () => {},
    language: () => {},
    key: async () => {},
    hasKey: async () => true,
    version: async () => "dev",
    ready: () => {},
  },
};

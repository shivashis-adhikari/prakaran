import { isTauri } from "@tauri-apps/api/core";
import { tauri } from "./tauri.ts";
import type { Engine, Step } from "./types.ts";

export interface Events {
  step: Step;
  /** Decisions added so far. */
  update: number;
  /** A menu command. */
  go: string;
  /** A file held over the window (true), let go (its path) or taken away (false). */
  drop: string | boolean;
}

/** What the interface needs from outside the page. */
export interface Host {
  /** Fails with a code: see `problem` in strings.ts. */
  call(method: string, args: unknown[]): Promise<unknown>;
  on<K extends keyof Events>(event: K, handler: (data: Events[K]) => void): () => void;
  shell: {
    /** Pick a file to check. */
    open(): Promise<string | null>;
    saveAs(name: string): Promise<string | null>;
    readPdf(path: string): Promise<ArrayBuffer>;
    reveal(path: string): void;
    link(url: string): void;
    theme(mode: "light" | "dark" | "system"): void;
    language(code: string): void;
    key(value: string | null): Promise<void>;
    hasKey(): Promise<boolean>;
    version(): Promise<string>;
    /** Something is drawn: show the window. */
    ready(): void;
  };
}

// In a plain browser, with examples/serve.rs behind it. Not in the built app.
const host: Host = import.meta.env.DEV && !isTauri() ? (await import("./browser.ts")).browser : tauri;
export const { shell, on } = host;
export const MAC = /Mac/.test(navigator.userAgent);

type Calls = { [K in keyof Engine]: (...args: Parameters<Engine[K]>) => Promise<ReturnType<Engine[K]>> };
export const api = new Proxy({} as Calls, {
  get:
    (_, method: string) =>
    (...args: unknown[]) =>
      host.call(method, args),
});

export const codeOf = (e: unknown) => (typeof e === "string" ? e : "other");

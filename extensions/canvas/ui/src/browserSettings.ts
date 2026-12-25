// The settings of this browser (CAN-14): « Tablet interface », « Low-latency
// ink », « Latency measures », in the group « This browser » of the ☰ menu.
// Each lives in the browser's local storage, one key per setting, and is
// never sent to the daemon: another browser, another device, keeps its own.
// They are read synchronously, so before Excalidraw mounts, and a change
// applies at once to every board of the page (and of the browser's other
// tabs, through the `storage` event).
//
// « Low-latency ink » has a default that depends on the device: on once a pen
// has drawn in this browser (CAN-17), which is remembered too, until the
// browser chooses.
import { useSyncExternalStore } from "react";

export type BrowserSetting = "tabletInterface" | "lowLatencyInk" | "latencyMeasures";

/** The key of a setting in the local storage. */
export function settingKey(setting: BrowserSetting): string {
  return `pdo.canvas.${setting}`;
}

/** Where a browser without local storage (or refusing it) keeps them: this page only. */
const fallback = new Map<string, string>();

function stored(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return fallback.get(key) ?? null;
  }
}

/**
 * The setting as this browser chose it: `null` when it never chose (the
 * setting's default applies, which may depend on the device: Low-latency ink
 * once a pen is seen).
 */
export function readSetting(setting: BrowserSetting): boolean | null {
  const value = stored(settingKey(setting));
  return value === "true" ? true : value === "false" ? false : null;
}

const listeners = new Set<() => void>();

function store(key: string, value: string | null): void {
  try {
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
  } catch {
    if (value === null) fallback.delete(key);
    else fallback.set(key, value);
  }
  for (const listener of [...listeners]) listener();
}

/** Chooses a setting for this browser (`null` forgets the choice); applied at once. */
export function writeSetting(setting: BrowserSetting, value: boolean | null): void {
  store(settingKey(setting), value === null ? null : String(value));
}

/** Where this browser remembers it saw a pen (CAN-17). */
export const PEN_KEY = "pdo.canvas.penDetected";

/** Whether a pen ever drew in this browser: Low-latency ink's default follows it. */
export function penDetected(): boolean {
  return stored(PEN_KEY) === "true";
}

/** A pen touched a board of this browser: remembered, applied at once. */
export function detectPen(): void {
  if (!penDetected()) store(PEN_KEY, "true");
}

/**
 * « Low-latency ink » as it applies (Encre basse latence): this browser's
 * choice, else on once a pen was seen; `auto` when the pen decided.
 */
export function lowLatencyInk(choice: boolean | null, pen: boolean): { on: boolean; auto: boolean } {
  return choice === null ? { on: pen, auto: pen } : { on: choice, auto: false };
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  // Another tab of this browser changed one.
  const onStorage = (e: StorageEvent) => {
    if (e.key === null || e.key.startsWith("pdo.canvas.")) listener();
  };
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

/** A setting of this browser, kept up to date; `null` while never chosen. */
export function useBrowserSetting(setting: BrowserSetting): boolean | null {
  return useSyncExternalStore(
    subscribe,
    () => readSetting(setting),
    () => null,
  );
}

/** Whether a pen ever drew in this browser, kept up to date. */
export function usePenDetected(): boolean {
  return useSyncExternalStore(subscribe, penDetected, () => false);
}

/** « Low-latency ink » as it applies, kept up to date (`lowLatencyInk`). */
export function useLowLatencyInk(): { on: boolean; auto: boolean } {
  return lowLatencyInk(useBrowserSetting("lowLatencyInk"), usePenDetected());
}

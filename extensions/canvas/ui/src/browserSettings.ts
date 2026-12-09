// The settings of this browser (CAN-14): « Tablet interface », « Low-latency
// ink », « Latency measures », in the group « This browser » of the ☰ menu.
// Each lives in the browser's local storage, one key per setting, and is
// never sent to the daemon: another browser, another device, keeps its own.
// They are read synchronously, so before Excalidraw mounts, and a change
// applies at once to every board of the page (and of the browser's other
// tabs, through the `storage` event).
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

/** Chooses a setting for this browser (`null` forgets the choice); applied at once. */
export function writeSetting(setting: BrowserSetting, value: boolean | null): void {
  const key = settingKey(setting);
  try {
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, String(value));
  } catch {
    if (value === null) fallback.delete(key);
    else fallback.set(key, String(value));
  }
  for (const listener of [...listeners]) listener();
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

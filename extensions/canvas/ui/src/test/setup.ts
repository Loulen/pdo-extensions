import "@testing-library/jest-dom/vitest";
import { afterEach } from "vitest";
import { cleanup, configure } from "@testing-library/react";
import { journals, toasts } from "./extensionUi";

// findBy* and waitFor wait 1 s by default: too short on a loaded machine
// (several runs in parallel).
configure({ asyncUtilTimeout: 5000 });

afterEach(() => {
  cleanup();
  toasts.length = 0;
  journals.clear();
});

// Node 22+ has a `localStorage` of its own, unusable without
// `--localstorage-file`, which hides jsdom's: the page's is jsdom's.
declare const jsdom: { window: Window } | undefined;
if (typeof globalThis.localStorage?.getItem !== "function" && typeof jsdom !== "undefined") {
  Object.defineProperty(globalThis, "localStorage", { value: jsdom.window.localStorage, configurable: true });
}

import "@testing-library/jest-dom/vitest";
import { afterEach } from "vitest";
import { cleanup, configure } from "@testing-library/react";
import { forgetSight } from "../call/sight";
import { copied, sockets, toasts } from "./extensionUi";

// One second is too short on a loaded machine.
configure({ asyncUtilTimeout: 5000 });

// Node's own `localStorage` hides jsdom's, and does not work without a flag.
declare const jsdom: { window: Window } | undefined;
if (typeof globalThis.localStorage?.getItem !== "function" && typeof jsdom !== "undefined") {
  Object.defineProperty(globalThis, "localStorage", { value: jsdom.window.localStorage, configurable: true });
}

afterEach(() => {
  cleanup();
  copied.length = 0;
  toasts.length = 0;
  sockets.length = 0;
  localStorage.clear();
  forgetSight();
});

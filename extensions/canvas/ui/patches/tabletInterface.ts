// The patch of the Interface tablette (CAN-18, ADR-0012), applied to
// Excalidraw 0.18.1 by the build (vite.config.ts). Excalidraw chooses its
// mobile interface from the size of its container only (`isMobileBreakpoint`),
// with no option to impose it. Two points of its `App`:
//
// - `isMobileBreakpoint` answers « mobile » while the board's flag
//   (src/tabletInterface.ts) is true, whatever the size;
// - a `resize` of the window computes the container's breakpoint again
//   (`refreshEditorBreakpoints`), not only the window's: Excalidraw leaves it
//   to a ResizeObserver on its container, which a change of the flag does not
//   wake. Without the flag the result is the one the ResizeObserver gives.
//
// The build fails when either point is no longer where this looks for it (an
// upgrade of Excalidraw): the setting would do nothing.
import { TABLET_FLAG } from "../src/tabletInterface.ts";

/** What the patched breakpoint reads first. */
const FORCED = `globalThis.${TABLET_FLAG}===true||`;

// `"isMobileBreakpoint", (width, height) => { return width < …` (development)
// or `"isMobileBreakpoint",(t,r)=>t<…` (production).
const BREAKPOINT = /("isMobileBreakpoint",\s*\(\s*[\w$]+\s*,\s*[\w$]+\s*\)\s*=>\s*(?:\{\s*return\s+)?)/;

// In `onResize`: `this.updateDOMRect(); if (!supportsResizeObserver) { this.refreshEditorBreakpoints(); }`
// (development) or `this.updateDOMRect(),Qi||this.refreshEditorBreakpoints()` (production).
const RESIZE =
  /(this\.updateDOMRect\(\)\s*([,;])\s*)(?:if\s*\(\s*![\w$]+\s*\)\s*\{\s*this\.refreshEditorBreakpoints\(\);?\s*\}|[\w$]+\s*\|\|\s*this\.refreshEditorBreakpoints\(\))/;

/** Whether this module of Excalidraw holds the points to patch. */
export function holdsBreakpoint(code: string): boolean {
  return code.includes('"isMobileBreakpoint"');
}

/**
 * Excalidraw's code with the Interface tablette patched in, or `null` when a
 * point is missing.
 */
export function patchTabletInterface(code: string): string | null {
  if (!BREAKPOINT.test(code) || !RESIZE.test(code)) return null;
  return code
    .replace(BREAKPOINT, `$1${FORCED}`)
    .replace(RESIZE, (_, head: string, separator: string) =>
      `${head}this.refreshEditorBreakpoints()${separator === ";" ? ";" : ""}`,
    );
}

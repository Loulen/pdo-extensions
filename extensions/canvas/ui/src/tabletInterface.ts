// The Interface tablette (CAN-18, ADR-0012): Excalidraw's mobile interface
// whatever the size of the screen, when this browser chose « Tablet
// interface » (browserSettings.ts). The build patches Excalidraw
// (patches/tabletInterface.ts): its mobile breakpoint answers « mobile » while
// the flag below is true, and a `resize` of the window computes it again. The
// board sets the flag before Excalidraw mounts, then on each change, followed
// by a `resize`: the interface switches without a reload. Without the flag,
// Excalidraw chooses by the size of its container, as it always did.
import { useEffect, useRef } from "react";

/** The global the patched Excalidraw reads. */
export const TABLET_FLAG = "__pdoTabletInterface";

declare global {
  interface Window {
    [TABLET_FLAG]?: boolean;
  }
}

/**
 * Imposes the Interface tablette while `on`, on the Excalidraw of this page;
 * gives the choice back to Excalidraw when off and once the board is gone.
 */
export function useTabletInterface(on: boolean): void {
  // At render, so before Excalidraw, mounted under the board, computes its
  // interface the first time.
  window[TABLET_FLAG] = on;
  const applied = useRef(on);
  useEffect(() => {
    window[TABLET_FLAG] = on;
    if (applied.current === on) return;
    applied.current = on;
    window.dispatchEvent(new Event("resize"));
  }, [on]);
  useEffect(
    () => () => {
      window[TABLET_FLAG] = false;
    },
    [],
  );
}

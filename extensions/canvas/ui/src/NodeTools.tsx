// The Agent tool (design of CAN-1, decision 1), in Excalidraw's toolbar after
// the eraser, dressed as its own tools. Excalidraw 0.18 has no API to add a
// tool to its bar: it is rendered in a slot this module puts after the eraser,
// and puts back whenever Excalidraw rebuilds its bar (a MutationObserver). No
// keyboard shortcut.
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { Bot } from "lucide-react";

/** Where Excalidraw's eraser tool is, in its bar. */
const ERASER = "[data-testid='toolbar-eraser']";

/**
 * The slot of the tool in Excalidraw's bar, under `root`: kept right after
 * the eraser, wherever Excalidraw re-renders its bar. `null` while there is
 * no bar (view mode, before the first render).
 */
export function useToolbarSlot(root: HTMLElement | null): HTMLElement | null {
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  useEffect(() => {
    if (!root) return;
    const own = document.createElement("span");
    own.className = "pdo-node-tools";
    own.dataset.testid = "node-tools";
    const place = () => {
      const eraser = root.querySelector(ERASER)?.closest("label");
      if (!eraser) {
        if (own.isConnected) own.remove();
        setSlot(null);
        return;
      }
      if (eraser.nextSibling !== own) eraser.after(own);
      setSlot(own);
    };
    place();
    // The board's subtree changes a lot (the nodes' terminals): one check per
    // frame at most, and a cheap one while the slot is in place.
    let frame: number | null = null;
    const observer = new MutationObserver(() => {
      if (frame !== null) return;
      frame = requestAnimationFrame(() => {
        frame = null;
        const previous = own.previousElementSibling;
        if (own.isConnected && previous?.querySelector(ERASER)) return;
        place();
      });
    });
    observer.observe(root, { childList: true, subtree: true });
    return () => {
      observer.disconnect();
      if (frame !== null) cancelAnimationFrame(frame);
      own.remove();
    };
  }, [root]);
  return slot;
}

export default function NodeTools({
  slot,
  placing,
  onPick,
}: {
  slot: HTMLElement | null;
  /** The tool is picked, waiting for a click on the canvas. */
  placing: boolean;
  onPick: () => void;
}) {
  if (!slot) return null;
  return createPortal(
    <>
      <div className="App-toolbar__divider" />
      <label
        className="ToolIcon Shape pdo-node-tool"
        title="Agent node — click, then click on the canvas"
        data-testid="toolbar-node-agent"
      >
        <input
          className="ToolIcon_type_radio ToolIcon_size_medium"
          type="radio"
          name="pdo-node-tool"
          aria-label="Agent node"
          checked={placing}
          onChange={onPick}
        />
        <div className="ToolIcon__icon" aria-hidden>
          <Bot size={16} strokeWidth={1.75} />
        </div>
      </label>
    </>,
    slot,
  );
}

// The two side panels of the page: folded to a strip by their button or by `[`
// and `]`, the right one resized by its edge. The same as the core's
// (`PanelRail`, `CollapseButton`, `usePanelHotkeys`), which it does not share
// with extensions.
import { useCallback, useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { PanelLeftClose, PanelLeftOpen, PanelRightClose, PanelRightOpen } from "lucide-react";
import { IconButton } from "@pdo/extension-ui";
import { cn } from "./cn";

type Side = "left" | "right";
const KEY = { left: "[", right: "]" } as const;

/** Whether Claude's pane is folded, in this browser. */
export const CLAUDE_FOLDED = "pdo-room-claude-folded";

export function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Full, or refused.
  }
}

/** A value this browser keeps; for the page only when it cannot. */
export function useStored(key: string, initial: string): [string, (value: string) => void] {
  const [value, setValue] = useState(() => {
    try {
      return localStorage.getItem(key) ?? initial;
    } catch {
      return initial;
    }
  });
  const change = useCallback(
    (next: string) => {
      setValue(next);
      store(key, next);
    },
    [key],
  );
  return [value, change];
}

/** The side a key folds; none while typing, in a dialog, or with a modifier. */
function sideOf(e: KeyboardEvent): Side | null {
  if (e.defaultPrevented || e.repeat || e.metaKey || (e.key !== "[" && e.key !== "]")) return null;
  // AltGr (Ctrl+Alt on Windows) types the brackets on a French keyboard.
  const altGr = e.getModifierState("AltGraph") || (e.ctrlKey && e.altKey);
  if ((e.ctrlKey || e.altKey) && !altGr) return null;
  const target = e.target as Element | null;
  if (target?.closest?.("input, textarea, select, [contenteditable='true']")) return null;
  if (document.querySelector("dialog[open], [aria-modal='true']")) return null;
  return e.key === "[" ? "left" : "right";
}

/**
 * `[` calls `left`, `]` calls `right`. Heard before the core's own listener,
 * still there under the page: it leaves alone a key already taken.
 */
export function usePanelHotkeys(left: () => void, right: () => void) {
  const toggles = useRef({ left, right });
  useEffect(() => {
    toggles.current = { left, right };
  });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const side = sideOf(e);
      if (!side) return;
      e.preventDefault();
      toggles.current[side]();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}

/** The button, in a panel, that folds it. */
export function CollapseButton({ side, label, onCollapse }: { side: Side; label: string; onCollapse: () => void }) {
  return <IconButton icon={side === "left" ? PanelLeftClose : PanelRightClose} label={label} kbd={KEY[side]} onClick={onCollapse} />;
}

/** What a folded panel leaves: its button, its name, and what it keeps in sight. */
export function PanelRail({
  side,
  label,
  expandLabel,
  onExpand,
  children,
  foot,
}: {
  side: Side;
  label: string;
  expandLabel: string;
  onExpand: () => void;
  children?: ReactNode;
  /** Its commands, at the bottom. */
  foot?: ReactNode;
}) {
  return (
    <div
      className={cn("flex w-9 shrink-0 flex-col items-center gap-1 border-line bg-surface-1 pt-1", side === "left" ? "border-r" : "border-l")}
      data-testid={`room-rail-${side}`}
    >
      <IconButton icon={side === "left" ? PanelLeftOpen : PanelRightOpen} label={expandLabel} kbd={KEY[side]} onClick={onExpand} />
      <button
        type="button"
        tabIndex={-1}
        title={expandLabel}
        onClick={onExpand}
        className="mt-2 rotate-180 cursor-pointer text-xs tracking-[0.06em] whitespace-nowrap text-text-3 uppercase select-none [writing-mode:vertical-rl] hover:text-text"
      >
        {label}
      </button>
      {children && <div className="mt-2 flex flex-col items-center gap-1.5">{children}</div>}
      {foot && <div className="mt-auto flex flex-col items-center gap-1 pb-2">{foot}</div>}
    </div>
  );
}

const MIN_WIDTH = 280;
const MAX_WIDTH = 720;
const STEP = 16;
const within = (width: number) => Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, width)));

/** A panel at the right, its left edge dragged (or moved by the arrows). */
export function ResizablePanel({ storageKey, label, initial, children }: { storageKey: string; label: string; initial: number; children: ReactNode }) {
  const [stored, store] = useStored(storageKey, String(initial));
  const width = within(Number(stored) || initial);
  const panel = useRef<HTMLElement>(null);
  const drag = useRef<{ x: number; width: number; scale: number } | null>(null);

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !panel.current) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    // The interface may be scaled: a pointer moves in pixels of the screen.
    const shown = panel.current.offsetWidth;
    const scale = shown ? panel.current.getBoundingClientRect().width / shown : 1;
    drag.current = { x: e.clientX, width: shown || width, scale };
  };
  const onPointerMove = (e: PointerEvent) => {
    if (drag.current) store(String(within(drag.current.width + (drag.current.x - e.clientX) / drag.current.scale)));
  };
  const onKeyDown = (e: ReactKeyboardEvent) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    store(String(within(width + (e.key === "ArrowLeft" ? STEP : -STEP))));
  };
  return (
    <aside ref={panel} aria-label={label} style={{ width, minWidth: MIN_WIDTH }} className="relative flex flex-col border-l border-line bg-surface-1">
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={`Resize ${label}`}
        aria-valuenow={width}
        aria-valuemin={MIN_WIDTH}
        aria-valuemax={MAX_WIDTH}
        tabIndex={0}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onLostPointerCapture={() => (drag.current = null)}
        onKeyDown={onKeyDown}
        className="absolute inset-y-0 -left-1 z-10 w-2 cursor-col-resize touch-none outline-none after:absolute after:inset-y-0 after:left-1 after:w-px hover:after:bg-line-strong focus-visible:after:bg-focus-ring"
      />
      {children}
    </aside>
  );
}

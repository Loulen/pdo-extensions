// The list of « Send to node… » (design of CAN-1, decision 9), dressed as a
// palette over the board: a header with the preview of the selection and a
// reminder of the gesture, a filter by name, the running Agent nodes of « This
// canvas » then « Other canvases » (name, state, Canvas), ↑↓ Enter, Escape.
// The board makes the image and sends it (Board.tsx); the list says a refusal
// and stays open. Not the core's Modal: a palette has neither its title bar
// nor its footer of buttons, and its filter is the bare row of a palette.
import { useEffect, useMemo, useRef, useState } from "react";
import { Bot, Loader2, Search, Send } from "lucide-react";
import { Kbd } from "@pdo/extension-ui";
import type { SendTarget } from "./api";
import { StateChip } from "./NodeHeader";
import { inOrder, selectionText, sendGroups } from "./send";
import { cn } from "./cn";

export default function SendPicker({
  canvasId,
  targets,
  preview,
  count,
  onSend,
  onClose,
}: {
  /** The Canvas open: its nodes come first. */
  canvasId: string;
  /** The nodes a selection may go to; `null` while they load. */
  targets: SendTarget[] | null;
  /** The image of the selection, as a URL; `null` while it is made. */
  preview: string | null;
  /** How many elements the selection holds. */
  count: number;
  /** Sends the image to `target`; a refusal is thrown, said in the list. */
  onSend: (target: SendTarget) => Promise<void>;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const groups = useMemo(() => sendGroups(targets ?? [], canvasId, query), [targets, canvasId, query]);
  const ordered = useMemo(() => inOrder(groups), [groups]);
  const list = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus({ preventScroll: true });
  }, []);
  useEffect(() => setActive(0), [query]);
  useEffect(() => {
    list.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView?.({ block: "nearest" });
  }, [active]);

  const send = async (target: SendTarget | undefined) => {
    if (!target || busy || !preview) return;
    setBusy(target.id);
    setRefusal(null);
    try {
      await onSend(target);
    } catch (e) {
      setRefusal(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (ordered.length === 0) return;
      const step = e.key === "ArrowDown" ? 1 : -1;
      setActive((i) => (i + step + ordered.length) % ordered.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      void send(ordered[active]);
    }
    // The board's shortcuts (Excalidraw's tools) stay out of the list.
    e.stopPropagation();
  };

  const row = (target: SendTarget) => {
    const index = ordered.indexOf(target);
    return (
      <button
        key={target.id}
        type="button"
        role="option"
        aria-selected={index === active}
        data-index={index}
        data-testid="send-target"
        className={cn(
          "flex w-full items-center gap-2.5 rounded px-2.5 py-2 text-left text-md text-text",
          index === active ? "bg-selected" : "hover:bg-hover",
        )}
        onMouseMove={() => setActive(index)}
        onClick={() => void send(target)}
      >
        {busy === target.id ? (
          <Loader2 size={14} className="shrink-0 animate-spin text-text-3" aria-hidden />
        ) : (
          <Bot size={14} className="shrink-0 text-text-3" aria-hidden />
        )}
        <span className="min-w-0 truncate">{target.name}</span>
        <StateChip node={target} />
        <span className="ml-auto shrink-0 truncate pl-3 font-mono text-xs text-text-3">{target.canvas_name}</span>
      </button>
    );
  };

  const group = (label: string, items: SendTarget[]) =>
    items.length > 0 && (
      <div role="group" aria-label={label}>
        <div className="px-2.5 pt-2 pb-1 text-xs text-text-3">{label}</div>
        {items.map(row)}
      </div>
    );

  return (
    <div
      className="absolute inset-0 z-50 flex items-start justify-center bg-scrim pt-14"
      data-canvas-escape="local"
      data-testid="send-picker"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="w-[560px] max-w-[calc(100%-32px)] overflow-hidden rounded border border-line bg-surface-1 shadow-xl"
        role="dialog"
        aria-label="Send to node"
        onKeyDown={onKey}
      >
        <div className="flex items-start gap-3 border-b border-line bg-surface-2 p-3">
          <div className="flex h-16 w-28 shrink-0 items-center justify-center overflow-hidden rounded border border-line bg-surface-0">
            {preview ? (
              <img src={preview} alt="The selection" className="max-h-full max-w-full object-contain" data-testid="send-preview" />
            ) : (
              <Loader2 size={14} className="animate-spin text-text-3" aria-hidden />
            )}
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 text-md text-text">
              <Send size={13} className="text-primary" aria-hidden />
              Send to node
            </div>
            <div className="mt-0.5 text-sm text-text-3">{selectionText(count)}</div>
          </div>
        </div>
        <label className="flex items-center gap-2 border-b border-line px-3 py-2">
          <Search size={14} className="shrink-0 text-text-3" aria-hidden />
          <input
            ref={input}
            className="min-w-0 flex-1 bg-transparent text-md text-text outline-none placeholder:text-text-3"
            placeholder="Filter agent nodes by name…"
            aria-label="Filter agent nodes by name"
            role="combobox"
            aria-expanded
            aria-controls="pdo-send-targets"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <Kbd>Esc</Kbd>
        </label>
        <div ref={list} id="pdo-send-targets" role="listbox" aria-label="Agent nodes" className="max-h-80 overflow-y-auto p-1">
          {targets === null ? (
            <div className="px-2.5 py-3 text-sm text-text-3">Loading the agent nodes…</div>
          ) : ordered.length === 0 ? (
            <div className="px-2.5 py-3 text-sm text-text-3" data-testid="send-empty">
              {targets.length === 0
                ? "No running agent node on the canvases you can read. Start an agent first."
                : `No running agent named like “${query.trim()}”.`}
            </div>
          ) : (
            <>
              {group("This canvas", groups.here)}
              {group("Other canvases", groups.others)}
            </>
          )}
        </div>
        {refusal && (
          <div className="border-t border-line px-3 py-2 text-sm text-st-failed" role="alert" data-testid="send-refusal">
            Not sent: {refusal}
          </div>
        )}
        <div className="flex items-center gap-3 border-t border-line bg-surface-2 px-3 py-1.5 text-xs text-text-3">
          <span className="flex items-center gap-1">
            <Kbd>↑↓</Kbd> navigate
          </span>
          <span className="flex items-center gap-1">
            <Kbd>Enter</Kbd> send
          </span>
          <span className="ml-auto">Only running agents of the canvases you can read</span>
        </div>
      </div>
    </div>
  );
}

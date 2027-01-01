// A Node de canvas in full screen (design of CAN-1, decision 7): on the
// surface of the Canvas, not the window, over Excalidraw; its frame in its
// state's colour, its header 36 px high, « Esc back to the canvas · the
// session keeps running » at its foot. Its session is the same: leaving puts
// its terminal back in its Element, nothing is interrupted. Escape belongs to
// the terminal while it has the keys (an agent's, vim's), as in the core's
// enlarged terminal; anywhere else, it brings the node back.
//
// The node's detail drawer, when one opens, takes its place at the right: the
// board says its width in `--pdo-canvas-drawer-width`.
import { useContext, useEffect, useRef } from "react";
import { Kbd, SessionTerminal } from "@pdo/extension-ui";
import type { CanvasNode } from "./api";
import { DetailsButton } from "./NodeDrawer";
import NodeHeader from "./NodeHeader";
import { NodeEnded } from "./NodeStandings";
import { FullScreenButton, NodeBody, NodesContext, useNodeGestures, type NodesContext as Context } from "./NodeCard";
import { cn } from "./cn";

/** The edge of the full screen: the state's colour. */
const EDGE: Record<CanvasNode["state"], string> = {
  not_started: "border-line-strong",
  starting: "border-st-running",
  running: "border-st-running",
  awaiting_user: "border-st-await",
  ended: "border-line-strong",
};

/** Whether a key comes from a terminal (its keys are its program's). */
const inTerminal = (target: EventTarget | null) => !!(target as Element | null)?.closest?.(".xterm");

/** Whether a layer is over the full screen: shown, and on top where it is.
 *  Excalidraw keeps the pickers of a selected Element's properties in the
 *  page, `role="dialog"`, zero wide or under the full screen. */
const over = (layer: Element) => {
  const { x, y, width, height } = layer.getBoundingClientRect();
  if (width <= 0 || height <= 0) return false;
  const top = document.elementFromPoint?.(x + width / 2, y + height / 2);
  return !top || layer.contains(top);
};

export default function NodeFullScreen({ nodeId, onLeave }: { nodeId: string; onLeave: () => void }) {
  const context = useContext(NodesContext);
  const node = context?.nodes.get(nodeId);
  const leave = useRef(onLeave);
  leave.current = onLeave;

  // Escape, out of the terminal and of any dialog: back to the Canvas. Heard
  // before Excalidraw and the shell (which would close the page).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || inTerminal(e.target)) return;
      // A dialog or a menu over it closes first (the page's own shell holds it: not that one).
      const view = document.querySelector("[data-node-full-screen]");
      const layers = document.querySelectorAll("dialog[open], [role='dialog'], [role='menu']");
      if ([...layers].some((layer) => !layer.contains(view) && over(layer))) return;
      e.preventDefault();
      e.stopPropagation();
      leave.current();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  if (!context || !node) return null;
  return <Shown context={context} node={node} />;
}

function Shown({ context, node }: { context: Context; node: CanvasNode }) {
  const gestures = useNodeGestures(context, node);
  const root = useRef<HTMLDivElement>(null);
  const session = gestures.showsTerminal && gestures.standing !== "set_aside" ? node.session!.id : null;

  // Its terminal takes the keys at once, once the core opened it.
  useEffect(() => {
    if (!session) return;
    const timer = setTimeout(() => {
      root.current?.querySelector<HTMLElement>(".xterm-helper-textarea")?.focus({ preventScroll: true });
    }, 150);
    return () => clearTimeout(timer);
  }, [session]);

  return (
    <div
      ref={root}
      className="absolute inset-y-0 left-0 z-50 flex flex-col bg-surface-0 p-3"
      style={{ right: "var(--pdo-canvas-drawer-width, 0px)" }}
      data-canvas-escape="local"
      data-node-full-screen=""
      data-testid="node-full-screen-view"
      data-node={node.id}
      data-state={node.state}
    >
      <div className={cn("flex min-h-0 flex-1 flex-col overflow-hidden rounded border bg-surface-0 text-text", EDGE[node.state])}>
        <NodeHeader
          node={node}
          run={gestures.run}
          harness={gestures.line}
          actRefusal={gestures.writeRefusal}
          driveRefusal={gestures.driveRefusal}
          busy={gestures.busy}
          onRename={gestures.rename}
          onTerminate={gestures.terminate}
          onRelaunch={gestures.relaunch}
          extra={
            <>
              <DetailsButton node={node} />
              <FullScreenButton context={context} node={node} />
            </>
          }
          tall
        />
        {gestures.live ? (
          <NodeBody
            context={context}
            node={node}
            gestures={gestures}
            terminal={
              <div className="pdo-node-terminal flex min-h-0 flex-1 flex-col" data-testid="node-terminal">
                <SessionTerminal session={node.session!.id} />
              </div>
            }
          />
        ) : node.state === "ended" ? (
          <NodeEnded node={node} project={context.project} />
        ) : (
          <div className="flex flex-1 items-center justify-center bg-surface-1 text-sm text-text-3">Not started yet</div>
        )}
        <div
          className="flex h-7 shrink-0 items-center gap-2 border-t border-line bg-surface-1 px-3 text-xs text-text-3"
          data-testid="node-full-screen-hint"
        >
          <Kbd>Esc</Kbd>
          <span>back to the canvas · the session keeps running</span>
          <span className="ml-auto">In the terminal, Esc is its own: click outside it first</span>
        </div>
      </div>
    </div>
  );
}

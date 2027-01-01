// The header of a Node de canvas (design of CAN-1, decision 3 and 4;
// ACD-723): its icon, its name (double-click to rename), the chip of its state
// (its place in the line while it waits for one), `harness · model ·
// repo@branch` in mono, then its gestures: Cancel until it runs, Terminate
// while it lives (red on hover), Relaunch once it ended (primary, plain when
// refused); refused, a gesture stays greyed, its tooltip the sentence of the
// refusal. Always clickable, the node's terminal inert or not: its controls
// take the pointer (`pdo-node-live`), its empty part lets Excalidraw select
// and move the node.
import { useState, type ReactNode } from "react";
import { Bot, Hourglass, Loader2, Moon, RotateCw, Square } from "lucide-react";
import { Button } from "@pdo/extension-ui";
import type { CanvasNode } from "./api";
import { isActive } from "./nodes";
import { standingLabel, standingOf, type KnownRun, type NodeStanding } from "./standing";
import InlineEdit from "./InlineEdit";
import { cn } from "./cn";

/** The dot and the edge of each standing: the core's status colours. */
const TONE: Record<NodeStanding, string> = {
  not_started: "text-text-3 border-line-strong",
  waiting: "text-text-2 border-line-strong",
  preparing: "text-text-2 border-line-strong",
  starting: "text-text-2 border-line-strong",
  running: "text-st-running border-st-running/40",
  awaiting_user: "text-st-await border-st-await/50",
  set_aside: "text-text-2 border-line-strong",
  ended: "text-text-3 border-line",
};

/** What stands in place of the dot. */
const ICON: Partial<Record<NodeStanding, ReactNode>> = {
  waiting: <Hourglass size={9} aria-hidden />,
  preparing: <Loader2 size={9} className="animate-spin" aria-hidden />,
  starting: <Loader2 size={9} className="animate-spin" aria-hidden />,
  set_aside: <Moon size={9} aria-hidden />,
};

/** How `node` stands; `run`: what is known of its Run. */
export function StateChip({ node, run }: { node: Pick<CanvasNode, "state" | "session">; run?: KnownRun }) {
  const standing = standingOf(node, run);
  return (
    <span
      className={cn(
        "inline-flex h-4 shrink-0 items-center gap-1 rounded-full border px-1.5 text-2xs leading-none whitespace-nowrap",
        TONE[standing],
      )}
      data-testid="node-state"
      data-state={standing}
    >
      {ICON[standing] ?? <span className="h-1.5 w-1.5 rounded-full bg-current" aria-hidden />}
      {standingLabel(node, run)}
    </span>
  );
}

export default function NodeHeader({
  node,
  run,
  harness,
  actRefusal,
  driveRefusal,
  busy,
  onRename,
  onTerminate,
  onRelaunch,
  extra,
  tall = false,
}: {
  node: CanvasNode;
  /** What is known of its Run. */
  run?: KnownRun;
  /** `harness · model · repo@branch`. */
  harness: string | null;
  /** Why the caller may not draw on the Canvas; `undefined` when it may. */
  actRefusal?: string;
  /**
   * Why the caller may not run this node (it holds `actRefusal`, then a folder of
   * one's choice): renaming, Terminate, Relaunch. The daemon guards its session with it.
   */
  driveRefusal?: string;
  /** A gesture is under way: its buttons wait. */
  busy: boolean;
  onRename: (name: string) => void;
  onTerminate: () => void;
  onRelaunch: () => void;
  /** At the right, before the gestures (the gestures of later tickets). */
  extra?: ReactNode;
  /** 36 px high, as in full screen; 28 px on the Canvas. */
  tall?: boolean;
}) {
  const [renaming, setRenaming] = useState(false);
  const standing = standingOf(node, run);
  // Nothing runs yet: what stops is a start, not a session.
  const unstarted = standing === "waiting" || standing === "preparing";
  // Renaming and Terminate are the node's own: who may not run it does neither.
  const pilotRefusal = actRefusal ?? driveRefusal;
  const canAct = pilotRefusal === undefined;
  return (
    <div
      className={cn(
        "flex min-w-0 shrink-0 items-center gap-1.5 border-b border-line bg-surface-1",
        tall ? "h-9 px-3 text-sm" : "h-7 px-2 text-xs",
      )}
      data-testid="node-header"
    >
      <Bot size={13} className="shrink-0 text-text-3" aria-label="Agent" />
      {renaming ? (
        <span className="pdo-node-live w-40">
          <InlineEdit
            value={node.name}
            label="Node name"
            className="h-5 py-0 text-xs"
            onCommit={onRename}
            onDone={() => setRenaming(false)}
          />
        </span>
      ) : (
        <span
          className={cn("truncate font-medium text-text", canAct && "pdo-node-live cursor-text")}
          title={canAct ? "Double-click to rename" : node.name}
          onDoubleClick={() => canAct && setRenaming(true)}
          data-testid="node-name"
        >
          {node.name}
        </span>
      )}
      <StateChip node={node} run={run} />
      {harness && <span className="truncate font-mono text-2xs text-text-3">{harness}</span>}
      <span className="ml-auto flex shrink-0 items-center gap-1">
        {extra}
        {isActive(node.state) && (
          <Button
            size="sm"
            tone="ghost"
            icon={Square}
            className={cn("pdo-node-live", canAct && "hover:text-st-failed")}
            disabled={busy}
            disabledReason={pilotRefusal}
            onClick={onTerminate}
            data-testid="node-terminate"
          >
            {unstarted ? "Cancel" : "Terminate"}
          </Button>
        )}
        {node.state === "ended" && (
          <Button
            size="sm"
            // Greyed, Relaunch is not the main action of the node: not drawn as one.
            tone={driveRefusal === undefined ? "primary" : "default"}
            icon={RotateCw}
            className="pdo-node-live"
            disabled={busy}
            disabledReason={driveRefusal}
            onClick={onRelaunch}
            data-testid="node-relaunch"
          >
            Relaunch
          </Button>
        )}
      </span>
    </div>
  );
}

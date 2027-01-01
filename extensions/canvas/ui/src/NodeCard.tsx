// What a Node de canvas shows in its Element (Excalidraw's `renderEmbeddable`,
// design of CAN-1, decisions 2 to 4, 6 and 7; ACD-723): its header, then its
// form while it is not started, its place in the line of a Runner and its
// preparation there, the core's session terminal while it runs (Pilote,
// Spectateur, Prise de main: the core's), its last screen once set aside, or
// its ended screen, greyed, with how a relaunch goes. Its frame says its
// state: dashed not started, amber while it waits for someone. Under 50 % of
// zoom, its name and state only, at a size read at any zoom; off screen, no
// terminal; in full screen (NodeFullScreen), its terminal is there, not here.
import { createContext, memo, useContext, useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { Bot, Maximize2, Minimize2 } from "lucide-react";
import { IconButton, SessionTerminal, toast } from "@pdo/extension-ui";
import type { CanvasNode, HarnessCatalog, Project, RightName, RunStanding } from "./api";
import { GENERIC_REFUSAL } from "./api";
import NodeHeader, { StateChip } from "./NodeHeader";
import NodeForm from "./NodeForm";
import { DetailsButton } from "./NodeDrawer";
import { NodeEnded, NodePreparing, NodeSetAside, NodeWaiting } from "./NodeStandings";
import { harnessLine, isActive, type FormValues } from "./nodes";
import { copyLine, placeFormOf, repositoryOf } from "./place";
import { standingOf, type NodeStanding } from "./standing";
import type { Branches } from "./useNodeReads";
import { cn } from "./cn";

/** What the board gives its nodes. */
export interface NodesContext {
  nodes: ReadonlyMap<string, CanvasNode>;
  catalog: HarnessCatalog | null;
  /** The Projet of the Canvas; `null` outside any, or unread. */
  project: Project | null;
  /** Whether the host lets a folder of the daemon's machine be chosen. */
  folders: boolean;
  /** The Canvas's default folder there, as shown. */
  defaultFolder: string;
  /** The branches of the repositories of the Projet. */
  branches: Branches;
  /** Where the Runs of the nodes that wait or are prepared stand. */
  runs: ReadonlyMap<string, RunStanding | null>;
  /** The last screen of the session of a Run; `null` when unreadable. */
  readScreen(runId: string): Promise<string | null>;
  /** Whether the caller may draw on the Canvas (and so drive its nodes). */
  canWrite: boolean;
  /** The action of `canvas/machine`: a folder of one's choice. */
  canChooseFolder: boolean;
  /** The sentence of each of these rights refused, as a person reads it. */
  refusals?: Partial<Record<RightName, string>>;
  /** The nodes this browser just posed: their form takes the focus. */
  justPosed: ReadonlySet<string>;
  /** The node shown in full screen on the Canvas's surface, if one is. */
  fullScreen?: string | null;
  /** Puts the node in full screen, or back on the Canvas. */
  toggleFullScreen?(id: string): void;
  start(id: string, values: FormValues): Promise<CanvasNode>;
  rename(id: string, name: string): Promise<CanvasNode>;
  terminate(id: string): Promise<CanvasNode>;
  relaunch(id: string): Promise<CanvasNode>;
  /** Resumes a node set aside, its agent told `answer` when there is one. */
  resume(id: string, answer: string | null): Promise<CanvasNode>;
  /** The node whose detail the drawer shows (CAN-7). */
  details?: string | null;
  /** Opens the drawer on a node's detail; `null` closes it. */
  showDetails?(id: string | null): void;
}

export const NodesContext = createContext<NodesContext | null>(null);

/** Where the scene puts a node: what decides how much of it shows. */
export interface NodeView {
  /** Excalidraw's zoom. */
  zoom: number;
  /** Under the zoom where a node is read: its name and state only. */
  compact: boolean;
  /** On screen (or nearly): its terminal opens. */
  onScreen: boolean;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** What the caller may do on the nodes' Canvas, and why not. */
export type NodeRights = Pick<NodesContext, "canWrite" | "canChooseFolder" | "refusals">;

/** Why the caller may not use `right` on the nodes' Canvas; `undefined` when it may. */
export function refusalIn(context: NodeRights, right: "write" | "choose_folder"): string | undefined {
  const allowed = right === "write" ? context.canWrite : context.canChooseFolder;
  return allowed ? undefined : (context.refusals?.[right] ?? GENERIC_REFUSAL);
}

/**
 * Why the caller may not pilot `node`, `undefined` when it may: draw on the
 * Canvas, then, for a folder of someone's choice, run on the machine
 * beyond what the caller may open. The daemon guards its session, its name and
 * its Element with it.
 */
export function pilotRefusal(context: NodeRights, node: Pick<CanvasNode, "folder">): string | undefined {
  return refusalIn(context, "write") ?? (node.folder !== null ? refusalIn(context, "choose_folder") : undefined);
}

/**
 * The gestures of a node, through the board, as its card and its full screen
 * make them: a refusal of Start or of an answer said in the frame, the others
 * in a toast.
 */
export function useNodeGestures(context: NodesContext, node: CanvasNode) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const gesture = async (run: () => Promise<unknown>, report: (text: string) => void) => {
    setBusy(true);
    try {
      await run();
      setError(null);
      return true;
    } catch (e) {
      report(message(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const fail = (text: string) => toast(text, "error");
  // A node in a folder of someone's choice runs on the machine beyond what
  // the caller may open: they neither start it nor drive
  // its terminal (it acts with the rights of who started it). The daemon
  // refuses the start; the terminal is not shown.
  const writeRefusal = refusalIn(context, "write");
  const driveRefusal = pilotRefusal(context, node);
  const canDrive = driveRefusal === undefined;
  const live = isActive(node.state) && node.session !== null;
  const runId = node.session?.run_id;
  const run = runId ? context.runs.get(runId) : undefined;
  const standing = standingOf(node, run);
  return {
    busy,
    error,
    canDrive,
    /** Why the caller may not draw on the Canvas. */
    writeRefusal,
    /** Why the caller may not run this node: Start, rename, Terminate, Relaunch, its terminal. */
    driveRefusal,
    live,
    /** What is known of its Run, and how it stands. */
    run,
    standing,
    /** `harness · model · repo@branch`, as its header says it. */
    line: lineOf(context, node),
    /** Its terminal shows, or its last screen: the caller may drive it or only reads. */
    showsTerminal: live && !WITHOUT_SCREEN.has(standing) && (canDrive || !context.canWrite),
    start: (values: FormValues) => void gesture(() => context.start(node.id, values), setError),
    rename: (name: string) => void gesture(() => context.rename(node.id, name), fail),
    terminate: () => void gesture(() => context.terminate(node.id), fail),
    relaunch: () => void gesture(() => context.relaunch(node.id), fail),
    resume: (answer: string | null) => gesture(() => context.resume(node.id, answer), setError),
  };
}

/** The standings of a live node that has no screen yet. */
const WITHOUT_SCREEN: ReadonlySet<NodeStanding> = new Set(["waiting", "preparing"]);

/** What the header of `node` says of what runs it, and of the copy it works in. */
function lineOf(context: NodesContext, node: CanvasNode): string | null {
  const repository = repositoryOf(node, context.project);
  const branches = repository ? context.branches.known.get(repository) : undefined;
  const parts = [harnessLine(node, context.catalog), copyLine(node, context.project, branches)];
  return parts.filter((part) => part !== null).join(" · ") || null;
}

/**
 * What a live node shows under its header, on the Canvas as in full screen:
 * why nothing runs yet, its last screen once set aside, else its `terminal`.
 */
export function NodeBody({
  context,
  node,
  gestures,
  terminal,
}: {
  context: NodesContext;
  node: CanvasNode;
  gestures: ReturnType<typeof useNodeGestures>;
  terminal: ReactNode;
}) {
  const { run, standing } = gestures;
  if (standing === "waiting") return <NodeWaiting node={node} run={run} />;
  if (standing === "preparing") return <NodePreparing node={node} run={run} project={context.project} />;
  if (!gestures.showsTerminal) {
    return (
      <div
        className="flex flex-1 items-center justify-center bg-surface-1 px-6 text-center text-sm text-text-3"
        data-testid="node-reserved"
      >
        {gestures.driveRefusal}
      </div>
    );
  }
  if (standing !== "set_aside") return terminal;
  return (
    <NodeSetAside
      node={node}
      run={run}
      refusal={gestures.driveRefusal}
      busy={gestures.busy}
      error={gestures.error}
      readScreen={context.readScreen}
      onResume={gestures.resume}
    />
  );
}

/** The header's Full screen, or back to the Canvas. */
export function FullScreenButton({ context, node }: { context: NodesContext; node: CanvasNode }) {
  if (!context.toggleFullScreen) return null;
  const on = context.fullScreen === node.id;
  return (
    <IconButton
      icon={on ? Minimize2 : Maximize2}
      label={on ? "Back to the canvas" : "Full screen"}
      size="sm"
      className="pdo-node-live"
      onClick={() => context.toggleFullScreen?.(node.id)}
      data-testid="node-full-screen"
    />
  );
}

/**
 * How long the canvas zoom stays still before a live terminal takes it in its
 * font: a wheel gesture passes through many values, and each new font fits
 * the terminal again, so resizes its session for every viewer.
 */
export const ZOOM_SETTLE_MS = 250;

/** `value`, once it has not changed for `delay` ms. */
function useSettled(value: number, delay: number): number {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    if (value === settled) return;
    const timer = setTimeout(() => setSettled(value), delay);
    return () => clearTimeout(timer);
  }, [value, settled, delay]);
  return settled;
}

/**
 * Excalidraw renders the nodes at each change of its view (a scroll, a zoom):
 * a card renders again only when what it shows changes: its zoom sizes the
 * compact card, and its live terminal takes it in its font.
 */
function sameView(a: { nodeId: string; view?: NodeView }, b: { nodeId: string; view?: NodeView }): boolean {
  return (
    a.nodeId === b.nodeId &&
    a.view?.compact === b.view?.compact &&
    a.view?.onScreen === b.view?.onScreen &&
    a.view?.zoom === b.view?.zoom
  );
}

export default memo(NodeCard, sameView);

function NodeCard({ nodeId, view }: { nodeId: string; view?: NodeView }) {
  const context = useContext(NodesContext);
  const node = context?.nodes.get(nodeId) ?? null;

  if (!context || !node) {
    return (
      <div
        className="flex h-full w-full items-center justify-center rounded border border-dashed border-line-strong bg-surface-0 text-sm text-text-3"
        data-testid="node-missing"
      >
        {context ? "This node is not on this canvas" : "Loading the node…"}
      </div>
    );
  }
  if (view?.compact) return <CompactNode context={context} node={node} zoom={view.zoom} />;
  return <FullNode context={context} node={node} onScreen={view?.onScreen ?? true} zoom={view?.zoom || 1} />;
}

/** The frame of a node, its state's edge. */
export function frameTone(state: CanvasNode["state"]): string {
  return cn(
    state === "not_started" && "border-dashed border-line-strong",
    state === "awaiting_user" && "border-st-await",
    (state === "running" || state === "starting") && "border-line-strong",
    state === "ended" && "border-line",
  );
}

function FullNode({
  context,
  node,
  onScreen,
  zoom,
}: {
  context: NodesContext;
  node: CanvasNode;
  onScreen: boolean;
  /** Excalidraw's zoom. */
  zoom: number;
}) {
  const gestures = useNodeGestures(context, node);
  const { busy, error, canDrive, driveRefusal, live, run } = gestures;
  const elsewhere = context.fullScreen === node.id;

  return (
    <div
      className={cn(
        "flex h-full w-full min-w-0 flex-col overflow-hidden rounded border bg-surface-0 text-text",
        frameTone(node.state),
      )}
      data-testid="node-card"
      data-node={node.id}
      data-state={node.state}
    >
      <NodeHeader
        node={node}
        run={run}
        harness={gestures.line}
        actRefusal={gestures.writeRefusal}
        driveRefusal={driveRefusal}
        busy={busy}
        onRename={gestures.rename}
        onTerminate={gestures.terminate}
        onRelaunch={gestures.relaunch}
        extra={
          <>
            {gestures.standing !== "waiting" && <DetailsButton node={node} />}
            {gestures.showsTerminal && <FullScreenButton context={context} node={node} />}
          </>
        }
      />
      {node.state === "not_started" ? (
        canDrive ? (
          <NodeForm
            node={node}
            catalog={context.catalog}
            place={placeFormOf(node, context.project, context.folders, context.defaultFolder)}
            branches={context.branches}
            folderRefusal={refusalIn(context, "choose_folder")}
            autoFocus={context.justPosed.has(node.id)}
            error={error}
            busy={busy}
            onStart={gestures.start}
          />
        ) : (
          <div
            className="flex flex-1 flex-col items-center justify-center gap-1 px-6 text-center text-sm text-text-3"
            data-testid="node-not-started"
          >
            <span>Not started yet</span>
            {context.canWrite && <span data-testid="node-refusal">{driveRefusal}</span>}
          </div>
        )
      ) : !live ? (
        <NodeEnded node={node} project={context.project} />
      ) : elsewhere && gestures.showsTerminal ? (
        <div
          className="flex flex-1 items-center justify-center bg-surface-1 text-sm text-text-3"
          data-testid="node-in-full-screen"
        >
          Open in full screen
        </div>
      ) : (
        <NodeBody
          context={context}
          node={node}
          gestures={gestures}
          terminal={
            onScreen ? (
              <NodeTerminal session={node.session!.id} zoom={zoom} />
            ) : (
              // Off screen: no terminal held open; the session goes on.
              <div className="flex-1 bg-surface-1" data-testid="node-off-screen" />
            )
          }
        />
      )}
    </div>
  );
}

/**
 * The core's terminal in a card: its own bar (who pilots, take the hand,
 * copy), its text at the session's Zoom du terminal. xterm maps the pointer to
 * a row from its visual rect and its unscaled cells: under Excalidraw's
 * `scale(zoom)` a drag would select rows away from the pointer. Its frame
 * cancels that scale, and the terminal carries the zoom in its font instead:
 * the same look, and a rect that is its layout. The bar takes the zoom back
 * (`--pdo-node-zoom`, excalidraw.css), as the rest of the card.
 *
 * The font follows the zoom once it settles: during a wheel gesture the frame
 * cancels the settled zoom only, so the terminal scales with the card as
 * before, and its session is resized once per gesture, not at each step.
 */
function NodeTerminal({ session, zoom }: { session: string; zoom: number }) {
  const font = useSettled(zoom, ZOOM_SETTLE_MS);
  const terminal = useMemo(() => <SessionTerminal session={session} zoom={font} />, [session, font]);
  return (
    <div className="pdo-node-terminal relative min-h-0 flex-1 overflow-hidden" data-testid="node-terminal">
      <div
        className="absolute left-0 top-0 flex flex-col"
        style={
          {
            width: `${font * 100}%`,
            height: `${font * 100}%`,
            transform: `scale(${1 / font})`,
            transformOrigin: "0 0",
            "--pdo-node-zoom": String(font),
          } as CSSProperties
        }
        data-testid="node-terminal-frame"
      >
        {terminal}
      </div>
    </div>
  );
}

/**
 * A node under the zoom where it is read: its name and state, at a size read
 * at any zoom (in inverse ratio to it), no terminal.
 */
function CompactNode({ context, node, zoom }: { context: NodesContext; node: CanvasNode; zoom: number }) {
  const run = node.session?.run_id ? context.runs.get(node.session.run_id) : undefined;
  return (
    <div
      className={cn("flex h-full w-full items-center justify-center rounded border bg-surface-0 text-text", frameTone(node.state))}
      data-testid="node-card"
      data-node={node.id}
      data-state={node.state}
      data-compact="true"
    >
      <div
        className="flex flex-col items-center gap-1.5 whitespace-nowrap"
        style={{ transform: `scale(${1 / (zoom || 1)})` }}
        data-testid="node-compact"
      >
        <span className="flex items-center gap-1.5 text-md font-semibold">
          <Bot size={14} className="shrink-0 text-text-3" aria-label="Agent" />
          <span data-testid="node-name">{node.name}</span>
        </span>
        <StateChip node={node} run={run} />
      </div>
    </div>
  );
}

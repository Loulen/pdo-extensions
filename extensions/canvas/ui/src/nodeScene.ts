// The Nodes de canvas in the scene, pure (CAN-6, design of CAN-1, decisions 6
// and 10): under which zoom a node shows its name and state only, whether it
// is on screen (a node off screen holds no terminal), which Elements are
// copies of a node (pasted, duplicated, from another Canvas) that get a node
// of their own, which deletions end a session and ask first, which the caller
// may not make.
import type { CanvasNode } from "./api";
import { isActive, isNodeElement, nodeIdOf } from "./nodes";

/** Under this zoom, a node shows its name and state only, no terminal. */
export const COMPACT_BELOW = 0.5;

export function isCompact(zoom: number): boolean {
  return zoom < COMPACT_BELOW;
}

/** What `onScreen` reads of Excalidraw's state. */
export interface View {
  zoom: { value: number };
  scrollX: number;
  scrollY: number;
  width: number;
  height: number;
}

/**
 * Whether an Element crosses the view, widened by a quarter of it on each
 * side: a node scrolled just out keeps its terminal, one far out drops it.
 */
export function onScreen(e: { x: number; y: number; width: number; height: number }, view: View): boolean {
  const zoom = view.zoom.value || 1;
  const width = view.width / zoom;
  const height = view.height / zoom;
  const left = -view.scrollX - width / 4;
  const top = -view.scrollY - height / 4;
  const right = -view.scrollX + width + width / 4;
  const bottom = -view.scrollY + height + height / 4;
  return e.x + e.width >= left && e.x <= right && e.y + e.height >= top && e.y <= bottom;
}

/** An Element as the scene's rules read it. */
interface Shown {
  id: string;
  type: string;
  link?: string | null;
  isDeleted: boolean;
}

/** A node's Element and the node it shows. */
export interface NodeElement {
  element: string;
  node: string;
}

/** What the Elements showing a node they were not known to show are. */
export interface Unknown {
  /** Copies of a node shown elsewhere, or of another Canvas: each gets a node of its own. */
  copies: NodeElement[];
  /** The only Element showing a node of this Canvas (an undo brought it back): now its own. */
  owned: NodeElement[];
}

/**
 * The Elements showing a node they were not known to show (`shown`: the
 * node each Element of the scene rightly shows, from the scene loaded, the
 * others' saves, the nodes posed and copied here). Pasted, duplicated (Ctrl+D,
 * Alt+drag), from another Canvas: a copy, which gets a node of its own, never
 * the session of the one it copies. The only Element left showing a node of
 * this Canvas (`nodes`) is that node's own (an undo, a cut then a paste).
 * `copying`: those whose copy is under way.
 */
export function unknownElements(
  elements: readonly Shown[],
  shown: ReadonlyMap<string, string>,
  copying: ReadonlySet<string>,
  nodes: ReadonlyMap<string, unknown>,
): Unknown {
  const showing = new Map<string, number>();
  for (const e of elements) {
    if (!e.isDeleted && isNodeElement(e)) {
      const node = nodeIdOf(e.link)!;
      showing.set(node, (showing.get(node) ?? 0) + 1);
    }
  }
  const unknown: Unknown = { copies: [], owned: [] };
  for (const e of elements) {
    if (e.isDeleted || !isNodeElement(e) || copying.has(e.id)) continue;
    const node = nodeIdOf(e.link)!;
    if (shown.get(e.id) === node) continue;
    const alone = showing.get(node) === 1 && nodes.has(node);
    (alone ? unknown.owned : unknown.copies).push({ element: e.id, node });
  }
  return unknown;
}

/**
 * The deletions this browser just made of a node's Element: one seen shown
 * before (`before`: each node's Element as last seen), now deleted, or gone
 * from the scene (a file opened in its place).
 */
function deletedNow(elements: readonly Shown[], before: ReadonlyMap<string, Shown>): NodeElement[] {
  const present = new Set(elements.map((e) => e.id));
  const gone = [...before.values()].filter((e) => !present.has(e.id));
  return [...elements, ...gone].flatMap((e) => {
    const deleted = e.isDeleted || !present.has(e.id);
    if (!deleted || before.get(e.id)?.isDeleted !== false || !isNodeElement(e)) return [];
    return [{ element: e.id, node: nodeIdOf(e.link)! }];
  });
}

/**
 * The deletions this browser just made that would end a session, to confirm
 * first (`deletedNow`): of a node holding a session that no other Element
 * still shows.
 */
export function deletionsToConfirm(
  elements: readonly Shown[],
  before: ReadonlyMap<string, Shown>,
  nodes: ReadonlyMap<string, CanvasNode>,
): NodeElement[] {
  const stillShown = new Set(elements.filter((e) => !e.isDeleted && isNodeElement(e)).map((e) => nodeIdOf(e.link)));
  return deletedNow(elements, before).filter(({ node }) => {
    const state = nodes.get(node)?.state;
    return state !== undefined && isActive(state) && !stillShown.has(node);
  });
}

/** A deletion refused, with why. */
export interface Refused extends NodeElement {
  refusal: string;
}

/**
 * The deletions this browser just made (`deletedNow`) of a node the caller
 * may not open (`refusal` says why, `undefined` when it may), whatever its
 * state: the daemon refuses the whole save that takes it off the scene.
 */
export function deletionsRefused(
  elements: readonly Shown[],
  before: ReadonlyMap<string, Shown>,
  nodes: ReadonlyMap<string, CanvasNode>,
  refusal: (node: CanvasNode) => string | undefined,
): Refused[] {
  return deletedNow(elements, before).flatMap((deleted) => {
    const node = nodes.get(deleted.node);
    const why = node && refusal(node);
    return why ? [{ ...deleted, refusal: why }] : [];
  });
}

/** How long a session has run since `startedAt`: « 48 min », « 2 h 14 min », « 3 d ». */
export function runningFor(startedAt: string, now: Date = new Date()): string {
  const minutes = Math.floor(Math.max(0, now.getTime() - new Date(startedAt).getTime()) / 60_000);
  if (minutes < 1) return "<1 min";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 ? `${hours} h ${minutes % 60} min` : `${hours} h`;
  return `${Math.floor(hours / 24)} d`;
}

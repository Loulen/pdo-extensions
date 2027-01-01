// « Send to node » outside React and Excalidraw, pure (CAN-8, design of CAN-1,
// decision 9): when a selection may be sent (it holds more than nodes), what
// its image shows, how the list of the Agent nodes filters and groups (this
// Canvas first), the shortcut, what the toast says, and the node « Go to
// node » centres once its Canvas is open.
import type { SendTarget } from "./api";
import { isNodeElement } from "./nodes";

/** An Element, as a selection reads it. */
interface Selectable {
  id: string;
  type: string;
  link?: string | null;
  isDeleted?: boolean;
  containerId?: string | null;
  frameId?: string | null;
}

const selectedOf = <E extends Selectable>(elements: readonly E[], selected: Readonly<Record<string, boolean>>) =>
  elements.filter((e) => !e.isDeleted && selected[e.id]);

/** Whether a selection may be sent: it holds something else than nodes. */
export function canSend(elements: readonly Selectable[], selected: Readonly<Record<string, boolean>>): boolean {
  return selectedOf(elements, selected).some((e) => !isNodeElement(e));
}

/**
 * The elements the image of a selection shows: the selected ones, the text
 * bound to a selected shape, and what lies in a selected frame, in the scene's
 * order.
 */
export function selectionToSend<E extends Selectable>(
  elements: readonly E[],
  selected: Readonly<Record<string, boolean>>,
): E[] {
  const ids = new Set(selectedOf(elements, selected).map((e) => e.id));
  return elements.filter(
    (e) =>
      !e.isDeleted &&
      (ids.has(e.id) || (e.containerId != null && ids.has(e.containerId)) || (e.frameId != null && ids.has(e.frameId))),
  );
}

/** A name as the filter compares it: lower case, without accents. */
const folded = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

/** The Agent nodes a selection may go to: those of this Canvas, then the others. */
export interface SendGroups {
  here: SendTarget[];
  others: SendTarget[];
}

/** The targets whose name holds `query`, this Canvas's first, each group in the daemon's order. */
export function sendGroups(targets: readonly SendTarget[], canvasId: string, query: string): SendGroups {
  const wanted = folded(query.trim());
  const kept = targets.filter((t) => folded(t.name).includes(wanted));
  return {
    here: kept.filter((t) => t.canvas_id === canvasId),
    others: kept.filter((t) => t.canvas_id !== canvasId),
  };
}

/** The targets in the order the list shows them (↑↓ walk it). */
export function inOrder(groups: SendGroups): SendTarget[] {
  return [...groups.here, ...groups.others];
}

/** Ctrl+Shift+Enter (⌘⇧Enter on a Mac): send the selection. */
export function isSendShortcut(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }): boolean {
  return e.key === "Enter" && e.shiftKey && (e.ctrlKey || e.metaKey) && !e.altKey;
}

/** What the toast says once the image waits in the node's prompt. */
export function sentText(name: string): string {
  return `Image dropped into ${name}'s prompt, not submitted.`;
}

/** What the picker's header says of a selection. */
export function selectionText(count: number): string {
  const what = count === 1 ? "1 selected element" : `${count} selected elements`;
  return `A PNG of ${what}. It lands in the agent's prompt; you finish the instruction and press Enter.`;
}

/** The node « Go to node » asked for, until the board of its Canvas takes it. */
let pending: { canvasId: string; nodeId: string } | null = null;
const listeners = new Set<() => void>();

/** « Go to node »: the board of `canvasId` centres the node `nodeId`, now if open, else once open. */
export function requestNodeFocus(canvasId: string, nodeId: string): void {
  pending = { canvasId, nodeId };
  for (const listener of listeners) listener();
}

/** Called at each request of « Go to node »; gives what stops it. */
export function onNodeFocus(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The node to centre on the board of `canvasId`, if one was asked: taken once. */
export function takeNodeFocus(canvasId: string): string | null {
  if (pending?.canvasId !== canvasId) return null;
  const { nodeId } = pending;
  pending = null;
  return nodeId;
}

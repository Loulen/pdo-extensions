// The Nodes de canvas outside React and Excalidraw, pure (CAN-5, design of
// CAN-1, decisions 1 to 5): the link of their Element, their size when posed,
// how their state reads, what their form sends, how a refusal of the Cap is
// said. How a node shows on the image of the scene: `sceneNodes.ts`.
import type { CanvasNode, HarnessCatalog, NodeConfig, NodeForm, NodeKind, NodeState, Project } from "./api";

/** The scheme of the link of a node's Element (the daemon's `domain/node.rs`). */
export const NODE_LINK = "pdo-canvas-node:";

/** The link of the Element of the node `id`. */
export function nodeLink(id: string): string {
  return `${NODE_LINK}${id}`;
}

/** The node an Element's link names, if it names one. */
export function nodeIdOf(link: string | null | undefined): string | null {
  return link?.startsWith(NODE_LINK) ? link.slice(NODE_LINK.length) || null : null;
}

/** Whether an Element is a node's: an embeddable whose link names a node. */
export function isNodeElement(element: { type: string; link?: string | null }): boolean {
  return element.type === "embeddable" && nodeIdOf(element.link) !== null;
}

/** A fresh id for a node's Element. `crypto.randomUUID` exists only in a secure
 *  context: over plain http off localhost (a Tailscale or LAN address), the page
 *  has only `getRandomValues`. */
export function elementId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** An Element as a click on it reads it. */
interface Placed {
  type: string;
  link?: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Whether a click activates a node's terminal: short, unmoved, without a
 * modifier, anywhere in the node's box, off its resize handles. Excalidraw
 * activates on a click in the central third only; the board activates on the
 * rest of the body, the node selected or not.
 */
export function activatedByClick(click: {
  element: Placed | null;
  /** Where the pointer went down, in scene units. */
  at: { x: number; y: number };
  dragged: boolean;
  /** How long the button was held. */
  ms: number;
  modifiers: boolean;
  /** The pointer went down on a resize handle of the selected node. */
  resizing: boolean;
}): boolean {
  const { element: e, at } = click;
  if (!e || !isNodeElement(e) || click.dragged || click.ms >= 300 || click.modifiers || click.resizing) return false;
  // The box test keeps a node selected before, clicked elsewhere, inert.
  return at.x >= e.x && at.x <= e.x + e.width && at.y >= e.y && at.y <= e.y + e.height;
}

/**
 * Excalidraw's scroll that puts the centre of `element` at the centre of the
 * view, less `inset` screen pixels at its right (the drawer over the Canvas),
 * at the view's zoom: « Go to node ».
 */
export function centeredScroll(
  element: { x: number; y: number; width: number; height: number },
  view: { width: number; height: number; zoom: number },
  inset = 0,
): { scrollX: number; scrollY: number } {
  const visible = Math.max(view.width - inset, view.width / 2);
  return {
    scrollX: visible / 2 / view.zoom - (element.x + element.width / 2),
    scrollY: view.height / 2 / view.zoom - (element.y + element.height / 2),
  };
}

/** The size a node takes when posed by a click without a drag, in canvas units. */
export const NODE_SIZE: Record<NodeKind, { width: number; height: number }> = {
  agent: { width: 600, height: 400 },
  terminal: { width: 560, height: 340 },
};

/** The smallest a node is posed, in canvas units: its header and a few lines. */
export const NODE_MIN_SIZE = { width: 240, height: 160 };

/** Under this drag, in canvas units, the press was a click. */
const CLICK_DRAG = 8;

/**
 * Where a node is posed, as Excalidraw draws a rectangle: the press is a
 * corner, the release the opposite one, never smaller than NODE_MIN_SIZE (it
 * then grows from the corner pressed). A click poses NODE_SIZE.
 */
export function posedRect(
  kind: NodeKind,
  from: { x: number; y: number },
  to: { x: number; y: number },
): { x: number; y: number; width: number; height: number } {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (Math.abs(dx) < CLICK_DRAG && Math.abs(dy) < CLICK_DRAG) return { x: from.x, y: from.y, ...NODE_SIZE[kind] };
  const width = Math.max(Math.abs(dx), NODE_MIN_SIZE.width);
  const height = Math.max(Math.abs(dy), NODE_MIN_SIZE.height);
  return { x: dx < 0 ? from.x - width : from.x, y: dy < 0 ? from.y - height : from.y, width, height };
}

/** How a state reads in a node's header, and its tone. */
export const STATE_LABEL: Record<NodeState, string> = {
  not_started: "Not started",
  starting: "Starting",
  running: "Running",
  awaiting_user: "Awaiting you",
  ended: "Ended",
};

/** Whether a node of this state holds a session (and a slot of the Cap). */
export function isActive(state: NodeState): boolean {
  return state === "starting" || state === "running" || state === "awaiting_user";
}

/** The harness a session launches with when nothing names one: the core's floor. */
export const HARNESS_FLOOR = "claude";

/**
 * `harness · model` of an Agent: the instance's defaults where it sets none
 * (no default harness: the core's floor; no default model: the account's, unnamed).
 */
export function harnessLine(node: CanvasNode, catalog: HarnessCatalog | null): string | null {
  if (node.kind !== "agent") return "shell";
  const harness = node.config.harness ?? (catalog ? (catalog.defaultHarness ?? HARNESS_FLOOR) : null);
  const model = node.config.model ?? (harness ? catalog?.defaultModels[harness] : undefined) ?? null;
  return [harness, model].filter((x): x is string => !!x).join(" · ") || null;
}

/** The folder a node of a Canvas of `project` starts in by default, as shown. */
export function defaultFolderOf(project: Project | null | undefined): string {
  return project?.primary_repo ?? "~ (your home)";
}

/** What a node's form holds. */
export interface FormValues {
  name: string;
  /** The folder typed; `""`: the default one. */
  folder: string;
  harness: string | null;
  model: string | null;
  effort: string | null;
  prompt: string;
}

export function formValues(node: CanvasNode): FormValues {
  return {
    name: node.name,
    folder: node.folder ?? "",
    harness: node.config.harness,
    model: node.config.model,
    effort: node.config.effort,
    prompt: node.config.prompt ?? "",
  };
}

/**
 * What Start sends of a form: its name, its folder (`null`, the default: the
 * one shown when nothing was typed), and for an Agent its configuration.
 */
export function formToSend(kind: NodeKind, values: FormValues): NodeForm {
  const form: NodeForm = {
    name: values.name.trim(),
    folder: values.folder.trim() || null,
  };
  if (kind === "agent") {
    const config: NodeConfig = {
      harness: values.harness || null,
      model: values.model || null,
      effort: values.effort || null,
      prompt: values.prompt.trim() ? values.prompt : null,
    };
    Object.assign(form, config);
  }
  return form;
}

/**
 * A refusal as the node's frame says it: a full Cap in the words of the design
 * (« Session cap reached (20 / 20). Terminate a session, or raise the cap in
 * Settings. »), anything else as the daemon said it.
 */
export function refusalText(error: { slug?: string; message: string }): string {
  if (error.slug === "session_cap" || /session cap reached/i.test(error.message)) {
    const counts = /\((\d+)\s*\/\s*(\d+)/.exec(error.message);
    const gauge = counts ? ` (${counts[1]} / ${counts[2]})` : "";
    return `Session cap reached${gauge}. Terminate a session, or raise the cap in Settings.`;
  }
  return error.message;
}


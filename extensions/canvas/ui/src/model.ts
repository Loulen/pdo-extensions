// The logic of the page outside Excalidraw, pure: the sidebar's groups, the
// conversions of an image, the words of a date, the page's paths.
import type { Canvas, Project } from "./api";

/** One group of the sidebar: a Projet, or « No project » (`projectId` null). */
export interface Group {
  key: string;
  projectId: string | null;
  label: string;
  canvases: Canvas[];
}

/** The key of the « No project » group. */
export const NO_PROJECT = "__none__";

/**
 * The sidebar's groups: one per Projet holding a Canvas, in the core's order
 * of the Projets (a Projet the core does not list comes after, by name), then
 * « No project », always there. Canvases by name within a group.
 */
export function groupCanvases(canvases: Canvas[], projects: Project[]): Group[] {
  const byName = (a: Canvas, b: Canvas) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  const groups = new Map<string, Group>();
  for (const canvas of canvases) {
    const key = canvas.project_id ?? NO_PROJECT;
    let group = groups.get(key);
    if (!group) {
      const label = canvas.project_id
        ? (projects.find((p) => p.id === canvas.project_id)?.name ?? canvas.project_name ?? canvas.project_id)
        : "No project";
      group = { key, projectId: canvas.project_id, label, canvases: [] };
      groups.set(key, group);
    }
    group.canvases.push(canvas);
  }
  const order = (group: Group) => {
    const index = projects.findIndex((p) => p.id === group.projectId);
    return index === -1 ? projects.length : index;
  };
  const projectGroups = [...groups.values()]
    .filter((g) => g.projectId !== null)
    .sort((a, b) => order(a) - order(b) || a.label.localeCompare(b.label));
  const none = groups.get(NO_PROJECT) ?? { key: NO_PROJECT, projectId: null, label: "No project", canvases: [] };
  return [...projectGroups, none].map((g) => ({ ...g, canvases: [...g.canvases].sort(byName) }));
}

/** The bytes and the type of a `data:` URL (an image Excalidraw holds). */
export function dataUrlToBytes(dataUrl: string): { mimeType: string; bytes: Uint8Array<ArrayBuffer> } {
  const comma = dataUrl.indexOf(",");
  const header = dataUrl.slice(5, comma);
  const payload = dataUrl.slice(comma + 1);
  const mimeType = header.split(";")[0] || "application/octet-stream";
  if (header.endsWith(";base64")) {
    const binary = atob(payload);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    return { mimeType, bytes };
  }
  return { mimeType, bytes: new TextEncoder().encode(decodeURIComponent(payload)) as Uint8Array<ArrayBuffer> };
}

/** A `data:` URL of `blob`, as Excalidraw holds a file. */
export function blobToDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

/** « just now », « 5 min ago », « 3 h ago », « 2 days ago », or the date. */
export function timeAgo(iso: string, now: Date = new Date()): string {
  const then = new Date(iso);
  const seconds = Math.max(0, (now.getTime() - then.getTime()) / 1000);
  if (seconds < 60) return "just now";
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3600)} h ago`;
  const days = Math.floor(seconds / 86_400);
  if (days < 30) return `${days} day${days > 1 ? "s" : ""} ago`;
  return then.toLocaleDateString();
}

/** The page's path of `canvas` (`<id>`), and of the Trash. */
export const TRASH_PATH = "trash";

/** What the page shows for `path`: the Trash, a Canvas, or nothing chosen. */
export type Screen = { kind: "home" } | { kind: "trash" } | { kind: "canvas"; id: string };

export function screenOf(path: string): Screen {
  const clean = path.replace(/^\/+|\/+$/g, "");
  if (!clean) return { kind: "home" };
  if (clean === TRASH_PATH) return { kind: "trash" };
  return { kind: "canvas", id: decodeURIComponent(clean.split("/")[0]) };
}

export function pathOf(screen: Screen): string {
  switch (screen.kind) {
    case "home":
      return "";
    case "trash":
      return TRASH_PATH;
    case "canvas":
      return encodeURIComponent(screen.id);
  }
}

/**
 * The screen the page opens on: its path's, or, opened from its icon (no
 * path), the last Canvas this browser showed, still to be checked against the
 * list (`restoring`). The restore does not write the address: `navigate`
 * pushes an entry of history, and « Back » would land on the bare page.
 */
export function initialScreen(path: string, last: string | null): { screen: Screen; restoring: string | null } {
  const screen = screenOf(path);
  if (screen.kind === "home" && last) return { screen: { kind: "canvas", id: last }, restoring: last };
  return { screen, restoring: null };
}

/**
 * What a restore of `restoring` becomes once the list is read (`null` until
 * then): the Canvas if listed, else (gone, or in the Trash, which the list
 * leaves out) the home, silently.
 */
export function restoredScreen(restoring: string, canvases: Canvas[] | null): Screen | null {
  if (canvases === null) return null;
  return canvases.some((c) => c.id === restoring) ? { kind: "canvas", id: restoring } : { kind: "home" };
}

/** The full deep link of `path`, to copy: `<origin>/#/ext/canvas/topbar/end/<path>`. */
export function deepLink(path: string, origin: string = window.location.origin): string {
  return `${origin}/#/ext/canvas/topbar/end/${path}`;
}

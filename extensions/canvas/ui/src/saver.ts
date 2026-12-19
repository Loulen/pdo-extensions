// What a save of a scene sends, worked out from what Excalidraw holds and what
// the daemon has (ADR-0011): the Elements whose version changed (deleted ones
// included), an Element gone from the scene as a deleted copy (loading a file
// replaces the scene without marking the old Elements deleted), the images not
// uploaded yet, the background when it changed. Pure, outside Excalidraw.
//
// The daemon keeps the higher version: a local Element that does not beat its
// copy there (a file opened over a deleted Element of the same id) is sent one
// version above it, so that what this browser shows is what is kept.
import { ApiError, type StoredElement } from "./api";

/** An image as Excalidraw holds it (`BinaryFileData`). */
export interface HeldFile {
  id: string;
  mimeType: string;
  dataURL: string;
}

export interface Pending {
  elements: StoredElement[];
  files: HeldFile[];
  background: string | null;
  /** The local version of each Element sent, by id. */
  local: Map<string, { version: number; nonce: number }>;
}

/** Excalidraw's background when a scene has none. */
export const DEFAULT_BACKGROUND = "#ffffff";

/** A random 31-bit integer, as Excalidraw draws its nonces. */
function nonce(): number {
  return Math.floor(Math.random() * 2 ** 31);
}

export class SceneSaver {
  /**
   * The copy of each Element the daemon has, by id: a copy, since Excalidraw
   * mutates its Elements in place (an image's file, its size).
   */
  private saved = new Map<string, StoredElement>();
  /**
   * The local version and nonce of each Element last sent (or loaded), by id.
   * The nonce too: past 2^53 - 1 a browser's version no longer moves (2^53 + 1
   * is 2^53), and a change is told by its fresh nonce.
   */
  private seen = new Map<string, { version: number; nonce: number }>();
  private uploaded = new Set<string>();
  /** The images the daemon refused (empty, too big, not an image): not sent again. */
  private refused = new Set<string>();
  private background: string;

  /** The scene as loaded: its Elements, deleted ones included. */
  constructor(elements: readonly StoredElement[], fileIds: readonly string[], background: string | null) {
    for (const e of elements) {
      this.saved.set(e.id, { ...e });
      this.seen.set(e.id, { version: e.version, nonce: e.versionNonce });
    }
    for (const id of fileIds) this.uploaded.add(id);
    this.background = background ?? DEFAULT_BACKGROUND;
  }

  /** What to send for the scene `elements` (deleted ones included), `files` and `background`. */
  pending(elements: readonly StoredElement[], files: Record<string, HeldFile>, background: string | null): Pending {
    const local = new Map<string, { version: number; nonce: number }>();
    const sent: StoredElement[] = [];
    for (const e of elements) {
      const seen = this.seen.get(e.id);
      if (seen && seen.version === e.version && seen.nonce === e.versionNonce) continue;
      local.set(e.id, { version: e.version, nonce: e.versionNonce });
      const stored = this.saved.get(e.id);
      // Copies: what is sent is what is confirmed, whatever Excalidraw does meanwhile.
      sent.push(
        stored && stored.version >= e.version ? { ...e, version: stored.version + 1, versionNonce: nonce() } : { ...e },
      );
    }
    const present = new Set(elements.map((e) => e.id));
    for (const e of this.saved.values()) {
      if (present.has(e.id) || e.isDeleted) continue;
      sent.push({ ...e, isDeleted: true, version: e.version + 1, versionNonce: nonce() });
    }
    const used = new Set(
      elements.filter((e) => !e.isDeleted && typeof e.fileId === "string").map((e) => e.fileId as string),
    );
    return {
      elements: sent,
      files: Object.values(files).filter((f) => used.has(f.id) && !this.uploaded.has(f.id) && !this.refused.has(f.id)),
      background: background !== null && background !== this.background ? background : null,
      local,
    };
  }

  /** The daemon took `pending`. */
  confirm(pending: Pending): void {
    for (const e of pending.elements) {
      this.saved.set(e.id, { ...e });
      const local = pending.local.get(e.id);
      if (local !== undefined) this.seen.set(e.id, local);
    }
    for (const f of pending.files) this.uploaded.add(f.id);
    if (pending.background !== null) this.background = pending.background;
  }

  /**
   * The scene took copies the daemon holds (another's save, a stale answer):
   * they are saved as they are, and the images they use are there.
   */
  acknowledge(elements: readonly StoredElement[], background: string | null = null): void {
    for (const e of elements) {
      this.saved.set(e.id, { ...e });
      this.seen.set(e.id, { version: e.version, nonce: e.versionNonce });
      if (typeof e.fileId === "string") this.uploaded.add(e.fileId);
    }
    if (background !== null) this.background = background;
  }

  /**
   * The daemon holds `elements` (stale answers of a save): its copies, without
   * taking them as seen here. Whether the scene keeps them is the
   * reconciliation's call; acknowledge the ones it keeps.
   */
  held(elements: readonly StoredElement[]): void {
    for (const e of elements) this.saved.set(e.id, { ...e });
  }

  /** The daemon refused the image `fileId` for good: the scene is saved without it. */
  refuse(fileId: string): void {
    this.refused.add(fileId);
  }

  /** Whether `pending` holds nothing to send. */
  static empty(pending: Pending): boolean {
    return pending.elements.length === 0 && pending.files.length === 0 && pending.background === null;
  }
}

/** How a save reaches the daemon. */
export interface Sender {
  file(file: HeldFile): Promise<unknown>;
  /** Answers the version of the scene after the save, and the stored copies that beat Elements sent, if any. */
  scene(elements: StoredElement[], background: string | null): Promise<{ scene_version: number; stale?: StoredElement[] }>;
}

/** What a save brought. */
export interface Sent {
  /** Why each image the daemon refused was refused. */
  refused: string[];
  /** The stored copies that beat Elements sent. */
  stale: StoredElement[];
  /** The version of the scene after the save; `null` when no scene was sent. */
  sceneVersion: number | null;
}

/** The daemon refuses this file whatever the retry (empty, too big, not an image). */
function refusedForGood(e: unknown): e is ApiError {
  return e instanceof ApiError && (e.status === 400 || e.status === 413);
}

/**
 * Sends `pending`, images first, and confirms it to `saver`. An image the
 * daemon refuses is left out for good, the rest of the scene saved: the
 * returned reasons, one per image refused. The stored copies that beat
 * Elements sent come back, to reconcile into the scene; an Element changed
 * here since is sent again, above them.
 * Any other failure throws, and everything stays pending for the next save.
 */
export async function sendPending(saver: SceneSaver, pending: Pending, send: Sender): Promise<Sent> {
  const refused: string[] = [];
  let stale: StoredElement[] = [];
  for (const file of pending.files) {
    try {
      await send.file(file);
    } catch (e) {
      if (!refusedForGood(e)) throw e;
      saver.refuse(file.id);
      refused.push(e.message);
    }
  }
  let sceneVersion: number | null = null;
  if (pending.elements.length > 0 || pending.background !== null) {
    const saved = await send.scene(pending.elements, pending.background);
    sceneVersion = saved.scene_version;
    stale = saved.stale ?? [];
  }
  saver.confirm(pending);
  saver.held(stale);
  return { refused, stale, sceneVersion };
}

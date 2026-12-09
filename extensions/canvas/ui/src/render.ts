// The image of a scene (ADR-0011): the browser that saves a new version of the
// scene exports its SVG and sends it to the daemon, which rasterizes it for
// `pdo ext canvas view` and `export`. One entry point, `sceneSaved(version)`,
// whatever carried the save; one image at a time, the last version only.
// What the image shows besides the scene, the names of the nodes, draws it
// again at the latest version known (`redraw`).
//
// At rest (ADR-0013): the image is drawn once the board has been still for
// REST_DELAY ms, in the browser's idle time, and when the Canvas is left
// (`flush`); never while a stroke is drawn (`strokeStarted` to
// `strokeEnded`), whose ink it would hold up. Pure, outside Excalidraw: the
// board gives `produce`.

import { nodesAsFrames } from "./sceneNodes";

/**
 * How long the board stays still (no save, no stroke) before its image is
 * drawn, in ms; the browser's idle time adds at most IDLE_TIMEOUT: about 5 s.
 */
export const REST_DELAY = 4000;

/** The longest the image waits for the browser's idle time once the board is at rest, in ms. */
export const IDLE_TIMEOUT = 1000;

/** Runs `task` in the browser's idle time (at most IDLE_TIMEOUT ms later); the returned function cancels it. */
export type IdleScheduler = (task: () => void) => () => void;

/** `requestIdleCallback` where the browser has it (not Safari); else at once, the rest timer being a task of its own. */
export const whenIdle: IdleScheduler = (task) => {
  if (typeof requestIdleCallback !== "function") {
    task();
    return () => {};
  }
  const handle = requestIdleCallback(() => task(), { timeout: IDLE_TIMEOUT });
  return () => cancelIdleCallback(handle);
};

/** The padding around the elements of the image, in canvas units. */
export const IMAGE_PADDING = 10;

/**
 * The elements an image shows, out of the scene's: as they are, but a node of
 * canvas, drawn as a frame bearing its name (`names`, by node id), its
 * terminal being no part of the scene.
 */
export function forImage<T extends { id: string; type: string; link?: string | null }>(
  elements: readonly T[],
  names: ReadonlyMap<string, string> = new Map(),
): readonly T[] {
  return nodesAsFrames(elements as unknown as (T & Record<string, unknown>)[], names);
}

/** A scene as an image is drawn of it. */
export interface SceneSnapshot<E, F> {
  elements: readonly E[];
  files: F;
  background: string;
}

/**
 * The scene to draw: the last one Excalidraw gave (`onChange`), which outlives
 * the board (Excalidraw empties its own scene when it unmounts, and an image
 * drawn then would be blank); else Excalidraw's own while it is mounted
 * (`mounted`, `null` once gone). Its deleted elements left out.
 */
export function sceneToDraw<E extends { isDeleted?: boolean }, F>(
  last: SceneSnapshot<E, F> | null,
  mounted: (() => SceneSnapshot<E, F>) | null,
): SceneSnapshot<E, F> | null {
  const scene = last ?? mounted?.() ?? null;
  return scene && { ...scene, elements: scene.elements.filter((e) => !e.isDeleted) };
}

/** An image of the scene: its SVG and its top left corner in the canvas. */
export interface SceneImage {
  svg: string;
  x: number;
  y: number;
}

export interface RendererOptions {
  /** The image of the scene as it is now; `null`: nothing to draw. */
  produce: () => Promise<SceneImage | null>;
  send: (sceneVersion: number, image: SceneImage) => Promise<unknown>;
  /** How long the board stays still before the image is drawn, in ms (REST_DELAY). */
  delay?: number;
  /** When, once at rest, the image is drawn (`whenIdle`). */
  idle?: IdleScheduler;
  onError?: (message: string) => void;
}

/**
 * Where the image of elements whose bounds are `[minX, minY, maxX, maxY]`
 * lies: Excalidraw's export starts `padding` before them. `null` when the
 * bounds are no numbers.
 */
export function imageOrigin(bounds: readonly number[], padding: number): { x: number; y: number } | null {
  const [minX, minY] = bounds;
  if (!Number.isFinite(minX) || !Number.isFinite(minY)) return null;
  return { x: minX - padding, y: minY - padding };
}

export class SceneRenderer {
  private readonly options: RendererOptions;
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** Cancels the wait for the browser's idle time, once at rest. */
  private idling: (() => void) | null = null;
  /** A stroke is under way: no image until it ends. */
  private drawing = false;
  /** The last version saved, waiting for its image. */
  private wanted: number | null = null;
  /** The last version whose image was sent. */
  private sent = -1;
  /** The latest version of the scene known: what a redraw shows. */
  private latest = -1;
  /** The next image is drawn even for a version already sent. */
  private again = false;
  private running: Promise<void> | null = null;
  private disposed = false;

  constructor(options: RendererOptions) {
    this.options = options;
  }

  /** A new version of the scene was saved: its image is drawn once the board is at rest. */
  sceneSaved(version: number): void {
    this.known(version);
    if (this.disposed || version <= this.sent) return;
    this.wanted = Math.max(version, this.wanted ?? version);
    this.schedule();
  }

  /** The scene is at `version` (loaded, saved by another browser): no image for that. */
  known(version: number): void {
    this.latest = Math.max(this.latest, version);
  }

  /**
   * What the image shows changed outside the scene (a node renamed): drawn
   * again once at rest, at the latest version known, even one already sent.
   */
  redraw(): void {
    if (this.disposed || this.latest < 0) return;
    this.wanted = Math.max(this.latest, this.wanted ?? this.latest);
    this.again = true;
    this.schedule();
  }

  /** A stroke started: no image is drawn until it ends, and the rest counts from its end. */
  strokeStarted(): void {
    this.drawing = true;
    this.cancel();
  }

  /** The stroke ended: the image waiting is drawn once the board is at rest again. */
  strokeEnded(): void {
    if (!this.drawing) return;
    this.drawing = false;
    if (this.wanted !== null && !this.disposed) this.schedule();
  }

  /** The wait for rest starts again; none while a stroke is under way (`strokeEnded` starts it). */
  private schedule(): void {
    this.cancel();
    if (this.drawing) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      let ran = false;
      const cancel = (this.options.idle ?? whenIdle)(() => {
        ran = true;
        this.idling = null;
        void this.run();
      });
      // An idle time given at once has nothing left to cancel.
      if (!ran) this.idling = cancel;
    }, this.options.delay ?? REST_DELAY);
  }

  private cancel(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.idling?.();
    this.idling = null;
  }

  /** Draws the image waiting, now, stroke or not (the Canvas is left). */
  async flush(): Promise<void> {
    this.cancel();
    await this.run(true);
  }

  /** No image anymore (the board closes). */
  dispose(): void {
    this.disposed = true;
    this.cancel();
  }

  private async run(now = false): Promise<void> {
    if (this.running) {
      await this.running;
      return this.run(now);
    }
    // A stroke started while the image waited for idle time: drawn after it.
    if (this.drawing && !now) return;
    const version = this.wanted;
    if (version === null || (version <= this.sent && !this.again) || this.disposed) return;
    this.wanted = null;
    this.again = false;
    this.running = (async () => {
      try {
        const image = await this.options.produce();
        if (!image || this.disposed) return;
        await this.options.send(version, image);
        this.sent = Math.max(this.sent, version);
      } catch (e) {
        // Drawn again at the next save.
        this.options.onError?.(e instanceof Error ? e.message : String(e));
      }
    })();
    try {
      await this.running;
    } finally {
      this.running = null;
    }
    // Saved meanwhile: drawn at once, unless a stroke started or a wait for rest is under way.
    if (this.wanted !== null && (this.wanted > this.sent || this.again) && !this.timer && !this.idling) await this.run(now);
  }
}

// What the two ink patches of Excalidraw ask the board (CAN-17, ADR-0012):
// vite.config.ts patches Excalidraw's code at the build to call the hook the
// board puts on `window` under INK_HOOK; without it (no board, or read only),
// Excalidraw behaves as it was published.
//
// - Points regroupés: Excalidraw handles one `pointermove` per frame (the
//   first one, the others are dropped) and keeps one point of it, whereas the
//   browser groups in each event the samples of the pen since the last one
//   (`getCoalescedEvents`). The board queues every sample of the stroke's
//   pointer as it comes; the patched freehand move takes the queue and
//   appends all of its samples, with their pressure, in one mutation. A
//   browser without `getCoalescedEvents` gets no hook for it: the original
//   way.
// - Encre basse latence: the canvas that draws the Trait en cours takes a
//   `desynchronized` 2D context when `desynchronized` says so (« Low-latency
//   ink », browserSettings.ts). Excalidraw creates that canvas for each
//   stroke: a change applies from the next one.
//
// The stroke stays an ordinary `freedraw` Element: other browsers and the
// image draw it unchanged.

/** The name of the hook on `window`, which the patched code reads (vite.config.ts). */
export const INK_HOOK = "__pdoCanvasInk";

/** A sample of the pen: where it was on the page (`clientX`, `clientY`) and how hard it pressed. */
export interface Sample {
  x: number;
  y: number;
  pressure: number;
}

/** What the patch reads of the Element being drawn (Excalidraw's `freedraw`). */
export interface Freedraw {
  x: number;
  y: number;
  points: readonly (readonly [number, number])[];
  pressures: readonly number[];
  simulatePressure: boolean;
}

/** What the patch writes into the Element, in one mutation. */
export interface FreedrawUpdate {
  points: (readonly [number, number])[];
  pressures: readonly number[];
}

export interface InkHook {
  /**
   * A move of the freehand tool, handled by Excalidraw: `event` and its
   * position `at` in the scene, at `zoom`. Gives what to append to `element`:
   * `null` when nothing is new, `undefined` when Excalidraw's own way applies
   * (no sample queued for this pointer).
   */
  coalesced?: (event: PointerEvent, at: { x: number; y: number }, zoom: number, element: Freedraw) => FreedrawUpdate | null | undefined;
  /** Whether the stroke's canvas is drawn desynchronized from the compositor. */
  readonly desynchronized: boolean;
}

/** Past this many samples not taken (a drag of another tool), the oldest go. */
export const QUEUE_LIMIT = 4096;

/** The samples of the pointer pressed, from its press, until Excalidraw takes them. */
export class SampleQueue {
  private pointer: number | null = null;
  private down = false;
  private samples: Sample[] = [];

  /** A press: a new stroke, from an empty queue. */
  press(pointer: number): void {
    this.pointer = pointer;
    this.down = true;
    this.samples = [];
  }

  /**
   * The samples of a move. Only those of the pointer pressed, while it is:
   * a pen hovering adds nothing.
   */
  move(pointer: number, samples: readonly Sample[]): void {
    if (!this.down || pointer !== this.pointer) return;
    this.samples.push(...samples);
    if (this.samples.length > QUEUE_LIMIT) this.samples.splice(0, this.samples.length - QUEUE_LIMIT);
  }

  /**
   * The pointer is lifted. What it queued stays to take: Excalidraw handles
   * its last move at the lift, after this.
   */
  lift(pointer: number): void {
    if (pointer === this.pointer) this.down = false;
  }

  /** The samples queued for `pointer`, which leave the queue. */
  take(pointer: number): Sample[] {
    if (pointer !== this.pointer || this.samples.length === 0) return [];
    const taken = this.samples;
    this.samples = [];
    return taken;
  }
}

/**
 * The points `samples` add to `element`. Each sample is placed in the scene
 * from the move Excalidraw handled (`event` at `at`), at `zoom`: the same
 * place Excalidraw would give it. A sample where the last point already is
 * is skipped, as Excalidraw skips it; `null` when none is new.
 */
export function appendSamples(
  element: Freedraw,
  event: { clientX: number; clientY: number },
  at: { x: number; y: number },
  zoom: number,
  samples: readonly Sample[],
): FreedrawUpdate | null {
  const points = [...element.points];
  const pressures = element.simulatePressure ? element.pressures : [...element.pressures];
  let last = points.at(-1);
  let added = false;
  for (const sample of samples) {
    const dx = at.x + (sample.x - event.clientX) / zoom - element.x;
    const dy = at.y + (sample.y - event.clientY) / zoom - element.y;
    if (last && last[0] === dx && last[1] === dy) continue;
    last = [dx, dy];
    points.push(last);
    if (!element.simulatePressure) (pressures as number[]).push(sample.pressure);
    added = true;
  }
  return added ? { points, pressures } : null;
}

/** Whether this browser groups the samples of a pointer (`getCoalescedEvents`). */
export function groupsSamples(target: Window): boolean {
  const pointerEvent = (target as Window & { PointerEvent?: typeof PointerEvent }).PointerEvent;
  return typeof pointerEvent === "function" && typeof pointerEvent.prototype.getCoalescedEvents === "function";
}

function samplesOf(e: PointerEvent): Sample[] {
  const coalesced = e.getCoalescedEvents();
  const events = coalesced.length > 0 ? coalesced : [e];
  return events.map((s) => ({ x: s.clientX, y: s.clientY, pressure: s.pressure }));
}

/**
 * Puts the hook on `target` until the returned function takes it off:
 * every sample of the pointer pressed is queued for the freehand move, and
 * `desynchronized` answers whether the ink is low-latency.
 */
export function installInk(target: Window, ink: { desynchronized: () => boolean }): () => void {
  const queue = new SampleQueue();
  const grouped = groupsSamples(target);
  const hook: InkHook = {
    get desynchronized() {
      return ink.desynchronized();
    },
  };
  const onDown = (e: PointerEvent) => queue.press(e.pointerId);
  const onMove = (e: PointerEvent) => queue.move(e.pointerId, samplesOf(e));
  const onUp = (e: PointerEvent) => queue.lift(e.pointerId);
  if (grouped) {
    hook.coalesced = (event, at, zoom, element) => {
      const samples = queue.take(event.pointerId);
      return samples.length === 0 ? undefined : appendSamples(element, event, at, zoom, samples);
    };
    // Before Excalidraw's own listeners (on `window`, bubbling).
    target.addEventListener("pointerdown", onDown, true);
    target.addEventListener("pointermove", onMove, true);
    target.addEventListener("pointerup", onUp, true);
    target.addEventListener("pointercancel", onUp, true);
  }
  const slot = target as unknown as Record<string, unknown>;
  slot[INK_HOOK] = hook;
  return () => {
    target.removeEventListener("pointerdown", onDown, true);
    target.removeEventListener("pointermove", onMove, true);
    target.removeEventListener("pointerup", onUp, true);
    target.removeEventListener("pointercancel", onUp, true);
    if (slot[INK_HOOK] === hook) delete slot[INK_HOOK];
  };
}

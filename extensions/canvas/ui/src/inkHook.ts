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
//   ink », browserSettings.ts). That canvas stays mounted between strokes
//   (`canvasKey`): a press no longer allocates one before the first ink; a
//   change of the ink gives a new one.
// - Encre prédite (with « Low-latency ink »): the points the browser predicts
//   past the last sample (`getPredictedEvents`) are drawn at the tip of the
//   stroke, so the ink is where the pen is going. They are taken out before
//   the next samples go in, and at the lift before Excalidraw ends the
//   Element: never saved.
// - `drawn`: the canvas of the stroke tells each drawing of it (the Mesures de
//   latence take the first as the stroke's first ink).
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
  /** The key of the stroke's canvas, kept between strokes: a new key, a new canvas. */
  readonly canvasKey: string;
  /** The stroke under way was drawn in its canvas. */
  drawn?: () => void;
}

/** Past this many samples not taken (a drag of another tool), the oldest go. */
export const QUEUE_LIMIT = 4096;

/** The samples of the pointer pressed, from its press, until Excalidraw takes them. */
export class SampleQueue {
  private pointer: number | null = null;
  private down = false;
  private samples: Sample[] = [];
  private predictedSamples: Sample[] = [];

  /** A press: a new stroke, from an empty queue. */
  press(pointer: number): void {
    this.pointer = pointer;
    this.down = true;
    this.samples = [];
    this.predictedSamples = [];
  }

  /**
   * The samples of a move, and where the browser predicts the pen goes next
   * (they replace the previous prediction). Only those of the pointer
   * pressed, while it is: a pen hovering adds nothing.
   */
  move(pointer: number, samples: readonly Sample[], predicted: readonly Sample[] = []): void {
    if (!this.down || pointer !== this.pointer) return;
    this.samples.push(...samples);
    if (this.samples.length > QUEUE_LIMIT) this.samples.splice(0, this.samples.length - QUEUE_LIMIT);
    this.predictedSamples = [...predicted];
  }

  /** The last prediction for `pointer`, while it is pressed. */
  predicted(pointer: number): Sample[] {
    return this.down && pointer === this.pointer ? this.predictedSamples : [];
  }

  /**
   * The pointer is lifted. What it queued stays to take: Excalidraw handles
   * its last move at the lift, after this.
   */
  lift(pointer: number): void {
    if (pointer === this.pointer) {
      this.down = false;
      this.predictedSamples = [];
    }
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

/** `element` without its last `tail` points (and their pressures): the stroke without its prediction. */
export function withoutTail<E extends Freedraw>(element: E, tail: number): E {
  if (tail <= 0) return element;
  return {
    ...element,
    points: element.points.slice(0, Math.max(1, element.points.length - tail)),
    pressures: element.simulatePressure ? element.pressures : element.pressures.slice(0, Math.max(1, element.pressures.length - tail)),
  };
}

/**
 * What a move of the freehand tool gives the stroke `element`, whose last
 * `tail` points are the previous prediction: the prediction taken out, the
 * `samples` appended (or, without any, the move itself, as Excalidraw would),
 * then the `predicted` points at the tip, pressed as hard as the last sample.
 * `update` is `null` when nothing changed; `tail` is how many points of it
 * are predicted.
 */
export function strokeUpdate(
  element: Freedraw,
  tail: number,
  event: { clientX: number; clientY: number; pressure: number },
  at: { x: number; y: number },
  zoom: number,
  samples: readonly Sample[],
  predicted: readonly Sample[],
): { update: FreedrawUpdate | null; tail: number } {
  const base = withoutTail(element, tail);
  const real = samples.length > 0 ? samples : [{ x: event.clientX, y: event.clientY, pressure: event.pressure }];
  const appended = appendSamples(base, event, at, zoom, real);
  const current = appended ?? { points: [...base.points], pressures: base.pressures };
  const pressure = real.at(-1)!.pressure;
  const tip = appendSamples(
    { ...base, ...current },
    event,
    at,
    zoom,
    predicted.map((p) => ({ ...p, pressure })),
  );
  const next = tip ?? current;
  const added = next.points.length - current.points.length;
  const changed = appended !== null || tip !== null || tail > 0;
  return { update: changed ? next : null, tail: added };
}

/** Whether this browser groups the samples of a pointer (`getCoalescedEvents`). */
export function groupsSamples(target: Window): boolean {
  const pointerEvent = (target as Window & { PointerEvent?: typeof PointerEvent }).PointerEvent;
  return typeof pointerEvent === "function" && typeof pointerEvent.prototype.getCoalescedEvents === "function";
}

const sample = (s: PointerEvent): Sample => ({ x: s.clientX, y: s.clientY, pressure: s.pressure });

function samplesOf(e: PointerEvent): Sample[] {
  const coalesced = e.getCoalescedEvents();
  return (coalesced.length > 0 ? coalesced : [e]).map(sample);
}

/** Where the browser predicts the pen goes next (`getPredictedEvents`); none where it does not. */
function predictionOf(e: PointerEvent): Sample[] {
  return typeof e.getPredictedEvents === "function" ? e.getPredictedEvents().map(sample) : [];
}

/** The stroke under way, as the hook gave it: its Element (Excalidraw's own object) and how many of its last points are predicted. */
interface Tip {
  element: { points: Freedraw["points"]; pressures: Freedraw["pressures"]; simulatePressure: boolean };
  tail: number;
}

/**
 * Puts the hook on `target` until the returned function takes it off:
 * every sample of the pointer pressed is queued for the freehand move;
 * `desynchronized` answers whether the ink is low-latency, `predicted`
 * whether the predicted points are drawn; `drawn` hears each drawing of the
 * stroke.
 */
export function installInk(
  target: Window,
  ink: { desynchronized: () => boolean; predicted?: () => boolean; drawn?: () => void },
): () => void {
  const queue = new SampleQueue();
  const grouped = groupsSamples(target);
  let tip: Tip | null = null;
  const hook: InkHook = {
    get desynchronized() {
      return ink.desynchronized();
    },
    get canvasKey() {
      return ink.desynchronized() ? "low-latency" : "default";
    },
    drawn: ink.drawn,
  };
  /** The prediction taken out of the stroke, in place: Excalidraw ends the Element next, from its points. */
  const dropTip = () => {
    if (tip && tip.tail > 0) Object.assign(tip.element, withoutTail(tip.element as Freedraw, tip.tail));
    tip = null;
  };
  const onDown = (e: PointerEvent) => {
    tip = null;
    queue.press(e.pointerId);
  };
  const onMove = (e: PointerEvent) => queue.move(e.pointerId, samplesOf(e), ink.predicted?.() ? predictionOf(e) : []);
  const onUp = (e: PointerEvent) => {
    queue.lift(e.pointerId);
    dropTip();
  };
  if (grouped) {
    hook.coalesced = (event, at, zoom, element) => {
      const samples = queue.take(event.pointerId);
      const predicted = queue.predicted(event.pointerId);
      const tail = tip?.element === element ? tip.tail : 0;
      if (samples.length === 0 && predicted.length === 0 && tail === 0) return undefined;
      const next = strokeUpdate(element, tail, event, at, zoom, samples, predicted);
      tip = { element, tail: next.tail };
      return next.update;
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

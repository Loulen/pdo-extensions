// What the ink patches ask the board (CAN-17): every sample of the stroke's
// pointer queued and appended at the move Excalidraw handles, placed where
// Excalidraw would place it, with its pressure; Excalidraw's own way in a
// browser that does not group samples; whether the ink is desynchronized.
import { afterEach, describe, expect, it } from "vitest";
import { appendSamples, groupsSamples, INK_HOOK, installInk, QUEUE_LIMIT, SampleQueue, type InkHook, type Sample } from "./inkHook";

const sample = (x: number, y: number, pressure = 0.5): Sample => ({ x, y, pressure });

describe("the queue of samples", () => {
  it("keeps the samples of the pointer pressed, from its press, until they are taken", () => {
    const queue = new SampleQueue();
    queue.move(1, [sample(0, 0)]);
    queue.press(1);
    queue.move(1, [sample(1, 1), sample(2, 2)]);
    queue.move(2, [sample(9, 9)]);
    queue.move(1, [sample(3, 3)]);
    expect(queue.take(2)).toEqual([]);
    expect(queue.take(1)).toEqual([sample(1, 1), sample(2, 2), sample(3, 3)]);
    expect(queue.take(1)).toEqual([]);
  });

  it("keeps what was queued before the lift for the last move, and nothing after it", () => {
    const queue = new SampleQueue();
    queue.press(1);
    queue.move(1, [sample(1, 1)]);
    queue.lift(1);
    // A pen hovering after the lift.
    queue.move(1, [sample(5, 5)]);
    expect(queue.take(1)).toEqual([sample(1, 1)]);
  });

  it("starts each stroke empty", () => {
    const queue = new SampleQueue();
    queue.press(1);
    queue.move(1, [sample(1, 1)]);
    queue.lift(1);
    queue.press(1);
    queue.move(1, [sample(2, 2)]);
    expect(queue.take(1)).toEqual([sample(2, 2)]);
  });

  it("drops the oldest past its limit (a long drag of another tool)", () => {
    const queue = new SampleQueue();
    queue.press(1);
    for (let i = 0; i < QUEUE_LIMIT + 10; i++) queue.move(1, [sample(i, i)]);
    const taken = queue.take(1);
    expect(taken).toHaveLength(QUEUE_LIMIT);
    expect(taken[0]).toEqual(sample(10, 10));
  });
});

describe("the points the samples add", () => {
  const stroke = { x: 100, y: 200, points: [[0, 0]] as [number, number][], pressures: [0.3], simulatePressure: false };

  it("places each sample in the scene from the move handled, at the zoom, with its pressure", () => {
    // The move handled: at (50, 60) on the page, (110, 230) in the scene, zoom 2.
    const event = { clientX: 50, clientY: 60 };
    const update = appendSamples(stroke, event, { x: 110, y: 230 }, 2, [sample(46, 56, 0.4), sample(48, 58, 0.5), sample(50, 60, 0.6)]);
    expect(update).toEqual({
      points: [[0, 0], [8, 28], [9, 29], [10, 30]],
      pressures: [0.3, 0.4, 0.5, 0.6],
    });
    expect(stroke.points).toEqual([[0, 0]]);
  });

  it("skips a sample where the last point already is, as Excalidraw does", () => {
    const update = appendSamples(stroke, { clientX: 0, clientY: 0 }, { x: 100, y: 200 }, 1, [sample(0, 0), sample(1, 1), sample(1, 1)]);
    expect(update?.points).toEqual([[0, 0], [1, 1]]);
    expect(update?.pressures).toEqual([0.3, 0.5]);
  });

  it("is nothing when no sample is new", () => {
    expect(appendSamples(stroke, { clientX: 0, clientY: 0 }, { x: 100, y: 200 }, 1, [sample(0, 0)])).toBeNull();
  });

  it("leaves the pressures alone when Excalidraw simulates them (a mouse, a finger)", () => {
    const simulated = { ...stroke, pressures: [], simulatePressure: true };
    const update = appendSamples(simulated, { clientX: 0, clientY: 0 }, { x: 100, y: 200 }, 1, [sample(1, 1), sample(2, 2)]);
    expect(update).toEqual({ points: [[0, 0], [1, 1], [2, 2]], pressures: [] });
  });
});

/** A browser's `window`, with or without `getCoalescedEvents`. */
function browser(grouping: boolean) {
  class FakePointerEvent extends Event {
    pointerId: number;
    clientX: number;
    clientY: number;
    pressure: number;
    coalesced: FakePointerEvent[];
    constructor(type: string, init: { pointerId: number; clientX?: number; clientY?: number; pressure?: number; coalesced?: FakePointerEvent[] }) {
      super(type);
      this.pointerId = init.pointerId;
      this.clientX = init.clientX ?? 0;
      this.clientY = init.clientY ?? 0;
      this.pressure = init.pressure ?? 0.5;
      this.coalesced = init.coalesced ?? [];
    }
  }
  if (grouping) {
    Object.defineProperty(FakePointerEvent.prototype, "getCoalescedEvents", {
      value(this: FakePointerEvent) {
        return this.coalesced;
      },
    });
  }
  const target = new EventTarget() as EventTarget & { PointerEvent: typeof FakePointerEvent };
  target.PointerEvent = FakePointerEvent;
  const hook = () => (target as unknown as Record<string, InkHook | undefined>)[INK_HOOK];
  const pointer = (type: string, init: ConstructorParameters<typeof FakePointerEvent>[1]) => {
    const e = new FakePointerEvent(type, init);
    target.dispatchEvent(e);
    return e as unknown as PointerEvent;
  };
  return { window: target as unknown as Window, hook, pointer, FakePointerEvent };
}

const removers: (() => void)[] = [];
afterEach(() => removers.splice(0).forEach((remove) => remove()));

describe("the hook of the board", () => {
  it("appends at the move handled every sample of the moves since the last one, the dropped moves included", () => {
    const b = browser(true);
    removers.push(installInk(b.window, { desynchronized: () => false }));
    const P = b.FakePointerEvent;
    b.pointer("pointerdown", { pointerId: 7, clientX: 10, clientY: 10 });
    const handled = b.pointer("pointermove", {
      pointerId: 7,
      clientX: 12,
      clientY: 10,
      coalesced: [new P("pointermove", { pointerId: 7, clientX: 11, clientY: 10, pressure: 0.6 }), new P("pointermove", { pointerId: 7, clientX: 12, clientY: 10, pressure: 0.7 })],
    });
    // A second move in the same frame, which Excalidraw drops.
    b.pointer("pointermove", { pointerId: 7, clientX: 14, clientY: 10, coalesced: [new P("pointermove", { pointerId: 7, clientX: 14, clientY: 10, pressure: 0.8 })] });
    const element = { x: 10, y: 10, points: [[0, 0]] as [number, number][], pressures: [0.5], simulatePressure: false };
    const update = b.hook()!.coalesced!(handled, { x: 12, y: 10 }, 1, element);
    expect(update).toEqual({ points: [[0, 0], [1, 0], [2, 0], [4, 0]], pressures: [0.5, 0.6, 0.7, 0.8] });
    // Nothing queued since: Excalidraw's own way.
    expect(b.hook()!.coalesced!(handled, { x: 12, y: 10 }, 1, element)).toBeUndefined();
  });

  it("takes a move without coalesced samples as one sample", () => {
    const b = browser(true);
    removers.push(installInk(b.window, { desynchronized: () => false }));
    b.pointer("pointerdown", { pointerId: 1 });
    const move = b.pointer("pointermove", { pointerId: 1, clientX: 3, clientY: 4, pressure: 0.2 });
    const element = { x: 0, y: 0, points: [[0, 0]] as [number, number][], pressures: [0.5], simulatePressure: false };
    expect(b.hook()!.coalesced!(move, { x: 3, y: 4 }, 1, element)).toEqual({ points: [[0, 0], [3, 4]], pressures: [0.5, 0.2] });
  });

  it("leaves Excalidraw's own way in a browser without getCoalescedEvents", () => {
    const b = browser(false);
    expect(groupsSamples(b.window)).toBe(false);
    removers.push(installInk(b.window, { desynchronized: () => false }));
    expect(b.hook()).toBeDefined();
    expect(b.hook()!.coalesced).toBeUndefined();
  });

  it("answers whether the ink is desynchronized as the board says, at each stroke", () => {
    const b = browser(true);
    let on = false;
    removers.push(installInk(b.window, { desynchronized: () => on }));
    expect(b.hook()!.desynchronized).toBe(false);
    on = true;
    expect(b.hook()!.desynchronized).toBe(true);
  });

  it("is gone once removed, and hears no more", () => {
    const b = browser(true);
    const remove = installInk(b.window, { desynchronized: () => true });
    const hook = b.hook()!;
    remove();
    expect(b.hook()).toBeUndefined();
    b.pointer("pointerdown", { pointerId: 1 });
    const move = b.pointer("pointermove", { pointerId: 1, clientX: 3, clientY: 4 });
    expect(hook.coalesced!(move, { x: 3, y: 4 }, 1, { x: 0, y: 0, points: [[0, 0]], pressures: [], simulatePressure: true })).toBeUndefined();
  });
});

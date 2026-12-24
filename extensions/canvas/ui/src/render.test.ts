import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { REST_DELAY, SceneRenderer, imageOrigin, sceneToDraw, type IdleScheduler, type SceneImage } from "./render";

const image = (svg = "<svg/>"): SceneImage => ({ svg, x: -10, y: 20 });

describe("the image of a scene", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("is drawn a moment after the last save, for the last version only", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const produce = vi.fn().mockResolvedValue(image());
    const renderer = new SceneRenderer({ produce, send, delay: 1000 });
    renderer.sceneSaved(3);
    await vi.advanceTimersByTimeAsync(500);
    renderer.sceneSaved(4);
    await vi.advanceTimersByTimeAsync(999);
    expect(produce).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(produce).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith(4, image());
  });

  it("is not drawn again for a version already sent", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const renderer = new SceneRenderer({ produce: async () => image(), send, delay: 10 });
    renderer.sceneSaved(2);
    await vi.advanceTimersByTimeAsync(10);
    renderer.sceneSaved(2);
    renderer.sceneSaved(1);
    await vi.advanceTimersByTimeAsync(10);
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("draws once at a time, then the version saved meanwhile", async () => {
    let finish: () => void = () => {};
    const send = vi.fn().mockImplementation(
      (version: number) => (version === 1 ? new Promise<void>((resolve) => (finish = resolve)) : Promise.resolve()),
    );
    const renderer = new SceneRenderer({ produce: async () => image(), send, delay: 10 });
    renderer.sceneSaved(1);
    await vi.advanceTimersByTimeAsync(10);
    renderer.sceneSaved(2);
    await vi.advanceTimersByTimeAsync(10);
    expect(send.mock.calls.map((c) => c[0])).toEqual([1]);
    finish();
    await vi.advanceTimersByTimeAsync(0);
    expect(send.mock.calls.map((c) => c[0])).toEqual([1, 2]);
  });

  it("is drawn at once on flush, and a failure is told then retried at the next save", async () => {
    const onError = vi.fn();
    const send = vi.fn().mockRejectedValueOnce(new Error("offline")).mockResolvedValue(undefined);
    const renderer = new SceneRenderer({ produce: async () => image(), send, delay: 10_000, onError });
    renderer.sceneSaved(5);
    await renderer.flush();
    expect(onError).toHaveBeenCalledWith("offline");
    renderer.sceneSaved(5);
    await renderer.flush();
    expect(send).toHaveBeenCalledTimes(2);
  });

  it("is drawn again at the latest version known when a node's name changes", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const produce = vi.fn().mockResolvedValue(image());
    const renderer = new SceneRenderer({ produce, send, delay: 10 });
    // Nothing known of the scene yet: nothing to draw again.
    renderer.redraw();
    await vi.advanceTimersByTimeAsync(10);
    expect(send).not.toHaveBeenCalled();
    renderer.sceneSaved(3);
    await vi.advanceTimersByTimeAsync(10);
    renderer.redraw();
    await vi.advanceTimersByTimeAsync(10);
    expect(send.mock.calls.map((c) => c[0])).toEqual([3, 3]);
    expect(produce).toHaveBeenCalledTimes(2);
    // A version known from elsewhere (loaded, saved by another browser).
    renderer.known(7);
    renderer.redraw();
    await vi.advanceTimersByTimeAsync(10);
    expect(send.mock.calls.map((c) => c[0])).toEqual([3, 3, 7]);
  });

  it("sends nothing when there is nothing to draw, and nothing once disposed", async () => {
    const send = vi.fn();
    const renderer = new SceneRenderer({ produce: async () => null, send, delay: 10 });
    renderer.sceneSaved(1);
    await vi.advanceTimersByTimeAsync(10);
    expect(send).not.toHaveBeenCalled();
    const other = new SceneRenderer({ produce: async () => image(), send, delay: 10 });
    other.sceneSaved(1);
    other.dispose();
    await vi.advanceTimersByTimeAsync(10);
    expect(send).not.toHaveBeenCalled();
  });
});

describe("the image of a scene, at rest", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  /** An idle time the test gives by hand. */
  function idleByHand() {
    const waiting: (() => void)[] = [];
    const idle: IdleScheduler = (task) => {
      waiting.push(task);
      return () => waiting.splice(waiting.indexOf(task) >>> 0, 1);
    };
    return { idle, waiting, give: () => waiting.splice(0).forEach((task) => task()) };
  }

  it("waits about 5 s of rest by default, then the browser's idle time", async () => {
    expect(REST_DELAY).toBeGreaterThanOrEqual(3000);
    expect(REST_DELAY).toBeLessThanOrEqual(5000);
    const send = vi.fn().mockResolvedValue(undefined);
    const { idle, waiting, give } = idleByHand();
    const renderer = new SceneRenderer({ produce: async () => image(), send, idle });
    renderer.sceneSaved(2);
    await vi.advanceTimersByTimeAsync(REST_DELAY - 1);
    expect(waiting).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(send).not.toHaveBeenCalled();
    give();
    await vi.advanceTimersByTimeAsync(0);
    expect(send).toHaveBeenCalledWith(2, image());
  });

  it("is never drawn during a stroke, and the rest counts from its end", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const produce = vi.fn().mockResolvedValue(image());
    const renderer = new SceneRenderer({ produce, send, delay: 1000, idle: (task) => (task(), () => {}) });
    renderer.sceneSaved(3);
    await vi.advanceTimersByTimeAsync(900);
    renderer.strokeStarted();
    // Saved during the stroke (its guard): still no image.
    renderer.sceneSaved(4);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(produce).not.toHaveBeenCalled();
    renderer.strokeEnded();
    await vi.advanceTimersByTimeAsync(999);
    expect(produce).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(send.mock.calls.map((c) => c[0])).toEqual([4]);
  });

  it("is not drawn when a stroke starts while it waits for idle time", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const { idle, waiting, give } = idleByHand();
    const renderer = new SceneRenderer({ produce: async () => image(), send, delay: 10, idle });
    renderer.sceneSaved(1);
    await vi.advanceTimersByTimeAsync(10);
    expect(waiting).toHaveLength(1);
    renderer.strokeStarted();
    expect(waiting).toHaveLength(0);
    renderer.strokeEnded();
    await vi.advanceTimersByTimeAsync(10);
    give();
    await vi.advanceTimersByTimeAsync(0);
    expect(send.mock.calls.map((c) => c[0])).toEqual([1]);
  });

  it("waits again for rest at each save", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const renderer = new SceneRenderer({ produce: async () => image(), send, delay: 1000, idle: (task) => (task(), () => {}) });
    for (let version = 1; version <= 5; version++) {
      renderer.sceneSaved(version);
      await vi.advanceTimersByTimeAsync(900);
    }
    expect(send).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(100);
    expect(send.mock.calls.map((c) => c[0])).toEqual([5]);
  });

  it("is drawn at once when the Canvas is left, even during a stroke", async () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const renderer = new SceneRenderer({ produce: async () => image(), send, delay: 10_000 });
    renderer.sceneSaved(6);
    renderer.strokeStarted();
    await renderer.flush();
    expect(send).toHaveBeenCalledWith(6, image());
    // A stroke that ends with nothing new to draw draws nothing.
    renderer.strokeEnded();
    await vi.advanceTimersByTimeAsync(20_000);
    expect(send).toHaveBeenCalledTimes(1);
  });
});

describe("where an image lies in the canvas", () => {
  it("is the top left corner of the elements, less the padding", () => {
    expect(imageOrigin([-40, 12, 300, 90], 10)).toEqual({ x: -50, y: 2 });
  });

  it("is unknown for bounds that are not numbers", () => {
    expect(imageOrigin([Infinity, Infinity, -Infinity, -Infinity], 10)).toBeNull();
  });
});

describe("the scene an image is drawn of", () => {
  const scene = (ids: string[]) => ({
    elements: ids.map((id) => ({ id, isDeleted: id.startsWith("gone") })),
    files: {},
    background: "#fff",
  });

  it("is the last one Excalidraw gave, even once it unmounted and emptied its own", () => {
    expect(sceneToDraw(scene(["r1", "gone1"]), null)?.elements.map((e) => e.id)).toEqual(["r1"]);
    expect(sceneToDraw(scene(["r1"]), () => scene([]))?.elements).toHaveLength(1);
  });

  it("is Excalidraw's own while it is mounted and gave nothing yet, else nothing", () => {
    expect(sceneToDraw(null, () => scene(["t1"]))?.elements.map((e) => e.id)).toEqual(["t1"]);
    expect(sceneToDraw(null, null)).toBeNull();
  });
});

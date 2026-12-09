// What feeds the Mesures de latence: a stroke of the freehand tool on the
// board's canvas is measured at its lift, the coalesced samples counted;
// its first ink is its first drawing; other gestures measure nothing; a stroke closed goes to the page's history
// and out as an event for the bench.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LATENCY_EVENT, record, startLatencyProbe, type ProbeHost } from "./latencyProbe";
import { latencyHistory, type StrokeMeasure } from "./latency";

const CONTEXT = { ui: "desktop", ink: "default", width: 1280, height: 800, ratio: 1 } as const;

/** A pointer event with its timestamp and, for a move, its coalesced samples. */
function pointer(type: string, init: { id?: number; at: number; coalesced?: number[]; kind?: string }): PointerEvent {
  const event = new MouseEvent(type, { bubbles: true, cancelable: true }) as PointerEvent;
  Object.defineProperties(event, {
    pointerId: { value: init.id ?? 1 },
    pointerType: { value: init.kind ?? "pen" },
    timeStamp: { value: init.at },
  });
  if (init.coalesced) {
    const samples = init.coalesced.map((at) => ({ timeStamp: at }) as PointerEvent);
    Object.defineProperty(event, "getCoalescedEvents", { value: () => samples });
  }
  return event;
}

let frames: FrameRequestCallback[] = [];
/** Runs the frames asked so far. */
function frame() {
  const now = frames;
  frames = [];
  for (const run of now) run(performance.now());
}

let root: HTMLElement;
let canvas: HTMLCanvasElement;

beforeEach(() => {
  frames = [];
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((run) => {
    frames.push(run);
    return frames.length;
  });
  vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
  root = document.createElement("div");
  canvas = document.createElement("canvas");
  root.append(canvas);
  document.body.append(root);
});

afterEach(() => {
  vi.restoreAllMocks();
  root.remove();
  latencyHistory.clear();
});

function host(overrides: Partial<ProbeHost> = {}): ProbeHost {
  return {
    freehand: () => true,
    strokeElement: () => "stroke",
    pointsOf: () => 5,
    context: () => CONTEXT,
    ...overrides,
  };
}

/** A stroke: press, two moves of three coalesced samples each, lift. */
function draw(target: Element = canvas) {
  target.dispatchEvent(pointer("pointerdown", { at: 0 }));
  frame();
  window.dispatchEvent(pointer("pointermove", { at: 12, coalesced: [4, 8, 12] }));
  frame();
  window.dispatchEvent(pointer("pointermove", { at: 24, coalesced: [16, 20, 24] }));
  frame();
  window.dispatchEvent(pointer("pointerup", { at: 28 }));
  frame();
}

describe("the probe of the strokes", () => {
  it("takes the first drawing of the stroke under way as its first ink, and none outside a stroke", () => {
    const measured: StrokeMeasure[] = [];
    const probe = startLatencyProbe(root, host(), (m) => measured.push(m));
    const now = vi.spyOn(performance, "now");
    now.mockReturnValue(5);
    probe.drawn();
    canvas.dispatchEvent(pointer("pointerdown", { at: 0 }));
    now.mockReturnValue(21);
    probe.drawn();
    now.mockReturnValue(40);
    probe.drawn();
    window.dispatchEvent(pointer("pointerup", { at: 28 }));
    frame();
    probe.stop();
    expect(measured.map((m) => m.firstInk)).toEqual([21]);
  });

  it("measures a freehand stroke at its lift, every coalesced sample counted", () => {
    const measured: StrokeMeasure[] = [];
    const probe = startLatencyProbe(root, host(), (m) => measured.push(m));
    draw();
    expect(measured).toHaveLength(1);
    expect(measured[0]).toMatchObject({ pointer: "pen", received: 8, kept: 5, longTasks: 0, context: CONTEXT });
    expect(measured[0].median).not.toBeNull();
    probe.stop();
  });

  it("computes nothing before the lift", () => {
    const close = vi.fn();
    const probe = startLatencyProbe(root, host({ pointsOf: close }), () => {});
    canvas.dispatchEvent(pointer("pointerdown", { at: 0 }));
    window.dispatchEvent(pointer("pointermove", { at: 12, coalesced: [4, 8, 12] }));
    frame();
    expect(close).not.toHaveBeenCalled();
    probe.stop();
  });

  it("measures nothing for another gesture: another tool, a press outside the canvas, a stroke cancelled", () => {
    const measured: StrokeMeasure[] = [];
    let probe = startLatencyProbe(root, host({ freehand: () => false }), (m) => measured.push(m));
    draw();
    probe.stop();
    probe = startLatencyProbe(root, host(), (m) => measured.push(m));
    const button = document.createElement("button");
    root.append(button);
    draw(button);
    probe.stop();
    // A second finger: Excalidraw drops the stroke.
    probe = startLatencyProbe(root, host({ pointsOf: () => null }), (m) => measured.push(m));
    draw();
    probe.stop();
    expect(measured).toEqual([]);
  });

  it("measures nothing once stopped («  Latency measures » off)", () => {
    const measured: StrokeMeasure[] = [];
    const probe = startLatencyProbe(root, host(), (m) => measured.push(m));
    probe.stop();
    draw();
    expect(measured).toEqual([]);
  });

  it("hears what the board does during a stroke only", () => {
    const measured: StrokeMeasure[] = [];
    const probe = startLatencyProbe(root, host(), (m) => measured.push(m));
    probe.work("save", performance.now());
    draw();
    expect(measured[0].causes).toEqual([]);
    probe.stop();
  });

  it("adds a stroke to the page's history and sends it to whoever listens (the bench)", () => {
    const heard: unknown[] = [];
    const listen = (e: Event) => heard.push((e as CustomEvent).detail);
    window.addEventListener(LATENCY_EVENT, listen);
    record({ pointer: "pen", rate: 240, received: 4, kept: 4, firstInk: 12, median: 3, p95: 5, longTasks: 0, causes: [], duration: 10, context: CONTEXT });
    window.removeEventListener(LATENCY_EVENT, listen);
    expect(latencyHistory.list()).toHaveLength(1);
    expect(heard).toEqual([expect.objectContaining({ n: 1, received: 4 })]);
  });
});

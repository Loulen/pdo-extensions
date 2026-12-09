// What feeds the Mesures de latence (latency.ts) from the browser, while
// « Latency measures » is on: a press on the board's canvas with the
// freehand tool starts a Trait en cours; each move gives its samples (the
// coalesced ones included, by their timestamps); each frame its time; each
// drawing of the stroke in its canvas (`drawn`, from the ink hook), the first
// of which is its first ink; the
// lift, a last frame later, closes the stroke with the points the Element
// kept. Long tasks come from a PerformanceObserver, where the browser has
// one. Other gestures (a shape, a selection, a pan) measure nothing.
//
// Each stroke closed is added to the page's history and sent as a
// `pdo-canvas-latency` event on `window`: the latency bench listens to it,
// so it reads the same numbers as the panel.
import { LATENCY_EVENT, LatencyMeasures, latencyHistory, type PointerKind, type StrokeContext, type StrokeMeasure } from "./latency";

export { LATENCY_EVENT };

/** What the probe asks the board. */
export interface ProbeHost {
  /** Whether a press now starts a stroke: the freehand tool is the active one. */
  freehand(): boolean;
  /** The Element being drawn, at the lift (before Excalidraw ends it); `null` when none. */
  strokeElement(): string | null;
  /** How many points an Element has, once ended; `null` when it is gone (a stroke cancelled). */
  pointsOf(id: string): number | null;
  /** Where the stroke was drawn. */
  context(): StrokeContext;
}

export interface LatencyProbe {
  /** The board did `label` since `start` (`performance.now()`): kept when a stroke is under way. */
  work(label: string, start: number): void;
  /** The stroke under way was drawn in its canvas, now. */
  drawn(): void;
  stop(): void;
}

function pointerKind(type: string): PointerKind {
  return type === "pen" || type === "touch" ? type : "mouse";
}

/** Measures every stroke drawn on `root` until `stop`; each closed goes to `onMeasure`. */
export function startLatencyProbe(
  root: HTMLElement,
  host: ProbeHost,
  onMeasure: (measure: StrokeMeasure) => void = record,
): LatencyProbe {
  let stroke: { measures: LatencyMeasures; pointer: number; frame: number | null } | null = null;
  let closing: number | null = null;
  /** The stroke the long tasks go to: from the press until it is closed (they are reported late). */
  let listening: LatencyMeasures | null = null;

  const observer = longTaskObserver((start, duration) => listening?.longTask(start, duration));

  const tick = () => {
    if (!stroke) return;
    stroke.measures.frame(performance.now());
    stroke.frame = requestAnimationFrame(tick);
  };

  const end = () => {
    window.removeEventListener("pointermove", onMove, true);
    window.removeEventListener("pointerup", onUp, true);
    window.removeEventListener("pointercancel", onCancel, true);
    if (stroke?.frame != null) cancelAnimationFrame(stroke.frame);
    stroke = null;
  };

  const onMove = (e: PointerEvent) => {
    if (!stroke || e.pointerId !== stroke.pointer) return;
    const coalesced = typeof e.getCoalescedEvents === "function" ? e.getCoalescedEvents() : [];
    if (coalesced.length === 0) stroke.measures.sample(e.timeStamp);
    else for (const sample of coalesced) stroke.measures.sample(sample.timeStamp);
  };

  const onUp = (e: PointerEvent) => {
    if (!stroke || e.pointerId !== stroke.pointer) return;
    const { measures } = stroke;
    measures.sample(e.timeStamp);
    const element = host.strokeElement();
    end();
    if (!element) {
      listening = null;
      return;
    }
    // The frame after the lift: Excalidraw has ended the Element.
    closing = requestAnimationFrame(() => {
      closing = null;
      measures.frame(performance.now());
      for (const entry of observer?.takeRecords() ?? []) measures.longTask(entry.startTime, entry.duration);
      listening = null;
      const kept = host.pointsOf(element);
      if (kept === null) return;
      onMeasure(measures.close(kept, host.context()));
    });
  };

  const onCancel = (e: PointerEvent) => {
    if (!stroke || e.pointerId !== stroke.pointer) return;
    end();
    listening = null;
  };

  const onDown = (e: PointerEvent) => {
    // A second finger while a stroke is under way: Excalidraw cancels it or
    // zooms; this stroke is not measured.
    if (stroke) {
      end();
      listening = null;
      return;
    }
    if (!(e.target instanceof HTMLCanvasElement) || !host.freehand()) return;
    const measures = new LatencyMeasures(pointerKind(e.pointerType), e.timeStamp);
    measures.sample(e.timeStamp);
    stroke = { measures, pointer: e.pointerId, frame: null };
    listening = measures;
    window.addEventListener("pointermove", onMove, true);
    window.addEventListener("pointerup", onUp, true);
    window.addEventListener("pointercancel", onCancel, true);
    stroke.frame = requestAnimationFrame(tick);
  };

  root.addEventListener("pointerdown", onDown, true);
  return {
    work: (label, start) => stroke?.measures.work(label, start, performance.now()),
    drawn: () => stroke?.measures.drawn(performance.now()),
    stop: () => {
      root.removeEventListener("pointerdown", onDown, true);
      end();
      if (closing !== null) cancelAnimationFrame(closing);
      listening = null;
      observer?.disconnect();
    },
  };
}

/** A stroke measured: into the page's history, and out to whoever listens (the bench). */
export function record(measure: StrokeMeasure): void {
  const numbered = latencyHistory.add(measure);
  window.dispatchEvent(new CustomEvent(LATENCY_EVENT, { detail: numbered }));
}

/** The browser's long tasks, where it reports them (Chromium); `null` elsewhere. */
function longTaskObserver(onTask: (start: number, duration: number) => void): PerformanceObserver | null {
  if (typeof PerformanceObserver === "undefined" || !PerformanceObserver.supportedEntryTypes?.includes("longtask")) {
    return null;
  }
  const observer = new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) onTask(entry.startTime, entry.duration);
  });
  observer.observe({ type: "longtask" });
  return observer;
}

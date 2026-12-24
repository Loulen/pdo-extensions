// The Mesures de latence of a Trait en cours (CAN-15, glossary of
// extensions/canvas/CONTEXT.md): taken at its lift, the samples the pointer
// gave (coalesced ones included) and the points the Element kept, the delay
// from the press to the first ink (the stroke's first drawing, « 1st ink »),
// the delay from each sample to the next frame (median, p95), the long tasks that ran
// during the stroke, and what the board was doing then when it knows. One seam
// for the panel « Latency measures » and the latency bench: both read the
// numbers this module computes.
//
// While the pointer is down nothing is computed: a stroke only records
// timestamps (`sample`, `frame`, `work`, `longTask`); `close`, at the lift,
// computes. No DOM here: latencyProbe.ts feeds it the browser's events.

export type PointerKind = "pen" | "touch" | "mouse";
/** The interface of Excalidraw: its mobile one (Interface tablette) or its desktop one. */
export type InterfaceKind = "tablet" | "desktop";
/** The ink: drawn in a canvas desynchronized from the compositor (Encre basse latence), or not. */
export type InkKind = "low-latency" | "default";

/** The event a stroke closed sends on `window`, its measures in `detail` (latencyProbe.ts): the bench listens to it. */
export const LATENCY_EVENT = "pdo-canvas-latency";

/** Under this share of samples kept, a stroke lost some: the panel says it in orange. */
export const KEPT_ALERT = 0.95;
/** How many strokes the history keeps. */
export const HISTORY_SIZE = 10;

/** Where and how a stroke was drawn. */
export interface StrokeContext {
  ui: InterfaceKind;
  ink: InkKind;
  /** The window, in CSS pixels. */
  width: number;
  height: number;
  /** `devicePixelRatio`. */
  ratio: number;
}

/** The Mesures de latence of one stroke. */
export interface StrokeMeasure {
  pointer: PointerKind;
  /** The samples per second the pointer gave during the stroke; `null` under two samples. */
  rate: number | null;
  /** Samples received: the press, every coalesced sample of each move, the lift. */
  received: number;
  /** Points the Element kept. */
  kept: number;
  /** Delay from the press to the first drawing of the stroke, in ms; `null` when it was never drawn. */
  firstInk: number | null;
  /** Delay from a sample to the next frame, in ms; `null` when none reached a frame. */
  median: number | null;
  p95: number | null;
  /** Long tasks (over 50 ms) during the stroke. */
  longTasks: number;
  /** What the board was doing during them, when it knows (`save`, `reconcile`…). */
  causes: string[];
  /** From the press to the lift, in ms. */
  duration: number;
  context: StrokeContext;
}

/** A stroke of the history, numbered from the first one measured on this page. */
export interface NumberedMeasure extends StrokeMeasure {
  n: number;
}

/** The value at `share` (0 to 1) of sorted values, nearest rank. */
export function percentile(sorted: readonly number[], share: number): number | null {
  if (sorted.length === 0) return null;
  const rank = Math.max(1, Math.ceil(share * sorted.length));
  return sorted[Math.min(rank, sorted.length) - 1];
}

/** The timestamps of one stroke, from the press to the lift; `close` computes its measures. */
export class LatencyMeasures {
  private readonly samples: number[] = [];
  private readonly frames: number[] = [];
  /** How many samples had been received at each frame. */
  private readonly handled: number[] = [];
  private readonly works: { label: string; start: number; end: number }[] = [];
  private readonly tasks: { start: number; duration: number }[] = [];
  private firstDrawn: number | null = null;
  readonly pointer: PointerKind;
  readonly start: number;

  constructor(pointer: PointerKind, start: number) {
    this.pointer = pointer;
    this.start = start;
  }

  /** A sample of the pointer, by its timestamp (`event.timeStamp`). */
  sample(at: number): void {
    this.samples.push(at);
  }

  /** A frame starts (`requestAnimationFrame`): the samples received so far reach it. */
  frame(at: number): void {
    this.frames.push(at);
    this.handled.push(this.samples.length);
  }

  /** The stroke was drawn in its canvas (`performance.now()`): the first time is its first ink. */
  drawn(at: number): void {
    if (this.firstDrawn === null) this.firstDrawn = at;
  }

  /** The board did `label` from `start` to `end` (its save, its reconciliation, its image). */
  work(label: string, start: number, end: number): void {
    this.works.push({ label, start, end });
  }

  /** A long task the browser reported (`PerformanceObserver`, type `longtask`). */
  longTask(start: number, duration: number): void {
    this.tasks.push({ start, duration });
  }

  /** The measures, at the lift: `kept` points in the Element, drawn in `context`. */
  close(kept: number, context: StrokeContext): StrokeMeasure {
    const delays: number[] = [];
    let from = 0;
    this.frames.forEach((at, k) => {
      const to = this.handled[k];
      for (let i = from; i < to; i++) delays.push(Math.max(0, at - this.samples[i]));
      from = to;
    });
    delays.sort((a, b) => a - b);
    const first = this.samples.length > 0 ? Math.min(...this.samples) : this.start;
    const last = this.samples.length > 0 ? Math.max(...this.samples) : this.start;
    const end = Math.max(last, this.frames.at(-1) ?? last);
    const span = last - first;
    const rate = this.samples.length >= 2 && span > 0 ? Math.round(((this.samples.length - 1) * 1000) / span) : null;
    const during = this.tasks.filter((t) => t.start < end && t.start + t.duration > this.start);
    const causes: string[] = [];
    for (const task of during) {
      for (const w of this.works) {
        const overlaps = w.start < task.start + task.duration && w.end > task.start;
        if (overlaps && !causes.includes(w.label)) causes.push(w.label);
      }
    }
    return {
      pointer: this.pointer,
      rate,
      received: this.samples.length,
      kept,
      firstInk: this.firstDrawn === null ? null : Math.max(0, this.firstDrawn - this.start),
      median: percentile(delays, 0.5),
      p95: percentile(delays, 0.95),
      longTasks: during.length,
      causes,
      duration: Math.max(0, last - this.start),
      context,
    };
  }
}

/** Whether a stroke lost samples beyond what the panel accepts. */
export function lostSamples(m: StrokeMeasure): boolean {
  return m.received > 0 && m.kept / m.received < KEPT_ALERT;
}

/** `received/kept`, with the share kept when samples were lost: `388/131 (34 %)`. */
export function formatPoints(m: StrokeMeasure): string {
  const points = `${m.received}/${m.kept}`;
  return lostSamples(m) ? `${points} (${Math.round((m.kept / m.received) * 100)} %)` : points;
}

const ms = (value: number | null) => (value === null ? "–" : String(Math.round(value)));

/** The delay to the frame, median then p95: `9 / 18 ms`. */
export function formatDelay(m: StrokeMeasure): string {
  return m.median === null ? "–" : `${ms(m.median)} / ${ms(m.p95)} ms`;
}

/** The delay from the press to the first ink: `24 ms`. */
export function formatFirstInk(m: StrokeMeasure): string {
  return m.firstInk === null ? "–" : `${ms(m.firstInk)} ms`;
}

/** The long tasks, and what the board was doing then when known: `2 (save)`. */
export function formatLongTasks(m: StrokeMeasure): string {
  return m.causes.length > 0 ? `${m.longTasks} (${m.causes.join(", ")})` : String(m.longTasks);
}

/** The pointer's rate: `240 Hz`. */
export function formatRate(m: StrokeMeasure): string {
  return m.rate === null ? "– Hz" : `${m.rate} Hz`;
}

/** The ratio of pixels: `@2x`, `@1.5x`. */
export function formatRatio(ratio: number): string {
  return `@${Math.round(ratio * 100) / 100}x`;
}

export function formatWindow(context: StrokeContext): string {
  return `${context.width}×${context.height}`;
}

/** The history as a Markdown table, the newest stroke first, the user agent above: what « Copy » gives. */
export function measuresMarkdown(strokes: readonly NumberedMeasure[], userAgent: string): string {
  const rows = strokes.map((m) =>
    [
      String(m.n),
      formatPoints(m),
      formatFirstInk(m),
      formatDelay(m),
      formatLongTasks(m),
      `${m.pointer} ${formatRate(m)}`,
      m.context.ui,
      m.context.ink,
      formatWindow(m.context),
      formatRatio(m.context.ratio),
    ].join(" | "),
  );
  return [
    `Canvas latency measures, last ${strokes.length} of ${HISTORY_SIZE} strokes`,
    `User agent: ${userAgent}`,
    "",
    "| # | pts got/kept | 1st ink | in→frame med/p95 | long tasks | pointer | UI | ink | window | ratio |",
    "| --: | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ...rows.map((row) => `| ${row} |`),
    "",
  ].join("\n");
}

/**
 * The last strokes measured on this page, newest first, and whether the
 * panel shows them: in memory, so kept across the live switches (interface,
 * ink) and the Canvases opened, lost at a reload (« Copy » keeps them).
 */
export class LatencyHistory {
  private strokes: readonly NumberedMeasure[] = [];
  private count = 0;
  private opened = false;
  private readonly listeners = new Set<() => void>();

  add(measure: StrokeMeasure): NumberedMeasure {
    this.count += 1;
    const numbered = { ...measure, n: this.count };
    this.strokes = [numbered, ...this.strokes].slice(0, HISTORY_SIZE);
    this.notify();
    return numbered;
  }

  list(): readonly NumberedMeasure[] {
    return this.strokes;
  }

  get open(): boolean {
    return this.opened;
  }

  setOpen(open: boolean): void {
    if (open === this.opened) return;
    this.opened = open;
    this.notify();
  }

  clear(): void {
    this.strokes = [];
    this.count = 0;
    this.opened = false;
    this.notify();
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private notify(): void {
    for (const listener of [...this.listeners]) listener();
  }
}

/** The history of this page. */
export const latencyHistory = new LatencyHistory();

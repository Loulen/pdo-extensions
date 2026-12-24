// The Mesures de latence of a Trait en cours (CAN-15): computed at the lift
// from the timestamps recorded during the stroke; the history of the page and
// the text « Copy » gives.
import { describe, expect, it } from "vitest";
import {
  HISTORY_SIZE,
  LatencyHistory,
  LatencyMeasures,
  formatDelay,
  formatFirstInk,
  formatLongTasks,
  formatPoints,
  lostSamples,
  measuresMarkdown,
  percentile,
  type StrokeContext,
  type StrokeMeasure,
} from "./latency";

const DESKTOP: StrokeContext = { ui: "desktop", ink: "default", width: 1280, height: 800, ratio: 2 };

/** A stroke of `frames` frames 1000/60 ms apart, `perFrame` samples before each, each `lag` ms before its frame. */
function stroke({ frames, perFrame, lag, rate = 240 }: { frames: number; perFrame: number; lag: number; rate?: number }) {
  const measures = new LatencyMeasures("pen", 0);
  const step = 1000 / rate;
  let at = 0;
  for (let f = 1; f <= frames; f++) {
    const frameAt = f * (1000 / 60);
    for (let s = 0; s < perFrame; s++) {
      measures.sample(at);
      at += step;
    }
    measures.frame(Math.max(frameAt, at - step + lag));
  }
  return measures;
}

describe("the measures of a stroke", () => {
  it("takes the first drawing of the stroke as its first ink, from the press; none when it was never drawn", () => {
    const measures = new LatencyMeasures("pen", 100);
    measures.sample(100);
    measures.drawn(131);
    measures.drawn(150);
    measures.frame(140);
    const m = measures.close(1, DESKTOP);
    expect(m.firstInk).toBe(31);
    expect(formatFirstInk(m)).toBe("31 ms");
    const never = new LatencyMeasures("pen", 100);
    never.sample(100);
    expect(never.close(1, DESKTOP).firstInk).toBeNull();
    expect(formatFirstInk(never.close(1, DESKTOP))).toBe("–");
  });

  it("with no coalesced sample: one sample per event, all kept, no long task", () => {
    const measures = new LatencyMeasures("mouse", 100);
    // Press, three moves, lift: one sample each, each 4 ms before its frame.
    for (const at of [100, 116, 132, 148, 164]) {
      measures.sample(at);
      measures.frame(at + 4);
    }
    const m = measures.close(5, DESKTOP);
    expect(m).toMatchObject({ pointer: "mouse", received: 5, kept: 5, median: 4, p95: 4, longTasks: 0, causes: [], duration: 64 });
    expect(m.rate).toBe(63);
    expect(lostSamples(m)).toBe(false);
    expect(formatPoints(m)).toBe("5/5");
    expect(formatDelay(m)).toBe("4 / 4 ms");
  });

  it("counts the coalesced samples, and says the loss when the Element kept one per event", () => {
    // 240 Hz at 60 frames a second: four samples per frame, one point kept per event.
    const measures = stroke({ frames: 30, perFrame: 4, lag: 2 });
    const m = measures.close(32, DESKTOP);
    expect(m.received).toBe(120);
    expect(m.kept).toBe(32);
    expect(m.rate).toBe(240);
    expect(lostSamples(m)).toBe(true);
    expect(formatPoints(m)).toBe("120/32 (27 %)");
  });

  it("does not flag a stroke that kept 95 % of its samples or more", () => {
    const measures = stroke({ frames: 25, perFrame: 4, lag: 2 });
    expect(lostSamples(measures.close(95, DESKTOP))).toBe(false);
    expect(lostSamples(measures.close(94, DESKTOP))).toBe(true);
  });

  it("delays each sample to the first frame after it was received: median and p95", () => {
    const measures = new LatencyMeasures("pen", 0);
    // 20 samples, 19 reach their frame 5 ms later, one 40 ms later (a busy frame).
    for (let i = 0; i < 20; i++) {
      measures.sample(i * 20);
      measures.frame(i * 20 + (i === 7 ? 40 : 5));
    }
    const m = measures.close(20, DESKTOP);
    expect(m.median).toBe(5);
    expect(m.p95).toBe(5);
    const busy = new LatencyMeasures("pen", 0);
    for (let i = 0; i < 20; i++) {
      busy.sample(i * 20);
      busy.frame(i * 20 + (i % 10 === 0 ? 40 : 5));
    }
    expect(busy.close(20, DESKTOP).p95).toBe(40);
  });

  it("gives every sample received between two frames the later frame", () => {
    const measures = new LatencyMeasures("pen", 0);
    measures.sample(0);
    measures.sample(4);
    measures.sample(8);
    measures.frame(16);
    const m = measures.close(3, DESKTOP);
    // Delays 16, 12, 8.
    expect(m.median).toBe(12);
    expect(m.p95).toBe(16);
  });

  it("counts the long tasks that ran during the stroke, with what the board was doing", () => {
    const measures = new LatencyMeasures("pen", 1000);
    for (let at = 1000; at <= 2000; at += 100) {
      measures.sample(at);
      measures.frame(at + 8);
    }
    measures.work("save", 1290, 1320);
    measures.work("onChange", 1500, 1510);
    measures.work("reconcile", 1700, 1780);
    measures.longTask(1280, 90); // the save
    measures.longTask(1690, 120); // the reconciliation
    measures.longTask(400, 200); // before the press
    measures.longTask(2600, 80); // after the lift
    const m = measures.close(11, DESKTOP);
    expect(m.longTasks).toBe(2);
    expect(m.causes).toEqual(["save", "reconcile"]);
    expect(formatLongTasks(m)).toBe("2 (save, reconcile)");
  });

  it("names no cause for a long task the board did not run", () => {
    const measures = new LatencyMeasures("touch", 0);
    measures.sample(0);
    measures.frame(10);
    measures.sample(200);
    measures.frame(210);
    measures.work("save", 300, 310);
    measures.longTask(50, 70);
    const m = measures.close(2, DESKTOP);
    expect(m.longTasks).toBe(1);
    expect(formatLongTasks(m)).toBe("1");
  });

  it("has no delay when no sample reached a frame, and no rate under two samples", () => {
    const measures = new LatencyMeasures("pen", 0);
    measures.sample(0);
    const m = measures.close(1, DESKTOP);
    expect(m.median).toBeNull();
    expect(m.rate).toBeNull();
    expect(formatDelay(m)).toBe("–");
  });

  it("takes the nearest rank for a percentile", () => {
    expect(percentile([], 0.5)).toBeNull();
    expect(percentile([1, 2, 3, 4], 0.5)).toBe(2);
    expect(percentile([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20], 0.95)).toBe(19);
  });
});

function measure(overrides: Partial<StrokeMeasure> = {}): StrokeMeasure {
  return {
    pointer: "pen",
    rate: 240,
    received: 412,
    kept: 412,
    firstInk: 24,
    median: 9,
    p95: 18,
    longTasks: 0,
    causes: [],
    duration: 1700,
    context: DESKTOP,
    ...overrides,
  };
}

describe("the history of the page", () => {
  it("keeps the last 10 strokes, newest first, numbered from the first", () => {
    const history = new LatencyHistory();
    for (let i = 0; i < 12; i++) history.add(measure({ kept: i }));
    const strokes = history.list();
    expect(strokes).toHaveLength(HISTORY_SIZE);
    expect(strokes[0]).toMatchObject({ n: 12, kept: 11 });
    expect(strokes.at(-1)).toMatchObject({ n: 3, kept: 2 });
  });

  it("tells its listeners of a stroke and of the panel unfolded", () => {
    const history = new LatencyHistory();
    let calls = 0;
    const stop = history.subscribe(() => calls++);
    history.add(measure());
    history.setOpen(true);
    history.setOpen(true);
    expect(history.open).toBe(true);
    expect(calls).toBe(2);
    stop();
    history.add(measure());
    expect(calls).toBe(2);
  });
});

describe("the text « Copy » gives", () => {
  it("is a Markdown table of every column, the user agent above, the newest first", () => {
    const history = new LatencyHistory();
    history.add(measure({ received: 388, kept: 131, firstInk: null, median: 14, p95: 41, longTasks: 2, causes: ["save"], context: { ...DESKTOP, ui: "tablet" } }));
    history.add(measure({ pointer: "touch", rate: 120, context: { ui: "desktop", ink: "low-latency", width: 820, height: 600, ratio: 1.5 } }));
    const text = measuresMarkdown(history.list(), "Mozilla/5.0 (Linux; Android 14)");
    expect(text).toBe(
      [
        "Canvas latency measures, last 2 of 10 strokes",
        "User agent: Mozilla/5.0 (Linux; Android 14)",
        "",
        "| # | pts got/kept | 1st ink | in→frame med/p95 | long tasks | pointer | UI | ink | window | ratio |",
        "| --: | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        "| 2 | 412/412 | 24 ms | 9 / 18 ms | 0 | touch 120 Hz | desktop | low-latency | 820×600 | @1.5x |",
        "| 1 | 388/131 (34 %) | – | 14 / 41 ms | 2 (save) | pen 240 Hz | tablet | default | 1280×800 | @2x |",
        "",
      ].join("\n"),
    );
  });
});

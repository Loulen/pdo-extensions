// The panel « Latency measures » (CAN-15): the pill of the last stroke, its
// alerts, the history of the last 10 strokes with their context, « Copy »,
// ✕; open while strokes are added, kept across a remount.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { copied } from "./test/extensionUi";
import LatencyPanel, { LatencyPill } from "./LatencyPill";
import { LatencyHistory, type NumberedMeasure, type StrokeMeasure } from "./latency";

const TABLET = { ui: "tablet", ink: "low-latency", width: 1280, height: 800, ratio: 2 } as const;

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
    context: TABLET,
    ...overrides,
  };
}

afterEach(() => {
  copied.length = 0;
  vi.useRealTimers();
});

describe("the pill", () => {
  it("asks for a stroke before the first one", () => {
    render(<LatencyPill strokes={[]} open={false} onOpenChange={() => {}} />);
    expect(screen.getByTestId("latency-pill")).toHaveTextContent("Draw a stroke to measure it");
  });

  it("shows the last stroke: samples received/kept, median and p95, long tasks", () => {
    const strokes: NumberedMeasure[] = [{ ...measure(), n: 2 }, { ...measure({ received: 10, kept: 1 }), n: 1 }];
    render(<LatencyPill strokes={strokes} open={false} onOpenChange={() => {}} />);
    const pill = screen.getByTestId("latency-pill");
    expect(pill).toHaveTextContent(/^412\/412 pts\s*·\s*24 ms 1st\s*·\s*9 ms p95 18\s*·\s*0 long$/);
    expect(pill.querySelector(".text-st-await")).toBeNull();
  });

  it("is orange where a stroke kept under 95 % of its samples or ran a long task", () => {
    const strokes: NumberedMeasure[] = [{ ...measure({ received: 388, kept: 131, longTasks: 2 }), n: 1 }];
    render(<LatencyPill strokes={strokes} open={false} onOpenChange={() => {}} />);
    const alerts = [...screen.getByTestId("latency-pill").querySelectorAll(".text-st-await")].map((e) => e.textContent);
    expect(alerts).toEqual(["388/131 pts", "2 long"]);
  });

  it("says what its numbers mean in its tooltip, and unfolds on a click", () => {
    const onOpenChange = vi.fn();
    render(<LatencyPill strokes={[{ ...measure(), n: 1 }]} open={false} onOpenChange={onOpenChange} />);
    fireEvent.mouseEnter(screen.getByTestId("latency-pill"));
    expect(screen.getByRole("tooltip")).toHaveTextContent("Latency of the last stroke");
    fireEvent.click(screen.getByTestId("latency-pill"));
    expect(onOpenChange).toHaveBeenCalledWith(true);
  });
});

describe("the history", () => {
  const strokes: NumberedMeasure[] = [
    { ...measure(), n: 10 },
    { ...measure({ received: 388, kept: 131, firstInk: null, median: 14, p95: 41, longTasks: 2, causes: ["save"], context: { ...TABLET, ink: "default" } }), n: 9 },
    { ...measure({ pointer: "touch", rate: 120, received: 122, kept: 120, context: { ui: "desktop", ink: "low-latency", width: 820, height: 600, ratio: 2 } }), n: 8 },
  ];

  it("lists the strokes, newest first and highlighted, with the context of each", () => {
    render(<LatencyPill strokes={strokes} open onOpenChange={() => {}} />);
    const history = screen.getByTestId("latency-history");
    expect(history).toHaveTextContent("Latency measures");
    expect(history).toHaveTextContent("last 3 of 10 · @2x");
    const rows = screen.getAllByTestId("latency-row");
    expect(rows.map((r) => [...r.querySelectorAll("td")].map((td) => td.textContent))).toEqual([
      ["10", "412/412", "24 ms", "9 / 18 ms", "0", "240 Hz", "tablet", "low-latency", "1280×800"],
      ["9", "388/131 (34 %)", "–", "14 / 41 ms", "2", "240 Hz", "tablet", "default", "1280×800"],
      ["8", "122/120", "24 ms", "9 / 18 ms", "0", "120 Hz", "desktop", "low-latency", "820×600"],
    ]);
    expect(rows[0]).toHaveClass("bg-hover");
    expect(rows[1]).not.toHaveClass("bg-hover");
    expect(within(rows[1]).getByText("388/131 (34 %)")).toHaveClass("text-st-await");
    expect(within(rows[1]).getByText("2")).toHaveAttribute("title", "During: save");
    expect(within(rows[2]).getByLabelText("touch")).toBeInTheDocument();
  });

  it("copies a Markdown table, the user agent above, and says « Copied » for 2 s", async () => {
    vi.useFakeTimers();
    render(<LatencyPill strokes={strokes} open onOpenChange={() => {}} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Copy" })));
    expect(copied).toHaveLength(1);
    expect(copied[0]).toContain(`User agent: ${navigator.userAgent}`);
    expect(copied[0]).toContain("| 9 | 388/131 (34 %) | – | 14 / 41 ms | 2 (save) | pen 240 Hz | tablet | default | 1280×800 | @2x |");
    expect(screen.getByRole("button", { name: "Copied" })).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(2000));
    expect(screen.getByRole("button", { name: "Copy" })).toBeInTheDocument();
  });

  it("folds back with ✕", () => {
    const onOpenChange = vi.fn();
    render(<LatencyPill strokes={strokes} open onOpenChange={onOpenChange} />);
    fireEvent.click(screen.getByRole("button", { name: "Collapse" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

describe("the panel on the page's history", () => {
  it("stays open while strokes are added, and keeps them across a remount", () => {
    const history = new LatencyHistory();
    history.add(measure());
    const { unmount } = render(<LatencyPanel history={history} />);
    fireEvent.click(screen.getByTestId("latency-pill"));
    expect(screen.getAllByTestId("latency-row")).toHaveLength(1);
    act(() => void history.add(measure({ kept: 400 })));
    expect(screen.getAllByTestId("latency-row")).toHaveLength(2);
    // The interface switched: the panel moves, its history and its state stay.
    unmount();
    render(<LatencyPanel history={history} />);
    expect(screen.getAllByTestId("latency-row")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Collapse" }));
    expect(screen.getByTestId("latency-pill")).toHaveTextContent("412/400 pts");
  });
});
